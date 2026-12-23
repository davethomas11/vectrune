// ============================================================================
// Generic Pixel-3D Canvas Preview Widget for Rune-Web
//
// Any Rune-Web app (model editor, voxel/level editor, cutscene preview, game
// customizer) can mount `<canvas data-pixel3d-view="id">` and draw arbitrary
// Pixel-3D models using `pixel3d.draw("id", scene)` with orbit/zoom drag,
// analytic click-to-pick, floor grid, RGB axes, contact shadows, and bloom.
// ============================================================================

import { renderModel, type Block, type BlockModel, type ModelInstance } from './pixel3d/model';
import { EnhancedLighting, blendColor } from './pixel3d/enhanced_lighting';
import { ctx, withContext } from './context';
import type { RuneApp } from './types';

export interface Pixel3DPrimitiveSpec {
  id?: number | string;
  kind?: 'box' | 'sphere' | 'cylinder' | 'ramp';
  from?: [number, number, number];
  size?: [number, number, number];
  center?: [number, number, number];
  radius?: number;
  height?: number;
  color: string;
  emissive?: boolean;
  order?: number;
}

export interface Pixel3DModelSpec {
  unit?: number;
  x?: number;
  y?: number;
  z?: number;
  angle?: number;
  pitch?: number;
  scale?: number;
  dissolve?: number;
  contact_shadow?: number;
  pickable?: boolean;
  selected_id?: number | string | null;
  primitives: Pixel3DPrimitiveSpec[];
}

export interface Pixel3DGizmoSpec {
  mode: 'none' | 'move' | 'resize';
  origin: [number, number, number];
  unit?: number;
  step?: number;
  angle?: number;
  pitch?: number;
  scale?: number;
  size?: number;
}

export interface Pixel3DPlacePreviewSpec {
  kind: 'box' | 'sphere' | 'cylinder' | 'ramp';
  size?: [number, number, number];
  radius?: number;
  height?: number;
  unit?: number;
  model_x?: number;
  model_y?: number;
  model_z?: number;
  model_angle?: number;
  model_pitch?: number;
  model_scale?: number;
}

export interface Pixel3DPickHit {
  id: number | string | null;
  model_index: number;
  face: [number, number, number];
  point: [number, number, number];
  grid: [number, number, number];
  hit_floor: boolean;
}

export interface Pixel3DGizmoEvent {
  phase: 'start' | 'drag' | 'end';
  axis: 'x' | 'y' | 'z';
  mode: 'move' | 'resize';
  delta: number;
}

export interface Pixel3DScene {
  width?: number;
  height?: number;
  camera?: {
    yaw?: number;
    pitch?: number;
    zoom?: number;
    target_z?: number;
  };
  grid?: boolean;
  axes?: boolean;
  glow?: boolean;
  hud?: string;
  gizmo?: Pixel3DGizmoSpec | null;
  place_preview?: Pixel3DPlacePreviewSpec | null;
  models: Pixel3DModelSpec[];
}

const FOV_SCALE = 0.66;
const BG_TOP = 0xff221410;
const BG_BOTTOM = 0xff160d09;
const GRID_MINOR = 0xff36241b;
const GRID_MAJOR = 0xff523728;
const AXIS_X = 0xff6253ff;
const AXIS_Y = 0xff7be342;
const AXIS_Z = 0xffffc838;
const AXIS_HIGHLIGHT = 0xffffffff;
const SHADOW_COLOR = 0xff0b0910;
const WIREFRAME_COLOR = 0xff00e5ff;
const PLACE_PREVIEW_COLOR = 0xff14ff39; // Packed ABGR for neon lime (#39ff14)

interface CameraPose {
  x: number;
  y: number;
  height: number;
  angle: number;
  pitch: number;
  dirX: number;
  dirY: number;
  cp: number;
  sp: number;
  fovScale: number;
}

function clamp(v: number, lo: number, hi: number): number {
  const n = Number(v);
  return Number.isFinite(n) ? Math.max(lo, Math.min(hi, n)) : lo;
}

function packHex(hex: string): number {
  const cleaned = String(hex || '').trim().toLowerCase();
  const safe = /^#[0-9a-f]{6}$/.test(cleaned) ? cleaned : '#68e1e8';
  const rgb = Number.parseInt(safe.slice(1), 16);
  return (0xff000000 | ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff)) >>> 0;
}

function compileModelSpec(spec: Pixel3DModelSpec): { model: BlockModel; ids: Array<number | string> } {
  const unit = clamp(spec.unit ?? 1, 0.001, 4);
  const entries: Array<{ block: Block; id: number | string; order: number; loadIndex: number }> = [];
  const prims = Array.isArray(spec.primitives) ? spec.primitives : [];

  for (let i = 0; i < prims.length && entries.length < 256; i++) {
    const p = prims[i];
    if (!p || typeof p !== 'object') continue;
    const kind = p.kind || 'box';
    const color = packHex(p.color);
    const emissive = p.emissive ? true : undefined;
    const rawOrder = Number(p.order ?? 0);
    const order = Number.isFinite(rawOrder) ? Math.round(rawOrder) : 0;
    const id = p.id ?? i;

    if (kind === 'box' || kind === 'ramp') {
      const f = Array.isArray(p.from) ? p.from : [0, 0, 0];
      const s = Array.isArray(p.size) ? p.size : [1, 1, 1];
      const from: [number, number, number] = [Number(f[0] || 0) * unit, Number(f[1] || 0) * unit, Number(f[2] || 0) * unit];
      const size: [number, number, number] = [
        Math.max(0.001, Number(s[0] || 1) * unit),
        Math.max(0.001, Number(s[1] || 1) * unit),
        Math.max(0.001, Number(s[2] || 1) * unit),
      ];
      entries.push({
        block: {
          from,
          size,
          color,
          ...(kind === 'ramp' ? { shape: 'ramp' as const } : {}),
          ...(emissive ? { emissive } : {}),
          ...(order !== 0 ? { order } : {}),
        },
        id,
        order,
        loadIndex: entries.length,
      });
    } else {
      const c = Array.isArray(p.center) ? p.center : [0, 0, 0];
      const r = Math.max(0.001, Number(p.radius || 1) * unit);
      const h = kind === 'sphere' ? r * 2 : Math.max(0.001, Number(p.height || 2) * unit);
      const cx = Number(c[0] || 0) * unit;
      const cy = Number(c[1] || 0) * unit;
      const cz = Number(c[2] || 0) * unit;
      entries.push({
        block: {
          from: [cx - r, cy - r, cz - h / 2],
          size: [r * 2, r * 2, h],
          color,
          shape: kind,
          ...(emissive ? { emissive } : {}),
          ...(order !== 0 ? { order } : {}),
        },
        id,
        order,
        loadIndex: entries.length,
      });
    }
  }

  entries.sort((a, b) => a.order - b.order || a.loadIndex - b.loadIndex);
  const blocks = entries.map(e => e.block);
  const ids = entries.map(e => e.id);

  return {
    model: {
      blocks,
      ...(spec.contact_shadow && spec.contact_shadow > 0 ? { contactShadow: clamp(spec.contact_shadow, 0.05, 4) } : {}),
    },
    ids,
  };
}

