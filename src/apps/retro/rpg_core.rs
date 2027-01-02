//! Shared C for declarative RPGs on the consoles with room for the full rule set.
//!
//! [`emit_tables`] writes every `@Party`, `@Job`, `@Skill`, `@Item`, `@Enemy`, `@Encounter`,
//! `@Shop`, and `@Dialog` into C tables, and [`core_c`] returns the engine that plays them:
//! dialogs, story flags, warps, random encounters, ATB battles with guards, the party menu,
//! gear, and shops. A backend supplies drawing and input through the `RPG_*` macros listed at
//! [`core_c`].

use crate::apps::retro::nes_assets::{NesCompiledGame, BEHAV_TOPDOWN_PLAYER};
use crate::apps::retro::picture;
use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::rpg::{emit_words, RpgSkill};
use crate::apps::retro::screen::speaker;
use std::collections::BTreeMap;
use std::fmt::Write as _;

const NONE_U8: usize = 255;
const SKILL_SLOTS: usize = 4;
const FOE_SLOTS: usize = 4;
const SHOP_SLOTS: usize = 12;
/// One switched ROM bank of dialog text, and the part of it lines may use: NES banks end in a
/// reset stub.
pub const TEXT_BANK: usize = 0x4000;
pub const TEXT_BANK_USED: usize = 0x3FF0;

/// Console fonts hold ASCII 0x20..=0x5F, so text is upper-cased and anything else is blanked.
fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch.to_ascii_uppercase() {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            // A `?` after another `?` could start a C trigraph.
            '?' if out.ends_with('?') => out.push_str("\\?"),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201c}' | '\u{201d}' => out.push_str("\\\""),
            '\u{2013}' | '\u{2014}' => out.push('-'),
            c if (' '..='_').contains(&c) => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

fn skill_kind(s: &RpgSkill) -> u8 {
    match s.kind.as_str() {
        "magic" | "aoe_magic" => 1,
        "heal" => 2,
        "revive" => 3,
        "buff_haste" => 4,
        "debuff_slow" => 5,
        "steal" => 6,
        "drain" => 7,
        _ => 0,
    }
}

/// 0 one enemy, 1 all enemies, 2 one ally, 3 all allies, 4 the user.
fn skill_target(s: &RpgSkill) -> u8 {
    if s.kind.starts_with("aoe_") {
        return 1;
    }
    match s.target.as_str() {
        "all_enemies" => 1,
        "ally" => 2,
        "all_allies" => 3,
        "self" => 4,
        _ => 0,
    }
}

fn item_kind(kind: &str) -> u8 {
    match kind {
        "heal_hp" => 0,
        "heal_mp" => 1,
        "revive" => 2,
        "camp" => 3,
        "weapon" => 5,
        "armor" => 6,
        "accessory" => 7,
        _ => 4,
    }
}

/// A save only loads into a game whose rooms, party, jobs, items, and flags are the same, because
/// it stores them by number.
fn save_id(game: &NesCompiledGame) -> u16 {
    let Some(ref rpg) = game.rpg else { return 0 };
    let ids = game.rooms.iter().map(|r| r.name.as_str())
        .chain(rpg.party.iter().map(|p| p.id.as_str()))
        .chain(rpg.jobs.iter().map(|j| j.id.as_str()))
        .chain(rpg.items.iter().map(|i| i.id.as_str()))
        .chain(rpg.dialogs.values().flat_map(|d| [d.id.as_str(), d.set_flag.as_deref().unwrap_or("")]))
        .chain(rpg.encounters.values().flat_map(|e| [e.id.as_str(), e.victory_flag.as_deref().unwrap_or("")]))
        .chain(rpg.adventures.keys().map(String::as_str));
    let mut hash = 0x811C_9DC5u32;
    for b in ids.flat_map(|id| id.bytes().chain([0])) {
        hash = (hash ^ b as u32).wrapping_mul(0x0100_0193);
    }
    // Blank memory is all zeros or all ones, so neither may be an id.
    ((hash >> 16 ^ hash) as u16).clamp(1, 0xFFFE)
}

fn index<'a>(ids: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, usize> {
    ids.enumerate().map(|(i, id)| (id, i)).collect()
}

/// Emit all RPG tables for [`core_c`].
pub fn emit_tables(out: &mut String, game: &NesCompiledGame, chipset: Chipset) {
    emit(out, game, chipset, None, false);
}

