// Native implementation of the small Web Audio surface used by Rune's synth.
// The existing audio.ts still parses music, sequences notes, and designs envelopes.
// Only scheduled voices/automation cross to the native output thread (never pixels/JS).
type Event = { time: number; value: number; ramp: 'set' | 'linear' | 'exponential' };
type Bridge = typeof globalThis & {
  __runeAudioNow: () => number;
  __runeAudioSend: (command: string) => void;
  __runeAudioRate: number;
};
let nextNode = 1;
const host = () => globalThis as Bridge;
const send = (command: unknown) => host().__runeAudioSend(JSON.stringify(command));

class Param {
  events: Event[] = [];
  retainHistory = false;
  modulations: Array<{ start:number; rate:number; depth:ReturnType<Param['snapshot']> }> = [];
  constructor(private initial: number, private changed: () => void = () => {}, public pitch = false) {}
  get value(): number { return this.events[this.events.length - 1]?.value ?? this.initial; }
  set value(value: number) { this.setValueAtTime(value,host().__runeAudioNow()); }
  private add(value: number,time: number,ramp: Event['ramp']): this {
    this.events.push({value,time,ramp});
    this.events.sort((a,b) => a.time-b.time);
    // Keep the last anchor before now and all future automation, not an entire session.
    const now = host().__runeAudioNow();
    while (!this.retainHistory && this.events.length > 1 && this.events[1].time <= now)
      this.initial = this.events.shift()!.value;
    this.changed(); return this;
  }
  setValueAtTime(value: number,time: number): this { return this.add(value,time,'set'); }
  linearRampToValueAtTime(value: number,time: number): this { return this.add(value,time,'linear'); }
  exponentialRampToValueAtTime(value: number,time: number): this { return this.add(value,time,'exponential'); }
  cancelScheduledValues(time: number): this {
    this.events = this.events.filter(event => event.time < time);
    this.changed(); return this;
  }
  snapshot() { return { initial:this.initial, events:this.events }; }
}
class Node {
  id = nextNode++;
  target: Node | null = null;
  paramTargets: Param[] = [];
  connected = true;
  published = false;
  connect(target: Node): Node;
  connect(target: Param): Param;
  connect(target: Node | Param): Node | Param {
    if (target instanceof Param) {
      if (!this.paramTargets.includes(target)) this.paramTargets.push(target);
    } else this.target = target;
    this.connected = true; return target;
  }
  disconnect(): void {
    this.connected = false;
    if (this instanceof Gain && this.published) this.publish();
  }
}
class Destination extends Node {}
class Gain extends Node {
  gain = new Param(1,() => { if (this.published) this.publish(); });
  descriptor() { return { id:this.id, connected:this.connected, envelope:this.gain.snapshot() }; }
  publish(): void { send({kind:'gain',gain:this.descriptor()}); }
}
class FilterDetune extends Param {
  lfo?: { start: number; frequency: Param; wave: string; depth: number };

