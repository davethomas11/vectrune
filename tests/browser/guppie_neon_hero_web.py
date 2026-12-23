"""Compare the Guppie Neon Circuit hero prototype with the original pose."""
import base64
import os
from pathlib import Path
import tempfile

from playwright.sync_api import sync_playwright
from web_output import ROOT, server


def main():
    assets = (ROOT / "examples/games/pixel-3d/neon_circuit/assets.rune").read_text()
    palette = assets.split("# --- VOXEL TEXTURES", 1)[0]
    hero = (ROOT / "examples/games/guppie/neon_circuit/model/hero.rune").read_text()
    prototype, poses = hero.split("# --- Shared gameplay hero poses ---", 1)
    primitive_only = "@Model/nc_gpu/hero_no_mesh" + prototype.split("@Model/nc_gpu/hero_victory", 1)[1]
    primitive_only = primitive_only.replace("mesh = nc_gpu/hero_armor\n", "")
    app = """
@App
type = guppie
renderer = vectormetal
game = demo
@Game/demo
scene = demo
title = Hero Model Probe
size = [400,400]
tick_rate = 30
@Scene/demo
logic = demo
controls = demo
camera = camera
things = ["objects"]
enhanced_lighting = true
@Controls/demo
commands:
    Space -> swap
    KeyR -> rotate
    KeyB -> back
    KeyM -> no_mesh
    KeyI -> idle
    KeyS -> side
    KeyF -> front
    Digit1 -> run0
    Digit2 -> run1
    Digit3 -> run2
    Digit4 -> run3
@Logic/demo
state:
    camera = {"x":0,"y":0,"height":0.8,"angle":0,"pitch":0}
    objects = []
    mode = "new"
action initialize():
    objects.push({"x":2.5,"y":0,"z":0,"model":"nc_gpu/hero_victory","angle":180,"visible":true})
    mode = "new"
action tick(input):
    camera.angle += 0
action swap():
    if mode == "new":
        objects[0].model = "nc/hero_victory"
        mode = "old"
    else:
        objects[0].model = "nc_gpu/hero_victory"
        mode = "new"
action rotate():
    objects[0].angle = 90
    mode = "rotated"
action back():
    objects[0].angle = 0
    mode = "back"
action front():
    objects[0].angle = 180
    mode = "front"
action side():
    objects[0].angle = 90
    mode = "side"
action no_mesh():
    objects[0].model = "nc_gpu/hero_no_mesh"
    mode = "no_mesh"
action idle():
    objects[0].model = "nc/hero_idle"
    mode = "idle"
action run0():
    objects[0].model = "nc/hero_run0"
    mode = "run0"
action run1():
    objects[0].model = "nc/hero_run1"
    mode = "run1"
action run2():
    objects[0].model = "nc/hero_run2"
    mode = "run2"
action run3():
    objects[0].model = "nc/hero_run3"
    mode = "run3"
"""
    with tempfile.TemporaryDirectory(prefix="guppie-neon-hero-") as directory:
        source = Path(directory) / "hero.rune"
        source.write_text(f"{app}\n{palette}\n{prototype}\n{primitive_only}\n{poses}")
        with server(source, startup_attempts=1200) as url, sync_playwright() as pw:
            browser = pw.chromium.launch(args=[
                "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
            ])
            page = browser.new_page(viewport={"width": 500, "height": 500})
            page.add_init_script("""(() => {
                const WorkerBase = window.Worker;
                window.Worker = class extends WorkerBase {
                    constructor(...args) {
                        super(...args);
                        this.addEventListener('message', event => {
                            if (event.data.state) window.__heroState = event.data.state;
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
                page.wait_for_function("(mode) => window.__heroState?.mode === mode", arg=mode, timeout=30000)
                page.evaluate("() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))")
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                return canvas.screenshot()

            new = capture("new")
            image_path = os.environ.get("GUPPIE_HERO_PROBE_IMAGE")
            if image_path:
                Path(image_path).write_bytes(new)
            colored = page.evaluate("""async data => {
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
                    if (Math.max(pixels[i], pixels[i + 1], pixels[i + 2]) > 50) count++;
                }
                return count;
            }""", base64.b64encode(new).decode("ascii"))
            assert colored > 500, f"prototype should render visible geometry: {colored}"
            page.keyboard.press("KeyI")
            idle_image = capture("idle")
            assert idle_image != new, "idle pose must lower the raised arm"
            runs = []
            for frame in range(4):
                page.keyboard.press(f"Digit{frame + 1}")
                runs.append(capture(f"run{frame}"))
            assert all(image != idle_image for image in runs), "run frames must differ from idle"
            assert len(set(runs)) == 4, "run poses must remain visually distinct"
            page.keyboard.press("KeyS")
            capture("side")
            side_runs = []
            for frame in range(4):
                page.keyboard.press(f"Digit{frame + 1}")
                image = capture(f"run{frame}")
                side_runs.append(image)
                probe_dir = os.environ.get("GUPPIE_HERO_RUN_PROBE_DIR")
                if probe_dir:
                    (Path(probe_dir) / f"hero-run{frame}.png").write_bytes(image)
            assert len(set(side_runs)) == 4, "side-view stride poses must be visually distinct"
            page.keyboard.press("KeyF")
            capture("front")
            page.keyboard.press("Space")
            assert capture("new") == new
            page.keyboard.press("KeyM")
            assert capture("no_mesh") != new, "mesh must visibly change the prototype"
            page.keyboard.press("Space")
            assert capture("new") == new
            page.keyboard.press("Space")
            old = capture("old")
            assert new != old, "prototype should render differently from the original pose"
            page.keyboard.press("Space")
            assert capture("new") == new, "swapping back must restore the prototype"
            page.keyboard.press("KeyR")
            rotated = capture("rotated")
            side_path = os.environ.get("GUPPIE_HERO_PROBE_SIDE_IMAGE")
            if side_path:
                Path(side_path).write_bytes(rotated)
            assert rotated != new, "prototype must render from another angle"
            page.keyboard.press("KeyB")
            back = capture("back")
            back_path = os.environ.get("GUPPIE_HERO_PROBE_BACK_IMAGE")
            if back_path:
                Path(back_path).write_bytes(back)
            assert back != new and back != rotated, "prototype must render from the back"
            browser.close()


if __name__ == "__main__":
    main()
