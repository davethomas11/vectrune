import { describe, expect, it } from 'vitest';
import { evaluateCoreExpression, parseCoreExpression } from '../src/core_expression';
import { parseRuneSource } from '../src/rune_parse';
import { formatRuneSource } from '../src/rune_fmt';
import { StateHistory } from '../src/history';
import { morphElementChildren } from '../src/morph';
import { renderNode } from '../src/rendering';
import { initContext } from '../src/context';
import { createLogicApp } from '../src/logic';
import { run as runVect } from '../src/vect';

describe('Core Rune-Web & Vect parity features', () => {
  it('supports object spread, array spread, and array.push in core_expression', () => {
    const ev = (s: string, scope: Record<string, any> = {}) =>
      evaluateCoreExpression(parseCoreExpression(s), scope);

    expect(ev('{ ...base, color: "c", z: 5 }', { base: { x: 1, color: 'a' } })).toEqual({
      x: 1,
      color: 'c',
      z: 5,
    });
    expect(ev('[0, ...xs, 4]', { xs: [1, 2, 3] })).toEqual([0, 1, 2, 3, 4]);
    const list = [10];
    expect(ev('list.push(20)', { list })).toBe(2);
    expect(list).toEqual([10, 20]);
  });

  it('parses formatted multi-line Rune documents via rune.parse', () => {
    const src = formatRuneSource(
      '@Palette/hero\ncolors = {"a":"#112233","b":"#445566","c":"#778899","d":"#aabbcc","e":"#ddeeff","f":"#00e5ff"}\n\n' +
        '@Model/hero\npalette = hero\nunit = 0.125\nblocks:\n    {"from":[0,0,0],"size":[2,2,2],"color":"a"}\n\n' +
        '@Logic/hero_anim\nstate:\n    anim_mode = "pingpong"\n    anim_frames = [{"model":"hero","label":"Idle","x":0,"y":0,"z":0,"angle":0,"pitch":0,"scale":1,"dissolve":0}]\n',
      60,
    );
    const parsed = parseRuneSource(src);
    expect(parsed.sections).toHaveLength(3);
    expect(parsed.sections[0].kind).toBe('Palette');
    expect(parsed.sections[0].name).toBe('hero');
    expect((parsed.sections[0].kv.colors as Record<string, string>).f).toBe('#00e5ff');
    expect(parsed.sections[1].kind).toBe('Model');
    expect(parsed.sections[1].kv.unit).toBe(0.125);
    expect((parsed.sections[1].series.blocks[0] as any).color).toBe('a');
    expect(parsed.sections[2].kind).toBe('Logic');
    expect(Array.isArray(parsed.sections[2].series.state)).toBe(true);

    // Also callable via core expression `rune.parse(src)`
    const viaExpr = evaluateCoreExpression(parseCoreExpression('rune.parse(src)'), { src }) as any;
    expect(viaExpr.sections[0].name).toBe('hero');
  });

  it('tracks undo/redo snapshots with StateHistory', () => {
    const h = new StateHistory();
    const state: Record<string, unknown> = { count: 1, items: ['a'] };
    expect(h.can_undo).toBe(false);
    h.checkpoint(state, ['count', 'items']);
    state.count = 2;
    (state.items as string[]).push('b');
    expect(h.can_undo).toBe(true);
    expect(h.undo(state)).toBe(true);
    expect(state).toEqual({ count: 1, items: ['a'] });
    expect(h.can_redo).toBe(true);
    expect(h.redo(state)).toBe(true);
    expect(state).toEqual({ count: 2, items: ['a', 'b'] });
    h.clear();
    expect(h.can_undo).toBe(false);
    expect(h.can_redo).toBe(false);
  });

  it('morphs DOM in place while preserving live Pixel-3D canvases and element identity', () => {
    class MockNode {
      nodeType: number;
      nodeValue: string | null = null;
      parentNode: MockEl | null = null;
      constructor(type: number, value: string | null = null) { this.nodeType = type; this.nodeValue = value; }
      get nextSibling(): MockNode | null {
        if (!this.parentNode) return null;
        const idx = this.parentNode.childNodes.indexOf(this);
        return idx >= 0 && idx + 1 < this.parentNode.childNodes.length ? this.parentNode.childNodes[idx + 1] : null;
      }
      cloneNode(): MockNode { return new MockNode(this.nodeType, this.nodeValue); }
    }
    class MockEl extends MockNode {
      tagName: string;
      attrs = new Map<string, string>();
      childNodes: MockNode[] = [];
      constructor(tag: string, attrs: Record<string, string> = {}, children: MockNode[] = []) {
        super(1, null);
        this.tagName = tag.toUpperCase();
        for (const [k, v] of Object.entries(attrs)) this.attrs.set(k, v);
        for (const c of children) this.appendChild(c);
      }
      get firstChild() { return this.childNodes[0] ?? null; }
      getAttribute(k: string) { return this.attrs.has(k) ? this.attrs.get(k)! : null; }
      setAttribute(k: string, v: string) { this.attrs.set(k, v); }
      removeAttribute(k: string) { this.attrs.delete(k); }
      hasAttribute(k: string) { return this.attrs.has(k); }
      getAttributeNames() { return Array.from(this.attrs.keys()); }
      appendChild(n: MockNode) { n.parentNode = this; this.childNodes.push(n); return n; }
      insertBefore(n: MockNode, ref: MockNode | null) {
        if (n.parentNode) n.parentNode.removeChild(n);
        n.parentNode = this;
        const idx = ref ? this.childNodes.indexOf(ref) : -1;
        if (idx < 0) this.childNodes.push(n);
        else this.childNodes.splice(idx, 0, n);
        return n;
      }
      removeChild(n: MockNode) {
        const idx = this.childNodes.indexOf(n);
        if (idx >= 0) this.childNodes.splice(idx, 1);
        n.parentNode = null;
        return n;
      }
      replaceChild(n: MockNode, old: MockNode) {
        const idx = this.childNodes.indexOf(old);
        if (idx >= 0) { old.parentNode = null; n.parentNode = this; this.childNodes[idx] = n; }
        return old;
      }
      cloneNode() {
        return new MockEl(this.tagName, Object.fromEntries(this.attrs), this.childNodes.map(c => c.cloneNode()));
      }
    }

    const origBtn = new MockEl('button', { id: 'play-btn', class: 'idle' }, [new MockNode(3, 'Play')]);
    const origCanvas = new MockEl('canvas', { 'data-pixel3d-view': 'main', width: '1280', height: '800' });
    const fromRoot = new MockEl('div', {}, [origBtn, origCanvas]);

    const nextBtn = new MockEl('button', { id: 'play-btn', class: 'active' }, [new MockNode(3, 'Pause')]);
    const nextCanvas = new MockEl('canvas', { 'data-pixel3d-view': 'main' });
    const toRoot = new MockEl('div', {}, [nextBtn, nextCanvas]);

    morphElementChildren(fromRoot as unknown as Element, toRoot as unknown as Element);

    expect(fromRoot.childNodes[0]).toBe(origBtn);
    expect(origBtn.getAttribute('class')).toBe('active');
    expect(origBtn.childNodes[0].nodeValue).toBe('Pause');
    expect(fromRoot.childNodes[1]).toBe(origCanvas);
    expect(origCanvas.getAttribute('width')).toBe('1280');

    // External enhancement scripts may attach dynamic `id` attributes (e.g. ARIA tab/panel IDs).
    // Morphing against unkeyed template HTML must preserve those nodes in place rather than
    // cloning and detaching live children such as embedded game iframes.
    const origIframe = new MockEl('iframe', { class: 'example-preview', src: '/assets/games/test/index.html' });
    const origPanel = new MockEl('div', { class: 'example-game-panel', id: 'game-example-1-panel-0' }, [origIframe]);
    const fromEmbed = new MockEl('section', { class: 'web-example' }, [origPanel]);

    const nextIframe = new MockEl('iframe', { class: 'example-preview', src: '/assets/games/test/index.html' });
    const nextPanel = new MockEl('div', { class: 'example-game-panel' }, [nextIframe]);
    const toEmbed = new MockEl('section', { class: 'web-example' }, [nextPanel]);

    morphElementChildren(fromEmbed as unknown as Element, toEmbed as unknown as Element);

    expect(fromEmbed.childNodes[0]).toBe(origPanel);
    expect(origPanel.childNodes[0]).toBe(origIframe);
  });

  it('evaluates else if / else in actions and views, computed chains, watchers, and history statements', () => {
    const app = createLogicApp(() => {});
    const history = new StateHistory();
    initContext({
      pageTree: {
        Conditional: {
          condition: 'score >= 10',
          body: [{ Text: 'Gold' }],
          else_branches: [{ condition: 'score >= 5', body: [{ Text: 'Silver' }] }],
          else_body: [{ Text: 'Bronze' }],
        },
      },
      derivedDefinitions: {},
      computedDefinitions: [
        { name: 'doubled', expression: 'score * 2' },
        { name: 'label', expression: '"Score: " + doubled' },
        { name: 'can_undo', expression: 'history.can_undo' },
      ],
      watcherDefinitions: [
        {
          targets: ['score'],
          steps: [{ Statement: 'watch_hits = watch_hits + 1' }],
        },
      ],
      helperDefinitions: {},
      actionDefinitions: {
        bump: {
          params: ['n'],
          steps: [
            { Statement: 'history.checkpoint(["score"])' },
            {
              Conditional: {
                condition: 'n > 5',
                steps: [{ Statement: 'score = score + 10' }],
                else_branches: [{ condition: 'n > 0', steps: [{ Statement: 'score = score + n' }] }],
                else_steps: [{ Statement: 'score = 0' }],
              },
            },
          ],
        },
        undoScore: {
          params: [],
          steps: [{ Statement: 'history.undo()' }],
        },
      },
      i18nData: {},
      app,
      history,
      isRendering: false,
      memorySubscriptions: {},
      loadedChunks: {},
      loadingChunks: {},
    });
    app.state = { score: 2, watch_hits: 0 };
    app.computeDerived();

    expect(renderNode({
      Conditional: {
        condition: 'score >= 10',
        body: [{ Text: 'Gold' }],
        else_branches: [{ condition: 'score >= 5', body: [{ Text: 'Silver' }] }],
        else_body: [{ Text: 'Bronze' }],
      },
    }, {})).toBe('Bronze');
    expect(app.derived.doubled).toBe(4);
    expect(app.derived.label).toBe('Score: 4');
    expect(app.derived.can_undo).toBe(false);

    app.invokeAction('bump', [4]);
    expect(app.state.score).toBe(6);
    expect(app.state.watch_hits).toBe(1);
    expect(app.derived.label).toBe('Score: 12');
    expect(app.derived.can_undo).toBe(true);
    expect(renderNode({
      Conditional: {
        condition: 'score >= 10',
        body: [{ Text: 'Gold' }],
        else_branches: [{ condition: 'score >= 5', body: [{ Text: 'Silver' }] }],
        else_body: [{ Text: 'Bronze' }],
      },
    }, {})).toBe('Silver');

    app.invokeAction('undoScore', []);
    expect(app.state.score).toBe(2);
    expect(app.state.watch_hits).toBe(2);
  });

  it('executes Match statements and rune.parse/rune.format inside Vect scripts', () => {
    const out: string[] = [];
    runVect(
      {
        statements: [
          { Expression: { line_no: 1, source: 'kind = "ramp"' } },
          {
            Match: {
              line_no: 2,
              expression: 'kind',
              cases: [
                { pattern: '"box", "ramp"', body: [{ Print: { line_no: 3, text: 'angular' } }] },
                { pattern: 'else', body: [{ Print: { line_no: 4, text: 'round' } }] },
              ],
            },
          },
          { Expression: { line_no: 5, source: 'doc = rune.parse("@Palette/p\\ncolors = {\\"a\\":\\"#ff0000\\"}")' } },
          { Print: { line_no: 6, text: '{doc.sections[0].name}:{doc.sections[0].kv.colors.a}' } },
        ],
      },
      { print: s => out.push(s), read: () => '', write: () => {} },
    );
    expect(out).toEqual(['angular', 'p:#ff0000']);
  });
});
