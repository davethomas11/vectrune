import type {
  BlendMode,
  FrameDrawList,
  ShapeDraw,
  Sprite2DConfig,
  SpriteDraw,
  SvgSpriteAsset,
  VectorGradient,
  VectorShape,
} from './types';

function compositeOp(blend?: BlendMode): GlobalCompositeOperation {
  switch (blend) {
    case 'add':
      return 'lighter';
    case 'screen':
      return 'screen';
    case 'multiply':
      return 'multiply';
    default:
      return 'source-over';
  }
}

function resolvePaint(
  ctx: CanvasRenderingContext2D,
  paint: string | undefined,
  grads: Map<string, CanvasGradient>,
): string | CanvasGradient | null {
  if (!paint || paint === 'none') return null;
  if (paint.startsWith('#')) return paint;
  return grads.get(paint) ?? null;
}

function buildGradients(
  ctx: CanvasRenderingContext2D,
  defs: Record<string, VectorGradient>,
): Map<string, CanvasGradient> {
  const map = new Map<string, CanvasGradient>();
  for (const [name, def] of Object.entries(defs)) {
    const grad =
      def.kind === 'linear'
        ? ctx.createLinearGradient(def.x1, def.y1, def.x2, def.y2)
        : ctx.createRadialGradient(def.cx, def.cy, def.r0, def.cx, def.cy, def.r1);
    for (const [offset, color] of def.stops) {
      grad.addColorStop(offset, color);
    }
    map.set(name, grad);
  }
  return map;
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
): void {
  const radius = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.arcTo(x + w, y, x + w, y + h, radius);
  ctx.arcTo(x + w, y + h, x, y + h, radius);
  ctx.arcTo(x, y + h, x, y, radius);
  ctx.arcTo(x, y, x + w, y, radius);
  ctx.closePath();
}

function renderVectorShapes(
  ctx: CanvasRenderingContext2D,
  shapes: VectorShape[],
  grads: Map<string, CanvasGradient>,
): void {
  for (const shape of shapes) {
    ctx.save();
    if (shape.opacity !== undefined) ctx.globalAlpha *= shape.opacity;
    if (shape.blend && shape.blend !== 'normal') {
      ctx.globalCompositeOperation = compositeOp(shape.blend);
    }

    if (shape.kind === 'group') {
      if (shape.tx || shape.ty) ctx.translate(shape.tx || 0, shape.ty || 0);
      if (shape.rot) ctx.rotate((shape.rot * Math.PI) / 180);
      const sx = (shape.sx ?? 1) * (shape.flipX ? -1 : 1);
      const sy = (shape.sy ?? 1) * (shape.flipY ? -1 : 1);
      if (sx !== 1 || sy !== 1) ctx.scale(sx, sy);
      renderVectorShapes(ctx, shape.children, grads);
      ctx.restore();
      continue;
    }

    const fill = resolvePaint(ctx, shape.fill, grads);
    const stroke = resolvePaint(ctx, shape.stroke, grads);
    if (shape.cap) ctx.lineCap = shape.cap;
    if (shape.join) ctx.lineJoin = shape.join;
    if (shape.strokeWidth !== undefined) ctx.lineWidth = shape.strokeWidth;

    if (shape.kind === 'path') {
      const path = new Path2D(shape.d);
      if (fill) {
        ctx.fillStyle = fill;
        ctx.fill(path);
      }
      if (stroke) {
        ctx.strokeStyle = stroke;
        ctx.stroke(path);
      }
      ctx.restore();
      continue;
    }

    if (shape.kind === 'rect') {
      if (shape.r && shape.r > 0) {
        drawRoundedRectPath(ctx, shape.x, shape.y, shape.w, shape.h, shape.r);
      } else {
        ctx.beginPath();
        ctx.rect(shape.x, shape.y, shape.w, shape.h);
      }
    } else if (shape.kind === 'circle') {
      ctx.beginPath();
      ctx.arc(shape.cx, shape.cy, shape.r, 0, Math.PI * 2);
    } else if (shape.kind === 'ellipse') {
      ctx.beginPath();
      ctx.ellipse(shape.cx, shape.cy, shape.rx, shape.ry, 0, 0, Math.PI * 2);
    } else if (shape.kind === 'line') {
      ctx.beginPath();
      ctx.moveTo(shape.x1, shape.y1);
      ctx.lineTo(shape.x2, shape.y2);
    } else if (shape.kind === 'poly' || shape.kind === 'polyline') {
      ctx.beginPath();
      const [p0, ...rest] = shape.points;
      ctx.moveTo(p0[0], p0[1]);
      for (const p of rest) ctx.lineTo(p[0], p[1]);
      if (shape.kind === 'poly') ctx.closePath();
    }

    if (fill && shape.kind !== 'line' && shape.kind !== 'polyline') {
      ctx.fillStyle = fill;
      ctx.fill();
    }
    if (stroke) {
      ctx.strokeStyle = stroke;
      ctx.stroke();
    }
    ctx.restore();
  }
}

