import type { VoiceDefinition, VoiceEnvelope, VoiceFilter, VoiceFm } from './types';

type VoiceLayer = VoiceDefinition['layers'][number];
type Source = NonNullable<VoiceLayer['wave']> | 'noise';
type FilterSettings = Omit<VoiceFilter, 'type' | 'start'> & {
  type: VoiceFilter['type'] | 'off';
  start: number;
  sweep: boolean;
};

export const voiceEnvelope = (attack = .01, decay = .08, sustain = .75, release = .12): VoiceEnvelope =>
  ({ attack, decay, sustain, release });

export const voiceFmDefaults = (): VoiceFm =>
  ({ ratio: 2, depth: 2, envelope: voiceEnvelope(.01, .24, .25, .18) });

const filter = (type: FilterSettings['type'] = 'off', cutoff = 2400, q = .7): FilterSettings =>
  ({ type, cutoff, q, start: 800, attack: .2, sweep: false });

export function newVoiceLayer(source: Source = 'sine', level = .5, ratio = 1, detune = 0) {
  return {
    source, level, ratio, detune, envelope: false, adsr: voiceEnvelope(), filter: filter(),
    envelopeName: undefined as string | undefined,
  };
}

export function voicePreset(name: string) {
  const patch = {
    envelope: voiceEnvelope(.18, .44, .7, .72),
    envelopes: {} as Record<string, VoiceEnvelope>,
    filter: { ...filter('lowpass', 3200), sweep: true },
    vibrato: { enabled: true, rate: 4.8, depth: 8, delay: .22, attack: .45 },
    fm: { enabled: false, ...voiceFmDefaults() },
    volume: .26,
    layers: [
      newVoiceLayer('sawtooth', .66, 1, -7),
      newVoiceLayer('triangle', .36, 1, 8),
      newVoiceLayer('sine', .14, 2),
    ],
  };
  const noVibrato = { ...patch.vibrato, enabled: false };
  switch (name) {
    case 'wobble_sub':
      return {
        ...patch, volume: .24, envelope: voiceEnvelope(.012, .22, .8, .16),
        filter: filter(), vibrato: noVibrato,
        layers: [
          newVoiceLayer('sawtooth', .65, .5),
          newVoiceLayer('square', .31, .5, -7),
          newVoiceLayer('sine', .46, .25),
        ],
      };
    case 'razor_growl':
      return {
        ...patch, volume: .22, envelope: voiceEnvelope(.006, .34, .66, .18),
        filter: filter(), vibrato: noVibrato,
        fm: { enabled: true, ratio: 2.41, depth: 2.7, envelope: voiceEnvelope(.015, .22, .54, .13) },
        layers: [
          newVoiceLayer('sine', .78, .5),
          newVoiceLayer('sawtooth', .31, .5, -9),
          newVoiceLayer('sine', .37, .25),
        ],
      };
    case 'halfstep_stab':
      return {
        ...patch, volume: .28, envelope: voiceEnvelope(.003, .24, .18, .17),
        filter: filter(), vibrato: noVibrato,
        layers: [
          newVoiceLayer('sawtooth', .58, .5, -12),
          newVoiceLayer('square', .32, 1, 8),
          newVoiceLayer('triangle', .36, .25),
        ],
      };
    case 'tine_keys':
      return {
        ...patch, volume: .24, envelope: voiceEnvelope(.004, .46, .33, .28),
        filter: filter('lowpass', 6500), vibrato: noVibrato,
        fm: { enabled: true, ratio: 3.5, depth: 1.35, envelope: voiceEnvelope(.001, .18, .09, .16) },
        layers: [newVoiceLayer('sine', .83), newVoiceLayer('triangle', .15)],
      };
    case 'bowed_glass':
      return {
        ...patch, volume: .25, envelope: voiceEnvelope(.34, .55, .78, .92),
        filter: { ...filter('lowpass', 5700), start: 1600, attack: .7, sweep: true },
        vibrato: { enabled: true, rate: 5.1, depth: 9, delay: .3, attack: .46 },
        fm: { enabled: true, ratio: 1.414, depth: 1.3, envelope: voiceEnvelope(.32, .5, .55, .65) },
        layers: [
          newVoiceLayer('sine', .72, 1, -5),
          newVoiceLayer('triangle', .23, 1, 7),
          { ...newVoiceLayer('noise', .05), filter: filter('bandpass', 2900, 1.3) },
        ],
      };
    case 'vowel_choir':
      return {
        ...patch, volume: .29, envelope: voiceEnvelope(.17, .35, .8, .54),
        filter: filter('lowpass', 3700),
        vibrato: { enabled: true, rate: 4.9, depth: 13, delay: .19, attack: .35 },
        layers: [
          { ...newVoiceLayer('sawtooth', .58, 1, -9), filter: filter('bandpass', 740, 1.5) },
          { ...newVoiceLayer('sawtooth', .52, 1, 9), filter: filter('bandpass', 1170, 2) },
          { ...newVoiceLayer('triangle', .19), filter: filter('lowpass', 900) },
        ],
      };
    case 'acid_pulse':
      return {
        ...patch, volume: .18, envelope: voiceEnvelope(.004, .26, .52, .13),
        filter: { ...filter('lowpass', 650, 4.6), start: 5300, attack: .24, sweep: true },
        vibrato: noVibrato,
        layers: [
          newVoiceLayer('square', .61),
          newVoiceLayer('sawtooth', .32, 1, 4),
          newVoiceLayer('sine', .38, .5),
        ],
      };
    case 'wire_pluck':
      return {
        ...patch, volume: .28, envelope: voiceEnvelope(.003, .31, .12, .24),
        filter: { ...filter('lowpass', 2700), start: 8100, attack: .14, sweep: true },
        vibrato: noVibrato,
        layers: [
          newVoiceLayer('triangle', .78),
          { ...newVoiceLayer('sine', .22, 3.01), envelope: true, adsr: voiceEnvelope(.001, .12, .08, .13) },
          { ...newVoiceLayer('noise', .2), envelope: true, adsr: voiceEnvelope(.001, .037, 0, .025),
            filter: filter('bandpass', 3100, 1.2) },
        ],
      };
    case 'dust_snare':
      return {
        ...patch, volume: .34, envelope: voiceEnvelope(.002, .18, 0, .07),
        filter: filter(), vibrato: noVibrato,
        layers: [
          { ...newVoiceLayer('noise', .82), filter: filter('bandpass', 1950, .95) },
          { ...newVoiceLayer('noise', .22), envelope: true, adsr: voiceEnvelope(.001, .047, 0, .025),
            filter: filter('highpass', 5400) },
          { ...newVoiceLayer('triangle', .48, .625), envelope: true, adsr: voiceEnvelope(.001, .063, 0, .033) },
        ],
      };
    case 'fm_bell':
      return {
        ...patch, envelope: voiceEnvelope(.004, .28, .42, .8), filter: filter(),
        vibrato: { ...patch.vibrato, enabled: false },
        fm: { enabled: true, ratio: 2.73, depth: 2.8, envelope: voiceEnvelope(.002, .26, .08, .35) },
        layers: [newVoiceLayer('sine', 1)],
      };
    case 'glass_bell': {
      const overtone = newVoiceLayer('sine', .31, 2.76);
      overtone.envelope = true;
      overtone.adsr = voiceEnvelope(.002, .23, .12, .26);
      return { ...patch, envelope: voiceEnvelope(.004, .52, .42, 1.24), filter: filter(),
        vibrato: { ...patch.vibrato, enabled: false },
        layers: [newVoiceLayer('sine', .87), overtone, newVoiceLayer('sine', .07, 5.4)] };
    }
    case 'sub_driver':
      return { ...patch, envelope: voiceEnvelope(.005, .19, .57, .17),
        filter: { ...filter('lowpass', 860, 1.4), start: 2600, attack: .17, sweep: true },
        vibrato: { ...patch.vibrato, enabled: false },
        layers: [newVoiceLayer('triangle', .8, .5), newVoiceLayer('square', .34)] };
    case 'breath_flute': {
      const breath = newVoiceLayer('noise', .045);
      breath.envelope = true;
      breath.adsr = voiceEnvelope(.014, .16, .3, .12);
      breath.filter = filter('bandpass', 1600, .9);
      return { ...patch, envelope: voiceEnvelope(.045, .15, .81, .17), filter: filter('lowpass', 6500),
        layers: [newVoiceLayer('sine', .82), newVoiceLayer('sine', .12, 2), breath] };
    }
    default:
      return patch;
  }
}

