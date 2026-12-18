import { InputController } from './controller';
import type { ControlEvent, ControlsProfile, PadState } from './types';

/**
 * Connect a controls profile to a host without assuming a particular game
 * lifecycle. Commands are delivered once on press; held inputs are sampled.
 */
export class InputBridge {
  readonly controller: InputController;

  constructor(profile: ControlsProfile, private readonly dispatch: (command: string) => void) {
    this.controller = new InputController(profile);
  }

  event(event: ControlEvent): undefined {
    const command = this.controller.event(event);
    if (command) this.dispatch(command);
    return undefined;
  }

  command(command: string): string | undefined {
    if (command === 'host.fullscreen') return command;
    this.dispatch(command);
    return undefined;
  }

  gamepads(pads: readonly (PadState | null)[]): void {
    for (const command of this.controller.gamepads(pads)) this.dispatch(command);
  }

  sample(dt: number): Record<string, boolean | number> {
    return this.controller.sample(dt);
  }

  clear(keepCommands = false): void {
    this.controller.clear(keepCommands);
  }
}