/// Like [`emit_tables`], but dialog text goes to `far` as NUL-terminated ASCII instead of the
/// C header, for consoles that keep it in a switched ROM bank. The header gets `RPG_LINE_AT[]`
/// (offsets into `far`) and `RPG_LINE_SIZE`, and the backend defines `RPG_LINE(n)`.
///
/// With `banked`, no line crosses a [`TEXT_BANK`].
pub fn emit_tables_far(
    out: &mut String,
    game: &NesCompiledGame,
    chipset: Chipset,
    far: &mut Vec<u8>,
    banked: bool,
) {
    emit(out, game, chipset, Some(far), banked);
}

/// Split `line` into pieces that each word-wrap into `rows` rows of `cols` characters, after a
/// sentence where one ends far enough along.
fn pages(line: &str, cols: usize, rows: usize) -> Vec<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let mut out = Vec::new();
    let mut from = 0;
    while from < words.len() {
        let (mut col, mut row, mut to) = (0, 0, from);
        while to < words.len() {
            // An escaped quote or backslash is one character on screen.
            let len = words[to].replace("\\\\", "x").replace('\\', "").len();
            if col > 0 && col + 1 + len > cols {
                if row + 1 == rows {
                    break;
                }
                row += 1;
                col = 0;
            }
            col += len + usize::from(col > 0);
            to += 1;
        }
        if to < words.len() {
            let sentence = |i: &usize| words[*i - 1].ends_with(['.', '!', '?']);
            to = (from + (to - from) / 2..=to).rev().filter(|&i| i > from).find(sentence).unwrap_or(to);
        }
        out.push(words[from..to].join(" "));
        from = to;
    }
    out
}

/// [`pages`], with whoever speaks the line named again on each one.
fn said(line: &str, cols: usize, rows: usize) -> Vec<String> {
    match speaker(line) {
        Some((name, rest)) => pages(rest, cols, rows).iter().map(|p| format!("{name}: {p}")).collect(),
        None => pages(line, cols, rows),
    }
}

