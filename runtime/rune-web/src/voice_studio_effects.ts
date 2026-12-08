import { parseRuneSource } from './rune_parse';
import { filterLfoDivision, type FilterLfoDivision } from './filter_lfo';
import type { FilterEffectConfig, MusicEffectsConfig } from './types';

type Effect = 'filter' | 'crush' | 'chorus' | 'delay' | 'reverb';
type Control = boolean | number | string;
type FilterMode = NonNullable<FilterEffectConfig['type']>;
type LfoWave = NonNullable<NonNullable<FilterEffectConfig['lfo']>['wave']>;

const filterModes = ['lowpass', 'highpass', 'bandpass', 'notch'];
const lfoWaves = ['sine', 'triangle', 'square', 'sawtooth'];

export function voiceEffectsDefaults() {
  return {
    filter: {
      enabled: false, type: 'lowpass' as FilterMode, cutoff: 4000, q: 1,
      lfo: {
        enabled: false, sync: false, division: '1/8' as FilterLfoDivision,
        rate: 1, depth: 1, wave: 'sine' as LfoWave,
      },
    },
    crush: { enabled: false, bits: 8, drive: 0 },
    chorus: { enabled: false, rate: 1.2, depth: .0025, delay: .018, wet: .3 },
    delay: { enabled: false, time: .25, feedback: .35, damping: 2800, wet: .25 },
    reverb: { enabled: false, decay: 1.5, pre_delay: .01, reverse: false, filter: 20000, wet: .25 },
  };
}

export type VoiceEffects = ReturnType<typeof voiceEffectsDefaults>;

export function voiceEffectPreset(name: string): { rack: VoiceEffects; tempo: number } | undefined {
  const options = {
    wobble_sub: { type: 'lowpass', cutoff: 620, q: 2.1, wave: 'triangle', division: '1/8', depth: 2.6, bits: 12, drive: .48 },
    razor_growl: { type: 'lowpass', cutoff: 920, q: 3.3, wave: 'sawtooth', division: '1/16', depth: 2.95, bits: 11, drive: .72 },
    halfstep_stab: { type: 'bandpass', cutoff: 1100, q: 1.8, wave: 'square', division: '1/4T', depth: 1.7, bits: 7, drive: .33 },
  } as const;
  if (!Object.prototype.hasOwnProperty.call(options, name)) return;
  const { type, cutoff, q, wave, division, depth, bits, drive } = options[name as keyof typeof options];
  const rack = voiceEffectsDefaults();
  Object.assign(rack.filter, { enabled: true, type, cutoff, q });
  Object.assign(rack.filter.lfo, { enabled: true, sync: true, division, depth, wave });
  Object.assign(rack.crush, { enabled: true, bits, drive });
  return { rack, tempo: 140 };
}

export function compileVoiceEffects(rack: VoiceEffects): MusicEffectsConfig {
  const effects: MusicEffectsConfig = {};
  for (const name of Object.keys(rack) as Effect[]) {
    if (name === 'filter') continue;
    const { enabled, ...settings } = rack[name];
    if (!enabled) continue;
    Object.assign(effects, { [name]: settings });
  }
  const { enabled, type, cutoff, q, lfo } = rack.filter;
  if (enabled) {
    effects.filter = { type, cutoff, q };
    if (lfo.enabled) {
      effects.filter.lfo = {
        ...(lfo.sync ? { division: lfo.division } : { rate: lfo.rate }),
        depth: lfo.depth,
        wave: lfo.wave,
      };
    }
  }
  return effects;
}

export function voiceEffectScore(name: string, voice: string, effects: MusicEffectsConfig, tempo: number): string {
  const rack = `${name}_fx`;
  const settings = Object.entries(effects).map(([effect, value]) => `${effect} = ${JSON.stringify(value, null, 2)}`);
  const declaration = settings.length ? `\n@AudioEffects/${rack}\n${settings.join('\n')}\n` : '';
  return voice + declaration + `\n@Music/${name.replace(/\//g, '_')}_preview\ntempo = ${tempo}\nbars = 1\n`
    + `instruments = ${JSON.stringify({ lead: `voice:${name}` })}\n`
    + (settings.length ? `effects = ${JSON.stringify(rack)}\n` : '')
    + 'lead:\n    C4:4 E4:4 G4:4 C5:4\n';
}

function object(value: unknown): Record<string, unknown> {
  if (typeof value === 'string' && value.trimStart().startsWith('{')) {
    try { value = JSON.parse(value); } catch { return {}; }
  }
  return value && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown> : {};
}

export function importVoiceEffects(source: string, voiceName: string): { rack: VoiceEffects; tempo?: number } | undefined {
  const sections = parseRuneSource(source).sections;
  const score = sections.find(section =>
    section.kind.toLowerCase() === 'music' &&
    Object.values(object(section.kv.instruments)).some(instrument =>
      typeof instrument === 'string' && instrument.toLowerCase() === `voice:${voiceName.toLowerCase()}`));
  if (!score) return;
  const rack = voiceEffectsDefaults();
  const sourceEffects = score.kv.effects;
  const reference = typeof sourceEffects === 'string' && !sourceEffects.trimStart().startsWith('{')
    ? sourceEffects.trim().toLowerCase() : undefined;
  const named = reference && sections.find(section =>
    section.kind.toLowerCase() === 'audioeffects' && section.name.toLowerCase() === reference);
  if (reference && !named && !['false', 'null', 'off'].includes(reference))
    throw new Error(`Unknown AudioEffects: ${reference}`);
  const effects = named ? { ...named.kv, ...score.kv } : { ...score.kv, ...object(sourceEffects) };
  if (named && 'drive' in score.kv && !('crush' in score.kv)) delete effects.crush;
  for (const name of Object.keys(rack) as Effect[]) {
    const value = effects[name] ?? (name === 'crush' ? effects.drive : undefined);
    if (!value || typeof value !== 'object' || Array.isArray(value)) continue;
    const settings = rack[name] as Record<string, Control>;
    settings.enabled = true;
    const raw = object(value);
    const keys = Object.keys(settings).filter(key => key !== 'enabled');
    for (const key of keys) {
      const alternate = key === 'cutoff' ? raw.frequency
        : key === 'q' ? raw.resonance
        : key === 'damping' ? raw.filter : undefined;
      const field = raw[key] ?? alternate;
      if (typeof field === 'number' && Number.isFinite(field) && typeof settings[key] === 'number') {
        settings[key] = field;
      } else if (typeof field === 'boolean' && typeof settings[key] === 'boolean') {
        settings[key] = field;
      } else if (key === 'type' && typeof field === 'string' && filterModes.includes(field)) {
        settings[key] = field;
      }
    }
  }
  const lfo = object(object(effects.filter).lfo);
  if (Object.keys(lfo).length || object(effects.filter).lfo) {
    rack.filter.lfo.enabled = true;
    if (typeof lfo.rate === 'number' && Number.isFinite(lfo.rate)) rack.filter.lfo.rate = lfo.rate;
    if (typeof lfo.depth === 'number' && Number.isFinite(lfo.depth)) rack.filter.lfo.depth = lfo.depth;
    if (typeof lfo.wave === 'string' && lfoWaves.includes(lfo.wave)) rack.filter.lfo.wave = lfo.wave as LfoWave;
    if (filterLfoDivision(lfo.division)) {
      rack.filter.lfo.sync = true;
      rack.filter.lfo.division = lfo.division;
    }
  }
  const tempo = score.kv.tempo ?? score.kv.bpm;
  return { rack, tempo: typeof tempo === 'number' && Number.isFinite(tempo) ? tempo : undefined };
}
