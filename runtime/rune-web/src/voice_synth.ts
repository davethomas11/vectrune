import { filterLfoRate, validateFilterLfo } from './filter_lfo';
import type { VoiceDefinition, VoiceEnvelope, VoiceFilter } from './types';

const noiseBuffers = new WeakMap<AudioContext, AudioBuffer>();

function bounded(value: number, low: number, high: number, label: string): void {
  if (!Number.isFinite(value) || value < low || value > high)
    throw new Error(`Voice ${label} must be between ${low} and ${high}`);
}
function validateEnvelope(env: VoiceEnvelope): void {
  for (const key of ['attack', 'decay', 'release'] as const) bounded(env[key], 0, 5, key);
  bounded(env.sustain, 0, 1, 'sustain');
}
function validateFilter(filter: VoiceFilter): void {
  if (!['lowpass', 'highpass', 'bandpass', 'notch'].includes(filter.type)) throw new Error('Unknown voice filter');
  bounded(filter.cutoff, 20, 20000, 'filter cutoff');
  bounded(filter.q, .1, 10, 'filter q');
  bounded(filter.attack, 0, 5, 'filter attack');
  if (filter.start !== undefined) bounded(filter.start, 20, 20000, 'filter start');
  if (filter.lfo !== undefined) validateFilterLfo(filter.lfo);
}
export function validateVoice(voice: VoiceDefinition): void {
  bounded(voice.volume, 0, .5, 'volume');
  validateEnvelope(voice.envelope);
  if (Object.keys(voice.envelopes).length > 8) throw new Error('Voice supports at most eight envelopes');
  for (const env of Object.values(voice.envelopes)) validateEnvelope(env);
  if (voice.filter) validateFilter(voice.filter);
  if (voice.effects) validateFilter(voice.effects.filter);
  if (voice.vibrato) {
    bounded(voice.vibrato.rate, .1, 12, 'vibrato rate');
    bounded(voice.vibrato.depth, 0, 50, 'vibrato depth');
    bounded(voice.vibrato.delay, 0, 10, 'vibrato delay');
    bounded(voice.vibrato.attack, 0, 5, 'vibrato attack');
  }
  if (voice.layers.length < 1 || voice.layers.length > 8 ||
      !voice.layers.some(layer => layer.level > 0)) throw new Error('Voice needs 1-8 audible layers');
  if (voice.fm) {
    bounded(voice.fm.ratio, .125, 16, 'modulator ratio');
    bounded(voice.fm.depth, 0, 8, 'modulator depth');
    validateEnvelope(voice.fm.envelope);
    if (!voice.layers.some(layer => layer.kind === 'oscillator' && layer.level > 0))
      throw new Error('Voice FM needs an oscillator layer with a positive level');
  }
  for (const layer of voice.layers) {
    if (layer.kind !== 'noise' && layer.kind !== 'oscillator') throw new Error('Unknown voice layer');
    if (layer.kind === 'oscillator' && !['sine', 'triangle', 'sawtooth', 'square'].includes(layer.wave ?? ''))
      throw new Error('Unknown voice waveform');
    if (layer.kind === 'noise' && (layer.ratio !== 1 || layer.detune !== 0))
      throw new Error('Noise layers do not have ratio or detune');
    bounded(layer.ratio, .125, 16, 'ratio');
    bounded(layer.detune, -100, 100, 'detune');
    bounded(layer.level, 0, 1, 'layer level');
    if (layer.envelope && !Object.prototype.hasOwnProperty.call(voice.envelopes, layer.envelope))
      throw new Error(`Unknown voice envelope: ${layer.envelope}`);
    if (layer.filter) validateFilter(layer.filter);
  }
}

