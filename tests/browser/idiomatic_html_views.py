"""Exercise the named-view examples in Chromium.

Run after building the CLI: python3 tests/browser/idiomatic_html_views.py
"""
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import tempfile
from threading import Thread

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
EXAMPLES = ROOT / "examples/rune-web/view"


class QuietHandler(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def main(binary):
    with tempfile.TemporaryDirectory(prefix="vectrune-named-view-") as directory:
        output = Path(directory)
        for source in sorted(EXAMPLES.glob("*.rune")):
            result = subprocess.run(
                [str(binary), str(source), "-o", "html"],
                check=True, capture_output=True, text=True,
            )
            (output / (source.stem + ".html")).write_text(result.stdout, encoding="utf-8")

        evening = output / "evening.rune"
        shared = (EXAMPLES / "idiomatic_html_shared_view.rune").read_text(encoding="utf-8")
        evening.write_text(shared.replace("page = morning", "page = evening", 1), encoding="utf-8")
        result = subprocess.run(
            [str(binary), str(evening), "-o", "html"],
            check=True, capture_output=True, text=True,
        )
        (output / "evening.html").write_text(result.stdout, encoding="utf-8")

        server = ThreadingHTTPServer(("127.0.0.1", 0), partial(QuietHandler, directory=directory))
        Thread(target=server.serve_forever, daemon=True).start()
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                page = browser.new_page()
                errors = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                base = f"http://127.0.0.1:{server.server_port}/"

                page.goto(base + "view.html")
                expect(page.locator("article h2")).to_have_text(["Simple views", "Reusable components"])
                page.goto(base + "idiomatic_html_components.html")
                expect(page.locator("article h2")).to_have_text(["First Rune app", "Interface studio"])
                page.goto(base + "idiomatic_html_loop.html")
                expect(page.locator("li")).to_have_text(["Water", "Map", "Snacks"])
                page.goto(base + "idiomatic_html_shared_view.html")
                expect(page.locator("h1")).to_have_text("Good morning")
                page.goto(base + "evening.html")
                expect(page.locator("h1")).to_have_text("Good evening")
                page.goto(base + "idiomatic_html_import.html")
                expect(page.locator("h1")).to_have_text("Hello Rune")
                page.goto(base + "idiomatic_html_braces.html")
                expect(page.locator("main.cards")).to_have_attribute("data-section", "examples")
                expect(page.locator("article p")).to_have_text(["Simple", "Reusable"])
                expect(page.locator("article[data-kind=card]")).to_have_count(2)
                page.goto(base + "idiomatic_html_paths.html")
                expect(page.locator("section > p").first).to_have_text("Hello Rune!")
                expect(page.locator("section > p strong").first).to_have_text("Rune")
                expect(page.locator("section li")).to_have_text(["First", "Second"])
                expect(page.locator("section > p").last).to_have_text("Before the end.")
                page.goto(base + "idiomatic_html_path_actions.html")
                expect(page.locator("button")).to_have_text(["First", "Second"])
                expect(page.locator("button").first).to_have_attribute("data-kind", "choice")
                page.get_by_role("button", name="Second").click()
                expect(page.locator("section p")).to_have_text("Selected: Second")
                page.goto(base + "idiomatic_html_actions.html")
                expect(page.locator("p")).to_have_text("Count: 0")
                page.get_by_role("button", name="Add one").click()
                expect(page.locator("p")).to_have_text("Count: 1")
                assert not errors, errors
                browser.close()
        finally:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/vectrune")
    main(parser.parse_args().binary.resolve())
