import { InputBridge } from './bridge';
import { mountControlTouch } from './touch';
import type { ControlsProfile } from './types';

/**
 * Browser device adapter for hosts that own their own clock and game state.
 * The host samples logical inputs and handles commands; it owns the canvas.
 */
export function mountSharedInput(canvas: HTMLCanvasElement, profile: ControlsProfile, options: {
  active(): boolean;
  state(): Record<string, unknown>;
  interact(): void;
  command(command: string): void;
  playing(): boolean;
  paused(): boolean;
  resume(): void;
  advance(): void;
  fullscreen(): void;
  expanded?(): boolean;
  tapToAdvance?: boolean;
}) {
  let bridge = new InputBridge(profile, options.command);
  let lastPads: readonly (Gamepad | null)[] = [];
  const blocked = new Set<string>();
  let gamepadErrorReported = false;
  const mountTouch = (next: ControlsProfile) => next.touch && next.touch.enabled !== false
    ? mountControlTouch(canvas, bridge, next.touch, {
      state: options.state,
      playing: options.playing,
      paused: options.paused,
      resume: options.resume,
      advance: options.advance,
      interact: options.interact,
      fullscreen: options.fullscreen,
      expanded: options.expanded,
      tapToAdvance: options.tapToAdvance,
    })
    : undefined;
  let touch = mountTouch(profile);

  function clear() {
    for (const pad of lastPads) {
      if (!pad) continue;
      pad.axes.forEach((value, index) => { if (Math.abs(value) > 0.1) blocked.add(`${pad.index}:a:${index}`); });
      pad.buttons.forEach((button, index) => { if (button.value > 0.1) blocked.add(`${pad.index}:b:${index}`); });
    }
    touch?.reset();
    bridge.clear();
  }

  return {
    setProfile(next: ControlsProfile) {
      clear();
      touch?.dispose();
      bridge = new InputBridge(next, options.command);
      touch = mountTouch(next);
    },
    sample(dt: number) {
      touch?.update();
      if (!options.active()) {
        clear();
        return {};
      }
      let pads: (Gamepad | null)[] = [];
      try {
        pads = navigator.getGamepads ? Array.from(navigator.getGamepads()) : [];
        gamepadErrorReported = false;
      } catch (error) {
        if (!gamepadErrorReported) console.warn('Unable to access gamepads:', error);
        gamepadErrorReported = true;
      }
      lastPads = pads;
      const live = new Set(pads.filter(pad => pad !== null).map(pad => pad.index));
      for (const key of blocked) if (!live.has(Number(key.split(':')[0]))) blocked.delete(key);
      bridge.gamepads(pads.map(pad => {
        if (!pad) return null;
        const filter = (kind: string, index: number, value: number) => {
          const key = `${pad.index}:${kind}:${index}`;
          if (!blocked.has(key)) return value;
          if (Math.abs(value) <= 0.1) blocked.delete(key);
          return 0;
        };
        return {
          index: pad.index,
          axes: pad.axes.map((value, index) => filter('a', index, value)),
          buttons: pad.buttons.map((button, index) => ({ value: filter('b', index, button.value) })),
        };
      }));
      return bridge.sample(dt);
    },
    clear,
    dispose() { clear(); touch?.dispose(); },
  };
}
