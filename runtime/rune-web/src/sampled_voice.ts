import { filterLfoRate, validateFilterLfo } from './filter_lfo';
import type {
  PcmStep,
  SampleSource,
  SampledVoiceDefinition,
  SampledZone,
  VoiceEnvelope,
  VoiceFilter,
} from './types';

type NativeBridge = typeof globalThis & {
  __runeAudioDecodeSample?: (id: number, format: string, dataBase64: string) => number;
};

interface CachedSample {
  buffer?: AudioBuffer;
  nativeId?: number;
  loopStart?: number;
  loopEnd?: number;
  decoding?: Promise<AudioBuffer | null>;
}

const sampleCache = new WeakMap<AudioContext, Map<string, CachedSample>>();
let nextNativeSampleId = 10000;

function getCache(ctx: AudioContext): Map<string, CachedSample> {
  let map = sampleCache.get(ctx);
  if (!map) {
    map = new Map();
    sampleCache.set(ctx, map);
  }
  return map;
}

function zoneKey(zone: SampledZone): string {
  const s = zone.source;
  if (s.kind === 'encoded') {
    return `enc:${s.format}:${s.data_base64.length}:${s.data_base64.slice(0, 32)}`;
  }
  if (s.kind === 'pcm') {
    return `pcm:${zone.root_hz.toFixed(3)}:${s.duration}:${JSON.stringify(s.steps)}`;
  }
  return `proc:${s.model}:${zone.root_hz.toFixed(3)}:${s.duration}:${s.brightness}:${s.damping}:${s.breath}:${s.body}:${s.drone}`;
}

function bounded(value: number, low: number, high: number, label: string): void {
  if (!Number.isFinite(value) || value < low || value > high) {
    throw new Error(`SampledVoice ${label} must be between ${low} and ${high}`);
  }
}

function validateEnvelope(env: VoiceEnvelope): void {
  for (const key of ['attack', 'decay', 'release'] as const) bounded(env[key], 0, 5, key);
  bounded(env.sustain, 0, 1, 'sustain');
}

function validateFilter(filter: VoiceFilter): void {
  if (!['lowpass', 'highpass', 'bandpass', 'notch'].includes(filter.type)) {
    throw new Error('Unknown sampled voice filter');
  }
  bounded(filter.cutoff, 20, 20000, 'filter cutoff');
  bounded(filter.q, 0.1, 10, 'filter q');
  bounded(filter.attack, 0, 5, 'filter attack');
  if (filter.start !== undefined) bounded(filter.start, 20, 20000, 'filter start');
  if (filter.lfo !== undefined) validateFilterLfo(filter.lfo);
}

export function validateSampledVoice(voice: SampledVoiceDefinition): void {
  bounded(voice.volume, 0, 0.5, 'volume');
  validateEnvelope(voice.envelope);
  if (voice.filter) validateFilter(voice.filter);
  if (voice.effects) validateFilter(voice.effects.filter);
  if (voice.vibrato) {
    bounded(voice.vibrato.rate, 0.1, 12, 'vibrato rate');
    bounded(voice.vibrato.depth, 0, 50, 'vibrato depth');
    bounded(voice.vibrato.delay, 0, 10, 'vibrato delay');
    bounded(voice.vibrato.attack, 0, 5, 'vibrato attack');
  }
  if (!Array.isArray(voice.zones) || voice.zones.length < 1 || voice.zones.length > 16) {
    throw new Error('SampledVoice needs 1-16 zones');
  }
}

function makeRng(seed: number): () => number {
  let s = (seed >>> 0) || 1;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return ((s >>> 0) / 4294967296) * 2 - 1;
  };
}

class FormantBiquad {
  private b0 = 1;
  private b1 = 0;
  private b2 = 0;
  private a1 = 0;
  private a2 = 0;
  private z1 = 0;
  private z2 = 0;

