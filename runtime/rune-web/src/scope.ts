import {isOwnedValue, registerReactive} from './ownership';
// ============================================================================
// Scope management — path splitting, scope building, reactivity
// ============================================================================

import { ctx } from './context';
import { getWindowProp, setWindowProp } from './globals';
import { handleNavigatorStateChange } from './navigator';
import type { Scope } from './types';
import { moduleState, moduleStateNames, readonlyModuleValue } from './modular';

/**
 * Split a dotted/bracketed path expression into segments.
 *
 * Handles:
 *  - `a.b.c` → ['a', 'b', 'c']
 *  - `a[].(it.x == y).z` → ['a', '[].(it.x == y)', 'z']
 *  - `a[expr]` → ['a', '[expr]']
 *  - `a[]id` → expanded to `a[].(it.id == id)` first
 */
const pathSegmentsCache = new Map<string, string[]>();

export function splitPathSegments(expr: string): string[] {
  const raw = String(expr || '');
  const cached = pathSegmentsCache.get(raw);
  if (cached) return cached;
  // Expand shorthand: todos[]id → todos[].(it.id == id)
  const str = raw.indexOf('[]') >= 0 ? raw.replace(/\[\]([a-zA-Z_$][\w$]*)/g, '[].(it.$1 == $1)') : raw;
  const segments: string[] = [];
  let current = '';
  let bracketDepth = 0;
  let inBracketString = false;
  let escaped = false;
  let inParens = 0;

  for (let i = 0; i < str.length; i++) {
    const ch = str[i];
    if (bracketDepth > 0 && inBracketString) {
      current += ch;
      if (escaped) escaped = false;
      else if (ch === '\\') escaped = true;
      else if (ch === '"') inBracketString = false;
      continue;
    }
    if (bracketDepth > 0 && ch === '"') {
      inBracketString = true;
      current += ch;
      continue;
    }
    if (ch === '(') inParens++;
    if (ch === ')') inParens = Math.max(0, inParens - 1);

    if (inParens > 0 && !(ch === '(' && str.slice(i - 3, i + 1) === '[].(')) {
      if (bracketDepth > 0 && ch === '[') bracketDepth++;
      if (bracketDepth > 0 && ch === ']') bracketDepth--;
      current += ch;
      continue;
    }

    if (ch === '.' && bracketDepth === 0) {
      if (current.trim()) segments.push(current.trim());
      current = '';
      continue;
    }
    if (ch === '[') {
      if (bracketDepth === 0 && str.slice(i, i + 4) === '[].(') {
        if (current.trim()) segments.push(current.trim());
        current = '[].(';
        i += 3;
        inParens++;
        continue;
      }
      if (bracketDepth === 0) {
        if (current.trim()) segments.push(current.trim());
        current = '[';
      } else {
        current += '[';
      }
      bracketDepth++;
      continue;
    }
    if (ch === ']') {
      if (bracketDepth > 0) {
        bracketDepth--;
        current += ']';
        if (bracketDepth === 0) {
          segments.push(current.trim());
          current = '';
        }
        continue;
      }
    }
    current += ch;
  }

  if (current.trim()) segments.push(current.trim());
  if (pathSegmentsCache.size >= 4096) pathSegmentsCache.clear();
  pathSegmentsCache.set(raw, segments);
  return segments;
}

