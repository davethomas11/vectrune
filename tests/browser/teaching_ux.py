"""Check teaching-site UX against the same static routes used by deployment.

Build the CLI first. Run with --site-dir to reuse a generated site.
"""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import re
import socket
import subprocess
import sys
import tempfile
import time
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

from playwright.sync_api import expect, sync_playwright
from site_menu import menu_link
from rune_web_guide import ROOT

sys.path.insert(0, str(ROOT / 'teaching_website'))
from build_site import build_site
from release_metadata import GITHUB, SOURCE, release_archive

ENGINE_PRACTICE = (
    ('rune-web', 'Rune-Web', 'firefly-tap', 'Firefly Tap'),
    ('pixel-2d', 'Pixel 2D', 'moon-basket', 'Moon Basket'),
    ('sprite2d', 'Sprite2D', 'kite-courier', 'Kite Courier'),
    ('pixel-3d', 'Pixel 3D', 'beacon-garden', 'Beacon Garden'),
    ('ascii-animator', 'ASCII Animator', 'comet-sweep', 'Comet Sweep'),
    ('ascii3d', 'Ascii3D', 'lantern-maze', 'Lantern Maze'),
)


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
                if width <= 640:
                    expect(page.locator('.site-header .brand-name')).to_be_hidden()
                    logo_box = page.locator('.site-header .brand-logo').bounding_box()
                    pill_box = page.locator('.site-header .header-version-pill').bounding_box()
                    assert logo_box['x'] + logo_box['width'] <= pill_box['x'], (locale, width, logo_box, pill_box)
                if width == 390:
                    for inner_sel in ('.home-studios .section-heading', '.home-studios-grid', '.home-showcase .section-heading', '.home-showcase-grid'):
                        inner_box = page.locator(inner_sel).bounding_box()
                        assert inner_box['x'] >= 12 and inner_box['x'] + inner_box['width'] <= width - 12, (locale, inner_sel, inner_box)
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
                    panel = page.locator('.menu-panel-learn')
                    expect(panel).to_be_visible()
                    expect(panel.locator('.nav-group > h3')).to_have_count(3)
                    for destination in ('learn', '#quickstart', 'documents', 'rune_web', 'rest', 'learn/audio', 'experimental'):
                        expect(panel.locator(f'a[href="/{locale}{destination}"]')).to_be_visible()
                    groups = panel.locator('.nav-disclosure')
                    expect(panel.locator('.nav-disclosure[open]')).to_have_count(0)
                    engine_group = panel.locator('[data-engine-group]')
                    engine_menus = engine_group.locator('[data-engine-menu]')
                    expect(engine_menus).to_have_count(6)
                    expect(panel.locator('[data-engine-menu] > summary:visible')).to_have_count(0)
                    parent_summary = engine_group.locator(':scope > summary')
                    parent_summary.press('Enter')
                    expect(engine_group.locator(f'a[href="/{locale}game-engines"]')).to_be_visible()
                    expect(engine_menus.locator('summary:visible')).to_have_count(6)
                    engines = engine_group.locator('[data-engine-menu="sprite2d"]')
                    engines.locator('summary').press('Enter')
                    expect(engines.locator(f'a[href="/{locale}game-engines/sprite2d/systems/#sections"]')).to_be_visible()
                    page.keyboard.press('Escape')
                    expect(engines.locator('.nav-disclosure-links')).to_be_hidden()
                    expect(parent_summary).to_be_visible()
                    page.keyboard.press('Escape')
                    expect(parent_summary).to_be_focused()
                    expect(engine_menus.locator('summary:visible')).to_have_count(0)
                    lessons = groups.filter(has=page.locator(f'a[href="/{locale}rest_get"]'))
                    rest_overview = lessons.locator('xpath=preceding-sibling::*[1]')
                    expect(rest_overview).to_have_attribute('href', f'/{locale}rest')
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
            expect(page.locator('.menu-panel-learn [data-engine-group] > summary')).to_be_in_viewport()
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
        check_engine_sections(base)
        check_practice_games(base)
        if 'compiler' in json.loads((directory / 'assets/practice/firefly-tap.json').read_text()):
            check_compiled_practice(base)
        else:
            check_practice_editor(base)
        check_ascii_demos(base)
        check_game_previews(base)
        check_release_archive(base)


