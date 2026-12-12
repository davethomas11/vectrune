"""Verify mobile portrait control layouts never cover gameplay and Monster City never auto-pauses on tap."""
import argparse
from pathlib import Path

from playwright.sync_api import expect, sync_playwright
from teaching_ux import preview

parser = argparse.ArgumentParser()
parser.add_argument("--site-dir", required=True)
args = parser.parse_args()


def assert_non_overlapping(boxes, label):
    for index, (first_name, first) in enumerate(boxes):
        for second_name, second in boxes[index + 1:]:
            overlap_x = min(first["x"] + first["width"], second["x"] + second["width"]) - max(first["x"], second["x"])
            overlap_y = min(first["y"] + first["height"], second["y"] + second["height"]) - max(first["y"], second["y"])
            assert overlap_x <= 0 or overlap_y <= 0, (label, first_name, second_name, first, second)


def check_portrait_dock(page, slug, start_game):
    page.goto(f"{base}/assets/games/{slug}/index.html")
    page.wait_for_function("typeof __RunePixel3D !== 'undefined'")
    start_game(page)
    page.wait_for_function("__RunePixel3D.app.state.status === 'playing'")
    canvas = page.locator("canvas[data-rune-pixel-3d]").bounding_box()
    surface = page.locator(".game-surface").bounding_box()
    buttons = page.locator(".rune-control-touch button:visible")
    count = buttons.count()
    assert count >= 3, (slug, count)
    boxes = []
    for index in range(count):
        button = buttons.nth(index)
        name = button.get_attribute("data-control-touch")
        box = button.bounding_box()
        assert box["width"] >= 44 and box["height"] >= 44, (slug, name, box)
        assert box["y"] >= canvas["y"] + canvas["height"] - 1, (slug, name, box, canvas)
        assert box["y"] + box["height"] <= surface["y"] + surface["height"] + 1, (slug, name, box, surface)
        boxes.append((name, box))
    assert_non_overlapping(boxes, slug)
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth + 1"), slug


with preview(Path(args.site_dir)) as base, sync_playwright() as pw:
    # 1. Monster City on WebKit iPhone 13: controls below canvas, never pauses on tap.
    webkit = pw.webkit.launch()
    ios = webkit.new_context(**pw.devices["iPhone 13"])
    page = ios.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto(f"{base}/assets/games/monster-city/index.html")
    page.wait_for_function("typeof __RunePixel !== 'undefined'")
    page.get_by_role("button", name="Start rampage", exact=True).tap()
    page.wait_for_function("__RunePixel.app.state.status === 'playing'")
    expect(page.locator(".rune-control-touch")).not_to_be_visible()
    canvas = page.locator("canvas[data-rune-pixel]").bounding_box()
    touch_buttons = [
        ("left", page.locator('[data-pixel-input="left"]')),
        ("right", page.locator('[data-pixel-input="right"]')),
        ("defend", page.locator('[data-pixel-input="defend"]')),
        ("special", page.locator('[data-pixel-input="special"]')),
        ("smash", page.locator('[data-pixel-input="smash"]')),
    ]
    boxes = []
    for name, locator in touch_buttons:
        expect(locator).to_be_visible()
        box = locator.bounding_box()
        assert box["height"] >= 44, (name, box)
        assert box["y"] >= canvas["y"] + canvas["height"] - 1, (name, box, canvas)
        boxes.append((name, box))
    assert_non_overlapping(boxes, "monster-city")
    assert page.evaluate("document.documentElement.scrollWidth <= innerWidth + 1")

    # Tapping movement, block, and smash must never pause Monster City on iOS WebKit.
    for selector in ['[data-pixel-input="right"]', '[data-pixel-input="defend"]', '[data-pixel-input="smash"]', '[data-pixel-input="left"]']:
        page.locator(selector).tap()
        page.wait_for_timeout(120)
        assert not page.evaluate("__RunePixel.paused"), f"Monster City paused after tapping {selector}"
    page.locator('[data-pixel-input="right"]').tap()
    page.wait_for_function("__RunePixel.app.state.monster.x > 8")
    assert not page.evaluate("__RunePixel.paused")

    # Explicit pause button still pauses and resumes.
    page.locator("[data-pixel-pause]").tap()
    page.wait_for_function("__RunePixel.paused")
    page.locator("[data-pixel-pause]").tap()
    page.wait_for_function("!__RunePixel.paused")
    assert not errors, errors
    ios.close()
    webkit.close()

    # 2. Pixel-3D games on portrait mobile: touch controls dock cleanly below the canvas.
    chromium = pw.chromium.launch()
    context = chromium.new_context(viewport={"width": 390, "height": 844}, is_mobile=True, has_touch=True)
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))

    check_portrait_dock(page, "dog-walker", lambda p: p.get_by_role("button", name="Start walk").tap())
    check_portrait_dock(page, "skybound-2", lambda p: p.locator('[data-pixel-start]').first.tap())
    check_portrait_dock(page, "vect-breach", lambda p: (p.locator("canvas").tap(), p.locator("canvas").tap()))
    check_portrait_dock(page, "rune-crypt", lambda p: p.locator('[data-pixel-start]').first.tap())
    check_portrait_dock(page, "starfall", lambda p: (
        p.locator(".launch [data-pixel-start]").tap(),
        p.wait_for_function("__RunePixel3D.app.state.status === 'intro'"),
        p.locator('[data-control-touch="skip"]').tap(),
    ))

    assert not errors, errors
    context.close()
    chromium.close()

print("Mobile portrait control layouts and Monster City WebKit touch interaction passed")
