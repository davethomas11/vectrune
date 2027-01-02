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
      for (let i = 0; i < 80; i++) { hold([dir], 1); if (rpg.warpCooldown > 0) { entered++; break; } }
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
  const out = { help: [] };
  const hush = () => { while (rpg.battle.speech) { const t = rpg.battle.speech.text; if (out.help[out.help.length - 1] !== t) out.help.push(t); press("a"); } };
  const until = () => { do { hush(); hold([], 1); } while (!rpg.battle.activeAlly || rpg.battle.speech); };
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
  until(); pick("fight"); press("a"); hush();
  boss.hp = boss.maxHp;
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


# The last dialog leads to the ending, the credits, the title, and a tougher game for the same squad.
ENDING = """() => {
  const out = {}, titles = () => rpgTitleItems().map(i => i.target);
  rpgInit(); loadRoom(0); rpg.mode = "explore";
  const fresh = (() => { rpgStartBattle("roomba_boss_fight"); const e = rpg.battle.enemies[0]; rpg.battle = null; return [e.maxHp, e.atk, e.def]; })();
  localStorage.removeItem(rpgPlusKey);
  out.before = titles();
  Object.assign(rpg.party[0], { level: 15, job: "metalhead" });
  for (const m of rpg.party) m.recruited = true;
  rpg.party[0].gear.weapon = "flying_v";
  rpgGetJob("metalhead").unlocked = true;
  rpg.gold = 777; rpgGetItem("gym_sock").qty = 1; rpgGetItem("pizza_slice").qty = 7; rpg.flags.frontier_saved = true;
  rpg.qol.skipBattles = false;
  rpgOpenDialog("final_ending");
  while (rpg.mode === "dialog") press("a");
  out.scene = rpg.mode;
  const seen = new Set();
  while (rpg.mode === "cutscene") { seen.add(rpg.cutscene.panelIdx); press("a"); }
  out.panels = seen.size; out.roll = rpg.mode;
  let n = 0;
  while (rpg.mode === "credits" && n++ < 20000) hold([], 1);
  out.rollSeconds = n / 60; out.title = state.mode; out.after = titles();
  state.titleTick = 999; render();
  press("start");
  out.opening = [state.mode, rpg.mode];
  while (rpg.mode === "cutscene") press("a");
  const y = rpg.party[0];
  out.kept = [y.level, y.job, y.gear.weapon, rpg.gold, rpgGetItem("pizza_slice").qty];
  out.reset = [rpgGetItem("gym_sock").qty, !!rpg.flags.frontier_saved, rpg.party[1].recruited, activeRoom(state.roomIdx).name];
  rpgStartBattle("roomba_boss_fight");
  const e = rpg.battle.enemies[0]; rpg.battle = null; rpg.mode = "explore";
  out.tougher = [e.maxHp, e.atk, e.def].every((v, i) => v > fresh[i]);
  rpgSave(true); rpg.plusLevel = 0; rpgLoad("auto"); out.saved = rpg.plusLevel;
  localStorage.removeItem(rpgPlusKey);
  return out;
}"""


