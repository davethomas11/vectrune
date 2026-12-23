"""Verify depth-aware emissive bloom in the Guppie WebGPU host."""
import base64
from pathlib import Path
import tempfile

from playwright.sync_api import sync_playwright
from web_output import server


def center_pixel(page, image):
    return page.evaluate("""async data => {
        const image = new Image();
        image.src = `data:image/png;base64,${data}`;
        await image.decode();
        const canvas = document.createElement('canvas');
        canvas.width = image.width; canvas.height = image.height;
        const ctx = canvas.getContext('2d');
        ctx.drawImage(image, 0, 0);
        return Array.from(ctx.getImageData(Math.floor(image.width / 2), Math.floor(image.height / 2), 1, 1).data);
    }""", base64.b64encode(image).decode("ascii"))


SOURCE = """
@App
type = guppie
renderer = vectormetal
game = demo
@Game/demo
scene = demo
title = Lighting Test
size = [128,128]
tick_rate = 60
@Palette/colors
colors = {"r":"#ff0000","g":"#80a040"}
@Model/red
palette = colors
unit = 0.25
emissive = "r"
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"r"}
@Model/green
palette = colors
unit = 0.25
blocks:
    {"from":[-2,-2,0],"size":[4,4,4],"color":"g"}
@Scene/demo
logic = demo
controls = demo
camera = player
things = ["objects"]
enhanced_lighting = true
@Controls/demo
commands:
    KeyH -> hide
    KeyE -> show
    KeyO -> occlude
    KeyT -> tie
@Logic/demo
state:
    player = {"x":0,"y":0,"height":0.5,"angle":0,"pitch":0}
    objects = [{"x":4,"y":0,"z":0,"model":"red","angle":0,"pitch":0,"scale":1,"visible":false},{"x":2,"y":0,"z":0,"model":"green","angle":0,"pitch":0,"scale":1,"visible":true}]
    mode = "hidden"
action initialize():
    mode = "hidden"
action tick(input):
    player.angle += 0
action hide():
    objects[0].visible = false
    objects[1].visible = true
    mode = "hidden"
action show():
    objects[0].x = 2
    objects[0].visible = true
    objects[1].visible = false
    mode = "visible"
action occlude():
    objects[0].x = 4
    objects[0].visible = true
    objects[1].visible = true
    mode = "occluded"
action tie():
    objects[0].x = 2
    objects[0].visible = true
    objects[1].visible = true
    mode = "tied"
"""


def main():
    with tempfile.TemporaryDirectory(prefix="guppie-lighting-web-") as directory:
        source = Path(directory) / "lighting.rune"
        source.write_text(SOURCE)
        with sync_playwright() as pw, server(source, startup_attempts=1200) as url:
            browser = pw.chromium.launch(args=[
                "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
            ])
            page = browser.new_page(viewport={"width": 640, "height": 480})
            page.add_init_script("""(() => {
                const OriginalWorker = window.Worker;
                window.Worker = class extends OriginalWorker {
                    constructor(...args) {
                        super(...args);
                        this.addEventListener('message', event => {
                            if (event.data.state) window.__lightingState = event.data.state;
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
                page.wait_for_function("(mode) => window.__lightingState?.mode === mode", arg=mode, timeout=30000)
                page.evaluate("() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))")
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                return canvas.screenshot()

            hidden = capture("hidden")
            center = center_pixel(page, hidden)
            assert all(abs(actual - expected) <= 3 for actual, expected in zip(center[:3], [102, 128, 51])), center
            page.keyboard.press("KeyE")
            visible = capture("visible")
            halo_pixels = page.evaluate("""async data => {
                const image = new Image();
                image.src = `data:image/png;base64,${data}`;
                await image.decode();
                const canvas = document.createElement('canvas');
                canvas.width = image.width; canvas.height = image.height;
                const ctx = canvas.getContext('2d');
                ctx.drawImage(image, 0, 0);
                const pixels = ctx.getImageData(0, 0, image.width, image.height).data;
                let count = 0;
                for (let i = 0; i < pixels.length; i += 4) {
                    if (pixels[i] > 0 && pixels[i] < 120 && pixels[i + 1] === 0 && pixels[i + 2] === 0) count++;
                }
                return count;
            }""", base64.b64encode(visible).decode("ascii"))
            assert halo_pixels > 0, "visible emissive geometry must produce a bloom halo"
            page.keyboard.press("KeyT")
            assert capture("tied") == visible, "the first model must retain emission at equal depth"
            page.keyboard.press("KeyO")
            occluded = capture("occluded")
            assert occluded == hidden, "a fully occluded emitter must not bloom"
            page.keyboard.press("KeyH")
            assert capture("hidden") == hidden, "removing an emitter must clear its bloom"
            page.close()
            source.write_text(SOURCE.replace("enhanced_lighting = true", "enhanced_lighting = false"))
            with server(source, startup_attempts=1200) as plain_url:
                page = browser.new_page(viewport={"width": 640, "height": 480})
                page.goto(plain_url)
                page.wait_for_function(
                    "document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu' || !document.querySelector('[data-guppie-error]').hidden",
                    timeout=60000,
                )
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                center = center_pixel(page, page.locator("[data-guppie-canvas]").screenshot())
                assert all(abs(actual - expected) <= 3 for actual, expected in zip(center[:3], [102, 128, 51])), center
            browser.close()


if __name__ == "__main__":
    main()
