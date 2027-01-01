// === Vectrune Retro Declarative RPG Engine (Top-Down, Dialog, FF5 Jobs, Active ATB) ===
const COLL_ENCOUNTER = 0x10;
const rpg = {
  active: !!RETRO_GAME.rpg,
  mode: "explore", // "explore" | "dialog" | "battle" | "menu"
  flags: {},
  gold: 25,
  party: [],
  jobs: [],
  items: [],
  toast: "",
  toastTimer: 0,
  stepAccum: 0,
  warpCooldown: 0,
  warpLatch: false,
  encFlash: 0,
  pendingEnc: null,
  dialog: null,
  battle: null,
  menu: null,
  shop: null,
  cutscene: null,
  adventure: null,
  qol: { xpBoost: 1, skipBattles: false },
};

function rpgPlayBeep(freq, dur, wave, vol) {
  if (muted) return;
  try {
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    const now = audioCtx.currentTime;
    const osc = audioCtx.createOscillator(), gain = audioCtx.createGain();
    osc.type = wave || "square";
    osc.frequency.setValueAtTime(freq, now);
    gain.gain.setValueAtTime(vol || 0.055, now);
    gain.gain.exponentialRampToValueAtTime(0.001, now + (dur || 0.06));
    osc.connect(gain); gain.connect(audioCtx.destination);
    osc.start(now); osc.stop(now + (dur || 0.06) + 0.01);
  } catch (_) {}
}

function rpgToast(msg) {
  rpg.toast = msg;
  rpg.toastTimer = 140;
  rpgPlayBeep(880, 0.09, "triangle", 0.07);
}

// A line from the game's @Words/rpg, with its {placeholders} filled in.
function rpgWords(line, fill) {
  return RETRO_GAME.rpg.words[line].replace(/\{(\w+)\}/g, (_, k) => (fill || {})[k]);
}

function rpgGetJob(id) {
  return rpg.jobs.find(j => j.id === id) || rpg.jobs[0];
}

function rpgJobMaxJp(j) {
  if (!j || !j.skills || !j.skills.length) return 0;
  let mx = 0;
  for (const sid of j.skills) {
    const sk = RETRO_GAME.rpg.skills[sid];
    if (sk && (sk.jpCost || 0) > mx) mx = sk.jpCost || 0;
  }
  return mx;
}

function rpgJobMastered(m, jobId) {
  const j = rpgGetJob(jobId);
  if (!j) return false;
  const need = rpgJobMaxJp(j);
  const jp = (m && m.jobJp && m.jobJp[jobId]) || 0;
  return need > 0 ? jp >= need : jp >= 10;
}

function rpgMasteredCount(m) {
  if (!m) return 0;
  let n = 0;
  for (const j of rpg.jobs) {
    if (rpgJobMastered(m, j.id)) n++;
  }
  return n;
}

function rpgIsGear(it) {
  return !!(it && (it.kind === "weapon" || it.kind === "armor" || it.kind === "accessory"));
}

function rpgGetItem(id) {
  return id ? (rpg.items.find(i => i.id === id) || null) : null;
}

function rpgCanEquip(m, it) {
  if (!m || !it || !rpgIsGear(it)) return false;
  if (!it.jobs || !it.jobs.length) return true;
  return it.jobs.includes(m.job) || (it.kind === "accessory" && m.subJob && it.jobs.includes(m.subJob));
}

// Everything owned for one gear slot: wearable gear first, then gear another job could use, then (UNEQUIP).
function rpgGearChoices(m, slot) {
  const owned = rpg.items.filter(it => it.qty > 0 && it.kind === slot);
  const choices = owned.filter(it => rpgCanEquip(m, it)).map(it => ({ item: it, usable: true }));
  for (const it of owned) if (!rpgCanEquip(m, it)) choices.push({ item: it, usable: false });
  if (m && m.gear && m.gear[slot]) choices.push({ item: null, usable: true });
  return choices;
}

function rpgGearJobNames(it) {
  return (it.jobs || []).map(jid => rpgGetJob(jid)?.name || jid);
}

function rpgGearBonuses(m) {
  const b = { hp: 0, mp: 0, atk: 0, def: 0, spd: 0 };
  if (!m || !m.gear) return b;
  for (const sl of ["weapon", "armor", "accessory"]) {
    const it = rpgGetItem(m.gear[sl]);
    if (it) {
      b.hp += it.hp || 0;
      b.mp += it.mp || 0;
      b.atk += it.atk || 0;
      b.def += it.def || 0;
      b.spd += it.spd || 0;
    }
  }
  return b;
}

function rpgUnequipIncompatible(m) {
  if (!m || !m.gear) return;
  for (const sl of ["weapon", "armor", "accessory"]) {
    const id = m.gear[sl];
    if (!id) continue;
    const it = rpgGetItem(id);
    if (it && !rpgCanEquip(m, it)) {
      it.qty = (it.qty || 0) + 1;
      m.gear[sl] = null;
    }
  }
}

function rpgEffStats(m) {
  const j = rpgGetJob(m.job) || { hp: 0, mp: 0, atk: 0, def: 0, spd: 0 };
  const lv = Math.max(0, (m.level || 1) - 1);
  const mast = rpgMasteredCount(m);
  const g = rpgGearBonuses(m);
  return {
    maxHp: Math.max(10, m.baseHp + j.hp + lv * 8 + mast * 5 + g.hp),
    maxMp: Math.max(0, m.baseMp + j.mp + lv * 3 + mast * 2 + g.mp),
    atk: Math.max(2, m.baseAtk + j.atk + lv * 2 + mast + g.atk),
    def: Math.max(1, m.baseDef + j.def + Math.floor(lv * 1.5) + mast + g.def),
    spd: Math.max(2, m.baseSpd + j.spd + Math.floor(lv * 0.9) + mast + g.spd),
  };
}

function rpgInit() {
  if (!RETRO_GAME.rpg) return;
  rpg.mode = "explore";
  rpg.flags = {};
  rpg.gold = 30;
  rpg.toast = "";
  rpg.toastTimer = 0;
  rpg.stepAccum = 0;
  rpg.nextEncSteps = 175 + Math.floor(Math.random() * 95);
  rpg.warpCooldown = 0;
  rpg.warpLatch = false;
  rpg.encFlash = 0;
  rpg.pendingEnc = null;
  rpg.dialog = null;
  rpg.battle = null;
  rpg.menu = null;
  rpg.shop = null;
  rpg.cutscene = null;
  rpg.adventure = null;
  rpg.qol = { xpBoost: 1, skipBattles: false };
  rpg.jobs = RETRO_GAME.rpg.jobs.map(j => ({ ...j }));
  rpg.items = RETRO_GAME.rpg.items.map(it => ({ ...it }));
  rpg.party = RETRO_GAME.rpg.party.map(p => {
    const m = {
      id: p.id, name: p.name, spriteName: p.spriteName, portrait: p.portrait || null, spriteTile: p.spriteTile, palSlot: p.palSlot,
      job: p.job, subJob: p.subJob || null, recruited: !!p.recruited, level: p.level || 1,
      hitWord: p.hitWord, xp: 0, nextXp: 30, baseHp: p.hp, baseMp: p.mp, baseAtk: p.atk, baseDef: p.def, baseSpd: p.spd,
      hp: p.hp, mp: p.mp, jobJp: {}, gear: { weapon: null, armor: null, accessory: null },
    };
    const st = rpgEffStats(m);
    m.hp = st.maxHp; m.mp = st.maxMp;
    return m;
  });
}

function rpgRecruitedParty() {
  return rpg.party.filter(p => p.recruited);
}

function rpgActorHook(actorDef) {
  return (RETRO_GAME.rpg && RETRO_GAME.rpg.actorHooks && RETRO_GAME.rpg.actorHooks[actorDef.name]) || null;
}

function rpgActorVisible(actorDef) {
  const h = rpgActorHook(actorDef);
  if (!h) return true;
  if (h.hideIfFlag && rpg.flags[h.hideIfFlag]) return false;
  if (h.requiresFlag && !rpg.flags[h.requiresFlag]) return false;
  return true;
}

function rpgRefreshRoomActors() {
  if (!rpg.active) return;
  for (const ent of state.entities) {
    const def = RETRO_GAME.actors[ent.def];
    if (def.behavior === BEHAV_TOPDOWN) continue;
    ent.active = rpgActorVisible(def);
  }
}

function rpgWarpTo(roomIdx, wx, wy) {
  loadRoom(roomIdx);
  rpgRefreshRoomActors();
  const room = activeRoom(state.roomIdx);
  const meta = RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[room.name];
  if (meta && meta.label) {
    state.bannerText = meta.label;
    state.bannerTimer = 110;
  }
  const player = state.entities.find(e => e.active && RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN);
  if (player && wx != null && wy != null) {
    player.x = wx * 8;
    player.y = wy * 8;
  }
  rpg.warpCooldown = 14;
  rpg.warpLatch = true;
  rpg.stepAccum = 0;
  rpgPlayBeep(440, 0.08, "triangle", 0.06);
  rpgSave(true);
}

const rpgSaveKey = "vectrune_retro_save_" + RETRO_GAME.name;
const RPG_SLOTS = ["1", "2", "3", "auto"];
function rpgSlotKey(slotId) {
  return (!slotId || slotId === "auto") ? rpgSaveKey : (rpgSaveKey + "_slot_" + slotId);
}
function rpgGetSlotMeta(slotId) {
  try {
    const raw = localStorage.getItem(rpgSlotKey(slotId));
    if (!raw) return null;
    const d = JSON.parse(raw);
    const lead = Array.isArray(d.party) && d.party[0] ? d.party[0] : null;
    const members = Array.isArray(d.party)
      ? d.party.filter(p => p.recruited).map(p => ({ id: p.id, job: p.job }))
      : [];
    return {
      roomLabel: d.roomLabel || "WORLD",
      level: lead ? (lead.level || 1) : 1,
      gold: Number(d.gold) || 0,
      savedAt: Number(d.savedAt) || 0,
      members,
    };
  } catch (_) { return null; }
}
function rpgHasSave() {
  try { return RPG_SLOTS.some(s => !!localStorage.getItem(rpgSlotKey(s))); } catch (_) { return false; }
}
function rpgSave(silent, slotId) {
  if (!rpg.active) return false;
  const targetSlot = slotId || "auto";
  if (targetSlot === "auto" && rpg.qol && rpg.qol.autoSave === false) return false;
  try {
    const player = state.entities.find(e => e.active && RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN);
    const r = activeRoom(state.roomIdx);
    const meta = (r && RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[r.name]) || null;
    const roomLabel = (meta && meta.label) ? meta.label.replace(/\s*\([^)]*\)/g, "").trim() : (r ? r.name.toUpperCase() : "WORLD");
    const payload = {
      roomIdx: state.roomIdx,
      roomLabel,
      savedAt: Date.now(),
      px: player ? Math.floor(player.x) : null,
      py: player ? Math.floor(player.y) : null,
      gold: rpg.gold,
      flags: rpg.flags,
      qol: rpg.qol || { xpBoost: 1, skipBattles: false, autoSave: true },
      jobs: rpg.jobs.map(j => ({ id: j.id, unlocked: !!j.unlocked })),
      items: rpg.items.map(it => ({ id: it.id, qty: it.qty || 0 })),
      party: rpg.party.map(m => ({
        id: m.id, job: m.job, subJob: m.subJob, recruited: !!m.recruited,
        level: m.level, xp: m.xp, nextXp: m.nextXp, hp: m.hp, mp: m.mp, jobJp: m.jobJp || {},
        gear: m.gear || { weapon: null, armor: null, accessory: null },
      })),
    };
    localStorage.setItem(rpgSlotKey(targetSlot), JSON.stringify(payload));
    if (!silent) rpgToast(targetSlot === "auto" ? "AUTO-SAVED!" : ("SAVED TO SLOT " + targetSlot + "!"));
    return true;
  } catch (_) { return false; }
}
function rpgLoad(slotId) {
  if (!rpg.active) return false;
  try {
    let targetSlot = slotId || null;
    if (!targetSlot) {
      let bestSlot = null, bestTs = -1;
      for (const s of RPG_SLOTS) {
        const m = rpgGetSlotMeta(s);
        if (m && m.savedAt >= bestTs) { bestTs = m.savedAt; bestSlot = s; }
      }
      targetSlot = bestSlot || "auto";
    }
    const raw = localStorage.getItem(rpgSlotKey(targetSlot));
    if (!raw) return false;
    const data = JSON.parse(raw);
    rpgInit();
    rpg.gold = Number(data.gold) || 0;
    rpg.flags = data.flags || {};
    if (data.qol) {
      rpg.qol = {
        xpBoost: [1, 2, 4].includes(Number(data.qol.xpBoost)) ? Number(data.qol.xpBoost) : 1,
        skipBattles: !!data.qol.skipBattles,
        autoSave: data.qol.autoSave !== false,
      };
    }
    if (Array.isArray(data.jobs)) {
      for (const sj of data.jobs) {
        const j = rpg.jobs.find(x => x.id === sj.id);
        if (j) j.unlocked = !!sj.unlocked;
      }
    }
    if (Array.isArray(data.items)) {
      for (const si of data.items) {
        const it = rpg.items.find(x => x.id === si.id);
        if (it) it.qty = Number(si.qty) || 0;
      }
    }
    if (Array.isArray(data.party)) {
      for (const sp of data.party) {
        const m = rpg.party.find(x => x.id === sp.id);
        if (m) {
          m.job = sp.job || m.job; m.subJob = sp.subJob || null; m.recruited = !!sp.recruited;
          m.level = sp.level || 1; m.xp = sp.xp || 0; m.nextXp = sp.nextXp || 30;
          m.hp = sp.hp != null ? sp.hp : m.hp; m.mp = sp.mp != null ? sp.mp : m.mp;
          m.jobJp = sp.jobJp || {};
          m.gear = sp.gear || { weapon: null, armor: null, accessory: null };
        }
      }
    }
    loadRoom(Number(data.roomIdx) || 0);
    rpgRefreshRoomActors();
    const player = state.entities.find(e => e.active && RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN);
    if (player && data.px != null && data.py != null) { player.x = data.px; player.y = data.py; }
    const r = activeRoom(state.roomIdx);
    const meta = RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[r.name];
    if (meta && meta.label) { state.bannerText = meta.label; state.bannerTimer = 110; }
    rpgToast(targetSlot === "auto" ? "LOADED AUTO-SAVE!" : ("LOADED SLOT " + targetSlot + "!"));
    return true;
  } catch (_) { return false; }
}

function rpgOpenDialog(dialogId) {
  let d = RETRO_GAME.rpg.dialogs[dialogId];
  if (!d) return;
  // An alternate dialog can have its own alternate, so a character can step through a story.
  for (let hops = 0; hops < 32; hops++) {
    const alt = d.altDialog && RETRO_GAME.rpg.dialogs[d.altDialog];
    const moveOn = (d.setFlag && rpg.flags[d.setFlag])
      || (d.requiresFlag && !rpg.flags[d.requiresFlag])
      || (d.untilFlags || []).some(f => rpg.flags[f]);
    if (!alt || !moveOn) break;
    d = alt;
  }
  rpg.mode = "dialog";
  rpg.dialog = { data: d, lineIdx: 0, charIdx: 0, since: state.frame };
  rpgPlayBeep(620, 0.05, "square", 0.05);
}

function rpgFinishDialog(innConfirm) {
  const d = rpg.dialog.data;
  rpg.dialog = null;
  rpg.mode = "explore";
  if (d.setFlag) rpg.flags[d.setFlag] = true;
  if (d.unlockJob) {
    const j = rpgGetJob(d.unlockJob);
    if (j && !j.unlocked) {
      j.unlocked = true;
      rpgToast(rpgWords("new_job", { name: j.name }));
    }
  }
  if (d.recruit) {
    const p = rpg.party.find(m => m.id === d.recruit);
    if (p && !p.recruited) {
      p.recruited = true;
      const st = rpgEffStats(p);
      p.hp = st.maxHp; p.mp = st.maxMp;
      rpgToast(rpgWords("friend_joins", { name: p.name }));
    }
  }
  if (d.giveItem) {
    const it = rpg.items.find(i => i.id === d.giveItem);
    if (it) {
      const have = it.qty || 0;
      it.qty = it.kind === "key" ? 1 : have + 1;
      if (it.qty > have) rpgToast("GOT " + it.name + "!");
    }
  }
  if (d.giveGold) {
    rpg.gold = Math.max(0, rpg.gold + d.giveGold);
    rpgToast("+" + d.giveGold + " GOLD!");
  }
  if (d.innCost > 0) {
    if (innConfirm) {
      if (rpg.gold >= d.innCost) {
        rpg.gold -= d.innCost;
        for (const p of rpgRecruitedParty()) {
          const st = rpgEffStats(p);
          p.hp = st.maxHp; p.mp = st.maxMp;
        }
        rpgToast("INN REST (-" + d.innCost + "G) FULL HP/MP!");
        rpgPlayBeep(523, 0.09, "triangle", 0.07);
        setTimeout(() => rpgPlayBeep(659, 0.09, "triangle", 0.07), 100);
        setTimeout(() => rpgPlayBeep(784, 0.14, "triangle", 0.08), 210);
      } else {
        rpgToast("NEED " + d.innCost + "G TO STAY AT INN!");
        rpgPlayBeep(180, 0.09, "sawtooth", 0.06);
      }
    } else {
      rpgToast("MAYBE NEXT TIME!");
    }
  } else if (d.healParty) {
    for (const p of rpgRecruitedParty()) {
      const st = rpgEffStats(p);
      p.hp = st.maxHp; p.mp = st.maxMp;
    }
    rpgToast("PARTY RESTORED!");
  }
  rpgRefreshRoomActors();
  rpgSave(true);
  if (d.victory) {
    state.mode = 3;
    selectMusic(RETRO_GAME.victory.music);
    return;
  }
  if (d.startBattle) {
    rpgStartBattle(d.startBattle);
    return;
  }
  if (d.openShop && RETRO_GAME.rpg.shops && RETRO_GAME.rpg.shops[d.openShop]) {
    rpgOpenShop(d.openShop);
    return;
  }
  if (d.playAdventure && RETRO_GAME.rpg.adventures && RETRO_GAME.rpg.adventures[d.playAdventure]) {
    rpgStartAdventure(d.playAdventure);
    return;
  }
  if (d.gotoRoom != null) {
    rpgWarpTo(d.gotoRoom, null, null);
  }
}

function rpgOpenShop(shopId) {
  const sh = RETRO_GAME.rpg.shops && RETRO_GAME.rpg.shops[shopId];
  if (!sh) return;
  rpg.mode = "shop";
  rpg.shop = { data: sh, tab: 0, cursor: 0, scroll: 0 };
  rpgPlayBeep(740, 0.06, "triangle", 0.06);
}

function rpgStartBattle(encId) {
  const enc = RETRO_GAME.rpg.encounters[encId];
  if (!enc) return;
  const enemies = enc.enemies.map((eid, idx) => {
    const tpl = RETRO_GAME.rpg.enemies[eid];
    return {
      id: eid, uid: idx, name: tpl.name, spriteName: tpl.spriteName, spriteTile: tpl.spriteTile, palSlot: tpl.palSlot,
      hp: tpl.hp, maxHp: tpl.hp, atk: tpl.atk, def: tpl.def, spd: tpl.spd,
      xp: tpl.xp, jp: tpl.jp, gold: tpl.gold, skills: tpl.skills || [], boss: !!tpl.boss,
      atb: Math.floor(Math.random() * 35), status: null, flash: 0, lunge: 0,
      guardItem: tpl.guardItem, guardFlag: tpl.guardFlag, guardHint: tpl.guardHint, guardBreak: tpl.guardBreak,
      guarded: !!(tpl.guardItem || tpl.guardFlag) && !(tpl.guardFlag && rpg.flags[tpl.guardFlag]),
    };
  });
  const allies = rpgRecruitedParty().map((m, idx) => {
    const st = rpgEffStats(m);
    m.hp = Math.min(m.hp, st.maxHp);
    m.mp = Math.min(m.mp, st.maxMp);
    return {
      member: m, idx, atb: 25 + idx * 14, status: null, flash: 0, lunge: 0,
    };
  });
  rpg.mode = "battle";
  rpg.battle = {
    enc,
    prevMusic: activeRoom(state.roomIdx).music,
    enemies,
    allies,
    readyQueue: [],
    activeAlly: null,
    phase: "active", // "active" | "victory" | "defeat"
    subMenu: "main", // "main" | "skills" | "items" | "target"
    cursor: 0,
    subCursor: 0,
    targetCursor: 0,
    pendingAction: null,
    log: enemies.length === 1 ? (enemies[0].name + " BLOCKS THE WAY!") : rpgWords("battle_start"),
    logTimer: 90,
    popups: [],
    rewards: null,
  };
  for (const e of enemies) {
    if (e.guardFlag && !e.guarded) rpgBreakGuard(e);
  }
  if (enc.music >= 0) selectMusic(enc.music);
  rpgPlayBeep(220, 0.12, "sawtooth", 0.08);
}

function rpgBattleGround(vw, vh) {
  const boxH = vh <= 165 ? 46 : 54;
  const boxY = vh - boxH - 3;
  return { boxH, boxY, horizon: Math.floor(boxY * 0.44) };
}

function rpgBattleSpriteBox(spriteName, isEnemy, boss, compact) {
  const ovs = RETRO_GAME.spriteOverrides || {};
  const is16 = !!activeChipset.is16Bit;
  const ov = (isEnemy && is16 ? ovs[spriteName + "/battle16"] : null)
    || ovs[spriteName + "/" + activeChipset.id]
    || (is16 ? ovs[spriteName + "/16bit"] : null)
    || ovs[spriteName];
  let w = ov ? ov.w : 8, h = ov ? ov.h : 8;
  let scale = compact ? 1.5 : 2;
  if (isEnemy) {
    if (w >= 32) scale = compact ? 1.0 : (boss ? 1.55 : 1.25);
    else if (w >= 24) scale = compact ? 1.0 : (boss ? 1.75 : 1.45);
    else if (w >= 16) scale = compact ? 1.0 : (boss && is16 ? 2.0 : (is16 ? 1.5 : 1.25));
  } else if (w >= 16) {
    scale = compact ? 1.0 : (is16 ? 1.5 : 1.25);
  } else {
    w = 8; h = 8;
  }
  return { scale, w: Math.ceil(w * scale), h: Math.ceil(h * scale) };
}

// Both sides stand on the ground between the horizon and the command box, back row first,
// each row stepping toward its own screen edge. x/y is the sprite's top-left; feet is the ground line.
function rpgBattleLayout(vw, vh) {
  const b = rpg.battle;
  const compact = vw < 210;
  const { boxY, horizon } = rpgBattleGround(vw, vh);
  const back = horizon + Math.floor((boxY - horizon) * 0.3), front = boxY - 5;
  const rowFeet = (idx, count) => count < 2
    ? Math.round(back + (front - back) * 0.7)
    : Math.round(back + (front - back) * idx / (count - 1));
  const stagger = compact ? 4 : 7;
  const enemies = b.enemies.map((e, idx) => {
    const box = rpgBattleSpriteBox(e.spriteName, true, e.boss, compact);
    const feet = Math.max(rowFeet(idx, b.enemies.length), box.h + 22); // tall bosses stay below the log bar
    return { ...box, feet, x: Math.floor(vw * 0.05) + (b.enemies.length - 1 - idx) * stagger, y: feet - box.h };
  });
  const allies = b.allies.map((a, idx) => {
    const box = rpgBattleSpriteBox(a.member.spriteName, false, false, compact);
    const feet = rowFeet(idx, b.allies.length);
    return { ...box, feet, x: Math.floor(vw * (compact ? 0.7 : 0.74)) + idx * stagger, y: feet - box.h };
  });
  return { enemies, allies };
}

function rpgBattlePopup(x, y, text, color) {
  if (!rpg.battle) return;
  rpg.battle.popups.push({ x, y, text: String(text), color: color || "#ffffff", life: 42 });
}

