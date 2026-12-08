// ============================================================================
// Rendering — convert the page AST into HTML strings
// ============================================================================

import { ctx } from './context';
import { evaluateExpression, resolvePath, tryParseLiteral } from './expression';
import { interpolate } from './interpolation';
import { buildScope } from './scope';
import { escapeHtml, hostedUrl, normalizeLiteral, valueToString } from './utils';
import type { ViewNode, ElementNode, RuneApp } from './types';

// ---------------------------------------------------------------------------
// renderNode — dispatch on node type
// ---------------------------------------------------------------------------

export function renderNode(
  node: ViewNode,
  locals: Record<string, unknown>,
): string {
  if (node.Element) {
    const element = node.Element;
    if (element.for_each) {
      const collection = evaluateExpression(
        element.for_each.collection,
        buildScope(locals),
      );
      if (!Array.isArray(collection)) return '';
      return collection
        .map((item: unknown, index: number) => {
          const childLocals: Record<string, unknown> = Object.assign(
            {},
            locals || {},
          );
          childLocals[element.for_each!.item_name] = item;
          if (element.for_each!.index_name)
            childLocals[element.for_each!.index_name!] = index;
          return renderElement(element, childLocals);
        })
        .join('');
    }
    return renderElement(element, locals);
  }

  if (node.Loop) {
    const loop = node.Loop;
    const collection = evaluateExpression(
      loop.collection,
      buildScope(locals),
    );
    if (!Array.isArray(collection)) return '';
    return collection
      .map((item: unknown, index: number) => {
        const childLocals: Record<string, unknown> = Object.assign(
          {},
          locals || {},
        );
        childLocals[loop.item_name] = item;
        if (loop.index_name) childLocals[loop.index_name] = index;
        return (loop.body || [])
          .map((child: ViewNode) => renderNode(child, childLocals))
          .join('');
      })
      .join('');
  }

  if (node.Conditional) {
    const conditional = node.Conditional;
    if (
      Boolean(
        evaluateExpression(
          conditional.condition,
          buildScope(locals),
        ),
      )
    ) {
      return (conditional.body || [])
        .map((child: ViewNode) => renderNode(child, locals))
        .join('');
    }
    for (const branch of conditional.else_branches || []) {
      if (Boolean(evaluateExpression(branch.condition, buildScope(locals)))) {
        return (branch.body || [])
          .map((child: ViewNode) => renderNode(child, locals))
          .join('');
      }
    }
    if (conditional.else_body && conditional.else_body.length > 0) {
      return conditional.else_body
        .map((child: ViewNode) => renderNode(child, locals))
        .join('');
    }
    return '';
  }

  if (node.Match) {
    const match = node.Match;
    const value = String(evaluateExpression(match.expression, buildScope(locals)));
    for (const caseDef of match.cases) {
      let matcher = normalizeLiteral(caseDef.matcher);
      if (matcher === '_' || matcher === value) {
        return (caseDef.body || [])
          .map((child: ViewNode) => renderNode(child, locals))
          .join('');
      }
    }
    return '';
  }

  if (node.ComponentScope) {
    const scope = node.ComponentScope;
    const childLocals: Record<string, unknown> = Object.assign(
      {},
      locals || {},
    );
    for (const [key, value] of Object.entries(scope.props || {})) {
      const valStr = String(value ?? '').trim();
      if (valStr.startsWith('{') && valStr.endsWith('}')) {
        const exprStr = valStr.slice(1, -1).trim();
        childLocals[key] = evaluateExpression(
          exprStr,
          buildScope(locals),
        );
      } else {
        const parsed = tryParseLiteral(valStr, buildScope(locals));
        childLocals[key] = parsed !== undefined ? parsed : valStr;
      }
    }
    return renderNode(scope.body, childLocals);
  }

  if (node.MemoryBinding) {
    const binding = node.MemoryBinding;
    const memValue = ctx().app.state[binding.key];
    const childLocals: Record<string, unknown> = Object.assign(
      {},
      locals || {},
      { [binding.var]: memValue },
    );
    return (binding.body || [])
      .map((child: ViewNode) => renderNode(child, childLocals))
      .join('');
  }

  if (node.Text !== undefined) {
    return escapeHtml(interpolate(node.Text, buildScope(locals)));
  }

  if (node.Comment !== undefined) {
    return `<!--${interpolate(node.Comment, buildScope(locals))}-->`;
  }

  if (node.LazyRoute) {
    const lazy = node.LazyRoute;
    const context = ctx();
    const app = context.app;
    const cleanRoute = lazy.route.toLowerCase();

    // 1. If chunk is already loaded in memory, render it
    if (context.loadedChunks && context.loadedChunks[cleanRoute]) {
      const chunk = context.loadedChunks[cleanRoute];
      if (Array.isArray(chunk)) {
        return chunk.map((c: ViewNode) => renderNode(c, locals)).join('');
      }
      return renderNode(chunk as ViewNode, locals);
    }

    // 2. Trigger on-demand XHR/fetch load
    if (app && app.loadChunk) {
      app.loadChunk(cleanRoute, lazy.chunk_url);
    }

    // 3. Render fallback if provided, or subtle placeholder
    if (lazy.fallback && lazy.fallback.length > 0) {
      return lazy.fallback.map((c: ViewNode) => renderNode(c, locals)).join('');
    }
    return `<div class="rune-lazy-placeholder" data-route="${escapeHtml(lazy.route)}"></div>`;
  }

  return '';
}

