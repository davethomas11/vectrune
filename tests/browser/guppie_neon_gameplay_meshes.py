"""Verify the gameplay hero's mesh accents are visible on WebGPU."""
import base64
import os
from pathlib import Path
import tempfile

from playwright.sync_api import sync_playwright
from web_output import ROOT, server


POSES = [
    "idle", "run0", "run1", "run2", "run3",
    "jump", "climb0", "climb1", "duck", "dash",
]


def main():
    assets = (ROOT / "examples/games/guppie/neon_circuit/shared-assets.rune").read_text()
    palette = assets.split("# --- VOXEL TEXTURES", 1)[0]
    hero = (ROOT / "examples/games/guppie/neon_circuit/model/hero.rune").read_text()
    baselines = []
    commands = []
    actions = []
    for index, pose in enumerate(POSES):
        body = hero.split(f"@Model/nc/hero_{pose}\n", 1)[1].split("\n@", 1)[0]
        lines = body.splitlines(keepends=True)
        assert lines[0].startswith("mesh = ")
        baselines.append(f"@Model/test/hero_{pose}\n" + "".join(lines[1:]))
        for variant, prefix in enumerate(("nc/", "test/")):
            action = f"show_{pose}_{variant}"
            commands.append(f"    Key{chr(ord('A') + index * 2 + variant)} -> {action}")
            actions.append(
                f'action {action}():\n'
                f'    objects[0].model = "{prefix}hero_{pose}"\n'
                f'    mode = "{pose}_{variant}"\n'
            )
    app = f"""
@App
type = guppie
renderer = vectormetal
game = demo
@Game/demo
scene = demo
title = Gameplay Hero Mesh Probe
size = [320,320]
tick_rate = 30
@Scene/demo
logic = demo
controls = demo
camera = camera
things = ["objects"]
enhanced_lighting = true
@Controls/demo
commands:
{chr(10).join(commands)}
    Digit1 -> front
    Digit2 -> angled
@Logic/demo
state:
    camera = {{"x":0,"y":0,"height":0.8,"angle":0,"pitch":0}}
    objects = []
    mode = ""
    view = ""
action initialize():
    objects.push({{"x":2.5,"y":0,"z":0,"model":"nc/hero_idle","angle":180,"visible":true}})
action tick(input):
    camera.angle += 0
action front():
    objects[0].angle = 180
    view = "front"
action angled():
    objects[0].angle = 135
    view = "angled"
{chr(10).join(actions)}
"""
    with tempfile.TemporaryDirectory(prefix="guppie-gameplay-mesh-") as directory:
        source = Path(directory) / "hero.rune"
        source.write_text(f"{app}\n{palette}\n{hero}\n" + "\n".join(baselines))
        with server(source, startup_attempts=1200) as url, sync_playwright() as pw:
            browser = pw.chromium.launch(args=[
                "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
            ])
            page = browser.new_page(viewport={"width": 400, "height": 400})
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
            for view, key in (("front", "Digit1"), ("angled", "Digit2")):
                page.keyboard.press(key)
                page.wait_for_function("(view) => window.__heroState?.view === view", arg=view, timeout=60000)
                for index, pose in enumerate(POSES):
                    captures = []
                    for variant in range(2):
                        page.keyboard.press(f"Key{chr(ord('A') + index * 2 + variant)}")
                        page.wait_for_function(
                            "(mode) => window.__heroState?.mode === mode",
                            arg=f"{pose}_{variant}", timeout=60000,
                        )
                        page.evaluate("() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))")
                        assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                        captures.append(canvas.screenshot(timeout=120000))
                    changed = page.evaluate("""async images => {
                        const load = async data => {
                            const img = new Image();
                            img.src = `data:image/png;base64,${data}`;
                            await img.decode();
                            const c = document.createElement('canvas');
                            c.width = img.width; c.height = img.height;
                            const ctx = c.getContext('2d'); ctx.drawImage(img, 0, 0);
                            return ctx.getImageData(0, 0, c.width, c.height).data;
                        };
                        const a = await load(images[0]), b = await load(images[1]);
                        let changed = 0;
                        for (let i = 0; i < a.length; i += 4)
                            if (Math.abs(a[i]-b[i]) + Math.abs(a[i+1]-b[i+1]) + Math.abs(a[i+2]-b[i+2]) > 12) changed++;
                        return changed;
                    }""", [base64.b64encode(image).decode("ascii") for image in captures])
                    assert changed > 20, f"{pose} {view} armor must be visible, changed pixels: {changed}"
                    probe_dir = os.environ.get("GUPPIE_HERO_PROBE_DIR")
                    if probe_dir:
                        (Path(probe_dir) / f"hero-{pose}-{view}.png").write_bytes(captures[0])
            browser.close()


if __name__ == "__main__":
    main()
