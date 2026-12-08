import { describe, it, expect, beforeEach, vi } from 'vitest';
import { renderNode, renderElement } from '../src/rendering';
import { initContext } from '../src/context';
import type { RuneApp, ViewNode } from '../src/types';
import { escapeHtml } from '../src/utils';

function setupTestContext(state: Record<string, unknown> = {}) {
  const app: RuneApp = {
    state: { ...state },
    derived: {},
    computeDerived: () => {},
    render: () => {},
    invokeAction: () => {},
  };
  initContext({
    pageTree: { Text: '' },
    derivedDefinitions: {},
    helperDefinitions: {},
    actionDefinitions: {},
    i18nData: {},
    app,
    isRendering: false,
    memorySubscriptions: {},
  });
  return app;
}

describe('renderNode', () => {
  beforeEach(() => {
    setupTestContext({ 
      user: 'Dave', 
      items: [1, 2],
      show: true 
    });
  });

  it('renders Text nodes with interpolation', () => {
    const node: ViewNode = { Text: 'Hello {user}' };
    expect(renderNode(node, {})).toBe('Hello Dave');
  });

  it('renders Comment nodes', () => {
    const node: ViewNode = { Comment: 'this is a comment' };
    expect(renderNode(node, {})).toBe('<!--this is a comment-->');
  });

  it('renders Conditional nodes when true', () => {
    const node: ViewNode = {
      Conditional: {
        condition: 'show == true',
        body: [{ Text: 'Visible' }]
      }
    };
    expect(renderNode(node, {})).toBe('Visible');
  });

  it('does not render Conditional nodes when false', () => {
    const node: ViewNode = {
      Conditional: {
        condition: 'show == false',
        body: [{ Text: 'Visible' }]
      }
    };
    expect(renderNode(node, {})).toBe('');
  });

  it('renders Loop nodes', () => {
    const node: ViewNode = {
      Loop: {
        item_name: 'item',
        index_name: 'i',
        collection: 'items',
        body: [{ Text: 'Item {i}: {item}, ' }]
      }
    };
    expect(renderNode(node, {})).toBe('Item 0: 1, Item 1: 2, ');
  });

  it('renders ComponentScope nodes with props', () => {
    const node: ViewNode = {
      ComponentScope: {
        props: { localName: '{user}' },
        body: { Text: 'Component {localName}' }
      }
    };
    expect(renderNode(node, {})).toBe('Component Dave');
  });

  it('preserves source through nested component props', () => {
    const source = '#!RUNE\n\n# user\'s code, literal \\n and \\t\nview:\n    h1 "Count: {count}"\n';
    const node: ViewNode = {
      ComponentScope: {
        props: { source: JSON.stringify(source.replaceAll('{', '\uE000').replaceAll('}', '\uE001')) },
        body: { ComponentScope: {
          props: { code: '{source}' },
          body: { Text: '{code}' },
        } },
      },
    };
    expect(renderNode(node, {})).toBe(escapeHtml(source));
  });
});

describe('renderElement', () => {
  beforeEach(() => {
    setupTestContext({ count: 5 });
  });

  it('memoizes keyed subtrees until their declared revision changes', () => {
    const app = setupTestContext({ revision: 1, title: 'First' });
    const element = {
      tag: 'section', classes: [], id: 'keyed', events: {}, for_each: null,
      attrs: { memo: '{revision}' }, text: null, children: [{ Text: '{title}' }],
    };
    expect(renderElement(element, {})).toBe('<section id="keyed" data-rune-memo="1">First</section>');
    app.state.title = 'Second';
    expect(renderElement(element, {})).toContain('>First<');
    app.state.revision = 2;
    expect(renderElement(element, {})).toBe('<section id="keyed" data-rune-memo="2">Second</section>');
    setupTestContext({ revision: 2, title: 'Other app' });
    expect(renderElement(element, {})).toContain('>Other app<');
  });

  it('prefixes hosted URLs while keeping displayed source literal', () => {
    vi.stubGlobal('document', { querySelector: () => ({ getAttribute: () => '/guide/' }) });
    try {
      const source = 'img src="/assets/example.png"\n';
      const html = renderElement({
        tag: 'a', classes: [], id: null, events: {}, for_each: null,
        attrs: { href: '/fr/studio', src: '/assets/example.png' },
        text: '{source}', children: [],
      }, { source });
      expect(html).toContain('href="/guide/fr/studio"');
      expect(html).toContain('src="/guide/assets/example.png"');
      expect(html).toContain(escapeHtml(source));
    } finally { vi.unstubAllGlobals(); }
  });

  it('renders rune-text as escaped data without interpreting its braces or backslashes', () => {
    const payload = '{"name":"{count}","html":"<b>literal</b>","escaped":"\\n"}';
    const el = {
      tag: 'pre', classes: [], id: null, events: {}, for_each: null,
      attrs: { 'rune-text': 'event.payload' }, text: null, children: [],
    };
    expect(renderElement(el, { event: { payload } })).toBe('<pre>' + escapeHtml(payload) + '</pre>');
  });

  it('renders basic element', () => {
    const el = {
      tag: 'div',
      classes: [],
      id: null,
      attrs: {},
      events: {},
      text: null,
      for_each: null,
      children: []
    };
    expect(renderElement(el, {})).toBe('<div></div>');
  });

  it('renders element with id and classes', () => {
    const el = {
      tag: 'span',
      classes: ['btn', 'btn-{count}'],
      id: 'span-{count}',
      attrs: {},
      events: {},
      text: null,
      for_each: null,
      children: []
    };
    expect(renderElement(el, {})).toBe('<span id="span-5" class="btn btn-5"></span>');
  });

  it('renders boolean attributes correctly', () => {
    const el = {
      tag: 'input',
      classes: [],
      id: null,
      attrs: {
        disabled: 'true',
        checked: 'false', // Should be omitted
        type: 'text'
      },
      events: {},
      text: null,
      for_each: null,
      children: []
    };
    expect(renderElement(el, {})).toBe('<input disabled="true" type="text"></input>');
  });

  it('renders events as data-on-* attributes', () => {
    const el = {
      tag: 'button',
      classes: [],
      id: null,
      attrs: {},
      events: { click: 'increment({count})' },
      text: 'Click me',
      for_each: null,
      children: []
    };
    expect(renderElement(el, {})).toBe('<button data-on-click="increment(5)">Click me</button>');
  });
});
