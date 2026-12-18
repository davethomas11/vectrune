"""Exercise Guppie WebGPU preview and self-contained HTML export."""
import base64
from pathlib import Path
import shutil
import subprocess
import tempfile

from playwright.sync_api import sync_playwright
from web_output import ROOT, BINARY, server


PONG = ROOT / "examples/games/guppie/pong/pong.rune"


def color_center_y(page, color):
    screenshot = page.locator("[data-guppie-canvas]").screenshot()
    data = base64.b64encode(screenshot).decode("ascii")
    return page.evaluate("""async ({data, color}) => {
        const image = new Image();
        image.src = `data:image/png;base64,${data}`;
        await image.decode();
        const canvas = document.createElement('canvas');
        canvas.width = image.width;
        canvas.height = image.height;
        const context = canvas.getContext('2d');
        context.drawImage(image, 0, 0);
        const pixels = context.getImageData(0, 0, image.width, image.height).data;
        let total = 0, count = 0;
        for (let y = 0; y < image.height; y++) {
            for (let x = 0; x < image.width; x++) {
                const i = (y * image.width + x) * 4;
                if (pixels[i + color] > 100 && pixels[i + (color + 1) % 3] < 5
                    && pixels[i + (color + 2) % 3] < 5) {
                    total += y;
                    count++;
                }
            }
        }
        if (count < 10) throw new Error(`Not enough isolated color ${color} pixels: ${count}`);
        return total / count;
    }""", {"data": data, "color": color})


def tower_brightness(page):
    screenshot = page.locator("[data-guppie-canvas]").screenshot()
    data = base64.b64encode(screenshot).decode("ascii")
    return page.evaluate("""async (data) => {
        const image = new Image();
        image.src = `data:image/png;base64,${data}`;
        await image.decode();
        const canvas = document.createElement('canvas');
        canvas.width = image.width;
        canvas.height = image.height;
        const context = canvas.getContext('2d');
        context.drawImage(image, 0, 0);
        const pixels = context.getImageData(0, 0, image.width, image.height).data;
        return [0.22, 0.72].map(start => {
            let total = 0, count = 0;
            for (let y = Math.floor(image.height * 0.29); y < image.height * 0.41; y++) {
                for (let x = Math.floor(image.width * start); x < image.width * (start + 0.06); x++) {
                    const i = (y * image.width + x) * 4;
                    total += pixels[i] + pixels[i + 1] + pixels[i + 2];
                    count++;
                }
            }
            return total / count;
        });
    }""", data)


def fixture(directory, calls, capacity=23):
    source = Path(directory) / f"fixture-{calls}"
    source.mkdir()
    for path in PONG.parent.glob("*.rune"):
        shutil.copyfile(path, source / path.name)
    logic = source / "pong-logic.rune"
    text = logic.read_text().replace(
        '@Action/match/easy\nrun:\n',
        '@Action/match/easy\nrun:\n' + '    call spread\n' * calls,
    )
    text = text.replace('balls.length < 23', f'balls.length < {capacity}')
    logic.write_text(text)
    return source / "pong.rune"


def exercise(page, url):
    errors = []
    external = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda request: external.append(request.url) if request.url.startswith(("http:", "https:")) and not request.url.startswith(url) else None)
    page.goto(url)
    page.wait_for_function(
        "document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG' || !document.querySelector('[data-guppie-error]').hidden",
        timeout=20000,
    )
    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
    page.keyboard.press("KeyQ")
    page.wait_for_function("document.querySelector('[data-binding=match_setting]').textContent.includes('5')")
    page.keyboard.press("Enter")
    page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 5')")
    before = page.locator("[data-guppie-canvas]").screenshot()
    page.wait_for_timeout(500)
    assert before != page.locator("[data-guppie-canvas]").screenshot()
    page.keyboard.press("Space")
    page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('PAUSED')")
    page.evaluate("""() => {
        window.resumeCalls = 0;
        const resume = __RuneGuppieAudio.resumeMusic;
        __RuneGuppieAudio.resumeMusic = () => { window.resumeCalls++; resume(); };
        window.dispatchEvent(new Event('blur'));
        window.dispatchEvent(new Event('focus'));
    }""")
    assert page.evaluate("window.resumeCalls") == 0
    page.keyboard.press("KeyR")
    page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]').textContent === 'GUPPIE PONG'")
    assert "5" in page.locator("[data-binding=match_setting]").text_content()
    assert not errors, errors
    assert not external, external


