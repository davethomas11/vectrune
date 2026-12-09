import { buildMusicEffectsBus, getAudioContext, parseNoteToFreq } from './audio';
import type { MusicEffectsConfig, VoiceDefinition } from './types';
import { audioPresentationTime } from './music_clock';
import { filterLfoRate } from './filter_lfo';
import { holdModeledVoice, playModeledVoice, validateVoice } from './voice_synth';

type Note = { channel: string; pitch: string; voice: VoiceDefinition; steps?: number };
type Sequence = {
  steps: Note[][];
  bpm: number;
  steps_per_bar?: number;
  effects: MusicEffectsConfig;
  gain: number;
  scope?: string;
  clock?: boolean;
};

const scheduleIntervalMs = 20;
const scheduleAhead = .15;
const minimumLeadTime = .005;

export class AudioPreview {
  private analyser?: AnalyserNode;
  private input?: GainNode;
  private bus: ReturnType<typeof buildMusicEffectsBus> = null;
  private channels = new Map<string, GainNode>();
  private loopChannels = new Map<string, GainNode>();
  private muted = new Set<string>();
  private held = new Map<string, () => void>();
  private timer?: ReturnType<typeof setInterval>;
  private clockFrame?: number;
  private sequence?: Sequence;
  private origin = 0;
  private scheduled = 0;
  private frame = 0;
  private outputGain = 1;
  private bpm = 120;
  private scopeId = '';
  private effectsKey = '';
  private suspended?: (reason: 'hidden' | 'blur') => void;

  constructor() {
    document.addEventListener('visibilitychange', () => { if (document.hidden) this.suspend(); });
    window.addEventListener('pagehide', () => this.suspend());
    window.addEventListener('blur', () => {
      this.releaseAll();
      this.suspended?.('blur');
    });
  }

  onSuspend(callback: (reason: 'hidden' | 'blur') => void): void {
    this.suspended = callback;
  }

  private suspend(): void {
    this.stop();
    this.suspended?.('hidden');
  }

  configure(effects: MusicEffectsConfig, bpm: number, gain: number, scopeId = '', start?: number): void {
    const audio = getAudioContext();
    if (!audio) return;
    this.scopeId = scopeId;
    this.bpm = bpm;
    this.outputGain = Math.max(0, Math.min(Number.isFinite(gain) ? gain : 1, 1));
    if (!this.analyser) {
      this.analyser = audio.createAnalyser();
      this.analyser.fftSize = 1024;
      this.input = audio.createGain();
      const limiter = audio.createDynamicsCompressor();
      this.analyser.connect(limiter);
      limiter.connect(audio.destination);
    }
    const input = this.input!;
    input.gain.value = this.outputGain;
    const key = JSON.stringify([effects, bpm]);
    if (key !== this.effectsKey || start !== undefined) {
      input.disconnect();
      this.bus?.cleanup();
      this.bus = buildMusicEffectsBus(audio, { effects }, ['lead'], this.analyser, { start: start ?? audio.currentTime, bpm });
      input.connect(this.bus?.channelGains.lead ?? this.analyser);
      this.effectsKey = key;
    }
    if (scopeId && !this.frame) this.paint();
  }

  private output(audio: AudioContext, channel: string, loop: boolean): GainNode {
    if (!this.input) this.configure({}, 120, this.outputGain);
    const mixer = loop ? this.loopChannels : this.channels;
    let out = mixer.get(channel);
    if (!out) {
      out = audio.createGain();
      out.connect(this.input!);
      mixer.set(channel, out);
    }
    return out;
  }

  mute(channels: string[]): void {
    this.muted = new Set(channels);
    for (const [name, gain] of [...this.channels, ...this.loopChannels]) {
      gain.gain.setTargetAtTime(this.muted.has(name) ? 0 : 1, gain.context.currentTime, .005);
    }
  }

  private hit(audio: AudioContext, note: Note, time: number, gate: number, loop = false): void {
    if (this.muted.has(note.channel)) return;
    validateVoice(note.voice);
    playModeledVoice(audio, note.voice, parseNoteToFreq(note.pitch), time, gate, this.output(audio, note.channel, loop), 1, this.bpm);
  }

  note(note: Note, gate: number): void {
    const audio = getAudioContext();
    if (audio) this.hit(audio, note, audio.currentTime, gate);
  }

  hold(id: string, note: Note): void {
    if (this.held.has(id) || this.muted.has(note.channel)) return;
    const audio = getAudioContext();
    if (!audio) return;
    validateVoice(note.voice);
    this.held.set(id, holdModeledVoice(audio, note.voice, parseNoteToFreq(note.pitch), this.output(audio, note.channel, false), .42, this.bpm));
  }

  release(id: string): void {
    this.held.get(id)?.();
    this.held.delete(id);
  }

  private releaseAll(): void {
    for (const id of this.held.keys()) this.release(id);
  }

