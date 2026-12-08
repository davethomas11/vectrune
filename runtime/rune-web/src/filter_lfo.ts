export const filterLfoBeats = {
  '1/1': 4,
  '1/2': 2,
  '1/4': 1,
  '1/8': .5,
  '1/16': .25,
  '1/32': .125,
  '1/4T': 2 / 3,
  '1/8T': 1 / 3,
  '1/16T': 1 / 6,
  '1/4D': 1.5,
  '1/8D': .75,
} as const;

export type FilterLfoDivision = keyof typeof filterLfoBeats;

export interface FilterLfoConfig {
  rate?: number;
  division?: FilterLfoDivision;
  depth?: number;
  wave?: 'sine' | 'triangle' | 'square' | 'sawtooth';
}

export function filterLfoDivision(value: unknown): value is FilterLfoDivision {
  return typeof value === 'string' && Object.prototype.hasOwnProperty.call(filterLfoBeats, value);
}

export function filterLfoRate(config: FilterLfoConfig, bpm: number): number {
  if (filterLfoDivision(config.division)) return bpm / (60 * filterLfoBeats[config.division]);
  return Math.max(.05, Math.min(20, config.rate ?? 1));
}

export function filterLfoWave(wave: FilterLfoConfig['wave'], phase: number): number {
  switch (wave) {
    case 'square': return phase < .5 ? 1 : -1;
    case 'triangle': return phase < .25 ? 4 * phase : phase < .75 ? 2 - 4 * phase : 4 * phase - 4;
    case 'sawtooth': return 2 * ((phase + .5) % 1) - 1;
    default: return Math.sin(phase * Math.PI * 2);
  }
}

export function validateFilterLfo(config: FilterLfoConfig): void {
  if (!config || typeof config !== 'object' || Array.isArray(config) ||
      Object.keys(config).some(key => !['rate', 'division', 'depth', 'wave'].includes(key)))
    throw new Error('Invalid filter LFO');
  if (config.division !== undefined) {
    if (!filterLfoDivision(config.division)) throw new Error('Unknown filter LFO division');
    if (config.rate !== undefined) throw new Error('Filter LFO uses either rate or division');
  }
  if (config.rate !== undefined && (!Number.isFinite(config.rate) || config.rate < .05 || config.rate > 20))
    throw new Error('Filter LFO rate must be 0.05–20 Hz');
  if (config.depth !== undefined && (!Number.isFinite(config.depth) || config.depth < 0 || config.depth > 4))
    throw new Error('Filter LFO depth must be 0–4 octaves');
  if (config.wave !== undefined && !['sine', 'triangle', 'square', 'sawtooth'].includes(config.wave))
    throw new Error('Unknown filter LFO waveform');
}
