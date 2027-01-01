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
  out.lockedDrains = walk("south_vancouver", "warp_to_drains", "down", 0, 1);
  rpg.flags.got_drain_key = true;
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


# A guarded boss takes 1 damage and always lets the party flee, until its trick is used or its flag is set.
GUARD = """() => {
  const out = {}, until = () => { while (!rpg.battle.activeAlly) hold([], 1); };
  const pick = (id) => {
    const i = rpgMemberCommands(rpg.battle.activeAlly.member).findIndex(c => c.id === id);
    for (let n = 0; n < i; n++) press("down");
    press("a");
  };
  for (const m of rpg.party) { m.level = 9; m.hp = rpgEffStats(m).maxHp; }
  rpgStartBattle("roomba_boss_fight");
  let boss = rpg.battle.enemies[0];
  until(); pick("fight"); press("a");
  out.guardedDamage = boss.maxHp - boss.hp;
  out.clue = rpg.battle.guardClue === boss;
  until(); pick("flee");
  out.fled = rpg.mode === "explore";
  rpgGetItem("gym_sock").qty = 1;
  rpgStartBattle("roomba_boss_fight");
  boss = rpg.battle.enemies[0];
  until(); pick("item"); press("a");
  out.broken = !boss.guarded; out.kept = rpgGetItem("gym_sock").qty;
  until(); pick("fight"); press("a");
  out.openDamage = boss.maxHp - boss.hp;
  rpg.flags.stereo_mall_got = true;
  rpgStartBattle("mall_cop_fight");
  out.flagBroken = !rpg.battle.enemies[0].guarded;
  rpg.battle = null; rpg.mode = "explore";
  return out;
}"""


# Play the opening with real button presses: practice waves, locked drain, basement key, sock hint.
OPENING = """() => {
  rpgInit(); loadRoom(0); rpgRefreshRoomActors(); rpg.mode = "explore"; rpg.dialog = null; rpg.battle = null; rpg.encFlash = 0;
  const out = { fights: [], said: [], minHp: 1 };
  const here = () => activeRoom(state.roomIdx).name;
  const player = () => state.entities.find(e => e.active && RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN);
  // Talk and fight (always FIGHT) until the player can walk again; stop in a fight when `stop` says so.
  const settle = (stop) => {
    for (let n = 0; n < 40000; n++) {
      if (rpg.mode === "battle") {
        const b = rpg.battle;
        if (stop && stop(b)) return;
        if (!b.seen) { b.seen = true; out.fights.push(b.enc.id); }
        if (b.phase === "defeat") throw new Error("lost " + b.enc.id);
        for (const a of b.allies) out.minHp = Math.min(out.minHp, a.member.hp / rpgEffStats(a.member).maxHp);
        if (b.phase !== "active" || b.activeAlly) press("a"); else hold([], 1);
      } else if (rpg.mode === "dialog") {
        const l = rpg.dialog.data.lines[0]; if (out.said[out.said.length - 1] !== l) out.said.push(l);
        press("a");
      } else if (rpg.mode === "explore" && !rpg.encFlash) return;
      else hold([], 1);
    }
    throw new Error("stuck in " + rpg.mode);
  };
  const walkTo = (actor) => {
    const room = activeRoom(state.roomIdx), start = here();
    const sp = room.spawns.find(s => RETRO_GAME.actors[s.def].name === actor);
    const goal = (sp.y >> 3) * room.w + (sp.x >> 3);
    const from = new Map([[goal, goal]]), q = [goal];
    while (q.length) {
      const c = q.shift(), x = c % room.w, y = (c - x) / room.w;
      for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const nx = x + dx, ny = y + dy, k = ny * room.w + nx;
        if (nx < 0 || ny < 0 || nx >= room.w || ny >= room.h || from.has(k) || (room.coll[k] & COLL_SOLID)) continue;
        from.set(k, c); q.push(k);
      }
    }
    for (let n = 0; n < 6000; n++) {
      settle();
      if (here() !== start) return;
      const p = player(), c = Math.round(p.y / 8) * room.w + Math.round(p.x / 8);
      if (c === goal && Math.abs(p.x - sp.x) < 3 && Math.abs(p.y - sp.y) < 3) return;
      if (!from.has(c)) throw new Error("no path to " + actor + " from " + start);
      const t = from.get(c), tx = (t % room.w) * 8, ty = Math.floor(t / room.w) * 8;
      const horizontal = Math.floor(t / room.w) === Math.floor(c / room.w) && t !== c;
      const dx = tx - p.x, dy = ty - p.y;
      // Line up across the path first, then walk along it.
      if (horizontal ? Math.abs(dy) >= 2 : Math.abs(dx) < 2) hold([dy > 0 ? "down" : "up"], 1);
      else hold([dx > 0 ? "right" : "left"], 1);
    }
    throw new Error("never reached " + actor);
  };
  const use = (actor) => { walkTo(actor); press("a"); settle(); };
  use("npc_gordy");
  out.waves = out.fights.slice(); out.wavesMinHp = out.minHp;
  walkTo("warp_to_overworld"); use("drain_lock"); out.locked = out.said[out.said.length - 1];
  walkTo("warp_to_alley"); walkTo("warp_to_basement"); out.dungeon = here();
  use("drain_key_pick"); out.key = rpgGetItem("drain_key").qty;
  walkTo("warp_basement_out"); out.basementFights = out.fights.length - out.waves.length;
  walkTo("warp_alley_out"); walkTo("warp_to_drains"); out.opened = here();
  const pre = (sock) => { rpg.flags.got_gym_sock = sock; rpgOpenDialog("boss_intro"); const l = rpg.dialog.data.lines.join(" "); settle(b => b.enc.id === "roomba_boss_fight"); return l; };
  out.noSock = pre(false); out.bossStarted = rpg.mode === "battle"; rpgEndBattle(false); settle();
  out.withSock = pre(true); rpgEndBattle(false); settle();
  return out;
}"""