def check_learn_paths(base):
    titles = (
        ('', 'Learn Vectrune', 'Game engines', 'Experimental app types', 'Edit Rune source'),
        ('es/', 'Aprende Vectrune', 'Motores de juegos', 'Tipos de aplicación experimentales', 'Editar código Rune'),
        ('fr/', 'Apprendre Vectrune', 'Moteurs de jeu', 'Types d’application expérimentaux', 'Modifier le code Rune'),
    )
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page(viewport={'width': 390, 'height': 844})
        for locale, overview, engines, experimental, editor_label in titles:
            page.goto(f'{base}/{locale}learn/')
            expect(page.locator('main h1')).to_have_text(overview)
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            page.evaluate('window.learnNavigationProbe = true')
            page.locator('main a[href$="/game-engines/"]').click()
            expect(page.locator('main h1')).to_have_text(engines)
            assert page.evaluate('window.learnNavigationProbe')
            expect(page.locator('main .engine-lesson h2')).to_have_text([chapter[1] for chapter in ENGINE_PRACTICE])
            for anchor, _, slug, _ in ENGINE_PRACTICE:
                lesson = page.locator(f'#{anchor}')
                assert '%i18n.' not in lesson.inner_text()
                expect(lesson.locator('a[href*="/docs/"]')).to_be_visible()
                for phase in ('systems', 'practice'):
                    route = f'game-engines/{anchor}/{phase}'
                    link = lesson.locator(f'a[href="/{locale}{route}/"]')
                    expect(link).to_be_visible()
                    response = page.request.get(f'{base}/{locale}{route}/')
                    html = response.text()
                    assert response.ok and 'engine-lessons' in html, (locale, route)
                    if phase == 'practice':
                        assert f'/assets/practice/{slug}.rune' in html, (locale, route)
                        assert f'<summary>{editor_label}</summary>' in html, (locale, route)
                        assert f'aria-label="{editor_label}"' in html, (locale, route)
            for path in page.locator('main a[href]').evaluate_all(
                '(links) => links.map(link => link.getAttribute("href")).filter(path => path.startsWith("/"))'
            ):
                assert page.request.get(base + path).ok, (locale, path)
            page.locator('main .document-toc a[href="#sprite2d"]').click()
            expect(page.locator('#sprite2d')).to_be_focused()
            chapter_url = urlsplit(page.url)
            assert chapter_url.path.rstrip('/') == f'/{locale}game-engines'
            assert chapter_url.fragment == 'sprite2d'
            page.reload()
            expect(page.locator('#sprite2d')).to_be_focused()
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            page.locator(f'#sprite2d a[href="/{locale}game-engines/sprite2d/systems/"]').click()
            expect(page.locator('main h1')).to_be_focused()
            expect(page.locator('main')).to_have_attribute('data-route', 'game-engines/sprite2d/systems')
            expect(page.locator('main .engine-lesson section h2')).to_have_count(4)
            expect(page.locator('.engine-system-steps section').first.locator('p code.section-mention')).to_have_text(
                ['@Sprite', '@Animation/kite', '@Scene'],
            )
            expect(page.locator('#sections a.engine-section-link').first).to_have_css('text-decoration-line', 'none')
            expect(page.locator('#sections a.engine-section-link').first).to_have_css('font-family', re.compile('monospace'))
            expect(page.locator('#sections .engine-section-links li').first).to_have_css('margin-bottom', '0px')
            expect(page.locator('#sections .engine-section-reference a')).to_have_css('text-decoration-line', 'underline')
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            page.locator('main .learn-next a').click()
            expect(page.locator('main')).to_have_attribute('data-route', 'game-engines/sprite2d/practice')
            expect(page.locator('main h1')).to_have_text('Kite Courier')
            expect(page.locator('main .command-block code')).to_contain_text('kite-courier.rune -o html')
            page.locator('.practice-source summary').click()
            expect(page.locator('.practice-source textarea')).to_be_editable()
            page.locator('#sections a[href$="/sections/cutscene/"]').click()
            expect(page.locator('main h1')).to_have_text('@Cutscene')
            expect(page.locator('main code.language-rune')).to_contain_text('@Cutscene/cut_orbital')
            docs = page.locator('main a[href$="/docs/library/games/#sprite2d-cutscene"]')
            expect(docs).to_be_visible()
            docs.click()
            expect(page.locator('#sprite2d-cutscene')).to_be_in_viewport()
            page.go_back()
            expect(page.locator('main h1')).to_have_text('@Cutscene')
            menu_link(page, f'a[href="/{locale}learn/audio"]').click()
            expect(page.locator('main h1')).to_be_focused()
            expect(page.locator('main .language-rune')).to_contain_text('@Percussion/step')
            page.locator('main .learn-next a').click()
            expect(page.locator('main')).to_have_attribute('data-route', 'learn/sound')
            expect(page.locator('main .language-rune').last).to_contain_text('@AsciiTone/confirm')
            page.evaluate('window.learnNavigationProbe = true')
            menu_link(page, 'a[href$="experimental"]').click()
            expect(page.locator('main h1')).to_have_text(experimental)
            expect(page.locator('main').get_by_role('heading', level=2)).to_have_text(['VectorMetal', 'Tiny Rune'])
            assert page.evaluate('window.learnNavigationProbe')
            page.reload()
            expect(page.locator('main h1')).to_have_text(experimental)
            assert '%i18n.' not in page.locator('main').inner_text()
            assert page.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
            page.locator('main a[href="#tiny-rune"]').click()
            expect(page.locator('#tiny-rune')).to_be_focused()
            expect(page.locator('#tiny-rune .command-block code')).to_contain_text('examples/health.rune')
            menu_link(page, f'a[href="/{locale}rest_get"]').click()
            expect(page.locator('main')).to_have_attribute('data-route', 'rest_get')
            for route in ('rest_post', 'rest_validation'):
                next_lesson = page.locator('main .learn-next a')
                expect(next_lesson).to_have_attribute('href', f'/{locale}{route}/')
                next_lesson.click()
                expect(page.locator('main')).to_have_attribute('data-route', route)
            if not locale:
                page.locator('#run-button').click()
                request = page.locator('#sandbox-output .api-explorer')
                result = page.locator('#sandbox-output .terminal')
                for price, expected in (
                    (3, 'Product validated successfully'),
                    (0, 'Price must be greater than zero'),
                    ('invalid', 'Field price must be a number'),
                ):
                    request.locator('textarea').fill(json.dumps({'title': 'Cup', 'price': price}))
                    request.locator('button').click()
                    expect(result).to_contain_text(expected)
        browser.close()
    print('Learn paths, localized engine lessons, chapter links, experimental guides, and lazy navigation passed', flush=True)