function buildCamera(yawDeg: number, pitchDeg: number, distance: number, targetZ: number, width: number, height: number): CameraPose {
  const yaw = (yawDeg * Math.PI) / 180;
  const pitch = (pitchDeg * Math.PI) / 180;
  const dirX = Math.cos(yaw);
  const dirY = Math.sin(yaw);
  const cp = Math.cos(pitch);
  const sp = Math.sin(pitch);
  const aspect = width / Math.max(1, height);
  const fovScale = FOV_SCALE * (aspect / (16 / 10));
  return {
    x: -dirX * cp * distance,
    y: -dirY * cp * distance,
    height: targetZ - sp * distance,
    angle: yawDeg,
    pitch: pitchDeg,
    dirX,
    dirY,
    cp,
    sp,
    fovScale,
  };
}

function projectPoint(wx: number, wy: number, wz: number, cam: CameraPose, width: number, height: number): [number, number] | null {
  const dx = wx - cam.x;
  const dy = wy - cam.y;
  const dz = wz - cam.height;
  const forward = dx * cam.dirX + dy * cam.dirY;
  const d = forward * cam.cp + dz * cam.sp;
  if (d <= 0.05) return null;
  const side = -dx * cam.dirY + dy * cam.dirX;
  const up = dz * cam.cp - forward * cam.sp;
  return [(width / 2) * (1 + side / (d * cam.fovScale)), (height >> 1) - (up * height) / d];
}

function drawLine(buffer: Uint32Array, width: number, height: number, x0: number, y0: number, x1: number, y1: number, color: number): void {
  let ix0 = Math.round(x0);
  let iy0 = Math.round(y0);
  const ix1 = Math.round(x1);
  const iy1 = Math.round(y1);
  const dx = Math.abs(ix1 - ix0);
  const dy = Math.abs(iy1 - iy0);
  const sx = ix0 < ix1 ? 1 : -1;
  const sy = iy0 < iy1 ? 1 : -1;
  let err = dx - dy;
  let guard = width + height + 16;
  while (guard-- > 0) {
    if (ix0 >= 0 && ix0 < width && iy0 >= 0 && iy0 < height) buffer[iy0 * width + ix0] = color;
    if (ix0 === ix1 && iy0 === iy1) break;
    const e2 = err * 2;
    if (e2 > -dy) { err -= dy; ix0 += sx; }
    if (e2 < dx) { err += dx; iy0 += sy; }
  }
}

function drawWireframe(
  buffer: Uint32Array,
  block: Block,
  inst: ModelInstance,
  cam: CameraPose,
  width: number,
  height: number,
  color = WIREFRAME_COLOR,
): void {
  const scale = inst.scale ?? 1;
  const angle = ((inst.angle ?? 0) * Math.PI) / 180;
  const tilt = ((inst.pitch ?? 0) * Math.PI) / 180;
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const tc = Math.cos(tilt);
  const ts = Math.sin(tilt);
  const max = [block.from[0] + block.size[0], block.from[1] + block.size[1], block.from[2] + block.size[2]];
  const corners: Array<[number, number] | null> = [];
  for (let corner = 0; corner < 8; corner++) {
    let lx = (corner & 1 ? max[0] : block.from[0]) * scale;
    const ly = (corner & 2 ? max[1] : block.from[1]) * scale;
    let lz = (corner & 4 ? max[2] : block.from[2]) * scale;
    if (tilt !== 0) {
      const rx = lx;
      lx = rx * tc + lz * ts;
      lz = -rx * ts + lz * tc;
    }
    const wx = inst.x + lx * c - ly * s;
    const wy = inst.y + lx * s + ly * c;
    const wz = (inst.z ?? 0) + lz;
    corners.push(projectPoint(wx, wy, wz, cam, width, height));
  }
  const edges: Array<[number, number]> = [
    [0, 1], [2, 3], [4, 5], [6, 7],
    [0, 2], [1, 3], [4, 6], [5, 7],
    [0, 4], [1, 5], [2, 6], [3, 7],
  ];
  for (const [a, b] of edges) {
    const pa = corners[a];
    const pb = corners[b];
    if (pa && pb) drawLine(buffer, width, height, pa[0], pa[1], pb[0], pb[1], color);
  }
}

function drawFilledDisc(
  buffer: Uint32Array,
  width: number,
  height: number,
  cx: number,
  cy: number,
  r: number,
  color: number,
): void {
  const ir = Math.max(1, Math.round(r));
  const icx = Math.round(cx);
  const icy = Math.round(cy);
  const r2 = ir * ir;
  for (let dy = -ir; dy <= ir; dy++) {
    const py = icy + dy;
    if (py < 0 || py >= height) continue;
    const row = py * width;
    for (let dx = -ir; dx <= ir; dx++) {
      if (dx * dx + dy * dy > r2) continue;
      const px = icx + dx;
      if (px >= 0 && px < width) buffer[row + px] = color;
    }
  }
}

function drawFilledRect(
  buffer: Uint32Array,
  width: number,
  height: number,
  cx: number,
  cy: number,
  half: number,
  color: number,
): void {
  const h = Math.max(1, Math.round(half));
  const icx = Math.round(cx);
  const icy = Math.round(cy);
  for (let dy = -h; dy <= h; dy++) {
    const py = icy + dy;
    if (py < 0 || py >= height) continue;
    const row = py * width;
    for (let dx = -h; dx <= h; dx++) {
      const px = icx + dx;
      if (px >= 0 && px < width) buffer[row + px] = color;
    }
  }
}

function drawThickLine(
  buffer: Uint32Array,
  width: number,
  height: number,
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  thickness: number,
  color: number,
): void {
  if (thickness <= 1) {
    drawLine(buffer, width, height, x0, y0, x1, y1, color);
    return;
  }
  const r = Math.floor(thickness / 2);
  for (let oy = -r; oy <= r; oy++) {
    for (let ox = -r; ox <= r; ox++) {
      if (Math.abs(ox) + Math.abs(oy) <= r + 1) {
        drawLine(buffer, width, height, x0 + ox, y0 + oy, x1 + ox, y1 + oy, color);
      }
    }
  }
}

function localToWorldDir(
  lx: number,
  ly: number,
  lz: number,
  angleDeg: number,
  pitchDeg: number,
): [number, number, number] {
  const angle = (angleDeg * Math.PI) / 180;
  const tilt = (pitchDeg * Math.PI) / 180;
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const tc = Math.cos(tilt);
  const ts = Math.sin(tilt);
  let x = lx;
  let z = lz;
  if (tilt !== 0) {
    x = lx * tc + lz * ts;
    z = -lx * ts + lz * tc;
  }
  return [x * c - ly * s, x * s + ly * c, z];
}

interface ProjectedGizmoAxis {
  axis: 'x' | 'y' | 'z';
  color: number;
  ox: number;
  oy: number;
  tx: number;
  ty: number;
  axisLen: number;
}