  constructor(type: 'bandpass' | 'lowpass' | 'peaking', freq: number, q: number, rate: number, gainDb = 0) {
    const w0 = (2 * Math.PI * Math.min(freq, rate * 0.44)) / rate;
    const cos = Math.cos(w0);
    const sin = Math.sin(w0);
    const alpha = sin / (2 * Math.max(0.25, q));
    let b0 = 1, b1 = 0, b2 = 0, a0 = 1, a1 = 0, a2 = 0;
    if (type === 'bandpass') {
      b0 = alpha; b1 = 0; b2 = -alpha;
      a0 = 1 + alpha; a1 = -2 * cos; a2 = 1 - alpha;
    } else if (type === 'lowpass') {
      b0 = (1 - cos) * 0.5; b1 = 1 - cos; b2 = (1 - cos) * 0.5;
      a0 = 1 + alpha; a1 = -2 * cos; a2 = 1 - alpha;
    } else {
      const A = Math.pow(10, gainDb / 40);
      b0 = 1 + alpha * A; b1 = -2 * cos; b2 = 1 - alpha * A;
      a0 = 1 + alpha / A; a1 = -2 * cos; a2 = 1 - alpha / A;
    }
    this.b0 = b0 / a0;
    this.b1 = b1 / a0;
    this.b2 = b2 / a0;
    this.a1 = a1 / a0;
    this.a2 = a2 / a0;
  }

  process(x: number): number {
    const y = this.b0 * x + this.z1;
    this.z1 = this.b1 * x - this.a1 * y + this.z2;
    this.z2 = this.b2 * x - this.a2 * y;
    return y;
  }
}

/**
 * Align a loop region `[startSec, endSec]` to exact integer cycles of `rootHz`
 * so looped sustained samples never click or buzz at the wrap boundary.
 */
function alignLoopWindow(
  rootHz: number,
  durationSec: number,
  loopStart?: number,
  loopEnd?: number,
): { start: number; end: number } | null {
  if (loopStart === undefined || loopEnd === undefined || loopEnd <= loopStart) return null;
  const period = 1 / Math.max(20, rootHz);
  const startCycles = Math.max(1, Math.round(loopStart / period));
  let endCycles = Math.round(loopEnd / period);
  const maxCycles = Math.floor((durationSec - 0.02) / period);
  if (endCycles > maxCycles) endCycles = maxCycles;
  if (endCycles <= startCycles + 4) return null;
  return { start: startCycles * period, end: endCycles * period };
}

/**
 * Synthesize clean, band-limited acoustic PCM buffers using physical modeling:
 * - `plucked_string`: Karplus-Strong medieval lute / acoustic guitar with warm wood resonance
 * - `wind_reed`: Singing medieval wooden flute / Celtic whistle with soft chiff attack
 * - `bagpipe`: Band-limited Highland chanter with nasal woodwind formants & warm drone
 * - `bowed_string`: Band-limited medieval fiddle / cello with wooden body resonance
 * - `horn`: Warm medieval hunting horn with brassy harmonic flare
 */