export interface BakedSprite {
  source: HTMLCanvasElement | HTMLImageElement;
  sx: number;
  sy: number;
  sw: number;
  sh: number;
  width: number;
  height: number;
  originX: number;
  originY: number;
  ready: () => boolean;
}

export class SpriteCache {
  private readonly sprites = new Map<string, BakedSprite>();
  private readonly atlasImages = new Map<string, HTMLImageElement>();
  private readonly bakeScale: number;

  constructor(config: Sprite2DConfig, bakeScale = 2) {
    this.bakeScale = bakeScale;
    for (const [name, atlas] of Object.entries(config.atlases || {})) {
      this.addAtlas(name, atlas);
    }

    for (const [name, asset] of Object.entries(config.sprites)) {
      this.addSprite(name, asset);
    }
  }

  addAtlas(name: string, atlas: { dataUri?: string; url?: string; image?: HTMLImageElement }): void {
    const img =
      atlas.image ??
      (() => {
        const i = new Image();
        if (atlas.dataUri) i.src = atlas.dataUri;
        else if (atlas.url) i.src = atlas.url;
        return i;
      })();
    this.atlasImages.set(name, img);
  }

  addSprite(name: string, asset: Sprite2DConfig['sprites'][string]): void {
    if (asset.type === 'svg') {
      this.sprites.set(name, this.bakeSvg(asset, this.bakeScale));
    } else {
      const img = asset.image
        ? asset.image
        : asset.atlas
          ? this.atlasImages.get(asset.atlas)!
          : (() => {
              const i = new Image();
              if (asset.dataUri) i.src = asset.dataUri;
              else if (asset.url) i.src = asset.url;
              return i;
            })();
      const [rx, ry, rw, rh] = asset.region;
      this.sprites.set(name, {
        source: img,
        sx: rx,
        sy: ry,
        sw: rw,
        sh: rh,
        width: asset.width,
        height: asset.height,
        originX: asset.origin[0],
        originY: asset.origin[1],
        ready: () => img.complete && img.naturalWidth > 0,
      });
    }
  }

  evictSprite(name: string): void {
    this.sprites.delete(name);
  }

  evictAtlas(name: string): void {
    this.atlasImages.delete(name);
  }

  private bakeSvg(asset: SvgSpriteAsset, bakeScale: number): BakedSprite {
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.ceil(asset.width * bakeScale));
    canvas.height = Math.max(1, Math.ceil(asset.height * bakeScale));
    const ctx = canvas.getContext('2d');
    if (ctx) {
      ctx.scale(bakeScale, bakeScale);
      const grads = buildGradients(ctx, asset.defs || {});
      renderVectorShapes(ctx, asset.shapes, grads);
    }
    return {
      source: canvas,
      sx: 0,
      sy: 0,
      sw: canvas.width,
      sh: canvas.height,
      width: asset.width,
      height: asset.height,
      originX: asset.origin[0],
      originY: asset.origin[1],
      ready: () => true,
    };
  }

  get(name: string): BakedSprite | undefined {
    return this.sprites.get(name);
  }
}

function drawSpriteItem(
  ctx: CanvasRenderingContext2D,
  item: SpriteDraw,
  cache: SpriteCache,
  layerBlend: BlendMode,
): void {
  const baked = cache.get(item.sprite);
  if (!baked || !baked.ready()) return;

  const baseScale = item.scale ?? 1;
  const sx = (item.sx ?? baseScale) * (item.flip_x || item.flip ? -1 : 1);
  const sy = (item.sy ?? baseScale) * (item.flip_y ? -1 : 1);
  const rot = item.rot ?? 0;
  const alpha = item.alpha ?? 1;
  const blend = item.blend ?? layerBlend;

  const simple = rot === 0 && sx === 1 && sy === 1 && alpha === 1 && blend === layerBlend;
  if (simple) {
    ctx.drawImage(
      baked.source,
      baked.sx,
      baked.sy,
      baked.sw,
      baked.sh,
      item.x - baked.originX,
      item.y - baked.originY,
      baked.width,
      baked.height,
    );
    return;
  }

  ctx.save();
  if (alpha !== 1) ctx.globalAlpha *= alpha;
  if (blend !== layerBlend) ctx.globalCompositeOperation = compositeOp(blend);
  ctx.translate(item.x, item.y);
  if (rot !== 0) ctx.rotate(rot);
  if (sx !== 1 || sy !== 1) ctx.scale(sx, sy);
  ctx.drawImage(
    baked.source,
    baked.sx,
    baked.sy,
    baked.sw,
    baked.sh,
    -baked.originX,
    -baked.originY,
    baked.width,
    baked.height,
  );
  ctx.restore();
}

