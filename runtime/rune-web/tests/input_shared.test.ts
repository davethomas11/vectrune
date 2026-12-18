import { afterEach, expect, it, vi } from 'vitest';
import { mountSharedInput } from '../src/input/shared';
import type { ControlsProfile } from '../src/input/types';

afterEach(() => vi.unstubAllGlobals());

it('requires a held controller input to be released after a profile change', () => {
  const profile: ControlsProfile = {
    version: 1, name: 'first', keys: {}, commands: {}, mouse: {},
    gamepad: { 'Axis0-': 'up', Button0: { command: 'start' } },
  };
  const pad = { index: 0, axes: [-1], buttons: [{ value: 1 }] };
  vi.stubGlobal('navigator', { getGamepads: () => [pad] });
  const commands: string[] = [];
  const input = mountSharedInput(new EventTarget() as HTMLCanvasElement, profile, {
    active: () => true, state: () => ({}), interact() {}, command: command => commands.push(command),
    playing: () => true, paused: () => false, resume() {}, advance() {}, fullscreen() {},
  });
  expect(input.sample(1 / 60).up).toBe(true);
  expect(commands).toEqual(['start']);
  input.setProfile({ ...profile, name: 'second', gamepad: { 'Axis0-': 'down', Button0: { command: 'start' } } });
  expect(input.sample(1 / 60).down).toBe(false);
  expect(commands).toEqual(['start']);
  pad.axes[0] = 0;
  pad.buttons[0].value = 0;
  input.sample(1 / 60);
  pad.axes[0] = -1;
  pad.buttons[0].value = 1;
  expect(input.sample(1 / 60).down).toBe(true);
  expect(commands).toEqual(['start', 'start']);
  input.dispose();
});
