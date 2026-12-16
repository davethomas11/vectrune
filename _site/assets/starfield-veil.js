// Canvas 2D fallback for browsers without WebGPU, plus the landing-page visual controller.
// The primary WebGPU scene is authored in examples/vectormetal/graphics/header-starfield.rune.
(() => {
  const prefersReducedMotion = () =>
    window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  const isNarrow = () =>
    window.matchMedia && window.matchMedia('(max-width: 640px)').matches;

  function lightningAt(time) {
    const cycle = Math.floor(time / 10);
    const phase = time - cycle * 10;
    const side = phase >= 4 ? 1 : 0;
    const elapsed = phase - (side ? 4 : 2);
    const snap = elapsed >= 0.6 ? 1 : 0;
    const progress = elapsed - snap * 0.6;
    const pulse = progress > 0 && progress < 0.5 ? Math.sin(Math.PI * progress / 0.5) : 0;
    const glow = progress > 0 && progress < 0.6
      ? Math.min(progress / 0.12, 1) * Math.max(0, 1 - progress / 0.6)
      : 0;
    const growth = Math.max(0, Math.min(1, progress / 0.16));
    return { pulse, glow, growth, side, shape: cycle * 4 + side * 2 + snap };
  }

  const LIGHTNING_SEGMENTS = 28;

  function lightningPlacement(shape, side) {
    let seed = (Math.floor(shape / 2) + 1) >>> 0;
    const random = () => {
      seed ^= seed >>> 16;
      seed = Math.imul(seed, 0x7feb352d);
      seed ^= seed >>> 15;
      seed = Math.imul(seed, 0x846ca68b);
      seed ^= seed >>> 16;
      const value = (seed >>> 0) / 4294967296;
      seed = (seed + 0x9e3779b9) >>> 0;
      return value;
    };
    return {
      x: (side ? 0.60 : 0.13) + random() * 0.27,
      y: 0.30 + random() * 0.40,
      scale: 0.65 + random() * 0.80,
    };
  }

  function energyAt(time) {
    const cycle = Math.floor(time / 10);
    const elapsed = time - cycle * 10 - 6;
    const progress = elapsed / 2.4;
    const pulse = progress > 0 && progress < 1 ? Math.sin(Math.PI * progress) : 0;
    const side = cycle % 2;
    return { pulse, progress, side, ...lightningPlacement((cycle + 19) * 2, side) };
  }

  function makeLightning(cycle) {
    let seed = (cycle + 1) >>> 0;
    const random = () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return seed / 4294967296;
    };
    const segments = [];
    const branches = [];
    const angle = -Math.PI * 0.5 + (random() - 0.5) * 2.2;
    const grow = (startX, startY, direction, length, count, fork, startDistance) => {
      let x = startX;
      let y = startY;
      let travelled = startDistance;
      for (let i = 0; i < count && segments.length < LIGHTNING_SEGMENTS; i++) {
        direction += (random() - 0.5) * 1.15;
        const distance = length * (0.7 + random() * 0.6);
        const nextX = x + Math.cos(direction) * distance;
        const nextY = y + Math.sin(direction) * distance;
        segments.push({ x, y, nextX, nextY, start: travelled, end: travelled + distance });
        travelled += distance;
        if (fork && i > 0 && i < count - 1 && random() < 0.75) {
          const branchDirection = direction + (random() < 0.5 ? -1 : 1) * (0.65 + random() * 0.65);
          branches.push([nextX, nextY, branchDirection, length * 0.65, 2 + Math.floor(random() * 3), false, travelled]);
        }
        x = nextX;
        y = nextY;
      }
    };
    grow(0, 0, angle, 0.055, 9, true, 0);
    grow(0, 0, angle + Math.PI + (random() - 0.5) * 0.7, 0.045, 5, true, 0);
    for (const branch of branches) grow(...branch);
    const maxDistance = Math.max(...segments.map((segment) => segment.end));
    for (const segment of segments) {
      segment.start /= maxDistance;
      segment.end /= maxDistance;
    }
    return segments;
  }

  function visibleLightning(segments, growth) {
    const visible = [];
    for (const segment of segments) {
      const progress = Math.max(0, Math.min(1, (growth - segment.start) / (segment.end - segment.start)));
      if (progress > 0) {
        visible.push([segment.x, segment.y,
          segment.x + (segment.nextX - segment.x) * progress,
          segment.y + (segment.nextY - segment.y) * progress]);
      }
    }
    return visible;
  }

  let activeCleanup = null;

  function updateHeaderVeil() {
    const layout = document.querySelector('.app-layout');
    const header = document.querySelector('.site-header');
    if (!header) return;
    const isHome = layout?.dataset.route === 'home';
    const sheet = document.querySelector('.home-white-sheet');
    if (!isHome || !sheet) {
      header.dataset.headerVeil = 'false';
      return;
    }
    const headerHeight = header.getBoundingClientRect().height || 70;
    const sheetTop = sheet.getBoundingClientRect().top;
    header.dataset.headerVeil = sheetTop > headerHeight + 8 ? 'true' : 'false';
  }

  function mountStarfield(canvas) {
    if (!canvas || canvas.dataset.vmMounted === 'true') return () => {};
    canvas.dataset.vmMounted = 'true';

    const modeBadge = document.querySelector('[data-veil-mode]');
    const stage = canvas.closest('.starfield-veil');
    const reduced = prefersReducedMotion();

    const pointer = { x: 0.5, y: 0.5, pressed: 0 };
    let scrollProgress = 0;
    let scrollVelocity = 0;
    let lastScrollY = window.scrollY || 0;
    let disposed = false;
    let rafId = 0;
    const extraCleanup = [];
    if (stage && !reduced) {
      const letters = stage.querySelectorAll('.veil-wordmark > span');
      const animations = Array.from(letters, (letter, index) => letter.animate([
        { backgroundPosition: '150% 0, 0 0', offset: 0 },
        { backgroundPosition: '-50% 0, 0 0', offset: 0.3 },
        { backgroundPosition: '-50% 0, 0 0', offset: 1 },
      ], { duration: 9000, delay: index * 180, iterations: Infinity, easing: 'ease-in-out' }));
      extraCleanup.push(() => animations.forEach((animation) => animation.cancel()));
    }

    const onScroll = () => {
      const y = window.scrollY || 0;
      scrollVelocity = Math.min(Math.abs(y - lastScrollY) * 0.08, 3.0);
      lastScrollY = y;
      scrollProgress = Math.min(y / 680, 1.5);
      updateHeaderVeil();
    };

    const onPointerMove = (e) => {
      pointer.x = e.clientX / Math.max(window.innerWidth, 1);
      pointer.y = e.clientY / Math.max(window.innerHeight, 1);
    };
    const onPointerDown = (e) => {
      if (e.target && e.target.closest('a, button')) return;
      pointer.pressed = 1;
    };
    const onPointerUp = () => { pointer.pressed = 0; };

    window.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('pointermove', onPointerMove, { passive: true });
    if (stage) stage.addEventListener('pointerdown', onPointerDown, { passive: true });
    window.addEventListener('pointerup', onPointerUp, { passive: true });
    window.addEventListener('resize', updateHeaderVeil, { passive: true });
    onScroll();

    function isStageVisible() {
      if (!stage || !document.body.contains(canvas)) return false;
      if (canvas.clientWidth === 0 || canvas.clientHeight === 0) return false;
      const sheet = document.querySelector('.home-white-sheet');
      if (sheet && sheet.getBoundingClientRect().top <= 0) return false;
      return !document.hidden;
    }

    function startCanvas2D() {
      const ctx = canvas.getContext('2d');
      if (!ctx) {
        console.error('Starfield fallback requires a Canvas 2D context');
        if (modeBadge) modeBadge.textContent = 'Graphics unavailable';
        return;
      }
      const COUNT = isNarrow() ? 520 : 1300;
      if (modeBadge) modeBadge.textContent = 'Canvas 2D fallback';

      const stars = Array.from({ length: COUNT }, () => ({
        x: (Math.random() - 0.5) * 90,
        y: (Math.random() - 0.5) * 60,
        z: Math.random() * 100 + 1,
        w: Math.random(),
      }));

      const resize = () => {
        const dpr = Math.min(window.devicePixelRatio || 1, isNarrow() ? 1.5 : 2);
        canvas.width = Math.max(1, Math.floor(canvas.clientWidth * dpr));
        canvas.height = Math.max(1, Math.floor(canvas.clientHeight * dpr));
      };
      resize();
      window.addEventListener('resize', resize, { passive: true });
      extraCleanup.push(() => window.removeEventListener('resize', resize));

      let last = performance.now();
      let drawnOnce = false;
      let animationTime = 0;
      let lightningCycle = -1;
      let lightningSegments = [];
      let placement;
      const tick = (now) => {
        if (disposed) return;
        if (!reduced) rafId = requestAnimationFrame(tick);
        if (drawnOnce && !isStageVisible()) {
          last = now;
          return;
        }
        drawnOnce = true;

        const dt = reduced ? 0 : Math.min(Math.max((now - last) / 1000, 0), 0.05);
        last = now;
        animationTime += dt;
        scrollVelocity *= 0.90;

        const w = canvas.width;
        const h = canvas.height;
        const t = animationTime;
        ctx.fillStyle = '#040E11';
        ctx.fillRect(0, 0, w, h);

        const driftY = scrollProgress * h * 0.24;
        const swayX = Math.sin(t * 0.10) * w * 0.07;
        const swayY = Math.sin(t * 0.12) * h * 0.06;
        const light = 0.88 + 0.12 * Math.sin(t * 0.18);

        const g1 = ctx.createRadialGradient(w * 0.26 + swayX, h * 0.44 + swayY - driftY, 15, w * 0.26 + swayX, h * 0.44 + swayY - driftY, w * 0.58);
        g1.addColorStop(0, `rgba(64, 178, 174, ${0.47 * light})`);
        g1.addColorStop(0.45, 'rgba(40, 118, 122, 0.25)');
        g1.addColorStop(1, 'rgba(3, 10, 14, 0)');
        ctx.fillStyle = g1; ctx.fillRect(0, 0, w, h);

        const g2 = ctx.createRadialGradient(w * 0.74 - swayX, h * 0.54 - swayY - driftY * 0.72, 15, w * 0.74 - swayX, h * 0.54 - swayY - driftY * 0.72, w * 0.52);
        g2.addColorStop(0, `rgba(237, 125, 98, ${0.40 * (1.8 - light)})`);
        g2.addColorStop(0.48, 'rgba(165, 67, 46, 0.18)');
        g2.addColorStop(1, 'rgba(3, 10, 14, 0)');
        ctx.fillStyle = g2; ctx.fillRect(0, 0, w, h);

        const g3 = ctx.createRadialGradient(w * 0.50, h * 0.48 - driftY * 0.85, 10, w * 0.50, h * 0.48 - driftY * 0.85, w * 0.38);
        g3.addColorStop(0, 'rgba(134, 221, 211, 0.20)');
        g3.addColorStop(0.6, 'rgba(59, 124, 126, 0.11)');
        g3.addColorStop(1, 'rgba(3, 10, 14, 0)');
        ctx.fillStyle = g3; ctx.fillRect(0, 0, w, h);

        const energy = energyAt(t);
        if (energy.pulse > 0) {
          const x = w * energy.x;
          const y = h * energy.y;
          const radius = h * 0.5 * (0.10 + 0.26 * energy.progress) * energy.scale;
          const [r, g, b] = energy.side ? [230, 92, 51] : [46, 173, 176];
          const bloom = ctx.createRadialGradient(x, y, 0, x, y, radius);
          bloom.addColorStop(0, `rgba(${r}, ${g}, ${b}, ${0.22 * energy.pulse})`);
          bloom.addColorStop(0.45, `rgba(${r}, ${g}, ${b}, ${0.08 * energy.pulse})`);
          bloom.addColorStop(1, `rgba(${r}, ${g}, ${b}, 0)`);
          ctx.fillStyle = bloom; ctx.fillRect(0, 0, w, h);
        }

        const lightning = lightningAt(t);
        if (lightning.glow > 0 || lightning.pulse > 0) {
          if (lightning.shape !== lightningCycle) {
            lightningCycle = lightning.shape;
            lightningSegments = makeLightning(lightning.shape);
            placement = lightningPlacement(lightning.shape, lightning.side);
          }
          const x = w * placement.x;
          const y = h * placement.y;
          const radius = h * 0.30 * placement.scale;
          const [r, g, b] = lightning.side ? [255, 125, 74] : [56, 191, 214];
          const glow = ctx.createRadialGradient(x, y, 0, x, y, radius);
          glow.addColorStop(0, `rgba(${r}, ${g}, ${b}, ${0.20 * lightning.glow})`);
          glow.addColorStop(1, `rgba(${r}, ${g}, ${b}, 0)`);
          ctx.fillStyle = glow; ctx.fillRect(0, 0, w, h);

          ctx.save();
          ctx.translate(x, y);
          ctx.scale(h * 0.5 * placement.scale, -h * 0.5 * placement.scale);
          ctx.beginPath();
          for (const [x1, y1, x2, y2] of visibleLightning(lightningSegments, lightning.growth)) {
            ctx.moveTo(x1, y1);
            ctx.lineTo(x2, y2);
          }
          ctx.lineCap = 'round';
          ctx.lineJoin = 'round';
          if (lightning.pulse > 0) {
            ctx.strokeStyle = `rgba(${r}, ${g}, ${b}, ${0.30 * lightning.pulse})`;
            ctx.lineWidth = 0.025;
            ctx.stroke();
            const core = lightning.side ? '255, 205, 178' : '180, 236, 232';
            ctx.strokeStyle = `rgba(${core}, ${0.40 * lightning.pulse})`;
            ctx.lineWidth = 0.004;
            ctx.stroke();
          }
          ctx.restore();
        }

        const speed = (pointer.pressed ? 30 : 4.5) + scrollVelocity * 15;
        const camX = (pointer.x - 0.5) * 5;
        const camY = (pointer.y - 0.5) * -3 + scrollProgress * 6;
        const scale = Math.min(w, h) * 0.55;

        ctx.globalCompositeOperation = 'lighter';
        for (let i = 0; i < COUNT; i++) {
          const s = stars[i];
          s.z -= dt * speed;
          if (s.z < 0.7) s.z += 100;
          const px = (s.x - camX) / s.z;
          const py = (s.y - camY) / s.z;
          const sx = w * 0.5 + px * scale;
          const sy = h * 0.5 - py * scale;
          if (sx < -20 || sx > w + 20 || sy < -20 || sy > h + 20) continue;

          const alpha = Math.max(0, (0.2 + s.w * 0.75) * (1 - Math.max(0, (s.z - 65) / 36)));
          const r = Math.max(0.6, Math.min(2.8, 22 / s.z) * (0.65 + s.w * 0.6));
          const warm = Math.pow(s.w, 2.8);
          const cr = Math.round(115 + 135 * warm);
          const cg = Math.round(218 - 60 * warm);
          const cb = Math.round(210 - 90 * warm);

          if (!reduced && (pointer.pressed || scrollVelocity > 0.15)) {
            const stretch = (pointer.pressed ? 18 : scrollVelocity * 10) * Math.min(Math.hypot(px, py), 1.5);
            ctx.strokeStyle = `rgba(${cr},${cg},${cb},${alpha * 0.85})`;
            ctx.lineWidth = r * 0.85;
            ctx.beginPath();
            ctx.moveTo(sx, sy);
            ctx.lineTo(sx - px * stretch * 8, sy + py * stretch * 8);
            ctx.stroke();
          } else {
            ctx.fillStyle = `rgba(${cr},${cg},${cb},${alpha})`;
            ctx.beginPath();
            ctx.arc(sx, sy, r, 0, Math.PI * 2);
            ctx.fill();
          }
        }
        ctx.globalCompositeOperation = 'source-over';
      };
      rafId = requestAnimationFrame(tick);
    }

    let fallbackStarted = false;
    const startFallback = () => {
      if (!canvas.hidden && !fallbackStarted && !disposed) {
        fallbackStarted = true;
        startCanvas2D();
      }
    };
    const fallbackObserver = new MutationObserver(startFallback);
    fallbackObserver.observe(canvas, { attributes: true, attributeFilter: ['hidden'] });
    startFallback();

    return () => {
      disposed = true;
      cancelAnimationFrame(rafId);
      fallbackObserver.disconnect();
      extraCleanup.forEach((fn) => fn());
      window.removeEventListener('scroll', onScroll);
      window.removeEventListener('pointermove', onPointerMove);
      if (stage) stage.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('pointerup', onPointerUp);
      window.removeEventListener('resize', updateHeaderVeil);
    };
  }

  function sync() {
    const canvas = document.querySelector('[data-starfield-veil-canvas]');
    if (canvas) {
      if (canvas.dataset.vmMounted !== 'true') {
        if (activeCleanup) activeCleanup();
        activeCleanup = mountStarfield(canvas);
      }
    } else if (activeCleanup) {
      activeCleanup();
      activeCleanup = null;
    }
    updateHeaderVeil();
  }

  function boot() {
    sync();
    const root = document.getElementById('app') || document.body;
    const obs = new MutationObserver(() => sync());
    obs.observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ['data-route'] });
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
})();
