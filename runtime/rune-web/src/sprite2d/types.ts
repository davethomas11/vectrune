import type { ControlsProfile } from '../input/types';
import type { Persistence } from '../pixel/persistence';

export type BlendMode = 'normal' | 'add' | 'screen' | 'multiply';

export interface LinearGradientDef {
  kind: 'linear';
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  stops: [number, string][];
}

export interface RadialGradientDef {
  kind: 'radial';
  cx: number;
  cy: number;
  r0: number;
  r1: number;
  stops: [number, string][];
}

export type VectorGradient = LinearGradientDef | RadialGradientDef;

export interface VectorShapeStyle {
  fill?: string;
  stroke?: string;
  strokeWidth?: number;
  opacity?: number;
  cap?: CanvasLineCap;
  join?: CanvasLineJoin;
  blend?: BlendMode;
}

export type VectorShape =
  | ({ kind: 'rect'; x: number; y: number; w: number; h: number; r?: number } & VectorShapeStyle)
  | ({ kind: 'circle'; cx: number; cy: number; r: number } & VectorShapeStyle)
  | ({ kind: 'ellipse'; cx: number; cy: number; rx: number; ry: number } & VectorShapeStyle)
  | ({ kind: 'line'; x1: number; y1: number; x2: number; y2: number } & VectorShapeStyle)
  | ({ kind: 'poly' | 'polyline'; points: [number, number][] } & VectorShapeStyle)
  | ({ kind: 'path'; d: string } & VectorShapeStyle)
  | {
      kind: 'group';
      tx?: number;
      ty?: number;
      rot?: number;
      sx?: number;
      sy?: number;
      flipX?: boolean;
      flipY?: boolean;
      opacity?: number;
      blend?: BlendMode;
      children: VectorShape[];
    };

export interface SvgSpriteAsset {
  type: 'svg';
  width: number;
  height: number;
  origin: [number, number];
  defs: Record<string, VectorGradient>;
  shapes: VectorShape[];
}

export interface PngSpriteAsset {
  type: 'png';
  width: number;
  height: number;
  origin: [number, number];
  atlas?: string;
  dataUri?: string;
  url?: string;
  image?: HTMLImageElement;
  region: [number, number, number, number];
}

export type SpriteAsset = SvgSpriteAsset | PngSpriteAsset;

export interface AtlasAsset {
  width: number;
  height: number;
  cell?: [number, number] | null;
  dataUri?: string;
  url?: string;
  image?: HTMLImageElement;
}

export interface AnimationAsset {
  frames: string[];
  fps: number;
  loop?: boolean;
}

export interface CutsceneLine {
  left?: string;
  right?: string;
  side?: 'left' | 'right';
  name?: string;
  color?: string;
  text: string;
  sound?: string;
}

export interface CutsceneAsset {
  next?: string;
  music?: string;
  lines: CutsceneLine[];
}

export interface LayerDescriptor {
  type: 'sprites' | 'shapes' | 'parallax' | 'starfield' | 'ui';
  state?: string;
  speed?: number;
  count?: number;
  blend?: BlendMode;
}

export interface Sprite2DConfig {
  controls?: ControlsProfile;
  width: number;
  height: number;
  tickRate: number;
  background: string;
  camera?: string | null;
  cutscene?: string | null;
  atlases: Record<string, AtlasAsset>;
  sprites: Record<string, SpriteAsset>;
  animations: Record<string, AnimationAsset>;
  cutscenes?: Record<string, CutsceneAsset>;
  layers: (string | LayerDescriptor)[];
  keys?: Record<string, string>;
  commands?: Record<string, string>;
  persistence?: Persistence;
  overlays?: Record<string, string>;
}

export interface Input {
  [action: string]: boolean | number | undefined;
}

export interface CameraState {
  x: number;
  y: number;
  zoom: number;
  shake_x: number;
  shake_y: number;
}

export interface SpriteDraw {
  sprite: string;
  x: number;
  y: number;
  sx?: number;
  sy?: number;
  scale?: number;
  rot?: number;
  alpha?: number;
  flip_x?: boolean;
  flip_y?: boolean;
  flip?: boolean;
  blend?: BlendMode;
  visible?: boolean;
}

export interface ShapeDraw {
  kind: 'rect' | 'circle' | 'ellipse' | 'line' | 'ring' | 'poly' | 'text';
  x?: number;
  y?: number;
  w?: number;
  h?: number;
  r?: number;
  rx?: number;
  ry?: number;
  x1?: number;
  y1?: number;
  x2?: number;
  y2?: number;
  points?: [number, number][];
  text?: string;
  size?: number;
  align?: CanvasTextAlign;
  weight?: string;
  fill?: string;
  stroke?: string;
  width?: number;
  alpha?: number;
  blend?: BlendMode;
  visible?: boolean;
}

export interface FrameLayer {
  type: 'sprites' | 'shapes' | 'parallax' | 'starfield' | 'ui';
  speed: number;
  count?: number;
  colors?: string[];
  ticks?: number;
  blend: BlendMode;
  items: (SpriteDraw | ShapeDraw)[];
}

export interface FrameDrawList {
  width: number;
  height: number;
  background: string;
  camera: CameraState;
  layers: FrameLayer[];
  overlay: string | null;
  paused: boolean;
}