def check_engine_sections(base):
    sections = sorted((ROOT / 'teaching_website/content/game-engines/sections').glob('*.rune'))
    references = {}
    for locale in ('', 'es/', 'fr/'):
        for sample in sections:
            route = f'game-engines/sections/{sample.stem}'
            with urlopen(f'{base}/{locale}{route}/') as response:
                body = response.read().decode()
            main = body.split('<main', 1)[1].split('</main>', 1)[0]
            assert f'data-route="{route}"' in main, (locale, route)
            section_name = sample.read_text().splitlines()[0].split('/', 1)[0].split()[0]
            assert re.search(r'<h1[^>]*>' + re.escape(section_name) + '</h1>', main), (locale, route)
            reference, = re.findall(r'href="([^"]*/docs/library/[^"]+#[^"]+)"', main)
            path, anchor = reference.split('#', 1)
            if path not in references:
                with urlopen(base + path) as response:
                    references[path] = response.read().decode()
            assert f'id="{anchor}"' in references[path], reference
    print(f'All {len(sections)} engine section lessons link to exact documentation entries in three locales', flush=True)


def check_practice_editor_caret(page, source):
    for zoom in (1, 1.25, 1.5):
        check_object_literal_caret(page, source, zoom)
    source.evaluate('area => { area.parentElement.style.zoom = ""; area.style.borderRight = ""; area.style.borderBottom = ""; }')