// A guarded enemy takes 1 damage a hit and strikes harder until its guard_item is used or its guard_flag is set.
const RPG_GUARD_ATTACK = 1.6, RPG_GUARD_STUN = 40;

function rpgBreakGuard(e) {
  const b = rpg.battle;
  e.guarded = false;
  e.atb = -RPG_GUARD_STUN;
  e.flash = 24;
  if (b.guardClue === e) b.guardClue = null;
  b.log = e.guardBreak || (e.name + "'S GUARD IS DOWN!");
}

function rpgGuardedDamage(e, dmg) {
  if (!e.guarded) return dmg;
  rpg.battle.guardClue = e;
  return 1;
}

// Guard breakers for the enemies on screen come first, then ordinary battle items.
function rpgBattleItems() {
  const breaks = (it) => rpg.battle.enemies.some(e => e.hp > 0 && e.guarded && e.guardItem === it.id);
  const owned = rpg.items.filter(it => it.qty > 0);
  return owned.filter(breaks).concat(
    owned.filter(it => !breaks(it) && it.kind !== "key" && it.kind !== "camp" && !rpgIsGear(it)));
}

function rpgMemberCommands(m) {
  const cmds = [{ id: "fight", label: "FIGHT" }];
  const pj = rpgGetJob(m.job);
  if (pj && pj.skills && pj.skills.length) cmds.push({ id: "primary", label: pj.command, jobId: pj.id });
  if (m.subJob && m.subJob !== m.job) {
    const sj = rpgGetJob(m.subJob);
    if (sj && sj.skills && sj.skills.length) cmds.push({ id: "sub", label: sj.command, jobId: sj.id });
  }
  cmds.push({ id: "item", label: "ITEM" });
  if (rpg.battle && (rpg.battle.enc.canFlee || rpg.battle.enemies.some(e => e.hp > 0 && e.guarded))) cmds.push({ id: "flee", label: "FLEE" });
  return cmds;
}

function rpgJobSkillsFor(m, jobId) {
  const j = rpgGetJob(jobId);
  if (!j) return [];
  const jp = (m.jobJp && m.jobJp[jobId]) || 0;
  return (j.skills || []).map(sid => {
    const sk = RETRO_GAME.rpg.skills[sid];
    return sk ? { ...sk, learned: jp >= (sk.jpCost || 0) } : null;
  }).filter(Boolean);
}

function rpgExecuteAllyAction(ally, act, targetIdx) {
  const b = rpg.battle;
  const m = ally.member;
  const st = rpgEffStats(m);
  ally.atb = 0;
  ally.lunge = 12;
  const aliveEnemies = b.enemies.filter(e => e.hp > 0);
  const aliveAllies = b.allies.filter(a => a.member.hp > 0);
  const vw = activeChipset.width, vh = activeChipset.height;
  const layout = rpgBattleLayout(vw, vh);
  const overhead = (p) => ({ x: p.x + Math.floor(p.w / 2), y: p.y + Math.floor(p.h * 0.4) });
  const enemyPos = (e) => overhead(layout.enemies[e.uid]);
  const allyPos = (a) => overhead(layout.allies[a.idx]);

  if (act.type === "fight") {
    const tgt = b.enemies[targetIdx] && b.enemies[targetIdx].hp > 0 ? b.enemies[targetIdx] : aliveEnemies[0];
    if (!tgt) return;
    const isCrit = Math.random() < 0.11;
    const rawDmg = Math.max(2, st.atk * 2 - tgt.def + Math.floor(Math.random() * 5));
    const dmg = rpgGuardedDamage(tgt, isCrit ? Math.floor(rawDmg * 1.55) : rawDmg);
    tgt.hp = Math.max(0, tgt.hp - dmg);
    tgt.flash = isCrit ? 20 : 14;
    const p = enemyPos(tgt);
    rpgBattlePopup(p.x, p.y, (isCrit ? "CRIT! -" : "-") + dmg, isCrit ? "#ffe46b" : "#ffcd75");
    b.log = m.name + (isCrit ? " CRITS " : (" " + (m.hitWord || "HITS") + " ")) + tgt.name + " FOR " + dmg + "!";
    rpgPlayBeep(isCrit ? 520 : 300, isCrit ? 0.11 : 0.08, "square", 0.075);
  } else if (act.type === "flee") {
    if (aliveEnemies.some(e => e.guarded) || Math.random() < 0.78) {
      b.log = "GOT AWAY SAFELY!";
      rpgPlayBeep(660, 0.08, "triangle", 0.06);
      rpgEndBattle(false);
      return;
    } else {
      b.log = "COULD NOT ESCAPE!";
      rpgPlayBeep(180, 0.1, "sawtooth", 0.06);
    }
  } else if (act.type === "item") {
    const it = act.item;
    if (it.qty <= 0) return;
    const guarded = aliveEnemies.find(e => e.guarded && e.guardItem === it.id);
    if (guarded) {
      rpgBreakGuard(guarded);
      const gp = enemyPos(guarded);
      rpgBattlePopup(gp.x, gp.y, "GUARD DOWN!", "#ffe46b");
      [392, 523, 784].forEach((f, i) => setTimeout(() => rpgPlayBeep(f, 0.1, "square", 0.07), i * 80));
      return;
    }
    it.qty--;
    const tgt = b.allies[targetIdx] || ally;
    const tst = rpgEffStats(tgt.member);
    const p = allyPos(tgt);
    if (it.kind === "heal_hp") {
      tgt.member.hp = Math.min(tst.maxHp, tgt.member.hp + it.power);
      rpgBattlePopup(p.x, p.y, "+" + it.power, "#4ae396");
      b.log = m.name + " USED " + it.name + " ON " + tgt.member.name + "!";
    } else if (it.kind === "heal_mp") {
      tgt.member.mp = Math.min(tst.maxMp, tgt.member.mp + it.power);
      rpgBattlePopup(p.x, p.y, "+" + it.power + "MP", "#73eff7");
      b.log = m.name + " RESTORED MP WITH " + it.name + "!";
    } else if (it.kind === "revive") {
      tgt.member.hp = Math.max(1, Math.min(tst.maxHp, it.power));
      rpgBattlePopup(p.x, p.y, "REVIVE!", "#4ae396");
      b.log = tgt.member.name + " IS BACK IN ACTION!";
    }
    rpgPlayBeep(740, 0.09, "triangle", 0.06);
  } else if (act.type === "skill") {
    const sk = act.skill;
    if (m.mp < sk.mp) { b.log = "NOT ENOUGH MP!"; return; }
    m.mp -= sk.mp;
    if (sk.sfx >= 0) playSfx(sk.sfx);
    else rpgPlayBeep(520, 0.09, "square", 0.07);

    if (sk.kind === "heal") {
      const targets = sk.target === "all_allies" ? aliveAllies : (sk.target === "self" ? [ally] : [b.allies[targetIdx] || ally]);
      for (const a of targets) {
        const ast = rpgEffStats(a.member);
        const amt = sk.power + Math.floor(st.atk * 0.6);
        a.member.hp = Math.min(ast.maxHp, a.member.hp + amt);
        const p = allyPos(a);
        rpgBattlePopup(p.x, p.y, "+" + amt, "#4ae396");
      }
      b.log = m.name + " USED " + sk.name + "!";
    } else if (sk.kind === "revive") {
      const a = b.allies[targetIdx] || ally;
      const ast = rpgEffStats(a.member);
      a.member.hp = Math.max(1, Math.min(ast.maxHp, Math.floor(ast.maxHp * 0.5) + sk.power));
      const p = allyPos(a);
      rpgBattlePopup(p.x, p.y, "UP!", "#4ae396");
      b.log = m.name + " REVIVED " + a.member.name + "!";
    } else if (sk.kind === "buff_haste") {
      const targets = sk.target === "all_allies" ? aliveAllies : [b.allies[targetIdx] || ally];
      for (const a of targets) {
        a.status = "haste";
        const p = allyPos(a);
        rpgBattlePopup(p.x, p.y, "HASTE!", "#73eff7");
      }
      b.log = m.name + " PLAYED " + sk.name + "!";
    } else if (sk.kind === "debuff_slow") {
      const targets = sk.target === "all_enemies" ? aliveEnemies : [b.enemies[targetIdx] || aliveEnemies[0]].filter(Boolean);
      for (const e of targets) {
        e.status = "slow"; e.flash = 10;
        const p = enemyPos(e);
        rpgBattlePopup(p.x, p.y, sk.name + "!", "#b8a8ff");
      }
      b.log = m.name + " CAST " + sk.name + "!";
    } else if (sk.kind === "steal") {
      const e = b.enemies[targetIdx] && b.enemies[targetIdx].hp > 0 ? b.enemies[targetIdx] : aliveEnemies[0];
      if (e) {
        const dmg = rpgGuardedDamage(e, Math.max(2, Math.floor(st.atk * 1.2 + sk.power * 0.4) - e.def));
        e.hp = Math.max(0, e.hp - dmg); e.flash = 12;
        const loot = Math.max(5, Math.floor(e.gold * 0.6));
        rpg.gold += loot;
        const p = enemyPos(e);
        rpgBattlePopup(p.x, p.y, "-" + dmg + " +" + loot + "G", "#ffcd75");
        b.log = m.name + " SWIPED " + loot + "G FROM " + e.name + "!";
      }
    } else {
      const isAoe = sk.kind === "aoe_physical" || sk.kind === "aoe_magic" || sk.target === "all_enemies";
      const targets = isAoe ? aliveEnemies : [b.enemies[targetIdx] && b.enemies[targetIdx].hp > 0 ? b.enemies[targetIdx] : aliveEnemies[0]].filter(Boolean);
      for (const e of targets) {
        const base = (sk.kind === "magic" || sk.kind === "aoe_magic") ? (sk.power + st.atk * 1.5) : (sk.power + st.atk * 1.8);
        const dmg = rpgGuardedDamage(e, Math.max(3, Math.floor(base - e.def * (sk.kind.includes("magic") ? 0.5 : 0.9) + Math.random() * 5)));
        e.hp = Math.max(0, e.hp - dmg);
        e.flash = 14;
        const p = enemyPos(e);
        rpgBattlePopup(p.x, p.y, "-" + dmg, sk.kind.includes("magic") ? "#73eff7" : "#ff6b6b");
        if (sk.kind === "drain") {
          const heal = Math.max(2, Math.floor(dmg * 0.5));
          m.hp = Math.min(st.maxHp, m.hp + heal);
          const ap = allyPos(ally);
          rpgBattlePopup(ap.x, ap.y, "+" + heal, "#4ae396");
        }
      }
      b.log = m.name + " UNLEASHED " + sk.name + "!";
    }
  }
  rpgCheckBattleOutcome();
}

function rpgEnemyAct(enemy) {
  const b = rpg.battle;
  const aliveAllies = b.allies.filter(a => a.member.hp > 0);
  if (!aliveAllies.length) return;
  enemy.atb = 0;
  enemy.lunge = 12;
  const force = enemy.guarded ? RPG_GUARD_ATTACK : 1;
  const layout = rpgBattleLayout(activeChipset.width, activeChipset.height);
  const hitPopup = (tgt, dmg) => {
    const p = layout.allies[tgt.idx];
    rpgBattlePopup(p.x + Math.floor(p.w / 2), p.y + Math.floor(p.h * 0.4), "-" + dmg, "#ff595e");
  };
  let sk = null;
  if (enemy.skills.length && Math.random() < 0.38) {
    const sid = enemy.skills[Math.floor(Math.random() * enemy.skills.length)];
    sk = RETRO_GAME.rpg.skills[sid] || null;
  }
  const isAoe = !!(sk && (sk.kind === "aoe_physical" || sk.kind === "aoe_magic" || sk.target === "all_enemies" || sk.target === "all_allies"));
  if (isAoe) {
    for (const tgt of aliveAllies) {
      const tst = rpgEffStats(tgt.member);
      const dmg = Math.max(2, Math.floor((enemy.atk * 1.25 + sk.power * 0.45 - tst.def * 0.65) * 0.78 * force));
      tgt.member.hp = Math.max(0, tgt.member.hp - dmg);
      tgt.flash = 14;
      hitPopup(tgt, dmg);
    }
    b.log = rpgWords("party_hit", { name: enemy.name, skill: sk.name });
    rpgPlayBeep(140, 0.12, "sawtooth", 0.075);
  } else {
    const tgt = aliveAllies[Math.floor(Math.random() * aliveAllies.length)];
    const tst = rpgEffStats(tgt.member);
    let dmg = Math.max(1, enemy.atk * 2 - tst.def + Math.floor(Math.random() * 4));
    let moveName = "ATTACKS";
    if (sk) {
      moveName = "USES " + sk.name + " ON";
      dmg = Math.max(2, Math.floor(enemy.atk * 1.4 + sk.power * 0.55 - tst.def * 0.7));
    }
    dmg = Math.floor(dmg * force);
    tgt.member.hp = Math.max(0, tgt.member.hp - dmg);
    tgt.flash = 14;
    hitPopup(tgt, dmg);
    b.log = enemy.name + " " + moveName + " " + tgt.member.name + " (" + dmg + ")!";
    rpgPlayBeep(150, 0.09, "sawtooth", 0.07);
  }
  rpgCheckBattleOutcome();
}

function rpgCheckBattleOutcome() {
  const b = rpg.battle;
  if (!b || b.phase !== "active") return;
  if (b.enemies.every(e => e.hp <= 0)) {
    b.phase = "victory";
    let xp = 0, jp = 0, gold = 0;
    for (const e of b.enemies) { xp += e.xp; jp += e.jp; gold += e.gold; }
    const boost = (rpg.qol && rpg.qol.xpBoost) || 1;
    if (boost > 1) {
      xp = Math.floor(xp * boost);
      jp = Math.floor(jp * boost);
    }
    rpg.gold += gold;
    const lvUps = [];
    for (const a of b.allies) {
      if (a.member.hp <= 0) a.member.hp = 1;
      a.member.xp += xp;
      const oldJp = a.member.jobJp[a.member.job] || 0;
      const newJp = oldJp + jp;
      a.member.jobJp[a.member.job] = newJp;
      const pj = rpgGetJob(a.member.job);
      if (pj && pj.skills) {
        for (const sid of pj.skills) {
          const sk = RETRO_GAME.rpg.skills[sid];
          if (sk && sk.jpCost > 0 && oldJp < sk.jpCost && newJp >= sk.jpCost) {
            lvUps.push(a.member.name.slice(0, 4) + "+" + sk.name);
          }
        }
        const mxJp = rpgJobMaxJp(pj);
        if (mxJp > 0 && oldJp < mxJp && newJp >= mxJp) {
          lvUps.push("★" + a.member.name.slice(0, 4) + " MASTER!");
        }
      }
      if (a.member.subJob && a.member.subJob !== a.member.job && jp > 0) {
        const subGain = Math.max(1, Math.floor(jp * 0.3));
        a.member.jobJp[a.member.subJob] = (a.member.jobJp[a.member.subJob] || 0) + subGain;
      }
      while (a.member.xp >= a.member.nextXp) {
        a.member.xp -= a.member.nextXp;
        a.member.level++;
        a.member.nextXp = Math.floor(a.member.nextXp * 1.38);
        const st = rpgEffStats(a.member);
        a.member.hp = st.maxHp; a.member.mp = st.maxMp;
        lvUps.push(a.member.name + " LV" + a.member.level);
      }
    }
    if (b.enc.victoryFlag) rpg.flags[b.enc.victoryFlag] = true;
    if (b.enc.victoryItem) {
      const it = rpg.items.find(i => i.id === b.enc.victoryItem);
      if (it) it.qty = (it.qty || 0) + 1;
    }
    if (b.enc.victoryJob) {
      const j = rpgGetJob(b.enc.victoryJob);
      if (j) j.unlocked = true;
    }
    b.rewards = { xp, jp, gold, lvUps };
    b.log = "VICTORY! +" + xp + "XP +" + jp + "JP +" + gold + "G";
    if (RETRO_GAME.victory && RETRO_GAME.victory.music >= 0) selectMusic(RETRO_GAME.victory.music);
    rpgPlayBeep(784, 0.14, "triangle", 0.08);
  } else if (b.allies.every(a => a.member.hp <= 0)) {
    b.phase = "defeat";
    b.log = rpgWords("battle_lost");
    selectMusic(RETRO_GAME.gameover.music);
  }
}

function rpgEndBattle(won) {
  const b = rpg.battle;
  const enc = b ? b.enc : null;
  const prevMusic = b ? b.prevMusic : -1;
  rpg.battle = null;
  rpg.mode = "explore";
  rpgRefreshRoomActors();
  if (won) rpgSave(true);
  if (prevMusic >= 0) selectMusic(prevMusic);
  if (won && enc && enc.victoryDialog) {
    rpgOpenDialog(enc.victoryDialog);
  }
}

function rpgOpenMenu() {
  rpg.mode = "menu";
  rpg.menu = { tab: 0, memberIdx: 0, slot: 0, cursor: 0, choosing: false, itemTarget: false };
  playPauseChime(true);
}

function rpgStartAdventure(advId, isReplay) {
  const adv = RETRO_GAME.rpg && RETRO_GAME.rpg.adventures && RETRO_GAME.rpg.adventures[advId];
  if (!adv) return;
  rpg.mode = "adventure";
  rpg.adventure = {
    data: adv,
    isReplay: !!isReplay,
    phase: "dream",
    tick: 0,
    sceneIdx: 0,
    cursor: 0,
    lastWin: false,
    lastMsg: "",
    lastThought: "",
  };
  const notes = [392, 440, 494, 587, 659, 587, 494, 587, 784];
  notes.forEach((f, i) => setTimeout(() => rpgPlayBeep(f, 0.08, "triangle", 0.07), i * 75));
}

function rpgPlayFloppyChatter() {
  [120, 145, 110, 160, 130, 185, 115].forEach((f, i) => {
    setTimeout(() => rpgPlayBeep(f, 0.045, "square", 0.055), i * 85);
  });
}

function rpgFinishAdventure() {
  const adv = rpg.adventure ? rpg.adventure.data : null;
  const firstClear = adv && !rpg.flags["adv_done_" + adv.id];
  if (adv) rpg.flags["adv_done_" + adv.id] = true;
  rpg.adventure = null;
  rpg.mode = "explore";
  if (firstClear) {
    rpg.gold += 100;
    rpgToast(adv.filename + " RESTORED! +100G");
  } else {
    rpgToast((adv ? adv.filename : "DISK") + " COMPLETE!");
  }
  rpgSave(true);
}

function rpgStartCutscene(csId) {
  const cs = RETRO_GAME.rpg && RETRO_GAME.rpg.cutscenes && RETRO_GAME.rpg.cutscenes[csId];
  if (!cs) return false;
  rpg.mode = "cutscene";
  rpg.cutscene = { data: cs, panelIdx: 0, lineIdx: 0, charIdx: 0, tick: 0 };
  if (cs.music >= 0) selectMusic(cs.music);
  return true;
}

function rpgFinishCutscene() {
  const cs = rpg.cutscene ? rpg.cutscene.data : null;
  rpg.cutscene = null;
  rpg.mode = "explore";
  const targetIdx = cs ? (cs.nextRoom || 0) : 0;
  loadRoom(targetIdx);
  rpgRefreshRoomActors();
  const r0 = activeRoom(targetIdx);
  const m0 = RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[r0.name];
  if (m0 && m0.label) { state.bannerText = m0.label; state.bannerTimer = 110; }
}

