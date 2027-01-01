"""Browser checks for the retro web RPG runtime: gear menu, doorway movement and battle layout.

Run with: python3 tests/browser/retro_rpg.py [path/to/vectrune]
"""
import json
import pathlib
import subprocess
import sys
import tempfile

from playwright.sync_api import sync_playwright

ROOT = pathlib.Path(__file__).resolve().parents[2]
GAME = ROOT / "examples/games/retro/yak_boy/yak_boy.rune"

# The preview's scripts share one global scope, so the page can be stepped frame by frame.
SETUP = """() => {
  window.requestAnimationFrame = () => 0;
  consolePowerOn = true; cartInserted = true; cartAnimating = false; cartGlitch = false;
  window.hold = (keys, frames) => {
    for (let i = 0; i < frames; i++) {
      for (const k of Object.keys(state.keys)) state.keys[k] = false;
      for (const k of keys) state.keys[k] = true;
      tick();
    }
  };
  window.press = (k) => { hold([k], 1); hold([], 1); };
  rpgInit(); loadRoom(0); rpgRefreshRoomActors(); rpg.mode = "explore";
  for (const m of rpg.party) m.recruited = true;
  rpg.qol.skipBattles = true;
}"""

GEAR = """() => {
  const out = {}, yak = rpg.party[0];
  rpg.gold = 999;
  rpgOpenShop("south_van_gear"); hold([], 1); press("a"); press("b");
  press("start"); press("right"); press("a"); press("a"); press("a");
  out.equipped = yak.gear.weapon;
  rpgGetItem("modem_wand").qty = 1;
  press("a"); press("a");
  out.refused = rpg.toast; out.stillEquipped = yak.gear.weapon;
  press("down"); press("a");
  out.unequipped = yak.gear.weapon;
  rpg.mode = "explore"; rpg.menu = null;
  return out;
}"""

# Walk straight at a one-tile doorway from every alignment up to 6px off its centre.
DOORS = """() => {
  const out = {};
  const walk = (roomName, actor, dir, dx, dy) => {
    const idx = RETRO_GAME.rooms.findIndex(r => r.name === roomName);
    let entered = 0;
    for (let off = -6; off <= 6; off++) {
      loadRoom(idx); rpgRefreshRoomActors();
      rpg.mode = "explore"; rpg.warpCooldown = 0; rpg.warpLatch = false;
      const sp = activeRoom(idx).spawns.find(s => RETRO_GAME.actors[s.def].name === actor);
      const player = state.entities.find(e => RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN);
      player.x = sp.x - dx * 20 + (dy ? off : 0);
      player.y = sp.y - dy * 20 + (dx ? off : 0);
      for (let i = 0; i < 40; i++) { hold([dir], 1); if (rpg.warpCooldown > 0) { entered++; break; } }
    }
    return entered;
  };
  out.drains = walk("south_vancouver", "warp_to_drains", "down", 0, 1);
  out.mall = walk("greater_vancouver", "warp_to_mall", "up", 0, -1);
  return out;
}"""

LAYOUT = """() => {
  const bad = [];
  for (const chip of RETRO_GAME.chipsets) {
    selectChipset(chip, true);
    for (const enc of Object.keys(RETRO_GAME.rpg.encounters)) {
      rpgStartBattle(enc); render();
      const g = rpgBattleGround(chip.width, chip.height), l = rpgBattleLayout(chip.width, chip.height);
      for (const p of [...l.enemies, ...l.allies]) {
        if (p.feet <= g.horizon || p.feet > g.boxY || p.y < 16 || p.x + p.w > chip.width) bad.push([chip.id, enc, p]);
      }
    }
  }
  return bad;
}"""


def main():
    binary = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/debug/vectrune")
    html = subprocess.run([binary, str(GAME), "-o", "html"], check=True, capture_output=True, text=True).stdout
    with tempfile.TemporaryDirectory() as tmp, sync_playwright() as p:
        page_file = pathlib.Path(tmp) / "game.html"
        page_file.write_text(html)
        browser = p.chromium.launch(args=["--mute-audio"])
        page = browser.new_page()
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.goto(page_file.as_uri())
        page.wait_for_function("document.documentElement.dataset.runeGameState === 'ready'")
        page.evaluate(SETUP)

        gear = page.evaluate(GEAR)
        assert gear["equipped"] == "flying_v", gear
        assert gear["refused"].startswith("NEEDS JOB"), gear
        assert gear["stillEquipped"] == "flying_v" and gear["unequipped"] is None, gear
        doors = page.evaluate(DOORS)
        assert doors == {"drains": 13, "mall": 13}, doors
        bad = page.evaluate(LAYOUT)
        assert not bad, json.dumps(bad[:5])
        assert not errors, errors
        browser.close()
    print("retro rpg browser checks passed")


if __name__ == "__main__":
    main()
