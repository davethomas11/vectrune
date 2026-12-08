import { bindKnobDrag, paintKnob } from './voice_studio_knobs';
import { downloadRune } from './voice_studio_download';
import { bindPercussion } from './voice_studio_percussion';
import { bindVoicePatchEditor } from './voice_studio_patch_editor';
import { drawPlot } from './voice_studio_plot';
import { validateVoice } from './voice_synth';
import { bindVoiceRoll, voiceRollTempo } from './voice_studio_roll';
import { filterLfoRate, filterLfoWave } from './filter_lfo';
import { importVoice, voiceImportSections } from './voice_studio_import';
import { compileVoiceEffects, importVoiceEffects, voiceEffectsDefaults, voiceEffectPreset, voiceEffectScore } from './voice_studio_effects';
import { compileVoicePatch, voicePreset, voiceSection, voiceSectionName } from './voice_studio_patch';
import type { VoiceDefinition } from './types';

type Control = HTMLInputElement | HTMLSelectElement;
type SavedPreset = { name: string; source: string; tempo: number };
const presetStorageKey = 'vectrune.voice-modeler.presets.v1';

function readSavedPresets(): SavedPreset[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(presetStorageKey) ?? '[]');
    return Array.isArray(saved) ? saved.filter(preset => preset && typeof preset.name === 'string'
      && typeof preset.source === 'string' && typeof preset.tempo === 'number') : [];
  } catch {
    return [];
  }
}

