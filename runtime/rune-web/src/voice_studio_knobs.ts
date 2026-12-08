export function paintKnob(input: HTMLInputElement, labelOverride?: string): void {
  const value = input.valueAsNumber;
  const fraction = knobFraction(input, value);
  const setting = input.dataset.setting!;
  const label = labelOverride ?? (setting.endsWith('.cutoff') || setting.endsWith('.damping') ||
      setting === 'effects.reverb.filter' || setting === 'filter.start' ? `${value} Hz`
    : setting.endsWith('.attack') || setting.endsWith('.decay') || setting.endsWith('.release') || setting.endsWith('.delay') ? `${value} s`
    : ['effects.delay.time', 'effects.reverb.pre_delay', 'effects.chorus.depth'].includes(setting) ? `${value} s`
    : setting.endsWith('.detune') || setting === 'vibrato.depth' ? `${value} ct`
    : setting === 'effects.filter.lfo.depth' ? `${value} oct`
    : setting.endsWith('.rate') ? `${value} Hz`
    : setting.endsWith('.ratio') ? `×${value}` : String(value));
  const knob = input.closest<HTMLElement>('.knob')!;
  knob.style.setProperty('--knob-angle', `${-135 + fraction * 270}deg`);
  knob.style.setProperty('--knob-fill', `${fraction * 270}deg`);
  knob.querySelector('output')!.textContent = label;
  input.setAttribute('aria-valuetext', label);
}

function usesLogScale(input: HTMLInputElement): boolean {
  const min = Number(input.min);
  return min === 20 || min === .125;
}

function knobFraction(input: HTMLInputElement, value: number): number {
  const low = Number(input.min), high = Number(input.max);
  return usesLogScale(input) ? Math.log(value / low) / Math.log(high / low) : (value - low) / (high - low);
}

export function bindKnobDrag(input: HTMLInputElement): void {
  let drag: { id: number; y: number; start: number } | undefined;
  input.addEventListener('pointerdown', event => {
    if (event.button !== 0 || input.disabled) return;
    event.preventDefault();
    input.focus({ preventScroll: true });
    input.setPointerCapture(event.pointerId);
    drag = { id: event.pointerId, y: event.clientY, start: knobFraction(input, input.valueAsNumber) };
  });
  input.addEventListener('pointermove', event => {
    if (drag?.id !== event.pointerId) return;
    const low = Number(input.min), high = Number(input.max);
    const fraction = Math.max(0, Math.min(1, drag.start + (drag.y - event.clientY) / (event.shiftKey ? 560 : 140)));
    const value = usesLogScale(input) ? low * (high / low) ** fraction : low + fraction * (high - low);
    input.valueAsNumber = value;
    input.dispatchEvent(new Event('input', { bubbles: true }));
  });
  input.addEventListener('lostpointercapture', () => { drag = undefined; });
}
