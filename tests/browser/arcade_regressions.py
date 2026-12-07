"""Check VectRaiders turning and the VectWorms loop on a built site."""

import argparse
from contextlib import nullcontext
from pathlib import Path

from playwright.sync_api import sync_playwright
from teaching_ux import preview


def check_raiders(page, base):
    page.goto(f"{base}/assets/games/vectraiders/")
    page.locator(".start-btn").click()
    result = page.evaluate("""() => {
        const app = runeWebApp;
        app.stopTimer();
        app.state.aliens.forEach(alien => { alien.x = alien.start_x + 54; });
        app.state.alien_dir = 1;
        Math.random = () => 0.99;
        app.render();
        const aliens = [...document.querySelectorAll('.alien')];
        const sameFleet = () => {
            const current = [...document.querySelectorAll('.alien')];
            return current.length === 18 && current.every((alien, index) => alien === aliens[index]);
        };
        app.invokeAction('fire', []);
        app.render();
        const shotFired = document.querySelectorAll('.bullet').length === 1;
        const retainedWhileFiring = sameFleet();
        const edge = document.querySelectorAll('.alien')[5];
        edge.getAnimations().forEach(animation => animation.finish());
        app.state.bullets[0].y = 1;
        const before = { left: getComputedStyle(edge).left, top: getComputedStyle(edge).top };
        app.invokeAction('tick', []);
        app.render();
        const retainedWhileTurning = sameFleet();
        const transitions = edge.getAnimations().map(animation => animation.transitionProperty);
        return {
            retainedWhileFiring, retainedWhileTurning, transitions, shotFired,
            reversed: app.state.alien_dir === -1 && app.state.aliens[5].y === 56,
            shotExpired: document.querySelectorAll('.bullet').length === 0,
            interpolating: getComputedStyle(edge).left === before.left
                && getComputedStyle(edge).top === before.top,
        };
    }""")
    assert result["retainedWhileFiring"] and result["retainedWhileTurning"], result
    assert result["reversed"] and result["shotFired"] and result["shotExpired"], result
    assert {"left", "top"}.issubset(result["transitions"]), result
    assert result["interpolating"], result
    print("VectRaiders: fleet nodes and position transitions survived firing and turning")


def check_worms(page, base):
    page.goto(f"{base}/assets/games/vectworms/")
    page.locator(".start-btn").click()
    page.evaluate("runeWebApp.stopTimer()")
    page.wait_for_function("audioSync.getSnapshot().track === 'vectworms'")
    timing = page.evaluate("audioSync.getSnapshot()")
    assert (timing["totalBars"], timing["totalBeats"]) == (4, 16), timing
    page.wait_for_function("audioSync.getSnapshot().currentBeat > 15")
    page.wait_for_function("audioSync.getSnapshot().currentBeat < 1")
    print("VectWorms: music looped after four bars")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--site-dir", type=Path)
    source.add_argument("--url")
    args = parser.parse_args()
    host = preview(args.site_dir) if args.site_dir else nullcontext(args.url.rstrip("/"))
    with host as base, sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page()
        check_raiders(page, base)
        check_worms(page, base)
        browser.close()
