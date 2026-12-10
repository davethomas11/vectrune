import { describe, it, expect, vi, afterEach } from 'vitest';
import { initContext } from '../src/context';
import { createLogicApp } from '../src/logic';
import { PartitionManager, type CompiledPartial } from '../src/partitions';
import { evaluateExpression } from '../src/expression';
import { executeSteps } from '../src/statement';
import { buildScope } from '../src/scope';

function setupPartitionApp(
  manifest: Record<string, { name: string; url: string; label?: string }>,
  initialState: Record<string, unknown> = {},
  actions: Record<string, { params: string[]; steps: { Statement?: string }[] }> = {},
) {
  const renders: number[] = [];
  const app = createLogicApp(() => {
    renders.push(Date.now());
  });
  app.state = { ...initialState };
  const pm = new PartitionManager(manifest);
  initContext({
    pageTree: { Text: '' },
    derivedDefinitions: {},
    computedDefinitions: [],
    watcherDefinitions: [],
    helperDefinitions: {},
    actionDefinitions: { ...actions },
    i18nData: {},
    app,
    isRendering: false,
    memorySubscriptions: {},
    loadedChunks: {},
    loadingChunks: {},
    partitionManager: pm,
  });
  return { app, pm, renders };
}

describe('Document Partitions & Partials runtime', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    delete (globalThis as any).__RuneLoadPartition;
  });

  it('transitions unloaded -> loading -> loaded -> unloaded via fetch with loading screen support', async () => {
    let resolveFetch!: (val: unknown) => void;
    const fetchPromise = new Promise((resolve) => {
      resolveFetch = resolve;
    });
    vi.stubGlobal(
      'fetch',
      vi.fn(() =>
        fetchPromise.then((body) => ({
          ok: true,
          status: 200,
          json: () => Promise.resolve(body),
        })),
      ),
    );

    const { app, pm } = setupPartitionApp(
      { hive: { name: 'hive', url: '/partials/hive.json', label: 'Chapter 1: The Hive' } },
      { mode: 'field', coreScore: 10 },
      {
        begin_load: {
          params: [],
          steps: [
            { Statement: 'mode = "loading"' },
            { Statement: 'partition.load("hive", "on_ready", "on_err")' },
          ],
        },
        on_ready: {
          params: ['part'],
          steps: [{ Statement: 'mode = "hive"' }, { Statement: 'call hive_greet' }],
        },
        on_err: {
          params: ['part', 'msg'],
          steps: [{ Statement: 'mode = "error"' }],
        },
        leave_hive: {
          params: [],
          steps: [{ Statement: 'partition.unload("hive")' }, { Statement: 'mode = "field"' }],
        },
      },
    );

    expect(evaluateExpression('partition.loaded("hive")', buildScope({}))).toBe(false);
    expect(evaluateExpression('partition.status("hive")', buildScope({}))).toBe('unloaded');
    expect(evaluateExpression('partition.label("hive")', buildScope({}))).toBe('Chapter 1: The Hive');

    // Start async load — should immediately enter loading state so app can render loading screen
    app.invokeAction('begin_load', []);
    expect(app.state.mode).toBe('loading');
    expect(evaluateExpression('partition.loading("hive")', buildScope({}))).toBe(true);
    expect(evaluateExpression('partition.status("hive")', buildScope({}))).toBe('loading');

    // Resolve partial JSON
    const partial: CompiledPartial = {
      name: 'hive',
      label: 'Chapter 1: The Hive',
      state: { hiveTemp: 42, coreScore: 999 }, // coreScore already exists, should NOT overwrite
      actions: {
        hive_greet: {
          params: [],
          steps: [{ Statement: 'hiveTemp = 77' }],
        },
      },
      sprites: { bee_lion: { type: 'svg', width: 64, height: 64, origin: [32, 32], defs: {}, shapes: [] } },
    };
    const loadedAssets: string[] = [];
    const unloadedAssets: string[] = [];
    pm.setHooks({
      onLoad: (_n, p) => loadedAssets.push(...Object.keys(p.sprites || {})),
      onUnload: (_n, owned) => unloadedAssets.push(...owned.sprites),
    });

    resolveFetch(partial);
    await new Promise((r) => setTimeout(r, 10));

    expect(evaluateExpression('partition.loaded("hive")', buildScope({}))).toBe(true);
    expect(evaluateExpression('partition.active()', buildScope({}))).toEqual(['hive']);
    expect(app.state.mode).toBe('hive');
    expect(app.state.hiveTemp).toBe(77);
    expect(app.state.coreScore).toBe(10); // Core state preserved
    expect(loadedAssets).toEqual(['bee_lion']);

    // Unload partition — cleans up partition-owned state, actions, and sprites
    app.invokeAction('leave_hive', []);
    expect(evaluateExpression('partition.loaded("hive")', buildScope({}))).toBe(false);
    expect(evaluateExpression('partition.status("hive")', buildScope({}))).toBe('unloaded');
    expect(app.state.hiveTemp).toBeUndefined();
    expect(app.state.coreScore).toBe(10);
    expect(unloadedAssets).toEqual(['bee_lion']);
  });

  it('invokes onError callback when partial fetch fails', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(() => Promise.resolve({ ok: false, status: 404 })),
    );

    const { app } = setupPartitionApp(
      { missing: { name: 'missing', url: '/partials/missing.json' } },
      { errMsg: '' },
      {
        on_fail: {
          params: ['part', 'msg'],
          steps: [{ Statement: 'errMsg = msg' }],
        },
      },
    );

    executeSteps([{ Statement: 'partition.load("missing", "on_ok", "on_fail")' }], {});
    await new Promise((r) => setTimeout(r, 10));

    expect(evaluateExpression('partition.status("missing")', buildScope({}))).toBe('error');
    expect(String(app.state.errMsg)).toContain('404');
  });
});
