"""Exercise Guppie touch and gamepad controls against the running game."""
from playwright.sync_api import expect, sync_playwright
from web_output import ROOT, server


PONG = ROOT / "examples/games/guppie/pong/pong.rune"

with server(PONG, "--show-web-fallback", "--show-alternate-renders") as url, sync_playwright() as pw:
    browser = pw.chromium.launch(args=[
        "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
    ])
    context = browser.new_context(has_touch=True, viewport={"width": 1280, "height": 720})
    context.add_init_script("""(() => {
      window.testPad = null;
      Object.defineProperty(navigator, 'getGamepads', {value: () => [window.testPad]});
      const post = Worker.prototype.postMessage;
      Worker.prototype.postMessage = function(...args) {
        if (!this.testListening) {
          this.testListening = true;
          this.addEventListener('message', event => {
            if (event.data?.state?.status) window.testState = event.data.state;
          });
        }
        return post.apply(this, args);
      };
    })();""")
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto(url)
    page.wait_for_function("window.testState?.status === 'ready'", timeout=20000)

    def touch(name, event, pointer):
        page.locator(f'[data-control-touch="{name}"]').dispatch_event(event, {
            "pointerId": pointer, "pointerType": "touch", "bubbles": True,
            "isPrimary": True, "button": 0,
        })

    expect(page.locator('[data-control-touch="start"]')).to_be_visible()
    page.set_viewport_size({"width": 254, "height": 180})
    page.wait_for_timeout(100)
    def check_layout():
        overlap = page.locator('[data-control-touch]').evaluate_all("""buttons => {
          const rects = buttons.filter(button => !button.hidden).map(button => button.getBoundingClientRect());
          const renderers = document.querySelector('[data-guppie-controls]').getBoundingClientRect();
          const intersects = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
          return rects.some((a, i) => intersects(a, renderers) || rects.slice(i + 1).some(b => intersects(a, b)));
        }""")
        assert not overlap, "Touch targets must not overlap on narrow screens"

    check_layout()
    page.set_viewport_size({"width": 1280, "height": 720})
    touch("harder", "pointerdown", 1)
    page.wait_for_function("window.testState.cpu_speed === 3.5")
    touch("shorter", "pointerdown", 2)
    page.wait_for_function("window.testState.match_points === 5")
    touch("start", "pointerdown", 3)
    page.wait_for_function("window.testState.status === 'playing'")
    expect(page.locator('[data-control-touch="up"]')).to_be_visible()
    expect(page.locator('[data-control-touch="harder"]')).to_be_hidden()
    page.set_viewport_size({"width": 254, "height": 180})
    page.wait_for_timeout(100)
    check_layout()
    page.set_viewport_size({"width": 1280, "height": 720})
    initial = page.evaluate("window.testState.left_y")
    touch("up", "pointerdown", 4)
    page.wait_for_function("(y) => window.testState.left_y < y - 10", arg=initial)
    touch("up", "pointerup", 4)
    page.wait_for_timeout(100)
    y = page.evaluate("window.testState.left_y")
    page.wait_for_timeout(150)
    assert abs(page.evaluate("window.testState.left_y") - y) < 1

    direction = -1 if y > 280 else 1
    page.evaluate("""direction => {
      window.testPad = { index: 0, axes: [0, direction], buttons: Array.from({length: 16}, () => ({value: 0})) };
    }""", direction)
    page.wait_for_function("({y, direction}) => direction < 0 ? window.testState.left_y < y - 10 : window.testState.left_y > y + 10", arg={"y": y, "direction": direction})
    page.evaluate("window.dispatchEvent(new Event('blur'))")
    page.wait_for_timeout(200)
    y = page.evaluate("window.testState.left_y")
    page.wait_for_timeout(200)
    assert abs(page.evaluate("window.testState.left_y") - y) < 1
    page.evaluate("window.testPad.axes[1] = 0")
    page.wait_for_timeout(100)
    page.evaluate("window.testPad.axes[1] = 1")
    page.wait_for_function("(y) => window.testState.left_y > y + 10", arg=y)
    page.evaluate("window.testPad.buttons[9].value = 1")
    page.wait_for_function("window.testState.status === 'paused'")
    page.wait_for_timeout(200)
    assert page.evaluate("window.testState.status") == "paused"
    page.evaluate("window.testPad.buttons[9].value = 0")
    page.wait_for_timeout(100)
    page.evaluate("window.testPad.buttons[9].value = 1")
    page.wait_for_function("window.testState.status === 'playing'")
    page.keyboard.down("KeyS")
    page.evaluate("window.testPad = null")
    y = page.evaluate("window.testState.left_y")
    page.wait_for_function("(y) => window.testState.left_y > y + 10", arg=y)
    page.keyboard.up("KeyS")
    page.wait_for_timeout(150)
    y = page.evaluate("window.testState.left_y")
    page.wait_for_timeout(150)
    assert abs(page.evaluate("window.testState.left_y") - y) < 1

    direction = -1 if y > 280 else 1
    page.evaluate("""direction => {
      window.testPad = { index: 0, axes: [0, direction], buttons: Array.from({length: 16}, () => ({value: 0})) };
    }""", direction)
    page.wait_for_function("({y, direction}) => direction < 0 ? window.testState.left_y < y - 10 : window.testState.left_y > y + 10", arg={"y": y, "direction": direction})
    page.get_by_role("button", name="Use pixel3d", exact=True).click()
    page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined", timeout=20000)
    page.wait_for_timeout(200)
    y = page.evaluate("window.testState.left_y")
    page.wait_for_timeout(200)
    assert abs(page.evaluate("window.testState.left_y") - y) < 1
    page.evaluate("window.testPad.axes[1] = 0")
    page.wait_for_timeout(150)
    direction = -1 if y > 280 else 1
    page.evaluate("direction => { window.testPad.axes[0] = direction; }", direction)
    page.wait_for_function("({y, direction}) => direction < 0 ? window.testState.left_y < y - 10 : window.testState.left_y > y + 10", arg={"y": y, "direction": direction})
    page.evaluate("window.testPad = null")
    for name in ("ascii", "pixel", "gpu3d", "Canvas 2D"):
        page.get_by_role("button", name=f"Use {name}", exact=True).click()
        if name == "gpu3d":
            page.wait_for_function("document.querySelector('[data-guppie-canvas]').dataset.renderer === 'gpu3d'", timeout=20000)
        elif name == "Canvas 2D":
            expect(page.locator("[data-guppie-fallback-canvas]")).to_be_visible()
        else:
            page.wait_for_function("document.querySelector('[data-guppie-ascii-canvas]').dataset.tick !== undefined", timeout=20000)
        y = page.evaluate("window.testState.left_y")
        direction = "up" if y > 280 else "down"
        touch(direction, "pointerdown", 10)
        page.wait_for_function("({y, direction}) => direction === 'up' ? window.testState.left_y < y - 10 : window.testState.left_y > y + 10", arg={"y": y, "direction": direction})
        touch(direction, "pointerup", 10)
        assert page.evaluate("window.testState.status") == "playing"
    assert not errors, errors
    context.close()
    browser.close()
