// @vitest-environment node
import { readFileSync } from 'node:fs';
import { beforeEach, describe, expect, it } from 'vitest';

const source = readFileSync(new URL('../src/retro/gamepad.js', import.meta.url), 'utf8');
const BINDS = { left: ['DpadLeft', 'Axis0-'], up: ['DpadUp', 'Axis1-'], right: ['DpadRight', 'Axis0+'], a: ['Button0'], b: ['Button1'] };

describe('retro gamepad', () => {
  let pad: any, log: string[], frame: () => void, active: boolean, binds: any, listeners: Record<string, () => void>, api: any;
  const button = (i: number, pressed: boolean) => { pad.buttons[i] = { pressed, value: pressed ? 1 : 0 }; };

  beforeEach(() => {
    pad = { id: 'Test Pad (Vendor: 1)', connected: true, mapping: 'standard', axes: [0, 0, 0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false, value: 0 })) };
    log = []; active = true; binds = BINDS; listeners = {};
    const on = { addEventListener: (type: string, fn: () => void) => { listeners[type] = fn; } };
    const create = new Function('navigator', 'window', 'document', 'requestAnimationFrame', source + '\nreturn createRetroGamepad;')(
      { getGamepads: () => [null, pad] }, on, { ...on, hidden: false }, (fn: () => void) => { frame = fn; });
    api = create({ binds: () => binds, onAction: (id: string, down: boolean) => log.push((down ? '+' : '-') + id), active: () => active, onChange() {} });
    frame();
  });
  const step = () => { log.length = 0; frame(); return log.join(' '); };

  it('plays buttons, the d-pad and the stick, with a steady stick edge', () => {
    button(0, true); expect(step()).toBe('+a');
    expect(step()).toBe('');
    button(0, false); button(14, true); expect(step()).toBe('-a +left');
    pad.axes[0] = -1; button(14, false); expect(step()).toBe('');
    pad.axes[0] = -0.4; expect(step()).toBe('');
    pad.axes[0] = -0.3; expect(step()).toBe('-left');
    pad.axes[0] = -0.4; expect(step()).toBe('');
    pad.axes = [0.8, -0.8, 0, 0]; expect(step()).toBe('+up +right');
  });

  it('reads the hat of a pad without a known layout', () => {
    pad.mapping = '';
    pad.axes = [0, 0, 0, -1, -1, 0, 0, 0, 0, 0]; expect(step()).toBe('');
    pad.axes[9] = -1; expect(step()).toBe('+up');
    pad.axes[9] = -5 / 7; expect(step()).toBe('+right');
    pad.axes[9] = 9 / 7; expect(step()).toBe('-up -right');
  });

  it('rebinds to the next new press and keeps that press out of the game', () => {
    button(3, true); step();
    api.listen((code: string) => { binds = api.rebind(binds, 'a', code); });
    expect(step()).toBe('');
    expect(binds.a).toEqual(['Button0']);
    button(1, true); expect(step()).toBe('');
    expect(binds.a).toEqual(['Button1', 'Button0']);
    expect(binds.b).toEqual([]);
    expect(step()).toBe('');
    button(1, false); step(); button(1, true); expect(step()).toBe('+a');
  });

  it('lets go when the game stops listening and waits for a fresh press', () => {
    button(0, true); step();
    active = false; expect(step()).toBe('-a');
    active = true; expect(step()).toBe('');
    button(0, false); step(); button(0, true); expect(step()).toBe('+a');
    log.length = 0; listeners.blur(); expect(log).toEqual(['-a']);
  });

  it('keeps saved bindings, including an action left without a button', () => {
    expect(api.loadBinds(BINDS, { a: ['Button1', 'Button0'], b: [] })).toEqual({ ...BINDS, a: ['Button1', 'Button0'], b: [] });
    expect(api.loadBinds(BINDS, null)).toEqual(BINDS);
  });

  it('names buttons the way the pad does', () => {
    expect(api.codeName('Button0')).toBe('A');
    pad.id = 'DualSense Wireless Controller'; expect(api.codeName('Button0')).toBe('✕');
    pad.id = 'Pro Controller (Vendor: 057e)'; expect(api.codeName('Button0')).toBe('B');
    expect(api.codeName('Axis1-')).toBe('STICK ↑');
    pad.mapping = ''; expect(api.codeName('Button0')).toBe('BUTTON 0');
  });
});