function drawShapeItem(
  ctx: CanvasRenderingContext2D,
  item: ShapeDraw,
  layerBlend: BlendMode,
): void {
  const alpha = item.alpha ?? 1;
  const blend = item.blend ?? layerBlend;
  const needsState = alpha !== 1 || blend !== layerBlend;
  if (needsState) {
    ctx.save();
    if (alpha !== 1) ctx.globalAlpha *= alpha;
    if (blend !== layerBlend) ctx.globalCompositeOperation = compositeOp(blend);
  }

  switch (item.kind) {
    case 'rect': {
      const x = item.x ?? 0;
      const y = item.y ?? 0;
      const w = item.w ?? 0;
      const h = item.h ?? 0;
      if (item.r && item.r > 0) {
        drawRoundedRectPath(ctx, x, y, w, h, item.r);
        if (item.fill) {
          ctx.fillStyle = item.fill;
          ctx.fill();
        }
        if (item.stroke) {
          ctx.strokeStyle = item.stroke;
          ctx.lineWidth = item.width ?? 1.5;
          ctx.stroke();
        }
      } else {
        if (item.fill) {
          ctx.fillStyle = item.fill;
          ctx.fillRect(x, y, w, h);
        }
        if (item.stroke) {
          ctx.strokeStyle = item.stroke;
          ctx.lineWidth = item.width ?? 1.5;
          ctx.strokeRect(x, y, w, h);
        }
      }
      break;
    }
    case 'circle': {
      ctx.beginPath();
      ctx.arc(item.x ?? 0, item.y ?? 0, Math.max(0, item.r ?? 0), 0, Math.PI * 2);
      if (item.fill) {
        ctx.fillStyle = item.fill;
        ctx.fill();
      }
      if (item.stroke) {
        ctx.strokeStyle = item.stroke;
        ctx.lineWidth = item.width ?? 1.5;
        ctx.stroke();
      }
      break;
    }
    case 'ring': {
      ctx.beginPath();
      ctx.arc(item.x ?? 0, item.y ?? 0, Math.max(0, item.r ?? 0), 0, Math.PI * 2);
      ctx.strokeStyle = item.stroke || item.fill || '#ffffff';
      ctx.lineWidth = item.width ?? 2;
      ctx.stroke();
      break;
    }
    case 'ellipse': {
      ctx.beginPath();
      ctx.ellipse(
        item.x ?? 0,
        item.y ?? 0,
        Math.max(0, item.rx ?? 0),
        Math.max(0, item.ry ?? 0),
        0,
        0,
        Math.PI * 2,
      );
      if (item.fill) {
        ctx.fillStyle = item.fill;
        ctx.fill();
      }
      if (item.stroke) {
        ctx.strokeStyle = item.stroke;
        ctx.lineWidth = item.width ?? 1.5;
        ctx.stroke();
      }
      break;
    }
    case 'line': {
      ctx.beginPath();
      ctx.moveTo(item.x1 ?? 0, item.y1 ?? 0);
      ctx.lineTo(item.x2 ?? 0, item.y2 ?? 0);
      ctx.strokeStyle = item.stroke || item.fill || '#ffffff';
      ctx.lineWidth = item.width ?? 2;
      ctx.lineCap = 'round';
      ctx.stroke();
      break;
    }
    case 'poly': {
      if (item.points && item.points.length >= 2) {
        ctx.beginPath();
        ctx.moveTo(item.points[0][0], item.points[0][1]);
        for (let i = 1; i < item.points.length; i++) {
          ctx.lineTo(item.points[i][0], item.points[i][1]);
        }
        ctx.closePath();
        if (item.fill) {
          ctx.fillStyle = item.fill;
          ctx.fill();
        }
        if (item.stroke) {
          ctx.strokeStyle = item.stroke;
          ctx.lineWidth = item.width ?? 1.5;
          ctx.stroke();
        }
      }
      break;
    }
    case 'text': {
      const size = item.size ?? 14;
      const weight = item.weight ?? '700';
      ctx.font = `${weight} ${size}px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace`;
      ctx.textAlign = item.align ?? 'left';
      ctx.textBaseline = 'middle';
      ctx.fillStyle = item.fill || '#edf3ff';
      ctx.fillText(String(item.text ?? ''), item.x ?? 0, item.y ?? 0);
      break;
    }
  }
  if (needsState) ctx.restore();
}

