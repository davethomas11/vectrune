"""Exercise voxel logic through the Guppie browser worker."""
from pathlib import Path
import shutil
import tempfile

from playwright.sync_api import sync_playwright
from web_output import ROOT, server


def main():
    pong = ROOT / "examples/games/guppie/pong"
    with tempfile.TemporaryDirectory(prefix="guppie-voxel-") as directory:
        target = Path(directory)
        for path in pong.glob("*.rune"):
            shutil.copyfile(path, target / path.name)
        state = target / "pong-state.rune"
        state.write_text(state.read_text().replace(
            "state:\n",
            'state:\n    world = null\n'
            '    player = {"x":3.5,"y":3.5,"z":2,"angle":0,"pitch":0,"vz":0}\n',
            1,
        ))
        logic = target / "pong-logic.rune"
        logic.write_text(logic.read_text().replace(
            "@Action/match/initialize\nrun:\n    call reset\n",
            '@Action/match/initialize\nrun:\n    call reset\n'
            '    world = voxel_world(8, 8, 8, ["stone"])\n'
            '    world = voxel_fill(world, [0, 0, 0], [8, 8, 2], 1)\n'
            '    world = voxel_fill(world, [1, 1, 1], [1, 1, 1], 1)\n'
            '    if voxel_get(world, 1, 1, 1) == 1:\n        title = "VOXEL READY"\n',
        ).replace(
            "@Action/match/easy\nrun:\n",
            '@Action/match/easy\nrun:\n'
            '    world = voxel_fill(world, [1, 1, 1], [1, 1, 1], 0)\n'
            '    player = voxel_move(world, player, 0.25, 0, true, {"gravity":0.042,"jumpSpeed":0.54,"autoStep":false})\n'
            '    if voxel_get(world, 1, 1, 1) == 0 && player.x > 3.5 && player.z > 2:\n        title = "VOXEL MOVED"\n',
        ))
        with sync_playwright() as playwright:
            browser = playwright.chromium.launch(args=[
                "--enable-unsafe-webgpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
            ])
            with server(target / "pong.rune") as url:
                page = browser.new_page(viewport={"width": 800, "height": 450})
                page.goto(url)
                page.wait_for_function(
                    "document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'VOXEL READY' || !document.querySelector('[data-guppie-error]').hidden",
                    timeout=20000,
                )
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.keyboard.press("Digit1")
                page.wait_for_function(
                    "document.querySelector('[data-binding=title][data-text=true]')?.textContent === 'VOXEL MOVED'",
                    timeout=20000,
                )
                assert page.locator("[data-guppie-error]").is_hidden(), page.locator("[data-guppie-status]").text_content()
                page.close()
            browser.close()


if __name__ == "__main__":
    main()