export type VoicePatch = ReturnType<typeof voicePreset>;

export function editVoice(voice: VoiceDefinition): VoicePatch {
  const patch = voicePreset('aurora_pad');
  patch.volume = voice.volume;
  patch.envelope = voice.envelope;
  patch.envelopes = voice.envelopes;
  patch.filter = voice.filter
    ? { ...patch.filter, ...voice.filter, sweep: voice.filter.start !== undefined }
    : filter();
  patch.vibrato.enabled = !!voice.vibrato;
  if (voice.vibrato) Object.assign(patch.vibrato, voice.vibrato);
  if (voice.fm) patch.fm = { ...voice.fm, enabled: true };
  patch.layers = voice.layers.map(layer => {
    const editable = newVoiceLayer(layer.wave ?? 'noise', layer.level, layer.ratio, layer.detune);
    if (layer.envelope) {
      editable.envelope = true;
      editable.envelopeName = layer.envelope;
      editable.adsr = voice.envelopes[layer.envelope];
    }
    if (layer.filter) Object.assign(editable.filter, layer.filter);
    return editable;
  });
  return patch;
}

export function compileVoicePatch(patch: VoicePatch): VoiceDefinition {
  const voice: VoiceDefinition = {
    volume: patch.volume, envelope: { ...patch.envelope },
    envelopes: Object.fromEntries(Object.entries(patch.envelopes).map(([name, env]) => [name, { ...env }])),
    layers: [],
  };
  if (patch.filter.type !== 'off') {
    const { type, cutoff, q, sweep, start, attack } = patch.filter;
    voice.filter = { type, cutoff, q, attack: sweep ? attack : 0, ...(sweep ? { start } : {}) };
  }
  if (patch.vibrato.enabled) {
    const { rate, depth, delay, attack } = patch.vibrato;
    voice.vibrato = { rate, depth, delay, attack };
  }
  if (patch.fm.enabled) {
    const { ratio, depth, envelope } = patch.fm;
    voice.fm = { ratio, depth, envelope: { ...envelope } };
  }
  voice.layers = patch.layers.map((layer, index) => {
    const compiled: VoiceLayer = layer.source === 'noise'
      ? { kind: 'noise', level: layer.level, ratio: 1, detune: 0 }
      : { kind: 'oscillator', wave: layer.source, level: layer.level, ratio: layer.ratio, detune: layer.detune };
    if (layer.envelope) {
      if (layer.envelopeName) {
        compiled.envelope = layer.envelopeName;
      } else {
        let suffix = index + 1;
        while (Object.prototype.hasOwnProperty.call(voice.envelopes, `layer_${suffix}`)) suffix++;
        compiled.envelope = `layer_${suffix}`;
        voice.envelopes[compiled.envelope] = { ...layer.adsr };
      }
    }
    const { type, cutoff, q } = layer.filter;
    if (type !== 'off') compiled.filter = { type, cutoff, q, attack: 0 };
    return compiled;
  });
  return voice;
}