# Losing tells a sad scene and leads to a menu. From there or the title, any save can be picked.
LOSING = """() => {
  const out = {}, wipe = () => { let n = 0; while (rpg.encFlash) { hold([], 1); render(); n++; } return n; };
  const lose = () => {
    rpgMeetBattle("roomba_boss_fight"); out.wipe = wipe(); out.started = rpg.mode;
    for (const a of rpg.battle.allies) a.member.hp = 0;
    while (rpg.battle.phase === "active") { rpg.battle.intro = 0; rpgCheckBattleOutcome(); }
    press("a");
  };
  localStorage.clear();
  rpgInit(); loadRoom(0); rpgRefreshRoomActors(); rpg.mode = "explore"; rpg.qol.skipBattles = true;
  rpg.party[0].level = 3; rpg.gold = 111; rpgSave(true, "1");
  rpg.party[0].level = 8; rpg.party[0].hp = 1; rpg.gold = 222; rpgSave(true, "3");
  lose();
  out.scene = rpg.mode; out.art = [];
  while (rpg.mode === "cutscene") { out.art[rpg.cutscene.panelIdx] = rpg.cutscene.data.panels[rpg.cutscene.panelIdx].art; press("a"); }
  out.over = state.mode; out.items = RETRO_GAME.gameover.items.map(i => i.target);
  const words = [], print = ctx.fillText;
  ctx.fillText = (t, ...rest) => { words.push(String(t)); print.call(ctx, t, ...rest); };
  render(); ctx.fillText = print;
  out.score = words.filter(t => t.includes("SCORE"));
  press("a"); render();
  out.newest = RPG_SLOTS[rpg.saves.cursor];
  press("up"); press("a"); out.empty = [state.mode, rpg.saves.note];
  press("down"); press("a");
  const st = rpgEffStats(rpg.party[0]);
  out.loaded = [state.mode, rpg.party[0].level, rpg.gold, rpg.party[0].hp === st.maxHp, rpg.saves];
  rpg.qol.skipBattles = true;
  lose();
  while (rpg.mode === "cutscene") press("a");
  press("down"); press("a");
  out.title = [state.mode, rpgTitleItems()[state.titleCursor].target];
  state.titleTick = 999; render();
  press("a"); press("b"); out.back = [state.mode, rpg.saves];
  press("a"); while (RPG_SLOTS[rpg.saves.cursor] !== "1") press("up");
  press("a"); out.picked = [state.mode, rpg.party[0].level, rpg.gold];
  localStorage.clear();
  return out;
}"""

# Winning shows what each one gained, page by page.
WINNING = """() => {
  rpgInit(); loadRoom(0); rpg.mode = "explore"; rpg.party[1].recruited = true;
  rpgStartBattle("roomba_boss_fight");
  const b = rpg.battle, hp = rpgEffStats(rpg.party[0]).maxHp, out = { pages: [] };
  for (const e of b.enemies) { e.guarded = false; e.hp = 0; }
  rpgCheckBattleOutcome();
  let last = null;
  for (let i = 0; i < 60 && rpg.battle; i++) {
    render();
    if (b.rewards.page !== last) out.pages.push(last = b.rewards.page);
    press("a");
  }
  const g = b.rewards.gains[0];
  out.levels = [g.before.level, g.member.level]; out.more = g.after.maxHp > hp;
  out.count = [rpgCountXp(g.before, b.rewards.xp).level === g.member.level, rpgCountXp(g.before, b.rewards.xp).xp === g.member.xp];
  out.news = b.rewards.news; out.shown = b.rewards.shown; out.done = !rpg.battle;
  return out;
}"""


# Starts a new game and returns helpers that play it with real button presses.
PLAYER = """() => {
  window.newGame = () => {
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
        if (b.phase !== "active" || b.activeAlly || b.speech) press("a"); else hold([], 1);
      } else if (rpg.mode === "dialog") {
        const all = rpg.dialog.data.lines, l = all[0]; if (out.said[out.said.length - 1] !== l) out.said.push(l); out.last = all[all.length - 1];
        press("a");
      } else if (rpg.mode === "adventure") { rpg.adventure = null; rpg.mode = "explore";
      } else if (rpg.mode === "explore" && !rpg.encFlash) return;
      else hold([], 1);
    }
    throw new Error("stuck in " + rpg.mode);
  };
  const walkTo = (actor) => {
    const room = activeRoom(state.roomIdx), start = here();
    const sp = room.spawns.find(s => RETRO_GAME.actors[s.def].name === actor);
    const goal = (sp.y >> 3) * room.w + (sp.x >> 3);
    // Keep clear of other doors on the way.
    const doors = new Set(room.spawns.filter(d => d !== sp && (RETRO_GAME.rpg.actorHooks[RETRO_GAME.actors[d.def].name] || {}).warpRoom != null)
      .map(d => (d.y >> 3) * room.w + (d.x >> 3)));
    const from = new Map([[goal, goal]]), q = [goal];
    while (q.length) {
      const c = q.shift(), x = c % room.w, y = (c - x) / room.w;
      for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const nx = x + dx, ny = y + dy, k = ny * room.w + nx;
        if (nx < 0 || ny < 0 || nx >= room.w || ny >= room.h || from.has(k) || (room.coll[k] & COLL_SOLID)) continue;
        from.set(k, c); if (!doors.has(k)) q.push(k);
      }
    }
    for (let n = 0; n < 6000; n++) {
      settle();
      if (here() !== start) return;
      const p = player(), c = Math.round(p.y / 8) * room.w + Math.round(p.x / 8);
      if (c === goal && Math.abs(p.x - sp.x) < 3 && Math.abs(p.y - sp.y) < 3) {
        if (RETRO_GAME.rpg.actorHooks[actor].warpRoom == null) return;
        hold([], 1);
        continue;
      }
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
  return { out, here, settle, walkTo, use };
  };
}"""


