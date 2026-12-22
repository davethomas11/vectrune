"""Exercise reusable WebGPU storage growth and per-frame draw counts."""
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
        browser.close()