fn emit(out: &mut String, game: &NesCompiledGame, chipset: Chipset, far: Option<&mut Vec<u8>>, banked: bool) {
    let Some(ref rpg) = game.rpg else {
        out.push_str("#define RETRO_HAS_RPG 0\n\n");
        return;
    };
    out.push_str("/* --- RPG tables (see src/apps/retro/rpg_core.rs) --- */\n#define RETRO_HAS_RPG 1\n");
    // `check` has been over the look already.
    let look = game.looks.or_plain(chipset).expect("a checked look");
    let layout = game.screens.on(chipset, &look);
    out.push_str(&layout.defines());

    let skills: Vec<&RpgSkill> = rpg.skills.values().collect();
    let skill_ix = index(skills.iter().map(|s| s.id.as_str()));
    let job_ix = index(rpg.jobs.iter().map(|j| j.id.as_str()));
    let party_ix = index(rpg.party.iter().map(|p| p.id.as_str()));
    let item_ix = index(rpg.items.iter().map(|i| i.id.as_str()));
    let enemy_ix = index(rpg.enemies.keys().map(String::as_str));
    let enc_ix = index(rpg.encounters.keys().map(String::as_str));
    let dlg_ix = index(rpg.dialogs.keys().map(String::as_str));
    let shop_ix = index(rpg.shops.keys().map(String::as_str));
    let room_ix = index(game.rooms.iter().map(|r| r.name.as_str()));
    let music_ix = index(game.music.iter().map(|m| m.name.as_str()));

    let mut flags: BTreeMap<String, usize> = BTreeMap::new();
    let mut flag = |name: &Option<String>| -> i32 {
        name.as_ref().map_or(-1, |n| {
            let next = flags.len();
            *flags.entry(n.clone()).or_insert(next) as i32
        })
    };
    let find = |ix: &BTreeMap<&str, usize>, id: &Option<String>| -> i32 {
        id.as_deref().and_then(|id| ix.get(id)).map_or(-1, |&i| i as i32)
    };
    let skill_list = |ids: &[String]| -> String {
        let mut s = String::new();
        for k in 0..SKILL_SLOTS {
            let v = ids.get(k).and_then(|id| skill_ix.get(id.as_str())).copied().unwrap_or(NONE_U8);
            let _ = write!(s, "{}{v}", if k == 0 { "" } else { "," });
        }
        s
    };
    let sprite = |name: &str| -> (u8, u8, u8) {
        (
            game.sprite_tile_map.get(name).map_or(1, |t| t.0),
            game.sprite_16x16_map.contains(name) as u8,
            game.sprite_tile_map.get(name).map_or(0, |t| t.1),
        )
    };

    // Every table gets a spare entry, so an RPG without (say) shops still compiles.
    let _ = writeln!(out, "typedef struct {{ const char *name; uint8_t mp; uint8_t power; uint8_t kind; uint8_t target; uint8_t jp; }} RpgSkillDef;");
    let _ = writeln!(out, "static const RpgSkillDef RPG_SKILLS[{}] = {{", skills.len() + 1);
    for s in &skills {
        let _ = writeln!(
            out,
            "    {{ \"{}\", {}, {}, {}, {}, {} }},",
            text(&s.name), s.mp.clamp(0, 255), s.power.clamp(0, 255), skill_kind(s), skill_target(s), s.jp_cost.clamp(0, 250)
        );
    }
    out.push_str("    { \"\", 0, 0, 0, 0, 0 }\n};\n");

    let _ = writeln!(out, "#define RPG_JOB_N {}", rpg.jobs.len().max(1));
    let _ = writeln!(out, "typedef struct {{ const char *name; const char *cmd; int8_t st[5]; uint8_t open; uint8_t skills[{SKILL_SLOTS}]; }} RpgJobDef;");
    let _ = writeln!(out, "static const RpgJobDef RPG_JOBS[{}] = {{", rpg.jobs.len() + 1);
    for j in &rpg.jobs {
        let _ = writeln!(
            out,
            "    {{ \"{}\", \"{}\", {{ {}, {}, {}, {}, {} }}, {}, {{ {} }} }},",
            text(&j.name), text(&j.command), j.hp, j.mp, j.atk, j.def, j.spd, j.unlocked as u8, skill_list(&j.skills)
        );
    }
    let _ = writeln!(out, "    {{ \"BASE\", \"SKILL\", {{ 0, 0, 0, 0, 0 }}, 1, {{ {} }} }}\n}};", skill_list(&[]));

    emit_words(out, rpg, text);
    let _ = writeln!(out, "#define RPG_SAVE_ID 0x{:04X}", save_id(game));
    let _ = writeln!(out, "#define RPG_PARTY_N {}", rpg.party.len().max(1));
    out.push_str("typedef struct { const char *name; int16_t st[5]; uint8_t level; uint8_t on; uint8_t job; uint8_t sub; uint8_t tile; uint8_t is16; uint8_t pal; const char *hits; } RpgHeroDef;\n");
    let _ = writeln!(out, "static const RpgHeroDef RPG_PARTY[{}] = {{", rpg.party.len() + 1);
    for m in &rpg.party {
        let (tile, is16, pal) = sprite(&m.sprite);
        let job = job_ix.get(m.job.as_str()).copied().unwrap_or(0);
        let sub = m.sub_job.as_deref().and_then(|j| job_ix.get(j)).copied().unwrap_or(NONE_U8);
        let _ = writeln!(
            out,
            "    {{ \"{}\", {{ {}, {}, {}, {}, {} }}, {}, {}, {job}, {sub}, {tile}, {is16}, {pal}, \"{}\" }},",
            text(&m.name), m.hp, m.mp, m.atk, m.def, m.spd, m.level.clamp(1, 99), m.recruited as u8, text(&m.hit_word)
        );
    }
    out.push_str("    { \"HERO\", { 40, 10, 8, 5, 6 }, 1, 1, 0, 255, 1, 0, 0, \"HITS\" }\n};\n");

    let disk_ix = index(rpg.adventures.keys().map(String::as_str));
    let _ = writeln!(out, "#define RPG_ITEM_N {}", rpg.items.len());
    let _ = writeln!(out, "#define RPG_LIST_MAX {}", rpg.items.len().max(rpg.jobs.len()) + 2);
    out.push_str("typedef struct { const char *name; uint8_t kind; uint8_t qty; uint16_t power; uint16_t price; int8_t st[5]; uint16_t jobs; uint8_t disk; } RpgItemDef;\n");
    let _ = writeln!(out, "static const RpgItemDef RPG_ITEMS[{}] = {{", rpg.items.len() + 1);
    for it in &rpg.items {
        // No job list, or a job past the 16-bit mask, means anyone can wear it.
        let mask = it.jobs.iter().filter_map(|j| job_ix.get(j.as_str())).fold(0u32, |m, &i| m | 1 << i.min(16));
        let mask = if mask == 0 || mask > 0xFFFF { 0xFFFF } else { mask };
        let _ = writeln!(
            out,
            "    {{ \"{}\", {}, {}, {}, {}, {{ {}, {}, {}, {}, {} }}, 0x{mask:04X}, {} }},",
            text(&it.name), item_kind(&it.kind), it.qty.clamp(0, 99), it.power.clamp(0, 999), it.price.clamp(0, 30000),
            it.hp, it.mp, it.atk, it.def, it.spd,
            it.adventure.as_deref().and_then(|a| disk_ix.get(a)).copied().unwrap_or(NONE_U8)
        );
    }
    out.push_str("    { \"\", 4, 0, 0, 0, { 0, 0, 0, 0, 0 }, 0, 255 }\n};\n");

    let mut lines: Vec<String> = Vec::new();
    let add_lines = |lines: &mut Vec<String>, talk: &[String]| {
        for l in talk {
            // A line too long for the window goes on in the next one.
            let line = text(l);
            let face = speaker(&line).is_some_and(|(name, _)| rpg.party.iter().any(|m| text(&m.name) == name));
            let (cols, rows) = layout.talk_page(face);
            lines.extend(said(&line, cols, rows));
        }
    };
    let (battle_cols, battle_rows) = layout.shout_page();
    let mut shout = |words: &Option<String>| -> String {
        let at = lines.len();
        lines.extend(said(&text(words.as_deref().unwrap_or("")), battle_cols, battle_rows));
        format!("{at}, {}", lines.len() - at)
    };

    let _ = writeln!(out, "typedef struct {{ const char *name; int16_t hp; uint8_t atk; uint8_t def; uint8_t spd; uint16_t xp; uint16_t jp; uint16_t gold; uint8_t tile; uint8_t is16; uint8_t pal; uint8_t skills[{SKILL_SLOTS}]; uint8_t guard_item; int16_t guard_flag; const char *hint; const char *brk; uint16_t help; uint8_t help_n; uint16_t lack; uint8_t lack_n; }} RpgFoeDef;");
    let _ = writeln!(out, "static const RpgFoeDef RPG_FOES[{}] = {{", rpg.enemies.len() + 1);
    for e in rpg.enemies.values() {
        let (tile, is16, pal) = sprite(&e.sprite);
        let guard_item = e.guard_item.as_deref().and_then(|g| item_ix.get(g)).copied().unwrap_or(NONE_U8);
        let _ = writeln!(
            out,
            "    {{ \"{}\", {}, {}, {}, {}, {}, {}, {}, {tile}, {is16}, {pal}, {{ {} }}, {guard_item}, {}, \"{}\", \"{}\", {}, {} }},",
            text(&e.name), e.hp.clamp(1, 30000), e.atk.clamp(0, 255), e.def.clamp(0, 255), e.spd.clamp(0, 255),
            e.xp.clamp(0, 9999), e.jp.clamp(0, 250), e.gold.clamp(0, 9999), skill_list(&e.skills), flag(&e.guard_flag),
            text(e.guard_hint.as_deref().unwrap_or("ITS GUARD SHRUGS OFF HITS!")),
            text(e.guard_break.as_deref().unwrap_or("THE GUARD IS DOWN!")),
            shout(&e.guard_help), shout(&e.guard_help_without),
        );
    }
    let _ = writeln!(out, "    {{ \"\", 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, {{ {} }}, 255, -1, \"\", \"\", 0, 0, 0, 0 }}\n}};", skill_list(&[]));

    let _ = writeln!(out, "typedef struct {{ uint8_t n; uint8_t foes[{FOE_SLOTS}]; int8_t music; uint8_t flee; int16_t dialog; int16_t flag; int16_t item; int16_t job; }} RpgEncDef;");
    let _ = writeln!(out, "static const RpgEncDef RPG_ENCS[{}] = {{", rpg.encounters.len() + 1);
    for e in rpg.encounters.values() {
        let mut foes: Vec<usize> =
            e.enemies.iter().filter_map(|id| enemy_ix.get(id.as_str()).copied()).take(FOE_SLOTS).collect();
        let n = foes.len();
        foes.resize(FOE_SLOTS, 0);
        let _ = writeln!(
            out,
            "    {{ {n}, {{ {} }}, {}, {}, {}, {}, {}, {} }},",
            foes.iter().map(usize::to_string).collect::<Vec<_>>().join(","),
            find(&music_ix, &e.music), e.can_flee as u8, find(&dlg_ix, &e.victory_dialog), flag(&e.victory_flag),
            find(&item_ix, &e.victory_item), find(&job_ix, &e.victory_job)
        );
    }
    out.push_str("    { 0, { 0,0,0,0 }, -1, 1, -1, -1, -1, -1 }\n};\n");

    let _ = writeln!(out, "typedef struct {{ const char *name; uint8_t n; uint8_t items[{SHOP_SLOTS}]; }} RpgShopDef;");
    let _ = writeln!(out, "static const RpgShopDef RPG_SHOPS[{}] = {{", rpg.shops.len() + 1);
    for s in rpg.shops.values() {
        let mut stock: Vec<usize> =
            s.items.iter().filter_map(|id| item_ix.get(id.as_str()).copied()).take(SHOP_SLOTS).collect();
        let n = stock.len();
        stock.resize(SHOP_SLOTS, 0);
        let _ = writeln!(
            out,
            "    {{ \"{}\", {n}, {{ {} }} }},",
            text(&s.name),
            stock.iter().map(usize::to_string).collect::<Vec<_>>().join(",")
        );
    }
    out.push_str("    { \"\", 0, { 0 } }\n};\n");

    let pictures = picture::rom_list(rpg);
    let art = |id: &str, backdrop: bool| {
        pictures.iter().position(|(p, b)| p == id && *b == backdrop).unwrap_or(NONE_U8)
    };
    let _ = writeln!(
        out,
        "#define RPG_PIC_N {}\n#define RPG_GROUND_ROWS {}\n#define RPG_SCENE_ROWS {}",
        pictures.len(), picture::screen(chipset, true).1, picture::screen(chipset, false).1
    );

    let cuts = picture::told(rpg);
    let scene = |id: &Option<String>| {
        id.as_ref().and_then(|id| cuts.iter().position(|c| c.id == *id)).unwrap_or(NONE_U8)
    };
    let mut dialogs = String::new();
    for d in rpg.dialogs.values() {
        let start = lines.len();
        add_lines(&mut lines, &d.lines);
        if d.lines.is_empty() {
            lines.push("...".to_string());
        }
        let _ = writeln!(
            dialogs,
            "    {{ {start}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {} }}, /* {} */",
            lines.len() - start, d.heal_party as u8, d.victory as u8, d.give_gold.clamp(0, 30000), d.inn_cost.clamp(0, 30000),
            find(&party_ix, &d.recruit), find(&job_ix, &d.unlock_job), find(&item_ix, &d.give_item), find(&enc_ix, &d.start_battle),
            flag(&d.set_flag), flag(&d.requires_flag), find(&dlg_ix, &d.alt_dialog), find(&room_ix, &d.goto_room),
            find(&shop_ix, &d.open_shop), find(&disk_ix, &d.play_adventure),
            flag(&d.until_flags.first().cloned()), flag(&d.until_flags.get(1).cloned()),
            d.art.as_deref().map_or(NONE_U8, |id| art(id, false)), scene(&d.play_cutscene), d.id
        );
    }
    // The cut scenes go after them, a dialog for each panel.
    let roll_ix = index(rpg.credits.keys().map(String::as_str));
    let mut first = rpg.dialogs.len();
    out.push_str("typedef struct { uint16_t first; uint8_t n; int8_t music; uint8_t room; uint8_t credits; } RpgCutDef;\n");
    let _ = writeln!(out, "#define RPG_HAS_OPENING {}", picture::opening(rpg).is_some() as u8);
    let _ = writeln!(out, "static const RpgCutDef RPG_CUTS[{}] = {{", cuts.len() + 1);
    for c in &cuts {
        for p in &c.panels {
            let start = lines.len();
            add_lines(&mut lines, &p.lines);
            if lines.len() == start {
                lines.push("...".to_string());
            }
            let _ = writeln!(
                dialogs,
                "    {{ {start}, {}, 0, 0, 0, 0, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, {}, 255 }}, /* {} */",
                lines.len() - start, art(&p.art, false), c.id
            );
        }
        let _ = writeln!(
            out,
            "    {{ {first}, {}, {}, {}, {} }}, /* {} */",
            c.panels.len(), find(&music_ix, &c.music), room_ix.get(c.next.as_str()).copied().unwrap_or(0),
            roll_ix.get(c.next.as_str()).copied().unwrap_or(NONE_U8), c.id
        );
        first += c.panels.len();
    }
    out.push_str("    { 0, 0, -1, 0, 255 }\n};\n");

    let _ = writeln!(out, "#define RPG_LOST_CUT {}", scene(&rpg.lost_scene));

    // Credits: lines in a row, and what stands next to each.
    let mut roll_art = String::new();
    let mut roll_at = 0;
    out.push_str("typedef struct { uint16_t line; uint8_t at; uint8_t n; int8_t music; } RpgCreditsDef;\n");
    let _ = writeln!(out, "static const RpgCreditsDef RPG_CREDITS[{}] = {{", rpg.credits.len() + 1);
    for c in rpg.credits.values() {
        let _ = writeln!(out, "    {{ {}, {roll_at}, {}, {} }}, /* {} */", lines.len(), c.lines.len(), find(&music_ix, &c.music), c.id);
        for (who, l) in &c.lines {
            lines.push(text(l));
            let (tile, is16, pal) = who.as_deref().map_or((0, 0, 0), sprite);
            let _ = writeln!(roll_art, "    {{ {}, {tile}, {is16}, {pal} }},", who.is_some() as u8);
            roll_at += 1;
        }
    }
    out.push_str("    { 0, 0, 0, -1 }\n};\ntypedef struct { uint8_t on; uint8_t tile; uint8_t is16; uint8_t pal; } RpgRollDef;\n");
    let _ = writeln!(out, "static const RpgRollDef RPG_ROLL_ART[{}] = {{\n{roll_art}    {{ 0, 0, 0, 0 }}\n}};", roll_at + 1);

    // A finished game turns the title's second choice into a new game+, if the menu has one.
    let plus = game.menus.iter().flat_map(|m| &m.items).find(|(_, target)| target == "new_game_plus");
    let p = &rpg.new_game_plus;
    let _ = writeln!(
        out,
        "#define RPG_START_ROOM {}\n#define RPG_HAS_PLUS {}\n#define RPG_TITLE_LOAD(label) (rpg_finished() ? \"{}\" : label)\n\
         #define RPG_PLUS_HP {}\n#define RPG_PLUS_HP_LV {}\n#define RPG_PLUS_ATK_LV {}\n#define RPG_PLUS_DEF_LV {}\n#define RPG_PLUS_XP {}",
        game.menus.first().map_or(0, |m| m.target_room), plus.is_some() as u8, plus.map_or(String::new(), |(label, _)| text(label)),
        p.enemy_hp, p.hp_per_level, p.atk_per_level, p.def_per_level, p.xp
    );
    let _ = write!(out, "static const uint16_t RPG_BANNERS[{}] = {{", pictures.len() + 1);
    for (id, _) in &pictures {
        let _ = write!(out, " {},", lines.len());
        lines.push(text(rpg.pictures.all[id].banner.as_deref().unwrap_or("")));
    }
    out.push_str(" 0 };\n");

    // Each disk's lines: title, note, victory, exit, code; each scene's: prompt, then a label,
    // a result, and a thought per choice.
    let mut disks = String::new();
    let mut scenes = String::new();
    let mut scene_n = 0;
    for a in rpg.adventures.values() {
        let at = lines.len();
        lines.extend([&a.title, &a.intro_note, &a.victory_text].map(|l| text(l)));
        lines.push(format!("> {}", text(&a.exit_text)));
        lines.extend(a.code.iter().map(|l| text(l)));
        let _ = writeln!(
            disks,
            "    {{ \"{}\", {}, {at}, {}, {scene_n}, {} }},",
            text(&a.filename), flag(&Some(format!("adv_done_{}", a.id))), a.code.len(), a.scenes.len()
        );
        for s in &a.scenes {
            let choices = &s.choices[..s.choices.len().min(4)];
            let wins = choices.iter().enumerate().fold(0, |m, (i, c)| m | (c.win as u8) << i);
            let _ = writeln!(scenes, "    {{ {}, {}, {wins} }},", lines.len(), choices.len());
            lines.push(text(&s.prompt));
            for c in choices {
                let (said, thought) = c.result.split_once("THOUGHT:").unwrap_or((&c.result, ""));
                lines.extend([c.label.as_str(), said.trim(), thought.trim()].map(text));
            }
            scene_n += 1;
        }
    }
    out.push_str("typedef struct { const char *name; int16_t flag; uint16_t line; uint8_t code_n; uint8_t scene; uint8_t scene_n; } RpgDiskDef;\n");
    let _ = writeln!(out, "static const RpgDiskDef RPG_DISKS[{}] = {{\n{disks}    {{ \"\", -1, 0, 0, 0, 0 }}\n}};", rpg.adventures.len() + 1);
    out.push_str("typedef struct { uint16_t line; uint8_t n; uint8_t wins; } RpgSceneDef;\n");
    let _ = writeln!(out, "static const RpgSceneDef RPG_SCENES[{}] = {{\n{scenes}    {{ 0, 0, 0 }}\n}};", scene_n + 1);
    lines.push(String::new());
    if let Some(far) = far {
        let _ = write!(out, "static const uint16_t RPG_LINE_AT[{}] = {{", lines.len());
        let mut longest = 0;
        for l in &lines {
            let raw = l.replace("\\\\", "\u{1}").replace('\\', "").replace('\u{1}', "\\");
            if banked && far.len() % TEXT_BANK + raw.len() >= TEXT_BANK_USED {
                far.resize((far.len() / TEXT_BANK + 1) * TEXT_BANK, 0);
            }
            let _ = write!(out, " {},", far.len());
            longest = longest.max(raw.len() + 1);
            far.extend_from_slice(raw.as_bytes());
            far.push(0);
        }
        let _ = writeln!(out, " }};\n#define RPG_LINE_SIZE {}", longest.min(250));
    } else {
        let _ = writeln!(out, "static const char * const RPG_LINES[{}] = {{", lines.len());
        for l in &lines {
            let _ = writeln!(out, "    \"{l}\",");
        }
        out.push_str("};\n#define RPG_LINE(n) RPG_LINES[n]\n");
    }
    out.push_str(
        "typedef struct { uint16_t line; uint8_t n; uint8_t heal; uint8_t win; int16_t gold; int16_t inn; int16_t recruit; int16_t job; int16_t item; int16_t enc; int16_t set; int16_t req; int16_t alt; int16_t room; int16_t shop; int16_t disk; int16_t until; int16_t until2; uint8_t art; uint8_t scene; } RpgDialogDef;\n",
    );
    let _ = writeln!(
        out,
        "static const RpgDialogDef RPG_DIALOGS[{}] = {{\n{dialogs}    {{ 0, 1, 0, 0, 0, 0, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 255, 255 }}\n}};",
        rpg.dialogs.len() + cuts.iter().map(|c| c.panels.len()).sum::<usize>() + 1
    );

    out.push_str("typedef struct { int16_t dialog; int16_t enc; int16_t hide; int16_t req; int16_t room; int16_t wx; int16_t wy; } RpgHookDef;\n");
    let _ = writeln!(out, "static const RpgHookDef RPG_HOOKS[{}] = {{", game.actors.len() + 1);
    for a in &game.actors {
        match rpg.actor_hooks.get(&a.name) {
            Some(h) => {
                let tile = |v: Option<usize>| v.map_or(-1, |v| v as i32);
                let _ = writeln!(
                    out,
                    "    {{ {}, {}, {}, {}, {}, {}, {} }}, /* {} */",
                    find(&dlg_ix, &h.dialog), find(&enc_ix, &h.encounter), flag(&h.hide_if_flag), flag(&h.requires_flag),
                    find(&room_ix, &h.warp_room), tile(h.warp_x), tile(h.warp_y), a.name
                );
            }
            None => out.push_str("    { -1, -1, -1, -1, -1, -1, -1 },\n"),
        }
    }
    out.push_str("    { -1, -1, -1, -1, -1, -1, -1 }\n};\n");

    // Danger per walked frame, x100, matching the web preview's step budget.
    let pace = game.actors.iter().find(|a| a.behavior == BEHAV_TOPDOWN_PLAYER).map_or(2, |a| a.speed.max(1)) as f32;
    out.push_str("typedef struct { int16_t enc; uint16_t step; uint8_t bg; } RpgRoomDef;\n");
    let _ = writeln!(out, "static const RpgRoomDef RPG_ROOMS[{}] = {{", game.rooms.len() + 1);
    for r in &game.rooms {
        let meta = rpg.room_meta.get(&r.name);
        let enc = meta.map_or(-1, |m| find(&enc_ix, &m.encounter));
        let rate = meta.map_or(0, |m| m.encounter_rate);
        let step = if enc < 0 || rate == 0 { 0 } else { (31.0 * pace * (rate as f32 / 22.0).clamp(0.45, 1.6)) as u32 };
        let _ = writeln!(out, "    {{ {enc}, {step}, {} }},",
            meta.and_then(|m| m.battle_bg.as_deref()).map_or(NONE_U8, |id| art(id, true)));
    }
    out.push_str("    { -1, 0, 255 }\n};\n");
    let _ = writeln!(out, "#define RPG_FLAG_BYTES {}", flags.len() / 8 + 1);
}

