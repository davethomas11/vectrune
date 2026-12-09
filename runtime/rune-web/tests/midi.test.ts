import { describe, expect, it } from 'vitest';
import { MidiController, type MidiAccessLike, type MidiBackend, type MidiInputLike } from '../src/midi';

function fakeMidiBackend(options: { supported?: boolean; fail?: boolean } = {}) {
  const inputA: MidiInputLike = { id: 'in-a', name: 'MPK Mini', manufacturer: 'Akai', state: 'connected', onmidimessage: null };
  const inputB: MidiInputLike = { id: 'in-b', name: 'Keystep', manufacturer: 'Arturia', state: 'connected', onmidimessage: null };
  const inputs = [inputA, inputB];
  const access: MidiAccessLike = {
    inputs: { values: () => inputs[Symbol.iterator]() },
    onstatechange: null,
  };
  const backend: MidiBackend = {
    isSupported: () => options.supported ?? true,
    async requestAccess() {
      if (options.fail) throw new Error('permission denied');
      return access;
    },
  };
  return { backend, access, inputA, inputB, inputs };
}

describe('MidiController', () => {
  it('reports unsupported browsers without requesting access', async () => {
    const { backend } = fakeMidiBackend({ supported: false });
    const events: Array<[string, unknown[]]> = [];
    const midi = new MidiController(backend);
    midi.configure(null);
    midi.subscribe('test', { status: a => events.push(['s', a]), error: a => events.push(['e', a]) });
    expect(midi.status).toBe('unsupported');
    await midi.connect();
    expect(events.some(([k, a]) => k === 'e' && String(a[0]).includes('Web MIDI'))).toBe(true);
  });

  it('connects, decodes note_on, note_off, cc, and pitch_bend, and respects device selection', async () => {
    const { backend, inputA, inputB } = fakeMidiBackend();
    const events: Array<[string, unknown[]]> = [];
    const midi = new MidiController(backend);
    midi.configure({ channel: 'all' });
    midi.subscribe('test', {
      status: a => events.push(['status', a]),
      note_on: a => events.push(['note_on', a]),
      note_off: a => events.push(['note_off', a]),
      cc: a => events.push(['cc', a]),
      pitch_bend: a => events.push(['pitch_bend', a]),
    });
    await midi.connect();
    expect(midi.status).toBe('connected');
    expect(midi.devices).toHaveLength(2);

    inputA.onmidimessage?.({ data: new Uint8Array([0x90, 60, 127]) });
    inputA.onmidimessage?.({ data: new Uint8Array([0x90, 60, 0]) });
    inputB.onmidimessage?.({ data: new Uint8Array([0xb2, 74, 96]) });
    inputA.onmidimessage?.({ data: new Uint8Array([0xe0, 0, 127]) });

    expect(events.filter(([k]) => k === 'note_on').map(([, a]) => a)).toEqual([[60, 1, 1, 'MPK Mini']]);
    expect(events.filter(([k]) => k === 'note_off').map(([, a]) => a)).toEqual([[60, 1, 'MPK Mini']]);
    expect(events.filter(([k]) => k === 'cc').map(([, a]) => a)).toEqual([[74, 96, 3, 'Keystep']]);
    expect(events.filter(([k]) => k === 'pitch_bend')[0][1][0]).toBeGreaterThan(0.9);

    midi.select('in-a');
    expect(inputB.onmidimessage).toBeNull();
    expect(inputA.onmidimessage).not.toBeNull();

    midi.disconnect();
    expect(midi.status).toBe('disconnected');
    expect(inputA.onmidimessage).toBeNull();
  });

  it('filters messages by configured MIDI channel', async () => {
    const { backend, inputA } = fakeMidiBackend();
    const notes: number[] = [];
    const midi = new MidiController(backend);
    midi.configure({ channel: 2 });
    midi.subscribe('test', { note_on: a => notes.push(Number(a[0])) });
    await midi.connect();
    inputA.onmidimessage?.({ data: new Uint8Array([0x90, 60, 100]) }); // ch 1 -> ignored
    inputA.onmidimessage?.({ data: new Uint8Array([0x91, 64, 100]) }); // ch 2 -> accepted
    expect(notes).toEqual([64]);
  });

  it('handles permission errors cleanly', async () => {
    const { backend } = fakeMidiBackend({ fail: true });
    const errors: string[] = [];
    const midi = new MidiController(backend);
    midi.configure(null);
    midi.subscribe('test', { error: a => errors.push(String(a[0])) });
    await midi.connect();
    expect(midi.status).toBe('error');
    expect(errors).toEqual(['permission denied']);
  });
});
