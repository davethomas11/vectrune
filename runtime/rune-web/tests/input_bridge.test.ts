import { describe, expect, it } from 'vitest';
import { InputBridge } from '../src/input/bridge';
import type { ControlsProfile } from '../src/input/types';

const profile: ControlsProfile = {
  version: 1, name: 'bridge', keys: { KeyW: 'up' }, commands: {},
  mouse: {}, gamepad: { 'Axis1-': 'up', Button0: { command: 'start' } },
};

describe('host-independent input bridge', () => {
  it('combines sources and dispatches gamepad commands once per press', () => {
    const commands: string[] = [];
    const bridge = new InputBridge(profile, command => commands.push(command));
    const pad = { index: 0, axes: [0, -1], buttons: [{ value: 1 }] };
    bridge.event({ device: 'keyboard', code: 'KeyW', value: true });
    bridge.gamepads([pad]);
    bridge.gamepads([pad]);
    expect(commands).toEqual(['start']);
    expect(bridge.sample(1 / 60).up).toBe(true);
    bridge.event({ device: 'keyboard', code: 'KeyW', value: false });
    expect(bridge.sample(1 / 60).up).toBe(true);
    bridge.gamepads([]);
    expect(bridge.sample(1 / 60).up).toBe(false);
    bridge.command('pause');
    expect(commands).toEqual(['start', 'pause']);
    expect(bridge.command('host.fullscreen')).toBe('host.fullscreen');
    expect(commands).toEqual(['start', 'pause']);
  });
});