function envelope(param: AudioParam, env: VoiceEnvelope, time: number, gate: number, peak: number): void {
  const scale = Math.min(1, gate / Math.max(.000001, env.attack + env.decay));
  const attack = env.attack * scale, decay = env.decay * scale;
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
  const ceiling = ctx.sampleRate * .45;
  node.frequency.setValueAtTime(Math.min(def.start ?? def.cutoff, ceiling), time);
  if (def.start !== undefined && def.attack > 0)
    node.frequency.exponentialRampToValueAtTime(Math.min(def.cutoff, ceiling), time + Math.min(gate, def.attack));
  else node.frequency.setValueAtTime(Math.min(def.cutoff, ceiling), time);
  node.Q.setValueAtTime(def.q, time);
  return node;
}
function noiseBuffer(ctx: AudioContext): AudioBuffer {
  const cached = noiseBuffers.get(ctx);
  if (cached) return cached;
  const buffer = ctx.createBuffer(1, Math.ceil(ctx.sampleRate), ctx.sampleRate);
  const data = buffer.getChannelData(0);
  for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
  noiseBuffers.set(ctx, buffer);
  return buffer;
}

/** Additive/subtractive voice; the score's note gate and mix routing stay unchanged. */
export function playModeledVoice(
  ctx: AudioContext, voice: VoiceDefinition, frequency: number, time: number,
  gate: number, destination: AudioNode, chordGain = 1, bpm = 120,
): void {
  scheduleVoice(ctx, voice, frequency, time, gate, destination, chordGain, false, bpm);
}

/** Start an audition note with a gate that ends at key-up. */
export function holdModeledVoice(
  ctx: AudioContext, voice: VoiceDefinition, frequency: number, destination: AudioNode,
  gain: number, bpm = 120,
): () => void {
  return scheduleVoice(ctx, voice, frequency, ctx.currentTime, 60, destination, gain, true, bpm)
    ?? (() => {});
}

