import { beforeEach, describe, expect, it } from 'vitest';
import { ctx, initContext } from '../src/context';
import { createLogicApp } from '../src/logic';
import { clearExpressionCache } from '../src/expression';
import { configureWebLlm, setWebLlmRootContext, webLlm } from '../src/webllm_host';
import { renderNode } from '../src/rendering';
import type { ActionDefinition, ViewNode } from '../src/types';

const statements = (scope: string | undefined, params: string[], ...lines: string[]): ActionDefinition =>
  ({ params, steps: lines.map(Statement => ({ Statement })), scope });

function setup() {
  let renders = 0;
  const app = createLogicApp(() => { renders++; });
  app.state = { ai: { last: '', progress: 0 }, other: { last: '' }, root_last: '' };
  initContext({
    app, pageTree: { Text: '' }, derivedDefinitions: {}, i18nData: {},
    memorySubscriptions: {}, isRendering: false, helperDefinitions: {},
    actionDefinitions: {
      'ai.start': statements('ai', [], 'webllm.subscribe({"status": "on_status", "progress": "on_progress"})'),
      'ai.on_status': statements('ai', ['s'], 'last = s'),
      'ai.on_progress': statements('ai', ['fraction', 'text'], 'progress = fraction'),
      'other.start': statements('other', [], 'webllm.subscribe({"status": "on_status"})'),
      'other.on_status': statements('other', ['s'], 'last = "other:" + s'),
      bad: statements(undefined, [], 'webllm.subscribe({"nope": "x"})'),
    },
  });
  setWebLlmRootContext(ctx());
  return { app, renders: () => renders };
}

describe('webllm host', () => {
  beforeEach(() => { clearExpressionCache(); configureWebLlm({ model: 'm' }); });

  it('delivers events to the subscribing module scope, never the app root', () => {
    const { app, renders } = setup();
    app.invokeAction('ai.start', []);
    expect(app.state.ai.last).toBe('unsupported');
    expect(app.state.root_last).toBe('');
    expect(ctx().logicOwner).toBeUndefined();
    expect(renders()).toBeGreaterThan(0);
  });

  it('keeps one subscription per module so libraries do not collide', () => {
    const { app } = setup();
    app.invokeAction('ai.start', []);
    app.invokeAction('other.start', []);
    configureWebLlm({ model: 'm' });
    webLlm.subscribe('', {});
    expect(app.state.ai.last).toBe('unsupported');
    expect(app.state.other.last).toBe('other:unsupported');
  });

  it('rejects unknown events', () => {
    const { app } = setup();
    expect(() => app.invokeAction('bad', [])).toThrow('Unknown webllm event');
  });

  it('lets a library component target whichever module alias the page mounted', () => {
    const { app } = setup();
    app.state.kit_ai = { status: 'not_installed' };
    const button = (module: string): ViewNode => ({
      ComponentScope: {
        props: { ai: `{${module}}`, module },
        body: { Element: { tag: 'button', classes: [], id: null, attrs: {}, events: { click: '{module}.install()' }, for_each: null, children: [], text: '{ai.status}' } } as any,
      },
    });
    const html = renderNode(button('kit_ai'), {});
    expect(html).toContain('data-on-click="kit_ai.install()"');
    expect(html).toContain('not_installed');
    expect(renderNode(button('ai'), {})).toContain('data-on-click="ai.install()"');
  });
});
