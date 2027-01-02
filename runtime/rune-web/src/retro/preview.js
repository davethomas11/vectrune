const canvas = document.getElementById("screen");
const ctx = canvas.getContext("2d", { willReadFrequently: true });
ctx.imageSmoothingEnabled = false;

let activeChipset = RETRO_GAME.chipsets.find(c => c.id === RETRO_GAME.defaultChipset) || RETRO_GAME.chipsets[0];
let muted = false;
let crtEnabled = true;
let tvScale = true;
let audioCtx = null;
const hiKey = "vectrune_retro_hi_" + RETRO_GAME.name;
let hiScore = 0;
try { hiScore = Number(localStorage.getItem(hiKey) || 0) || 0; } catch (_) {}

function playSfx(id) {
  if (muted) return;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    ensureAudioFx();
    const chip = activeChipset.audioChip || "2a03";
    const s = RETRO_GAME.sounds[id] || { channel: 0, timer: 180, duration: 8 };
    const now = audioCtx.currentTime;
    const f0 = s.channel === 2 ? 150 : 480;
    const f1 = s.channel === 2 ? 55 : 920;

    if (chip === "ym2612" || chip === "ym2610") {
      const car = audioCtx.createOscillator(), mod = audioCtx.createOscillator();
      const mg = audioCtx.createGain(), out = audioCtx.createGain();
      car.frequency.setValueAtTime(f0, now);
      car.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      mod.frequency.setValueAtTime(f0 * 2.5, now);
      mg.gain.setValueAtTime(f0 * 2.0, now);
      mg.gain.exponentialRampToValueAtTime(20, now + 0.09);
      out.gain.setValueAtTime(0.085, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
      mod.connect(mg); mg.connect(car.frequency); car.connect(out); out.connect(audioCtx.destination);
      car.start(now); mod.start(now); car.stop(now + 0.11); mod.stop(now + 0.11);
    } else if (chip === "spc700" || chip === "pcm" || chip === "paula") {
      const osc = audioCtx.createOscillator(), flt = audioCtx.createBiquadFilter(), gain = audioCtx.createGain();
      osc.type = s.channel === 2 ? "sawtooth" : "triangle";
      osc.frequency.setValueAtTime(f0, now);
      osc.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      flt.type = "lowpass"; flt.frequency.value = 2800;
      gain.gain.setValueAtTime(0.085, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.12);
      osc.connect(flt); flt.connect(gain); gain.connect(audioCtx.destination);
      if (snesEchoIn) gain.connect(snesEchoIn);
      osc.start(now); osc.stop(now + 0.12);
    } else if (chip === "sid") {
      const osc = audioCtx.createOscillator(), flt = audioCtx.createBiquadFilter(), gain = audioCtx.createGain();
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(f0, now);
      osc.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      flt.type = "lowpass"; flt.Q.value = 6.5;
      flt.frequency.setValueAtTime(3200, now);
      flt.frequency.exponentialRampToValueAtTime(600, now + 0.1);
      gain.gain.setValueAtTime(0.08, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
      osc.connect(flt); flt.connect(gain); gain.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + 0.11);
    } else {
      const osc = audioCtx.createOscillator(), gain = audioCtx.createGain();
      osc.type = s.channel === 1 ? "triangle" : (s.channel === 2 ? "sawtooth" : "square");
      osc.frequency.setValueAtTime(f0, now);
      osc.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      gain.gain.setValueAtTime(0.075, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
      osc.connect(gain); gain.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + 0.11);
    }
  } catch (_) {}
}

function playPauseChime(isPausing) {
  if (muted) return;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    const now = audioCtx.currentTime;
    const notes = isPausing ? [659, 523] : [523, 784];
    notes.forEach((f, idx) => {
      const osc = audioCtx.createOscillator(), gain = audioCtx.createGain();
      osc.type = "square";
      osc.frequency.setValueAtTime(f, now + idx * 0.055);
      gain.gain.setValueAtTime(0.06, now + idx * 0.055);
      gain.gain.exponentialRampToValueAtTime(0.001, now + idx * 0.055 + 0.05);
      osc.connect(gain); gain.connect(audioCtx.destination);
      osc.start(now + idx * 0.055); osc.stop(now + idx * 0.055 + 0.055);
    });
  } catch (_) {}
}

// Procedural era-accurate crunchy retro digitized voice shout (NES DPCM / Genesis DAC / SNES BRR / GB 4-bit)
let pendingVoiceText = null;
function playRetroVoice(text) {
  if (muted || !text) return;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    if (audioCtx.state === "suspended") {
      pendingVoiceText = text;
      audioCtx.resume().then(() => {
        if (pendingVoiceText) { const t = pendingVoiceText; pendingVoiceText = null; playRetroVoice(t); }
      }).catch(() => {});
      return;
    }
    ensureAudioFx();
    const chip = activeChipset.audioChip || "2a03";
    // Era-authentic sample rate & bit-depth crunch!
    // Game Boy DMG uses Wave Channel 3 (4-bit PCM ~4.4 kHz through a tiny 28mm speaker).
    const isDmg = chip === "dmg";
    const isUltraLo = chip === "beeper" || chip === "tia";
    const targetRate = (chip === "spc700" || chip === "pcm" || chip === "paula") ? 11025
      : ((chip === "ym2612" || chip === "ym2610") ? 8200
      : (isDmg ? 4400 : (isUltraLo ? 3600 : 6200)));
    const bitLevels = (chip === "spc700" || chip === "pcm") ? 48
      : ((chip === "ym2612" || chip === "ym2610") ? 28
      : (isDmg ? 7 : (isUltraLo ? 3 : 14)));
    const sr = audioCtx.sampleRate;
    const dur = 0.78;
    const total = Math.floor(sr * dur);
    const buf = audioCtx.createBuffer(1, total, sr);
    const out = buf.getChannelData(0);

    // Formant timeline for a punchy 90s arcade shout ("YAK BOY!" or generic 2-syllable shout)
    // Each segment: [t0, t1, f0_start, f0_end, F1a, F1b, F2a, F2b, F3, noiseAmt, amp]
    const segs = [
      [0.00, 0.08, 175, 225, 300, 740, 2250, 1720, 2750, 0.08, 0.85], // "Y-" glide
      [0.08, 0.24, 225, 255, 760, 780, 1720, 1620, 2600, 0.12, 1.00], // "-AA-" shout
      [0.24, 0.29, 210, 190, 500, 400, 1800, 2100, 2800, 0.90, 0.55], // "-K" crisp burst
      [0.29, 0.34, 150, 150, 300, 300,  900,  900, 2400, 0.00, 0.02], // punchy gap
      [0.34, 0.39, 170, 215, 320, 560,  750,  920, 2350, 0.65, 0.85], // "B-" plosive
      [0.39, 0.58, 220, 240, 580, 420,  920, 1750, 2550, 0.10, 1.00], // "-AW-" belted
      [0.58, 0.76, 235, 165, 360, 290, 1950, 2300, 2850, 0.14, 0.88], // "-OY!" rising-front drop
    ];

    // Simple 3-formant parallel resonator state
    let pPhase = 0;
    let y1a = 0, y1b = 0, y2a = 0, y2b = 0, y3a = 0, y3b = 0;
    const holdStep = Math.max(1, Math.round(sr / targetRate));
    let held = 0;
    let seed = 1337;
    const rand = () => { seed = (seed * 16807) % 2147483647; return (seed / 1073741823.5) - 1; };

    for (let i = 0; i < total; i++) {
      const t = i / sr;
      let seg = segs[segs.length - 1];
      for (let s = 0; s < segs.length; s++) {
        if (t >= segs[s][0] && t < segs[s][1]) { seg = segs[s]; break; }
      }
      const u = Math.max(0, Math.min(1, (t - seg[0]) / Math.max(0.001, seg[1] - seg[0])));
      const vib = 1 + 0.018 * Math.sin(t * 42);
      const f0 = (seg[2] + (seg[3] - seg[2]) * u) * vib;
      const F1 = seg[4] + (seg[5] - seg[4]) * u;
      const F2 = seg[6] + (seg[7] - seg[6]) * u;
      const F3 = seg[8];
      const nAmt = seg[9];
      const amp = seg[10] * (t > dur - 0.06 ? (dur - t) / 0.06 : 1);

      pPhase += f0 / sr;
      if (pPhase >= 1) pPhase -= 1;
      // Gritty asymmetric glottal pulse + raspy noise
      const glottal = (pPhase < 0.28 ? 1.0 : -0.45) + (1 - 2 * pPhase) * 0.5;
      const exc = (glottal * (1 - nAmt * 0.7) + rand() * nAmt * 1.15) * amp;

      const stepRes = (x, freq, bw, ya, yb) => {
        const r = Math.exp(-Math.PI * bw / sr);
        const c = 2 * r * Math.cos(2 * Math.PI * freq / sr);
        const y = (1 - r) * x + c * ya - r * r * yb;
        return [y, ya];
      };
      [y1a, y1b] = stepRes(exc, F1, 110, y1a, y1b);
      [y2a, y2b] = stepRes(exc, F2, 140, y2a, y2b);
      [y3a, y3b] = stepRes(exc, F3, 190, y3a, y3b);

      // Combine formants + soft arcade overdrive + sample-rate & bit-depth crunch
      if (i % holdStep === 0) {
        const dmgGrit = isDmg ? (rand() * 0.08) : 0;
        const raw = Math.tanh((y1a * 1.6 + y2a * 1.3 + y3a * 0.7 + rand() * nAmt * 0.18 + dmgGrit) * (isDmg ? 1.7 : 1.45));
        held = Math.round(raw * bitLevels) / bitLevels;
      }
      out[i] = held * (isDmg ? 0.46 : 0.42);
    }

    const src = audioCtx.createBufferSource();
    src.buffer = buf;
    const flt = audioCtx.createBiquadFilter();
    flt.type = "bandpass";
    flt.frequency.value = chip === "spc700" ? 1350 : (isDmg ? 1950 : 1650);
    flt.Q.value = isDmg ? 1.15 : 0.75;
    const gain = audioCtx.createGain();
    gain.gain.value = isDmg ? 0.86 : 0.78;
    src.connect(flt); flt.connect(gain); gain.connect(audioCtx.destination);
    if (chip === "spc700" && snesEchoIn) gain.connect(snesEchoIn);
    src.start();
  } catch (_) {}
}

// Unpack what the ROMs of consoles with few colors show: a letter for each pixel, from "0" up.
for (const [console, art] of Object.entries(RETRO_GAME.consoleArt || {})) {
  for (const [kind, list] of [["tileOverrides", art.tiles], ["spriteOverrides", art.sprites]]) {
    const into = RETRO_GAME[kind] || (RETRO_GAME[kind] = {});
    for (const [name, t] of Object.entries(list)) {
      const px = Array.from(t.px, c => c === "." ? null : t.colors[c.charCodeAt(0) - 48]);
      into[name + "/" + console] = { w: t.w, h: px.length / t.w, px };
    }
  }
}

function activePalette(name) {
  const ov = RETRO_GAME.palettes.overrides[name + "/" + activeChipset.id];
  if (ov && ov.length) return ov;
  return RETRO_GAME.palettes.base[name] || ["#0f0f1b", "#3b5dc9", "#73eff7"];
}

const DEFAULT_DMG_SHADES = ["#0f380f", "#306230", "#8bac0f", "#9bbc0f"];
function dmgShades() {
  const raw = activeChipset.target && activeChipset.target.shades;
  let arr = null;
  if (Array.isArray(raw)) {
    arr = raw;
  } else if (typeof raw === "string" && raw.trim()) {
    try {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) arr = parsed;
    } catch (_) {
      const m = raw.match(/#[0-9a-fA-F]{6}/g);
      if (m && m.length >= 4) arr = m;
    }
  }
  return (arr && arr.length >= 4) ? arr.slice(0, 4) : DEFAULT_DMG_SHADES;
}

function dmgShadeRgbTable() {
  return dmgShades().map(hex => {
    const h = String(hex || "#0f380f").replace("#", "");
    const n = parseInt(h.length === 6 ? h : "0f380f", 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  });
}

function quantizeCanvasToDmg(vw, vh) {
  const lut = dmgShadeRgbTable();
  const img = ctx.getImageData(0, 0, vw, vh);
  const d = img.data;
  for (let i = 0; i < d.length; i += 4) {
    const lum = (d[i] * 77 + d[i + 1] * 150 + d[i + 2] * 29) >> 8;
    const idx = lum < 52 ? 0 : (lum < 122 ? 1 : (lum < 186 ? 2 : 3));
    const c = lut[idx];
    d[i] = c[0];
    d[i + 1] = c[1];
    d[i + 2] = c[2];
    d[i + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
}

function resolveColors() {
  const bySide = RETRO_GAME.paletteSlots || {};
  const names = (bySide.tiles && bySide.tiles.length) ? bySide.tiles : Object.keys(RETRO_GAME.palettes.base);
  const p0 = activePalette(names[0] || "");
  const p1 = activePalette(names[1] || names[0] || "");
  const p2 = activePalette(names[2] || names[0] || "");
  const p3 = activePalette(names[3] || names[1] || names[0] || "");
  if (activeChipset.id === "gb") {
    const shades = dmgShades();
    const g = [null, shades[1], shades[2], shades[3]];
    return { bg: shades[0], p0: g, p1: g, p2: g, p3: g, slots: [g, g, g, g], sprSlots: [g, g, g, g] };
  }
  const bg = p0[0] || "#0f0f1b";
  const pick3 = (arr, f0, f1, f2) => {
    if (!arr || !arr.length) return [null, f0, f1, f2];
    if (arr.length <= 3) return [null, arr[0] || f0, arr[1] || f1, arr[2] || f2];
    return [null, arr[0], arr[Math.floor(arr.length / 2)], arr[arr.length - 1]];
  };
  const s0 = pick3(p0, "#1a2038", "#3b5dc9", "#73eff7");
  const s1 = pick3(p1, "#1a2038", "#b13e53", "#ffcd75");
  const s2 = pick3(p2, "#1a2038", "#3b8c52", "#8ef7ff");
  const s3 = pick3(p3, "#1a2038", "#e03e6b", "#ffe07d");
  return {
    bg,
    p0: s0,
    p1: s1,
    p2: s2,
    p3: s3,
    slots: [s0, s1, s2, s3],
    sprSlots: (bySide.sprites && bySide.sprites.length)
      ? [0, 1, 2, 3].map(i => bySide.sprites[i] ? pick3(activePalette(bySide.sprites[i]), "#1a2038", "#3b5dc9", "#73eff7") : s0)
      : [s0, s1, s2, s3],
  };
}

// Buttons pushed since the last tick, so a quick tap counts even if the page was busy.
let taps = {};
const state = {
  // 0 = title, 1 = play, 2 = gameover, 3 = victory
  mode: RETRO_GAME.startIsMenu ? 0 : 1,
  paused: false,
  titleTick: 0,
  titleCursor: 0,
  titleSparks: [],
  roomIdx: 0,
  score: 0,
  hp: 3,
  invuln: 0,
  coyote: 0,
  jumpBuf: 0,
  spawnX: 16,
  spawnY: 160,
  frame: 0,
  gravTick: 0,
  trackIdx: RETRO_GAME.startIsMenu ? RETRO_GAME.menu.music : (RETRO_GAME.rooms[0] ? RETRO_GAME.rooms[0].music : -1),
  leadIdx: 0,
  leadLeft: 1,
  leadDone: false,
  bassIdx: 0,
  bassLeft: 1,
  bassDone: false,
  harmIdx: 0,
  harmLeft: 1,
  harmDone: false,
  drumIdx: 0,
  drumLeft: 1,
  drumDone: false,
  shake: 0,
  bannerTimer: 0,
  bannerText: "",
  particles: [],
  popups: [],
  entities: [],
  keys: new Proxy({}, {
    set(held, key, down) {
      if (down && !held[key]) taps[key] = true;
      held[key] = down;
      return true;
    }
  }),
};

function spawnBurst(x, y, color, count) {
  for (let i = 0; i < count; i++) {
    const ang = (Math.PI * 2 * i) / count + (Math.random() * 0.4);
    const spd = 0.6 + Math.random() * 1.4;
    state.particles.push({ x, y, vx: Math.cos(ang) * spd, vy: Math.sin(ang) * spd - 0.6, life: 16 + Math.floor(Math.random() * 10), color });
  }
}

function spawnPopup(x, y, text, color) {
  state.popups.push({ x, y, text, color, life: 32 });
}

let snesEchoIn = null;
let noiseBuf = null;

function ensureAudioFx() {
  if (!audioCtx) return;
  if (!noiseBuf) {
    noiseBuf = audioCtx.createBuffer(1, Math.floor(audioCtx.sampleRate * 0.12), audioCtx.sampleRate);
    const ch = noiseBuf.getChannelData(0);
    for (let i = 0; i < ch.length; i++) ch[i] = Math.random() * 2 - 1;
  }
  if (!snesEchoIn) {
    const delay = audioCtx.createDelay(0.4);
    delay.delayTime.value = 0.11;
    const fb = audioCtx.createGain();
    fb.gain.value = 0.14;
    const lp = audioCtx.createBiquadFilter();
    lp.type = "lowpass";
    lp.frequency.value = 1800;
    const wet = audioCtx.createGain();
    wet.gain.value = 0.14;
    snesEchoIn = audioCtx.createGain();
    snesEchoIn.connect(delay);
    delay.connect(lp);
    lp.connect(fb);
    fb.connect(delay);
    lp.connect(wet);
    wet.connect(audioCtx.destination);
  }
}

let consolePowerOn = !CAB_HAS_POWER && !CAB_HAS_CART;
let cartInserted = !CAB_HAS_CART;
let cartGlitch = false;
let powerOffFlash = 0;
const BLOWABLE_SYSTEMS = new Set(["nes", "snes", "genesis", "gb", "gbc", "gba", "sms", "gg"]);

function playMechClick(isCart) {
  if (muted) return;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    const now = audioCtx.currentTime;
    if (isCart) {
      // Hefty two-stage cartridge slam: deep housing thud + crisp plastic latch click!
      const thud = audioCtx.createOscillator(), tg = audioCtx.createGain();
      thud.type = "triangle";
      thud.frequency.setValueAtTime(125, now);
      thud.frequency.exponentialRampToValueAtTime(38, now + 0.11);
      tg.gain.setValueAtTime(0.18, now);
      tg.gain.exponentialRampToValueAtTime(0.001, now + 0.12);
      thud.connect(tg); tg.connect(audioCtx.destination);
      thud.start(now); thud.stop(now + 0.13);

      const snap = audioCtx.createOscillator(), sg = audioCtx.createGain();
      snap.type = "square";
      snap.frequency.setValueAtTime(1450, now + 0.055);
      snap.frequency.exponentialRampToValueAtTime(340, now + 0.095);
      sg.gain.setValueAtTime(0.11, now + 0.055);
      sg.gain.exponentialRampToValueAtTime(0.001, now + 0.105);
      snap.connect(sg); sg.connect(audioCtx.destination);
      snap.start(now + 0.055); snap.stop(now + 0.11);
    } else {
      const osc = audioCtx.createOscillator(), gain = audioCtx.createGain();
      osc.type = "square";
      osc.frequency.setValueAtTime(620, now);
      osc.frequency.exponentialRampToValueAtTime(220, now + 0.035);
      gain.gain.setValueAtTime(0.09, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.04);
      osc.connect(gain); gain.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + 0.05);
    }
  } catch (_) {}
}

function playBlowWhoosh() {
  const dur = 0.28 + Math.random() * 0.34; // randomized blow length (280ms..620ms)
  if (muted) return dur;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    ensureAudioFx();
    if (!noiseBuf) return dur;
    const now = audioCtx.currentTime;
    const src = audioCtx.createBufferSource();
    src.buffer = noiseBuf;
    src.loop = true;
    const flt = audioCtx.createBiquadFilter();
    flt.type = "bandpass";
    flt.Q.value = 1.0 + Math.random() * 0.9;
    const fStart = 440 + Math.random() * 260;
    const fPeak = 1250 + Math.random() * 720;
    const fEnd = 520 + Math.random() * 280;
    flt.frequency.setValueAtTime(fStart, now);
    flt.frequency.exponentialRampToValueAtTime(fPeak, now + dur * 0.32);
    flt.frequency.exponentialRampToValueAtTime(fEnd, now + dur);
    const gain = audioCtx.createGain();
    gain.gain.setValueAtTime(0.001, now);
    gain.gain.linearRampToValueAtTime(0.15 + Math.random() * 0.06, now + dur * 0.16);
    gain.gain.exponentialRampToValueAtTime(0.001, now + dur + 0.02);
    src.connect(flt); flt.connect(gain); gain.connect(audioCtx.destination);
    src.start(now); src.stop(now + dur + 0.04);
  } catch (_) {}
  return dur;
}

function playPlasticTear() {
  if (muted) return;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    if (audioCtx.state === "suspended") audioCtx.resume().catch(() => {});
    const now = audioCtx.currentTime;
    const dur = 0.38;
    const buf = audioCtx.createBuffer(1, Math.floor(audioCtx.sampleRate * dur), audioCtx.sampleRate);
    const ch = buf.getChannelData(0);
    for (let i = 0; i < ch.length; i++) {
      const env = Math.sin((i / ch.length) * Math.PI);
      const crackle = ((i % 73) < 12) ? 1.8 : 0.65;
      ch[i] = (Math.random() * 2 - 1) * env * crackle;
    }
    const src = audioCtx.createBufferSource();
    src.buffer = buf;
    const flt = audioCtx.createBiquadFilter();
    flt.type = "highpass";
    flt.frequency.setValueAtTime(2400, now);
    flt.frequency.exponentialRampToValueAtTime(5200, now + dur);
    const gain = audioCtx.createGain();
    gain.gain.setValueAtTime(0.14, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + dur);
    src.connect(flt); flt.connect(gain); gain.connect(audioCtx.destination);
    src.start(now); src.stop(now + dur + 0.02);
  } catch (_) {}
}

function playCardboardFlap() {
  if (muted) return;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    if (audioCtx.state === "suspended") audioCtx.resume().catch(() => {});
    const now = audioCtx.currentTime;
    const osc = audioCtx.createOscillator();
    const g = audioCtx.createGain();
    osc.type = "triangle";
    osc.frequency.setValueAtTime(160, now);
    osc.frequency.exponentialRampToValueAtTime(75, now + 0.11);
    g.gain.setValueAtTime(0.16, now);
    g.gain.exponentialRampToValueAtTime(0.001, now + 0.12);
    osc.connect(g); g.connect(audioCtx.destination);
    osc.start(now); osc.stop(now + 0.13);
  } catch (_) {}
}

const ANTI_GREED_TAGS = [
  ["FREE!", "$0.00 • ART > GREED"],
  ["FREE!", "$0.00 • NO MICROTRANSACTIONS"],
  ["$0.00", "FREE • OWN YOUR GAMES"],
  ["FREE ART", "$0.00 • ZERO PAYWALLS"],
  ["$0.00", "NO DRM • JUST FUN"],
  ["FREE!", "$0.00 • NO BATTLE PASS"],
  ["$0.00", "ANTI-GREED EDITION"],
  ["FREE!", "$0.00 • MADE FOR HUMANS"],
  ["$0.00", "FREE • KEEP FOREVER"],
];
const CAB_BOX_STATE_KEY = "vectrune_retro_box_state_" + RETRO_GAME.name;
const cartBoxState = {};
function isSaveBoxStateEnabled() {
  try {
    const raw = localStorage.getItem("vectrune_retro_cabinet_settings");
    if (!raw) return true;
    const p = JSON.parse(raw);
    return p.saveBoxState !== false;
  } catch (_) { return true; }
}
function saveCartBoxState() {
  if (!CAB_CART_UNBOX) return;
  try {
    if (typeof cabSettings === "object" && cabSettings && cabSettings.saveBoxState === false) return;
    const out = {};
    for (const [id, st] of Object.entries(cartBoxState)) {
      out[id] = { status: st.status, everUnwrapped: !!st.everUnwrapped };
    }
    localStorage.setItem(CAB_BOX_STATE_KEY, JSON.stringify(out));
  } catch (_) {}
}
if (typeof CAB_CART_UNBOX === "boolean" && CAB_CART_UNBOX) {
  let savedBoxes = null;
  if (isSaveBoxStateEnabled()) {
    try {
      const raw = localStorage.getItem(CAB_BOX_STATE_KEY);
      if (raw) savedBoxes = JSON.parse(raw);
    } catch (_) {}
  }
  RETRO_GAME.chipsets.forEach((c, idx) => {
    const tag = ANTI_GREED_TAGS[idx % ANTI_GREED_TAGS.length];
    const sb = savedBoxes && savedBoxes[c.id];
    const validStatus = sb && ["sealed", "unwrapped", "unboxed", "reboxed", "binned_sealed", "binned_reboxed"].includes(sb.status);
    cartBoxState[c.id] = {
      status: validStatus ? sb.status : "sealed",
      everUnwrapped: validStatus ? !!sb.everUnwrapped : false,
      tagMain: tag[0],
      tagSub: tag[1],
    };
  });
}

