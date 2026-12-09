import { beforeEach, describe, expect, it } from 'vitest';
import { WebLlm, type WebLlmBackend, type WebLlmEngine } from '../src/webllm';

function memoryStorage(): void {
  const data = new Map<string, string>();
  (globalThis as any).localStorage = {
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
    removeItem: (k: string) => void data.delete(k),
  };
}

function fakeBackend(options: { supported?: boolean; chunks?: string[]; failInstall?: boolean } = {}) {
  const calls = { created: 0, removed: 0, unloaded: 0, interrupted: 0, requests: [] as any[] };
  const engine: WebLlmEngine = {
    chat: { completions: { async create(request) {
      calls.requests.push(request);
      return (async function* () { for (const c of options.chunks ?? ['{"a":', '1}']) yield { choices: [{ delta: { content: c } }] }; })();
    } } },
    interruptGenerate: () => { calls.interrupted++; },
    unload: async () => { calls.unloaded++; },
  };
  const backend: WebLlmBackend = {
    isSupported: () => options.supported ?? true,
    async createEngine(_model, onProgress) {
      calls.created++;
      if (options.failInstall) throw new Error('network down');
      onProgress(0.5, 'half');
      return engine;
    },
    async removeModel() { calls.removed++; },
  };
  return { backend, calls };
}

function harness(options: Parameters<typeof fakeBackend>[0] = {}) {
  const { backend, calls } = fakeBackend(options);
  const events: Array<[string, unknown[]]> = [];
  const llm = new WebLlm(backend);
  llm.configure({ model: 'm', size_mb: 900 });
  const names = { status: 's', progress: 'p', token: 't', done: 'd', error: 'e' } as const;
  llm.subscribe('test', Object.fromEntries(Object.entries(names).map(([key, name]) =>
    [key, (args: unknown[]) => events.push([name, args])])));
  const of = (name: string) => events.filter(([a]) => a === name).map(([, a]) => a);
  return { llm, calls, events, of };
}
describe('WebLlm', () => {
  beforeEach(memoryStorage);

  it('reports unsupported browsers and never creates an engine', async () => {
    const { llm, calls, of } = harness({ supported: false });
    expect(llm.status).toBe('unsupported');
    await llm.install();
    expect(calls.created).toBe(0);
    expect(of('e')[0][0]).toMatch(/WebGPU/);
  });

  it('subscribers get the current status at once and can replace or drop a subscription', async () => {
    const { llm } = harness();
    const seen: string[] = [];
    const off = llm.subscribe('late', { status: a => seen.push(String(a[0])) });
    expect(seen).toEqual(['not_installed']);
    llm.subscribe('late', { status: a => seen.push('replaced:' + a[0]) });
    off();
    await llm.install();
    expect(seen).toEqual(['not_installed', 'replaced:not_installed', 'replaced:downloading', 'replaced:ready']);
  });

  it('starts not installed and does nothing until asked', () => {
    const { llm, calls } = harness();
    expect(llm.status).toBe('not_installed');
    expect(calls.created).toBe(0);
  });

  it('downloads, reports progress and remembers the install', async () => {
    const { llm, of } = harness();
    await llm.install();
    expect(llm.status).toBe('ready');
    expect(of('s').map(a => a[0])).toEqual(['not_installed', 'downloading', 'ready']);
    expect(of('s')[0]).toEqual(['not_installed', 'm', 900, []]);
    expect(of('p')).toEqual([[0.5, 'half']]);
    const again = new WebLlm(fakeBackend().backend);
    again.configure({ model: 'm' });
    expect(again.status).toBe('installed');
  });

  it('streams tokens and sends a JSON schema constraint', async () => {
    const { llm, calls, of } = harness();
    await llm.generate('make a pad', { system: 'sys', schema: { type: 'object' }, max_tokens: 64 });
    expect(of('t')).toEqual([['{"a":', '{"a":'], ['1}', '{"a":1}']]);
    expect(of('d')).toEqual([['{"a":1}']]);
    expect(calls.requests[0].messages).toEqual([{ role: 'system', content: 'sys' }, { role: 'user', content: 'make a pad' }]);
    expect(calls.requests[0].response_format).toEqual({ type: 'json_object', schema: '{"type":"object"}' });
    expect(calls.requests[0].max_tokens).toBe(64);
    expect(llm.status).toBe('ready');
  });

  it('reports install failures and allows a retry', async () => {
    const { llm, of } = harness({ failInstall: true });
    await llm.install();
    expect(llm.status).toBe('error');
    expect(of('e')).toEqual([['network down']]);
    await llm.generate('x');
    expect(of('d')).toEqual([]);
  });

  it('rejects an invalid schema string as an error', async () => {
    const { llm, of } = harness();
    await llm.generate('x', { schema: '{nope' });
    expect(llm.status).toBe('error');
    expect(of('e').length).toBe(1);
  });

  it('cancel stops delivery and interrupts the engine', async () => {
    const { llm, calls, of } = harness();
    await llm.install();
    const run = llm.generate('x');
    llm.cancel();
    await run;
    expect(calls.interrupted).toBe(1);
    expect(of('d')).toEqual([]);
    expect(llm.status).toBe('ready');
  });

  it('remove unloads, deletes the cache and clears the install flag', async () => {
    const { llm, calls } = harness();
    await llm.install();
    await llm.remove();
    expect(calls).toMatchObject({ unloaded: 1, removed: 1 });
    expect(llm.status).toBe('not_installed');
    const again = new WebLlm(fakeBackend().backend);
    again.configure({ model: 'm' });
    expect(again.status).toBe('not_installed');
  });

  it('sends tokens, results and generation errors only to the subscriber that asked', async () => {
    const { llm } = harness();
    const seen = { a: [] as string[], b: [] as string[] };
    llm.subscribe('a', { token: x => seen.a.push('token:' + x[0]), done: () => seen.a.push('done'), status: x => seen.a.push('s:' + x[0]) });
    llm.subscribe('b', { token: x => seen.b.push('token:' + x[0]), done: () => seen.b.push('done'), status: x => seen.b.push('s:' + x[0]) });
    await llm.generate('x', {}, 'a');
    expect(seen.a).toContain('done');
    expect(seen.a.filter(e => e.startsWith('token:'))).toHaveLength(2);
    expect(seen.b.some(e => e === 'done' || e.startsWith('token:'))).toBe(false);
    expect(seen.b).toContain('s:ready');
  });

  it('tracks multiple installed models, switches models, and removes a specific model', async () => {
    const { llm, calls } = harness();
    await llm.install('model-a');
    await llm.install('model-b');
    expect(llm.model).toBe('model-b');
    expect(llm.installedModels).toEqual(['model-a', 'model-b']);
    expect(calls.unloaded).toBe(1);

    await llm.remove('model-a');
    expect(llm.model).toBe('model-b');
    expect(llm.status).toBe('ready');
    expect(llm.installedModels).toEqual(['model-b']);
  });

  it('forwards multi-turn chat history when options.messages is provided', async () => {
    const { llm, calls } = harness({ chunks: ['Hello!'] });
    await llm.generate('', {
      system: 'Be concise.',
      messages: [
        { role: 'user', content: 'Hi' },
        { role: 'assistant', content: 'Hello' },
        { role: 'user', content: 'How are you?' },
      ],
    });
    expect(calls.requests[0].messages).toEqual([
      { role: 'system', content: 'Be concise.' },
      { role: 'user', content: 'Hi' },
      { role: 'assistant', content: 'Hello' },
      { role: 'user', content: 'How are you?' },
    ]);
    expect(calls.requests[0].response_format).toBeUndefined();
  });
});