/// Prototypes the backend needs before its room loader and actor drawing.
pub const DECLS_C: &str = r#"
#if RETRO_HAS_RPG
static void rpg_new_game(void);
static void rpg_begin(uint8_t room);
static void rpg_tell_opening(void);
static uint8_t rpg_finished(void);
static uint8_t rpg_continue(void);
static uint8_t rpg_resume(void);
static void rpg_save(void);
static uint8_t rpg_load(void);
static void rpg_hud(uint8_t row);
static void rpg_room_entered(int16_t px, int16_t py);
static uint8_t rpg_hidden(int16_t sy);
static void rpg_panel(uint8_t col, uint8_t row, uint8_t w, uint8_t h);
#if RPG_FACES
static void rpg_draw_face(void);
#endif
static uint8_t rpg_frame(uint16_t pressed);
static uint8_t rpg_explore(uint8_t pi, uint16_t pad, uint16_t pressed);
#endif
"#;

/// The RPG engine in C89. It expects `Entity entities[MAX_ENTITIES]`, `RETRO_ACTOR_DEFS`,
/// `current_room`, `tile_flags_at()`, and these macros from the backend:
///
/// - `RPG_COLS`, `RPG_ROWS`, `RPG_TOP`: text grid size and first usable row
/// - `RPG_PRINT(col,row,str)`, `RPG_TILE(col,row,tile)`, `RPG_CLEAR()`
/// - `RPG_TILE_UNDER(x,y)`: room tile at a pixel position, used as the battle ground
/// - `RPG_OAM_BEGIN()`, `RPG_SPRITE(x,y,tile,is16,palette)` (top-left corner), `RPG_OAM_END()`
/// - `RPG_BEEP()`, `RPG_MUSIC(index)`
/// - `RPG_LOAD_ROOM(room,px,py)` (pixels, or -1 for the room's own spawn), `RPG_REDRAW_ROOM()`,
///   `RPG_DRAW_ACTORS()`, `RPG_PLAYER_SY(y)` (room pixel row to screen pixel row)
/// - `RPG_BTN_A`, `RPG_BTN_B`: button names as string literals, if the pad does not say A and B
/// - `RPG_DIALOG_AT(n)` and `RPG_HOOK_AT(n)`: optional, for a backend that copies table rows in
///   from elsewhere
/// - `RPG_LINE(n)`: dialog line `n` in readable memory; only with [`emit_tables_far`]
/// - `RPG_PICTURE(n,row)`: show entry `n` of [`picture::rom_list`] with its top at that row, until
///   the next `RPG_CLEAR()` or room; `RPG_PICTURE_STEP()`: called every frame to animate it
/// - `RPG_WIN()`, `RPG_LOSE()`: end screens; `RPG_TITLE()`: back to the title
/// - `RPG_STORE(at,src,n)`, `RPG_FETCH(at,dst,n)`: battery memory, on cartridges that have it
/// - In a printed string, characters 1 to 17 are window tiles (see [`look::Look::ui_tiles`]), and 31
///   is a dark cell where the backdrop is not (`RPG_DARK`, default a space)
/// - Optional, for how windows look: `RPG_PRINT_TALL(col,row,str)` prints two rows high and is
///   needed for the tall font; `RPG_INK(on)` turns the highlight color on or off for what is
///   printed next; `RPG_SHADE(n,row,rows)` puts fade `n` (0 or 1) behind those rows, and no rows
///   take it away; `RPG_FACE(x,y,who)` draws a portrait
/// - Optional, for where windows go: `RPG_BOX_TOP` is the row of a dialog at the top,
///   `RPG_HUD_BOX` gives the status line a frame, and `RPG_HUD_TALL` the tall font
/// - `RPG_UP`, `RPG_DOWN`, `RPG_LEFT`, `RPG_RIGHT`, `RPG_A`, `RPG_B`, `RPG_START`: pad bits
pub fn core_c() -> &'static str {
    CORE_C
}

const CORE_C: &str = include_str!("rpg_core.c");

#[cfg(test)]
mod tests {
    use super::pages;

    #[test]
    fn long_dialog_lines_split_into_boxes_at_words() {
        assert_eq!(pages("ONE TWO THREE", 20, 2), ["ONE TWO THREE"]);
        assert_eq!(pages("ONE TWO THREE FOUR", 7, 2), ["ONE TWO THREE", "FOUR"]);
        assert_eq!(pages("SAY \\\"HI\\\" OK", 8, 1), ["SAY \\\"HI\\\"", "OK"]);
        assert_eq!(pages("GO ON! NOW WE RUN AWAY", 8, 2), ["GO ON!", "NOW WE RUN AWAY"]);
    }
}