function rpgTick(pressed) {
  state.frame++;
  stepMusic();
  if (state.bannerTimer > 0) state.bannerTimer--;
  if (rpg.toastTimer > 0) rpg.toastTimer--;
  if (rpg.warpCooldown > 0) rpg.warpCooldown--;

  if (rpg.encFlash > 0) {
    rpg.encFlash--;
    if (rpg.encFlash === 0 && rpg.pendingEnc) {
      const eid = rpg.pendingEnc;
      rpg.pendingEnc = null;
      rpgStartBattle(eid);
    }
    return;
  }

  // --- PLAYABLE QBASIC TEXT ADVENTURE SEQUENCE (dream wipe, PC boot, QBasic, then 1-4 choices) ---
  if (rpg.mode === "adventure" && rpg.adventure) {
    const av = rpg.adventure;
    const adv = av.data;
    av.tick++;
    if (av.phase === "dream") {
      if ((pressed.a || pressed.start) && av.tick > 18) {
        av.phase = "pc_boot";
        av.tick = 0;
        rpgPlayFloppyChatter();
      }
      return;
    }
    if (av.phase === "pc_boot") {
      if (av.tick === 115 || ((pressed.a || pressed.start) && av.tick > 24)) {
        av.phase = "qbasic";
        av.tick = 0;
        rpgPlayBeep(880, 0.06, "square", 0.05);
      }
      return;
    }
    if (av.phase === "qbasic") {
      if (av.tick === 130 || ((pressed.a || pressed.start) && av.tick > 20)) {
        av.phase = "play";
        av.tick = 0;
        av.sceneIdx = 0;
        av.cursor = 0;
        rpgPlayBeep(660, 0.06, "square", 0.05);
      }
      return;
    }
    if (av.phase === "play") {
      if (av.isReplay && pressed.b) {
        rpg.adventure = null; rpg.mode = "explore"; rpgPlayBeep(360, 0.04); return;
      }
      const sc = adv.scenes[av.sceneIdx];
      if (!sc) { av.phase = "victory"; av.tick = 0; return; }
      const n = sc.choices.length;
      if (pressed.up) { av.cursor = (av.cursor + n - 1) % n; rpgPlayBeep(520, 0.03, "square", 0.04); }
      if (pressed.down) { av.cursor = (av.cursor + 1) % n; rpgPlayBeep(520, 0.03, "square", 0.04); }
      if (pressed.a || pressed.start) {
        const ch = sc.choices[av.cursor];
        if (ch) {
          av.lastWin = !!ch.win;
          // "message THOUGHT: text" shows the text as a thought bubble from the party leader
          const [msg, thought] = String(ch.result || "").split(/\s*THOUGHT:\s*/);
          av.lastMsg = msg;
          av.lastThought = thought || "";
          av.phase = "result";
          av.tick = 0;
          if (ch.win) {
            rpgPlayBeep(659, 0.07, "square", 0.06);
            setTimeout(() => rpgPlayBeep(880, 0.11, "square", 0.06), 85);
          } else {
            [330, 294, 247, 165].forEach((f, i) => setTimeout(() => rpgPlayBeep(f, 0.11, "sawtooth", 0.06), i * 105));
          }
        }
      }
      return;
    }
    if (av.phase === "result") {
      if ((pressed.a || pressed.start) && av.tick > 12) {
        if (av.lastWin) {
          if (av.sceneIdx + 1 < adv.scenes.length) {
            av.sceneIdx++;
            av.cursor = 0;
            av.phase = "play";
            av.tick = 0;
          } else {
            av.phase = "victory";
            av.tick = 0;
            [523, 659, 784, 1046].forEach((f, i) => setTimeout(() => rpgPlayBeep(f, 0.1, "square", 0.07), i * 95));
          }
        } else {
          // True to the original QBasic games: dying restarts from Stage 1 until you beat it!
          av.sceneIdx = 0;
          av.cursor = 0;
          av.phase = "play";
          av.tick = 0;
        }
      }
      return;
    }
    if (av.phase === "victory") {
      if ((pressed.a || pressed.start) && av.tick > 18) {
        rpgFinishAdventure();
      }
      return;
    }
    return;
  }

  // --- NINJA GAIDEN-STYLE CUTSCENE MODE ---
  if (rpg.mode === "cutscene" && rpg.cutscene) {
    const cs = rpg.cutscene;
    cs.tick++;
    const panel = cs.data.panels[cs.panelIdx];
    if (!panel) { rpgFinishCutscene(); return; }
    const line = panel.lines[cs.lineIdx] || "";
    if (cs.charIdx < line.length) {
      cs.charIdx += 2;
      if (pressed.a || pressed.start) cs.charIdx = line.length;
    } else if (pressed.a || pressed.b || pressed.start) {
      rpgPlayBeep(600, 0.05, "square", 0.05);
      if (cs.lineIdx + 1 < panel.lines.length) {
        cs.lineIdx++;
        cs.charIdx = 0;
      } else if (cs.panelIdx + 1 < cs.data.panels.length) {
        cs.panelIdx++;
        cs.lineIdx = 0;
        cs.charIdx = 0;
        cs.tick = 0;
        const style = ((RETRO_GAME.rpg.sceneArts || {})[cs.data.panels[cs.panelIdx].art] || {}).style;
        if (style === "beam_descend") rpgPlayBeep(120, 0.16, "sawtooth", 0.08);
        if (style === "hero_closeup") rpgPlayBeep(220, 0.12, "square", 0.07);
      } else {
        rpgFinishCutscene();
      }
    }
    return;
  }

  // --- DIALOG MODE ---
  if (rpg.mode === "dialog" && rpg.dialog) {
    if (rpg.dialog.innPrompt) {
      if (pressed.left || pressed.right || pressed.up || pressed.down) {
        rpg.dialog.innChoice = 1 - (rpg.dialog.innChoice || 0);
        rpgPlayBeep(520, 0.03, "square", 0.04);
      } else if (pressed.b) {
        rpgPlayBeep(360, 0.04, "square", 0.04);
        rpgFinishDialog(false);
      } else if (pressed.a || pressed.start) {
        rpgFinishDialog((rpg.dialog.innChoice || 0) === 0);
      }
      return;
    }
    const line = rpg.dialog.data.lines[rpg.dialog.lineIdx] || "";
    if (rpg.dialog.charIdx < line.length) {
      rpg.dialog.charIdx += 2;
      if (pressed.a || pressed.start) rpg.dialog.charIdx = line.length;
    } else if (pressed.a || pressed.start || pressed.b) {
      rpgPlayBeep(660, 0.04, "square", 0.05);
      if (rpg.dialog.lineIdx + 1 < rpg.dialog.data.lines.length) {
        rpg.dialog.lineIdx++;
        rpg.dialog.charIdx = 0;
      } else if (rpg.dialog.data.innCost > 0) {
        rpg.dialog.innPrompt = true;
        rpg.dialog.innChoice = 0; // 0 = YES, 1 = NO
      } else {
        rpgFinishDialog(false);
      }
    }
    return;
  }

  // --- SHOP MODE (BUY / SELL) ---
  if (rpg.mode === "shop" && rpg.shop) {
    const sh = rpg.shop;
    const stock = sh.data.items.map(id => rpgGetItem(id)).filter(Boolean);
    const sellable = rpg.items.filter(it => it.qty > 0 && it.kind !== "key" && (it.price || 0) > 0);
    const list = sh.tab === 0 ? stock : sellable;
    if (pressed.b || pressed.start) {
      rpg.mode = "explore"; rpg.shop = null; rpgSave(true); rpgPlayBeep(360, 0.05); return;
    }
    if (pressed.left || pressed.right) {
      sh.tab = 1 - sh.tab; sh.cursor = 0; sh.scroll = 0; rpgPlayBeep(540, 0.04); return;
    }
    if (list.length) {
      if (sh.cursor >= list.length) sh.cursor = list.length - 1;
      if (pressed.up) { sh.cursor = (sh.cursor + list.length - 1) % list.length; rpgPlayBeep(500, 0.03); }
      if (pressed.down) { sh.cursor = (sh.cursor + 1) % list.length; rpgPlayBeep(500, 0.03); }
      if (pressed.a) {
        const it = list[sh.cursor];
        if (sh.tab === 0) {
          const cost = it.price || 20;
          if (rpg.gold >= cost) {
            rpg.gold -= cost;
            it.qty = (it.qty || 0) + 1;
            rpgToast("BOUGHT " + it.name + "!");
            rpgPlayBeep(880, 0.07, "triangle", 0.07);
          } else {
            rpgToast("NEED " + cost + "G!");
            rpgPlayBeep(180, 0.08, "sawtooth", 0.06);
          }
        } else {
          const val = Math.max(5, Math.floor((it.price || 20) * 0.5));
          it.qty--;
          rpg.gold += val;
          rpgToast("SOLD " + it.name + " +" + val + "G!");
          rpgPlayBeep(760, 0.06, "triangle", 0.06);
        }
      }
    }
    return;
  }

  // --- PARTY / JOBS / GEAR / ITEMS MENU MODE ---
  if (rpg.mode === "menu" && rpg.menu) {
    const mm = rpg.menu;
    const party = rpgRecruitedParty();
    const unlockedJobs = rpg.jobs.filter(j => j.unlocked);
    const inSub = mm.choosing || mm.itemTarget || mm.gearSlotStep > 0 || mm.saveAction;
    if (pressed.start && !inSub) {
      rpg.mode = "explore"; rpg.menu = null; playPauseChime(false); return;
    }
    if (!inSub) {
      if (pressed.left) { mm.tab = (mm.tab + 5) % 6; mm.cursor = 0; mm.scroll = 0; rpgPlayBeep(520, 0.04); }
      if (pressed.right) { mm.tab = (mm.tab + 1) % 6; mm.cursor = 0; mm.scroll = 0; rpgPlayBeep(520, 0.04); }
      if (pressed.b) { rpg.mode = "explore"; rpg.menu = null; playPauseChime(false); return; }
    }
    if (mm.tab === 0) {
      // JOBS tab
      if (!mm.choosing) {
        if (pressed.up) { mm.memberIdx = (mm.memberIdx + party.length - 1) % party.length; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.memberIdx = (mm.memberIdx + 1) % party.length; rpgPlayBeep(500, 0.03); }
        if (pressed.a) {
          mm.choosing = true;
          mm.slot = 0;
          const m = party[mm.memberIdx];
          const curIdx = m ? unlockedJobs.findIndex(j => j.id === m.job) : 0;
          mm.cursor = curIdx >= 0 ? curIdx : 0;
          mm.scroll = 0;
          rpgPlayBeep(680, 0.05);
        }
      } else {
        const m = party[mm.memberIdx];
        if (pressed.left || pressed.right) {
          mm.slot = 1 - mm.slot;
          const targetId = mm.slot === 0 ? m.job : m.subJob;
          const idx = targetId ? unlockedJobs.findIndex(j => j.id === targetId) : mm.cursor;
          if (idx >= 0) mm.cursor = idx;
          rpgPlayBeep(540, 0.03);
        }
        if (pressed.up) { mm.cursor = (mm.cursor + unlockedJobs.length - 1) % unlockedJobs.length; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.cursor = (mm.cursor + 1) % unlockedJobs.length; rpgPlayBeep(500, 0.03); }
        if (pressed.b) { mm.choosing = false; rpgPlayBeep(360, 0.04); }
        if (pressed.a || pressed.start) {
          const picked = unlockedJobs[mm.cursor];
          if (picked && m) {
            if (mm.slot === 0) {
              m.job = picked.id;
              if (m.subJob === picked.id) m.subJob = null;
              rpgUnequipIncompatible(m);
              const st = rpgEffStats(m);
              m.hp = Math.min(m.hp, st.maxHp); m.mp = Math.min(m.mp, st.maxMp);
              rpgToast(m.name + " MAIN: " + picked.name + "!");
              rpgPlayBeep(740, 0.06);
            } else {
              m.subJob = picked.id === m.job ? null : picked.id;
              rpgUnequipIncompatible(m);
              rpgToast(m.name + " SUB: " + (m.subJob ? picked.command : "NONE"));
              rpgPlayBeep(700, 0.06);
            }
          }
        }
      }
    } else if (mm.tab === 1) {
      // GEAR / EQUIPMENT tab (geared towards jobs!)
      const m = party[mm.memberIdx] || party[0];
      const slots = ["weapon", "armor", "accessory"];
      if (!mm.gearSlotStep) {
        if (pressed.up) { mm.memberIdx = (mm.memberIdx + party.length - 1) % party.length; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.memberIdx = (mm.memberIdx + 1) % party.length; rpgPlayBeep(500, 0.03); }
        if (pressed.a) { mm.gearSlotStep = 1; mm.gearSlot = 0; rpgPlayBeep(660, 0.04); }
      } else if (mm.gearSlotStep === 1) {
        if (pressed.up) { mm.gearSlot = (mm.gearSlot + 2) % 3; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.gearSlot = (mm.gearSlot + 1) % 3; rpgPlayBeep(500, 0.03); }
        if (pressed.b) { mm.gearSlotStep = 0; rpgPlayBeep(360, 0.04); }
        if (pressed.a) { mm.gearSlotStep = 2; mm.cursor = 0; mm.scroll = 0; rpgPlayBeep(680, 0.05); }
      } else {
        const slName = slots[mm.gearSlot || 0];
        const choices = rpgGearChoices(m, slName);
        if (mm.cursor >= choices.length) mm.cursor = Math.max(0, choices.length - 1);
        if (!choices.length) {
          if (pressed.a || pressed.b || pressed.start) { mm.gearSlotStep = 1; rpgPlayBeep(360, 0.04); }
          return;
        }
        if (pressed.up) { mm.cursor = (mm.cursor + choices.length - 1) % choices.length; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.cursor = (mm.cursor + 1) % choices.length; rpgPlayBeep(500, 0.03); }
        if (pressed.b) { mm.gearSlotStep = 1; rpgPlayBeep(360, 0.04); }
        if (pressed.a || pressed.start) {
          const choice = choices[mm.cursor];
          const picked = choice && choice.item;
          if (choice && !choice.usable) {
            rpgToast("NEEDS JOB: " + rpgGearJobNames(picked).slice(0, 2).join(" / "));
            rpgPlayBeep(180, 0.08, "sawtooth", 0.06);
          } else if (m && choice) {
            const prevId = m.gear && m.gear[slName];
            if (prevId) {
              const prevIt = rpgGetItem(prevId);
              if (prevIt) prevIt.qty = (prevIt.qty || 0) + 1;
            }
            if (!m.gear) m.gear = { weapon: null, armor: null, accessory: null };
            if (picked) {
              picked.qty--;
              m.gear[slName] = picked.id;
              rpgToast(m.name + " EQUIP: " + picked.name + "!");
            } else {
              m.gear[slName] = null;
              rpgToast(m.name + " UNEQUIPPED " + slName.toUpperCase());
            }
            const st = rpgEffStats(m);
            m.hp = Math.min(m.hp, st.maxHp); m.mp = Math.min(m.mp, st.maxMp);
            rpgPlayBeep(760, 0.06, "triangle", 0.06);
            mm.gearSlotStep = 1;
          }
        }
      }
    } else if (mm.tab === 2) {
      // ITEMS tab (consumables only)
      const usable = rpg.items.filter(it => it.qty > 0 && !rpgIsGear(it));
      if (!mm.itemTarget) {
        if (usable.length) {
          if (mm.cursor >= usable.length) mm.cursor = usable.length - 1;
          if (pressed.up) { mm.cursor = (mm.cursor + usable.length - 1) % usable.length; rpgPlayBeep(500, 0.03); }
          if (pressed.down) { mm.cursor = (mm.cursor + 1) % usable.length; rpgPlayBeep(500, 0.03); }
          if (pressed.a || pressed.start) {
            const it = usable[mm.cursor];
            if (it && it.adventure) {
              rpg.menu = null;
              rpgStartAdventure(it.adventure, true);
              return;
            }
            if (it && it.kind === "key") {
              rpgToast("SAVE IT FOR THE RIGHT MOMENT!");
              rpgPlayBeep(360, 0.05);
            } else if (it && it.kind === "camp" && it.qty > 0) {
              it.qty--;
              for (const pm of party) {
                const pst = rpgEffStats(pm);
                if (it.power >= 900) {
                  pm.hp = pst.maxHp; pm.mp = pst.maxMp;
                } else {
                  pm.hp = Math.min(pst.maxHp, pm.hp + it.power);
                  pm.mp = Math.min(pst.maxMp, pm.mp + Math.floor(it.power * 0.45));
                }
              }
              rpgToast("PARTY RESTED WITH " + it.name + "!");
              rpgPlayBeep(660, 0.08, "triangle", 0.06);
              setTimeout(() => rpgPlayBeep(880, 0.12, "triangle", 0.06), 90);
              rpgSave(true);
            } else {
              mm.itemTarget = true; mm.memberIdx = 0; rpgPlayBeep(660, 0.04);
            }
          }
        }
      } else {
        if (pressed.up) { mm.memberIdx = (mm.memberIdx + party.length - 1) % party.length; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.memberIdx = (mm.memberIdx + 1) % party.length; rpgPlayBeep(500, 0.03); }
        if (pressed.b) { mm.itemTarget = false; rpgPlayBeep(360, 0.04); }
        if (pressed.a || pressed.start) {
          const it = usable[mm.cursor], m = party[mm.memberIdx];
          if (it && m && it.qty > 0) {
            const st = rpgEffStats(m);
            it.qty--;
            if (it.kind === "heal_hp") m.hp = Math.min(st.maxHp, m.hp + it.power);
            else if (it.kind === "heal_mp") m.mp = Math.min(st.maxMp, m.mp + it.power);
            else if (it.kind === "revive") m.hp = Math.max(1, Math.min(st.maxHp, it.power));
            rpgToast("USED " + it.name + " ON " + m.name + "!");
          }
          mm.itemTarget = false;
        }
      }
    } else if (mm.tab === 4) {
      // SAVE / LOAD SLOTS tab (3 manual slots + AUTO)
      const slotIdx = ((mm.cursor || 0) % 4 + 4) % 4;
      const slotId = RPG_SLOTS[slotIdx];
      if (!mm.saveAction) {
        if (pressed.up) { mm.cursor = (slotIdx + 3) % 4; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.cursor = (slotIdx + 1) % 4; rpgPlayBeep(500, 0.03); }
        if (pressed.a || pressed.start) {
          if (slotId === "auto") {
            if (rpgGetSlotMeta("auto")) {
              rpg.mode = "explore"; rpg.menu = null;
              rpgLoad("auto");
              rpgPlayBeep(780, 0.07, "triangle", 0.07);
            } else {
              rpgToast("AUTO-SAVE IS EMPTY!");
              rpgPlayBeep(180, 0.07, "sawtooth", 0.05);
            }
          } else {
            mm.saveAction = true;
            mm.saveActIdx = 0; // 0 = SAVE, 1 = LOAD
            rpgPlayBeep(640, 0.04);
          }
        }
      } else {
        if (pressed.left || pressed.right || pressed.up || pressed.down) {
          mm.saveActIdx = 1 - (mm.saveActIdx || 0);
          rpgPlayBeep(520, 0.03);
        }
        if (pressed.b) { mm.saveAction = false; rpgPlayBeep(360, 0.04); }
        if (pressed.a || pressed.start) {
          if ((mm.saveActIdx || 0) === 0) {
            rpgSave(false, slotId);
            rpgPlayBeep(840, 0.07, "triangle", 0.07);
            mm.saveAction = false;
          } else {
            if (rpgGetSlotMeta(slotId)) {
              mm.saveAction = false;
              rpg.mode = "explore"; rpg.menu = null;
              rpgLoad(slotId);
              rpgPlayBeep(780, 0.07, "triangle", 0.07);
            } else {
              rpgToast("SLOT " + slotId + " IS EMPTY!");
              rpgPlayBeep(180, 0.07, "sawtooth", 0.05);
            }
          }
        }
      }
    } else if (mm.tab === 5) {
      // QOL tab (XP/JP Boost, Skip Random Battles, Auto-Save)
      const qIdx = ((mm.cursor || 0) % 3 + 3) % 3;
      if (pressed.up) { mm.cursor = (qIdx + 2) % 3; rpgPlayBeep(500, 0.03); }
      if (pressed.down) { mm.cursor = (qIdx + 1) % 3; rpgPlayBeep(500, 0.03); }
      if (pressed.a || pressed.start) {
        if (qIdx === 0) {
          const cur = (rpg.qol && rpg.qol.xpBoost) || 1;
          rpg.qol.xpBoost = cur === 1 ? 2 : (cur === 2 ? 4 : 1);
          rpgToast("XP & JP BOOST: " + (rpg.qol.xpBoost === 1 ? "OFF (1x)" : (rpg.qol.xpBoost + "x!")));
        } else if (qIdx === 1) {
          rpg.qol.skipBattles = !rpg.qol.skipBattles;
          rpgToast("SKIP RANDOM BATTLES: " + (rpg.qol.skipBattles ? "ON" : "OFF"));
        } else {
          rpg.qol.autoSave = rpg.qol.autoSave === false;
          rpgToast("AUTO-SAVE: " + (rpg.qol.autoSave !== false ? "ON" : "OFF (MANUAL)"));
        }
        rpgPlayBeep(740, 0.05, "triangle", 0.06);
        rpgSave(true);
      }
    }
    return;
  }

  // --- ACTIVE ATB BATTLE MODE ---
  if (rpg.mode === "battle" && rpg.battle) {
    const b = rpg.battle;
    for (let i = b.popups.length - 1; i >= 0; i--) {
      b.popups[i].y -= 0.35;
      if (--b.popups[i].life <= 0) b.popups.splice(i, 1);
    }
    for (const e of b.enemies) { if (e.flash > 0) e.flash--; if (e.lunge > 0) e.lunge--; }
    for (const a of b.allies) { if (a.flash > 0) a.flash--; if (a.lunge > 0) a.lunge--; }

    if (b.phase === "victory") {
      if (pressed.a || pressed.start) rpgEndBattle(true);
      return;
    }
    if (b.phase === "defeat") {
      if (pressed.a || pressed.start) {
        // Soft-revive at full HP in starting room or Game Over
        state.mode = 2;
        rpg.battle = null;
        rpg.mode = "explore";
      }
      return;
    }

    // Active ATB gauge ticks (classic FF5 WAIT grace while browsing skill/item/target sub-menus!)
    const waitPaused = !!(b.activeAlly && b.subMenu !== "main");
    if (!waitPaused) {
      for (const a of b.allies) {
        if (a.member.hp <= 0) continue;
        if (a.atb < 100) {
          const spd = rpgEffStats(a.member).spd;
          const mult = a.status === "haste" ? 1.55 : (a.status === "slow" ? 0.55 : 1.0);
          a.atb = Math.min(100, a.atb + (spd + 5) * 0.102 * mult);
          if (a.atb >= 100 && !b.readyQueue.includes(a) && b.activeAlly !== a) {
            b.readyQueue.push(a);
            rpgPlayBeep(720, 0.04, "triangle", 0.05);
          }
        }
      }
      for (const e of b.enemies) {
        if (e.hp <= 0) continue;
        const mult = e.status === "slow" ? 0.5 : (e.status === "haste" ? 1.45 : 1.0);
        e.atb = Math.min(100, e.atb + (e.spd + 3) * 0.074 * mult);
        if (e.atb >= 100) {
          rpgEnemyAct(e);
          if (b.phase !== "active") return;
        }
      }
    }

    // Pop next ready ally
    if (!b.activeAlly || b.activeAlly.member.hp <= 0) {
      b.activeAlly = null;
      while (b.readyQueue.length) {
        const next = b.readyQueue.shift();
        if (next.member.hp > 0 && next.atb >= 100) {
          b.activeAlly = next;
          b.subMenu = "main";
          b.cursor = 0;
          b.subCursor = 0;
          break;
        }
      }
    }
    if (!b.activeAlly) return;

    const ally = b.activeAlly;
    const cmds = rpgMemberCommands(ally.member);
    if (b.subMenu === "main") {
      if (pressed.up) { b.cursor = (b.cursor + cmds.length - 1) % cmds.length; rpgPlayBeep(500, 0.03); }
      if (pressed.down) { b.cursor = (b.cursor + 1) % cmds.length; rpgPlayBeep(500, 0.03); }
      if (pressed.a || pressed.start) {
        const cmd = cmds[b.cursor];
        rpgPlayBeep(680, 0.04);
        if (cmd.id === "fight") {
          b.pendingAction = { type: "fight", targetSide: "enemy" };
          b.subMenu = "target";
          b.targetCursor = Math.max(0, b.enemies.findIndex(e => e.hp > 0));
        } else if (cmd.id === "flee") {
          rpgExecuteAllyAction(ally, { type: "flee" }, 0);
          b.activeAlly = null;
        } else if (cmd.id === "item") {
          b.subMenu = "items"; b.subCursor = 0;
        } else {
          b.subMenu = "skills"; b.subJobId = cmd.jobId; b.subCursor = 0;
        }
      }
    } else if (b.subMenu === "skills") {
      const sks = rpgJobSkillsFor(ally.member, b.subJobId);
      if (pressed.b) { b.subMenu = "main"; rpgPlayBeep(360, 0.04); return; }
      if (sks.length) {
        if (pressed.up) { b.subCursor = (b.subCursor + sks.length - 1) % sks.length; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { b.subCursor = (b.subCursor + 1) % sks.length; rpgPlayBeep(500, 0.03); }
        if (pressed.a || pressed.start) {
          const sk = sks[b.subCursor];
          if (!sk.learned) { b.log = "NEED " + sk.jpCost + " JP!"; rpgPlayBeep(180, 0.06); return; }
          if (ally.member.mp < sk.mp) { b.log = "NOT ENOUGH MP!"; rpgPlayBeep(180, 0.06); return; }
          if (sk.target === "all_enemies" || sk.target === "all_allies" || sk.target === "self") {
            rpgExecuteAllyAction(ally, { type: "skill", skill: sk }, 0);
            b.activeAlly = null; b.subMenu = "main";
          } else {
            const side = (sk.target === "ally") ? "ally" : "enemy";
            b.pendingAction = { type: "skill", skill: sk, targetSide: side };
            b.subMenu = "target";
            b.targetCursor = side === "enemy" ? Math.max(0, b.enemies.findIndex(e => e.hp > 0)) : ally.idx;
          }
        }
      }
    } else if (b.subMenu === "items") {
      const usable = rpgBattleItems();
      if (pressed.b || !usable.length) { b.subMenu = "main"; rpgPlayBeep(360, 0.04); return; }
      if (pressed.up) { b.subCursor = (b.subCursor + usable.length - 1) % usable.length; rpgPlayBeep(500, 0.03); }
      if (pressed.down) { b.subCursor = (b.subCursor + 1) % usable.length; rpgPlayBeep(500, 0.03); }
      if (pressed.a || pressed.start) {
        b.pendingAction = { type: "item", item: usable[b.subCursor], targetSide: "ally" };
        if (b.enemies.some(e => e.hp > 0 && e.guarded && e.guardItem === usable[b.subCursor].id)) {
          rpgExecuteAllyAction(ally, b.pendingAction, 0);
          b.activeAlly = null; b.subMenu = "main";
          return;
        }
        b.subMenu = "target"; b.targetCursor = ally.idx;
        rpgPlayBeep(660, 0.04);
      }
    } else if (b.subMenu === "target") {
      if (pressed.b) { b.subMenu = "main"; rpgPlayBeep(360, 0.04); return; }
      const list = b.pendingAction.targetSide === "ally" ? b.allies : b.enemies;
      if (pressed.up || pressed.left) { b.targetCursor = (b.targetCursor + list.length - 1) % list.length; rpgPlayBeep(500, 0.03); }
      if (pressed.down || pressed.right) { b.targetCursor = (b.targetCursor + 1) % list.length; rpgPlayBeep(500, 0.03); }
      if (pressed.a || pressed.start) {
        rpgExecuteAllyAction(ally, b.pendingAction, b.targetCursor);
        b.activeAlly = null; b.subMenu = "main";
      }
    }
    return;
  }

  // --- TOP-DOWN EXPLORE MODE ---
  if (pressed.start) {
    rpgOpenMenu();
    return;
  }

  const player = state.entities.find(e => e.active && RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN);
  if (!player) return;
  const pdef = RETRO_GAME.actors[player.def];
  const room = activeRoom(state.roomIdx);
  const rw = room.w || 32, rh = room.h || 30;
  let dx = 0, dy = 0;
  if (state.keys.left) { dx = -pdef.speed; player.facing = -1; player.dir = 2; }
  else if (state.keys.right) { dx = pdef.speed; player.facing = 1; player.dir = 3; }
  if (state.keys.up) { dy = -pdef.speed; player.dir = 1; }
  else if (state.keys.down) { dy = pdef.speed; player.dir = 0; }
  player.moving = (dx !== 0 || dy !== 0);

  const canStand = (nx, ny) => {
    if (nx < 0 || ny < 0 || nx + pdef.w > rw * 8 || ny + pdef.h > rh * 8) return false;
    const pts = [[nx + 1, ny + 2], [nx + pdef.w - 2, ny + 2], [nx + 1, ny + pdef.h - 1], [nx + pdef.w - 2, ny + pdef.h - 1]];
    for (const [px, py] of pts) {
      if (tileFlagsAt(px, py) & COLL_SOLID) return false;
    }
    return true;
  };
  // Corner assist: walking straight into the edge of an opening slides the player into line with it.
  const nudge = (opens, clear) => {
    for (let off = 1; off <= 6; off++) {
      for (const sign of [-1, 1]) {
        if (opens(sign * off) && clear(sign)) return sign * Math.min(off, pdef.speed);
      }
    }
    return 0;
  };
  const startX = player.x, startY = player.y;
  if (dx !== 0 && canStand(player.x + dx, player.y)) player.x += dx;
  if (dy !== 0 && canStand(player.x, player.y + dy)) player.y += dy;
  if (player.x === startX && player.y === startY) {
    if (dy !== 0 && dx === 0) player.x += nudge(o => canStand(startX + o, startY + dy), g => canStand(startX + g, startY));
    else if (dx !== 0 && dy === 0) player.y += nudge(o => canStand(startX + dx, startY + o), g => canStand(startX, startY + g));
  }

  // Check warp / encounter / talkable actors
  let nearestTalk = null, bestDist = 18;
  let touchingAnyWarp = false;
  for (const ent of state.entities) {
    if (!ent.active || ent === player) continue;
    const edef = RETRO_GAME.actors[ent.def];
    const hook = rpgActorHook(edef);
    if (!hook) continue;
    const dist = Math.hypot((ent.x + 4) - (player.x + 4), (ent.y + 4) - (player.y + 4));
    if (hook.warpRoom != null) {
      if (dist < 8) touchingAnyWarp = true;
      if (dist < 7 && rpg.warpCooldown === 0 && !rpg.warpLatch) {
        rpgWarpTo(hook.warpRoom, hook.warpX, hook.warpY);
        return;
      }
    }
    if (hook.encounter && dist < 8) {
      rpg.pendingEnc = hook.encounter;
      rpg.encFlash = 16;
      return;
    }
    if (hook.dialog && dist < bestDist) {
      bestDist = dist;
      nearestTalk = hook.dialog;
    }
  }
  if (!touchingAnyWarp) rpg.warpLatch = false;
  rpg.nearestTalk = nearestTalk;
  if (pressed.a && nearestTalk) {
    rpgOpenDialog(nearestTalk);
    return;
  }

  // Classic 16-bit JRPG Step-Budget Encounter System:
  // Guaranteed safe grace distance after each fight/room entry, then smooth danger ramp (hot tall-grass/slime fills faster).
  if (player.moving && !(rpg.qol && rpg.qol.skipBattles)) {
    const meta = RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[room.name];
    if (meta && meta.encounter && meta.encounterRate > 0) {
      const f = tileFlagsAt(player.x + 4, player.y + 4);
      const isHotTile = (f & COLL_ENCOUNTER) !== 0;
      const rateScale = Math.max(0.45, Math.min(1.6, meta.encounterRate / 22));
      rpg.stepAccum += (isHotTile ? 1.55 : 0.62) * rateScale;
      const target = rpg.nextEncSteps || 210;
      if (rpg.stepAccum >= target) {
        rpg.stepAccum = 0;
        rpg.nextEncSteps = 165 + Math.floor(Math.random() * 115);
        rpg.pendingEnc = meta.encounter;
        rpg.encFlash = 18;
        rpgPlayBeep(260, 0.14, "sawtooth", 0.08);
      }
    }
  }
}

function rpgWrapText(text, maxChars) {
  const words = String(text || "").split(" ");
  const lines = [];
  let cur = "";
  for (const w of words) {
    if (!cur) cur = w;
    else if ((cur + " " + w).length <= maxChars) cur += " " + w;
    else { lines.push(cur); cur = w; }
  }
  if (cur) lines.push(cur);
  return lines;
}

function rpgDrawBox(x, y, w, h, borderCol) {
  ctx.fillStyle = "rgba(10, 14, 34, 0.94)";
  ctx.fillRect(x, y, w, h);
  ctx.strokeStyle = borderCol || "#73eff7";
  ctx.lineWidth = 1.5;
  ctx.strokeRect(x + 1, y + 1, w - 2, h - 2);
}

// The Game Boy shade closest in brightness to a sprite color.
function rpgGbShade(hex) {
  const n = parseInt(String(hex).slice(1, 7), 16);
  const lum = ((n >> 16) * 3 + ((n >> 8) & 255) * 6 + (n & 255)) / 10;
  return lum < 50 ? "#0f380f" : (lum < 105 ? "#306230" : (lum < 170 ? "#8bac0f" : "#9bbc0f"));
}

function rpgDrawScaledSprite(spriteName, spriteTile, palSlot, dx, dy, scale, cols, flipX, rawScale, isBattle) {
  const pal = (cols.slots && cols.slots[palSlot & 3]) || (palSlot === 1 ? cols.p1 : cols.p0);
  const ovs = RETRO_GAME.spriteOverrides || {};
  const is16 = !!activeChipset.is16Bit;
  const ov = (isBattle && is16 ? ovs[spriteName + "/battle16"] : null)
    || ovs[spriteName + "/" + activeChipset.id]
    || (is16 ? ovs[spriteName + "/16bit"] : null)
    || ovs[spriteName];
  if (ov) {
    const effScale = rawScale ? scale : (ov.w >= 16 ? Math.max(1, scale * 0.65) : scale);
    const isGb = activeChipset.id === "gb";
    const pxW = Math.ceil(effScale);
    // FF4-style crisp dark silhouette outline on 16-bit battle sprites so they pop!
    if (isBattle && is16 && !isGb) {
      ctx.fillStyle = "rgba(8, 6, 18, 0.78)";
      for (let y = 0; y < ov.h; y++) {
        for (let x = 0; x < ov.w; x++) {
          const sx = flipX ? (ov.w - 1 - x) : x;
          if (!ov.px[y * ov.w + sx]) continue;
          const rx = Math.floor(dx + x * effScale);
          const ry = Math.floor(dy + y * effScale);
          ctx.fillRect(rx - 1, ry, pxW + 2, pxW);
          ctx.fillRect(rx, ry - 1, pxW, pxW + 2);
        }
      }
    }
    for (let y = 0; y < ov.h; y++) {
      for (let x = 0; x < ov.w; x++) {
        const sx = flipX ? (ov.w - 1 - x) : x;
        const hex = ov.px[y * ov.w + sx];
        if (hex) {
          ctx.fillStyle = isGb ? rpgGbShade(hex) : hex;
          ctx.fillRect(Math.floor(dx + x * effScale), Math.floor(dy + y * effScale), pxW, pxW);
        }
      }
    }
    return Math.ceil(ov.w * effScale);
  }
  const pxData = RETRO_GAME.sprTiles[spriteTile] || RETRO_GAME.sprTiles[1];
  for (let y = 0; y < 8; y++) {
    for (let x = 0; x < 8; x++) {
      const sx = flipX ? (7 - x) : x;
      const idx = pxData[y * 8 + sx];
      if (idx && pal[idx]) {
        ctx.fillStyle = pal[idx];
        ctx.fillRect(Math.floor(dx + x * scale), Math.floor(dy + y * scale), Math.ceil(scale), Math.ceil(scale));
      }
    }
  }
  return Math.ceil(8 * scale);
}

function rpgDrawPortrait(member, x, y, boxSize, cols) {
  rpgDrawBox(x, y, boxSize, boxSize, (rpgGetJob(member.job) || {}).accent || cols.p0[3]);
  const pname = member.portrait || member.spriteName;
  const ovs = RETRO_GAME.spriteOverrides || {};
  const ov = ovs[pname + "/" + activeChipset.id]
    || (activeChipset.is16Bit ? ovs[pname + "/16bit"] : null)
    || ovs[pname];
  if (ov) {
    const sc = Math.max(1, Math.floor((boxSize - 4) / Math.max(ov.w, ov.h)));
    const ox = x + Math.floor((boxSize - ov.w * sc) / 2);
    const oy = y + Math.floor((boxSize - ov.h * sc) / 2);
    const pal = (cols.slots && cols.slots[member.palSlot & 3]) || cols.p0;
    const isGb = activeChipset.id === "gb";
    for (let py = 0; py < ov.h; py++) {
      for (let px = 0; px < ov.w; px++) {
        const hex = ov.px[py * ov.w + px];
        if (hex) {
          ctx.fillStyle = isGb ? rpgGbShade(hex) : hex;
          ctx.fillRect(ox + px * sc, oy + py * sc, sc, sc);
        }
      }
    }
  } else {
    rpgDrawScaledSprite(member.spriteName, member.spriteTile, member.palSlot, x + 4, y + 4, Math.max(1, Math.floor((boxSize - 8) / 8)), cols, false);
  }
}

// Party leader's portrait at the bottom left, with a thought bubble that puffs up beside it
function rpgDrawThoughtBubble(text, t, cols, vw, vh, compact) {
  const leader = rpg.party[0];
  if (!leader) return;
  const box = compact ? 24 : 36;
  const bottom = vh - (compact ? 19 : 22);
  rpgDrawPortrait(leader, 6, bottom - box, box, cols);

  // Thin dark text washes out in the 4-shade Game Boy palette, so that bubble is light on dark
  const isGb = activeChipset.id === "gb";
  const puff = (x, y, w, h) => {
    ctx.fillStyle = "#73eff7";
    ctx.fillRect(x + 2, y, w - 4, h); ctx.fillRect(x, y + 2, w, h - 4); ctx.fillRect(x + 1, y + 1, w - 2, h - 2);
    ctx.fillStyle = isGb ? "#04050a" : "#f4f8ff";
    ctx.fillRect(x + 3, y + 1, w - 6, h - 2); ctx.fillRect(x + 1, y + 3, w - 2, h - 6); ctx.fillRect(x + 2, y + 2, w - 4, h - 4);
  };
  const px = 6 + box;
  const bob = (t >> 4) & 1;
  puff(px + 2, bottom - box + (compact ? 9 : 13) + bob, 5, 5);
  if (t < 5) return;
  puff(px + 8, bottom - box + (compact ? 4 : 7) - bob, 7, 7);
  if (t < 10) return;

  const bx = px + 17;
  const bw = vw - bx - 6;
  const lh = compact ? 8 : 10;
  ctx.font = compact ? "6px monospace" : "7px monospace";
  ctx.textAlign = "left";
  const lines = rpgWrapText(text, Math.floor((bw - 10) / ctx.measureText("M").width)).slice(0, 3);
  const bh = lines.length * lh + 8;
  const by = bottom - box + Math.floor((box - bh) / 2) - (compact ? 2 : 4);
  puff(bx, by, bw, bh);
  ctx.fillStyle = isGb ? "#ffffff" : "#1a1c2c";
  lines.forEach((ln, i) => ctx.fillText(ln, bx + 5, by + (compact ? 9 : 11) + i * lh));
}

function rpgRenderExploreOverlay(cols, vw, vh, camX, camY, padX, padY) {
  const compact = vw < 210;
  // Show [A] prompt above nearby talkable NPC
  if (rpg.nearestTalk && rpg.mode === "explore") {
    const player = state.entities.find(e => e.active && RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN);
    if (player && (state.frame & 16)) {
      const px = Math.floor(player.x) - camX + padX + 4;
      const py = Math.floor(player.y) - camY + padY - 4;
      ctx.fillStyle = "#ffcd75";
      ctx.font = "bold 7px monospace";
      ctx.textAlign = "center";
      ctx.fillText("[A]", px, py);
    }
  }
  // RPG Top HUD Bar (responsive so handhelds never overlap)
  const lead = rpgRecruitedParty()[0];
  ctx.fillStyle = "rgba(8, 10, 22, 0.88)";
  ctx.fillRect(0, 0, vw, 14);
  ctx.font = compact ? "6px monospace" : "8px monospace";
  ctx.fillStyle = cols.p0[3] || "#73eff7";
  ctx.textAlign = "left";
  if (lead) {
    const st = rpgEffStats(lead);
    const j = rpgGetJob(lead.job);
    if (compact) {
      ctx.fillText(lead.name.slice(0, 4) + " " + lead.hp + "/" + st.maxHp + " " + (j ? j.name.slice(0, 5) : ""), 3, 10);
    } else {
      ctx.fillText(lead.name + " " + lead.hp + "/" + st.maxHp + " [" + (j ? j.name : "") + "]", 4, 10);
    }
  }
  ctx.textAlign = "right";
  ctx.fillStyle = "#ffcd75";
  ctx.fillText(compact ? (rpg.gold + "G [ST]") : (rpg.gold + "G [START:MENU]"), vw - 3, 10);

  if (rpg.encFlash > 0 && (rpg.encFlash & 2)) {
    ctx.fillStyle = "rgba(255,255,255,0.75)";
    ctx.fillRect(0, 0, vw, vh);
  }

  // Toast banner
  if (rpg.toastTimer > 0) {
    const chW = compact ? 4.2 : 5.4;
    const maxCh = Math.max(16, Math.floor((vw - 20) / chW));
    const msg = rpg.toast.slice(0, maxCh);
    const tw = Math.min(vw - 10, Math.max(96, Math.floor(msg.length * chW) + 14));
    rpgDrawBox(Math.floor((vw - tw) / 2), 18, tw, 15, "#ffcd75");
    ctx.fillStyle = "#ffcd75";
    ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
    ctx.textAlign = "center";
    ctx.fillText(msg, vw / 2, 28);
  }

  // Dialog Box (+ optional 8-bit / 16-bit Ninja Gaiden-style Cinema Art Scene for party joins & boss intros!)
  if (rpg.mode === "dialog" && rpg.dialog) {
    const maxChars = compact ? Math.max(22, Math.floor((vw - 18) / 4.2)) : Math.max(24, Math.floor((vw - 24) / 5.4));
    const lh = compact ? 9 : 11;
    // The box grows for a line that needs more than three rows on a small screen.
    const rows = rpg.dialog.data.lines.reduce((n, l) => Math.max(n, rpgWrapText(l, maxChars).length), 3);
    const bh = (compact ? 38 : 46) + (rows - 3) * lh;
    const by = vh - bh - 4;
    if (rpg.dialog.data.art) {
      const topBar = compact ? 10 : 14;
      const artH = Math.max(48, by - topBar - 3);
      ctx.fillStyle = "#04050a";
      ctx.fillRect(0, 0, vw, by);
      rpgDrawCinemaArt(rpg.dialog.data.art, topBar, artH, vw, state.frame - (rpg.dialog.since || 0), compact);
      ctx.fillStyle = activeChipset.is16Bit ? "#4ef2ff" : "#ffcd75";
      ctx.fillRect(0, topBar, vw, 1);
      ctx.fillRect(0, topBar + artH, vw, 1);
    }
    rpgDrawBox(4, by, vw - 8, bh, cols.p0[3]);
    if (rpg.dialog.innPrompt) {
      const cost = rpg.dialog.data.innCost;
      const yes = (rpg.dialog.innChoice || 0) === 0;
      ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
      ctx.textAlign = "left";
      ctx.fillStyle = "#ffcd75";
      ctx.fillText("STAY AT INN FOR " + cost + "G? (HAVE " + rpg.gold + "G)", 9, by + (compact ? 12 : 15));
      ctx.fillStyle = yes ? "#4ae396" : "#8ea0c4";
      ctx.fillText(yes ? "[> YES]" : "   YES ", 14, by + (compact ? 27 : 33));
      ctx.fillStyle = !yes ? "#ff6b6b" : "#8ea0c4";
      ctx.fillText(!yes ? "[> NO]" : "   NO ", compact ? 74 : 96, by + (compact ? 27 : 33));
    } else {
      const full = rpg.dialog.data.lines[rpg.dialog.lineIdx] || "";
      const vis = full.slice(0, rpg.dialog.charIdx);
      const wrapped = rpgWrapText(vis, maxChars).slice(0, rows);
      ctx.fillStyle = "#edf2ff";
      ctx.font = compact ? "6px monospace" : "8px monospace";
      ctx.textAlign = "left";
      wrapped.forEach((ln, i) => ctx.fillText(ln, 9, by + (compact ? 11 : 13) + i * lh));
      if (rpg.dialog.charIdx >= full.length && (state.frame & 16)) {
        ctx.fillStyle = "#ffcd75";
        ctx.textAlign = "right";
        ctx.fillText("v", vw - 9, by + bh - 5);
      }
    }
  }
}

function rpgDrawBattleBackdrop(bgTheme, vw, vh, boxY, is16) {
  const horY = Math.floor(boxY * 0.44);
  const t = state.frame;
  if (bgTheme === "meadow") {
    // Lush green hills, warm ochre trail, distant Rockies & sky!
    const sky = ctx.createLinearGradient(0, 0, 0, horY);
    sky.addColorStop(0, is16 ? "#2368c4" : "#244890");
    sky.addColorStop(1, is16 ? "#9be2ff" : "#68b0e0");
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, vw, horY);
    // Drifting clouds (SNES parallax!)
    ctx.fillStyle = is16 ? "rgba(255,255,255,0.85)" : "#e8f4ff";
    for (let i = 0; i < (is16 ? 4 : 2); i++) {
      const cx = ((i * 82 + Math.floor(t * (is16 ? 0.14 : 0.05))) % (vw + 40)) - 20;
      const cy = 22 + (i % 2) * 14;
      ctx.fillRect(cx, cy, 24, 5);
      ctx.fillRect(cx + 5, cy - 3, 14, 4);
    }
    // Distant mountains
    ctx.fillStyle = is16 ? "#5d7496" : "#445470";
    for (let mx = -10; mx < vw + 20; mx += 44) {
      ctx.beginPath(); ctx.moveTo(mx, horY); ctx.lineTo(mx + 22, horY - (is16 ? 26 : 16)); ctx.lineTo(mx + 44, horY); ctx.closePath(); ctx.fill();
      if (is16) {
        ctx.fillStyle = "#eaf4ff";
        ctx.beginPath(); ctx.moveTo(mx + 15, horY - 18); ctx.lineTo(mx + 22, horY - 26); ctx.lineTo(mx + 29, horY - 18); ctx.closePath(); ctx.fill();
        ctx.fillStyle = "#5d7496";
      }
    }
    // Lush green meadow floor + warm brown dirt road
    const gnd = ctx.createLinearGradient(0, horY, 0, boxY);
    gnd.addColorStop(0, is16 ? "#42b84f" : "#2e8438");
    gnd.addColorStop(1, is16 ? "#1f6e2d" : "#1c5424");
    ctx.fillStyle = gnd;
    ctx.fillRect(0, horY, vw, boxY - horY);
    ctx.fillStyle = is16 ? "#b88248" : "#8c5c2e";
    ctx.fillRect(0, horY + Math.floor((boxY - horY) * 0.42), vw, Math.floor((boxY - horY) * 0.28));
    if (is16) {
      ctx.fillStyle = "rgba(152,238,104,0.35)";
      for (let gx = 6; gx < vw; gx += 18) ctx.fillRect(gx, horY + 6 + (gx % 11), 3, 2);
    }
  } else if (bgTheme === "forest") {
    const sky = ctx.createLinearGradient(0, 0, 0, horY);
    sky.addColorStop(0, is16 ? "#102822" : "#0e1e18");
    sky.addColorStop(1, is16 ? "#275e40" : "#1d4430");
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, vw, horY);
    // Pine tree silhouettes
    for (let tx = -4; tx < vw + 16; tx += (is16 ? 16 : 22)) {
      ctx.fillStyle = is16 ? "#163b29" : "#102c1e";
      ctx.beginPath(); ctx.moveTo(tx, horY); ctx.lineTo(tx + 9, horY - (20 + (tx % 14))); ctx.lineTo(tx + 18, horY); ctx.closePath(); ctx.fill();
    }
    const gnd = ctx.createLinearGradient(0, horY, 0, boxY);
    gnd.addColorStop(0, is16 ? "#2d6b38" : "#22502a");
    gnd.addColorStop(1, is16 ? "#193b21" : "#122b18");
    ctx.fillStyle = gnd;
    ctx.fillRect(0, horY, vw, boxY - horY);
    if (is16) {
      // Drifting golden forest fireflies
      for (let f = 0; f < 8; f++) {
        const fx = (f * 37 + Math.floor(Math.sin(t * 0.04 + f) * 14) + vw) % vw;
        const fy = 24 + ((f * 19 + Math.floor(Math.cos(t * 0.05 + f) * 6)) % Math.max(20, boxY - 34));
        ctx.fillStyle = ((t + f * 9) & 16) ? "#ffe87a" : "rgba(160,255,140,0.45)";
        ctx.fillRect(fx, fy, 2, 2);
      }
    }
  } else if (bgTheme === "room" || bgTheme === "cellar") {
    // Indoors: striped wallpaper over floorboards, or brick over concrete
    const cellar = bgTheme === "cellar";
    ctx.fillStyle = cellar ? (is16 ? "#4a2a24" : "#3a201c") : (is16 ? "#3d5a80" : "#2c4260");
    ctx.fillRect(0, 0, vw, horY);
    ctx.fillStyle = cellar ? "#2a1613" : (is16 ? "#48688f" : "#344c6c");
    if (cellar) {
      for (let y = 0; y < horY; y += 8) {
        ctx.fillRect(0, y, vw, 1);
        for (let x = (y & 8) ? 0 : 8; x < vw; x += 16) ctx.fillRect(x, y, 1, 8);
      }
    } else {
      for (let x = 0; x < vw; x += 16) ctx.fillRect(x, 0, 8, horY);
    }
    ctx.fillStyle = cellar ? "#1e1210" : (is16 ? "#6e4a2e" : "#523420");
    ctx.fillRect(0, horY - 4, vw, 4);
    const gnd = ctx.createLinearGradient(0, horY, 0, boxY);
    gnd.addColorStop(0, cellar ? "#54504c" : (is16 ? "#8a5c38" : "#6a4428"));
    gnd.addColorStop(1, cellar ? "#2c2a28" : (is16 ? "#5a3820" : "#432a18"));
    ctx.fillStyle = gnd;
    ctx.fillRect(0, horY, vw, boxY - horY);
    ctx.fillStyle = "rgba(0, 0, 0, 0.22)";
    for (let y = horY + 6, step = 7; y < boxY; y += step, step += 3) ctx.fillRect(0, y, vw, 1);
  } else if (bgTheme === "sewer") {
    const wall = ctx.createLinearGradient(0, 0, 0, horY);
    wall.addColorStop(0, is16 ? "#141d24" : "#10161c");
    wall.addColorStop(1, is16 ? "#263842" : "#1d2a32");
    ctx.fillStyle = wall;
    ctx.fillRect(0, 0, vw, horY);
    // Sewer tunnel arches & slime trickle
    for (let ax = 12; ax < vw; ax += 48) {
      ctx.fillStyle = "#0a1016";
      ctx.fillRect(ax, horY - 26, 22, 26);
      ctx.fillStyle = is16 ? "#42e370" : "#28a84a";
      ctx.fillRect(ax + 9, horY - 20, 4, 20);
    }
    const gnd = ctx.createLinearGradient(0, horY, 0, boxY);
    gnd.addColorStop(0, is16 ? "#36454f" : "#263038");
    gnd.addColorStop(1, is16 ? "#1d262e" : "#151c22");
    ctx.fillStyle = gnd;
    ctx.fillRect(0, horY, vw, boxY - horY);
    ctx.fillStyle = is16 ? "rgba(74, 227, 150, 0.35)" : "rgba(46, 178, 92, 0.35)";
    ctx.fillRect(0, horY + 4, vw, 7);
  } else if (bgTheme === "ice") {
    const sky = ctx.createLinearGradient(0, 0, 0, horY);
    sky.addColorStop(0, is16 ? "#0c1d3d" : "#0b1630");
    sky.addColorStop(1, is16 ? "#2f6b9e" : "#204c78");
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, vw, horY);
    if (is16) {
      // Shimmering aurora band
      ctx.fillStyle = "rgba(104, 245, 210, 0.18)";
      ctx.fillRect(0, 22 + Math.floor(Math.sin(t * 0.04) * 3), vw, 9);
    }
    // Ice stalactites & crystal peaks
    ctx.fillStyle = is16 ? "#8ce8ff" : "#5cb8d8";
    for (let ix = 4; ix < vw; ix += 26) {
      ctx.beginPath(); ctx.moveTo(ix, 16); ctx.lineTo(ix + 6, 30 + (ix % 12)); ctx.lineTo(ix + 12, 16); ctx.closePath(); ctx.fill();
    }
    const gnd = ctx.createLinearGradient(0, horY, 0, boxY);
    gnd.addColorStop(0, is16 ? "#bcefff" : "#80c8e8");
    gnd.addColorStop(1, is16 ? "#4c8cb8" : "#3a6e98");
    ctx.fillStyle = gnd;
    ctx.fillRect(0, horY, vw, boxY - horY);
    if (is16) {
      ctx.fillStyle = "rgba(255,255,255,0.8)";
      for (let sf = 0; sf < 12; sf++) {
        const sx = (sf * 29 + Math.floor(t * 0.3)) % vw;
        const sy = 18 + ((sf * 23 + Math.floor(t * 0.45)) % Math.max(20, boxY - 22));
        ctx.fillRect(sx, sy, 2, 2);
      }
    }
  } else if (bgTheme === "mall" || bgTheme === "city") {
    const sky = ctx.createLinearGradient(0, 0, 0, horY);
    sky.addColorStop(0, is16 ? "#221646" : "#181034");
    sky.addColorStop(1, is16 ? "#783c78" : "#4e2858");
    ctx.fillStyle = sky;
    ctx.fillRect(0, 0, vw, horY);
    // City skyline / 90s Mall pillars with lit windows
    for (let bx = 2; bx < vw; bx += 22) {
      const bh = 16 + ((bx * 7) % 24);
      ctx.fillStyle = is16 ? "#1d2238" : "#141828";
      ctx.fillRect(bx, horY - bh, 18, bh);
      ctx.fillStyle = (bx % 44 === 2) ? "#ffd166" : "#73eff7";
      ctx.fillRect(bx + 3, horY - bh + 4, 3, 3);
      ctx.fillRect(bx + 10, horY - bh + 4, 3, 3);
      if (bh > 24) ctx.fillRect(bx + 6, horY - bh + 11, 4, 3);
    }
    const gnd = ctx.createLinearGradient(0, horY, 0, boxY);
    gnd.addColorStop(0, bgTheme === "mall" ? (is16 ? "#423c5c" : "#302a46") : (is16 ? "#363b4d" : "#262a38"));
    gnd.addColorStop(1, is16 ? "#1c1e2e" : "#141622");
    ctx.fillStyle = gnd;
    ctx.fillRect(0, horY, vw, boxY - horY);
    ctx.strokeStyle = bgTheme === "mall" ? "rgba(255, 110, 199, 0.25)" : "rgba(255, 209, 102, 0.2)";
    ctx.lineWidth = 1;
    for (let y = horY + 8; y < boxY; y += 10) { ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(vw, y); ctx.stroke(); }
  } else if (bgTheme === "tower") {
    const wall = ctx.createLinearGradient(0, 0, 0, horY);
    wall.addColorStop(0, is16 ? "#1b2842" : "#141e32");
    wall.addColorStop(1, is16 ? "#4e6d94" : "#344c6c");
    ctx.fillStyle = wall;
    ctx.fillRect(0, 0, vw, horY);
    for (let px = 14; px < vw; px += 38) {
      ctx.fillStyle = is16 ? "rgba(235, 245, 255, 0.2)" : "rgba(200, 220, 240, 0.14)";
      ctx.fillRect(px, 18, 12, horY - 18);
    }
    const gnd = ctx.createLinearGradient(0, horY, 0, boxY);
    gnd.addColorStop(0, is16 ? "#6d7d96" : "#4a586e");
    gnd.addColorStop(1, is16 ? "#2f384a" : "#222938");
    ctx.fillStyle = gnd;
    ctx.fillRect(0, horY, vw, boxY - horY);
  } else {
    // Classic 90s Cyber / Next Frontier Synth-Grid Backdrop
    const grad = ctx.createLinearGradient(0, 0, 0, vh);
    grad.addColorStop(0, "#0e0824");
    grad.addColorStop(0.55, is16 ? "#2a185c" : "#1f1848");
    grad.addColorStop(1, "#0b0d18");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, vw, vh);
    for (let s = 0; s < (is16 ? 20 : 12); s++) {
      const sx = (s * 47 + 13) % vw;
      const sy = 18 + ((s * 29) % Math.max(20, Math.floor(vh * 0.28)));
      ctx.fillStyle = ((t + s * 7) & 32) ? "rgba(255,255,255,0.65)" : "rgba(115,239,247,0.4)";
      ctx.fillRect(sx, sy, is16 ? 2 : 1, 1);
    }
    ctx.strokeStyle = is16 ? "rgba(242, 108, 167, 0.26)" : "rgba(115, 239, 247, 0.18)";
    ctx.lineWidth = 1;
    for (let y = horY; y < boxY; y += 10) {
      ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(vw, y); ctx.stroke();
    }
  }
}

