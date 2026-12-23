"""Verify the shared Guppie clock and input core in a browser."""
from pathlib import Path
import subprocess
import tempfile
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
PONG = ROOT / "examples/games/guppie/pong"
with tempfile.TemporaryDirectory(prefix="guppie-lifecycle-") as folder, sync_playwright() as pw:
    logic = (PONG / "pong-state.rune").read_text()
    app = Path(folder) / "pong.rune"
    app.write_text('''@App
type = REST
@Frontend
type = rune-web
page = pong
@Page/pong
logic = match
view:
    p "Pong"
''' + logic + "\n" + (PONG / "pong-logic.rune").read_text())
    html = app.with_suffix(".html")
    html.write_bytes(subprocess.check_output([str(ROOT / "target/debug/vectrune"), str(app), "-o", "html"]))
    browser = pw.chromium.launch()
    page = browser.new_page()
    page.goto(html.as_uri())
    page.add_script_tag(path=str(ROOT / "runtime/guppie/lifecycle.js"))
    result = page.evaluate("""() => {
      const events = [];
      const game = GuppieLifecycle.create({
        tickRate: 60, keys: {KeyW: 'up', ArrowUp: 'up'},
        commands: {Enter: 'start'},
        initialize: () => events.push('init'),
        tick: input => events.push(input.up),
        command: name => events.push(name),
        render: () => {},
      });
      game.start();
      game.keyDown('Enter'); game.keyDown('Enter', true);
      game.keyDown('KeyW'); game.keyDown('ArrowUp'); game.keyUp('KeyW');
      game.advance(0); game.advance(1000 / 60);
      game.suspend(); game.advance(1000); game.advance(1000 + 1000 / 60);
      return events;
    }""")
    assert result == ["init", "start", True, False], result
    result = page.evaluate("""() => {
      const inputs = [];
      const game = GuppieLifecycle.create({
        tickRate: 60, keys: {KeyW:'up'}, commands: {ArrowLeft:'menu'},
        initialize: () => {}, tick: input => inputs.push(input), command: () => {}, render: () => {},
      });
      game.start(); game.keyDown('KeyW');
      game.setControls({KeyW:'up', ArrowLeft:'down'}, {});
      game.advance(0); game.advance(20);
      game.keyDown('ArrowLeft'); game.advance(40);
      game.setControls({KeyW:'up'}, {ArrowLeft:'menu'});
      game.advance(60);
      return inputs;
    }""")
    assert result == [{"up": False, "down": False}, {"up": False, "down": True}, {"up": False, "down": False}], result
    result = page.evaluate("""() => {
      const inputs = [];
      const game = GuppieLifecycle.create({
        tickRate: 60, keys: {KeyW:'up'}, commands: {},
        initialize: () => {}, tick: input => inputs.push(input.up), command: () => {}, render: () => {},
      });
      game.start();
      game.advance(0);
      game.setExternalInputs({up:true}); game.advance(5);
      game.setExternalInputs({up:false}); game.advance(10); game.advance(20);
      game.advance(40);
      game.setExternalInputs({up:true}); game.suspend(); game.advance(50); game.advance(70);
      return inputs;
    }""")
    assert result == [True, False, False], result
    result = page.evaluate("""() => {
      const inputs = [];
      const game = GuppieLifecycle.create({
        tickRate: 60, keys: {ArrowUp:'up'}, commands: {},
        initialize: () => {}, tick: input => inputs.push(input.up), command: () => {}, render: () => {},
      });
      game.start(); game.advance(0);
      game.keyDown('ArrowUp'); game.keyUp('ArrowUp');
      game.advance(20); game.advance(40);
      game.keyDown('ArrowUp'); game.keyUp('ArrowUp'); game.suspend();
      game.advance(50); game.advance(70);
      return inputs;
    }""")
    assert result == [True, False, False], result
    result = page.evaluate("""() => {
      const game = GuppieLifecycle.create({
        tickRate: 60, keys: {KeyS: 'down'}, commands: {Enter: 'start'},
        initialize: () => runeWebApp.invokeAction('initialize', []),
        tick: input => runeWebApp.invokeAction('tick', [input]),
        command: name => runeWebApp.invokeAction(name, []),
        render: () => {},
      });
      game.start(); game.keyDown('Enter'); game.keyDown('KeyS');
      game.advance(0); game.advance(1000 / 60);
      return [runeWebApp.state.status, runeWebApp.state.left_y, runeWebApp.state.serve_ticks];
    }""")
    assert result == ["playing", 289.25, 59], result
    browser.close()
