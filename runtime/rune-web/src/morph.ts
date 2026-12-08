// ============================================================================
// Fine-grained DOM Morpher for Rune-Web
//
// Patches existing DOM nodes in place instead of replacing `root.innerHTML`.
// Preserves live canvases (Pixel-3D, WebGL), input focus/selection, scroll
// positions, and in-flight button clicks during animations or rapid updates.
// ============================================================================

function isPreservedCanvas(el: Element): boolean {
  return (
    el.tagName === 'CANVAS' &&
    (el.hasAttribute('data-pixel3d-view') || el.hasAttribute('data-rune-pixel-3d'))
  );
}

function isActiveEditable(el: Element): boolean {
  if (typeof document === 'undefined') return false;
  if (document.activeElement !== el) return false;
  return el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT';
}

function syncAttributes(fromEl: Element, toEl: Element): void {
  const preserveCanvasDims = isPreservedCanvas(fromEl);
  const prevValueAttr = fromEl.getAttribute('value');
  const nextValueAttr = toEl.getAttribute('value');

  // Remove stale attributes
  const toAttrNames = new Set(toEl.getAttributeNames());
  for (const name of fromEl.getAttributeNames()) {
    if (preserveCanvasDims && (name === 'width' || name === 'height')) continue;
    if (name === 'style' && preserveCanvasDims) continue;
    if (name === 'open' && fromEl.tagName === 'DETAILS' && toEl.hasAttribute('data-preserve-open')) continue;
    if (!toAttrNames.has(name)) {
      fromEl.removeAttribute(name);
    }
  }

  // Set/update new or changed attributes
  for (const name of toEl.getAttributeNames()) {
    if (preserveCanvasDims && (name === 'width' || name === 'height')) continue;
    if (name === 'style' && preserveCanvasDims) continue;
    const nextVal = toEl.getAttribute(name) ?? '';
    if (fromEl.getAttribute(name) !== nextVal) {
      fromEl.setAttribute(name, nextVal);
    }
  }

  // Sync live form control properties (HTML attributes alone don't update DOM properties)
  if (typeof HTMLInputElement !== 'undefined' && fromEl instanceof HTMLInputElement && toEl instanceof HTMLInputElement) {
    const valueAttrUnchanged = prevValueAttr === nextValueAttr;
    const keepDraft =
      (fromEl.dataset.preserveDraft === 'true' && valueAttrUnchanged) ||
      (isActiveEditable(fromEl) &&
        fromEl.type !== 'checkbox' &&
        fromEl.type !== 'radio' &&
        fromEl.type !== 'range' &&
        fromEl.type !== 'color');
    if (!keepDraft && fromEl.value !== toEl.value) {
      fromEl.value = toEl.value;
    }
    const nextChecked = toEl.hasAttribute('checked');
    if (fromEl.checked !== nextChecked) {
      fromEl.checked = nextChecked;
    }
  } else if (typeof HTMLTextAreaElement !== 'undefined' && fromEl instanceof HTMLTextAreaElement && toEl instanceof HTMLTextAreaElement) {
    const keepDraft =
      (fromEl.dataset.preserveDraft === 'true' && prevValueAttr === nextValueAttr) ||
      isActiveEditable(fromEl);
    if (!keepDraft && fromEl.value !== toEl.value) {
      fromEl.value = toEl.value;
    }
  } else if (typeof HTMLOptionElement !== 'undefined' && fromEl instanceof HTMLOptionElement && toEl instanceof HTMLOptionElement) {
    const nextSelected = toEl.hasAttribute('selected');
    if (fromEl.selected !== nextSelected) {
      fromEl.selected = nextSelected;
    }
  }
}

function nodeKey(node: Node): string | null {
  if (node.nodeType !== 1) return null;
  const el = node as Element;
  return (
    el.getAttribute('data-key') ||
    el.getAttribute('data-pixel3d-view') ||
    el.getAttribute('id') ||
    null
  );
}

function sameNodeType(a: Node, b: Node): boolean {
  if (a.nodeType !== b.nodeType) return false;
  if (a.nodeType === 1) {
    const ea = a as Element;
    const eb = b as Element;
    if (ea.tagName !== eb.tagName) return false;
    // Never morph an input of one type into an input of another type
    if (ea.tagName === 'INPUT' && ea.getAttribute('type') !== eb.getAttribute('type')) {
      return false;
    }
    const ka = nodeKey(ea);
    const kb = nodeKey(eb);
    if (ka && kb && ka !== kb) return false;
    return true;
  }
  return true;
}