function scheduleVoice(
  ctx: AudioContext, voice: VoiceDefinition, frequency: number, time: number,
  gate: number, destination: AudioNode, chordGain: number, held: boolean, bpm: number,
): (() => void) | undefined {
  if (!Number.isFinite(frequency) || frequency <= 0 || !Number.isFinite(gate) || gate <= 0)
    throw new Error('Voice needs a positive finite pitch and note duration');
  const amplitude = ctx.createGain();
  envelope(amplitude.gain, voice.envelope, time, gate, voice.volume * chordGain);
  amplitude.connect(destination);
  const nodes: AudioNode[] = [amplitude];
  const modulators: OscillatorNode[] = [];
  const addFilter = (def: VoiceFilter, target: AudioNode): AudioNode => {
    const filter = makeFilter(ctx, def, time, gate);
    filter.connect(target);
    nodes.push(filter);
    if (def.lfo && (def.lfo.depth ?? 1) > 0) {
      const modulator = ctx.createOscillator();
      const amount = ctx.createGain();
      modulator.type = def.lfo.wave ?? 'sine';
      modulator.frequency.setValueAtTime(filterLfoRate(def.lfo, bpm), time);
      amount.gain.setValueAtTime((def.lfo.depth ?? 1) * 1200, time);
      modulator.connect(amount);
      amount.connect(filter.detune);
      modulators.push(modulator);
      nodes.push(amount);
    }
    return filter;
  };
  const effectsOutput = voice.effects ? addFilter(voice.effects.filter, amplitude) : amplitude;
  const root = voice.filter ? addFilter(voice.filter, effectsOutput) : effectsOutput;
  const sources: AudioScheduledSourceNode[] = [];
  const oscillators: OscillatorNode[] = [];
  let carrierPitch = 0;
  const gates = held ? [{ param: amplitude.gain, env: voice.envelope, peak: voice.volume * chordGain }] : [];
  const total = voice.layers.reduce((sum, layer) => sum + layer.level, 0);
  const end = time + gate + voice.envelope.release + .005;
  for (const layer of voice.layers) {
    if (layer.level === 0) continue;
    let source: OscillatorNode | AudioBufferSourceNode;
    if (layer.kind === 'oscillator') {
      const pitch = frequency * layer.ratio * Math.pow(2, layer.detune / 1200);
      if (pitch >= ctx.sampleRate * .49) continue;
      if (!layer.wave) throw new Error('Voice oscillator needs a waveform');
      const oscillator = ctx.createOscillator();
      oscillator.type = layer.wave;
      oscillator.frequency.setValueAtTime(pitch, time);
      if (!oscillators.length) carrierPitch = pitch;
      oscillators.push(oscillator); source = oscillator;
    } else {
      const noise = ctx.createBufferSource();
      noise.buffer = noiseBuffer(ctx); noise.loop = true; source = noise;
    }
    const level = ctx.createGain();
    const env = layer.envelope ? voice.envelopes[layer.envelope] : undefined;
    if (env) {
      envelope(level.gain, env, time, gate, layer.level / total);
      if (held) gates.push({ param: level.gain, env, peak: layer.level / total });
    }
    else level.gain.setValueAtTime(layer.level / total, time);
    if (layer.filter) {
      source.connect(addFilter(layer.filter, level));
    } else source.connect(level);
    level.connect(root);
    nodes.push(level); sources.push(source);
  }
  const fm = voice.fm;
  const modulatorPitch = carrierPitch * (fm?.ratio ?? 0);
  if (fm && oscillators.length && modulatorPitch < ctx.sampleRate * .45) {
    const deviation = Math.min(fm.depth * modulatorPitch, ctx.sampleRate * .48 - carrierPitch);
    if (deviation > 0) {
      const modulator = ctx.createOscillator();
      modulator.frequency.setValueAtTime(modulatorPitch, time);
      const depth = ctx.createGain();
      envelope(depth.gain, fm.envelope, time, gate, deviation);
      if (held) gates.push({ param: depth.gain, env: fm.envelope, peak: deviation });
      modulator.connect(depth);
      depth.connect(oscillators[0].frequency);
      nodes.push(depth);
      modulators.push(modulator);
    }
  }
  const vibrato = voice.vibrato;
  if (vibrato && vibrato.depth > 0 && vibrato.delay < gate && oscillators.length) {
    const modulator = ctx.createOscillator();
    modulator.type = 'sine'; modulator.frequency.setValueAtTime(vibrato.rate, time);
    const depth = ctx.createGain();
    depth.gain.setValueAtTime(0, time);
    depth.gain.setValueAtTime(0, time + vibrato.delay);
    const bloom = Math.min(vibrato.attack, gate - vibrato.delay);
    if (bloom > 0) depth.gain.linearRampToValueAtTime(vibrato.depth, time + vibrato.delay + bloom);
    else depth.gain.setValueAtTime(vibrato.depth, time + vibrato.delay);
    modulator.connect(depth);
    for (const oscillator of oscillators) depth.connect(oscillator.detune);
    nodes.push(depth);
    modulators.push(modulator);
  }
  // Publish native modulation before carrier snapshots; Web Audio uses the same graph.
  for (const modulator of modulators) { modulator.start(time); modulator.stop(end); }
  let pending = sources.length;
  const cleanup = () => {
    for (const node of nodes) node.disconnect();
    for (const modulator of modulators) modulator.disconnect();
  };
  if (!pending) { cleanup(); return; }
  for (const source of sources) {
    source.onended = () => { source.disconnect(); if (--pending === 0) cleanup(); };
    source.start(time); source.stop(end);
  }
  if (!held) return;
  let released = false;
  return () => {
    const now = ctx.currentTime;
    if (released || now >= time + gate || pending === 0) return;
    released = true;
    const age = Math.max(0, now - time);
    for (const { param, env, peak } of gates) {
      const value = age < env.attack ? age / env.attack
        : age < env.attack + env.decay ? 1 - (1 - env.sustain) * (age - env.attack) / env.decay
        : env.sustain;
      if (typeof param.cancelAndHoldAtTime === 'function') param.cancelAndHoldAtTime(now);
      else {
        param.cancelScheduledValues(now);
        param.setValueAtTime(peak * value, now);
      }
      const release = Math.max(.005, env.release);
      param.linearRampToValueAtTime(0, now + release);
    }
    const stop = now + Math.max(.005, voice.envelope.release) + .005;
    for (const source of sources) source.stop(stop);
    for (const modulator of modulators) modulator.stop(stop);
  };
}
