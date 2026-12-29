"""Build safety checks: new templates must not ship with the old locale router."""
from hashlib import sha256
from html import unescape
from pathlib import Path
import os
import subprocess
import re
import json
import sys
import tempfile
import unittest
from unittest.mock import patch
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'teaching_website'))
from build_site import add_artifact_seo, build_site, starfall_web_app, write_artifact_sitemaps
from artifacts_metadata import ARTIFACTS, GENERATED_IMPORT, encode_json, read_catalog, render_catalog
from submit_catalog_release import propose, version_from_tag
from release_metadata import GITHUB, release_archive, sync_release


class TeachingBuildTests(unittest.TestCase):
    def test_rune_web_html_can_share_runtime_without_changing_the_default(self):
        root = Path(__file__).resolve().parents[2]
        binary = Path(os.environ.get(
            'VECTRUNE_BINARY',
            str(root / 'target/debug' / ('vectrune.exe' if os.name == 'nt' else 'vectrune')),
        )).resolve()
        if not binary.is_file():
            self.skipTest('Build Vectrune to check Rune-Web HTML exports')

        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder) / 'assets/runtime'
            prefix = '/guide/assets/runtime/'
            counter = [str(binary), str(root / 'examples/beginner/counter.rune'), '-o', 'html']
            forms = [str(binary), str(root / 'examples/rune-web/guide/forms.rune'), '-o', 'html']
            flags = ['--runtime-dir', str(directory), '--runtime-url', prefix]
            standalone = subprocess.check_output(counter, text=True, encoding='utf-8')
            self.assertFalse(directory.exists())

            first = subprocess.check_output([*counter, *flags], text=True, encoding='utf-8')
            second = subprocess.check_output([*forms, *flags], text=True, encoding='utf-8')
            asset, = directory.iterdir()
            self.assertEqual(asset.name, f'rune-web.{sha256(asset.read_bytes()).hexdigest()}.js')
            script_tag = f'<script src="{prefix}{asset.name}"></script>'
            for html in (first, second):
                self.assertEqual(html.count(script_tag), 1)
                self.assertLess(html.index(script_tag), html.index('__RuneWeb.boot('))
            self.assertNotIn(script_tag, standalone)
            self.assertIn(asset.read_text(encoding='utf-8'), standalone)
            self.assertNotIn(asset.read_text(encoding='utf-8'), first)

            missing_url = subprocess.run([*counter, *flags[:2]], capture_output=True, text=True)
            self.assertNotEqual(missing_url.returncode, 0)
            self.assertIn('--runtime-url', missing_url.stderr)

    def test_game_html_shares_engine_and_shell_bundles_only_when_requested(self):
        root = Path(__file__).resolve().parents[2]
        binary = Path(os.environ.get(
            'VECTRUNE_BINARY',
            str(root / 'target/debug' / ('vectrune.exe' if os.name == 'nt' else 'vectrune')),
        )).resolve()
        if not binary.is_file():
            self.skipTest('Build Vectrune to check game HTML exports')

        cases = (
            ('sprite2d/star_viper/star_viper.rune', 'sprite2d', 'Sprite2D', False),
            ('sprite2d/evergreen/evergreen.rune', 'sprite2d', 'Sprite2D', True),
            ('pixel/monster_city/site_shell.rune', 'pixel', 'Pixel', True),
            ('pixel-3d/vect_breach/site_shell.rune', 'pixel-3d', 'Pixel3D', True),
        )
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder) / 'runtime'
            prefix = '/guide/assets/runtime/'
            flags = ['--runtime-dir', str(directory), '--runtime-url', prefix]
            for entry, engine, runtime, shell in cases:
                with self.subTest(entry=entry):
                    command = [str(binary), str(root / 'examples/games' / entry), '-o', 'html']
                    standalone = subprocess.check_output(command)
                    shared = subprocess.check_output([*command, *flags])
                    asset, = directory.glob(f'rune-{engine}.*.js')
                    code = asset.read_bytes()
                    self.assertEqual(asset.name, f'rune-{engine}.{sha256(code).hexdigest()}.js')
                    self.assertIn(code, standalone)
                    self.assertNotIn(code, shared)
                    script_tag = f'<script src="{prefix}{asset.name}"></script>'.encode()
                    configure = f'__Rune{runtime}Runtime.configure('.encode()
                    boot = f'__Rune{runtime}Runtime.boot('.encode()
                    self.assertLess(shared.index(script_tag), shared.index(configure))
                    self.assertLess(shared.index(configure), shared.index(boot))
                    self.assertEqual(b'<script src="/guide/assets/runtime/rune-web.' in shared, shell)
            self.assertEqual(len(list(directory.glob('*.js'))), 4)

    def test_pixel3d_game_bundles_are_stable_and_opt_in(self):
        root = Path(__file__).resolve().parents[2]
        binary = Path(os.environ.get('VECTRUNE_BINARY', root / 'target/debug/vectrune')).resolve()
        if not binary.is_file():
            self.skipTest('Build Vectrune to check game bundles')
        source = root / 'examples/games/pixel-3d/neon_circuit/neon_circuit.rune'
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder) / 'shared'
            flags = ['-o', 'html', '--runtime-dir', target, '--runtime-url', '/guide/shared/']
            command = [binary, source, *flags, '--game-bundles']
            for _ in range(2):
                html = subprocess.check_output(command)
                for stem in ['rune-web', 'rune-pixel-3d', 'pixel3d-assets', 'pixel3d-game']:
                    asset, = target.glob(f'{stem}.*.js')
                    self.assertEqual(asset.name, f'{stem}.{sha256(asset.read_bytes()).hexdigest()}.js')
                    self.assertIn(f'/guide/shared/{asset.name}'.encode(), html)
                self.assertNotIn(b'__RunePixel3DRuntime.configure(', html)
                self.assertIn(b'data-pixel3d-game', html)
            assets, = target.glob('pixel3d-assets.*.js')
            self.assertIn(b'"lvl_01_fg"', assets.read_bytes())
            self.assertIn(b'__RunePixel3DRuntime.configure(', subprocess.check_output([binary, source, *flags]))
            invalid = subprocess.run([binary, root / 'examples/beginner/counter.rune', *flags, '--game-bundles'],
                                     capture_output=True)
            self.assertNotEqual(invalid.returncode, 0)
            self.assertIn(b'--game-bundles requires a Pixel 3D HTML export', invalid.stderr)

    def test_guppie_shares_engines_and_keeps_standalone_export(self):
        root = Path(__file__).resolve().parents[2]
        binary = Path(os.environ.get(
            'VECTRUNE_BINARY',
            str(root / 'target/debug' / ('vectrune.exe' if os.name == 'nt' else 'vectrune')),
        )).resolve()
        if not binary.is_file():
            self.skipTest('Build Vectrune to check Guppie HTML exports')
        with tempfile.TemporaryDirectory() as folder:
            directory = Path(folder) / 'runtime'
            flags = ['--runtime-dir', str(directory), '--runtime-url', '/assets/runtime/']
            command = [str(binary), str(root / 'examples/games/guppie/pong/pong.rune'), '-o', 'html',
                       '--show-web-fallback', '--show-alternate-renders']
            standalone = subprocess.check_output(command)
            self.assertFalse(directory.exists())
            shared = subprocess.check_output([*command, *flags])
            assets = {asset.name for asset in directory.glob('*.js')}
            subprocess.check_output([*command, *flags])
            self.assertEqual(assets, {asset.name for asset in directory.glob('*.js')})
            self.assertLess(len(shared), len(standalone))
            for name in ('rune-guppie', 'rune-guppie-worker', 'rune-guppie-audio', 'rune-shared-input',
                         'rune-logic-test', 'rune-ascii-browser', 'rune-pixel',
                         'rune-pixel-3d', 'vectormetal-runtime'):
                asset, = directory.glob(f'{name}.*.js')
                self.assertEqual(asset.name, f'{name}.{sha256(asset.read_bytes()).hexdigest()}.js')
                self.assertNotIn(asset.read_bytes(), shared)
            engine, = directory.glob('vectormetal-runtime.*.js')
            modules = list(directory.glob('vectormetal.*.js'))
            self.assertEqual(len(modules), 2)
            for module in modules:
                self.assertIn(f'./{engine.name}', module.read_text())
                self.assertIn(module.name.encode(), shared)
            pixel = [str(binary), str(root / 'examples/games/pixel/monster_city/site_shell.rune'),
                     '-o', 'html', *flags]
            pixel_html = subprocess.check_output(pixel)
            pixel_asset, = directory.glob('rune-pixel.*.js')
            self.assertIn(pixel_asset.name.encode(), pixel_html)
            self.assertIn(pixel_asset.name.encode(), shared)
            host, = directory.glob('rune-guppie.*.js')
            host.write_text('unexpected contents')
            failed = subprocess.run([*command, *flags], capture_output=True)
            self.assertNotEqual(failed.returncode, 0)
            self.assertIn(b'Existing runtime asset has different contents', failed.stderr)

    def test_addon_seo_uses_the_public_origin_and_hosting_prefix(self):
        route = "artifacts/authoring/native"
        origin = "https://docs.example.org"
        base = "/vectrune/"
        page = add_artifact_seo(
            '<head><meta property="og:image" content="/vectrune/assets/rune-logo.png"></head>',
            route, "fr", base, origin,
        )
        self.assertIn(f'<link rel="canonical" href="{origin}{base}fr/{route}/">', page)
        self.assertIn(f'<meta property="og:url" content="{origin}{base}fr/{route}/">', page)
        self.assertIn(f'content="{origin}{base}assets/rune-logo.png"', page)
        self.assertIn(f'hreflang="x-default" href="{origin}{base}{route}/"', page)
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder)
            (output / "artifacts").mkdir()
            write_artifact_sitemaps(output, [route], base, origin)
            namespace = "{http://www.sitemaps.org/schemas/sitemap/0.9}"
            sitemap = ElementTree.parse(output / "artifacts/sitemap.xml")
            locations = {entry.text for entry in sitemap.iter(namespace + "loc")}
            self.assertEqual(locations, {f"{origin}{base}{prefix}{route}/" for prefix in ("", "es/", "fr/")})
            for entry in sitemap.iter(namespace + "url"):
                links = entry.findall("{http://www.w3.org/1999/xhtml}link")
                self.assertEqual({link.attrib["hreflang"] for link in links}, {"en", "es", "fr", "x-default"})
            index = ElementTree.parse(output / "sitemap.xml")
            self.assertIn(f"{origin}{base}artifacts/sitemap.xml", [item.text for item in index.iter(namespace + "loc")])
            self.assertEqual((output / "robots.txt").read_text(), f"Sitemap: {origin}{base}sitemap.xml\n")

    def test_site_renders_verbatim_source_and_shell_examples(self):
        root = Path(__file__).resolve().parents[2]
        binary = Path(os.environ.get(
            'VECTRUNE_BINARY',
            str(root / 'target/debug' / ('vectrune.exe' if os.name == 'nt' else 'vectrune')),
        ))
        if not binary.is_file():
            self.skipTest('Build Vectrune to check the rendered examples')
        examples = {
            'manifest': ('examples/packages/health/vectrune.toml',),
            'native': (
                'examples/packages/native-echo/Cargo.toml',
                'examples/packages/native-echo/src/lib.rs',
                'examples/packages/native-echo/vectrune.toml',
                'examples/packages/native-echo/consumer/app.rune',
                'teaching_website/content/addons/echo-exchange.json',
            ),
            'commands': (
                'examples/packages/print-message/vectrune.toml',
                'examples/packages/native-echo/tool.rune',
            ),
        }
        commands = {
            'artifacts/authoring/native': ('unzip native-echo.zip\ncd native-echo\ncargo build\ncd consumer',),
            'artifacts/authoring/rune': (
                'vectrune deps init my-addon\ncd my-addon\nvectrune test tests/smoke.test.rune',
                'import "pkg:my-addon/my-addon.rune"\n\n@App\ntype = REST\nport = 3000',
            ),
            'artifacts/authoring/commands': (
                'vectrune print-message --message "Hello from an add-on"',
                '#!/bin/sh\nexec vectrune "$(dirname "$0")/app.rune" "$@"',
            ),
            'starfall': ('git clone https://github.com/davethomas11/vectrune.git\ncd vectrune',),
        }
        examples = {f'artifacts/authoring/{route}': files for route, files in examples.items()}
        site = root / "teaching_website"
        if (site / "vectrune.lock").exists() and not (site / ".vectrune/packages").exists():
            subprocess.run(
                [str(binary.resolve()), "deps", "install", "--locked", "--project", str(site)],
                cwd=root, check=True,
            )
        _, catalog_view = render_catalog(read_catalog())
        source = (site / "teaching.rune").read_text(encoding="utf-8")
        source = source.replace(GENERATED_IMPORT + "\n", "", 1) + "\n" + catalog_view
        with tempfile.NamedTemporaryFile(dir=site, suffix=".rune", delete=False) as file:
            temporary = Path(file.name)
        try:
            temporary.write_text(source, encoding="utf-8")
            for route in sorted(examples.keys() | commands.keys()):
                page = subprocess.check_output(
                    [str(binary.resolve()), str(temporary), '-o', 'html',
                     '--path', f'/{route}'], cwd=root, encoding='utf-8',
                )
                blocks = {unescape(block).strip() for block in re.findall(r'<code\b[^>]*>(.*?)</code>', page, re.S)}
                menu = re.search(r'<details\b[^>]*data-menu-category="artifacts"[^>]*>.*?</details>', page, re.S)
                self.assertIsNotNone(menu)
                for guide in ('rune', 'manifest', 'native', 'commands', 'publish'):
                    self.assertIn(f'href="/artifacts/authoring/{guide}/"', menu[0])
                for name in examples.get(route, ()):
                    with self.subTest(example=name):
                        self.assertIn((root / name).read_text(encoding='utf-8').strip(), blocks)
                for snippet in commands.get(route, ()):
                    with self.subTest(route=route, snippet=snippet):
                        self.assertIn(snippet, blocks)
        finally:
            temporary.unlink()

    def test_catalog_submission_appends_without_replacing_a_pin(self):
        previous = {'version': '0.1.0', 'tag': 'v0.1.0', 'commit': '1' * 40, 'url': 'https://example.org/v0.1.0'}
        release = {'version': '0.2.0', 'tag': 'v0.2.0', 'commit': '2' * 40, 'url': 'https://example.org/v0.2.0'}
        package = {'default_version': '0.1.0', 'releases': [previous]}
        self.assertEqual(version_from_tag('v0.2.0'), '0.2.0')
        self.assertTrue(propose(package, release))
        self.assertEqual(package['default_version'], '0.1.0')
        self.assertFalse(propose(package, release))
        self.assertTrue(propose(package, release, promote=True))
        self.assertEqual(package['default_version'], '0.2.0')
        with self.assertRaisesRegex(ValueError, 'already points'):
            propose(package, {**release, 'commit': '3' * 40})
        with self.assertRaisesRegex(ValueError, 'prerelease'):
            propose(package, {**release, 'version': '0.3.0-beta.1'}, promote=True)
        with self.assertRaisesRegex(ValueError, 'older'):
            propose(package, previous, promote=True)
        self.assertEqual(package['releases'], [previous, release])

    def test_artifact_index_and_cards_use_the_same_package_entries(self):
        catalog = read_catalog()
        index, view = render_catalog(catalog)
        self.assertEqual(json.loads(index), catalog)
        packages = {package['id']: package for package in catalog['packages']}
        self.assertEqual(list(packages), sorted(packages))
        self.assertEqual(packages['health']['kind'], 'rune')
        self.assertEqual(packages['kafka']['kind'], 'native')
        self.assertTrue((ARTIFACTS / 'index-v1.schema.json').is_file())
        cards = json.loads(view.split('artifact_packages = ', 1)[1])
        self.assertEqual([card['id'] for card in cards], list(packages))
        for card in cards:
            package = packages[card['id']]
            default = next(release for release in package['releases']
                           if release['version'] == package['default_version'])
            self.assertEqual(card['release'], default)
            self.assertEqual(card['documentation'], package['documentation'])
            for locale in ('en', 'es', 'fr'):
                self.assertEqual(card['summary'][locale],
                                 package.get('translations', {}).get(locale, package['summary']))

    def test_entry_filename_must_match_the_package_id(self):
        package = read_catalog()['packages'][0]
        with tempfile.TemporaryDirectory() as folder:
            entries = Path(folder)
            (entries / f"{package['id']}.json").write_text(encode_json(package), encoding='utf-8')
            (entries / 'wrong-id.json').write_text(encode_json(package), encoding='utf-8')
            with patch('artifacts_metadata.PACKAGES', entries):
                with self.assertRaisesRegex(ValueError, 'wrong-id.json must match'):
                    read_catalog()

    def test_starfall_installed_launch_stays_in_its_scope_at_any_hosting_prefix(self):
        from urllib.parse import urljoin
        with tempfile.TemporaryDirectory() as folder:
            html = starfall_web_app('<html><head><link rel="apple-touch-icon" href="/old-icon.png"></head><body>Game</body></html>', Path(folder))
            manifest = json.loads(Path(folder,'manifest.webmanifest').read_text())
            self.assertIn('rel="manifest" href="./manifest.webmanifest"',html)
            self.assertIn('name="apple-mobile-web-app-capable" content="yes"',html)
            self.assertEqual(html.count('rel="apple-touch-icon"'),1)
            self.assertEqual(manifest['display'],'fullscreen')
            self.assertEqual(manifest['display_override'],['fullscreen','standalone'])
            for prefix in ['', '/preview']:
                base='https://example.com'+prefix+'/assets/games/starfall/'
                self.assertTrue(urljoin(base,manifest['start_url']).startswith(urljoin(base,manifest['scope'])))
                self.assertEqual(urljoin(base,manifest['icons'][0]['src']), 'https://example.com'+prefix+'/assets/rune-logo.png')
    def test_games_menu_orders_examples_by_engine_and_complexity(self):
        header = (Path(__file__).resolve().parents[2] / 'teaching_website/parts/components/header.rune').read_text()
        _, menu_marker, games = header.partition('data-menu-category=games ')
        self.assertTrue(menu_marker, 'Expected a Games menu in the site header')
        games = games.split('data-menu-category=', 1)[0]
        before_groups, *groups = re.split(r'^\s*h3 "([^"]+)"\s*$', games, flags=re.MULTILINE)
        self.assertNotIn('click="navigate(', before_groups)
        self.assertEqual(
            [
                (engine, re.findall(r'click="navigate\(\'([\w-]+)\'\)"', links))
                for engine, links in zip(groups[::2], groups[1::2], strict=True)
            ],
            [
                ('Retro', ['cavern-hop']),
                ('Guppie', ['guppie-pong', 'highland-hunt']),
                ('Rune-Web', ['games', 'vectworms']),
                ('Pixel 2D', ['monster-city', 'jetpack-post', 'tin-can-rodeo', 'tidepool-chef']),
                ('Sprite 2D', ['star-viper', 'evergreen']),
                ('Pixel 3D', [
                    'vect-breach', 'rune-crypt', 'skybound-2', 'starfall', 'marble-run',
                    'dog-walker', 'neon-circuit', 'glowtide-aquarium',
                ]),
            ],
        )

    def test_stale_compiler_is_rejected_before_overwriting_a_working_site(self):
        with tempfile.TemporaryDirectory() as folder:
            destination = Path(folder) / 'site'
            destination.mkdir()
            previous = destination / 'index.html'
            previous.write_text('Working site')
            with patch('build_site.subprocess.run', return_value=subprocess.CompletedProcess([], 0, 'vectrune 0.2.18\n')) as command:
                version, _ = sync_release()
                with self.assertRaisesRegex(RuntimeError, f'requires Vectrune {re.escape(version)}'):
                    build_site(destination, Path(folder) / 'old-compiler')
                self.assertEqual(command.call_count, 1)
            self.assertEqual(previous.read_text(), 'Working site')
            self.assertFalse((destination / 'assets').exists())

    def test_previous_pixel_compiler_is_rejected_for_marble_run(self):
        version, _ = sync_release()
        major, minor, patch_number = map(int, version.split("."))
        older_version = f'{major}.{minor}.{patch_number - 1}' if patch_number else '0.0.0'
        with tempfile.TemporaryDirectory() as folder:
            with patch('build_site.subprocess.run', return_value=subprocess.CompletedProcess([], 0, f'vectrune {older_version}\n')):
                with self.assertRaisesRegex(RuntimeError, f'requires Vectrune {re.escape(version)}'):
                    build_site(Path(folder) / 'site', Path(folder) / 'old-compiler')

    def test_compiler_without_runtime_export_is_rejected_before_rendering(self):
        version, _ = sync_release()
        responses = [
            subprocess.CompletedProcess([], 0, f'vectrune {version}\n'),
            subprocess.CompletedProcess([], 0, 'Usage: vectrune [OPTIONS]'),
        ]
        with tempfile.TemporaryDirectory() as folder:
            destination = Path(folder) / 'site'
            with patch('build_site.subprocess.run', side_effect=responses):
                with self.assertRaisesRegex(RuntimeError, 'does not support shared Rune-Web runtime'):
                    build_site(destination, Path(folder) / 'old-compiler')
            self.assertFalse(destination.exists())

    def test_release_guard_rejects_a_stale_generated_site_module_and_wrong_tag(self):
        with tempfile.TemporaryDirectory() as folder:
            generated = Path(folder) / 'release.generated.rune'
            generated.write_text('old version')
            with patch('release_metadata.GENERATED', generated):
                with self.assertRaisesRegex(ValueError, 'Stale release state'):
                    sync_release()
                version, _ = sync_release(write=True)
                self.assertEqual(sync_release(tag=f'v{version}')[0], version)
                with self.assertRaisesRegex(ValueError, 'Release tag .* does not match'):
                    sync_release(tag='v0.0.0')

    def test_release_history_preserves_structured_highlights(self):
        metadata = {
            'version': '1.0.0',
            'releases': [{
                'tag': 'v1.0.0', 'tagged_on': None, 'github_tag': False,
                'published_on': None, 'summary': 'Current', 'catalog_links': True,
                'highlights': [{'title': 'Packages', 'items': ['Install Health.']}],
            }],
        }
        entry = metadata['releases'][0]
        self.assertEqual(release_archive(metadata)[0]['highlights'], entry['highlights'])
        self.assertTrue(release_archive(metadata)[0]['catalog_links'])
        entry['highlights'][0]['items'] = []
        with self.assertRaisesRegex(ValueError, 'need at least one text item'):
            release_archive(metadata)

    def test_archive_destinations_match_publication_status(self):
        entries = [
            dict(tag='v1.0.2', tagged_on=None, github_tag=False, published_on=None, summary='Current'),
            dict(tag='v1.0.1', tagged_on='2026-01-12', github_tag=True, published_on='2026-01-13', summary='Released'),
            dict(tag='v1.0.0', tagged_on='2026-01-10', github_tag=True, published_on=None, summary='Tagged'),
        ]
        metadata = {'version': '1.0.2', 'releases': entries}
        current, published, tagged = release_archive(metadata)
        self.assertIsNone(current['url'])
        self.assertTrue(current['current'])
        self.assertEqual(published['url'], f'{GITHUB}/releases/tag/v1.0.1')
        self.assertEqual(published['date'], '2026-01-13')
        self.assertEqual(tagged['url'], f'{GITHUB}/tree/v1.0.0')
        self.assertEqual(tagged['date'], '2026-01-10')
        with self.assertRaisesRegex(ValueError, 'unique and newest first'):
            release_archive({'version': '1.0.2', 'releases': [*entries, entries[-1]]})
        entries[1]['github_tag'] = False
        with self.assertRaisesRegex(ValueError, 'inconsistent GitHub publication'):
            release_archive(metadata)


if __name__ == '__main__':
    unittest.main()