export function morphElementChildren(fromParent: Element, toParent: Element): void {
  // Build lookup of keyed children in `fromParent` for stable reordering/reuse
  const keyedFrom = new Map<string, Element>();
  for (const child of Array.from(fromParent.childNodes)) {
    const k = nodeKey(child);
    if (k && child.nodeType === 1) keyedFrom.set(k, child as Element);
  }

  const toChildren = Array.from(toParent.childNodes);
  const keyedTo = new Set<string>();
  for (const child of toChildren) {
    const k = nodeKey(child);
    if (k) keyedTo.add(k);
  }
  let fromNode: ChildNode | null = fromParent.firstChild;

  for (let i = 0; i < toChildren.length; i++) {
    const toChild = toChildren[i];
    const desiredKey = nodeKey(toChild);

    if (desiredKey && keyedFrom.has(desiredKey)) {
      const matched = keyedFrom.get(desiredKey)!;
      if (matched !== fromNode) {
        fromParent.insertBefore(matched, fromNode);
      } else {
        fromNode = matched.nextSibling;
      }
      morphNode(matched, toChild);
      continue;
    }

    if (!fromNode) {
      fromParent.appendChild(toChild.cloneNode(true));
      continue;
    }

    // If current fromNode has a key that will be matched by a later toChild,
    // insert the new node before it rather than clobbering the keyed node.
    const existingKey = nodeKey(fromNode);
    if (existingKey && existingKey !== desiredKey && keyedTo.has(existingKey)) {
      fromParent.insertBefore(toChild.cloneNode(true), fromNode);
      continue;
    }

    const nextFrom: ChildNode | null = fromNode.nextSibling;
    if (sameNodeType(fromNode, toChild)) {
      morphNode(fromNode, toChild);
    } else {
      fromParent.replaceChild(toChild.cloneNode(true), fromNode);
    }
    fromNode = nextFrom;
  }

  // Remove any leftover trailing nodes
  while (fromNode) {
    const next: ChildNode | null = fromNode.nextSibling;
    fromParent.removeChild(fromNode);
    fromNode = next;
  }

  // Sync <select>.value after options are morphed
  if (typeof HTMLSelectElement !== 'undefined' && fromParent instanceof HTMLSelectElement && toParent instanceof HTMLSelectElement) {
    const selectedOpt = toParent.querySelector('option[selected]') as HTMLOptionElement | null;
    if (selectedOpt && fromParent.value !== selectedOpt.value) {
      fromParent.value = selectedOpt.value;
    }
  }
}

function morphNode(from: Node, to: Node): void {
  if (from.nodeType === 3 && to.nodeType === 3) {
    if (from.nodeValue !== to.nodeValue) {
      from.nodeValue = to.nodeValue;
    }
    return;
  }
  if (from.nodeType === 8 && to.nodeType === 8) {
    if (from.nodeValue !== to.nodeValue) {
      from.nodeValue = to.nodeValue;
    }
    return;
  }
  if (from.nodeType === 1 && to.nodeType === 1) {
    const fromEl = from as Element;
    const toEl = to as Element;
    const revision = toEl.getAttribute('data-rune-memo');
    if (revision !== null && fromEl.id && fromEl.id === toEl.id &&
      fromEl.getAttribute('data-rune-memo') === revision) return;
    syncAttributes(fromEl, toEl);
    // Do not wipe children inside preserved live canvases or active draft textareas
    if (isPreservedCanvas(fromEl)) return;
    if (
      typeof HTMLTextAreaElement !== 'undefined' &&
      fromEl instanceof HTMLTextAreaElement &&
      (fromEl.dataset.preserveDraft === 'true' || isActiveEditable(fromEl))
    ) {
      return;
    }
    morphElementChildren(fromEl, toEl);
  }
}

/**
 * Morphs `root`'s children in place to match `html`, preserving live canvases,
 * focus, scroll positions, and active form input drafts.
 */
export function morphRootHtml(root: HTMLElement, html: string): void {
  if (typeof document === 'undefined') {
    root.innerHTML = html;
    return;
  }
  const tpl = document.createElement('template');
  tpl.innerHTML = html;
  const wrapper = document.createElement(root.tagName.toLowerCase());
  wrapper.appendChild(tpl.content);
  morphElementChildren(root, wrapper);
}
