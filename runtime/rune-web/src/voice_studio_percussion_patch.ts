import type { VoiceDefinition } from './types';
import { compileVoicePatch, voiceEnvelope, voiceSection, voiceSectionName, type VoicePatch } from './voice_studio_patch';

type DrumKind = 'kick' | 'snare' | 'hat' | 'clap' | 'tom' | 'open_hat' | 'rim' | 'shaker' | 'crash' | 'oscillator' | 'noise';
type Layer = VoiceDefinition['layers'][number];
type LayerFilter = NonNullable<Layer['filter']>;
export type DrumSettings = {
  pitch: number;
  decay: number;
  tone: number;
  snap: number;
  level: number;
};
export type Drum = DrumSettings & { id: string; kind: DrumKind; label: string; patch?: VoicePatch };

export const drumStepCount = 16;
export const drumKitVolume = .25;
export const drumKitLimit = 64;
export const defaultDrumTempo = 112;
export const drumStepDuration = (bpm: number): number => 15 / bpm;
export const drumLabelComment = '# Voice Modeler pad names ';

const drumTemplates: Array<DrumSettings & { kind: DrumKind; label: string }> = [
    { kind: 'kick', label: 'Kick', pitch: 33, decay: .17, tone: 2600, snap: .24, level: .29 },
    { kind: 'snare', label: 'Snare', pitch: 50, decay: .15, tone: 6800, snap: .68, level: .26 },
    { kind: 'hat', label: 'Hi-hat', pitch: 65, decay: .04, tone: 13200, snap: .48, level: .17 },
    { kind: 'clap', label: 'Clap', pitch: 51, decay: .11, tone: 5900, snap: .62, level: .24 },
    { kind: 'tom', label: 'Tom', pitch: 43, decay: .29, tone: 3300, snap: .27, level: .25 },
    { kind: 'open_hat', label: 'Open Hat', pitch: 65, decay: .34, tone: 15000, snap: .57, level: .18 },
    { kind: 'rim', label: 'Rimshot', pitch: 57, decay: .085, tone: 5500, snap: .52, level: .22 },
    { kind: 'shaker', label: 'Shaker', pitch: 72, decay: .10, tone: 9800, snap: .35, level: .17 },
    { kind: 'crash', label: 'Crash', pitch: 60, decay: .92, tone: 12000, snap: .58, level: .22 },
    { kind: 'oscillator', label: 'Blank Oscillator', pitch: 48, decay: .12, tone: 20000, snap: 0, level: .25 },
    { kind: 'noise', label: 'Blank Noise', pitch: 48, decay: .12, tone: 20000, snap: 0, level: .20 },
];

export function newDrumKit(): Drum[] {
  return drumTemplates.slice(0, 5).map(template => ({ ...template, id: template.kind }));
}

export function drumChoices(): ReadonlyArray<Pick<Drum, 'kind' | 'label'>> {
  return drumTemplates;
}

function identifyDrum(kit: Drum[], drum: Drum, label: string, base: string): void {
  let instance = 1;
  let id = base;
  let display = label;
  while (kit.some(pad => pad !== drum && (pad.id === id || pad.label.toLowerCase() === display.toLowerCase()))) {
    instance += 1;
    id = `${base}_${instance}`;
    display = `${label} ${instance}`;
  }
  drum.id = id;
  drum.label = display;
}

