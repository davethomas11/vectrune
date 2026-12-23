// Shared host; callers supply a validated VectorMetal program.
export async function mountProgram(canvas, config, options = {}) {
  if (!(canvas instanceof HTMLCanvasElement)) throw new TypeError('VectorMetal requires a canvas');
  if (options.maxDevicePixelRatio !== undefined &&
      (!Number.isFinite(options.maxDevicePixelRatio) || options.maxDevicePixelRatio <= 0)) {
    throw new TypeError('maxDevicePixelRatio must be a positive number');
  }
  if (options.linearColor !== undefined && typeof options.linearColor !== 'boolean') {
    throw new TypeError('linearColor must be a boolean');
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
  let depthTexture;
  let renderTarget;
  const dispose = () => {
    if (stopped) return;
    stopped = true;
    cancelAnimationFrame(frameId);
    abort.abort();
    if (depthTexture) depthTexture.destroy();
    if (renderTarget) renderTarget.destroy();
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
    const renderFormat = options.linearColor ? `${format}-srgb` : format;
    device.pushErrorScope('validation');
    const uniform = device.createBuffer({ size: 40, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    const storage = config.buffers.map((buffer) => device.createBuffer({
      size: buffer.count * buffer.stride,
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST | GPUBufferUsage.COPY_SRC,
    }));
    const capacities = config.buffers.map(buffer => buffer.count);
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
        const target = { format: spec.target !== null && spec.target !== undefined ? 'rgba8unorm' : renderFormat };
        if (spec.blend !== 'replace') target.blend = blends[spec.blend];
        const descriptor = {
          label: spec.name, layout: 'auto',
          vertex: { module, entryPoint: spec.vertex },
          fragment: { module, entryPoint: spec.fragment, targets: [target] },
          primitive: { topology: 'triangle-list' },
        };
        if (spec.depth) descriptor.depthStencil = {
          format: 'depth32float', depthWriteEnabled: !spec.depth_equal,
          depthCompare: spec.depth_equal ? 'equal' : 'less',
        };
        pipeline = device.createRenderPipeline(descriptor);
      }
      const group = spec.bindings.length && spec.texture == null ? device.createBindGroup({
        layout: pipeline.getBindGroupLayout(0),
        entries: spec.bindings.map((binding) => ({
          binding, resource: { buffer: binding === 0 ? uniform : storage[binding - 1] },
        })),
      }) : null;
      return { pipeline, group };
    });
    const growStorage = (name, requiredCount) => {
      const index = config.buffers.findIndex(buffer => buffer.name === name);
      if (index < 0) throw new Error(`Unknown GPU buffer ${name}`);
      if (!Number.isSafeInteger(requiredCount) || requiredCount < 0 || requiredCount > 0xffffffff) {
        throw new RangeError(`Invalid GPU buffer capacity for ${name}`);
      }
      if (requiredCount <= capacities[index]) return capacities[index];
      const capacity = 2 ** Math.ceil(Math.log2(requiredCount));
      const size = capacity * config.buffers[index].stride;
      if (capacity > 0xffffffff || !Number.isSafeInteger(size) ||
          size > device.limits.maxBufferSize || size > device.limits.maxStorageBufferBindingSize) {
        throw new RangeError(`GPU buffer ${name} exceeds device storage limits`);
      }
      const buffer = device.createBuffer({
        label: name, size,
        usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST | GPUBufferUsage.COPY_SRC,
      });
      const old = storage[index];
      const encoder = device.createCommandEncoder();
      encoder.copyBufferToBuffer(old, 0, buffer, 0, capacities[index] * config.buffers[index].stride);
      device.queue.submit([encoder.finish()]);
      storage[index] = buffer;
      capacities[index] = capacity;
      config.pipelines.forEach((spec, i) => {
        if (spec.texture != null || !spec.bindings.includes(index + 1)) return;
        const { pipeline } = pipelines[i];
        pipelines[i].group = device.createBindGroup({
          layout: pipeline.getBindGroupLayout(0),
          entries: spec.bindings.map(binding => ({
            binding, resource: { buffer: binding === 0 ? uniform : storage[binding - 1] },
          })),
        });
      });
      old.destroy();
      return capacity;
    };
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
    const reduced = !options.continuous && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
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
      if (index && (document.hidden || (options.isActive && !options.isActive()) ||
          !canvas.isConnected || !canvas.clientWidth || !canvas.clientHeight)) {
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
          context.configure({
            device, format, alphaMode: 'opaque',
            viewFormats: options.linearColor ? [renderFormat] : [],
          });
          if (depthTexture) depthTexture.destroy();
          if (renderTarget) renderTarget.destroy();
          if (config.targets?.length) renderTarget = device.createTexture({
            size: [width, height], format: 'rgba8unorm',
            usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.TEXTURE_BINDING,
          });
          if (config.pipelines.some((pipeline) => pipeline.depth)) {
            depthTexture = device.createTexture({
              size: [width, height], format: 'depth32float',
              usage: GPUTextureUsage.RENDER_ATTACHMENT,
            });
          }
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
        const drawCounts = new Map();
        const setDrawCount = (name, vertices, instances) => {
          const spec = config.pipelines.find(pipeline => pipeline.name === name && pipeline.compute === null);
          if (!spec) throw new Error(`Unknown GPU render pipeline ${name}`);
          if (drawCounts.has(name)) throw new Error(`Duplicate GPU draw count for ${name}`);
          if (![vertices, instances].every(value => Number.isInteger(value) && value >= 0 && value <= 0xffffffff)) {
            throw new RangeError(`Invalid GPU draw count for ${name}`);
          }
          drawCounts.set(name, [vertices, instances]);
        };
        if (options.beforeFrame) options.beforeFrame({ device, storage, width, height, now, delta, growStorage, setDrawCount });
        device.queue.writeBuffer(uniform, 0, data);
        const encoder = device.createCommandEncoder();
        const view = context.getCurrentTexture().createView({ format: renderFormat });
        let first = true;
        let firstDepth = true;
        let firstTarget = true;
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
            const sampledGroup = spec.texture == null ? group : device.createBindGroup({
              layout: pipeline.getBindGroupLayout(0),
              entries: spec.bindings.map(binding => ({
                binding,
                resource: binding > storage.length
                  ? renderTarget.createView()
                  : { buffer: binding === 0 ? uniform : storage[binding - 1] },
              })),
            });
            const offscreen = spec.target != null;
            const descriptor = { colorAttachments: [{
              view: offscreen ? renderTarget.createView() : view,
              loadOp: (offscreen ? firstTarget : first) ? 'clear' : 'load', storeOp: 'store',
              clearValue: { r: 0, g: 0, b: 0, a: 1 },
            }] };
            if (spec.depth) descriptor.depthStencilAttachment = {
              view: depthTexture.createView(), depthLoadOp: firstDepth ? 'clear' : 'load',
              depthStoreOp: 'store', depthClearValue: 1,
            };
            const pass = encoder.beginRenderPass(descriptor);
            pass.setPipeline(pipeline);
            if (sampledGroup) pass.setBindGroup(0, sampledGroup);
            const [vertices, instances] = drawCounts.get(spec.name) || [spec.vertices, spec.instances];
            pass.draw(vertices, instances);
            pass.end();
            if (offscreen) firstTarget = false;
            else first = false;
            if (spec.depth) firstDepth = false;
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
