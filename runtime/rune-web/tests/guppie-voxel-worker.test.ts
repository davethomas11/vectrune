import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { describe, expect, it, vi } from 'vitest';
import { guardGuppieSounds, mock, playSound } from '../src/testing/host';

const source = readFileSync(new URL('../../guppie/web-worker.js', import.meta.url), 'utf8');

const validation = {
  omittedEmptyArrays: [], recordFields: {}, fixedArrayLengths: {}, nestedStringArrays: [],
  nestedRecordArrays: {}, nestedRecordSources: {}, recordModelArrays: [], mapTypes: {},
};

describe('Guppie voxel worker state', () => {
  it('passes inferred model reference fields to the worker runtime', () => {
    const self = { onmessage: (_event: unknown) => {}, postMessage: () => {} };
    const register = vi.fn();
    const runtime = {
      snapshot: () => JSON.stringify({ state: {} }), takeAudio: () => '[]', invoke: () => {},
      guppieCollections: () => {}, guppieFixedArrays: () => {}, guppieSoundAssets: () => {},
      guppieImplicitScalars: () => {}, guppieImplicitNumbers: () => {}, guppieModelReferenceArrays: register,
    };
    const lifecycle = { create: ({ initialize }: { initialize: () => void }) => ({ start: initialize }) };
    runInNewContext(source, { self, __RuneWeb: runtime, GuppieLifecycle: lifecycle });
    self.onmessage({ data: {
      type: 'boot', validation, schema: {}, collections: [], genericCollections: [], sharedCollections: [],
      modelReferenceArrays: { build: { pieces: ['base'] } }, fixedArrays: [], collectionSchemas: {}, keys: {}, commands: {}, tickRate: 60,
    } });
    expect(register).toHaveBeenCalledWith({ build: { pieces: ['base'] } });
  });

  it('validates computed sound names before completing a worker action', () => {
    const messages: Array<{ type: string; message?: string }> = [];
    const self = { onmessage: (_event: unknown) => {}, postMessage: (message: { type: string; message?: string }) => messages.push(message) };
    const runtime = {
      snapshot: () => JSON.stringify({ state: {} }), takeAudio: () => '[]',
      invoke: () => playSound('missing'), guppieCollections: () => {},
      guppieFixedArrays: () => {}, guppieSoundAssets: guardGuppieSounds,
      guppieImplicitScalars: () => {}, guppieImplicitNumbers: () => {}, guppieModelReferenceArrays: () => {},
    };
    const lifecycle = { create: ({ initialize }: { initialize: () => void }) => ({ start: initialize }) };
    mock.audio.length = 0;
    runInNewContext(source, { self, __RuneWeb: runtime, GuppieLifecycle: lifecycle });
    self.onmessage({ data: {
      type: 'boot', validation, schema: {}, collections: [], genericCollections: [], sharedCollections: [],
      soundNames: ['beep'], fixedArrays: [], collectionSchemas: {}, keys: {}, commands: {}, tickRate: 60,
    } });
    expect(messages.at(-1)?.type).toBe('error');
    expect(messages.at(-1)?.message).toContain('unknown sound asset missing');
    expect(mock.audio).toEqual([]);
    playSound(' BEEP ');
    expect(mock.audio[0].args[0]).toBe('beep');
    mock.audio.length = 0;
  });

  it('forwards music arguments and tempo through the worker and browser dispatcher', () => {
    const audio = [
      { operation: 'music.play', args: ['theme', 4, 0.45] },
      { operation: 'music.tempo', args: [150] },
    ];
    const messages: Array<{ type: string; audio?: typeof audio }> = [];
    const self = { onmessage: (_event: unknown) => {}, postMessage: (message: { type: string; audio?: typeof audio }) => messages.push(message) };
    const runtime = {
      snapshot: () => JSON.stringify({ state: {} }), takeAudio: () => JSON.stringify(audio),
      invoke: () => {}, guppieCollections: () => {}, guppieFixedArrays: () => {}, guppieSoundAssets: () => {}, guppieImplicitScalars: () => {}, guppieImplicitNumbers: () => {}, guppieModelReferenceArrays: () => {},
    };
    const lifecycle = { create: ({ initialize }: { initialize: () => void }) => ({ start: initialize }) };
    runInNewContext(source, { self, __RuneWeb: runtime, GuppieLifecycle: lifecycle });
    self.onmessage({ data: {
      type: 'boot', validation, schema: {}, collections: [], genericCollections: [], sharedCollections: [],
      fixedArrays: [], collectionSchemas: {}, keys: {}, commands: {}, tickRate: 60,
    } });
    expect(messages.at(-1)?.audio).toEqual(audio);

    const web = readFileSync(new URL('../../guppie/web.js', import.meta.url), 'utf8');
    const dispatcher = web.slice(web.indexOf('function audioEvents('), web.indexOf('\nasync function start()'));
    const host = { playMusic: vi.fn(), setMusicTempo: vi.fn() };
    const dispatch = runInNewContext(`let musicPlaying = false; ${dispatcher}; audioEvents`, {
      __RuneGuppieAudio: host, active: () => true,
    });
    dispatch(messages.at(-1)?.audio);
    expect(host.playMusic).toHaveBeenCalledWith('theme', 4, 0.45);
    expect(host.setMusicTempo).toHaveBeenCalledWith(150);
  });

  it('accepts absent implicit numbers and validates them after assignment', () => {
    const messages: Array<{ type: string }> = [];
    let state: Record<string, unknown> = {};
    const self = { onmessage: (_event: unknown) => {}, postMessage: (message: { type: string }) => messages.push(message) };
    const runtime = {
      snapshot: vi.fn(() => JSON.stringify({ state })),
      takeAudio: () => '[]',
      invoke: () => {},
      guppieCollections: () => {},
      guppieFixedArrays: () => {},
      guppieSoundAssets: () => {},
      guppieImplicitScalars: () => {}, guppieImplicitNumbers: () => {},
      guppieModelReferenceArrays: () => {},
    };
    const lifecycle = {
      create: ({ initialize }: { initialize: () => void }) => ({ start: initialize, setExternalInputs: () => {}, advance: (now: number) => now === 0 ? 0 : 1 }),
    };
    runInNewContext(source, { self, __RuneWeb: runtime, GuppieLifecycle: lifecycle });
    self.onmessage({ data: {
      type: 'boot', validation, schema: { counter: 'OptionalNumber' }, implicitNumbers: ['counter'],
      collections: [], genericCollections: [], sharedCollections: [], fixedArrays: [],
      collectionSchemas: {}, keys: {}, commands: {}, tickRate: 60,
    } });
    expect(messages.at(-1)?.type).toBe('boot');
    const calls = runtime.snapshot.mock.calls.length;
    self.onmessage({ data: { type: 'input', values: {} } });
    self.onmessage({ data: { type: 'frame', now: 0 } });
    expect(messages).toHaveLength(2);
    expect(messages.at(-1)).toEqual({ type: 'frame', unchanged: true });
    expect(runtime.snapshot).toHaveBeenCalledTimes(calls);
    state = { counter: 30 };
    self.onmessage({ data: { type: 'frame', now: 1 } });
    expect(messages.at(-1)?.type).toBe('frame');
    state = { counter: null };
    self.onmessage({ data: { type: 'frame', now: 2 } });
    expect(messages.at(-1)?.type).toBe('error');
  });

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
      guppieSoundAssets: () => {},
      guppieImplicitScalars: () => {}, guppieImplicitNumbers: () => {},
      guppieModelReferenceArrays: () => {},
    };
    const lifecycle = {
      create: ({ initialize }: { initialize: () => void }) => ({
        start: initialize,
        advance: () => {},
      }),
    };
    runInNewContext(source, { self, __RuneWeb: runtime, GuppieLifecycle: lifecycle });
    self.onmessage({ data: {
      type: 'boot', validation, schema: { world: 'OptionalVoxelWorld' }, collections: [],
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
