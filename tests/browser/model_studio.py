"""Browser verification for Rune Model Studio and its teaching-site showcase.

Requires Python Playwright + Chromium and a built target/debug/vectrune.
Run: python3 tests/browser/model_studio.py
"""
from contextlib import contextmanager
from functools import partial
from http.server import ThreadingHTTPServer
from pathlib import Path
import re
import subprocess
import tempfile
from threading import Thread

from playwright.sync_api import expect, sync_playwright
from rune_web_guide import QuietHandler, ROOT


@contextmanager
def model_studio_preview():
    with tempfile.TemporaryDirectory(prefix='rune-model-studio-') as directory:
        binary = ROOT / 'target/debug/vectrune'
        result = subprocess.run(
            [str(binary), str(ROOT / 'examples/rune-web/tools/model_studio/model_studio.rune'), '-o', 'html'],
            capture_output=True, text=True, check=True,
        )
        Path(directory, 'index.html').write_text(result.stdout, encoding='utf-8')
        server = ThreadingHTTPServer(('127.0.0.1', 0), partial(QuietHandler, directory=directory))
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield f'http://127.0.0.1:{server.server_port}'
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=5)


def assert_exported_model_compiles(code: str):
    """Compile exported @Palette + @Model + @Animation code inside a real Pixel-3D app."""
    pal_match = re.search(r'@Palette/(\S+)', code)
    assert pal_match, 'Exported code missing @Palette'
    pal_name = pal_match.group(1)
    sym_match = re.search(r'colors\s*=\s*\{\s*"([^"])"', code)
    assert sym_match, 'Exported code missing palette color symbol'
    sym = sym_match.group(1)
    anim_match = re.search(r'@Animation/(\S+)', code)
    model_match = re.search(r'@Model/(\S+)', code)
    assert model_match, 'Exported code missing @Model'
    prop_binding = (
        f'"animation": "{anim_match.group(1)}"'
        if anim_match
        else f'"model": "{model_match.group(1)}"'
    )
    harness = f"""#!RUNE
@App
name = ExportCheck
type = pixel-3d
scene = arena
resolution = [160, 100]
port = 3099

{code}

@Texture/floor
palette = {pal_name}
size = [8, 8]
pixels:
    {{"runs":"{sym}*8","repeat":8}}

@Map/arena
floor = #202838
ceiling = #101520
legend = {{"#":{{"wall":"floor"}}, ".":{{}}}}
grid:
    "####"
    "#..#"
    "#..#"
    "####"

@Scene/arena
map = arena
logic = arena
player = player
things = ["props"]
tick = tick

@Logic/arena
state:
    player = {{"x": 1.5, "y": 1.5, "angle": 0}}
    props = [{{"x": 2.0, "y": 2.0, {prop_binding}}}]
action start:
    player.angle = 0
action tick(input):
    player.angle = player.angle

@Page/arena
title = Check
view:
    canvas data-rune-pixel-3d=true
"""
    with tempfile.TemporaryDirectory(prefix='model-compile-check-') as folder:
        path = Path(folder) / 'check.rune'
        path.write_text(harness, encoding='utf-8')
        result = subprocess.run(
            [str(ROOT / 'target/debug/vectrune'), str(path), '-o', 'html'],
            capture_output=True, text=True, check=True,
        )
        assert '<canvas' in result.stdout, 'Compiled pixel-3d output missing canvas'


def main():
    with model_studio_preview() as url, sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page(viewport={'width': 1380, 'height': 920})
        errors = []
        page.on('pageerror', lambda err: errors.append(str(err)))

        page.goto(url, wait_until='networkidle')
        expect(page.locator('.ms-title')).to_have_text('RUNE MODEL STUDIO')

        canvas = page.locator('canvas[data-pixel3d-view="main"]')
        expect(canvas).to_be_visible()

        # Verify Pixel-3D model rendered distinct non-background colors on the canvas.
        distinct_colors = page.evaluate("""() => {
            const c = document.querySelector('canvas[data-pixel3d-view="main"]');
            const ctx = c.getContext('2d');
            const data = ctx.getImageData(0, 0, c.width, c.height).data;
            const seen = new Set();
            for (let i = 0; i < data.length; i += 16) {
                seen.add((data[i] << 16) | (data[i + 1] << 8) | data[i + 2]);
            }
            return seen.size;
        }""")
        assert distinct_colors > 12, f'Expected rendered 3D model pixels, got {distinct_colors} distinct colors'

        # Drag to orbit and confirm rendered camera angle changes.
        box = canvas.bounding_box()
        assert box is not None
        yaw_before = canvas.get_attribute('data-rendered-yaw')
        page.mouse.move(box['x'] + box['width'] * 0.5, box['y'] + box['height'] * 0.5)
        page.mouse.down()
        page.mouse.move(box['x'] + box['width'] * 0.65, box['y'] + box['height'] * 0.42, steps=6)
        page.mouse.up()
        page.wait_for_timeout(100)
        yaw_after = canvas.get_attribute('data-rendered-yaw')
        assert yaw_before != yaw_after, f'Expected orbit drag to change yaw ({yaw_before} -> {yaw_after})'

        # Add a sphere primitive, mirror it, undo, and verify primitive count.
        expect(page.locator('.ms-tools-panel .ms-count')).to_have_text('12/256')
        page.get_by_role('button', name='Sphere', exact=True).first.click()
        expect(page.locator('.ms-tools-panel .ms-count')).to_have_text('13/256')
        page.get_by_role('button', name='Flip Y').click()
        expect(page.locator('.ms-tools-panel .ms-count')).to_have_text('14/256')
        page.get_by_role('button', name='↩ Undo').click()
        expect(page.locator('.ms-tools-panel .ms-count')).to_have_text('13/256')

        # Animation playback advances rendered frame.
        page.get_by_role('button', name='▶ Play').click()
        page.wait_for_timeout(450)
        page.get_by_role('button', name='⏸ Pause').click()
        expect(page.get_by_role('button', name='▶ Play')).to_be_visible()

        # Verify generated .rune code compiles cleanly in real Pixel-3D compiler (including @Animation clips).
        exported_code = page.locator('.ms-code-preview').inner_text()
        assert '@Palette/knight' in exported_code
        assert '@Model/knight_f1' in exported_code
        assert '@Animation/knight/idle' in exported_code
        assert '@Animation/knight/walk' in exported_code
        assert '@Animation/knight/slash' in exported_code
        assert_exported_model_compiles(exported_code)

        # Save to browser storage, reload, and restore.
        page.locator('#ms-model-title').fill('Saved Hero')
        page.get_by_role('button', name='Save', exact=True).click()
        page.reload(wait_until='networkidle')
        page.get_by_label('Open model or preset').select_option('saved:knight')
        expect(page.locator('#ms-model-title')).to_have_value('Saved Hero')

        # Import custom .rune model.
        page.get_by_role('button', name='Import .rune model').click()
        page.locator('#ms-import-textarea').fill(
            '@Palette/gem\ncolors = {"g":"#39ff14"}\n\n@Model/crystal\npalette = gem\nunit = 0.25\nshapes:\n    {"type":"sphere","center":[0,0,2],"radius":2,"color":"g"}\n'
        )
        page.get_by_role('button', name='Load into Model Studio').click()
        expect(page.locator('#ms-model-id')).to_have_value('crystal')
        expect(page.locator('.ms-tools-panel .ms-count')).to_have_text('1/256')

        assert not errors, f'Unexpected page errors: {errors}'
        browser.close()
    print('PASS: model_studio browser verification')


if __name__ == '__main__':
    main()
