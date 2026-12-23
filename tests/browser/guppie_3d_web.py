"""Exercise native Guppie 3D scenes through the browser WebGPU host."""
import base64
from playwright.sync_api import sync_playwright
from web_output import ROOT, server


def main():
    with sync_playwright() as pw:
        browser = pw.chromium.launch(args=[
            "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
        ])
        for source in [
            ROOT / "examples/games/guppie/model_gallery/gallery.rune",
            ROOT / "examples/games/guppie/neon_circuit/neon_circuit.rune",
        ]:
            with server(source, startup_attempts=1200) as url:
                page = browser.new_page(viewport={"width": 960, "height": 540})
                page.set_default_timeout(180000)
                page.add_init_script("""(() => {
                    const OriginalWorker = window.Worker;
                    window.Worker = class extends OriginalWorker {
                        constructor(...args) {
                            super(...args);
                            this.addEventListener('message', event => {
                                if (event.data.state) window.__guppieTestState = event.data.state;
                            });
                        }
                    };
                })()""")
                page.goto(url)
                page.wait_for_function(
                    "document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu' || !document.querySelector('[data-guppie-error]').hidden",
                    timeout=60000,
                )
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                before = page.locator("[data-guppie-canvas]").screenshot()
                colors = page.evaluate("""async data => {
                    const image = new Image();
                    image.src = `data:image/png;base64,${data}`;
                    await image.decode();
                    const canvas = document.createElement('canvas');
                    canvas.width = image.width; canvas.height = image.height;
                    const ctx = canvas.getContext('2d');
                    ctx.drawImage(image, 0, 0);
                    const pixels = ctx.getImageData(0, 0, image.width, image.height).data;
                    const colors = new Set();
                    for (let i = 0; i < pixels.length; i += 16) {
                        colors.add(`${pixels[i]},${pixels[i + 1]},${pixels[i + 2]}`);
                    }
                    return colors.size;
                }""", base64.b64encode(before).decode("ascii"))
                assert colors > 10, f"3D canvas is blank or uniform: {colors} colors"
                if "neon_circuit" in str(source):
                    canvas = page.locator("[data-guppie-canvas]")
                    original_size = canvas.evaluate("(el) => [el.width, el.height]")
                    canvas.evaluate("(el) => { el.style.width = '400px'; el.style.height = '300px'; }")
                    page.wait_for_function(
                        "(size) => { const el = document.querySelector('[data-guppie-canvas]'); return el.width !== size[0] || el.height !== size[1]; }",
                        arg=original_size, timeout=60000,
                    )
                    resized = canvas.screenshot()
                    assert len(resized) > 1000, "resized WebGPU canvas should still render the scene"
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    canvas.evaluate("(el) => { el.style.width = ''; el.style.height = ''; }")
                    page.wait_for_function(
                        "(size) => { const el = document.querySelector('[data-guppie-canvas]'); return el.width === size[0] && el.height === size[1]; }",
                        arg=original_size, timeout=60000,
                    )
                    page.wait_for_function("document.querySelector('[data-binding=heading][data-text=true]')?.textContent === 'NEON CIRCUIT'")
                    page.wait_for_function("window.__guppieTestState?.avatar?.model === 'nc_gpu/hero_victory'", timeout=60000)
                    page.keyboard.press("Enter")
                    page.wait_for_function("document.querySelector('[data-binding=detail][data-text=true]')?.textContent.includes('VOLT VIPER')", timeout=20000)
                    page.keyboard.press("Enter")
                    page.wait_for_function("document.querySelector('[data-binding=meter0][data-text=true]')?.textContent.startsWith('HEALTH   ') || !document.querySelector('[data-guppie-error]').hidden", timeout=30000)
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    assert page.locator("[data-binding=meter0][data-text=true]").text_content().startswith("HEALTH   ")
                    page.wait_for_function("localStorage.getItem('rune-pixel-neon-circuit-save-v1') !== null")
                    page.wait_for_function("window.__guppieTestState?.status === 'playing' || !document.querySelector('[data-guppie-error]').hidden")
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    assert page.evaluate("window.__guppieTestState.avatar.model") != "nc_gpu/hero_victory"
                    page.keyboard.press("KeyP")
                    page.wait_for_function("document.querySelector('[data-binding=pause_title][data-text=true]')?.textContent.startsWith('SYSTEM PAUSED')")
                    ticks = page.evaluate("window.__guppieTestState.ticks")
                    page.wait_for_timeout(500)
                    assert page.evaluate("window.__guppieTestState.ticks") == ticks, "game simulation advanced while paused"
                    page.keyboard.down("ArrowDown")
                    page.wait_for_function("document.querySelector('[data-binding=pause_choice1][data-text=true]')?.textContent.startsWith('>')")
                    page.keyboard.up("ArrowDown")
                    page.keyboard.press("KeyP")
                    page.wait_for_function("!document.querySelector('[data-binding=pause_title][data-text=true]')?.textContent")
                    page.wait_for_function("(ticks) => window.__guppieTestState.ticks > ticks", arg=ticks)
                    page.keyboard.press("Escape")
                    page.wait_for_function("document.querySelector('[data-binding=pause_title][data-text=true]')?.textContent.startsWith('SYSTEM PAUSED')")
                    page.keyboard.press("Enter")
                    page.wait_for_function("!document.querySelector('[data-binding=pause_title][data-text=true]')?.textContent")
                    page.keyboard.press("Escape")
                    page.wait_for_function("document.querySelector('[data-binding=pause_title][data-text=true]')?.textContent.startsWith('SYSTEM PAUSED')")
                    for index in (1, 2):
                        page.keyboard.down("ArrowDown")
                        page.wait_for_function("(index) => window.__guppieTestState.pause_selected === index", arg=index, timeout=30000)
                        page.keyboard.up("ArrowDown")
                        page.wait_for_function("window.__guppieTestState.guppie_pause_held === false", timeout=30000)
                    page.wait_for_function("document.querySelector('[data-binding=pause_choice2][data-text=true]')?.textContent.startsWith('>')")
                    page.keyboard.press("Enter")
                    page.wait_for_function("window.__guppieTestState?.status === 'select'")
                    assert not page.evaluate("window.__guppieTestState.guppie_paused")
                else:
                    page.keyboard.down("ArrowLeft")
                    page.wait_for_timeout(1000)
                    page.keyboard.up("ArrowLeft")
                after = page.locator("[data-guppie-canvas]").screenshot()
                assert before != after, "3D rendering should respond to gameplay or camera input"
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                if "neon_circuit" in str(source):
                    page.evaluate("""() => {
                        const key = 'rune-pixel-neon-circuit-save-v1';
                        const save = JSON.parse(localStorage.getItem(key));
                        save.data.weapons.volt = true;
                        localStorage.setItem(key, JSON.stringify(save));
                    }""")
                    page.reload()
                    page.wait_for_function("document.querySelector('[data-binding=heading][data-text=true]')?.textContent === 'NEON CIRCUIT' || !document.querySelector('[data-guppie-error]').hidden", timeout=60000)
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    assert page.evaluate("JSON.parse(localStorage.getItem('rune-pixel-neon-circuit-save-v1')).data.weapons.volt")
                    page.wait_for_function("document.querySelector('[data-binding=choice1][data-text=true]')?.textContent === 'NEW GAME'")
                    page.wait_for_function("window.__guppieTestState?.status === 'title' && window.__guppieTestState.guppie_menu_held === false")
                    page.keyboard.down("ArrowDown")
                    page.wait_for_function("window.__guppieTestState?.title_selected === 1")
                    page.keyboard.up("ArrowDown")
                    page.wait_for_function("window.__guppieTestState?.guppie_menu_held === false")
                    page.keyboard.press("Enter")
                    page.wait_for_function("window.__guppieTestState?.title_confirm === true")
                    page.keyboard.down("ArrowDown")
                    page.wait_for_function("window.__guppieTestState?.title_selected === 1")
                    page.keyboard.up("ArrowDown")
                    page.wait_for_function("window.__guppieTestState?.guppie_menu_held === false")
                    page.keyboard.down("ArrowUp")
                    page.wait_for_function("window.__guppieTestState?.title_selected === 0")
                    page.keyboard.up("ArrowUp")
                    page.wait_for_function("window.__guppieTestState?.guppie_menu_held === false")
                    page.keyboard.press("ArrowRight")
                    page.wait_for_function("window.__guppieTestState?.title_selected === 1")
                    page.wait_for_function("window.__guppieTestState?.guppie_menu_held === false")
                    page.keyboard.press("ArrowLeft")
                    page.wait_for_function("window.__guppieTestState?.title_selected === 0")
                    page.keyboard.press("Escape")
                    page.wait_for_function("window.__guppieTestState?.title_confirm === false")
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.close()
        browser.close()


if __name__ == "__main__":
    main()
