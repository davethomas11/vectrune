"""Exercise the Rune-Web editor with an independent legend and a real two-layer game."""
from pathlib import Path
import json
import subprocess
import tempfile

from playwright.sync_api import sync_playwright, expect

ROOT = Path(__file__).resolve().parents[2]
STUDIO = ROOT / 'examples/rune-web/tools/sidemap_studio'
VOLT = ROOT / 'examples/games/pixel-3d/neon_circuit/levels/01_volt.rune'


def main():
    with tempfile.TemporaryDirectory() as folder, sync_playwright() as pw:
        html = Path(folder) / 'editor.html'
        html.write_bytes(subprocess.check_output([
            ROOT / 'target/debug/vectrune', STUDIO / 'sidemap_studio.rune', '-o', 'html',
        ]))
        browser = pw.chromium.launch()
        page = browser.new_page(viewport={'width': 1400, 'height': 860})
        page.set_default_timeout(5000)
        errors = []
        page.on('pageerror', lambda error: errors.append(str(error)))
        page.goto(html.as_uri())

        def button(name):
            return page.get_by_role('button', name=name, exact=True)

        def load(path):
            button('Open level or legend').click()
            page.locator('#level-file').set_input_files(path)
            expect(page.locator('#level-file')).to_have_count(0)

        def export():
            with page.expect_download() as result:
                button('Export .rune ↓').click()
            return result.value.path().read_text()

        def drag(start, end, cols=36, rows=18):
            bounds = page.locator('#board').bounding_box()

            def move(cell):
                page.mouse.move(bounds['x'] + bounds['width'] * (cell[0] + 0.5) / cols,
                                bounds['y'] + bounds['height'] * (cell[1] + 0.5) / rows)
            move(start)
            page.mouse.down()
            move(end)
            page.mouse.up()

        expect(page.locator('#layer')).to_contain_text('foundry')
        original_map = export()
        button('Objects & triggers').click()
        page.select_option('#object-key', 'C')
        for name, value in [('x', '10'), ('z', '10')]:
            field = page.locator('#object-' + name)
            field.fill(value)
            field.press('Tab')
        button('Move').click()
        moved = export()
        assert moved != original_map and moved.split('grid:')[1].splitlines()[8][15] == 'C'
        button('↶ Undo').click()
        assert export() == original_map
        button('Platforms').click()
        page.locator('#terrain-seed').fill('123')
        page.locator('#terrain-seed').press('Tab')
        button('Generate').click()
        expect(page.locator('footer')).to_contain_text('seed 123')
        assert export() != original_map
        button('↶ Undo').click()
        assert export() == original_map
        before = page.locator('canvas').evaluate('c=>c.toDataURL()')
        page.locator('[data-symbol="W"]').click()
        drag((0, 1), (10, 1))
        assert '"WWWWWWWWWWW.' in export(), (errors, page.locator('footer').inner_text())
        assert before != page.locator('canvas').evaluate('c=>c.toDataURL()')
        button('↶ Undo').click()
        assert '"WWWWWWWWWWW.' not in export()
        button('↷ Redo').click()
        assert '"WWWWWWWWWWW.' in export()
        load(STUDIO / 'legends/grove.rune')
        expect(page.locator('#layer')).to_contain_text('treehouse')
        page.locator('[data-symbol="m"]').click()
        button('Box').click()
        drag((2, 3), (0, 2))
        grove = export()
        assert grove.count('"mmm___') == 2, grove
        button('Save locally').click()
        load(VOLT)
        expect(page.locator('#layer option')).to_have_count(2)
        assert export() == VOLT.read_text()
        with page.expect_download() as legend_download:
            button('Export legend ↓').click()
        legend = legend_download.value.path().read_text()
        assert legend.startswith('@SideMap/lvl_01_fg') and 'grid:' not in legend
        assert '"nc/boss_volt"' in legend and 'sky_01' not in legend
        page.locator('#scroll-x').focus()
        page.keyboard.press('End')
        expect(page.locator('.stage .sub').first).to_contain_text('144–179')
        button('Pan').click()
        drag((3, 10), (12, 10))
        expect(page.locator('.stage .sub').first).to_contain_text('135–170')
        page.locator('#layer').select_option('1')
        expect(page.locator('[data-symbol="T"]')).to_be_visible()
        page.locator('[data-symbol="T"]').click()
        drag((0, 0), (0, 0))
        edited = export()
        assert edited.split('@SideMap/lvl_01_bg')[0] == VOLT.read_text().split('@SideMap/lvl_01_bg')[0]
        assert edited != VOLT.read_text()
        button('Restore').click()
        assert export() == grove
        button('New map').click()
        page.locator('#new-id').fill('forest_02')
        page.locator('#width').fill('40')
        page.locator('#height').fill('16')
        button('Create').click()
        expect(page.locator('#layer')).to_contain_text('forest_02')
        assert export().count('"' + '_' * 40 + '"') == 16
        button('Source').click()
        assert '@SideMap/forest_02' in page.locator('#source').input_value()
        button('Close').click()
        page.set_viewport_size({'width':390,'height':844})
        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
        # Build against the real game files, then exercise the embedded and portable projects.
        subprocess.run(['python3', STUDIO / 'build.py', STUDIO / 'projects/neon-circuit.rune',
                        '--output', folder], check=True)
        page.set_viewport_size({'width': 1440, 'height': 900})
        page.goto((Path(folder) / 'index.html').as_uri())
        expect(page.locator('#levels option')).to_have_count(12)
        expect(page.locator('footer')).to_contain_text('Neon Circuit')
        canvas = page.locator('[data-pixel3d-view="level"]')
        def snapshot(selector):
            return selector.evaluate('c => c.toDataURL()')
        deck = snapshot(page.locator('[data-symbol="#"] canvas'))
        drone = snapshot(page.locator('[data-symbol="d"] canvas'))
        assert deck != drone and min(len(deck), len(drone)) > 800
        button('Expand').click()
        expect(canvas).to_have_attribute('width', '1280')
        button('Collapse').click()
        for i, level in enumerate(sorted(VOLT.parent.glob('*.rune'))):
            page.select_option('#levels', str(i))
            assert export() == level.read_text(), level
            for j in range(2):
                page.select_option('#layer', str(j))
                expect(page.locator('.asset canvas').first).to_have_attribute('width', '96')
                assert len(snapshot(canvas)) > 2500
        page.select_option('#levels', '0')
        # Count actual canvas writes instead of relying on timing thresholds.
        page.evaluate("""() => {
            window.paints = [];
            const proto = CanvasRenderingContext2D.prototype;
            const put = proto.putImageData;
            proto.putImageData = function(...args) {
                if (this.canvas.dataset.pixel3dView) paints.push(this.canvas.dataset.pixel3dView);
                return put.apply(this, args);
            };
        }""")
        def revisions():
            return page.locator('#tiles > div').evaluate_all(
                'rows => rows.map(row => row.dataset.runeMemo)')
        rows = revisions()
        assert len(rows) == 18 and all(rows)
        button('Erase').click()
        expect(button('Erase')).to_have_class('current')
        button('Paint').click()
        assert page.evaluate('paints') == []
        for key, name in [('e', 'Erase'), ('i', 'Pick'), ('r', 'Box'), ('h', 'Pan'), ('b', 'Paint')]:
            page.keyboard.press(key)
            expect(button(name)).to_have_class('current')
            expect(button(name).locator('kbd')).to_have_text(key.upper())
            expect(button(name).locator('svg path')).to_have_count(1)

        # Cross both buffer boundaries, then release Space before the pointer.
        original = snapshot(canvas)
        page.keyboard.down('Space')
        expect(button('Pan')).to_have_class('current')
        board = page.locator('#board').bounding_box()
        def move_to(x, y, steps=1):
            page.mouse.move(board['x'] + (x + 0.5) * board['width'] / 36,
                            board['y'] + (y + 0.5) * board['height'] / 18, steps=steps)
        move_to(28, 3)
        page.mouse.down()
        move_to(8, 11, 20)
        expect(page.locator('.stage .sub').first).to_contain_text('20–55')
        expect(page.locator('.stage .sub').first).to_contain_text('8–25')
        assert page.evaluate('paints') == []
        page.keyboard.up('Space')
        expect(button('Paint')).to_have_class('current')
        page.mouse.up()
        assert page.evaluate('paints') == ['level']
        assert snapshot(canvas) != original
        assert export() == VOLT.read_text()
        button('Pan').click()
        drag((8, 11), (28, 3))
        expect(page.locator('.stage .sub').first).to_contain_text('0–35')
        assert snapshot(canvas) == original
        assert revisions() == rows
        page.evaluate('paints = []')
        original = snapshot(canvas)
        page.locator('[data-symbol="d"]').click()
        drag((4, 5), (6, 5))
        assert snapshot(canvas) != original
        assert page.evaluate('paints') == ['level']
        assert [i for i, pair in enumerate(zip(rows, revisions())) if pair[0] != pair[1]] == [5]
        expect(page.locator('#strip-5')).to_contain_text('ddd')
        changed = export()
        assert changed != VOLT.read_text()
        page.select_option('#levels', '1')
        page.select_option('#levels', '0')
        assert export() == changed
        button('Save locally').click()
        button('Open project').click()
        with page.expect_download() as project:
            button('Export project').click()
        assert json.loads(project.value.path().read_text())['levels'][0]['source'] == changed
        page.locator('#project-file').set_input_files(Path(folder) / 'neon-circuit.studio.json')
        expect(page.locator('#project-file')).to_have_count(0)
        assert export() == VOLT.read_text()
        button('Restore').click()
        assert export() == changed
        assert not errors, errors
        browser.close()
        print('SideMap Studio browser checks passed')


if __name__ == '__main__':
    main()
