"""Verify the localized Pong showcase and its published renderer switches."""
import argparse
from pathlib import Path

from playwright.sync_api import expect, sync_playwright
from site_menu import menu_link
from teaching_ux import preview


parser = argparse.ArgumentParser()
parser.add_argument("--site-dir", required=True)
parser.add_argument("--base-path", default="/")
args = parser.parse_args()
prefix = "/" + args.base_path.strip("/") + "/" if args.base_path.strip("/") else "/"
game_path = prefix + "assets/games/guppie-pong/index.html"
source_dir = Path(__file__).resolve().parents[2] / "examples/games/guppie/pong"
sources = {path.name: path.read_text() for path in source_dir.glob("*.rune")
           if not path.name.endswith(".test.rune")}

with preview(Path(args.site_dir), prefix=prefix) as base, sync_playwright() as pw:
    browser = pw.chromium.launch(args=[
        "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
    ])
    broken = browser.new_page()
    broken.route("**/runtime/rune-guppie.*.js", lambda route: route.abort())
    broken.goto(base + "/guppie-pong/")
    expect(broken.locator(".web-example")).to_have_attribute("data-load-state", "ready", timeout=20000)
    broken_frame = broken.locator(".example-preview").element_handle().content_frame()
    expect(broken_frame.locator("[data-guppie-error]")).to_be_visible()
    assert broken_frame.locator("[data-guppie-status]").text_content()
    broken.close()
    mobile = browser.new_page(viewport={"width": 320, "height": 750}, has_touch=True)
    mobile.goto(base + "/guppie-pong/")
    mobile.locator(".example-preview").scroll_into_view_if_needed()
    mobile_frame = mobile.locator(".example-preview").element_handle().content_frame()
    mobile_frame.wait_for_function("document.documentElement.dataset.runeGameState === 'ready'", timeout=20000)
    for name in ("shorter", "start"):
        button = mobile_frame.locator(f'[data-control-touch="{name}"]')
        expect(button).to_be_visible()
        button.scroll_into_view_if_needed()
        bounds = button.bounding_box()
        mobile.touchscreen.tap(bounds["x"] + bounds["width"] / 2, bounds["y"] + bounds["height"] / 2)
    expect(mobile_frame.locator("[data-binding=message]")).to_contain_text("FIRST TO 5")
    mobile.close()
    page = browser.new_page(viewport={"width": 1280, "height": 900}, reduced_motion="reduce")
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    for locale, source_label, introduction, play_label in [
        ("", "Source code", "Introducing Guppie", "Play Guppie Pong"),
        ("es/", "Código fuente", "Presentamos Guppie", "Jugar a Guppie Pong"),
        ("fr/", "Code source", "Voici Guppie", "Jouer à Guppie Pong"),
    ]:
        page.goto(f"{base}/{locale}guppie-pong/")
        expect(page.locator("h1")).to_have_text("Guppie Pong")
        assert "%i18n." not in page.locator("body").inner_text()
        assert "Guppie Pong" in page.title()
        assert page.locator('meta[name="description"]').get_attribute("content")
        iframe = page.locator(".example-preview")
        expect(iframe).to_have_attribute("src", game_path)
        intro = page.locator(".guppie-introduction")
        expect(intro.locator("h2")).to_have_text(introduction)
        expect(intro).to_contain_text("Graphics Unit Processing PIE")
        expect(intro).to_contain_text("Game Unified Pew PewIe Engine")
        for link in page.locator("main a").all():
            assert link.evaluate("(el) => getComputedStyle(el).textDecorationLine !== 'none' || el.classList.contains('secondary-cta')"), link.get_attribute("href")
        assert page.locator(".web-example").evaluate(
            "(game) => Boolean(game.compareDocumentPosition(document.querySelector('.guppie-introduction')) & Node.DOCUMENT_POSITION_FOLLOWING)"
        )
        icon = intro.locator("img")
        expect(icon).to_have_attribute("src", prefix + "assets/guppie-pie.svg")
        icon.evaluate("(img) => img.decode()")
        assert icon.evaluate("(img) => img.naturalWidth > 0")
        locale_prefix = prefix + locale
        expect(intro.locator("a")).to_have_attribute("href", locale_prefix + "game-engines/guppie/")
        assert page.locator(f'a[href="{game_path}"]').count() >= 1
        frame = iframe.element_handle().content_frame()
        frame.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
        assert frame.locator("[data-guppie-error]").is_hidden()
        for name in ("Canvas 2D", "ascii", "gpu3d", "pixel", "pixel3d"):
            expect(frame.get_by_role("button", name=f"Use {name}", exact=True)).to_be_visible()
        page.get_by_role("tab", name=source_label, exact=True).click()
        files = page.locator(".source-file")
        assert set(files.locator("summary").all_text_contents()) == set(sources)
        for index in range(files.count()):
            file = files.nth(index)
            name = file.locator("summary").text_content()
            assert file.locator("code").text_content() == sources[name], name
        files.first.evaluate("(file) => { file.open = true; }")
        expect(files.first.locator("code")).to_be_visible()
        intro.locator("a").click()
        expect(page.locator("main")).to_have_attribute("data-route", "game-engines/guppie")
        expect(page.locator("main h1")).to_have_text("Guppie")
        assert "%i18n." not in page.locator("main").inner_text()
        assert "Guppie" in page.title()
        expect(page.locator("main")).to_contain_text("VectorMetal")
        expect(page.locator("main")).to_contain_text("--show-alternate-renders")
        expect(page.locator("main")).to_contain_text("vectrune build")
        expect(page.locator(f'main a[href="{locale_prefix}guppie-pong/"]')).to_have_count(1)
        assert page.locator(f'header a[href="{locale_prefix}game-engines/guppie"]').count() >= 1
        expect(page.locator(f'main a[href="{locale_prefix}experimental/#vectormetal"]')).to_have_count(1)
        page.goto(f"{base}/{locale}experimental/")
        metal_link = page.locator(f'#vectormetal a[href="{locale_prefix}game-engines/guppie/"]')
        expect(metal_link).to_have_count(1)
        metal_link.click()
        expect(page.locator("main")).to_have_attribute("data-route", "game-engines/guppie")
        page.goto(f"{base}/{locale}game-engines/")
        expect(page.locator(f'#guppie a[href="{locale_prefix}game-engines/guppie/"]')).to_have_count(1)
        page.goto(f"{base}/{locale}")
        tile = page.locator('.home-showcase .showcase-tile[href$="guppie-pong"]')
        expect(tile).to_have_attribute("href", locale_prefix + "guppie-pong")
        expect(tile).to_contain_text(play_label)

    page.goto(base + "/guppie-pong/")
    frame = page.locator(".example-preview").element_handle().content_frame()
    frame.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
    frame.locator("[data-guppie-canvas]").click()
    page.keyboard.press("KeyQ")
    frame.wait_for_function("document.querySelector('[data-binding=match_setting]').textContent.includes('5')")
    page.keyboard.press("Enter")
    frame.wait_for_function("document.querySelector('[data-binding=message]').textContent.includes('FIRST TO 5')")
    for name in ("ascii", "pixel", "pixel3d", "gpu3d"):
        frame.get_by_role("button", name=f"Use {name}", exact=True).click()
        if name == "gpu3d":
            frame.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d' || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
        else:
            frame.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined || !document.querySelector('[data-guppie-error]').hidden", timeout=20000)
        assert frame.locator("[data-guppie-error]").is_hidden(), frame.locator("[data-guppie-status]").text_content()
        assert "FIRST TO 5" in frame.locator("[data-binding=message]").text_content()
    frame.get_by_role("button", name="Use Canvas 2D", exact=True).click()
    expect(frame.locator("[data-guppie-fallback-canvas]")).to_be_visible()
    assert "FIRST TO 5" in frame.locator("[data-binding=message]").text_content()

    for width in (320, 1280):
        page.set_viewport_size({"width": width, "height": 900})
        page.goto(base + "/")
        tile = page.locator('.home-showcase .showcase-tile[href$="guppie-pong"]')
        expect(tile).to_have_count(1)
        tile.scroll_into_view_if_needed()
        assert tile.locator("img").evaluate("(img) => img.decode().then(() => img.naturalWidth > 0)")
        expect(page.locator('.home-showcase .showcase-tile[href$="marble-run"]')).to_have_count(0)
        menu_link(page, 'a.nav-link[href$="guppie-pong"]').click()
        expect(page.locator("h1")).to_have_text("Guppie Pong")
        expect(page.locator(".guppie-introduction")).to_be_visible()
        assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
    page.goto(base + "/assets/games/guppie-pong/index.html")
    page.wait_for_function("document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'GUPPIE PONG'")
    assert page.locator('link[rel="license"]').get_attribute("href") == "../license.txt"
    assert not errors, errors

    unavailable = browser.new_page()
    unavailable.add_init_script("Object.defineProperty(navigator, 'gpu', {value: undefined})")
    unavailable.goto(base + "/assets/games/guppie-pong/index.html")
    unavailable.wait_for_function("!document.querySelector('[data-guppie-error]').hidden")
    unavailable.get_by_role("button", name="Use Canvas 2D").click()
    expect(unavailable.locator("[data-guppie-fallback-canvas]")).to_be_visible()
    expect(unavailable.locator("[data-guppie-error]")).to_be_hidden()
    unavailable.close()
    browser.close()