def check_object_literal_caret(page, source, zoom):
    source.evaluate('(area, zoom) => { area.parentElement.style.zoom = zoom; }', zoom)
    source.scroll_into_view_if_needed()
    # Reserve scrollbar space even when headless Chromium uses overlay scrollbars.
    source.evaluate('''area => {
        area.style.borderRight = '16px solid transparent';
        area.style.borderBottom = '16px solid transparent';
        area.scrollTo(area.scrollWidth, area.scrollHeight);
    }''')
    page.wait_for_function('''() => {
        const area = document.querySelector('.practice-source textarea');
        const mirror = area.previousElementSibling;
        const transform = new DOMMatrix(getComputedStyle(mirror.querySelector('code')).transform);
        return area.scrollLeft > 0 && area.scrollTop > 0 &&
            area.clientWidth === mirror.clientWidth && area.clientHeight === mirror.clientHeight &&
            Math.abs(area.scrollLeft + transform.m41) < 0.01 &&
            Math.abs(area.scrollTop + transform.m42) < 0.01;
    }''')
    point = source.evaluate('''area => {
        const code = area.previousElementSibling.querySelector('code');
        const token = code.querySelector('.token.property');
        if (getComputedStyle(token).fontWeight !== getComputedStyle(area).fontWeight) {
            throw new Error('Highlighted object keys use a different font weight');
        }
        const offset = area.value.lastIndexOf('green gate') + 'green '.length;
        const walker = document.createTreeWalker(code, NodeFilter.SHOW_TEXT);
        let start = 0;
        while (walker.nextNode()) {
            const node = walker.currentNode;
            if (start + node.length > offset) {
                const range = new Range();
                range.setStart(node, offset - start);
                range.collapse(true);
                const rect = range.getBoundingClientRect();
                return { offset, x: rect.x, y: rect.y + rect.height / 2 };
            }
            start += node.length;
        }
        throw new Error('Could not find the object literal in the highlighted text');
    }''')
    page.mouse.click(point['x'] + 0.2, point['y'])
    assert source.evaluate('area => area.selectionStart') == point['offset']


def check_practice_games(base):
    sources = ROOT / 'examples/games/engine_practice'
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page(viewport={'width': 390, 'height': 844})
        for engine, _, slug, name in ENGINE_PRACTICE:
            page.goto(f'{base}/game-engines/{engine}/practice/')
            expect(page.locator('main h1')).to_have_text(name)
            download = page.locator(f'a[download="{slug}.rune"]')
            expect(download).to_have_attribute('href', f'/assets/practice/{slug}.rune')
            source = page.request.get(base + download.get_attribute('href'))
            assert source.ok and source.body() == (sources / f'{slug}.rune').read_bytes()
            page.locator('.practice-source summary').click()
            editor = page.locator('.practice-source textarea')
            expect(editor).to_be_editable()
            expect(editor).to_have_value(source.text())
            expect(page.locator('.practice-source .editor-highlight .token.section-type').first).to_be_visible()
            if engine == 'ascii3d':
                expect(page.locator('.practice-frame')).to_have_count(0)
                expect(page.locator('main .command-block code')).to_contain_text('ascii run lantern-maze.rune')
                continue
            frame = page.locator('.practice-frame')
            frame.scroll_into_view_if_needed()
            demo = frame.content_frame
            if engine == 'rune-web':
                demo.get_by_role('button', name='New round').click()
                demo.get_by_role('button', name='Catch the firefly').click()
                expect(demo.get_by_role('status')).to_contain_text('Caught 1')
            elif engine == 'ascii-animator':
                check_practice_editor_caret(page, editor)
                canvas = demo.locator('canvas')
                expect(canvas).to_have_attribute('data-tick', '0')
                demo.get_by_role('button', name='Play', exact=True).click()
                expect(canvas).not_to_have_attribute('data-tick', '0')
            else:
                expect(demo.locator('html')).to_have_attribute('data-rune-game-state', 'ready')
                demo.get_by_role('button', name='Start', exact=True).click()
                expect(frame).to_be_in_viewport()
                expect(demo.locator('canvas')).to_be_focused()
                if engine == 'pixel-3d':
                    game = page.frame(url=f'{base}/assets/practice/{slug}.html')
                    assert game
                    def overlay_is_empty():
                        return game.evaluate('''() => {
                            const game = __RunePixel3D;
                            game.raycaster.renderOverlay(game.frameHud(game.renderState()));
                            return game.raycaster.buffer.every(pixel => pixel === 0);
                        }''')
                    assert overlay_is_empty()
                    page.keyboard.down('ArrowUp')
                    expect(demo.get_by_role('status')).to_have_text('Seed collected!', timeout=8000)
                    page.keyboard.up('ArrowUp')
                    assert overlay_is_empty()
                else:
                    host = '__RunePixel' if engine == 'pixel-2d' else '__RuneSprite2D'
                    game = page.frame(url=f'{base}/assets/practice/{slug}.html')
                    assert game
                    game.wait_for_function(
                        'host => window[host]?.app.state.score > 0',
                        arg=host, polling=50, timeout=10000,
                    )
        browser.close()

    keys = (
        ['ArrowUp'] * 8 + ['ArrowLeft'] * 3 + ['ArrowUp'] * 12 +
        ['ArrowRight'] * 3 + ['ArrowUp'] * 4 + ['ArrowLeft'] * 3 +
        ['ArrowUp'] * 12 + ['ArrowLeft'] * 3 + ['ArrowUp'] * 4
    )
    result = subprocess.check_output([
        str(ROOT / 'target/debug/vectrune'), 'ascii', 'run', str(sources / 'lantern-maze.rune'),
        '--plain', '--frames', str(len(keys)), '--keys', ','.join(keys),
    ], text=True, timeout=10)
    assert 'LANTERN FOUND!' in result
    print('Five original browser practice games play and the downloadable Lantern Maze reaches its terminal goal', flush=True)


