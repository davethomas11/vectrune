"use strict";
(() => {
  // src/music_clock.ts
  var MusicClock = class {
    constructor(time, bpm, beat = 0) {
      this.marks = [{ time, bpm, beat }];
    }
    at(position, key) {
      let i = this.marks.length - 1;
      while (i > 0 && this.marks[i][key] > position) i--;
      return this.marks[i];
    }
    beatAt(time) {
      const mark = this.at(time, "time");
      return mark.beat + (time - mark.time) / (60 / mark.bpm);
    }
    timeAt(beat) {
      const mark = this.at(beat, "beat");
      return mark.time + (beat - mark.beat) * (60 / mark.bpm);
    }
    tempoAt(time) {
      return this.at(time, "time").bpm;
    }
    pendingTempoChanges(after) {
      return this.marks.filter((mark) => mark.time > after);
    }
    changeAfter(bpm, scheduledUntil) {
      while (this.marks.length > 1 && this.marks[this.marks.length - 1].time > scheduledUntil) {
        this.marks.pop();
      }
      if (this.tempoAt(scheduledUntil) === bpm) return;
      const beat = Math.max(Math.floor(this.beatAt(scheduledUntil)) + 1, this.marks[0].beat);
      const mark = { beat, time: this.timeAt(beat), bpm };
      this.marks.push(mark);
      return mark;
    }
  };
  function audioPresentationTime(audio) {
    const marker = audio.getOutputTimestamp?.();
    if (marker?.performanceTime && marker.contextTime !== void 0) {
      return Math.min(audio.currentTime, marker.contextTime + (performance.now() - marker.performanceTime) / 1e3);
    }
    return audio.currentTime - (audio.baseLatency || 0) - (audio.outputLatency || 0);
  }

  // src/audio_sync.ts
  var AudioSyncEngine = class {
    constructor() {
      this.scheduledNotes = [];
      this.listeners = /* @__PURE__ */ new Set();
      this.animFrameId = null;
      this.isPlaying = false;
      this.isPaused = false;
      this.activeTrackName = null;
      this.tempoBpm = 128;
      this.timeSignature = "4/4";
      this.totalBars = 4;
      this.totalBeats = 16;
      this.clock = new MusicClock(0, 128);
      this.parkedBeat = 0;
      this.syncPage = true;
      this.getAudioCtx = null;
      this.lastActiveStepId = -1;
      this.lastActiveBar = -1;
      this.channelStepIds = {};
    }
    /**
     * Configure the audio context provider and track metadata.
     */
    configure(options) {
      this.getAudioCtx = options.getAudioContext;
      this.syncPage = options.syncPage ?? true;
    }
    /**
     * Subscribe a callback to audio sync updates.
     */
    subscribe(listener) {
      this.listeners.add(listener);
      return () => {
        this.listeners.delete(listener);
      };
    }
    /**
     * Record a scheduled note with its precise Web Audio hardware timestamp.
     */
    enqueueNote(note) {
      this.scheduledNotes.push(note);
    }
    /**
     * Notify sync engine that playback has started or resumed.
     */
    onPlay(params) {
      this.isPlaying = true;
      this.isPaused = false;
      this.activeTrackName = params.track;
      this.tempoBpm = params.tempo;
      this.timeSignature = params.timeSignature;
      this.totalBars = params.totalBars;
      this.totalBeats = params.totalBeats;
      this.clock = params.clock ?? new MusicClock(params.startTime, params.tempo);
      this.parkedBeat = params.startBeat ?? 0;
      this.scheduledNotes = [];
      this.lastActiveStepId = -1;
      this.lastActiveBar = -1;
      this.channelStepIds = {};
      this.startLoop();
    }
    /**
     * Notify sync engine that playback has paused.
     */
    onPause(beat = this.getSnapshot().currentBeat) {
      this.tempoBpm = this.getSnapshot().tempo;
      this.parkedBeat = beat;
      this.isPaused = true;
      this.stopLoop();
      const snapshot = this.getSnapshot();
      this.updatePageState(snapshot.currentBeat, snapshot.currentBar, snapshot.progressPercent, snapshot.activeStepId);
      this.broadcastSnapshot();
    }
    /**
     * Notify sync engine that playback has stopped.
     */
    onStop() {
      this.isPlaying = false;
      this.isPaused = false;
      this.activeTrackName = null;
      this.parkedBeat = 0;
      this.scheduledNotes = [];
      this.channelStepIds = {};
      this.lastActiveStepId = -1;
      this.lastActiveBar = -1;
      this.stopLoop();
      this.clearVisuals();
      this.broadcastSnapshot();
    }
    /**
     * Get current snapshot of the audio sync state.
     */
    getSnapshot() {
      const ctx = this.getAudioCtx ? this.getAudioCtx() : null;
      const visualTime = ctx ? Math.max(0, audioPresentationTime(ctx)) : 0;
      const beat = this.isPlaying && !this.isPaused && this.totalBeats > 0 ? Math.max(this.parkedBeat, this.clock.beatAt(visualTime)) % this.totalBeats : this.parkedBeat;
      const beatsPerBar = this.timeSignature.startsWith("3/") ? 3 : 4;
      const currentBeat = beat;
      const currentBar = Math.min(this.totalBars, Math.floor(currentBeat / beatsPerBar) + 1);
      const progressPercent = this.totalBeats > 0 ? currentBeat / this.totalBeats * 100 : 0;
      return {
        isPlaying: this.isPlaying,
        isPaused: this.isPaused,
        track: this.activeTrackName,
        tempo: this.isPlaying && !this.isPaused ? this.clock.tempoAt(visualTime) : this.tempoBpm,
        timeSignature: this.timeSignature,
        currentBeat,
        currentBar,
        totalBars: this.totalBars,
        totalBeats: this.totalBeats,
        progressPercent,
        activeStepId: this.lastActiveStepId,
        activeBar: currentBar,
        channelStepIds: { ...this.channelStepIds }
      };
    }
    startLoop() {
      if (typeof window === "undefined") return;
      if (this.animFrameId) {
        cancelAnimationFrame(this.animFrameId);
        this.animFrameId = null;
      }
      const tick = () => {
        if (!this.isPlaying || this.isPaused) {
          return;
        }
        this.updateFrame();
        this.animFrameId = requestAnimationFrame(tick);
      };
      this.animFrameId = requestAnimationFrame(tick);
    }
    stopLoop() {
      if (typeof window === "undefined") return;
      if (this.animFrameId) {
        cancelAnimationFrame(this.animFrameId);
        this.animFrameId = null;
      }
    }
    updateFrame() {
      const ctx = this.getAudioCtx ? this.getAudioCtx() : null;
      if (!ctx) return;
      const visualTime = audioPresentationTime(ctx);
      this.scheduledNotes = this.scheduledNotes.filter((n) => n.endTime >= visualTime - 0.5);
      const previous = this.channelStepIds;
      const sounding = /* @__PURE__ */ Object.create(null);
      for (const note of this.scheduledNotes) {
        if (visualTime >= note.startTime && visualTime < note.endTime) {
          sounding[note.channel] = note.stepId;
        }
      }
      this.channelStepIds = sounding;
      const currentStepId = sounding[this.getActiveVoice()] ?? -1;
      const channels = Object.keys(sounding);
      const changedSteps = currentStepId !== this.lastActiveStepId || channels.length !== Object.keys(previous).length || channels.some((channel) => sounding[channel] !== previous[channel]);
      const elapsedBeat = Math.max(this.parkedBeat, this.clock.beatAt(visualTime));
      const beatsPerBar = this.timeSignature.startsWith("3/") ? 3 : 4;
      const currentBeat = this.totalBeats > 0 ? elapsedBeat % this.totalBeats : elapsedBeat;
      const currentBar = Math.min(this.totalBars, Math.floor(currentBeat / beatsPerBar) + 1);
      const progressPercent = this.totalBeats > 0 ? currentBeat / this.totalBeats * 100 : 0;
      if (this.syncPage && typeof document !== "undefined" && document.documentElement) {
        const rootStyle = document.documentElement.style;
        rootStyle.setProperty("--music-beat", currentBeat.toFixed(3));
        rootStyle.setProperty("--music-bar", String(currentBar));
        rootStyle.setProperty("--music-progress", `${progressPercent.toFixed(2)}%`);
        rootStyle.setProperty("--music-seq-left", `${Math.round(currentBeat * 120)}px`);
        rootStyle.setProperty("--music-playing", this.isPlaying ? "1" : "0");
      }
      if (this.syncPage) this.updateDeclarativeDom(currentBeat, progressPercent, currentBar, currentStepId, changedSteps);
      if (changedSteps || currentBar !== this.lastActiveBar) {
        this.lastActiveStepId = currentStepId;
        this.lastActiveBar = currentBar;
        this.updatePageState(currentBeat, currentBar, progressPercent, currentStepId);
        this.broadcastSnapshot();
      }
    }
    updatePageState(beat, bar, progress, step) {
      if (!this.syncPage || typeof window === "undefined") return;
      try {
        const state = window?.__RuneWeb?.ctx?.()?.app?.state;
        if (state) {
          state.playback_step_id = step;
          state.playback_bar = bar;
          state.playback_beat = beat;
          state.playback_progress = progress;
          state.playback_playing = this.isPlaying && !this.isPaused;
        }
      } catch (_) {
      }
    }
    updateDeclarativeDom(currentBeat, progressPercent, currentBar, activeStepId, changedSteps) {
      if (typeof document === "undefined") return;
      const progressPlayheads = document.querySelectorAll(
        '[data-sync-playhead="progress"], #ruler-playhead:not([data-sync-playhead])'
      );
      progressPlayheads.forEach((el) => {
        el.style.left = `${Math.min(100, Math.max(0, progressPercent))}%`;
        el.style.display = "block";
      });
      document.querySelectorAll('[data-sync-slider="beat"][aria-disabled="true"]').forEach((el) => {
        el.setAttribute("aria-valuenow", String(Math.round(currentBeat * 100) / 100));
      });
      const beatPlayheads = document.querySelectorAll(
        '[data-sync-playhead="beat"], #seq-playhead:not([data-sync-playhead])'
      );
      const beatPosition = (el) => {
        const bar = Number(el.dataset.syncViewBar) || 0;
        if (bar && currentBar !== bar) return;
        const beatsPerBar = this.timeSignature.startsWith("3/") ? 3 : 4;
        const beat = bar ? currentBeat - (bar - 1) * beatsPerBar : currentBeat;
        return Math.round(beat * (Number(el.dataset.syncPixelsPerBeat) || 120));
      };
      beatPlayheads.forEach((el) => {
        const pxLeft = beatPosition(el.parentElement ?? el);
        el.style.display = pxLeft === void 0 ? "none" : "block";
        if (pxLeft !== void 0) el.style.left = `${pxLeft}px`;
      });
      const scrollContainers = document.querySelectorAll(
        '[data-sync-scroll="beat"], .matrix-timeline-scroll'
      );
      scrollContainers.forEach((container) => {
        const pxLeft = beatPosition(container);
        if (pxLeft === void 0) return;
        if (pxLeft > container.scrollLeft + container.clientWidth - 140) {
          container.scrollLeft = pxLeft - 60;
        } else if (pxLeft < container.scrollLeft) {
          container.scrollLeft = Math.max(0, pxLeft - 60);
        }
      });
      if (currentBar !== this.lastActiveBar) {
        document.querySelectorAll(".playing-bar, [data-sync-playing-bar]").forEach((el) => {
          el.classList.remove("playing-bar");
          el.removeAttribute("data-sync-playing-bar");
        });
        document.querySelectorAll(
          `[data-sync-bar="${currentBar}"], .ruler-bar-item[data-bar-num="${currentBar}"]`
        ).forEach((el) => {
          el.classList.add("playing-bar");
          el.setAttribute("data-sync-playing-bar", "true");
        });
      }
      if (changedSteps) {
        document.querySelectorAll(".playing-step-now, [data-sync-playing-step]").forEach((el) => {
          el.classList.remove("playing-step-now");
          el.removeAttribute("data-sync-playing-step");
        });
      }
      for (const id of new Set(Object.values(this.channelStepIds))) {
        document.querySelectorAll(`[data-sync-step="${id}"], [data-step-idx="${id}"]:not([data-sync-step])`).forEach((el) => {
          const channel = el.getAttribute("data-sync-channel");
          if ((channel === null ? activeStepId : this.channelStepIds[channel]) !== id) return;
          el.classList.add("playing-step-now");
          el.setAttribute("data-sync-playing-step", "true");
        });
      }
    }
    clearVisuals() {
      if (!this.syncPage || typeof document === "undefined") return;
      if (document.documentElement) {
        const rootStyle = document.documentElement.style;
        rootStyle.setProperty("--music-beat", "0");
        rootStyle.setProperty("--music-bar", "1");
        rootStyle.setProperty("--music-progress", "0%");
        rootStyle.setProperty("--music-seq-left", "0px");
        rootStyle.setProperty("--music-playing", "0");
      }
      document.querySelectorAll(".playing-bar, [data-sync-playing-bar]").forEach((el) => {
        el.classList.remove("playing-bar");
        el.removeAttribute("data-sync-playing-bar");
      });
      document.querySelectorAll(".playing-step-now, [data-sync-playing-step]").forEach((el) => {
        el.classList.remove("playing-step-now");
        el.removeAttribute("data-sync-playing-step");
      });
      const rulerPlayhead = document.getElementById("ruler-playhead");
      if (rulerPlayhead && rulerPlayhead.getAttribute("data-sync-playhead") !== "css") {
        rulerPlayhead.style.left = "0%";
      }
      const seqPlayhead = document.getElementById("seq-playhead");
      if (seqPlayhead && seqPlayhead.getAttribute("data-sync-playhead") !== "css") {
        seqPlayhead.style.left = "0px";
      }
      try {
        const appState = window?.__RuneWeb?.ctx?.()?.app?.state;
        if (appState) {
          appState.playback_step_id = -1;
          appState.playback_bar = 1;
          appState.playback_beat = 0;
          appState.playback_progress = 0;
          appState.playback_playing = false;
        }
      } catch (_) {
      }
    }
    broadcastSnapshot() {
      const snapshot = this.getSnapshot();
      for (const listener of this.listeners) {
        try {
          listener(snapshot);
        } catch (err) {
          console.error("[AudioSyncEngine] Listener error:", err);
        }
      }
      if (typeof window !== "undefined") {
        try {
          window.dispatchEvent(new CustomEvent("rune:music-sync", { detail: snapshot }));
        } catch (_) {
        }
      }
    }
    getActiveVoice() {
      if (!this.syncPage) return "lead";
      try {
        const voice = window?.__RuneWeb?.ctx?.()?.app?.state?.active_voice;
        return String(voice || "lead");
      } catch {
        return "lead";
      }
    }
  };
  var audioSync = new AudioSyncEngine();

  // src/filter_lfo.ts
  var filterLfoBeats = {
    "1/1": 4,
    "1/2": 2,
    "1/4": 1,
    "1/8": 0.5,
    "1/16": 0.25,
    "1/32": 0.125,
    "1/4T": 2 / 3,
    "1/8T": 1 / 3,
    "1/16T": 1 / 6,
    "1/4D": 1.5,
    "1/8D": 0.75
  };
  function filterLfoDivision(value) {
    return typeof value === "string" && Object.prototype.hasOwnProperty.call(filterLfoBeats, value);
  }
  function filterLfoRate(config, bpm) {
    if (filterLfoDivision(config.division)) return bpm / (60 * filterLfoBeats[config.division]);
    return Math.max(0.05, Math.min(20, config.rate ?? 1));
  }
  function validateFilterLfo(config) {
    if (!config || typeof config !== "object" || Array.isArray(config) || Object.keys(config).some((key) => !["rate", "division", "depth", "wave"].includes(key)))
      throw new Error("Invalid filter LFO");
    if (config.division !== void 0) {
      if (!filterLfoDivision(config.division)) throw new Error("Unknown filter LFO division");
      if (config.rate !== void 0) throw new Error("Filter LFO uses either rate or division");
    }
    if (config.rate !== void 0 && (!Number.isFinite(config.rate) || config.rate < 0.05 || config.rate > 20))
      throw new Error("Filter LFO rate must be 0.05\u201320 Hz");
    if (config.depth !== void 0 && (!Number.isFinite(config.depth) || config.depth < 0 || config.depth > 4))
      throw new Error("Filter LFO depth must be 0\u20134 octaves");
    if (config.wave !== void 0 && !["sine", "triangle", "square", "sawtooth"].includes(config.wave))
      throw new Error("Unknown filter LFO waveform");
  }

  // src/music_arrangement.ts
  function compileMusicArrangement(def, parse) {
    if (!Object.keys(def.sections ?? {}).length && !def.arrangement?.length) return null;
    const parts = def.sections ?? {}, form = def.arrangement ?? [];
    if (!Object.keys(parts).length || Object.keys(parts).length > 32 || !form.length || form.length > 128)
      throw new Error("Music needs 1-32 sections and 1-128 arrangement entries");
    if (def.lead || def.bass || def.drums || Object.keys(def.tracks ?? {}).length || def.bars != null)
      throw new Error("Arranged music declares bars and note tracks inside sections");
    if (!["4/4", "3/4"].includes(def.time_signature ?? "4/4")) throw new Error("Arranged music supports 4/4 or 3/4 time");
    const beatsPerBar = def.time_signature === "3/4" ? 3 : 4;
    const channels = /* @__PURE__ */ new Set();
    const parsed = /* @__PURE__ */ Object.create(null);
    for (const [name, part] of Object.entries(parts)) {
      const tracks = Object.entries(part).filter(([key]) => key !== "bars");
      const authoredTracks = tracks.filter(([channel]) => !channel.startsWith("percussion/"));
      if (!name || !Number.isInteger(part.bars) || part.bars < 1 || part.bars > 64 || !tracks.length || authoredTracks.length > 16)
        throw new Error(`Music section ${name} needs 1-64 integer bars and 1-16 tracks`);
      parsed[name] = /* @__PURE__ */ Object.create(null);
      for (const [channel, notes] of tracks) {
        if (typeof notes !== "string") throw new Error(`Music section ${name}/${channel} needs note text`);
        const events = parse(notes);
        const duration = events.reduce((sum, e) => sum + e.beats, 0);
        if (!Number.isFinite(duration) || duration > part.bars * beatsPerBar + 1e-8)
          throw new Error(`Music section ${name}/${channel} exceeds its declared bars`);
        parsed[name][channel] = events;
        channels.add(channel);
      }
    }
    const result = { bars: 0, tracks: /* @__PURE__ */ Object.create(null), sections: [] };
    for (const channel of channels) result.tracks[channel] = [];
    for (const cue of form) {
      const name = typeof cue === "string" ? cue : cue.section;
      const repeat = typeof cue === "string" ? 1 : cue.repeat;
      if (!Object.prototype.hasOwnProperty.call(parts, name)) throw new Error(`Unknown music section: ${name}`);
      if (!Number.isInteger(repeat) || repeat < 1 || repeat > 16) throw new Error("Music section repeat must be an integer from 1 to 16");
      for (let i = 0; i < repeat; i++) {
        const beats = parts[name].bars * beatsPerBar;
        if (result.bars + parts[name].bars > 512) throw new Error("Music arrangement exceeds 512 bars");
        result.sections.push({ name, startBeat: result.bars * beatsPerBar, beats });
        result.bars += parts[name].bars;
        for (const channel of channels) {
          const events = parsed[name][channel] ?? [];
          const duration = events.reduce((sum, e) => sum + e.beats, 0);
          const offset = result.tracks[channel].length;
          result.tracks[channel].push(...events.map((e, index) => ({ ...e, stepId: offset + index })));
          if (duration < beats) result.tracks[channel].push({ stepId: -1, pitch: 0, beats: beats - duration, isRest: true, isDrum: false });
        }
      }
    }
    return result;
  }

  // src/voice_synth.ts
  var noiseBuffers = /* @__PURE__ */ new WeakMap();
  function bounded(value, low, high, label) {
    if (!Number.isFinite(value) || value < low || value > high)
      throw new Error(`Voice ${label} must be between ${low} and ${high}`);
  }
  function validateEnvelope(env) {
    for (const key of ["attack", "decay", "release"]) bounded(env[key], 0, 5, key);
    bounded(env.sustain, 0, 1, "sustain");
  }
  function validateFilter(filter) {
    if (!["lowpass", "highpass", "bandpass", "notch"].includes(filter.type)) throw new Error("Unknown voice filter");
    bounded(filter.cutoff, 20, 2e4, "filter cutoff");
    bounded(filter.q, 0.1, 10, "filter q");
    bounded(filter.attack, 0, 5, "filter attack");
    if (filter.start !== void 0) bounded(filter.start, 20, 2e4, "filter start");
    if (filter.lfo !== void 0) validateFilterLfo(filter.lfo);
  }
  function validateVoice(voice) {
    bounded(voice.volume, 0, 0.5, "volume");
    validateEnvelope(voice.envelope);
    if (Object.keys(voice.envelopes).length > 8) throw new Error("Voice supports at most eight envelopes");
    for (const env of Object.values(voice.envelopes)) validateEnvelope(env);
    if (voice.filter) validateFilter(voice.filter);
    if (voice.effects) validateFilter(voice.effects.filter);
    if (voice.vibrato) {
      bounded(voice.vibrato.rate, 0.1, 12, "vibrato rate");
      bounded(voice.vibrato.depth, 0, 50, "vibrato depth");
      bounded(voice.vibrato.delay, 0, 10, "vibrato delay");
      bounded(voice.vibrato.attack, 0, 5, "vibrato attack");
    }
    if (voice.layers.length < 1 || voice.layers.length > 8 || !voice.layers.some((layer) => layer.level > 0)) throw new Error("Voice needs 1-8 audible layers");
    if (voice.fm) {
      bounded(voice.fm.ratio, 0.125, 16, "modulator ratio");
      bounded(voice.fm.depth, 0, 8, "modulator depth");
      validateEnvelope(voice.fm.envelope);
      if (!voice.layers.some((layer) => layer.kind === "oscillator" && layer.level > 0))
        throw new Error("Voice FM needs an oscillator layer with a positive level");
    }
    for (const layer of voice.layers) {
      if (layer.kind !== "noise" && layer.kind !== "oscillator") throw new Error("Unknown voice layer");
      if (layer.kind === "oscillator" && !["sine", "triangle", "sawtooth", "square"].includes(layer.wave ?? ""))
        throw new Error("Unknown voice waveform");
      if (layer.kind === "noise" && (layer.ratio !== 1 || layer.detune !== 0))
        throw new Error("Noise layers do not have ratio or detune");
      bounded(layer.ratio, 0.125, 16, "ratio");
      bounded(layer.detune, -100, 100, "detune");
      bounded(layer.level, 0, 1, "layer level");
      if (layer.envelope && !Object.prototype.hasOwnProperty.call(voice.envelopes, layer.envelope))
        throw new Error(`Unknown voice envelope: ${layer.envelope}`);
      if (layer.filter) validateFilter(layer.filter);
    }
  }
  function envelope(param, env, time, gate, peak) {
    const scale = Math.min(1, gate / Math.max(1e-6, env.attack + env.decay));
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
  function makeFilter(ctx, def, time, gate) {
    const node = ctx.createBiquadFilter();
    node.type = def.type;
    const ceiling = ctx.sampleRate * 0.45;
    node.frequency.setValueAtTime(Math.min(def.start ?? def.cutoff, ceiling), time);
    if (def.start !== void 0 && def.attack > 0)
      node.frequency.exponentialRampToValueAtTime(Math.min(def.cutoff, ceiling), time + Math.min(gate, def.attack));
    else node.frequency.setValueAtTime(Math.min(def.cutoff, ceiling), time);
    node.Q.setValueAtTime(def.q, time);
    return node;
  }
  function noiseBuffer(ctx) {
    const cached = noiseBuffers.get(ctx);
    if (cached) return cached;
    const buffer = ctx.createBuffer(1, Math.ceil(ctx.sampleRate), ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
    noiseBuffers.set(ctx, buffer);
    return buffer;
  }
  function playModeledVoice(ctx, voice, frequency, time, gate, destination, chordGain = 1, bpm = 120) {
    scheduleVoice(ctx, voice, frequency, time, gate, destination, chordGain, false, bpm);
  }
  function scheduleVoice(ctx, voice, frequency, time, gate, destination, chordGain, held, bpm) {
    if (!Number.isFinite(frequency) || frequency <= 0 || !Number.isFinite(gate) || gate <= 0)
      throw new Error("Voice needs a positive finite pitch and note duration");
    const amplitude = ctx.createGain();
    envelope(amplitude.gain, voice.envelope, time, gate, voice.volume * chordGain);
    amplitude.connect(destination);
    const nodes = [amplitude];
    const modulators = [];
    const addFilter = (def, target) => {
      const filter = makeFilter(ctx, def, time, gate);
      filter.connect(target);
      nodes.push(filter);
      if (def.lfo && (def.lfo.depth ?? 1) > 0) {
        const modulator = ctx.createOscillator();
        const amount = ctx.createGain();
        modulator.type = def.lfo.wave ?? "sine";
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
    const sources = [];
    const oscillators = [];
    let carrierPitch = 0;
    const gates = held ? [{ param: amplitude.gain, env: voice.envelope, peak: voice.volume * chordGain }] : [];
    const total = voice.layers.reduce((sum, layer) => sum + layer.level, 0);
    const end = time + gate + voice.envelope.release + 5e-3;
    for (const layer of voice.layers) {
      if (layer.level === 0) continue;
      let source;
      if (layer.kind === "oscillator") {
        const pitch = frequency * layer.ratio * Math.pow(2, layer.detune / 1200);
        if (pitch >= ctx.sampleRate * 0.49) continue;
        if (!layer.wave) throw new Error("Voice oscillator needs a waveform");
        const oscillator = ctx.createOscillator();
        oscillator.type = layer.wave;
        oscillator.frequency.setValueAtTime(pitch, time);
        if (!oscillators.length) carrierPitch = pitch;
        oscillators.push(oscillator);
        source = oscillator;
      } else {
        const noise = ctx.createBufferSource();
        noise.buffer = noiseBuffer(ctx);
        noise.loop = true;
        source = noise;
      }
      const level = ctx.createGain();
      const env = layer.envelope ? voice.envelopes[layer.envelope] : void 0;
      if (env) {
        envelope(level.gain, env, time, gate, layer.level / total);
        if (held) gates.push({ param: level.gain, env, peak: layer.level / total });
      } else level.gain.setValueAtTime(layer.level / total, time);
      if (layer.filter) {
        source.connect(addFilter(layer.filter, level));
      } else source.connect(level);
      level.connect(root);
      nodes.push(level);
      sources.push(source);
    }
    const fm = voice.fm;
    const modulatorPitch = carrierPitch * (fm?.ratio ?? 0);
    if (fm && oscillators.length && modulatorPitch < ctx.sampleRate * 0.45) {
      const deviation = Math.min(fm.depth * modulatorPitch, ctx.sampleRate * 0.48 - carrierPitch);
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
      modulator.type = "sine";
      modulator.frequency.setValueAtTime(vibrato.rate, time);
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
    for (const modulator of modulators) {
      modulator.start(time);
      modulator.stop(end);
    }
    let pending = sources.length;
    const cleanup = () => {
      for (const node of nodes) node.disconnect();
      for (const modulator of modulators) modulator.disconnect();
    };
    if (!pending) {
      cleanup();
      return;
    }
    for (const source of sources) {
      source.onended = () => {
        source.disconnect();
        if (--pending === 0) cleanup();
      };
      source.start(time);
      source.stop(end);
    }
    if (!held) return;
    let released = false;
    return () => {
      const now = ctx.currentTime;
      if (released || now >= time + gate || pending === 0) return;
      released = true;
      const age = Math.max(0, now - time);
      for (const { param, env, peak } of gates) {
        const value = age < env.attack ? age / env.attack : age < env.attack + env.decay ? 1 - (1 - env.sustain) * (age - env.attack) / env.decay : env.sustain;
        if (typeof param.cancelAndHoldAtTime === "function") param.cancelAndHoldAtTime(now);
        else {
          param.cancelScheduledValues(now);
          param.setValueAtTime(peak * value, now);
        }
        const release = Math.max(5e-3, env.release);
        param.linearRampToValueAtTime(0, now + release);
      }
      const stop = now + Math.max(5e-3, voice.envelope.release) + 5e-3;
      for (const source of sources) source.stop(stop);
      for (const modulator of modulators) modulator.stop(stop);
    };
  }

  // src/sampled_voice.ts
  var sampleCache = /* @__PURE__ */ new WeakMap();
  var nextNativeSampleId = 1e4;
  function getCache(ctx) {
    let map = sampleCache.get(ctx);
    if (!map) {
      map = /* @__PURE__ */ new Map();
      sampleCache.set(ctx, map);
    }
    return map;
  }
  function zoneKey(zone) {
    const s = zone.source;
    if (s.kind === "encoded") {
      return `enc:${s.format}:${s.data_base64.length}:${s.data_base64.slice(0, 32)}`;
    }
    if (s.kind === "pcm") {
      return `pcm:${zone.root_hz.toFixed(3)}:${s.duration}:${JSON.stringify(s.steps)}`;
    }
    return `proc:${s.model}:${zone.root_hz.toFixed(3)}:${s.duration}:${s.brightness}:${s.damping}:${s.breath}:${s.body}:${s.drone}`;
  }
  function bounded2(value, low, high, label) {
    if (!Number.isFinite(value) || value < low || value > high) {
      throw new Error(`SampledVoice ${label} must be between ${low} and ${high}`);
    }
  }
  function validateEnvelope2(env) {
    for (const key of ["attack", "decay", "release"]) bounded2(env[key], 0, 5, key);
    bounded2(env.sustain, 0, 1, "sustain");
  }
  function validateFilter2(filter) {
    if (!["lowpass", "highpass", "bandpass", "notch"].includes(filter.type)) {
      throw new Error("Unknown sampled voice filter");
    }
    bounded2(filter.cutoff, 20, 2e4, "filter cutoff");
    bounded2(filter.q, 0.1, 10, "filter q");
    bounded2(filter.attack, 0, 5, "filter attack");
    if (filter.start !== void 0) bounded2(filter.start, 20, 2e4, "filter start");
    if (filter.lfo !== void 0) validateFilterLfo(filter.lfo);
  }
  function validateSampledVoice(voice) {
    bounded2(voice.volume, 0, 0.5, "volume");
    validateEnvelope2(voice.envelope);
    if (voice.filter) validateFilter2(voice.filter);
    if (voice.effects) validateFilter2(voice.effects.filter);
    if (voice.vibrato) {
      bounded2(voice.vibrato.rate, 0.1, 12, "vibrato rate");
      bounded2(voice.vibrato.depth, 0, 50, "vibrato depth");
      bounded2(voice.vibrato.delay, 0, 10, "vibrato delay");
      bounded2(voice.vibrato.attack, 0, 5, "vibrato attack");
    }
    if (!Array.isArray(voice.zones) || voice.zones.length < 1 || voice.zones.length > 16) {
      throw new Error("SampledVoice needs 1-16 zones");
    }
  }
  function makeRng(seed) {
    let s = seed >>> 0 || 1;
    return () => {
      s ^= s << 13;
      s ^= s >>> 17;
      s ^= s << 5;
      return (s >>> 0) / 4294967296 * 2 - 1;
    };
  }
  var FormantBiquad = class {
    constructor(type, freq, q, rate, gainDb = 0) {
      this.b0 = 1;
      this.b1 = 0;
      this.b2 = 0;
      this.a1 = 0;
      this.a2 = 0;
      this.z1 = 0;
      this.z2 = 0;
      const w0 = 2 * Math.PI * Math.min(freq, rate * 0.44) / rate;
      const cos = Math.cos(w0);
      const sin = Math.sin(w0);
      const alpha = sin / (2 * Math.max(0.25, q));
      let b0 = 1, b1 = 0, b2 = 0, a0 = 1, a1 = 0, a2 = 0;
      if (type === "bandpass") {
        b0 = alpha;
        b1 = 0;
        b2 = -alpha;
        a0 = 1 + alpha;
        a1 = -2 * cos;
        a2 = 1 - alpha;
      } else if (type === "lowpass") {
        b0 = (1 - cos) * 0.5;
        b1 = 1 - cos;
        b2 = (1 - cos) * 0.5;
        a0 = 1 + alpha;
        a1 = -2 * cos;
        a2 = 1 - alpha;
      } else {
        const A = Math.pow(10, gainDb / 40);
        b0 = 1 + alpha * A;
        b1 = -2 * cos;
        b2 = 1 - alpha * A;
        a0 = 1 + alpha / A;
        a1 = -2 * cos;
        a2 = 1 - alpha / A;
      }
      this.b0 = b0 / a0;
      this.b1 = b1 / a0;
      this.b2 = b2 / a0;
      this.a1 = a1 / a0;
      this.a2 = a2 / a0;
    }
    process(x) {
      const y = this.b0 * x + this.z1;
      this.z1 = this.b1 * x - this.a1 * y + this.z2;
      this.z2 = this.b2 * x - this.a2 * y;
      return y;
    }
  };
  function alignLoopWindow(rootHz, durationSec, loopStart, loopEnd) {
    if (loopStart === void 0 || loopEnd === void 0 || loopEnd <= loopStart) return null;
    const period = 1 / Math.max(20, rootHz);
    const startCycles = Math.max(1, Math.round(loopStart / period));
    let endCycles = Math.round(loopEnd / period);
    const maxCycles = Math.floor((durationSec - 0.02) / period);
    if (endCycles > maxCycles) endCycles = maxCycles;
    if (endCycles <= startCycles + 4) return null;
    return { start: startCycles * period, end: endCycles * period };
  }
  function bakeProceduralSample(sampleRate, rootHz, params) {
    const length = Math.max(256, Math.min(Math.round(params.duration * sampleRate), sampleRate * 10));
    const out = new Float32Array(length);
    const rand = makeRng(Math.round(rootHz * 100) + params.model.length * 997);
    const brightness = Math.max(0, Math.min(1, params.brightness));
    const damping = Math.max(0, Math.min(1, params.damping));
    const breath = Math.max(0, Math.min(1, params.breath));
    const body = Math.max(0, Math.min(1, params.body));
    const drone = Math.max(0, Math.min(1, params.drone));
    const twoPi = 2 * Math.PI;
    if (params.model === "plucked_string") {
      const period = sampleRate / rootHz;
      const delayLen = Math.max(4, Math.floor(period));
      const frac = period - delayLen;
      const ring = new Float32Array(delayLen + 2);
      const pickPos = Math.max(2, Math.floor(delayLen * (0.18 + 0.16 * (1 - brightness))));
      const exciteLp = new FormantBiquad("lowpass", 1400 + brightness * 3800, 0.7, sampleRate);
      for (let i = 0; i < delayLen; i++) {
        const tri = i < pickPos ? i / pickPos : (delayLen - i) / Math.max(1, delayLen - pickPos);
        const raw = (tri * 2 - 1) * 0.65 + rand() * 0.35;
        ring[i] = exciteLp.process(raw);
      }
      for (let i = delayLen - 1; i >= pickPos; i--) {
        ring[i] -= ring[i - pickPos] * 0.35;
      }
      const body1 = new FormantBiquad("bandpass", 210, 2.2, sampleRate);
      const body2 = new FormantBiquad("bandpass", 460, 2.5, sampleRate);
      const warmOut = new FormantBiquad("lowpass", 2800 + brightness * 3400, 0.7, sampleRate);
      const decay = 0.9982 - damping * 42e-4;
      const blend = 0.42 + brightness * 0.3;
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
        const atk = Math.min(1, i / (sampleRate * 25e-4));
        out[i] = warmOut.process(mixed) * atk;
      }
    } else if (params.model === "wind_reed") {
      const chiffFilter = new FormantBiquad("bandpass", rootHz * 2.2, 2.8, sampleRate);
      const airFilter = new FormantBiquad("bandpass", rootHz * 2.8 + 600, 1.8, sampleRate);
      const warmLp = new FormantBiquad("lowpass", 2400 + brightness * 2800, 0.7, sampleRate);
      const harmonics = [
        1,
        0.26 + brightness * 0.16,
        0.08 + brightness * 0.1,
        0.03 + brightness * 0.05,
        0.01 + brightness * 0.02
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
    } else if (params.model === "bagpipe") {
      const f1 = new FormantBiquad("peaking", 960, 2.2, sampleRate, 4.5);
      const f2 = new FormantBiquad("peaking", 2050, 2.5, sampleRate, 3.5 * (0.4 + brightness * 0.6));
      const chanterLp = new FormantBiquad("lowpass", 2500 + brightness * 1800, 0.75, sampleRate);
      const droneLp = new FormantBiquad("lowpass", 780 + brightness * 350, 0.7, sampleRate);
      const chanterH = [0.75, 0.92, 0.78, 0.58, 0.44, 0.3, 0.2, 0.12, 0.07, 0.04];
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
        if (drone > 1e-3) {
          let d = 0;
          const wd = w * 0.5;
          for (let h = 0; h < droneH.length; h++) {
            d += droneH[h] * Math.sin(wd * (h + 1));
          }
          droneSig = droneLp.process(d * 0.25) * drone * 0.42 * onset;
        }
        out[i] = chanter + droneSig;
      }
    } else if (params.model === "bowed_string") {
      const body1 = new FormantBiquad("peaking", 260, 1.8, sampleRate, 4 * body);
      const body2 = new FormantBiquad("peaking", 520, 2, sampleRate, 3 * body);
      const warmLp = new FormantBiquad("lowpass", 1600 + brightness * 2e3, 0.7, sampleRate);
      const stringH = [1, 0.58, 0.34, 0.2, 0.12, 0.07, 0.04, 0.02];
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
      const flare = new FormantBiquad("peaking", 720 + brightness * 420, 1.8, sampleRate, 4.5);
      const lp = new FormantBiquad("lowpass", 1700 + brightness * 2200, 0.75, sampleRate);
      for (let i = 0; i < length; i++) {
        const t = i / sampleRate;
        const lip = Math.min(1, t / 0.055);
        const w = twoPi * rootHz * t;
        const brass = Math.sin(w) * 0.72 + Math.sin(2 * w) * (0.42 * lip) + Math.sin(3 * w) * (0.24 * lip * brightness) + Math.sin(4 * w) * (0.12 * lip * brightness) + Math.sin(5 * w) * (0.06 * lip * brightness);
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
  function bakePcmRecipe(sampleRate, rootHz, duration, steps) {
    const length = Math.max(256, Math.min(Math.round(duration * sampleRate), sampleRate * 10));
    const out = new Float32Array(length);
    const rand = makeRng(Math.round(rootHz * 100) + steps.length * 1319);
    const twoPi = 2 * Math.PI;
    for (const step of steps) {
      if (step.op === "harmonics") {
        const freq = rootHz * step.ratio;
        const lp = step.cutoff ? new FormantBiquad("lowpass", step.cutoff, 0.75, sampleRate) : null;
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
      } else if (step.op === "pluck") {
        const period = sampleRate / rootHz;
        const delayLen = Math.max(4, Math.floor(period));
        const frac = period - delayLen;
        const ring = new Float32Array(delayLen + 2);
        const pickPos = Math.max(2, Math.floor(delayLen * step.pick));
        const exciteLp = new FormantBiquad("lowpass", 1400 + step.brightness * 3800, 0.7, sampleRate);
        for (let i = 0; i < delayLen; i++) {
          const tri = i < pickPos ? i / pickPos : (delayLen - i) / Math.max(1, delayLen - pickPos);
          ring[i] = exciteLp.process((tri * 2 - 1) * 0.65 + rand() * 0.35);
        }
        for (let i = delayLen - 1; i >= pickPos; i--) {
          ring[i] -= ring[i - pickPos] * 0.35;
        }
        const decay = 0.9982 - step.damping * 42e-4;
        const blend = 0.42 + step.brightness * 0.3;
        let idx = 0;
        let prev = 0;
        for (let i = 0; i < length; i++) {
          const nextIdx = (idx + 1) % delayLen;
          const interp = ring[idx] * (1 - frac) + ring[nextIdx] * frac;
          const filtered = decay * (interp * blend + prev * (1 - blend));
          prev = interp;
          ring[idx] = filtered;
          idx = nextIdx;
          const atk = Math.min(1, i / (sampleRate * 25e-4));
          out[i] += filtered * step.level * atk;
        }
      } else if (step.op === "chiff") {
        const bp = new FormantBiquad("bandpass", step.freq, step.q, sampleRate);
        for (let i = 0; i < length; i++) {
          const t = i / sampleRate;
          const env = Math.exp(-t * step.decay) * (1 - Math.exp(-t * 240));
          out[i] += bp.process(rand()) * env * step.level;
        }
      } else if (step.op === "air") {
        const bp = new FormantBiquad("bandpass", step.freq, step.q, sampleRate);
        const atkSamples = Math.max(1, step.attack * sampleRate);
        for (let i = 0; i < length; i++) {
          const env = step.attack > 0 ? Math.min(1, i / atkSamples) : 1;
          out[i] += bp.process(rand()) * step.level * env;
        }
      } else if (step.op === "formant") {
        const kind = step.kind === "bandpass" ? "bandpass" : "peaking";
        const f = new FormantBiquad(kind, step.freq, step.q, sampleRate, step.gain);
        for (let i = 0; i < length; i++) out[i] = f.process(out[i]);
      } else if (step.op === "body") {
        const bp = new FormantBiquad("bandpass", step.freq, step.q, sampleRate);
        const dry = 1 - step.mix * 0.35;
        for (let i = 0; i < length; i++) {
          out[i] = out[i] * dry + bp.process(out[i]) * step.mix;
        }
      } else if (step.op === "filter") {
        const kind = step.kind === "bandpass" ? "bandpass" : "lowpass";
        const f = new FormantBiquad(kind, step.cutoff, step.q, sampleRate);
        for (let i = 0; i < length; i++) out[i] = f.process(out[i]);
      } else if (step.op === "normalize") {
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
  function base64ToArrayBuffer(b64) {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes.buffer;
  }
  function resolveSampleBuffer(ctx, zone) {
    const cache = getCache(ctx);
    const key = zoneKey(zone);
    const existing = cache.get(key);
    if (existing) return existing;
    const entry = {};
    cache.set(key, entry);
    if (zone.source.kind === "procedural") {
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
    if (zone.source.kind === "pcm") {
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
    const nativeDecode = globalThis.__runeAudioDecodeSample;
    if (typeof nativeDecode === "function") {
      const id = nextNativeSampleId++;
      nativeDecode(id, zone.source.format, zone.source.data_base64);
      entry.nativeId = id;
      entry.loopStart = zone.loop_start;
      entry.loopEnd = zone.loop_end;
      return entry;
    }
    if (typeof ctx.decodeAudioData === "function") {
      const raw = base64ToArrayBuffer(zone.source.data_base64);
      entry.loopStart = zone.loop_start;
      entry.loopEnd = zone.loop_end;
      entry.decoding = ctx.decodeAudioData(raw).then((decoded) => {
        entry.buffer = decoded;
        return decoded;
      }).catch(() => null);
    }
    return entry;
  }
  function prewarmSampledVoices(ctx, voices) {
    if (!voices) return;
    for (const voice of Object.values(voices)) {
      for (const zone of voice.zones) {
        resolveSampleBuffer(ctx, zone);
      }
    }
  }
  function selectZone(zones, frequency) {
    for (const zone of zones) {
      const lowOk = zone.low_hz === void 0 || frequency >= zone.low_hz * 0.99;
      const highOk = zone.high_hz === void 0 || frequency <= zone.high_hz * 1.01;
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
  function applyEnvelope(param, env, time, gate, peak) {
    const scale = Math.min(1, gate / Math.max(1e-6, env.attack + env.decay));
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
  function makeFilter2(ctx, def, time, gate) {
    const node = ctx.createBiquadFilter();
    node.type = def.type;
    const ceiling = ctx.sampleRate * 0.45;
    node.frequency.setValueAtTime(Math.min(def.start ?? def.cutoff, ceiling), time);
    if (def.start !== void 0 && def.attack > 0) {
      node.frequency.exponentialRampToValueAtTime(
        Math.min(def.cutoff, ceiling),
        time + Math.min(gate, def.attack)
      );
    } else {
      node.frequency.setValueAtTime(Math.min(def.cutoff, ceiling), time);
    }
    node.Q.setValueAtTime(def.q, time);
    return node;
  }
  function playSampledVoice(ctx, voice, frequency, time, gate, destination, chordGain = 1, bpm = 120) {
    if (!Number.isFinite(frequency) || frequency <= 0 || !Number.isFinite(gate) || gate <= 0) {
      throw new Error("SampledVoice needs a positive finite pitch and note duration");
    }
    const zone = selectZone(voice.zones, frequency);
    const cached = resolveSampleBuffer(ctx, zone);
    if (!cached.buffer && cached.nativeId === void 0) {
      return;
    }
    const amplitude = ctx.createGain();
    applyEnvelope(amplitude.gain, voice.envelope, time, gate, voice.volume * zone.gain * chordGain);
    amplitude.connect(destination);
    let target = amplitude;
    const stopAt = time + gate + voice.envelope.release + 0.02;
    const addFilter = (def, next) => {
      const filter = makeFilter2(ctx, def, time, gate);
      filter.connect(next);
      if (def.lfo && (def.lfo.depth ?? 1) > 0) {
        const lfoDepth = def.lfo.depth ?? 1;
        const lfo = ctx.createOscillator();
        const depth = ctx.createGain();
        lfo.type = def.lfo.wave ?? "sine";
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
    if (cached.nativeId !== void 0) {
      source.__nativeBufferId = cached.nativeId;
    } else if (cached.buffer) {
      source.buffer = cached.buffer;
    }
    const rate = frequency / zone.root_hz * Math.pow(2, zone.tuning / 1200);
    source.playbackRate.setValueAtTime(Math.max(0.05, Math.min(16, rate)), time);
    const ls = cached.loopStart ?? zone.loop_start;
    const le = cached.loopEnd ?? zone.loop_end;
    if (ls !== void 0 && le !== void 0 && le > ls) {
      source.loop = true;
      source.loopStart = ls;
      source.loopEnd = le;
    }
    source.connect(target);
    if (voice.vibrato && voice.vibrato.depth > 0 && source.detune) {
      const lfo = ctx.createOscillator();
      const depth = ctx.createGain();
      lfo.type = "sine";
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

  // src/audio.ts
  var audioCtx = null;
  var stepIndex = 0;
  var masterGain = null;
  var audioMuted = false;
  var syncPageAudio = true;
  var playbackUnlocked = true;
  var pendingMusic = null;
  function configureAudioHost(options) {
    syncPageAudio = options.syncPage;
    playbackUnlocked = !options.deferPlayback;
    pendingMusic = null;
    audioSync.configure({ getAudioContext: () => audioCtx, syncPage: syncPageAudio });
  }
  function unlockAudio() {
    playbackUnlocked = true;
    const context = getAudioContext();
    const track = pendingMusic;
    pendingMusic = null;
    if (track) {
      playMusic(track.track, track.beat, track.fade);
      if (track.tempo !== void 0) setMusicTempo(track.tempo);
    }
    return context;
  }
  var sfxMasterGain = null;
  function sfxOutput(ctx) {
    if (!sfxMasterGain) {
      sfxMasterGain = ctx.createGain();
      sfxMasterGain.gain.setValueAtTime(0.65, ctx.currentTime);
      sfxMasterGain.connect(audioOutput(ctx));
    }
    return sfxMasterGain;
  }
  function audioOutput(ctx) {
    if (!masterGain) {
      masterGain = ctx.createGain();
      masterGain.gain.setValueAtTime(audioMuted ? 0 : 1, ctx.currentTime);
      masterGain.connect(ctx.destination);
    }
    return masterGain;
  }
  var registeredSounds = {};
  var registeredMusic = {};
  var registeredVoices = /* @__PURE__ */ new Map();
  var registeredSampledVoices = /* @__PURE__ */ new Map();
  var arrangements = /* @__PURE__ */ new Map();
  function registerSounds(definitions) {
    if (!definitions) return;
    for (const [key, val] of Object.entries(definitions)) {
      registeredSounds[key.toLowerCase()] = val;
    }
  }
  function registerMusic(definitions) {
    if (!definitions) return;
    for (const [key, val] of Object.entries(definitions)) {
      const name = key.toLowerCase();
      for (const voice of Object.values(val.voices ?? {})) {
        validateVoice(voice);
      }
      for (const voice of Object.values(val.sampled_voices ?? {})) {
        validateSampledVoice(voice);
      }
      for (const instrument of Object.values(val.instruments ?? {})) {
        if (instrument.startsWith("voice:") && !Object.prototype.hasOwnProperty.call(val.voices ?? {}, instrument.slice(6).toLowerCase()))
          throw new Error(`Unknown music voice: ${instrument}`);
        if (instrument.startsWith("sample:") && !Object.prototype.hasOwnProperty.call(val.sampled_voices ?? {}, instrument.slice(7).toLowerCase()))
          throw new Error(`Unknown sampled voice: ${instrument}`);
      }
      const arrangement = compileMusicArrangement(val, parseTrackPattern);
      for (const [voiceName, voice] of Object.entries(val.voices ?? {}))
        registeredVoices.set(voiceName.toLowerCase(), voice);
      for (const [voiceName, voice] of Object.entries(val.sampled_voices ?? {}))
        registeredSampledVoices.set(voiceName.toLowerCase(), voice);
      if (arrangement) arrangements.set(name, arrangement);
      else arrangements.delete(name);
      registeredMusic[name] = arrangement ? { ...val, bars: arrangement.bars } : val;
    }
  }
  function getAudioContext() {
    if (!playbackUnlocked || typeof window === "undefined") return null;
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return null;
    if (!audioCtx) {
      audioCtx = new AudioCtx();
    }
    if (audioCtx && audioCtx.state === "suspended") {
      audioCtx.resume().catch(() => {
      });
    }
    return audioCtx;
  }
  var NOTE_OFFSETS = {
    C: 0,
    D: 2,
    E: 4,
    F: 5,
    G: 7,
    A: 9,
    B: 11
  };
  function parseNoteToFreq(noteStr) {
    const trimmed = noteStr.trim();
    const num = Number(trimmed);
    if (!isNaN(num) && num > 0) return num;
    const match = trimmed.toUpperCase().match(/^([A-G])([#B]?)([0-8])$/);
    if (!match) return 440;
    const [, letter, accidental, octaveStr] = match;
    let semitone = NOTE_OFFSETS[letter] || 0;
    if (accidental === "#") semitone += 1;
    else if (accidental === "B") semitone -= 1;
    const octave = parseInt(octaveStr, 10);
    const midi = (octave + 1) * 12 + semitone;
    return 440 * Math.pow(2, (midi - 69) / 12);
  }
  function playSound(type, arg) {
    if (audioMuted) return;
    const ctx = getAudioContext();
    if (!ctx) return;
    const now = ctx.currentTime;
    const soundName = String(type || "").trim().toLowerCase();
    if (Object.prototype.hasOwnProperty.call(registeredSounds, soundName)) {
      playCustomSound(ctx, registeredSounds[soundName], now, arg);
      return;
    }
    switch (soundName) {
      case "laser":
      case "pew":
      case "fire": {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(880, now);
        osc.frequency.exponentialRampToValueAtTime(110, now + 0.12);
        gain.gain.setValueAtTime(0.25, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.12);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx));
        osc.start(now);
        osc.stop(now + 0.13);
        break;
      }
      case "hit":
      case "damage": {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "square";
        osc.frequency.setValueAtTime(180, now);
        osc.frequency.exponentialRampToValueAtTime(40, now + 0.09);
        gain.gain.setValueAtTime(0.35, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.09);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx));
        osc.start(now);
        osc.stop(now + 0.1);
        break;
      }
      case "explosion":
      case "boom": {
        playNoiseBurst(ctx, now, 0.35, 800, 60, 0.45);
        break;
      }
      case "step":
      case "move": {
        const steps = [110, 98, 87, 82];
        const freq = steps[stepIndex % steps.length];
        stepIndex += 1;
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "square";
        osc.frequency.setValueAtTime(freq, now);
        gain.gain.setValueAtTime(0.2, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.08);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx));
        osc.start(now);
        osc.stop(now + 0.09);
        break;
      }
      case "coin":
      case "powerup": {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(587.33, now);
        osc.frequency.setValueAtTime(880, now + 0.08);
        gain.gain.setValueAtTime(0.2, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.28);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx));
        osc.start(now);
        osc.stop(now + 0.29);
        break;
      }
      case "gameover": {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(330, now);
        osc.frequency.linearRampToValueAtTime(293, now + 0.15);
        osc.frequency.linearRampToValueAtTime(261, now + 0.3);
        osc.frequency.linearRampToValueAtTime(196, now + 0.55);
        gain.gain.setValueAtTime(0.3, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.6);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx));
        osc.start(now);
        osc.stop(now + 0.62);
        break;
      }
      case "victory":
      case "win": {
        const notes = [523.25, 659.25, 783.99, 1046.5];
        notes.forEach((freq, idx) => {
          const start = now + idx * 0.12;
          const osc = ctx.createOscillator();
          const gain = ctx.createGain();
          osc.type = "triangle";
          osc.frequency.setValueAtTime(freq, start);
          gain.gain.setValueAtTime(0.25, start);
          gain.gain.exponentialRampToValueAtTime(0.01, start + 0.15);
          osc.connect(gain);
          gain.connect(sfxOutput(ctx));
          osc.start(start);
          osc.stop(start + 0.16);
        });
        break;
      }
      case "tone": {
        const freq = typeof arg === "number" ? arg : 440;
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = "sine";
        osc.frequency.setValueAtTime(freq, now);
        gain.gain.setValueAtTime(0.2, now);
        gain.gain.exponentialRampToValueAtTime(0.01, now + 0.15);
        osc.connect(gain);
        gain.connect(sfxOutput(ctx));
        osc.start(now);
        osc.stop(now + 0.16);
        break;
      }
      default:
        break;
    }
  }
  function playNoiseBurst(ctx, now, duration, filterStart, filterEnd, volume, filterType = "lowpass", attack = 0) {
    const bufferSize = Math.max(1, Math.floor(ctx.sampleRate * duration));
    const buffer = ctx.createBuffer(1, bufferSize, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < bufferSize; i += 1) {
      data[i] = Math.random() * 2 - 1;
    }
    const noise = ctx.createBufferSource();
    noise.buffer = buffer;
    const filter = ctx.createBiquadFilter();
    filter.type = filterType;
    filter.frequency.setValueAtTime(Math.max(20, filterStart), now);
    filter.frequency.exponentialRampToValueAtTime(Math.max(20, filterEnd), now + duration);
    const gain = ctx.createGain();
    sweepEnvelope(gain.gain, now, duration, volume, attack);
    noise.connect(filter);
    filter.connect(gain);
    gain.connect(sfxOutput(ctx));
    noise.start(now);
    noise.stop(now + duration + 0.01);
  }
  function sweepEnvelope(gain, now, duration, volume, attack) {
    if (attack > 0 && duration > 0 && volume > 0) {
      gain.setValueAtTime(0, now);
      gain.linearRampToValueAtTime(volume, now + Math.min(attack, duration * 0.98));
    } else {
      gain.setValueAtTime(volume, now);
    }
    gain.exponentialRampToValueAtTime(1e-3, now + duration);
  }
  function playCustomSound(ctx, def, now, arg) {
    const duration = def.duration || 0.12;
    const volume = def.volume !== void 0 ? def.volume : 0.25;
    const wave = (def.wave || "square").toLowerCase();
    if (wave === "noise") {
      const fStart = def.filter?.start_freq || 800;
      const fEnd = def.filter?.end_freq || 60;
      const fType = def.filter?.filter_type || "lowpass";
      playNoiseBurst(ctx, now, duration, fStart, fEnd, volume, fType, def.attack);
      return;
    }
    if (def.sequence && def.sequence.length > 0) {
      let offset = 0;
      for (const [freq, noteDur] of def.sequence) {
        const start = now + offset;
        const osc2 = ctx.createOscillator();
        const gain2 = ctx.createGain();
        osc2.type = wave || "square";
        osc2.frequency.setValueAtTime(freq, start);
        gain2.gain.setValueAtTime(volume, start);
        gain2.gain.exponentialRampToValueAtTime(0.01, start + noteDur);
        osc2.connect(gain2);
        gain2.connect(sfxOutput(ctx));
        osc2.start(start);
        osc2.stop(start + noteDur + 0.01);
        offset += noteDur;
      }
      return;
    }
    let startFreq = def.freq_start || 440;
    if (def.notes && def.notes.length > 0) {
      startFreq = def.notes[stepIndex % def.notes.length];
      stepIndex += 1;
    } else if (typeof arg === "number") {
      startFreq = arg;
    }
    const endFreq = def.freq_end !== null && def.freq_end !== void 0 ? def.freq_end : startFreq;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = wave || "square";
    osc.frequency.setValueAtTime(Math.max(1, startFreq), now);
    if (endFreq !== startFreq) {
      if (def.curve === "linear") {
        osc.frequency.linearRampToValueAtTime(Math.max(1, endFreq), now + duration);
      } else {
        osc.frequency.exponentialRampToValueAtTime(Math.max(1, endFreq), now + duration);
      }
    }
    sweepEnvelope(gain.gain, now, duration, volume, def.attack ?? 0);
    osc.connect(gain);
    gain.connect(sfxOutput(ctx));
    osc.start(now);
    osc.stop(now + duration + 0.01);
  }
  var activeMusicTrackName = null;
  var modeledVoiceTailEnd = 0;
  var musicSchedulerTimer = null;
  var musicMasterGain = null;
  var musicRouting = null;
  var clearFadingMusic;
  var musicVolume = 0.2;
  var musicTempoBpm = 128;
  var musicLoop = true;
  var isMusicPaused = false;
  var MUSIC_LOOKAHEAD = 0.25;
  var musicClock = null;
  var musicPausedBeat = 0;
  var tracksState = {};
  function parseTrackPattern(patternStr) {
    const events = [];
    const clean = patternStr.replace(/^\s*#.*$/gm, "").replace(/\s+#.*$/gm, "");
    const tokens = clean.split(/\s+/).filter(Boolean);
    for (let i = 0; i < tokens.length; i++) {
      const token = tokens[i];
      if (token === "|") {
        continue;
      }
      let noteToken = token;
      let durationNum = 8;
      if (token.startsWith("[") && token.includes("]")) {
        const closeIdx = token.indexOf("]");
        noteToken = token.slice(1, closeIdx);
        const after = token.slice(closeIdx + 1);
        if (after.startsWith(":")) {
          durationNum = Number(after.slice(1)) || 8;
        }
      } else {
        const parts = token.split(":");
        noteToken = parts[0].trim();
        durationNum = parts.length > 1 ? Number(parts[1].trim()) : 8;
      }
      const beats = durationNum > 0 ? 4 / durationNum : 0.5;
      if (noteToken === "-" || noteToken.toUpperCase() === "R" || noteToken === "_") {
        events.push({ stepId: i, pitch: 0, beats, isRest: true, isDrum: false });
        continue;
      }
      const subNotes = noteToken.split(/[,+]/).map((s) => s.trim()).filter(Boolean);
      const drumNames = ["kick", "snare", "hihat", "crash", "tom"];
      if (subNotes.length > 1) {
        const isAnyDrum = subNotes.some((s) => drumNames.includes(s.toLowerCase()));
        const pitches = subNotes.map((s) => {
          if (drumNames.includes(s.toLowerCase())) return s.toLowerCase();
          return parseNoteToFreq(s);
        });
        events.push({
          stepId: i,
          pitch: pitches[0],
          pitches,
          beats,
          isRest: false,
          isDrum: isAnyDrum
        });
      } else {
        const s = subNotes[0] || noteToken;
        if (drumNames.includes(s.toLowerCase())) {
          events.push({ stepId: i, pitch: s.toLowerCase(), beats, isRest: false, isDrum: true });
        } else {
          events.push({ stepId: i, pitch: parseNoteToFreq(s), beats, isRest: false, isDrum: false });
        }
      }
    }
    return events;
  }
  function playMusic(trackName, startBeat = 0, fadeSeconds = 0) {
    if (!playbackUnlocked) {
      pendingMusic = { track: trackName, beat: startBeat, fade: fadeSeconds };
      return;
    }
    const ctx = getAudioContext();
    if (!ctx) return;
    const key = String(trackName || "").trim().toLowerCase();
    if (registeredMusic[key]?.sampled_voices) {
      prewarmSampledVoices(ctx, registeredMusic[key].sampled_voices);
    }
    const def = registeredMusic[key];
    if (!def) {
      return;
    }
    const fade = Number.isFinite(fadeSeconds) ? Math.min(5, Math.max(0, fadeSeconds)) : 0;
    const outgoing = fade > 0 && musicMasterGain ? { gain: musicMasterGain, routing: musicRouting } : null;
    if (outgoing) {
      musicMasterGain = null;
      musicRouting = null;
    }
    stopMusic();
    activeMusicTrackName = key;
    musicTempoBpm = def.tempo || 128;
    musicLoop = def.loop_track !== false;
    musicVolume = def.volume !== void 0 ? def.volume : 0.2;
    isMusicPaused = false;
    tracksState = {};
    if (def.lead) {
      tracksState.lead = { events: parseTrackPattern(def.lead), index: 0, nextBeat: 0, instrument: "square" };
    }
    if (def.bass) {
      tracksState.bass = { events: parseTrackPattern(def.bass), index: 0, nextBeat: 0, instrument: "triangle" };
    }
    if (def.drums) {
      tracksState.drums = { events: parseTrackPattern(def.drums), index: 0, nextBeat: 0, instrument: "drums" };
    }
    if (def.tracks) {
      for (const [tName, tVal] of Object.entries(def.tracks)) {
        if (!tVal) continue;
        if (typeof tVal === "string") {
          tracksState[tName] = {
            events: parseTrackPattern(tVal),
            index: 0,
            nextBeat: 0,
            instrument: "sawtooth"
          };
        } else if (typeof tVal === "object" && tVal.notes) {
          tracksState[tName] = {
            events: parseTrackPattern(tVal.notes),
            index: 0,
            nextBeat: 0,
            instrument: tVal.instrument || "sawtooth",
            volume: tVal.volume,
            pan: tVal.pan,
            muted: tVal.muted
          };
        }
      }
    }
    const arrangement = arrangements.get(key);
    if (arrangement) {
      tracksState = /* @__PURE__ */ Object.create(null);
      for (const [channel, events] of Object.entries(arrangement.tracks)) {
        tracksState[channel] = {
          events,
          index: 0,
          nextBeat: 0,
          instrument: channel === "drums" ? "drums" : channel === "bass" ? "triangle" : "square"
        };
      }
    }
    for (const [channel, instrument] of Object.entries(def.instruments ?? {})) {
      if (Object.prototype.hasOwnProperty.call(tracksState, channel)) tracksState[channel].instrument = instrument;
    }
    const startTime = ctx.currentTime + 0.05;
    startMusicAtBeat(ctx, key, startBeat, startTime, outgoing ? fade : 0);
    if (outgoing) fadeOutMusic(ctx, outgoing, startTime, fade);
  }
  function musicTiming(track) {
    const def = registeredMusic[track];
    const timeSignature = def?.time_signature || "4/4";
    const beatsPerBar = timeSignature.startsWith("3/") ? 3 : 4;
    const maxTrackBeats = Math.max(0, ...Object.values(tracksState).map(
      (state) => state.events.reduce((sum, event) => sum + event.beats, 0)
    ));
    const appBars = syncPageAudio ? Number(window?.__RuneWeb?.ctx?.()?.app?.state?.bars) : 0;
    const totalBars = appBars > 0 ? appBars : def?.bars || (maxTrackBeats ? Math.ceil(maxTrackBeats / beatsPerBar) : 4);
    return { timeSignature, totalBars, totalBeats: Math.max(maxTrackBeats, totalBars * beatsPerBar) };
  }
  function generateReverbImpulse(ctx, decay = 1.5, preDelay = 0.01, reverse = false) {
    const sampleRate = ctx.sampleRate || 44100;
    const length = Math.max(128, Math.floor(sampleRate * Math.max(0.05, Math.min(10, decay))));
    const buffer = ctx.createBuffer(2, length, sampleRate);
    const left = buffer.getChannelData(0);
    const right = buffer.getChannelData(1);
    const preDelaySamples = Math.floor(sampleRate * Math.max(0, preDelay));
    for (let i = 0; i < length; i++) {
      if (i < preDelaySamples) {
        left[i] = 0;
        right[i] = 0;
      } else {
        const idx = reverse ? length - 1 - i : i - preDelaySamples;
        const progress = idx / (length - preDelaySamples);
        const env = Math.exp(-3.5 * progress);
        left[i] = (Math.random() * 2 - 1) * env;
        right[i] = (Math.random() * 2 - 1) * env;
      }
    }
    return buffer;
  }
  function generateBitcrushCurve(bits = 8, drive = 0) {
    const n = 4096;
    const curve = new Float32Array(n);
    const clampedBits = Math.max(2, Math.min(16, bits));
    const steps = Math.pow(2, clampedBits);
    const driveGain = 1 + Math.max(0, Math.min(5, drive * 4));
    for (let i = 0; i < n; i++) {
      let x = i * 2 / (n - 1) - 1;
      if (drive > 0) {
        x = Math.tanh(x * driveGain);
      }
      if (clampedBits < 16) {
        x = Math.round(x * (steps / 2)) / (steps / 2);
      }
      curve[i] = Math.max(-1, Math.min(1, x));
    }
    return curve;
  }
  function buildMusicEffectsBus(ctx, def, channels, destination, timing) {
    const fx = def.effects || {};
    const reverbConfig = fx.reverb || def.reverb;
    const delayConfig = fx.delay || def.delay;
    const filterConfig = fx.filter || def.filter;
    const crushConfig = fx.crush || fx.drive || def.crush;
    const chorusConfig = fx.chorus || def.chorus;
    const trackFx = def.track_effects || fx.tracks || {};
    if (!reverbConfig && !delayConfig && !filterConfig && !crushConfig && !chorusConfig && !Object.keys(trackFx).length) {
      return null;
    }
    const nodesToClean = [];
    const lfoNodes = [];
    let filterPhase;
    const tempoHandlers = [];
    const amountFor = (channel, effect, config) => {
      if (!config) return 0;
      const sends = trackFx[channel];
      const override = sends?.[effect] ?? (effect === "crush" ? sends?.drive : void 0);
      if (override !== void 0) return Math.max(0, Math.min(1, override));
      const selected = config.channels ?? config.tracks ?? fx.channels;
      return !selected || selected.includes(channel) ? 1 : 0;
    };
    const inserts = /* @__PURE__ */ new Map();
    const insertInput = (filtered, crushed) => {
      const key = Number(filtered) + Number(crushed) * 2;
      const cached = inserts.get(key);
      if (cached) return cached;
      const input = ctx.createGain();
      inserts.set(key, input);
      nodesToClean.push(input);
      let head = input;
      if (filtered && filterConfig && typeof ctx.createBiquadFilter === "function") {
        const node = ctx.createBiquadFilter();
        node.type = filterConfig.type ?? "lowpass";
        const cutoff = filterConfig.cutoff ?? filterConfig.frequency ?? 4e3;
        node.frequency.setValueAtTime(Math.max(20, Math.min(2e4, cutoff)), ctx.currentTime);
        node.Q.setValueAtTime(Math.max(0.1, filterConfig.q ?? filterConfig.resonance ?? 1), ctx.currentTime);
        const modulation = filterConfig.lfo;
        const depth = Math.max(0, Math.min(4, modulation?.depth ?? 1));
        if (modulation && depth > 0 && node.detune && typeof ctx.createOscillator === "function") {
          const lfo = ctx.createOscillator();
          lfo.type = modulation.wave ?? "sine";
          const synced = filterLfoDivision(modulation.division);
          const start = synced ? timing?.start ?? ctx.currentTime : ctx.currentTime;
          const rate = filterLfoRate(modulation, timing?.bpm ?? (def.tempo || 128));
          lfo.frequency.setValueAtTime(rate, start);
          const amount = ctx.createGain();
          amount.gain.setValueAtTime(depth * 1200, ctx.currentTime);
          lfo.connect(amount);
          amount.connect(node.detune);
          lfo.start(start);
          filterPhase ?? (filterPhase = (time = ctx.currentTime) => time < start ? void 0 : (time - start) * rate % 1);
          if (synced) {
            tempoHandlers.push((scheduledUntil, mark) => {
              lfo.frequency.cancelScheduledValues(Math.max(start + 1e-6, scheduledUntil));
              if (mark) lfo.frequency.setValueAtTime(filterLfoRate(modulation, mark.bpm), mark.time);
            });
          }
          lfoNodes.push(lfo);
          nodesToClean.push(amount);
        }
        head.connect(node);
        head = node;
        nodesToClean.push(node);
      }
      if (crushed && crushConfig && typeof ctx.createWaveShaper === "function") {
        const node = ctx.createWaveShaper();
        node.curve = generateBitcrushCurve(crushConfig.bits ?? 8, crushConfig.drive ?? 0);
        node.oversample = "none";
        head.connect(node);
        head = node;
        nodesToClean.push(node);
      }
      head.connect(destination);
      return input;
    };
    let delayInput = null;
    if (delayConfig && typeof ctx.createDelay === "function") {
      delayInput = ctx.createGain();
      delayInput.gain.setValueAtTime(1, ctx.currentTime);
      nodesToClean.push(delayInput);
      const dNode = ctx.createDelay(5);
      const dTime = Math.max(0.01, Math.min(4, delayConfig.time ?? 0.25));
      dNode.delayTime.setValueAtTime(dTime, ctx.currentTime);
      const dampFilter = ctx.createBiquadFilter();
      dampFilter.type = "lowpass";
      const dampFreq = delayConfig.damping || delayConfig.filter || 2800;
      dampFilter.frequency.setValueAtTime(dampFreq, ctx.currentTime);
      const fbGain = ctx.createGain();
      const fbVal = Math.max(0, Math.min(0.92, delayConfig.feedback ?? 0.35));
      fbGain.gain.setValueAtTime(fbVal, ctx.currentTime);
      const delayWet = ctx.createGain();
      const dWetVal = Math.max(0, Math.min(1, delayConfig.wet ?? 0.25));
      delayWet.gain.setValueAtTime(dWetVal, ctx.currentTime);
      delayInput.connect(dNode);
      dNode.connect(dampFilter);
      dampFilter.connect(fbGain);
      fbGain.connect(dNode);
      dampFilter.connect(delayWet);
      delayWet.connect(destination);
      nodesToClean.push(dNode, dampFilter, fbGain, delayWet);
    }
    let revInput = null;
    if (reverbConfig && typeof ctx.createConvolver === "function") {
      revInput = ctx.createGain();
      revInput.gain.setValueAtTime(1, ctx.currentTime);
      nodesToClean.push(revInput);
      const conv = ctx.createConvolver();
      conv.buffer = generateReverbImpulse(
        ctx,
        reverbConfig.decay ?? 1.5,
        reverbConfig.pre_delay ?? 0.01,
        reverbConfig.reverse ?? false
      );
      revInput.connect(conv);
      nodesToClean.push(conv);
      let revOut = conv;
      if (reverbConfig.filter) {
        const rf = ctx.createBiquadFilter();
        rf.type = "lowpass";
        rf.frequency.setValueAtTime(reverbConfig.filter, ctx.currentTime);
        conv.connect(rf);
        revOut = rf;
        nodesToClean.push(rf);
      }
      const revWet = ctx.createGain();
      const wetVal = Math.max(0, Math.min(1, reverbConfig.wet ?? 0.25));
      revWet.gain.setValueAtTime(wetVal, ctx.currentTime);
      revOut.connect(revWet);
      revWet.connect(destination);
      nodesToClean.push(revWet);
    }
    let chorusInput = null;
    if (chorusConfig && typeof ctx.createDelay === "function" && typeof ctx.createOscillator === "function") {
      chorusInput = ctx.createGain();
      chorusInput.gain.setValueAtTime(1, ctx.currentTime);
      nodesToClean.push(chorusInput);
      const cd = ctx.createDelay(0.1);
      const baseDelay = chorusConfig.delay ?? 0.018;
      cd.delayTime.setValueAtTime(baseDelay, ctx.currentTime);
      const lfo = ctx.createOscillator();
      lfo.type = "sine";
      const rate = chorusConfig.rate ?? 1.2;
      lfo.frequency.setValueAtTime(rate, ctx.currentTime);
      const lfoGain = ctx.createGain();
      const depth = chorusConfig.depth ?? 25e-4;
      lfoGain.gain.setValueAtTime(depth, ctx.currentTime);
      lfo.connect(lfoGain);
      lfoGain.connect(cd.delayTime);
      lfo.start(ctx.currentTime);
      lfoNodes.push(lfo);
      const chorusWet = ctx.createGain();
      const cWetVal = Math.max(0, Math.min(1, chorusConfig.wet ?? 0.3));
      chorusWet.gain.setValueAtTime(cWetVal, ctx.currentTime);
      chorusInput.connect(cd);
      cd.connect(chorusWet);
      chorusWet.connect(destination);
      nodesToClean.push(cd, lfoGain, chorusWet);
    }
    const masterInput = insertInput(amountFor("", "filter", filterConfig) > 0, amountFor("", "crush", crushConfig) > 0);
    const channelGains = {};
    for (const channel of channels) {
      const gain = ctx.createGain();
      gain.connect(insertInput(amountFor(channel, "filter", filterConfig) > 0, amountFor(channel, "crush", crushConfig) > 0));
      nodesToClean.push(gain);
      const sends = [
        { name: "delay", input: delayInput, config: delayConfig },
        { name: "reverb", input: revInput, config: reverbConfig },
        { name: "chorus", input: chorusInput, config: chorusConfig }
      ];
      for (const { name, input, config } of sends) {
        if (!input) continue;
        const amount = amountFor(channel, name, config);
        if (amount <= 0) continue;
        const send = ctx.createGain();
        send.gain.setValueAtTime(amount, ctx.currentTime);
        gain.connect(send);
        send.connect(input);
        nodesToClean.push(send);
      }
      channelGains[channel] = gain;
    }
    const nativeFx = globalThis.__runeAudioEffects;
    if (typeof nativeFx === "function" && (reverbConfig || delayConfig || chorusConfig || crushConfig)) {
      nativeFx(JSON.stringify({
        reverb: reverbConfig ?? null,
        delay: delayConfig ?? null,
        chorus: chorusConfig ?? null,
        crush: crushConfig ?? null
      }));
    }
    const cleanup = () => {
      if (typeof nativeFx === "function") nativeFx("{}");
      for (const lfo of lfoNodes) {
        try {
          lfo.stop();
        } catch {
        }
        try {
          lfo.disconnect();
        } catch {
        }
      }
      for (const n of nodesToClean) {
        try {
          n.disconnect?.();
        } catch {
        }
      }
    };
    return {
      masterInput,
      channelGains,
      lfoNodes,
      filterPhase,
      syncFilterTempo: (until, mark) => tempoHandlers.forEach((update) => update(until, mark)),
      cleanup
    };
  }
  function createMusicRouting(ctx, destination, channels) {
    const outputs = Object.fromEntries(channels.map((channel) => [channel, ctx.createGain()]));
    const postMix = ctx.createGain();
    let trackBus = null;
    let masterBus = null;
    let lastTracks;
    let lastMaster;
    function apply(def, start, clock) {
      const timing = { start, bpm: clock.tempoAt(start) };
      const trackKey = JSON.stringify([
        def.effects,
        def.track_effects,
        def.filter,
        def.crush,
        def.delay,
        def.reverb,
        def.chorus
      ]);
      const masterKey = JSON.stringify(def.master_effects ?? null);
      const changes = clock.pendingTempoChanges(start);
      const syncPending = (bus) => {
        for (const mark of changes) bus?.syncFilterTempo?.(mark.time - 1e-6, mark);
      };
      if (masterKey !== lastMaster) {
        const next = buildMusicEffectsBus(ctx, { effects: def.master_effects }, ["master"], destination, timing);
        syncPending(next);
        postMix.disconnect();
        postMix.connect(next?.channelGains.master ?? destination);
        masterBus?.cleanup();
        masterBus = next;
        lastMaster = masterKey;
      }
      if (trackKey !== lastTracks) {
        const next = buildMusicEffectsBus(ctx, def, channels, postMix, timing);
        syncPending(next);
        for (const [channel, input] of Object.entries(outputs)) {
          input.disconnect();
          input.connect(next?.channelGains[channel] ?? postMix);
        }
        trackBus?.cleanup();
        trackBus = next;
        lastTracks = trackKey;
      }
    }
    return {
      outputs,
      apply,
      syncFilterTempo(until, mark) {
        trackBus?.syncFilterTempo?.(until, mark);
        masterBus?.syncFilterTempo?.(until, mark);
      },
      cleanup() {
        for (const input of Object.values(outputs)) input.disconnect();
        postMix.disconnect();
        trackBus?.cleanup();
        masterBus?.cleanup();
      }
    };
  }
  function startMusicAtBeat(ctx, trackName, startBeat, startTime = ctx.currentTime + 0.05, fade = 0) {
    modeledVoiceTailEnd = 0;
    const timing = musicTiming(trackName);
    const beat = Math.max(0, Math.min(timing.totalBeats - 1e-6, Number.isFinite(startBeat) ? startBeat : 0));
    for (const track of Object.values(tracksState)) {
      let onset = 0;
      track.index = track.events.findIndex((event) => {
        if (onset + event.beats > beat) return true;
        onset += event.beats;
        return false;
      });
      if (track.index < 0) track.index = track.events.length;
      track.nextBeat = track.index === track.events.length ? onset : beat;
      track.elapsedInNote = track.index === track.events.length ? 0 : beat - onset;
    }
    musicMasterGain = ctx.createGain();
    if (fade > 0) {
      musicMasterGain.gain.setValueAtTime(0, startTime);
      musicMasterGain.gain.linearRampToValueAtTime(musicVolume, startTime + fade);
    } else {
      musicMasterGain.gain.setValueAtTime(musicVolume, ctx.currentTime);
    }
    musicMasterGain.connect(audioOutput(ctx));
    musicClock = new MusicClock(startTime, musicTempoBpm, beat);
    musicRouting = createMusicRouting(ctx, musicMasterGain, Object.keys(tracksState));
    musicRouting.apply(registeredMusic[trackName], startTime, musicClock);
    for (const [channel, track] of Object.entries(tracksState)) {
      if (track.muted) musicRouting.outputs[channel].gain.setValueAtTime(0, ctx.currentTime);
    }
    audioSync.configure({ getAudioContext: () => audioCtx, syncPage: syncPageAudio });
    audioSync.onPlay({ ...timing, track: trackName, tempo: musicTempoBpm, startTime, startBeat: beat, clock: musicClock });
    scheduleMusicTicks();
    musicSchedulerTimer = setInterval(scheduleMusicTicks, 25);
  }
  function stopMusic() {
    pendingMusic = null;
    audioSync.onStop();
    if (musicSchedulerTimer) {
      clearInterval(musicSchedulerTimer);
      musicSchedulerTimer = null;
    }
    activeMusicTrackName = null;
    modeledVoiceTailEnd = 0;
    musicPausedBeat = 0;
    isMusicPaused = false;
    tracksState = {};
    musicClock = null;
    clearFadingMusic?.();
    disconnectMusicGain();
  }
  function fadeOutMusic(ctx, outgoing, startTime, fade) {
    const gain = outgoing.gain.gain;
    const volume = gain.value;
    gain.cancelScheduledValues(ctx.currentTime);
    gain.setValueAtTime(volume, startTime);
    const endTime = startTime + fade;
    gain.linearRampToValueAtTime(0, endTime);
    let timer;
    function dispose() {
      clearTimeout(timer);
      outgoing.routing?.cleanup();
      outgoing.gain.disconnect();
      clearFadingMusic = void 0;
    }
    function checkTail() {
      if (ctx.currentTime >= endTime) dispose();
      else timer = setTimeout(checkTail, Math.max(25, (endTime - ctx.currentTime) * 1e3));
    }
    timer = setTimeout(checkTail, (endTime - ctx.currentTime) * 1e3);
    clearFadingMusic = dispose;
  }
  function disconnectMusicGain() {
    musicRouting?.cleanup();
    musicRouting = null;
    if (!musicMasterGain) return;
    musicMasterGain.disconnect();
    musicMasterGain = null;
  }
  function pauseMusic() {
    if (isMusicPaused || !activeMusicTrackName) return;
    musicPausedBeat = audioSync.getSnapshot().currentBeat;
    isMusicPaused = true;
    if (musicSchedulerTimer) {
      clearInterval(musicSchedulerTimer);
      musicSchedulerTimer = null;
    }
    clearFadingMusic?.();
    disconnectMusicGain();
    audioSync.onPause(musicPausedBeat);
  }
  function resumeMusic() {
    const ctx = getAudioContext();
    if (!ctx || !isMusicPaused || !activeMusicTrackName) return;
    isMusicPaused = false;
    startMusicAtBeat(ctx, activeMusicTrackName, musicPausedBeat);
  }
  function setMusicTempo(bpm) {
    if (!(bpm > 20 && bpm < 400)) return;
    if (pendingMusic) pendingMusic.tempo = bpm;
    if (bpm === musicTempoBpm) return;
    musicTempoBpm = bpm;
    if (audioCtx && activeMusicTrackName && !isMusicPaused) {
      const scheduledUntil = audioCtx.currentTime + MUSIC_LOOKAHEAD;
      const mark = musicClock?.changeAfter(bpm, scheduledUntil);
      musicRouting?.syncFilterTempo(scheduledUntil, mark);
    }
  }
  function scheduleMusicTicks() {
    const ctx = getAudioContext();
    const clock = musicClock;
    if (!ctx || !clock || !musicMasterGain || isMusicPaused || !activeMusicTrackName) return;
    const lookaheadWindow = ctx.currentTime + MUSIC_LOOKAHEAD;
    const { totalBeats: songTotalBeats } = musicTiming(activeMusicTrackName);
    let allFinished = true;
    for (const [trackKey, track] of Object.entries(tracksState)) {
      if (!track || !track.events.length) continue;
      while (true) {
        if (track.index >= track.events.length) {
          if (musicLoop) {
            if (songTotalBeats > 0) {
              const currentIteration = Math.floor((track.nextBeat - 1e-4) / songTotalBeats);
              track.nextBeat = (currentIteration + 1) * songTotalBeats;
            }
            track.index = 0;
          } else {
            break;
          }
        }
        const eventTime = clock.timeAt(track.nextBeat);
        if (eventTime >= lookaheadWindow) break;
        const event = track.events[track.index];
        const remainingBeats = event.beats - (track.elapsedInNote ?? 0);
        const eventDurationSec = clock.timeAt(track.nextBeat + remainingBeats) - eventTime;
        if (!track.muted && !event.isRest && eventTime >= ctx.currentTime - 0.05) {
          const targetDest = musicRouting?.outputs[trackKey] ?? musicMasterGain;
          scheduleTrackNote(ctx, trackKey, event, eventTime, eventDurationSec, targetDest, track.instrument, track.voice);
        }
        track.nextBeat += remainingBeats;
        track.elapsedInNote = 0;
        track.index += 1;
      }
      if (track.index < track.events.length || musicLoop) {
        allFinished = false;
      }
    }
    if (allFinished && !musicLoop && ctx.currentTime >= Math.max(clock.timeAt(songTotalBeats), modeledVoiceTailEnd)) {
      stopMusic();
    }
  }
  function scheduleTrackNote(ctx, channel, event, time, durationSec, destination, instrumentOverride, voiceOverride) {
    audioSync.enqueueNote({
      channel,
      stepId: event.stepId ?? -1,
      pitch: event.pitch,
      startTime: time,
      endTime: time + durationSec,
      beat: 0,
      bar: 1
    });
    playTrackNote(ctx, channel, event, time, durationSec, destination, instrumentOverride, voiceOverride);
    if (instrumentOverride?.startsWith("voice:") && activeMusicTrackName) {
      const voice = voiceOverride ?? registeredMusic[activeMusicTrackName]?.voices?.[instrumentOverride.slice(6).toLowerCase()] ?? registeredVoices.get(instrumentOverride.slice(6).toLowerCase());
      if (voice) modeledVoiceTailEnd = Math.max(modeledVoiceTailEnd, time + durationSec + voice.envelope.release + 5e-3);
    } else if (instrumentOverride?.startsWith("sample:") && activeMusicTrackName) {
      const sampled = registeredMusic[activeMusicTrackName]?.sampled_voices?.[instrumentOverride.slice(7).toLowerCase()] ?? registeredSampledVoices.get(instrumentOverride.slice(7).toLowerCase());
      if (sampled) modeledVoiceTailEnd = Math.max(modeledVoiceTailEnd, time + durationSec + sampled.envelope.release + 0.02);
    }
  }
  function playTrackNote(ctx, channel, event, time, durationSec, destination, instrumentOverride, voiceOverride, bpm = musicClock?.tempoAt(time) ?? musicTempoBpm) {
    const isDrumChannel = channel === "drums" || instrumentOverride === "drums" || event.isDrum;
    const pitchesToPlay = event.pitches && event.pitches.length > 0 ? event.pitches : [event.pitch];
    const chordGainMultiplier = 1 / Math.sqrt(Math.max(1, pitchesToPlay.length));
    for (const p of pitchesToPlay) {
      if (isDrumChannel || typeof p === "string") {
        const drumType = String(p).toLowerCase();
        if (drumType === "kick") {
          const osc2 = ctx.createOscillator();
          const gain2 = ctx.createGain();
          osc2.type = "sine";
          osc2.frequency.setValueAtTime(130, time);
          osc2.frequency.exponentialRampToValueAtTime(32, time + Math.min(durationSec, 0.08));
          gain2.gain.setValueAtTime(0.4 * chordGainMultiplier, time);
          gain2.gain.exponentialRampToValueAtTime(1e-3, time + Math.min(durationSec, 0.08));
          osc2.connect(gain2);
          gain2.connect(destination);
          osc2.start(time);
          osc2.stop(time + Math.min(durationSec, 0.09));
        } else if (drumType === "snare") {
          playNoiseBurstToDestination(ctx, time, Math.min(durationSec, 0.09), 1600, 300, 0.3 * chordGainMultiplier, destination, "bandpass");
        } else if (drumType === "hihat") {
          playNoiseBurstToDestination(ctx, time, Math.min(durationSec, 0.04), 7e3, 5e3, 0.15 * chordGainMultiplier, destination, "highpass");
        } else if (drumType === "crash") {
          playNoiseBurstToDestination(ctx, time, Math.min(durationSec, 0.25), 5e3, 1e3, 0.2 * chordGainMultiplier, destination, "bandpass");
        } else if (drumType === "tom") {
          const osc2 = ctx.createOscillator();
          const gain2 = ctx.createGain();
          osc2.type = "triangle";
          osc2.frequency.setValueAtTime(220, time);
          osc2.frequency.exponentialRampToValueAtTime(70, time + Math.min(durationSec, 0.12));
          gain2.gain.setValueAtTime(0.35 * chordGainMultiplier, time);
          gain2.gain.exponentialRampToValueAtTime(1e-3, time + Math.min(durationSec, 0.12));
          osc2.connect(gain2);
          gain2.connect(destination);
          osc2.start(time);
          osc2.stop(time + Math.min(durationSec, 0.13));
        }
        continue;
      }
      const freq = typeof p === "number" ? p : parseNoteToFreq(p);
      if (freq <= 0) continue;
      const inst = instrumentOverride || (channel === "bass" ? "triangle" : "square");
      if (inst.startsWith("voice:")) {
        const name = inst.slice(6).toLowerCase();
        const voice = voiceOverride ?? (activeMusicTrackName ? registeredMusic[activeMusicTrackName]?.voices?.[name] : void 0) ?? registeredVoices.get(name);
        if (!voice) throw new Error(`Unknown music voice: ${name}`);
        playModeledVoice(ctx, voice, freq, time, durationSec, destination, chordGainMultiplier, bpm);
        continue;
      }
      if (inst.startsWith("sample:")) {
        const name = inst.slice(7).toLowerCase();
        const sampled = (activeMusicTrackName ? registeredMusic[activeMusicTrackName]?.sampled_voices?.[name] : void 0) ?? registeredSampledVoices.get(name);
        if (!sampled) throw new Error(`Unknown sampled voice: ${name}`);
        playSampledVoice(ctx, sampled, freq, time, durationSec, destination, chordGainMultiplier, bpm);
        continue;
      }
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      if (inst === "brass" || inst === "strings" || inst === "bell") {
        const isBell = inst === "bell";
        const isStrings = inst === "strings";
        const length = Math.max(0.06, durationSec * (isBell ? 1.25 : 1));
        const attack = Math.min(length * 0.25, isStrings ? 0.06 : 0.018);
        osc.type = inst === "brass" ? "sawtooth" : isStrings ? "triangle" : "sine";
        osc.frequency.setValueAtTime(freq, time);
        const peak = (isStrings ? 0.13 : 0.23) * chordGainMultiplier;
        gain.gain.setValueAtTime(1e-3, time);
        gain.gain.linearRampToValueAtTime(peak, time + attack);
        if (isBell) {
          gain.gain.exponentialRampToValueAtTime(1e-3, time + length);
        } else {
          const sustainLevel = peak * 0.82;
          const releaseTime = Math.min(0.04, durationSec * 0.08);
          const sustainEnd = time + Math.max(attack, durationSec - releaseTime);
          gain.gain.linearRampToValueAtTime(sustainLevel, time + attack + 0.04);
          gain.gain.setValueAtTime(sustainLevel, sustainEnd);
          gain.gain.exponentialRampToValueAtTime(1e-3, time + durationSec);
        }
        const filter = ctx.createBiquadFilter();
        filter.type = "lowpass";
        filter.frequency.setValueAtTime(Math.min(9e3, freq * (inst === "brass" ? 5 : 3)), time);
        osc.connect(filter);
        filter.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + (isBell ? length : durationSec) + 0.015);
      } else if (inst === "sawtooth" || inst === "synth") {
        osc.type = "sawtooth";
        osc.frequency.setValueAtTime(freq, time);
        const releaseTime = Math.min(0.035, durationSec * 0.08);
        const sustainEnd = time + Math.max(0.02, durationSec - releaseTime);
        const peak = 0.18 * chordGainMultiplier;
        gain.gain.setValueAtTime(peak, time);
        if (sustainEnd > time + 0.04) {
          gain.gain.setValueAtTime(peak * 0.85, sustainEnd);
        }
        gain.gain.exponentialRampToValueAtTime(2e-3, time + durationSec);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + durationSec + 0.01);
      } else if (inst === "triangle" || inst === "bass") {
        osc.type = "triangle";
        osc.frequency.setValueAtTime(freq, time);
        const noteSoundLen = durationSec * 0.9;
        const peak = 0.28 * chordGainMultiplier;
        gain.gain.setValueAtTime(peak, time);
        const sustainEnd = time + durationSec * 0.82;
        if (sustainEnd > time + 0.04) {
          gain.gain.setValueAtTime(peak * 0.9, sustainEnd);
        }
        gain.gain.exponentialRampToValueAtTime(3e-3, time + noteSoundLen);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + noteSoundLen + 0.01);
      } else if (inst === "sine") {
        osc.type = "sine";
        osc.frequency.setValueAtTime(freq, time);
        const releaseTime = Math.min(0.03, durationSec * 0.08);
        const sustainEnd = time + Math.max(0.02, durationSec - releaseTime);
        const peak = 0.25 * chordGainMultiplier;
        gain.gain.setValueAtTime(peak, time);
        if (sustainEnd > time + 0.04) {
          gain.gain.setValueAtTime(peak * 0.9, sustainEnd);
        }
        gain.gain.exponentialRampToValueAtTime(2e-3, time + durationSec);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + durationSec + 0.01);
      } else if (inst === "pluck") {
        osc.type = "triangle";
        osc.frequency.setValueAtTime(freq, time);
        const noteSoundLen = Math.min(durationSec * 0.85, 0.45);
        gain.gain.setValueAtTime(0.3 * chordGainMultiplier, time);
        gain.gain.exponentialRampToValueAtTime(1e-3, time + noteSoundLen);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + noteSoundLen + 0.01);
      } else {
        osc.type = "square";
        osc.frequency.setValueAtTime(freq, time);
        const releaseTime = Math.min(0.03, durationSec * 0.08);
        const sustainEnd = time + Math.max(0.02, durationSec - releaseTime);
        const peak = 0.2 * chordGainMultiplier;
        gain.gain.setValueAtTime(peak, time);
        if (sustainEnd > time + 0.04) {
          gain.gain.setValueAtTime(peak * 0.85, sustainEnd);
        }
        gain.gain.exponentialRampToValueAtTime(2e-3, time + durationSec);
        osc.connect(gain);
        gain.connect(destination);
        osc.start(time);
        osc.stop(time + durationSec + 0.01);
      }
    }
  }
  function playNoiseBurstToDestination(ctx, now, duration, filterStart, filterEnd, volume, destination, filterType = "lowpass") {
    const bufferSize = Math.max(1, Math.floor(ctx.sampleRate * duration));
    const buffer = ctx.createBuffer(1, bufferSize, ctx.sampleRate);
    const data = buffer.getChannelData(0);
    for (let i = 0; i < bufferSize; i += 1) {
      data[i] = Math.random() * 2 - 1;
    }
    const noise = ctx.createBufferSource();
    noise.buffer = buffer;
    const filter = ctx.createBiquadFilter();
    filter.type = filterType;
    filter.frequency.setValueAtTime(Math.max(20, filterStart), now);
    filter.frequency.exponentialRampToValueAtTime(Math.max(20, filterEnd), now + duration);
    const gain = ctx.createGain();
    gain.gain.setValueAtTime(volume, now);
    gain.gain.exponentialRampToValueAtTime(1e-3, now + duration);
    noise.connect(filter);
    filter.connect(gain);
    gain.connect(destination);
    noise.start(now);
    noise.stop(now + duration + 0.01);
  }

  // src/guppie_audio.ts
  Object.assign(globalThis, {
    __RuneGuppieAudio: {
      install(assets, deferPlayback = false) {
        configureAudioHost({ syncPage: false, deferPlayback });
        registerSounds(assets.sounds);
        registerMusic(assets.music);
      },
      playSound(name) {
        playSound(name);
      },
      playMusic(name, startBeat = 0, fadeSeconds = 0) {
        playMusic(name, startBeat, fadeSeconds);
      },
      setMusicTempo,
      stopMusic,
      pauseMusic,
      resumeMusic,
      unlockAudio
    }
  });
})();