function projectGizmoAxes(
  gizmo: Pixel3DGizmoSpec,
  cam: CameraPose,
  width: number,
  height: number,
): ProjectedGizmoAxis[] {
  if (!gizmo || gizmo.mode === 'none') return [];
  const o = gizmo.origin || [0, 0, 0];
  const o2 = projectPoint(o[0], o[1], o[2], cam, width, height);
  if (!o2) return [];
  const axisLen = clamp(gizmo.size ?? 0.72, 0.25, 3);
  const ang = gizmo.angle ?? 0;
  const pit = gizmo.pitch ?? 0;
  const defs: Array<{ axis: 'x' | 'y' | 'z'; dir: [number, number, number]; color: number }> = [
    { axis: 'x', dir: localToWorldDir(1, 0, 0, ang, pit), color: AXIS_X },
    { axis: 'y', dir: localToWorldDir(0, 1, 0, ang, pit), color: AXIS_Y },
    { axis: 'z', dir: localToWorldDir(0, 0, 1, ang, pit), color: AXIS_Z },
  ];
  const out: ProjectedGizmoAxis[] = [];
  for (const d of defs) {
    const t2 = projectPoint(
      o[0] + d.dir[0] * axisLen,
      o[1] + d.dir[1] * axisLen,
      o[2] + d.dir[2] * axisLen,
      cam,
      width,
      height,
    );
    if (t2) {
      out.push({ axis: d.axis, color: d.color, ox: o2[0], oy: o2[1], tx: t2[0], ty: t2[1], axisLen });
    }
  }
  return out;
}

function drawGizmo(
  buffer: Uint32Array,
  width: number,
  height: number,
  gizmo: Pixel3DGizmoSpec,
  cam: CameraPose,
  activeAxis: 'x' | 'y' | 'z' | null,
): void {
  const axes = projectGizmoAxes(gizmo, cam, width, height);
  if (axes.length === 0) return;
  const scalePx = Math.max(1, width / 320);
  const thickness = Math.max(2, Math.round(1.6 * scalePx));
  const tipSize = Math.max(3, Math.round(3.6 * scalePx));

  for (const a of axes) {
    const isActive = activeAxis === a.axis;
    const col = isActive ? AXIS_HIGHLIGHT : a.color;
    drawThickLine(buffer, width, height, a.ox, a.oy, a.tx, a.ty, isActive ? thickness + 1 : thickness, col);

    if (gizmo.mode === 'resize') {
      drawFilledRect(buffer, width, height, a.tx, a.ty, tipSize, col);
      if (isActive) {
        drawFilledRect(buffer, width, height, a.tx, a.ty, Math.max(1, tipSize - Math.round(scalePx)), a.color);
      }
    } else {
      // Arrowhead for move mode
      const dx = a.tx - a.ox;
      const dy = a.ty - a.oy;
      const len = Math.hypot(dx, dy);
      if (len > 4) {
        const ux = dx / len;
        const uy = dy / len;
        const headLen = Math.min(len * 0.45, Math.max(6, 7.5 * scalePx));
        const headW = Math.max(3, 4.2 * scalePx);
        const bx = a.tx - ux * headLen;
        const by = a.ty - uy * headLen;
        const lx = bx - uy * headW;
        const ly = by + ux * headW;
        const rx = bx + uy * headW;
        const ry = by - ux * headW;
        // Fill triangle by sweeping base->tip
        const steps = Math.max(4, Math.ceil(headLen));
        for (let s = 0; s <= steps; s++) {
          const f = s / steps;
          const x1 = lx + (a.tx - lx) * f;
          const y1 = ly + (a.ty - ly) * f;
          const x2 = rx + (a.tx - rx) * f;
          const y2 = ry + (a.ty - ry) * f;
          drawThickLine(buffer, width, height, x1, y1, x2, y2, Math.max(1, Math.round(scalePx * 0.9)), col);
        }
      } else {
        drawFilledDisc(buffer, width, height, a.tx, a.ty, tipSize, col);
      }
    }
  }
  drawFilledDisc(buffer, width, height, axes[0].ox, axes[0].oy, Math.max(2, Math.round(2.4 * scalePx)), AXIS_HIGHLIGHT);
}

function distToSegment(px: number, py: number, x0: number, y0: number, x1: number, y1: number): number {
  const vx = x1 - x0;
  const vy = y1 - y0;
  const len2 = vx * vx + vy * vy;
  if (len2 < 1e-6) return Math.hypot(px - x0, py - y0);
  const t = Math.max(0, Math.min(1, ((px - x0) * vx + (py - y0) * vy) / len2));
  return Math.hypot(px - (x0 + t * vx), py - (y0 + t * vy));
}

function hitTestGizmo(
  gizmo: Pixel3DGizmoSpec,
  cam: CameraPose,
  width: number,
  height: number,
  px: number,
  py: number,
  hitRadiusCanvas: number,
): { axis: 'x' | 'y' | 'z'; ux: number; uy: number; pxPerGrid: number } | null {
  const axes = projectGizmoAxes(gizmo, cam, width, height);
  let best: { axis: 'x' | 'y' | 'z'; dist: number; ux: number; uy: number; pxPerGrid: number } | null = null;
  const unit = clamp(gizmo.unit ?? 0.1, 0.001, 4);
  const scale = clamp(gizmo.scale ?? 1, 0.05, 8);
  for (const a of axes) {
    const dx = a.tx - a.ox;
    const dy = a.ty - a.oy;
    const segLen = Math.hypot(dx, dy);
    if (segLen < 3) continue;
    // Start hit-testing slightly away from the origin pivot so axes don't fight at the center
    const startFrac = Math.min(0.22, 6 / segLen);
    const sx = a.ox + dx * startFrac;
    const sy = a.oy + dy * startFrac;
    const dist = distToSegment(px, py, sx, sy, a.tx, a.ty);
    if (dist <= hitRadiusCanvas && (!best || dist < best.dist)) {
      const pxPerWorld = segLen / a.axisLen;
      best = {
        axis: a.axis,
        dist,
        ux: dx / segLen,
        uy: dy / segLen,
        pxPerGrid: Math.max(1, pxPerWorld * unit * scale),
      };
    }
  }
  return best ? { axis: best.axis, ux: best.ux, uy: best.uy, pxPerGrid: best.pxPerGrid } : null;
}

