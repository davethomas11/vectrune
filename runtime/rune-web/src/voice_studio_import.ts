import { parseRuneSource, type ParsedRuneSection } from './rune_parse';
import { validateVoice } from './voice_synth';
import { editVoice, voiceEnvelope, voiceFmDefaults } from './voice_studio_patch';
import type { VoiceDefinition, VoiceEnvelope, VoiceFilter } from './types';

function fields(value: unknown, label: string, allowed?: readonly string[]): Record<string, unknown> {
  if (typeof value === 'string') {
    try { value = JSON.parse(value); } catch { throw new Error(`Voice ${label} must be an object`); }
  }
  if (!value || Array.isArray(value) || typeof value !== 'object')
    throw new Error(`Voice ${label} must be an object`);
  const record = value as Record<string, unknown>;
  for (const key of Object.keys(record)) {
    if (allowed && !allowed.includes(key)) throw new Error(`Unknown Voice ${label} field: ${key}`);
  }
  return record;
}

function numeric(raw: unknown, label: string): number {
  const value = typeof raw === 'string' && /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(raw)
    ? Number(raw) : raw;
  if (typeof value !== 'number' || !Number.isFinite(value)) throw new Error(`Voice ${label} must be numeric`);
  return value;
}

function readEnvelope(raw: unknown): VoiceEnvelope {
  const env = voiceEnvelope();
  const keys = ['attack', 'decay', 'sustain', 'release'] as const;
  const data = fields(raw, 'envelope', keys);
  for (const key of keys) if (key in data) env[key] = numeric(data[key], key);
  return env;
}

function readFilter(raw: unknown): VoiceFilter {
  const data = fields(raw, 'filter', ['type', 'cutoff', 'q', 'start', 'attack']);
  const { type } = data;
  if (type !== 'lowpass' && type !== 'highpass' && type !== 'bandpass') throw new Error('Unknown voice filter');
  const filter: VoiceFilter = { type, cutoff: numeric(data.cutoff, 'cutoff'),
    q: numeric(data.q ?? .7, 'q'), attack: numeric(data.attack ?? 0, 'filter attack') };
  return 'start' in data ? { ...filter, start: numeric(data.start, 'filter start') } : filter;
}

function readLayer(raw: unknown): VoiceDefinition['layers'][number] {
  if (typeof raw !== 'string') throw new Error('Voice layers must be compact text instructions');
  const words = raw.trim().split(/\s+/);
  const kind = words.shift();
  let wave: VoiceDefinition['layers'][number]['wave'];
  if (kind === 'oscillator') {
    const candidate = words.shift();
    if (candidate !== 'sine' && candidate !== 'triangle' && candidate !== 'sawtooth' && candidate !== 'square')
      throw new Error('Unknown voice waveform');
    wave = candidate;
  } else if (kind !== 'noise') throw new Error('Unknown voice layer source');
  const attributes = new Map<string, string>();
  for (const word of words) {
    if (word.startsWith('#')) break;
    const pair = /^([^=]+)=(.+)$/.exec(word);
    if (!pair) throw new Error('Voice layers use key=value attributes');
    const [, key, value] = pair;
    if (attributes.has(key)) throw new Error(`Duplicate Voice layer attribute: ${key}`);
    if (!['ratio', 'detune', 'level', 'envelope', 'filter', 'cutoff', 'q'].includes(key))
      throw new Error(`Unknown Voice layer attribute: ${key}`);
    attributes.set(key, value);
  }
  if (kind === 'noise' && (attributes.has('ratio') || attributes.has('detune')))
    throw new Error('Noise layers do not have ratio or detune');
  const layer: VoiceDefinition['layers'][number] = {
    kind, ...(wave ? { wave } : {}),
    level: numeric(attributes.get('level') ?? .5, 'layer level'),
    ratio: numeric(attributes.get('ratio') ?? 1, 'ratio'),
    detune: numeric(attributes.get('detune') ?? 0, 'detune'),
  };
  if (attributes.has('envelope')) layer.envelope = attributes.get('envelope');
  if (attributes.has('filter')) {
    layer.filter = readFilter({ type: attributes.get('filter'), cutoff: attributes.get('cutoff') ?? 2000,
      q: attributes.get('q') ?? .7 });
  } else if (attributes.has('cutoff') || attributes.has('q')) throw new Error('Voice cutoff/q need a layer filter');
  return layer;
}

export function voiceImportSections(source: string): ParsedRuneSection[] {
  const sections = parseRuneSource(source).sections.filter(section => section.kind.toLowerCase() === 'voice');
  if (!sections.length) throw new Error('No @Voice declarations found');
  if (sections.length > 64) throw new Error('At most 64 Voices may be declared');
  if (sections.some(section => !section.name)) throw new Error('Expected @Voice/<name>');
  if (new Set(sections.map(section => section.name.toLowerCase())).size !== sections.length)
    throw new Error('Duplicate @Voice name');
  return sections;
}

export function importVoice(section: ParsedRuneSection) {
  const data = fields(section.kv, 'patch', ['volume', 'envelope', 'envelopes', 'filter', 'vibrato', 'fm', 'modulator']);
  if (Object.keys(section.series).some(key => key !== 'layers')) throw new Error('Voice only supports a layers block');
  const voice: VoiceDefinition = {
    volume: numeric(data.volume ?? .22, 'volume'),
    envelope: 'envelope' in data ? readEnvelope(data.envelope) : voiceEnvelope(),
    envelopes: Object.fromEntries(Object.entries(fields(data.envelopes ?? {}, 'envelopes'))
      .map(([name, env]) => [name, readEnvelope(env)])),
    layers: (section.series.layers ?? []).map(readLayer),
  };
  if ('filter' in data) voice.filter = readFilter(data.filter);
  if ('vibrato' in data) {
    const v = fields(data.vibrato, 'vibrato', ['rate', 'depth', 'delay', 'attack']);
    voice.vibrato = { rate: numeric(v.rate, 'vibrato rate'), depth: numeric(v.depth, 'vibrato depth'),
      delay: numeric(v.delay ?? 0, 'vibrato delay'), attack: numeric(v.attack ?? 0, 'vibrato attack') };
  }
  if ('fm' in data && typeof data.fm !== 'boolean') throw new Error('Voice FM must be a boolean');
  if (data.fm === true) {
    const fm = fields(data.modulator ?? {}, 'modulator', ['ratio', 'depth', 'envelope']);
    const defaults = voiceFmDefaults();
    voice.fm = { ratio: numeric(fm.ratio ?? defaults.ratio, 'modulator ratio'),
      depth: numeric(fm.depth ?? defaults.depth, 'modulator depth'),
      envelope: 'envelope' in fm ? readEnvelope(fm.envelope) : defaults.envelope };
  } else if ('modulator' in data) throw new Error('Voice modulator requires fm = true');
  validateVoice(voice);
  return editVoice(voice);
}
