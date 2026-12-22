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
                    page.wait_for_function("document.querySelector('[data-binding=heading][data-text=true]')?.textContent === 'NEON CIRCUIT'")
                    page.keyboard.press("Enter")
                    page.wait_for_function("document.querySelector('[data-binding=detail][data-text=true]')?.textContent.includes('VOLT VIPER')", timeout=20000)
                    page.keyboard.press("Enter")
                    page.wait_for_function("document.querySelector('[data-binding=meter0][data-text=true]')?.textContent.startsWith('AXEL [') || !document.querySelector('[data-guppie-error]').hidden", timeout=30000)
                    assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                    assert page.locator("[data-binding=meter0][data-text=true]").text_content().startswith("AXEL [")
                    page.wait_for_function("localStorage.getItem('rune-pixel-neon-circuit-save-v1') !== null")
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
                page.close()
        browser.close()


if __name__ == "__main__":
    main()