  atNote(noteTime: number) {
    if (!this.lfo) return;
    const { start, frequency, wave, depth } = this.lfo;
    const at = Math.max(start, noteTime);
    let segment = start;
    let phase = 0;
    const { initial, events } = frequency.snapshot();
    let rate = initial;
    for (const event of events) {
      if (event.time > at) break;
      if (event.time > segment) {
        phase += (event.time - segment) * rate;
        segment = event.time;
      }
      rate = event.value;
    }
    phase += (at - segment) * rate;
    const changes = events.filter(event => event.time > at).map(event => ({ time: event.time, rate: event.value }));
    return { start: at, phase: phase % 1, rate, wave, depth, changes };
  }
}
class Filter extends Node {
  type = 'lowpass'; frequency = new Param(350); Q = new Param(1);
  detune = new FilterDetune(0);
  descriptor(noteTime: number) {
    return { kind: this.type, frequency: this.frequency.snapshot(), q: this.Q.value, lfo: this.detune.atNote(noteTime) };
  }
}
class Delay extends Node {
  delayTime = new Param(0.25);
}
class Convolver extends Node {
  buffer: unknown = null;
}
class WaveShaper extends Node {
  curve: unknown = null;
  oversample = 'none';
}
class Source extends Node {
  type = 'sine'; frequency = new Param(440, () => {}, true);
  detune = new Param(0,() => {},true);
  buffer: unknown;
  private startTime = 0;
  constructor(private noise = false) { super(); }
  start(time = host().__runeAudioNow()): void {
    this.startTime = time;
    // A score filter's LFO runs continuously. Capture it before queuing any notes.
    const amount = this.target;
    if (!(amount instanceof Gain)) return;
    for (const param of amount.paramTargets) {
      if (param instanceof FilterDetune) {
        this.frequency.retainHistory = true;
        param.lfo = { start: time, frequency: this.frequency, wave: this.type, depth: amount.gain.value };
      }
    }
  }
  stop(end: number): void {
    const gains: ReturnType<Gain['descriptor']>[] = [];
    const gainNodes: Gain[] = [];
    const controls: Param[] = [...this.paramTargets];
    const filters: ReturnType<Filter['descriptor']>[] = [];
    let node = this.target, routed = this.connected, reachesOutput = false;
    const visited = new Set<Node>();
    while (node) {
      if (visited.has(node)) throw new Error('Cyclic native audio graph');
      visited.add(node); routed &&= node.connected;
      if (node instanceof Destination) reachesOutput = true;
      if (node instanceof Gain) { gainNodes.push(node); gains.push(node.descriptor()); }
      if (node.connected) controls.push(...node.paramTargets);
      if (node instanceof Filter) filters.push(node.descriptor(this.startTime));
      node = node.target;
    }
    if (routed && controls.length) {
      const depth = gains[gains.length - 1]?.envelope ?? { initial:1, events:[] };
      for (const param of controls) if (param.pitch)
        param.modulations.push({start:this.startTime,rate:this.frequency.value,depth});
    }
    if (!routed || !reachesOutput) return;
    for (const gain of gainNodes) gain.published = true;
    send({kind:'voice',wave:this.noise ? 'noise' : this.type,start:this.startTime,end,
      frequency:this.frequency.snapshot(),modulations:this.detune.modulations,
      fm:this.frequency.modulations[0],
      routes:gains.map(g => g.id),gains,filters,seed:this.id});
  }
}
class AudioContext {
  state = 'running'; sampleRate = host().__runeAudioRate;
  destination = new Destination();
  get currentTime(): number { return host().__runeAudioNow(); }
  resume(): Promise<void> { return Promise.resolve(); }
  createGain(): Gain { return new Gain(); }
  createOscillator(): Source { return new Source(); }
  createBufferSource(): Source { return new Source(true); }
  createBiquadFilter(): Filter { return new Filter(); }
  createDelay(_max?: number): Delay { return new Delay(); }
  createConvolver(): Convolver { return new Convolver(); }
  createWaveShaper(): WaveShaper { return new WaveShaper(); }
  createBuffer(channels: number,length: number) {
    if (channels < 1 || channels > 2 || length < 1 || length > this.sampleRate * 60) throw new Error('Invalid native synth buffer');
    const data = [new Float32Array(length), new Float32Array(length)];
    return { getChannelData: (c = 0) => data[c] || data[0] };
  }
}

let nextTimer = 1;
const timers = new Map<number,{callback:() => void; at:number; interval:number}>();
let frames = new Map<number,FrameRequestCallback>();
export function install(): void {
  if (typeof host().__runeAudioSend !== 'function') throw new Error('Missing native audio bridge');
  Object.assign(globalThis, { window:globalThis, AudioContext,
    setInterval(callback:() => void,ms:number) {
      const id = nextTimer++;
      timers.set(id,{callback,at:host().__runeAudioNow()+Math.max(1,ms)/1000,interval:Math.max(1,ms)/1000}); return id;
    },
    clearInterval(id:number) { timers.delete(id); },
    requestAnimationFrame(callback:FrameRequestCallback) { const id = nextTimer++; frames.set(id,callback); return id; },
    cancelAnimationFrame(id:number) { frames.delete(id); },
  });
}
/** Called from the window host. The sound device's sample cursor owns the clock. */
export function pump(): void {
  const now = host().__runeAudioNow();
  for (const [id,timer] of Array.from(timers)) {
    if (!timers.has(id) || timer.at > now) continue;
    timer.at = now + timer.interval;
    timer.callback();
  }
  const current = frames; frames = new Map();
  for (const callback of current.values()) callback(now*1000);
}

/** Diagnostics for native-host lifecycle tests; no device access is required. */
export function pending() { return { timers:timers.size, frames:frames.size }; }
