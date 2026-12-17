"""Exercise standalone and inline actions in an exported Rune-Web page."""
from pathlib import Path
import subprocess
import tempfile

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
with tempfile.TemporaryDirectory(prefix="rune-action-sections-") as folder, sync_playwright() as pw:
    browser = pw.chromium.launch()
    source = (ROOT / "examples/beginner/action_sections.rune").read_text()
    for mode in ["compiled", "interpreted"]:
        app = Path(folder) / f"{mode}.rune"
        app.write_text(source if mode == "compiled" else source.replace("@Logic/counter\n", "@Logic/counter\naot = disabled\n"))
        html = app.with_suffix(".html")
        html.write_bytes(subprocess.check_output([str(ROOT / "target/debug/vectrune"), str(app), "-o", "html"]))
        page = browser.new_page()
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        page.goto(html.as_uri())
        page.get_by_role("button", name="Add five").click()
        expect(page.get_by_text("Count: 5")).to_be_visible()
        page.get_by_role("button", name="Reset").click()
        expect(page.get_by_text("Count: 0")).to_be_visible()
        assert not errors, errors
        page.close()
    browser.close()