function rpgRenderBattle(cols, vw, vh) {
  const b = rpg.battle;
  const compact = vw < 210;
  const shortH = vh <= 165;
  const is16 = !!activeChipset.is16Bit;
  const { boxH, boxY } = rpgBattleGround(vw, vh);
  const layout = rpgBattleLayout(vw, vh);
  const curRoom = activeRoom(state.roomIdx);
  const rmeta = (curRoom && RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[curRoom.name]) || null;
  const bgTheme = (rmeta && rmeta.battleBg) || "cyber";
  rpgDrawBattleBackdrop(bgTheme, vw, vh, boxY, is16);

  // Top Battle Log Bar
  const logH = compact ? 13 : 16;
  rpgDrawBox(3, 3, vw - 6, logH, cols.p0[3]);
  ctx.fillStyle = "#ffcd75";
  ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
  ctx.textAlign = "center";
  const maxLog = Math.max(20, Math.floor((vw - 12) / (compact ? 4.2 : 5.2)));
  const clue = b.phase === "active" && b.guardClue && b.guardClue.hp > 0 && b.guardClue.guardHint || "";
  // Short screens have no room for a second bar, so the clue takes turns with the log
  const logText = clue && shortH && state.frame % 200 >= 100 ? clue : b.log;
  ctx.fillText(logText.slice(0, maxLog), vw / 2, compact ? 12 : 14);

  // Enemies (left) — 16-bit FF4-caliber battle sprites (up to 32x32 bosses!), grounded shadows & aura!
  b.enemies.forEach((e, idx) => {
    if (e.hp <= 0) return;
    const pos = layout.enemies[idx];
    const drawScale = pos.scale, drawW = pos.w, drawH = pos.h;
    const ex = pos.x + (e.lunge > 0 ? 10 : 0);
    const ey = pos.y - Math.round((1 + Math.sin(state.frame * 0.08 + idx)) * (is16 ? 0.9 : 0.6));
    // Grounded contact shadow (16-bit depth polish!)
    ctx.fillStyle = is16 ? "rgba(0, 0, 0, 0.45)" : "rgba(0, 0, 0, 0.25)";
    ctx.beginPath();
    ctx.ellipse(ex + drawW / 2, pos.feet - 1, Math.max(6, drawW * 0.44), is16 ? 4 : 2.5, 0, 0, Math.PI * 2);
    ctx.fill();
    if (is16 && e.boss) {
      ctx.strokeStyle = "rgba(255, 77, 109, 0.42)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.ellipse(ex + drawW / 2, pos.feet - 1, drawW * 0.5, 5, 0, 0, Math.PI * 2);
      ctx.stroke();
    }
    if ((e.flash & 2) === 0) {
      rpgDrawScaledSprite(e.spriteName, e.spriteTile, e.palSlot, ex, ey, drawScale, cols, false, true, true);
    } else {
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 2;
      ctx.beginPath(); ctx.moveTo(ex - 2, ey + drawH); ctx.lineTo(ex + drawW + 2, ey - 2); ctx.stroke();
    }
  });

  // Enemy names and health, drawn over every sprite so rows never hide them
  b.enemies.forEach((e, idx) => {
    if (e.hp <= 0) return;
    const pos = layout.enemies[idx];
    const ex = pos.x, ey = pos.y, drawH = pos.h;
    const lblX = ex + pos.w + 6;
    ctx.fillStyle = "#edf2ff";
    ctx.font = compact ? "6px monospace" : "7px monospace";
    ctx.textAlign = "left";
    ctx.fillText(e.name.slice(0, compact ? 8 : 12), lblX, ey + 7);
    const hpW = compact ? 28 : 40;
    const hpRatio = Math.max(0, e.hp / e.maxHp);
    ctx.fillStyle = "#2b1b2e";
    ctx.fillRect(lblX, ey + 9, hpW, 3);
    ctx.fillStyle = hpRatio > 0.5 ? (e.boss ? "#ff4d6d" : "#4ae396") : (hpRatio > 0.25 ? "#ffcd75" : "#ff3b5c");
    ctx.fillRect(lblX, ey + 9, Math.ceil(hpW * hpRatio), 3);
    if (b.subMenu === "target" && b.pendingAction.targetSide === "enemy" && b.targetCursor === idx) {
      ctx.fillStyle = "#ffcd75";
      ctx.fillText(">", ex - 6, ey + Math.floor(drawH * 0.5));
    }
  });

  // Party (right) — crisp 16-bit scaling, idle breath, contact shadow & ATB ready aura!
  b.allies.forEach((a, idx) => {
    const pos = layout.allies[idx];
    const drawScale = pos.scale, drawW = pos.w, drawH = pos.h;
    const ax = pos.x - (a.lunge > 0 ? 10 : 0) - (b.activeAlly === a ? 4 : 0);
    const bob = (is16 && a.member.hp > 0) ? Math.round((1 + Math.sin(state.frame * 0.1 + idx * 1.4)) * 0.6) : 0;
    const ay = pos.y - bob;
    const job = rpgGetJob(a.member.job);
    ctx.fillStyle = is16 ? "rgba(0, 0, 0, 0.42)" : "rgba(0, 0, 0, 0.25)";
    ctx.beginPath();
    ctx.ellipse(ax + drawW / 2, pos.feet - 1, Math.max(5, drawW * 0.42), is16 ? 3 : 2, 0, 0, Math.PI * 2);
    ctx.fill();
    if (is16 && a.atb >= 100 && a.member.hp > 0) {
      ctx.strokeStyle = job ? job.accent : "#ffcd75";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.ellipse(ax + drawW / 2, pos.feet - 1, drawW * 0.48, 3.5, 0, 0, Math.PI * 2);
      ctx.stroke();
    }
    if (a.member.hp <= 0) ctx.globalAlpha = 0.35;
    if ((a.flash & 2) === 0) rpgDrawScaledSprite(a.member.spriteName, a.member.spriteTile, a.member.palSlot, ax, ay, drawScale, cols, true, true, true);
    ctx.globalAlpha = 1;
    const badgeX = ax + drawW + 2;
    ctx.fillStyle = job ? job.accent : "#73eff7";
    ctx.fillRect(badgeX, ay + 2, 2, Math.max(8, drawH - 4));
    if (b.activeAlly === a) {
      ctx.fillStyle = "#ffcd75";
      ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
      ctx.fillText("<", badgeX + 4, ay + Math.floor(drawH * 0.55));
    }
    if (b.subMenu === "target" && b.pendingAction.targetSide === "ally" && b.targetCursor === idx) {
      ctx.fillStyle = "#4ae396";
      ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
      ctx.fillText(">", ax - 7, ay + Math.floor(drawH * 0.55));
    }
  });

  // The clue stays up while the guard holds, so there is time to read it
  if (clue && !shortH) {
    rpgDrawBox(3, logH + 4, vw - 6, logH - 1, "#ff9248");
    ctx.fillStyle = "#edf2ff";
    ctx.font = compact ? "6px monospace" : "7px monospace";
    ctx.textAlign = "center";
    ctx.fillText(clue.slice(0, maxLog + 4), vw / 2, logH + (compact ? 13 : 14));
  }

  // Popups
  ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
  ctx.textAlign = "center";
  for (const p of b.popups) {
    ctx.fillStyle = p.color;
    ctx.fillText(p.text, p.x, p.y);
  }

  // Bottom Battle UI: Left = Command Box, Right = Party Status + Active ATB Bars
  const cmdW = Math.floor(vw * (compact ? 0.38 : 0.42));
  rpgDrawBox(3, boxY, cmdW, boxH, cols.p0[3]);
  rpgDrawBox(cmdW + 5, boxY, vw - cmdW - 8, boxH, cols.p0[3]);

  // Party Status & ATB Bars (responsive columns so handhelds never overlap)
  const rowStep = shortH ? 10 : 12;
  b.allies.forEach((a, idx) => {
    const ry = boxY + (shortH ? 10 : 11) + idx * rowStep;
    const rx = cmdW + 9;
    const isAct = b.activeAlly === a;
    ctx.fillStyle = isAct ? "#ffcd75" : (a.member.hp <= 0 ? "#ff595e" : "#edf2ff");
    ctx.font = compact ? "6px monospace" : "7px monospace";
    ctx.textAlign = "left";
    if (compact) {
      ctx.fillText(a.member.name.slice(0, 4), rx, ry);
      ctx.fillStyle = "#4ae396";
      ctx.fillText(String(a.member.hp).padStart(3, " "), rx + 21, ry);
      const barX = rx + 40, barW = Math.max(18, vw - barX - 7);
      ctx.fillStyle = "#1a2238";
      ctx.fillRect(barX, ry - 4, barW, 4);
      ctx.fillStyle = a.atb >= 100 ? "#ffcd75" : (a.status === "haste" ? "#4ae396" : "#3b82f6");
      ctx.fillRect(barX, ry - 4, Math.floor(barW * (a.atb / 100)), 4);
    } else {
      ctx.fillText(a.member.name.slice(0, 7), rx, ry);
      ctx.fillStyle = "#4ae396";
      ctx.fillText(String(a.member.hp).padStart(3, " "), rx + 38, ry);
      ctx.fillStyle = "#73eff7";
      ctx.fillText(String(a.member.mp).padStart(2, " "), rx + 56, ry);
      const barX = rx + 72, barW = Math.max(22, vw - barX - 8);
      ctx.fillStyle = "#1a2238";
      ctx.fillRect(barX, ry - 5, barW, 5);
      ctx.fillStyle = a.atb >= 100 ? "#ffcd75" : (a.status === "haste" ? "#4ae396" : "#3b82f6");
      ctx.fillRect(barX, ry - 5, Math.floor(barW * (a.atb / 100)), 5);
    }
  });

  // Command Box Content
  ctx.font = compact ? "6px monospace" : "7px monospace";
  ctx.textAlign = "left";
  const cStep = shortH ? 8.5 : 10;
  if (b.phase === "victory" && b.rewards) {
    ctx.fillStyle = "#4ae396";
    ctx.fillText("VICTORY!", 7, boxY + 11);
    ctx.fillStyle = "#edf2ff";
    ctx.fillText("+" + b.rewards.xp + "X +" + b.rewards.jp + "J +" + b.rewards.gold + "G", 7, boxY + 21);
    if (b.rewards.lvUps.length) {
      ctx.fillStyle = "#ffcd75";
      ctx.fillText(b.rewards.lvUps[0].slice(0, compact ? 12 : 18), 7, boxY + 31);
    }
    ctx.fillStyle = "#73eff7";
    ctx.fillText("[A] NEXT", 7, boxY + boxH - 6);
  } else if (b.phase === "defeat") {
    ctx.fillStyle = "#ff595e";
    ctx.fillText("DEFEATED...", 7, boxY + 18);
    ctx.fillStyle = "#ffcd75";
    ctx.fillText("[A] CONTINUE", 7, boxY + 32);
  } else if (!b.activeAlly) {
    ctx.fillStyle = "#8ea0c4";
    ctx.fillText(compact ? "CHARGING..." : "ATB CHARGING...", 7, boxY + 24);
  } else if (b.subMenu === "main") {
    const cmds = rpgMemberCommands(b.activeAlly.member);
    cmds.forEach((c, i) => {
      ctx.fillStyle = i === b.cursor ? "#ffcd75" : "#edf2ff";
      ctx.fillText((i === b.cursor ? ">" : " ") + c.label.slice(0, compact ? 8 : 11), 6, boxY + 10 + i * cStep);
    });
  } else if (b.subMenu === "skills") {
    const sks = rpgJobSkillsFor(b.activeAlly.member, b.subJobId);
    sks.slice(0, 4).forEach((sk, i) => {
      ctx.fillStyle = !sk.learned ? "#64748b" : (i === b.subCursor ? "#ffcd75" : "#edf2ff");
      const tag = sk.learned ? (sk.mp + "M") : (sk.jpCost + "J");
      ctx.fillText((i === b.subCursor ? ">" : " ") + sk.name.slice(0, compact ? 6 : 9) + " " + tag, 6, boxY + 10 + i * cStep);
    });
  } else if (b.subMenu === "items") {
    const usable = rpgBattleItems();
    if (!usable.length) {
      ctx.fillStyle = "#8ea0c4";
      ctx.fillText("EMPTY [B]", 7, boxY + 22);
    } else {
      const first = Math.max(0, b.subCursor - 3);
      usable.slice(first, first + 4).forEach((it, row) => {
        const i = first + row, trick = it.kind === "key";
        ctx.fillStyle = i === b.subCursor ? "#ffcd75" : (trick ? "#73eff7" : "#edf2ff");
        ctx.fillText((i === b.subCursor ? ">" : " ") + it.name.slice(0, compact ? 9 : 12) + (trick ? "!" : " x" + it.qty), 6, boxY + 10 + row * cStep);
      });
    }
  } else if (b.subMenu === "target") {
    ctx.fillStyle = "#ffcd75";
    ctx.fillText(compact ? "TARGET:" : "SELECT TARGET", 7, boxY + 16);
    ctx.fillStyle = "#73eff7";
    ctx.fillText("[A]OK [B]BK", 7, boxY + 30);
  }
}

