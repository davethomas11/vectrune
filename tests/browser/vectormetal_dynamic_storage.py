"""Exercise reusable WebGPU storage growth and per-frame draw counts."""
import base64
from pathlib import Path
import shutil
import tempfile

from playwright.sync_api import sync_playwright
from teaching_ux import preview
from web_output import ROOT


with tempfile.TemporaryDirectory(prefix="vectormetal-dynamic-") as directory:
    root = Path(directory)
    shutil.copyfile(ROOT / "runtime/vectormetal-graphics/web.js", root / "web.js")
    (root / "index.html").write_text("<canvas width='64' height='64' style='width:64px;height:64px'></canvas>")
    with preview(root) as base, sync_playwright() as pw:
        browser = pw.chromium.launch(args=[
            "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
        ])
        page = browser.new_page()
        page.goto(base + "/")
        invalid_color = page.evaluate("""async () => {
          const { mountProgram } = await import('/web.js');
          try { await mountProgram(document.querySelector('canvas'), {}, { linearColor: 'yes' }); }
          catch (error) { return error instanceof TypeError && error.message.includes('linearColor'); }
          return false;
        }""")
        assert invalid_color, "linearColor must reject non-boolean values"
        result = page.evaluate("""async () => {
          const { mountProgram } = await import('/web.js');
          const code = `
            @group(0) @binding(1) var<storage, read> data: array<vec4f>;
            @vertex fn vs(@builtin(vertex_index) n: u32) -> @builtin(position) vec4f {
              let points = array<vec2f, 3>(vec2f(-1., -1.), vec2f(3., -1.), vec2f(-1., 3.));
              return vec4f(points[n], 0., 1.);
            }
            @fragment fn fs() -> @location(0) vec4f { return vec4f(data[0].x, 0., 0., 1.); }`;
          const config = {
            buffers: [{ name: 'data', count: 1, stride: 16 }],
            shaders: [{ name: 'shader', source: code }],
            pipelines: [{ name: 'draw', shader: 0, compute: null, vertex: 'vs',
              fragment: 'fs', blend: 'replace', depth: false, vertices: 3, instances: 1, bindings: [1] }],
            frame: [{ Draw: { pipeline: 0 } }],
          };
          return await new Promise(async (resolve, reject) => {
            let frame = 0, dispose;
            try {
              dispose = await mountProgram(document.querySelector('canvas'), config, {
                continuous: true,
                onError: error => reject(String(error)),
                beforeFrame({ device, storage, growStorage, setDrawCount }) {
                  if (frame++ === 0) {
                    device.queue.writeBuffer(storage[0], 0, new Float32Array([0.75, 0, 0, 0]));
                    setDrawCount('draw', 0, 1);
                    return;
                  }
                  if (frame !== 2) return;
                  const capacity = growStorage('data', 3);
                  const same = growStorage('data', 1);
                  let missing = false, invalid = false;
                  try { growStorage('missing', 1); } catch { missing = true; }
                  try { setDrawCount('draw', -1, 1); } catch { invalid = true; }
                  setDrawCount('draw', 3, 1);
                  const read = device.createBuffer({ size: 16, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
                  const encoder = device.createCommandEncoder();
                  encoder.copyBufferToBuffer(storage[0], 0, read, 0, 16);
                  device.queue.submit([encoder.finish()]);
                  read.mapAsync(GPUMapMode.READ).then(() => {
                    const value = new Float32Array(read.getMappedRange())[0];
                    read.unmap(); read.destroy(); dispose();
                    resolve({ capacity, same, value, missing, invalid });
                  }).catch(error => reject(String(error)));
                },
              });
            } catch (error) { reject(String(error)); }
          });
        }""")
        assert result == {"capacity": 4, "same": 4, "value": 0.75, "missing": True, "invalid": True}, result
        page.evaluate("""async () => {
          const { mountProgram } = await import('/web.js');
          const source = `
            @group(0) @binding(1) var<storage, read> data: array<vec4f>;
            @group(0) @binding(2) var target_glow: texture_2d<f32>;
            @vertex fn vs(@builtin(vertex_index) n: u32) -> @builtin(position) vec4f {
              let points = array<vec2f, 3>(vec2f(-1., -1.), vec2f(3., -1.), vec2f(-1., 3.));
              return vec4f(points[n], 0., 1.);
            }
            @fragment fn emit() -> @location(0) vec4f { return vec4f(0.75, 0., 0., 1.); }
            @fragment fn composite() -> @location(0) vec4f {
              return vec4f(textureLoad(target_glow, vec2i(0), 0).r * data[0].x, 0., 0., 1.);
            }`;
          const config = {
            buffers: [{ name: 'data', count: 1, stride: 16 }],
            targets: ['glow'],
            shaders: [{ name: 'shader', source }],
            pipelines: [
              { name: 'emit', shader: 0, compute: null, vertex: 'vs', fragment: 'emit',
                target: 0, texture: null, blend: 'replace', depth: false, vertices: 3, instances: 1, bindings: [] },
              { name: 'composite', shader: 0, compute: null, vertex: 'vs', fragment: 'composite',
                target: null, texture: 0, blend: 'replace', depth: false, vertices: 3, instances: 1, bindings: [1, 2] },
            ],
            frame: [{ Draw: { pipeline: 0 } }, { Draw: { pipeline: 1 } }],
          };
          window.__mountTarget = async linearColor => {
            let frames = 0;
            window.__targetReady = false;
            window.__targetDispose = await mountProgram(document.querySelector('canvas'), config, {
              continuous: true, linearColor,
              onError: error => { window.__targetError = String(error); },
              beforeFrame({ device, storage, growStorage }) {
                if (frames++ === 0) {
                  growStorage('data', 3);
                  device.queue.writeBuffer(storage[0], 0, new Float32Array([0.8, 0, 0, 0]));
                }
                if (frames >= 3) window.__targetReady = true;
              },
            });
          };
          await window.__mountTarget(false);
        }""")
        for linear_color, low, high in [(False, 145, 160), (True, 198, 208)]:
            if linear_color:
                page.evaluate("window.__mountTarget(true)")
            page.wait_for_function("window.__targetReady || window.__targetError")
            assert not page.evaluate("window.__targetError"), page.evaluate("window.__targetError")
            image = page.locator("canvas").screenshot()
            pixel = page.evaluate("""async data => {
              const image = new Image();
              image.src = `data:image/png;base64,${data}`;
              await image.decode();
              const canvas = document.createElement('canvas');
              canvas.width = image.width; canvas.height = image.height;
              const context = canvas.getContext('2d');
              context.drawImage(image, 0, 0);
              return Array.from(context.getImageData(32, 32, 1, 1).data);
            }""", base64.b64encode(image).decode("ascii"))
            assert low <= pixel[0] <= high and pixel[1:3] == [0, 0], pixel
            page.evaluate("window.__targetDispose()")
        page.evaluate("""async () => {
          const { mountProgram } = await import('/web.js');
          const source = `
            @vertex fn vs(@builtin(vertex_index) n: u32) -> @builtin(position) vec4f {
              let points = array<vec2f, 3>(vec2f(-1., -1.), vec2f(3., -1.), vec2f(-1., 3.));
              return vec4f(points[n], 0., 1.);
            }
            @fragment fn base() -> @location(0) vec4f { return vec4f(0.2, 0., 0., 1.); }
            @fragment fn overlay() -> @location(0) vec4f { return vec4f(0.8, 0., 0., 0.5); }`;
          const pipeline = { shader: 0, compute: null, vertex: 'vs', target: null,
            texture: null, depth: false, vertices: 3, instances: 1, bindings: [] };
          const config = {
            buffers: [], targets: [], shaders: [{ name: 'blend', source }],
            pipelines: [
              { ...pipeline, name: 'base', fragment: 'base', blend: 'replace' },
              { ...pipeline, name: 'overlay', fragment: 'overlay', blend: 'alpha' },
            ],
            frame: [{ Draw: { pipeline: 0 } }, { Draw: { pipeline: 1 } }],
          };
          window.__blendReady = false;
          window.__blendDispose = await mountProgram(document.querySelector('canvas'), config, {
            continuous: true, linearColor: true,
            onError: error => { window.__targetError = String(error); },
            beforeFrame() { window.__blendReady = true; },
          });
        }""")
        page.wait_for_function("window.__blendReady || window.__targetError")
        assert not page.evaluate("window.__targetError"), page.evaluate("window.__targetError")
        image = page.locator("canvas").screenshot()
        pixel = page.evaluate("""async data => {
          const image = new Image();
          image.src = `data:image/png;base64,${data}`;
          await image.decode();
          const canvas = document.createElement('canvas');
          canvas.width = image.width; canvas.height = image.height;
          const context = canvas.getContext('2d');
          context.drawImage(image, 0, 0);
          return Array.from(context.getImageData(32, 32, 1, 1).data);
        }""", base64.b64encode(image).decode("ascii"))
        assert 186 <= pixel[0] <= 190 and pixel[1:3] == [0, 0], pixel
        page.evaluate("window.__blendDispose()")
        browser.close()
