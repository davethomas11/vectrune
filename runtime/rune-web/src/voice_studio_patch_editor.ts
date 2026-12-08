import { bindKnobDrag, paintKnob } from './voice_studio_knobs';
import { newVoiceLayer, type VoicePatch } from './voice_studio_patch';
import { drawEnvelope } from './voice_studio_plot';

type Control = HTMLInputElement | HTMLSelectElement;
const waveLabels: Record<string, string> = { sine: 'Sine', triangle: 'Tri', sawtooth: 'Saw', square: 'Sqr', noise: 'Noise' };

export function bindVoicePatchEditor(
  editor: HTMLElement, getPatch: () => VoicePatch, onEdit: () => void,
): { refresh: (resetLayer?: boolean) => void } {
  const bank = editor.querySelector<HTMLElement>('[data-layer-bank]')!;
  const add = editor.querySelector<HTMLButtonElement>('[data-add-layer]')!;
  const remove = editor.querySelector<HTMLButtonElement>('[data-remove-layer]')!;
  const adsr = editor.querySelector<HTMLCanvasElement>('[data-envelope-view]')!;
  const fmControls = editor.querySelector<HTMLElement>('[data-patch-fm]')!;
  const fmEnvelope = editor.querySelector<HTMLCanvasElement>('[data-fm-envelope-view]')!;
  const controls = Array.from(editor.querySelectorAll<Control>('[data-setting]'));
  let layerIndex = 0;

  function drawEnvelopes(): void {
    const patch = getPatch();
    drawEnvelope(adsr, patch.envelope);
    if (patch.fm.enabled) drawEnvelope(fmEnvelope, patch.fm.envelope);
  }

  function field(setting: string): [Record<string, unknown>, string] {
    const path = setting.split('.');
    const key = path.pop()!;
    const patch = getPatch();
    let parent: unknown = patch;
    if (path[0] === 'layer' || key === 'source') {
      parent = patch.layers[layerIndex];
      if (path[0] === 'layer') path.shift();
    }
    for (const part of path) parent = (parent as Record<string, unknown>)[part];
    return [parent as Record<string, unknown>, key];
  }

  function renderBank(): void {
    const buttons = getPatch().layers.map((layer, index) => {
      const button = document.createElement('button');
      button.type = 'button';
      const label = waveLabels[layer.source];
      button.textContent = `${index + 1} ${label}`;
      button.setAttribute('aria-label', `Layer ${index + 1}: ${label}`);
      button.setAttribute('aria-pressed', String(layerIndex === index));
      button.addEventListener('click', () => {
        layerIndex = index;
        refresh();
        (bank.children[index] as HTMLElement).focus();
      });
      return button;
    });
    bank.replaceChildren(...buttons);
    add.disabled = buttons.length === 8;
    remove.disabled = buttons.length === 1;
  }

  function refresh(resetLayer = false): void {
    if (resetLayer) layerIndex = 0;
    const patch = getPatch();
    const layer = patch.layers[layerIndex];
    const filterOff = patch.filter.type === 'off';
    fmControls.hidden = !patch.fm.enabled;
    for (const control of controls) {
      const setting = control.dataset.setting!;
      const [parent, key] = field(setting);
      if (control instanceof HTMLInputElement && control.type === 'checkbox') control.checked = Boolean(parent[key]);
      else control.value = String(parent[key]);
      control.disabled =
        ((setting === 'layer.ratio' || setting === 'layer.detune') && layer.source === 'noise') ||
        (setting.startsWith('layer.adsr.') && !layer.envelope) ||
        (setting.startsWith('layer.filter.') && setting !== 'layer.filter.type' && layer.filter.type === 'off') ||
        (setting.startsWith('filter.') && setting !== 'filter.type' && filterOff) ||
        ((setting === 'filter.start' || setting === 'filter.attack') && !patch.filter.sweep) ||
        (setting.startsWith('vibrato.') && setting !== 'vibrato.enabled' && !patch.vibrato.enabled) ||
        (setting.startsWith('fm.') && setting !== 'fm.enabled' && !patch.fm.enabled);
      if (control instanceof HTMLInputElement && control.type === 'range') paintKnob(control);
    }
    renderBank();
    drawEnvelopes();
  }

  for (const control of controls) {
    const setting = control.dataset.setting!;
    const range = control instanceof HTMLInputElement && control.type === 'range';
    control.addEventListener(range ? 'input' : 'change', () => {
      const [parent, key] = field(setting);
      parent[key] = range ? control.valueAsNumber
        : control instanceof HTMLInputElement && control.type === 'checkbox' ? control.checked : control.value;
      if (range) {
        paintKnob(control);
        drawEnvelopes();
      } else refresh();
      onEdit();
    });
    if (range) bindKnobDrag(control);
  }

  add.addEventListener('click', () => {
    const { layers } = getPatch();
    if (layers.length === 8) return;
    layerIndex = layers.push(newVoiceLayer()) - 1;
    refresh();
    onEdit();
    (bank.children[layerIndex] as HTMLElement).focus();
  });
  remove.addEventListener('click', () => {
    const { layers } = getPatch();
    if (layers.length === 1) return;
    layers.splice(layerIndex, 1);
    layerIndex = Math.min(layerIndex, layers.length - 1);
    refresh();
    onEdit();
    (bank.children[layerIndex] as HTMLElement).focus();
  });

  const observer = new ResizeObserver(drawEnvelopes);
  observer.observe(adsr);
  observer.observe(fmEnvelope);
  refresh();
  return { refresh };
}
