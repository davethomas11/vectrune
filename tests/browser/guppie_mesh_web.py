"""Exercise double-sided mesh depth, transforms, and bloom in WebGPU."""
import base64
from pathlib import Path
import tempfile

from playwright.sync_api import sync_playwright
from guppie_3d_lighting_web import SOURCE, center_pixel
from web_output import server


MESH_MODEL = """
@Mesh/plate
vertices:
    [-0.5,-0.5,0]
    [-0.5,0.5,0]
    [-0.5,0.5,1]
    [-0.5,-0.5,1]
triangles:
    {"vertices":[0,1,2],"color":"#ff0000","emissive":true}
    {"vertices":[0,2,3],"color":"#ff0000","emissive":true}
@Model/red
mesh = plate
"""


def main():
    red_model = SOURCE[SOURCE.index("@Model/red"):SOURCE.index("@Model/green")]
    source_text = SOURCE.replace(red_model, MESH_MODEL)
    source_text = source_text.replace("    KeyT -> tie", "    KeyT -> tie\n    KeyR -> reverse")
    source_text += """
action reverse():
    objects[0].angle = 180
    mode = "reversed"
"""
    with tempfile.TemporaryDirectory(prefix="guppie-mesh-web-") as directory:
        source = Path(directory) / "mesh.rune"
        source.write_text(source_text)
        with sync_playwright() as pw, server(source, startup_attempts=1200) as url:
            browser = pw.chromium.launch(args=[
                "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
            ])
            page = browser.new_page(viewport={"width": 640, "height": 480})
            page.add_init_script("""(() => {
                const WorkerBase = window.Worker;
                window.Worker = class extends WorkerBase {
                    constructor(...args) {
                        super(...args);
                        this.addEventListener('message', event => {
                            if (event.data.state) window.__meshState = event.data.state;
                        });
                    }
                };
            })()""")
            page.goto(url)
            page.wait_for_function(
                "document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu' || !document.querySelector('[data-guppie-error]').hidden",
                timeout=60000,
            )
            canvas = page.locator("[data-guppie-canvas]")

            def capture(mode):
                page.wait_for_function("(mode) => window.__meshState?.mode === mode", arg=mode, timeout=30000)
                page.evaluate("() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))")
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                return canvas.screenshot()

            hidden = capture("hidden")
            page.keyboard.press("KeyE")
            visible = capture("visible")
            pixel = center_pixel(page, visible)
            assert pixel[0] > 240 and pixel[1] < 5, pixel
            halo = page.evaluate("""async data => {
                const img = new Image(); img.src = `data:image/png;base64,${data}`; await img.decode();
                const c = document.createElement('canvas'); c.width = img.width; c.height = img.height;
                const ctx = c.getContext('2d'); ctx.drawImage(img, 0, 0);
                const p = ctx.getImageData(0, 0, c.width, c.height).data;
                let count = 0;
                for (let i = 0; i < p.length; i += 4)
                    if (p[i] > 0 && p[i] < 120 && p[i+1] === 0 && p[i+2] === 0) count++;
                return count;
            }""", base64.b64encode(visible).decode("ascii"))
            assert halo > 0, "emissive triangles must contribute to bloom"
            page.keyboard.press("KeyR")
            reversed_image = capture("reversed")
            assert reversed_image != visible, "yaw must transform mesh vertices"
            pixel = center_pixel(page, reversed_image)
            assert pixel[0] > 240 and pixel[1] < 5, "back faces must be visible"
            page.keyboard.press("KeyO")
            assert capture("occluded") == hidden, "occluded mesh must not render or bloom"
            browser.close()


if __name__ == "__main__":
    main()
