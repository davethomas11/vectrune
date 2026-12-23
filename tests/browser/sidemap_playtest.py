"""Verify a compiled game consumes unsaved maps inside an isolated playtest."""
import json
from pathlib import Path
import subprocess
import tempfile

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
STUDIO = ROOT / 'examples/rune-web/tools/sidemap_studio'
MANIFEST = STUDIO / 'projects/neon-circuit.rune'


def build(manifest, folder):
    subprocess.run(['python3', STUDIO / 'build.py', manifest, '--output', folder], check=True)
    return (folder / 'index.html').as_uri()


def main():
    with tempfile.TemporaryDirectory() as temp, sync_playwright() as pw:
        folder = Path(temp)
        browser = pw.chromium.launch()
        page = browser.new_page(viewport={'width': 1440, 'height': 900})
        page.set_default_timeout(10000)
        errors = []
        page.on('pageerror', lambda exc: errors.append(str(exc)))
        page.goto(build(MANIFEST, folder))
        status = page.locator('#test-overlay .sub')
        board = page.locator('#board')

        def cell(x, z, rows=18):
            rect = board.bounding_box()
            page.mouse.click(rect['x'] + (x + .5)*rect['width']/36,
                             rect['y'] + (rows - .5 - z)*rect["height"]/rows)

        def playing(stage):
            expect(status).to_have_text('Playing', timeout=15000)
            frame = page.frames[1]
            frame.wait_for_function('() => window.__RunePixel3D?.app.state.status === "playing"')
            assert frame.evaluate('__RunePixel3D.app.state.current_stage') == stage
            assert frame.evaluate('document.activeElement.tagName') == 'CANVAS'
            return frame

        def stop():
            page.keyboard.press('Escape')
            expect(page.locator('#game-frame')).to_have_count(0)

        def export():
            with page.expect_download() as download:
                page.get_by_text('Export .rune ↓', exact=True).click()
            return download.value.path().read_text()

        page.locator('[data-symbol="d"]').click()
        cell(8, 5)
        edited = export()
        before = page.evaluate('JSON.stringify(localStorage)')
        page.keyboard.press('F5')
        game = playing(0)
        assert game.evaluate('__RuneSideMaps.lvl_01_fg.rows[30][8]') == 'd'
        assert game.evaluate('__RunePixel3D.app.state.enemies.some(e => e.home_x === 8.5)')
        assert game.evaluate('__RunePixel3D.app.state.player.x') == 3.5
        assert game.evaluate('__RunePixel3D.config.persistence === undefined')
        assert game.evaluate('()=>{try{localStorage.getItem("a");return false}catch{return true}}')
        page.keyboard.down('d')
        game.wait_for_function('__RunePixel3D.app.state.player.x > 3.6')
        page.keyboard.up('d')
        page.keyboard.press('F7')
        expect(status).to_have_text('Paused')
        assert game.evaluate('__RunePixel3D.paused')
        page.keyboard.press('F7')
        expect(status).to_have_text('Playing')
        page.get_by_text('Pause · F7').click()
        expect(status).to_have_text('Paused')
        page.get_by_text('Resume · F7').click()
        expect(status).to_have_text('Playing')
        page.keyboard.press('F6')
        game.wait_for_function('window.__RunePixel3D?.app.state.player.x === 3.5')
        game = playing(0)
        assert game.evaluate('__RuneSideMaps.lvl_01_fg.rows[30][8]') == 'd'
        stop()
        assert export() == edited
        assert page.evaluate('JSON.stringify(localStorage)') == before

        page.keyboard.press('Shift+F5')
        expect(page.locator('.notice')).to_contain_text('empty cell')
        cell(1, 0)
        expect(page.locator('.notice').last).to_contain_text('empty foreground')
        cell(7, 2)
        game = playing(0)
        assert game.evaluate('__RunePixel3D.app.state.player.x') == 7.5
        page.get_by_text('Stop · Esc').click()
        expect(page.locator('#game-frame')).to_have_count(0)
        assert export() == edited
        page.get_by_text('↶ Undo').click()
        assert export() != edited
        page.select_option('#levels', '1')
        page.select_option('#layer', '1')
        page.locator('[data-symbol="T"]').click()
        cell(1, 4, rows=16)
        page.get_by_text('▶ Play · F5').click()
        game = playing(1)
        assert game.evaluate('__RuneSideMaps.lvl_02_bg.rows.at(-5)[1]') == 'T'
        stop()
        assert page.locator('#layer').input_value() == '1'

        # A reordered single-stage package must use manifest arguments, not its list index.
        manifest = folder / 'subset.rune'
        game = ROOT / 'examples/games/pixel-3d/neon_circuit'
        manifest.write_text(f'''#!RUNE
@SideMapProject
name = "Stage subset"
root = {json.dumps(str(game))}
spawn = "nc/hero_idle"
files = {{
    "assets": ["assets.rune", "return_challenge_models.rune"],
    "levels": ["levels/02_cryo.rune"]
}}

@Playtest
engine = "pixel-3d"
entry = "neon_circuit.rune"
action = "load_stage"
stages = {{
    "02_cryo": {{"args": [1]}}
}}
''')
        page.goto(build(manifest, folder / 'subset'))
        page.get_by_text('▶ Play · F5').click()
        playing(1)
        stop()
        assert not errors, errors
        browser.close()
        print('SideMap playtest checks passed')


if __name__ == '__main__':
    main()
