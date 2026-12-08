import { describe, expect, it } from 'vitest';
import { importVoice, voiceImportSections } from '../src/voice_studio_import';
import { compileVoicePatch, voiceSection, voiceSectionName } from '../src/voice_studio_patch';

describe('Voice Modeler Rune imports', () => {
  it('preserves namespaced voices, named envelopes, and the FM configuration', () => {
    const [section] = voiceImportSections(`
@Voice/presets/reed
fm = true
modulator = {
  "depth": 1.5,
  "envelope": {"attack":0.02}
}
envelopes = {
  "breath": {"sustain":0.2},
  "reserve": {"release":0.31}
}
layers:
  oscillator sine envelope=breath
  noise level=0.1 envelope=breath

@Music/theme
lead = C4:1
`);
    const edit = importVoice(section);
    const voice = compileVoicePatch(edit);
    expect(voice.fm).toEqual({ ratio: 2, depth: 1.5,
      envelope: { attack: .02, decay: .08, sustain: .75, release: .12 } });
    expect(Object.keys(voice.envelopes)).toEqual(['breath', 'reserve']);
    expect(voice.layers.map(layer => layer.envelope)).toEqual(['breath', 'breath']);
    expect(voiceSectionName(section.name)).toBe('presets/reed');
    const [reopened] = voiceImportSections(voiceSection(section.name, voice));
    expect(compileVoicePatch(importVoice(reopened))).toEqual(voice);
  });

  it('defaults to FM off and rejects modulator settings without an explicit opt-in', () => {
    const [plain] = voiceImportSections('@Voice/plain\nlayers:\n    oscillator sine');
    expect(compileVoicePatch(importVoice(plain)).fm).toBeUndefined();
    const [invalid] = voiceImportSections(
      '@Voice/plain\nfm = false\nmodulator = {"ratio":2}\nlayers:\n    oscillator sine',
    );
    expect(() => importVoice(invalid)).toThrow('requires fm = true');
  });
});
