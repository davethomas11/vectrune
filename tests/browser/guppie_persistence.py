"""Verify Guppie browser saves against the same scene binding as native."""
import json
from pathlib import Path
import shutil
import tempfile

from playwright.sync_api import sync_playwright
from web_output import ROOT, server


def main():
    with tempfile.TemporaryDirectory(prefix="guppie-persistence-") as directory:
        target = Path(directory)
        for path in (ROOT / "examples/games/guppie/pong").glob("*.rune"):
            shutil.copyfile(path, target / path.name)
        source = target / "pong.rune"
        source.write_text(
            source.read_text()
            .replace("@App\n", "@System\nstorage = disk\nfile_type = json\nfolder = %user_folder%/.example\n\n@App\n")
            .replace("ui = scoreboard", 'ui = scoreboard\npersistence = {"key":"guppie-test","state":"progress"}')
        )
        state = target / "pong-state.rune"
        state.write_text(state.read_text().replace(
            "state:\n", 'state:\n    progress = {"won":false,"flags":{"first":false}}\n', 1
        ))
        logic = target / "pong-logic.rune"
        logic.write_text(
            logic.read_text()
            .replace("    call reset\n", '    call reset\n    message = progress.won ? "RESTORED" : "NEW"\n', 1)
            .replace("@Action/match/easy\nrun:\n", '@Action/match/easy\nrun:\n    progress.won = true\n    progress.flags["first"] = true\n', 1)
        )
        with sync_playwright() as pw:
            browser = pw.chromium.launch(args=[
                "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
            ])
            with server(source) as url:
                page = browser.new_page()
                page.goto(url)
                page.wait_for_function("document.documentElement.dataset.runeGameState === 'ready'")
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent === 'NEW'")
                page.keyboard.press("Digit1")
                page.wait_for_function("JSON.parse(localStorage.getItem('rune-pixel-guppie-test')).data.won === true")
                saved = page.evaluate("localStorage.getItem('rune-pixel-guppie-test')")
                assert json.loads(saved)["data"] == {"won": True, "flags": {"first": True}}
                page.reload()
                page.wait_for_function("document.documentElement.dataset.runeGameState === 'ready'")
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.wait_for_function("document.querySelector('[data-binding=message]').textContent === 'RESTORED'")
                page.evaluate("localStorage.setItem('rune-pixel-guppie-test', '{bad')")
                page.reload()
                page.wait_for_function("document.documentElement.dataset.runeGameState === 'ready'")
                assert page.locator("[data-guppie-error]").is_visible()
                assert "Invalid Guppie save JSON" in page.locator("[data-guppie-status]").text_content()
                assert page.evaluate("localStorage.getItem('rune-pixel-guppie-test')") == "{bad"
                invalid = json.dumps({"version": 1, "data": {"won": True, "flags": {"first": "bad"}}})
                page.evaluate("(value) => localStorage.setItem('rune-pixel-guppie-test', value)", invalid)
                page.reload()
                page.wait_for_function("document.documentElement.dataset.runeGameState === 'ready'")
                assert page.locator("[data-guppie-error]").is_visible()
                assert "Invalid Guppie state progress.flags" in page.locator("[data-guppie-status]").text_content()
                assert page.evaluate("localStorage.getItem('rune-pixel-guppie-test')") == invalid
                page.evaluate("localStorage.removeItem('rune-pixel-guppie-test')")
                page.add_init_script("Storage.prototype.setItem = function() { throw new Error('storage denied'); }")
                page.reload()
                page.wait_for_function("document.documentElement.dataset.runeGameState === 'ready'")
                assert page.locator("[data-guppie-error]").is_visible()
                assert "storage denied" in page.locator("[data-guppie-status]").text_content()
                page.close()
            browser.close()


if __name__ == "__main__":
    main()
