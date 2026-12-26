"use strict";
var __RuneNativeAudio = (() => {
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __export = (target, all) => {
    for (var name in all)
      __defProp(target, name, { get: all[name], enumerable: true });
  };
  var __copyProps = (to, from, except, desc) => {
    if (from && typeof from === "object" || typeof from === "function") {
      for (let key of __getOwnPropNames(from))
        if (!__hasOwnProp.call(to, key) && key !== except)
          __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
    }
    return to;
  };
  var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);

  // src/pixel/native_audio.ts
  var native_audio_exports = {};
  __export(native_audio_exports, {
    install: () => install,
    pending: () => pending,
    pump: () => pump
  });
  var nextNode = 1;
  var nextBufferId = 1;
  var host = () => globalThis;
  var send = (command) => host().__runeAudioSend(JSON.stringify(command));
  function float32ToBase64(data) {
    const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    const chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const chunks = [];
    for (let offset = 0; offset < bytes.length; offset += 3072) {
      const end = Math.min(bytes.length, offset + 3072);
      let chunk = "";
      for (let i = offset; i < end; i += 3) {
        const a = bytes[i];
        const b = i + 1 < bytes.length ? bytes[i + 1] : 0;
        const c = i + 2 < bytes.length ? bytes[i + 2] : 0;
        const n = a << 16 | b << 8 | c;
        chunk += chars[n >> 18 & 63] + chars[n >> 12 & 63] + (i + 1 < bytes.length ? chars[n >> 6 & 63] : "=") + (i + 2 < bytes.length ? chars[n & 63] : "=");
      }
      chunks.push(chunk);
    }
    return chunks.join("");
  }
  var Param = class {
    constructor(initial, changed = () => {
    }, pitch = false) {
      this.initial = initial;
      this.changed = changed;
      this.pitch = pitch;
      this.events = [];
      this.retainHistory = false;
      this.modulations = [];
    }
    get value() {
      return this.events[this.events.length - 1]?.value ?? this.initial;
    }
    set value(value) {
      this.setValueAtTime(value, host().__runeAudioNow());
    }
    add(value, time, ramp) {
      this.events.push({ value, time, ramp });
      this.events.sort((a, b) => a.time - b.time);
      const now = host().__runeAudioNow();
      while (!this.retainHistory && this.events.length > 1 && this.events[1].time <= now)
        this.initial = this.events.shift().value;
      this.changed();
      return this;
    }
    setValueAtTime(value, time) {
      return this.add(value, time, "set");
    }
    linearRampToValueAtTime(value, time) {
      return this.add(value, time, "linear");
    }
    exponentialRampToValueAtTime(value, time) {
      return this.add(value, time, "exponential");
    }
    cancelScheduledValues(time) {
      this.events = this.events.filter((event) => event.time < time);
      this.changed();
      return this;
    }
    snapshot() {
      return { initial: this.initial, events: this.events };
    }
  };
  var Node = class {
    constructor() {
      this.id = nextNode++;
      this.target = null;
      this.paramTargets = [];
      this.connected = true;
      this.published = false;
    }
    connect(target) {
      if (target instanceof Param) {
        if (!this.paramTargets.includes(target)) this.paramTargets.push(target);
      } else this.target = target;
      this.connected = true;
      return target;
    }
    disconnect() {
      this.connected = false;
      if (this instanceof Gain && this.published) this.publish();
    }
  };
  var Destination = class extends Node {
  };
  var Gain = class extends Node {
    constructor() {
      super(...arguments);
      this.gain = new Param(1, () => {
        if (this.published) this.publish();
      });
    }
    descriptor() {
      return { id: this.id, connected: this.connected, envelope: this.gain.snapshot() };
    }
    publish() {
      send({ kind: "gain", gain: this.descriptor() });
    }
  };
  var FilterDetune = class extends Param {
    atNote(noteTime) {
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
      const changes = events.filter((event) => event.time > at).map((event) => ({ time: event.time, rate: event.value }));
      return { start: at, phase: phase % 1, rate, wave, depth, changes };
    }
  };
  var Filter = class extends Node {
    constructor() {
      super(...arguments);
      this.type = "lowpass";
      this.frequency = new Param(350);
      this.Q = new Param(1);
      this.detune = new FilterDetune(0);
    }
    descriptor(noteTime) {
      return { kind: this.type, frequency: this.frequency.snapshot(), q: this.Q.value, lfo: this.detune.atNote(noteTime) };
    }
  };
  var Source = class extends Node {
    constructor(noise = false) {
      super();
      this.noise = noise;
      this.type = "sine";
      this.frequency = new Param(440, () => {
      }, true);
      this.detune = new Param(0, () => {
      }, true);
      this.playbackRate = new Param(1);
      this.loop = false;
      this.loopStart = 0;
      this.loopEnd = 0;
      this.buffer = null;
      this.startTime = 0;
    }
    start(time = host().__runeAudioNow()) {
      this.startTime = time;
      const amount = this.target;
      if (!(amount instanceof Gain)) return;
      for (const param of amount.paramTargets) {
        if (param instanceof FilterDetune) {
          this.frequency.retainHistory = true;
          param.lfo = { start: time, frequency: this.frequency, wave: this.type, depth: amount.gain.value };
        }
      }
    }
    stop(end) {
      const gains = [];
      const gainNodes = [];
      const controls = [...this.paramTargets];
      const filters = [];
      let node = this.target, routed = this.connected, reachesOutput = false;
      const visited = /* @__PURE__ */ new Set();
      while (node) {
        if (visited.has(node)) throw new Error("Cyclic native audio graph");
        visited.add(node);
        routed && (routed = node.connected);
        if (node instanceof Destination) reachesOutput = true;
        if (node instanceof Gain) {
          gainNodes.push(node);
          gains.push(node.descriptor());
        }
        if (node.connected) controls.push(...node.paramTargets);
        if (node instanceof Filter) filters.push(node.descriptor(this.startTime));
        node = node.target;
      }
      if (routed && controls.length) {
        const depth = gains[gains.length - 1]?.envelope ?? { initial: 1, events: [] };
        for (const param of controls) if (param.pitch)
          param.modulations.push({ start: this.startTime, rate: this.frequency.value, depth });
      }
      if (!routed || !reachesOutput) return;
      for (const gain of gainNodes) gain.published = true;
      let sample;
      if (this.__nativeBufferId !== void 0) {
        sample = {
          buffer_id: this.__nativeBufferId,
          playback_rate: this.playbackRate.value,
          loop_enabled: this.loop,
          loop_start: this.loopStart,
          loop_end: this.loopEnd
        };
      } else if (this.buffer && this.buffer.__id !== void 0 && this.buffer.__data && this.buffer.__data.length > 0) {
        if (!this.buffer.__uploaded && typeof host().__runeAudioUploadBuffer === "function") {
          host().__runeAudioUploadBuffer(this.buffer.__id, this.buffer.__rate ?? host().__runeAudioRate, float32ToBase64(this.buffer.__data));
          this.buffer.__uploaded = true;
        }
        if (this.buffer.__uploaded) {
          sample = {
            buffer_id: this.buffer.__id,
            playback_rate: this.playbackRate.value,
            loop_enabled: this.loop,
            loop_start: this.loopStart,
            loop_end: this.loopEnd
          };
        }
      }
      send({
        kind: "voice",
        wave: this.noise ? "noise" : this.type,
        start: this.startTime,
        end,
        frequency: this.frequency.snapshot(),
        modulations: this.detune.modulations,
        fm: this.frequency.modulations[0],
        routes: gains.map((g) => g.id),
        gains,
        filters,
        seed: this.id,
        sample
      });
    }
  };
  var AudioContext = class {
    constructor() {
      this.state = "running";
      this.sampleRate = host().__runeAudioRate;
      this.destination = new Destination();
    }
    get currentTime() {
      return host().__runeAudioNow();
    }
    resume() {
      return Promise.resolve();
    }
    createGain() {
      return new Gain();
    }
    createOscillator() {
      return new Source();
    }
    createBufferSource() {
      return new Source(true);
    }
    createBiquadFilter() {
      return new Filter();
    }
    createBuffer(channels, length, sampleRate = this.sampleRate) {
      if (channels < 1 || channels > 2 || length < 1 || length > this.sampleRate * 60) throw new Error("Invalid native synth buffer");
      const data = [new Float32Array(length), new Float32Array(length)];
      const id = nextBufferId++;
      return { __id: id, __rate: sampleRate, __uploaded: false, __data: data[0], getChannelData: (c = 0) => data[c] || data[0] };
    }
  };
  var nextTimer = 1;
  var timers = /* @__PURE__ */ new Map();
  var frames = /* @__PURE__ */ new Map();
  function install() {
    if (typeof host().__runeAudioSend !== "function") throw new Error("Missing native audio bridge");
    Object.assign(globalThis, {
      window: globalThis,
      AudioContext,
      setInterval(callback, ms) {
        const id = nextTimer++;
        timers.set(id, { callback, at: host().__runeAudioNow() + Math.max(1, ms) / 1e3, interval: Math.max(1, ms) / 1e3 });
        return id;
      },
      clearInterval(id) {
        timers.delete(id);
      },
      setTimeout(callback, ms) {
        const id = nextTimer++;
        timers.set(id, { callback, at: host().__runeAudioNow() + Math.max(0, ms) / 1e3, interval: 0 });
        return id;
      },
      clearTimeout(id) {
        timers.delete(id);
      },
      requestAnimationFrame(callback) {
        const id = nextTimer++;
        frames.set(id, callback);
        return id;
      },
      cancelAnimationFrame(id) {
        frames.delete(id);
      }
    });
  }
  function pump() {
    const now = host().__runeAudioNow();
    for (const [id, timer] of Array.from(timers)) {
      if (!timers.has(id) || timer.at > now) continue;
      if (timer.interval === 0) timers.delete(id);
      else timer.at = now + timer.interval;
      timer.callback();
    }
    const current = frames;
    frames = /* @__PURE__ */ new Map();
    for (const callback of current.values()) callback(now * 1e3);
  }
  function pending() {
    return { timers: timers.size, frames: frames.size };
  }
  return __toCommonJS(native_audio_exports);
})();