export function bindVoiceStudio(root: HTMLElement): void {
  let patch = voicePreset('aurora_pad');
  let effects = voiceEffectsDefaults();
  let voice: VoiceDefinition | null;
  const name = root.querySelector<HTMLInputElement>('[data-voice-name]')!;
  const code = root.querySelector<HTMLTextAreaElement>('[data-voice-code]')!;
  const copy = root.querySelector<HTMLButtonElement>('[data-copy-voice]')!;
  const save = root.querySelector<HTMLButtonElement>('[data-save-voice]')!;
  const saveScore = root.querySelector<HTMLButtonElement>('[data-save-score]')!;
  const preset = root.querySelector<HTMLSelectElement>('[data-preset]')!;
  const presetGroup = root.querySelector<HTMLOptGroupElement>('[data-user-presets]')!;
  const savePreset = root.querySelector<HTMLButtonElement>('[data-save-preset]')!;
  const status = root.querySelector<HTMLElement>('[data-rack-status]')!;
  const waveform = root.querySelector<HTMLCanvasElement>('[data-scope-view]')!;
  const voicePanel = root.querySelector<HTMLElement>('#voice-panel')!;
  const percussionPanel = root.querySelector<HTMLElement>('#percussion-panel')!;
  const tempo = voicePanel.querySelector<HTMLInputElement>('[data-tempo]')!;
  const lfoPlot = voicePanel.querySelector<HTMLCanvasElement>('[data-lfo-view]')!;
  const lfoReadout = voicePanel.querySelector<HTMLElement>('[data-lfo-readout]')!;
  const lfoRateControl = voicePanel.querySelector<HTMLElement>('[data-lfo-rate-control]')!;
  const lfoDivisionControl = voicePanel.querySelector<HTMLElement>('[data-lfo-division-control]')!;
  const controls = Array.from(voicePanel.querySelectorAll<Control>('[data-setting^="effects."]'));
  const showStatus = (text: string) => { status.textContent = text; };
  const voiceName = () => voiceSectionName(name.value);
  const voiceSource = () => voice ? voiceSection(voiceName(), voice) : '';
  const bpm = () => voiceRollTempo(tempo.valueAsNumber);
  let savedPresets = readSavedPresets();

  function renderSavedPresets(): void {
    presetGroup.replaceChildren(...savedPresets.map(({ name }, index) => new Option(name, `saved:${index}`)));
    presetGroup.hidden = !savedPresets.length;
  }

  renderSavedPresets();

  function refreshSource(): void {
    const settings = compileVoiceEffects(effects);
    const source = voiceSource();
    code.value = source && Object.keys(settings).length
      ? voiceEffectScore(voiceName(), source, settings, bpm())
      : source;
    drawLfo();
  }

  function drawLfo(phase?: number): void {
    const lfo = effects.filter.lfo;
    const active = effects.filter.enabled && lfo.enabled;
    const hz = filterLfoRate(lfo.sync ? { division: lfo.division } : { rate: lfo.rate }, bpm());
    const timing = lfo.sync ? `${lfo.division} · ${bpm()} BPM · ` : '';
    const readout = active ? `${timing}${Number(hz.toFixed(2))} Hz · ±${lfo.depth} oct` : 'Off';
    if (lfoReadout.textContent !== readout) lfoReadout.textContent = readout;
    drawPlot(lfoPlot, (ctx, w, h) => {
      const y = (cycle: number) => h / 2 - (active ? filterLfoWave(lfo.wave, cycle) * (h / 2 - 5) * lfo.depth / 4 : 0);
      ctx.moveTo(0, y(0));
      for (let x = 1; x <= w; x++) ctx.lineTo(x, y(x / w));
      if (phase !== undefined && active) {
        const x = phase * w;
        ctx.moveTo(x, 3);
        ctx.lineTo(x, h - 3);
        ctx.moveTo(x + 3, y(phase));
        ctx.arc(x, y(phase), 3, 0, Math.PI * 2);
      }
    });
  }

  function refreshVoice(): void {
    try {
      const candidate = compileVoicePatch(patch);
      validateVoice(candidate);
      voice = candidate;
      showStatus(`${voice.layers.length} ${voice.layers.length === 1 ? 'layer' : 'layers'} · voice:${voiceName()}`);
    } catch (error) {
      voice = null;
      showStatus(error instanceof Error ? error.message : 'Invalid voice patch');
    }
    refreshSource();
    copy.disabled = save.disabled = saveScore.disabled = !voice;
    savePreset.disabled = !voice || !name.value.trim();
  }

  const editor = bindVoicePatchEditor(
    voicePanel.querySelector<HTMLElement>('[data-voice-patch-editor]')!, () => patch, refreshVoice,
  );

  function effectField(setting: string): [Record<string, unknown>, string] {
    const path = setting.split('.').slice(1);
    const key = path.pop()!;
    let parent: unknown = effects;
    for (const part of path) parent = (parent as Record<string, unknown>)[part];
    return [parent as Record<string, unknown>, key];
  }

  function refreshEffects(): void {
    lfoRateControl.hidden = effects.filter.lfo.sync;
    lfoDivisionControl.hidden = !effects.filter.lfo.sync;
    for (const control of controls) {
      const setting = control.dataset.setting!;
      const [parent, key] = effectField(setting);
      if (control instanceof HTMLInputElement && control.type === 'checkbox') control.checked = Boolean(parent[key]);
      else control.value = String(parent[key]);
      control.disabled = (key !== 'enabled' && !parent.enabled) ||
        (setting.startsWith('effects.filter.lfo.') && !effects.filter.enabled);
      if (control instanceof HTMLInputElement && control.type === 'range') {
        parent[key] = control.valueAsNumber;
        paintKnob(control);
      }
    }
  }

  for (const control of controls) {
    const range = control instanceof HTMLInputElement && control.type === 'range';
    control.addEventListener(range ? 'input' : 'change', () => {
      const [parent, key] = effectField(control.dataset.setting!);
      parent[key] = range ? control.valueAsNumber
        : control instanceof HTMLInputElement && control.type === 'checkbox' ? control.checked : control.value;
      if (range) paintKnob(control);
      else refreshEffects();
      refreshSource();
      voiceRoll.updateEffects(!range);
    });
    if (range) bindKnobDrag(control);
  }

  preset.addEventListener('change', () => {
    if (preset.value.startsWith('saved:')) {
      const saved = savedPresets[Number(preset.value.slice(6))];
      try {
        const section = voiceImportSections(saved.source)[0];
        const restored = importVoice(section);
        const restoredEffects = importVoiceEffects(saved.source, section.name);
        patch = restored;
        effects = restoredEffects?.rack ?? voiceEffectsDefaults();
        tempo.value = String(voiceRollTempo(saved.tempo));
        name.value = saved.name;
        editor.refresh(true);
        refreshEffects();
        refreshVoice();
        voiceRoll.updateTempo(true);
      } catch {
        preset.value = 'custom';
        showStatus('Could not load saved preset');
      }
      return;
    }
    patch = voicePreset(preset.value);
    const effectPreset = voiceEffectPreset(preset.value);
    if (effectPreset) {
      effects = effectPreset.rack;
      tempo.value = String(effectPreset.tempo);
    }
    name.value = preset.value;
    editor.refresh(true);
    refreshEffects();
    refreshVoice();
    if (effectPreset) voiceRoll.updateTempo(true);
  });
  savePreset.addEventListener('click', () => {
    const label = name.value.trim();
    if (!voice || !label) return;
    try {
      const next = readSavedPresets();
      const found = next.findIndex(preset => preset.name.toLowerCase() === label.toLowerCase());
      const index = found < 0 ? next.length : found;
      next[index] = { name: label, source: code.value, tempo: bpm() };
      localStorage.setItem(presetStorageKey, JSON.stringify(next));
      savedPresets = next;
      renderSavedPresets();
      preset.value = `saved:${index}`;
      showStatus(`Saved preset “${label}”`);
    } catch {
      showStatus('Could not save preset in this browser');
    }
  });
  name.addEventListener('input', refreshVoice);

  copy.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(code.value);
      showStatus('Copied Rune source');
    } catch {
      code.focus();
      code.select();
      showStatus('Source selected for copying');
    }
  });
  const downloadName = () => voiceName().replace(/\//g, '-');
  save.addEventListener('click', () => downloadRune(voiceSource(), downloadName()));
  saveScore.addEventListener('click', () => {
    const source = voiceEffectScore(voiceName(), voiceSource(), compileVoiceEffects(effects), bpm());
    downloadRune(source, `${downloadName()}-score`);
  });

  const importSource = root.querySelector<HTMLTextAreaElement>('[data-voice-import]')!;
  const importFile = root.querySelector<HTMLInputElement>('[data-voice-file]')!;
  const importChoice = root.querySelector<HTMLSelectElement>('[data-voice-choice]')!;
  const importStatus = root.querySelector<HTMLElement>('[data-import-status]')!;
  let importRequest = 0;
  let choices: ReturnType<typeof voiceImportSections> = [];
  let importError = 'Paste or choose a Rune file with an @Voice declaration';
  function updateImport(): void {
    importStatus.textContent = '';
    choices = [];
    try {
      choices = voiceImportSections(importSource.value);
    } catch (error) {
      importError = error instanceof Error ? error.message : 'Could not read Rune source';
    }
    importChoice.replaceChildren(...choices.map((section, i) => new Option(section.name, String(i))));
    importChoice.hidden = choices.length < 2;
  }
  importSource.addEventListener('input', () => { importRequest++; updateImport(); });
  importFile.addEventListener('change', async () => {
    const request = ++importRequest;
    const file = importFile.files?.[0];
    if (!file) return;
    importFile.value = '';
    importChoice.hidden = true;
    choices = [];
    importError = 'Reading Rune source…';
    importStatus.textContent = importError;
    try {
      const source = await file.text();
      if (request !== importRequest) return;
      importSource.value = source;
      updateImport();
    } catch {
      if (request === importRequest) {
        importError = 'Could not read the selected Rune file';
        importStatus.textContent = importError;
      }
    }
  });
  root.querySelector('[data-import-voice]')?.addEventListener('click', () => {
    const selected = choices[Number(importChoice.value)];
    if (!selected) { importStatus.textContent = importError; return; }
    try {
      const imported = importVoice(selected);
      const importedEffects = importVoiceEffects(importSource.value, selected.name);
      patch = imported;
      if (importedEffects) {
        effects = importedEffects.rack;
        if (importedEffects.tempo !== undefined) tempo.value = String(voiceRollTempo(importedEffects.tempo));
      }
      name.value = selected.name;
      preset.value = 'custom';
      editor.refresh(true);
      refreshEffects();
      refreshVoice();
      if (importedEffects?.tempo !== undefined) voiceRoll.updateTempo(true);
      else if (importedEffects) voiceRoll.updateEffects(true);
      importStatus.textContent = `Imported @Voice/${selected.name}`;
    } catch (error) {
      importStatus.textContent = error instanceof Error ? error.message : 'Invalid voice patch';
    }
  });

  refreshEffects();
  refreshVoice();
  const observer = new ResizeObserver(() => {
    drawLfo();
    if (!analyser) drawIdleScope();
  });
  let analyser: AnalyserNode | undefined;
  const drawIdleScope = () => drawPlot(waveform, (ctx, w, h) => {
    ctx.moveTo(0, h / 2);
    ctx.lineTo(w, h / 2);
  });
  observer.observe(waveform);
  observer.observe(lfoPlot);
  const voiceRoll = bindVoiceRoll(voicePanel, () => voice, showStatus, audioAnalyser => {
    analyser = audioAnalyser;
    const buffer = new Float32Array(audioAnalyser.fftSize);
    function frame(): void {
      if (!root.isConnected) return;
      audioAnalyser.getFloatTimeDomainData(buffer);
      const crossing = buffer.findIndex((value, index) => index < buffer.length / 2 && value >= 0 && buffer[index - 1] < 0);
      const start = Math.max(0, crossing);
      drawPlot(waveform, (ctx, w, h) => {
        ctx.moveTo(0, h * (.5 - buffer[start] * 1.25));
        for (let x = 1; x <= w; x++) ctx.lineTo(x, h * (.5 - buffer[start + Math.floor(x / w * 600)] * 1.25));
      });
      const phase = voiceRoll.filterPhase();
      if (phase !== undefined) drawLfo(phase);
      requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  }, () => compileVoiceEffects(effects));
  tempo.addEventListener('input', refreshSource);
  tempo.addEventListener('change', refreshSource);
  const voiceHeader = root.querySelector<HTMLElement>('[data-voice-header]')!;
  const range = root.querySelector<HTMLElement>('[data-rack-range]')!;
  const showPadCount = (count: number) => {
    if (!percussionPanel.hidden) range.textContent = `${count} ${count === 1 ? 'PAD' : 'PADS'} / 16 STEPS`;
  };
  const drumBuilder = bindPercussion(percussionPanel, showStatus, showPadCount);
  const tabs = Array.from(root.querySelectorAll<HTMLButtonElement>('[data-rack-tab]'));

  function openTab(index: number): void {
    const percussion = index === 1;
    if (percussion === voicePanel.hidden) return;
    voicePanel.hidden = voiceHeader.hidden = percussion;
    percussionPanel.hidden = !percussion;
    tabs.forEach((tab, position) => {
      tab.setAttribute('aria-selected', String(index === position));
      tab.tabIndex = index === position ? 0 : -1;
    });
    if (percussion) {
      showPadCount(drumBuilder.padCount());
      voiceRoll.stop();
      showStatus('Ready');
    } else {
      range.textContent = 'C4–C5 / 16 STEPS';
      drumBuilder.stop();
      refreshVoice();
    }
  }

  tabs.forEach((tab, index) => {
    tab.addEventListener('click', () => openTab(index));
    tab.addEventListener('keydown', event => {
      const target = { ArrowLeft: 1 - index, ArrowRight: 1 - index, Home: 0, End: 1 }[event.key];
      if (target === undefined) return;
      event.preventDefault();
      openTab(target);
      tabs[target].focus();
    });
  });
}