function drawStage(
  buffer: Uint32Array,
  depth: Float64Array,
  cam: CameraPose,
  width: number,
  height: number,
  showGrid: boolean,
  showAxes: boolean,
  shadows: Array<{ x: number; y: number; r: number; strength: number }>,
): void {
  const halfH = height >> 1;
  const invW2 = (2 / width) * cam.fovScale;
  for (let y = 0; y < height; y++) {
    const bg = blendColor(BG_TOP, BG_BOTTOM, y / Math.max(1, height - 1));
    const row = y * width;
    const v = (halfH - y - 0.5) / height;
    const rz = cam.sp + cam.cp * v;
    const hitFloor = Math.abs(rz) > 1e-6 && -cam.height / rz > 0.05;
    const floorDist = hitFloor ? -cam.height / rz : Infinity;
    if (!hitFloor || floorDist >= 28) {
      buffer.fill(bg, row, row + width);
      depth.fill(Infinity, row, row + width);
      continue;
    }

    const heading = cam.cp - cam.sp * v;
    const side0 = -cam.fovScale;
    let wx = cam.x + (cam.dirX * heading - cam.dirY * side0) * floorDist;
    let wy = cam.y + (cam.dirY * heading + cam.dirX * side0) * floorDist;
    const dwx = -cam.dirY * invW2 * floorDist;
    const dwy = cam.dirX * invW2 * floorDist;

    for (let x = 0; x < width; x++) {
      const idx = row + x;
      let color = bg;
      let pixelDepth = Infinity;

      if (Math.abs(wx) <= 4.02 && Math.abs(wy) <= 4.02) {
        const fade = Math.max(0, 1 - Math.hypot(wx, wy) / 5.4);
        if (showGrid) {
          const gx = Math.abs(wx - Math.round(wx));
          const gy = Math.abs(wy - Math.round(wy));
          const subX = Math.abs(wx * 2 - Math.round(wx * 2));
          const subY = Math.abs(wy * 2 - Math.round(wy * 2));
          if (showAxes && Math.abs(wy) < 0.032 && wx >= -0.02) {
            color = blendColor(bg, AXIS_X, 0.85 * fade);
            pixelDepth = floorDist;
          } else if (showAxes && Math.abs(wx) < 0.032 && wy >= -0.02) {
            color = blendColor(bg, AXIS_Y, 0.85 * fade);
            pixelDepth = floorDist;
          } else if (gx < 0.028 || gy < 0.028) {
            color = blendColor(bg, GRID_MAJOR, 0.72 * fade);
            pixelDepth = floorDist;
          } else if (subX < 0.022 || subY < 0.022) {
            color = blendColor(bg, GRID_MINOR, 0.42 * fade);
            pixelDepth = floorDist;
          }
        }
        for (const sh of shadows) {
          const sdx = (wx - sh.x) / sh.r;
          const sdy = (wy - sh.y) / (sh.r * 0.82);
          const sfade = 1 - sdx * sdx - sdy * sdy;
          if (sfade > 0) {
            color = blendColor(color, SHADOW_COLOR, sfade * sh.strength);
            if (pixelDepth === Infinity) pixelDepth = floorDist;
          }
        }
      }
      buffer[idx] = color;
      depth[idx] = pixelDepth;
      wx += dwx;
      wy += dwy;
    }
  }
  if (showAxes) {
    const a = projectPoint(0, 0, 0, cam, width, height);
    const b = projectPoint(0, 0, 2.2, cam, width, height);
    if (a && b) drawLine(buffer, width, height, a[0], a[1], b[0], b[1], AXIS_Z);
  }
}

