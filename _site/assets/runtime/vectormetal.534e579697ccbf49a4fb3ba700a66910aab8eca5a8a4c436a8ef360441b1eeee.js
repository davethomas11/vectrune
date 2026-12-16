const config = {"window":{"title":"VectorMetal - Nebula Header","width":1280,"height":720},"buffers":[{"name":"stars","count":24000,"stride":16,"fields":[["position","vec4f"]]}],"shaders":[{"name":"Simulation","source":"struct Frame { resolution: vec2f, time: f32, delta: f32, pointer: vec2f, pressed: u32, index: u32, scroll: f32, scroll_velocity: f32, }\n@group(0) @binding(0) var<uniform> frame: Frame;\nstruct VM_stars {\nposition: vec4f,\n}\nconst stars_count: u32 = 24000u;\n@group(0) @binding(1) var<storage, read_write> stars: array<VM_stars, 24000>;\nfn hash(value: u32) -> f32 {\nvar x = value;\nx = (x ^ (x >> 16u)) * 2246822519u;\nx = (x ^ (x >> 13u)) * 3266489917u;\nreturn f32(x ^ (x >> 16u)) / 4294967295.0;\n}\n@compute @workgroup_size(64)\nfn update(@builtin(global_invocation_id) id: vec3u) {\nif id.x >= stars_count { return; }\nlet seed = id.x * 17u + 1u;\nvar p = stars[id.x].position;\nif frame.index == 0u {\np = vec4f((hash(seed) - 0.5) * 90.0, (hash(seed + 1u) - 0.5) * 60.0, hash(seed + 2u) * 100.0 + 1.0, hash(seed + 3u));\n}\nlet speed = mix(4.2, 34.0, f32(frame.pressed)) + min(abs(frame.scroll_velocity), 3.0) * 16.0 + 1.5 * sin(frame.time * 0.23);\np.z -= frame.delta * speed;\nif p.z < 0.7 { p.z += 100.0; }\nstars[id.x].position = p;\n}"},{"name":"Nebula","source":"struct Frame { resolution: vec2f, time: f32, delta: f32, pointer: vec2f, pressed: u32, index: u32, scroll: f32, scroll_velocity: f32, }\n@group(0) @binding(0) var<uniform> frame: Frame;\nstruct VM_stars {\nposition: vec4f,\n}\nconst stars_count: u32 = 24000u;\n@group(0) @binding(1) var<storage, read> stars: array<VM_stars, 24000>;\nstruct Vertex {\n@builtin(position) position: vec4f,\n@location(0) uv: vec2f,\n}\nfn hash2(p: vec2f) -> f32 {\nreturn fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453);\n}\nfn noise(p: vec2f) -> f32 {\nlet i = floor(p);\nlet f = fract(p);\nlet u = f * f * (3.0 - 2.0 * f);\nreturn mix(mix(hash2(i), hash2(i + vec2f(1.0, 0.0)), u.x), mix(hash2(i + vec2f(0.0, 1.0)), hash2(i + vec2f(1.0, 1.0)), u.x), u.y);\n}\nfn cloud(p: vec2f) -> f32 {\nvar q = p;\nvar amp = 0.5;\nvar value = 0.0;\nfor (var i = 0; i < 5; i += 1) {\nvalue += noise(q) * amp;\nq = vec2f(q.x * 1.6 - q.y * 1.2, q.x * 1.2 + q.y * 1.6) + 7.3;\namp *= 0.5;\n}\nreturn value;\n}\nfn distance_to_segment(p: vec2f, a: vec2f, b: vec2f) -> f32 {\nlet ab = b - a;\nlet h = clamp(dot(p - a, ab) / max(dot(ab, ab), 0.000001), 0.0, 1.0);\nreturn length(p - a - ab * h);\n}\nfn random(seed: f32, channel: f32) -> f32 {\nreturn hash2(vec2f(seed + 19.0, channel * 31.7 + 4.0));\n}\nfn center(seed: f32, side: f32, aspect: f32) -> vec2f {\nlet x = mix(0.13, 0.60, side) + random(seed, 1.0) * 0.27;\nlet y = 0.30 + random(seed, 2.0) * 0.40;\nreturn vec2f((x * 2.0 - 1.0) * aspect, 1.0 - y * 2.0);\n}\nfn lightning_distance(p: vec2f, seed: f32, growth: f32) -> f32 {\nvar nearest = 10.0;\nlet rotation = random(seed, 3.0) * 6.2831853;\nfor (var arm = 0; arm < 3; arm += 1) {\nlet arm_seed = seed * 7.0 + f32(arm) * 17.0;\nvar angle = rotation + f32(arm) * 2.0943951;\nvar start = vec2f(0.0);\nfor (var step = 0; step < 7; step += 1) {\nlet i = f32(step);\nangle += (random(arm_seed + i, 4.0) - 0.5) * 1.2;\nlet next = start + vec2f(cos(angle), sin(angle)) * (0.035 + random(arm_seed + i, 5.0) * 0.025);\nlet visible = clamp(growth * 7.0 - i, 0.0, 1.0);\nif visible > 0.0 {\nnearest = min(nearest, distance_to_segment(p, start, mix(start, next, visible)));\n}\nif step > 1 {\nlet branch_angle = angle + select(-1.0, 1.0, random(arm_seed + i, 6.0) > 0.5);\nlet branch_end = next + vec2f(cos(branch_angle), sin(branch_angle)) * 0.06;\nlet branch_visible = clamp(growth * 7.0 - i - 1.0, 0.0, 1.0);\nif branch_visible > 0.0 {\nnearest = min(nearest, distance_to_segment(p, next, mix(next, branch_end, branch_visible)));\n}\n}\nstart = next;\n}\n}\nreturn nearest;\n}\n@vertex fn vs_main(@builtin(vertex_index) index: u32) -> Vertex {\nlet positions = array<vec2f, 3>(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));\nvar result: Vertex;\nresult.position = vec4f(positions[index], 0.0, 1.0);\nresult.uv = positions[index];\nreturn result;\n}\n@fragment fn fs_main(vertex: Vertex) -> @location(0) vec4f {\nlet aspect = frame.resolution.x / max(frame.resolution.y, 1.0);\nlet uv = vertex.uv * vec2f(aspect, 1.0);\nlet t = frame.time;\nlet scroll = min(frame.scroll, 1.5);\nlet drift = vec2f(t * 0.035, -t * 0.018 - scroll * 0.28);\nlet flow = vec2f(sin(t * 0.16 + uv.y * 1.4), cos(t * 0.13 + uv.x)) * 0.14;\nlet warp = cloud(uv * 1.5 + drift + flow);\nlet density = cloud(uv * 2.1 + vec2f(warp * 2.4) - drift * 0.45 + flow);\nlet band = exp(-pow((uv.y + sin(uv.x * 0.85 + t * 0.025) * 0.42) * 1.15, 2.0));\nlet filaments = pow(max(density - 0.17, 0.0), 1.85) * band;\nlet glow_cloud = pow(max(warp - 0.24, 0.0), 1.6) * exp(-pow(uv.y * 0.95, 2.0));\nlet palette = mix(vec3f(0.11, 0.50, 0.52), vec3f(0.92, 0.42, 0.28), smoothstep(-1.1, 1.25, uv.x + warp * 0.95));\nlet light = 1.0 + 0.20 * sin(t * 0.18 + warp * 3.0);\nvar color = vec3f(0.004, 0.014, 0.017) + palette * (filaments * 2.30 + glow_cloud * 0.58) * light;\nlet dust = smoothstep(0.50, 0.78, cloud(uv * 3.2 + vec2f(9.0, 4.0 + scroll * 0.2) - drift * 0.35));\ncolor *= 1.0 - dust * 0.48;\nlet cover = 0.35 + 0.65 * smoothstep(0.30, 0.65, density);\nlet cycle = floor(t / 10.0);\nlet phase = t - cycle * 10.0;\nlet side = select(0.0, 1.0, phase >= 4.0);\nlet elapsed = phase - select(2.0, 4.0, side > 0.5);\nlet snap = select(0.0, 1.0, elapsed >= 0.6);\nlet progress = elapsed - snap * 0.6;\nif progress > 0.0 && progress < 0.6 {\nlet seed = cycle * 2.0 + side;\nlet scale = 0.65 + random(seed, 7.0) * 0.8;\nlet p = (uv - center(seed, side, aspect)) / scale;\nlet pulse = select(0.0, sin(3.14159265 * progress / 0.5), progress < 0.5);\nlet glow = min(progress / 0.12, 1.0) * (1.0 - progress / 0.6);\nlet bolt = lightning_distance(p, seed * 2.0 + snap, clamp(progress / 0.16, 0.0, 1.0));\nlet flash_color = mix(vec3f(0.22, 0.75, 0.84), vec3f(1.0, 0.42, 0.23), side);\nlet flash = exp(-dot(p, p) * 9.0) * 0.22;\nlet bolt_light = exp(-bolt * 100.0) * 0.30 + exp(-bolt * 25.0) * 0.12;\ncolor += cover * (flash_color * (glow * flash + pulse * bolt_light) + pulse * mix(flash_color, vec3f(1.0), 0.45) * exp(-bolt * 260.0) * 0.30);\n}\nlet energy_progress = (phase - 6.0) / 2.4;\nif energy_progress > 0.0 && energy_progress < 1.0 {\nlet energy_side = cycle - floor(cycle / 2.0) * 2.0;\nlet seed = cycle + 19.0;\nlet radius = mix(0.10, 0.36, energy_progress) * (0.65 + random(seed, 7.0) * 0.8);\nlet energy_p = (uv - center(seed, energy_side, aspect)) / radius;\nlet energy_color = mix(vec3f(0.18, 0.68, 0.69), vec3f(0.90, 0.36, 0.20), energy_side);\ncolor += energy_color * exp(-dot(energy_p, energy_p) * 1.8) * sin(3.14159265 * energy_progress) * cover * 0.32;\n}\ncolor += vec3f(0.036, 0.117, 0.117) * exp(-length(uv - vec2f(-0.55, 0.10)) * 2.2);\ncolor += vec3f(0.126, 0.050, 0.031) * exp(-length(uv - vec2f(0.62, -0.14)) * 2.3);\nlet vignette = clamp(1.0 - dot(vertex.uv, vertex.uv) * 0.23, 0.15, 1.0);\nreturn vec4f(color * vignette, 1.0);\n}"},{"name":"Starlight","source":"struct Frame { resolution: vec2f, time: f32, delta: f32, pointer: vec2f, pressed: u32, index: u32, scroll: f32, scroll_velocity: f32, }\n@group(0) @binding(0) var<uniform> frame: Frame;\nstruct VM_stars {\nposition: vec4f,\n}\nconst stars_count: u32 = 24000u;\n@group(0) @binding(1) var<storage, read> stars: array<VM_stars, 24000>;\nstruct Vertex {\n@builtin(position) position: vec4f,\n@location(0) uv: vec2f,\n@location(1) color: vec3f,\n@location(2) brightness: f32,\n}\n@vertex fn vs_main(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Vertex {\nlet corners = array<vec2f, 6>(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0), vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0));\nlet p = stars[index].position;\nlet depth = max(p.z, 0.7);\nlet camera = (frame.pointer - vec2f(0.5)) * vec2f(5.0, -3.0) + vec2f(0.0, min(frame.scroll, 1.5) * 6.0);\nlet projected = (p.xy - camera) / depth;\nlet aspect = frame.resolution.y / max(frame.resolution.x, 1.0);\nlet center = projected * vec2f(aspect, 1.0);\nlet radius = clamp(35.0 / depth, 0.5, 4.0) * (0.7 + p.w);\nlet warp = clamp(f32(frame.pressed) + abs(frame.scroll_velocity) * 0.45, 0.0, 1.2);\nlet stretch = 1.0 + warp * min(length(projected) * 6.0, 18.0);\nlet direction = normalize(projected + vec2f(0.0001));\nlet perpendicular = vec2f(-direction.y, direction.x);\nlet corner = corners[vertex];\nlet offset = (perpendicular * corner.x + direction * corner.y * stretch) * radius * 5.0;\nvar result: Vertex;\nresult.position = vec4f(center + offset * 2.0 / max(frame.resolution, vec2f(1.0)), 0.0, 1.0);\nresult.uv = corner;\nresult.color = mix(vec3f(0.45, 0.85, 0.82), vec3f(0.98, 0.62, 0.48), pow(p.w, 2.8));\nresult.brightness = select(0.0, 1.0, p.z >= 0.7) * (0.12 + p.w * 0.65) * (1.0 - smoothstep(65.0, 101.0, p.z)) * (0.9 + 0.1 * sin(frame.time * 2.0 + p.w * 90.0));\nreturn result;\n}\n@fragment fn fs_main(vertex: Vertex) -> @location(0) vec4f {\nlet r = length(vertex.uv);\nlet core = exp(-r * r * 95.0);\nlet halo = exp(-r * 7.0) * 0.2;\nlet spikes = (exp(-abs(vertex.uv.x) * 95.0) + exp(-abs(vertex.uv.y) * 95.0)) * exp(-r * 6.0) * 0.08;\nreturn vec4f(vertex.color * (core + halo + spikes) * vertex.brightness, 1.0);\n}"}],"pipelines":[{"name":"Update","shader":0,"compute":"update","vertex":"vs_main","fragment":"fs_main","blend":"replace","vertices":3,"instances":1,"bindings":[0,1]},{"name":"Background","shader":1,"compute":null,"vertex":"vs_main","fragment":"fs_main","blend":"replace","vertices":3,"instances":1,"bindings":[0]},{"name":"Stars","shader":2,"compute":null,"vertex":"vs_main","fragment":"fs_main","blend":"additive","vertices":6,"instances":24000,"bindings":[0,1]}],"frame":[{"Dispatch":{"pipeline":0,"groups":375}},{"Draw":{"pipeline":1}},{"Draw":{"pipeline":2}}]};
// Standalone browser host. The compiler prepends the validated program as `config`.
export async function mount(canvas, options = {}) {
  if (!(canvas instanceof HTMLCanvasElement)) throw new TypeError('VectorMetal requires a canvas');
  if (options.maxDevicePixelRatio !== undefined &&
      (!Number.isFinite(options.maxDevicePixelRatio) || options.maxDevicePixelRatio <= 0)) {
    throw new TypeError('maxDevicePixelRatio must be a positive number');
  }
  if (!navigator.gpu) throw new Error('VectorMetal requires WebGPU');
  const adapter = await navigator.gpu.requestAdapter();
  if (!adapter) throw new Error('VectorMetal could not find a WebGPU adapter');
  const device = await adapter.requestDevice();
  let context;
  try {
    context = canvas.getContext('webgpu');
  } catch (error) {
    device.destroy();
    throw error;
  }
  if (!context) {
    device.destroy();
    throw new Error('VectorMetal could not create a WebGPU canvas context');
  }

  const abort = new AbortController();
  let stopped = false;
  let frameId = 0;
  const dispose = () => {
    if (stopped) return;
    stopped = true;
    cancelAnimationFrame(frameId);
    abort.abort();
    context.unconfigure();
    device.destroy();
  };
  const onError = options.onError || ((error) => console.error('VectorMetal:', error));
  device.lost.then((info) => {
    if (!stopped) {
      dispose();
      onError(new Error(`VectorMetal device lost: ${info.message || info.reason}`));
    }
  });
  device.addEventListener('uncapturederror', (event) => {
    if (!stopped) {
      dispose();
      onError(event.error);
    }
  }, { signal: abort.signal });

  try {
    const format = navigator.gpu.getPreferredCanvasFormat();
    device.pushErrorScope('validation');
    const uniform = device.createBuffer({ size: 40, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    const storage = config.buffers.map((buffer) => device.createBuffer({
      size: buffer.count * buffer.stride,
      usage: GPUBufferUsage.STORAGE,
    }));
    const modules = config.shaders.map((shader) => device.createShaderModule({ label: shader.name, code: shader.source }));
    const pipelines = config.pipelines.map((spec) => {
      const module = modules[spec.shader];
      let pipeline;
      if (spec.compute !== null) {
        pipeline = device.createComputePipeline({ label: spec.name, layout: 'auto', compute: { module, entryPoint: spec.compute } });
      } else {
        const blends = {
          alpha: {
            color: { srcFactor: 'src-alpha', dstFactor: 'one-minus-src-alpha', operation: 'add' },
            alpha: { srcFactor: 'one', dstFactor: 'one-minus-src-alpha', operation: 'add' },
          },
          additive: {
            color: { srcFactor: 'one', dstFactor: 'one', operation: 'add' },
            alpha: { srcFactor: 'one', dstFactor: 'zero', operation: 'add' },
          },
        };
        const target = { format };
        if (spec.blend !== 'replace') target.blend = blends[spec.blend];
        pipeline = device.createRenderPipeline({
          label: spec.name, layout: 'auto',
          vertex: { module, entryPoint: spec.vertex },
          fragment: { module, entryPoint: spec.fragment, targets: [target] },
          primitive: { topology: 'triangle-list' },
        });
      }
      const group = spec.bindings.length ? device.createBindGroup({
        layout: pipeline.getBindGroupLayout(0),
        entries: spec.bindings.map((binding) => ({
          binding, resource: { buffer: binding === 0 ? uniform : storage[binding - 1] },
        })),
      }) : null;
      return { pipeline, group };
    });
    const error = await device.popErrorScope();
    if (error) throw new Error(`VectorMetal pipeline validation: ${error.message}`);
    if (stopped) throw new Error('VectorMetal device lost during initialization');

    const pointer = [0.5, 0.5];
    let pressed = 0;
    const listen = (target, type, callback) => target.addEventListener(type, callback, { signal: abort.signal });
    listen(canvas, 'pointermove', (event) => {
      const rect = canvas.getBoundingClientRect();
      pointer[0] = Math.max(0, Math.min(1, (event.clientX - rect.left) / Math.max(rect.width, 1)));
      pointer[1] = Math.max(0, Math.min(1, (event.clientY - rect.top) / Math.max(rect.height, 1)));
    });
    listen(canvas, 'pointerdown', (event) => { if (event.button === 0) pressed = 1; });
    listen(window, 'pointerup', (event) => { if (event.button === 0) pressed = 0; });
    listen(window, 'blur', () => { pressed = 0; });
    const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    const data = new ArrayBuffer(40);
    const f32 = new Float32Array(data);
    const u32 = new Uint32Array(data);
    let index = 0;
    let elapsed = 0;
    let last = 0;
    let previousScroll = Math.max(0, window.scrollY);
    let scrollVelocity = 0;
    let configured = false;
    listen(document, 'visibilitychange', () => {
      if (document.hidden) {
        last = 0;
        scrollVelocity = 0;
      }
    });

    const render = (now) => {
      if (stopped) return;
      if (!reduced) frameId = requestAnimationFrame(render);
      if (index && (document.hidden || !canvas.isConnected || !canvas.clientWidth || !canvas.clientHeight)) {
        last = 0;
        previousScroll = Math.max(0, window.scrollY);
        scrollVelocity = 0;
        return;
      }
      try {
        const dpr = Math.min(window.devicePixelRatio || 1, options.maxDevicePixelRatio || 2);
        const width = Math.max(1, Math.floor(canvas.clientWidth * dpr));
        const height = Math.max(1, Math.floor(canvas.clientHeight * dpr));
        if (!configured || canvas.width !== width || canvas.height !== height) {
          canvas.width = width;
          canvas.height = height;
          context.configure({ device, format, alphaMode: 'opaque' });
          configured = true;
        }
        const delta = reduced || !last ? 0 : Math.min(Math.max((now - last) / 1000, 0), 0.1);
        last = now;
        elapsed += delta;
        const scroll = Math.max(0, window.scrollY);
        const viewportHeight = Math.max(window.innerHeight, 1);
        const speed = delta ? (scroll - previousScroll) / viewportHeight / delta : 0;
        const smoothing = Math.exp(-6 * delta);
        scrollVelocity = delta ? Math.max(-10, Math.min(10, scrollVelocity * smoothing + speed * (1 - smoothing))) : 0;
        previousScroll = scroll;
        f32[0] = width; f32[1] = height;
        f32[2] = elapsed; f32[3] = delta;
        f32[4] = pointer[0]; f32[5] = pointer[1];
        u32[6] = pressed; u32[7] = index;
        f32[8] = scroll / viewportHeight;
        f32[9] = scrollVelocity;
        device.queue.writeBuffer(uniform, 0, data);
        const encoder = device.createCommandEncoder();
        const view = context.getCurrentTexture().createView();
        let first = true;
        for (const step of config.frame) {
          if (step.Dispatch) {
            const { pipeline, group } = pipelines[step.Dispatch.pipeline];
            const pass = encoder.beginComputePass();
            pass.setPipeline(pipeline);
            if (group) pass.setBindGroup(0, group);
            pass.dispatchWorkgroups(step.Dispatch.groups);
            pass.end();
          } else {
            const spec = config.pipelines[step.Draw.pipeline];
            const { pipeline, group } = pipelines[step.Draw.pipeline];
            const pass = encoder.beginRenderPass({ colorAttachments: [{
              view, loadOp: first ? 'clear' : 'load', storeOp: 'store',
              clearValue: { r: 0, g: 0, b: 0, a: 1 },
            }] });
            pass.setPipeline(pipeline);
            if (group) pass.setBindGroup(0, group);
            pass.draw(spec.vertices, spec.instances);
            pass.end();
            first = false;
          }
        }
        device.queue.submit([encoder.finish()]);
        index++;
      } catch (error) {
        dispose();
        onError(error);
      }
    };
    if (reduced) {
      listen(window, 'resize', () => { if (!stopped) frameId = requestAnimationFrame(render); });
    }
    frameId = requestAnimationFrame(render);
    return dispose;
  } catch (error) {
    dispose();
    throw error;
  }
}
