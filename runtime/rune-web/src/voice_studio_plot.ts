import type { VoiceEnvelope } from './types';

export function drawEnvelope(canvas: HTMLCanvasElement, { attack, decay, sustain, release }: VoiceEnvelope): void {
  const hold = Math.max(.28, (attack + decay + release) * .2);
  const length = attack + decay + hold + release;
  drawPlot(canvas, (ctx, w, h) => {
    const x = (time: number) => 5 + time / length * (w - 10);
    const bottom = h - 7;
    const sustainY = bottom - sustain * (h - 14);
    ctx.moveTo(x(0), bottom);
    ctx.lineTo(x(attack), 7);
    ctx.lineTo(x(attack + decay), sustainY);
    ctx.lineTo(x(length - release), sustainY);
    ctx.lineTo(x(length), bottom);
  });
}

export function drawPlot(canvas: HTMLCanvasElement, trace: (ctx: CanvasRenderingContext2D, w: number, h: number) => void): void {
  const w = canvas.clientWidth, h = canvas.clientHeight;
  const ctx = canvas.getContext('2d');
  if (!w || !h || !ctx) return;
  const scale = window.devicePixelRatio || 1;
  if (canvas.width !== Math.round(w * scale) || canvas.height !== Math.round(h * scale)) {
    canvas.width = Math.round(w * scale);
    canvas.height = Math.round(h * scale);
  }
  ctx.setTransform(scale, 0, 0, scale, 0, 0);
  ctx.clearRect(0, 0, w, h);
  ctx.strokeStyle = '#28413c';
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let x = 0; x <= w; x += 12) { ctx.moveTo(x, 0); ctx.lineTo(x, h); }
  for (let y = h / 2 % 12; y <= h; y += 12) { ctx.moveTo(0, y); ctx.lineTo(w, y); }
  ctx.stroke();
  ctx.beginPath();
  trace(ctx, w, h);
  ctx.strokeStyle = '#74e3c4';
  ctx.lineWidth = 1.5;
  ctx.stroke();
}