export function bakeProceduralSample(
  sampleRate: number,
  rootHz: number,
  params: Extract<SampleSource, { kind: 'procedural' }>,
): Float32Array {
  const length = Math.max(256, Math.min(Math.round(params.duration * sampleRate), sampleRate * 10));
  const out = new Float32Array(length);
  const rand = makeRng(Math.round(rootHz * 100) + params.model.length * 997);
  const brightness = Math.max(0, Math.min(1, params.brightness));
  const damping = Math.max(0, Math.min(1, params.damping));
  const breath = Math.max(0, Math.min(1, params.breath));
  const body = Math.max(0, Math.min(1, params.body));
  const drone = Math.max(0, Math.min(1, params.drone));
  const twoPi = 2 * Math.PI;

  if (params.model === 'plucked_string') {
    // Warm, natural Karplus-Strong plucked lute / acoustic guitar.
    const period = sampleRate / rootHz;
    const delayLen = Math.max(4, Math.floor(period));
    const frac = period - delayLen;
    const ring = new Float32Array(delayLen + 2);
    const pickPos = Math.max(2, Math.floor(delayLen * (0.18 + 0.16 * (1 - brightness))));
    const exciteLp = new FormantBiquad('lowpass', 1400 + brightness * 3800, 0.7, sampleRate);
    // Smooth finger-pluck excitation (blended triangle + soft filtered noise)
    for (let i = 0; i < delayLen; i++) {
      const tri = i < pickPos ? i / pickPos : (delayLen - i) / Math.max(1, delayLen - pickPos);
      const raw = (tri * 2 - 1) * 0.65 + rand() * 0.35;
      ring[i] = exciteLp.process(raw);
    }
    for (let i = delayLen - 1; i >= pickPos; i--) {
      ring[i] -= ring[i - pickPos] * 0.35;
    }
    const body1 = new FormantBiquad('bandpass', 210, 2.2, sampleRate);
    const body2 = new FormantBiquad('bandpass', 460, 2.5, sampleRate);
    const warmOut = new FormantBiquad('lowpass', 2800 + brightness * 3400, 0.7, sampleRate);
    const decay = 0.9982 - damping * 0.0042;
    const blend = 0.42 + brightness * 0.30;
    let idx = 0;
    let prev = 0;
    for (let i = 0; i < length; i++) {
      const nextIdx = (idx + 1) % delayLen;
      const cur = ring[idx];
      const nxt = ring[nextIdx];
      const interp = cur * (1 - frac) + nxt * frac;
      const filtered = decay * (interp * blend + prev * (1 - blend));
      prev = interp;
      ring[idx] = filtered;
      idx = nextIdx;
      const res = body1.process(filtered) * 0.45 + body2.process(filtered) * 0.28;
      const mixed = filtered * (1 - body * 0.25) + res * (0.25 + body * 0.65);
      // Gentle 2ms pluck attack ramp to avoid click
      const atk = Math.min(1, i / (sampleRate * 0.0025));
      out[i] = warmOut.process(mixed) * atk;
    }
  } else if (params.model === 'wind_reed') {
    // Pure, singing medieval wooden flute / Celtic whistle.
    const chiffFilter = new FormantBiquad('bandpass', rootHz * 2.2, 2.8, sampleRate);
    const airFilter = new FormantBiquad('bandpass', rootHz * 2.8 + 600, 1.8, sampleRate);
    const warmLp = new FormantBiquad('lowpass', 2400 + brightness * 2800, 0.7, sampleRate);
    const harmonics = [
      1.0,
      0.26 + brightness * 0.16,
      0.08 + brightness * 0.10,
      0.03 + brightness * 0.05,
      0.01 + brightness * 0.02,
    ];
    for (let i = 0; i < length; i++) {
      const t = i / sampleRate;
      const onset = Math.min(1, t / 0.04);
      const chiffEnv = Math.exp(-t * 36) * (1 - Math.exp(-t * 240));
      const w = twoPi * rootHz * t;
      let tone = 0;
      for (let h = 0; h < harmonics.length; h++) {
        tone += harmonics[h] * Math.sin(w * (h + 1));
      }
      const n = rand();
      const chiff = chiffFilter.process(n) * chiffEnv * (0.22 + breath * 0.7);
      const air = airFilter.process(n) * (0.015 + breath * 0.08) * onset;
      out[i] = warmLp.process(tone * 0.62 * onset + chiff + air);
    }
  } else if (params.model === 'bagpipe') {
    // Musical Highland bagpipes: band-limited double-reed chanter harmonics + soft warm drone.
    const f1 = new FormantBiquad('peaking', 960, 2.2, sampleRate, 4.5);
    const f2 = new FormantBiquad('peaking', 2050, 2.5, sampleRate, 3.5 * (0.4 + brightness * 0.6));
    const chanterLp = new FormantBiquad('lowpass', 2500 + brightness * 1800, 0.75, sampleRate);
    const droneLp = new FormantBiquad('lowpass', 780 + brightness * 350, 0.7, sampleRate);
    // Double-reed chanter harmonic weights (rich odd+even woodwind reed, cleanly band-limited)
    const chanterH = [0.75, 0.92, 0.78, 0.58, 0.44, 0.30, 0.20, 0.12, 0.07, 0.04];
    const droneH = [0.85, 0.52, 0.32, 0.18, 0.09];
    for (let i = 0; i < length; i++) {
      const t = i / sampleRate;
      const onset = Math.min(1, t / 0.022);
      const w = twoPi * rootHz * t;
      let reed = 0;
      for (let h = 0; h < chanterH.length; h++) {
        reed += chanterH[h] * Math.sin(w * (h + 1));
      }
      const chanter = chanterLp.process(f2.process(f1.process(reed * 0.32))) * onset;
      let droneSig = 0;
      if (drone > 0.001) {
        let d = 0;
        const wd = w * 0.5; // octave below chanter
        for (let h = 0; h < droneH.length; h++) {
          d += droneH[h] * Math.sin(wd * (h + 1));
        }
        droneSig = droneLp.process(d * 0.25) * drone * 0.42 * onset;
      }
      out[i] = chanter + droneSig;
    }
  } else if (params.model === 'bowed_string') {
    // Warm, woody medieval fiddle / cello bass (band-limited harmonics, zero sawtooth buzz).
    const body1 = new FormantBiquad('peaking', 260, 1.8, sampleRate, 4.0 * body);
    const body2 = new FormantBiquad('peaking', 520, 2.0, sampleRate, 3.0 * body);
    const warmLp = new FormantBiquad('lowpass', 1600 + brightness * 2000, 0.7, sampleRate);
    const stringH = [1.0, 0.58, 0.34, 0.20, 0.12, 0.07, 0.04, 0.02];
    for (let i = 0; i < length; i++) {
      const t = i / sampleRate;
      const bowEnv = Math.min(1, t / 0.065);
      const w = twoPi * rootHz * t;
      let tone = 0;
      for (let h = 0; h < stringH.length; h++) {
        tone += stringH[h] * Math.sin(w * (h + 1));
      }
      out[i] = warmLp.process(body2.process(body1.process(tone * 0.48))) * bowEnv;
    }
  } else {
    // Warm medieval hunting horn.
    const flare = new FormantBiquad('peaking', 720 + brightness * 420, 1.8, sampleRate, 4.5);
    const lp = new FormantBiquad('lowpass', 1700 + brightness * 2200, 0.75, sampleRate);
    for (let i = 0; i < length; i++) {
      const t = i / sampleRate;
      const lip = Math.min(1, t / 0.055);
      const w = twoPi * rootHz * t;
      const brass =
        Math.sin(w) * 0.72 +
        Math.sin(2 * w) * (0.42 * lip) +
        Math.sin(3 * w) * (0.24 * lip * brightness) +
        Math.sin(4 * w) * (0.12 * lip * brightness) +
        Math.sin(5 * w) * (0.06 * lip * brightness);
      out[i] = lp.process(flare.process(brass * 0.55));
    }
  }

  let peak = 0;
  for (let i = 0; i < length; i++) {
    const a = Math.abs(out[i]);
    if (a > peak) peak = a;
  }
  if (peak > 1e-6) {
    const scale = 0.85 / peak;
    for (let i = 0; i < length; i++) out[i] *= scale;
  }
  return out;
}

