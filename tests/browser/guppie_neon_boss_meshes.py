"""Verify each Guppie boss has visible mesh detail in WebGPU."""
import base64
import os
from pathlib import Path
import tempfile

from playwright.sync_api import sync_playwright
from web_output import ROOT, server


BOSSES = [
    "volt", "cryo", "mag", "pyro", "phase", "saw",
    "storm", "glacier", "ghost", "hydra", "prism", "omega",
]
MODELS = [(name, f"boss_{name}", 4, 1) for name in BOSSES] + [
    ("dragon_body", "master_dragon_body", 10, 3),
    ("dragon_head", "master_dragon_head", 4, 0.2),
]
KEYS = [f"Key{chr(ord('A') + i)}" for i in range(26)] + ["Digit1", "Digit2"]


def main():
    palette = (ROOT / "examples/games/guppie/neon_circuit/shared-assets.rune").read_text().split("# --- VOXEL TEXTURES", 1)[0]
    declarations = []
    commands = []
    actions = []
    dragon_source = (ROOT / "examples/games/guppie/neon_circuit/model/master_dragon.rune").read_text()
    declarations.append(dragon_source)
    for index, (name, model_name, distance, height) in enumerate(MODELS):
        source = dragon_source if name.startswith("dragon_") else (
            ROOT / f"examples/games/guppie/neon_circuit/model/boss_{name}.rune"
        ).read_text()
        model = source.split(f"@Model/nc/{model_name}\n", 1)[1].split("\n@", 1)[0]
        baseline = model.replace(f"mesh = nc_gpu/{model_name}_armor\n", "", 1)
        assert baseline != model
        if not name.startswith("dragon_"):
            declarations.append(source)
        declarations.append(f"\n@Model/test/{name}\n" + baseline)
        for variant, model_ref in enumerate((f"nc/{model_name}", f"test/{name}")):
            action = f"show_{name}_{variant}"
            commands.append(f"    {KEYS[index * 2 + variant]} -> {action}")
            actions.append(f'action {action}():\n    objects[0].model = "{model_ref}"\n'
                           f'    objects[0].x = {distance}\n    camera.height = {height}\n'
                           f'    mode = "{name}_{variant}"\n')
    app = f"""
@App
type = guppie
renderer = vectormetal
game = demo
@Game/demo
scene = demo
title = Boss Mesh Probe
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
@Logic/demo
state:
    camera = {{"x":0,"y":0,"height":1,"angle":0,"pitch":0}}
    objects = []
    mode = ""
action initialize():
    objects.push({{"x":4,"y":0,"z":0,"model":"nc/boss_volt","angle":90,"visible":true}})
action tick(input):
    camera.angle += 0
{chr(10).join(actions)}
"""
    with tempfile.TemporaryDirectory(prefix="guppie-boss-mesh-") as directory:
        source = Path(directory) / "bosses.rune"
        source.write_text(f"{app}\n{palette}\n" + "\n".join(declarations))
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
                            if (event.data.state) window.__bossState = event.data.state;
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
            for index, (name, _, _, _) in enumerate(MODELS):
                captures = []
                for variant in range(2):
                    page.keyboard.press(KEYS[index * 2 + variant])
                    page.wait_for_function("(mode) => window.__bossState?.mode === mode", arg=f"{name}_{variant}", timeout=60000)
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
                assert changed > 30, f"{name} armor must be visible, changed pixels: {changed}"
                probe_dir = os.environ.get("GUPPIE_BOSS_PROBE_DIR")
                if probe_dir:
                    (Path(probe_dir) / f"boss-{name}.png").write_bytes(captures[0])
            browser.close()


if __name__ == "__main__":
    main()
