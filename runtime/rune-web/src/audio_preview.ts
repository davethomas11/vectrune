import { buildMusicEffectsBus, getAudioContext, parseNoteToFreq } from './audio';
import type { MusicEffectsConfig, VoiceDefinition } from './types';
import { holdModeledVoice, playModeledVoice, validateVoice } from './voice_synth';

type Note = { channel: string; pitch: string; voice: VoiceDefinition };
type Sequence = { steps: Note[][]; bpm: number; effects: MusicEffectsConfig; gain: number };

export class AudioPreview {
  private analyser?: AnalyserNode;
  private input?: GainNode;
  private bus: ReturnType<typeof buildMusicEffectsBus> = null;
  private channels = new Map<string, GainNode>();
  private loopChannels = new Map<string, GainNode>();
  private muted = new Set<string>();
  private held = new Map<string, () => void>();
  private timer?: ReturnType<typeof setInterval>;
  private sequence?: Sequence;
  private origin = 0;
  private scheduled = 0;
  private frame = 0;
  private outputGain = 1;
  private scopeId = '';
  private effectsKey = '';
  private suspended?: () => void;

  constructor() {
    document.addEventListener('visibilitychange', () => { if (document.hidden) this.suspend(); });
    window.addEventListener('pagehide', () => this.suspend());
    window.addEventListener('blur', () => this.suspend());
  }

  onSuspend(callback: () => void): void {
    this.suspended = callback;
  }

  private suspend(): void {
    this.stop();
    this.suspended?.();
  }

  configure(effects: MusicEffectsConfig, bpm: number, gain: number, scopeId = '', start?: number): void {
    const audio = getAudioContext();
    if (!audio) return;
    this.scopeId = scopeId;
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
    playModeledVoice(audio, note.voice, parseNoteToFreq(note.pitch), time, gate, this.output(audio, note.channel, loop));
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
    this.held.set(id, holdModeledVoice(audio, note.voice, parseNoteToFreq(note.pitch), this.output(audio, note.channel, false), .42));
  }

  release(id: string): void {
    this.held.get(id)?.();
    this.held.delete(id);
  }

  private releaseAll(): void {
    for (const id of this.held.keys()) this.release(id);
  }

  play(sequence: Sequence, stepChanged: (step: number, phase: number | undefined) => void): void {
    this.stopLoop();
    const audio = getAudioContext();
    if (!audio || !sequence.steps.length || !Number.isFinite(sequence.bpm) || sequence.bpm <= 0) return;
    this.origin = audio.currentTime + .035;
    this.configure(sequence.effects, sequence.bpm, sequence.gain, this.scopeId, this.origin);
    this.sequence = sequence;
    this.scheduled = 0;
    let prior = -2;
    const tick = () => {
      const active = this.sequence!;
      const stepDuration = 15 / active.bpm;
      const position = Math.floor((audio.currentTime - this.origin) / stepDuration);
      const step = position < 0 ? -1 : position % active.steps.length;
      if (step !== prior) {
        prior = step;
        stepChanged(step, this.bus?.filterPhase?.());
      }
      this.scheduled = Math.max(this.scheduled, position + 1);
      while (this.origin + this.scheduled * stepDuration < audio.currentTime + .08) {
        const notes = active.steps[this.scheduled % active.steps.length];
        const time = this.origin + this.scheduled++ * stepDuration;
        for (const note of notes) this.hit(audio, note, time, stepDuration, true);
      }
    };
    tick();
    this.timer = setInterval(tick, 25);
  }

  updateSteps(steps: Note[][]): void {
    if (this.sequence && steps.length === this.sequence.steps.length) this.sequence.steps = steps;
  }

  stopLoop(): void {
    if (this.timer !== undefined) clearInterval(this.timer);
    this.timer = undefined;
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