/**
 * Execute a declarative `@PCM/<name>` recipe authored in Rune, producing a mono PCM buffer.
 */
export function bakePcmRecipe(
  sampleRate: number,
  rootHz: number,
  duration: number,
  steps: PcmStep[],
): Float32Array {
  const length = Math.max(256, Math.min(Math.round(duration * sampleRate), sampleRate * 10));
  const out = new Float32Array(length);
  const rand = makeRng(Math.round(rootHz * 100) + steps.length * 1319);
  const twoPi = 2 * Math.PI;

  for (const step of steps) {
    if (step.op === 'harmonics') {
      const freq = rootHz * step.ratio;
      const lp = step.cutoff ? new FormantBiquad('lowpass', step.cutoff, 0.75, sampleRate) : null;
      const atkSamples = Math.max(1, step.attack * sampleRate);
      for (let i = 0; i < length; i++) {
        const t = i / sampleRate;
        const env = step.attack > 0 ? Math.min(1, i / atkSamples) : 1;
        const w = twoPi * freq * t;
        let s = 0;
        for (let h = 0; h < step.weights.length; h++) {
          const hFreq = freq * (h + 1);
          if (hFreq >= sampleRate * 0.45) break;
          s += step.weights[h] * Math.sin(w * (h + 1));
        }
        const shaped = lp ? lp.process(s) : s;
        out[i] += shaped * step.level * env;
      }
    } else if (step.op === 'pluck') {
      const period = sampleRate / rootHz;
      const delayLen = Math.max(4, Math.floor(period));
      const frac = period - delayLen;
      const ring = new Float32Array(delayLen + 2);
      const pickPos = Math.max(2, Math.floor(delayLen * step.pick));
      const exciteLp = new FormantBiquad('lowpass', 1400 + step.brightness * 3800, 0.7, sampleRate);
      for (let i = 0; i < delayLen; i++) {
        const tri = i < pickPos ? i / pickPos : (delayLen - i) / Math.max(1, delayLen - pickPos);
        ring[i] = exciteLp.process((tri * 2 - 1) * 0.65 + rand() * 0.35);
      }
      for (let i = delayLen - 1; i >= pickPos; i--) {
        ring[i] -= ring[i - pickPos] * 0.35;
      }
      const decay = 0.9982 - step.damping * 0.0042;
      const blend = 0.42 + step.brightness * 0.30;
      let idx = 0;
      let prev = 0;
      for (let i = 0; i < length; i++) {
        const nextIdx = (idx + 1) % delayLen;
        const interp = ring[idx] * (1 - frac) + ring[nextIdx] * frac;
        const filtered = decay * (interp * blend + prev * (1 - blend));
        prev = interp;
        ring[idx] = filtered;
        idx = nextIdx;
        const atk = Math.min(1, i / (sampleRate * 0.0025));
        out[i] += filtered * step.level * atk;
      }
    } else if (step.op === 'chiff') {
      const bp = new FormantBiquad('bandpass', step.freq, step.q, sampleRate);
      for (let i = 0; i < length; i++) {
        const t = i / sampleRate;
        const env = Math.exp(-t * step.decay) * (1 - Math.exp(-t * 240));
        out[i] += bp.process(rand()) * env * step.level;
      }
    } else if (step.op === 'air') {
      const bp = new FormantBiquad('bandpass', step.freq, step.q, sampleRate);
      const atkSamples = Math.max(1, step.attack * sampleRate);
      for (let i = 0; i < length; i++) {
        const env = step.attack > 0 ? Math.min(1, i / atkSamples) : 1;
        out[i] += bp.process(rand()) * step.level * env;
      }
    } else if (step.op === 'formant') {
      const kind = step.kind === 'bandpass' ? 'bandpass' : 'peaking';
      const f = new FormantBiquad(kind, step.freq, step.q, sampleRate, step.gain);
      for (let i = 0; i < length; i++) out[i] = f.process(out[i]);
    } else if (step.op === 'body') {
      const bp = new FormantBiquad('bandpass', step.freq, step.q, sampleRate);
      const dry = 1 - step.mix * 0.35;
      for (let i = 0; i < length; i++) {
        out[i] = out[i] * dry + bp.process(out[i]) * step.mix;
      }
    } else if (step.op === 'filter') {
      const kind = step.kind === 'bandpass' ? 'bandpass' : 'lowpass';
      const f = new FormantBiquad(kind, step.cutoff, step.q, sampleRate);
      for (let i = 0; i < length; i++) out[i] = f.process(out[i]);
    } else if (step.op === 'normalize') {
      let peak = 0;
      for (let i = 0; i < length; i++) {
        const a = Math.abs(out[i]);
        if (a > peak) peak = a;
      }
      if (peak > 1e-6) {
        const scale = step.peak / peak;
        for (let i = 0; i < length; i++) out[i] *= scale;
      }
    }
  }
  return out;
}