export function renderFrame(
  ctx: CanvasRenderingContext2D,
  frame: FrameDrawList,
  cache: SpriteCache,
  dpr: number,
): void {
  const { width, height, camera } = frame;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.fillStyle = frame.background;
  ctx.fillRect(0, 0, width, height);

  for (const layer of frame.layers) {
    if (layer.type === 'starfield') {
      const count = layer.count ?? 64;
      const colors = layer.colors && layer.colors.length ? layer.colors : ['#7c94b8', '#dcecff'];
      const t = (layer.ticks ?? 0) * layer.speed;
      const spanW = width + 8;
      // Draw 3 depth tiers with zero allocations (fast fillRect batches by color)
      for (let tier = 0; tier < 2; tier++) {
        ctx.fillStyle = colors[tier % colors.length];
        ctx.globalAlpha = tier === 0 ? 0.55 : 0.88;
        const speedMul = tier === 0 ? 0.45 : 1.45;
        const size = tier === 0 ? 2 : 3;
        const start = tier === 0 ? 0 : Math.floor(count * 0.62);
        const end = tier === 0 ? Math.floor(count * 0.62) : count;
        for (let i = start; i < end; i++) {
          const baseX = (i * 197 + 31) % spanW;
          const y = (i * 89 + 17) % (height - 46);
          const x = (((baseX - t * speedMul) % spanW) + spanW) % spanW - 4;
          ctx.fillRect(x, y, size, size);
        }
      }
      ctx.globalAlpha = 1;
      continue;
    }
    if (!layer.items.length) continue;
    ctx.save();
    if (layer.blend !== 'normal') {
      ctx.globalCompositeOperation = compositeOp(layer.blend);
    }
    if (layer.type === 'ui') {
      for (const item of layer.items) {
        if ('sprite' in item) {
          drawSpriteItem(ctx, item, cache, layer.blend);
        } else {
          drawShapeItem(ctx, item, layer.blend);
        }
      }
    } else if (layer.type === 'parallax') {
      const ox = -camera.x * layer.speed + camera.shake_x * layer.speed;
      const oy = -camera.y * layer.speed + camera.shake_y * layer.speed;
      ctx.translate(ox, oy);
      for (const item of layer.items) {
        if ('sprite' in item) {
          drawSpriteItem(ctx, item, cache, layer.blend);
        } else {
          drawShapeItem(ctx, item, layer.blend);
        }
      }
    } else {
      ctx.translate(width / 2 + camera.shake_x, height / 2 + camera.shake_y);
      if (camera.zoom !== 1) ctx.scale(camera.zoom, camera.zoom);
      ctx.translate(-width / 2 - camera.x, -height / 2 - camera.y);
      for (const item of layer.items) {
        if (layer.type === 'sprites' || 'sprite' in item) {
          drawSpriteItem(ctx, item as SpriteDraw, cache, layer.blend);
        } else {
          drawShapeItem(ctx, item as ShapeDraw, layer.blend);
        }
      }
    }
    ctx.restore();
  }

  if (frame.overlay) {
    ctx.save();
    ctx.fillStyle = 'rgba(6, 10, 20, 0.72)';
    const boxW = Math.min(width - 40, 440);
    const boxH = 116;
    const bx = (width - boxW) / 2;
    const by = (height - boxH) / 2;
    drawRoundedRectPath(ctx, bx, by, boxW, boxH, 10);
    ctx.fill();
    ctx.strokeStyle = '#5ce1ff';
    ctx.lineWidth = 2;
    ctx.stroke();

    ctx.fillStyle = '#edf3ff';
    ctx.font = '800 28px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(frame.overlay, width / 2, by + 44);

    ctx.fillStyle = '#93a3bc';
    ctx.font = '600 13px ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';
    const hint = frame.paused ? 'CLICK / TAP OR PRESS P TO RESUME' : 'CLICK / TAP OR PRESS ENTER TO LAUNCH';
    ctx.fillText(hint, width / 2, by + 84);
    ctx.restore();
  }
}