def check_practice_editor(base):
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page(viewport={'width': 390, 'height': 844})
        page.goto(base + '/game-engines/rune-web/practice/')
        editor = page.locator('.practice-source')
        editor.locator('summary').click()
        source = editor.locator('textarea')
        expect(source).to_be_editable()
        highlight = editor.locator('.editor-highlight')
        expect(highlight.locator('.token.section-type', has_text='Logic')).to_be_visible()
        expect(source).to_have_css('color', 'rgba(0, 0, 0, 0)')
        starter = source.input_value()
        assert highlight.locator('code').text_content() == starter + '\n'
        source.evaluate('(area) => area.scrollTo(50, 100)')
        page.wait_for_function('''() => {
            const area = document.querySelector('.practice-source textarea');
            const overlay = area.previousElementSibling;
            const transform = new DOMMatrix(getComputedStyle(overlay.querySelector('code')).transform);
            return area.scrollTop > 0 && area.scrollLeft > 0 &&
                Math.abs(area.scrollLeft + transform.m41) < 0.01 &&
                Math.abs(area.scrollTop + transform.m42) < 0.01;
        }''')
        changes = starter.replace('round_ticks = 100', 'round_ticks = 60').replace('#ffdf70', '#9ce7ff')
        source.fill(changes)
        expect(highlight.locator('.token.number', has_text=re.compile('^60$')).first).to_be_visible()
        run = editor.get_by_role('button', name='Run edits')
        run.click()
        frame = page.locator('.practice-frame')
        expect(frame).to_have_attribute('src', re.compile(r'edit\.round_ticks=60'))
        demo = frame.content_frame
        demo.get_by_role('button', name='New round').click()
        expect(demo.get_by_role('status')).to_contain_text('6 seconds left')
        expect(demo.get_by_role('button', name='Catch the firefly')).to_have_css('background-color', 'rgb(156, 231, 255)')

        applied_url = frame.get_attribute('src')
        source.fill(changes.replace('round_ticks = 60', 'round_ticks = 0'))
        run.click()
        expect(editor.get_by_role('status')).to_contain_text('round_ticks')
        expect(frame).to_have_attribute('src', applied_url)
        unsupported = changes.replace('click=catch', 'click=start')
        source.fill(unsupported)
        run.click()
        expect(editor.get_by_role('status')).to_contain_text('Download this draft')
        expect(frame).to_have_attribute('src', applied_url)

        page.reload()
        expect(frame).to_have_attribute('src', re.compile(r'edit\.round_ticks=60'))
        editor.locator('summary').click()
        expect(source).to_have_value(unsupported)
        assert highlight.locator('code').text_content() == unsupported + '\n'
        editor.get_by_role('button', name='Reset source').click()
        expect(source).to_have_value(starter)
        assert highlight.locator('code').text_content() == starter + '\n'
        expect(frame).not_to_have_attribute('src', re.compile(r'edit\.round_ticks='))

        page.goto(base + '/game-engines/ascii3d/practice/')
        editor.locator('summary').click()
        expect(source).to_be_editable()
        changes = source.input_value().replace('stride = 0.25', 'stride = 0.4')
        source.fill(changes)
        expect(editor.get_by_role('button', name='Run edits')).to_have_count(0)
        with page.expect_download() as event:
            editor.get_by_role('button', name='Download edits').click()
        assert event.value.suggested_filename == 'lantern-maze.rune'
        assert Path(event.value.path()).read_text() == changes
        browser.close()
    print('Practice editor applies and retains valid preview values, rejects unsupported preview edits, and downloads terminal source', flush=True)