function base64ToArrayBuffer(b64: string): ArrayBuffer {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes.buffer;
}

function resolveSampleBuffer(ctx: AudioContext, zone: SampledZone): CachedSample {
  const cache = getCache(ctx);
  const key = zoneKey(zone);
  const existing = cache.get(key);
  if (existing) return existing;

  const entry: CachedSample = {};
  cache.set(key, entry);

  if (zone.source.kind === 'procedural') {
    const pcm = bakeProceduralSample(ctx.sampleRate, zone.root_hz, zone.source);
    const buffer = ctx.createBuffer(1, pcm.length, ctx.sampleRate);
    buffer.getChannelData(0).set(pcm);
    entry.buffer = buffer;
    const aligned = alignLoopWindow(zone.root_hz, zone.source.duration, zone.loop_start, zone.loop_end);
    if (aligned) {
      entry.loopStart = aligned.start;
      entry.loopEnd = aligned.end;
    }
    return entry;
  }

  if (zone.source.kind === 'pcm') {
    const pcm = bakePcmRecipe(ctx.sampleRate, zone.root_hz, zone.source.duration, zone.source.steps);
    const buffer = ctx.createBuffer(1, pcm.length, ctx.sampleRate);
    buffer.getChannelData(0).set(pcm);
    entry.buffer = buffer;
    const aligned = alignLoopWindow(zone.root_hz, zone.source.duration, zone.loop_start, zone.loop_end);
    if (aligned) {
      entry.loopStart = aligned.start;
      entry.loopEnd = aligned.end;
    }
    return entry;
  }

  const nativeDecode = (globalThis as NativeBridge).__runeAudioDecodeSample;
  if (typeof nativeDecode === 'function') {
    const id = nextNativeSampleId++;
    nativeDecode(id, zone.source.format, zone.source.data_base64);
    entry.nativeId = id;
    entry.loopStart = zone.loop_start;
    entry.loopEnd = zone.loop_end;
    return entry;
  }

  if (typeof ctx.decodeAudioData === 'function') {
    const raw = base64ToArrayBuffer(zone.source.data_base64);
    entry.loopStart = zone.loop_start;
    entry.loopEnd = zone.loop_end;
    entry.decoding = ctx
      .decodeAudioData(raw)
      .then((decoded) => {
        entry.buffer = decoded;
        return decoded;
      })
      .catch(() => null);
  }
  return entry;
}