function rpgRenderMenu(cols, vw, vh) {
  const mm = rpg.menu;
  const compact = vw < 210;
  const party = rpgRecruitedParty();
  const unlockedJobs = rpg.jobs.filter(j => j.unlocked);
  rpgDrawBox(4, 15, vw - 8, vh - 19, cols.p0[3]);

  // Tabs (responsive spacing so gold never overlaps)
  const tabs = compact ? ["JOB", "GER", "ITM", "TM", "SAV", "QOL"] : ["JOBS", "GEAR", "ITEM", "TEAM", "SAVE", "QOL"];
  const tabStep = compact ? 20 : 34;
  ctx.font = compact ? "bold 6px monospace" : "bold 7px monospace";
  tabs.forEach((t, i) => {
    ctx.fillStyle = i === mm.tab ? "#ffcd75" : "#8ea0c4";
    ctx.textAlign = "left";
    ctx.fillText((i === mm.tab ? "[" + t + "]" : " " + t), 6 + i * tabStep, 26);
  });
  ctx.textAlign = "right";
  ctx.fillStyle = "#73eff7";
  ctx.fillText(rpg.gold + "G", vw - 8, 26);
  ctx.fillStyle = "rgba(115,239,247,0.25)";
  ctx.fillRect(8, 30, vw - 16, 1);

  ctx.textAlign = "left";
  ctx.font = compact ? "6px monospace" : "7px monospace";
  const lineH = compact ? 9 : 11;
  if (mm.tab === 0) {
    const activeM = party[mm.memberIdx] || party[0];
    const pBox = compact ? 22 : 36;
    if (activeM) rpgDrawPortrait(activeM, vw - pBox - 10, 36, pBox, cols);
    if (!mm.choosing) {
      ctx.fillStyle = "#8ea0c4";
      ctx.fillText(rpgWords("change_job"), 9, 40);
      party.forEach((m, i) => {
        const y = (compact ? 50 : 53) + i * (compact ? 19 : 22);
        const pj = rpgGetJob(m.job);
        const sj = m.subJob ? rpgGetJob(m.subJob) : null;
        ctx.fillStyle = i === mm.memberIdx ? "#ffcd75" : "#edf2ff";
        ctx.fillText((i === mm.memberIdx ? ">" : " ") + m.name + " LV" + m.level, 9, y);
        ctx.fillStyle = pj ? pj.accent : "#73eff7";
        ctx.fillText((pj ? pj.name.slice(0, 9) : "") + " / " + (sj ? sj.command : "-"), 14, y + (compact ? 8 : 9));
      });
    } else {
      const m = party[mm.memberIdx];
      ctx.fillStyle = "#ffcd75";
      ctx.fillText((compact ? m.name.slice(0, 5) : m.name) + " " + (mm.slot === 0 ? "[MAIN]" : "[SUB]") + " ◀/▶ [B]BK", 9, 40);
      const maxRows = compact ? 5 : 7;
      let scroll = mm.scroll || 0;
      if (mm.cursor < scroll) scroll = mm.cursor;
      if (mm.cursor >= scroll + maxRows) scroll = mm.cursor - maxRows + 1;
      mm.scroll = scroll;
      const visible = unlockedJobs.slice(scroll, scroll + maxRows);
      visible.forEach((j, idx) => {
        const i = scroll + idx;
        const y = 51 + idx * lineH;
        const jp = (m.jobJp && m.jobJp[j.id]) || 0;
        const isMain = m.job === j.id;
        const isSub = m.subJob === j.id;
        const isMast = rpgJobMastered(m, j.id);
        const tag = (isMain ? "M" : (isSub ? "S" : " ")) + (isMast ? "★" : " ");
        ctx.fillStyle = i === mm.cursor ? "#ffcd75" : (isMain ? "#4ae396" : (isSub ? "#73eff7" : "#edf2ff"));
        ctx.fillText((i === mm.cursor ? ">" : " ") + tag + j.name.slice(0, compact ? 9 : 11).padEnd(compact ? 9 : 11, " ") + " JP:" + jp, 8, y);
      });
      if (scroll > 0) {
        ctx.fillStyle = "#73eff7";
        ctx.fillText("▲", vw - 14, 51);
      }
      if (scroll + maxRows < unlockedJobs.length) {
        ctx.fillStyle = "#73eff7";
        ctx.fillText("▼", vw - 14, 51 + (maxRows - 1) * lineH);
      }
      const sel = unlockedJobs[mm.cursor];
      if (sel) {
        const sks = rpgJobSkillsFor(m, sel.id);
        const skTxt = sks.map(s => (s.learned ? "●" : "○") + s.name.slice(0, compact ? 6 : 9)).join(" ");
        ctx.fillStyle = "#4ae396";
        ctx.fillText(skTxt.slice(0, compact ? 24 : 38), 9, vh - (compact ? 17 : 20));
        ctx.fillStyle = "#73eff7";
        ctx.fillText("HP" + (sel.hp >= 0 ? "+" : "") + sel.hp + " AT" + (sel.atk >= 0 ? "+" : "") + sel.atk + " DF" + (sel.def >= 0 ? "+" : "") + sel.def + " SP" + (sel.spd >= 0 ? "+" : "") + sel.spd, 9, vh - 9);
      }
    }
  } else if (mm.tab === 1) {
    // GEAR tab UI
    const activeM = party[mm.memberIdx] || party[0];
    const pBox = compact ? 22 : 34;
    if (activeM) rpgDrawPortrait(activeM, vw - pBox - 10, 36, pBox, cols);
    const slots = ["weapon", "armor", "accessory"];
    const slotLabels = ["WPN", "ARM", "ACC"];
    if (!mm.gearSlotStep) {
      ctx.fillStyle = "#8ea0c4";
      ctx.fillText(compact ? "PICK MEMBER GEAR:" : "PICK MEMBER TO EQUIP JOB GEAR:", 9, 40);
      party.forEach((m, i) => {
        const y = (compact ? 50 : 53) + i * (compact ? 19 : 22);
        const w = rpgGetItem(m.gear && m.gear.weapon);
        const a = rpgGetItem(m.gear && m.gear.armor);
        ctx.fillStyle = i === mm.memberIdx ? "#ffcd75" : "#edf2ff";
        ctx.fillText((i === mm.memberIdx ? ">" : " ") + m.name + " [" + (rpgGetJob(m.job)?.name.slice(0, 6) || "") + "]", 9, y);
        ctx.fillStyle = "#73eff7";
        ctx.fillText("W:" + (w ? w.name.slice(0, 8) : "-") + " A:" + (a ? a.name.slice(0, 8) : "-"), 14, y + (compact ? 8 : 9));
      });
    } else if (mm.gearSlotStep === 1) {
      const m = activeM;
      ctx.fillStyle = "#ffcd75";
      ctx.fillText(m.name + " GEAR (" + (rpgGetJob(m.job)?.name || "") + ")", 9, 40);
      slots.forEach((sl, i) => {
        const it = rpgGetItem(m.gear && m.gear[sl]);
        ctx.fillStyle = i === (mm.gearSlot || 0) ? "#ffcd75" : "#edf2ff";
        const label = (i === (mm.gearSlot || 0) ? ">" : " ") + slotLabels[i] + ": " + (it ? it.name : "(EMPTY)");
        ctx.fillText(label, 9, 54 + i * (lineH + 3));
        const fits = rpgGearChoices(m, sl).filter(c => c.item && c.usable).length;
        if (fits) {
          ctx.fillStyle = "#4ae396";
          ctx.fillText("+" + fits, 9 + ctx.measureText(label + " ").width, 54 + i * (lineH + 3));
        }
      });
      const st = rpgEffStats(m);
      ctx.fillStyle = "#4ae396";
      ctx.fillText("HP:" + st.maxHp + " AT:" + st.atk + " DF:" + st.def + " SP:" + st.spd, 9, vh - 10);
    } else {
      const m = activeM;
      const slName = slots[mm.gearSlot || 0];
      const choices = rpgGearChoices(m, slName);
      if (!choices.length) {
        ctx.fillStyle = "#8ea0c4";
        ctx.fillText("NOTHING IN THE BAG YET", 9, 54);
      }
      ctx.fillStyle = "#ffcd75";
      ctx.fillText(m.name.slice(0, 6) + " " + slName.toUpperCase() + " [B]BK", 9, 40);
      const maxRows = compact ? 5 : 7;
      let scroll = mm.scroll || 0;
      if (mm.cursor < scroll) scroll = mm.cursor;
      if (mm.cursor >= scroll + maxRows) scroll = mm.cursor - maxRows + 1;
      mm.scroll = scroll;
      choices.slice(scroll, scroll + maxRows).forEach((c, idx) => {
        const i = scroll + idx;
        const text = c.item ? (c.item.name.slice(0, compact ? 13 : 17) + " x" + c.item.qty) : "(UNEQUIP)";
        ctx.fillStyle = !c.usable ? "#64748b" : (i === mm.cursor ? "#ffcd75" : "#edf2ff");
        ctx.fillText((i === mm.cursor ? ">" : " ") + text, 9, 52 + idx * lineH);
      });
      const choice = choices[mm.cursor];
      const sel = choice && choice.item;
      if (sel) {
        if (!choice.usable) {
          ctx.fillStyle = "#ff9248";
          ctx.fillText(("NEEDS: " + rpgGearJobNames(sel).join(", ")).slice(0, compact ? 36 : 56), 9, vh - (compact ? 18 : 21));
        }
        const parts = [];
        if (sel.atk) parts.push("AT+" + sel.atk);
        if (sel.def) parts.push("DF+" + sel.def);
        if (sel.hp) parts.push("HP+" + sel.hp);
        if (sel.mp) parts.push("MP+" + sel.mp);
        if (sel.spd) parts.push("SP+" + sel.spd);
        ctx.fillStyle = "#73eff7";
        ctx.fillText(parts.join(" ") || "GEAR", 9, vh - 10);
      }
    }
  } else if (mm.tab === 2) {
    const usable = rpg.items.filter(it => it.qty > 0 && !rpgIsGear(it));
    if (!usable.length) {
      ctx.fillStyle = "#8ea0c4";
      ctx.fillText("BACKPACK EMPTY!", 10, 50);
    } else if (!mm.itemTarget) {
      const maxRows = compact ? 6 : 7;
      let scroll = mm.scroll || 0;
      if (mm.cursor < scroll) scroll = mm.cursor;
      if (mm.cursor >= scroll + maxRows) scroll = mm.cursor - maxRows + 1;
      mm.scroll = scroll;
      usable.slice(scroll, scroll + maxRows).forEach((it, idx) => {
        const i = scroll + idx;
        ctx.fillStyle = i === mm.cursor ? "#ffcd75" : (it.adventure ? "#73eff7" : "#edf2ff");
        const suffix = it.adventure ? " [PLAY]" : it.kind === "key" ? " [KEY]" : (" x" + it.qty + " (+" + it.power + ")");
        ctx.fillText((i === mm.cursor ? ">" : " ") + it.name + suffix, 9, 46 + idx * (lineH + 1));
      });
    } else {
      ctx.fillStyle = "#ffcd75";
      ctx.fillText("USE ON WHO?", 9, 41);
      party.forEach((m, i) => {
        const st = rpgEffStats(m);
        ctx.fillStyle = i === mm.memberIdx ? "#ffcd75" : "#edf2ff";
        ctx.fillText((i === mm.memberIdx ? ">" : " ") + m.name.slice(0, 6) + " " + m.hp + "/" + st.maxHp + " M:" + m.mp, 9, 53 + i * (lineH + 2));
      });
    }
  } else if (mm.tab === 3) {
    const pBox = compact ? 18 : 22;
    party.forEach((m, i) => {
      const st = rpgEffStats(m);
      const y = 36 + i * (compact ? 21 : 26);
      rpgDrawPortrait(m, 9, y, pBox, cols);
      const tx = 13 + pBox;
      ctx.fillStyle = "#ffcd75";
      const mast = rpgMasteredCount(m);
      ctx.fillText(m.name.slice(0, 7) + " L" + m.level + (mast > 0 ? (" ★" + mast) : "") + " XP:" + m.xp + "/" + m.nextXp, tx, y + 8);
      ctx.fillStyle = "#edf2ff";
      ctx.fillText("HP:" + m.hp + "/" + st.maxHp + " A:" + st.atk + " D:" + st.def + " S:" + st.spd, tx, y + (compact ? 16 : 18));
    });
    const keys = rpg.items.filter(it => it.qty > 0 && it.kind === "key");
    if (keys.length) {
      ctx.fillStyle = "#4ae396";
      ctx.fillText("KEY:" + keys.map(k => k.name).join(",").slice(0, compact ? 24 : 38), 9, vh - 10);
    }
  } else if (mm.tab === 4) {
    // SAVE / LOAD SLOTS UI — Classic 16-bit Save Cards with Recruited Party Member Faces!
    const slotIdx = ((mm.cursor || 0) % 4 + 4) % 4;
    ctx.fillStyle = "#8ea0c4";
    ctx.fillText(compact ? "SAVE / LOAD SLOTS:" : "SAVE & LOAD SLOTS ([A] PICK SLOT):", 9, 40);
    const rowH = compact ? 19 : 27;
    const faceSize = compact ? 13 : 19;
    RPG_SLOTS.forEach((sid, i) => {
      const topY = (compact ? 45 : 46) + i * rowH;
      const sel = i === slotIdx;
      const sm = rpgGetSlotMeta(sid);
      const tag = sid === "auto" ? "AUTO" : ("SL." + sid);
      if (sel) {
        ctx.fillStyle = "rgba(115, 239, 247, 0.12)";
        ctx.fillRect(8, topY - 1, vw - 16, rowH - 2);
      }
      ctx.fillStyle = sel ? "#ffcd75" : "#edf2ff";
      ctx.textAlign = "left";
      ctx.fillText((sel ? ">" : " ") + tag, 9, topY + (compact ? 9 : 11));
      if (sm) {
        // Draw each recruited party member's face portrait in this save slot!
        const faceStartX = compact ? 34 : 46;
        const faceStep = faceSize + (compact ? 2 : 3);
        (sm.members || []).slice(0, 4).forEach((pm, mi) => {
          const baseM = rpg.party.find(x => x.id === pm.id) || (RETRO_GAME.rpg.party && RETRO_GAME.rpg.party.find(x => x.id === pm.id));
          if (baseM) {
            const drawM = { ...baseM, job: pm.job || baseM.job };
            rpgDrawPortrait(drawM, faceStartX + mi * faceStep, topY + (compact ? 1 : 2), faceSize, cols);
          }
        });
        const roomShort = sm.roomLabel.slice(0, compact ? 8 : 13);
        ctx.fillStyle = sel ? "#4ae396" : "#73eff7";
        ctx.textAlign = "right";
        if (compact) {
          ctx.fillText("L" + sm.level + " " + sm.gold + "G", vw - 9, topY + 9);
        } else {
          ctx.fillText(roomShort, vw - 9, topY + 9);
          ctx.fillStyle = "#ffcd75";
          ctx.fillText("LV" + sm.level + "  " + sm.gold + "G", vw - 9, topY + 19);
        }
      } else {
        ctx.fillStyle = "#6c7a99";
        ctx.textAlign = "right";
        ctx.fillText("- EMPTY -", vw - 9, topY + (compact ? 9 : 12));
      }
    });
    ctx.textAlign = "left";
    if (mm.saveAction && RPG_SLOTS[slotIdx] !== "auto") {
      const a0 = (mm.saveActIdx || 0) === 0;
      ctx.fillStyle = "#ffcd75";
      ctx.fillText("SLOT " + RPG_SLOTS[slotIdx] + ":", 9, vh - 10);
      ctx.fillStyle = a0 ? "#4ae396" : "#8ea0c4";
      ctx.fillText(a0 ? "[>SAVE]" : "  SAVE ", compact ? 46 : 58, vh - 10);
      ctx.fillStyle = !a0 ? "#ffcd75" : "#8ea0c4";
      ctx.fillText(!a0 ? "[>LOAD]" : "  LOAD ", compact ? 92 : 114, vh - 10);
      ctx.fillStyle = "#8ea0c4";
      ctx.textAlign = "right";
      ctx.fillText("[B]BK", vw - 9, vh - 10);
    } else {
      ctx.fillStyle = "#8ea0c4";
      const foot = slotIdx === 3 ? "[A] LOAD AUTO-SAVE" : "[A] SAVE OR LOAD SLOT";
      ctx.fillText(foot, 9, vh - 10);
    }
  } else {
    // QOL tab UI
    const boost = (rpg.qol && rpg.qol.xpBoost) || 1;
    const skip = !!(rpg.qol && rpg.qol.skipBattles);
    const autoOn = !(rpg.qol && rpg.qol.autoSave === false);
    const qIdx = ((mm.cursor || 0) % 3 + 3) % 3;
    ctx.fillStyle = "#8ea0c4";
    ctx.fillText(compact ? "QUALITY OF LIFE:" : "QUALITY OF LIFE OPTIONS ([A] TOGGLE):", 9, 41);
    const rows = [
      { lbl: "XP & JP BOOST", val: boost === 1 ? "OFF (1x)" : (boost + "x BOOST"), on: boost > 1 },
      { lbl: "SKIP BATTLES", val: skip ? "ON (NO RAND)" : "OFF", on: skip },
      { lbl: "AUTO-SAVE", val: autoOn ? "ON (AUTO SLOT)" : "OFF (MANUAL)", on: autoOn },
    ];
    rows.forEach((r, i) => {
      const y = 56 + i * (compact ? 16 : 20);
      ctx.fillStyle = qIdx === i ? "#ffcd75" : "#edf2ff";
      ctx.textAlign = "left";
      ctx.fillText((qIdx === i ? ">" : " ") + r.lbl, 10, y);
      ctx.fillStyle = r.on ? "#4ae396" : "#8ea0c4";
      ctx.textAlign = "right";
      ctx.fillText(r.val, vw - 10, y);
    });
    ctx.textAlign = "left";
    ctx.fillStyle = "#73eff7";
    ctx.fillText(compact ? "BOSSES STILL TRIGGER" : "NOTE: STORY BOSSES STILL TRIGGER!", 9, vh - 10);
  }
}

