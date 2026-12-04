"""Build safety checks: new templates must not ship with the old locale router."""
from pathlib import Path
import subprocess
import re
import json
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'teaching_website'))
from build_site import build_site, starfall_web_app
from artifacts_metadata import ARTIFACTS, encode_json, read_catalog, render_catalog
from submit_catalog_release import propose, version_from_tag
from release_metadata import GITHUB, release_archive, sync_release


class TeachingBuildTests(unittest.TestCase):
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
                ('Rune-Web', ['games', 'vectworms']),
                ('Pixel 2D', ['monster-city']),
                ('Pixel 3D', [
                    'vect-breach', 'rune-crypt', 'skybound-2', 'starfall', 'marble-run',
                    'dog-walker', 'neon-circuit', 'glowtide-aquarium',
                ]),
                ('Sprite 2D', ['star-viper']),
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
