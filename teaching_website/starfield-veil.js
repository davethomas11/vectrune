// VectorMetal WebGPU starfield veil + translucent-to-white header controller
// Ports examples/vectormetal/graphics/starfield.rune WGSL shaders to WebGPU
// with automatic Canvas2D fallback, mobile DPR capping, reduced-motion support,
// and automatic lifecycle handling across Rune-Web client-side route transitions.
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

    let recoverTimer = 0;
    const scheduleRecover = () => {
      if (disposed || recoverTimer) return;
      recoverTimer = window.setTimeout(() => {
        recoverTimer = 0;
        if (disposed) return;
        cancelAnimationFrame(rafId);
        canvas.dataset.vmMounted = 'false';
        if (activeCleanup) {
          activeCleanup();
          activeCleanup = null;
        }
        sync();
      }, 120);
    };

    const onVisibilityOrFocus = () => {
      if (disposed || document.hidden) return;
      updateHeaderVeil();
    };
    window.addEventListener('focus', onVisibilityOrFocus, { passive: true });
    document.addEventListener('visibilitychange', onVisibilityOrFocus, { passive: true });

    async function startWebGPU() {
      if (!navigator.gpu) return false;
      const adapter = await navigator.gpu.requestAdapter();
      if (!adapter || disposed) return false;
      const device = await adapter.requestDevice();
      if (disposed) return false;
      device.lost.then(() => {
        if (!disposed) scheduleRecover();
      });
      device.addEventListener('uncapturederror', () => {
        if (!disposed) scheduleRecover();
      });
      const context = canvas.getContext('webgpu');
      if (!context) return false;

      const format = navigator.gpu.getPreferredCanvasFormat();
      const STAR_COUNT = isNarrow() ? 10000 : 24000;

      const uniformBuffer = device.createBuffer({
        size: 96 + LIGHTNING_SEGMENTS * 16,
        usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST,
      });
      const starsBuffer = device.createBuffer({
        size: STAR_COUNT * 16,
        usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
      });

      const frameStruct = `
        struct Frame {
          resolution: vec2f,
          pointer: vec2f,
          time: f32,
          delta: f32,
          index: u32,
          pressed: u32,
          scroll: f32,
          scroll_vel: f32,
          lightning: f32,
          strike: f32,
          strike_area: vec4f,
          energy_area: vec4f,
          energy_state: vec4f,
          bolts: array<vec4f, ${LIGHTNING_SEGMENTS}>,
        }
      `;

      const simWGSL = frameStruct + `
        struct Star { position: vec4f }
        @group(0) @binding(0) var<uniform> frame: Frame;
        @group(0) @binding(1) var<storage, read_write> stars: array<Star>;
        fn hash(value: u32) -> f32 {
          var x = value;
          x = (x ^ (x >> 16u)) * 2246822519u;
          x = (x ^ (x >> 13u)) * 3266489917u;
          return f32(x ^ (x >> 16u)) / 4294967295.0;
        }
        @compute @workgroup_size(64)
        fn update(@builtin(global_invocation_id) id: vec3u) {
          if (id.x >= ${STAR_COUNT}u) { return; }
          let seed = id.x * 17u + 1u;
          var p = stars[id.x].position;
          if (frame.index == 0u) {
            p = vec4f((hash(seed) - 0.5) * 90.0, (hash(seed + 1u) - 0.5) * 60.0, hash(seed + 2u) * 100.0 + 1.0, hash(seed + 3u));
          }
          let speed = mix(4.2, 34.0, f32(frame.pressed)) + frame.scroll_vel * 16.0 + 1.5 * sin(frame.time * 0.23);
          p.z -= frame.delta * speed;
          if (p.z < 0.7) { p.z += 100.0; }
          stars[id.x].position = p;
        }
      `;

      const nebulaWGSL = frameStruct + `
        @group(0) @binding(0) var<uniform> frame: Frame;
        struct Vertex { @builtin(position) position: vec4f, @location(0) uv: vec2f }
        fn hash2(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
        fn noise(p: vec2f) -> f32 {
          let i = floor(p); let f = fract(p); let u = f * f * (3.0 - 2.0 * f);
          return mix(mix(hash2(i), hash2(i + vec2f(1.0, 0.0)), u.x), mix(hash2(i + vec2f(0.0, 1.0)), hash2(i + vec2f(1.0, 1.0)), u.x), u.y);
        }
        fn cloud(p: vec2f) -> f32 {
          var q = p; var amp = 0.5; var val = 0.0;
          for (var i = 0; i < 5; i += 1) {
            val += noise(q) * amp;
            q = vec2f(q.x * 1.6 - q.y * 1.2, q.x * 1.2 + q.y * 1.6) + 7.3;
            amp *= 0.5;
          }
          return val;
        }
        fn segment_distance(p: vec2f, a: vec2f, b: vec2f) -> f32 {
          let ab = b - a;
          let h = clamp(dot(p - a, ab) / dot(ab, ab), 0.0, 1.0);
          return length(p - a - ab * h);
        }
        @vertex fn vs_main(@builtin(vertex_index) index: u32) -> Vertex {
          let pos = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));
          var r: Vertex; r.position = vec4f(pos[index], 0.0, 1.0); r.uv = pos[index]; return r;
        }
        @fragment fn fs_main(v: Vertex) -> @location(0) vec4f {
          let uv = v.uv * vec2f(frame.resolution.x / max(frame.resolution.y, 1.0), 1.0);
          let t = frame.time;
          let drift = vec2f(t * 0.035, -t * 0.018 - frame.scroll * 0.28);
          let flow = vec2f(sin(t * 0.16 + uv.y * 1.4), cos(t * 0.13 + uv.x)) * 0.14;
          let warp = cloud(uv * 1.5 + drift + flow);
          let density = cloud(uv * 2.1 + vec2f(warp * 2.4) - drift * 0.45 + flow);
          let band = exp(-pow((uv.y + sin(uv.x * 0.85 + t * 0.025) * 0.42) * 1.15, 2.0));
          let filaments = pow(max(density - 0.17, 0.0), 1.85) * band;
          let glow_cloud = pow(max(warp - 0.24, 0.0), 1.6) * exp(-pow(uv.y * 0.95, 2.0));
          let palette = mix(vec3f(0.11, 0.50, 0.52), vec3f(0.92, 0.42, 0.28), smoothstep(-1.1, 1.25, uv.x + warp * 0.95));
          let light = 1.0 + 0.20 * sin(t * 0.18 + warp * 3.0);
          var color = vec3f(0.004, 0.014, 0.017) + palette * (filaments * 2.30 + glow_cloud * 0.58) * light;
          let dust = smoothstep(0.50, 0.78, cloud(uv * 3.2 + vec2f(9.0, 4.0 + frame.scroll * 0.2) - drift * 0.35));
          color *= 1.0 - dust * 0.48;
          let side = select(0.0, 1.0, u32(frame.strike) % 4u >= 2u);
          let strike_center = vec2f((frame.strike_area.x * 2.0 - 1.0) * frame.resolution.x / max(frame.resolution.y, 1.0), 1.0 - frame.strike_area.y * 2.0);
          let p = (uv - strike_center) / max(frame.strike_area.z, 0.001);
          var bolt = 10.0;
          if (frame.lightning > 0.0) {
            for (var i = 0; i < ${LIGHTNING_SEGMENTS}; i += 1) {
              let segment = frame.bolts[i];
              if (any(segment.xy != segment.zw)) {
                bolt = min(bolt, segment_distance(p, segment.xy, segment.zw));
              }
            }
          }
          let flash_color = mix(vec3f(0.22, 0.75, 0.84), vec3f(1.0, 0.42, 0.23), side);
          let cloud_cover = 0.35 + 0.65 * smoothstep(0.30, 0.65, density);
          let flash = exp(-dot(p, p) * 9.0) * 0.22;
          let bolt_light = exp(-bolt * 100.0) * 0.30 + exp(-bolt * 25.0) * 0.12;
          color += cloud_cover * (flash_color * (frame.strike_area.w * flash + frame.lightning * bolt_light) + frame.lightning * mix(flash_color, vec3f(1.0), 0.45) * exp(-bolt * 260.0) * 0.30);
          let energy_center = vec2f((frame.energy_area.x * 2.0 - 1.0) * frame.resolution.x / max(frame.resolution.y, 1.0), 1.0 - frame.energy_area.y * 2.0);
          let energy_radius = mix(0.10, 0.36, frame.energy_state.x) * frame.energy_area.z;
          let energy_p = (uv - energy_center) / max(energy_radius, 0.001);
          let energy_color = mix(vec3f(0.18, 0.68, 0.69), vec3f(0.90, 0.36, 0.20), frame.energy_state.y);
          let energy_glow = exp(-dot(energy_p, energy_p) * 1.8);
          color += energy_color * energy_glow * frame.energy_area.w * cloud_cover * 0.32;
          let halo = exp(-length(uv - vec2f(-0.55, 0.10)) * 2.2);
          color += vec3f(0.036, 0.117, 0.117) * halo;
          let warm_halo = exp(-length(uv - vec2f(0.62, -0.14)) * 2.3);
          color += vec3f(0.126, 0.050, 0.031) * warm_halo;
          let vignette = clamp(1.0 - dot(v.uv, v.uv) * 0.23, 0.15, 1.0);
          return vec4f(color * vignette, 1.0);
        }
      `;

      const starWGSL = frameStruct + `
        struct Star { position: vec4f }
        @group(0) @binding(0) var<uniform> frame: Frame;
        @group(0) @binding(1) var<storage, read> stars: array<Star>;
        struct Vertex {
          @builtin(position) position: vec4f,
          @location(0) uv: vec2f,
          @location(1) color: vec3f,
          @location(2) brightness: f32,
        }
        @vertex fn vs_main(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Vertex {
          let corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0), vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0));
          let p = stars[index].position;
          let depth = max(p.z, 0.7);
          let camera = (frame.pointer - vec2f(0.5)) * vec2f(5.0, -3.0) + vec2f(0.0, frame.scroll * 6.0);
          let projected = (p.xy - camera) / depth;
          let aspect = frame.resolution.y / max(frame.resolution.x, 1.0);
          let center = projected * vec2f(aspect, 1.0);
          let radius = clamp(35.0 / depth, 0.5, 4.0) * (0.7 + p.w);
          let warpAmt = clamp(f32(frame.pressed) + frame.scroll_vel * 0.45, 0.0, 1.2);
          let stretch = 1.0 + warpAmt * min(length(projected) * 6.0, 18.0);
          let dir = normalize(projected + vec2f(0.0001));
          let perp = vec2f(-dir.y, dir.x);
          let corner = corners[vertex];
          let offset = (perp * corner.x + dir * corner.y * stretch) * radius * 5.0;
          var r: Vertex;
          r.position = vec4f(center + offset * 2.0 / max(frame.resolution, vec2f(1.0)), 0.0, 1.0);
          r.uv = corner;
          r.color = mix(vec3f(0.45, 0.85, 0.82), vec3f(0.98, 0.62, 0.48), pow(p.w, 2.8));
          r.brightness = select(0.0, 1.0, p.z >= 0.7) * (0.12 + p.w * 0.65) * (1.0 - smoothstep(65.0, 101.0, p.z)) * (0.9 + 0.1 * sin(frame.time * 2.0 + p.w * 90.0));
          return r;
        }
        @fragment fn fs_main(v: Vertex) -> @location(0) vec4f {
          let r = length(v.uv);
          let core = exp(-r * r * 95.0);
          let halo = exp(-r * 7.0) * 0.2;
          let spikes = (exp(-abs(v.uv.x) * 95.0) + exp(-abs(v.uv.y) * 95.0)) * exp(-r * 6.0) * 0.08;
          return vec4f(v.color * (core + halo + spikes) * v.brightness, 1.0);
        }
      `;

      const simPipe = device.createComputePipeline({ layout: 'auto', compute: { module: device.createShaderModule({ code: simWGSL }), entryPoint: 'update' } });
      const nebPipe = device.createRenderPipeline({
        layout: 'auto',
        vertex: { module: device.createShaderModule({ code: nebulaWGSL }), entryPoint: 'vs_main' },
        fragment: { module: device.createShaderModule({ code: nebulaWGSL }), entryPoint: 'fs_main', targets: [{ format }] },
        primitive: { topology: 'triangle-list' },
      });
      const starPipe = device.createRenderPipeline({
        layout: 'auto',
        vertex: { module: device.createShaderModule({ code: starWGSL }), entryPoint: 'vs_main' },
        fragment: {
          module: device.createShaderModule({ code: starWGSL }),
          entryPoint: 'fs_main',
          targets: [{
            format,
            blend: {
              color: { srcFactor: 'one', dstFactor: 'one', operation: 'add' },
              alpha: { srcFactor: 'one', dstFactor: 'one', operation: 'add' },
            },
          }],
        },
        primitive: { topology: 'triangle-list' },
      });

      const simBG = device.createBindGroup({ layout: simPipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: uniformBuffer } }, { binding: 1, resource: { buffer: starsBuffer } }] });
      const nebBG = device.createBindGroup({ layout: nebPipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: uniformBuffer } }] });
      const starBG = device.createBindGroup({ layout: starPipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: uniformBuffer } }, { binding: 1, resource: { buffer: starsBuffer } }] });

      let needsConfigure = true;
      const resize = () => {
        const dpr = Math.min(window.devicePixelRatio || 1, isNarrow() ? 1.5 : 2);
        const w = Math.max(1, Math.floor(canvas.clientWidth * dpr));
        const h = Math.max(1, Math.floor(canvas.clientHeight * dpr));
        if (needsConfigure || canvas.width !== w || canvas.height !== h) {
          canvas.width = w;
          canvas.height = h;
          try { context.unconfigure(); } catch (_e) {}
          context.configure({ device, format, alphaMode: 'opaque' });
          needsConfigure = false;
        }
      };
      resize();
      window.addEventListener('resize', resize, { passive: true });

      let frameIndex = 0;
      let lastTime = performance.now();
      let animationTime = 0;
      const buf = new ArrayBuffer(96 + LIGHTNING_SEGMENTS * 16);
      const f32 = new Float32Array(buf);
      const u32 = new Uint32Array(buf);
      let lightningCycle = -1;
      let lightningSegments = [];

      const renderFrame = (now) => {
        if (disposed) return;
        rafId = 0;
        if (!reduced) rafId = requestAnimationFrame(renderFrame);
        if (frameIndex > 0 && !isStageVisible()) {
          lastTime = now;
          return;
        }
        try {
          resize();
          const dt = reduced ? 0 : Math.min(Math.max((now - lastTime) / 1000, 0), 0.05);
          lastTime = now;
          animationTime += dt;
          scrollVelocity *= 0.90;

          f32[0] = canvas.width; f32[1] = canvas.height;
          f32[2] = pointer.x; f32[3] = pointer.y;
          f32[4] = animationTime; f32[5] = dt;
          u32[6] = frameIndex; u32[7] = pointer.pressed;
          f32[8] = scrollProgress; f32[9] = scrollVelocity;
          const lightning = lightningAt(animationTime);
          const energy = energyAt(animationTime);
          f32[10] = lightning.pulse; f32[11] = lightning.shape;
          f32[15] = lightning.glow;
          f32[16] = energy.x; f32[17] = energy.y; f32[18] = energy.scale; f32[19] = energy.pulse;
          f32[20] = Math.max(0, Math.min(1, energy.progress)); f32[21] = energy.side;
          if (lightning.shape !== lightningCycle) {
            lightningCycle = lightning.shape;
            const placement = lightningPlacement(lightning.shape, lightning.side);
            f32[12] = placement.x; f32[13] = placement.y; f32[14] = placement.scale;
            lightningSegments = makeLightning(lightning.shape);
          }
          if (lightning.pulse > 0) {
            f32.fill(0, 24);
            visibleLightning(lightningSegments, lightning.growth).forEach((segment, i) => f32.set(segment, 24 + i * 4));
          }
          device.queue.writeBuffer(uniformBuffer, 0, buf);

          const textureView = context.getCurrentTexture().createView();
          const enc = device.createCommandEncoder();
          const cp = enc.beginComputePass();
          cp.setPipeline(simPipe);
          cp.setBindGroup(0, simBG);
          cp.dispatchWorkgroups(Math.ceil(STAR_COUNT / 64));
          cp.end();

          const rp = enc.beginRenderPass({
            colorAttachments: [{
              view: textureView,
              loadOp: 'clear',
              storeOp: 'store',
              clearValue: { r: 0.004, g: 0.014, b: 0.017, a: 1 },
            }],
          });
          rp.setPipeline(nebPipe); rp.setBindGroup(0, nebBG); rp.draw(3);
          rp.setPipeline(starPipe); rp.setBindGroup(0, starBG); rp.draw(6, STAR_COUNT);
          rp.end();
          device.queue.submit([enc.finish()]);
          frameIndex++;
        } catch (_err) {
          needsConfigure = true;
          scheduleRecover();
        }
      };

      const onWake = () => {
        if (disposed || document.hidden) return;
        needsConfigure = true;
        lastTime = performance.now();
        if (!reduced) {
          cancelAnimationFrame(rafId);
          rafId = requestAnimationFrame(renderFrame);
        } else {
          requestAnimationFrame(renderFrame);
        }
      };
      window.addEventListener('focus', onWake, { passive: true });
      window.addEventListener('pageshow', onWake, { passive: true });
      document.addEventListener('visibilitychange', onWake, { passive: true });

      extraCleanup.push(() => {
        window.removeEventListener('resize', resize);
        window.removeEventListener('focus', onWake);
        window.removeEventListener('pageshow', onWake);
        document.removeEventListener('visibilitychange', onWake);
        try { context.unconfigure(); } catch (_e) {}
        try { device.destroy(); } catch (_e) {}
      });

      if (modeBadge) modeBadge.textContent = `WebGPU WGSL · ${STAR_COUNT.toLocaleString()} stars`;

      rafId = requestAnimationFrame(renderFrame);
      return true;
    }

    function startCanvas2D() {
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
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

    startWebGPU().then((ok) => {
      if (!ok && !disposed) startCanvas2D();
    }).catch(() => {
      if (!disposed) startCanvas2D();
    });

    return () => {
      disposed = true;
      cancelAnimationFrame(rafId);
      clearTimeout(recoverTimer);
      extraCleanup.forEach((fn) => fn());
      window.removeEventListener('scroll', onScroll);
      window.removeEventListener('pointermove', onPointerMove);
      if (stage) stage.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('pointerup', onPointerUp);
      window.removeEventListener('resize', updateHeaderVeil);
      window.removeEventListener('focus', onVisibilityOrFocus);
      document.removeEventListener('visibilitychange', onVisibilityOrFocus);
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