/** Pre-warm procedural and encoded buffers when a score is registered or started. */
export function prewarmSampledVoices(
  ctx: AudioContext,
  voices?: Record<string, SampledVoiceDefinition>,
): void {
  if (!voices) return;
  for (const voice of Object.values(voices)) {
    for (const zone of voice.zones) {
      resolveSampleBuffer(ctx, zone);
    }
  }
}

function selectZone(zones: SampledZone[], frequency: number): SampledZone {
  for (const zone of zones) {
    const lowOk = zone.low_hz === undefined || frequency >= zone.low_hz * 0.99;
    const highOk = zone.high_hz === undefined || frequency <= zone.high_hz * 1.01;
    if (lowOk && highOk) return zone;
  }
  let best = zones[0];
  let bestDist = Math.abs(Math.log2(frequency / best.root_hz));
  for (let i = 1; i < zones.length; i++) {
    const dist = Math.abs(Math.log2(frequency / zones[i].root_hz));
    if (dist < bestDist) {
      bestDist = dist;
      best = zones[i];
    }
  }
  return best;
}

function applyEnvelope(param: AudioParam, env: VoiceEnvelope, time: number, gate: number, peak: number): void {
  const scale = Math.min(1, gate / Math.max(0.000001, env.attack + env.decay));
  const attack = env.attack * scale;
  const decay = env.decay * scale;
  param.setValueAtTime(0, time);
  if (attack > 0) param.linearRampToValueAtTime(peak, time + attack);
  else param.setValueAtTime(peak, time);
  if (decay > 0) param.linearRampToValueAtTime(peak * env.sustain, time + attack + decay);
  else param.setValueAtTime(peak * env.sustain, time + attack);
  param.setValueAtTime(peak * env.sustain, time + gate);
  if (env.release > 0) param.linearRampToValueAtTime(0, time + gate + env.release);
  else param.setValueAtTime(0, time + gate);
}

