// ============================================================================
// Event delegation — DOM event binding and handler dispatch
// ============================================================================

import { ctx } from './context';
import { evaluateExpression } from './expression';
import { getWindowProp, setWindowProp } from './globals';
import { buildScope } from './scope';
import { splitTopLevel } from './utils';
import { renderNode } from './rendering';
import { executeStatement } from './statement';

// ---------------------------------------------------------------------------
// parseHandlerSpec — parse "actionName(arg1, arg2)" from data-on-* attribute
// ---------------------------------------------------------------------------

export function parseHandlerSpec(
  spec: string,
): { name: string; args: string[]; raw: string } | null {
  const trimmed = String(spec || '').trim();
  if (!trimmed) return null;
  const match = trimmed.match(/^([A-Za-z_][\w.-]*)(?:\((.*)\))?$/);
  if (match) {
    const args = match[2] ? splitTopLevel(match[2], ',') : [];
    return { name: match[1], args, raw: trimmed };
  }
  // Allow arbitrary statements like "activePage = 'home'"
  return { name: '', args: [], raw: trimmed };
}

// ---------------------------------------------------------------------------
// readScope — parse the data-rune-scope attribute from a DOM element
// ---------------------------------------------------------------------------

export function readScope(element: Element): Record<string, unknown> {
  const raw = element.getAttribute('data-rune-scope');
  if (!raw) return {};
  try {
    return JSON.parse(raw);
  } catch (_err) {
    return {};
  }
}

// ---------------------------------------------------------------------------
// bindEvent — register a delegated event listener for a given event name
// ---------------------------------------------------------------------------

export function bindEvent(eventName: string): void {
  const selector = `[data-on-${eventName}]`;
  if (eventName === 'windowblur') {
    window.addEventListener('blur', () => {
      document.querySelectorAll(selector).forEach(element => {
        const spec = parseHandlerSpec(element.getAttribute('data-on-windowblur') ?? '');
        if (!spec?.name) return;
        const locals = readScope(element);
        const scope = buildScope(locals);
        ctx().app.invokeAction(spec.name, spec.args.map(arg => evaluateExpression(arg, scope)), locals);
      });
    });
    return;
  }
  document.addEventListener(eventName, function (event: Event) {
    const element =
      event.target && (event.target as Element).closest
        ? (event.target as Element).closest(selector)
        : null;
    if (!element) return;
    const handledKeys = eventName === 'keydown' ? element.getAttribute('data-handle-keys') : null;
    if (handledKeys) {
      if (!handledKeys.split(/\s+/).includes((event as KeyboardEvent).key)) return;
      event.preventDefault();
    }
    const linkClick = eventName === 'click' && element.tagName === 'A';
    const mouse = event as PointerEvent;
    if (eventName === 'pointerdown' && element.hasAttribute('data-capture-pointer')) {
      if (mouse.button !== 0 || !mouse.isPrimary || (element as HTMLInputElement).disabled || element.getAttribute('aria-disabled') === 'true') return;
      event.preventDefault();
      (element as HTMLElement).focus({ preventScroll: true });
      element.setPointerCapture?.(mouse.pointerId);
    }
    // Let the browser handle opening links in another tab/window without
    // changing the current page's state.
    if (linkClick && (mouse.ctrlKey || mouse.metaKey || mouse.shiftKey || mouse.altKey
      || mouse.button > 0 || element.getAttribute('target') === '_blank')) return;
    const href = linkClick ? element.getAttribute('href') : null;
    // Explicit route links retain native new-tab behavior above while normal
    // clicks use the action and History API without reloading the document.
    if (linkClick && element.getAttribute('data-route-link') === 'true') {
      event.preventDefault();
    }
    const spec = parseHandlerSpec(
      element.getAttribute(`data-on-${eventName}`) || '',
    );
    if (!spec) return;
    if (eventName === 'contextmenu') event.preventDefault();
    if (typeof event.stopPropagation === 'function') {
      event.stopPropagation();
    }
    const locals = readScope(element);
    
    if (spec.name) {
      const needsBounds = spec.args.some(arg => /event\.(localX|localY|width)\b/.test(arg));
      const bounds = needsBounds ? element.getBoundingClientRect() : undefined;
      const scope = buildScope(
        Object.assign({}, locals, {
          this: element,
          event: {
            offsetX: mouse.offsetX, offsetY: mouse.offsetY,
            clientX: mouse.clientX, clientY: mouse.clientY,
            localX: bounds ? mouse.clientX - bounds.left : undefined,
            localY: bounds ? mouse.clientY - bounds.top : undefined,
            width: bounds?.width, pointerId: mouse.pointerId, button: mouse.button,
            isPrimary: mouse.isPrimary, targetId: (event.target as Element | null)?.id, shiftKey: mouse.shiftKey, key: (event as KeyboardEvent).key,
            clipboardText: eventName === 'paste' ? ((event as ClipboardEvent).clipboardData?.getData('text/plain') ?? '') : undefined,
          },
        }),
      );
      const args = spec.args.map((arg) =>
        evaluateExpression(arg, scope),
      );
      ctx().app.invokeAction(spec.name, args, locals);
    } else {
      executeStatement(spec.raw, locals);
    }
    if (href?.startsWith('#') && href.length > 1 && !event.defaultPrevented) {
      // State changes render on the next frame. The native anchor jump runs
      // before that, when the destination may still belong to another page.
      // Keep native hash/history behavior, then scroll after the queued render.
      requestAnimationFrame(() => {
        let id = href.slice(1);
        try { id = decodeURIComponent(id); } catch (_) { /* Literal fragment. */ }
        document.getElementById(id)?.scrollIntoView();
      });
    }
  }, eventName === 'pointerleave' || eventName === 'toggle');
}

// ---------------------------------------------------------------------------
// createComponentRender — create a render function for a specific component
// ---------------------------------------------------------------------------

export function createComponentRender(
  componentId: string,
): () => void {
  return function () {
    const context = ctx();
    setWindowProp('__renderingComponent', componentId);
    context.app.computeDerived();
    const elem = document.getElementById(componentId);
    if (elem) {
      const newHtml = renderNode(context.pageTree, {});
      elem.innerHTML = newHtml;
    }
    setWindowProp('__renderingComponent', null);
  };
}

// ---------------------------------------------------------------------------
// setupMemoryUpdateListener — listen for memory_update messages via WebSocket
// ---------------------------------------------------------------------------

export function setupMemoryUpdateListener(): void {
  const context = ctx();
  const ws = getWindowProp('__ws');
  if (ws && (ws as EventTarget).addEventListener) {
    (ws as EventTarget).addEventListener('message', function (event: Event) {
      try {
        const data = JSON.parse((event as MessageEvent).data);
        if (data.type === 'memory_update' && data.key) {
          context.app.state[data.key] = data.value;
          if (context.memorySubscriptions[data.key]) {
            context.memorySubscriptions[data.key].forEach(
              (componentId: string) => {
                if (componentId === 'app') {
                  requestAnimationFrame(
                    context.app.render.bind(context.app),
                  );
                } else {
                  const componentRender =
                    createComponentRender(componentId);
                  requestAnimationFrame(componentRender);
                }
              },
            );
          } else {
            requestAnimationFrame(context.app.render.bind(context.app));
          }
        }
      } catch (_err) {
        // Ignore malformed messages
      }
    });
  }
}