// ---------------------------------------------------------------------------
// renderElement — render a single element node to an HTML string
// ---------------------------------------------------------------------------

// A keyed fragment can opt in to reusing markup while its declared inputs are unchanged.
const fragments = new WeakMap<RuneApp, WeakMap<ElementNode, Map<string, { revision: string; html: string }>>>();

export function renderElement(
  element: ElementNode,
  locals: Record<string, unknown>,
): string {
  const scope = buildScope(locals);
  const memo = element.attrs?.memo;
  const id = element.id || element.attrs?.id;
  if (memo === undefined || !id) return renderElementHtml(element, locals, scope);

  const app = ctx().app;
  let byNode = fragments.get(app);
  if (!byNode) fragments.set(app, byNode = new WeakMap());
  let byId = byNode.get(element);
  if (!byId) byNode.set(element, byId = new Map());
  const key = interpolate(id, scope);
  const revision = memo.startsWith('{') && memo.endsWith('}')
    ? valueToString(evaluateExpression(memo.slice(1, -1), scope))
    : interpolate(memo, scope);
  const previous = byId.get(key);
  if (previous?.revision === revision) return previous.html;
  const html = renderElementHtml(element, locals, scope, revision);
  if (byId.size >= 128) byId.clear();
  byId.set(key, { revision, html });
  return html;
}

function renderElementHtml(
  element: ElementNode,
  locals: Record<string, unknown>,
  scope: ReturnType<typeof buildScope>,
  memoRevision?: string,
): string {
  let attrs = '';
  if (element.id)
    attrs += ` id="${escapeHtml(interpolate(element.id, scope))}"`;
  if (element.classes && element.classes.length) {
    const renderedClasses = element.classes
      .map((c: string) => interpolate(c, scope))
      .filter((c: string) => c.length > 0);
    if (renderedClasses.length)
      attrs += ` class="${renderedClasses.join(' ')}"`;
  }

  const textPath = element.attrs?.["rune-text"];
  for (const [key, value] of Object.entries(element.attrs || {})) {
    if (key === "rune-text") continue;
    if (key === 'memo') {
      if (memoRevision !== undefined) attrs += ` data-rune-memo="${escapeHtml(memoRevision)}"`;
      continue;
    }
    const interpolated = interpolate(value, scope);
    const renderedValue = key === 'src' || key === 'href' ? hostedUrl(interpolated) : interpolated;
    if (
      renderedValue === 'false' ||
      renderedValue === 'undefined' ||
      renderedValue === 'null'
    ) {
      const boolAttrs = [
        'checked',
        'disabled',
        'readonly',
        'selected',
        'hidden',
        'required',
        'multiple',
        'autofocus',
      ];
      if (boolAttrs.includes(key)) continue;
    }
    attrs += ` ${key}="${escapeHtml(renderedValue)}"`;
  }
  const eventEntries = Object.entries(element.events || {});
  if (eventEntries.length > 0 && locals && Object.keys(locals).length) {
    attrs += ` data-rune-scope="${escapeHtml(JSON.stringify(locals))}"`;
  }
  for (const [eventName, handler] of eventEntries) {
    attrs += ` data-on-${eventName}="${escapeHtml(interpolate(handler, scope))}"`;
  }

  const text = textPath !== undefined
    ? escapeHtml(valueToString(resolvePath(textPath.trim(), scope)))
    : element.text
      ? escapeHtml(interpolate(element.text, scope))
      : '';
  const children = (element.children || [])
    .map((child: ViewNode) => renderNode(child, locals))
    .join('');
  return `<${element.tag}${attrs}>${text}${children}</${element.tag}>`;
}