/** Pure analytic raycast returning hit id, outward face normal, hit point, and floor-grid fallback. */
export function raycastPixel3DScene(
  scene: Pixel3DScene,
  px: number,
  py: number,
  camOverride?: { yaw: number; pitch: number; zoom: number },
): Pixel3DPickHit {
  const width = Math.max(80, Math.min(1920, Math.round(scene.width ?? 320)));
  const height = Math.max(60, Math.min(1200, Math.round(scene.height ?? 200)));
  const yaw = camOverride?.yaw ?? scene.camera?.yaw ?? -135;
  const pitch = camOverride?.pitch ?? scene.camera?.pitch ?? -24;
  const zoom = camOverride?.zoom ?? scene.camera?.zoom ?? 4.2;
  const targetZ = scene.camera?.target_z ?? 0.85;
  const cam = buildCamera(yaw, pitch, zoom, targetZ, width, height);

  const cx = (2 * px) / width - 1;
  const v = ((height >> 1) - py - 0.5) / height;
  const rxWorld = cam.dirX * cam.cp - cam.dirY * cam.fovScale * cx - cam.dirX * cam.sp * v;
  const ryWorld = cam.dirY * cam.cp + cam.dirX * cam.fovScale * cx - cam.dirY * cam.sp * v;
  const rzWorld = cam.sp + cam.cp * v;

  let bestDist = Infinity;
  let bestHit: Pixel3DPickHit | null = null;
  let primaryUnit = 0.1;

  const models = scene.models || [];
  for (let mIdx = 0; mIdx < models.length; mIdx++) {
    const spec = models[mIdx];
    if (spec.pickable === false) continue;
    const unit = clamp(spec.unit ?? 1, 0.001, 4);
    primaryUnit = unit;
    const { model, ids } = compileModelSpec(spec);
    const scale = spec.scale ?? 1;
    const angle = ((spec.angle ?? 0) * Math.PI) / 180;
    const tilt = ((spec.pitch ?? 0) * Math.PI) / 180;
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    const tc = Math.cos(tilt);
    const ts = Math.sin(tilt);
    const oriented = tilt !== 0;

    const ox = cam.x - (spec.x ?? 0);
    const oy = cam.y - (spec.y ?? 0);
    const origin: [number, number, number] = [
      (ox * c + oy * s) / scale,
      (-ox * s + oy * c) / scale,
      (cam.height - (spec.z ?? 0)) / scale,
    ];
    if (oriented) {
      const x = origin[0];
      origin[0] = x * tc - origin[2] * ts;
      origin[2] = x * ts + origin[2] * tc;
    }

    let rayX = (rxWorld * c + ryWorld * s) / scale;
    const rayY = (-rxWorld * s + ryWorld * c) / scale;
    let rayZ = rzWorld / scale;
    if (oriented) {
      const x = rayX;
      rayX = x * tc - rayZ * ts;
      rayZ = x * ts + rayZ * tc;
    }

    for (let i = 0; i < model.blocks.length; i++) {
      const block = model.blocks[i];
      const max = [block.from[0] + block.size[0], block.from[1] + block.size[1], block.from[2] + block.size[2]];
      let near = -Infinity;
      let far = Infinity;
      let nearAxis = 2;
      let nearSign = 1;
      let farAxis = 2;
      let farSign = 1;
      let valid = true;

      for (let axis = 0; axis < 3; axis++) {
        const comp = axis === 0 ? rayX : axis === 1 ? rayY : rayZ;
        if (Math.abs(comp) < 1e-12) {
          if (origin[axis] < block.from[axis] || origin[axis] > max[axis]) valid = false;
        } else {
          const a = (block.from[axis] - origin[axis]) / comp;
          const b = (max[axis] - origin[axis]) / comp;
          const lo = a <= b ? a : b;
          const hi = a <= b ? b : a;
          const loSign = a <= b ? -1 : 1;
          const hiSign = a <= b ? 1 : -1;
          if (lo > near) {
            near = lo;
            nearAxis = axis;
            nearSign = loSign;
          }
          if (hi < far) {
            far = hi;
            farAxis = axis;
            farSign = hiSign;
          }
        }
      }
      if (!valid || far < near) continue;

      let hitCurved = false;
      let hitRampSlope = false;

      if (block.shape === 'sphere' || block.shape === 'cylinder') {
        const center = [
          block.from[0] + block.size[0] / 2,
          block.from[1] + block.size[1] / 2,
          block.from[2] + block.size[2] / 2,
        ];
        const dx = origin[0] - center[0];
        const dy = origin[1] - center[1];
        const dz = origin[2] - center[2];
        const sphere = block.shape === 'sphere';
        const radius = block.size[0] / 2;
        const a = rayX * rayX + rayY * rayY + (sphere ? rayZ * rayZ : 0);
        const b = dx * rayX + dy * rayY + (sphere ? dz * rayZ : 0);
        const k = dx * dx + dy * dy + (sphere ? dz * dz : 0) - radius * radius;
        if (a < 1e-20) {
          if (k > 0) valid = false;
        } else {
          const disc = b * b - a * k;
          if (disc < 0) valid = false;
          else {
            const root = Math.sqrt(disc);
            const tLo = (-b - root) / a;
            const tHi = (-b + root) / a;
            if (tLo > near) {
              near = tLo;
              hitCurved = true;
            }
            far = Math.min(far, tHi);
          }
        }
      } else if (block.shape === 'ramp') {
        const slope = block.size[2] / block.size[0];
        const offset = origin[2] - block.from[2] - slope * (origin[0] - block.from[0]);
        const rate = rayZ - slope * rayX;
        if (Math.abs(rate) < 1e-12) {
          if (offset > 0) valid = false;
        } else if (rate < 0) {
          const tSlope = -offset / rate;
          if (tSlope > near) {
            near = tSlope;
            hitRampSlope = true;
          }
        } else if (rate > 0) {
          far = Math.min(far, -offset / rate);
        }
      }

      const useNear = near > 0.001;
      const hitT = useNear ? near : far;
      const eps = Math.max(1, hitT) * 1e-5;
      const sameBestModel = bestHit !== null && bestHit.model_index === mIdx;
      const winsPick = sameBestModel ? hitT <= bestDist + eps : hitT < bestDist;
      if (valid && far >= near && hitT > 0.001 && winsPick) {
        bestDist = sameBestModel ? Math.min(bestDist, hitT) : hitT;
        const lx = origin[0] + rayX * hitT;
        const ly = origin[1] + rayY * hitT;
        const lz = origin[2] + rayZ * hitT;
        const face: [number, number, number] = [0, 0, 0];

        if (hitRampSlope) {
          face[2] = 1;
        } else if (hitCurved && (block.shape === 'sphere' || block.shape === 'cylinder')) {
          const cxB = block.from[0] + block.size[0] / 2;
          const cyB = block.from[1] + block.size[1] / 2;
          const czB = block.from[2] + block.size[2] / 2;
          const nx = lx - cxB;
          const ny = ly - cyB;
          const nz = block.shape === 'sphere' ? lz - czB : 0;
          if (Math.abs(nx) >= Math.abs(ny) && Math.abs(nx) >= Math.abs(nz)) {
            face[0] = nx >= 0 ? 1 : -1;
          } else if (Math.abs(ny) >= Math.abs(nz)) {
            face[1] = ny >= 0 ? 1 : -1;
          } else {
            face[2] = nz >= 0 ? 1 : -1;
          }
        } else {
          const fAxis = useNear ? nearAxis : farAxis;
          const fSign = useNear ? nearSign : farSign;
          face[fAxis] = fSign;
        }

        const wx = cam.x + rxWorld * hitT;
        const wy = cam.y + ryWorld * hitT;
        const wz = cam.height + rzWorld * hitT;
        bestHit = {
          id: ids[i],
          model_index: mIdx,
          face,
          point: [Number(wx.toFixed(4)), Number(wy.toFixed(4)), Number(wz.toFixed(4))],
          grid: [Number((lx / unit).toFixed(3)), Number((ly / unit).toFixed(3)), Number((lz / unit).toFixed(3))],
          hit_floor: false,
        };
      }
    }
  }

  if (bestHit) return bestHit;

  // Floor plane fallback (z = 0)
  if (Math.abs(rzWorld) > 1e-6) {
    const tFloor = -cam.height / rzWorld;
    if (tFloor > 0.05 && tFloor < 28) {
      const wx = cam.x + rxWorld * tFloor;
      const wy = cam.y + ryWorld * tFloor;
      if (Math.abs(wx) <= 4.02 && Math.abs(wy) <= 4.02) {
        return {
          id: null,
          model_index: -1,
          face: [0, 0, 1],
          point: [Number(wx.toFixed(4)), Number(wy.toFixed(4)), 0],
          grid: [Number((wx / primaryUnit).toFixed(3)), Number((wy / primaryUnit).toFixed(3)), 0],
          hit_floor: true,
        };
      }
    }
  }

  return {
    id: null,
    model_index: -1,
    face: [0, 0, 1],
    point: [0, 0, 0],
    grid: [0, 0, 0],
    hit_floor: false,
  };
}

/** Pure analytic ray-pick against all pickable models in a generic Pixel3DScene. */
export function pickPixel3DPrimitive(
  scene: Pixel3DScene,
  px: number,
  py: number,
  camOverride?: { yaw: number; pitch: number; zoom: number },
): number | string | null {
  return raycastPixel3DScene(scene, px, py, camOverride).id;
}