def check_compiled_practice(base):
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page(viewport={'width': 390, 'height': 844})
        for engine, _, _, name in ENGINE_PRACTICE:
            if engine == 'ascii3d':
                continue
            page.goto(f'{base}/game-engines/{engine}/practice/')
            editor = page.locator('.practice-source')
            editor.locator('summary').click()
            source = editor.locator('textarea')
            expect(source).to_be_editable()
            compiler_note = editor.locator('[data-practice-compiler-note]')
            expect(compiler_note).to_be_visible()
            expect(compiler_note).to_contain_text('Rune compiler built for WebAssembly')
            starter = source.input_value()
            edited = starter.replace(name, name + ' Edited')
            if engine == 'rune-web':
                edited = edited.replace('score += 1', 'score += 3')
            elif engine != 'ascii-animator':
                edited = edited.replace('"Start"', '"Begin practice"')
            source.fill(edited)
            run = editor.get_by_role('button', name='Run edits')
            overlay = page.locator('[data-practice-build-overlay]')
            if engine == 'rune-web':
                overlay.evaluate('''dialog => {
                    window.previewProgress = [];
                    const status = dialog.querySelector('[role=status]');
                    new MutationObserver(records => {
                        for (const record of records) {
                            for (const node of record.addedNodes) {
                                window.previewProgress.push([node.textContent, dialog.open]);
                            }
                        }
                    }).observe(status, { childList: true });
                }''')
            run.click()
            expect(editor.get_by_role('status')).to_have_text('Preview restarted with your changes.', timeout=20000)
            expect(overlay).to_be_hidden()
            frame = page.locator('.practice-frame')
            expect(frame).to_have_attribute('sandbox', 'allow-scripts')
            expect(frame).to_be_in_viewport()
            demo = frame.content_frame
            if engine == 'rune-web':
                assert page.evaluate('window.previewProgress') == [
                    ['Loading the Rune compiler…', True],
                    ['Compiling the preview…', True],
                    ['Starting the game preview…', True],
                ]
                expect(demo.get_by_role('heading')).to_have_text('Firefly Tap Edited')
                assert frame.evaluate('(iframe) => iframe.contentDocument === null')
                demo.get_by_role('button', name='New round').click()
                demo.get_by_role('button', name='Catch the firefly').click()
                expect(demo.get_by_role('status')).to_contain_text('Caught 3')
                last_good = frame.get_attribute('srcdoc')
                source.fill('import "missing.rune"\n' + edited)
                run.click()
                expect(editor.get_by_role('status')).to_contain_text('single Rune file')
                expect(overlay).to_be_hidden()
                expect(frame).to_have_attribute('srcdoc', last_good)
                page.reload()
                editor.locator('summary').click()
                expect(source).to_have_value('import "missing.rune"\n' + edited)
                expect(demo.get_by_role('heading')).to_have_text('Firefly Tap Edited', timeout=20000)
                editor.get_by_role('button', name='Reset source').click()
                expect(source).to_have_value(starter)
                expect(demo.get_by_role('heading')).to_have_text('Firefly Tap')
            elif engine == 'ascii-animator':
                canvas = demo.locator('canvas')
                expect(canvas).to_have_attribute('aria-label', 'Comet Sweep Edited character display')
                expect(canvas).to_have_attribute('data-tick', '0')
                demo.get_by_role('button', name='Play', exact=True).click()
                expect(canvas).not_to_have_attribute('data-tick', '0')
            else:
                expect(demo.locator('html')).to_have_attribute('data-rune-game-state', 'ready')
                demo.get_by_role('button', name='Begin practice', exact=True).click()
                expect(demo.locator('canvas')).to_be_focused()
        browser.close()
    print('Browser compiler runs source edits in five game engines and preserves the last working preview on errors', flush=True)