function rpgDrawItemKindIcon(kind, x, y) {
  if (kind === "weapon") {
    // Crisp 6x6 pixel Sword!
    ctx.fillStyle = "#e2ecff";
    ctx.fillRect(x + 4, y, 2, 2); ctx.fillRect(x + 3, y + 1, 2, 2); ctx.fillRect(x + 2, y + 2, 2, 2);
    ctx.fillStyle = "#ffcd75";
    ctx.fillRect(x + 1, y + 3, 3, 1); ctx.fillRect(x + 2, y + 4, 1, 2);
    ctx.fillStyle = "#c88652"; ctx.fillRect(x, y + 4, 2, 2);
  } else if (kind === "armor") {
    // Crisp 6x6 pixel Shield!
    ctx.fillStyle = "#73eff7";
    ctx.fillRect(x + 1, y, 4, 4); ctx.fillRect(x + 2, y + 4, 2, 2);
    ctx.fillStyle = "#3484ec";
    ctx.fillRect(x + 2, y + 1, 2, 3);
    ctx.fillStyle = "#ffffff"; ctx.fillRect(x + 2, y + 1, 1, 1);
  } else if (kind === "accessory") {
    // Crisp 6x6 pixel Star!
    ctx.fillStyle = "#ffcd75";
    ctx.fillRect(x + 2, y, 2, 6); ctx.fillRect(x, y + 2, 6, 2);
    ctx.fillStyle = "#ffffff"; ctx.fillRect(x + 2, y + 2, 2, 2);
  } else {
    // Crisp 6x6 pixel Item Sack!
    ctx.fillStyle = "#e8a848";
    ctx.fillRect(x + 1, y + 2, 4, 4); ctx.fillRect(x + 2, y, 2, 1);
    ctx.fillStyle = "#ff4d6d"; ctx.fillRect(x + 1, y + 1, 4, 1);
    ctx.fillStyle = "#fff2b2"; ctx.fillRect(x + 2, y + 3, 2, 2);
  }
}

function rpgRenderShop(cols, vw, vh) {
  const sh = rpg.shop;
  if (!sh) return;
  const compact = vw < 210;
  rpgDrawBox(4, 15, vw - 8, vh - 19, cols.p0[3]);
  ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
  ctx.textAlign = "left";
  ctx.fillStyle = "#ffcd75";
  ctx.fillText(sh.data.name.slice(0, compact ? 18 : 26), 9, 26);
  ctx.textAlign = "right";
  ctx.fillStyle = "#4ae396";
  ctx.fillText(rpg.gold + "G", vw - 9, 26);

  ctx.textAlign = "left";
  ctx.fillStyle = sh.tab === 0 ? "#ffcd75" : "#8ea0c4";
  ctx.fillText(sh.tab === 0 ? "[BUY]" : " BUY ", 9, 36);
  ctx.fillStyle = sh.tab === 1 ? "#ffcd75" : "#8ea0c4";
  ctx.fillText(sh.tab === 1 ? "[SELL]" : " SELL ", compact ? 42 : 54, 36);
  ctx.fillStyle = "#8ea0c4";
  ctx.textAlign = "right";
  ctx.fillText("[A]OK [B]EXIT", vw - 9, 36);
  ctx.fillStyle = "rgba(115,239,247,0.25)";
  ctx.fillRect(8, 39, vw - 16, 1);

  const stock = sh.data.items.map(id => rpgGetItem(id)).filter(Boolean);
  const sellable = rpg.items.filter(it => it.qty > 0 && it.kind !== "key" && (it.price || 0) > 0);
  const list = sh.tab === 0 ? stock : sellable;
  ctx.textAlign = "left";
  ctx.font = compact ? "6px monospace" : "7px monospace";
  const lineH = compact ? 9 : 11;
  if (!list.length) {
    ctx.fillStyle = "#8ea0c4";
    ctx.fillText(sh.tab === 0 ? "SOLD OUT!" : "NOTHING TO SELL!", 10, 56);
    return;
  }
  const maxRows = compact ? 5 : 6;
  let scroll = sh.scroll || 0;
  if (sh.cursor < scroll) scroll = sh.cursor;
  if (sh.cursor >= scroll + maxRows) scroll = sh.cursor - maxRows + 1;
  sh.scroll = scroll;
  list.slice(scroll, scroll + maxRows).forEach((it, idx) => {
    const i = scroll + idx;
    const y = 50 + idx * lineH;
    const cost = sh.tab === 0 ? (it.price || 20) : Math.max(5, Math.floor((it.price || 20) * 0.5));
    const canAfford = sh.tab === 1 || rpg.gold >= cost;
    ctx.fillStyle = i === sh.cursor ? "#ffcd75" : (canAfford ? "#edf2ff" : "#64748b");
    ctx.textAlign = "left";
    ctx.fillText(i === sh.cursor ? ">" : " ", 8, y);
    rpgDrawItemKindIcon(it.kind, compact ? 13 : 15, y - 6);
    ctx.fillStyle = i === sh.cursor ? "#ffcd75" : (canAfford ? "#edf2ff" : "#64748b");
    ctx.fillText(it.name.slice(0, compact ? 10 : 14), compact ? 21 : 24, y);
    ctx.textAlign = "right";
    ctx.fillText(cost + "G" + (it.qty > 0 ? (" x" + it.qty) : ""), vw - 10, y);
  });
  const sel = list[sh.cursor];
  if (sel) {
    ctx.textAlign = "left";
    let desc = "";
    if (rpgIsGear(sel)) {
      const p = [];
      if (sel.atk) p.push("AT+" + sel.atk);
      if (sel.def) p.push("DF+" + sel.def);
      if (sel.hp) p.push("HP+" + sel.hp);
      if (sel.mp) p.push("MP+" + sel.mp);
      if (sel.spd) p.push("SP+" + sel.spd);
      desc = sel.kind.toUpperCase().slice(0, 3) + " " + p.join(" ");
    } else if (sel.kind === "heal_hp") desc = "HEALS +" + sel.power + " HP";
    else if (sel.kind === "heal_mp") desc = "RESTORES +" + sel.power + " MP";
    else if (sel.kind === "revive") desc = "REVIVES FALLEN ALLY";
    else if (sel.kind === "camp") desc = sel.power >= 900 ? "FULL PARTY REST (FIELD)" : ("CAMP +" + sel.power + "HP PARTY");
    ctx.fillStyle = "#4ae396";
    ctx.fillText(desc.slice(0, compact ? 25 : 38), 9, vh - (compact ? 17 : 20));
    if (rpgIsGear(sel)) {
      const jTxt = (sel.jobs && sel.jobs.length)
        ? ("JOBS: " + sel.jobs.map(jid => (rpgGetJob(jid)?.name || jid).slice(0, 5)).join(","))
        : "JOBS: ALL";
      const wearers = rpgRecruitedParty().filter(m => rpgCanEquip(m, sel)).map(m => m.name.slice(0, compact ? 4 : 7));
      ctx.fillStyle = "#73eff7";
      ctx.fillText(jTxt.slice(0, compact ? 38 : 56), 9, vh - 9);
      ctx.fillStyle = wearers.length ? "#4ae396" : "#ff9248";
      ctx.textAlign = "right";
      ctx.fillText(wearers.length ? ("FITS " + (wearers.length > 2 ? wearers.length + " OF YOU" : wearers.join(","))) : "SWAP JOBS TO WEAR", vw - 9, vh - (compact ? 17 : 20));
      ctx.textAlign = "left";
    }
  }
}