# Play the opening: practice waves, locked drain, basement key, sock hint.
OPENING = """() => {
  const { out, here, settle, walkTo, use } = newGame();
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


# Walk from South Van to Yeti DJ, asking the fortune teller at each step. Bosses are fled until their trick is found.
BOSSES = """() => {
  const { out, here, settle, walkTo, use } = newGame();
  const hints = [], fights = {};
  const go = (...warps) => warps.forEach(w => walkTo(w));
  const teller = () => {
    const at = state.roomIdx, p = state.entities.find(e => RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN), x = p.x, y = p.y;
    rpgWarpTo(RETRO_GAME.rooms.findIndex(r => r.name === "rewind_alley"), 9, 11);
    use("fortune_teller");
    hints.push(out.last);
    rpgWarpTo(at, x / 8, y / 8);
  };
  // Talk to a boss, let it use its guard trick if the squad has one, and say how the fight went.
  const face = (actor, item) => {
    walkTo(actor); press("a");
    const said = rpg.dialog.data.id;
    settle(() => true);
    const boss = rpg.battle.enemies[0], opened = boss.guarded;
    while (!rpg.battle.activeAlly) hold([], 1);
    const pick = (id) => {
      const i = rpgMemberCommands(rpg.battle.activeAlly.member).findIndex(c => c.id === id);
      for (let n = 0; n < i; n++) press("down");
      press("a");
    };
    if (item) { pick("item"); if (rpgBattleItems()[0].id !== item) throw new Error("no " + item); press("a"); }
    const guarded = boss.guarded;
    if (guarded) pick("flee");
    settle();
    return { said, opened, guarded, won: !guarded };
  };
  const strong = () => { for (const m of rpg.party) { m.level = 30; const s = rpgEffStats(m); m.hp = s.maxHp; } };
  for (const f of ["gordy_joined", "got_drain_key", "got_gym_sock", "floppy_1_found"]) { teller(); rpg.flags[f] = true; }
  rpg.party[1].recruited = true; rpg.qol.skipBattles = true; strong();
  rpgWarpTo(RETRO_GAME.rooms.findIndex(r => r.name === "greater_vancouver"), 3, 8);
  teller(); use("npc_mina"); strong();
  teller(); go("warp_to_mall"); fights.quietMech = face("boss_mall_cop");
  use("stereo_mall"); teller(); strong(); fights.mech = face("boss_mall_cop");
  teller(); go("warp_mall_out", "warp_to_canada", "warp_to_cavern"); use("boss_yeti_dj"); out.locked = out.last;
  go("warp_cavern_out", "warp_to_kamloops"); use("npc_dex"); strong();
  teller(); go("warp_kamloops_out", "warp_to_cavern"); fights.lonelyYeti = face("boss_yeti_dj");
  go("warp_cavern_out"); use("npc_rockies_moose");
  teller(); go("warp_to_cavern"); strong(); fights.yeti = face("boss_yeti_dj", "yeti_record");
  teller();
  for (const f of ["floppy_3_found", "floppy_4_found", "frontier_saved"]) { rpg.flags[f] = true; teller(); }
  const flags = ["mall_cleared", "floppy_2_found"].map(f => !!rpg.flags[f]);
  return { hints, fights, flags, locked: out.locked };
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
        # A tap that starts and ends between two frames still counts.
        taps = page.evaluate("""() => {
          const tap = type => window.dispatchEvent(new KeyboardEvent(type, { code: Object.keys(keyMap).find(c => keyMap[c] === "a") }));
          tap("keydown"); tap("keyup");
          const seen = [taps.a, state.keys.a];
          taps = {};
          return seen;
        }""")
        assert taps == [True, False], taps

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
        assert len(guard["help"]) == 2 and all(h.startswith("GORDY:") and "SOCK" in h for h in guard["help"]), guard
        assert "IF WE HAD" in guard["help"][0] and "TRY USING" in guard["help"][1], guard
        missing = page.evaluate("""() => RETRO_GAME.rooms.flatMap(r => r.nt.filter(t => t && !(RETRO_GAME.bgTiles[t] || []).some(Boolean)))
          .concat(RETRO_GAME.actors.map(a => a.spriteTile).filter(t => !(RETRO_GAME.sprTiles[t] || []).some(Boolean)))""")
        assert not missing, sorted(set(missing))
        page.evaluate(PLAYER)
        bosses = page.evaluate(BOSSES)
        if "-v" in sys.argv:
            print(json.dumps(bosses, indent=1))
        hints = bosses["hints"]
        assert len(set(hints)) == 13 and all(h.startswith("MADAME MOZZA") for h in hints), hints
        fights = bosses["fights"]
        assert fights["quietMech"]["said"] == "mall_cop_intro_quiet" and fights["quietMech"]["guarded"], fights
        assert fights["mech"] == {"said": "mall_cop_intro", "opened": False, "guarded": False, "won": True}, fights
        assert fights["lonelyYeti"]["said"] == "yeti_no_record" and fights["lonelyYeti"]["guarded"], fights
        assert fights["yeti"] == {"said": "yeti_intro", "opened": True, "guarded": False, "won": True}, fights
        assert bosses["flags"] == [True, True], bosses
        page.evaluate("rpg.qol.skipBattles = false")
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
        ending = page.evaluate(ENDING)
        assert ending["before"] == ["opening", "load"] and ending["after"] == ["opening", "load", "new_game_plus"], ending
        assert ending["scene"] == "cutscene" and ending["panels"] == 4 and ending["roll"] == "credits", ending
        assert 20 < ending["rollSeconds"] < 90 and ending["title"] == 0, ending
        assert ending["opening"] == [1, "cutscene"], ending
        assert ending["kept"] == [15, "metalhead", "flying_v", 777, 7], ending
        assert ending["reset"] == [0, False, False, "yak_room"], ending
        assert ending["tougher"] and ending["saved"] == 15, ending
        losing = page.evaluate(LOSING)
        assert losing["wipe"] > 30 and losing["started"] == "battle" and losing["scene"] == "cutscene", losing
        assert losing["art"] == ["spotless_city", "beige_yak"], losing
        assert losing["over"] == 2 and losing["items"] == ["load", "title"] and not losing["score"], losing
        assert losing["newest"] == "3" and losing["empty"] == [2, "THAT SLOT IS EMPTY!"], losing
        assert losing["loaded"] == [1, 8, 222, True, None], losing
        assert losing["title"] == [0, "load"] and losing["back"] == [0, None], losing
        assert losing["picked"] == [1, 3, 111], losing
        winning = page.evaluate(WINNING)
        assert winning["pages"][:3] == [-1, 0, 1] and winning["done"], winning
        assert winning["levels"][1] > winning["levels"][0] and winning["more"] and all(winning["count"]), winning
        assert winning["news"] and winning["shown"] >= len(winning["news"]), winning
        bad = page.evaluate(LAYOUT)
        assert not bad, json.dumps(bad[:5])
        assert not errors, errors
        browser.close()
    print("retro rpg browser checks passed")


if __name__ == "__main__":
    main()