  play(sequence: Sequence, stepChanged?: (step: number, phase: number | undefined) => void): void {
    this.stopLoop();
    const audio = getAudioContext();
    if (!audio || !sequence.steps.length || !Number.isFinite(sequence.bpm) || sequence.bpm <= 0) return;
    const stepDurationOf = (seq: Sequence) => {
      const stepsPerBar = Number.isFinite(seq.steps_per_bar) && (seq.steps_per_bar as number) > 0
        ? (seq.steps_per_bar as number)
        : 16;
      return (240 / seq.bpm) / stepsPerBar;
    };
    this.origin = audio.currentTime + .055;
    this.configure(sequence.effects, sequence.bpm, sequence.gain, sequence.scope ?? this.scopeId, this.origin);
    this.sequence = sequence;
    this.scheduled = 0;
    const tick = () => {
      const active = this.sequence;
      if (!active || !active.steps.length) return;
      const duration = stepDurationOf(active);
      const now = audio.currentTime;
      // Keep the transport on its absolute grid after a stall. Never bunch up missed hits.
      this.scheduled = Math.max(this.scheduled, Math.ceil((now + minimumLeadTime - this.origin) / duration));
      while (this.origin + this.scheduled * duration < now + scheduleAhead) {
        const notes = active.steps[this.scheduled % active.steps.length];
        const time = this.origin + this.scheduled++ * duration;
        for (const note of notes) this.hit(audio, note, time, duration * Math.max(1, Number(note.steps) || 1), true);
      }
    };
    tick();
    this.timer = setInterval(tick, scheduleIntervalMs);
    if (!sequence.clock && !stepChanged) return;

    const style = document.documentElement.style;
    let prior = -2;
    let priorSteps = -1;
    const paintClock = () => {
      const active = this.sequence;
      if (!active || !active.steps.length) return;
      const duration = stepDurationOf(active);
      const at = audioPresentationTime(audio);
      const position = Math.floor((at - this.origin) / duration);
      const step = position < 0 ? -1 : position % active.steps.length;
      const voiceLfo = active.steps[step]?.find(note => note.voice.effects?.filter.lfo)?.voice.effects?.filter.lfo;
      const stepStart = this.origin + position * duration;
      const phase = this.bus?.filterPhase?.(at) ??
        (voiceLfo ? ((at - stepStart) * filterLfoRate(voiceLfo, active.bpm)) % 1 : undefined);
      this.clockFrame = requestAnimationFrame(paintClock);
      if (sequence.clock) {
        if (step !== prior || active.steps.length !== priorSteps) {
          style.setProperty('--audio-preview-playing', step < 0 ? '0' : '1');
          style.setProperty('--audio-preview-step', String(Math.max(0, step)));
          style.setProperty('--audio-preview-steps', String(active.steps.length));
        }
        if (phase !== undefined) style.setProperty('--audio-preview-phase', String(phase));
      }
      if (step !== prior || active.steps.length !== priorSteps) {
        prior = step;
        priorSteps = active.steps.length;
        stepChanged?.(step, phase);
      }
    };
    this.clockFrame = requestAnimationFrame(paintClock);
  }

  updateSteps(steps: Note[][], stepsPerBar?: number): void {
    if (!this.sequence || !steps.length) return;
    if (stepsPerBar !== undefined && Number.isFinite(stepsPerBar) && stepsPerBar > 0) {
      const oldStepsPerBar = Number.isFinite(this.sequence.steps_per_bar) && (this.sequence.steps_per_bar as number) > 0
        ? (this.sequence.steps_per_bar as number)
        : 16;
      const oldDuration = (240 / this.sequence.bpm) / oldStepsPerBar;
      const newDuration = (240 / this.sequence.bpm) / stepsPerBar;
      const scheduledTime = this.origin + this.scheduled * oldDuration;
      this.sequence.steps = steps;
      this.sequence.steps_per_bar = stepsPerBar;
      this.scheduled = Math.max(0, Math.ceil((scheduledTime - this.origin - 1e-6) / newDuration));
    } else if (steps.length === this.sequence.steps.length) {
      this.sequence.steps = steps;
    }
  }

  stopLoop(): void {
    if (this.timer !== undefined) clearInterval(this.timer);
    this.timer = undefined;
    if (this.clockFrame !== undefined) cancelAnimationFrame(this.clockFrame);
    this.clockFrame = undefined;
    if (this.sequence?.clock) {
      const style = document.documentElement.style;
      style.removeProperty('--audio-preview-playing');
      style.removeProperty('--audio-preview-step');
      style.removeProperty('--audio-preview-steps');
      style.removeProperty('--audio-preview-phase');
    }
    this.sequence = undefined;
    for (const channel of this.loopChannels.values()) channel.disconnect();
    this.loopChannels.clear();
  }

  stop(): void {
    this.releaseAll();
    this.stopLoop();
    for (const channel of this.channels.values()) channel.disconnect();
    this.channels.clear();
    this.muted.clear();
    this.effectsKey = '';
    this.bus?.cleanup();
    this.bus = null;
    this.input?.disconnect();
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
  }

  private paint(): void {
    const analyser = this.analyser!;
    const samples = new Float32Array(analyser.fftSize);
    const draw = () => {
      const canvas = document.getElementById(this.scopeId);
      if (!(canvas instanceof HTMLCanvasElement)) { this.frame = 0; return; }
      const context = canvas.getContext('2d');
      const width = canvas.width;
      const height = canvas.height;
      analyser.getFloatTimeDomainData(samples);
      if (context) {
        const begin = Math.max(0, samples.findIndex((value, i) => i > 0 && samples[i - 1] < 0 && value >= 0));
        context.clearRect(0, 0, width, height);
        context.beginPath();
        context.strokeStyle = getComputedStyle(canvas).color;
        for (let x = 0; x < width; x++) {
          const y = height / 2 - samples[(begin + Math.floor(x / width * 450)) % samples.length] * height / 2;
          if (x === 0) context.moveTo(x, y);
          else context.lineTo(x, y);
        }
        context.stroke();
      }
      this.frame = requestAnimationFrame(draw);
    };
    this.frame = requestAnimationFrame(draw);
  }
}
