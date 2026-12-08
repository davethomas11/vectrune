import { buildMusicEffectsBus, getAudioContext } from './audio';
import { holdModeledVoice, playModeledVoice } from './voice_synth';
import type { MusicEffectsConfig, VoiceDefinition } from './types';

const pitches = ['C4', 'C♯4', 'D4', 'D♯4', 'E4', 'F4', 'F♯4', 'G4', 'G♯4', 'A4', 'A♯4', 'B4', 'C5'];
const shortcuts = 'AWSEDFTGYHUJK';
const steps = 16;
const demo = [[0, 4, 7], [], [7], [], [9], [], [7], [4], [5, 9], [], [12], [], [7, 11], [], [9], [7]];
const hertz = (pitch: number) => 440 * 2 ** ((pitch - 9) / 12);
export const voiceRollTempo = (value: number): number => Math.min(240, Math.max(40, value || 104));

export function bindVoiceRoll(
  root: HTMLElement, getVoice: () => VoiceDefinition | null, showStatus: (text: string) => void,
  scope: (analyser: AnalyserNode) => void,
  getEffects: () => MusicEffectsConfig,
): {
  stop: () => void;
  updateEffects: (immediate?: boolean) => void;
  updateTempo: (refreshEffects?: boolean) => void;
  filterPhase: () => number | undefined;
} {
  const grid = root.querySelector<HTMLElement>('[data-roll]')!;
  const tempo = root.querySelector<HTMLInputElement>('[data-tempo]')!;
  const play = root.querySelector<HTMLButtonElement>('[data-transport=play]')!;
  const held = new Map<string, { pitch: number; release: () => void }>();
  const keys: HTMLButtonElement[] = [];
  const cells: HTMLButtonElement[][] = Array.from({ length: steps }, () => []);
  const headers: HTMLElement[] = [];
  const notes = demo.map(chord => new Set(chord));
  let analyser: AnalyserNode | undefined;
  let previewInput: GainNode | undefined;
  let effectsBus: ReturnType<typeof buildMusicEffectsBus> = null;
  let effectChange: ReturnType<typeof setTimeout> | undefined;
  let bus: GainNode | undefined;
  let timer: ReturnType<typeof setInterval> | undefined;
  let origin = 0;
  let duration = 0;
  let scheduled = 0;
  let current = -1;

  function connectEffects(input: GainNode, meter: AnalyserNode, start = input.context.currentTime): void {
    input.disconnect();
    effectsBus?.cleanup();
    effectsBus = buildMusicEffectsBus(input.context as AudioContext, { effects: getEffects() }, ['lead'], meter,
      { start, bpm: voiceRollTempo(tempo.valueAsNumber) });
    input.connect(effectsBus?.channelGains.lead ?? meter);
  }

  function output(audio: AudioContext, syncStart?: number): GainNode {
    if (!analyser) {
      analyser = audio.createAnalyser();
      analyser.fftSize = 2048;
      const compressor = audio.createDynamicsCompressor();
      analyser.connect(compressor);
      compressor.connect(audio.destination);
      scope(analyser);
    }
    if (!previewInput) {
      previewInput = audio.createGain();
      connectEffects(previewInput, analyser, syncStart);
    } else if (syncStart !== undefined) {
      connectEffects(previewInput, analyser, syncStart);
    }
    return previewInput;
  }

  function updateKey(pitch: number): void {
    keys[pitch].classList.toggle('is-playing', [...held.values()].some(note => note.pitch === pitch));
  }

  function press(id: string, pitch: number): void {
    if (held.has(id)) return;
    const voice = getVoice();
    if (!voice) return;
    const audio = getAudioContext();
    if (!audio) { showStatus('Web Audio is unavailable'); return; }
    const release = holdModeledVoice(audio, voice, hertz(pitch), output(audio), .42);
    held.set(id, { pitch, release });
    updateKey(pitch);
  }

  function release(id: string): void {
    const note = held.get(id);
    if (!note) return;
    note.release();
    held.delete(id);
    updateKey(note.pitch);
  }

  function paintNotes(): void {
    cells.forEach((column, step) => column.forEach((cell, pitch) => {
      cell.setAttribute('aria-pressed', String(notes[step].has(pitch)));
    }));
  }

  function markColumn(step: number, on: boolean): void {
    if (step < 0) return;
    headers[step].classList.toggle('is-current', on);
    cells[step].forEach(cell => cell.classList.toggle('is-current', on));
  }

  function stop(): void {
    if (timer !== undefined) clearInterval(timer);
    timer = undefined;
    bus?.disconnect();
    bus = undefined;
    markColumn(current, false);
    current = -1;
    play.setAttribute('aria-pressed', 'false');
    play.textContent = '▶ Play';
  }

  function stopAll(): void {
    stop();
    for (const id of held.keys()) release(id);
  }

  function start(refreshEffects = false): void {
    if (!getVoice()) return;
    const audio = getAudioContext();
    if (!audio) { showStatus('Web Audio is unavailable'); return; }
    const bpm = voiceRollTempo(tempo.valueAsNumber);
    tempo.value = String(bpm);
    duration = 60 / bpm / 4;
    origin = audio.currentTime + .035;
    const mix = audio.createGain();
    const restartLfo = refreshEffects || getEffects().filter?.lfo?.division;
    mix.connect(output(audio, restartLfo ? origin : undefined));
    bus = mix;
    scheduled = 0;
    play.setAttribute('aria-pressed', 'true');
    play.textContent = '❚❚ Stop loop';

    const tick = () => {
      const position = Math.floor((audio.currentTime - origin) / duration);
      const step = position < 0 ? -1 : position % steps;
      if (step !== current) {
        markColumn(current, false);
        markColumn(step, true);
        current = step;
      }
      // Skip missed steps after a stalled event loop instead of playing a burst.
      scheduled = Math.max(scheduled, position + 1);
      while (origin + scheduled * duration < audio.currentTime + .08) {
        const chord = notes[scheduled % steps];
        const time = origin + scheduled++ * duration;
        if (!chord.size) continue;
        const voice = getVoice();
        if (!voice) continue;
        for (const pitch of chord) {
          playModeledVoice(audio, voice, hertz(pitch), time, duration * .92, mix, .62 / Math.sqrt(chord.size));
        }
      }
    };
    tick();
    timer = setInterval(tick, 25);
  }

  grid.append(document.createElement('span'));
  for (let step = 0; step < steps; step++) {
    const label = document.createElement('span');
    label.className = 'beat-number';
    label.textContent = step % 4 === 0 ? String(step / 4 + 1) : '·';
    headers.push(label);
    grid.append(label);
  }

  for (let pitch = pitches.length - 1; pitch >= 0; pitch--) {
    const note = pitches[pitch];
    const sharp = note.includes('♯') ? ' is-sharp' : '';
    const key = document.createElement('button');
    key.type = 'button';
    key.className = 'piano-key' + sharp;
    key.setAttribute('aria-label', `Play ${note}`);
    key.setAttribute('aria-keyshortcuts', shortcuts[pitch]);
    for (const text of [note, shortcuts[pitch]]) {
      const label = document.createElement('span');
      label.textContent = text;
      key.append(label);
    }
    key.addEventListener('pointerdown', event => {
      if (event.button !== 0) return;
      key.setPointerCapture(event.pointerId);
      press(`pointer:${event.pointerId}`, pitch);
    });
    for (const event of ['pointerup', 'pointercancel', 'lostpointercapture'] as const) {
      key.addEventListener(event, pointer => release(`pointer:${pointer.pointerId}`));
    }
    key.addEventListener('click', event => {
      if (event.detail !== 0) return;
      const id = `button:${pitch}`;
      press(id, pitch);
      setTimeout(() => release(id), 220);
    });
    keys[pitch] = key;
    grid.append(key);

    for (let step = 0; step < steps; step++) {
      const cell = document.createElement('button');
      cell.type = 'button';
      cell.className = 'step-cell' + sharp + (step % 4 === 0 ? ' is-beat' : '');
      cell.setAttribute('aria-label', `${note}, step ${step + 1}`);
      cell.tabIndex = pitch === 12 && step === 0 ? 0 : -1;
      cell.addEventListener('focus', () => {
        const previous = grid.querySelector<HTMLElement>('.step-cell[tabindex="0"]');
        if (previous) previous.tabIndex = -1;
        cell.tabIndex = 0;
      });
      cell.addEventListener('keydown', event => {
        const next = { ArrowLeft: cells[step - 1]?.[pitch], ArrowRight: cells[step + 1]?.[pitch],
          ArrowUp: cells[step][pitch + 1], ArrowDown: cells[step][pitch - 1] }[event.key];
        if (!next) return;
        event.preventDefault();
        next.focus();
      });
      cell.addEventListener('click', () => {
        if (notes[step].delete(pitch)) { cell.setAttribute('aria-pressed', 'false'); return; }
        notes[step].add(pitch);
        cell.setAttribute('aria-pressed', 'true');
        const voice = getVoice();
        const audio = voice && getAudioContext();
        if (audio) playModeledVoice(audio, voice, hertz(pitch), audio.currentTime, .19, output(audio), .42);
      });
      cells[step][pitch] = cell;
      grid.append(cell);
    }
  }
  paintNotes();

  play.addEventListener('click', () => timer === undefined ? start() : stop());
  root.querySelector('[data-transport=stop]')?.addEventListener('click', stopAll);
  root.querySelector('[data-transport=clear]')?.addEventListener('click', () => {
    notes.forEach(chord => chord.clear());
    paintNotes();
  });
  root.querySelector('[data-transport=demo]')?.addEventListener('click', () => {
    demo.forEach((chord, step) => { notes[step] = new Set(chord); });
    paintNotes();
  });
  function updateTempo(refreshEffects = false): void {
    tempo.value = String(voiceRollTempo(tempo.valueAsNumber));
    if (timer !== undefined) { stop(); start(refreshEffects); }
    else if (refreshEffects || getEffects().filter?.lfo?.division) updateEffects(true);
  }
  tempo.addEventListener('change', () => updateTempo());

  window.addEventListener('keydown', event => {
    if (root.hidden || event.ctrlKey || event.altKey || event.metaKey || event.isComposing) return;
    if (event.target instanceof HTMLElement &&
        event.target.closest('input:not([type=range]):not([type=checkbox]), select, textarea, [contenteditable]')) return;
    const code = /^Key([A-Z])$/.exec(event.code)?.[1];
    const pitch = code ? shortcuts.indexOf(code) : -1;
    if (pitch < 0) return;
    event.preventDefault();
    if (!event.repeat) press(event.code, pitch);
  });
  window.addEventListener('keyup', event => release(event.code));
  window.addEventListener('blur', () => { for (const id of held.keys()) release(id); });
  function releaseOutput(): void {
    stopAll();
    clearTimeout(effectChange);
    previewInput?.disconnect();
    effectsBus?.cleanup();
    effectsBus = null;
    previewInput = undefined;
  }
  window.addEventListener('pagehide', releaseOutput);
  document.addEventListener('visibilitychange', () => { if (document.hidden) stopAll(); });

  function updateEffects(immediate = false): void {
    clearTimeout(effectChange);
    if (previewInput && analyser) {
      if (immediate) {
        connectEffects(previewInput, analyser);
        return;
      }
      effectChange = setTimeout(() => {
        if (previewInput && analyser) connectEffects(previewInput, analyser);
      }, 100);
    }
  }
  return { stop: releaseOutput, updateEffects, updateTempo, filterPhase: () => effectsBus?.filterPhase?.() };
}
