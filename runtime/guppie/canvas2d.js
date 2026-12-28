function renderCanvas2D(context, canvas, scene, state, time, delta) {
  const width = Math.max(1, Math.floor(canvas.clientWidth * Math.min(window.devicePixelRatio || 1, 2)));
  const height = Math.max(1, Math.floor(canvas.clientHeight * Math.min(window.devicePixelRatio || 1, 2)));
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.fillStyle = '#030611';
  context.fillRect(0, 0, width, height);
  const scale = Math.min(width / scene.width, height / scene.height);
  context.setTransform(scale, 0, 0, scale, (width - scene.width * scale) / 2, (height - scene.height * scale) / 2);
  context.save();
  context.beginPath();
  context.rect(0, 0, scene.width, scene.height);
  context.clip();
  if (scene.origin_x || scene.origin_y) {
    context.translate(-(scene.origin_x || 0), -(scene.origin_y || 0));
  }
  const read = (value, item) => {
    if (typeof value === 'number') return value;
    const result = value.startsWith('item.') ? stateValue(item, value.slice(5)) : stateValue(state, value);
    if (typeof result !== 'number' || !Number.isFinite(result)) throw new Error(`Invalid Canvas 2D value ${value}`);
    return result;
  };
  let cam = null;
  if (scene.camera) {
    const c = stateValue(state, scene.camera);
    if (c && typeof c === 'object') {
      const deg = Math.PI / 180;
      const yaw = (c.angle || 0) * deg;
      const pitch = (c.pitch || 0) * deg;
      const cy = Math.cos(yaw), sy = Math.sin(yaw);
      const cp = Math.cos(pitch), sp = Math.sin(pitch);
      const focal = (scene.height * 0.5) / Math.tan(((scene.fov || 68) * 0.5) * deg);
      cam = {
        x: c.x || 0, y: c.y || 0, z: c.height || 0,
        fx: cy * cp, fy: sy * cp, fz: sp,
        rx: -sy, ry: cy,
        ux: -cy * sp, uy: -sy * sp, uz: cp,
        cy, sy, cp, sp, focal,
        cx: scene.width * 0.5, cy_s: scene.height * 0.5,
      };
      // Star Fox 64 style sky, pitched horizon, and scrolling perspective ground grid
      const horizon = Math.max(0, Math.min(scene.height, cam.cy_s + (sp / Math.max(0.25, cp)) * focal));
      const skyGrad = context.createLinearGradient(0, 0, 0, Math.max(1, horizon));
      skyGrad.addColorStop(0, '#0d224a');
      skyGrad.addColorStop(0.65, '#2b67b0');
      skyGrad.addColorStop(1, '#c0e2ef');
      context.fillStyle = skyGrad;
      context.fillRect(0, 0, scene.width, horizon);
      // Star Fox 64 faceted distant highland mountain range & drifting clouds
      const yawDeg = c.angle || 0;
      context.fillStyle = '#f4f1e6cc';
      for (let i = 0; i < 6; i++) {
        const cx = (((i * 210 - yawDeg * 3.8) % 1260) + 1260) % 1260 - 140;
        const cy = Math.max(18, horizon - 110 + (i % 3) * 26);
        if (cy < horizon - 22) {
          context.beginPath();
          context.ellipse(cx, cy, 48, 12, 0, 0, Math.PI * 2);
          context.fill();
        }
      }
      for (let i = 0; i < 9; i++) {
        const mx = (((i * 150 - yawDeg * 2.6) % 1350) + 1350) % 1350 - 180;
        const mh = 34 + (i % 3) * 26;
        const mw = 85 + (i % 2) * 35;
        context.fillStyle = '#25426b';
        context.beginPath();
        context.moveTo(mx - mw, horizon + 2);
        context.lineTo(mx, horizon - mh);
        context.lineTo(mx, horizon + 2);
        context.closePath();
        context.fill();
        context.fillStyle = '#3c6391';
        context.beginPath();
        context.moveTo(mx, horizon - mh);
        context.lineTo(mx + mw, horizon + 2);
        context.lineTo(mx, horizon + 2);
        context.closePath();
        context.fill();
      }
      const gndGrad = context.createLinearGradient(0, horizon, 0, scene.height);
      gndGrad.addColorStop(0, '#285a25');
      gndGrad.addColorStop(0.35, '#3f8434');
      gndGrad.addColorStop(0.75, '#2d6326');
      gndGrad.addColorStop(1, '#1a3b17');
      context.fillStyle = gndGrad;
      context.fillRect(0, horizon, scene.width, scene.height - horizon);
      // Project helper for 3D terrain / ground floor
      const proj = (wx, wy, wz) => {
        const dx = wx - cam.x, dy = wy - cam.y, dz = wz - cam.z;
        const d = dx * cam.fx + dy * cam.fy + dz * cam.fz;
        if (d <= 0.35) return null;
        return [
          cam.cx + ((dx * cam.rx + dy * cam.ry) / d) * focal,
          cam.cy_s - ((dx * cam.ux + dy * cam.uy + dz * cam.uz) / d) * focal,
          d,
        ];
      };
      if (scene.terrain && Array.isArray(scene.terrain.waves)) {
        // Real 3D faceted Star Fox 64 rolling hills mesh
        const t = scene.terrain;
        const step = t.step || 4.5;
        const half = 11;
        const n = half * 2 + 1;
        const gx0 = Math.floor(cam.x / step) * step;
        const gy0 = Math.floor(cam.y / step) * step;
        const parseHex = (hex) => {
          const h = (hex || '#468535').replace('#', '');
          const v = parseInt(h.slice(0, 6), 16);
          return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
        };
        const lowRgb = parseHex(t.low_color);
        const midRgb = parseHex(t.mid_color);
        const highRgb = parseHex(t.high_color);
        const verts = new Array(n * n);
        const heights = new Float32Array(n * n);
        for (let j = 0; j < n; j++) {
          const wy = gy0 + (j - half) * step;
          for (let i = 0; i < n; i++) {
            const wx = gx0 + (i - half) * step;
            let wz = t.base_height;
            for (const [amp, fx, fy, phase] of t.waves) {
              wz += amp * Math.sin(wx * fx + wy * fy + phase);
            }
            const idx = j * n + i;
            heights[idx] = wz;
            verts[idx] = proj(wx, wy, wz);
          }
        }
        const quads = [];
        for (let j = 0; j < n - 1; j++) {
          for (let i = 0; i < n - 1; i++) {
            const i00 = j * n + i;
            const i10 = i00 + 1;
            const i11 = i00 + n + 1;
            const i01 = i00 + n;
            const p00 = verts[i00], p10 = verts[i10], p11 = verts[i11], p01 = verts[i01];
            if (!p00 || !p10 || !p11 || !p01) continue;
            const depth = (p00[2] + p10[2] + p11[2] + p01[2]) * 0.25;
            if (depth > 64) continue;
            const avgH = (heights[i00] + heights[i10] + heights[i11] + heights[i01]) * 0.25;
            const slope = (heights[i10] - heights[i00]) + (heights[i01] - heights[i00]);
            quads.push({ p00, p10, p11, p01, depth, avgH, slope });
          }
        }
        quads.sort((a, b) => b.depth - a.depth);
        context.save();
        context.strokeStyle = t.grid_color || '#8ff27844';
        context.lineWidth = 0.85;
        for (const q of quads) {
          const hNorm = Math.max(-1, Math.min(1, (q.avgH - t.base_height) / 3.4));
          const aRgb = hNorm < 0 ? lowRgb : midRgb;
          const bRgb = hNorm < 0 ? midRgb : highRgb;
          const blend = hNorm < 0 ? hNorm + 1 : hNorm;
          const shade = Math.max(0.68, Math.min(1.26, 0.96 + q.slope * 0.14 - q.depth * 0.0035));
          const r = Math.min(255, Math.round((aRgb[0] + (bRgb[0] - aRgb[0]) * blend) * shade));
          const g = Math.min(255, Math.round((aRgb[1] + (bRgb[1] - aRgb[1]) * blend) * shade));
          const b = Math.min(255, Math.round((aRgb[2] + (bRgb[2] - aRgb[2]) * blend) * shade));
          context.fillStyle = `rgb(${r},${g},${b})`;
          context.beginPath();
          context.moveTo(q.p00[0], q.p00[1]);
          context.lineTo(q.p10[0], q.p10[1]);
          context.lineTo(q.p11[0], q.p11[1]);
          context.lineTo(q.p01[0], q.p01[1]);
          context.closePath();
          context.fill();
          context.stroke();
        }
        context.restore();
      } else {
        // Flat alternating perspective floor strips + wireframe grid
        const groundZ = cam.z - 1.75;
        for (let strip = 0; strip < 8; strip++) {
          const d1 = 4 + strip * 6;
          const d2 = d1 + 3;
          const p1 = proj(cam.x + cam.cy * d1, cam.y + cam.sy * d1, groundZ);
          const p2 = proj(cam.x + cam.cy * d2, cam.y + cam.sy * d2, groundZ);
          if (p1 && p2) {
            const yTop = Math.max(horizon, Math.min(p1[1], p2[1]));
            const yBot = Math.min(scene.height, Math.max(p1[1], p2[1]));
            if (yBot > yTop) {
              context.fillStyle = strip % 2 === 0 ? '#52a34238' : '#1b3d1730';
              context.fillRect(0, yTop, scene.width, yBot - yTop);
            }
          }
        }
        context.strokeStyle = '#9ef7b088';
        context.lineWidth = 1.6;
        context.beginPath();
        context.moveTo(0, horizon);
        context.lineTo(scene.width, horizon);
        context.stroke();
        context.save();
        context.strokeStyle = '#80f07266';
        context.lineWidth = 1.4;
        const gx0 = Math.floor(cam.x / 5) * 5;
        const gy0 = Math.floor(cam.y / 5) * 5;
        context.beginPath();
        for (let i = -8; i <= 8; i++) {
          const xLine = gx0 + i * 5;
          for (let seg = -40; seg < 40; seg += 10) {
            const a = proj(xLine, gy0 + seg, groundZ), b = proj(xLine, gy0 + seg + 10, groundZ);
            if (a && b) { context.moveTo(a[0], a[1]); context.lineTo(b[0], b[1]); }
          }
          const yLine = gy0 + i * 5;
          for (let seg = -40; seg < 40; seg += 10) {
            const c1 = proj(gx0 + seg, yLine, groundZ), c2 = proj(gx0 + seg + 10, yLine, groundZ);
            if (c1 && c2) { context.moveTo(c1[0], c1[1]); context.lineTo(c2[0], c2[1]); }
          }
        }
        context.stroke();
        context.restore();
      }
    }
  }
  const drawList = [];
  for (const shape of scene.shapes) {
    const items = shape.for_each ? stateValue(state, shape.for_each) : [null];
    if (!Array.isArray(items) || items.length > 1024) throw new Error(`Invalid Canvas 2D collection ${shape.for_each}`);
    for (const item of items) {
      if (item && item.visible === false) continue;
      if (shape.when !== null) {
        const condition = read(shape.when, item);
        if (shape.equals !== null ? condition !== shape.equals :
            shape.not_equals !== null ? condition === shape.not_equals : condition <= 0) continue;
      }
      let x = read(shape.x, item), y = read(shape.y, item);
      let depthScale = 1, depth = 0;
      if (cam && shape.z !== null && shape.z !== undefined) {
        const z = read(shape.z, item) + (shape.z_offset || 0);
        const dx = x - cam.x, dy = y - cam.y, dz = z - cam.z;
        depth = dx * cam.fx + dy * cam.fy + dz * cam.fz;
        if (depth <= 0.7 || depth > 72) continue;
        const side = dx * cam.rx + dy * cam.ry;
        const up = dx * cam.ux + dy * cam.uy + dz * cam.uz;
        x = cam.cx + (side / depth) * cam.focal;
        y = cam.cy_s - (up / depth) * cam.focal;
        depthScale = cam.focal / depth;
      }
      drawList.push({ shape, item, x, y, depthScale, depth, is3d: !!(cam && shape.z !== null && shape.z !== undefined) });
    }
  }
  // Painter's sort: 3D objects back-to-front, then 2D HUD overlays on top
  const world3d = drawList.filter(d => d.is3d).sort((a, b) => b.depth - a.depth);
  const hud2d = drawList.filter(d => !d.is3d);
  for (const { shape, item, x, y, depthScale } of [...world3d, ...hud2d]) {
    context.save();
    context.translate(x, y);
    context.rotate(shape.rotation * time);
    context.strokeStyle = context.fillStyle = context.shadowColor = shape.color;
    context.lineWidth = shape.line_width;
    context.shadowBlur = shape.glow;
    context.beginPath();
    if (shape.type === 'text' || shape.type === 'fps') {
      context.font = `bold ${shape.font_size}px monospace`;
      context.textAlign = 'center';
      context.textBaseline = 'middle';
      const label = shape.type === 'text' ? shape.text : `FPS ${!delta ? '---' : delta >= 0.1 ? '<=10' : Math.min(999, Math.round(1 / delta))}`;
      if (shape.stroke) context.strokeText(label, 0, 0); else context.fillText(label, 0, 0);
      context.restore();
      continue;
    } else if (shape.type === 'rect') {
      const w = read(shape.width, item) * depthScale, h = read(shape.height, item) * shape.height_scale * depthScale;
      if (w < 0 || h < 0) throw new Error('Canvas 2D rectangle dimensions cannot be negative');
      context.rect(-w / 2, -h / 2, w, h);
    } else if (shape.type === 'line') {
      context.moveTo(0, 0);
      context.lineTo(read(shape.x2, item) - x, read(shape.y2, item) - y);
    } else {
      const r = read(shape.radius, item) * depthScale;
      if (r < 0) throw new Error('Canvas 2D radius cannot be negative');
      if (shape.type === 'circle') context.arc(0, 0, r, 0, Math.PI * 2);
      else if (shape.type === 'triangle') {
        context.moveTo(0, -r * 1.15);
        context.lineTo(r * 0.95, r * 0.65);
        context.lineTo(-r * 0.95, r * 0.65);
        context.closePath();
      } else {
        context.moveTo(0, -r); context.lineTo(r, 0);
        context.lineTo(0, r); context.lineTo(-r, 0); context.closePath();
      }
    }
    if (shape.stroke || shape.type === 'line') context.stroke(); else context.fill();
    context.restore();
  }
  context.restore();
}
