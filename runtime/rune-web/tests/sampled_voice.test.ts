import { describe, expect, it } from 'vitest';
import { bakePcmRecipe, bakeProceduralSample, validateSampledVoice } from '../src/sampled_voice';

describe('sampled_voice', () => {
  it('bakes audible normalized PCM buffers for medieval physical models', () => {
    for (const model of ['plucked_string', 'wind_reed', 'bagpipe', 'bowed_string', 'horn'] as const) {
      const pcm = bakeProceduralSample(44100, 293.665, {
        kind: 'procedural',
        model,
        duration: 0.4,
        brightness: 0.72,
        damping: 0.28,
        breath: 0.16,
        body: 0.55,
        drone: 0.4,
      });
      expect(pcm.length).toBe(Math.round(44100 * 0.4));
      let peak = 0;
      let rms = 0;
      for (let i = 0; i < pcm.length; i++) {
        const a = Math.abs(pcm[i]);
        if (a > peak) peak = a;
        rms += pcm[i] * pcm[i];
      }
      rms = Math.sqrt(rms / pcm.length);
      expect(peak).toBeGreaterThan(0.5);
      expect(peak).toBeLessThanOrEqual(0.95);
      expect(rms).toBeGreaterThan(0.02);
    }
  });

  it('validates sampled voice definitions and rejects invalid zones', () => {
    expect(() =>
      validateSampledVoice({
        volume: 0.3,
        envelope: { attack: 0.01, decay: 0.1, sustain: 0.8, release: 0.2 },
        zones: [
          {
            root_hz: 293.665,
            gain: 1,
            tuning: 0,
            source: {
              kind: 'procedural',
              model: 'bagpipe',
              duration: 1.5,
              brightness: 0.75,
              damping: 0.3,
              breath: 0.12,
              body: 0.5,
              drone: 0.4,
            },
          },
        ],
      }),
    ).not.toThrow();

    expect(() =>
      validateSampledVoice({
        volume: 0.3,
        envelope: { attack: 0.01, decay: 0.1, sustain: 0.8, release: 0.2 },
        zones: [],
      }),
    ).toThrow();
  });
});