function rpgDrawCinemaArt(artId, artY, artH, vw, t, compact) {
  const is16 = !!activeChipset.is16Bit;
  const isGb = activeChipset.id === "gb";

  // Era-tuned palettes: 16-bit SNES/Genesis rich vs 8-bit NES high-contrast comic vs GB 4-shade olive
  const P = isGb ? {
    sky0: "#0f380f", sky1: "#306230", sky2: "#8bac0f", wall: "#306230", floor: "#0f380f",
    fur: "#306230", furMid: "#8bac0f", furHi: "#9bbc0f", horn: "#9bbc0f", hornSh: "#8bac0f",
    shirt: "#8bac0f", shirtDk: "#306230", accent: "#9bbc0f", beam: "#9bbc0f",
    glow: "#8bac0f", dark: "#0f380f", white: "#9bbc0f", metal: "#8bac0f", green: "#8bac0f"
  } : (is16 ? {
    sky0: "#0b0724", sky1: "#211452", sky2: "#442378", wall: "#241944", floor: "#140e2a",
    fur: "#542e1c", furMid: "#864e2e", furHi: "#c88652", horn: "#fff6dc", hornSh: "#c9b086",
    shirt: "#e63956", shirtDk: "#8c1d36", accent: "#ffd166", beam: "#4ef2ff",
    glow: "#f048a0", dark: "#090616", white: "#ffffff", metal: "#8ca0c0", green: "#4ae396"
  } : {
    sky0: "#080c24", sky1: "#182874", sky2: "#3048a8", wall: "#162054", floor: "#0c1028",
    fur: "#6c2418", furMid: "#a84424", furHi: "#dc783c", horn: "#f8e8b0", hornSh: "#b89050",
    shirt: "#d82444", shirtDk: "#781028", accent: "#f8c838", beam: "#58e8f8",
    glow: "#e83888", dark: "#080814", white: "#f8f8ff", metal: "#8898b8", green: "#38c868"
  });

  // Helper: 8-bit comic dither band or 16-bit smooth gradient
  const fillSky = (y0, h, cTop, cMid, cBot) => {
    if (is16) {
      const g = ctx.createLinearGradient(0, y0, 0, y0 + h);
      g.addColorStop(0, cTop); g.addColorStop(0.55, cMid); g.addColorStop(1, cBot);
      ctx.fillStyle = g;
      ctx.fillRect(0, y0, vw, h);
    } else {
      const b1 = Math.floor(h * 0.45), b2 = Math.floor(h * 0.78);
      ctx.fillStyle = cTop; ctx.fillRect(0, y0, vw, b1);
      ctx.fillStyle = cMid; ctx.fillRect(0, y0 + b1, vw, b2 - b1);
      ctx.fillStyle = cBot; ctx.fillRect(0, y0 + b2, vw, h - b2);
      ctx.fillStyle = cMid;
      for (let x = 0; x < vw; x += 2) ctx.fillRect(x, y0 + b1 - 2, 1, 1);
      ctx.fillStyle = cTop;
      for (let x = 1; x < vw; x += 2) ctx.fillRect(x, y0 + b1, 1, 1);
    }
  };

  ctx.save();
  ctx.beginPath();
  ctx.rect(0, artY, vw, artH);
  ctx.clip();

  const sceneDef = (RETRO_GAME.rpg && RETRO_GAME.rpg.sceneArts && RETRO_GAME.rpg.sceneArts[artId]) || null;
  const style = (sceneDef && sceneDef.style) || artId;
  const cx = Math.floor(vw / 2);
  const cy = artY + Math.floor(artH / 2);
  const pan = Math.min(8, Math.floor(t * 0.08));

  if (style === "room_chill") {
    // === PANEL 1: ROCKER YAK IN HIS GLORIOUSLY MESSY 1996 BEDROOM ===
    const flY = artY + Math.floor(artH * 0.65);
    fillSky(artY, flY - artY, P.wall, P.sky1, P.floor);
    if (is16) {
      // 16-bit SNES wallpaper pinstripe & wood-grain perspective floor!
      ctx.fillStyle = "rgba(255,255,255,0.03)";
      for (let wx = 4; wx < vw; wx += 12) ctx.fillRect(wx, artY, 2, flY - artY);
    }
    ctx.fillStyle = P.floor;
    ctx.fillRect(0, flY, vw, artY + artH - flY);
    if (is16) {
      const fg = ctx.createLinearGradient(0, flY, 0, artY + artH);
      fg.addColorStop(0, "#24193d"); fg.addColorStop(1, "#0d091a");
      ctx.fillStyle = fg; ctx.fillRect(0, flY, vw, artY + artH - flY);
      ctx.fillStyle = "rgba(255,209,102,0.08)";
      for (let py = flY + 5; py < artY + artH; py += 7) ctx.fillRect(0, py, vw, 1);
    }
    ctx.fillStyle = P.dark; ctx.fillRect(0, flY - 2, vw, 3);
    ctx.fillStyle = P.glow; ctx.fillRect(0, flY - 1, vw, 1);
    for (let i = 0; i < (is16 ? 20 : 14); i++) {
      ctx.fillStyle = (i & 1) ? P.glow : P.beam;
      ctx.fillRect((i * 23 + 7) % vw, flY + 5 + ((i * 11) % Math.max(8, artH - (flY - artY) - 8)), 2, 1);
    }

    // Starry Bedroom Window (left) with crescent moon, volumetric moonlight & floating dust motes!
    const winX = Math.floor(vw * 0.06) - Math.floor(pan * 0.4), winY = artY + 8;
    const winW = compact ? 28 : 42, winH = compact ? 26 : 38;
    ctx.fillStyle = P.dark; ctx.fillRect(winX - 2, winY - 2, winW + 4, winH + 4);
    ctx.fillStyle = P.sky0; ctx.fillRect(winX, winY, winW, winH);
    ctx.fillStyle = P.accent; ctx.fillRect(winX + winW - 10, winY + 5, 5, 5);
    ctx.fillStyle = P.sky0; ctx.fillRect(winX + winW - 8, winY + 4, 4, 4);
    ctx.fillStyle = P.white;
    ctx.fillRect(winX + 5, winY + 7, 1, 1); ctx.fillRect(winX + 14, winY + 12, 1, 1); ctx.fillRect(winX + 9, winY + 19, 1, 1);
    ctx.fillStyle = P.metal;
    ctx.fillRect(winX + Math.floor(winW / 2), winY, 2, winH);
    ctx.fillRect(winX, winY + Math.floor(winH / 2), winW, 2);
    if (is16) {
      const mg = ctx.createLinearGradient(winX, winY + winH, winX + winW + 24, artY + artH);
      mg.addColorStop(0, "rgba(115, 239, 247, 0.16)"); mg.addColorStop(1, "rgba(115, 239, 247, 0.0)");
      ctx.fillStyle = mg;
      ctx.beginPath();
      ctx.moveTo(winX, winY + winH); ctx.lineTo(winX + winW, winY + winH);
      ctx.lineTo(winX + winW + 30, artY + artH); ctx.lineTo(winX + 4, artY + artH);
      ctx.fill();
      for (let m = 0; m < 6; m++) {
        ctx.fillStyle = "rgba(255,255,255,0.45)";
        ctx.fillRect(winX + 8 + ((m * 11 + (t >> 2)) % 34), winY + winH + ((m * 9 + (t >> 3)) % 28), 1, 1);
      }
    }

    // 90s Rock Band Poster + Cassette Shelf on wall
    const pX = Math.floor(vw * 0.49), pY = artY + 7;
    ctx.fillStyle = P.dark; ctx.fillRect(pX, pY, 26, 30);
    ctx.strokeStyle = P.accent; ctx.lineWidth = 1; ctx.strokeRect(pX + 0.5, pY + 0.5, 25, 29);
    ctx.fillStyle = P.glow; ctx.fillRect(pX + 3, pY + 4, 20, 4);
    ctx.fillStyle = P.accent;
    ctx.fillRect(pX + 12, pY + 10, 5, 4); ctx.fillRect(pX + 9, pY + 14, 7, 4); ctx.fillRect(pX + 11, pY + 18, 4, 6);
    if (is16) {
      // Cassette tape rack beside poster
      ctx.fillStyle = P.dark; ctx.fillRect(pX - 18, pY + 14, 14, 16);
      for (let c = 0; c < 4; c++) {
        ctx.fillStyle = (c & 1) ? P.beam : P.accent;
        ctx.fillRect(pX - 16, pY + 16 + c * 3, 10, 2);
      }
    }

    // Chunky 90s CRT TV on milk-crate stand (right) + phosphor glow + controller cord
    const tvX = Math.floor(vw * 0.68) + Math.floor(pan * 0.3), tvY = flY - 30;
    const tvW = compact ? 34 : 44, tvH = compact ? 24 : 30;
    if (is16) {
      const tg = ctx.createRadialGradient(tvX + tvW * 0.4, tvY + tvH * 0.5, 4, tvX + tvW * 0.4, tvY + tvH * 0.5, 38);
      tg.addColorStop(0, "rgba(78, 242, 255, 0.28)"); tg.addColorStop(1, "rgba(78, 242, 255, 0)");
      ctx.fillStyle = tg; ctx.fillRect(tvX - 24, tvY - 14, tvW + 38, tvH + 34);
    }
    ctx.fillStyle = P.dark; ctx.fillRect(tvX, tvY, tvW, tvH);
    ctx.fillStyle = P.metal; ctx.fillRect(tvX + 1, tvY + 1, tvW - 2, tvH - 2);
    ctx.fillStyle = P.dark; ctx.fillRect(tvX + 3, tvY + 3, tvW - 10, tvH - 6);
    ctx.fillStyle = (t & 4) ? P.beam : P.accent;
    ctx.fillRect(tvX + 4, tvY + 4, tvW - 12, tvH - 8);
    ctx.fillStyle = P.white;
    const scanY = tvY + 4 + ((t >> 1) % Math.max(4, tvH - 10));
    ctx.fillRect(tvX + 4, scanY, tvW - 12, 2);
    ctx.fillStyle = P.dark;
    for (let sy = tvY + 6; sy < tvY + tvH - 4; sy += 3) ctx.fillRect(tvX + 4, sy, tvW - 12, 1);
    ctx.fillStyle = P.dark; ctx.fillRect(tvX + tvW - 5, tvY + 5, 3, 3); ctx.fillRect(tvX + tvW - 5, tvY + 10, 3, 3);
    ctx.fillStyle = P.shirt; ctx.fillRect(tvX + tvW - 5, tvY + tvH - 6, 2, 2);
    ctx.strokeStyle = P.white; ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(tvX + Math.floor(tvW * 0.4), tvY); ctx.lineTo(tvX + Math.floor(tvW * 0.2), tvY - 10);
    ctx.moveTo(tvX + Math.floor(tvW * 0.55), tvY); ctx.lineTo(tvX + Math.floor(tvW * 0.8), tvY - 10);
    ctx.stroke();
    ctx.strokeStyle = P.dark; ctx.lineWidth = 1;
    ctx.beginPath(); ctx.moveTo(tvX + 6, tvY + tvH); ctx.quadraticCurveTo(tvX - 8, flY + 8, tvX - 18, flY + 12); ctx.stroke();
    ctx.fillStyle = P.metal; ctx.fillRect(tvX - 24, flY + 10, 9, 4);
    ctx.fillStyle = P.shirt; ctx.fillRect(tvX - 17, flY + 11, 2, 2);

    // Messy Floor: Pizza Box Tower + Shoebox with 4 Floppy Disks + Boombox
    const px0 = Math.floor(vw * 0.08);
    for (let b = 0; b < 3; b++) {
      const ox = px0 + (b === 1 ? 2 : (b === 2 ? -1 : 0));
      const oy = flY + 6 - b * 5;
      ctx.fillStyle = P.dark; ctx.fillRect(ox - 1, oy - 1, 24, 6);
      ctx.fillStyle = P.accent; ctx.fillRect(ox, oy, 22, 4);
      ctx.fillStyle = P.shirt; ctx.fillRect(ox + 6, oy + 1, 10, 2);
    }
    const sbX = Math.floor(vw * 0.50), sbY = flY + 7;
    ctx.fillStyle = P.dark; ctx.fillRect(sbX - 1, sbY - 1, 22, 11);
    ctx.fillStyle = P.furHi; ctx.fillRect(sbX, sbY, 20, 9);
    for (let d = 0; d < 4; d++) {
      ctx.fillStyle = (d & 1) ? P.beam : P.glow;
      ctx.fillRect(sbX + 2 + d * 4, sbY - 4, 3, 5);
      ctx.fillStyle = P.white; ctx.fillRect(sbX + 3 + d * 4, sbY - 3, 1, 2);
    }
    const bx = Math.floor(vw * 0.72), by = flY + 7;
    const pulse = (t & 8) ? 1 : 0;
    ctx.fillStyle = P.dark; ctx.fillRect(bx - 1, by - 3, 28, 15);
    ctx.fillStyle = P.metal; ctx.fillRect(bx, by, 26, 11);
    ctx.fillStyle = P.dark; ctx.fillRect(bx + 5, by - 2, 16, 2);
    ctx.fillRect(bx + 2 - pulse, by + 2 - pulse, 6 + pulse * 2, 6 + pulse * 2);
    ctx.fillRect(bx + 18 - pulse, by + 2 - pulse, 6 + pulse * 2, 6 + pulse * 2);
    ctx.fillStyle = P.beam; ctx.fillRect(bx + 4, by + 4, 2, 2); ctx.fillRect(bx + 20, by + 4, 2, 2);
    ctx.fillStyle = P.glow; ctx.fillRect(bx + 10, by + 3, 6, 4);
    const noteY = by - 5 - ((t >> 2) % 16);
    ctx.fillStyle = P.accent;
    ctx.fillRect(bx + 10, noteY, 3, 3); ctx.fillRect(bx + 12, noteY - 5, 1, 6); ctx.fillRect(bx + 12, noteY - 5, 4, 2);

    // DETAILED ROCKER YAK BOY with Flying-V Guitar
    const yx = Math.floor(vw * 0.27), yy = flY - 36;
    const bob = (t & 16) ? -1 : 0;
    const strum = (t & 8) ? 1 : 0;
    ctx.fillStyle = P.dark;
    ctx.fillRect(yx - 14, yy - 7 + bob, 10, 12); ctx.fillRect(yx + 24, yy - 7 + bob, 10, 12);
    ctx.fillStyle = P.horn;
    ctx.fillRect(yx - 13, yy - 6 + bob, 4, 7); ctx.fillRect(yx - 10, yy - 1 + bob, 8, 5);
    ctx.fillRect(yx + 29, yy - 6 + bob, 4, 7); ctx.fillRect(yx + 22, yy - 1 + bob, 8, 5);
    ctx.fillStyle = P.hornSh;
    ctx.fillRect(yx - 10, yy + 2 + bob, 6, 2); ctx.fillRect(yx + 24, yy + 2 + bob, 6, 2);
    ctx.fillStyle = P.dark; ctx.fillRect(yx - 5, yy - 1 + bob, 30, 24);
    ctx.fillStyle = P.fur; ctx.fillRect(yx - 4, yy + bob, 28, 22);
    ctx.fillStyle = P.furMid; ctx.fillRect(yx - 2, yy + 1 + bob, 24, 9);
    if (is16) {
      ctx.fillStyle = P.furHi; ctx.fillRect(yx + 1, yy + 2 + bob, 18, 4);
      ctx.fillStyle = P.beam; ctx.fillRect(yx + 23, yy + 1 + bob, 1, 18); // CRT rim light!
    }
    ctx.fillStyle = P.dark; ctx.fillRect(yx + 1, yy + 9 + bob, 6, 4); ctx.fillRect(yx + 13, yy + 9 + bob, 6, 4);
    ctx.fillStyle = P.white; ctx.fillRect(yx + 2, yy + 11 + bob, 4, 2); ctx.fillRect(yx + 14, yy + 11 + bob, 4, 2);
    ctx.fillStyle = P.dark; ctx.fillRect(yx + 4, yy + 11 + bob, 2, 2); ctx.fillRect(yx + 16, yy + 11 + bob, 2, 2);
    ctx.fillStyle = P.furHi; ctx.fillRect(yx + 2, yy + 15 + bob, 16, 7);
    ctx.fillStyle = P.dark; ctx.fillRect(yx + 5, yy + 17 + bob, 3, 2); ctx.fillRect(yx + 12, yy + 17 + bob, 3, 2);
    ctx.fillStyle = P.dark; ctx.fillRect(yx - 8, yy + 22, 36, 20);
    ctx.fillStyle = P.shirt; ctx.fillRect(yx - 7, yy + 23, 34, 18);
    ctx.fillStyle = P.shirtDk; ctx.fillRect(yx - 7, yy + 27, 34, 2); ctx.fillRect(yx - 7, yy + 34, 34, 2);
    ctx.fillStyle = P.accent; ctx.fillRect(yx + 1, yy + 23, 2, 18); ctx.fillRect(yx + 15, yy + 23, 2, 18);
    ctx.strokeStyle = P.dark; ctx.lineWidth = 4;
    ctx.beginPath(); ctx.moveTo(yx - 12, yy + 39); ctx.lineTo(yx + 34, yy + 15 + bob); ctx.stroke();
    ctx.strokeStyle = P.white; ctx.lineWidth = 2;
    ctx.beginPath(); ctx.moveTo(yx - 12, yy + 39); ctx.lineTo(yx + 34, yy + 15 + bob); ctx.stroke();
    ctx.fillStyle = P.glow;
    ctx.beginPath();
    ctx.moveTo(yx - 14, yy + 31); ctx.lineTo(yx + 4, yy + 31); ctx.lineTo(yx - 2, yy + 43); ctx.lineTo(yx - 16, yy + 41);
    ctx.fill();
    ctx.fillStyle = P.white; ctx.fillRect(yx - 10, yy + 34, 8, 3);
    ctx.fillStyle = P.accent; ctx.fillRect(yx + 32, yy + 12 + bob, 5, 4);
    ctx.fillStyle = P.furHi; ctx.fillRect(yx + 3, yy + 30 + strum, 6, 5);
  } else if (style === "beam_descend") {
    // === PANEL 2: MEGA-CLEAN CORP & THE REBOOTER DESCEND! ===
    const shake = (t % 14 < 4) ? ((t & 1) ? 2 : -2) : 0;
    fillSky(artY, artH, P.dark, P.sky1, P.sky2);
    for (let i = 0; i < (is16 ? 9 : 7); i++) {
      const clX = ((i * 42 + (t >> 1)) % (vw + 70)) - 40;
      const clY = artY + 4 + (i % 3) * 9;
      ctx.fillStyle = P.dark; ctx.fillRect(clX, clY, 48, 12);
      ctx.fillStyle = P.sky1; ctx.fillRect(clX + 3, clY + 2, 42, 8);
      if (is16) { ctx.fillStyle = (i & 1) ? "rgba(240,72,160,0.35)" : "rgba(78,242,255,0.28)"; ctx.fillRect(clX + 6, clY + 8, 36, 3); }
    }
    const boltPhase = t % 42;
    if (boltPhase < 6) {
      if (boltPhase < 2) { ctx.fillStyle = "rgba(255,255,255,0.42)"; ctx.fillRect(0, artY, vw, artH); }
      const bx = (t % 84 < 42) ? Math.floor(vw * 0.22) : Math.floor(vw * 0.78);
      ctx.strokeStyle = P.white; ctx.lineWidth = is16 ? 2 : 1.5;
      ctx.beginPath();
      ctx.moveTo(bx, artY); ctx.lineTo(bx - 8, artY + 18); ctx.lineTo(bx + 4, artY + 34);
      ctx.lineTo(bx - 10, artY + 56); ctx.lineTo(bx + 2, artY + 76);
      ctx.stroke();
      ctx.strokeStyle = P.beam; ctx.lineWidth = 1;
      ctx.beginPath(); ctx.moveTo(bx + 4, artY + 34); ctx.lineTo(bx + 18, artY + 50); ctx.stroke();
    }
    const shipY = artY + Math.min(Math.floor(artH * 0.18), Math.floor(t * 0.9)) + shake;
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 46, shipY + 5, 92, 10);
    ctx.fillStyle = P.metal; ctx.fillRect(cx - 44, shipY + 6, 88, 8);
    ctx.fillStyle = P.beam; ctx.fillRect(cx - 42, shipY + 8, 14, 4); ctx.fillRect(cx + 28, shipY + 8, 14, 4);
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 26, shipY, 52, 20);
    ctx.fillStyle = P.glow; ctx.fillRect(cx - 22, shipY + 2, 44, 15);
    ctx.fillStyle = P.metal; ctx.fillRect(cx - 18, shipY + 4, 36, 11);
    ctx.fillStyle = (t & 4) ? P.white : P.beam; ctx.fillRect(cx - 10, shipY + 6, 20, 7);
    ctx.fillStyle = P.accent; ctx.fillRect(cx - 4, shipY + 17, 8, 4);
    const houseY = artY + artH - 24;
    const beamW = 12 + ((t & 4) ? 5 : 0);
    ctx.fillStyle = is16 ? "rgba(240, 72, 160, 0.28)" : P.glow;
    ctx.fillRect(cx - Math.floor(beamW * 1.7), shipY + 20, Math.floor(beamW * 3.4), houseY - shipY);
    ctx.fillStyle = is16 ? "rgba(78, 242, 255, 0.48)" : P.beam;
    ctx.fillRect(cx - Math.floor(beamW * 1.1), shipY + 20, Math.floor(beamW * 2.2), houseY - shipY);
    ctx.fillStyle = P.white;
    ctx.fillRect(cx - Math.floor(beamW * 0.4), shipY + 20, Math.floor(beamW * 0.8), houseY - shipY);
    if (is16) {
      // Rising energy rings inside tractor beam!
      for (let r = 0; r < 3; r++) {
        const ry = houseY - ((t * 2 + r * 22) % Math.max(20, houseY - shipY - 18));
        ctx.strokeStyle = "rgba(255, 255, 255, 0.72)"; ctx.lineWidth = 1;
        ctx.beginPath(); ctx.ellipse(cx, ry, beamW * 1.3, 3, 0, 0, Math.PI * 2); ctx.stroke();
      }
    }
    const span = Math.max(20, houseY - (shipY + 24));
    for (let k = 0; k < 4; k++) {
      const ly = houseY - ((t * 2 + k * Math.floor(span / 4)) % span);
      const lx = cx - 6 + Math.floor(Math.sin(t * 0.15 + k * 2) * 7);
      ctx.fillStyle = P.dark; ctx.fillRect(lx - 1, ly - 1, 7, 7);
      ctx.fillStyle = (k === 0) ? P.accent : ((k === 1) ? P.glow : P.beam);
      ctx.fillRect(lx, ly, 5, 5);
      ctx.fillStyle = P.white; ctx.fillRect(lx + 1, ly + 1, 2, 2);
    }
    ctx.fillStyle = P.dark; ctx.fillRect(0, houseY + 12, vw, 16);
    for (const tx of [Math.floor(vw * 0.12), Math.floor(vw * 0.24), Math.floor(vw * 0.78), Math.floor(vw * 0.89)]) {
      ctx.beginPath(); ctx.moveTo(tx, houseY - 8); ctx.lineTo(tx - 10, houseY + 12); ctx.lineTo(tx + 10, houseY + 12); ctx.fill();
    }
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 26, houseY - 2, 52, 18);
    ctx.fillStyle = P.wall; ctx.fillRect(cx - 24, houseY, 48, 16);
    ctx.fillStyle = P.shirt;
    ctx.beginPath(); ctx.moveTo(cx - 30, houseY); ctx.lineTo(cx, houseY - 14); ctx.lineTo(cx + 30, houseY); ctx.fill();
    ctx.fillStyle = P.shirtDk; ctx.fillRect(cx + 10, houseY - 13, 6, 8);
    ctx.fillStyle = P.accent; ctx.fillRect(cx - 14, houseY + 3, 9, 7); ctx.fillRect(cx + 6, houseY + 3, 9, 7);
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 3, houseY + 6, 6, 10);
  } else if (style === "hero_join") {
    // === GENERIC 8-BIT & 16-BIT PARTY RECRUITMENT CINEMA SCENE (Driven by @SceneArt) ===
    const cMain = isGb ? P.accent : ((sceneDef && sceneDef.accent) || P.beam);
    const cBg = isGb ? P.sky1 : ((sceneDef && sceneDef.bg) || P.sky1);
    fillSky(artY, artH, P.dark, cBg, P.sky1);
    for (let i = 0; i < (is16 ? 16 : 9); i++) {
      const lx = ((i * 29 + t * 5) % (vw + 60)) - 60;
      const ly = artY + 6 + ((i * 15) % Math.max(12, artH - 12));
      ctx.fillStyle = (i & 1) ? cMain : P.accent;
      ctx.fillRect(lx, ly, 20 + (i % 3) * 12, is16 ? 2 : 1);
    }
    if (is16) {
      const aura = ctx.createRadialGradient(cx, cy + 4, 8, cx, cy + 4, 56);
      aura.addColorStop(0, "rgba(255,255,255,0.26)"); aura.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = aura; ctx.fillRect(cx - 60, artY, 120, artH);
    }
    const sprName = sceneDef && sceneDef.sprite;
    const ovs = RETRO_GAME.spriteOverrides || {};
    const ov = sprName ? ((is16 ? ovs[sprName + "/16bit"] : null) || ovs[sprName]) : null;
    if (ov) {
      const bob = (t & 16) ? -1 : 0;
      const targetH = Math.min(artH - 22, compact ? 44 : 62);
      const sc = Math.max(1, targetH / ov.h);
      const dw = Math.ceil(ov.w * sc), dh = Math.ceil(ov.h * sc);
      rpgDrawScaledSprite(sprName, 1, 0, cx - Math.floor(dw / 2), cy - Math.floor(dh / 2) + 6 + bob, sc, { p0: ["#000","#fff","#f00","#0ff"], p1: ["#000","#fff","#f00","#0ff"] }, false, true, true);
    }
    const bannerTxt = (sceneDef && sceneDef.banner) || "NEW ALLY JOINS!";
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 64, artY + 4, 128, 13);
    ctx.strokeStyle = cMain; ctx.lineWidth = 1; ctx.strokeRect(cx - 63.5, artY + 4.5, 127, 12);
    ctx.fillStyle = P.accent; ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace"; ctx.textAlign = "center";
    ctx.fillText(bannerTxt.slice(0, compact ? 20 : 26), cx, artY + 13);
  } else if (style === "boss_intro") {
    // === GENERIC 8-BIT & 16-BIT BOSS ENCOUNTER CINEMA SCENE (Driven by @SceneArt) ===
    const shake = (t % 12 < 3) ? ((t & 1) ? 2 : -2) : 0;
    const cAcc = isGb ? P.accent : ((sceneDef && sceneDef.accent) || "#ff4d6d");
    const cBg = isGb ? P.sky1 : ((sceneDef && sceneDef.bg) || "#3a0e1a");
    fillSky(artY, artH, P.dark, cBg, P.sky2);
    for (let i = 0; i < (is16 ? 14 : 8); i++) {
      const rx = ((i * 31 + t * 4) % (vw + 40)) - 20;
      ctx.fillStyle = (i & 1) ? "rgba(255,70,110,0.22)" : "rgba(255,255,255,0.12)";
      ctx.fillRect(rx, artY, is16 ? 3 : 1, artH);
    }
    const bossSpr = sceneDef && sceneDef.sprite;
    const ovs = RETRO_GAME.spriteOverrides || {};
    const ov = bossSpr ? ((is16 ? ovs[bossSpr + "/battle16"] : null) || (is16 ? ovs[bossSpr + "/16bit"] : null) || ovs[bossSpr]) : null;
    if (is16) {
      const bg = ctx.createRadialGradient(cx, cy + 4, 6, cx, cy + 4, 58);
      bg.addColorStop(0, "rgba(255,77,109,0.36)");
      bg.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = bg; ctx.fillRect(cx - 64, artY, 128, artH);
    }
    if (ov) {
      const targetH = Math.min(artH - 22, compact ? 48 : 68);
      const sc = Math.max(1, targetH / ov.h);
      const dw = Math.ceil(ov.w * sc), dh = Math.ceil(ov.h * sc);
      rpgDrawScaledSprite(bossSpr, 1, 1, cx - Math.floor(dw / 2) + shake, cy - Math.floor(dh / 2) + 6, sc, { p0: ["#000","#fff","#f00","#0ff"], p1: ["#000","#fff","#f00","#0ff"] }, false, true, true);
    }
    const bannerTxt = (sceneDef && sceneDef.banner) || "BOSS APPROACHING!";
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 68, artY + 4, 136, 13);
    ctx.strokeStyle = cAcc; ctx.lineWidth = 1; ctx.strokeRect(cx - 67.5, artY + 4.5, 135, 12);
    ctx.fillStyle = (t & 8) ? "#ffcd75" : cAcc;
    ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
    ctx.textAlign = "center";
    ctx.fillText(bannerTxt.slice(0, compact ? 20 : 26), cx, artY + 13);
  } else if (style === "crystal_ball") {
    // === GENERIC FORTUNE SCENE: a teller behind a glowing crystal ball (Driven by @SceneArt) ===
    const cMain = isGb ? P.accent : ((sceneDef && sceneDef.accent) || P.glow);
    const cBg = isGb ? P.sky1 : ((sceneDef && sceneDef.bg) || P.sky1);
    fillSky(artY, artH, P.dark, isGb ? P.dark : cBg, P.dark);
    for (let i = 0; i < 18; i++) {
      if (((t >> 3) + i * 5) % 9 < 5) continue;
      ctx.fillStyle = (i & 1) ? cMain : P.accent;
      ctx.fillRect((i * 47 + 11) % vw, artY + 20 + ((i * 23) % Math.max(12, artH - 44)), 1, 1);
    }
    const tableY = artY + artH - (compact ? 12 : 18);
    const ballR = compact ? 11 : 17, ballY = tableY - ballR + 2;
    const halo = ballR + 5 + Math.round(Math.sin(t * 0.09) * 3);
    const disc = (r, fill) => { ctx.fillStyle = fill; ctx.beginPath(); ctx.arc(cx, ballY, r, 0, Math.PI * 2); ctx.fill(); };
    const ovs = RETRO_GAME.spriteOverrides || {};
    const sprName = sceneDef && sceneDef.sprite;
    const ov = sprName ? ((is16 ? ovs[sprName + "/16bit"] : null) || ovs[sprName]) : null;
    if (ov) {
      const sc = Math.max(1, Math.min(compact ? 2 : 4, (ballY - ballR - artY - 14) / ov.h));
      const dw = Math.ceil(ov.w * sc), dh = Math.ceil(ov.h * sc);
      const sway = Math.round(Math.sin(t * 0.06) * 2);
      rpgDrawScaledSprite(sprName, 1, 0, cx - Math.floor(dw / 2) + sway, ballY - ballR - dh + 5, sc, { p0: ["#000","#fff","#f00","#0ff"], p1: ["#000","#fff","#f00","#0ff"] }, false, true, true);
    }
    ctx.globalAlpha = 0.35; disc(halo, cMain); ctx.globalAlpha = 1;
    ctx.fillStyle = P.dark; ctx.fillRect(0, tableY, vw, artY + artH - tableY);
    ctx.fillStyle = cMain; ctx.fillRect(0, tableY, vw, 2);
    for (let x = 4; x < vw; x += 12) ctx.fillRect(x, tableY + 5, 5, 2);
    ctx.fillStyle = P.metal; ctx.fillRect(cx - ballR, tableY - 1, ballR * 2, 4);
    disc(ballR, P.dark); disc(ballR - 1, cBg);
    for (let i = 0; i < 14; i++) {
      const a = t * 0.05 + i * 0.45, r = (ballR - 4) * (i / 14);
      ctx.fillStyle = (i % 3 === 0) ? P.white : ((i & 1) ? cMain : P.beam);
      ctx.fillRect(Math.round(cx + Math.cos(a) * r) - 1, Math.round(ballY + Math.sin(a) * r * 0.8) - 1, 2, 2);
    }
    ctx.fillStyle = P.white; ctx.fillRect(cx - Math.floor(ballR * 0.5), ballY - Math.floor(ballR * 0.6), 3, 2);
    // Curtains swing open from the middle
    const edge = compact ? 16 : 26;
    const curtain = Math.max(edge, Math.floor(cx - t * 5));
    for (const side of [0, 1]) {
      for (let x = 0; x < curtain; x += 4) {
        ctx.fillStyle = ((x >> 2) & 1) ? P.shirtDk : P.shirt;
        ctx.fillRect(side ? vw - x - 4 : x, artY, 4, artH - ((x >> 2) % 3));
      }
      ctx.fillStyle = P.accent; ctx.fillRect(side ? vw - curtain - 1 : curtain, artY, 1, artH);
    }
    const bannerTxt = sceneDef && sceneDef.banner;
    if (bannerTxt) {
      ctx.fillStyle = P.dark; ctx.fillRect(cx - 64, artY + 3, 128, 13);
      ctx.strokeStyle = cMain; ctx.lineWidth = 1; ctx.strokeRect(cx - 63.5, artY + 3.5, 127, 12);
      ctx.fillStyle = P.accent; ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace"; ctx.textAlign = "center";
      ctx.fillText(bannerTxt.slice(0, compact ? 20 : 26), cx, artY + 12);
    }
  } else {
    // === PANEL 3: CLASSIC NINJA GAIDEN DRAMATIC YAK BOY CLOSE-UP ===
    fillSky(artY, artH, P.dark, P.sky0, P.sky1);
    if ((t % 36) < 3) { ctx.fillStyle = "rgba(78, 242, 255, 0.25)"; ctx.fillRect(0, artY, vw, artH); }
    for (let i = 0; i < (is16 ? 18 : 12); i++) {
      const lx = ((i * 33 + t * 6) % (vw + 50)) - 50;
      const ly = artY + 4 + ((i * 17) % Math.max(12, artH - 8));
      ctx.fillStyle = (i & 1) ? P.beam : P.glow;
      ctx.fillRect(lx, ly, 24 + (i % 3) * 10, (i % 3 === 0) ? 2 : 1);
    }
    const hy = cy - 22;
    ctx.fillStyle = P.dark;
    ctx.fillRect(cx - 64, hy - 14, 24, 28); ctx.fillRect(cx + 40, hy - 14, 24, 28);
    ctx.fillStyle = P.horn;
    ctx.fillRect(cx - 60, hy - 12, 12, 18); ctx.fillRect(cx - 50, hy + 2, 22, 12);
    ctx.fillRect(cx + 48, hy - 12, 12, 18); ctx.fillRect(cx + 28, hy + 2, 22, 12);
    ctx.fillStyle = P.hornSh;
    ctx.fillRect(cx - 50, hy + 9, 20, 4); ctx.fillRect(cx + 30, hy + 9, 20, 4);
    if (is16) {
      ctx.fillStyle = P.white;
      ctx.fillRect(cx - 58, hy - 10, 3, 12); ctx.fillRect(cx + 55, hy - 10, 3, 12);
    }
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 38, hy - 10, 76, 52);
    ctx.fillStyle = P.fur; ctx.fillRect(cx - 35, hy - 8, 70, 48);
    ctx.fillStyle = P.furMid; ctx.fillRect(cx - 32, hy - 6, 42, 36);
    if (is16) {
      ctx.fillStyle = P.furHi; ctx.fillRect(cx - 28, hy - 5, 32, 10);
      ctx.fillStyle = P.beam; ctx.fillRect(cx - 35, hy - 6, 2, 42);
      ctx.fillStyle = P.glow; ctx.fillRect(cx + 33, hy - 6, 2, 42);
    }
    for (let h = 0; h < 5; h++) {
      const sway = Math.floor(Math.sin(t * 0.25 + h) * 2);
      ctx.fillStyle = (h < 3) ? P.furHi : P.fur;
      ctx.fillRect(cx - 24 + h * 10 + sway, hy - 4, 7, 11);
    }
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 27, hy + 11, 21, 9); ctx.fillRect(cx + 6, hy + 11, 21, 9);
    ctx.fillStyle = P.fur; ctx.fillRect(cx - 27, hy + 10, 12, 3); ctx.fillRect(cx + 15, hy + 10, 12, 3);
    ctx.fillStyle = P.white; ctx.fillRect(cx - 22, hy + 14, 12, 4); ctx.fillRect(cx + 10, hy + 14, 12, 4);
    ctx.fillStyle = P.glow; ctx.fillRect(cx - 17, hy + 14, 5, 4); ctx.fillRect(cx + 13, hy + 14, 5, 4);
    ctx.fillStyle = P.white; ctx.fillRect(cx - 16, hy + 15, 2, 2); ctx.fillRect(cx + 14, hy + 15, 2, 2);
    if ((t % 30) < 8) {
      ctx.fillStyle = P.white;
      ctx.fillRect(cx - 15, hy + 11, 1, 9); ctx.fillRect(cx - 19, hy + 15, 9, 1);
    }
    ctx.fillStyle = P.furHi; ctx.fillRect(cx - 20, hy + 24, 40, 15);
    ctx.fillStyle = P.furMid; ctx.fillRect(cx - 20, hy + 34, 40, 5);
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 11, hy + 28, 6, 4); ctx.fillRect(cx + 5, hy + 28, 6, 4);
    const puff = (t >> 1) % 14;
    ctx.fillStyle = is16 ? "rgba(255,255,255,0.75)" : P.white;
    ctx.fillRect(cx - 14 - puff, hy + 31 + Math.floor(puff * 0.3), 4, 3);
    ctx.fillRect(cx + 10 + puff, hy + 31 + Math.floor(puff * 0.3), 4, 3);
    ctx.fillStyle = P.shirt; ctx.fillRect(cx - 46, hy + 40, 92, 20);
    ctx.fillStyle = P.shirtDk; ctx.fillRect(cx - 46, hy + 46, 92, 3);
    ctx.fillStyle = P.accent; ctx.fillRect(cx - 24, hy + 40, 3, 20); ctx.fillRect(cx + 21, hy + 40, 3, 20);
  }

  if (t < 7) {
    ctx.fillStyle = "rgba(255, 255, 255, " + ((7 - t) / 9).toFixed(2) + ")";
    ctx.fillRect(0, artY, vw, artH);
  }
  ctx.restore();
  return P;
}