function computePlacePreviewBlock(
  scene: Pixel3DScene,
  hit: Pixel3DPickHit,
): { block: Block; inst: ModelInstance } | null {
  const preview = scene.place_preview;
  if (!preview || (!hit.hit_floor && hit.id === null)) return null;
  const unit = clamp(preview.unit ?? 0.1, 0.001, 4);
  const kind = preview.kind || 'box';
  const sz = preview.size || [2, 2, 2];
  const r = preview.radius ?? 1.5;
  const h = kind === 'sphere' ? r * 2 : preview.height ?? 3;
  const inst: ModelInstance = {
    x: preview.model_x ?? 0,
    y: preview.model_y ?? 0,
    z: preview.model_z ?? 0,
    angle: preview.model_angle ?? 0,
    pitch: preview.model_pitch ?? 0,
    scale: clamp(preview.model_scale ?? 1, 0.05, 8),
  };

  let gx = hit.grid[0];
  let gy = hit.grid[1];
  let gz = hit.grid[2];

  if (hit.id !== null) {
    // Snap flush against the hit primitive's bounding face in grid coordinates
    const spec = scene.models[hit.model_index];
    const prim = spec?.primitives?.find(p => String(p.id) === String(hit.id));
    let minX = gx;
    let minY = gy;
    let minZ = gz;
    let maxX = gx;
    let maxY = gy;
    let maxZ = gz;
    if (prim) {
      if (prim.kind === 'sphere' || prim.kind === 'cylinder') {
        const c = prim.center || [0, 0, 1];
        const pr = prim.radius ?? 1;
        const ph = prim.kind === 'sphere' ? pr * 2 : prim.height ?? 2;
        minX = c[0] - pr;
        maxX = c[0] + pr;
        minY = c[1] - pr;
        maxY = c[1] + pr;
        minZ = c[2] - ph / 2;
        maxZ = c[2] + ph / 2;
      } else {
        const f = prim.from || [0, 0, 0];
        const s = prim.size || [1, 1, 1];
        minX = f[0];
        maxX = f[0] + s[0];
        minY = f[1];
        maxY = f[1] + s[1];
        minZ = f[2];
        maxZ = f[2] + s[2];
      }
    }
    const [nx, ny, nz] = hit.face;
    if (kind === 'box' || kind === 'ramp') {
      const fx = nx > 0 ? Math.round(maxX) : nx < 0 ? Math.round(minX) - sz[0] : Math.round(gx - sz[0] / 2);
      const fy = ny > 0 ? Math.round(maxY) : ny < 0 ? Math.round(minY) - sz[1] : Math.round(gy - sz[1] / 2);
      const fz = nz > 0 ? Math.round(maxZ) : nz < 0 ? Math.round(minZ) - sz[2] : Math.round(gz - sz[2] / 2);
      return {
        block: { from: [fx * unit, fy * unit, fz * unit], size: [sz[0] * unit, sz[1] * unit, sz[2] * unit], color: PLACE_PREVIEW_COLOR },
        inst,
      };
    }
    const cx = nx > 0 ? maxX + r : nx < 0 ? minX - r : Math.round(gx * 2) / 2;
    const cy = ny > 0 ? maxY + r : ny < 0 ? minY - r : Math.round(gy * 2) / 2;
    const cz = nz > 0 ? maxZ + h / 2 : nz < 0 ? minZ - h / 2 : Math.round(gz * 2) / 2;
    return {
      block: { from: [(cx - r) * unit, (cy - r) * unit, (cz - h / 2) * unit], size: [r * 2 * unit, r * 2 * unit, h * unit], color: PLACE_PREVIEW_COLOR },
      inst,
    };
  }

  // Floor placement (z = 0)
  if (kind === 'box' || kind === 'ramp') {
    const fx = Math.round(gx - sz[0] / 2);
    const fy = Math.round(gy - sz[1] / 2);
    return {
      block: { from: [fx * unit, fy * unit, 0], size: [sz[0] * unit, sz[1] * unit, sz[2] * unit], color: PLACE_PREVIEW_COLOR },
      inst,
    };
  }
  const cx = Math.round(gx * 2) / 2;
  const cy = Math.round(gy * 2) / 2;
  return {
    block: { from: [(cx - r) * unit, (cy - r) * unit, 0], size: [r * 2 * unit, r * 2 * unit, h * unit], color: PLACE_PREVIEW_COLOR },
    inst,
  };
}

// ---------------------------------------------------------------------------
// Global registry & DOM manager (preserves canvases across Rune-Web renders)
// ---------------------------------------------------------------------------

interface ActiveGizmoDrag {
  axis: 'x' | 'y' | 'z';
  mode: 'move' | 'resize';
  step: number;
  startClientX: number;
  startClientY: number;
  ux: number;
  uy: number;
  pxPerGrid: number;
  rectW: number;
  rectH: number;
  lastDelta: number;
  pointerId: number;
}

interface MountedView {
  renderedScene?: Pixel3DScene;
  renderedMemo?: string;
  id: string;
  canvas: HTMLCanvasElement;
  ctx2d: CanvasRenderingContext2D;
  width: number;
  height: number;
  buffer: Uint32Array;
  depth: Float64Array;
  image: ImageData;
  lighting: EnhancedLighting;
  yaw: number;
  pitch: number;
  zoom: number;
  dragging: boolean;
  moved: boolean;
  orbitOnly: boolean;
  pointerId: number;
  startX: number;
  startY: number;
  startYaw: number;
  startPitch: number;
  hoveredAxis: 'x' | 'y' | 'z' | null;
  gizmoDrag: ActiveGizmoDrag | null;
  hoverPreview: { block: Block; inst: ModelInstance } | null;
}

const lastScenes = new Map<string, Pixel3DScene>();
const mountedViews = new Map<string, MountedView>();

function resizeView(view: MountedView, width: number, height: number): void {
  if (view.width === width && view.height === height) return;
  view.width = width;
  view.height = height;
  view.canvas.width = width;
  view.canvas.height = height;
  view.ctx2d.imageSmoothingEnabled = false;
  view.buffer = new Uint32Array(width * height);
  view.depth = new Float64Array(width * height);
  view.image = new ImageData(new Uint8ClampedArray(view.buffer.buffer as ArrayBuffer), width, height);
}

function renderSceneToView(view: MountedView, scene: Pixel3DScene): void {
  const width = Math.max(80, Math.min(1920, Math.round(scene.width ?? 320)));
  const height = Math.max(60, Math.min(1200, Math.round(scene.height ?? 200)));
  resizeView(view, width, height);

  if (!view.dragging && scene.camera) {
    if (scene.camera.yaw !== undefined) view.yaw = Number(scene.camera.yaw);
    if (scene.camera.pitch !== undefined) view.pitch = Number(scene.camera.pitch);
    if (scene.camera.zoom !== undefined) view.zoom = Number(scene.camera.zoom);
  }
  const targetZ = Number(scene.camera?.target_z ?? 0.85);
  const cam = buildCamera(view.yaw, view.pitch, view.zoom, targetZ, width, height);

  const shadows: Array<{ x: number; y: number; r: number; strength: number }> = [];
  for (const m of scene.models || []) {
    if (m.contact_shadow && m.contact_shadow > 0) {
      const dissolve = clamp(m.dissolve ?? 0, 0, 1);
      const scale = clamp(m.scale ?? 1, 0.05, 8);
      const z = Number(m.z ?? 0);
      const strength = 0.38 * Math.max(0, 1 - Math.max(0, z) * 0.45) * (1 - dissolve);
      if (strength > 0.01) {
        shadows.push({ x: Number(m.x ?? 0), y: Number(m.y ?? 0), r: m.contact_shadow * scale, strength });
      }
    }
  }

  drawStage(view.buffer, view.depth, cam, width, height, scene.grid !== false, scene.axes !== false, shadows);

  const showGlow = scene.glow !== false;
  const emission = showGlow ? view.lighting.begin(width, height) : undefined;
  const wireframes: Array<{ block: Block; inst: ModelInstance }> = [];

  for (const spec of scene.models || []) {
    const compiled = compileModelSpec(spec);
    const inst: ModelInstance = {
      x: Number(spec.x ?? 0),
      y: Number(spec.y ?? 0),
      z: Number(spec.z ?? 0),
      angle: Number(spec.angle ?? 0),
      pitch: Number(spec.pitch ?? 0),
      scale: clamp(spec.scale ?? 1, 0.05, 8),
      dissolve: clamp(spec.dissolve ?? 0, 0, 1),
    };
    renderModel(
      compiled.model,
      inst,
      cam,
      cam.dirX,
      cam.dirY,
      cam.fovScale,
      width,
      height,
      view.buffer,
      view.depth,
      spec.pickable === false ? undefined : emission,
    );
    if (spec.selected_id !== undefined && spec.selected_id !== null && spec.selected_id !== -1) {
      const idx = compiled.ids.findIndex(id => String(id) === String(spec.selected_id));
      if (idx >= 0) wireframes.push({ block: compiled.model.blocks[idx], inst });
    }
  }

  if (showGlow) {
    view.lighting.finish(view.buffer, view.depth, cam, cam.dirX, cam.dirY, cam.fovScale, height >> 1, undefined, [], {});
  }
  for (const wf of wireframes) {
    drawWireframe(view.buffer, wf.block, wf.inst, cam, width, height);
  }
  if (scene.place_preview && view.hoverPreview) {
    drawWireframe(view.buffer, view.hoverPreview.block, view.hoverPreview.inst, cam, width, height, PLACE_PREVIEW_COLOR);
  }
  if (scene.gizmo && scene.gizmo.mode !== 'none') {
    const activeAxis = view.gizmoDrag ? view.gizmoDrag.axis : view.hoveredAxis;
    drawGizmo(view.buffer, width, height, scene.gizmo, cam, activeAxis);
  }

  view.ctx2d.putImageData(view.image, 0, 0);
  view.renderedScene = scene;
  view.renderedMemo = view.canvas.dataset.runeMemo;
  view.canvas.dataset.renderedYaw = String(Math.round(view.yaw));
  view.canvas.dataset.renderedPitch = String(Math.round(view.pitch));

  if (scene.hud !== undefined && typeof document !== 'undefined') {
    const hud = document.querySelector<HTMLElement>(`[data-pixel3d-hud="${view.id}"]`);
    if (hud) hud.textContent = String(scene.hud);
  }
}

