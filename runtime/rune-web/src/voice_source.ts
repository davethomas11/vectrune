import { parseRuneSource, type ParsedRuneSection } from './rune_parse';
import { validateVoice } from './voice_synth';
import type { FilterLfoConfig } from './filter_lfo';
import type { VoiceDefinition, VoiceEnvelope, VoiceFilter } from './types';

type VoiceLayer = VoiceDefinition['layers'][number];

const defaultEnvelope: VoiceEnvelope = { attack: .01, decay: .08, sustain: .75, release: .12 };
const defaultModEnvelope: VoiceEnvelope = { attack: .01, decay: .24, sustain: .25, release: .18 };
const voiceFields = ['volume', 'envelope', 'envelopes', 'filter', 'vibrato', 'fm', 'modulator', 'effects'];

function fields(raw: unknown, label: string, allowed?: string[]): Record<string, unknown> {
  const value: unknown = typeof raw === 'string' ? JSON.parse(raw) : raw;
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error(`Voice ${label} must be an object`);
  const object = value as Record<string, unknown>;
  const unexpected = allowed && Object.keys(object).find(key => !allowed.includes(key));
  if (unexpected) throw new Error(`Unknown Voice ${label} property: ${unexpected}`);
  return object;
}

function numeric(raw: unknown, label: string, fallback?: number): number {
  if (raw === undefined && fallback !== undefined) return fallback;
  if (typeof raw === 'string' && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(raw)) raw = Number(raw);
  if (typeof raw !== 'number' || !Number.isFinite(raw)) throw new Error(`Voice ${label} must be numeric`);
  return raw;
}

function envelope(raw: unknown, defaults = defaultEnvelope): VoiceEnvelope {
  const object = raw === undefined ? {} : fields(raw, 'envelope', Object.keys(defaults));
  return {
    attack: numeric(object.attack, 'attack', defaults.attack),
    decay: numeric(object.decay, 'decay', defaults.decay),
    sustain: numeric(object.sustain, 'sustain', defaults.sustain),
    release: numeric(object.release, 'release', defaults.release),
  };
}

function filter(raw: unknown, effect = false): VoiceFilter {
  const object = fields(raw, 'filter', ['type', 'cutoff', 'q', 'start', 'attack', 'lfo', 'frequency', 'resonance']);
  return {
    type: (object.type ?? (effect ? 'lowpass' : undefined)) as VoiceFilter['type'],
    cutoff: numeric(object.cutoff ?? object.frequency, 'filter cutoff', effect ? 4000 : undefined),
    q: numeric(object.q ?? object.resonance, 'filter q', .7),
    attack: numeric(object.attack, 'filter attack', 0),
    ...(object.start === undefined ? {} : { start: numeric(object.start, 'filter start') }),
    ...(object.lfo === undefined ? {} : { lfo: object.lfo as FilterLfoConfig }),
  };
}

function layer(line: unknown): VoiceLayer {
  if (typeof line !== 'string') throw new Error('Voice layers must be text instructions');
  const words = line.trim().split(/\s+/);
  const kind = words.shift();
  if (kind !== 'noise' && kind !== 'oscillator') throw new Error(`Unknown Voice layer: ${kind}`);
  const wave = kind === 'oscillator' ? words.shift() as VoiceLayer['wave'] : undefined;
  const attributes = new Map<string, string>();
  for (const word of words) {
    if (word.startsWith('#')) break;
    const [key, value, extra] = word.split('=');
    if (!['level', 'ratio', 'detune', 'envelope', 'filter', 'cutoff', 'q'].includes(key))
      throw new Error(`Unknown Voice layer property: ${key}`);
    if (!value || extra !== undefined || attributes.has(key))
      throw new Error(`Invalid or duplicate Voice layer property: ${key}`);
    attributes.set(key, value);
  }
  if (kind === 'noise' && (attributes.has('ratio') || attributes.has('detune')))
    throw new Error('Voice noise layers have no ratio or detune');
  const filterType = attributes.get('filter');
  if (!filterType && (attributes.has('cutoff') || attributes.has('q')))
    throw new Error('Voice cutoff and q need a layer filter');
  return {
    kind, ...(kind === 'oscillator' ? { wave } : {}),
    level: numeric(attributes.get('level'), 'level', .5),
    ratio: numeric(attributes.get('ratio'), 'ratio', 1),
    detune: numeric(attributes.get('detune'), 'detune', 0),
    ...(attributes.has('envelope') ? { envelope: attributes.get('envelope') } : {}),
    ...(filterType ? { filter: filter({
      type: filterType, cutoff: attributes.get('cutoff') ?? 2000, q: attributes.get('q'),
    }) } : {}),
  };
}

