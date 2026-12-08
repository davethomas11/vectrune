"""Verify the localized Evergreen showcase against a rendered teaching site."""
import argparse
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

from evergreen import SILENCE_AUDIO_OUTPUT
from teaching_ux import preview


def check(site_dir, prefix, browser_name):
    game_path = '/assets/games/evergreen/index.html'
    standalone_labels = {
        '': 'Open Evergreen in a new tab',
        '/es': 'Abrir Evergreen en una pestaña nueva',
        '/fr': 'Ouvrir Evergreen dans un nouvel onglet',
    }
    with preview(site_dir, prefix) as base, sync_playwright() as playwright:
        browser = getattr(playwright, browser_name).launch()
        context = browser.new_context(viewport={'width': 1200, 'height': 900})
        context.add_init_script(SILENCE_AUDIO_OUTPUT)
        page = context.new_page()
        for locale, label in standalone_labels.items():
            page.goto(f'{base}{locale}/evergreen/')
            expect(page.get_by_role('heading', name='The Last Light of Evergreen')).to_be_visible()
            link = page.get_by_role('link', name=label)
            expect(link).to_have_attribute('href', prefix.rstrip('/') + game_path)
            iframe = page.locator('iframe.example-preview')
            expect(iframe).to_have_attribute('src', prefix.rstrip('/') + game_path)
            expect(page.locator('meta[property="og:description"]')).not_to_have_attribute('content', '')
        frame = iframe.element_handle().content_frame()
        frame.wait_for_function("window.__RuneSprite2D?.app.state.menu === 'title'")
        frame.get_by_role('button', name='Begin / Continue').click()
        frame.evaluate("""() => {
            const game=__RuneSprite2D;
            if(game.app.state.status!=='playing')throw Error('The Evergreen showcase did not start');
            game.app.state.profile.gold=37;
            game.flushSave();
        }""")
        with page.expect_popup() as standalone:
            link.click()
        game_page = standalone.value
        game_page.wait_for_function("window.__RuneSprite2D?.app.state.profile.gold === 37")
        expect(game_page.locator('head link[rel=license]')).to_have_attribute('href', '../license.txt')
        assert context.request.get(base + '/assets/games/license.txt').ok
        browser.close()
    print(f'Evergreen {browser_name}: localized showcase, standalone game, and shared save passed')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site-dir', type=Path, required=True)
    parser.add_argument('--prefix', default='/')
    parser.add_argument('--browser', choices=['chromium', 'webkit'], default='chromium')
    args = parser.parse_args()
    check(args.site_dir.resolve(), args.prefix, args.browser)