function isBoxedInShelf(id) {
  const st = cartBoxState[id];
  return !!(CAB_CART_UNBOX && st && (st.status === "sealed" || st.status === "reboxed"));
}

const BOX_GEN_META = {
  nes:     { spine: "8-BIT",     banner: "8-BIT SERIES",    ribbon: "ACTION RPG", rating: "K-A", genre: "PAK" },
  snes:    { spine: "16-BIT",    banner: "SUPER 16-BIT",    ribbon: "16-BIT",     rating: "K-A", genre: "HI-RES" },
  genesis: { spine: "MEGA 16",   banner: "16-BIT SYSTEM",   ribbon: "CLAMSHELL",  rating: "GA",  genre: "MEGA" },
  gb:      { spine: "DMG-01",    banner: "DOT MATRIX",      ribbon: "PORTABLE",   rating: "K-A", genre: "4-SHADE" },
  gbc:     { spine: "COLOR",     banner: "COLOR EDITION",   ribbon: "COLOR",      rating: "E",   genre: "DUAL" },
  gba:     { spine: "32-BIT",    banner: "ADVANCE 32",      ribbon: "32-BIT",     rating: "E",   genre: "WIDE" },
  sms:     { spine: "",          banner: "MEGA CARTRIDGE",  ribbon: "8-BIT",      rating: "GA",  genre: "GRID" },
  gg:      { spine: "PORTABLE",  banner: "COLOR GEAR",      ribbon: "BACKLIT",    rating: "GA",  genre: "COLOR" },
  pce:     { spine: "HUCARD",    banner: "HUCARD 16",       ribbon: "JEWEL",      rating: "ALL", genre: "CARD" },
};

function buildRetailBoxContent(c) {
  const m = BOX_GEN_META[c.id] || { spine: c.label, banner: c.label + " EDITION", ribbon: String(c.year), rating: "E", genre: "CART" };
  const src = cartArtFor(c);
  const art = src
    ? ("<img src='" + src + "' alt='" + c.label + " box art' />")
    : ("<span style='font-size:8px;color:#ffd166;padding:4px;display:block;text-align:center'>" + RETRO_GAME.name.slice(0, 14) + "</span>");
  const spineHtml = m.spine ? ("<span class='box-spine-bar'>" + m.spine + "</span>") : "";
  const ribbonHtml = m.ribbon ? ("<span class='box-corner-ribbon'>" + m.ribbon + "</span>") : "";
  return "<div class='box-inner'>" +
    spineHtml +
    "<div class='box-banner'><span>" + m.banner + "</span><span class='bb-yr'>" + c.year + "</span></div>" +
    "<div class='box-art-frame'>" + art + ribbonHtml + "</div>" +
    "<div class='box-footer'><span class='box-rating'>" + m.rating + "</span><span class='box-barcode'></span><span class='box-genre'>" + m.genre + "</span><span class='box-seal' title='Official Seal of Fun'>FUN</span></div>" +
  "</div>";
}

function buildBoxFaceMarkup(c, showWrap) {
  const st = cartBoxState[c.id] || { tagMain: "FREE!", tagSub: "$0.00 • ART > GREED" };
  const wrapHtml = showWrap
    ? ("<div class='box-shrinkwrap'></div><div class='box-price-tag'><span class='pt-main'>" + st.tagMain + "</span><span class='pt-sub'>" + st.tagSub + "</span></div>")
    : (st.status === "reboxed" ? "<span class='box-reboxed-stamp'>REBOXED</span>" : "");
  return buildRetailBoxContent(c) + wrapHtml;
}

function syncShelfItemVisual(sc, c) {
  if (!sc || !c) return;
  const st = cartBoxState[c.id];
  if (CAB_CART_UNBOX && st && (st.status === "sealed" || st.status === "reboxed")) {
    sc.className = "shelf-cart is-boxed box-gen-" + c.id;
    sc.title = st.status === "sealed"
      ? ("Click to unbox factory-sealed " + c.name + " box (" + st.tagMain + " " + st.tagSub + ")")
      : ("Click to open reboxed " + c.name + " box (unsealed)");
    sc.innerHTML = buildBoxFaceMarkup(c, st.status === "sealed");
  } else {
    sc.className = "shelf-cart cart-gen-" + c.id;
    sc.title = "Drag to insert " + c.name + " cartridge (or click)";
    sc.innerHTML = buildCartArtInner(c);
  }
}

function renderTrashBin() {
  const list = document.getElementById("trash-bin-list");
  if (!list || !CAB_CART_UNBOX) return;
  const inBin = RETRO_GAME.chipsets.filter(c => cartBoxState[c.id] && (cartBoxState[c.id].status === "unboxed" || cartBoxState[c.id].status === "binned_sealed" || cartBoxState[c.id].status === "binned_reboxed"));
  if (!inBin.length) {
    list.innerHTML = "<div class='trash-empty-note'>Empty or tossed boxes land here</div>";
    return;
  }
  list.innerHTML = "";
  inBin.forEach(c => {
    const st = cartBoxState[c.id];
    const isEmptyBox = st.status === "unboxed";
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "trash-box-item";
    btn.title = isEmptyBox
      ? ("Click to rebox " + c.name + " cartridge (unsealed — no plastic wrap)")
      : ("Click to pull " + c.name + " box back out to shelf");
    btn.innerHTML =
      "<div class='shelf-cart is-boxed box-gen-" + c.id + " trash-box-mini'>" + buildBoxFaceMarkup(c, st.status === "binned_sealed") + "</div>" +
      "<span class='tb-rebox-pill'>" + (isEmptyBox ? "↩ REBOX" : "↩ TO SHELF") + "</span>";
    btn.onclick = () => {
      if (isEmptyBox) {
        reboxCartridge(c);
      } else {
        st.status = st.status === "binned_sealed" ? "sealed" : "reboxed";
        saveCartBoxState();
        const sc = document.querySelector("#side-tabs .shelf-cart[data-id='" + c.id + "']");
        syncShelfItemVisual(sc, c);
        playCardboardFlap();
        renderTrashBin();
        syncCabinetUi();
      }
    };
    list.appendChild(btn);
  });
}

function flyBoxToTrash(c, onLanded) {
  const bin = document.getElementById("box-trash-bin");
  const stg = document.getElementById("cabinet-stage");
  if (!bin || !stg || !c) { renderTrashBin(); if (onLanded) onLanded(); return; }
  const sr = stg.getBoundingClientRect();
  const br = bin.getBoundingClientRect();
  const startX = sr.left + sr.width / 2;
  const startY = sr.top + sr.height * 0.44;
  const endX = br.left + br.width / 2;
  const endY = br.top + Math.min(br.height * 0.45, 140);
  const midX = (startX + endX) * 0.5;
  const midY = Math.min(startY, endY) - 95;
  const flyer = document.createElement("div");
  flyer.className = "cart-fly-arc";
  flyer.innerHTML = "<div class='shelf-cart is-boxed box-gen-" + c.id + "' style='pointer-events:none;margin:0'>" + buildRetailBoxContent(c) + "</div>";
  document.body.appendChild(flyer);
  const dur = 440;
  const t0 = performance.now();
  const stepFly = (now) => {
    const p = Math.min(1, (now - t0) / dur);
    const e = 1 - Math.pow(1 - p, 2.2);
    const u = 1 - e;
    const x = u * u * startX + 2 * u * e * midX + e * e * endX;
    const y = u * u * startY + 2 * u * e * midY + e * e * endY;
    const rot = Math.sin(e * Math.PI) * -22;
    const sc = 1.0 - e * 0.25;
    flyer.style.transform = "translate(" + x.toFixed(1) + "px, " + y.toFixed(1) + "px) translate(-50%, -50%) rotate(" + rot.toFixed(1) + "deg) scale(" + sc.toFixed(2) + ")";
    if (p < 1) {
      requestAnimationFrame(stepFly);
    } else {
      flyer.remove();
      playCardboardFlap();
      bin.classList.remove("bin-catch");
      void bin.offsetWidth;
      bin.classList.add("bin-catch");
      renderTrashBin();
      if (onLanded) onLanded();
    }
  };
  requestAnimationFrame(stepFly);
}