export function renameDrum(kit: Drum[], drum: Drum, request: string): void {
  const label = request.trim();
  if (!label || label === drum.label) return;
  const base = voiceSectionName(label).replace(/\//g, '_');
  identifyDrum(kit, drum, label, base === 'kit' || base === 'meter' ? `pad_${base}` : base);
}

export function addDrum(kit: Drum[], kind: string, name = ''): Drum | undefined {
  const template = drumTemplates.find(entry => entry.kind === kind);
  if (!template || kit.length >= drumKitLimit) return;
  const drum: Drum = { ...template, id: template.kind };
  if (name.trim() && name.trim() !== template.label) renameDrum(kit, drum, name);
  else identifyDrum(kit, drum, template.label, template.kind);
  kit.push(drum);
  return drum;
}

const oscillator = (wave: Layer['wave'], level: number, ratio = 1): Layer =>
  ({ kind: 'oscillator', wave, level, ratio, detune: 0 });
const noise = (level: number, type: LayerFilter['type'], cutoff: number, q = .7): Layer =>
  ({ kind: 'noise', level, ratio: 1, detune: 0, filter: { type, cutoff, q, attack: 0 } });

export function drumVoice(drum: Drum): VoiceDefinition {
  if (drum.patch) return compileVoicePatch(drum.patch);
  const { snap } = drum;
  const envelopes = { transient: voiceEnvelope(.001, .027, 0, .02) };
  let layers: Layer[];
  switch (drum.kind) {
    case 'kick':
      layers = [oscillator('sine', 1), { ...oscillator('triangle', snap, 4), envelope: 'transient' }];
      break;
    case 'snare':
      layers = [oscillator('triangle', .44),
        noise(.34 + snap * .62, 'bandpass', 1750, 1.2),
        { ...noise(snap * .55, 'highpass', 4000), envelope: 'transient' }];
      break;
    case 'hat':
      layers = [noise(.85, 'highpass', 5250),
        { ...oscillator('square', snap * .4, 9.41), envelope: 'transient' },
        { ...oscillator('square', snap * .34, 12.68), envelope: 'transient' }];
      break;
    case 'clap':
      layers = [noise(.72, 'bandpass', 1320, 1.7),
        { ...noise(.17 + snap * .71, 'bandpass', 2440, 2.2), envelope: 'transient' },
        { ...oscillator('sine', .08, 3.13), envelope: 'transient' }];
      break;
    case 'tom':
      layers = [oscillator('sine', .78), oscillator('triangle', .27, 1.52),
        { ...noise(snap * .8, 'bandpass', 980, 1.7), envelope: 'transient' }];
      break;
    case 'open_hat':
      layers = [noise(.7, 'highpass', 4800),
        oscillator('square', .12 + snap * .25, 9.41),
        oscillator('square', .08 + snap * .19, 12.68)];
      break;
    case 'rim':
      layers = [oscillator('triangle', .8, 2.17),
        { ...oscillator('sine', .18 + snap * .5, 5.23), envelope: 'transient' },
        { ...noise(snap * .48, 'bandpass', 3300, 2.1), envelope: 'transient' }];
      break;
    case 'shaker':
      layers = [noise(.83, 'bandpass', 5700, .9),
        { ...noise(.08 + snap * .74, 'highpass', 9900), envelope: 'transient' },
        { ...oscillator('sine', .08, 2.89), envelope: 'transient' }];
      break;
    case 'crash':
      layers = [noise(.78, 'highpass', 3000), noise(.37, 'bandpass', 6300, .85),
        oscillator('square', .05 + snap * .24, 13.11),
        { ...oscillator('triangle', snap * .23, 7.87), envelope: 'transient' }];
      break;
    case 'oscillator':
      layers = [oscillator('sine', 1)];
      if (snap > 0) layers.push({ ...oscillator('triangle', snap, 4), envelope: 'transient' });
      break;
    case 'noise':
      layers = [{ kind: 'noise', level: 1, ratio: 1, detune: 0 }];
      if (snap > 0) layers.push({ ...noise(snap, 'highpass', 6800), envelope: 'transient' });
      break;
  }
  return {
    volume: drum.level,
    envelope: voiceEnvelope(.001, .018, .38, drum.decay),
    envelopes,
    filter: { type: 'lowpass', cutoff: drum.tone, q: .7, attack: 0 },
    layers,
  };
}

export function drumNote(pitch: number): string {
  if (pitch === 11) return 'Cb0';
  if (pitch === 120) return 'B#8';
  const names = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
  return names[pitch % 12] + (Math.floor(pitch / 12) - 1);
}

export function drumKitSource(
  name: string, drums: Drum[], steps: ReadonlySet<number>[], bpm: number, pattern = name,
): string {
  const declarations = drums.map(drum => voiceSection(`${name}/${drum.id}`, drumVoice(drum)));
  const labels = JSON.stringify(Object.fromEntries(drums.map(drum => [drum.id, drum.label])));
  const pads = drums.map(drum => `${drum.id} = ${JSON.stringify({ voice: `${name}/${drum.id}`, note: drumNote(drum.pitch) })}`);
  const hasHits = steps.some(hits => hits.size > 0);
  const rows = drums.flatMap((drum, row) => {
    if (!steps[row].size && (hasHits || row !== 0)) return [];
    const bar = Array.from({ length: drumStepCount }, (_, step) => steps[row].has(step) ? 'x' : '.').join('');
    return [`${drum.id} = "${bar.match(/.{4}/g)!.join(' ')}"`];
  });
  const score = [`tempo = ${bpm}`, 'bars = 1', 'loop = true', `volume = ${drumKitVolume}`,
    `percussion = "pattern:${pattern}"`].join('\n');
  const scoreName = name.replace(/\//g, '_');
  return declarations.join('\n') + `\n@Kit/${name}\n${drumLabelComment}${labels}\n${pads.join('\n')}\n`
    + `\n@Percussion/${pattern}\nkit = "${name}"\n${rows.join('\n')}\n`
    + `\n@Music/${scoreName}\n${score}\n`;
}
