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
  const read = (value, item) => {
    if (typeof value === 'number') return value;
    const result = value.startsWith('item.') ? stateValue(item, value.slice(5)) : stateValue(state, value);
    if (typeof result !== 'number' || !Number.isFinite(result)) throw new Error(`Invalid Canvas 2D value ${value}`);
    return result;
  };
  for (const shape of scene.shapes) {
    const items = shape.for_each ? stateValue(state, shape.for_each) : [null];
    if (!Array.isArray(items) || items.length > 1024) throw new Error(`Invalid Canvas 2D collection ${shape.for_each}`);
    for (const item of items) {
      if (shape.when !== null) {
        const condition = read(shape.when, item);
        if (shape.equals !== null ? condition !== shape.equals :
            shape.not_equals !== null ? condition === shape.not_equals : condition <= 0) continue;
      }
      const x = read(shape.x, item), y = read(shape.y, item);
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
        const w = read(shape.width, item), h = read(shape.height, item) * shape.height_scale;
        if (w < 0 || h < 0) throw new Error('Canvas 2D rectangle dimensions cannot be negative');
        context.rect(-w / 2, -h / 2, w, h);
      } else if (shape.type === 'line') {
        context.moveTo(0, 0);
        context.lineTo(read(shape.x2, item) - x, read(shape.y2, item) - y);
      } else {
        const r = read(shape.radius, item);
        if (r < 0) throw new Error('Canvas 2D radius cannot be negative');
        if (shape.type === 'circle') context.arc(0, 0, r, 0, Math.PI * 2);
        else {
          context.moveTo(0, -r); context.lineTo(r, 0);
          context.lineTo(0, r); context.lineTo(-r, 0); context.closePath();
        }
      }
      if (shape.stroke || shape.type === 'line') context.stroke(); else context.fill();
      context.restore();
    }
  }
  context.restore();
}
