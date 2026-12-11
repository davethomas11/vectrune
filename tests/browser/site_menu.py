"""Select links in the teaching header on desktop or mobile."""


def menu_link(page, selector, **filters):
    link = page.locator(f'#site-navigation {selector}', **filters)
    toggle = page.locator('.navigation-toggle')
    if toggle.is_visible() and toggle.get_attribute('aria-expanded') != 'true':
        toggle.click()
    for section in link.locator('xpath=ancestor::details').all():
        if section.get_attribute('open') is None:
            section.locator(':scope > summary').click()
    return link