def check_ascii_demos(base):
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page(viewport={'width': 390, 'height': 844})
        page.add_init_script("""
            window.asciiRows = [];
            const prototype = CanvasRenderingContext2D.prototype;
            const { clearRect, fillText } = prototype;
            prototype.clearRect = function (...args) {
                window.asciiRows = [];
                return clearRect.apply(this, args);
            };
            prototype.fillText = function (glyph, x, y, ...args) {
                const row = Math.floor(y / 20);
                window.asciiRows[row] ??= [];
                window.asciiRows[row][x / 12] = glyph;
                return fillText.call(this, glyph, x, y, ...args);
            };
        """)
        page.goto(base + '/fr/game-engines/ascii-animator/practice/')
        page.locator('main .document-toc a[href="#aquarium"]').click()
        expect(page.locator('#aquarium')).to_be_focused()
        page.reload()
        expect(page.locator('#aquarium')).to_be_focused()
        demos = page.locator('main .ascii-demo iframe')
        expect(demos).to_have_count(4)
        for index in range(demos.count()):
            demos.nth(index).scroll_into_view_if_needed()
            demo = demos.nth(index).content_frame
            canvas = demo.locator('canvas')
            expect(canvas).to_have_attribute('data-tick', '0')
            expect(demos.nth(index)).to_have_attribute('style', re.compile(r'height: \d+px'))
            assert canvas.evaluate('''() => {
                const root = document.documentElement;
                return root.scrollHeight <= innerHeight && root.scrollWidth <= innerWidth;
            }'''), index
            demo.get_by_role('button', name='Play', exact=True).click()
            expect(canvas).to_be_focused()
            expect(canvas).not_to_have_attribute('data-tick', '0')
            demo.get_by_role('button', name='Pause', exact=True).click()
            demo.get_by_role('button', name='Reset', exact=True).click()
            expect(canvas).to_have_attribute('data-tick', '0')
            expect(demo.get_by_role('status')).to_be_empty()
        page.goto(base + '/assets/ascii/starfield/index.html')
        canvas = page.locator('canvas')
        expect(canvas).to_have_attribute('data-tick', '0')
        score = "speed => window.asciiRows[21]?.join('').includes('warpspeed' + speed + '|')"
        page.wait_for_function(score, arg='1')
        page.get_by_role('button', name='Play', exact=True).click()
        page.keyboard.press('ArrowUp')
        page.wait_for_function(score, arg='1.5')
        page.get_by_role('button', name='↑ Up', exact=True).click()
        page.wait_for_function(score, arg='2')
        page.get_by_role('button', name='Reset', exact=True).click()
        page.wait_for_function(score, arg='1')
        expect(page.locator('script[src*="/assets/runtime/rune-ascii-browser."]')).to_have_count(1)
        browser.close()
    print('ASCII Animator browser demos share a runtime and support play, pause, reset, keyboard, and touch controls', flush=True)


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
    games = ['guppie-pong', 'glowtide-aquarium', 'neon-circuit', 'dog-walker', 'games', 'vectworms',
             'monster-city', 'jetpack-post', 'tin-can-rodeo', 'tidepool-chef', 'vect-breach',
             'rune-crypt', 'skybound-2', 'starfall', 'marble-run', 'star-viper', 'evergreen']
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        desktop = browser.new_page(viewport={'width': 1440, 'height': 900})
        desktop.goto(base + '/')
        desktop.locator('[data-menu-category="games"] summary').click()
        preview = desktop.locator('.menu-panel-games .game-preview')
        menu_routes = desktop.locator('.menu-panel-games .nav-link').evaluate_all(
            "(links) => links.map(link => new URL(link.href).pathname.split('/').filter(Boolean).pop())"
        )
        assert set(menu_routes) == set(games)
        count = preview.locator('.game-preview-count')
        expect(count).to_have_text(f'2 / {len(games)}', timeout=9000)
        preview.get_by_role('button', name='Pause slideshow').click()
        expect(preview.get_by_role('button', name='Play slideshow')).to_be_visible()
        preview.get_by_role('button', name='Previous game').click()
        expect(count).to_have_text(f'1 / {len(games)}')
        preview.get_by_role('button', name='Previous game').click()
        expect(count).to_have_text(f'{len(games)} / {len(games)}')
        desktop.locator('.menu-panel-games .nav-link[href$="guppie-pong"]').click()
        expect(desktop.locator('main')).to_have_attribute('data-route', 'guppie-pong')
        desktop.locator('[data-menu-category="games"] summary').click()
        expect(count).to_have_text(f'{len(games)} / {len(games)}')
        preview.get_by_role('button', name='Next game').click()
        expect(count).to_have_text(f'1 / {len(games)}')
        expect(preview.get_by_role('button', name='Play slideshow')).to_be_visible()
        preview.get_by_role('button', name='Play slideshow').click()
        desktop.mouse.move(0, 0)
        expect(count).to_have_text(f'2 / {len(games)}', timeout=9000)
        desktop.locator('.menu-panel-games .nav-link[href$="games"]').click()
        expect(desktop.locator('main')).to_have_attribute('data-route', 'games')
        gallery = desktop.locator('main .game-preview')
        expect(gallery.locator('.game-preview-count')).to_have_text(f'1 / {len(games)}')
        gallery.get_by_role('button', name='Next game').click()
        expect(gallery.locator('.game-preview-count')).to_have_text(f'2 / {len(games)}')
        desktop.locator('[data-menu-category="games"] summary').click()
        expect(preview.get_by_role('button', name='Pause slideshow')).to_be_visible()
        preview.get_by_role('button', name='Next game').click()
        expect(count).to_have_text(f'3 / {len(games)}')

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
        expect(phone.locator('main')).to_have_attribute('data-route', 'evergreen')
        browser.close()
    print('Game previews rotate automatically and support pause, wrapping, reduced motion and localized game links', flush=True)