function compileVoice(section: ParsedRuneSection, racks: ReadonlyMap<string, ParsedRuneSection>): VoiceDefinition {
  const kv = fields(section.kv, 'declaration', voiceFields);
  if (Object.keys(section.series).some(key => key !== 'layers'))
    throw new Error('Voice supports a layers: block');
  if (kv.fm !== undefined && typeof kv.fm !== 'boolean') throw new Error('Voice fm must be a boolean');
  if (kv.modulator !== undefined && kv.fm !== true) throw new Error('Voice modulator requires fm = true');

  const named = kv.envelopes === undefined ? {} : fields(kv.envelopes, 'named envelopes');
  const voice: VoiceDefinition = {
    volume: numeric(kv.volume, 'volume', .22),
    envelope: envelope(kv.envelope),
    envelopes: Object.fromEntries(Object.entries(named).map(([name, value]) => [name, envelope(value)])),
    layers: (section.series.layers ?? []).map(layer),
  };
  if (kv.filter !== undefined) voice.filter = filter(kv.filter);
  if (kv.vibrato !== undefined) {
    const v = fields(kv.vibrato, 'vibrato', ['rate', 'depth', 'delay', 'attack']);
    voice.vibrato = {
      rate: numeric(v.rate, 'vibrato rate'), depth: numeric(v.depth, 'vibrato depth'),
      delay: numeric(v.delay, 'vibrato delay', 0), attack: numeric(v.attack, 'vibrato attack', 0),
    };
  }
  if (kv.fm) {
    const fm = kv.modulator === undefined ? {} : fields(kv.modulator, 'modulator', ['ratio', 'depth', 'envelope']);
    voice.fm = { ratio: numeric(fm.ratio, 'modulator ratio', 2), depth: numeric(fm.depth, 'modulator depth', 2),
      envelope: fm.envelope === undefined ? { ...defaultModEnvelope } : envelope(fm.envelope) };
  }
  if (kv.effects !== undefined) {
    let source = kv.effects;
    if (typeof source === 'string' && !source.trimStart().startsWith('{')) {
      const rack = racks.get(source.trim().toLowerCase());
      if (!rack) throw new Error(`Unknown AudioEffects: ${source}`);
      source = rack.kv;
    }
    const effects = fields(source, 'effects', ['filter']);
    voice.effects = { filter: filter(effects.filter, true) };
  }
  validateVoice(voice);
  return voice;
}

function formatVoice(name: string, voice: VoiceDefinition): string {
  const lines = [`@Voice/${name}`, `volume = ${voice.volume}`, `envelope = ${JSON.stringify(voice.envelope)}`];
  if (Object.keys(voice.envelopes).length) lines.push(`envelopes = ${JSON.stringify(voice.envelopes)}`);
  if (voice.filter) lines.push(`filter = ${JSON.stringify(voice.filter)}`);
  if (voice.effects) lines.push(`effects = ${JSON.stringify(voice.effects)}`);
  if (voice.vibrato) lines.push(`vibrato = ${JSON.stringify(voice.vibrato)}`);
  if (voice.fm) lines.push('fm = true', `modulator = ${JSON.stringify(voice.fm)}`);
  lines.push('layers:');
  for (const item of voice.layers) {
    let line = item.kind === 'noise' ? '    noise' : `    oscillator ${item.wave} ratio=${item.ratio} detune=${item.detune}`;
    line += ` level=${item.level}`;
    if (item.envelope) line += ` envelope=${item.envelope}`;
    if (item.filter) line += ` filter=${item.filter.type} cutoff=${item.filter.cutoff} q=${item.filter.q}`;
    lines.push(line);
  }
  return lines.join('\n') + '\n';
}

export interface CompiledVoicePatch {
  name: string;
  source: string;
  definition: VoiceDefinition;
}

/** Read portable Voice declarations from source text, without resolving imports. */
export function compileVoiceSource(source: string): { voices: CompiledVoicePatch[]; error?: string } {
  const voices: CompiledVoicePatch[] = [];
  if (source.length > 128 * 1024) return { voices, error: 'Rune source must be at most 128 KiB of text' };
  const document = parseRuneSource(source).sections;
  const racks = new Map(document.filter(section => section.kind.toLowerCase() === 'audioeffects')
    .map(section => [section.name.toLowerCase(), section]));
  const sections = document.filter(section => section.kind.toLowerCase() === 'voice');
  if (sections.length > 64) return { voices, error: 'At most 64 Voices may be declared' };
  const names = new Set<string>();
  for (const section of sections) {
    const name = section.name.toLowerCase();
    try {
      if (!name) throw new Error('Expected @Voice/<name>');
      if (names.has(name)) throw new Error(`Duplicate Voice: ${name}`);
      const definition = compileVoice(section, racks);
      voices.push({ name, definition, source: formatVoice(name, definition) });
      names.add(name);
    } catch (error) {
      return { voices: [], error: `@Voice/${name}: ${error instanceof Error ? error.message : String(error)}` };
    }
  }
  return { voices };
}