export function voiceSectionName(raw: string): string {
  return raw.toLowerCase().split('/').map(part => part.trim().replace(/[^a-z0-9_-]+/g, '_')
    .replace(/^[-_]+|[-_]+$/g, '')).filter(Boolean).join('/') || 'voice';
}

export function voiceSection(name: string, voice: VoiceDefinition): string {
  const lines = [`@Voice/${name}`, `volume = ${voice.volume}`, `envelope = ${JSON.stringify(voice.envelope)}`];
  if (Object.keys(voice.envelopes).length) lines.push(`envelopes = ${JSON.stringify(voice.envelopes)}`);
  if (voice.filter) lines.push(`filter = ${JSON.stringify(voice.filter)}`);
  if (voice.vibrato) lines.push(`vibrato = ${JSON.stringify(voice.vibrato)}`);
  if (voice.fm) lines.push('fm = true', `modulator = ${JSON.stringify(voice.fm)}`);
  lines.push('layers:');
  for (const layer of voice.layers) {
    const parts = layer.kind === 'noise'
      ? ['noise']
      : [`oscillator ${layer.wave}`, `ratio=${layer.ratio}`, `detune=${layer.detune}`];
    parts.push(`level=${layer.level}`);
    if (layer.envelope) parts.push(`envelope=${layer.envelope}`);
    if (layer.filter) parts.push(`filter=${layer.filter.type}`, `cutoff=${layer.filter.cutoff}`, `q=${layer.filter.q}`);
    lines.push(`    ${parts.join(' ')}`);
  }
  return lines.join('\n') + '\n';
}