function escapeBoxText(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function buildRetailBoxBackMarkup(c, showWrap) {
  const ba = (typeof CAB_BOX_ART === "object" && CAB_BOX_ART) ? CAB_BOX_ART : {};
  const m = BOX_GEN_META[c.id] || { rating: "E" };
  const tagline = ba.tagline || (RETRO_GAME.name.toUpperCase() + " — " + c.name.toUpperCase());
  const blurb = ba.blurb || ("Experience " + RETRO_GAME.name + " on authentic " + c.year + " " + c.name + " hardware (" + c.width + "×" + c.height + ", " + (c.audioChip || "retro").toUpperCase() + " audio)!");
  const players = ba.players || ("1 PLAYER • " + c.label + " EDITION");
  const rating = ba.rating || m.rating || "E";
  const feats = (Array.isArray(ba.features) && ba.features.length)
    ? ba.features.slice(0, 4)
    : [c.video || (c.width + "×" + c.height + " retro graphics"), c.audio || "Authentic chiptune soundtrack"];
  const featHtml = "<ul class='unbox-back-feats'>" + feats.map(f => "<li>▸ " + escapeBoxText(f) + "</li>").join("") + "</ul>";
  return "<div class='unbox-face-back back-box-" + c.id + "'>" +
    "<div class='unbox-back-tag'>" + escapeBoxText(tagline) + "</div>" +
    "<div class='unbox-back-blurb'>" + escapeBoxText(blurb) + "</div>" +
    featHtml +
    "<div class='unbox-back-foot'>" +
      "<span class='box-rating'>" + escapeBoxText(rating) + "</span>" +
      "<span class='unbox-back-players'>" + escapeBoxText(players) + "</span>" +
      "<span class='box-barcode'></span>" +
      "<span class='box-seal'>FUN</span>" +
    "</div>" +
  "</div>";
}

function buildPlasticWrap3dMarkup(st) {
  return "<div class='unbox-plastic-shell' id='unbox-wrap-layer'>" +
    "<div class='unbox-pw unbox-pw-front'><div class='box-price-tag'><span class='pt-main'>" + st.tagMain + "</span><span class='pt-sub'>" + st.tagSub + "</span></div></div>" +
    "<div class='unbox-pw unbox-pw-back'></div>" +
    "<div class='unbox-pw unbox-pw-left'></div>" +
    "<div class='unbox-pw unbox-pw-right'></div>" +
    "<div class='unbox-pw unbox-pw-top'></div>" +
    "<div class='unbox-pw unbox-pw-bottom'></div>" +
  "</div>";
}

let activeUnboxKey = null;
function clearUnboxKey() {
  if (activeUnboxKey) {
    window.removeEventListener("keydown", activeUnboxKey, true);
    activeUnboxKey = null;
  }
}

function openUnboxModal(c) {
  const { fx } = ensureCartFxEls();
  const st = cartBoxState[c.id];
  if (!fx || !st) return;
  clearUnboxKey();
  let step = st.status === "sealed" ? "wrap" : "open";
  let busy = false;
  let rotY = 0;
  let rotX = -8;
  const boxScale = window.innerWidth <= 640 ? 1.42 : 1.86;
  fx.style.height = "";
  fx.className = "cart-fx-overlay visible mode-unbox";

  const applyBoxRot = () => {
    const bodyEl = document.getElementById("unbox-card-body");
    if (bodyEl && !bodyEl.classList.contains("gone")) {
      bodyEl.style.transform = "scale(" + boxScale + ") rotateY(" + rotY.toFixed(1) + "deg) rotateX(" + rotX.toFixed(1) + "deg)";
    }
  };

  const closeModal = () => {
    clearUnboxKey();
    fx.className = "cart-fx-overlay";
    if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
  };

  const renderModal = () => {
    const showWrap = step === "wrap";
    const statusText = step === "wrap"
      ? ("FACTORY SEALED " + c.label + " BOX — " + st.tagMain + " (" + st.tagSub + ")")
      : (step === "open"
        ? (st.status === "reboxed" ? ("REBOXED " + c.label + " (NO PLASTIC WRAP) — OPEN 3D TOP FLAP!") : ("PLASTIC REMOVED! OPEN THE " + c.label + " BOX!"))
        : ("✊ GRAB & DRAG " + c.label + " CARTRIDGE TO CONSOLE SLOT OR CART BOX"));
    const primaryLabel = step === "wrap"
      ? "✂️ TEAR PLASTIC WRAP"
      : "📦 OPEN TOP FLAP & PULL CART";
    const stageMarkup = step === "done"
      ? ("<div class='unbox-pulled-hero' id='unbox-pulled-hero' title='Drag into console slot or Cartridges box'><div class='shelf-cart cart-gen-" + c.id + "'>" + buildCartArtInner(c) + "</div></div>")
      : ("<div class='unbox-stage'>" +
          "<div class='unbox-box-wrap pop-in' id='unbox-box-wrap'>" +
            "<div class='unbox-cart-clip'><div class='unbox-inner-cart' id='unbox-inner-cart'>" +
              "<div class='shelf-cart cart-gen-" + c.id + "' style='pointer-events:none;margin:0'>" + buildCartArtInner(c) + "</div>" +
            "</div></div>" +
            "<div class='unbox-card-body' id='unbox-card-body' title='Drag to rotate 3D box'>" +
              "<div class='unbox-face-front'>" +
                "<div class='shelf-cart is-boxed box-gen-" + c.id + "' style='pointer-events:none;margin:0'>" + buildRetailBoxContent(c) + "</div>" +
              "</div>" +
              buildRetailBoxBackMarkup(c, false) +
              "<div class='unbox-side unbox-side-left side-" + c.id + "'>" + escapeBoxText(RETRO_GAME.name.slice(0, 14)) + " • " + c.label + "</div>" +
              "<div class='unbox-side unbox-side-right side-" + c.id + "'>" + c.label + " • " + c.year + "</div>" +
              "<div class='unbox-top-cavity' id='unbox-cavity-slot'></div>" +
              "<div class='unbox-side unbox-side-top side-" + c.id + "' id='unbox-lid'>" + c.label + "</div>" +
              "<div class='unbox-side unbox-side-bottom side-" + c.id + "'>VECTRUNE RETRO</div>" +
              (showWrap ? buildPlasticWrap3dMarkup(st) : "") +
            "</div>" +
          "</div>" +
        "</div>");
    const actionsHtml = step === "done"
      ? ""
      : ("<div class='unbox-actions'>" +
          "<button type='button' class='blow-action-btn' id='unbox-primary-btn'>" + primaryLabel + "</button>" +
          "<button type='button' class='unbox-sec-btn' id='unbox-flip-btn'>🔄 FLIP BOX</button>" +
          "<button type='button' class='unbox-sec-btn' id='unbox-close-btn'>CANCEL</button>" +
        "</div>");
    const hintText = step === "done"
      ? "DRAG CARTRIDGE TO CONSOLE SLOT TO PLAY • CART BOX TO STORE • BOX BIN TO REBOX • [ESC] STORE"
      : "DRAG BOX IN 3D TO INSPECT ALL SIDES • [F] FLIP • [SPACE] " + (step === "wrap" ? "TEAR WRAP" : "OPEN TOP");
    fx.innerHTML =
      "<div class='blow-status' id='unbox-status'>" + statusText + "</div>" +
      stageMarkup +
      actionsHtml +
      "<div class='blow-hint'>" + hintText + "</div>";

    applyBoxRot();

    const pulledEl = document.getElementById("unbox-pulled-hero");
    if (pulledEl) {
      pulledEl.addEventListener("pointerdown", ev => {
        if (ev.button !== 0) return;
        ev.preventDefault();
        const ghost = document.getElementById("drag-hand-ghost");
        const bay = document.getElementById("cart-bay");
        const bezel = document.getElementById("screen-bezel");
        const shelf = document.getElementById("side-tabs");
        const trashBin = document.getElementById("box-trash-bin");
        document.body.classList.add("dragging-cart");
        fx.classList.add("pass-through");
        if (ghost) {
          ghost.innerHTML = "<div class='shelf-cart cart-gen-" + c.id + "' style='pointer-events:none'>" + buildCartArtInner(c) + "</div><div class='drag-hand-icon'>✊</div>";
          ghost.style.left = ev.clientX + "px";
          ghost.style.top = ev.clientY + "px";
          ghost.classList.add("visible");
        }
        const checkTargets = (cx, cy) => {
          let onSlot = false, onShelf = false, onTrash = false;
          if (bay) {
            const r = bay.getBoundingClientRect();
            onSlot = cx >= r.left - 34 && cx <= r.right + 34 && cy >= r.top - 34 && cy <= r.bottom + 84;
          }
          if (!onSlot && bezel) {
            const br = bezel.getBoundingClientRect();
            onSlot = cx >= br.left - 18 && cx <= br.right + 18 && cy >= br.top - 30 && cy <= br.bottom + 18;
          }
          if (shelf) {
            const sr = shelf.getBoundingClientRect();
            onShelf = cx >= sr.left - 24 && cx <= sr.right + 24 && cy >= sr.top - 24 && cy <= sr.bottom + 24;
          }
          if (trashBin) {
            const tr = trashBin.getBoundingClientRect();
            onTrash = cx >= tr.left - 18 && cx <= tr.right + 18 && cy >= tr.top - 18 && cy <= tr.bottom + 18;
          }
          if (bay) bay.classList.toggle("drop-target", onSlot);
          if (shelf) shelf.classList.toggle("drop-cart-target", onShelf);
          if (trashBin) trashBin.classList.toggle("drop-target", onTrash);
          return { onSlot, onShelf, onTrash };
        };
        const onMove = mv => {
          if (ghost) {
            ghost.style.left = mv.clientX + "px";
            ghost.style.top = mv.clientY + "px";
          }
          checkTargets(mv.clientX, mv.clientY);
        };
        const onUp = up => {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", onUp);
          document.body.classList.remove("dragging-cart");
          if (ghost) ghost.classList.remove("visible");
          const { onSlot, onShelf, onTrash } = checkTargets(up.clientX, up.clientY);
          if (bay) bay.classList.remove("drop-target");
          if (shelf) shelf.classList.remove("drop-cart-target");
          if (trashBin) trashBin.classList.remove("drop-target");
          if (onSlot) {
            closeModal();
            performCartInsert(c);
          } else if (onShelf) {
            closeModal();
            playPauseChime(false);
            if (shelf) {
              shelf.classList.remove("bin-catch");
              void shelf.offsetWidth;
              shelf.classList.add("bin-catch");
            }
          } else if (onTrash) {
            closeModal();
            reboxCartridge(c);
          } else {
            fx.classList.remove("pass-through");
          }
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", onUp);
      });
    }

    const bodyEl = document.getElementById("unbox-card-body");
    if (bodyEl) {
      bodyEl.addEventListener("pointerdown", ev => {
        if (ev.button !== 0 || busy) return;
        ev.preventDefault();
        const sx = ev.clientX, sy = ev.clientY;
        const startY = rotY, startX = rotX;
        bodyEl.classList.add("dragging");
        const onMove = mv => {
          rotY = startY + (mv.clientX - sx) * 0.9;
          rotX = Math.max(-32, Math.min(32, startX - (mv.clientY - sy) * 0.4));
          applyBoxRot();
        };
        const onUp = () => {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", onUp);
          bodyEl.classList.remove("dragging");
          rotX = -8;
          const norm = ((rotY % 360) + 360) % 360;
          rotY = (norm > 90 && norm < 270) ? 180 : 0;
          applyBoxRot();
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", onUp);
      });
    }

    const flipBtn = document.getElementById("unbox-flip-btn");
    if (flipBtn) {
      flipBtn.onclick = () => {
        if (busy) return;
        rotY = (Math.abs(rotY % 360) < 90) ? 180 : 0;
        rotX = -8;
        applyBoxRot();
        playCardboardFlap();
      };
    }

    const pBtn = document.getElementById("unbox-primary-btn");
    const cBtn = document.getElementById("unbox-close-btn");
    if (cBtn) cBtn.onclick = closeModal;
    if (pBtn) {
      pBtn.onclick = () => {
        if (busy) return;
        if (step === "wrap") {
          busy = true;
          rotY = 0; rotX = -8; applyBoxRot();
          playPlasticTear();
          const wl = document.getElementById("unbox-wrap-layer");
          if (wl) wl.classList.add("tearing");
          st.everUnwrapped = true;
          st.status = "unwrapped";
          saveCartBoxState();
          setTimeout(() => {
            busy = false;
            step = "open";
            renderModal();
          }, 440);
        } else if (step === "open") {
          busy = true;
          rotY = 0; rotX = -20; applyBoxRot();
          playCardboardFlap();
          const lid = document.getElementById("unbox-lid");
          const ic = document.getElementById("unbox-inner-cart");
          const bEl = document.getElementById("unbox-card-body");
          if (lid) lid.classList.add("open");
          setTimeout(() => {
            if (ic) ic.classList.add("pulled");
            playPauseChime(false);
          }, 190);
          setTimeout(() => {
            if (bEl) bEl.classList.add("gone");
            flyBoxToTrash(c);
          }, 360);
          st.status = "unboxed";
          saveCartBoxState();
          const sc = document.querySelector("#side-tabs .shelf-cart[data-id='" + c.id + "']");
          syncShelfItemVisual(sc, c);
          setTimeout(() => {
            busy = false;
            step = "done";
            renderModal();
          }, 680);
        }
      };
    }
  };

  const onUnboxKey = (e) => {
    // The window can be closed by other cart actions; stop capturing keys once it is gone
    if (!fx.classList.contains("mode-unbox")) { clearUnboxKey(); return; }
    if (e.code === "KeyF" || e.code === "ArrowLeft" || e.code === "ArrowRight") {
      e.preventDefault();
      e.stopPropagation();
      const fb = document.getElementById("unbox-flip-btn");
      if (fb) fb.click();
    } else if (e.code === "Space" || e.code === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      const b = document.getElementById("unbox-primary-btn");
      if (b) b.click();
    } else if (e.code === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeModal();
    }
  };
  activeUnboxKey = onUnboxKey;
  window.addEventListener("keydown", onUnboxKey, true);
  renderModal();
}

function reboxCartridge(c) {
  if (cartAnimating) return;
  const st = cartBoxState[c.id];
  if (!st || st.status !== "unboxed") return;
  const finishRebox = () => {
    const { fx } = ensureCartFxEls();
    if (!fx) {
      st.status = "reboxed";
      saveCartBoxState();
      const sc = document.querySelector("#side-tabs .shelf-cart[data-id='" + c.id + "']");
      syncShelfItemVisual(sc, c);
      renderTrashBin();
      syncCabinetUi();
      return;
    }
    fx.style.height = "";
    fx.className = "cart-fx-overlay visible mode-unbox";
    fx.innerHTML =
      "<div class='blow-status'>📦 REBOXING " + c.label + " CARTRIDGE (UNSEALED — NO PLASTIC WRAP)</div>" +
      "<div class='unbox-stage'>" +
        "<div class='unbox-box-wrap pop-in'>" +
          "<div class='unbox-cart-clip'><div class='unbox-inner-cart reboxing' id='rebox-inner-cart'>" +
            "<div class='shelf-cart cart-gen-" + c.id + "' style='pointer-events:none;margin:0'>" + buildCartArtInner(c) + "</div>" +
          "</div></div>" +
          "<div class='unbox-card-body' style='transform:scale(1.65) rotateX(-18deg)'>" +
            "<div class='unbox-face-front'>" +
              "<div class='shelf-cart is-boxed box-gen-" + c.id + "' style='pointer-events:none;margin:0'>" + buildRetailBoxContent(c) + "</div>" +
            "</div>" +
            buildRetailBoxBackMarkup(c, false) +
            "<div class='unbox-side unbox-side-left side-" + c.id + "'>" + c.label + "</div>" +
            "<div class='unbox-side unbox-side-right side-" + c.id + "'>" + c.label + "</div>" +
            "<div class='unbox-top-cavity'></div>" +
            "<div class='unbox-side unbox-side-top side-" + c.id + " open' id='rebox-lid'>" + c.label + "</div>" +
            "<div class='unbox-side unbox-side-bottom side-" + c.id + "'>VECTRUNE RETRO</div>" +
          "</div>" +
        "</div>" +
      "</div>";
    setTimeout(() => {
      const ic = document.getElementById("rebox-inner-cart");
      if (ic) { ic.classList.remove("reboxing"); ic.style.opacity = "0"; }
      playCardboardFlap();
    }, 140);
    setTimeout(() => {
      const lid = document.getElementById("rebox-lid");
      if (lid) lid.classList.remove("open");
      playMechClick(false);
    }, 440);
    setTimeout(() => {
      fx.className = "cart-fx-overlay";
      st.status = "reboxed";
      saveCartBoxState();
      const sc = document.querySelector("#side-tabs .shelf-cart[data-id='" + c.id + "']");
      syncShelfItemVisual(sc, c);
      renderTrashBin();
      syncCabinetUi();
    }, 820);
  };
  if (cartInserted && activeChipset && activeChipset.id === c.id) {
    cartInserted = false;
    cartGlitch = false;
    selectMusic(-1, true);
    syncCabinetUi();
    playCartEjectVisual(c, () => finishRebox());
    return;
  }
  finishRebox();
}

const BACKWARDS_INSERT_SYSTEMS = new Set(["gb", "gbc", "gba", "gg"]);
const HATCH_SYSTEMS = new Set(["nes"]);
const STICK_OUT_SYSTEMS = new Set(["snes", "genesis", "sms", "neogeo", "gb", "gbc", "gba", "gg", "pce"]);
const WIDE_LABEL_SYSTEMS = new Set(["snes", "genesis", "sms", "gba", "gg", "neogeo"]);
let cartAnimating = false;

function cartArtFor(c) {
  if (c && WIDE_LABEL_SYSTEMS.has(c.id) && typeof CAB_CART_ART_WIDE === "string" && CAB_CART_ART_WIDE) {
    return CAB_CART_ART_WIDE;
  }
  return CAB_CART_ART || "";
}

function buildCartArtInner(c) {
  const src = cartArtFor(c);
  const art = src
    ? ("<img src='" + src + "' alt='" + c.label + " cart' />")
    : ("<span style='font-size:8px;color:#ffd166'>" + RETRO_GAME.name.slice(0, 12) + "</span>");
  return "<div class='sc-top'><span>" + c.label + "</span><span class='sc-yr'>" + c.year + "</span></div><div class='sc-art'>" + art + "</div>";
}

function getSlotAnchorX(stg, bay) {
  const port = document.getElementById("cart-top-deck") || document.getElementById("cart-shell") || bay;
  if (!port || !stg) return stg ? Math.round(stg.clientWidth / 2) : 120;
  const pr = port.getBoundingClientRect();
  const sr = stg.getBoundingClientRect();
  return Math.round(pr.left + pr.width / 2 - sr.left);
}

function getSlotClipBottom(stg, bay) {
  const well = document.querySelector("#cart-top-deck .cart-slot-well")
    || document.getElementById("nes-hatch-frame")
    || bay;
  if (!well || !stg) return 110;
  const wr = well.getBoundingClientRect();
  const sr = stg.getBoundingClientRect();
  return Math.round(wr.bottom - sr.top - 2);
}

function alignSlotMouth(bay, mouth) {
  if (!bay || !mouth) return;
  const port = document.getElementById("cart-top-deck") || document.getElementById("cart-shell");
  if (!port) return;
  const pr = port.getBoundingClientRect();
  const br = bay.getBoundingClientRect();
  mouth.style.left = Math.round(pr.left + pr.width / 2 - br.left) + "px";
}

function buildCartBackInner(c, flat) {
  const backCls = c.id === "gb" ? " back-gb" : (c.id === "gbc" ? " back-gbc" : (c.id === "gba" ? " back-gba" : (c.id === "gg" ? " back-gg" : "")));
  const flatStyle = flat ? " style='position:absolute;inset:0;transform:none;backface-visibility:visible'" : "";
  return "<div class='cart-face-back" + backCls + "'" + flatStyle + ">" +
    "<div class='cart-back-grip'></div>" +
    "<div class='cart-back-plate'><span>◀ BACK • " + c.label + "</span><span>INSERT ▼</span></div>" +
    "<div class='cart-back-screw'></div>" +
  "</div>";
}

function buildAnimatedCartMarkup(c) {
  const front = "<div class='shelf-cart cart-gen-" + c.id + " cart-face-front' style='pointer-events:none'>" + buildCartArtInner(c) + "</div>";
  if (BACKWARDS_INSERT_SYSTEMS.has(c.id)) {
    return "<div class='cart-3d-wrap'>" + front + buildCartBackInner(c) + "</div>";
  }
  return front;
}

function ensureCartFxEls() {
  const stg = document.getElementById("cabinet-stage");
  if (!stg) return {};
  let fx = document.getElementById("cart-fx-overlay");
  if (!fx) {
    fx = document.createElement("div");
    fx.id = "cart-fx-overlay";
    fx.className = "cart-fx-overlay";
    stg.appendChild(fx);
  }
  const bay = document.getElementById("cart-bay");
  if (bay && CAB_CART_SHELF) bay.classList.add("shelf-mode");
  let deck = document.getElementById("cart-top-deck");
  if (bay && CAB_CART_SHELF && !deck) {
    deck = document.createElement("div");
    deck.id = "cart-top-deck";
    deck.className = "cart-top-deck";
    const slot = document.getElementById("cart-slot");
    if (slot) slot.insertBefore(deck, slot.firstChild);
    else bay.insertBefore(deck, bay.firstChild);
  }
  let mouth = document.getElementById("cart-slot-mouth");
  if (bay && !mouth) {
    mouth = document.createElement("div");
    mouth.id = "cart-slot-mouth";
    mouth.className = "cart-slot-mouth";
    bay.appendChild(mouth);
  }
  let blowBtn = document.getElementById("btn-blow-cart");
  if (!blowBtn) {
    blowBtn = document.createElement("button");
    blowBtn.id = "btn-blow-cart";
    blowBtn.type = "button";
    blowBtn.className = "blow-prompt-btn";
    blowBtn.textContent = "💨 BLOW ON CARTRIDGE";
    blowBtn.style.display = "none";
    blowBtn.onclick = () => triggerBlowCartridge();
    const bz = document.getElementById("screen-bezel");
    if (bz) bz.appendChild(blowBtn);
  }
  return { stg, fx, bay, deck, mouth, blowBtn };
}

let nesHatchOpen = false;

function startPulledCartDrag(c, startEv) {
  const ghost = document.getElementById("drag-hand-ghost");
  const bay = document.getElementById("cart-bay");
  const bezel = document.getElementById("screen-bezel");
  const shelf = document.getElementById("side-tabs");
  const trashBin = document.getElementById("box-trash-bin");
  // Pop cartridge out of console into the player's hand!
  cartInserted = false;
  cartGlitch = false;
  if (typeof stopMusic === "function") stopMusic();
  playMechClick(false);
  syncCabinetUi();
  renderTopCartDeck(HATCH_SYSTEMS.has(c.id) ? nesHatchOpen : false);
  // Hide the shelf card while held in hand so it doesn't duplicate
  const sc = document.querySelector("#side-tabs .shelf-cart[data-id='" + c.id + "']");
  if (sc) sc.classList.add("in-hand");
  document.body.classList.add("dragging-cart");
  if (ghost) {
    ghost.innerHTML = "<div class='shelf-cart cart-gen-" + c.id + "' style='pointer-events:none'>" + buildCartArtInner(c) + "</div><div class='drag-hand-icon'>✊</div>";
    ghost.style.left = startEv.clientX + "px";
    ghost.style.top = startEv.clientY + "px";
    ghost.classList.add("visible");
  }
  const checkTargets = (cx, cy) => {
    let onSlot = false, onShelf = false, onTrash = false;
    if (bay) {
      const r = bay.getBoundingClientRect();
      onSlot = cx >= r.left - 30 && cx <= r.right + 30 && cy >= r.top - 30 && cy <= r.bottom + 80;
    }
    if (!onSlot && bezel) {
      const br = bezel.getBoundingClientRect();
      onSlot = cx >= br.left - 16 && cx <= br.right + 16 && cy >= br.top - 24 && cy <= br.bottom + 16;
    }
    if (shelf) {
      const sr = shelf.getBoundingClientRect();
      onShelf = cx >= sr.left - 24 && cx <= sr.right + 24 && cy >= sr.top - 24 && cy <= sr.bottom + 24;
    }
    if (trashBin) {
      const tr = trashBin.getBoundingClientRect();
      onTrash = cx >= tr.left - 18 && cx <= tr.right + 18 && cy >= tr.top - 18 && cy <= tr.bottom + 18;
    }
    if (bay) bay.classList.toggle("drop-target", onSlot);
    if (shelf) shelf.classList.toggle("drop-cart-target", onShelf);
    if (trashBin) trashBin.classList.toggle("drop-target", onTrash);
    return { onSlot, onShelf, onTrash };
  };
  const onMove = mv => {
    if (ghost) {
      ghost.style.left = mv.clientX + "px";
      ghost.style.top = mv.clientY + "px";
    }
    checkTargets(mv.clientX, mv.clientY);
  };
  const onUp = up => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    document.body.classList.remove("dragging-cart");
    if (sc) sc.classList.remove("in-hand");
    if (ghost) ghost.classList.remove("visible");
    const { onSlot, onShelf, onTrash } = checkTargets(up.clientX, up.clientY);
    if (bay) bay.classList.remove("drop-target");
    if (shelf) shelf.classList.remove("drop-cart-target");
    if (trashBin) trashBin.classList.remove("drop-target");
    if (onSlot) {
      performCartInsert(c);
    } else if (onTrash) {
      reboxCartridge(c);
    } else if (onShelf) {
      playMechClick(false);
      if (shelf) {
        shelf.classList.remove("bin-catch");
        void shelf.offsetWidth;
        shelf.classList.add("bin-catch");
      }
      syncCabinetUi();
    } else {
      flyCartBackToBin(c);
    }
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}

function renderTopCartDeck(hatchOpen) {
  const { deck } = ensureCartFxEls();
  if (!deck || !CAB_CART_SHELF) return;
  const c = activeChipset;
  if (HATCH_SYSTEMS.has(c.id)) {
    const isOpen = (hatchOpen === true) || (hatchOpen === undefined && nesHatchOpen);
    nesHatchOpen = isOpen;
    const label = cartInserted ? "NES DECK • LOADED" : "NES DECK • EMPTY";
    const trayContent = (isOpen && cartInserted && !cartAnimating)
      ? ("<div class='nes-tray-cart' id='nes-tray-cart' title='Grab & pull out NES Game Pak'>" +
          "<span class='nes-tray-cart-grip'></span>" +
          "<span class='nes-tray-cart-lbl'>▲ PULL GAME PAK</span>" +
          "<span class='nes-tray-cart-grip'></span>" +
        "</div>")
      : ("<span class='nes-hatch-inner-label'>" + (cartInserted ? "ZIF TRAY LOADED" : "INSERT GAME PAK") + "</span>");
    const closeTabHtml = (isOpen && !cartAnimating)
      ? "<div class='nes-hatch-tab-close' id='nes-hatch-tab-close' title='Grab & pull down (or click) to close hatch'>▼ CLOSE HATCH</div>"
      : "";
    deck.innerHTML =
      "<div class='nes-hatch-frame' id='nes-hatch-frame'>" +
        closeTabHtml +
        trayContent +
        "<div class='nes-hatch-door" + (isOpen ? " open" : "") + "' id='nes-hatch-door' title='Grab & lift tab up (or click) to open hatch'>" +
          "<span class='nes-hatch-text'>" + label + "</span>" +
          "<span class='nes-hatch-lip'></span>" +
        "</div>" +
      "</div>";
    const doorEl = document.getElementById("nes-hatch-door");
    if (doorEl && !isOpen && !cartAnimating) {
      doorEl.addEventListener("pointerdown", ev => {
        if (ev.button !== 0 || cartAnimating) return;
        ev.preventDefault();
        const sy = ev.clientY;
        let dragged = false;
        doorEl.classList.add("dragging-hatch");
        const onMove = mv => {
          const dy = sy - mv.clientY; // dragging UP opens hatch!
          if (Math.abs(dy) > 4) dragged = true;
          const deg = Math.max(0, Math.min(82, dy * 2.4));
          doorEl.style.transform = "rotateX(" + deg.toFixed(1) + "deg)";
        };
        const onUp = up => {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", onUp);
          doorEl.classList.remove("dragging-hatch");
          doorEl.style.transform = "";
          const dy = sy - up.clientY;
          if (!dragged || dy > 16) {
            nesHatchOpen = true;
            playMechClick(false);
            renderTopCartDeck(true);
          }
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", onUp);
      });
    }
    const closeTab = document.getElementById("nes-hatch-tab-close");
    if (closeTab && isOpen && !cartAnimating) {
      closeTab.addEventListener("pointerdown", ev => {
        if (ev.button !== 0 || cartAnimating) return;
        ev.preventDefault();
        const sy = ev.clientY;
        let dragged = false;
        const onMove = mv => {
          const dy = mv.clientY - sy; // dragging DOWN closes hatch!
          if (Math.abs(dy) > 4) dragged = true;
          if (doorEl) {
            const deg = Math.max(0, Math.min(78, 78 - dy * 2.4));
            doorEl.style.transform = "rotateX(" + deg.toFixed(1) + "deg)";
          }
        };
        const onUp = up => {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", onUp);
          if (doorEl) doorEl.style.transform = "";
          const dy = up.clientY - sy;
          if (!dragged || dy > 14) {
            nesHatchOpen = false;
            playMechClick(false);
            renderTopCartDeck(false);
          }
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", onUp);
      });
    }
    const trayCart = document.getElementById("nes-tray-cart");
    if (trayCart) {
      trayCart.addEventListener("pointerdown", ev => {
        if (ev.button !== 0 || cartAnimating || !cartInserted) return;
        ev.preventDefault();
        const sx = ev.clientX, sy = ev.clientY;
        let pulled = false;
        trayCart.classList.add("pulling");
        const onMove = mv => {
          const dist = Math.hypot(mv.clientX - sx, mv.clientY - sy);
          const pullY = Math.max(-10, Math.min(18, mv.clientY - sy));
          trayCart.style.transform = "translateY(" + pullY.toFixed(1) + "px)";
          if (dist > 14 && !pulled) {
            pulled = true;
            window.removeEventListener("pointermove", onMove);
            window.removeEventListener("pointerup", onUp);
            startPulledCartDrag(c, mv);
          }
        };
        const onUp = () => {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", onUp);
          trayCart.classList.remove("pulling");
          trayCart.style.transform = "";
          if (!pulled) toggleCart();
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", onUp);
      });
    }
    return;
  }
  nesHatchOpen = false;
  let peekHtml = "";
  if (cartInserted && !cartAnimating && STICK_OUT_SYSTEMS.has(c.id)) {
    const isBack = BACKWARDS_INSERT_SYSTEMS.has(c.id);
    const peekCls = (c.id === "gba" || c.id === "pce") ? "peek-short" : (isBack ? "peek-med" : "peek-tall");
    const inner = isBack
      ? ("<div class='shelf-cart cart-gen-" + c.id + "' style='position:relative'>" + buildCartBackInner(c, true) + "</div>")
      : ("<div class='shelf-cart cart-gen-" + c.id + "'>" + buildCartArtInner(c) + "</div>");
    peekHtml = "<div class='seated-cart-peek " + peekCls + "' id='seated-cart-peek' title='Grab & pull up to remove " + c.name + " cartridge'>" + inner + "</div>";
  }
  deck.innerHTML = peekHtml + "<div class='cart-slot-well'></div>";
  const peekEl = document.getElementById("seated-cart-peek");
  if (peekEl) {
    peekEl.addEventListener("pointerdown", ev => {
      if (ev.button !== 0 || cartAnimating || !cartInserted) return;
      ev.preventDefault();
      const sx = ev.clientX, sy = ev.clientY;
      let pulled = false;
      peekEl.classList.add("pulling");
      const onMove = mv => {
        const dx = mv.clientX - sx, dy = mv.clientY - sy;
        const lift = Math.max(-22, Math.min(4, dy * 0.75));
        peekEl.style.transform = "translateY(" + lift.toFixed(1) + "px)";
        if ((dy < -16 || Math.hypot(dx, dy) > 18) && !pulled) {
          pulled = true;
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", onUp);
          startPulledCartDrag(c, mv);
        }
      };
      const onUp = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        peekEl.classList.remove("pulling");
        peekEl.style.transform = "";
        if (!pulled) toggleCart();
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    });
  }
}

function playCartSlamVisual(c, onDone) {
  const { stg, fx, bay, mouth } = ensureCartFxEls();
  if (!fx) { if (onDone) onDone(); return; }
  cartAnimating = true;
  const isBack = BACKWARDS_INSERT_SYSTEMS.has(c.id);
  const isHatch = HATCH_SYSTEMS.has(c.id);
  if (isHatch) {
    renderTopCartDeck(true);
    playMechClick(false);
  } else {
    renderTopCartDeck(false);
  }
  // Clip cleanly right at the physical slot well / NES hatch bottom (never over the screen!)
  const clipY = getSlotClipBottom(stg, bay);
  fx.style.height = Math.max(96, clipY + 32) + "px";
  const animCls = isHatch ? "anim-slam-nes" : (isBack ? "anim-slam-flip" : "anim-slam");
  const totalMs = isHatch ? 640 : (isBack ? 900 : 460);
  const clickMs = isHatch ? 330 : (isBack ? 610 : 190);
  const anchorX = getSlotAnchorX(stg, bay);
  alignSlotMouth(bay, mouth);
  fx.className = "cart-fx-overlay visible mode-slam";
  fx.innerHTML = "<div class='cart-fx-anchor' style='left:" + anchorX + "px'><div class='cart-fx-card " + animCls + "'>" + buildAnimatedCartMarkup(c) + "</div></div>";
  if (mouth && !isHatch) mouth.classList.add("visible");
  setTimeout(() => playMechClick(true), clickMs);
  if (stg) {
    stg.classList.remove("slam-shake");
    void stg.offsetWidth;
    setTimeout(() => stg.classList.add("slam-shake"), clickMs + 20);
  }
  if (isHatch) {
    setTimeout(() => {
      const door = document.getElementById("nes-hatch-door");
      if (door) door.classList.remove("open");
      playMechClick(false);
    }, totalMs - 110);
  }
  setTimeout(() => {
    cartAnimating = false;
    fx.className = "cart-fx-overlay";
    fx.style.height = "";
    if (mouth) mouth.classList.remove("visible");
    renderTopCartDeck(false);
    if (onDone) onDone();
  }, totalMs);
}

const flyingBackIds = new Set();
function flyCartBackToBin(c, onLanded) {
  const bin = document.getElementById("side-tabs");
  const port = document.getElementById("cart-top-deck") || document.getElementById("cart-shell") || document.getElementById("cart-bay");
  if (!CAB_CART_SHELF || !bin || !port || !c) {
    if (onLanded) onLanded();
    return;
  }
  flyingBackIds.add(c.id);
  const pr = port.getBoundingClientRect();
  const br = bin.getBoundingClientRect();
  const startX = pr.left + pr.width / 2;
  const startY = pr.top - 10;
  const endX = br.left + br.width / 2;
  const endY = br.top + Math.min(br.height * 0.48, 170);
  const midX = (startX + endX) * 0.5;
  const midY = Math.min(startY, endY) - 115;

  const flyer = document.createElement("div");
  flyer.className = "cart-fly-arc";
  flyer.innerHTML = "<div class='shelf-cart cart-gen-" + c.id + "' style='pointer-events:none;margin:0'>" + buildCartArtInner(c) + "</div>";
  document.body.appendChild(flyer);

  const dur = 430;
  const t0 = performance.now();
  const stepFly = (now) => {
    const p = Math.min(1, (now - t0) / dur);
    const e = 1 - Math.pow(1 - p, 2.2);
    const u = 1 - e;
    const x = u * u * startX + 2 * u * e * midX + e * e * endX;
    const y = u * u * startY + 2 * u * e * midY + e * e * endY;
    const rot = Math.sin(e * Math.PI) * (endX > startX ? 18 : -18);
    const sc = 1.05 + Math.sin(e * Math.PI) * 0.12 - e * 0.14;
    flyer.style.transform = "translate(" + x.toFixed(1) + "px, " + y.toFixed(1) + "px) translate(-50%, -50%) rotate(" + rot.toFixed(1) + "deg) scale(" + sc.toFixed(2) + ")";
    if (p < 1) {
      requestAnimationFrame(stepFly);
    } else {
      flyer.remove();
      flyingBackIds.delete(c.id);
      playMechClick(false);
      bin.classList.remove("bin-catch");
      void bin.offsetWidth;
      bin.classList.add("bin-catch");
      syncCabinetUi();
renderTrashBin();
      if (onLanded) onLanded();
    }
  };
  requestAnimationFrame(stepFly);
}

function playCartEjectVisual(c, onDone) {
  const { fx, bay, stg, mouth } = ensureCartFxEls();
  if (!fx) { if (onDone) onDone(); return; }
  cartAnimating = true;
  const isBack = BACKWARDS_INSERT_SYSTEMS.has(c.id);
  const isHatch = HATCH_SYSTEMS.has(c.id);
  renderTopCartDeck(isHatch);
  const clipY = getSlotClipBottom(stg, bay);
  fx.style.height = Math.max(96, clipY + 32) + "px";
  playMechClick(false);
  const startDelay = isHatch ? 140 : 0;
  const animCls = isHatch ? "anim-eject-nes" : (isBack ? "anim-eject-flip" : "anim-eject");
  const animMs = isHatch ? 500 : (isBack ? 820 : 380);
  const anchorX = getSlotAnchorX(stg, bay);
  alignSlotMouth(bay, mouth);
  setTimeout(() => {
    fx.className = "cart-fx-overlay visible mode-slam";
    fx.innerHTML = "<div class='cart-fx-anchor' style='left:" + anchorX + "px'><div class='cart-fx-card " + animCls + "'>" + buildAnimatedCartMarkup(c) + "</div></div>";
    if (mouth && !isHatch) mouth.classList.add("visible");
  }, startDelay);
  if (isHatch) {
    setTimeout(() => {
      const door = document.getElementById("nes-hatch-door");
      if (door) door.classList.remove("open");
      playMechClick(false);
    }, startDelay + animMs - 80);
  }
  setTimeout(() => {
    cartAnimating = false;
    fx.className = "cart-fx-overlay";
    fx.style.height = "";
    if (mouth) mouth.classList.remove("visible");
    renderTopCartDeck(false);
    if (onDone) onDone();
  }, startDelay + animMs + 20);
}

function triggerBlowCartridge() {
  const { fx, blowBtn } = ensureCartFxEls();
  if (blowBtn) blowBtn.style.display = "none";
  if (!fx) { cartGlitch = false; rebootConsole(); return; }
  const blowsNeeded = 2 + Math.floor(Math.random() * 3); // 2 to 4 blows!
  let blowsDone = 0;
  let busy = false;
  const pins = Array.from({ length: 14 }, () => "<span class='cart-pcb-pin'></span>").join("");
  const specks = Array.from({ length: 10 }, (_, i) =>
    "<span class='pin-dust-speck' data-speck='" + i + "' style='left:" + (6 + i * 9) + "%;bottom:" + (2 + (i % 3) * 3) + "px'></span>"
  ).join("");
  fx.style.height = "";
  fx.className = "cart-fx-overlay visible mode-blow";
  fx.innerHTML =
    "<div class='blow-status' id='blow-status'>DUSTY GOLD PINS — GIVE IT A BLOW!</div>" +
    "<div class='blow-meter'><div class='blow-meter-fill' id='blow-meter-fill'></div></div>" +
    "<div class='cart-fx-card blow-stage entering' id='blow-card'>" +
      "<div class='cart-blow-3d'>" +
        "<div class='shelf-cart cart-gen-" + activeChipset.id + "' style='pointer-events:none;margin:0'>" + buildCartArtInner(activeChipset) + "</div>" +
        "<div class='cart-bottom-cavity cav-" + activeChipset.id + "'>" +
          "<div class='cart-pcb-edge' id='blow-pcb'>" + pins + specks + "</div>" +
        "</div>" +
      "</div>" +
    "</div>" +
    "<button type='button' class='blow-action-btn' id='blow-do-btn'>💨 BLOW! (0/" + blowsNeeded + ")</button>" +
    "<div class='blow-hint' id='blow-hint'>CLICK OR PRESS SPACE TO BLOW</div>";

  const card = document.getElementById("blow-card");
  const pcb = document.getElementById("blow-pcb");
  const statusEl = document.getElementById("blow-status");
  const meterFill = document.getElementById("blow-meter-fill");
  const doBtn = document.getElementById("blow-do-btn");
  const hintEl = document.getElementById("blow-hint");
  requestAnimationFrame(() => { if (card) card.classList.remove("entering"); });

  const doBlow = () => {
    if (busy || blowsDone >= blowsNeeded) return;
    busy = true;
    blowsDone++;
    const dur = playBlowWhoosh();
    if (card) {
      card.style.setProperty("--blow-dur", Math.max(0.38, dur + 0.14).toFixed(2) + "s");
      card.classList.remove("gust");
      void card.offsetWidth;
      card.classList.add("gust");
    }
    if (meterFill) meterFill.style.width = Math.round((blowsDone / blowsNeeded) * 100) + "%";
    if (pcb) {
      // Animated wind streaks whipping across the pins
      for (let w = 0; w < 3; w++) {
        const ws = document.createElement("span");
        ws.className = "blow-wind-streak";
        ws.style.left = (8 + w * 22 + Math.random() * 14) + "%";
        ws.style.bottom = (2 + w * 4) + "px";
        ws.style.setProperty("--dur", (dur * 0.8 + w * 0.06).toFixed(2) + "s");
        pcb.appendChild(ws);
        setTimeout(() => ws.remove(), Math.ceil((dur + 0.25) * 1000));
      }
      // Blast swirling dust puffs from the gold pins
      const puffCount = 6 + Math.floor(Math.random() * 5);
      for (let i = 0; i < puffCount; i++) {
        const d = document.createElement("span");
        d.className = "dust-cloud";
        d.style.left = (10 + Math.random() * 80) + "%";
        d.style.setProperty("--dx", ((Math.random() - 0.5) * 96).toFixed(0) + "px");
        d.style.setProperty("--dy", (16 + Math.random() * 38).toFixed(0) + "px");
        d.style.setProperty("--dur", (dur + 0.2).toFixed(2) + "s");
        pcb.appendChild(d);
        setTimeout(() => d.remove(), Math.ceil((dur + 0.28) * 1000));
      }
      // Clear a portion of clinging dust specks with each blow
      const remainingRatio = Math.max(0, 1 - (blowsDone / blowsNeeded));
      pcb.querySelectorAll(".pin-dust-speck").forEach((sp, idx) => {
        if (idx / 10 >= remainingRatio) {
          sp.style.opacity = "0";
          sp.style.transform = "translateY(12px) scale(0.25)";
        }
      });
    }
    if (blowsDone < blowsNeeded) {
      const msgs = ["*PFFFTTT!* STILL A LITTLE DUSTY...", "*WHOOOOSH!* ONE MORE GOOD BLOW!", "*HFFFFF!* ALMOST SPARKLING!"];
      if (statusEl) statusEl.textContent = msgs[Math.min(msgs.length - 1, blowsDone - 1)];
      if (doBtn) doBtn.textContent = "💨 BLOW AGAIN! (" + blowsDone + "/" + blowsNeeded + ")";
      setTimeout(() => { busy = false; }, Math.max(240, Math.floor(dur * 820)));
    } else {
      window.removeEventListener("keydown", onBlowKey, true);
      if (pcb) {
        pcb.classList.add("clean");
        for (let s = 0; s < 5; s++) {
          const sp = document.createElement("span");
          sp.className = "pin-sparkle";
          sp.textContent = "✦";
          sp.style.left = (12 + s * 18) + "%";
          sp.style.bottom = (4 + (s % 2) * 5) + "px";
          pcb.appendChild(sp);
          setTimeout(() => sp.remove(), 600);
        }
      }
      if (statusEl) statusEl.textContent = "✨ GOLD PINS SPARKLING! RE-INSERTING...";
      if (doBtn) doBtn.style.display = "none";
      if (hintEl) hintEl.style.display = "none";
      setTimeout(() => {
        if (card) card.classList.add("entering");
      }, Math.floor(dur * 750) + 120);
      setTimeout(() => {
        fx.className = "cart-fx-overlay";
        playCartSlamVisual(activeChipset, () => {
          cartGlitch = false;
          if (consolePowerOn && cartInserted) rebootConsole();
          syncCabinetUi();
renderTrashBin();
        });
      }, Math.floor(dur * 750) + 460);
    }
  };
  const onBlowKey = (e) => {
    if (e.code === "Space" || e.code === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      doBlow();
    }
  };
  window.addEventListener("keydown", onBlowKey, true);
  if (doBtn) doBtn.onclick = doBlow;
}

let waitingCartId = null;
function showWaitingCart(c) {
  hideWaitingCart();
  const { stg, bay } = ensureCartFxEls();
  if (!stg || !c) return;
  const anchorX = getSlotAnchorX(stg, bay);
  const el = document.createElement("div");
  el.id = "cart-waiting-hold";
  el.className = "cart-waiting-hold";
  el.style.left = Math.min(stg.clientWidth - 110, anchorX + 112) + "px";
  el.innerHTML = "<div class='shelf-cart cart-gen-" + c.id + "' style='pointer-events:none;margin:0'>" + buildCartArtInner(c) + "</div><div class='drag-hand-icon'>✊</div>";
  stg.appendChild(el);
}
function hideWaitingCart() {
  const el = document.getElementById("cart-waiting-hold");
  if (el) el.remove();
}

function performCartInsert(c) {
  if (cartAnimating) return;
  if (!audioCtx) try { audioCtx = new (window.AudioContext || window.webkitAudioContext)(); } catch (_) {}
  const target = c || activeChipset;
  const doInsert = () => {
    waitingCartId = null;
    hideWaitingCart();
    if (target && target.id !== activeChipset.id) selectChipset(target);
    cartInserted = true;
    cartAnimating = true;
    if (!CAB_HAS_POWER) consolePowerOn = true;
    cartGlitch = (typeof CAB_CART_GLITCH_PCT === "number" && CAB_CART_GLITCH_PCT > 0)
      && BLOWABLE_SYSTEMS.has(activeChipset.id)
      && (Math.random() * 100) < CAB_CART_GLITCH_PCT;
    syncCabinetUi();
renderTrashBin();
    playCartSlamVisual(activeChipset, () => {
      if (cartGlitch) {
        selectMusic(-1, true);
      } else if (consolePowerOn) {
        rebootConsole();
      }
      syncCabinetUi();
renderTrashBin();
    });
  };
  if (cartInserted && activeChipset && activeChipset.id !== target.id) {
    const prev = activeChipset;
    cartInserted = false;
    cartGlitch = false;
    selectMusic(-1, true);
    flyingBackIds.add(prev.id);
    waitingCartId = target.id;
    showWaitingCart(target);
    syncCabinetUi();
renderTrashBin();
    playCartEjectVisual(prev, () => {
      flyCartBackToBin(prev);
      doInsert();
    });
    return;
  }
  doInsert();
}

function selectMusic(idx, force) {
  if (!force && idx === state.trackIdx && !state.leadDone) return;
  state.trackIdx = idx;
  state.leadIdx = 0; state.leadLeft = 1; state.leadDone = false;
  state.bassIdx = 0; state.bassLeft = 1; state.bassDone = false;
  state.harmIdx = 0; state.harmLeft = 1; state.harmDone = false;
  state.drumIdx = 0; state.drumLeft = 1; state.drumDone = false;
}

function activeMusicTrack() {
  const base = (state.trackIdx >= 0 && RETRO_GAME.musicTracks) ? RETRO_GAME.musicTracks[state.trackIdx] : null;
  if (!base) return null;
  const ovs = RETRO_GAME.musicOverrides || {};
  const exact = ovs[base.name + "/" + activeChipset.id];
  const fam = activeChipset.is16BitAudio ? ovs[base.name + "/16bit"] : null;
  return exact || fam || base;
}

function playChipNote(freq, frames, role) {
  if (muted || !freq || !audioCtx) return;
  try {
    ensureAudioFx();
    const chip = activeChipset.audioChip || "2a03";
    const now = audioCtx.currentTime;
    const rawDur = Math.max(0.05, frames / Math.max(10, baseTickRate * gameSpeed));
    const gate = role === "harmony" ? 0.88 : (role === "bass" ? 0.76 : 0.82);
    const dur = Math.max(0.04, rawDur * gate);
    const vol = role === "bass" ? 0.050 : (role === "harmony" ? 0.022 : 0.036);

    if (chip === "ym2612" || chip === "ym2610") {
      // Genesis YM2612 / Neo Geo YM2610: dry, tight, punchy 2-op FM synthesis (zero echo wash)
      const car = audioCtx.createOscillator();
      const mod = audioCtx.createOscillator();
      const modGain = audioCtx.createGain();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      car.type = "sine";
      mod.type = "sine";
      car.frequency.setValueAtTime(freq, now);
      mod.frequency.setValueAtTime(freq * (role === "bass" ? 2 : 1), now);
      const peakMod = freq * (role === "bass" ? 1.5 : (role === "harmony" ? 0.45 : 0.95));
      modGain.gain.setValueAtTime(peakMod, now);
      modGain.gain.exponentialRampToValueAtTime(Math.max(10, peakMod * 0.14), now + dur * 0.55);
      flt.type = "lowpass";
      flt.frequency.value = role === "bass" ? 1400 : 3800;
      out.gain.setValueAtTime(0.001, now);
      out.gain.linearRampToValueAtTime(vol * 1.15, now + 0.006);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      mod.connect(modGain);
      modGain.connect(car.frequency);
      car.connect(flt);
      flt.connect(out);
      out.connect(audioCtx.destination);
      car.start(now); mod.start(now);
      car.stop(now + dur + 0.01); mod.stop(now + dur + 0.01);
    } else if (chip === "spc700" || chip === "pcm" || chip === "paula") {
      // SNES SPC700 / Amiga Paula / GBA: warm clean synth + subtle 14% echo shimmer on lead only
      const o1 = audioCtx.createOscillator();
      const o2 = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      o1.type = role === "bass" ? "triangle" : "sawtooth";
      o2.type = "triangle";
      o1.frequency.setValueAtTime(freq, now);
      o2.frequency.setValueAtTime(freq * 1.0025, now);
      flt.type = "lowpass";
      flt.frequency.setValueAtTime(role === "bass" ? 780 : (role === "harmony" ? 1600 : 2400), now);
      out.gain.setValueAtTime(0.001, now);
      out.gain.linearRampToValueAtTime(vol, now + 0.010);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      o1.connect(flt); o2.connect(flt);
      flt.connect(out);
      out.connect(audioCtx.destination);
      if (snesEchoIn && role === "lead") out.connect(snesEchoIn);
      o1.start(now); o2.start(now);
      o1.stop(now + dur + 0.01); o2.stop(now + dur + 0.01);
    } else if (chip === "sid") {
      // C64 SID 6581: lush warm sawtooth/pulse + smooth resonant filter sweep
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = role === "bass" ? "square" : "sawtooth";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "lowpass";
      flt.Q.value = 3.2;
      flt.frequency.setValueAtTime(Math.min(4200, freq * 3.8), now);
      flt.frequency.exponentialRampToValueAtTime(Math.max(220, freq * 1.35), now + dur * 0.85);
      out.gain.setValueAtTime(0.001, now);
      out.gain.linearRampToValueAtTime(vol, now + 0.006);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    } else if (chip === "tia") {
      // 1977 Atari 2600 TIA: punchy raw retro pulse-saw timbre (musical pitch)
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = role === "bass" ? "sawtooth" : "square";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "lowpass";
      flt.frequency.value = role === "bass" ? 900 : 2100;
      out.gain.setValueAtTime(vol * 0.88, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur * 0.82);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    } else if (chip === "beeper") {
      // 1982 ZX Spectrum ULA Beeper: crisp bright nasal pulse
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = "square";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "bandpass";
      flt.frequency.value = Math.min(3200, Math.max(450, freq * 2.0));
      flt.Q.value = 1.2;
      out.gain.setValueAtTime(vol * (role === "bass" ? 0.65 : 0.95), now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur * 0.86);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    } else if (chip === "pokey") {
      // Atari 800 / 7800 POKEY: tight groovy 8-bit square lead + filtered saw bass
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = role === "bass" ? "sawtooth" : "square";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "lowpass";
      flt.frequency.value = role === "bass" ? 1100 : 2800;
      out.gain.setValueAtTime(vol * 0.92, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur * 0.85);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    } else if (chip === "psg" || chip === "huc6280") {
      // SMS / GG SN76489 & PC Engine HuC6280: clean crisp PSG with warm filtered bass
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = "square";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "lowpass";
      flt.frequency.value = role === "bass" ? 950 : 3400;
      out.gain.setValueAtTime(vol * (role === "bass" ? 0.82 : 0.95), now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    } else {
      // NES 2A03 / Game Boy DMG: classic clean pulse lead + warm round triangle bass
      const osc = audioCtx.createOscillator();
      const out = audioCtx.createGain();
      osc.type = role === "bass" ? "triangle" : "square";
      osc.frequency.setValueAtTime(freq, now);
      out.gain.setValueAtTime(vol, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      osc.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    }
  } catch (_) {}
}

function playDrumHit(kind) {
  if (muted || !kind || !audioCtx) return;
  try {
    ensureAudioFx();
    const now = audioCtx.currentTime;
    if (kind <= 100) {
      // Kick drum
      const osc = audioCtx.createOscillator();
      const out = audioCtx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(150, now);
      osc.frequency.exponentialRampToValueAtTime(42, now + 0.085);
      out.gain.setValueAtTime(0.085, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + 0.095);
      osc.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + 0.1);
    } else if (noiseBuf) {
      // Snare (240) or Hi-Hat (800)
      const src = audioCtx.createBufferSource();
      src.buffer = noiseBuf;
      const flt = audioCtx.createBiquadFilter();
      flt.type = kind >= 600 ? "highpass" : "bandpass";
      flt.frequency.value = kind >= 600 ? 6000 : 1800;
      const out = audioCtx.createGain();
      const dur = kind >= 600 ? 0.035 : 0.09;
      out.gain.setValueAtTime(kind >= 600 ? 0.032 : 0.055, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      src.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      src.start(now); src.stop(now + dur);
    }
  } catch (_) {}
}

function stepMusic() {
  const track = activeMusicTrack();
  if (!track) return;
  const stepCh = (arr, idxKey, leftKey, doneKey, role) => {
    if (!arr || !arr.length) return;
    if (!state[doneKey] && --state[leftKey] <= 0) {
      if (state[idxKey] >= arr.length) {
        if (track.loop) state[idxKey] = 0; else state[doneKey] = true;
      }
      if (!state[doneKey]) {
        const [freq, frames] = arr[state[idxKey]++];
        if (role === "drums") playDrumHit(freq);
        else playChipNote(freq, frames, role);
        state[leftKey] = frames;
      }
    }
  };
  stepCh(track.lead, "leadIdx", "leadLeft", "leadDone", "lead");
  stepCh(track.bass, "bassIdx", "bassLeft", "bassDone", "bass");
  stepCh(track.harmony, "harmIdx", "harmLeft", "harmDone", "harmony");
  stepCh(track.drums, "drumIdx", "drumLeft", "drumDone", "drums");
}

function activeRoom(idx) {
  const base = RETRO_GAME.rooms[idx < RETRO_GAME.rooms.length ? idx : 0];
  const ov = RETRO_GAME.roomOverrides && RETRO_GAME.roomOverrides[base.name + "/" + activeChipset.id];
  return ov || base;
}


function loadRoom(idx) {
  state.roomIdx = idx < RETRO_GAME.rooms.length ? idx : 0;
  state.mode = 1;
  state.invuln = 0;
  state.gravTick = 0;
  state.shake = 0;
  state.particles = [];
  state.popups = [];
  const room = activeRoom(state.roomIdx);
  state.bannerText = "LEVEL " + (state.roomIdx + 1) + " • " + (room.name || "").replace(/_/g, " ").toUpperCase();
  state.bannerTimer = 95;
  selectMusic(room.music);
  state.entities = room.spawns.map(sp => {
    const def = RETRO_GAME.actors[sp.def] || RETRO_GAME.actors[0];
    if (def.behavior === BEHAV_PLATFORMER || def.behavior === BEHAV_TOPDOWN) {
      state.spawnX = sp.x; state.spawnY = sp.y;
      if (state.roomIdx === 0 && state.hp <= 0) state.hp = def.hp || 3;
    }
    return { active: true, def: sp.def, x: sp.x, y: sp.y, baseY: sp.y, vx: (def.behavior === BEHAV_PATROL || def.behavior === BEHAV_BOUNCE) ? 1 : 0, vy: def.behavior === BEHAV_BOUNCE ? 1 : 0, grounded: false, facing: 1, moving: false };
  });
}

function advanceLevel() {
  if (state.roomIdx + 1 < RETRO_GAME.rooms.length) {
    loadRoom(state.roomIdx + 1);
  } else {
    state.mode = 3;
    selectMusic(RETRO_GAME.victory.music);
  }
}

function tileFlagsAt(px, py) {
  const room = activeRoom(state.roomIdx);
  const rw = room.w || 32, rh = room.h || 30;
  const tx = Math.floor(px / 8), ty = Math.floor(py / 8);
  if (tx < 0 || tx >= rw || ty < 0 || ty >= rh) return COLL_SOLID;
  return room.coll[ty * rw + tx] || 0;
}


// The title's choices. Games without @Rpg do not ship rpg.js, so they read them from @Menu alone.
function titleMenuItems() {
  if (typeof rpgTitleItems === "function") return rpgTitleItems();
  return (RETRO_GAME.menu && Array.isArray(RETRO_GAME.menu.items)) ? RETRO_GAME.menu.items : [];
}

function tick() {
  const pressed = taps;
  taps = {};

  if (powerOffFlash > 0) powerOffFlash--;
  if (!consolePowerOn || !cartInserted || cartAnimating) return;
  if (cartGlitch) { state.frame++; return; }

  if (state.mode !== 1) {
    state.frame++;
    stepMusic();
    if (rpg.active && rpgTickScreen(pressed)) return;
    const isCrtIntro = state.mode === 0 && RETRO_GAME.menu && RETRO_GAME.menu.intro === "crt_slam";
    const titleItems = state.mode === 0 ? titleMenuItems() : [];
    const menuItems = titleItems.length ? titleItems : null;
    if (isCrtIntro) {
      state.titleTick++;
      if (state.titleTick === 46) {
        state.titleSparks = Array.from({ length: 14 }, (_, idx) => {
          const ang = (Math.PI * 2 * idx) / 14;
          const spd = 1.1 + (idx % 3) * 0.55;
          return { x: 0, y: 0, vx: Math.cos(ang) * spd, vy: Math.sin(ang) * spd, life: 24, color: (idx & 1) ? "#ffcd75" : "#73eff7" };
        });
        if (RETRO_GAME.menu && RETRO_GAME.menu.introVoice) playRetroVoice(RETRO_GAME.menu.introVoice);
        else if (typeof rpgPlayBeep === "function") rpgPlayBeep(110, 0.14, "sawtooth", 0.08);
      }
      for (let i = state.titleSparks.length - 1; i >= 0; i--) {
        const sp = state.titleSparks[i];
        sp.x += sp.vx; sp.y += sp.vy; sp.vy += 0.04;
        if (--sp.life <= 0) state.titleSparks.splice(i, 1);
      }
      if (state.titleTick < 88 && (pressed.start || pressed.a)) {
        state.titleTick = 92;
        return;
      }
      if (state.titleTick < 88) return;
    }
    if (menuItems && menuItems.length > 1) {
      if (pressed.up || pressed.left) {
        state.titleCursor = (state.titleCursor + menuItems.length - 1) % menuItems.length;
        if (typeof rpgPlayBeep === "function") rpgPlayBeep(540, 0.04, "square", 0.05);
      }
      if (pressed.down || pressed.right) {
        state.titleCursor = (state.titleCursor + 1) % menuItems.length;
        if (typeof rpgPlayBeep === "function") rpgPlayBeep(540, 0.04, "square", 0.05);
      }
    }
    if (pressed.start || pressed.a) {
      if (!audioCtx) try { audioCtx = new (window.AudioContext || window.webkitAudioContext)(); } catch (_) {}
      const picked = menuItems ? menuItems[state.titleCursor % menuItems.length] : null;
      if (picked && String(picked.target).toLowerCase() === "load") {
        if (rpg.active && rpgHasSave()) { rpgOpenSaves(); return; }
        if (typeof rpgPlayBeep === "function") rpgPlayBeep(170, 0.08, "sawtooth", 0.06);
        return;
      }
      state.paused = false;
      state.score = 0;
      state.hp = (RETRO_GAME.actors[0] && RETRO_GAME.actors[0].hp) || 3;
      const plus = !!picked && picked.target === "new_game_plus";
      if (rpg.active && !(plus && rpgStartPlus())) rpgInit();
      // A new game+ tells the same opening as the first item
      const opening = plus ? RETRO_GAME.menu.items[0].target : (picked && picked.target);
      if (rpg.active && RETRO_GAME.rpg.cutscenes && RETRO_GAME.rpg.cutscenes[opening]) {
        state.mode = 1;
        rpgStartCutscene(opening);
        return;
      }
      loadRoom(0);
      if (rpg.active) {
        rpgRefreshRoomActors();
        const r0 = activeRoom(0);
        const m0 = RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[r0.name];
        if (m0 && m0.label) { state.bannerText = m0.label; state.bannerTimer = 110; }
      }
    }
    return;
  }

  if (pressed.select) {
    state.paused = !state.paused;
    playPauseChime(state.paused);
    return;
  }
  if (state.paused) return;

  if (rpg.active) {
    rpgTick(pressed);
    return;
  }

  state.frame++;
  stepMusic();
  if (state.invuln > 0) state.invuln--;
  if (state.shake > 0) state.shake--;
  if (state.bannerTimer > 0) state.bannerTimer--;
  if (state.score > hiScore) {
    hiScore = state.score;
    try { localStorage.setItem(hiKey, String(hiScore)); } catch (_) {}
  }
  for (let p = state.particles.length - 1; p >= 0; p--) {
    const pt = state.particles[p];
    pt.x += pt.vx; pt.y += pt.vy; pt.vy += 0.08;
    if (--pt.life <= 0) state.particles.splice(p, 1);
  }
  for (let p = state.popups.length - 1; p >= 0; p--) {
    const pop = state.popups[p];
    pop.y -= 0.35;
    if (--pop.life <= 0) state.popups.splice(p, 1);
  }

  for (let i = 0; i < state.entities.length; i++) {
    const ent = state.entities[i];
    if (!ent.active) continue;
    const def = RETRO_GAME.actors[ent.def];
    if (def.behavior === BEHAV_PLATFORMER) {
      ent.moving = false;
      if (state.keys.left && ent.x > def.speed) {
        ent.facing = -1; ent.moving = true;
        const cand = ent.x - def.speed;
        if (!(tileFlagsAt(cand, ent.y + 2) & COLL_SOLID) && !(tileFlagsAt(cand, ent.y + def.h - 1) & COLL_SOLID)) ent.x = cand;
      }
      const roomPxW = (activeRoom(state.roomIdx).w || 32) * 8;
      if (state.keys.right && ent.x < roomPxW - 8 - def.speed) {
        ent.facing = 1; ent.moving = true;
        const cand = ent.x + def.speed;
        if (!(tileFlagsAt(cand + def.w, ent.y + 2) & COLL_SOLID) && !(tileFlagsAt(cand + def.w, ent.y + def.h - 1) & COLL_SOLID)) ent.x = cand;
      }
      if (pressed.a) state.jumpBuf = def.jumpBuffer || 5;
      else if (state.jumpBuf > 0) state.jumpBuf--;
      if (ent.grounded) state.coyote = def.coyoteTicks || 5;
      else if (state.coyote > 0) state.coyote--;

      if (state.jumpBuf > 0 && state.coyote > 0) {
        ent.vy = -(def.jump || 4);
        ent.grounded = false;
        state.coyote = 0;
        state.jumpBuf = 0;
        state.gravTick = 0;
        if (def.jumpSfx >= 0) playSfx(def.jumpSfx);
      }
      if (!state.keys.a && ent.vy < -1) ent.vy = -1;
      if (++state.gravTick >= (def.gravityInterval || 4)) {
        state.gravTick = 0;
        if (ent.vy < (def.maxFall || 4)) ent.vy += (def.gravity || 1);
      }
      const ny = ent.y + ent.vy;
      if (ent.vy >= 0) {
        const oldBot = ent.y + def.h, newBot = ny + def.h;
        const fl = tileFlagsAt(ent.x + 1, newBot), fr = tileFlagsAt(ent.x + def.w - 1, newBot);
        const hitSolid = (fl | fr) & COLL_SOLID;
        const hitOneWay = ((fl | fr) & COLL_ONE_WAY) && (oldBot <= Math.floor(newBot / 8) * 8);
        if (hitSolid || hitOneWay) {
          ent.y = (Math.floor(newBot / 8) * 8) - def.h; ent.vy = 0; ent.grounded = true;
        } else { ent.y = ny; ent.grounded = false; }
      } else {
        if (ny < 16 || (tileFlagsAt(ent.x + 1, ny) & COLL_SOLID) || (tileFlagsAt(ent.x + def.w - 1, ny) & COLL_SOLID)) ent.vy = 0;
        else ent.y = ny;
      }
    } else if (def.behavior === BEHAV_TOPDOWN) {
      if (state.keys.left) ent.x -= def.speed;
      if (state.keys.right) ent.x += def.speed;
      if (state.keys.up) ent.y -= def.speed;
      if (state.keys.down) ent.y += def.speed;
    } else if (def.behavior === BEHAV_PATROL) {
      if ((state.frame & 1) === 0) {
        const nextX = ent.x + ent.vx;
        const probeX = ent.vx > 0 ? nextX + def.w : nextX;
        const wall = tileFlagsAt(probeX, ent.y + 4) & (COLL_SOLID | COLL_HAZARD);
        const floorAhead = tileFlagsAt(probeX, ent.y + def.h + 1) & (COLL_SOLID | COLL_ONE_WAY);
        const roomMaxX = (activeRoom(state.roomIdx).w || 32) * 8 - 16;
        if (nextX <= 8 || nextX >= roomMaxX || wall || !floorAhead) ent.vx = -ent.vx;
        else ent.x = nextX;
      }
    } else if (def.behavior === BEHAV_BOUNCE) {
      if ((state.frame & 1) === 0) {
        const nextX = ent.x + ent.vx;
        const probeX = ent.vx > 0 ? nextX + def.w : nextX;
        const roomMaxX = (activeRoom(state.roomIdx).w || 32) * 8 - 24;
        if (nextX <= 16 || nextX >= roomMaxX || (tileFlagsAt(probeX, ent.y + 4) & COLL_SOLID)) ent.vx = -ent.vx;
        else ent.x = nextX;
      }
      if ((state.frame & 3) === 0) {
        const nextY = ent.y + ent.vy;
        if (nextY <= ent.baseY - 6 || nextY >= ent.baseY + 6) ent.vy = -ent.vy;
        else ent.y = nextY;
      }
    }
    if (tileFlagsAt(ent.x + 3, ent.y + 4) & COLL_HAZARD) runHazardRules(ent);
    for (let j = 0; j < state.entities.length; j++) {
      if (i === j) continue;
      const other = state.entities[j];
      if (!other.active) continue;
      const odef = RETRO_GAME.actors[other.def];
      if (ent.x < other.x + odef.w && ent.x + def.w > other.x && ent.y < other.y + odef.h && ent.y + def.h > other.y) {
        let stomped = false;
        if (ent.vy > 0 && ent.y < other.y) stomped = runStompRules(ent, other);
        if (!stomped) runActorRules(ent, other);
      }
    }
  }
  if (state.hp <= 0) { state.mode = 2; selectMusic(RETRO_GAME.gameover.music); }
}

function drawTile(pixels, dx, dy, pal, flipX) {
  const step = activeChipset.tileStep || (activeChipset.chunkyPixels ? 2 : 1);
  for (let y = 0; y < 8; y++) {
    for (let x = 0; x < 8; x += step) {
      const sx = flipX ? (7 - x) : x;
      const idx = pixels[y * 8 + sx];
      if (idx && pal[idx]) {
        ctx.fillStyle = pal[idx];
        ctx.fillRect(dx + x, dy + y, step, 1);
      }
    }
  }
}

function drawRgbSprite(ov, dx, dy, flipX) {
  const step = activeChipset.chunkyPixels ? 2 : 1;
  for (let y = 0; y < ov.h; y++) {
    for (let x = 0; x < ov.w; x += step) {
      const sx = flipX ? (ov.w - 1 - x) : x;
      const hex = ov.px[y * ov.w + sx];
      if (hex) {
        ctx.fillStyle = hex;
        ctx.fillRect(dx + x, dy + y, step, 1);
      }
    }
  }
}

function drawActorSprite(def, dx, dy, pal, ent) {
  const frames = def.animFrames || [def.spriteName];
  const tiles = def.animTiles || [def.spriteTile];
  let fi = frames.length > 1 ? ((state.frame >> 3) % frames.length) : 0;
  let flipX = false;
  let bobY = 0;
  const hook = rpg.active && ent ? rpgActorHook(def) : null;
  const idle = hook && hook.idle;
  if (ent && (def.behavior === BEHAV_PLATFORMER || def.behavior === BEHAV_TOPDOWN)) {
    flipX = ent.facing < 0;
    if (def.behavior === BEHAV_PLATFORMER && !ent.grounded && frames.length > 1) fi = 1;
    else if (!ent.moving) fi = 0;
    else if (def.behavior === BEHAV_TOPDOWN && (state.frame & 8)) bobY = -1;
  } else if (rpg.active && ent) {
    // Subtle idle life, set by an actor's idle: pickups float, things stand still, people breathe
    if (idle === "float") {
      bobY = Math.round(Math.sin(state.frame * 0.1 + ent.x) * 1.5);
    } else if (def.behavior === 0 && idle !== "still") {
      bobY = ((state.frame + Math.floor(ent.x)) & 32) ? -1 : 0;
    }
  }
  const fname = frames[fi] || def.spriteName;
  const ovs = RETRO_GAME.spriteOverrides || {};
  const exactOv = ovs[fname + "/" + activeChipset.id];
  const familyOv = activeChipset.is16Bit ? ovs[fname + "/16bit"] : null;
  const baseOv = ovs[fname];
  const ov = exactOv || familyOv || baseOv;
  if (rpg.active && ent) {
    if (idle === "glow" || (!idle && hook && hook.warpRoom != null)) {
      // Pulsing doorway / portal aura so warps stand out clearly
      const pulse = 0.25 + 0.22 * Math.sin(state.frame * 0.12);
      ctx.fillStyle = "rgba(78, 242, 255, " + pulse.toFixed(2) + ")";
      ctx.fillRect(dx - 1, dy - 1, 10, 10);
    } else if (def.behavior === BEHAV_TOPDOWN || def.behavior === 0) {
      // Crisp ground shadow sized to 8x8 or 16x16 sprite
      const sw = (ov && ov.w >= 16) ? 10 : 6;
      const sx = (ov && ov.w >= 16) ? dx - 1 : dx + 1;
      ctx.fillStyle = "rgba(0, 0, 0, 0.36)";
      ctx.fillRect(sx, dy + 6, sw, 2);
    }
  }
  if (ov) {
    const ox = ov.w > 8 ? dx - Math.floor((ov.w - 8) / 2) : dx;
    const oy = ov.h > 8 ? dy - (ov.h - 8) + bobY : dy + bobY;
    drawRgbSprite(ov, ox, oy, flipX);
    if (idle === "float" && (state.frame & 16)) {
      ctx.fillStyle = "#ffe46b";
      ctx.fillRect(dx + 6, dy - 2 + bobY, 2, 2);
    }
  } else {
    drawTile(RETRO_GAME.sprTiles[tiles[fi] || def.spriteTile] || RETRO_GAME.sprTiles[1], dx, dy + bobY, pal, flipX);
    if (idle === "float" && (state.frame & 16)) {
      ctx.fillStyle = "#ffe46b";
      ctx.fillRect(dx + 6, dy - 2 + bobY, 2, 2);
    }
  }
}

function drawParallaxBackdrop(vw, vh, scrollX, cols) {
  // 16-bit atmospheric cavern gradient + two scrolling depth layers
  if (activeChipset.id === "amiga") {
    // Classic Amiga OCS Copper-bar horizontal color bands
    const bands = ["#0c0c24", "#12183a", "#1a2452", "#24346c", "#1c2a5a", "#141c3c", "#0e1226"];
    const bh = Math.ceil((vh - 14) / bands.length);
    bands.forEach((hex, idx) => {
      ctx.fillStyle = hex;
      ctx.fillRect(0, 14 + idx * bh, vw, bh);
    });
  } else {
    const grad = ctx.createLinearGradient(0, 14, 0, vh);
    if (activeChipset.id === "snes") {
      grad.addColorStop(0, "#120c2c");
      grad.addColorStop(0.55, "#1a234e");
      grad.addColorStop(1, "#0d1022");
    } else if (activeChipset.id === "neogeo") {
      grad.addColorStop(0, "#180828");
      grad.addColorStop(0.55, "#2d1454");
      grad.addColorStop(1, "#12081c");
    } else if (activeChipset.id === "gba") {
      grad.addColorStop(0, "#152344");
      grad.addColorStop(0.6, "#1f3564");
      grad.addColorStop(1, "#12182c");
    } else {
      grad.addColorStop(0, "#090e22");
      grad.addColorStop(0.55, "#162448");
      grad.addColorStop(1, "#0b0f1c");
    }
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, vw, vh);
  }

  // Far layer: stalactite ridge silhouettes (0.2x scroll)
  const farOff = Math.floor(scrollX * 0.2) % 32;
  ctx.fillStyle = "rgba(10, 14, 34, 0.55)";
  for (let x = -farOff - 32; x < vw + 32; x += 32) {
    ctx.beginPath();
    ctx.moveTo(x, 14);
    ctx.lineTo(x + 12, 44 + ((x * 7) & 15));
    ctx.lineTo(x + 26, 14);
    ctx.fill();
  }

  // Mid layer: distant cavern pillars & twinkling crystal dust (0.45x scroll)
  const midOff = Math.floor(scrollX * 0.45) % 48;
  ctx.fillStyle = "rgba(42, 68, 128, 0.26)";
  for (let x = -midOff - 48; x < vw + 48; x += 48) {
    ctx.fillRect(x + 14, 14, 10, vh);
    ctx.fillStyle = cols.p0[3] || "#73eff7";
    ctx.globalAlpha = 0.22 + 0.14 * Math.sin(state.frame * 0.06 + x);
    ctx.fillRect(x + 18, 42 + ((x * 3) & 31), 2, 2);
    ctx.fillRect(x + 34, 78 + ((x * 5) & 31), 1, 1);
    ctx.globalAlpha = 1;
    ctx.fillStyle = "rgba(42, 68, 128, 0.26)";
  }
}

function drawDisplayOverlay(vw, vh) {
  if (windowAutoPaused && consolePowerOn && cartInserted && !cartGlitch && !cartAnimating && !state.paused) {
    ctx.fillStyle = "rgba(6, 10, 20, 0.52)";
    ctx.fillRect(0, 0, vw, vh);
    ctx.fillStyle = "#ffd166";
    ctx.font = vw < 200 ? "bold 9px monospace" : "bold 12px monospace";
    ctx.textAlign = "center";
    ctx.fillText("PAUSED", vw / 2, Math.floor(vh * 0.48));
    ctx.fillStyle = "#cbd5e1";
    ctx.font = vw < 200 ? "6px monospace" : "8px monospace";
    ctx.fillText("CLICK WINDOW TO RESUME", vw / 2, Math.floor(vh * 0.59));
  }
  if (activeChipset.id === "gb") {
    // Authentic 1989 DMG LCD: every pixel on screen quantizes strictly to the 4 olive-green shades
    quantizeCanvasToDmg(vw, vh);
  }
  if (crtEnabled) {
    if (activeChipset.id === "gb") {
      // Authentic 1989 DMG olive LCD dot-matrix pixel grid
      ctx.fillStyle = "rgba(15, 56, 15, 0.14)";
      for (let y = 0; y < vh; y += 2) ctx.fillRect(0, y, vw, 1);
      for (let x = 0; x < vw; x += 2) ctx.fillRect(x, 0, 1, vh);
    } else if (activeChipset.id === "gbc" || activeChipset.id === "gba" || activeChipset.id === "gg") {
      // Subtle handheld LCD sub-pixel grid
      ctx.fillStyle = "rgba(0, 0, 0, 0.08)";
      for (let y = 0; y < vh; y += 2) ctx.fillRect(0, y, vw, 1);
    } else {
      // Subtle CRT scanlines for home consoles & 8-bit computers
      ctx.fillStyle = "rgba(0, 0, 0, 0.13)";
      for (let y = 1; y < vh; y += 2) ctx.fillRect(0, y, vw, 1);
    }
  }
  if (activeChipset.borderColor) {
    ctx.strokeStyle = activeChipset.borderColor;
    ctx.lineWidth = 6;
    ctx.strokeRect(3, 3, vw - 6, vh - 6);
  }
}

function render() {
  const cols = resolveColors();
  const vw = activeChipset.width, vh = activeChipset.height;
  if (!consolePowerOn) {
    ctx.fillStyle = "#04050a";
    ctx.fillRect(0, 0, vw, vh);
    if (powerOffFlash > 0) {
      const r = Math.max(1, Math.floor((powerOffFlash / 12) * 18));
      ctx.fillStyle = "#ffffff";
      ctx.fillRect(Math.floor(vw / 2) - r, Math.floor(vh / 2) - 1, r * 2, 2);
    } else {
      ctx.fillStyle = "rgba(142, 160, 196, 0.42)";
      ctx.font = vw < 200 ? "6px monospace" : "8px monospace";
      ctx.textAlign = "center";
      ctx.fillText(cartInserted ? "POWER OFF — FLIP POWER SWITCH" : "INSERT CARTRIDGE & POWER ON", vw / 2, Math.floor(vh * 0.52));
    }
    drawDisplayOverlay(vw, vh);
    return;
  }
  if (!cartInserted) {
    ctx.fillStyle = "#090c18";
    ctx.fillRect(0, 0, vw, vh);
    ctx.fillStyle = "#ffcd75";
    ctx.font = vw < 200 ? "bold 7px monospace" : "bold 9px monospace";
    ctx.textAlign = "center";
    ctx.fillText("NO CARTRIDGE DETECTED", vw / 2, Math.floor(vh * 0.46));
    ctx.fillStyle = "#73eff7";
    ctx.font = vw < 200 ? "6px monospace" : "8px monospace";
    ctx.fillText("INSERT GAME PAK ABOVE", vw / 2, Math.floor(vh * 0.58));
    drawDisplayOverlay(vw, vh);
    return;
  }
  if (cartAnimating) {
    ctx.fillStyle = "#04050a";
    ctx.fillRect(0, 0, vw, vh);
    drawDisplayOverlay(vw, vh);
    return;
  }
  if (cartGlitch) {
    // Sketchy cartridge contacts: classic garbled tiles & blinking color bars!
    ctx.fillStyle = (state.frame & 8) ? "#160a24" : "#0b1a14";
    ctx.fillRect(0, 0, vw, vh);
    const gCols = [cols.p0[1], cols.p0[2], cols.p0[3], cols.p1[2], cols.p1[3], "#ffffff"];
    for (let i = 0; i < 42; i++) {
      const gx = ((i * 37 + state.frame * 5) % vw);
      const gy = ((i * 23 + (state.frame >> 1) * 7) % vh);
      ctx.fillStyle = gCols[(i + (state.frame >> 2)) % gCols.length];
      ctx.fillRect(gx & ~7, gy & ~7, 8 + ((i & 3) * 8), 8);
    }
    ctx.fillStyle = "rgba(8, 10, 22, 0.86)";
    ctx.fillRect(8, Math.floor(vh * 0.30), vw - 16, 36);
    ctx.strokeStyle = "#ffcd75";
    ctx.strokeRect(8.5, Math.floor(vh * 0.30) + 0.5, vw - 17, 35);
    ctx.fillStyle = "#ff595e";
    ctx.font = vw < 200 ? "bold 7px monospace" : "bold 9px monospace";
    ctx.textAlign = "center";
    ctx.fillText("GARBLED CONTACTS!", vw / 2, Math.floor(vh * 0.30) + 15);
    ctx.fillStyle = "#73eff7";
    ctx.font = vw < 200 ? "6px monospace" : "8px monospace";
    ctx.fillText("BLOW ON CARTRIDGE TO FIX", vw / 2, Math.floor(vh * 0.30) + 28);
    drawDisplayOverlay(vw, vh);
    return;
  }
  const hasParallax = activeChipset.target && activeChipset.target.parallax === "true";
  const playerForBg = state.entities.find(e => e.active && (RETRO_GAME.actors[e.def].behavior === BEHAV_PLATFORMER || RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN));
  if (hasParallax) {
    drawParallaxBackdrop(vw, vh, playerForBg ? playerForBg.x : state.frame * 0.5, cols);
  } else {
    ctx.fillStyle = cols.bg;
    ctx.fillRect(0, 0, vw, vh);
  }

  if (state.mode !== 1) {
    if (rpg.active && rpgRenderScreen(cols, vw, vh)) { drawDisplayOverlay(vw, vh); return; }
    const scr = state.mode === 2 ? RETRO_GAME.gameover : (state.mode === 3 ? RETRO_GAME.victory : RETRO_GAME.menu);
    const compactTitle = vw < 200;
    if (state.mode === 0 && scr.intro === "crt_slam") {
      const t = state.titleTick || 0;
      const cx = Math.floor(vw / 2), cy = Math.floor(vh / 2);
      // Phase 1: CRT TV Power-On Flash & Thin Line Opening (frames 0..28)
      if (t < 28) {
        ctx.fillStyle = "#04050a";
        ctx.fillRect(0, 0, vw, vh);
        if (t < 8) {
          const r = 1 + Math.floor(t * 0.4);
          ctx.fillStyle = "#ffffff";
          ctx.fillRect(cx - r, cy - 1, r * 2, 2);
        } else if (t < 18) {
          const p = (t - 8) / 10;
          const bw = Math.max(4, Math.floor(vw * p));
          ctx.fillStyle = "rgba(115, 239, 247, 0.35)";
          ctx.fillRect(cx - Math.floor(bw / 2), cy - 3, bw, 6);
          ctx.fillStyle = "#ffffff";
          ctx.fillRect(cx - Math.floor(bw / 2), cy - 1, bw, 2);
        } else {
          const p = (t - 18) / 10;
          const oh = Math.max(2, Math.floor(vh * p));
          ctx.fillStyle = "#120c28";
          ctx.fillRect(0, cy - Math.floor(oh / 2), vw, oh);
          ctx.fillStyle = "rgba(255, 255, 255, " + (1 - p * 0.85).toFixed(2) + ")";
          ctx.fillRect(0, cy - Math.floor(oh / 2), vw, oh);
        }
        drawDisplayOverlay(vw, vh);
        return;
      }

      // 90s Neon Retro Horizon Backdrop
      const bgGrad = ctx.createLinearGradient(0, 0, 0, vh);
      bgGrad.addColorStop(0, "#0b0820");
      bgGrad.addColorStop(0.55, "#1b1442");
      bgGrad.addColorStop(1, "#090b16");
      ctx.fillStyle = bgGrad;
      ctx.fillRect(0, 0, vw, vh);
      // Subtle horizon synth grid
      ctx.strokeStyle = "rgba(78, 242, 255, 0.14)";
      ctx.lineWidth = 1;
      for (let gy = Math.floor(vh * 0.62); gy < vh; gy += 9) {
        ctx.beginPath(); ctx.moveTo(0, gy); ctx.lineTo(vw, gy); ctx.stroke();
      }
      // Brief post-flash bloom
      if (t < 36) {
        ctx.fillStyle = "rgba(255, 255, 255, " + ((36 - t) / 14).toFixed(2) + ")";
        ctx.fillRect(0, 0, vw, vh);
      }

      const shake = (t >= 46 && t < 56) ? (((t & 1) ? 2 : -2)) : 0;
      const logoY = Math.floor(vh * 0.30) + shake;

      // Phase 2: Stylized Title Slamming Forward (frames 28..46)
      const slamP = Math.min(1, Math.max(0, (t - 28) / 18));
      const easeIn = slamP * slamP * slamP;
      const scale = 2.6 - 1.6 * easeIn;
      ctx.save();
      ctx.translate(cx + shake, logoY);
      ctx.scale(scale, scale);
      ctx.font = compactTitle ? "900 16px monospace" : "900 24px monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      // 3D Extruded Rock Shadow
      ctx.fillStyle = "#0a0618";
      ctx.fillText(scr.title, 2, 3);
      ctx.fillStyle = "#e84393";
      ctx.fillText(scr.title, 1, 2);
      // Stylized Neon-Gold Gradient Fill + Crisp Rim
      const lg = ctx.createLinearGradient(0, -10, 0, 10);
      lg.addColorStop(0, "#fff8d6");
      lg.addColorStop(0.45, "#ffd166");
      lg.addColorStop(1, "#ff6b35");
      ctx.fillStyle = lg;
      ctx.fillText(scr.title, 0, 0);
      ctx.lineWidth = 0.8;
      ctx.strokeStyle = "#4ef2ff";
      ctx.strokeText(scr.title, 0, 0);
      ctx.restore();
      ctx.textBaseline = "alphabetic";

      // Impact Sparks
      for (const sp of state.titleSparks) {
        ctx.fillStyle = sp.color;
        ctx.fillRect(cx + Math.floor(sp.x), logoY + Math.floor(sp.y), 2, 2);
      }

      // Phase 3: Subtitle Words Popping in Drop-Like Style (frames 54..90)
      if (t >= 52 && scr.subtitle) {
        const words = scr.subtitle.split(" ");
        const subY = Math.floor(vh * 0.49);
        ctx.font = compactTitle ? "bold 7px monospace" : "bold 10px monospace";
        const charW = compactTitle ? 4.8 : 6.6;
        const fullW = scr.subtitle.length * charW;
        let curX = Math.floor(cx - fullW / 2);
        ctx.textAlign = "left";
        words.forEach((word, wi) => {
          const wt = t - (54 + wi * 10);
          if (wt >= 0) {
            const wp = Math.min(1, wt / 12);
            const drop = wp < 0.7
              ? (1 - (wp / 0.7) * (wp / 0.7)) * -22
              : -Math.sin(((wp - 0.7) / 0.3) * Math.PI) * 4;
            ctx.fillStyle = "#0b0820";
            ctx.fillText(word, curX + 1, Math.floor(subY + drop) + 1);
            ctx.fillStyle = (wi % 2 === 0) ? "#4ef2ff" : "#ffd166";
            ctx.fillText(word, curX, Math.floor(subY + drop));
          }
          curX += (word.length + 1) * charW;
        });
      }

      // Phase 4: Character Cameos + Selectable START / LOAD Menu (frames 88+)
      if (t >= 88) {
        const sprY = Math.floor(vh * 0.54);
        if (RETRO_GAME.actors[0]) drawActorSprite(RETRO_GAME.actors[0], cx - (compactTitle ? 44 : 62), sprY, (cols.sprSlots && cols.sprSlots[RETRO_GAME.actors[0].palSlot & 3]) || cols.p0);
        if (RETRO_GAME.actors[2]) drawActorSprite(RETRO_GAME.actors[2], cx + (compactTitle ? 36 : 54), sprY, (cols.sprSlots && cols.sprSlots[RETRO_GAME.actors[2].palSlot & 3]) || cols.p1);
        const titleItems = titleMenuItems();
        const items = titleItems.length ? titleItems : [{ label: "START", target: "start" }];
        const hasSave = (typeof rpgHasSave === "function") && rpgHasSave();
        const boxW = compactTitle ? 96 : 122;
        const boxH = items.length * (compactTitle ? 12 : 14) + 10;
        const bx = cx - Math.floor(boxW / 2);
        const by = Math.floor(vh * 0.65);
        ctx.fillStyle = "rgba(10, 14, 34, 0.90)";
        ctx.fillRect(bx, by, boxW, boxH);
        ctx.strokeStyle = "#4ef2ff";
        ctx.lineWidth = 1.2;
        ctx.strokeRect(bx + 1, by + 1, boxW - 2, boxH - 2);
        ctx.font = compactTitle ? "bold 7px monospace" : "bold 9px monospace";
        ctx.textAlign = "left";
        items.forEach((it, i) => {
          const isLoad = String(it.target).toLowerCase() === "load";
          const sel = i === (state.titleCursor % items.length);
          const lbl = isLoad && !hasSave ? (it.label + (compactTitle ? " -" : " (NONE)")) : it.label;
          ctx.fillStyle = isLoad && !hasSave ? "#64748b" : (sel ? "#ffd166" : "#edf2ff");
          ctx.fillText((sel ? "▶ " : "  ") + lbl, bx + 10, by + (compactTitle ? 12 : 14) + i * (compactTitle ? 12 : 14));
        });
      }
      drawDisplayOverlay(vw, vh);
      return;
    }
    ctx.strokeStyle = cols.p0[2];
    ctx.lineWidth = 2;
    ctx.strokeRect(8, 10, vw - 16, vh - 20);
    ctx.fillStyle = cols.p0[3];
    ctx.font = compactTitle ? "bold 8px monospace" : "bold 11px monospace";
    ctx.textAlign = "center";
    const maxTitleChars = compactTitle ? 20 : 28;
    ctx.fillText(scr.title.slice(0, maxTitleChars), vw / 2, Math.floor(vh * 0.34));
    ctx.fillStyle = cols.p1[3];
    ctx.font = compactTitle ? "6px monospace" : "9px monospace";
    const maxSubChars = compactTitle ? 24 : 34;
    ctx.fillText(scr.subtitle.slice(0, maxSubChars), vw / 2, Math.floor(vh * 0.58));
    if (rpg.active) {
      // Nobody keeps score in an RPG
    } else if (state.mode === 2 || state.mode === 3) {
      ctx.fillStyle = cols.p0[3];
      ctx.fillText("SCORE:" + String(state.score).padStart(5, "0") + " HI:" + String(hiScore).padStart(5, "0"), vw / 2, Math.floor(vh * 0.74));
    } else if (hiScore > 0) {
      ctx.fillStyle = cols.p0[3];
      ctx.font = compactTitle ? "6px monospace" : "9px monospace";
      ctx.fillText("HIGH SCORE: " + String(hiScore).padStart(5, "0"), vw / 2, Math.floor(vh * 0.74));
    }
    if (RETRO_GAME.actors[0]) drawActorSprite(RETRO_GAME.actors[0], Math.floor(vw / 2) - 12, Math.floor(vh * 0.42), cols.p0);
    if (RETRO_GAME.actors[1]) drawActorSprite(RETRO_GAME.actors[1], Math.floor(vw / 2) + 4, Math.floor(vh * 0.42), cols.p1);
    drawDisplayOverlay(vw, vh);
    return;
  }

  if (rpg.active && rpg.mode === "adventure" && rpg.adventure) {
    rpgRenderAdventure(cols, vw, vh);
    drawDisplayOverlay(vw, vh);
    return;
  }

  if (rpg.active && rpg.mode === "cutscene" && rpg.cutscene) {
    rpgRenderCutscene(cols, vw, vh);
    drawDisplayOverlay(vw, vh);
    return;
  }

  if (rpg.active && rpg.mode === "credits" && rpg.credits) {
    rpgRenderCredits(cols, vw, vh);
    drawDisplayOverlay(vw, vh);
    return;
  }

  if (rpg.active && rpg.mode === "battle" && rpg.battle) {
    rpgRenderBattle(cols, vw, vh);
    drawDisplayOverlay(vw, vh);
    return;
  }

  const room = activeRoom(state.roomIdx);
  const rw = room.w || 32, rh = room.h || 30, roomPxW = rw * 8, roomPxH = rh * 8;
  // Follow player camera on narrower viewports (e.g. Game Boy 160x144, GBA 240x160),
  // or center smaller rooms with framed cavern pillars on wider consoles (e.g. Genesis 320x224).
  let camX = 0, camY = 0;
  const padX = vw > roomPxW ? Math.floor((vw - roomPxW) / 2) : 0;
  const padY = rpg.active ? (vh - 14 > roomPxH ? 14 + Math.floor((vh - 14 - roomPxH) / 2) : 14) : 0;
  const player = playerForBg;
  if (vw < roomPxW && player) camX = Math.max(0, Math.min(roomPxW - vw, Math.floor(player.x - vw / 2)));
  if (rpg.active) {
    if (vh - 14 < roomPxH && player) camY = Math.max(0, Math.min(roomPxH - (vh - 14), Math.floor(player.y - (vh - 14) / 2)));
  } else if (vh < 240) {
    camY = Math.max(0, 224 - vh);
  }

  if (!rpg.active && padX > 0 && RETRO_GAME.bgTiles[1]) {
    for (let y = 16; y < vh; y += 8) {
      for (let x = 0; x < padX; x += 8) {
        drawTile(RETRO_GAME.bgTiles[1], x, y, cols.p0);
        drawTile(RETRO_GAME.bgTiles[1], vw - padX + x, y, cols.p0);
      }
    }
  }

  for (let ty = 0; ty < rh; ty++) {
    for (let tx = 0; tx < rw; tx++) {
      const tid = room.nt[ty * rw + tx];
      if (tid > 0 && tid < RETRO_GAME.bgTiles.length) {
        const dx = tx * 8 - camX + padX, dy = ty * 8 - camY + padY;
        if (dx < -8 || dx > vw || dy < -8 || dy > vh) continue;
        const tname = RETRO_GAME.tileNames && RETRO_GAME.tileNames[String(tid)];
        const tovs = RETRO_GAME.tileOverrides || {};
        const tov = tname ? (tovs[tname + "/" + activeChipset.id] || (activeChipset.is16Bit ? tovs[tname + "/16bit"] : null)) : null;
        const isWater = (room.coll[ty * rw + tx] & 0x20) !== 0;
        if (tov) {
          drawRgbSprite(tov, dx, dy, isWater && ((state.frame >> 5) & 1) === 1);
        } else {
          const tpal = room.tilePal ? room.tilePal[ty * rw + tx] : ((room.coll[ty * rw + tx] & COLL_HAZARD) ? 1 : 0);
          const pal = (cols.slots && cols.slots[tpal & 3]) || (tpal === 1 ? cols.p1 : cols.p0);
          drawTile(RETRO_GAME.bgTiles[tid], dx, dy, pal, isWater && ((state.frame >> 5) & 1) === 1);
        }
        // Subtle 16-bit top bevel highlight on solid blocks
        if (activeChipset.is16Bit && !tov && (room.coll[ty * rw + tx] & COLL_SOLID)) {
          ctx.fillStyle = "rgba(255,255,255,0.22)";
          ctx.fillRect(dx, dy, 8, 1);
          ctx.fillStyle = "rgba(0,0,0,0.28)";
          ctx.fillRect(dx, dy + 7, 8, 1);
        }
      }
    }
  }
  const shakeX = state.shake > 0 ? ((state.shake & 1) ? 2 : -2) : 0;
  const shakeY = state.shake > 0 ? ((state.shake & 2) ? 1 : -1) : 0;
  for (const ent of state.entities) {
    if (!ent.active) continue;
    const def = RETRO_GAME.actors[ent.def];
    if (def.behavior === BEHAV_PLATFORMER && (state.invuln & 4)) continue;
    const pal = (cols.sprSlots && cols.sprSlots[def.palSlot & 3]) || (def.palSlot === 1 ? cols.p1 : cols.p0);
    drawActorSprite(def, Math.floor(ent.x) - camX + padX + shakeX, Math.floor(ent.y) - camY + padY + shakeY, pal, ent);
  }
  for (const pt of state.particles) {
    ctx.fillStyle = pt.color;
    ctx.fillRect(Math.floor(pt.x) - camX + padX, Math.floor(pt.y) - camY + padY, 2, 2);
  }
  ctx.font = "bold 7px monospace";
  ctx.textAlign = "center";
  for (const pop of state.popups) {
    ctx.fillStyle = pop.color;
    ctx.fillText(pop.text, Math.floor(pop.x) - camX + padX + 4, Math.floor(pop.y) - camY + padY);
  }

  if (rpg.active) {
    // Subtle ambient world life (fireflies outdoors, neon data-bits in sky-world, dust motes indoors)
    const rname = (room && room.name) || "";
    const isSky = rname.includes("frontier") || rname.includes("tower");
    const isOutdoor = rname.includes("overworld") || rname.includes("woods");
    const moteCount = isSky ? 12 : (isOutdoor ? 8 : 4);
    for (let m = 0; m < moteCount; m++) {
      const mx = Math.floor((m * 59 + state.frame * (isSky ? 0.35 : 0.22) + Math.sin(state.frame * 0.03 + m) * 12) % vw);
      const my = 16 + Math.floor((m * 37 + (isSky ? -state.frame * 0.25 : Math.cos(state.frame * 0.025 + m) * 10) + vh * 4) % Math.max(20, vh - 20));
      const blink = ((state.frame + m * 11) & 32) ? 0.72 : 0.28;
      ctx.fillStyle = isSky ? ("rgba(78,242,255," + blink + ")") : (isOutdoor ? ("rgba(255,232,120," + blink + ")") : ("rgba(255,255,255," + (blink * 0.5) + ")"));
      ctx.fillRect(mx < 0 ? mx + vw : mx, my, isSky ? 2 : 1, 1);
    }
    rpgRenderExploreOverlay(cols, vw, vh, camX, camY, padX, padY);
    if (rpg.mode === "menu" && rpg.menu) rpgRenderMenu(cols, vw, vh);
    if (rpg.mode === "shop" && rpg.shop) rpgRenderShop(cols, vw, vh);
    if (state.bannerTimer > 0 && rpg.mode === "explore") {
      ctx.save();
      ctx.globalAlpha = Math.min(1, state.bannerTimer / 20);
      rpgDrawBox(Math.floor(vw * 0.14), 20, Math.floor(vw * 0.72), 16, cols.p0[3]);
      ctx.fillStyle = cols.p1[3];
      ctx.font = "bold 8px monospace";
      ctx.textAlign = "center";
      ctx.fillText(state.bannerText, vw / 2, 31);
      ctx.restore();
    }
    if (state.paused) {
      ctx.fillStyle = "rgba(6, 10, 20, 0.68)";
      ctx.fillRect(0, 14, vw, vh - 14);
      ctx.fillStyle = cols.p0[3];
      ctx.font = "bold 13px monospace";
      ctx.textAlign = "center";
      ctx.fillText("PAUSED", vw / 2, Math.floor(vh * 0.48));
      ctx.fillStyle = cols.p1[3];
      ctx.font = vw < 200 ? "7px monospace" : "9px monospace";
      ctx.fillText("SELECT / P TO RESUME", vw / 2, Math.floor(vh * 0.60));
    }
    if (rpg.encFlash > 0) rpgDrawWipe(vw, vh);
    drawDisplayOverlay(vw, vh);
    return;
  }

  // HUD bar (compact on Game Boy / @Hud/<name>/<chipset>)
  ctx.fillStyle = "rgba(0,0,0,0.65)";
  ctx.fillRect(0, 0, vw, 14);
  ctx.fillStyle = cols.p0[3];
  ctx.font = "9px monospace";
  ctx.textAlign = "left";
  ctx.fillText("HP:" + state.hp, 4, 10);
  if (!activeChipset.compactHud && vw >= 220) {
    ctx.textAlign = "center";
    ctx.fillText(state.paused ? "PAUSED" : ("LVL:" + (state.roomIdx + 1) + "/" + RETRO_GAME.rooms.length), vw / 2, 10);
  }
  ctx.textAlign = "right";
  ctx.fillText((activeChipset.compactHud ? "SC:" : "SCORE:") + String(state.score).padStart(activeChipset.compactHud ? 4 : 5, "0"), vw - 4, 10);

  if (state.bannerTimer > 0 && !state.paused) {
    ctx.save();
    ctx.globalAlpha = Math.min(1, state.bannerTimer / 20);
    ctx.fillStyle = "rgba(6, 10, 20, 0.78)";
    ctx.fillRect(Math.floor(vw * 0.16), 22, Math.floor(vw * 0.68), 16);
    ctx.strokeStyle = cols.p0[3];
    ctx.lineWidth = 1;
    ctx.strokeRect(Math.floor(vw * 0.16), 22, Math.floor(vw * 0.68), 16);
    ctx.fillStyle = cols.p1[3];
    ctx.font = "bold 8px monospace";
    ctx.textAlign = "center";
    ctx.fillText(state.bannerText, vw / 2, 33);
    ctx.restore();
  }

  if (state.paused) {
    ctx.fillStyle = "rgba(6, 10, 20, 0.62)";
    ctx.fillRect(0, 14, vw, vh - 14);
    ctx.fillStyle = cols.p0[3];
    ctx.font = "bold 13px monospace";
    ctx.textAlign = "center";
    ctx.fillText("PAUSED", vw / 2, Math.floor(vh * 0.48));
    ctx.fillStyle = cols.p1[3];
    ctx.font = "9px monospace";
    ctx.fillText("SELECT / P TO RESUME", vw / 2, Math.floor(vh * 0.60));
  }

  drawDisplayOverlay(vw, vh);
}

const ERA_THEMES = {
  atari2600: { bg: "#140c06", bgTop: "#2c190c", panel: "#1f140c", border: "#5c361a", accent: "#f29d38", shellBg: "repeating-linear-gradient(90deg, #3b200e 0 10px, #4a2812 10px 22px, #331b0c 22px 30px)", shellBorder: "#7a4722", stripe: "linear-gradient(90deg, #d96b1f, #f2b138)", led: "#ff7b24", btnBg: "#2a1a0e", btnAct: "#9c4314" },
  atari800:  { bg: "#18130d", bgTop: "#2f2519", panel: "#231c14", border: "#5c4a36", accent: "#e8b858", shellBg: "linear-gradient(180deg, #3a3025, #272018)", shellBorder: "#6e5a42", stripe: "linear-gradient(90deg, #c48428, #58d0c8)", led: "#ffb838", btnBg: "#33281d", btnAct: "#7c4b1a" },
  c64:       { bg: "#121024", bgTop: "#241f46", panel: "#1b1833", border: "#4a427a", accent: "#88a4ff", shellBg: "linear-gradient(180deg, #3a332e, #282320)", shellBorder: "#6c5eb5", stripe: "linear-gradient(90deg, #d64541 0 20%, #e67e22 20% 40%, #f1c40f 40% 60%, #2ecc71 60% 80%, #3498db 80% 100%)", led: "#ff3b30", btnBg: "#2a2548", btnAct: "#4a3f94" },
  zxspectrum:{ bg: "#090a0e", bgTop: "#151822", panel: "#11131b", border: "#2f3548", accent: "#00e5e5", shellBg: "linear-gradient(180deg, #16181f, #0d0e13)", shellBorder: "#3a4054", stripe: "linear-gradient(115deg, #e01b24 0 25%, #f6d32d 25% 50%, #2ec27e 50% 75%, #00d7d7 75% 100%)", led: "#00e5e5", btnBg: "#1b1e28", btnAct: "#8c187e" },
  nes:       { bg: "#111216", bgTop: "#23262e", panel: "#1a1c22", border: "#424652", accent: "#ff4d5a", shellBg: "linear-gradient(180deg, #2d3038, #1d1f26)", shellBorder: "#5b606e", stripe: "linear-gradient(90deg, #d62839, #ff4d5a)", led: "#ff2a3c", btnBg: "#262932", btnAct: "#a61c28" },
  amiga:     { bg: "#0d1220", bgTop: "#1a2540", panel: "#141d33", border: "#394d78", accent: "#77ccee", shellBg: "linear-gradient(180deg, #2b3242, #1c2230)", shellBorder: "#566b96", stripe: "linear-gradient(90deg, #ff5e5b, #ffbe0b, #3a86ff)", led: "#38d9a9", btnBg: "#1f2b46", btnAct: "#2c5ca8" },
  sms:       { bg: "#0e0c10", bgTop: "#22161c", panel: "#171218", border: "#4b2632", accent: "#ff385c", shellBg: "linear-gradient(180deg, #18161c, #0f0e13)", shellBorder: "#6e2234", stripe: "linear-gradient(90deg, #e01e37, #0077ff)", led: "#ff2a4b", btnBg: "#241922", btnAct: "#a81832" },
  atari7800: { bg: "#0c0e14", bgTop: "#1c2230", panel: "#151924", border: "#475269", accent: "#98e8ff", shellBg: "linear-gradient(180deg, #1b1e26, #101218)", shellBorder: "#7a8599", stripe: "linear-gradient(90deg, #9aa4b8, #eef3fc, #9aa4b8)", led: "#5ce1ff", btnBg: "#222736", btnAct: "#2f4ea8" },
  pce:       { bg: "#0c141c", bgTop: "#162a3a", panel: "#12202c", border: "#2f546e", accent: "#6fffe9", shellBg: "linear-gradient(180deg, #2a333d, #1b222a)", shellBorder: "#5a768c", stripe: "linear-gradient(90deg, #ff595e, #6fffe9)", led: "#ff595e", btnBg: "#1b2e3d", btnAct: "#b83244" },
  genesis:   { bg: "#080b12", bgTop: "#141e36", panel: "#101624", border: "#2c3f6b", accent: "#4da6ff", shellBg: "linear-gradient(180deg, #151822, #0b0d14)", shellBorder: "#3a568f", stripe: "linear-gradient(90deg, #1f5eff, #73eff7, #ffd166)", led: "#ff3344", btnBg: "#172138", btnAct: "#1f4ea8" },
  gb:        { bg: "#141814", bgTop: "#262e24", panel: "#1d221c", border: "#4e594a", accent: "#9bbc0f", shellBg: "linear-gradient(180deg, #323632, #222622)", shellBorder: "#636b61", stripe: "linear-gradient(90deg, #7c1f5c, #2f3b8c)", led: "#ff3344", btnBg: "#292e29", btnAct: "#7c1f5c" },
  gg:        { bg: "#0b0d14", bgTop: "#191e2e", panel: "#141824", border: "#353e59", accent: "#68e8ff", shellBg: "linear-gradient(180deg, #1c202c, #11141c)", shellBorder: "#444f6e", stripe: "linear-gradient(90deg, #ff3355 0 33%, #2ee67a 33% 66%, #3399ff 66% 100%)", led: "#ff3355", btnBg: "#1e2436", btnAct: "#2255aa" },
  neogeo:    { bg: "#0e0814", bgTop: "#241236", panel: "#170e22", border: "#54347a", accent: "#ffd166", shellBg: "linear-gradient(180deg, #181020, #0d0814)", shellBorder: "#8c6b22", stripe: "linear-gradient(90deg, #f4c430, #ff4d6d, #7b2cbf)", led: "#ffd166", btnBg: "#241636", btnAct: "#a82442" },
  snes:      { bg: "#100f1c", bgTop: "#221e3b", panel: "#19172b", border: "#4d457a", accent: "#b8a8ff", shellBg: "linear-gradient(180deg, #2d2b3a, #1d1b28)", shellBorder: "#6a5fa3", stripe: "linear-gradient(90deg, #6c5ce7, #a29bfe, #74b9ff)", led: "#ff4757", btnBg: "#262340", btnAct: "#5a46b8" },
  gbc:       { bg: "#0b161c", bgTop: "#153240", panel: "#11242e", border: "#2c5f78", accent: "#4ae396", shellBg: "linear-gradient(180deg, #163747, #0e2430)", shellBorder: "#3988a8", stripe: "linear-gradient(90deg, #ff595e, #ffca3a, #8ac926, #1982c4, #6a4c93)", led: "#ff4757", btnBg: "#183342", btnAct: "#238068" },
  gba:       { bg: "#0c1022", bgTop: "#1a2552", panel: "#141b38", border: "#3d4f96", accent: "#8cb4ff", shellBg: "linear-gradient(180deg, #212c63, #151c42)", shellBorder: "#566ec7", stripe: "linear-gradient(90deg, #4b6bfb, #8cb4ff)", led: "#4ae396", btnBg: "#1d2754", btnAct: "#3854c4" },
};

function applyEraTheme(c) {
  const t = ERA_THEMES[c.id] || ERA_THEMES.nes;
  const r = document.documentElement.style;
  r.setProperty("--bg", t.bg);
  const stg = document.getElementById("cabinet-stage");
  if (stg) {
    stg.className = "stage gen-" + c.id;
  }
  const mediaEl = document.getElementById("cart-media-name");
  if (mediaEl) {
    const mediaMap = {
      nes: "NES GAME PAK", snes: "SNES CARTRIDGE", genesis: "GENESIS CARTRIDGE",
      gb: "GAME BOY PAK", gbc: "GB COLOR PAK", gba: "GBA GAME PAK",
      pce: "PC ENGINE HUCARD", sms: "MASTER SYSTEM CART", gg: "GAME GEAR CART",
    };
    mediaEl.textContent = mediaMap[c.id] || (c.label + " CARTRIDGE");
  }
  r.setProperty("--bg-top", t.bgTop);
  r.setProperty("--panel", t.panel);
  r.setProperty("--border", t.border);
  r.setProperty("--accent", t.accent);
  r.setProperty("--shell-bg", t.shellBg);
  r.setProperty("--shell-border", t.shellBorder);
  r.setProperty("--shell-stripe", t.stripe);
  r.setProperty("--led", t.led);
  r.setProperty("--btn-bg", t.btnBg);
  r.setProperty("--btn-act", t.btnAct);
  const sl = document.getElementById("shell-label");
  if (sl) sl.textContent = c.year + " • " + c.label + " • " + (c.category || "console").toUpperCase();
  // Hardware-accurate controller labels per console (e.g. SMS 1/2 + Console Pause, GG 1/2 + Start, PCE I/II + Run)
  const btnA = document.querySelector("[data-btn='a']");
  const btnB = document.querySelector("[data-btn='b']");
  const btnSel = document.querySelector("[data-btn='select']");
  const btnSt = document.querySelector("[data-btn='start']");
  [btnA, btnB, btnSel, btnSt].forEach(el => {
    if (el && !el.dataset.defaultLabel) el.dataset.defaultLabel = el.textContent;
  });
  const stripPrefix = s => (s || "").replace(/^[A-Z0-9]+\s*•\s*/, "");
  const tgt = c.target || {};
  if (c.id === "sms") {
    const l1 = (tgt.btn_1 || stripPrefix(btnA && btnA.dataset.defaultLabel) || "ACTION").toUpperCase();
    const l2 = (tgt.btn_2 || stripPrefix(btnB && btnB.dataset.defaultLabel) || "MENU").toUpperCase();
    if (btnA) btnA.textContent = "1 • " + l1;
    if (btnB) btnB.textContent = "2 • " + l2;
    if (btnSel) btnSel.style.display = "none";
    if (btnSt) btnSt.textContent = "PAUSE";
  } else if (c.id === "gg") {
    const l1 = (tgt.btn_1 || stripPrefix(btnA && btnA.dataset.defaultLabel) || "ACTION").toUpperCase();
    const l2 = (tgt.btn_2 || stripPrefix(btnB && btnB.dataset.defaultLabel) || "BACK").toUpperCase();
    if (btnA) btnA.textContent = "1 • " + l1;
    if (btnB) btnB.textContent = "2 • " + l2;
    if (btnSel) btnSel.style.display = "none";
    if (btnSt) btnSt.textContent = btnSt.dataset.defaultLabel;
  } else if (c.id === "pce") {
    if (btnA) btnA.textContent = "I • " + stripPrefix(btnA.dataset.defaultLabel);
    if (btnB) btnB.textContent = "II • " + stripPrefix(btnB.dataset.defaultLabel);
    if (btnSel) { btnSel.style.display = ""; btnSel.textContent = "SELECT"; }
    if (btnSt) btnSt.textContent = "RUN";
  } else {
    if (btnA) btnA.textContent = btnA.dataset.defaultLabel;
    if (btnB) btnB.textContent = btnB.dataset.defaultLabel;
    if (btnSel) { btnSel.style.display = ""; btnSel.textContent = btnSel.dataset.defaultLabel; }
    if (btnSt) btnSt.textContent = btnSt.dataset.defaultLabel;
  }
  if (typeof renderTopCartDeck === "function" && !cartAnimating) renderTopCartDeck(false);
}

function updateCanvasAspect() {
  if (tvScale) {
    canvas.style.aspectRatio = "4 / 3";
  } else {
    canvas.style.aspectRatio = activeChipset.width + " / " + activeChipset.height;
  }
}

function selectChipset(c, keepProgress) {
  const changed = activeChipset && activeChipset.id !== c.id;
  activeChipset = c;
  applyEraTheme(c);
  if (changed) {
    const pulseCls = (el, cls) => {
      if (!el) return;
      el.classList.remove(cls);
      void el.offsetWidth;
      el.classList.add(cls);
    };
    pulseCls(document.getElementById("cabinet-stage"), "era-morph");
    pulseCls(document.getElementById("screen-bezel"), "switching");
    pulseCls(document.getElementById("cart-top-deck"), "deck-swap");
    pulseCls(document.querySelector(".hw-deck-ctrls"), "hw-swap");
    pulseCls(document.getElementById("era-card"), "era-fade");
  }
  canvas.width = c.width;
  canvas.height = c.height;
  updateCanvasAspect();
  ctx.imageSmoothingEnabled = false;
  if (!keepProgress) {
    state.leadIdx = 0; state.leadLeft = 1; state.leadDone = false;
    state.bassIdx = 0; state.bassLeft = 1; state.bassDone = false;
    state.harmIdx = 0; state.harmLeft = 1; state.harmDone = false;
    state.drumIdx = 0; state.drumLeft = 1; state.drumDone = false;
    if (state.mode === 1) loadRoom(state.roomIdx);
  }
  document.querySelectorAll(".chip-btn").forEach(b => {
    const y0 = Number(b.dataset.year), y1 = Number(b.dataset.yearend);
    b.classList.toggle("active", b.dataset.id === c.id);
    b.classList.toggle("contemporary", b.dataset.id !== c.id && c.year >= y0 && c.year <= y1);
  });
  document.querySelectorAll(".yr-cluster").forEach(cl => {
    const ids = (cl.dataset.ids || "").split(",");
    cl.classList.toggle("has-active", ids.includes(c.id));
    cl.querySelectorAll(".yr-pip").forEach(p => p.classList.toggle("is-active", p.dataset.id === c.id));
  });
  document.querySelectorAll(".sys-tab, .shelf-cart").forEach(t => {
    const isAct = t.dataset.id === c.id;
    t.classList.toggle("active", isAct);
    if (isAct && t.scrollIntoView) t.scrollIntoView({ block: "nearest", behavior: "smooth" });
  });
  const ph = document.getElementById("playhead");
  if (ph) ph.style.left = (((c.year - tlMinYear) / tlSpan) * 100).toFixed(2) + "%";
  const badge = document.getElementById("era-badge");
  if (badge) badge.textContent = c.year + "–" + c.yearEnd + " • " + c.label + " • retro-web AOT";
  const targetPairs = Object.entries(c.target || {}).map(([k, v]) => k + "=" + v).join(", ") || "defaults";
  document.getElementById("meta").innerHTML =
    "<span><b>" + c.year + "–" + c.yearEnd + " — " + c.name + "</b> (" + c.width + "×" + c.height + (c.chunkyPixels ? ", 2:1 multicolor" : "") + ")</span>" +
    "<span>Audio: <b>" + (c.audioChip || "2a03").toUpperCase() + "</b> | OAM: " + RETRO_GAME.oamEstimate + "/" + c.maxOam + " | RAM: " + RETRO_GAME.ramEstimate + "/" + c.ramBytes + "B</span>" +
    "<span>@Target/" + c.id + ": " + targetPairs + "</span>";
  const eraCard = document.getElementById("era-card");
  if (eraCard) {
    eraCard.innerHTML =
      "<div class='era-card-head'>" +
        "<div class='era-card-title'>" + c.name + "</div>" +
        "<div class='era-card-tag'>" + (c.era || c.year) + "</div>" +
      "</div>" +
      "<p class='era-story'>" + (c.story || "") + "</p>" +
      "<div class='era-specs'>" +
        "<div class='era-spec'><b>Processor</b>" + (c.cpu || "—") + "</div>" +
        "<div class='era-spec'><b>Graphics</b>" + (c.video || "—") + "</div>" +
        "<div class='era-spec'><b>Sound Hardware</b>" + (c.audio || "—") + "</div>" +
      "</div>" +
      "<div class='era-preview-note'><b>In this preview:</b> " + (c.previewNote || "") + "</div>";
  }
}

const tlMinYear = Math.min(...RETRO_GAME.chipsets.map(c => c.year));
const tlMaxYear = Math.max(...RETRO_GAME.chipsets.map(c => c.yearEnd || (c.year + 6)));
const tlSpan = Math.max(1, tlMaxYear - tlMinYear);

const yearAxis = document.getElementById("year-axis");
const firstTick = Math.ceil(tlMinYear / 5) * 5;
const tickYears = [tlMinYear];
for (let y = firstTick; y <= tlMaxYear; y += 5) if (y - tlMinYear >= 2) tickYears.push(y);
tickYears.forEach(y => {
  const t = document.createElement("span");
  t.className = "year-tick";
  t.style.left = (((y - tlMinYear) / tlSpan) * 100).toFixed(2) + "%";
  t.textContent = String(y);
  yearAxis.appendChild(t);
});

// Greedy interval-packing for expanded staggered lanes + collapsed overlapping rail
const tlWrap = document.getElementById("timeline-wrap");
const chipBar = document.getElementById("chipsets");
const toggleBtn = document.getElementById("btn-toggle-tl");
const lanes = [];
const byYear = new Map();
const pillEls = [];

RETRO_GAME.chipsets.forEach(c => {
  const left = ((c.year - tlMinYear) / tlSpan) * 100;
  const rawW = (((c.yearEnd || (c.year + 5)) - c.year) / tlSpan) * 100;
  const width = Math.min(100 - left, Math.max(13, rawW));
  const right = left + width;
  let laneIdx = lanes.findIndex(endPct => endPct + 0.8 <= left);
  if (laneIdx === -1) {
    laneIdx = lanes.length;
    lanes.push(0);
  }
  lanes[laneIdx] = right;

  const b = document.createElement("button");
  b.className = "chip-btn cat-" + (c.category || "console");
  b.dataset.id = c.id;
  b.dataset.lane = String(laneIdx);
  b.dataset.year = String(c.year);
  b.dataset.yearend = String(c.yearEnd || (c.year + 5));
  b.title = c.year + "–" + (c.yearEnd || (c.year + 5)) + ": " + c.name;
  b.style.left = left.toFixed(2) + "%";
  b.style.width = width.toFixed(2) + "%";
  b.style.top = "4px";
  b.innerHTML = "<span class='lbl'>" + c.label + "</span><span class='yr'>" + String(c.year).slice(-2) + "–" + String(c.yearEnd || c.year).slice(-2) + "</span>";
  b.onclick = () => {
    if (!tlExpanded) setTimelineExpanded(true);
    else if (CAB_CART_UNBOX && isBoxedInShelf(c.id)) openUnboxModal(c);
    else switchSystemFromNav(c);
  };
  chipBar.appendChild(b);
  pillEls.push(b);

  if (CAB_CART_SHELF) {
    const sc = document.createElement("button");
    sc.type = "button";
    sc.dataset.id = c.id;
    syncShelfItemVisual(sc, c);
    sc.addEventListener("pointerdown", ev => {
      if (ev.button !== 0) return;
      ev.preventDefault();
      const boxed = isBoxedInShelf(c.id);
      const startX = ev.clientX, startY = ev.clientY;
      let moved = false;
      const ghost = document.getElementById("drag-hand-ghost");
      const bay = document.getElementById("cart-bay");
      const bezel = document.getElementById("screen-bezel");
      const trashBin = document.getElementById("box-trash-bin");
      const onMove = mv => {
        if (!moved && Math.hypot(mv.clientX - startX, mv.clientY - startY) > 6) {
          moved = true;
          document.body.classList.add("dragging-cart");
          sc.classList.add("in-hand");
          if (ghost) {
            const st = cartBoxState[c.id];
            ghost.innerHTML = boxed
              ? ("<div class='shelf-cart is-boxed box-gen-" + c.id + "' style='pointer-events:none;margin:0'>" + buildBoxFaceMarkup(c, st && st.status === "sealed") + "</div><div class='drag-hand-icon'>✊</div>")
              : ("<div class='shelf-cart cart-gen-" + c.id + "' style='pointer-events:none'>" + buildCartArtInner(c) + "</div><div class='drag-hand-icon'>✊</div>");
            ghost.classList.add("visible");
          }
        }
        if (moved && ghost) {
          ghost.style.left = mv.clientX + "px";
          ghost.style.top = mv.clientY + "px";
          if (!boxed && bay) {
            const r = bay.getBoundingClientRect();
            const over = mv.clientX >= r.left - 30 && mv.clientX <= r.right + 30 && mv.clientY >= r.top - 30 && mv.clientY <= r.bottom + 80;
            bay.classList.toggle("drop-target", over);
          }
          if (boxed && bezel) {
            const br = bezel.getBoundingClientRect();
            const overScreen = mv.clientX >= br.left - 24 && mv.clientX <= br.right + 24 && mv.clientY >= br.top - 40 && mv.clientY <= br.bottom + 24;
            bezel.classList.toggle("drop-unbox", overScreen);
          }
          if (trashBin) {
            const tr = trashBin.getBoundingClientRect();
            const overTrash = mv.clientX >= tr.left - 16 && mv.clientX <= tr.right + 16 && mv.clientY >= tr.top - 16 && mv.clientY <= tr.bottom + 16;
            trashBin.classList.toggle("drop-target", overTrash);
          }
        }
      };
      const onUp = up => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        document.body.classList.remove("dragging-cart");
        sc.classList.remove("in-hand");
        if (ghost) ghost.classList.remove("visible");
        let droppedOnSlot = false;
        if (bay) {
          const r = bay.getBoundingClientRect();
          droppedOnSlot = up.clientX >= r.left - 30 && up.clientX <= r.right + 30 && up.clientY >= r.top - 30 && up.clientY <= r.bottom + 80;
          bay.classList.remove("drop-target");
        }
        let droppedOnScreen = false;
        if (bezel) {
          const br = bezel.getBoundingClientRect();
          droppedOnScreen = up.clientX >= br.left - 24 && up.clientX <= br.right + 24 && up.clientY >= br.top - 40 && up.clientY <= br.bottom + 24;
          bezel.classList.remove("drop-unbox");
        }
        let droppedOnTrash = false;
        if (trashBin) {
          const tr = trashBin.getBoundingClientRect();
          droppedOnTrash = moved && up.clientX >= tr.left - 16 && up.clientX <= tr.right + 16 && up.clientY >= tr.top - 16 && up.clientY <= tr.bottom + 16;
          trashBin.classList.remove("drop-target");
        }
        if (boxed) {
          if (droppedOnTrash) {
            const st = cartBoxState[c.id];
            if (st) {
              st.status = st.status === "sealed" ? "binned_sealed" : "binned_reboxed";
              saveCartBoxState();
              playCardboardFlap();
              trashBin.classList.remove("bin-catch");
              void trashBin.offsetWidth;
              trashBin.classList.add("bin-catch");
              renderTrashBin();
              syncCabinetUi();
            }
          } else if (!moved || droppedOnScreen || droppedOnSlot) {
            openUnboxModal(c);
          }
        } else {
          if (droppedOnTrash) {
            reboxCartridge(c);
          } else if (!moved || droppedOnSlot) {
            performCartInsert(c);
          }
        }
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    });
    document.getElementById("side-tabs").appendChild(sc);
  } else {
    const sideTab = document.createElement("button");
    sideTab.className = "sys-tab cat-" + (c.category || "console");
    sideTab.dataset.id = c.id;
    sideTab.title = c.year + "–" + (c.yearEnd || (c.year + 5)) + ": " + c.name;
    sideTab.innerHTML = "<span>" + c.label + "</span><span class='tab-yr'>" + c.year + "</span>";
    sideTab.onclick = () => selectChipset(c);
    document.getElementById("side-tabs").appendChild(sideTab);
  }

  if (!byYear.has(c.year)) byYear.set(c.year, []);
  byYear.get(c.year).push(c);
});

// Stacked launch-year pip clusters on the collapsed rail (handles same-year overlaps cleanly!)
byYear.forEach((group, year) => {
  const left = ((year - tlMinYear) / tlSpan) * 100;
  const cl = document.createElement("button");
  cl.className = "yr-cluster";
  cl.dataset.ids = group.map(g => g.id).join(",");
  cl.style.left = Math.min(98.5, Math.max(1.5, left)).toFixed(2) + "%";
  cl.title = year + ": " + group.map(g => g.label).join(", ") + (group.length > 1 ? " (click to cycle)" : "");
  group.forEach(g => {
    const pip = document.createElement("span");
    pip.className = "yr-pip cat-" + (g.category || "console");
    pip.dataset.id = g.id;
    cl.appendChild(pip);
  });
  cl.onclick = (e) => {
    e.stopPropagation();
    const curIdx = group.findIndex(g => g.id === activeChipset.id);
    const next = group[(curIdx + 1) % group.length];
    if (CAB_CART_UNBOX && isBoxedInShelf(next.id)) openUnboxModal(next);
    else switchSystemFromNav(next);
  };
  chipBar.appendChild(cl);
});

let tlExpanded = false;
function setTimelineExpanded(expanded) {
  tlExpanded = expanded;
  tlWrap.classList.toggle("expanded", expanded);
  chipBar.style.height = expanded ? (lanes.length * 24 + 4) + "px" : "30px";
  pillEls.forEach(b => {
    const laneIdx = Number(b.dataset.lane);
    b.style.top = expanded ? (laneIdx * 24 + 2) + "px" : "4px";
  });
  toggleBtn.textContent = expanded ? "▲ COLLAPSE" : "▼ TIMELINE (" + RETRO_GAME.chipsets.length + ")";
}
toggleBtn.onclick = () => setTimelineExpanded(!tlExpanded);
yearAxis.onclick = () => setTimelineExpanded(!tlExpanded);
setTimelineExpanded(false);

const CAB_SETTINGS_KEY = "vectrune_retro_cabinet_settings";
const DEFAULT_KEY_BINDS = {
  up: ["ArrowUp", "KeyW"],
  down: ["ArrowDown", "KeyS"],
  left: ["ArrowLeft", "KeyA"],
  right: ["ArrowRight", "KeyD"],
  a: ["Space", "KeyZ"],
  b: ["KeyX", "Escape"],
  start: ["Enter", "KeyM"],
  select: ["KeyP", "Tab"],
};
const DEFAULT_PAD_BINDS = {
  up: ["DpadUp", "Axis1-"],
  down: ["DpadDown", "Axis1+"],
  left: ["DpadLeft", "Axis0-"],
  right: ["DpadRight", "Axis0+"],
  a: ["Button0"],
  b: ["Button1"],
  start: ["Button9"],
  select: ["Button8"],
};
const KEY_BIND_LABELS = [
  { id: "up", label: "MOVE UP" },
  { id: "down", label: "MOVE DOWN" },
  { id: "left", label: "MOVE LEFT" },
  { id: "right", label: "MOVE RIGHT" },
  { id: "a", label: "A • ACTION" },
  { id: "b", label: "B • BACK" },
  { id: "start", label: "START • MENU" },
  { id: "select", label: "SELECT • PAUSE" },
];
function formatKeyCode(code) {
  if (!code) return "—";
  if (code.startsWith("Key")) return code.slice(3);
  if (code.startsWith("Digit")) return code.slice(5);
  const map = { ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→", Space: "SPACE", Enter: "ENTER", Escape: "ESC", Backspace: "BKSP", Tab: "TAB", ShiftLeft: "L-SHIFT", ShiftRight: "R-SHIFT" };
  return map[code] || code;
}
const gamepad = createRetroGamepad({
  binds: () => cabSettings.pads,
  onAction: (act, down) => {
    if (down && pendingVoiceText) { const t = pendingVoiceText; pendingVoiceText = null; playRetroVoice(t); }
    state.keys[act] = down;
  },
  active: () => !windowAutoPaused && !document.getElementById("settings-modal").classList.contains("open"),
  onChange: () => renderSettingsModal(),
});
function loadCabSettings() {
  const def = { noResetOnSwitch: false, saveBoxState: true, binds: JSON.parse(JSON.stringify(DEFAULT_KEY_BINDS)), pads: gamepad.loadBinds(DEFAULT_PAD_BINDS) };
  try {
    const raw = localStorage.getItem(CAB_SETTINGS_KEY);
    if (!raw) return def;
    const p = JSON.parse(raw);
    const out = {
      noResetOnSwitch: !!p.noResetOnSwitch,
      saveBoxState: p.saveBoxState !== false,
      binds: JSON.parse(JSON.stringify(DEFAULT_KEY_BINDS)),
      pads: gamepad.loadBinds(DEFAULT_PAD_BINDS, p.pads),
    };
    if (p.binds && typeof p.binds === "object") {
      for (const k of Object.keys(DEFAULT_KEY_BINDS)) {
        if (Array.isArray(p.binds[k]) && p.binds[k].length) out.binds[k] = p.binds[k].slice(0, 2);
      }
    }
    return out;
  } catch (_) { return def; }
}
let cabSettings = loadCabSettings();
function saveCabSettings() {
  try { localStorage.setItem(CAB_SETTINGS_KEY, JSON.stringify(cabSettings)); } catch (_) {}
}
let keyMap = {};
function rebuildKeyMap() {
  const next = {};
  for (const [act, codes] of Object.entries(cabSettings.binds)) {
    for (const c of codes) { if (c) next[c] = act; }
  }
  keyMap = next;
  renderKeybindsDrawer();
}
function renderKeybindsDrawer() {
  const quick = document.getElementById("kb-quick-preview");
  const body = document.getElementById("keybinds-body");
  if (quick) {
    const b = cabSettings.binds;
    quick.textContent =
      formatKeyCode(b.up[0]) + formatKeyCode(b.left[0]) + formatKeyCode(b.down[0]) + formatKeyCode(b.right[0]) + " Move • " +
      formatKeyCode(b.a[0]) + " Action • " + formatKeyCode(b.b[0]) + " Back • " +
      formatKeyCode(b.start[0]) + " Menu • " + formatKeyCode(b.select[0]) + " Pause";
  }
  if (!body) return;
  const rowsHtml = KEY_BIND_LABELS.map(item => {
    const codes = cabSettings.binds[item.id] || [];
    const caps = codes.map(c => "<kbd class='kb-cap'>" + formatKeyCode(c) + "</kbd>").join("");
    return "<div class='kb-item'><span class='kb-act'>" + item.label + "</span><span class='kb-caps'>" + caps + "</span></div>";
  }).join("");
  const sysHtml =
    "<div class='kb-item'><span class='kb-act'>PREV / NEXT SYSTEM</span><span class='kb-caps'><kbd class='kb-cap'>SHIFT+←</kbd><kbd class='kb-cap'>SHIFT+→</kbd></span></div>";
  body.innerHTML =
    "<div class='kb-grid'>" + rowsHtml + sysHtml + "</div>" +
    "<div class='kb-foot'>" +
      "<span>Tip: Customize keys, gamepad buttons &amp; seamless cart-switch mode in Settings</span>" +
      "<button type='button' class='era-btn' id='btn-kb-customize'>⚙ CUSTOMIZE CONTROLS</button>" +
    "</div>";
  const custBtn = document.getElementById("btn-kb-customize");
  if (custBtn) custBtn.onclick = () => openSettingsModal();
}

let listeningBindAct = null;
let listeningPadAct = null;
function stopListening() {
  listeningBindAct = null;
  listeningPadAct = null;
  gamepad.cancelListen();
}
function openSettingsModal() {
  const modal = document.getElementById("settings-modal");
  if (!modal) return;
  stopListening();
  modal.classList.add("open");
  modal.setAttribute("aria-hidden", "false");
  renderSettingsModal();
}
function closeSettingsModal() {
  const modal = document.getElementById("settings-modal");
  if (!modal) return;
  stopListening();
  modal.classList.remove("open");
  modal.setAttribute("aria-hidden", "true");
  if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
}
function reboxAllCartridges() {
  if (!CAB_CART_UNBOX) return;
  if (cartInserted) {
    cartInserted = false;
    cartGlitch = false;
    selectMusic(-1, true);
  }
  RETRO_GAME.chipsets.forEach(c => {
    const st = cartBoxState[c.id];
    if (!st) return;
    if (st.status === "binned_sealed") {
      st.status = "sealed";
    } else if (st.status !== "sealed") {
      st.status = "reboxed";
      st.everUnwrapped = true;
    }
    const sc = document.querySelector("#side-tabs .shelf-cart[data-id='" + c.id + "']");
    syncShelfItemVisual(sc, c);
  });
  saveCartBoxState();
  playCardboardFlap();
  renderTrashBin();
  syncCabinetUi();
}

function renderSettingsModal() {
  const body = document.getElementById("settings-body");
  if (!body) return;
  const unboxRows = CAB_CART_UNBOX
    ? ("<div class='settings-toggle-row' id='set-toggle-savebox' role='switch' aria-checked='" + (cabSettings.saveBoxState ? "true" : "false") + "' tabindex='0'>" +
        "<div class='settings-toggle-copy'>" +
          "<strong>Save Cart Box State</strong>" +
          "<span>Remember which cartridges you have unwrapped, unboxed, or reboxed across sessions.</span>" +
        "</div>" +
        "<div class='settings-switch" + (cabSettings.saveBoxState ? " on" : "") + "'></div>" +
      "</div>" +
      "<div class='settings-foot-row'>" +
        "<button type='button' class='era-btn' id='btn-rebox-all'>📦 REBOX ALL CARTS</button>" +
      "</div>")
    : "";
  const cartSection = (CAB_HAS_CART || CAB_CART_SHELF)
    ? ("<div class='settings-sec'>" +
        "<div class='settings-sec-title'>CARTRIDGE &amp; CONSOLE SWITCHING</div>" +
        "<div class='settings-toggle-row' id='set-toggle-noreset' role='switch' aria-checked='" + (cabSettings.noResetOnSwitch ? "true" : "false") + "' tabindex='0'>" +
          "<div class='settings-toggle-copy'>" +
            "<strong>Keep Game Running on System Switch (No Reset)</strong>" +
            "<span>When switching consoles via Timeline or Shift+◀/▶, hot-swap hardware live without resetting your game or room position.</span>" +
          "</div>" +
          "<div class='settings-switch" + (cabSettings.noResetOnSwitch ? " on" : "") + "'></div>" +
        "</div>" +
        unboxRows +
      "</div>")
    : "";
  const kbRows = KEY_BIND_LABELS.map(item => {
    const codes = cabSettings.binds[item.id] || [];
    const isListen = listeningBindAct === item.id;
    const btnText = isListen ? "PRESS ANY KEY..." : codes.map(formatKeyCode).join(" / ");
    const isPadListen = listeningPadAct === item.id;
    const padText = isPadListen ? "PRESS A BUTTON..." : cabSettings.pads[item.id].map(gamepad.codeName).join(" / ") || "—";
    return "<div class='settings-kb-row'>" +
      "<span>" + item.label + "</span>" +
      "<button type='button' class='settings-kb-btn" + (isListen ? " listening" : "") + "' data-rebind='" + item.id + "'>" + btnText + "</button>" +
      "<button type='button' class='settings-kb-btn" + (isPadListen ? " listening" : "") + "' data-rebind-pad='" + item.id + "'>" + padText + "</button>" +
    "</div>";
  }).join("");
  body.innerHTML =
    cartSection +
    "<div class='settings-sec'>" +
      "<div class='settings-sec-title'>CONTROLS (CLICK ONE TO CHANGE IT)</div>" +
      "<div class='settings-pad-status' id='settings-pad-status'></div>" +
      "<div class='settings-kb-row settings-kb-head'><span></span><b>KEYBOARD</b><b>GAMEPAD</b></div>" +
      kbRows +
      "<div class='settings-foot-row'>" +
        "<button type='button' class='era-btn' id='btn-reset-binds'>↺ RESET DEFAULTS</button>" +
      "</div>" +
    "</div>";
  document.getElementById("settings-pad-status").textContent = gamepad.status();
  const nr = document.getElementById("set-toggle-noreset");
  if (nr) {
    const flip = () => {
      cabSettings.noResetOnSwitch = !cabSettings.noResetOnSwitch;
      saveCabSettings();
      renderSettingsModal();
    };
    nr.onclick = flip;
    nr.onkeydown = ev => { if (ev.code === "Space" || ev.code === "Enter") { ev.preventDefault(); flip(); } };
  }
  const sbToggle = document.getElementById("set-toggle-savebox");
  if (sbToggle) {
    const flipBox = () => {
      cabSettings.saveBoxState = !cabSettings.saveBoxState;
      saveCabSettings();
      if (cabSettings.saveBoxState) {
        saveCartBoxState();
      } else {
        try { localStorage.removeItem(CAB_BOX_STATE_KEY); } catch (_) {}
      }
      renderSettingsModal();
    };
    sbToggle.onclick = flipBox;
    sbToggle.onkeydown = ev => { if (ev.code === "Space" || ev.code === "Enter") { ev.preventDefault(); flipBox(); } };
  }
  const reboxAllBtn = document.getElementById("btn-rebox-all");
  if (reboxAllBtn) {
    reboxAllBtn.onclick = () => {
      reboxAllCartridges();
      closeSettingsModal();
    };
  }
  body.querySelectorAll("[data-rebind]").forEach(btn => {
    btn.onclick = () => {
      const next = (listeningBindAct === btn.dataset.rebind) ? null : btn.dataset.rebind;
      stopListening();
      listeningBindAct = next;
      renderSettingsModal();
    };
  });
  body.querySelectorAll("[data-rebind-pad]").forEach(btn => {
    btn.onclick = () => {
      const act = btn.dataset.rebindPad;
      const next = (listeningPadAct === act) ? null : act;
      stopListening();
      listeningPadAct = next;
      if (next) gamepad.listen(code => {
        listeningPadAct = null;
        cabSettings.pads = gamepad.rebind(cabSettings.pads, act, code);
        saveCabSettings();
        renderSettingsModal();
      });
      renderSettingsModal();
    };
  });
  const rst = document.getElementById("btn-reset-binds");
  if (rst) {
    rst.onclick = () => {
      cabSettings.binds = JSON.parse(JSON.stringify(DEFAULT_KEY_BINDS));
      cabSettings.pads = gamepad.loadBinds(DEFAULT_PAD_BINDS);
      stopListening();
      saveCabSettings();
      rebuildKeyMap();
      renderSettingsModal();
    };
  }
}
const settingsBtn = document.getElementById("btn-settings");
if (settingsBtn) settingsBtn.onclick = () => openSettingsModal();
const settingsClose = document.getElementById("btn-settings-close");
if (settingsClose) settingsClose.onclick = () => closeSettingsModal();
const settingsBackdrop = document.getElementById("settings-modal");
if (settingsBackdrop) {
  settingsBackdrop.addEventListener("pointerdown", e => {
    if (e.target === settingsBackdrop) closeSettingsModal();
  });
}
rebuildKeyMap();

let hotSwapTimer = null;
function showHotSwapOverlay(fromChip, toChip) {
  const ov = document.getElementById("hotswap-overlay");
  if (!ov || !toChip) return;
  const route = document.getElementById("hotswap-route");
  const sub = document.getElementById("hotswap-sub");
  const fromLbl = fromChip ? (fromChip.label + " (" + fromChip.year + ")") : "CART";
  const toLbl = toChip.label + " (" + toChip.year + ")";
  if (route) route.textContent = fromLbl + " → " + toLbl;
  if (sub) {
    sub.textContent = "Keeping live game state • Switching to " + (toChip.audioChip || "retro").toUpperCase() + " audio & " + toChip.width + "×" + toChip.height + " display";
  }
  ov.classList.add("active");
  ov.setAttribute("aria-hidden", "false");
  if (hotSwapTimer) clearTimeout(hotSwapTimer);
  hotSwapTimer = setTimeout(() => {
    ov.classList.remove("active");
    ov.setAttribute("aria-hidden", "true");
    hotSwapTimer = null;
  }, 1150);
}

function performHotSwap(target) {
  if (!target) return;
  const prev = activeChipset;
  const changed = !prev || prev.id !== target.id;
  selectChipset(target, true);
  if (CAB_HAS_CART || CAB_CART_SHELF) {
    if (CAB_CART_UNBOX && cartBoxState[target.id] && cartBoxState[target.id].status !== "unboxed") {
      cartBoxState[target.id].status = "unboxed";
      cartBoxState[target.id].everUnwrapped = true;
      saveCartBoxState();
      const sc = document.querySelector("#side-tabs .shelf-cart[data-id='" + target.id + "']");
      syncShelfItemVisual(sc, target);
    }
    cartInserted = true;
    cartGlitch = false;
    if (!CAB_HAS_POWER) consolePowerOn = true;
    syncCabinetUi();
  }
  if (changed) showHotSwapOverlay(prev, target);
}

function switchSystemFromNav(target) {
  if (!target) return;
  if (cabSettings.noResetOnSwitch) {
    performHotSwap(target);
    return;
  }
  if (CAB_CART_UNBOX) performCartInsert(target);
  else selectChipset(target, false);
}

function stepEra(delta) {
  const pool = CAB_CART_UNBOX
    ? RETRO_GAME.chipsets.filter(x => cartBoxState[x.id] && cartBoxState[x.id].status === "unboxed")
    : RETRO_GAME.chipsets;
  if (!pool.length) return;
  const idx = pool.findIndex(x => x.id === activeChipset.id);
  if (idx < 0) {
    switchSystemFromNav(pool[0]);
    return;
  }
  const next = idx + delta;
  if (next >= 0 && next < pool.length) {
    switchSystemFromNav(pool[next]);
  }
}
document.getElementById("btn-prev-era").onclick = () => stepEra(-1);
document.getElementById("btn-next-era").onclick = () => stepEra(1);
selectChipset(activeChipset);

window.addEventListener("keydown", e => {
  if (windowAutoPaused) setWindowAutoPaused(false);
  const sm = document.getElementById("settings-modal");
  if (sm && sm.classList.contains("open")) {
    e.preventDefault();
    e.stopPropagation();
    if (listeningBindAct) {
      if (e.code === "Escape") {
        listeningBindAct = null;
        renderSettingsModal();
        return;
      }
      const prev = cabSettings.binds[listeningBindAct] || [];
      const second = prev.find(k => k !== e.code) || null;
      // Remove conflict from other actions if any
      for (const k of Object.keys(cabSettings.binds)) {
        if (k !== listeningBindAct) {
          cabSettings.binds[k] = cabSettings.binds[k].filter(code => code !== e.code);
        }
      }
      cabSettings.binds[listeningBindAct] = second ? [e.code, second] : [e.code];
      listeningBindAct = null;
      saveCabSettings();
      rebuildKeyMap();
      renderSettingsModal();
      return;
    }
    if (e.code === "Escape") {
      if (listeningPadAct) { stopListening(); renderSettingsModal(); }
      else closeSettingsModal();
    }
    return;
  }
  if (pendingVoiceText) { const t = pendingVoiceText; pendingVoiceText = null; playRetroVoice(t); }
  if (e.shiftKey && e.code === "ArrowLeft") { stepEra(-1); e.preventDefault(); return; }
  if (e.shiftKey && e.code === "ArrowRight") { stepEra(1); e.preventDefault(); return; }
  const mapped = keyMap[e.code];
  if (mapped) {
    if (document.activeElement && document.activeElement.tagName === "BUTTON") document.activeElement.blur();
    state.keys[mapped] = true;
    e.preventDefault();
  }
});
window.addEventListener("keyup", e => {
  const mapped = keyMap[e.code];
  if (mapped) { state.keys[mapped] = false; e.preventDefault(); }
});
// Anti-scroll touch-friendly gamepad controls + slide-across D-pad support
const dpadContainer = document.getElementById("ctrl-dpad");
const dpadKeys = ["up", "down", "left", "right"];
let activeDpadPointer = null;
function setDpadDir(dir) {
  dpadKeys.forEach(k => {
    const active = k === dir;
    state.keys[k] = active;
    const el = dpadContainer && dpadContainer.querySelector("[data-btn='" + k + "']");
    if (el) el.classList.toggle("is-pressed", active);
  });
}
function hitDpadDir(clientX, clientY) {
  const el = document.elementFromPoint(clientX, clientY);
  const btn = el && el.closest && el.closest("#ctrl-dpad [data-btn]");
  return btn ? btn.dataset.btn : null;
}
if (dpadContainer) {
  dpadContainer.addEventListener("touchstart", e => { e.preventDefault(); }, { passive: false });
  dpadContainer.addEventListener("touchmove", e => { e.preventDefault(); }, { passive: false });
  dpadContainer.addEventListener("pointerdown", e => {
    const dir = hitDpadDir(e.clientX, e.clientY);
    if (!dir) return;
    e.preventDefault();
    activeDpadPointer = e.pointerId;
    try { dpadContainer.setPointerCapture(e.pointerId); } catch (_) {}
    setDpadDir(dir);
  });
  dpadContainer.addEventListener("pointermove", e => {
    if (activeDpadPointer !== e.pointerId) return;
    e.preventDefault();
    const dir = hitDpadDir(e.clientX, e.clientY);
    if (dir) setDpadDir(dir);
  });
  const clearDpad = e => {
    if (activeDpadPointer !== null && e.pointerId !== undefined && e.pointerId !== activeDpadPointer) return;
    activeDpadPointer = null;
    setDpadDir(null);
  };
  dpadContainer.addEventListener("pointerup", clearDpad);
  dpadContainer.addEventListener("pointercancel", clearDpad);
}
document.querySelectorAll("[data-btn]").forEach(btn => {
  const k = btn.dataset.btn;
  if (dpadKeys.includes(k)) return;
  btn.addEventListener("touchstart", e => { e.preventDefault(); }, { passive: false });
  btn.addEventListener("touchmove", e => { e.preventDefault(); }, { passive: false });
  btn.addEventListener("pointerdown", e => {
    e.preventDefault();
    state.keys[k] = true;
    btn.classList.add("is-pressed");
    try { btn.setPointerCapture(e.pointerId); } catch (_) {}
  });
  const releaseBtn = () => {
    state.keys[k] = false;
    btn.classList.remove("is-pressed");
  };
  btn.addEventListener("pointerup", releaseBtn);
  btn.addEventListener("pointercancel", releaseBtn);
});

// Mobile Lock Screen mode + visualViewport browser-bar detection + Quick Cart Switcher
let mobilePlayLocked = false;
function syncMobileViewportMetrics() {
  const vv = window.visualViewport;
  const vh = vv ? vv.height : window.innerHeight;
  const vw = vv ? vv.width : window.innerWidth;
  const topOff = vv ? vv.offsetTop : 0;
  const root = document.documentElement;
  root.style.setProperty("--mob-vh", Math.round(vh) + "px");
  root.style.setProperty("--mob-vw", Math.round(vw) + "px");
  root.style.setProperty("--mob-top", Math.round(topOff) + "px");
  document.body.classList.toggle("mobile-landscape", vw > vh && vh <= 560);
}
if (window.visualViewport) {
  window.visualViewport.addEventListener("resize", syncMobileViewportMetrics);
  window.visualViewport.addEventListener("scroll", syncMobileViewportMetrics);
}
window.addEventListener("resize", syncMobileViewportMetrics);
window.addEventListener("orientationchange", () => setTimeout(syncMobileViewportMetrics, 60));
syncMobileViewportMetrics();

function syncMobileQuickCart() {
  const wrap = document.getElementById("mobile-quick-cart");
  if (!wrap) return;
  const pool = CAB_CART_UNBOX
    ? RETRO_GAME.chipsets.filter(x => cartBoxState[x.id] && cartBoxState[x.id].status === "unboxed")
    : RETRO_GAME.chipsets;
  const hsChk = document.getElementById("chk-mobile-hotswap");
  const hsWrap = hsChk && hsChk.closest(".mobile-hotswap-chk");
  if (hsWrap) hsWrap.style.display = pool.length > 1 ? "" : "none";
  wrap.innerHTML = "";
  if (pool.length === 0) {
    const hint = document.createElement("button");
    hint.type = "button";
    hint.className = "mobile-qc-hint";
    hint.textContent = "📦 Open some cart boxes";
    hint.onclick = () => {
      setMobilePlayLock(false);
      const shelf = document.getElementById("side-tabs");
      if (shelf) shelf.scrollIntoView({ behavior: "smooth", block: "start" });
    };
    wrap.appendChild(hint);
    return;
  }
  if (pool.length <= 1) return;
  const toggleBtn = document.createElement("button");
  toggleBtn.type = "button";
  toggleBtn.className = "pad-btn util-btn";
  toggleBtn.textContent = "🎮 CARTS (" + pool.length + ") ▾";
  const menu = document.createElement("div");
  menu.className = "mobile-qc-menu";
  pool.forEach(c => {
    const item = document.createElement("button");
    item.type = "button";
    item.className = "mobile-qc-item" + (activeChipset && activeChipset.id === c.id ? " active" : "");
    item.innerHTML = "<span>" + c.name + "</span><span>" + (c.year || "") + "</span>";
    item.onclick = () => {
      menu.classList.remove("open");
      const chk = document.getElementById("chk-mobile-hotswap");
      const useHotSwap = chk ? chk.checked : true;
      if (useHotSwap) {
        performHotSwap(c);
      } else if (CAB_CART_UNBOX) {
        performCartInsert(c);
      } else {
        selectChipset(c, false);
      }
      syncMobileQuickCart();
    };
    menu.appendChild(item);
  });
  toggleBtn.onclick = e => {
    e.stopPropagation();
    menu.classList.toggle("open");
  };
  wrap.appendChild(toggleBtn);
  wrap.appendChild(menu);
}
function setMobilePlayLock(locked) {
  mobilePlayLocked = !!locked;
  document.documentElement.classList.toggle("mobile-play-lock", mobilePlayLocked);
  document.body.classList.toggle("mobile-play-lock", mobilePlayLocked);
  if (mobilePlayLocked) {
    syncMobileViewportMetrics();
    syncMobileQuickCart();
    window.scrollTo(0, 0);
  }
}
const btnMobileLock = document.getElementById("btn-mobile-lock");
const btnMobileUnlock = document.getElementById("btn-mobile-unlock");
if (btnMobileLock) btnMobileLock.onclick = () => setMobilePlayLock(true);
if (btnMobileUnlock) btnMobileUnlock.onclick = () => setMobilePlayLock(false);
window.addEventListener("pointerdown", () => {
  // Browsers block audio until a gesture; cabinets without a power button have no other unlock on the title screen.
  if (!audioCtx && !muted) try { audioCtx = new (window.AudioContext || window.webkitAudioContext)(); } catch (_) {}
  if (pendingVoiceText) { const t = pendingVoiceText; pendingVoiceText = null; playRetroVoice(t); }
});
function rebootConsole() {
  state.score = 0;
  state.mode = RETRO_GAME.startIsMenu ? 0 : 1;
  state.paused = false;
  state.titleTick = 0;
  state.titleCursor = 0;
  state.titleSparks = [];
  if (rpg.active) rpgInit();
  if (consolePowerOn && cartInserted) {
    selectMusic(RETRO_GAME.menu.music, true);
  }
}
function syncCabinetUi() {
  if (typeof syncMobileQuickCart === "function") syncMobileQuickCart();
  const led = document.getElementById("power-led");
  if (led) led.classList.toggle("off", !consolePowerOn);
  const pwrBtn = document.getElementById("btn-power");
  const pwrTxt = document.getElementById("pwr-text");
  if (pwrBtn) pwrBtn.classList.toggle("on", consolePowerOn);
  if (pwrTxt) pwrTxt.textContent = consolePowerOn ? "POWER ON" : "POWER OFF";
  const cartShell = document.getElementById("cart-shell");
  const cartBtn = document.getElementById("btn-cart");
  if (cartShell) cartShell.classList.toggle("inserted", cartInserted);
  if (cartBtn) cartBtn.textContent = cartInserted ? "⏏ EJECT CARTRIDGE" : "⬇ INSERT CARTRIDGE";
  document.querySelectorAll("#side-tabs .shelf-cart").forEach(sc => {
    const st = cartBoxState[sc.dataset.id];
    const inTrashBox = !!(CAB_CART_UNBOX && st && (st.status === "binned_sealed" || st.status === "binned_reboxed"));
    sc.classList.toggle("in-console", (cartInserted && sc.dataset.id === activeChipset.id) || flyingBackIds.has(sc.dataset.id) || waitingCartId === sc.dataset.id || inTrashBox);
  });
  renderTopCartDeck(false);
  const { blowBtn } = ensureCartFxEls();
  if (blowBtn) blowBtn.style.display = (consolePowerOn && cartInserted && cartGlitch && !cartAnimating) ? "block" : "none";
}
const pwrBtnEl = document.getElementById("btn-power");
if (pwrBtnEl) {
  pwrBtnEl.onclick = () => {
    if (!audioCtx) try { audioCtx = new (window.AudioContext || window.webkitAudioContext)(); } catch (_) {}
    consolePowerOn = !consolePowerOn;
    playMechClick(false);
    if (consolePowerOn) {
      rebootConsole();
    } else {
      powerOffFlash = 12;
      selectMusic(-1, true);
    }
    syncCabinetUi();
renderTrashBin();
  };
}
const toggleCart = () => {
  if (cartAnimating) return;
  if (!audioCtx) try { audioCtx = new (window.AudioContext || window.webkitAudioContext)(); } catch (_) {}
  if (!cartInserted) {
    if (isBoxedInShelf(activeChipset.id)) {
      openUnboxModal(activeChipset);
      return;
    }
    performCartInsert(activeChipset);
  } else {
    const prev = activeChipset;
    cartInserted = false;
    cartGlitch = false;
    selectMusic(-1, true);
    flyingBackIds.add(prev.id);
    syncCabinetUi();
renderTrashBin();
    playCartEjectVisual(prev, () => {
      flyCartBackToBin(prev, () => syncCabinetUi());
    });
  }
};
const cartBtnEl = document.getElementById("btn-cart");
const cartShellEl = document.getElementById("cart-shell");
if (cartBtnEl) cartBtnEl.onclick = toggleCart;
if (cartShellEl) cartShellEl.onclick = toggleCart;
syncCabinetUi();
renderTrashBin();

const doResetClick = (btn) => {
  if (!audioCtx) try { audioCtx = new (window.AudioContext || window.webkitAudioContext)(); } catch (_) {}
  playMechClick(true);
  if (btn) {
    btn.classList.add("pressed");
    setTimeout(() => btn.classList.remove("pressed"), 140);
  }
  rebootConsole();
};
const utilResetEl = document.getElementById("btn-reset");
if (utilResetEl) utilResetEl.onclick = () => doResetClick(utilResetEl);
const hwResetEl = document.getElementById("btn-hw-reset");
if (hwResetEl) hwResetEl.onclick = () => doResetClick(hwResetEl);
document.getElementById("btn-mute").onclick = (e) => { muted = !muted; e.target.textContent = muted ? "SFX: OFF" : "SFX: ON"; };
document.getElementById("btn-crt").onclick = (e) => {
  crtEnabled = !crtEnabled;
  e.target.textContent = crtEnabled ? "CRT: ON" : "CRT: OFF";
  const bz = document.getElementById("screen-bezel");
  if (bz) bz.classList.toggle("crt-on", crtEnabled);
};
document.getElementById("btn-tv").onclick = (e) => {
  tvScale = !tvScale;
  e.target.textContent = tvScale ? "TV 4:3: ON" : "TV 4:3: OFF";
  updateCanvasAspect();
};
const cabinetStage = document.getElementById("cabinet-stage");
const fullBtn = document.getElementById("btn-full");
function syncFullBtn() {
  const isFull = !!(document.fullscreenElement || document.webkitFullscreenElement);
  if (fullBtn) fullBtn.textContent = isFull ? "EXIT FULLSCREEN" : "FULLSCREEN";
}
if (fullBtn && cabinetStage) {
  fullBtn.onclick = () => {
    const isFull = !!(document.fullscreenElement || document.webkitFullscreenElement);
    if (isFull) {
      if (document.exitFullscreen) document.exitFullscreen();
      else if (document.webkitExitFullscreen) document.webkitExitFullscreen();
    } else {
      if (cabinetStage.requestFullscreen) cabinetStage.requestFullscreen();
      else if (cabinetStage.webkitRequestFullscreen) cabinetStage.webkitRequestFullscreen();
    }
  };
  document.addEventListener("fullscreenchange", syncFullBtn);
  document.addEventListener("webkitfullscreenchange", syncFullBtn);
}

const baseTickRate = Math.max(15, Math.min(120, Number(RETRO_GAME.tickRate) || 60));
const defaultSpeed = Math.max(0.25, Math.min(4.0, Number(RETRO_GAME.speed) || 1.0));
const minDialSpeed = Math.min(0.5, defaultSpeed);
const maxDialSpeed = Math.max(2.0, defaultSpeed);
let gameSpeed = defaultSpeed;
const speedDial = document.getElementById("speed-dial");
const speedValue = document.getElementById("speed-value");
const speedReset = document.getElementById("speed-reset");
if (speedDial) {
  speedDial.min = minDialSpeed.toFixed(2);
  speedDial.max = maxDialSpeed.toFixed(2);
}
function applyGameSpeed(next) {
  const clamped = Math.round(Math.max(minDialSpeed, Math.min(maxDialSpeed, Number(next) || defaultSpeed)) * 100) / 100;
  gameSpeed = clamped;
  if (speedDial) speedDial.value = String(clamped);
  if (speedValue) speedValue.textContent = clamped.toFixed(1) + "x";
}
applyGameSpeed(defaultSpeed);
if (speedDial) {
  speedDial.addEventListener("input", () => applyGameSpeed(speedDial.value));
  speedDial.addEventListener("change", () => speedDial.blur());
}
if (speedReset) {
  speedReset.addEventListener("click", () => { applyGameSpeed(defaultSpeed); speedReset.blur(); });
}

let windowAutoPaused = false;
function setWindowAutoPaused(paused) {
  if (windowAutoPaused === paused) return;
  windowAutoPaused = paused;
  if (paused) {
    Object.keys(state.keys).forEach(k => { state.keys[k] = false; });
    tickAccumulator = 0;
    if (audioCtx && audioCtx.state === "running") {
      try { audioCtx.suspend(); } catch (_) {}
    }
  } else {
    lastFrameTime = null;
    tickAccumulator = 0;
    if (audioCtx && audioCtx.state === "suspended") {
      try { audioCtx.resume(); } catch (_) {}
    }
  }
}
window.addEventListener("blur", () => setWindowAutoPaused(true));
window.addEventListener("focus", () => { if (!document.hidden) setWindowAutoPaused(false); });
document.addEventListener("visibilitychange", () => setWindowAutoPaused(document.hidden));

let lastFrameTime = null;
let tickAccumulator = 0;
function loop(now) {
  if (windowAutoPaused) {
    lastFrameTime = now;
    tickAccumulator = 0;
    render();
    requestAnimationFrame(loop);
    return;
  }
  if (lastFrameTime === null) lastFrameTime = now;
  const dt = Math.min(Math.max((now - lastFrameTime) / 1000, 0), 0.1);
  lastFrameTime = now;
  tickAccumulator += dt * baseTickRate * gameSpeed;
  let steps = 0;
  while (tickAccumulator >= 1 && steps < 5) {
    tick();
    tickAccumulator -= 1;
    steps++;
  }
  if (steps >= 5 && tickAccumulator > 1) tickAccumulator = 0;
  render();
  requestAnimationFrame(loop);
}
requestAnimationFrame(loop);
document.documentElement.dataset.runeGameState = "ready";
try { if (window.parent && window.parent !== window) window.parent.postMessage({ type: "rune-game-ready" }, "*"); } catch (_) {}