def check_hosting_prefix(browser_compiler=None):
    with tempfile.TemporaryDirectory(prefix='vectrune-subpath-') as folder:
        directory = Path(folder) / 'guide'
        build_site(directory, ROOT / 'target/debug/vectrune', base='/guide/',
                   selected_routes=['web_forms', 'game-engines/ascii-animator/practice'],
                   browser_compiler=browser_compiler)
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
                page.goto(base + '/fr/game-engines/ascii-animator/practice/')
                practice = page.locator('.practice-frame')
                expect(practice).to_have_attribute('src', '/guide/assets/practice/comet-sweep.html')
                expect(page.locator('a[download="comet-sweep.rune"]')).to_have_attribute(
                    'href', '/guide/assets/practice/comet-sweep.rune',
                )
                page.locator('.practice-source summary').click()
                expect(page.locator('.practice-source textarea')).to_be_editable()
                if browser_compiler:
                    source = page.locator('.practice-source textarea')
                    source.fill(source.input_value().replace('Comet Sweep', 'Comet Sweep Updated'))
                    page.locator('[data-practice-action="run"]').click()
                    expect(practice.content_frame.locator('canvas')).to_have_attribute(
                        'aria-label', 'Comet Sweep Updated character display', timeout=20000,
                    )
                iframe = page.locator('.ascii-demo iframe').first
                expect(iframe).to_have_attribute('src', '/guide/assets/ascii/starfield/index.html')
                iframe.scroll_into_view_if_needed()
                expect(iframe.content_frame.locator('canvas')).to_have_attribute('data-tick', '0')
                page.goto(base + '/assets/ascii/starfield/index.html')
                expect(page.locator('script[src^="/guide/assets/runtime/rune-ascii-browser."]')).to_have_count(1)
                expect(page.locator('canvas')).to_have_attribute('data-tick', '0')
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
        browser_compiler = None
        if args.site_dir:
            practice = args.site_dir.resolve() / 'assets/practice'
            manifest = json.loads((practice / 'firefly-tap.json').read_text())
            if 'compiler' in manifest:
                browser_compiler = practice / manifest['compiler']
        check_hosting_prefix(browser_compiler)
