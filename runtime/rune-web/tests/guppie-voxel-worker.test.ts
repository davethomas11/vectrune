import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { describe, expect, it } from 'vitest';

const source = readFileSync(new URL('../../guppie/web-worker.js', import.meta.url), 'utf8');

describe('Guppie voxel worker state', () => {
  it('accepts nullable world snapshots and rejects non-world values', () => {
    const messages: Array<{ type: string }> = [];
    let world: unknown = null;
    const self = { onmessage: (_event: unknown) => {}, postMessage: (message: { type: string }) => messages.push(message) };
    const runtime = {
      snapshot: () => JSON.stringify({ state: { world } }),
      takeAudio: () => '[]',
      invoke: () => {},
      guppieCollections: () => {},
      guppieFixedArrays: () => {},
    };
    const lifecycle = {
      create: ({ initialize }: { initialize: () => void }) => ({
        start: initialize,
        advance: () => {},
      }),
    };
    runInNewContext(source, { self, __RuneWeb: runtime, GuppieLifecycle: lifecycle });
    self.onmessage({ data: {
      type: 'boot', schema: { world: 'OptionalVoxelWorld' }, collections: [],
      genericCollections: [], sharedCollections: [], fixedArrays: [],
      collectionSchemas: {}, keys: {}, commands: {}, tickRate: 60,
    } });
    expect(messages.at(-1)?.type).toBe('boot');
    world = { width: 8, height: 8, depth: 8, storage: 'chunked', chunks: {} };
    self.onmessage({ data: { type: 'frame', now: 1 } });
    expect(messages.at(-1)?.type).toBe('frame');
    world = [];
    self.onmessage({ data: { type: 'frame', now: 2 } });
    expect(messages.at(-1)?.type).toBe('error');
  });
});