function makeFilter(ctx: AudioContext, def: VoiceFilter, time: number, gate: number): BiquadFilterNode {
  const node = ctx.createBiquadFilter();
  node.type = def.type;
  const ceiling = ctx.sampleRate * 0.45;
  node.frequency.setValueAtTime(Math.min(def.start ?? def.cutoff, ceiling), time);
  if (def.start !== undefined && def.attack > 0) {
    node.frequency.exponentialRampToValueAtTime(
      Math.min(def.cutoff, ceiling),
      time + Math.min(gate, def.attack),
    );
  } else {
    node.frequency.setValueAtTime(Math.min(def.cutoff, ceiling), time);
  }
  node.Q.setValueAtTime(def.q, time);
  return node;
}

/** Play a note on a `@SampledVoice` (MP3/WAV sample or physical-modeling PCM buffer). */
export function playSampledVoice(
  ctx: AudioContext,
  voice: SampledVoiceDefinition,
  frequency: number,
  time: number,
  gate: number,
  destination: AudioNode,
  chordGain = 1,
  bpm = 120,
): void {
  if (!Number.isFinite(frequency) || frequency <= 0 || !Number.isFinite(gate) || gate <= 0) {
    throw new Error('SampledVoice needs a positive finite pitch and note duration');
  }
  const zone = selectZone(voice.zones, frequency);
  const cached = resolveSampleBuffer(ctx, zone);
  if (!cached.buffer && cached.nativeId === undefined) {
    return;
  }

  const amplitude = ctx.createGain();
  applyEnvelope(amplitude.gain, voice.envelope, time, gate, voice.volume * zone.gain * chordGain);
  amplitude.connect(destination);

  let target: AudioNode = amplitude;
  const stopAt = time + gate + voice.envelope.release + 0.02;

  const addFilter = (def: VoiceFilter, next: AudioNode): AudioNode => {
    const filter = makeFilter(ctx, def, time, gate);
    filter.connect(next);
    if (def.lfo && (def.lfo.depth ?? 1) > 0) {
      const lfoDepth = def.lfo.depth ?? 1;
      const lfo = ctx.createOscillator();
      const depth = ctx.createGain();
      lfo.type = def.lfo.wave ?? 'sine';
      lfo.frequency.setValueAtTime(filterLfoRate(def.lfo, bpm), time);
      depth.gain.setValueAtTime(lfoDepth * 1200, time);
      lfo.connect(depth);
      depth.connect(filter.detune);
      lfo.start(time);
      lfo.stop(stopAt);
    }
    return filter;
  };

  if (voice.effects) target = addFilter(voice.effects.filter, target);
  if (voice.filter) target = addFilter(voice.filter, target);

  const source = ctx.createBufferSource();
  if (cached.nativeId !== undefined) {
    (source as unknown as { __nativeBufferId?: number }).__nativeBufferId = cached.nativeId;
  } else if (cached.buffer) {
    source.buffer = cached.buffer;
  }

  const rate = (frequency / zone.root_hz) * Math.pow(2, zone.tuning / 1200);
  source.playbackRate.setValueAtTime(Math.max(0.05, Math.min(16, rate)), time);
  const ls = cached.loopStart ?? zone.loop_start;
  const le = cached.loopEnd ?? zone.loop_end;
  if (ls !== undefined && le !== undefined && le > ls) {
    source.loop = true;
    source.loopStart = ls;
    source.loopEnd = le;
  }
  source.connect(target);

  if (voice.vibrato && voice.vibrato.depth > 0 && source.detune) {
    const lfo = ctx.createOscillator();
    const depth = ctx.createGain();
    lfo.type = 'sine';
    lfo.frequency.setValueAtTime(voice.vibrato.rate, time);
    const delayAt = time + voice.vibrato.delay;
    depth.gain.setValueAtTime(0, time);
    depth.gain.setValueAtTime(0, delayAt);
    if (voice.vibrato.attack > 0) {
      depth.gain.linearRampToValueAtTime(voice.vibrato.depth, delayAt + voice.vibrato.attack);
    } else {
      depth.gain.setValueAtTime(voice.vibrato.depth, delayAt);
    }
    lfo.connect(depth);
    depth.connect(source.detune);
    lfo.start(time);
    lfo.stop(stopAt);
  }

  source.start(time);
  source.stop(stopAt);
}
