"""Exercise the hosted editor, including shared resources under a site prefix."""
from functools import partial
from hashlib import sha256
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import json
import re
import sys
import tempfile
import threading

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'teaching_website'))
from build_site import build_site


class Handler(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def end_headers(self):
        if re.search(r'\.[a-f0-9]{64}\.', self.path):
            self.send_header('Cache-Control', 'public, max-age=31536000, immutable')
        super().end_headers()


def verify(site):
    assets = site / 'assets'
    tool = assets / 'tools/sidemap-studio/index.html'
    game = assets / 'games/neon-circuit/index.html'
    shell = re.search(r'data-src="/guide/(assets/games/neon-circuit/session\.[a-f0-9]+\.html)"', tool.read_text())
    session = site / shell.group(1)
    pattern = r'src="(/guide/assets/runtime/[^"]+\.js)"'
    shared = set(re.findall(pattern, game.read_text()))
    assert len(shared) == 4 and shared == set(re.findall(pattern, session.read_text()))
    assert len(shared.intersection(re.findall(pattern, tool.read_text()))) == 1
    assert 'nc/enemy_drone' not in tool.read_text()
    for url in shared:
        script = site / url.removeprefix('/guide/')
        assert sha256(script.read_bytes()).hexdigest() in script.name
    for locale, label in [('', 'Paint platforms'), ('es', 'Dibuja plataformas'), ('fr', 'Dessinez des plateformes')]:
        html = (site / locale / 'sidemap-studio/index.html').read_text()
        assert label in html and 'src="/guide/assets/tools/sidemap-studio/index.html"' in html

    with ThreadingHTTPServer(('127.0.0.1', 0), partial(Handler, directory=site.parent)) as server, sync_playwright() as pw:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        origin = f'http://127.0.0.1:{server.server_port}'
        url = origin + '/guide/'
        browser = pw.chromium.launch()
        page = browser.new_page(viewport={'width': 1600, 'height': 1040})
        page.set_default_timeout(12000)
        errors, requests = [], []
        page.on('pageerror', lambda e: errors.append(str(e)))
        page.on('response', lambda r: errors.append(r.url) if r.status >= 400 else None)
        page.on('request', lambda r: requests.append(r.url))
        page.goto(url)
        page.locator('.sidemap-card').click()
        expect(page.locator('.sidemap-studio-page h1')).to_have_text('SideMap Studio')
        editor = page.frame_locator('iframe.example-preview')
        expect(editor.locator('#levels option')).to_have_count(12)
        assert not any('/pixel3d-game.' in u or '/rune-pixel-3d.' in u for u in requests)
        def levels():
            return [u for u in requests if '/games/neon-circuit/level.' in u]
        assert len(levels()) == 1
        editor.locator('#levels').select_option('1')
        expect(editor.locator('#layer')).to_contain_text('lvl_02_fg')
        editor.locator('#levels').select_option('0')
        expect(editor.locator('#layer')).to_contain_text('lvl_01_fg')
        assert len(levels()) == 2
        editor.locator('[data-symbol="d"]').click()
        board = editor.locator('#board')
        box = board.bounding_box()
        board.click(position={'x': box['width'] * 8.5/36, 'y': box['height'] * 12.5/18})
        editor.get_by_text('▶ Play · F5').click()
        expect(editor.locator('#test-overlay .sub')).to_have_text('Playing', timeout=18000)
        child = next(f for f in page.frames if '/session.' in f.url)
        assert child.evaluate('__RuneSideMaps.lvl_01_fg.rows[30][8]') == 'd'
        assert child.evaluate('__RunePixel3D.app.state.status') == 'playing'
        assert all(origin + path in requests for path in shared)
        page.keyboard.press('Escape')
        expect(editor.locator('#game-frame')).to_have_count(0)
        editor.get_by_role('button', name='Open project', exact=True).click()
        with page.expect_download() as download:
            editor.get_by_role('button', name='Export project', exact=True).click()
        snapshot = json.loads(download.value.path().read_text())
        assert len(levels()) == 12, (len(levels()), errors[:2])
        assert all('@SideMap/' in level['source'] for level in snapshot['levels'])
        assert snapshot['levels'][0]['source'].split('grid:')[2].splitlines()[31].strip()[9] == 'd'
        editor.get_by_role('button', name='Starfall Protocol', exact=True).click()
        expect(editor.locator('#levels option')).to_have_count(7)
        expect(editor.locator('#layer')).to_contain_text('sf_station')
        # The station has a blank background at spawn and a temple wall at x=96.
        # Both layers must produce the same composite when switching edit targets.
        def preview():
            return editor.locator('#preview').evaluate('canvas => canvas.toDataURL()')

        start = preview()
        editor.locator('#layer').select_option('1')
        assert preview() == start
        editor.locator('#scroll-x').press('End')
        temple = preview()
        assert temple != start
        editor.locator('#layer').select_option('0')
        expect(editor.locator('#scroll-x')).to_have_value('92')
        assert preview() == temple
        editor.locator('#scroll-x').press('Home')
        editor.locator('[data-symbol="s"]').click()
        box = board.bounding_box()
        board.click(position={'x': box['width'] * 15.5/36, 'y': box['height'] * 12.5/18})
        for index, room in enumerate(['station', 'hydroponics', 'foundry', 'archive', 'observatory', 'jet_vault', 'dash_vault']):
            if index:
                editor.locator('#levels').select_option(str(index))
            expect(editor.locator('#levels option:checked')).to_have_text(f'{index+1:02}_{room}')
            editor.get_by_text('▶ Play · F5').click()
            expect(editor.locator('#test-overlay .sub')).to_have_text('Playing', timeout=18000)
            child = next(f for f in page.frames if '/games/starfall/session.' in f.url)
            assert child.evaluate('__RunePixel3D.app.state.sector_id') == room
            assert child.evaluate('__RunePixel3D.app.state.status') == 'playing'
            if room == 'station':
                assert child.evaluate('__RunePixel3D.app.state.enemies.length') == 7
                assert child.evaluate('__RuneSideMaps.sf_station.rows[14][15]') == 's'
            page.keyboard.press('Escape')
            expect(editor.locator('#game-frame')).to_have_count(0)
        for slug in ('neon-circuit', 'starfall'):
            page.goto(url + slug + '/')
            links = page.locator('.showcase-intro .secondary-cta')
            expect(links).to_have_count(2)
            first, second = [links.nth(i).bounding_box() for i in range(2)]
            assert second['x'] - first['x'] - first['width'] >= 8
        page.goto(url + 'assets/games/neon-circuit/index.html')
        page.wait_for_function('window.__RunePixel3D?.app.state.status === "title"')
        assert page.evaluate('__RuneSideMaps.lvl_01_fg.rows[30][8]') != 'd'
        assert not errors, errors
        browser.close()
        server.shutdown()
    print('Hosted SideMap checks passed')


if __name__ == '__main__':
    if len(sys.argv) > 1:
        verify(Path(sys.argv[1]).resolve())
    else:
        with tempfile.TemporaryDirectory() as folder:
            site = Path(folder) / 'guide'
            build_site(site, ROOT / 'target/debug/vectrune', '/guide/', ['home', 'sidemap-studio', 'neon-circuit', 'starfall'])
            verify(site)
