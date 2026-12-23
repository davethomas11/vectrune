// Shared action and derived-state execution for browser and embedded tests.
import { ctx, withContext } from './context';
import { evaluateExpression, resolveValue } from './expression';
import { buildScope } from './scope';
import { normalizeLiteral, valueToString } from './utils';
import { executeSteps } from './statement';
import { playSound, playMusic, stopMusic, pauseMusic, resumeMusic } from './audio';
import { coreFunctions } from './core_expression';
import { strictEqual } from './equality';
import { partitionManager } from './partitions';
import type { RuneApp } from './types';
import { callableName, inLogicScope } from './modular';

function serializeWatched(val: unknown): string {
  if (val === undefined) return 'undefined';
  if (val === null) return 'null';
  const t = typeof val;
  if (t === 'string' || t === 'number' || t === 'boolean') return `${t}:${String(val)}`;
  try {
    return JSON.stringify(val);
  } catch {
    return String(val);
  }
}

function readWatchedValue(key: string): unknown {
  const context = ctx();
  if (Object.prototype.hasOwnProperty.call(context.app.state, key)) {
    return context.app.state[key];
  }
  return context.app.derived[key];
}

function snapshotWatchers(): void {
  const context = ctx();
  const watchers = context.watcherDefinitions;
  if (!watchers || watchers.length === 0) return;
  if (!context.watcherSnapshots) context.watcherSnapshots = new Map();
  for (const w of watchers) {
    for (const target of w.targets) {
      context.watcherSnapshots.set(target, serializeWatched(readWatchedValue(target)));
    }
  }
}

function flushWatchers(): void {
  const context = ctx();
  const watchers = context.watcherDefinitions;
  if (!watchers || watchers.length === 0 || context.runningWatchers) return;
  if (!context.watcherSnapshots) {
    snapshotWatchers();
    return;
  }
  const triggered: typeof watchers = [];
  const nextVals = new Map<string, string>();
  for (const w of watchers) {
    let changed = false;
    for (const target of w.targets) {
      let cur = nextVals.get(target);
      if (cur === undefined) {
        cur = serializeWatched(readWatchedValue(target));
        nextVals.set(target, cur);
      }
      const prev = context.watcherSnapshots.get(target);
      if (prev !== cur) changed = true;
    }
    if (changed) triggered.push(w);
  }
  for (const [k, v] of nextVals) {
    context.watcherSnapshots.set(k, v);
  }
  if (triggered.length === 0) return;
  context.runningWatchers = true;
  const prevOwner = context.logicOwner;
  const prevState = context.logicState;
  context.logicOwner = undefined;
  context.logicState = undefined;
  try {
    for (const w of triggered) {
      executeSteps(w.steps || [], {});
    }
  } finally {
    context.logicOwner = prevOwner;
    context.logicState = prevState;
    context.runningWatchers = false;
  }
}

export function createLogicApp(render: RuneApp['render']): RuneApp {
  return {
    state: {} as Record<string, unknown>,
    derived: {},
    playSound,
    playMusic,
    stopMusic,
    pauseMusic,
    resumeMusic,
    computeDerived() {
      const context = ctx();
      const ver = context.stateVersion || 0;
      if (context.computedVersion !== undefined && context.computedVersion === ver) {
        return;
      }
      context.computedVersion = ver;
      const baseScope = buildScope({});
      for (const [name, def] of Object.entries(
        context.derivedDefinitions,
      )) {
        const sourceValue = resolveValue(def.source, baseScope);
        const sourceKey = valueToString(sourceValue);
        let resolved: unknown = undefined;

        for (const currentCase of def.cases || []) {
          const matcher = normalizeLiteral(currentCase.matcher);
          if (matcher === '_' || matcher === sourceKey) {
            resolved = evaluateExpression(
              currentCase.value,
              buildScope({}),
            );
            break;
          }
        }

        this.derived[name] = resolved;
      }

      // Evaluate ordered `computed:` definitions so later entries can read earlier ones
      for (const comp of context.computedDefinitions || []) {
        try {
          this.derived[comp.name] = evaluateExpression(comp.expression, buildScope({}));
        } catch {
          this.derived[comp.name] = undefined;
        }
      }
    },
    render,
    invokeAction(
      name: string,
      args: unknown[],
      locals?: Record<string, unknown>,
    ) {
      const context = ctx();
      name = callableName(name, 'action');
      let def = context.actionDefinitions[name];
      let receiver: Record<string, unknown> | undefined;
      if (def?.scope?.startsWith('@') && def.scope === context.logicOwner) receiver = context.logicState;
      if (!def && name.includes('.')) {
        const dot = name.lastIndexOf('.');
        const value = evaluateExpression(name.slice(0, dot), buildScope(locals || {}));
        if (value && typeof value === 'object' && !Array.isArray(value)) {
          receiver = value as Record<string, unknown>;
          const type = receiver.__type;
          if (typeof type === 'string') def = context.actionDefinitions[`${type}.${name.slice(dot + 1)}`];
        }
      }
      if (!def) {
        if (name.includes('.') || context.logicOwner) throw new Error(`Unknown Rune-Web action: ${name}`);
        if (typeof window !== 'undefined' && typeof (window as any)[name] === 'function') {
          (window as any)[name](...args);
        }
        return;
      }
      const scopedLocals: Record<string, unknown> = def.scope ? {} : Object.assign({}, locals);
      if (receiver) scopedLocals.self = receiver;
      (def.params || []).forEach((param, index) => {
        scopedLocals[param] = args[index];
      });
      const depth = context.actionDepth || 0;
      const previousGuppieAction = context.guppieAction;
      context.guppieAction = name;
      if (depth === 0 && context.watcherDefinitions && context.watcherDefinitions.length > 0 && !context.watcherSnapshots) {
        snapshotWatchers();
      }
      context.actionDepth = depth + 1;
      try {
        inLogicScope(name, def, receiver, () => {
          const compiled = !receiver && !def.scope ? context.compiledActions?.[name] : undefined;
          if (compiled) {
            const rt = {
              D: this.derived,
              f: coreFunctions,
              eq: (a: unknown, b: unknown) =>
                a === b || (a == null ? b == null : b != null && String(a) === String(b)),
              seq: strictEqual,
              call: (actionName: string, callArgs: unknown[]) => this.invokeAction(actionName, callArgs),
              sPlay: (s: unknown) => playSound(String(s)),
              mPlay: (m: unknown) => playMusic(String(m)),
              mStop: () => stopMusic(),
              p: {
                loaded: (n: unknown) => partitionManager().isLoaded(String(n)),
                loading: (n: unknown) => partitionManager().isLoading(String(n)),
                status: (n: unknown) => partitionManager().status(String(n)),
                error: (n: unknown) => partitionManager().error(String(n)),
                label: (n: unknown) => partitionManager().label(String(n)),
                list: () => partitionManager().list(),
                active: () => partitionManager().active(),
                data: (n: unknown) => partitionManager().data(String(n)),
              },
              v: () => {
                context.stateVersion = (context.stateVersion || 0) + 1;
              },
            };
            compiled(this.state, scopedLocals, rt);
          } else {
            executeSteps(def.steps || [], scopedLocals);
          }
        });
      } finally {
        context.actionDepth = depth;
        context.guppieAction = previousGuppieAction;
      }
      if (depth === 0) {
        this.computeDerived();
        flushWatchers();
      }
    },
  };

}