def main():
    args = [a for a in sys.argv[1:] if a != "-v"]
    binary = args[0] if args else str(ROOT / "target/debug/vectrune")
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
        assert doors == {"lockedDrains": 0, "drains": 13, "mall": 13}, doors
        guard = page.evaluate(GUARD)
        assert guard["guardedDamage"] == 1 and guard["clue"] and guard["fled"], guard
        assert guard["broken"] and guard["kept"] == 1 and guard["openDamage"] > 10, guard
        assert guard["flagBroken"], guard
        missing = page.evaluate("""() => RETRO_GAME.rooms.flatMap(r => r.nt.filter(t => t && !(RETRO_GAME.bgTiles[t] || []).some(Boolean)))
          .concat(RETRO_GAME.actors.map(a => a.spriteTile).filter(t => !(RETRO_GAME.sprTiles[t] || []).some(Boolean)))""")
        assert not missing, sorted(set(missing))
        opening = page.evaluate(OPENING)
        assert opening["waves"] == ["room_wave_1", "room_wave_2", "room_wave_3"], opening
        assert opening["wavesMinHp"] > 0.5, opening
        assert "LOCKED" in opening["locked"], opening
        assert opening["dungeon"] == "pizza_basement" and opening["key"] == 1, opening
        assert opening["basementFights"] > 0 and opening["opened"] == "storm_drains", opening
        assert "SOCK" in opening["noSock"] and opening["bossStarted"], opening
        assert "SOCK" not in opening["withSock"], opening
        if "-v" in sys.argv:
            print(json.dumps(opening, indent=1))
        bad = page.evaluate(LAYOUT)
        assert not bad, json.dumps(bad[:5])
        assert not errors, errors
        browser.close()
    print("retro rpg browser checks passed")


if __name__ == "__main__":
    main()
