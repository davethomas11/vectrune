import { parseRuneSource, type ParsedRuneSection } from './rune_parse';
import { importVoice } from './voice_studio_import';
import {
  defaultDrumTempo, drumChoices, drumKitLimit, drumLabelComment, drumStepCount, type Drum,
} from './voice_studio_percussion_patch';

type KitChoice = {
  kit: ParsedRuneSection;
  pattern?: ParsedRuneSection;
  label: string;
};

function reference(value: unknown, prefix = ''): string {
  const name = typeof value === 'string' ? value.trim().toLowerCase() : '';
  return prefix && name.startsWith(prefix) ? name.slice(prefix.length) : name;
}

export function percussionImports(source: string) {
  const { sections } = parseRuneSource(source);
  function declarations(kind: string): Map<string, ParsedRuneSection> {
    const result = new Map<string, ParsedRuneSection>();
    for (const section of sections.filter(item => item.kind.toLowerCase() === kind)) {
      const name = reference(section.name);
      if (!name || result.has(name)) throw new Error(`Missing or duplicate @${section.kind} name`);
      result.set(name, section);
    }
    return result;
  }
  const kits = declarations('kit');
  if (!kits.size) throw new Error('No @Kit declarations found');
  const patterns = declarations('percussion');
  const choices: KitChoice[] = [];
  for (const [name, kit] of kits) {
    const matches = [...patterns.values()].filter(pattern => reference(pattern.kv.kit) === name);
    if (matches.length) {
      for (const pattern of matches) choices.push({ kit, pattern, label: `${kit.name} / ${pattern.name}` });
    } else choices.push({ kit, label: kit.name });
  }
  for (const pattern of patterns.values()) {
    if (!kits.has(reference(pattern.kv.kit))) throw new Error(`Missing @Kit for @Percussion/${pattern.name}`);
  }
  return { choices, voices: declarations('voice'), music: [...declarations('music').values()], source };
}

function padNames(source: string, kit: string): Map<string, string> {
  const lines = source.split(/\r?\n/).map(line => line.trim());
  const header = lines.findIndex(line => reference(line) === `@kit/${kit}`);
  const comment = lines[header + 1];
  if (header < 0 || !comment?.startsWith(drumLabelComment)) return new Map();
  try {
    const data: unknown = JSON.parse(comment.slice(drumLabelComment.length));
    return new Map(Object.entries(data ?? {}).filter(
      (entry): entry is [string, string] => typeof entry[1] === 'string' && !!entry[1].trim(),
    ));
  } catch {
    return new Map();
  }
}

function padPitch(value: unknown): number {
  const match = typeof value === 'string' && /^([A-G])([#B]?)([0-8])$/.exec(value.trim().toUpperCase());
  if (!match) throw new Error('Expected a note such as A1 or F#3');
  const [, letter, accidental, octave] = match;
  const offsets: Record<string, number> = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };
  return (Number(octave) + 1) * 12 + offsets[letter]
    + (accidental === '#' ? 1 : accidental ? -1 : 0);
}

function readSteps(pattern: ParsedRuneSection | undefined, drums: Drum[]): Set<number>[] {
  const rows = new Map<string, Set<number>>();
  const steps = () => drums.map(drum => rows.get(drum.id) ?? new Set<number>());
  if (!pattern) return steps();
  if (pattern.kv.meter !== undefined && pattern.kv.meter !== '4/4')
    throw new Error('The drum sequencer imports one bar in 4/4');
  const lanes = [...Object.entries(pattern.kv).filter(([id]) => id !== 'kit' && id !== 'meter'),
    ...Object.entries(pattern.series).map(([id, lines]) => [id, lines.join('|')] as const)];
  if (!lanes.length) throw new Error(`@Percussion/${pattern.name} needs at least one lane`);
  const pads = new Set(drums.map(drum => drum.id));
  for (const [key, value] of lanes) {
    const id = key.toLowerCase();
    if (!pads.has(id) || rows.has(id)) throw new Error(`Unknown or duplicate percussion lane: ${key}`);
    const line = typeof value === 'string' ? value.replace(/\s+/g, '') : '';
    if (line.length !== drumStepCount || /[^.x]/i.test(line))
      throw new Error(`Lane ${key} needs one bar of 16 steps (x or .)`);
    const hits = new Set<number>();
    for (const [index, hit] of Array.from(line.toLowerCase()).entries()) if (hit === 'x') hits.add(index);
    rows.set(id, hits);
  }
  return steps();
}

export function importPercussion(draft: ReturnType<typeof percussionImports>, choice: KitChoice) {
  const { kit, pattern } = choice;
  const name = kit.name.toLowerCase();
  const labels = padNames(draft.source, name);
  const entries = Object.entries(kit.kv);
  if (!entries.length || entries.length > drumKitLimit || Object.keys(kit.series).length)
    throw new Error(`@Kit/${name} needs 1–${drumKitLimit} named pad mappings`);
  const ids = new Set<string>();
  const templates = drumChoices();
  const drums = entries.map(([key, value]): Drum => {
    const id = key.toLowerCase();
    if (!/^[a-z0-9_-]+$/.test(id) || id === 'kit' || id === 'meter' || ids.has(id))
      throw new Error(`Invalid or duplicate pad name: ${key}`);
    ids.add(id);
    if (!value || Array.isArray(value) || typeof value !== 'object'
      || Object.keys(value).some(field => field !== 'voice' && field !== 'note')) {
      throw new Error(`Pad ${key} needs a voice and optional note`);
    }
    const mapping = value as Record<string, unknown>;
    const voice = draft.voices.get(reference(mapping.voice, 'voice:'));
    if (!voice) throw new Error(`Missing @Voice for pad ${key}`);
    const patch = importVoice(voice);
    const template = templates.find(item => item.kind === id);
    const kind = template?.kind ?? (patch.layers[0].source === 'noise' ? 'noise' : 'oscillator');
    return {
      id, kind, label: labels.get(id) ?? template?.label ?? key,
      pitch: padPitch('note' in mapping ? mapping.note : 'C4'),
      decay: patch.envelope.release, tone: patch.filter.cutoff, snap: 0, level: patch.volume, patch,
    };
  });
  const patternName = pattern?.name.toLowerCase();
  const music = pattern && draft.music.find(score =>
    reference(score.kv.percussion, 'pattern:') === patternName);
  const tempo = music ? Number(music.kv.tempo ?? music.kv.bpm ?? 128) : defaultDrumTempo;
  if (!Number.isInteger(tempo) || tempo < 40 || tempo > 240)
    throw new Error('The drum sequencer tempo must be 40–240 BPM');
  return { name, patternName, drums, steps: readSteps(pattern, drums), tempo };
}
