/** Host-neutral input profile emitted by the Rune @Controls compiler. */
export interface InputBinding {
  input?: string;
  command?: string;
  mode?: 'button' | 'value' | 'delta' | 'rate';
  scale?: number;
  invert?: boolean;
  deadzone?: number;
  threshold?: number;
}
export type Binding = string | InputBinding | null;
export type TouchIconName =
  | 'fist' | 'smash' | 'sword' | 'fire' | 'shield' | 'bolt' | 'star'
  | 'jump' | 'dash' | 'use' | 'pause' | 'play' | 'fullscreen' | 'weapon'
  | 'left' | 'right' | 'up' | 'down' | 'cam_left' | 'cam_right' | 'paw' | 'skip';

export interface CustomTouchIconObject {
  path?: string;
  paths?: string[];
  src?: string;
  view_box?: string;
  stroke_width?: number;
  fill?: boolean;
}

export type CustomTouchIcon = string | CustomTouchIconObject;
export type TouchIcon = TouchIconName | (string & {}) | CustomTouchIconObject;

export interface TouchTap {
  input?: string;
  command?: string;
  hold?: boolean;
}

export interface TouchButton {
  visible?: string;
  id: string;
  input?: string;
  command?: string;
  label?: string;
  icon?: TouchIcon;
  aria_label?: string;
  anchor?: 'bottom-left' | 'bottom-right' | 'top-left' | 'top-right';
  offset?: [number, number];
  size?: number;
  hit_size?: number;
  icon_size?: number;
  opacity?: number;
  drag_x?: string;
}
export interface TouchControls {
  visible?: string;
  enabled?: boolean;
  style?: 'compact' | 'classic';
  opacity?: number;
  icons?: Record<string, CustomTouchIcon>;
  tap?: TouchTap;
  joystick?: {
    visible?: string;
    x?: string;
    y?: string;
    left?: string;
    right?: string;
    up?: string;
    down?: string;
    deadzone?: number;
    size?: number;
    hit_size?: number;
    icon_size?: number;
    opacity?: number;
    offset?: [number, number];
    anchor?: 'bottom-left' | 'bottom-right';
  };
  look?: { x: string; y?: string; sensitivity?: number };
  buttons?: TouchButton[];
}
export interface ControlsProfile {
  version: 1;
  name: string;
  keys: Record<string, Binding>;
  commands: Record<string, string | null>;
  mouse: Record<string, Binding>;
  gamepad: Record<string, Binding>;
  touch?: TouchControls;
}
export interface ControlEvent {
  device: 'keyboard' | 'mouse' | 'gamepad' | 'virtual';
  code: string;
  value: number | boolean;
  source?: string;
  input?: string;
  mode?: InputBinding['mode'];
  cancel?: boolean;
}

export interface PadState {
  index: number;
  axes: readonly number[];
  buttons: readonly { value: number }[];
}
