import { describe, expect, it } from 'vitest';
import { compileVoiceSource } from '../src/voice_source';

describe('portable voice source', () => {
  it('compiles and round-trips layers, reusable envelopes, and FM from a score', () => {
    const source = [
      '@Voice/Keys/Glass Bell',
      'envelopes = {"strike":{"sustain":0}}',
      'fm = true',
      'modulator = {"ratio":3,"envelope":{"attack":0.02}}',
      'layers:',
      '    oscillator sine ratio=2 level=.6 envelope=strike',
      '    noise level=.02 filter=bandpass cutoff=1400',
      '',
      '@Music/demo',
      'instruments = {"lead":"voice:keys/glass bell"}',
    ].join('\n');
    const result = compileVoiceSource(source);
    expect(result.error).toBeUndefined();
    expect(result.voices[0]).toMatchObject({
      name: 'keys/glass bell',
      definition: {
        fm: { ratio: 3, depth: 2, envelope: { attack: .02, decay: .08, sustain: .75 } },
        layers: [{ wave: 'sine', ratio: 2, envelope: 'strike' }, { kind: 'noise', filter: { cutoff: 1400 } }],
      },
    });
    expect(compileVoiceSource(result.voices[0].source)).toEqual(result);
  });

  it('reports an invalid voice without returning a partial import', () => {
    const valid = '@Voice/valid\nlayers:\n    oscillator sine';
    const invalid = '@Voice/invalid\nmodulator = {"ratio":2}\nlayers:\n    noise';
    expect(compileVoiceSource(valid + '\n\n' + invalid)).toEqual({
      voices: [],
      error: '@Voice/invalid: Voice modulator requires fm = true',
    });
  });
});

it('inlines a referenced voice filter so the patch can travel without the rack', () => {
  const source = [
    '@AudioEffects/stage',
    'filter = {"frequency":700,"lfo":{"division":"1/8T","wave":"triangle"}}',
    '',
    '@Voice/reed',
    'effects = "stage"',
    'layers:',
    '    oscillator triangle',
  ].join('\n');
  const result = compileVoiceSource(source);
  expect(result.error).toBeUndefined();
  expect(result.voices[0].definition.effects?.filter).toMatchObject({
    cutoff: 700, type: 'lowpass', lfo: { division: '1/8T', wave: 'triangle' },
  });
  expect(compileVoiceSource(result.voices[0].source)).toEqual(result);
});