def main():
    with tempfile.TemporaryDirectory(prefix="guppie-web-") as directory:
        html = Path(directory) / "pong.html"
        html.write_bytes(subprocess.check_output([str(BINARY), str(PONG), "-o", "html"]))
        fallback_html = Path(directory) / "pong-fallback.html"
        fallback_html.write_bytes(subprocess.check_output([str(BINARY), str(PONG), "-o", "html", "--show-web-fallback"]))
        ascii_html = Path(directory) / "pong-ascii.html"
        ascii_html.write_bytes(subprocess.check_output([str(BINARY), str(PONG), "-o", "html", "--show-alternate-renders"]))
        with sync_playwright() as pw:
            browser = pw.chromium.launch(args=[
                "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
            ])
            with server(PONG, "--show-web-fallback", "--show-alternate-renders") as url:
                page = browser.new_page(viewport={"width": 800, "height": 450})
                exercise(page, url)
                assert page.get_by_role("button", name="Use Canvas 2D").is_visible()
                page.keyboard.press("Enter")
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 5')")
                page.get_by_role("button", name="Use Canvas 2D").click()
                assert page.locator("[data-guppie-fallback-canvas]").is_visible()
                assert page.locator("[data-guppie-canvas]").is_hidden()
                assert "FIRST TO 5" in page.locator("[data-binding=message]").text_content()
                before = page.locator("[data-guppie-fallback-canvas]").screenshot()
                page.keyboard.down("KeyW")
                page.wait_for_timeout(600)
                page.keyboard.up("KeyW")
                assert before != page.locator("[data-guppie-fallback-canvas]").screenshot()
                page.get_by_role("button", name="Use WebGPU").click()
                page.wait_for_function("!document.querySelector('[data-guppie-canvas]').hidden")
                assert "FIRST TO 5" in page.locator("[data-binding=message]").text_content()
                page.get_by_role("button", name="Use gpu3d", exact=True).click()
                page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                assert page.locator("[data-guppie-fps]").text_content().startswith("FPS ")
                assert "FIRST TO 5" in page.locator("[data-binding=message]").text_content()
                page.keyboard.press("Space")
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('PAUSED')")
                background = page.screenshot(clip={"x": 0, "y": 0, "width": 150, "height": 100})
                page.wait_for_timeout(500)
                assert background != page.screenshot(clip={"x": 0, "y": 0, "width": 150, "height": 100})
                page.keyboard.press("Space")
                gpu3d_frame = page.locator("[data-guppie-canvas]").screenshot()
                page.keyboard.down("KeyW")
                page.wait_for_timeout(600)
                page.keyboard.up("KeyW")
                assert gpu3d_frame != page.locator("[data-guppie-canvas]").screenshot()
                page.evaluate("""() => {
                    document.querySelectorAll('[data-guppie-alternate]')[1].click();
                    document.querySelectorAll('[data-guppie-alternate]')[1].click();
                    document.querySelectorAll('[data-guppie-alternate]')[0].click();
                    document.querySelectorAll('[data-guppie-alternate]')[1].click();
                }""")
                page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.get_by_role("button", name="Use WebGPU").click()
                page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu'")
                assert page.locator("[data-guppie-fps]").is_hidden()
                page.get_by_role("button", name="Use ascii").click()
                page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden")
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                assert page.locator("[data-guppie-ascii-canvas]").is_visible()
                assert "FIRST TO 5" in page.locator("[data-binding=message]").text_content()
                before = page.locator("[data-guppie-ascii-canvas]").screenshot()
                page.keyboard.down("KeyW")
                page.wait_for_timeout(500)
                page.keyboard.up("KeyW")
                assert before != page.locator("[data-guppie-ascii-canvas]").screenshot()
                page.get_by_role("button", name="Use WebGPU").click()
                page.wait_for_function("!document.querySelector('[data-guppie-canvas]').hidden")
                assert "FIRST TO 5" in page.locator("[data-binding=message]").text_content()
                for name in ("pixel", "pixel3d"):
                    page.get_by_role("button", name=f"Use {name}", exact=True).click()
                    page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    assert "FIRST TO 5" in page.locator("[data-binding=message]").text_content()
                    before = page.locator("[data-guppie-ascii-canvas]").screenshot()
                    page.keyboard.down("KeyW")
                    page.wait_for_timeout(600)
                    page.keyboard.up("KeyW")
                    assert before != page.locator("[data-guppie-ascii-canvas]").screenshot(), name
                page.get_by_role("button", name="Use WebGPU").click()
                page.wait_for_function("!document.querySelector('[data-guppie-canvas]').hidden")
                page.close()
                page = browser.new_page()
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
                page.get_by_role("button", name="Use ascii").click()
                page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined")
                page.get_by_role("button", name="Use Canvas 2D").click()
                assert page.locator("[data-guppie-fallback-canvas]").is_visible()
                page.get_by_role("button", name="Use ascii").click()
                page.wait_for_function("!document.querySelector('[data-guppie-ascii-canvas]').hidden")
                page.close()
                page = browser.new_page()
                external = []
                page.on("request", lambda request: external.append(request.url) if request.url.startswith(("http:", "https:")) else None)
                page.add_init_script("Object.defineProperty(navigator, 'gpu', {value: undefined})")
                page.goto(ascii_html.as_uri())
                page.get_by_role("button", name="Use gpu3d", exact=True).click()
                page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('requires WebGPU')")
                page.get_by_role("button", name="Use ascii").click()
                page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden")
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.keyboard.press("Enter")
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 7')")
                for name in ("pixel", "pixel3d"):
                    page.get_by_role("button", name=f"Use {name}", exact=True).click()
                    page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    assert "FIRST TO 7" in page.locator("[data-binding=message]").text_content()
                assert "LEFT / RIGHT" in page.locator("[data-guppie-control-hint]").text_content()
                page.keyboard.down("ArrowLeft")
                page.wait_for_timeout(250)
                page.keyboard.up("ArrowLeft")
                assert page.locator("[data-guppie-error]").is_hidden()
                assert not external, external
                page.close()
                page = browser.new_page(viewport={"width": 800, "height": 450})
                external = []
                page.on("request", lambda request: external.append(request.url) if request.url.startswith(("http:", "https:")) else None)
                page.goto(ascii_html.as_uri())
                page.get_by_role("button", name="Use gpu3d", exact=True).click()
                page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.keyboard.press("Enter")
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 7')")
                assert not external, external
                page.close()
                page = browser.new_page()
                page.add_init_script("""(() => {
                    const NativeWorker = window.Worker;
                    window.liveWorkers = 0;
                    window.Worker = class extends NativeWorker {
                        constructor(...args) { super(...args); window.liveWorkers++; this.active = true; }
                        terminate() { if (this.active) { this.active = false; window.liveWorkers--; } return super.terminate(); }
                    };
                })()""")
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
                assert page.evaluate("window.liveWorkers") == 1
                for name in ("pixel", "pixel3d", "ascii"):
                    page.get_by_role("button", name=f"Use {name}", exact=True).click()
                    page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden")
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    assert page.evaluate("window.liveWorkers") == 2
                page.get_by_role("button", name="Use WebGPU").click()
                assert page.evaluate("window.liveWorkers") == 1
                page.close()
                page = browser.new_page()
                page.add_init_script("""(() => {
                    const requestDevice = GPUAdapter.prototype.requestDevice;
                    GPUAdapter.prototype.requestDevice = async function(...args) {
                        window.testDevice = await requestDevice.apply(this, args);
                        return window.testDevice;
                    };
                })()""")
                page.goto(url)
                page.wait_for_function("window.testDevice && document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
                page.evaluate("window.testDevice.destroy()")
                page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('device lost')")
                page.get_by_role("button", name="Use Canvas 2D").click()
                assert page.locator("[data-guppie-fallback-canvas]").is_visible()
                page.close()
                page = browser.new_page()
                page.add_init_script("Object.defineProperty(navigator, 'gpu', {value: {requestAdapter: async () => null}})")
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('could not find a WebGPU adapter')")
                assert page.locator("[data-guppie-error]").is_visible()
                page.close()
                page = browser.new_page()
                page.add_init_script("""(() => {
                    const getContext = HTMLCanvasElement.prototype.getContext;
                    HTMLCanvasElement.prototype.getContext = function(kind, ...args) {
                        return kind === 'webgpu' ? null : getContext.call(this, kind, ...args);
                    };
                })()""")
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('could not create a WebGPU canvas context')")
                assert page.locator("[data-guppie-error]").is_visible()
                page.close()
                page = browser.new_page()
                page.add_init_script("""window.Worker = class {
                    postMessage() { queueMicrotask(() => this.onmessage({data: {type: 'error', message: 'worker failure'}})); }
                    terminate() {}
                };""")
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('worker failure')")
                assert page.locator("[data-guppie-error]").is_visible()
                page.close()
                page = browser.new_page()
                page.add_init_script("Object.defineProperty(navigator, 'gpu', {value: undefined})")
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('requires WebGPU')")
                assert page.locator("[data-guppie-error]").is_visible()
                assert page.locator("[data-guppie-canvas]").is_hidden()
                page.get_by_role("button", name="Use Canvas 2D").click()
                page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
                assert page.locator("[data-guppie-fallback-canvas]").is_visible()
                page.keyboard.press("Enter")
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 7')")
                page.close()
            with server(PONG) as url:
                page = browser.new_page()
                page.goto(url)
                assert page.locator("[data-guppie-switch]").count() == 0
                assert page.locator("[data-guppie-alternate]").count() == 0
                page.close()
            with server(PONG, "--show-web-fallback") as url:
                page = browser.new_page()
                page.goto(url)
                assert page.locator("[data-guppie-switch]").count() == 1
                assert page.locator("[data-guppie-alternate]").count() == 0
                page.close()
            with server(PONG, "--show-alternate-renders") as url:
                page = browser.new_page()
                page.goto(url)
                assert page.locator("[data-guppie-switch]").count() == 0
                assert page.locator("[data-guppie-alternate]").count() == 4
                page.close()
                page = browser.new_page()
                page.add_init_script("""(() => {
                  const NativeWorker = window.Worker;
                  window.Worker = class extends NativeWorker {
                    constructor(...args) {
                      super(...args);
                      this.addEventListener('message', e => {
                        if (e.data.state?.left_y !== undefined) window.matchState = e.data.state;
                      });
                    }
                  };
                })()""")
                page.goto(url)
                page.get_by_role("button", name="Use pixel3d", exact=True).click()
                page.wait_for_function("window.matchState?.status === 'ready'")
                assert page.locator("[data-guppie-control-hint]").is_hidden()
                page.keyboard.press("ArrowRight")
                page.wait_for_function("window.matchState?.difficulty_label === 'CPU: HARD'")
                page.keyboard.press("Enter")
                page.wait_for_function("window.matchState?.status === 'playing' && !document.querySelector('[data-guppie-control-hint]').hidden")
                assert "LEFT / RIGHT" in page.locator("[data-guppie-control-hint]").text_content()
                y = page.evaluate("window.matchState.left_y")
                page.keyboard.down("ArrowLeft")
                page.wait_for_function("(y) => window.matchState.left_y < y - 20", arg=y)
                page.keyboard.up("ArrowLeft")
                y = page.evaluate("window.matchState.left_y")
                page.keyboard.down("ArrowRight")
                page.wait_for_function("(y) => window.matchState.left_y > y + 20", arg=y)
                page.keyboard.press("Space")
                page.wait_for_function("window.matchState?.status === 'paused'")
                page.keyboard.press("Space")
                page.wait_for_function("window.matchState?.status === 'playing'")
                page.wait_for_timeout(150)
                y = page.evaluate("window.matchState.left_y")
                page.wait_for_timeout(150)
                assert page.evaluate("window.matchState.left_y") == y
                page.keyboard.up("ArrowRight")
                page.keyboard.down("ArrowRight")
                page.wait_for_function("(y) => window.matchState.left_y > y + 20", arg=y)
                page.get_by_role("button", name="Use ascii").click()
                page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined")
                page.keyboard.up("ArrowRight")
                assert page.locator("[data-guppie-control-hint]").is_hidden()
                page.wait_for_timeout(150)
                y = page.evaluate("window.matchState.left_y")
                page.wait_for_timeout(150)
                assert page.evaluate("window.matchState.left_y") == y
                page.get_by_role("button", name="Use pixel3d", exact=True).click()
                page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined")
                page.keyboard.down("KeyW")
                page.wait_for_function("(y) => window.matchState.left_y < y - 20", arg=y)
                page.keyboard.up("KeyW")
                page.keyboard.press("KeyR")
                page.wait_for_function("window.matchState?.status === 'ready'")
                assert page.locator("[data-guppie-control-hint]").is_hidden()
                page.keyboard.press("ArrowLeft")
                page.wait_for_function("window.matchState?.difficulty_label === 'CPU: NORMAL'")
                page.close()
            direction_source = fixture(directory, 6)
            logic = direction_source.parent / "pong-logic.rune"
            logic.write_text(logic.read_text().replace(
                "@Action/match/easy\nrun:\n",
                """@Action/match/easy
run:
    left_y = 140
    ball_y = 140
    pickups[0].kind = 1
    pickups[0].x = 700
    pickups[0].y = 140
    pickups[0].lifetime = 600
""",
            ).replace(
                "@Action/match/normal\nrun:\n",
                """@Action/match/normal
run:
    left_y = 400
    ball_y = 400
    pickups[0].y = 400
""",
            ))
            shader = direction_source.parent / "pong-gpu3d-shader.rune"
            shader.write_text(shader.read_text().replace(
                "        for (var side = 0u; side < 2u; side += 1u) {",
                "        color = vec3f(0.0);\n        for (var side = 0u; side < 2u; side += 1u) {",
            ).replace(
                "color = tint * (metal + stripe * 0.6 + core * 0.8) + vec3f(0.45, 0.8, 1.0) * edge * 1.2;",
                "color = select(vec3f(0.0), vec3f(1.0, 0.0, 0.0), left);",
            ).replace(
                "color = tint * (0.5 + light + bands * 1.3 + rim) + vec3f(1.0) * pow(light, 16.0);",
                "color = vec3f(0.0, 0.0, 1.0);",
            ).replace(
                "color = color_for(item.z) * (0.5 + light + facets * 0.75 + rim) + vec3f(1.0) * pow(light, 14.0);",
                "color = vec3f(0.0, 1.0, 0.0);",
            ))
            with server(direction_source, "--show-alternate-renders") as url:
                page = browser.new_page(viewport={"width": 960, "height": 540})
                page.add_init_script("""(() => {
                    const NativeWorker = window.Worker;
                    window.Worker = class extends NativeWorker {
                        constructor(...args) {
                            super(...args);
                            this.addEventListener('message', e => {
                                if (e.data.state?.left_y !== undefined) window.matchState = e.data.state;
                            });
                        }
                    };
                })()""")
                page.goto(url)
                page.get_by_role("button", name="Use gpu3d", exact=True).click()
                page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.keyboard.press("Enter")
                page.wait_for_function("window.matchState?.status === 'playing'")
                page.wait_for_timeout(300)
                initial_y = color_center_y(page, 0)
                y = page.evaluate("window.matchState.left_y")
                page.keyboard.down("KeyW")
                page.wait_for_function("(y) => window.matchState.left_y < y - 70", arg=y)
                page.keyboard.up("KeyW")
                page.wait_for_timeout(300)
                up_y = color_center_y(page, 0)
                assert up_y < initial_y - 10, (initial_y, up_y)
                y = page.evaluate("window.matchState.left_y")
                page.keyboard.down("ArrowDown")
                page.wait_for_function("(y) => window.matchState.left_y > y + 100", arg=y)
                page.keyboard.up("ArrowDown")
                page.wait_for_timeout(300)
                assert color_center_y(page, 0) > up_y + 10
                page.keyboard.press("Space")
                page.wait_for_function("window.matchState?.status === 'paused'")
                page.keyboard.press("Digit1")
                page.wait_for_function("window.matchState?.ball_y === 140 && window.matchState?.pickups[0].y === 140")
                page.wait_for_timeout(300)
                upper = [color_center_y(page, channel) for channel in range(3)]
                page.keyboard.press("Digit2")
                page.wait_for_function("window.matchState?.ball_y === 400 && window.matchState?.pickups[0].y === 400")
                page.wait_for_timeout(300)
                lower = [color_center_y(page, channel) for channel in range(3)]
                assert all(bottom > top + 20 for top, bottom in zip(upper, lower)), (upper, lower)
                page.close()
            goal_source = fixture(directory, 7)
            logic = goal_source.parent / "pong-logic.rune"
            logic.write_text(logic.read_text().replace(
                "@Action/match/easy\nrun:\n",
                "@Action/match/easy\nrun:\n    goal_flash = 1\n    serve_direction = -1\n",
            ).replace(
                "@Action/match/normal\nrun:\n",
                "@Action/match/normal\nrun:\n    goal_flash = 1\n    serve_direction = 1\n",
            ).replace(
                "@Action/match/hard\nrun:\n",
                "@Action/match/hard\nrun:\n    goal_flash = 0\n",
            ))
            shader = goal_source.parent / "pong-gpu3d-shader.rune"
            shader.write_text(shader.read_text().replace("let time = frame.time;", "let time = 0.1;"))
            with server(goal_source, "--show-alternate-renders") as url:
                page = browser.new_page(viewport={"width": 960, "height": 540})
                page.add_init_script("""(() => {
                    const NativeWorker = window.Worker;
                    window.Worker = class extends NativeWorker {
                        constructor(...args) {
                            super(...args);
                            this.addEventListener('message', e => {
                                if (e.data.state?.left_y !== undefined) window.matchState = e.data.state;
                            });
                        }
                    };
                })()""")
                page.goto(url)
                page.get_by_role("button", name="Use gpu3d", exact=True).click()
                page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.keyboard.press("Enter")
                page.wait_for_function("window.matchState?.status === 'playing'")
                page.keyboard.press("Space")
                page.wait_for_function("window.matchState?.status === 'paused'")
                page.keyboard.press("Digit1")
                page.wait_for_function("window.matchState?.goal_flash === 1 && window.matchState?.serve_direction === -1")
                page.wait_for_timeout(300)
                left_goal = tower_brightness(page)
                page.keyboard.press("Digit2")
                page.wait_for_function("window.matchState?.goal_flash === 1 && window.matchState?.serve_direction === 1")
                page.wait_for_timeout(300)
                right_goal = tower_brightness(page)
                page.keyboard.press("Digit3")
                page.wait_for_function("window.matchState?.goal_flash === 0")
                page.wait_for_timeout(300)
                no_goal = tower_brightness(page)
                assert left_goal[0] > right_goal[0] + 30 and left_goal[0] > no_goal[0] + 30, (left_goal, right_goal, no_goal)
                assert right_goal[1] > left_goal[1] + 30 and right_goal[1] > no_goal[1] + 30, (left_goal, right_goal, no_goal)
                page.close()
            page = browser.new_page(viewport={"width": 800, "height": 450})
            exercise(page, html.as_uri())
            assert page.locator("[data-guppie-switch]").count() == 0
            page.close()
            page = browser.new_page(viewport={"width": 800, "height": 450})
            external = []
            page.on("request", lambda request: external.append(request.url) if request.url.startswith(("http:", "https:")) else None)
            page.add_init_script("Object.defineProperty(navigator, 'gpu', {value: undefined})")
            page.goto(fallback_html.as_uri())
            page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('requires WebGPU')")
            page.get_by_role("button", name="Use Canvas 2D").click()
            page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
            assert page.locator("[data-guppie-fallback-canvas]").is_visible()
            assert not external, external
            page.close()
            with server(fixture(directory, 1)) as url:
                page = browser.new_page()
                page.add_init_script("""(() => {
                    window.writes = new Map();
                    const write = GPUQueue.prototype.writeBuffer;
                    GPUQueue.prototype.writeBuffer = function(buffer, offset, data, ...rest) {
                        if (data instanceof Float32Array) {
                            if (!window.writes.has(buffer)) window.writes.set(buffer, {});
                            window.writes.get(buffer)[offset] = Array.from(data);
                        }
                        return write.call(this, buffer, offset, data, ...rest);
                    };
                })()""")
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
                page.keyboard.press("Digit1")
                page.wait_for_function("""() => [...window.writes.values()].some(w =>
                    w[0]?.join(',') === '500,281.25,2,2' && w[16]?.join(',') === '500,281.25,2,2')""")
                page.evaluate("""() => {
                    window.ballBuffer = [...window.writes.values()].find(w =>
                        w[0]?.join(',') === '500,281.25,2,2' && w[16]?.join(',') === '500,281.25,2,2');
                }""")
                page.keyboard.press("KeyR")
                page.wait_for_function("""() =>
                    window.ballBuffer[0]?.join(',') === '0,0,0,0' &&
                    window.ballBuffer[16]?.join(',') === '0,0,0,0'""")
                page.close()
            with server(fixture(directory, 12, 30)) as url:
                page = browser.new_page()
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
                page.keyboard.press("Digit1")
                page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('Invalid Guppie GPU collection balls')")
                assert page.locator("[data-guppie-error]").is_visible()
                page.close()
            visual_source = fixture(directory, 2)
            logic = visual_source.parent / "pong-logic.rune"
            logic.write_text(logic.read_text().replace(
                '@Action/match/easy\nrun:\n',
                '@Action/match/easy\nrun:\n    pickups[0].kind = 7\n    pickups[0].x = 400\n    pickups[0].y = 200\n    result_mode = 1\n',
            ).replace(
                '@Action/match/normal\nrun:\n',
                '@Action/match/normal\nrun:\n    result_mode = -1\n',
            ))
            with server(visual_source, "--show-web-fallback") as url:
                page = browser.new_page()
                page.add_init_script("""(() => {
                    Object.defineProperty(navigator, 'gpu', {value: undefined});
                    window.labels = new Set();
                    window.fills = new Set();
                    const text = CanvasRenderingContext2D.prototype.fillText;
                    const fill = CanvasRenderingContext2D.prototype.fill;
                    CanvasRenderingContext2D.prototype.fillText = function(label, ...args) {
                        window.labels.add(label);
                        return text.call(this, label, ...args);
                    };
                    CanvasRenderingContext2D.prototype.fill = function(...args) {
                        window.fills.add(this.fillStyle);
                        return fill.apply(this, args);
                    };
                })()""")
                page.goto(url)
                page.get_by_role("button", name="Use Canvas 2D").click()
                page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
                page.keyboard.press("Digit1")
                page.wait_for_function("""() => window.labels.has('...') &&
                    [...window.labels].some(label => label.startsWith('FPS ')) &&
                    window.fills.has('#c899ff')""")
                page.keyboard.press("Digit2")
                page.wait_for_function("[...window.fills].some(color => color.startsWith('rgba(7, 16, 43,'))")
                page.close()
            multi_source = fixture(directory, 3)
            content = multi_source.read_text().replace(
                'alternate_render = {"ascii": "./pong-ascii.rune", "gpu3d": "./pong-gpu3d.rune", "pixel": "./pong-pixel.rune", "pixel3d": "./pong-pixel3d.rune"}',
                'alternate_render = {"first": "./pong-ascii.rune", "second": "./pong-ascii.rune"}',
            )
            multi_source.write_text(content)
            with server(multi_source, "--show-alternate-renders") as url:
                page = browser.new_page()
                page.goto(url)
                page.get_by_role("button", name="Use first").click()
                page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined")
                page.keyboard.press("Enter")
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 7')")
                page.get_by_role("button", name="Use second").click()
                assert page.get_by_role("button", name="Use WebGPU").is_visible()
                assert "FIRST TO 7" in page.locator("[data-binding=message]").text_content()
                page.close()
            powers_source = fixture(directory, 5)
            logic = powers_source.parent / "pong-logic.rune"
            logic.write_text(logic.read_text().replace(
                "@Action/match/easy\nrun:\n",
                """@Action/match/easy
run:
    left_burn = 2
    right_freeze = 180
    left_vines = 300
    boost_ticks = 480
    freeze_charge = 1
    spread_active = 1
    result_mode = -1
    collect_x = 420
    collect_y = 150
    collect_flash = 1
    goal_flash = 1
    pickups[0].kind = 5
    pickups[0].x = 350
    pickups[0].y = 250
    pickups[0].lifetime = 600
""",
            ).replace(
                "@Action/match/normal\nrun:\n",
                """@Action/match/normal
run:
    left_burn = 0
    right_freeze = 0
    left_vines = 0
    boost_ticks = 0
    freeze_charge = 0
    spread_active = 0
    result_mode = 0
    collect_flash = 0
    goal_flash = 0
    balls = []
    pickups[0].kind = 0
""",
            ).replace(
                "@Action/match/hard\nrun:\n",
                "@Action/match/hard\nrun:\n    result_mode = 1\n",
            ))
            artwork = powers_source.parent / "pong-pixel3d.rune"
            artwork.write_text(artwork.read_text().replace('"seed":73,', '"seed":73,"speed":0,'))
            with server(powers_source, "--show-alternate-renders") as url:
                for renderer in ("ascii", "pixel"):
                    page = browser.new_page(viewport={"width": 960, "height": 540})
                    page.goto(url)
                    page.get_by_role("button", name=f"Use {renderer}", exact=True).click()
                    page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    page.keyboard.press("Enter")
                    page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 7')")
                    page.keyboard.press("Space")
                    page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('PAUSED')")
                    page.wait_for_timeout(300)
                    before = page.locator("[data-guppie-ascii-canvas]").screenshot()
                    page.wait_for_timeout(300)
                    assert before == page.locator("[data-guppie-ascii-canvas]").screenshot()
                    page.keyboard.press("Digit1")
                    page.wait_for_timeout(300)
                    assert before != page.locator("[data-guppie-ascii-canvas]").screenshot()
                    page.keyboard.press("Digit2")
                    page.wait_for_timeout(300)
                    assert before == page.locator("[data-guppie-ascii-canvas]").screenshot()
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    page.close()
                page = browser.new_page(viewport={"width": 960, "height": 540})
                page.add_init_script("""(() => {
                    window.gpuWrites = [];
                    const write = GPUQueue.prototype.writeBuffer;
                    GPUQueue.prototype.writeBuffer = function(buffer, offset, data, ...rest) {
                        if (data instanceof Float32Array && (data.length === 4 || data.length === 1)) {
                            window.gpuWrites.push({offset, values: Array.from(data)});
                        }
                        return write.call(this, buffer, offset, data, ...rest);
                    };
                })()""")
                page.goto(url)
                page.get_by_role("button", name="Use pixel3d", exact=True).click()
                page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden")
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                assert page.locator("[data-guppie-ascii-canvas]").evaluate("(c) => [c.width, c.height]") == [640, 360]
                page.keyboard.press("Enter")
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 7')")
                page.keyboard.press("Space")
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('PAUSED')")
                page.wait_for_timeout(300)
                before = page.locator("[data-guppie-ascii-canvas]").screenshot()
                page.keyboard.press("Digit1")
                page.wait_for_timeout(300)
                powered = page.locator("[data-guppie-ascii-canvas]").screenshot()
                assert before != powered
                page.keyboard.press("Digit2")
                page.wait_for_timeout(300)
                assert before == page.locator("[data-guppie-ascii-canvas]").screenshot()
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.get_by_role("button", name="Use gpu3d", exact=True).click()
                page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.evaluate("window.gpuWrites = []")
                page.keyboard.press("Digit1")
                page.wait_for_function("""() => window.gpuWrites.some(w => JSON.stringify(w.values) === JSON.stringify([2,0,300,0]))
                    && window.gpuWrites.some(w => JSON.stringify(w.values) === JSON.stringify([0,180,1,-1]))
                    && window.gpuWrites.some(w => w.offset === 96 && w.values[2] === 420 && w.values[3] === 150)
                    && window.gpuWrites.some(w => w.offset === 64 && w.values[3] === 1)
                    && window.gpuWrites.some(w => w.offset === 112 && w.values[0] === 1)
                    && window.gpuWrites.some(w => JSON.stringify(w.values) === JSON.stringify([350,250,5,0]))""", timeout=20000)
                page.evaluate("window.gpuWrites = []")
                page.keyboard.press("Digit2")
                page.wait_for_function("""() => window.gpuWrites.filter(w => JSON.stringify(w.values) === '[0,0,0,0]').length >= 2""")
                page.evaluate("window.gpuWrites = []")
                page.keyboard.press("Digit3")
                page.wait_for_function("""() => window.gpuWrites.some(w => JSON.stringify(w.values) === '[0,0,0,1]')""")
                page.close()
            fault_source = fixture(directory, 4)
            ascii_file = fault_source.parent / "pong-ascii.rune"
            ascii_file.write_text(ascii_file.read_text().replace(
                '{"type":"box","x":0,"y":0,"width":80,"height":27,"color":"cyan"}',
                '{"type":"text","x":0,"y":0,"text":"oops","color":"invalid"}',
            ))
            with server(fault_source, "--show-alternate-renders") as url:
                page = browser.new_page()
                page.goto(url)
                page.get_by_role("button", name="Use ascii").click()
                page.wait_for_function("document.querySelector('[data-guppie-status]').textContent.includes('Invalid ASCII color')")
                assert page.locator("[data-guppie-error]").is_visible()
                page.close()
            browser.close()


if __name__ == "__main__":
    main()
