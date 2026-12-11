"""Exercise teaching-site lazy navigation with real exported route chunks."""
import argparse
from pathlib import Path
import tempfile

from playwright.sync_api import expect, sync_playwright
from teaching_ux import preview
from rune_web_guide import ROOT

import sys
sys.path.insert(0, str(ROOT / 'teaching_website'))
from build_site import build_site


GATED_FETCH = """
(() => {
  const fetchOriginal = window.fetch;
  window.routeGates = {};
  window.fetch = (input, ...args) => {
    const url = new URL(typeof input === 'string' ? input : input.url, location.href);
    const gate = window.routeGates[url.pathname.split('/').pop()];
    if (!gate) return fetchOriginal(input, ...args);
    gate.calls = (gate.calls || 0) + 1;
    if (gate.fail) return Promise.resolve(new Response('unavailable', {status: 503}));
    return new Promise(resolve => {
      gate.release = () => resolve(fetchOriginal(input, ...args));
    });
  };
})();
"""


def navigate(page, route):
    page.evaluate('(route) => window.navigate(route)', route)


def check(base):
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        context = browser.new_context(viewport={'width': 1440, 'height': 1000}, reduced_motion='no-preference')
        context.add_init_script(GATED_FETCH)
        page = context.new_page()
        requests = []
        errors = []
        page.on('request', lambda request: requests.append(request.url))
        page.on('pageerror', lambda error: errors.append(str(error)))
        page.goto(base + '/', wait_until='networkidle')
        page.wait_for_timeout(2500)
        assert not [url for url in requests if '/assets/routes/' in url], requests
        assert any('/assets/rune-logo-small.png' in url for url in requests)
        assert not any('/assets/rune-logo.png' in url for url in requests)

        page.evaluate("routeGates['rest_get.json'] = {}")
        navigate(page, 'rest_get')
        page.wait_for_function("routeGates['rest_get.json'].calls === 1")
        expect(page.locator('main')).to_have_attribute('data-route', 'home')
        expect(page.locator('.route-load-status')).to_be_visible()
        navigate(page, 'rest_get')
        assert page.evaluate("routeGates['rest_get.json'].calls") == 1
        page.evaluate("routeGates['rest_get.json'].release()")
        expect(page.locator('main')).to_have_attribute('data-route', 'rest_get')
        expect(page.locator('.route-load-status')).to_be_hidden()
        assert page.locator('main').evaluate(
            "(main) => main.getAnimations().some(a => a.animationName === 'route-enter')"
        )
        assert page.locator('main').evaluate("""main => {
            const animation = main.getAnimations().find(a => a.animationName === 'route-enter');
            window.runeWebApp.render();
            return main.getAnimations().find(a => a.animationName === 'route-enter') === animation;
        }""")
        page.wait_for_timeout(500)
        page.evaluate("window.runeWebApp.render()")
        assert not page.locator('main').evaluate(
            "(main) => main.getAnimations().some(a => a.animationName === 'route-enter')"
        )
        page.go_back()
        expect(page.locator('main')).to_have_attribute('data-route', 'home')
        page.go_forward()
        expect(page.locator('main')).to_have_attribute('data-route', 'rest_get')
        assert page.evaluate("routeGates['rest_get.json'].calls") == 1

        page.evaluate("routeGates['graphql.json'] = {}; routeGates['websocket.json'] = {}")
        navigate(page, 'graphql')
        page.wait_for_function("routeGates['graphql.json'].calls === 1")
        navigate(page, 'websocket')
        page.wait_for_function("routeGates['websocket.json'].calls === 1")
        page.evaluate("routeGates['websocket.json'].release()")
        expect(page.locator('main')).to_have_attribute('data-route', 'websocket')
        page.evaluate("routeGates['graphql.json'].release()")
        page.wait_for_function("window.runeWebApp.loadedChunks.graphql")
        expect(page.locator('main')).to_have_attribute('data-route', 'websocket')

        page.evaluate("routeGates['rest_post.json'] = {fail: true}")
        navigate(page, 'rest_post')
        expect(page.locator('.route-load-status')).to_be_visible()
        expect(page.locator('main')).to_have_attribute('data-route', 'websocket')
        page.evaluate("delete routeGates['rest_post.json']")
        page.locator('.route-load-retry').click()
        expect(page.locator('main')).to_have_attribute('data-route', 'rest_post')
        expect(page.locator('.route-load-status')).to_be_hidden()
        navigate(page, 'studio')
        expect(page.locator('main')).to_have_attribute('data-route', 'studio')
        expect(page.locator('main iframe')).to_have_count(1)
        assert page.locator('main').evaluate("(main) => getComputedStyle(main).transform") == 'none'
        navigate(page, 'home')
        expect(page.locator('main')).to_have_attribute('data-route', 'home')
        page.locator('main [data-on-click^="openApiStudio("]').first.click()
        expect(page.locator('main')).to_have_attribute('data-route', 'api-studio')
        expect(page.locator('main h1')).to_be_focused()
        expect(page.locator('main iframe')).to_have_count(1)
        navigate(page, 'games')
        expect(page.locator('main')).to_have_attribute('data-route', 'games')
        expect(page.get_by_role('tab', name='Game', exact=True)).to_have_attribute('aria-selected', 'true')
        expect(page.locator('.web-example')).to_have_attribute('data-load-state', 'ready', timeout=30000)
        frame = page.locator('.example-preview').element_handle().content_frame()
        expect(frame.locator('.start-btn')).to_be_visible()
        frame.locator('.start-btn').click()
        assert not errors, errors
        context.close()

        phone = browser.new_page(viewport={'width': 390, 'height': 844}, reduced_motion='reduce')
        phone.goto(base + '/es/rest_get/')
        expect(phone.locator('main')).to_have_attribute('data-route', 'rest_get')
        phone.locator('.language-summary').click()
        links = phone.locator('.language-link')
        expect(links).to_have_count(3)
        expect(links.nth(1)).to_have_attribute('aria-current', 'page')
        normal = links.first.evaluate("""link => {
            const style = getComputedStyle(link);
            return {color: style.color, decoration: style.textDecorationLine,
                    height: link.getBoundingClientRect().height};
        }""")
        assert normal['color'] == 'rgb(70, 105, 102)' and normal['decoration'] == 'none'
        assert normal['height'] >= 44
        assert links.nth(1).evaluate(
            "link => getComputedStyle(link).backgroundColor"
        ) == 'rgb(228, 242, 236)'
        links.first.hover()
        phone.wait_for_timeout(250)
        assert links.first.evaluate("link => getComputedStyle(link).backgroundColor") == 'rgb(230, 241, 235)'
        phone.locator('.language-summary').focus()
        phone.keyboard.press('Tab')
        expect(links.first).to_be_focused()
        assert links.first.evaluate("link => getComputedStyle(link).outlineStyle") != 'none'
        phone.keyboard.press('Escape')
        expect(phone.locator('.language-summary')).to_be_focused()
        phone.reload()
        expect(phone.locator('main')).to_have_attribute('data-route', 'rest_get')
        navigate(phone, 'home')
        expect(phone.locator('main')).to_have_attribute('data-route', 'home')
        assert not phone.locator('main').evaluate("(main) => main.getAnimations().some(a => a.animationName === 'route-enter')")
        assert phone.evaluate('document.documentElement.scrollWidth <= innerWidth + 1')
        phone.emulate_media(reduced_motion='no-preference')
        navigate(phone, 'rest_get')
        expect(phone.locator('main')).to_have_attribute('data-route', 'rest_get')
        assert phone.locator('main').evaluate(
            "(main) => main.getAnimations().some(a => a.animationName === 'route-enter')"
        )
        browser.close()
    print('Lazy routes, caching, history, races, retry, transitions and reduced motion passed')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--site-dir', type=Path)
    args = parser.parse_args()
    if args.site_dir:
        with preview(args.site_dir) as address:
            check(address)
    else:
        with tempfile.TemporaryDirectory(prefix='vectrune-lazy-routes-') as folder:
            directory = Path(folder)
            build_site(directory, ROOT / 'target/debug/vectrune', selected_routes=['rest_get'])
            with preview(directory) as address:
                check(address)