/** Generic runtime statement target: `pixel3d.draw(viewId, scene)`. */
export function drawPixel3DView(viewId: string, scene: Pixel3DScene): void {
  const id = String(viewId || 'main');
  if (!scene || typeof scene !== 'object') return;
  lastScenes.set(id, scene);
  if (typeof document === 'undefined') return;
  const mounted = mountedViews.get(id);
  if (mounted && mounted.canvas.isConnected) {
    if (!scene.place_preview) mounted.hoverPreview = null;
    if (!scene.gizmo || scene.gizmo.mode === 'none') mounted.hoveredAxis = null;
    renderSceneToView(mounted, scene);
  }
}

export function getLastPixel3DScene(viewId: string): Pixel3DScene | undefined {
  return lastScenes.get(String(viewId || 'main'));
}

export function createPixel3DViewManager() {
  const capturedContext = () => ctx();

  function attachEvents(view: MountedView, app: RuneApp): void {
    const captured = capturedContext();
    const canvas = view.canvas;

    const notifyOrbit = () => {
      const action = canvas.dataset.pixel3dOrbit;
      if (!action) return;
      withContext(captured, () => {
        app.invokeAction(action, [Math.round(view.yaw), Math.round(view.pitch), Number(view.zoom.toFixed(2))]);
      });
    };

    const emitGizmo = (evt: Pixel3DGizmoEvent) => {
      const action = canvas.dataset.pixel3dGizmo;
      if (!action) return;
      withContext(captured, () => {
        app.invokeAction(action, [evt]);
      });
    };

    const canvasCoords = (event: PointerEvent): { px: number; py: number; rectW: number; rectH: number } | null => {
      const rect = canvas.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return null;
      return {
        px: ((event.clientX - rect.left) / rect.width) * view.width,
        py: ((event.clientY - rect.top) / rect.height) * view.height,
        rectW: rect.width,
        rectH: rect.height,
      };
    };

    const onWindowGizmoMove = (event: PointerEvent) => {
      const drag = view.gizmoDrag;
      if (!drag || event.pointerId !== drag.pointerId) return;
      const dxCanvas = ((event.clientX - drag.startClientX) / Math.max(1, drag.rectW)) * view.width;
      const dyCanvas = ((event.clientY - drag.startClientY) / Math.max(1, drag.rectH)) * view.height;
      const rawGrid = (dxCanvas * drag.ux + dyCanvas * drag.uy) / drag.pxPerGrid;
      const snapped = Number((Math.round(rawGrid / drag.step) * drag.step).toFixed(3));
      if (snapped !== drag.lastDelta) {
        drag.lastDelta = snapped;
        emitGizmo({ phase: 'drag', axis: drag.axis, mode: drag.mode, delta: snapped });
      }
    };

    const onWindowGizmoEnd = (event: PointerEvent) => {
      const drag = view.gizmoDrag;
      if (!drag || event.pointerId !== drag.pointerId) return;
      view.gizmoDrag = null;
      if (typeof window !== 'undefined') {
        window.removeEventListener('pointermove', onWindowGizmoMove);
        window.removeEventListener('pointerup', onWindowGizmoEnd);
        window.removeEventListener('pointercancel', onWindowGizmoEnd);
      }
      canvas.style.cursor = 'grab';
      emitGizmo({ phase: 'end', axis: drag.axis, mode: drag.mode, delta: drag.lastDelta });
      const scene = lastScenes.get(view.id);
      if (scene) renderSceneToView(view, scene);
    };

    canvas.addEventListener('contextmenu', (event: MouseEvent) => {
      event.preventDefault();
    });

    canvas.addEventListener('pointerdown', (event: PointerEvent) => {
      if (event.button !== 0 && event.button !== 2) return;
      const isRight = event.button === 2;
      const scene = lastScenes.get(view.id);

      // Left-click checks gizmo handles first when a gizmo is visible
      if (!isRight && scene && scene.gizmo && scene.gizmo.mode !== 'none' && canvas.dataset.pixel3dGizmo) {
        const coords = canvasCoords(event);
        if (coords) {
          const targetZ = Number(scene.camera?.target_z ?? 0.85);
          const cam = buildCamera(view.yaw, view.pitch, view.zoom, targetZ, view.width, view.height);
          const hitRadius = Math.max(10, (14 / coords.rectW) * view.width);
          const hit = hitTestGizmo(scene.gizmo, cam, view.width, view.height, coords.px, coords.py, hitRadius);
          if (hit) {
            event.preventDefault();
            view.gizmoDrag = {
              axis: hit.axis,
              mode: scene.gizmo.mode,
              step: clamp(scene.gizmo.step ?? 1, 0.1, 10),
              startClientX: event.clientX,
              startClientY: event.clientY,
              ux: hit.ux,
              uy: hit.uy,
              pxPerGrid: hit.pxPerGrid,
              rectW: coords.rectW,
              rectH: coords.rectH,
              lastDelta: 0,
              pointerId: event.pointerId,
            };
            view.hoveredAxis = hit.axis;
            canvas.style.cursor = 'grabbing';
            if (typeof window !== 'undefined') {
              window.addEventListener('pointermove', onWindowGizmoMove);
              window.addEventListener('pointerup', onWindowGizmoEnd);
              window.addEventListener('pointercancel', onWindowGizmoEnd);
            }
            emitGizmo({ phase: 'start', axis: hit.axis, mode: scene.gizmo.mode, delta: 0 });
            renderSceneToView(view, scene);
            return;
          }
        }
      }

      view.dragging = true;
      view.moved = false;
      view.orbitOnly = isRight;
      view.pointerId = event.pointerId;
      view.startX = event.clientX;
      view.startY = event.clientY;
      view.startYaw = view.yaw;
      view.startPitch = view.pitch;
      try { canvas.setPointerCapture(event.pointerId); } catch { /* noop */ }
    });

    canvas.addEventListener('pointermove', (event: PointerEvent) => {
      if (view.gizmoDrag) return;
      const scene = lastScenes.get(view.id);
      if (view.dragging) {
        if (event.pointerId !== view.pointerId) return;
        const dx = event.clientX - view.startX;
        const dy = event.clientY - view.startY;
        if (Math.hypot(dx, dy) > 4) view.moved = true;
        view.yaw = ((view.startYaw + dx * 0.65 + 540) % 360) - 180;
        view.pitch = Math.max(-82, Math.min(60, view.startPitch - dy * 0.45));
        if (scene) renderSceneToView(view, scene);
        return;
      }

      if (!scene) return;
      const coords = canvasCoords(event);
      if (!coords) return;

      // Hover highlight for gizmo handles
      if (scene.gizmo && scene.gizmo.mode !== 'none') {
        const targetZ = Number(scene.camera?.target_z ?? 0.85);
        const cam = buildCamera(view.yaw, view.pitch, view.zoom, targetZ, view.width, view.height);
        const hitRadius = Math.max(10, (14 / coords.rectW) * view.width);
        const hit = hitTestGizmo(scene.gizmo, cam, view.width, view.height, coords.px, coords.py, hitRadius);
        const nextAxis = hit ? hit.axis : null;
        canvas.style.cursor = nextAxis ? 'pointer' : 'grab';
        if (nextAxis !== view.hoveredAxis) {
          view.hoveredAxis = nextAxis;
          renderSceneToView(view, scene);
        }
        return;
      }

      // Hover wireframe preview for place mode
      if (scene.place_preview) {
        canvas.style.cursor = 'crosshair';
        const hit = raycastPixel3DScene(scene, coords.px, coords.py, {
          yaw: view.yaw,
          pitch: view.pitch,
          zoom: view.zoom,
        });
        view.hoverPreview = computePlacePreviewBlock(scene, hit);
        renderSceneToView(view, scene);
        return;
      }

      canvas.style.cursor = 'grab';
    });

    canvas.addEventListener('pointerleave', () => {
      const scene = lastScenes.get(view.id);
      let dirty = false;
      if (view.hoveredAxis !== null && !view.gizmoDrag) {
        view.hoveredAxis = null;
        dirty = true;
      }
      if (view.hoverPreview !== null) {
        view.hoverPreview = null;
        dirty = true;
      }
      if (dirty && scene) renderSceneToView(view, scene);
    });

    const finish = (event: PointerEvent) => {
      if (!view.dragging || event.pointerId !== view.pointerId) return;
      view.dragging = false;
      const wasOrbitOnly = view.orbitOnly;
      view.orbitOnly = false;
      try { canvas.releasePointerCapture(event.pointerId); } catch { /* noop */ }

      if (!view.moved && !wasOrbitOnly) {
        const hitAction = canvas.dataset.pixel3dHit;
        const pickAction = canvas.dataset.pixel3dPick;
        const scene = lastScenes.get(view.id);
        if ((hitAction || pickAction) && scene) {
          const coords = canvasCoords(event);
          if (coords) {
            const hit = raycastPixel3DScene(scene, coords.px, coords.py, {
              yaw: view.yaw,
              pitch: view.pitch,
              zoom: view.zoom,
            });
            if (hitAction) {
              withContext(captured, () => {
                app.invokeAction(hitAction, [hit]);
              });
            } else if (pickAction && hit.id !== null) {
              withContext(captured, () => {
                app.invokeAction(pickAction, [hit.id]);
              });
            }
          }
        }
      } else if (view.moved) {
        notifyOrbit();
      }
    };

    canvas.addEventListener('pointerup', finish);
    canvas.addEventListener('pointercancel', finish);

    canvas.addEventListener(
      'wheel',
      (event: WheelEvent) => {
        event.preventDefault();
        const factor = event.deltaY > 0 ? 1.09 : 0.92;
        view.zoom = Math.max(1.4, Math.min(14, Number((view.zoom * factor).toFixed(2))));
        const scene = lastScenes.get(view.id);
        if (scene) renderSceneToView(view, scene);
        notifyOrbit();
      },
      { passive: false },
    );
  }

  function detach(root: HTMLElement): Map<string, HTMLCanvasElement> {
    const saved = new Map<string, HTMLCanvasElement>();
    for (const el of Array.from(root.querySelectorAll<HTMLCanvasElement>('canvas[data-pixel3d-view]'))) {
      const id = el.dataset.pixel3dView;
      if (id && mountedViews.get(id)?.canvas === el) {
        el.remove();
        saved.set(id, el);
      }
    }
    return saved;
  }

  function restore(root: HTMLElement, saved: Map<string, HTMLCanvasElement>, app: RuneApp): void {
    const seen = new Set<string>();
    for (const placeholder of Array.from(root.querySelectorAll<HTMLCanvasElement>('canvas[data-pixel3d-view]'))) {
      const id = placeholder.dataset.pixel3dView || 'main';
      seen.add(id);
      const old = saved.get(id);
      const existing = mountedViews.get(id);
      if (existing && existing.canvas === placeholder) {
        const scene = lastScenes.get(id);
        // Explicit draws and pointer events paint immediately. A memoized
        // canvas retains its pixels during unrelated DOM updates. An external
        // HUD may have been replaced independently, so keep restoring it.
        const memo = placeholder.dataset.runeMemo;
        if (scene && (memo === undefined || memo !== existing.renderedMemo ||
            scene !== existing.renderedScene || scene.hud !== undefined)) {
          renderSceneToView(existing, scene);
        }
        continue;
      }
      if (old && existing) {
        for (const attr of Array.from(placeholder.attributes)) {
          if (attr.name !== 'width' && attr.name !== 'height') old.setAttribute(attr.name, attr.value);
        }
        placeholder.replaceWith(old);
        const scene = lastScenes.get(id);
        if (scene) renderSceneToView(existing, scene);
        continue;
      }

      const ctx2d = placeholder.getContext('2d');
      if (!ctx2d) continue;
      const width = 320;
      const height = 200;
      placeholder.width = width;
      placeholder.height = height;
      ctx2d.imageSmoothingEnabled = false;
      const buffer = new Uint32Array(width * height);
      const depth = new Float64Array(width * height);
      const image = new ImageData(new Uint8ClampedArray(buffer.buffer as ArrayBuffer), width, height);
      const view: MountedView = {
        id,
        canvas: placeholder,
        ctx2d,
        width,
        height,
        buffer,
        depth,
        image,
        lighting: new EnhancedLighting(),
        yaw: -135,
        pitch: -24,
        zoom: 4.2,
        dragging: false,
        moved: false,
        orbitOnly: false,
        pointerId: -1,
        startX: 0,
        startY: 0,
        startYaw: -135,
        startPitch: -24,
        hoveredAxis: null,
        gizmoDrag: null,
        hoverPreview: null,
      };
      mountedViews.set(id, view);
      attachEvents(view, app);
      const scene = lastScenes.get(id);
      if (scene) renderSceneToView(view, scene);
    }
    for (const [id] of mountedViews) {
      if (!seen.has(id)) mountedViews.delete(id);
    }
  }

  return { detach, restore };
}