/** Build a combined scope from app state, derived values, and local bindings. */
const expressionNames = new Map<string, string[]>();
const isolatedHelpers = new WeakMap<object, boolean>();
export function buildScope(locals: Record<string, unknown>, expression?: string): Scope {
  const c = ctx();
  if (c.logicState) return Object.assign({}, c.logicState, locals);
  // Game actions are synchronous. Copy only potentially referenced bindings,
  // retaining snapshot values and the usual local > derived > state precedence.
  // Helpers can implicitly consume caller locals, so keep their complete scope.
  let isolated = isolatedHelpers.get(c.helperDefinitions);
  if (isolated === undefined) {
    isolated = Object.values(c.helperDefinitions).every(def => Boolean(def.scope || def.entity));
    isolatedHelpers.set(c.helperDefinitions, isolated);
  }
  if (c.compactScopes && expression !== undefined && isolated) {
    let names = expressionNames.get(expression);
    if (!names) {
      const bindings = new Set(expression.match(/[A-Za-z_$][\w$]*/g) || []);
      names = [...bindings];
      if (bindings.has('with') || bindings.has('all')) {
        names = [...new Set([...names, ...names.map(name => `${name}_batch`)])];
      }
      if (expressionNames.size >= 4096) expressionNames.clear();
      expressionNames.set(expression, names);
    }
    const scope: Scope = {};
    const derived = c.app.derived;
    const state = c.app.state;
    const hasOwn = Object.prototype.propertyIsEnumerable;
    for (let i = 0; i < names.length; i++) {
      const name = names[i];
      if (name === 'history' && c.history && !(locals && Object.prototype.hasOwnProperty.call(locals, 'history'))) {
        scope.history = c.history.view();
        continue;
      }
      if (locals && hasOwn.call(locals, name)) {
        scope[name] = locals[name];
      } else if (derived && hasOwn.call(derived, name)) {
        scope[name] = derived[name];
      } else if (state && hasOwn.call(state, name)) {
        scope[name] = moduleState(name) ? readonlyModuleValue(state[name], name) : state[name];
      }
    }
    return scope;
  }
  const historyBase = c.history ? { history: c.history.view() } : {};
  const scope = Object.assign(historyBase, c.app.state, c.app.derived, locals || {});
  for (const name of moduleStateNames()) {
    if (scope[name] === c.app.state[name]) scope[name] = readonlyModuleValue(scope[name], name);
  }
  return scope;
}

const proxyCache = new WeakMap<object, Record<string, unknown>>();
let renderQueued = false;

function scheduleRender(): void {
  const context = ctx();
  if (context.isRendering || !context.app.render || renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(() => {
    renderQueued = false;
    const currentCtx = ctx();
    if (!currentCtx.isRendering && currentCtx.app.render) {
      currentCtx.app.render();
    }
  });
}

/**
 * Wrap an object in a Proxy that triggers re-renders on mutation
 * and tracks memory subscriptions for granular updates.
 */
export function makeReactive(obj: Record<string, unknown>): Record<string, unknown> {
  if (obj === null || typeof obj !== 'object' || isOwnedValue(obj)) return obj;
  if ((obj as Record<string, unknown>).__isProxy) return obj;

  const cached = proxyCache.get(obj);
  if (cached) return cached;

  const context = ctx();

  const proxy = new Proxy(obj, {
    get(target: Record<string, unknown>, prop: string | symbol) {
      if (prop === '__isProxy') return true;
      if (prop === '__raw') return target;
      if (prop === 'toJSON' && !(prop in target)) return () => target;
      if (
        getWindowProp('__renderingComponent') &&
        typeof prop === 'string' &&
        !prop.startsWith('__')
      ) {
        if (!(context.memorySubscriptions[prop] instanceof Set)) {
          context.memorySubscriptions[prop] = new Set();
        }
        context.memorySubscriptions[prop].add(
          getWindowProp('__renderingComponent') as string,
        );
      }
      const val = target[prop as string];
      if (val !== null && typeof val === 'object' && !(val as Record<string, unknown>).__isProxy) {
        return makeReactive(val as Record<string, unknown>);
      }
      return val;
    },
    set(target: Record<string, unknown>, prop: string | symbol, value: unknown) {
      const rawValue =
        value !== null && typeof value === 'object' && (value as Record<string, unknown>).__raw
          ? (value as Record<string, unknown>).__raw
          : value;
      if (target[prop as string] === rawValue) return true;
      target[prop as string] = rawValue;
      context.stateVersion = (context.stateVersion || 0) + 1;
      const navigator = context.navigator;
      if (typeof prop === 'string' && navigator && (prop === navigator.bind || prop === navigator.fragment)) {
        handleNavigatorStateChange(prop, rawValue);
      }
      scheduleRender();
      return true;
    },
    deleteProperty(target: Record<string, unknown>, prop: string | symbol) {
      delete target[prop as string];
      context.stateVersion = (context.stateVersion || 0) + 1;
      scheduleRender();
      return true;
    },
  });

  registerReactive(proxy,obj);
  proxyCache.set(obj, proxy);
  return proxy;
}
