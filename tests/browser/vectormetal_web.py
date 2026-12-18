"""Compile and exercise a VectorMetal module inside a Rune-Web shell."""
import base64
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import re
import socket
import subprocess
import tempfile
import threading
import time
import urllib.request

from playwright.sync_api import sync_playwright


ROOT = Path(__file__).resolve().parents[2]
BINARY = ROOT / 'target/debug/vectrune'
EXAMPLES = ROOT / 'examples/vectormetal/graphics'


def main():
    with tempfile.TemporaryDirectory(prefix='vectormetal-web-') as folder:
        output = Path(folder)
        html = subprocess.check_output([str(BINARY), str(EXAMPLES / 'web-preview.rune'), '-o', 'html'])
        assert b'data-vectormetal-module' in html and b'const mounted = new Map()' in html
        assert b'data:text/javascript;base64,' in html
        assert b'src="./vectormetal-loader.js"' not in html
        (output / 'index.html').write_bytes(html)
        header_html = subprocess.check_output([str(BINARY), str(EXAMPLES / 'header-preview.rune'), '-o', 'html'])
        (output / 'header.html').write_bytes(header_html)
        depth_source = (EXAMPLES / 'depth.rune').read_text()
        for name, source in (
            ('depth', depth_source),
            ('no-depth', depth_source.replace('depth = less', 'depth = none')),
        ):
            rune = output / f'{name}.rune'
            rune.write_text(source)
            subprocess.check_call([str(BINARY), 'vectormetal', 'web', str(rune), '-o', str(output / f'{name}.js')])
            (output / f'{name}.html').write_text(f'''<!doctype html>
<canvas style="width:128px;height:128px"></canvas>
<script type="module">
import {{mount}} from "./{name}.js";
mount(document.querySelector("canvas"), {{onError: error => window.depthError = String(error)}})
  .then(() => window.depthReady = true).catch(error => window.depthError = String(error));
</script>''')
        default = subprocess.check_output([str(BINARY), str(ROOT / 'examples/beginner/counter.rune'), '-o', 'html'])
        assert b'const mounted = new Map()' not in default
        assert not (output / 'vectormetal-loader.js').exists()
        assets = output / 'assets'
        external = subprocess.check_output([
            str(BINARY), str(EXAMPLES / 'web-preview.rune'), '-o', 'html',
            '--runtime-dir', str(assets), '--runtime-url', '/assets',
        ])
        assert b'data:text/javascript;base64,' not in external
        modules = list(assets.glob('vectormetal.*.js'))
        assert len(modules) == 1 and modules[0].name.encode() in external
        engine, = assets.glob('vectormetal-runtime.*.js')
        assert b'export async function mountProgram' in engine.read_bytes()
        assert f'./{engine.name}'.encode() in modules[0].read_bytes()
        assert b'export function mount(' in modules[0].read_bytes()
        (output / 'external.html').write_bytes(external)
        again = subprocess.check_output([
            str(BINARY), str(EXAMPLES / 'web-preview.rune'), '-o', 'html',
            '--runtime-dir', str(assets), '--runtime-url', '/assets',
        ])
        assert modules[0].name.encode() in again
        assert list(assets.glob('vectormetal.*.js')) == modules
        nested = output / 'nested'
        nested.mkdir()
        relative = subprocess.check_output([
            str(BINARY), str(EXAMPLES / 'web-preview.rune'), '-o', 'html',
            '--runtime-dir', str(nested / 'assets'), '--runtime-url', 'assets',
        ])
        (nested / 'index.html').write_bytes(relative)
        invalid = output / 'invalid.rune'
        invalid.write_text("""@App
type = REST
@Frontend
type = rune-web
page = demo
@VectorMetal/broken
source = "./missing.rune"
@Page/demo
view:
    p "Hello"
""")
        for args in (['-o', 'html'], []):
            result = subprocess.run([str(BINARY), str(invalid), *args], capture_output=True, timeout=15)
            assert result.returncode != 0 and b'@VectorMetal/broken' in result.stderr, result.stderr
        malformed = output / 'bad-graphics.rune'
        malformed.write_text('@App\ntype = vectormetal\n@Window\nwidth = nope\n')
        invalid.write_text(invalid.read_text().replace('missing.rune', 'bad-graphics.rune'))
        for extra in ([], ['--runtime-dir', str(assets), '--runtime-url', '/assets']):
            result = subprocess.run([str(BINARY), str(invalid), '-o', 'html', *extra], capture_output=True)
            assert result.returncode != 0 and b'@VectorMetal/broken' in result.stderr
        invalid.write_text(invalid.read_text().replace(
            '@Page/demo', '@VectorMetal/broken\nsource = "./bad-graphics.rune"\n@Page/demo'))
        result = subprocess.run([str(BINARY), str(invalid), '-o', 'html'], capture_output=True)
        assert result.returncode != 0 and b'Duplicate @VectorMetal/broken' in result.stderr
        imported = output / 'imported'
        imported.mkdir()
        (imported / 'scene.rune').write_text((EXAMPLES / 'starfield.rune').read_text())
        (imported / 'link.rune').write_text('@VectorMetal/stars\nsource = "./scene.rune"\n')
        app = output / 'app.rune'
        app.write_text('''import "imported/link.rune"
@App
type = REST
@Frontend
type = rune-web
page = demo
@Page/demo
view:
    div data-vectormetal-module="stars":
        canvas data-vectormetal-canvas=true
''')
        imported_html = subprocess.check_output([str(BINARY), str(app), '-o', 'html'], cwd=ROOT)
        assert b'data:text/javascript;base64,' in imported_html
        imported_assets = output / 'imported-assets'
        args = [str(BINARY), str(app), '-o', 'html', '--runtime-dir', str(imported_assets), '--runtime-url', '/assets']
        first_export = subprocess.check_output(args)
        first_module = next(imported_assets.glob('vectormetal.*.js'))
        assert first_module.name.encode() in first_export
        scene = imported / 'scene.rune'
        scene.write_text(scene.read_text().replace('width = 1280', 'width = 1024'))
        second_export = subprocess.check_output(args)
        imported_modules = list(imported_assets.glob('vectormetal.*.js'))
        assert len(imported_modules) == 2
        imported_engine, = imported_assets.glob('vectormetal-runtime.*.js')
        assert imported_engine.name == engine.name
        assert all(f'./{engine.name}' in module.read_text() for module in imported_modules)
        assert first_module.name.encode() not in second_export
        first_module.write_text('unexpected contents')
        scene.write_text(scene.read_text().replace('width = 1024', 'width = 1280'))
        result = subprocess.run(args, capture_output=True)
        assert result.returncode != 0 and b'Existing runtime asset has different contents' in result.stderr
        outer = output / 'outer.rune'
        outer.write_text('''@App
type = REST
@Frontend
type = rune-web
page = demo
@Page/demo
view:
    iframe src="{preview app.rune}"
''')
        outer_html = subprocess.check_output([str(BINARY), str(outer), '-o', 'html'])
        match = re.search(rb'data:text/html;base64,([A-Za-z0-9+/=]+)', outer_html)
        assert match and b'data:text/javascript;base64,' in base64.b64decode(match.group(1))
        (output / 'mock.js').write_text("""
          export async function mount(canvas, options) {
            window.testCanvas = canvas;
            window.failVectorMetal = options.onError;
            return () => { window.gpuDisposed = (window.gpuDisposed || 0) + 1; };
          }
        """)
        (output / 'fallback.js').write_text("""
          export async function mount(element) {
            element.textContent = 'fallback mounted';
            return () => { window.fallbackDisposed = (window.fallbackDisposed || 0) + 1; };
          }
        """)
        (output / 'slow.js').write_text("""
          export async function mount() {
            await new Promise(resolve => { window.finishMount = resolve; });
            return () => { window.slowDisposed = (window.slowDisposed || 0) + 1; };
          }
        """)
        server = ThreadingHTTPServer(('127.0.0.1', 0), partial(SimpleHTTPRequestHandler, directory=folder))
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(args=[
                    '--enable-unsafe-webgpu', '--use-angle=swiftshader', '--enable-unsafe-swiftshader',
                ])
                for name, expected in (('depth', [255, 0, 0]), ('no-depth', [0, 255, 0])):
                    page = browser.new_page(viewport={'width': 300, 'height': 300})
                    page.goto(f'http://127.0.0.1:{server.server_port}/{name}.html')
                    page.wait_for_function('window.depthReady || window.depthError')
                    assert not page.evaluate('window.depthError'), page.evaluate('window.depthError')
                    for size in (128, 160):
                        page.locator('canvas').evaluate(
                            '(canvas, size) => { canvas.style.width = `${size}px`; canvas.style.height = `${size}px`; }', size)
                        page.wait_for_function('(size) => document.querySelector("canvas").width === size', arg=size)
                        page.wait_for_timeout(100)
                        png = base64.b64encode(page.locator('canvas').screenshot()).decode()
                        color = page.evaluate('''async (encoded) => {
                          const image = new Image();
                          image.src = `data:image/png;base64,${encoded}`;
                          await image.decode();
                          const canvas = document.createElement('canvas');
                          canvas.width = image.width; canvas.height = image.height;
                          const ctx = canvas.getContext('2d');
                          ctx.drawImage(image, 0, 0);
                          return Array.from(ctx.getImageData(image.width / 2, image.height / 2, 1, 1).data).slice(0, 3);
                        }''', png)
                        assert color == expected, (name, size, color)
                    page.close()
                page = browser.new_page(viewport={'width': 800, 'height': 600})
                errors = []
                page.on('pageerror', lambda error: errors.append(str(error)))
                page.goto(f'http://127.0.0.1:{server.server_port}/')
                page.wait_for_function("document.querySelector('canvas').width > 300")
                assert page.locator('[data-vectormetal-fallback]').is_hidden()
                first = page.locator('canvas').screenshot()
                page.wait_for_timeout(1000)
                assert page.locator('canvas').screenshot() != first, 'Starfield must animate'
                assert not errors, errors
                page.close()
                page = browser.new_page(viewport={'width': 800, 'height': 600})
                page.goto(f'http://127.0.0.1:{server.server_port}/external.html')
                page.wait_for_function("document.querySelector('canvas').width > 300")
                assert page.locator('[data-vectormetal-fallback]').is_hidden()
                page.close()
                page = browser.new_page(viewport={'width': 800, 'height': 600})
                page.goto(f'http://127.0.0.1:{server.server_port}/nested/index.html')
                page.wait_for_function("document.querySelector('canvas').width > 300")
                assert page.locator('[data-vectormetal-fallback]').is_hidden()
                page.close()
                page = browser.new_page(viewport={'width': 800, 'height': 600})
                header_errors = []
                page.on('pageerror', lambda error: header_errors.append(str(error)))
                page.goto(f'http://127.0.0.1:{server.server_port}/header.html')
                page.wait_for_function("document.querySelector('canvas').width > 300")
                assert page.locator('h1').inner_text() == 'VECTRUNE'
                assert page.locator('[data-vectormetal-fallback]').is_hidden()
                first = page.locator('canvas').screenshot()
                page.wait_for_timeout(1000)
                assert page.locator('canvas').screenshot() != first, 'Header starfield must animate'
                assert not header_errors, header_errors
                page.close()
                page = browser.new_page(reduced_motion='reduce')
                page.goto(f'http://127.0.0.1:{server.server_port}/')
                page.wait_for_function("document.querySelector('canvas').width > 300")
                page.wait_for_timeout(200)
                still = page.locator('canvas').screenshot()
                page.wait_for_timeout(400)
                assert page.locator('canvas').screenshot() == still, 'Reduced motion must remain still'
                page.close()
                page = browser.new_page()
                page.add_init_script("Object.defineProperty(navigator, 'gpu', {value: undefined})")
                page.goto(f'http://127.0.0.1:{server.server_port}/')
                page.wait_for_function(
                    "document.querySelector('[data-vectormetal-status]').textContent.includes('requires WebGPU')")
                assert page.locator('[data-vectormetal-fallback]').is_visible()
                assert page.locator('canvas').is_hidden()
                page.evaluate("""() => {
                  const host = document.createElement('div');
                  host.id = 'dynamic';
                  host.dataset.vectormetalModule = './mock.js';
                  host.dataset.vectormetalFallbackModule = './fallback.js';
                  host.innerHTML = '<canvas data-vectormetal-canvas></canvas><div data-vectormetal-fallback hidden></div><p data-vectormetal-status></p>';
                  document.body.append(host);
                }""")
                page.wait_for_function('!!window.failVectorMetal')
                page.evaluate("window.failVectorMetal(new Error('device lost'))")
                page.wait_for_function("document.querySelector('#dynamic [data-vectormetal-fallback]').textContent === 'fallback mounted'")
                assert page.evaluate('window.gpuDisposed') == 1
                assert page.locator('#dynamic [data-vectormetal-status]').inner_text() == 'VectorMetal unavailable: device lost'
                page.locator('#dynamic').evaluate('(element) => element.remove()')
                page.wait_for_function('window.fallbackDisposed === 1')
                page.evaluate("""() => {
                  const host = document.createElement('div');
                  host.id = 'slow';
                  host.dataset.vectormetalModule = './slow.js';
                  host.innerHTML = '<canvas data-vectormetal-canvas></canvas>';
                  document.body.append(host);
                }""")
                page.wait_for_function('!!window.finishMount')
                page.locator('#slow').evaluate('(element) => element.remove()')
                page.wait_for_timeout(50)
                page.evaluate('window.finishMount()')
                page.wait_for_function('window.slowDisposed === 1')
                page.evaluate("""() => {
                  const host = document.createElement('div');
                  host.id = 'missing';
                  host.dataset.vectormetalModule = './missing.js';
                  host.innerHTML = '<canvas data-vectormetal-canvas></canvas><div data-vectormetal-fallback hidden>unavailable</div><p data-vectormetal-status></p>';
                  document.body.append(host);
                }""")
                page.wait_for_function("document.querySelector('#missing [data-vectormetal-status]').textContent.includes('VectorMetal unavailable:')")
                assert page.locator('#missing [data-vectormetal-fallback]').is_visible()
                page.close()
                with socket.socket() as sock:
                    sock.bind(('127.0.0.1', 0))
                    port = sock.getsockname()[1]
                with subprocess.Popen(
                    [str(BINARY), str(EXAMPLES / 'header-preview.rune'), '--port', str(port)],
                    stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                ) as process:
                    try:
                        url = f'http://127.0.0.1:{port}/'
                        for _ in range(100):
                            if process.poll() is not None:
                                raise AssertionError(process.stderr.read().decode())
                            try:
                                with urllib.request.urlopen(url, timeout=1) as response:
                                    served = response.read()
                                break
                            except OSError:
                                time.sleep(0.1)
                        else:
                            raise AssertionError('Rune-Web server did not start')
                        assert b'data:text/javascript;base64,' in served
                        page = browser.new_page(viewport={'width': 800, 'height': 600})
                        page.goto(url)
                        page.wait_for_function("document.querySelector('canvas').width > 300")
                        assert page.locator('[data-vectormetal-fallback]').is_hidden()
                        page.close()
                    finally:
                        process.terminate()
                        process.wait(timeout=10)
                browser.close()
        finally:
            server.shutdown()
            thread.join()
            server.server_close()


if __name__ == '__main__':
    main()
