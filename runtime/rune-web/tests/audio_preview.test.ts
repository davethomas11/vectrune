import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AudioPreview } from '../src/audio_preview';
import { playModeledVoice } from '../src/voice_synth';
import type { VoiceDefinition } from '../src/types';

const { audio, gain } = vi.hoisted(() => {
  const gain = { connect: vi.fn(), disconnect: vi.fn(), gain: { value: 1 } };
  const audio = {
    currentTime: 0,
    contextTime: 0,
    destination: {},
    createGain: () => gain,
    createDynamicsCompressor: () => gain,
    createAnalyser: () => ({ connect: vi.fn() }),
    getOutputTimestamp: () => ({ contextTime: audio.contextTime, performanceTime: performance.now() }),
  };
  return { audio, gain };
});

vi.mock('../src/audio', () => ({
  buildMusicEffectsBus: () => null,
  getAudioContext: () => audio,
  parseNoteToFreq: () => 440,
}));
vi.mock('../src/voice_synth', () => ({ playModeledVoice: vi.fn(), validateVoice: vi.fn() }));

describe('audio preview transport', () => {
  let preview: AudioPreview;
  let nextFrame: FrameRequestCallback;
  let properties: Map<string, string>;
  const voice = {} as VoiceDefinition;
  const note = { channel: 'lead', pitch: 'A4', voice };

  beforeEach(() => {
    vi.useFakeTimers({ now: Date.now() });
    vi.spyOn(performance, 'now').mockReturnValue(100);
    vi.mocked(playModeledVoice).mockClear();
    audio.currentTime = audio.contextTime = 0;
    properties = new Map();
    vi.stubGlobal('document', {
      addEventListener: vi.fn(),
      documentElement: { style: {
        setProperty: (key: string, val: string) => properties.set(key, val),
        removeProperty: (key: string) => properties.delete(key),
      } },
    });
    vi.stubGlobal('window', { addEventListener: vi.fn() });
    vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => {
      nextFrame = callback;
      return 1;
    });
    vi.stubGlobal('cancelAnimationFrame', vi.fn());
    preview = new AudioPreview();
  });
  afterEach(() => {
    preview.stop();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it('queues sound ahead of the audio clock and draws against the audible clock', () => {
    preview.play({ steps: [[note], [note]], bpm: 120, effects: {}, gain: .5, clock: true });
    expect(playModeledVoice).toHaveBeenCalledExactlyOnceWith(audio, voice, 440, .055, .125, gain, 1, 120);
    audio.currentTime = .09;
    audio.contextTime = .04;
    vi.advanceTimersByTime(20);
    nextFrame(100);
    expect(properties.get('--audio-preview-playing')).toBe('0');
    expect(vi.mocked(playModeledVoice).mock.calls[1][3]).toBeCloseTo(.18);

    audio.currentTime = .2;
    audio.contextTime = .13;
    nextFrame(100);
    expect(properties.get('--audio-preview-step')).toBe('0');
    audio.contextTime = .19;
    nextFrame(100);
    expect(properties.get('--audio-preview-step')).toBe('1');

    preview.stopLoop();
    expect(properties.has('--audio-preview-playing')).toBe(false);
  });

  it('keeps future hits on the beat after a suspended timer', () => {
    preview.play({ steps: [[note], [note]], bpm: 120, effects: {}, gain: .5 });
    audio.currentTime = .465;
    vi.advanceTimersByTime(20);
    expect(vi.mocked(playModeledVoice).mock.calls.map(call => call[3])).toEqual([.055, .555]);
  });
});
