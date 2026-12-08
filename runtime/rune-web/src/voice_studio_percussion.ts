import { getAudioContext, parseNoteToFreq } from './audio';
import { playModeledVoice, validateVoice } from './voice_synth';
import { bindKnobDrag, paintKnob } from './voice_studio_knobs';
import { downloadRune } from './voice_studio_download';
import { bindVoicePatchEditor } from './voice_studio_patch_editor';
import { importPercussion, percussionImports } from './voice_studio_percussion_import';
import { editVoice, voiceSectionName } from './voice_studio_patch';
import type { VoiceDefinition } from './types';
import {
  addDrum, defaultDrumTempo, drumChoices, drumKitLimit, drumKitSource, drumKitVolume, drumNote, drumStepCount, drumStepDuration,
  drumVoice, newDrumKit, renameDrum, type Drum, type DrumSettings,
} from './voice_studio_percussion_patch';

const demo: Record<string, number[]> = {
  kick: [0, 6, 8, 14], snare: [4, 12], hat: [0, 2, 4, 6, 8, 10, 12, 14], clap: [12], tom: [15],
};

export function bindPercussion(
  panel: HTMLElement, showStatus: (text: string) => void, showPadCount: (count: number) => void,
): { stop: () => void; padCount: () => number } {
  const padBank = panel.querySelector<HTMLElement>('[data-drum-pads]')!;
  const grid = panel.querySelector<HTMLElement>('[data-drum-grid]')!;
  const drumLabel = panel.querySelector<HTMLElement>('[data-drum-label]')!;
  const tempo = panel.querySelector<HTMLInputElement>('[data-drum-tempo]')!;
  const name = panel.querySelector<HTMLInputElement>('[data-kit-name]')!;
  const play = panel.querySelector<HTMLButtonElement>('[data-drum-play]')!;
  const code = panel.querySelector<HTMLTextAreaElement>('[data-kit-code]')!;
  const type = panel.querySelector<HTMLSelectElement>('[data-drum-type]')!;
  const add = panel.querySelector<HTMLButtonElement>('[data-add-drum]')!;
  const remove = panel.querySelector<HTMLButtonElement>('[data-remove-drum]')!;
  const duplicate = panel.querySelector<HTMLButtonElement>('[data-duplicate-drum]')!;
  const newName = panel.querySelector<HTMLInputElement>('[data-new-pad-name]')!;
  const padName = panel.querySelector<HTMLInputElement>('[data-pad-name]')!;
  const copy = panel.querySelector<HTMLButtonElement>('[data-copy-kit]')!;
  const save = panel.querySelector<HTMLButtonElement>('[data-save-kit]')!;
  const restoreBeat = panel.querySelector<HTMLButtonElement>('[data-drum-demo]')!;
  type.replaceChildren(...drumChoices().map(drum => new Option(drum.label, drum.kind)));
  type.value = 'kick';
  const knobs = Array.from(panel.querySelectorAll<HTMLInputElement>('[data-drum-quick] [data-setting]'));
  let drums = newDrumKit();
  let voices: Array<VoiceDefinition | null> = drums.map(drumVoice);
  let demoSteps = drums.map(drum => demo[drum.id]);
  let steps = demoSteps.map(pattern => new Set(pattern));
  const cells: HTMLButtonElement[][] = [];
  const pads: HTMLButtonElement[] = [];
  const lanes: HTMLButtonElement[] = [];
  const monitors: Array<Array<{ mute: HTMLButtonElement; solo: HTMLButtonElement }>> = [];
  const beatLabels: HTMLElement[] = [];
  const muted = new Set<Drum>();
  const soloed = new Set<Drum>();
  const channels = new Map<Drum, GainNode>();
  let selected = 0;
  let draft = editVoice(drumVoice(drums[0]));
  let current = -1;
  let timer: ReturnType<typeof setInterval> | undefined;
  let mix: GainNode | undefined;
  let patternName: string | undefined;

  const bpm = () => Math.round(Math.min(240, Math.max(40, tempo.valueAsNumber || defaultDrumTempo)));
  const kitName = () => voiceSectionName(name.value);
  function updateSource(): void {
    const valid = voices.every(voice => voice !== null);
    copy.disabled = save.disabled = !valid;
    code.value = valid ? drumKitSource(kitName(), drums, steps, bpm(), patternName) : '';
  }

  const advanced = bindVoicePatchEditor(
    panel.querySelector<HTMLElement>('[data-voice-patch-editor]')!, () => draft, () => {
      const drum = drums[selected];
      drum.patch = draft;
      refreshQuickControls();
      refreshDrumVoice();
    },
  );

  function refreshDrumVoice(): void {
    const drum = drums[selected];
    const wasInvalid = voices[selected] === null;
    try {
      const voice = drumVoice(drum);
      validateVoice(voice);
      voices[selected] = voice;
      if (wasInvalid) showStatus('Ready');
    } catch (error) {
      voices[selected] = null;
      showStatus(`${drum.label}: ${error instanceof Error ? error.message : 'Invalid voice'}`);
    }
    updateSource();
  }

  function readout(knob: HTMLInputElement): void {
    const key = knob.dataset.setting as keyof DrumSettings;
    const value = knob.valueAsNumber;
    const label = key === 'pitch' ? drumNote(value) : key === 'tone' ? `${value} Hz` : undefined;
    paintKnob(knob, label);
  }

  function refreshQuickControls(): void {
    const drum = drums[selected];
    for (const knob of knobs) {
      const key = knob.dataset.setting as keyof DrumSettings;
      knob.closest<HTMLElement>('.knob')!.hidden = !!drum.patch && key !== 'pitch';
      knob.valueAsNumber = drum[key];
      readout(knob);
    }
  }

  function select(row: number, force = false): void {
    const changed = selected !== row || force;
    selected = row;
    drumLabel.textContent = drums[row].label;
    padName.value = drums[row].label;
    for (const [index, pad] of pads.entries()) pad.setAttribute('aria-pressed', String(row === index));
    refreshQuickControls();
    if (changed) {
      draft = drums[row].patch ?? editVoice(drumVoice(drums[row]));
      advanced.refresh(true);
    }
  }

  function isAudible(drum: Drum): boolean {
    return !muted.has(drum) && (!soloed.size || soloed.has(drum));
  }

  function refreshMonitoring(): void {
    for (const [row, drum] of drums.entries()) {
      for (const { mute, solo } of monitors[row]) {
        mute.setAttribute('aria-pressed', String(muted.has(drum)));
        solo.setAttribute('aria-pressed', String(soloed.has(drum)));
      }
      pads[row].classList.toggle('is-silenced', !isAudible(drum));
      const channel = channels.get(drum);
      if (channel) channel.gain.setTargetAtTime(isAudible(drum) ? 1 : 0, channel.context.currentTime, .005);
    }
  }

  function output(audio: AudioContext, drum: Drum): GainNode {
    if (!mix) {
      mix = audio.createGain();
      mix.gain.value = drumKitVolume;
      mix.connect(audio.destination);
    }
    let channel = channels.get(drum);
    if (!channel) {
      channel = audio.createGain();
      channel.connect(mix);
      channels.set(drum, channel);
    }
    return channel;
  }

  function hit(audio: AudioContext, row: number, time: number, duration: number): void {
    const drum = drums[row];
    const voice = voices[row];
    if (voice && isAudible(drum)) {
      playModeledVoice(audio, voice, parseNoteToFreq(drumNote(drum.pitch)), time, duration, output(audio, drum));
    }
  }

  function audition(row: number): void {
    select(row);
    const audio = getAudioContext();
    if (audio) hit(audio, row, audio.currentTime, drumStepDuration(bpm()));
    else showStatus('Web Audio is unavailable');
  }

  function markColumn(step: number, active: boolean): void {
    if (step < 0) return;
    beatLabels[step].classList.toggle('is-current', active);
    for (const row of cells) row[step].classList.toggle('is-current', active);
  }

  function stop(): void {
    clearInterval(timer);
    timer = undefined;
    mix?.disconnect();
    mix = undefined;
    for (const channel of channels.values()) channel.disconnect();
    channels.clear();
    markColumn(current, false);
    current = -1;
    play.textContent = '▶ Play beat';
    play.setAttribute('aria-pressed', 'false');
  }

  function start(): void {
    const audio = getAudioContext();
    if (!audio) { showStatus('Web Audio is unavailable'); return; }
    const duration = drumStepDuration(bpm());
    const origin = audio.currentTime + .035;
    let scheduled = 0;
    play.textContent = '❚❚ Stop loop';
    play.setAttribute('aria-pressed', 'true');
    const tick = () => {
      const position = Math.floor((audio.currentTime - origin) / duration);
      const step = position < 0 ? -1 : position % drumStepCount;
      if (step !== current) {
        markColumn(current, false);
        markColumn(step, true);
        current = step;
      }
      scheduled = Math.max(scheduled, position + 1);
      while (origin + scheduled * duration < audio.currentTime + .08) {
        const column = scheduled % drumStepCount;
        const time = origin + scheduled++ * duration;
        steps.forEach((pattern, row) => {
          if (pattern.has(column)) hit(audio, row, time, duration);
        });
      }
    };
    tick();
    timer = setInterval(tick, 25);
  }

  function button(text = ''): HTMLButtonElement {
    const result = document.createElement('button');
    result.type = 'button';
    result.textContent = text;
    return result;
  }

  function monitorButton(drum: Drum, label: 'Mute' | 'Solo', states: Set<Drum>, compact: boolean): HTMLButtonElement {
    const control = button(compact ? label[0] : label);
    control.className = 'drum-' + label.toLowerCase();
    control.setAttribute('aria-label', `${label} ${drum.label}`);
    control.title = label;
    control.addEventListener('click', () => {
      if (!states.delete(drum)) states.add(drum);
      refreshMonitoring();
    });
    return control;
  }

  function monitorControls(drum: Drum, row: number, compact = false): HTMLElement {
    const mute = monitorButton(drum, 'Mute', muted, compact);
    const solo = monitorButton(drum, 'Solo', soloed, compact);
    monitors[row].push({ mute, solo });
    const controls = document.createElement('div');
    controls.className = compact ? 'drum-monitor drum-monitor-compact' : 'drum-monitor';
    controls.append(mute, solo);
    return controls;
  }

  function renderPads(): void {
    padBank.replaceChildren();
    grid.replaceChildren();
    pads.length = lanes.length = cells.length = beatLabels.length = 0;
    monitors.length = 0;
    grid.append(document.createElement('span'));
    for (let step = 0; step < drumStepCount; step++) {
      const beat = document.createElement('span');
      beat.className = 'beat-number';
      beat.textContent = step % 4 === 0 ? String(step / 4 + 1) : '·';
      beatLabels.push(beat);
      grid.append(beat);
    }
    drums.forEach((drum, row) => {
      const pad = button(drum.label);
      pad.className = 'drum-pad';
      pad.dataset.drumKind = drum.kind;
      if (row < 9) {
        pad.setAttribute('aria-keyshortcuts', String(row + 1));
        const shortcut = document.createElement('kbd');
        shortcut.textContent = String(row + 1);
        pad.append(shortcut);
      }
      pad.addEventListener('click', () => audition(row));
      pads.push(pad);
      monitors.push([]);
      const card = document.createElement('div');
      card.className = 'drum-pad-card';
      card.append(pad, monitorControls(drum, row));
      padBank.append(card);

      const lane = button(drum.label);
      lane.className = 'drum-lane';
      lane.setAttribute('aria-label', `Play ${drum.label}`);
      lane.addEventListener('click', () => audition(row));
      lanes.push(lane);
      const laneHeader = document.createElement('div');
      laneHeader.className = 'drum-lane-header';
      laneHeader.append(lane, monitorControls(drum, row, true));
      grid.append(laneHeader);
      const column: HTMLButtonElement[] = [];
      for (let step = 0; step < drumStepCount; step++) {
        const cell = button();
        cell.className = 'step-cell drum-step' + (step % 4 === 0 ? ' is-beat' : '');
        cell.dataset.drumKind = drum.kind;
        cell.setAttribute('aria-label', `${drum.label}, step ${step + 1}`);
        cell.setAttribute('aria-pressed', String(steps[row].has(step)));
        cell.tabIndex = row === 0 && step === 0 ? 0 : -1;
        cell.addEventListener('focus', () => {
          const previous = grid.querySelector<HTMLElement>('.drum-step[tabindex="0"]');
          if (previous) previous.tabIndex = -1;
          cell.tabIndex = 0;
        });
        cell.addEventListener('keydown', event => {
          const target = { ArrowLeft: cells[row][step - 1], ArrowRight: cells[row][step + 1],
            ArrowUp: cells[row - 1]?.[step], ArrowDown: cells[row + 1]?.[step] }[event.key];
          if (target) { event.preventDefault(); target.focus(); }
        });
        cell.addEventListener('click', () => {
          if (!steps[row].delete(step)) {
            steps[row].add(step);
            if (timer === undefined) audition(row);
          }
          cell.setAttribute('aria-pressed', String(steps[row].has(step)));
          updateSource();
        });
        column.push(cell);
        grid.append(cell);
      }
      cells.push(column);
    });
    markColumn(current, true);
    select(selected, true);
    refreshMonitoring();
    add.disabled = duplicate.disabled = drums.length >= drumKitLimit;
    remove.disabled = drums.length === 1;
    showPadCount(drums.length);
    updateSource();
  }

  function finishAdd(): void {
    voices.push(null);
    steps.push(new Set());
    demoSteps.push([]);
    selected = drums.length - 1;
    refreshDrumVoice();
    renderPads();
    pads[selected].focus();
  }

  add.addEventListener('click', () => {
    if (!addDrum(drums, type.value, newName.value)) return;
    newName.value = '';
    finishAdd();
  });
  duplicate.addEventListener('click', () => {
    const { kind, label, pitch, decay, tone, snap, level, patch } = drums[selected];
    const drum = addDrum(drums, kind, label);
    if (!drum) return;
    Object.assign(drum, { pitch, decay, tone, snap, level, patch: patch && structuredClone(patch) });
    finishAdd();
  });
  padName.addEventListener('change', () => {
    const drum = drums[selected];
    renameDrum(drums, drum, padName.value);
    select(selected);
    pads[selected].firstChild!.textContent = drum.label;
    lanes[selected].textContent = drum.label;
    lanes[selected].setAttribute('aria-label', `Play ${drum.label}`);
    for (const { mute, solo } of monitors[selected]) {
      mute.setAttribute('aria-label', `Mute ${drum.label}`);
      solo.setAttribute('aria-label', `Solo ${drum.label}`);
    }
    cells[selected].forEach((cell, step) => cell.setAttribute('aria-label', `${drum.label}, step ${step + 1}`));
    updateSource();
  });
  padName.addEventListener('keydown', event => {
    if (event.key === 'Enter') padName.blur();
  });
  remove.addEventListener('click', () => {
    if (drums.length === 1) return;
    const [drum] = drums.splice(selected, 1);
    muted.delete(drum);
    soloed.delete(drum);
    channels.get(drum)?.disconnect();
    channels.delete(drum);
    voices.splice(selected, 1);
    steps.splice(selected, 1);
    demoSteps.splice(selected, 1);
    selected = Math.min(selected, drums.length - 1);
    renderPads();
    pads[selected].focus();
  });

  for (const knob of knobs) {
    bindKnobDrag(knob);
    knob.addEventListener('input', () => {
      const key = knob.dataset.setting as keyof DrumSettings;
      const drum = drums[selected];
      drum[key] = knob.valueAsNumber;
      readout(knob);
      if (key === 'pitch') {
        updateSource();
        return;
      }
      draft = editVoice(drumVoice(drum));
      advanced.refresh(true);
      refreshDrumVoice();
    });
  }
  play.addEventListener('click', () => timer === undefined ? start() : stop());
  panel.querySelector('[data-drum-stop]')?.addEventListener('click', stop);
  for (const mode of ['clear', 'demo'] as const) {
    panel.querySelector(`[data-drum-${mode}]`)?.addEventListener('click', () => {
      cells.forEach((row, index) => {
        steps[index] = new Set(mode === 'demo' ? demoSteps[index] : []);
        row.forEach((cell, step) => cell.setAttribute('aria-pressed', String(steps[index].has(step))));
      });
      updateSource();
    });
  }
  tempo.addEventListener('input', updateSource);
  tempo.addEventListener('change', () => {
    tempo.value = String(bpm());
    if (timer !== undefined) { stop(); start(); }
    updateSource();
  });
  name.addEventListener('input', updateSource);
  save.addEventListener('click', () =>
    downloadRune(code.value, kitName().replace(/\//g, '-')));
  copy.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(code.value);
      showStatus('Copied drum kit');
    } catch {
      code.focus();
      code.select();
      showStatus('Kit source selected for copying');
    }
  });
  const importSource = panel.querySelector<HTMLTextAreaElement>('[data-kit-import]')!;
  const importFile = panel.querySelector<HTMLInputElement>('[data-kit-file]')!;
  const importChoice = panel.querySelector<HTMLSelectElement>('[data-kit-choice]')!;
  const importStatus = panel.querySelector<HTMLElement>('[data-kit-import-status]')!;
  let importRequest = 0;
  function readImport() {
    importStatus.textContent = '';
    importChoice.replaceChildren();
    importChoice.hidden = true;
    if (!importSource.value.trim()) return;
    try {
      const draft = percussionImports(importSource.value);
      importChoice.replaceChildren(...draft.choices.map((choice, index) => new Option(choice.label, String(index))));
      importChoice.hidden = draft.choices.length < 2;
      return draft;
    } catch (error) {
      importStatus.textContent = error instanceof Error ? error.message : 'Could not read kit Rune source';
    }
  }
  let kitImport: ReturnType<typeof readImport>;
  importSource.addEventListener('input', () => {
    importRequest++;
    kitImport = readImport();
  });
  importFile.addEventListener('change', async () => {
    const file = importFile.files?.[0];
    if (!file) return;
    const request = ++importRequest;
    importFile.value = '';
    kitImport = undefined;
    importChoice.hidden = true;
    importStatus.textContent = 'Reading Rune source…';
    try {
      const source = await file.text();
      if (request !== importRequest) return;
      importSource.value = source;
      kitImport = readImport();
    } catch {
      if (request === importRequest) importStatus.textContent = 'Could not read the selected Rune file';
    }
  });
  panel.querySelector('[data-import-kit]')?.addEventListener('click', () => {
    const choice = kitImport?.choices[Number(importChoice.value)];
    if (!kitImport || !choice) {
      if (!importStatus.textContent) importStatus.textContent = 'Paste or choose a Rune file with an @Kit declaration';
      return;
    }
    try {
      const imported = importPercussion(kitImport, choice);
      const importedVoices = imported.drums.map(drumVoice);
      stop();
      muted.clear();
      soloed.clear();
      drums = imported.drums;
      voices = importedVoices;
      steps = imported.steps;
      demoSteps = steps.map(hits => [...hits]);
      restoreBeat.textContent = 'Restore imported beat';
      selected = 0;
      name.value = imported.name;
      patternName = imported.patternName === imported.name ? undefined : imported.patternName;
      tempo.value = String(imported.tempo);
      newName.value = '';
      renderPads();
      showStatus('Ready');
      importStatus.textContent = `Imported @Kit/${imported.name} with ${drums.length} ${drums.length === 1 ? 'pad' : 'pads'}`;
    } catch (error) {
      importStatus.textContent = error instanceof Error ? error.message : 'Invalid drum kit';
    }
  });
  window.addEventListener('keydown', event => {
    if (panel.hidden || event.repeat || event.ctrlKey || event.altKey || event.metaKey || event.isComposing) return;
    if (event.target instanceof HTMLElement &&
        event.target.closest('input:not([type=range]), select, textarea, [contenteditable]')) return;
    const match = /^(?:Digit|Numpad)([1-9])$/.exec(event.code);
    if (match && Number(match[1]) <= drums.length) {
      event.preventDefault();
      audition(Number(match[1]) - 1);
    }
  });
  window.addEventListener('pagehide', stop);
  document.addEventListener('visibilitychange', () => { if (document.hidden) stop(); });

  renderPads();
  return { stop, padCount: () => drums.length };
}
