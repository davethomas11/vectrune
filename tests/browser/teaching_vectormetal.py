"""Exercise the teaching hero with the real compiled Rune-Web shell."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading

from playwright.sync_api import sync_playwright


ROOT = Path(__file__).resolve().parents[2]
SITE = ROOT / 'teaching_website'
BINARY = ROOT / 'target/debug/vectrune'
sys.path.insert(0, str(SITE))
from artifacts_metadata import GENERATED_IMPORT, read_catalog, render_catalog
from build_site import routes


def main():
    if (SITE / 'vectrune.lock').exists() and not (SITE / '.vectrune/packages').exists():
        subprocess.run([str(BINARY), 'deps', 'install', '--locked', '--project', str(SITE)], check=True)
    _, catalog = render_catalog(read_catalog())
    source = (SITE / 'teaching.rune').read_text().replace(GENERATED_IMPORT + '\n', '', 1) + '\n' + catalog
    with tempfile.TemporaryDirectory(prefix='teaching-vectormetal-') as folder:
        root = Path(folder)
        site = root / 'guide'
        assets = site / 'assets'
        assets.mkdir(parents=True)
        for route in routes():
            (assets / 'routes' / route).parent.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=SITE, suffix='.rune', mode='w', delete=False) as file:
            temporary = Path(file.name)
        try:
            for locale, path in [('en_us', ''), ('es', 'es'), ('fr', 'fr')]:
                temporary.write_text(source.replace('locale = en_us', f'locale = {locale}'))
                html = subprocess.check_output([
                    str(BINARY), str(temporary), '-o', 'html', '--path', f'/{path}/' if path else '/',
                    '--runtime-dir', str(assets / 'runtime'), '--runtime-url', '/guide/assets/runtime/',
                    '--chunks-dir', str(assets / 'routes'),
                ]).decode()
                html = re.sub(r'(src|content)="(/assets/[^"]*)"', r'\1="/guide\2"', html)
                html = re.sub(r'href="(/(?!/)[^"]*)"', lambda match: 'href="' + (match[1] if match[1].startswith('/guide/') else '/guide' + match[1]) + '"', html)
                html = html.replace('<head>', '<head><meta name="rune-base-path" content="/guide/">', 1)
                target = site / path
                target.mkdir(parents=True, exist_ok=True)
                (target / 'index.html').write_text(html)
                assert 'const vectormetalModules = {"header":"/guide/assets/runtime/vectormetal.' in html
                assert 'data-vectormetal-module="header"' in html
                assert 'data-vectormetal-fallback' in html
            for pattern in ('*.js', '*.css', '*.png'):
                for resource in SITE.glob(pattern):
                    shutil.copyfile(resource, assets / resource.name)
            assert len(list((assets / 'runtime').glob('vectormetal.*.js'))) == 1
        finally:
            temporary.unlink(missing_ok=True)

        server = ThreadingHTTPServer(('127.0.0.1', 0), partial(SimpleHTTPRequestHandler, directory=folder))
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(args=[
                    '--enable-unsafe-webgpu', '--use-angle=swiftshader', '--enable-unsafe-swiftshader',
                ])
                base = f'http://127.0.0.1:{server.server_port}/guide'
                for locale in ('', '/es', '/fr'):
                    page = browser.new_page(viewport={'width': 800, 'height': 600})
                    if not locale:
                        page.add_init_script("""
                          window.heroFrames = [];
                          const writeBuffer = GPUQueue.prototype.writeBuffer;
                          GPUQueue.prototype.writeBuffer = function(buffer, offset, data, ...rest) {
                            if (data instanceof ArrayBuffer && data.byteLength === 40) {
                              const frame = new Float32Array(data);
                              window.heroFrames.push({scroll: frame[8], velocity: frame[9]});
                            }
                            return writeBuffer.call(this, buffer, offset, data, ...rest);
                          };
                          const request = GPUAdapter.prototype.requestDevice;
                          GPUAdapter.prototype.requestDevice = async function(...args) {
                            const device = await request.apply(this, args);
                            window.heroDevice = device;
                            return device;
                          };
                        """)
                    errors = []
                    page.on('pageerror', lambda error: errors.append(str(error)))
                    page.goto(f'{base}{locale}/')
                    page.wait_for_function("document.querySelector('[data-vectormetal-canvas]').width > 300")
                    assert page.locator('[data-vectormetal-fallback]').is_hidden()
                    assert page.locator('.wm-v').evaluate('e => e.getAnimations().length') == 1
                    canvas = page.locator('[data-vectormetal-canvas]')
                    first = canvas.screenshot()
                    page.wait_for_timeout(1000)
                    assert canvas.screenshot() != first
                    assert not errors, errors
                    if not locale:
                        page.wait_for_function("document.querySelector('.site-header').dataset.headerVeil === 'true'")
                        page.wait_for_function("heroFrames.length > 2")
                        assert page.evaluate("heroFrames.every(f => f.scroll === 0 && f.velocity === 0)")
                        page.evaluate("heroFrames.length = 0; window.scrollTo(0, window.innerHeight / 2)")
                        page.wait_for_function("heroFrames.some(f => Math.abs(f.scroll - 0.5) < 0.01 && f.velocity > 0.1)")
                        page.wait_for_function("heroFrames.some(f => f.scroll > 0.49 && Math.abs(f.velocity) < 0.02)")
                        page.evaluate("heroFrames.length = 0; window.scrollTo(0, 0)")
                        page.wait_for_function("heroFrames.some(f => f.scroll === 0 && f.velocity < -0.1)")
                        page.evaluate("""() => {
                          Object.defineProperty(document, 'hidden', {configurable: true, value: true});
                          document.dispatchEvent(new Event('visibilitychange'));
                          window.scrollTo({top: window.innerHeight / 2, behavior: 'instant'});
                        }""")
                        page.wait_for_timeout(200)
                        page.evaluate("""() => {
                          heroFrames.length = 0;
                          delete document.hidden;
                          document.dispatchEvent(new Event('visibilitychange'));
                        }""")
                        page.wait_for_function("heroFrames.length > 1")
                        resumed = page.evaluate("heroFrames[0]")
                        assert abs(resumed['scroll'] - 0.5) < 0.01 and resumed['velocity'] == 0, resumed
                        page.evaluate("document.querySelector('.home-white-sheet').scrollIntoView()")
                        page.wait_for_function("document.querySelector('.site-header').dataset.headerVeil === 'false'")
                        page.evaluate('window.scrollTo(0, 0)')
                        page.locator('a[href$="/learn"][data-route-link]').first.evaluate('e => e.click()')
                        page.wait_for_function("document.querySelector('.app-layout').dataset.route === 'learn'")
                        page.wait_for_function("!document.querySelector('[data-vectormetal-canvas]')")
                        page.locator('.brand[data-route-link]').evaluate('e => e.click()')
                        page.wait_for_function("document.querySelector('.app-layout').dataset.route === 'home'")
                        page.wait_for_function("document.querySelector('[data-vectormetal-canvas]')?.width > 300")
                        page.evaluate('window.heroDevice.destroy()')
                        page.wait_for_function("document.querySelector('[data-veil-mode]')?.textContent === 'Canvas 2D fallback'")
                        assert page.locator('[data-vectormetal-fallback]').is_visible()
                    page.close()
                page = browser.new_page(reduced_motion='reduce')
                page.add_init_script("""
                  window.heroFrames = [];
                  const writeBuffer = GPUQueue.prototype.writeBuffer;
                  GPUQueue.prototype.writeBuffer = function(buffer, offset, data, ...rest) {
                    if (data instanceof ArrayBuffer && data.byteLength === 40) {
                      const frame = new Float32Array(data);
                      window.heroFrames.push({scroll: frame[8], velocity: frame[9]});
                    }
                    return writeBuffer.call(this, buffer, offset, data, ...rest);
                  };
                """)
                page.goto(base + '/')
                page.wait_for_function("document.querySelector('[data-vectormetal-canvas]').width > 300")
                assert page.locator('.wm-v').evaluate('e => e.getAnimations().length') == 0
                first = page.locator('[data-vectormetal-canvas]').screenshot()
                page.wait_for_timeout(400)
                assert page.locator('[data-vectormetal-canvas]').screenshot() == first
                count = page.evaluate('heroFrames.length')
                page.evaluate("""() => {
                  Object.defineProperty(window, 'scrollY', {configurable: true, value: window.innerHeight});
                  window.dispatchEvent(new Event('scroll'));
                }""")
                page.wait_for_timeout(200)
                assert page.evaluate('heroFrames.length') == count
                page.evaluate("window.dispatchEvent(new Event('resize'))")
                page.wait_for_function("heroFrames.some(f => f.scroll === 1 && f.velocity === 0)")
                assert page.locator('[data-vectormetal-canvas]').screenshot() != first
                page.close()
                page = browser.new_page()
                page.add_init_script("Object.defineProperty(navigator, 'gpu', {value: undefined})")
                page.goto(base + '/')
                page.wait_for_function("document.querySelector('[data-veil-mode]').textContent === 'Canvas 2D fallback'")
                assert page.locator('[data-vectormetal-canvas]').is_hidden()
                assert page.locator('[data-vectormetal-fallback]').is_visible()
                assert page.locator('[data-vectormetal-fallback]').evaluate("e => !!e.getContext('2d')")
                page.close()
                browser.close()
        finally:
            server.shutdown()
            thread.join()
            server.server_close()


if __name__ == '__main__':
    main()