function rpgRenderAdventure(cols, vw, vh) {
  const av = rpg.adventure;
  if (!av) return;
  const adv = av.data;
  const compact = vw < 210;
  const t = av.tick;
  const cx = Math.floor(vw / 2);

  if (av.phase === "dream") {
    const g = ctx.createLinearGradient(0, 0, 0, vh);
    g.addColorStop(0, "#1a0844"); g.addColorStop(0.5, "#3a1478"); g.addColorStop(1, "#12062a");
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, vw, vh);
    for (let y = 0; y < vh; y += 6) {
      const wave = Math.sin(t * 0.16 + y * 0.12) * 10;
      ctx.fillStyle = (y & 8) ? "rgba(78, 242, 255, 0.14)" : "rgba(240, 72, 160, 0.14)";
      ctx.fillRect(wave, y, vw, 3);
    }
    ctx.font = compact ? "bold 8px monospace" : "bold 11px monospace";
    ctx.textAlign = "center";
    const wobY = Math.floor(Math.sin(t * 0.22) * 3);
    ctx.fillStyle = "#4ef2ff";
    ctx.fillText("~ WOO-OO-OO-OO-OO! ~", cx + Math.floor(Math.cos(t * 0.18) * 3), (compact ? 22 : 30) + wobY);
    const hy = Math.floor(vh * 0.42);
    for (const side of [-1, 1]) {
      const hx = cx + side * (compact ? 28 : 42);
      const handWave = Math.floor(Math.sin(t * 0.35 + side) * 5);
      ctx.fillStyle = "#090616"; ctx.fillRect(hx - 10, hy - 10, 20, 20);
      ctx.fillStyle = side < 0 ? "#864e2e" : "#4ef2ff"; ctx.fillRect(hx - 8, hy - 8, 16, 16);
      if (side < 0) { ctx.fillStyle = "#fff6dc"; ctx.fillRect(hx - 13, hy - 11, 5, 6); ctx.fillRect(hx + 8, hy - 11, 5, 6); }
      ctx.fillStyle = "#ffcd75";
      ctx.fillRect(hx - 16, hy - 4 + handWave, 5, 7);
      ctx.fillRect(hx + 11, hy - 4 - handWave, 5, 7);
    }
    const bx = 8, by = vh - (compact ? 58 : 74), bw = vw - 16, bh = compact ? 50 : 64;
    rpgDrawBox(bx, by, bw, bh, "#4ef2ff");
    ctx.fillStyle = "#ffe46b";
    ctx.font = compact ? "6px monospace" : "8px monospace";
    ctx.textAlign = "left";
    const maxC = compact ? 25 : 32;
    const lines = rpgWrapText(adv.introNote, maxC).slice(0, 4);
    lines.forEach((ln, i) => ctx.fillText(ln, bx + 7, by + (compact ? 11 : 14) + i * (compact ? 9 : 12)));
    if ((t & 16)) {
      ctx.fillStyle = "#4ae396"; ctx.textAlign = "right";
      ctx.fillText("[A] BOOT PC >", bx + bw - 6, by + bh - 6);
    }
    return;
  }

  if (av.phase === "pc_boot") {
    ctx.fillStyle = "#121622";
    ctx.fillRect(0, 0, vw, vh);
    const mw = vw - 16, mh = Math.floor(vh * 0.64);
    ctx.fillStyle = "#d8d0be"; ctx.fillRect(8, 6, mw, mh);
    ctx.fillStyle = "#a69e8c"; ctx.fillRect(10, 8, mw - 4, mh - 4);
    ctx.fillStyle = "#080c10"; ctx.fillRect(14, 12, mw - 12, mh - 12);
    ctx.font = compact ? "6px monospace" : "7px monospace";
    ctx.textAlign = "left";
    const dosLines = [
      "486DX2-66MHz  RAM: 8192KB OK",
      "MS-DOS 6.22  (C)1994",
      "C:\\> DIR A:\\*.*",
      "  " + adv.filename + "    4,096 BYTES",
      "A:\\> QBASIC /RUN " + adv.filename,
      "LOADING DISK A: ...",
    ];
    const shown = Math.min(dosLines.length, Math.floor(t / 15) + 1);
    for (let i = 0; i < shown; i++) {
      ctx.fillStyle = i >= 4 ? "#4ae396" : "#d8e6f2";
      ctx.fillText(dosLines[i], 18, 22 + i * (compact ? 9 : 11));
    }
    const ty = mh + 10, th = vh - ty - 6;
    ctx.fillStyle = "#cfc7b4"; ctx.fillRect(12, ty, vw - 24, th);
    ctx.fillStyle = "#8a8272"; ctx.fillRect(cx - 34, ty + 8, 68, 8);
    ctx.fillStyle = "#0a0c10"; ctx.fillRect(cx - 30, ty + 10, 60, 4);
    ctx.fillStyle = (t & 4) ? "#4ae396" : "#1c4a28";
    ctx.fillRect(cx + 38, ty + 10, 5, 4);
    const slide = Math.min(1, t / 32);
    const fy = ty + 28 - Math.floor(slide * 18);
    if (slide < 0.96) {
      ctx.fillStyle = "#2255cc"; ctx.fillRect(cx - 18, fy, 36, Math.max(4, Math.floor(24 * (1 - slide * 0.65))));
      ctx.fillStyle = "#e8eef8"; ctx.fillRect(cx - 10, fy, 20, Math.max(2, Math.floor(8 * (1 - slide * 0.65))));
    }
    ctx.fillStyle = "#73eff7"; ctx.textAlign = "center";
    ctx.fillText("INSERTING " + adv.filename + "...", cx, vh - 8);
    return;
  }

  if (av.phase === "qbasic") {
    ctx.fillStyle = "#0000aa";
    ctx.fillRect(0, 0, vw, vh);
    ctx.fillStyle = "#c0c0c0";
    ctx.fillRect(0, 0, vw, compact ? 10 : 12);
    ctx.fillStyle = "#000000";
    ctx.font = compact ? "6px monospace" : "7px monospace";
    ctx.textAlign = "left";
    ctx.fillText(compact ? " File Edit View Run" : " File  Edit  View  Search  Run  Debug", 4, compact ? 8 : 9);
    ctx.strokeStyle = "#ffffff"; ctx.lineWidth = 1;
    ctx.strokeRect(4.5, (compact ? 14 : 16) + 0.5, vw - 9, vh - (compact ? 28 : 34));
    ctx.fillStyle = "#c0c0c0";
    ctx.fillRect(cx - 38, compact ? 11 : 13, 76, compact ? 8 : 10);
    ctx.fillStyle = "#0000aa"; ctx.textAlign = "center";
    ctx.fillText(adv.filename, cx, compact ? 17 : 20);
    ctx.textAlign = "left";
    const codeLines = adv.code && adv.code.length ? adv.code : [
      "10 CLS : SCREEN 12",
      "20 PRINT \"" + adv.title.slice(0, 22) + "\"",
      "30 INPUT \"CHOICE (1-4)? \", C$",
      "40 IF C$ = \"2\" THEN GOTO WIN",
      "50 PRINT \"YOU DIED!\" : END",
    ];
    const visLines = Math.min(codeLines.length, Math.floor(t / 10) + 1);
    for (let i = 0; i < visLines; i++) {
      ctx.fillStyle = i === 0 ? "#55ffff" : (i === visLines - 1 ? "#ffff55" : "#ffffff");
      ctx.fillText(codeLines[i].slice(0, compact ? 25 : 36), 9, (compact ? 28 : 34) + i * (compact ? 10 : 13));
    }
    ctx.fillStyle = "#00aaaa";
    ctx.fillRect(0, vh - (compact ? 11 : 13), vw, compact ? 11 : 13);
    ctx.fillStyle = "#ffffff";
    ctx.fillText(compact ? " F5=RUN  [A] START!" : " <F5=Run>  STARTING QBASIC... [A] PLAY", 4, vh - 3);
    return;
  }

  ctx.fillStyle = "#000000";
  ctx.fillRect(0, 0, vw, vh);
  ctx.fillStyle = "#00aaaa";
  ctx.fillRect(0, 0, vw, compact ? 11 : 14);
  ctx.fillStyle = "#ffffff";
  ctx.font = compact ? "bold 6px monospace" : "bold 7px monospace";
  ctx.textAlign = "left";
  ctx.fillText(" " + adv.filename + " — STAGE " + (av.sceneIdx + 1) + "/" + adv.scenes.length, 2, compact ? 8 : 10);

  const maxC = compact ? 26 : 36;
  const lh = compact ? 9 : 11;

  if (av.phase === "play") {
    const sc = adv.scenes[av.sceneIdx];
    ctx.font = compact ? "6px monospace" : "7px monospace";
    ctx.fillStyle = "#ffff55";
    const pLines = rpgWrapText(sc.prompt, maxC).slice(0, 4);
    pLines.forEach((ln, i) => ctx.fillText(ln, 6, (compact ? 22 : 27) + i * lh));

    const optY = (compact ? 22 : 27) + pLines.length * lh + (compact ? 6 : 10);
    sc.choices.forEach((ch, idx) => {
      const sel = idx === av.cursor;
      const y = optY + idx * (compact ? 14 : 18);
      if (sel) {
        ctx.fillStyle = "#0000aa";
        ctx.fillRect(4, y - (compact ? 7 : 9), vw - 8, compact ? 11 : 14);
      }
      ctx.fillStyle = sel ? "#55ffff" : "#d0d8e8";
      ctx.fillText((sel ? "> " : "  ") + ch.label.slice(0, maxC - 2), 6, y);
    });
    ctx.fillStyle = "#55ff55";
    ctx.fillText(av.isReplay ? "INPUT (1-4)? _ [A]OK [B]EXIT" : "INPUT (1-4)? _ [▲/▼ + A]", 6, vh - 6);
  } else if (av.phase === "result") {
    ctx.font = compact ? "bold 8px monospace" : "bold 10px monospace";
    ctx.textAlign = "center";
    ctx.fillStyle = av.lastWin ? "#55ff55" : "#ff5555";
    ctx.fillText(av.lastWin ? "*** NICE CHOICE! ***" : "*** GAME OVER! ***", cx, compact ? 32 : 42);
    ctx.font = compact ? "6px monospace" : "8px monospace";
    ctx.textAlign = "left";
    ctx.fillStyle = "#ffffff";
    const rLines = rpgWrapText(av.lastMsg, compact ? 25 : 33).slice(0, 6);
    rLines.forEach((ln, i) => ctx.fillText(ln, 8, (compact ? 48 : 62) + i * (compact ? 10 : 13)));
    if (av.lastThought && t > 6) rpgDrawThoughtBubble(av.lastThought, t - 6, cols, vw, vh, compact);
    if ((t & 16)) {
      ctx.fillStyle = av.lastWin ? "#55ffff" : "#ffff55";
      ctx.textAlign = "center";
      ctx.fillText(av.lastWin ? "[A] CONTINUE >" : "[A] RETRY FROM STAGE 1 >", cx, vh - 10);
    }
  } else if (av.phase === "victory") {
    ctx.font = compact ? "bold 8px monospace" : "bold 10px monospace";
    ctx.textAlign = "center";
    ctx.fillStyle = "#ffff55";
    ctx.fillText("*** LEGEND RESTORED! ***", cx, compact ? 30 : 40);
    ctx.font = compact ? "6px monospace" : "8px monospace";
    ctx.fillStyle = "#55ff55";
    const vLines = rpgWrapText(adv.victoryText, compact ? 25 : 33).slice(0, 5);
    ctx.textAlign = "left";
    vLines.forEach((ln, i) => ctx.fillText(ln, 8, (compact ? 48 : 64) + i * (compact ? 10 : 13)));
    if ((t & 16)) {
      ctx.fillStyle = "#55ffff"; ctx.textAlign = "center";
      ctx.fillText("[A] " + adv.exitText + " >", cx, vh - 10);
    }
  }
}

function rpgRenderCutscene(cols, vw, vh) {
  const cs = rpg.cutscene;
  const panel = cs.data.panels[cs.panelIdx];
  const compact = vw < 210;
  const t = cs.tick;

  // Classic Ninja Gaiden black cinema letterbox frame
  ctx.fillStyle = "#04050a";
  ctx.fillRect(0, 0, vw, vh);
  const topBar = compact ? 14 : 22;
  const botBar = compact ? 42 : 54;
  const artY = topBar;
  const artH = vh - topBar - botBar;
  const P = rpgDrawCinemaArt(panel.art, artY, artH, vw, t, compact);

  // Cinema letterbox trim + Advance hint
  ctx.fillStyle = P.beam;
  ctx.fillRect(0, artY, vw, 1);
  ctx.fillRect(0, artY + artH, vw, 1);
  ctx.font = compact ? "6px monospace" : "7px monospace";
  ctx.fillStyle = "#8ea0c4";
  ctx.textAlign = "left";
  ctx.fillText("SCENE " + (cs.panelIdx + 1) + "/" + cs.data.panels.length, 6, topBar - 5);
  ctx.textAlign = "right";
  ctx.fillText(compact ? "[A/ST] NEXT" : "[A / START] NEXT", vw - 6, topBar - 5);

  // Ninja Gaiden Bottom Letterbox Narration
  const full = panel.lines[cs.lineIdx] || "";
  const vis = full.slice(0, cs.charIdx);
  const maxChars = compact ? Math.max(24, Math.floor((vw - 14) / 4.2)) : Math.max(30, Math.floor((vw - 24) / 5.4));
  const wrapped = rpgWrapText(vis, maxChars).slice(0, 3);
  ctx.fillStyle = "#edf2ff";
  ctx.font = compact ? "6px monospace" : "8px monospace";
  ctx.textAlign = "left";
  const lh = compact ? 9 : 12;
  wrapped.forEach((ln, i) => ctx.fillText(ln, 8, artY + artH + (compact ? 12 : 16) + i * lh));
  if (cs.charIdx >= full.length && (state.frame & 16)) {
    ctx.fillStyle = "#ffcd75";
    ctx.textAlign = "right";
    ctx.fillText("v", vw - 8, vh - 6);
  }
}
