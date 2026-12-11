"""Check teaching-site UX against the same static routes used by deployment.

Build the CLI first. Run with --site-dir to reuse a generated site.
"""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright
from site_menu import menu_link
from rune_web_guide import ROOT

sys.path.insert(0, str(ROOT / 'teaching_website'))
from build_site import build_site
from release_metadata import GITHUB, SOURCE, release_archive


def check_starter(directory):
    source = (directory / 'assets/first-api.rune').read_text()
    assert source == (ROOT / 'teaching_website/content/quickstart/app.rune').read_text()
    with socket.socket() as probe:
        probe.bind(('127.0.0.1', 0))
        port = probe.getsockname()[1]
    with tempfile.TemporaryDirectory(prefix='vectrune-first-api-') as folder:
        # Exercise the documented port-change option without occupying port 3000.
        Path(folder, 'app.rune').write_text(source.replace('port = 3000', f'port = {port}'))
        process = subprocess.Popen([str(ROOT / 'target/debug/vectrune'), 'app.rune'], cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        try:
            for _ in range(100):
                if process.poll() is not None:
                    raise AssertionError(process.stdout.read().decode())
                try:
                    with urlopen(f'http://127.0.0.1:{port}/health', timeout=1) as response:
                        assert response.status == 200 and response.read() == b'OK'
                    break
                except OSError:
                    time.sleep(0.1)
            else:
                raise AssertionError('Starter API did not start')
        finally:
            process.terminate()
            process.communicate(timeout=10)
    print('Downloaded starter runs from an otherwise empty folder and returns OK', flush=True)


@contextmanager
def preview(directory, prefix='/'):
    with socket.socket() as probe:
        probe.bind(('127.0.0.1', 0))
        port = probe.getsockname()[1]
    code = 'import sys; sys.path.insert(0, sys.argv[1]); from build_site import serve_site; serve_site(sys.argv[2], int(sys.argv[3]), sys.argv[4])'
    process = subprocess.Popen([sys.executable, '-c', code, str(ROOT / 'teaching_website'), str(directory), str(port), prefix], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    base = f'http://127.0.0.1:{port}' + prefix.rstrip('/')
    try:
        for _ in range(100):
            if process.poll() is not None:
                raise AssertionError('Preview server exited before becoming ready')
            try:
                with urlopen(Request(base + '/', method='HEAD'), timeout=1):
                    break
            except OSError:
                time.sleep(0.1)
        else:
            raise AssertionError('Preview server did not start')
        yield base
    finally:
        process.terminate()
        process.communicate(timeout=10)


def check(base, directory, screenshots):
    manifest = json.loads((directory / 'routes.json').read_text())
    for locale in manifest['locales']:
        for route in manifest['routes']:
            path = '/'.join(part for part in [locale, '' if route == 'home' else route] if part)
            address = f'{base}/{path}/' if path else base + '/'
            with urlopen(Request(address, method='HEAD')) as response:
                assert response.status == 200, (locale, route)
    print('All', len(manifest['routes']) * len(manifest['locales']), 'public route/locale combinations return 200', flush=True)
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        context = browser.new_context(permissions=['clipboard-read', 'clipboard-write'], accept_downloads=True, reduced_motion='reduce', viewport={'width': 1440, 'height': 1000})
        # Exercise real lazy loads instead of letting idle prefetch hide them.
        context.add_init_script('window.requestIdleCallback = () => 0')
        page = context.new_page()
        errors = []
        page.on('pageerror', lambda error: errors.append(str(error)))
        # Repeated switching must replace the locale, never append it to the
        # current route or mistake the locale root for a page called 'es'.
        for route in ['', 'studio', 'web_forms']:
            page.goto(f'{base}/{route}/' if route else base + '/')
            for folder, language, lang in [('es', 'Español', 'es'), ('fr', 'Français', 'fr'), ('', 'English', 'en-us')] * 2:
                page.locator('.language-summary').click()
                link = page.locator('.language-link', has_text=language)
                target = '/' + '/'.join(part for part in [folder, route] if part)
                if not route: target = target.rstrip('/') + '/'
                expect(link).to_have_attribute('href', target)
                link.click()
                expect(page.locator('html')).to_have_attribute('lang', lang)
                expect(page.locator('main')).to_have_attribute('data-route', route or 'home')
                assert page.url.rstrip('/') == (base + target).rstrip('/')
                expect(page.locator('.not-found')).to_have_count(0)
                page.reload()
                expect(page.locator('main')).to_have_attribute('data-route', route or 'home')
        print('Repeated English/Spanish/French switching and refresh preserve home, Studio and lessons', flush=True)
        for locale in ['', 'es/', 'fr/']:
            page.goto(f'{base}/{locale}')
            homebrew = page.locator('#quickstart a[href="https://brew.sh"]')
            assert homebrew.evaluate('(e) => getComputedStyle(e).textDecorationLine.includes("underline")')
            footer = page.locator('.site-footer')
            expect(footer.locator('.footer-brand')).to_be_visible()
            translations_label = {'': 'Translations', 'es/': 'Traducciones', 'fr/': 'Traductions'}[locale]
            translations = footer.get_by_role('navigation', name=translations_label, exact=True)
            expect(translations.get_by_role('link')).to_have_count(2)
            expect(translations.locator(f'a[href="{GITHUB}/tree/main/teaching_website/parts/i18n"]')).to_be_visible()
            expect(translations.locator(f'a[href="/{locale}localization"]')).to_be_visible()
            assert '%i18n.' not in footer.inner_text()
            expect(page.locator('main h1')).to_have_count(1)
            headline = page.locator('main h1').inner_text()
            assert '/fr/fr' not in page.url and '/es/es' not in page.url
            page.keyboard.press('Tab')
            expect(page.locator('.skip-link')).to_be_focused()
            page.keyboard.press('Enter')
            page.wait_for_function('document.querySelector("main").dataset.section === "content"')
            expect(page.locator('#content')).to_be_focused()
            expect(page.locator('#site-navigation [aria-current="page"]')).to_have_count(1)
            categories = page.locator('#site-navigation .menu-category')
            expect(categories).to_have_count(5)
            learn = page.locator('[data-menu-category="learn"] > summary')
            games = page.locator('[data-menu-category="games"] > summary')
            expect(categories.locator('.menu-panel')).to_have_count(5)
            for width in [320, 390, 768, 1440]:
                page.set_viewport_size({'width': width, 'height': 844})
                page.evaluate('scrollTo(0, 0)')
                assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1'), (locale, width)
                if width == 390:
                    box = page.locator('.hero-actions .cta').bounding_box()
                    assert box['y'] >= 0 and box['y'] + box['height'] <= 844, (locale, box)
                    assert page.locator('.built-with-tag').evaluate('(e) => getComputedStyle(e).position') == 'static'
                    if screenshots:
                        page.screenshot(path=str(screenshots / ((locale[:2] or 'en') + '-mobile.png')))
                    page.locator('.navigation-toggle').click()
                    expect(page.locator('.navigation-toggle')).to_have_attribute('aria-expanded', 'true')
                    expect(page.locator('.navigation-toggle')).to_be_focused()
                    expect(learn).to_be_visible()
                    expect(page.locator('.menu-panel-learn')).to_be_hidden()
                    learn.click()
                    expect(page.locator('.menu-panel-learn')).to_be_visible()
                    groups = page.locator('.menu-panel-learn .nav-disclosure')
                    expect(groups).to_have_count(4)
                    expect(groups.locator('.nav-disclosure-links')).to_have_count(4)
                    expect(page.locator('.menu-panel-learn .nav-disclosure[open]')).to_have_count(0)
                    lessons = groups.filter(has=page.locator(f'a[href="/{locale}rest_get"]'))
                    summary = lessons.locator('summary')
                    summary.press('Enter')
                    expect(lessons.locator('.nav-disclosure-links')).to_be_visible()
                    page.keyboard.press('Escape')
                    expect(lessons.locator('.nav-disclosure-links')).to_be_hidden()
                    expect(summary).to_be_focused()
                    page.keyboard.press('Escape')
                    expect(page.locator('.menu-panel-learn')).to_be_hidden()
                    expect(learn).to_be_focused()
                    page.keyboard.press('Escape')
                    expect(page.locator('.navigation-toggle')).to_have_attribute('aria-expanded', 'false')
                    expect(page.locator('.navigation-toggle')).to_be_focused()
            page.set_viewport_size({'width': 1440, 'height': 1000})
            expect(page.locator('.navigation-toggle')).to_be_hidden()
            # Let the breakpoint's change listener close the mobile menu first.
            page.evaluate('() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))')
            learn.press('Enter')
            expect(page.locator('.menu-panel-learn')).to_be_visible()
            games.click()
            expect(page.locator('.menu-panel-games')).to_be_visible()
            expect(page.locator('.menu-panel-learn')).to_be_hidden()
            page.keyboard.press('Escape')
            expect(page.locator('.menu-panel-games')).to_be_hidden()
            expect(games).to_be_focused()
            page.evaluate('scrollTo(0, 450)')
            page.wait_for_timeout(100)
            menu_link(page, '[data-on-click="navigate(\'rest_get\')"]').click()
            expect(page.locator('main h1')).to_be_focused()
            top = page.locator('main h1').bounding_box()['y']
            assert 70 <= top <= 180, (locale, top)
            expect(page.locator('#show-ast-button')).to_be_hidden()
            page.locator('.sandbox-advanced > summary').click()
            expect(page.locator('#show-ast-button')).to_be_visible()
            page.go_back()
            expect(page.locator('main h1')).to_have_text(headline)
            page.wait_for_function('Math.abs(scrollY - 450) < 3')
            # Homepage section links dismiss the menu, move focus and mark only
            # the selected section, including when selecting the same link twice.
            overview = page.locator('#site-navigation [data-home-overview]')
            for width, section in [(1440, 'quickstart'), (390, 'tour'), (390, 'tour')]:
                page.set_viewport_size({'width': width, 'height': 844})
                link = menu_link(page, f'a[href$="#{section}"]')
                link.click()
                expect(page.locator(f'#{section}')).to_be_focused()
                expect(page.locator('.menu-panel-learn')).to_be_hidden()
                expect(page.locator('.navigation-toggle')).to_have_attribute('aria-expanded', 'false')
                expect(link).to_have_attribute('aria-current', 'location')
                expect(overview).to_have_attribute('aria-current', 'false')
                expect(page.locator('#site-navigation [aria-current="location"]')).to_have_count(1)
                assert page.url == f'{base}/{locale}#{section}'
            page.go_back()
            expect(page.locator('a.nav-link[href$="#quickstart"]')).to_have_attribute('aria-current', 'location')
            page.go_forward()
            expect(page.locator('a.nav-link[href$="#tour"]')).to_have_attribute('aria-current', 'location')
            page.reload()
            expect(page.locator('a.nav-link[href$="#tour"]')).to_have_attribute('aria-current', 'location')
            menu_link(page, '[data-home-overview]').click()
            expect(overview).to_have_attribute('aria-current', 'page')
            expect(page.locator('main h1')).to_be_focused()
            assert page.url == f'{base}/{locale}'
            page.set_viewport_size({'width': 1440, 'height': 1000})
            menu_link(page, '[data-on-click="navigate(\'web_forms\')"]').click()
            expect(page.locator('main h1')).to_be_focused()
            expect(page.locator('.example-preview')).to_be_visible()
            # The same lesson must work on refresh, with server content.
            url = page.url
            page.reload()
            expect(page.locator('main h1')).to_be_visible()
            assert page.url.rstrip('/') == url.rstrip('/')
            if screenshots and not locale:
                page.screenshot(path=str(screenshots / 'lesson-desktop.png'))
            menu_link(page, 'a.nav-link[href$="#quickstart"]').click()
            expect(page.locator('main h1')).to_have_text(headline)
            expect(page.locator('#quickstart')).to_be_focused()
            assert page.url == f'{base}/{locale}#quickstart'
            page.go_back()
            expect(page.locator('main')).to_have_attribute('data-route', 'web_forms')
            page.go_forward()
            expect(page.locator('a.nav-link[href$="#quickstart"]')).to_have_attribute('aria-current', 'location')
            command = page.locator('.command-block').first
            command.locator('.command-copy').click()
            assert page.evaluate('navigator.clipboard.readText()') == command.locator('code').text_content()
            with page.expect_download() as event:
                page.locator('a[download="app.rune"]').click()
            assert Path(event.value.path()).read_text() == (ROOT / 'teaching_website/content/quickstart/app.rune').read_text()
            page.locator('.hero-actions .cta').click()
            expect(page.locator('#sandbox')).to_be_focused()
            assert 70 <= page.locator('#sandbox').bounding_box()['y'] <= 180
            editor = page.locator('#sandbox-editor')
            original = editor.input_value()
            page.locator('#run-button').click()
            expect(page.locator('#sandbox-output .api-explorer')).to_be_visible()
            page.locator('#sandbox-output .api-explorer button').click()
            expect(page.locator('#sandbox-output')).to_contain_text('200')
            editor.fill(original + '\n# draft edit\n')
            expect(page.locator('#sandbox-edit-status')).to_be_visible()
            page.locator('.sandbox-reset').click()
            expect(editor).to_have_value(original)
            expect(editor).to_be_focused()
            expect(page.locator('#sandbox-edit-status')).to_be_hidden()
            expect(page.locator('#sandbox-output .api-explorer')).to_have_count(0)
            # Reset must win over an Apply that is still awaiting the emulator.
            reset_output = page.evaluate('''async () => {
                const pending = runSandbox(document.querySelector('#run-button'));
                resetSandbox(document.querySelector('.sandbox-reset'));
                await pending;
                return document.querySelector('#sandbox-output').textContent;
            }''')
            assert reset_output == page.evaluate('runeWebApp.state.i18n.Sandbox.reset_ready')
            print(locale or 'en/', 'home, mobile CTA, menu, skip, focus, history, anchors, lazy load, refresh, copy and download passed', flush=True)
        for locale in ['', 'es/', 'fr/']:
            for route in ['games', 'vectworms', 'studio']:
                page.set_viewport_size({'width': 1440, 'height': 1000})
                page.goto(f'{base}/{locale}{route}/')
                page.evaluate('scrollTo(0, 0)')
                box = page.locator('.example-preview').bounding_box()
                assert 0 < box['y'] < 800, (locale, route, box)
                expect(page.locator('.features-grid')).to_be_hidden()
                intro = '.tool-header-bar' if route == 'studio' else '.showcase-intro'
                expect(page.locator(f'{intro} + .web-example')).to_be_visible()
                if screenshots and not locale and route == 'studio':
                    page.screenshot(path=str(screenshots / 'studio-demo-first.png'))
                page.set_viewport_size({'width': 390, 'height': 844})
                assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1'), (locale, route)
        print('All showcases put the live demo before optional explanations on desktop and mobile', flush=True)
        page.set_viewport_size({'width': 1440, 'height': 1000})
        page.goto(base + '/studio/')
        page.locator('.language-summary').click()
        page.locator('.language-link', has_text='Français').click()
        expect(page).to_have_url(base + '/fr/studio/')
        expect(page.locator('html')).to_have_attribute('lang', 'fr')
        expect(page.locator('main')).to_have_attribute('data-route', 'studio')
        app_parts = ROOT / 'examples/rune-web/tools/studio/parts'
        expect(page.locator('.source-file')).to_have_count(len(list(app_parts.rglob('*.rune'))) + 1)
        preview = page.locator('.example-preview')
        assert {'allow-scripts', 'allow-same-origin'} <= set(preview.get_attribute('sandbox').split())
        studio = preview.element_handle().content_frame()
        expect(studio.get_by_label('Song title')).to_have_value('Glass Circuit')
        studio.wait_for_function('window.runeWebApp != null')
        tempo = studio.locator('body').evaluate('() => runeWebApp.state.tempo')
        assert tempo == 114
        studio.get_by_role('button', name='Mixer', exact=True).click()
        expect(studio.get_by_role('switch', name='Enable Filter on Master')).to_be_checked()
        studio.get_by_role('button', name='Piano roll', exact=True).click()
        studio.get_by_role('button', name='+4', exact=True).click()
        studio.locator('[data-on-click="saveToStorage"]').click()
        studio.get_by_role('button', name='+4', exact=True).click()
        studio.get_by_label("Open song").select_option("reload_saved")
        assert studio.locator('body').evaluate('() => runeWebApp.state.tempo') == tempo + 4
        with page.expect_download() as exported:
            studio.locator('[data-on-click="exportRune"]').click()
        song = Path(exported.value.path()).read_text()
        assert '@Music/glass_circuit' in song and f'tempo = {tempo + 4}' in song
        print('Studio Save/Load works in the embedded preview and EXPORT .RUNE downloads the song', flush=True)
        # Destination links keep a useful URL for native new-tab navigation.
        with context.expect_page() as event:
            menu_link(page, '[data-on-click="navigate(\'web_components\')"]').click(button='middle')
        new_tab = event.value
        new_tab.wait_for_load_state()
        expect(new_tab.locator('main')).to_have_attribute('data-route', 'web_components')
        assert '/fr/web_components' in new_tab.url
        new_tab.close()
        page.goto(base + '/builtins/')
        label = page.locator('label[for="builtin-search"]').inner_text()
        expect(page.get_by_label(label, exact=True)).to_have_attribute('type', 'search')
        page.goto(base + '/not-a-page')
        expect(page.locator('main h1')).to_have_text('Page not found')
        page.locator('main a').click()
        expect(page.locator('main')).to_have_attribute('data-route', 'home')
        page.goto(base + '/fr/not-a-page')
        expect(page.locator('.not-found a')).to_have_attribute('href', '/fr/')
        page.locator('.not-found a').click()
        expect(page.locator('html')).to_have_attribute('lang', 'fr')
        expect(page.locator('main')).to_have_attribute('data-route', 'home')
        for broken in ['es/es', 'es/fr', 'fr/fr', 'fr/es']:
            page.goto(base + '/' + broken)
            page.locator('.language-summary').click()
            spanish = page.locator('.language-link', has_text='Español')
            expect(spanish).to_have_attribute('href', '/es/')
            spanish.click()
            expect(page.locator('html')).to_have_attribute('lang', 'es')
            expect(page.locator('main')).to_have_attribute('data-route', 'home')
        assert not errors, errors
        print('Language switch keeps Studio; native new-tab links and not-found recovery passed', flush=True)
        context.close()
        browser.close()


def run(directory, screenshots):
    check_starter(directory)
    with preview(directory) as base:
        check(base, directory, screenshots)
        check_learn_paths(base)
        check_game_previews(base)
        check_release_archive(base)


def check_learn_paths(base):
    titles = (
        ('', 'Learn Vectrune', 'Game engines', 'Experimental app types'),
        ('es/', 'Aprende Vectrune', 'Motores de juegos', 'Tipos de aplicación experimentales'),
        ('fr/', 'Apprendre Vectrune', 'Moteurs de jeu', 'Types d’application expérimentaux'),
    )
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page(viewport={'width': 390, 'height': 844})
        for locale, overview, engines, experimental in titles:
            page.goto(f'{base}/{locale}learn/')
            expect(page.locator('main h1')).to_have_text(overview)
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            page.evaluate('window.learnNavigationProbe = true')
            page.locator('main a[href$="/game-engines/"]').click()
            expect(page.locator('main h1')).to_have_text(engines)
            expect(page.locator('main').get_by_role('heading', level=2)).to_contain_text(
                ['Rune-Web', 'Pixel 2D', 'Sprite2D', 'Pixel 3D', 'ASCII Animator'],
            )
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            menu_link(page, 'a[href$="experimental"]').click()
            expect(page.locator('main h1')).to_have_text(experimental)
            expect(page.locator('main').get_by_role('heading', level=2)).to_have_text(['VectorMetal', 'Tiny Rune'])
            assert page.evaluate('window.learnNavigationProbe')
            page.reload()
            expect(page.locator('main h1')).to_have_text(experimental)
            assert '%i18n.' not in page.locator('main').inner_text()
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            menu_link(page, f'a[href="/{locale}rest_get"]').click()
            expect(page.locator('main')).to_have_attribute('data-route', 'rest_get')
            for route in ('rest_post', 'rest_validation'):
                next_lesson = page.locator('main .learn-next a')
                expect(next_lesson).to_have_attribute('href', f'/{locale}{route}/')
                next_lesson.click()
                expect(page.locator('main')).to_have_attribute('data-route', route)
        browser.close()
    print('Learn paths, localized engine and experimental guides, and lazy navigation passed', flush=True)


def check_release_archive(base):
    data = json.loads(SOURCE.read_text(encoding='utf-8'))
    archive = release_archive(data)
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page(viewport={'width': 390, 'height': 844})
        for prefix, title in (('', 'Release history'), ('/es', 'Historial de versiones'),
                              ('/fr', 'Historique des versions')):
            page.goto(f'{base}{prefix}/')
            page.locator(f'.dev-banner-link[href="{prefix}/releases"]').click()
            expect(page.locator('main h1')).to_have_text(title)
            expect(page.locator('main h1')).to_be_focused()
            expect(page.locator('.release-entry h2')).to_have_text([item['tag'] for item in archive])
            expect(page.locator('.release-archive-header a')).to_have_attribute('href', f'{GITHUB}/releases')
            for item in archive:
                row = page.locator(f'.release-entry[id="{item["tag"]}"]')
                expected_links = [f'{prefix}/artifacts/', f'{prefix}/artifacts/authoring/'] if item['catalog_links'] else []
                expected_links.extend(url for url in (item['notes_url'], item['url']) if url)
                links = row.get_by_role('link')
                expect(links).to_have_count(len(expected_links))
                for link, url in zip(links.all(), expected_links):
                    expect(link).to_have_attribute('href', url)
                if item['date']:
                    expect(row.locator('time')).to_have_attribute('datetime', item['date'])
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            page.reload()
            expect(page.locator('main h1')).to_have_text(title)
        browser.close()
    print('Release history renders all JSON entries and their GitHub destinations in all three locales', flush=True)


def check_game_previews(base):
    games = ['glowtide-aquarium', 'neon-circuit', 'dog-walker', 'games', 'vectworms', 'monster-city', 'vect-breach',
             'rune-crypt', 'skybound-2', 'starfall', 'marble-run']
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        desktop = browser.new_page(viewport={'width': 1440, 'height': 900})
        desktop.goto(base + '/')
        desktop.locator('[data-menu-category="games"] summary').click()
        preview = desktop.locator('.menu-panel-games .game-preview')
        count = preview.locator('.game-preview-count')
        expect(count).to_have_text(f'2 / {len(games)}', timeout=9000)
        preview.get_by_role('button', name='Pause slideshow').click()
        expect(preview.get_by_role('button', name='Play slideshow')).to_be_visible()
        preview.get_by_role('button', name='Previous game').click()
        expect(count).to_have_text(f'1 / {len(games)}')
        preview.get_by_role('button', name='Previous game').click()
        expect(count).to_have_text(f'{len(games)} / {len(games)}')

        phone = browser.new_page(
            viewport={'width': 390, 'height': 844}, has_touch=True, reduced_motion='reduce',
        )
        phone.goto(base + '/es/games/')
        preview = phone.locator('main .game-preview')
        preview.scroll_into_view_if_needed()
        expect(preview.get_by_role('button', name='Iniciar la presentación')).to_be_visible()
        visible = preview.locator('.game-preview-slide:visible')
        for index, game in enumerate(games):
            expect(visible).to_have_attribute('href', f'/es/{game}')
            image = visible.locator('img')
            expect(image).to_be_visible()
            phone.wait_for_function('''async href => {
                const slide = document.querySelector('main .game-preview-slide:not([hidden])');
                const image = slide?.querySelector('img');
                if (slide?.getAttribute('href') !== href || !image?.complete || !image.naturalWidth) return false;
                return image.decode().then(() => true, () => false);
            }''', arg=f'/es/{game}')
            if index < len(games) - 1:
                preview.get_by_role('button', name='Juego siguiente').tap()
        visible.tap()
        expect(phone.locator('main')).to_have_attribute('data-route', 'marble-run')
        browser.close()
    print('Game previews rotate automatically and support pause, wrapping, reduced motion and localized game links', flush=True)


def check_hosting_prefix():
    with tempfile.TemporaryDirectory(prefix='vectrune-subpath-') as folder:
        directory = Path(folder) / 'guide'
        build_site(directory, ROOT / 'target/debug/vectrune', base='/guide/', selected_routes=['web_forms'])
        with preview(directory, '/guide/') as base:
            with sync_playwright() as playwright:
                browser = playwright.chromium.launch()
                page = browser.new_page()
                page.goto(base + '/fr/')
                runtime = page.locator('script[src^="/guide/assets/runtime/rune-web."]')
                expect(runtime).to_have_count(1)
                shared_url = runtime.get_attribute('src')
                expect(page.locator('main')).to_have_attribute('data-route', 'home')
                link = menu_link(page, '[data-on-click="navigate(\'web_forms\')"]')
                expect(link).to_have_attribute('href', '/guide/fr/web_forms')
                link.click()
                expect(page.locator('main h1')).to_be_focused()
                assert page.url == base + '/fr/web_forms'
                page.reload()
                expect(page.locator('main')).to_have_attribute('data-route', 'web_forms')
                expect(page.locator('html')).to_have_attribute('lang', 'fr')
                page.locator('.language-summary').click()
                page.locator('.language-link', has_text='English').click()
                expect(page).to_have_url(base + '/web_forms/')
                expect(page.locator('html')).to_have_attribute('lang', 'en-us')
                expect(runtime).to_have_attribute('src', shared_url)
                page.wait_for_function('window.runeWebApp != null')
                expect(page.locator('link[href^="/guide/assets/shell/teaching."]')).to_have_count(1)
                expect(page.locator('script[src^="/guide/assets/shell/locale."]')).to_have_count(1)
                expect(page.locator('.example-preview[src^="/guide/assets/previews/"]')).to_have_count(1)
                expect(page.frame_locator('.example-preview').get_by_label('Your name')).to_be_visible()
                page.goto(base + '/assets/games/star-viper/index.html')
                icon = page.locator('head link[rel="icon"]')
                expect(icon).to_have_count(1)
                assert icon.evaluate('(link) => link.href') == base + '/assets/rune-logo-small.png'
                assert page.request.get(base + '/assets/rune-logo-small.png').ok
                expect(page.locator('script[src^="/guide/assets/runtime/rune-sprite2d."]')).to_have_count(1)
                expect(page.locator('html')).to_have_attribute('data-rune-game-state', 'ready')
                browser.close()
            print('Static hosting prefix preserves routes, refresh, assets and language switching', flush=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    destination = parser.add_mutually_exclusive_group()
    destination.add_argument('--site-dir', type=Path)
    destination.add_argument('--url', help='Check a deployed site, including its public route inventory')
    parser.add_argument('--screenshots', type=Path)
    args = parser.parse_args()
    if args.screenshots:
        args.screenshots.mkdir(parents=True, exist_ok=True)
    if args.url:
        with tempfile.TemporaryDirectory(prefix='vectrune-live-smoke-') as directory:
            with urlopen(args.url.rstrip('/') + '/routes.json') as response:
                Path(directory, 'routes.json').write_bytes(response.read())
            check(args.url.rstrip('/'), Path(directory), args.screenshots)
    elif args.site_dir:
        run(args.site_dir.resolve(), args.screenshots)
    else:
        with tempfile.TemporaryDirectory(prefix='vectrune-teaching-ux-') as directory:
            build_site(Path(directory), ROOT / 'target/debug/vectrune')
            run(Path(directory), args.screenshots)
    if not args.url:
        check_hosting_prefix()
