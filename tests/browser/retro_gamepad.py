"""Browser checks for gamepad play and bindings in both retro web players, with a simulated gamepad.

Run with: python3 tests/browser/retro_gamepad.py [path/to/vectrune] [--emu]
`--emu` also compiles an NES ROM and plays it on the emulator page, which loads EmulatorJS from
its CDN. Set CHROMIUM to use another browser binary.
"""
import functools
import http.server
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import threading

from playwright.sync_api import sync_playwright

ROOT = pathlib.Path(__file__).resolve().parents[2]
GAME = ROOT / "examples/games/retro/cavern_hop/cavern_hop.rune"

FAKE_PAD = """
window.pad = { id: "Test Pad (STANDARD GAMEPAD)", index: 0, connected: true, mapping: "standard", timestamp: 0,
  axes: [0, 0, 0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })) };
navigator.getGamepads = () => [window.pad, null, null, null];
window.padButton = (i, down) => { pad.buttons[i] = { pressed: down, touched: down, value: down ? 1 : 0 }; };
"""


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def set_pad(page, index, down):
    page.evaluate("([i, down]) => padButton(i, down)", [index, down])
    page.wait_for_timeout(120)


def tap(page, index):
    set_pad(page, index, True)
    set_pad(page, index, False)


def stick(page, x):
    page.evaluate("x => { pad.axes[0] = x; }", x)
    page.wait_for_timeout(120)


def rebind(page, action, index):
    """Open the settings, bind `action` to a gamepad button and close them while it is still held."""
    page.click("#btn-settings")
    page.click(f"[data-rebind-pad='{action}']")
    assert "PRESS A BUTTON" in page.inner_text(f"[data-rebind-pad='{action}']")
    set_pad(page, index, True)
    label = page.inner_text(f"[data-rebind-pad='{action}']")
    page.click("#btn-settings-close")
    page.wait_for_timeout(120)
    return label


def check_preview(page, url):
    page.goto(url)
    keys = lambda: page.evaluate("Object.keys(state.keys).filter(k => state.keys[k]).sort().join()")
    page.evaluate("() => { consolePowerOn = true; cartInserted = true; cartAnimating = false; rebootConsole(); }")
    start_mode = page.evaluate("state.mode")
    tap(page, 9)
    assert (start_mode, page.evaluate("state.mode")) == (0, 1), "Start did not start the game"
    hero = "state.entities.find(e => RETRO_GAME.actors[e.def].behavior === BEHAV_PLATFORMER)"
    before = page.evaluate(f"{hero}.x")
    stick(page, 1)
    assert keys() == "right"
    page.wait_for_timeout(200)
    assert page.evaluate(f"{hero}.x") > before, "the stick did not move the player"
    stick(page, 0)
    set_pad(page, 14, True)
    assert keys() == "left"
    set_pad(page, 14, False)
    assert keys() == ""

    assert rebind(page, "a", 3) == "Y / A"
    assert keys() == "", "the press that set a binding reached the game"
    set_pad(page, 3, False)
    set_pad(page, 3, True)
    assert keys() == "a"
    set_pad(page, 3, False)
    page.reload()
    page.click("#btn-settings")
    assert page.inner_text("[data-rebind-pad='a']") == "Y / A", "the binding was not saved"
    page.click("[data-rebind-pad='b']")
    page.keyboard.press("Escape")
    assert page.inner_text("[data-rebind-pad='b']") == "B"
    page.click("#btn-reset-binds")
    assert page.inner_text("[data-rebind-pad='a']") == "A"
    page.click("[data-rebind='a']")
    page.keyboard.press("KeyJ")
    assert page.inner_text("[data-rebind='a']").startswith("J"), "keyboard bindings broke"


def check_emulator(page, url):
    page.goto(url)
    page.click(".ejs_start_button", timeout=30000)
    page.wait_for_function("window.EJS_emulator && EJS_emulator.started", timeout=40000)
    page.wait_for_timeout(300)
    page.evaluate("""() => {
      window.sent = [];
      const gm = EJS_emulator.gameManager, send = gm.simulateInput.bind(gm);
      gm.simulateInput = (...args) => { sent.push(args.join(":")); send(...args); };
    }""")
    sent = lambda: page.evaluate("sent.splice(0).join(' ')")
    frame = lambda: page.locator("#emu-wrap canvas").first.screenshot()
    title = frame()
    tap(page, 9)
    assert sent() == "0:3:1 0:3:0", "Start must reach the console exactly once"
    page.wait_for_timeout(1500)
    playing = frame()
    assert playing != title, "the game did not react to Start"
    stick(page, 1)
    page.wait_for_timeout(500)
    stick(page, 0)
    assert sent() == "0:7:1 0:7:0"
    assert frame() != playing, "the stick did not move the player"

    assert rebind(page, "pad8", 3) == "Y / A"
    set_pad(page, 3, False)
    assert sent() == "", "the press that set a binding reached the game"
    tap(page, 3)
    assert sent() == "0:8:1 0:8:0"
    page.keyboard.down("Space")
    tap(page, 0)
    assert sent() == "0:8:1 0:8:1 0:8:1", "letting go of the pad must not release a held key"
    page.keyboard.up("Space")
    assert sent() == "0:8:0"
    page.reload()
    page.click("#btn-settings")
    assert page.inner_text("[data-rebind-pad='pad8']") == "Y / A", "the binding was not saved"


def main():
    args = [a for a in sys.argv[1:] if a != "--emu"]
    vectrune = os.path.abspath(args[0]) if args else str(ROOT / "target/debug/vectrune")
    with tempfile.TemporaryDirectory() as tmp:
        out = pathlib.Path(tmp)
        (out / "preview.html").write_bytes(subprocess.run([vectrune, GAME, "-o", "html"], check=True, capture_output=True).stdout)
        if "--emu" in sys.argv:
            # The page is written next to the game's source, so build from a copy.
            shutil.copytree(GAME.parent, out / "game")
            subprocess.run([vectrune, "retro", "build", out / "game" / GAME.name, "--chipset", "nes", "-o", "web-emu"], check=True, capture_output=True)
        handler = functools.partial(QuietHandler, directory=tmp)
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{server.server_port}/"
        with sync_playwright() as p:
            browser = p.chromium.launch(executable_path=os.environ.get("CHROMIUM"))
            pages = [("preview", check_preview, "preview.html")]
            if "--emu" in sys.argv:
                pages.append(("emulator", check_emulator, "game/" + GAME.stem + ".emu.html"))
            for name, check, file in pages:
                page = browser.new_page()
                errors = []
                # EmulatorJS asks to keep the screen awake, which headless browsers refuse.
                page.on("pageerror", lambda e: "WakeLock" in str(e) or errors.append(str(e)))
                page.add_init_script(FAKE_PAD)
                check(page, base + file)
                assert not errors, errors
                print(f"{name}: ok")
                page.context.close()
            browser.close()


if __name__ == "__main__":
    main()
