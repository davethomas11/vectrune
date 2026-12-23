"""Exercise `-o web` for documents, Rune-Web, and VectorMetal."""
from contextlib import contextmanager
import json
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

from playwright.sync_api import sync_playwright


ROOT = Path(__file__).resolve().parents[2]
BINARY = ROOT / 'target/debug/vectrune'


def fetch(url):
    with urllib.request.urlopen(url, timeout=2) as response:
        return response.status, response.headers['Content-Type'], response.read()


@contextmanager
def server(source, *options, startup_attempts=150):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    with subprocess.Popen(
        [str(BINARY), str(source), '-o', 'web', '--port', str(port), *options],
        stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
    ) as process:
        url = f'http://127.0.0.1:{port}/'
        try:
            for _ in range(startup_attempts):
                if process.poll() is not None:
                    raise AssertionError(process.stderr.read().decode())
                try:
                    fetch(url)
                    break
                except OSError:
                    time.sleep(0.1)
            else:
                raise AssertionError(f'web server did not start: {url}')
            yield url
        finally:
            process.terminate()
            process.wait(timeout=10)


def main():
    with tempfile.TemporaryDirectory(prefix='vectrune-web-output-') as folder:
        source = Path(folder) / 'data.rune'
        source.write_text('@Thing\nmessage = "<script>alert(1)</script>"\n')
        with server(source, '--watch') as url:
            status, content_type, html = fetch(url)
            assert status == 200 and content_type.startswith('text/html')
            assert b'&lt;script&gt;' in html and b'<script>alert(1)</script>' not in html
            for fmt, mime in [('json', 'application/json'), ('xml', 'application/xml'), ('yaml', 'application/yaml')]:
                status, content_type, body = fetch(f'{url}?format={fmt}')
                assert status == 200 and content_type.startswith(mime)
                assert b'message' in body and b'alert(1)' in body
            assert json.loads(fetch(f'{url}?format=json')[2])['Thing']['message'] == '<script>alert(1)</script>'
            try:
                fetch(f'{url}?format=invalid')
                raise AssertionError('unsupported format was accepted')
            except urllib.error.HTTPError as error:
                assert error.code == 400
            source.write_text('@Thing\nmessage = "updated"\n')
            for _ in range(100):
                try:
                    if b'updated' in fetch(f'{url}?format=json')[2]:
                        break
                except OSError:
                    pass
                time.sleep(0.1)
            else:
                raise AssertionError('document was not refreshed by --watch')

        json_source = Path(folder) / 'data.json'
        json_source.write_text('{"Thing":{"message":"from json"}}')
        with server(json_source, '-i', 'json') as url:
            assert json.loads(fetch(f'{url}?format=json')[2])['Thing']['message'] == 'from json'

        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(args=[
                '--enable-unsafe-webgpu', '--use-angle=swiftshader', '--enable-unsafe-swiftshader',
            ])
            with server(ROOT / 'examples/beginner/counter.rune') as url:
                assert fetch(f'{url}?format=json')[1].startswith('text/html')
                page = browser.new_page()
                page.goto(url)
                page.get_by_role('button', name='+ Increase').click()
                assert page.get_by_role('heading', name='Count: 1').is_visible()
                page.close()
            with server(ROOT / 'examples/vectormetal/graphics/header-starfield.rune') as url:
                page = browser.new_page(viewport={'width': 800, 'height': 600})
                errors = []
                page.on('pageerror', lambda error: errors.append(str(error)))
                page.goto(url)
                page.wait_for_function("document.querySelector('canvas').width > 300")
                assert page.locator('[data-vectormetal-fallback]').is_hidden()
                first = page.locator('canvas').screenshot()
                page.wait_for_timeout(1000)
                assert page.locator('canvas').screenshot() != first
                assert not errors, errors
                page.close()
                page = browser.new_page()
                page.add_init_script("Object.defineProperty(navigator, 'gpu', {value: undefined})")
                page.goto(url)
                page.wait_for_function("document.querySelector('[data-vectormetal-status]').textContent.includes('requires WebGPU')")
                assert page.locator('[data-vectormetal-fallback]').is_visible()
                page.close()
            browser.close()

        invalid = Path(folder) / 'invalid.rune'
        invalid.write_text('@App\ntype = vectormetal\n@Window\nwidth = nope\n')
        result = subprocess.run([str(BINARY), str(invalid), '-o', 'web'], capture_output=True, timeout=15)
        assert result.returncode != 0 and b'width' in result.stderr
        result = subprocess.run([str(BINARY), str(source), '-o', 'web', '--filter', '@Thing'], capture_output=True, timeout=15)
        assert result.returncode != 0 and b'cannot be combined' in result.stderr


if __name__ == '__main__':
    main()
