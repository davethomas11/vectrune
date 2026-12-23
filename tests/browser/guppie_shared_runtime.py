"""Exercise a page-relative shared Guppie export and missing runtime errors."""
from pathlib import Path
import subprocess
import tempfile

from playwright.sync_api import expect, sync_playwright
from teaching_ux import preview
from web_output import ROOT, BINARY


with tempfile.TemporaryDirectory(prefix="guppie-shared-") as folder:
    root = Path(folder)
    page_dir = root / "nested"
    page_dir.mkdir()
    html = subprocess.check_output([
        str(BINARY), str(ROOT / "examples/games/guppie/pong/pong.rune"), "-o", "html",
        "--show-web-fallback", "--show-alternate-renders",
        "--runtime-dir", str(page_dir / "runtime"), "--runtime-url", "runtime/",
    ])
    (page_dir / "index.html").write_bytes(html)
    gallery = subprocess.check_output([
        str(BINARY), str(ROOT / "examples/games/guppie/model_gallery/gallery.rune"), "-o", "html",
        "--runtime-dir", str(page_dir / "runtime"), "--runtime-url", "runtime/",
    ])
    (page_dir / "gallery.html").write_bytes(gallery)
    with preview(root) as base, sync_playwright() as pw:
        browser = pw.chromium.launch(args=[
            "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
        ])
        page = browser.new_page()
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(base + "/nested/index.html")
        page.wait_for_function("document.documentElement.dataset.runeGameState === 'ready' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
        assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
        page.locator("[data-guppie-canvas]").click()
        page.keyboard.press("KeyQ")
        page.wait_for_function("document.querySelector('[data-binding=match_setting]').textContent.includes('5')")
        page.keyboard.press("Enter")
        page.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 5')")
        for name in ("ascii", "pixel", "pixel3d", "gpu3d"):
            page.get_by_role("button", name=f"Use {name}", exact=True).click()
            if name == "gpu3d":
                page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
            else:
                page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
            assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
            assert "FIRST TO 5" in page.locator("[data-binding=message]").text_content()
        assert not errors, errors
        page.close()

        page = browser.new_page()
        page.goto(base + "/nested/gallery.html")
        page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
        assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
        before = page.locator("[data-guppie-canvas]").screenshot()
        page.keyboard.down("ArrowLeft")
        page.wait_for_timeout(1000)
        page.keyboard.up("ArrowLeft")
        assert before != page.locator("[data-guppie-canvas]").screenshot()
        assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
        page.close()

        for asset in ("rune-guppie.", "rune-guppie-worker.", "rune-shared-input."):
            page = browser.new_page()
            page.route(f"**/runtime/{asset}*.js", lambda route: route.abort())
            page.goto(base + "/nested/index.html")
            expect(page.locator("[data-guppie-error]")).to_be_visible(timeout=20000)
            assert page.locator("[data-guppie-status]").text_content()
            page.close()
        browser.close()
