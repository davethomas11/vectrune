//! Declarative RPG extensions for Vectrune Retro (`@App type = retro`).
//!
//! Provides application-independent top-down RPG primitives:
//! - `@Skill/<id>`: battle skills (physical, magic, heal, haste/slow, steal, revive, AoE)
//! - `@Job/<id>`: FF5-style equippable jobs with stat bonuses, command labels, and JP skills
//! - `@Party/<id>`: party members with starting primary/secondary jobs and recruitment flags
//! - `@Item/<id>`: consumable & key items
//! - `@Enemy/<id>`: enemy blueprints with stats, XP/JP/gold rewards, and AI skills
//! - `@Encounter/<id>`: enemy formations, music, flee rules, and victory rewards/dialogs
//! - `@Dialog/<id>`: retro text boxes with optional unlocks, recruitment, healing, warps, or battles
//! - Actor/Room RPG hooks (`dialog`, `warp`, `encounter`, `encounter_rate`, `label`)

use crate::apps::retro::assets::RetroAssetSummary;
use crate::apps::retro::{RetroActor, RetroRoom};
use crate::rune_ast::{RuneDocument, Section, Value};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};

const VALID_SKILL_KINDS: &[&str] = &[
    "physical",
    "magic",
    "heal",
    "revive",
    "buff_haste",
    "debuff_slow",
    "steal",
    "aoe_physical",
    "aoe_magic",
    "drain",
];

const VALID_SKILL_TARGETS: &[&str] = &[
    "enemy",
    "all_enemies",
    "ally",
    "all_allies",
    "self",
];

const VALID_ITEM_KINDS: &[&str] = &["heal_hp", "heal_mp", "revive", "key"];

#[derive(Debug, Clone)]
pub struct RpgSkill {
    pub id: String,
    pub name: String,
    pub mp: i32,
    pub power: i32,
    pub kind: String,
    pub target: String,
    pub jp_cost: i32,
    pub sfx: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RpgJob {
    pub id: String,
    pub name: String,
    pub command: String,
    pub unlocked: bool,
    pub hp: i32,
    pub mp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
    pub skills: Vec<String>,
    pub sprite: Option<String>,
    pub accent: String,
}

#[derive(Debug, Clone)]
pub struct RpgPartyMember {
    pub id: String,
    pub name: String,
    pub sprite: String,
    pub portrait: Option<String>,
    pub job: String,
    pub sub_job: Option<String>,
    pub recruited: bool,
    pub level: i32,
    pub hp: i32,
    pub mp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
}

#[derive(Debug, Clone)]
pub struct RpgItem {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub power: i32,
    pub qty: i32,
}

#[derive(Debug, Clone)]
pub struct RpgEnemy {
    pub id: String,
    pub name: String,
    pub sprite: String,
    pub hp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
    pub xp: i32,
    pub jp: i32,
    pub gold: i32,
    pub skills: Vec<String>,
    pub boss: bool,
}

#[derive(Debug, Clone)]
pub struct RpgEncounter {
    pub id: String,
    pub enemies: Vec<String>,
    pub music: Option<String>,
    pub can_flee: bool,
    pub victory_dialog: Option<String>,
    pub victory_flag: Option<String>,
    pub victory_item: Option<String>,
    pub victory_job: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RpgDialog {
    pub id: String,
    pub lines: Vec<String>,
    pub unlock_job: Option<String>,
    pub recruit: Option<String>,
    pub give_item: Option<String>,
    pub heal_party: bool,
    pub start_battle: Option<String>,
    pub set_flag: Option<String>,
    pub requires_flag: Option<String>,
    pub alt_dialog: Option<String>,
    pub goto_room: Option<String>,
    pub victory: bool,
}

#[derive(Debug, Clone)]
pub struct RpgActorHook {
    pub dialog: Option<String>,
    pub warp_room: Option<String>,
    pub warp_x: Option<usize>,
    pub warp_y: Option<usize>,
    pub encounter: Option<String>,
    pub hide_if_flag: Option<String>,
    pub requires_flag: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RpgRoomMeta {
    pub label: String,
    pub encounter: Option<String>,
    pub encounter_rate: usize,
}

#[derive(Debug, Clone)]
pub struct RpgCutscenePanel {
    pub art: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RpgCutscene {
    pub id: String,
    pub music: Option<String>,
    pub next_room: String,
    pub panels: Vec<RpgCutscenePanel>,
}

#[derive(Debug, Clone)]
pub struct RetroRpgData {
    pub skills: BTreeMap<String, RpgSkill>,
    pub jobs: Vec<RpgJob>,
    pub party: Vec<RpgPartyMember>,
    pub items: Vec<RpgItem>,
    pub enemies: BTreeMap<String, RpgEnemy>,
    pub encounters: BTreeMap<String, RpgEncounter>,
    pub dialogs: BTreeMap<String, RpgDialog>,
    pub cutscenes: BTreeMap<String, RpgCutscene>,
    pub actor_hooks: BTreeMap<String, RpgActorHook>,
    pub room_meta: BTreeMap<String, RpgRoomMeta>,
}

fn sec_str<'a>(section: &'a Section, key: &str) -> Option<&'a str> {
    section.kv.get(key).and_then(Value::as_str).map(|s| s.trim().trim_matches('"'))
}

fn sec_bool(section: &Section, key: &str, default: bool) -> bool {
    match section.kv.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => {
            if s.eq_ignore_ascii_case("true") {
                true
            } else if s.eq_ignore_ascii_case("false") {
                false
            } else {
                default
            }
        }
        _ => default,
    }
}

fn sec_i32(section: &Section, key: &str, default: i32) -> Result<i32> {
    let Some(val) = section.kv.get(key) else {
        return Ok(default);
    };
    match val {
        Value::Number(n) if n.is_finite() => Ok(*n as i32),
        Value::String(s) => s
            .trim()
            .parse::<i32>()
            .with_context(|| format!("Invalid integer for {key}: '{s}'")),
        _ => bail!("Expected integer for {key}"),
    }
}

fn sec_list(section: &Section, key: &str) -> Vec<String> {
    let Some(val) = section.kv.get(key) else {
        return Vec::new();
    };
    match val {
        Value::List(list) => list
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Value::String(s) => {
            let trimmed = s.trim();
            let inner = if trimmed.starts_with('[') && trimmed.ends_with(']') {
                &trimmed[1..trimmed.len() - 1]
            } else {
                trimmed
            };
            inner
                .split(',')
                .map(|p| p.trim().trim_matches('"').trim_matches('\'').to_string())
                .filter(|p| !p.is_empty())
                .collect()
        }
        _ => Vec::new(),
    }
}

fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

/// Parse and validate optional declarative RPG sections in a `@App type = retro` document.
/// Returns `Ok(None)` when the project does not use RPG sections.
pub fn parse_and_validate_rpg(
    doc: &RuneDocument,
    assets: &RetroAssetSummary,
    actors: &BTreeMap<String, RetroActor>,
    rooms: &BTreeMap<String, RetroRoom>,
    music: &BTreeSet<String>,
    sounds: &BTreeSet<String>,
) -> Result<Option<RetroRpgData>> {
    let has_rpg = doc.sections.iter().any(|s| {
        matches!(
            s.path.first().map(String::as_str),
            Some("Skill" | "Job" | "Party" | "Item" | "Enemy" | "Encounter" | "Dialog")
        )
    });
    if !has_rpg {
        return Ok(None);
    }

    // 1. @Skill/<id>
    let mut skills = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Skill") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Skill/<id>");
        let id = section.path[1].clone();
        let name = sec_str(section, "name")
            .map(str::to_string)
            .unwrap_or_else(|| id.replace('_', " ").to_ascii_uppercase());
        let mp = sec_i32(section, "mp", 0)?;
        let power = sec_i32(section, "power", 12)?;
        let kind = sec_str(section, "kind").unwrap_or("physical").to_string();
        ensure!(
            VALID_SKILL_KINDS.contains(&kind.as_str()),
            "@Skill/{id}: unknown kind '{kind}'. Valid kinds: {}",
            VALID_SKILL_KINDS.join(", ")
        );
        let default_target = match kind.as_str() {
            "heal" | "revive" | "buff_haste" => "ally",
            "aoe_physical" | "aoe_magic" => "all_enemies",
            _ => "enemy",
        };
        let target = sec_str(section, "target").unwrap_or(default_target).to_string();
        ensure!(
            VALID_SKILL_TARGETS.contains(&target.as_str()),
            "@Skill/{id}: unknown target '{target}'. Valid targets: {}",
            VALID_SKILL_TARGETS.join(", ")
        );
        let jp_cost = sec_i32(section, "jp_cost", 0)?;
        let sfx = sec_str(section, "sfx").map(str::to_string);
        if let Some(ref s) = sfx {
            ensure!(sounds.contains(s), "@Skill/{id}: unknown @Sound/{s}");
        }
        skills.insert(
            id.clone(),
            RpgSkill {
                id,
                name,
                mp,
                power,
                kind,
                target,
                jp_cost,
                sfx,
            },
        );
    }

    // 2. @Job/<id>
    let mut jobs = Vec::new();
    let mut job_ids = BTreeSet::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Job") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Job/<id>");
        let id = section.path[1].clone();
        let name = sec_str(section, "name")
            .map(str::to_string)
            .unwrap_or_else(|| id.replace('_', " ").to_ascii_uppercase());
        let command = sec_str(section, "command")
            .map(str::to_string)
            .unwrap_or_else(|| name.clone());
        let unlocked = sec_bool(section, "unlocked", false);
        let hp = sec_i32(section, "hp", 0)?;
        let mp = sec_i32(section, "mp", 0)?;
        let atk = sec_i32(section, "atk", 0)?;
        let def = sec_i32(section, "def", 0)?;
        let spd = sec_i32(section, "spd", 0)?;
        let job_skills = sec_list(section, "skills");
        for sk in &job_skills {
            ensure!(
                skills.contains_key(sk),
                "@Job/{id}: unknown @Skill/{sk}"
            );
        }
        let sprite = sec_str(section, "sprite").map(str::to_string);
        if let Some(ref sp) = sprite {
            ensure!(
                assets.sprites.contains_key(sp),
                "@Job/{id}: unknown @Sprite/{sp}"
            );
        }
        let accent = sec_str(section, "accent")
            .unwrap_or("#73eff7")
            .to_string();
        job_ids.insert(id.clone());
        jobs.push(RpgJob {
            id,
            name,
            command,
            unlocked,
            hp,
            mp,
            atk,
            def,
            spd,
            skills: job_skills,
            sprite,
            accent,
        });
    }

    // 3. @Party/<id>
    let mut party = Vec::new();
    let mut party_ids = BTreeSet::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Party") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Party/<id>");
        let id = section.path[1].clone();
        let name = sec_str(section, "name")
            .map(str::to_string)
            .unwrap_or_else(|| id.replace('_', " ").to_ascii_uppercase());
        let sprite = sec_str(section, "sprite")
            .with_context(|| format!("@Party/{id}: missing sprite"))?
            .to_string();
        ensure!(
            assets.sprites.contains_key(&sprite),
            "@Party/{id}: unknown @Sprite/{sprite}"
        );
        let portrait = sec_str(section, "portrait").map(str::to_string);
        if let Some(ref pt) = portrait {
            ensure!(
                assets.sprites.contains_key(pt),
                "@Party/{id}: unknown portrait @Sprite/{pt}"
            );
        }
        let job = sec_str(section, "job")
            .with_context(|| format!("@Party/{id}: missing job"))?
            .to_string();
        ensure!(job_ids.contains(&job), "@Party/{id}: unknown @Job/{job}");
        let sub_job = sec_str(section, "sub_job").map(str::to_string);
        if let Some(ref sj) = sub_job {
            ensure!(job_ids.contains(sj), "@Party/{id}: unknown sub_job @Job/{sj}");
        }
        let recruited = sec_bool(section, "recruited", true);
        let level = sec_i32(section, "level", 1)?.max(1);
        let hp = sec_i32(section, "hp", 40)?.max(1);
        let mp = sec_i32(section, "mp", 12)?.max(0);
        let atk = sec_i32(section, "atk", 8)?.max(1);
        let def = sec_i32(section, "def", 5)?.max(0);
        let spd = sec_i32(section, "spd", 6)?.max(1);
        party_ids.insert(id.clone());
        party.push(RpgPartyMember {
            id,
            name,
            sprite,
            portrait,
            job,
            sub_job,
            recruited,
            level,
            hp,
            mp,
            atk,
            def,
            spd,
        });
    }

    // 4. @Item/<id>
    let mut items = Vec::new();
    let mut item_ids = BTreeSet::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Item") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Item/<id>");
        let id = section.path[1].clone();
        let name = sec_str(section, "name")
            .map(str::to_string)
            .unwrap_or_else(|| id.replace('_', " ").to_ascii_uppercase());
        let kind = sec_str(section, "kind").unwrap_or("heal_hp").to_string();
        ensure!(
            VALID_ITEM_KINDS.contains(&kind.as_str()),
            "@Item/{id}: unknown kind '{kind}'. Valid kinds: {}",
            VALID_ITEM_KINDS.join(", ")
        );
        let power = sec_i32(section, "power", 25)?;
        let qty = sec_i32(section, "qty", 0)?.max(0);
        item_ids.insert(id.clone());
        items.push(RpgItem {
            id,
            name,
            kind,
            power,
            qty,
        });
    }

    // 5. @Enemy/<id>
    let mut enemies = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Enemy") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Enemy/<id>");
        let id = section.path[1].clone();
        let name = sec_str(section, "name")
            .map(str::to_string)
            .unwrap_or_else(|| id.replace('_', " ").to_ascii_uppercase());
        let sprite = sec_str(section, "sprite")
            .with_context(|| format!("@Enemy/{id}: missing sprite"))?
            .to_string();
        ensure!(
            assets.sprites.contains_key(&sprite),
            "@Enemy/{id}: unknown @Sprite/{sprite}"
        );
        let hp = sec_i32(section, "hp", 25)?.max(1);
        let atk = sec_i32(section, "atk", 7)?.max(1);
        let def = sec_i32(section, "def", 3)?.max(0);
        let spd = sec_i32(section, "spd", 5)?.max(1);
        let xp = sec_i32(section, "xp", 12)?.max(0);
        let jp = sec_i32(section, "jp", 5)?.max(0);
        let gold = sec_i32(section, "gold", 10)?.max(0);
        let enemy_skills = sec_list(section, "skills");
        for sk in &enemy_skills {
            ensure!(
                skills.contains_key(sk),
                "@Enemy/{id}: unknown @Skill/{sk}"
            );
        }
        let boss = sec_bool(section, "boss", false);
        enemies.insert(
            id.clone(),
            RpgEnemy {
                id,
                name,
                sprite,
                hp,
                atk,
                def,
                spd,
                xp,
                jp,
                gold,
                skills: enemy_skills,
                boss,
            },
        );
    }

    // 6. @Dialog/<id> (collect IDs first so encounters and alt_dialogs can cross-reference)
    let mut dialog_ids = BTreeSet::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) == Some("Dialog") && section.path.len() == 2 {
            dialog_ids.insert(section.path[1].clone());
        }
    }

    // 7. @Encounter/<id>
    let mut encounters = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Encounter") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Encounter/<id>");
        let id = section.path[1].clone();
        let enemy_list = sec_list(section, "enemies");
        ensure!(
            !enemy_list.is_empty(),
            "@Encounter/{id}: must list at least one enemy in enemies = [...]"
        );
        for eid in &enemy_list {
            ensure!(
                enemies.contains_key(eid),
                "@Encounter/{id}: unknown @Enemy/{eid}"
            );
        }
        let enc_music = sec_str(section, "music").map(str::to_string);
        if let Some(ref m) = enc_music {
            ensure!(music.contains(m), "@Encounter/{id}: unknown @Music/{m}");
        }
        let can_flee = sec_bool(section, "can_flee", true);
        let victory_dialog = sec_str(section, "victory_dialog").map(str::to_string);
        if let Some(ref vd) = victory_dialog {
            ensure!(
                dialog_ids.contains(vd),
                "@Encounter/{id}: unknown victory_dialog @Dialog/{vd}"
            );
        }
        let victory_flag = sec_str(section, "victory_flag").map(str::to_string);
        let victory_item = sec_str(section, "victory_item").map(str::to_string);
        if let Some(ref vi) = victory_item {
            ensure!(
                item_ids.contains(vi),
                "@Encounter/{id}: unknown victory_item @Item/{vi}"
            );
        }
        let victory_job = sec_str(section, "victory_job").map(str::to_string);
        if let Some(ref vj) = victory_job {
            ensure!(
                job_ids.contains(vj),
                "@Encounter/{id}: unknown victory_job @Job/{vj}"
            );
        }
        encounters.insert(
            id.clone(),
            RpgEncounter {
                id,
                enemies: enemy_list,
                music: enc_music,
                can_flee,
                victory_dialog,
                victory_flag,
                victory_item,
                victory_job,
            },
        );
    }

    // 8. Parse @Dialog/<id> bodies
    let mut dialogs = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Dialog") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Dialog/<id>");
        let id = section.path[1].clone();
        let lines: Vec<String> = section
            .series
            .get("lines")
            .map(|vals| {
                vals.iter()
                    .filter_map(|v| json_value(v).as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        ensure!(!lines.is_empty(), "@Dialog/{id}: missing lines:");

        let unlock_job = sec_str(section, "unlock_job").map(str::to_string);
        if let Some(ref j) = unlock_job {
            ensure!(job_ids.contains(j), "@Dialog/{id}: unknown unlock_job @Job/{j}");
        }
        let recruit = sec_str(section, "recruit").map(str::to_string);
        if let Some(ref p) = recruit {
            ensure!(party_ids.contains(p), "@Dialog/{id}: unknown recruit @Party/{p}");
        }
        let give_item = sec_str(section, "give_item").map(str::to_string);
        if let Some(ref it) = give_item {
            ensure!(item_ids.contains(it), "@Dialog/{id}: unknown give_item @Item/{it}");
        }
        let heal_party = sec_bool(section, "heal_party", false);
        let start_battle = sec_str(section, "start_battle").map(str::to_string);
        if let Some(ref b) = start_battle {
            ensure!(
                encounters.contains_key(b),
                "@Dialog/{id}: unknown start_battle @Encounter/{b}"
            );
        }
        let set_flag = sec_str(section, "set_flag").map(str::to_string);
        let requires_flag = sec_str(section, "requires_flag").map(str::to_string);
        let alt_dialog = sec_str(section, "alt_dialog").map(str::to_string);
        if let Some(ref ad) = alt_dialog {
            ensure!(
                dialog_ids.contains(ad),
                "@Dialog/{id}: unknown alt_dialog @Dialog/{ad}"
            );
        }
        let goto_room = sec_str(section, "goto").map(str::to_string);
        if let Some(ref r) = goto_room {
            ensure!(rooms.contains_key(r), "@Dialog/{id}: unknown goto @Room/{r}");
        }
        let victory = sec_bool(section, "victory", false);
        dialogs.insert(
            id.clone(),
            RpgDialog {
                id,
                lines,
                unlock_job,
                recruit,
                give_item,
                heal_party,
                start_battle,
                set_flag,
                requires_flag,
                alt_dialog,
                goto_room,
                victory,
            },
        );
    }

    // 9. Actor RPG hooks (`dialog`, `warp`, `warp_x`, `warp_y`, `encounter`, `hide_if_flag`, `requires_flag`)
    let mut actor_hooks = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Actor") || section.path.len() != 2 {
            continue;
        }
        let aname = &section.path[1];
        if !actors.contains_key(aname) {
            continue;
        }
        let dialog = sec_str(section, "dialog").map(str::to_string);
        if let Some(ref d) = dialog {
            ensure!(dialogs.contains_key(d), "@Actor/{aname}: unknown dialog @Dialog/{d}");
        }
        let warp_room = sec_str(section, "warp").map(str::to_string);
        if let Some(ref r) = warp_room {
            ensure!(rooms.contains_key(r), "@Actor/{aname}: unknown warp @Room/{r}");
        }
        let warp_x = section.kv.get("warp_x").map(|_| sec_i32(section, "warp_x", 0)).transpose()?.map(|v| v.max(0) as usize);
        let warp_y = section.kv.get("warp_y").map(|_| sec_i32(section, "warp_y", 0)).transpose()?.map(|v| v.max(0) as usize);
        let encounter = sec_str(section, "encounter").map(str::to_string);
        if let Some(ref e) = encounter {
            ensure!(encounters.contains_key(e), "@Actor/{aname}: unknown encounter @Encounter/{e}");
        }
        let hide_if_flag = sec_str(section, "hide_if_flag").map(str::to_string);
        let requires_flag = sec_str(section, "requires_flag").map(str::to_string);
        if dialog.is_some()
            || warp_room.is_some()
            || encounter.is_some()
            || hide_if_flag.is_some()
            || requires_flag.is_some()
        {
            actor_hooks.insert(
                aname.clone(),
                RpgActorHook {
                    dialog,
                    warp_room,
                    warp_x,
                    warp_y,
                    encounter,
                    hide_if_flag,
                    requires_flag,
                },
            );
        }
    }

    // 10. Room RPG metadata (`label`, `encounter`, `encounter_rate`)
    let mut room_meta = BTreeMap::new();
    for section in &doc.sections {
        let head = section.path.first().map(String::as_str);
        if (head != Some("Room") && head != Some("Map")) || section.path.len() != 2 {
            continue;
        }
        let rname = section.path[1].clone();
        let label = sec_str(section, "label")
            .map(str::to_string)
            .unwrap_or_else(|| rname.replace('_', " ").to_ascii_uppercase());
        let encounter = sec_str(section, "encounter").map(str::to_string);
        if let Some(ref e) = encounter {
            ensure!(
                encounters.contains_key(e),
                "@Room/{rname}: unknown encounter @Encounter/{e}"
            );
        }
        let encounter_rate = sec_i32(section, "encounter_rate", 0)?.max(0) as usize;
        room_meta.insert(
            rname,
            RpgRoomMeta {
                label,
                encounter,
                encounter_rate,
            },
        );
    }

    // 11. @Cutscene/<id> (Ninja Gaiden-style cinema scenes)
    let mut cutscenes = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Cutscene") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Cutscene/<id>");
        let id = section.path[1].clone();
        let next_room = sec_str(section, "next")
            .with_context(|| format!("@Cutscene/{id}: missing next = <room>"))?
            .to_string();
        ensure!(
            rooms.contains_key(&next_room),
            "@Cutscene/{id}: unknown next @Room/{next_room}"
        );
        let cs_music = sec_str(section, "music").map(str::to_string);
        if let Some(ref m) = cs_music {
            ensure!(music.contains(m), "@Cutscene/{id}: unknown @Music/{m}");
        }
        let mut panels = Vec::new();
        if let Some(vals) = section.series.get("scenes") {
            for v in vals {
                if let Some(raw) = json_value(v).as_str() {
                    let parts: Vec<String> = raw
                        .split('|')
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect();
                    if parts.len() >= 2 {
                        panels.push(RpgCutscenePanel {
                            art: parts[0].to_ascii_lowercase(),
                            lines: parts[1..].to_vec(),
                        });
                    }
                }
            }
        }
        ensure!(
            !panels.is_empty(),
            "@Cutscene/{id}: scenes: must define at least one 'art | line1 | line2' entry"
        );
        cutscenes.insert(
            id.clone(),
            RpgCutscene {
                id,
                music: cs_music,
                next_room,
                panels,
            },
        );
    }

    Ok(Some(RetroRpgData {
        skills,
        jobs,
        party,
        items,
        enemies,
        encounters,
        dialogs,
        cutscenes,
        actor_hooks,
        room_meta,
    }))
}

/// Serialize `RetroRpgData` into JSON for the `retro-web` AOT preview engine.
pub fn rpg_to_json(
    rpg: &RetroRpgData,
    sprite_tiles: &BTreeMap<String, (u8, u8)>,
    music_indices: &BTreeMap<String, i8>,
    sound_indices: &BTreeMap<String, u8>,
    room_indices: &BTreeMap<String, usize>,
) -> Json {
    let skills_json: BTreeMap<String, Json> = rpg
        .skills
        .iter()
        .map(|(k, s)| {
            (
                k.clone(),
                json!({
                    "id": s.id,
                    "name": s.name,
                    "mp": s.mp,
                    "power": s.power,
                    "kind": s.kind,
                    "target": s.target,
                    "jpCost": s.jp_cost,
                    "sfx": s.sfx.as_ref().and_then(|sn| sound_indices.get(sn).copied()).map(|i| i as i32).unwrap_or(-1),
                }),
            )
        })
        .collect();

    let jobs_json: Vec<Json> = rpg
        .jobs
        .iter()
        .map(|j| {
            let (stile, spal) = j
                .sprite
                .as_ref()
                .and_then(|s| sprite_tiles.get(s).copied())
                .unwrap_or((0, 0));
            json!({
                "id": j.id,
                "name": j.name,
                "command": j.command,
                "unlocked": j.unlocked,
                "hp": j.hp,
                "mp": j.mp,
                "atk": j.atk,
                "def": j.def,
                "spd": j.spd,
                "skills": j.skills,
                "spriteName": j.sprite,
                "spriteTile": stile,
                "palSlot": spal,
                "accent": j.accent,
            })
        })
        .collect();

    let party_json: Vec<Json> = rpg
        .party
        .iter()
        .map(|p| {
            let (stile, spal) = sprite_tiles.get(&p.sprite).copied().unwrap_or((1, 0));
            json!({
                "id": p.id,
                "name": p.name,
                "spriteName": p.sprite,
                "portrait": p.portrait,
                "spriteTile": stile,
                "palSlot": spal,
                "job": p.job,
                "subJob": p.sub_job,
                "recruited": p.recruited,
                "level": p.level,
                "hp": p.hp,
                "mp": p.mp,
                "atk": p.atk,
                "def": p.def,
                "spd": p.spd,
            })
        })
        .collect();

    let items_json: Vec<Json> = rpg
        .items
        .iter()
        .map(|it| {
            json!({
                "id": it.id,
                "name": it.name,
                "kind": it.kind,
                "power": it.power,
                "qty": it.qty,
            })
        })
        .collect();

    let enemies_json: BTreeMap<String, Json> = rpg
        .enemies
        .iter()
        .map(|(k, e)| {
            let (stile, spal) = sprite_tiles.get(&e.sprite).copied().unwrap_or((1, 1));
            (
                k.clone(),
                json!({
                    "id": e.id,
                    "name": e.name,
                    "spriteName": e.sprite,
                    "spriteTile": stile,
                    "palSlot": spal,
                    "hp": e.hp,
                    "atk": e.atk,
                    "def": e.def,
                    "spd": e.spd,
                    "xp": e.xp,
                    "jp": e.jp,
                    "gold": e.gold,
                    "skills": e.skills,
                    "boss": e.boss,
                }),
            )
        })
        .collect();

    let encounters_json: BTreeMap<String, Json> = rpg
        .encounters
        .iter()
        .map(|(k, enc)| {
            (
                k.clone(),
                json!({
                    "id": enc.id,
                    "enemies": enc.enemies,
                    "music": enc.music.as_ref().and_then(|m| music_indices.get(m).copied()).unwrap_or(-1),
                    "canFlee": enc.can_flee,
                    "victoryDialog": enc.victory_dialog,
                    "victoryFlag": enc.victory_flag,
                    "victoryItem": enc.victory_item,
                    "victoryJob": enc.victory_job,
                }),
            )
        })
        .collect();

    let dialogs_json: BTreeMap<String, Json> = rpg
        .dialogs
        .iter()
        .map(|(k, d)| {
            (
                k.clone(),
                json!({
                    "id": d.id,
                    "lines": d.lines,
                    "unlockJob": d.unlock_job,
                    "recruit": d.recruit,
                    "giveItem": d.give_item,
                    "healParty": d.heal_party,
                    "startBattle": d.start_battle,
                    "setFlag": d.set_flag,
                    "requiresFlag": d.requires_flag,
                    "altDialog": d.alt_dialog,
                    "gotoRoom": d.goto_room.as_ref().and_then(|r| room_indices.get(r).copied()),
                    "victory": d.victory,
                }),
            )
        })
        .collect();

    let hooks_json: BTreeMap<String, Json> = rpg
        .actor_hooks
        .iter()
        .map(|(k, h)| {
            (
                k.clone(),
                json!({
                    "dialog": h.dialog,
                    "warpRoom": h.warp_room.as_ref().and_then(|r| room_indices.get(r).copied()),
                    "warpX": h.warp_x,
                    "warpY": h.warp_y,
                    "encounter": h.encounter,
                    "hideIfFlag": h.hide_if_flag,
                    "requiresFlag": h.requires_flag,
                }),
            )
        })
        .collect();

    let room_meta_json: BTreeMap<String, Json> = rpg
        .room_meta
        .iter()
        .map(|(k, m)| {
            (
                k.clone(),
                json!({
                    "label": m.label,
                    "encounter": m.encounter,
                    "encounterRate": m.encounter_rate,
                }),
            )
        })
        .collect();

    let cutscenes_json: BTreeMap<String, Json> = rpg
        .cutscenes
        .iter()
        .map(|(k, cs)| {
            let panels: Vec<Json> = cs
                .panels
                .iter()
                .map(|p| json!({ "art": p.art, "lines": p.lines }))
                .collect();
            (
                k.clone(),
                json!({
                    "id": cs.id,
                    "music": cs.music.as_ref().and_then(|m| music_indices.get(m).copied()).unwrap_or(-1),
                    "nextRoom": room_indices.get(&cs.next_room).copied().unwrap_or(0),
                    "panels": panels,
                }),
            )
        })
        .collect();

    json!({
        "skills": skills_json,
        "jobs": jobs_json,
        "party": party_json,
        "items": items_json,
        "enemies": enemies_json,
        "encounters": encounters_json,
        "dialogs": dialogs_json,
        "cutscenes": cutscenes_json,
        "actorHooks": hooks_json,
        "roomMeta": room_meta_json,
    })
}

/// Self-contained retro top-down RPG engine (overworld, warps, dialog, FF5 Jobs, Active ATB)
/// embedded into the `retro-web` HTML5 preview when a project declares RPG sections.
pub const RETRO_RPG_ENGINE_JS: &str = r##"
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
  encFlash: 0,
  pendingEnc: null,
  dialog: null,
  battle: null,
  menu: null,
  cutscene: null,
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

function rpgGetJob(id) {
  return rpg.jobs.find(j => j.id === id) || rpg.jobs[0];
}

function rpgEffStats(m) {
  const j = rpgGetJob(m.job) || { hp: 0, mp: 0, atk: 0, def: 0, spd: 0 };
  const lv = Math.max(0, (m.level || 1) - 1);
  return {
    maxHp: Math.max(10, m.baseHp + j.hp + lv * 6),
    maxMp: Math.max(0, m.baseMp + j.mp + lv * 2),
    atk: Math.max(2, m.baseAtk + j.atk + lv * 2),
    def: Math.max(1, m.baseDef + j.def + Math.floor(lv * 1.5)),
    spd: Math.max(2, m.baseSpd + j.spd + Math.floor(lv * 0.8)),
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
  rpg.warpCooldown = 0;
  rpg.encFlash = 0;
  rpg.pendingEnc = null;
  rpg.dialog = null;
  rpg.battle = null;
  rpg.menu = null;
  rpg.cutscene = null;
  rpg.jobs = RETRO_GAME.rpg.jobs.map(j => ({ ...j }));
  rpg.items = RETRO_GAME.rpg.items.map(it => ({ ...it }));
  rpg.party = RETRO_GAME.rpg.party.map(p => {
    const m = {
      id: p.id, name: p.name, spriteName: p.spriteName, portrait: p.portrait || null, spriteTile: p.spriteTile, palSlot: p.palSlot,
      job: p.job, subJob: p.subJob || null, recruited: !!p.recruited, level: p.level || 1,
      xp: 0, nextXp: 30, baseHp: p.hp, baseMp: p.mp, baseAtk: p.atk, baseDef: p.def, baseSpd: p.spd,
      hp: p.hp, mp: p.mp, jobJp: {},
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
  rpg.warpCooldown = 22;
  rpg.stepAccum = 0;
  rpgPlayBeep(440, 0.08, "triangle", 0.06);
  rpgSave(true);
}

const rpgSaveKey = "vectrune_retro_save_" + RETRO_GAME.name;
function rpgHasSave() {
  try { return !!localStorage.getItem(rpgSaveKey); } catch (_) { return false; }
}
function rpgSave(silent) {
  if (!rpg.active) return;
  try {
    const player = state.entities.find(e => e.active && RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN);
    const payload = {
      roomIdx: state.roomIdx,
      px: player ? Math.floor(player.x) : null,
      py: player ? Math.floor(player.y) : null,
      gold: rpg.gold,
      flags: rpg.flags,
      jobs: rpg.jobs.map(j => ({ id: j.id, unlocked: !!j.unlocked })),
      items: rpg.items.map(it => ({ id: it.id, qty: it.qty || 0 })),
      party: rpg.party.map(m => ({
        id: m.id, job: m.job, subJob: m.subJob, recruited: !!m.recruited,
        level: m.level, xp: m.xp, nextXp: m.nextXp, hp: m.hp, mp: m.mp, jobJp: m.jobJp || {},
      })),
    };
    localStorage.setItem(rpgSaveKey, JSON.stringify(payload));
    if (!silent) rpgToast("GAME SAVED!");
  } catch (_) {}
}
function rpgLoad() {
  if (!rpg.active) return false;
  try {
    const raw = localStorage.getItem(rpgSaveKey);
    if (!raw) return false;
    const data = JSON.parse(raw);
    rpgInit();
    rpg.gold = Number(data.gold) || 0;
    rpg.flags = data.flags || {};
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
    rpgToast("LOADED SAVE!");
    return true;
  } catch (_) { return false; }
}

function rpgOpenDialog(dialogId) {
  let d = RETRO_GAME.rpg.dialogs[dialogId];
  if (!d) return;
  if (d.setFlag && rpg.flags[d.setFlag] && d.altDialog && RETRO_GAME.rpg.dialogs[d.altDialog]) {
    d = RETRO_GAME.rpg.dialogs[d.altDialog];
  } else if (d.requiresFlag && !rpg.flags[d.requiresFlag] && d.altDialog && RETRO_GAME.rpg.dialogs[d.altDialog]) {
    d = RETRO_GAME.rpg.dialogs[d.altDialog];
  }
  rpg.mode = "dialog";
  rpg.dialog = { data: d, lineIdx: 0, charIdx: 0 };
  rpgPlayBeep(620, 0.05, "square", 0.05);
}

function rpgFinishDialog() {
  const d = rpg.dialog.data;
  rpg.dialog = null;
  rpg.mode = "explore";
  if (d.setFlag) rpg.flags[d.setFlag] = true;
  if (d.unlockJob) {
    const j = rpgGetJob(d.unlockJob);
    if (j && !j.unlocked) {
      j.unlocked = true;
      rpgToast("MIXTAPE UNLOCKED: " + j.name + "!");
    }
  }
  if (d.recruit) {
    const p = rpg.party.find(m => m.id === d.recruit);
    if (p && !p.recruited) {
      p.recruited = true;
      const st = rpgEffStats(p);
      p.hp = st.maxHp; p.mp = st.maxMp;
      rpgToast(p.name + " JOINED THE SQUAD!");
    }
  }
  if (d.giveItem) {
    const it = rpg.items.find(i => i.id === d.giveItem);
    if (it) {
      it.qty = (it.qty || 0) + 1;
      rpgToast("GOT " + it.name + "!");
    }
  }
  if (d.healParty) {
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
  if (d.gotoRoom != null) {
    rpgWarpTo(d.gotoRoom, null, null);
  }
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
    log: enemies.length === 1 ? (enemies[0].name + " BLOCKS THE WAY!") : "HOSTILE 90S ENCOUNTER!",
    logTimer: 90,
    popups: [],
    rewards: null,
  };
  if (enc.music >= 0) selectMusic(enc.music);
  rpgPlayBeep(220, 0.12, "sawtooth", 0.08);
}

function rpgBattlePopup(x, y, text, color) {
  if (!rpg.battle) return;
  rpg.battle.popups.push({ x, y, text: String(text), color: color || "#ffffff", life: 42 });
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
  if (rpg.battle && rpg.battle.enc.canFlee) cmds.push({ id: "flee", label: "FLEE" });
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
  const enemyPos = (e) => ({ x: Math.floor(vw * 0.22), y: Math.floor(vh * 0.24) + e.uid * 26 });
  const allyPos = (a) => ({ x: Math.floor(vw * 0.72), y: Math.floor(vh * 0.20) + a.idx * 22 });

  if (act.type === "fight") {
    const tgt = b.enemies[targetIdx] && b.enemies[targetIdx].hp > 0 ? b.enemies[targetIdx] : aliveEnemies[0];
    if (!tgt) return;
    const dmg = Math.max(2, st.atk * 2 - tgt.def + Math.floor(Math.random() * 5));
    tgt.hp = Math.max(0, tgt.hp - dmg);
    tgt.flash = 14;
    const p = enemyPos(tgt);
    rpgBattlePopup(p.x, p.y, "-" + dmg, "#ffcd75");
    b.log = m.name + (m.id === "yak_boy" ? " RAMS " : " HITS ") + tgt.name + " FOR " + dmg + "!";
    rpgPlayBeep(300, 0.08, "square", 0.07);
  } else if (act.type === "flee") {
    if (Math.random() < 0.78) {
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
        rpgBattlePopup(p.x, p.y, "56K LAG!", "#b8a8ff");
      }
      b.log = m.name + " CAST " + sk.name + "!";
    } else if (sk.kind === "steal") {
      const e = b.enemies[targetIdx] && b.enemies[targetIdx].hp > 0 ? b.enemies[targetIdx] : aliveEnemies[0];
      if (e) {
        const dmg = Math.max(2, Math.floor(st.atk * 1.2 + sk.power * 0.4) - e.def);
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
        const dmg = Math.max(3, Math.floor(base - e.def * (sk.kind.includes("magic") ? 0.5 : 0.9) + Math.random() * 5));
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
  const tgt = aliveAllies[Math.floor(Math.random() * aliveAllies.length)];
  const tst = rpgEffStats(tgt.member);
  let dmg = Math.max(1, enemy.atk * 2 - tst.def + Math.floor(Math.random() * 4));
  let moveName = "ATTACKS";
  if (enemy.skills.length && Math.random() < 0.35) {
    const sid = enemy.skills[Math.floor(Math.random() * enemy.skills.length)];
    const sk = RETRO_GAME.rpg.skills[sid];
    if (sk) {
      moveName = "USES " + sk.name + " ON";
      dmg = Math.max(2, Math.floor(enemy.atk * 1.4 + sk.power * 0.55 - tst.def * 0.7));
    }
  }
  tgt.member.hp = Math.max(0, tgt.member.hp - dmg);
  tgt.flash = 14;
  const vw = activeChipset.width, vh = activeChipset.height;
  rpgBattlePopup(Math.floor(vw * 0.72), Math.floor(vh * 0.20) + tgt.idx * 22, "-" + dmg, "#ff595e");
  b.log = enemy.name + " " + moveName + " " + tgt.member.name + " (" + dmg + ")!";
  rpgPlayBeep(150, 0.09, "sawtooth", 0.07);
  rpgCheckBattleOutcome();
}

function rpgCheckBattleOutcome() {
  const b = rpg.battle;
  if (!b || b.phase !== "active") return;
  if (b.enemies.every(e => e.hp <= 0)) {
    b.phase = "victory";
    let xp = 0, jp = 0, gold = 0;
    for (const e of b.enemies) { xp += e.xp; jp += e.jp; gold += e.gold; }
    rpg.gold += gold;
    const lvUps = [];
    for (const a of b.allies) {
      if (a.member.hp <= 0) a.member.hp = 1;
      a.member.xp += xp;
      a.member.jobJp[a.member.job] = (a.member.jobJp[a.member.job] || 0) + jp;
      while (a.member.xp >= a.member.nextXp) {
        a.member.xp -= a.member.nextXp;
        a.member.level++;
        a.member.nextXp = Math.floor(a.member.nextXp * 1.45);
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
    b.log = "THE SQUAD WIPED OUT...";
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

  // --- NINJA GAIDEN-STYLE CUTSCENE MODE ---
  if (rpg.mode === "cutscene" && rpg.cutscene) {
    const cs = rpg.cutscene;
    cs.tick++;
    const panel = cs.data.panels[cs.panelIdx];
    if (!panel) { rpgFinishCutscene(); return; }
    const line = panel.lines[cs.lineIdx] || "";
    if (pressed.start && cs.tick > 15) {
      rpgPlayBeep(680, 0.05, "square", 0.05);
      rpgFinishCutscene();
      return;
    }
    if (cs.charIdx < line.length) {
      cs.charIdx += 2;
      if (pressed.a) cs.charIdx = line.length;
    } else if (pressed.a || pressed.b) {
      rpgPlayBeep(600, 0.05, "square", 0.05);
      if (cs.lineIdx + 1 < panel.lines.length) {
        cs.lineIdx++;
        cs.charIdx = 0;
      } else if (cs.panelIdx + 1 < cs.data.panels.length) {
        cs.panelIdx++;
        cs.lineIdx = 0;
        cs.charIdx = 0;
        cs.tick = 0;
        if (cs.data.panels[cs.panelIdx].art === "trouble_descends") rpgPlayBeep(120, 0.16, "sawtooth", 0.08);
        if (cs.data.panels[cs.panelIdx].art === "yak_closeup") rpgPlayBeep(220, 0.12, "square", 0.07);
      } else {
        rpgFinishCutscene();
      }
    }
    return;
  }

  // --- DIALOG MODE ---
  if (rpg.mode === "dialog" && rpg.dialog) {
    const line = rpg.dialog.data.lines[rpg.dialog.lineIdx] || "";
    if (rpg.dialog.charIdx < line.length) {
      rpg.dialog.charIdx += 2;
      if (pressed.a || pressed.start) rpg.dialog.charIdx = line.length;
    } else if (pressed.a || pressed.start || pressed.b) {
      rpgPlayBeep(660, 0.04, "square", 0.05);
      if (rpg.dialog.lineIdx + 1 < rpg.dialog.data.lines.length) {
        rpg.dialog.lineIdx++;
        rpg.dialog.charIdx = 0;
      } else {
        rpgFinishDialog();
      }
    }
    return;
  }

  // --- PARTY / JOBS MENU MODE ---
  if (rpg.mode === "menu" && rpg.menu) {
    const mm = rpg.menu;
    const party = rpgRecruitedParty();
    const unlockedJobs = rpg.jobs.filter(j => j.unlocked);
    if (pressed.select && !mm.choosing && !mm.itemTarget) {
      rpg.mode = "explore"; rpg.menu = null; playPauseChime(false); return;
    }
    if (!mm.choosing && !mm.itemTarget) {
      if (pressed.left) { mm.tab = (mm.tab + 2) % 3; mm.cursor = 0; rpgPlayBeep(520, 0.04); }
      if (pressed.right) { mm.tab = (mm.tab + 1) % 3; mm.cursor = 0; rpgPlayBeep(520, 0.04); }
      if (pressed.b) { rpg.mode = "explore"; rpg.menu = null; playPauseChime(false); return; }
    }
    if (mm.tab === 0) {
      // JOBS tab
      if (!mm.choosing) {
        if (pressed.up) { mm.memberIdx = (mm.memberIdx + party.length - 1) % party.length; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.memberIdx = (mm.memberIdx + 1) % party.length; rpgPlayBeep(500, 0.03); }
        if (pressed.a || pressed.start) { mm.choosing = true; mm.slot = 0; mm.cursor = 0; rpgPlayBeep(680, 0.05); }
      } else {
        const m = party[mm.memberIdx];
        if (pressed.left || pressed.right) { mm.slot = 1 - mm.slot; rpgPlayBeep(540, 0.03); }
        if (pressed.up) { mm.cursor = (mm.cursor + unlockedJobs.length - 1) % unlockedJobs.length; rpgPlayBeep(500, 0.03); }
        if (pressed.down) { mm.cursor = (mm.cursor + 1) % unlockedJobs.length; rpgPlayBeep(500, 0.03); }
        if (pressed.b) { mm.choosing = false; rpgPlayBeep(360, 0.04); }
        if (pressed.a || pressed.start) {
          const picked = unlockedJobs[mm.cursor];
          if (picked && m) {
            if (mm.slot === 0) {
              m.job = picked.id;
              const st = rpgEffStats(m);
              m.hp = Math.min(m.hp, st.maxHp); m.mp = Math.min(m.mp, st.maxMp);
              rpgToast(m.name + " -> " + picked.name + "!");
            } else {
              m.subJob = picked.id === m.job ? null : picked.id;
              rpgToast(m.name + " SUB: " + (m.subJob ? picked.command : "NONE"));
            }
            mm.choosing = false;
          }
        }
      }
    } else if (mm.tab === 1) {
      // ITEMS tab
      const usable = rpg.items.filter(it => it.qty > 0 && it.kind !== "key");
      if (!mm.itemTarget) {
        if (usable.length) {
          if (pressed.up) { mm.cursor = (mm.cursor + usable.length - 1) % usable.length; rpgPlayBeep(500, 0.03); }
          if (pressed.down) { mm.cursor = (mm.cursor + 1) % usable.length; rpgPlayBeep(500, 0.03); }
          if (pressed.a || pressed.start) { mm.itemTarget = true; mm.memberIdx = 0; rpgPlayBeep(660, 0.04); }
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

    // Active ATB gauge ticks for all alive combatants!
    for (const a of b.allies) {
      if (a.member.hp <= 0) continue;
      if (a.atb < 100) {
        const spd = rpgEffStats(a.member).spd;
        const mult = a.status === "haste" ? 1.55 : (a.status === "slow" ? 0.55 : 1.0);
        a.atb = Math.min(100, a.atb + (spd + 4) * 0.085 * mult);
        if (a.atb >= 100 && !b.readyQueue.includes(a) && b.activeAlly !== a) {
          b.readyQueue.push(a);
          rpgPlayBeep(720, 0.04, "triangle", 0.05);
        }
      }
    }
    for (const e of b.enemies) {
      if (e.hp <= 0) continue;
      const mult = e.status === "slow" ? 0.5 : (e.status === "haste" ? 1.45 : 1.0);
      e.atb = Math.min(100, e.atb + (e.spd + 3) * 0.072 * mult);
      if (e.atb >= 100) {
        rpgEnemyAct(e);
        if (b.phase !== "active") return;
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
      const usable = rpg.items.filter(it => it.qty > 0 && it.kind !== "key");
      if (pressed.b || !usable.length) { b.subMenu = "main"; rpgPlayBeep(360, 0.04); return; }
      if (pressed.up) { b.subCursor = (b.subCursor + usable.length - 1) % usable.length; rpgPlayBeep(500, 0.03); }
      if (pressed.down) { b.subCursor = (b.subCursor + 1) % usable.length; rpgPlayBeep(500, 0.03); }
      if (pressed.a || pressed.start) {
        b.pendingAction = { type: "item", item: usable[b.subCursor], targetSide: "ally" };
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
  if (pressed.select) {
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
  if (dx !== 0 && canStand(player.x + dx, player.y)) player.x += dx;
  if (dy !== 0 && canStand(player.x, player.y + dy)) player.y += dy;

  // Check warp / encounter / talkable actors
  let nearestTalk = null, bestDist = 18;
  for (const ent of state.entities) {
    if (!ent.active || ent === player) continue;
    const edef = RETRO_GAME.actors[ent.def];
    const hook = rpgActorHook(edef);
    if (!hook) continue;
    const dist = Math.hypot((ent.x + 4) - (player.x + 4), (ent.y + 4) - (player.y + 4));
    if (hook.warpRoom != null && dist < 7 && rpg.warpCooldown === 0) {
      rpgWarpTo(hook.warpRoom, hook.warpX, hook.warpY);
      return;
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
  rpg.nearestTalk = nearestTalk;
  if ((pressed.a || pressed.start) && nearestTalk) {
    rpgOpenDialog(nearestTalk);
    return;
  }

  // Random encounter check on encounter tiles (or walkable floor if room has encounterRate)
  if (player.moving) {
    const meta = RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[room.name];
    if (meta && meta.encounter && meta.encounterRate > 0) {
      const f = tileFlagsAt(player.x + 4, player.y + 4);
      const roomHasEncTiles = room.coll.some(c => (c & COLL_ENCOUNTER) !== 0);
      if (!roomHasEncTiles || (f & COLL_ENCOUNTER)) {
        rpg.stepAccum++;
        if (rpg.stepAccum > 55 && Math.random() * 1000 < meta.encounterRate) {
          rpg.stepAccum = 0;
          rpg.pendingEnc = meta.encounter;
          rpg.encFlash = 18;
          rpgPlayBeep(260, 0.14, "sawtooth", 0.08);
        }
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

function rpgDrawScaledSprite(spriteName, spriteTile, palSlot, dx, dy, scale, cols, flipX) {
  const pal = (cols.slots && cols.slots[palSlot & 3]) || (palSlot === 1 ? cols.p1 : cols.p0);
  const ovs = RETRO_GAME.spriteOverrides || {};
  const ov = ovs[spriteName + "/" + activeChipset.id]
    || (activeChipset.is16Bit ? ovs[spriteName + "/16bit"] : null)
    || ovs[spriteName];
  if (ov) {
    const effScale = ov.w >= 16 ? Math.max(1, scale * 0.65) : scale;
    const isGb = activeChipset.id === "gb";
    for (let y = 0; y < ov.h; y++) {
      for (let x = 0; x < ov.w; x++) {
        const sx = flipX ? (ov.w - 1 - x) : x;
        const hex = ov.px[y * ov.w + sx];
        if (hex) {
          ctx.fillStyle = isGb ? (pal[2] || "#8bac0f") : hex;
          ctx.fillRect(Math.floor(dx + x * effScale), Math.floor(dy + y * effScale), Math.ceil(effScale), Math.ceil(effScale));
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
          ctx.fillStyle = isGb ? (pal[2] || "#8bac0f") : hex;
          ctx.fillRect(ox + px * sc, oy + py * sc, sc, sc);
        }
      }
    }
  } else {
    rpgDrawScaledSprite(member.spriteName, member.spriteTile, member.palSlot, x + 4, y + 4, Math.max(1, Math.floor((boxSize - 8) / 8)), cols, false);
  }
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
  ctx.fillText(compact ? (rpg.gold + "G [M]") : (rpg.gold + "G [M:JOBS]"), vw - 3, 10);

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

  // Dialog Box
  if (rpg.mode === "dialog" && rpg.dialog) {
    const bh = compact ? 38 : 46;
    const by = vh - bh - 4;
    rpgDrawBox(4, by, vw - 8, bh, cols.p0[3]);
    const full = rpg.dialog.data.lines[rpg.dialog.lineIdx] || "";
    const vis = full.slice(0, rpg.dialog.charIdx);
    const maxChars = compact ? Math.max(22, Math.floor((vw - 18) / 4.2)) : Math.max(24, Math.floor((vw - 24) / 5.4));
    const wrapped = rpgWrapText(vis, maxChars).slice(0, 3);
    ctx.fillStyle = "#edf2ff";
    ctx.font = compact ? "6px monospace" : "8px monospace";
    ctx.textAlign = "left";
    const lh = compact ? 9 : 11;
    wrapped.forEach((ln, i) => ctx.fillText(ln, 9, by + (compact ? 11 : 13) + i * lh));
    if (rpg.dialog.charIdx >= full.length && (state.frame & 16)) {
      ctx.fillStyle = "#ffcd75";
      ctx.textAlign = "right";
      ctx.fillText("v", vw - 9, by + bh - 5);
    }
  }
}

function rpgRenderBattle(cols, vw, vh) {
  const b = rpg.battle;
  const compact = vw < 210;
  const shortH = vh <= 165;
  // 90s Synth-Grid Battle Backdrop + Twinkling Starfield
  const grad = ctx.createLinearGradient(0, 0, 0, vh);
  grad.addColorStop(0, "#0e0824");
  grad.addColorStop(0.55, "#1f1848");
  grad.addColorStop(1, "#0b0d18");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, vw, vh);
  for (let s = 0; s < 14; s++) {
    const sx = (s * 47 + 13) % vw;
    const sy = 18 + ((s * 29) % Math.max(20, Math.floor(vh * 0.28)));
    ctx.fillStyle = ((state.frame + s * 7) & 32) ? "rgba(255,255,255,0.55)" : "rgba(115,239,247,0.35)";
    ctx.fillRect(sx, sy, 1, 1);
  }
  ctx.strokeStyle = "rgba(115, 239, 247, 0.16)";
  ctx.lineWidth = 1;
  const boxH = shortH ? 46 : 54;
  const boxY = vh - boxH - 3;
  for (let y = Math.floor(vh * 0.42); y < boxY; y += 10) {
    ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(vw, y); ctx.stroke();
  }

  // Top Battle Log Bar
  const logH = compact ? 13 : 16;
  rpgDrawBox(3, 3, vw - 6, logH, cols.p0[3]);
  ctx.fillStyle = "#ffcd75";
  ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
  ctx.textAlign = "center";
  const maxLog = Math.max(20, Math.floor((vw - 12) / (compact ? 4.2 : 5.2)));
  ctx.fillText(b.log.slice(0, maxLog), vw / 2, compact ? 12 : 14);

  // Enemies (left)
  const sprScale = compact ? 1.5 : 2;
  const eStep = shortH ? 20 : 28;
  const eTop = logH + (shortH ? 8 : 18);
  b.enemies.forEach((e, idx) => {
    if (e.hp <= 0) return;
    const ex = Math.floor(vw * 0.10) + (e.lunge > 0 ? 6 : 0);
    const ey = eTop + idx * eStep + Math.floor(Math.sin(state.frame * 0.08 + idx) * 1.2);
    if ((e.flash & 2) === 0) {
      rpgDrawScaledSprite(e.spriteName, e.spriteTile, e.palSlot, ex, ey, sprScale, cols, false);
    } else {
      // Crisp arcade slash streak on hit
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 1.5;
      ctx.beginPath(); ctx.moveTo(ex - 2, ey + 14); ctx.lineTo(ex + 16, ey - 2); ctx.stroke();
    }
    const lblX = ex + Math.ceil(8 * sprScale) + 6;
    ctx.fillStyle = "#edf2ff";
    ctx.font = compact ? "6px monospace" : "7px monospace";
    ctx.textAlign = "left";
    ctx.fillText(e.name.slice(0, compact ? 8 : 12), lblX, ey + 6);
    const hpW = compact ? 28 : 38;
    const hpRatio = Math.max(0, e.hp / e.maxHp);
    ctx.fillStyle = "#2b1b2e";
    ctx.fillRect(lblX, ey + 8, hpW, 3);
    ctx.fillStyle = hpRatio > 0.5 ? (e.boss ? "#ff4d6d" : "#4ae396") : (hpRatio > 0.25 ? "#ffcd75" : "#ff3b5c");
    ctx.fillRect(lblX, ey + 8, Math.ceil(hpW * hpRatio), 3);
    if (b.subMenu === "target" && b.pendingAction.targetSide === "enemy" && b.targetCursor === idx) {
      ctx.fillStyle = "#ffcd75";
      ctx.fillText(">", ex - 6, ey + 8);
    }
  });

  // Party (right)
  const aStep = shortH ? 16 : 23;
  const aTop = logH + (shortH ? 6 : 14);
  b.allies.forEach((a, idx) => {
    const ax = Math.floor(vw * (compact ? 0.78 : 0.78)) - (a.lunge > 0 ? 8 : 0);
    const ay = aTop + idx * aStep;
    const job = rpgGetJob(a.member.job);
    if (a.member.hp <= 0) ctx.globalAlpha = 0.35;
    if ((a.flash & 2) === 0) rpgDrawScaledSprite(a.member.spriteName, a.member.spriteTile, a.member.palSlot, ax, ay, sprScale, cols, true);
    ctx.globalAlpha = 1;
    const badgeX = ax + Math.ceil(8 * sprScale) + 1;
    ctx.fillStyle = job ? job.accent : "#73eff7";
    ctx.fillRect(badgeX, ay + 1, 2, Math.ceil(6 * sprScale));
    if (b.activeAlly === a) {
      ctx.fillStyle = "#ffcd75";
      ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
      ctx.fillText("<", badgeX + 4, ay + 8);
    }
    if (b.subMenu === "target" && b.pendingAction.targetSide === "ally" && b.targetCursor === idx) {
      ctx.fillStyle = "#4ae396";
      ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
      ctx.fillText(">", ax - 7, ay + 8);
    }
  });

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
    const usable = rpg.items.filter(it => it.qty > 0 && it.kind !== "key");
    if (!usable.length) {
      ctx.fillStyle = "#8ea0c4";
      ctx.fillText("EMPTY [B]", 7, boxY + 22);
    } else {
      usable.slice(0, 4).forEach((it, i) => {
        ctx.fillStyle = i === b.subCursor ? "#ffcd75" : "#edf2ff";
        ctx.fillText((i === b.subCursor ? ">" : " ") + it.name.slice(0, compact ? 6 : 9) + "x" + it.qty, 6, boxY + 10 + i * cStep);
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
  const tabs = ["JOBS", "ITEM", "TEAM"];
  const tabStep = compact ? 38 : 56;
  ctx.font = compact ? "bold 6px monospace" : "bold 8px monospace";
  tabs.forEach((t, i) => {
    ctx.fillStyle = i === mm.tab ? "#ffcd75" : "#8ea0c4";
    ctx.textAlign = "left";
    ctx.fillText((i === mm.tab ? "[" + t + "]" : " " + t + " "), 8 + i * tabStep, 26);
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
      ctx.fillText(compact ? "SWAP MIXTAPE JOB:" : "PICK MEMBER TO SWAP MIXTAPE JOB:", 9, 40);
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
      ctx.fillText((compact ? m.name.slice(0, 5) : m.name) + " " + (mm.slot === 0 ? "[MAIN]" : "[SUB]") + " L/R", 9, 40);
      const maxRows = compact ? 6 : 7;
      unlockedJobs.slice(0, maxRows).forEach((j, i) => {
        const y = 51 + i * lineH;
        const jp = (m.jobJp && m.jobJp[j.id]) || 0;
        ctx.fillStyle = i === mm.cursor ? "#ffcd75" : "#edf2ff";
        ctx.fillText((i === mm.cursor ? ">" : " ") + j.name.slice(0, compact ? 10 : 12).padEnd(compact ? 10 : 12, " ") + " JP:" + jp, 9, y);
      });
      const sel = unlockedJobs[mm.cursor];
      if (sel) {
        ctx.fillStyle = "#73eff7";
        ctx.fillText("HP:" + (sel.hp >= 0 ? "+" : "") + sel.hp + " AT:" + (sel.atk >= 0 ? "+" : "") + sel.atk + " SP:" + (sel.spd >= 0 ? "+" : "") + sel.spd, 9, vh - 10);
      }
    }
  } else if (mm.tab === 1) {
    const usable = rpg.items.filter(it => it.qty > 0 && it.kind !== "key");
    if (!usable.length) {
      ctx.fillStyle = "#8ea0c4";
      ctx.fillText("BACKPACK EMPTY!", 10, 50);
    } else if (!mm.itemTarget) {
      usable.slice(0, 6).forEach((it, i) => {
        ctx.fillStyle = i === mm.cursor ? "#ffcd75" : "#edf2ff";
        ctx.fillText((i === mm.cursor ? ">" : " ") + it.name + " x" + it.qty + " (+" + it.power + ")", 9, 46 + i * (lineH + 1));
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
  } else {
    const pBox = compact ? 18 : 22;
    party.forEach((m, i) => {
      const st = rpgEffStats(m);
      const y = 36 + i * (compact ? 21 : 26);
      rpgDrawPortrait(m, 9, y, pBox, cols);
      const tx = 13 + pBox;
      ctx.fillStyle = "#ffcd75";
      ctx.fillText(m.name.slice(0, 7) + " L" + m.level + " XP:" + m.xp + "/" + m.nextXp, tx, y + 8);
      ctx.fillStyle = "#edf2ff";
      ctx.fillText("HP:" + m.hp + "/" + st.maxHp + " A:" + st.atk + " D:" + st.def + " S:" + st.spd, tx, y + (compact ? 16 : 18));
    });
    const keys = rpg.items.filter(it => it.qty > 0 && it.kind === "key");
    if (keys.length) {
      ctx.fillStyle = "#4ae396";
      ctx.fillText("KEY:" + keys.map(k => k.name).join(",").slice(0, compact ? 24 : 38), 9, vh - 10);
    }
  }
}

function rpgRenderCutscene(cols, vw, vh) {
  const cs = rpg.cutscene;
  const panel = cs.data.panels[cs.panelIdx];
  const compact = vw < 210;
  const is16 = !!activeChipset.is16Bit;
  const isGb = activeChipset.id === "gb";
  const t = cs.tick;

  // Classic Ninja Gaiden black cinema letterbox frame
  ctx.fillStyle = "#04050a";
  ctx.fillRect(0, 0, vw, vh);
  const topBar = compact ? 14 : 22;
  const botBar = compact ? 42 : 54;
  const artY = topBar;
  const artH = vh - topBar - botBar;

  // Era-tuned palettes: 16-bit SNES/Genesis rich vs 8-bit NES high-contrast comic vs GB 4-shade olive
  const P = isGb ? {
    sky0: "#0f380f", sky1: "#306230", sky2: "#8bac0f", wall: "#306230", floor: "#0f380f",
    fur: "#306230", furMid: "#8bac0f", furHi: "#9bbc0f", horn: "#9bbc0f", hornSh: "#8bac0f",
    shirt: "#8bac0f", shirtDk: "#306230", accent: "#9bbc0f", beam: "#9bbc0f",
    glow: "#8bac0f", dark: "#0f380f", white: "#9bbc0f", metal: "#8bac0f"
  } : (is16 ? {
    sky0: "#0b0724", sky1: "#211452", sky2: "#442378", wall: "#241944", floor: "#140e2a",
    fur: "#542e1c", furMid: "#7d492d", furHi: "#ba7a4c", horn: "#fff6dc", hornSh: "#c9b086",
    shirt: "#e63956", shirtDk: "#8c1d36", accent: "#ffd166", beam: "#4ef2ff",
    glow: "#f048a0", dark: "#090616", white: "#ffffff", metal: "#8ca0c0"
  } : {
    sky0: "#080c24", sky1: "#182874", sky2: "#3048a8", wall: "#162054", floor: "#0c1028",
    fur: "#6c2418", furMid: "#a84424", furHi: "#dc783c", horn: "#f8e8b0", hornSh: "#b89050",
    shirt: "#d82444", shirtDk: "#781028", accent: "#f8c838", beam: "#58e8f8",
    glow: "#e83888", dark: "#080814", white: "#f8f8ff", metal: "#8898b8"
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
      // Authentic 8-bit checkerboard dither seam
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

  const cx = Math.floor(vw / 2);
  const cy = artY + Math.floor(artH / 2);
  const pan = Math.min(8, Math.floor(t * 0.08));

  if (panel.art === "messy_room") {
    // === PANEL 1: ROCKER YAK IN HIS GLORIOUSLY MESSY 1996 BEDROOM ===
    const flY = artY + Math.floor(artH * 0.65);
    fillSky(artY, flY - artY, P.wall, P.sky1, P.floor);
    // Floor carpet with 90s geometric specks
    ctx.fillStyle = P.floor;
    ctx.fillRect(0, flY, vw, artY + artH - flY);
    ctx.fillStyle = P.dark;
    ctx.fillRect(0, flY - 2, vw, 3);
    ctx.fillStyle = P.glow;
    ctx.fillRect(0, flY - 1, vw, 1);
    for (let i = 0; i < 14; i++) {
      ctx.fillStyle = (i & 1) ? P.glow : P.beam;
      ctx.fillRect((i * 23 + 7) % vw, flY + 5 + ((i * 11) % Math.max(8, artH - (flY - artY) - 8)), 2, 1);
    }

    // Starry Bedroom Window (center-left) with crescent moon & moonlight cone
    const winX = Math.floor(vw * 0.06) - Math.floor(pan * 0.4), winY = artY + 8;
    const winW = compact ? 28 : 40, winH = compact ? 26 : 36;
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
      ctx.fillStyle = "rgba(115, 239, 247, 0.08)";
      ctx.beginPath();
      ctx.moveTo(winX, winY + winH); ctx.lineTo(winX + winW, winY + winH);
      ctx.lineTo(winX + winW + 24, artY + artH); ctx.lineTo(winX + 6, artY + artH);
      ctx.fill();
    }

    // 90s Rock Band Poster on wall (between window and TV)
    const pX = Math.floor(vw * 0.49), pY = artY + 7;
    ctx.fillStyle = P.dark; ctx.fillRect(pX, pY, 26, 30);
    ctx.strokeStyle = P.accent; ctx.lineWidth = 1; ctx.strokeRect(pX + 0.5, pY + 0.5, 25, 29);
    ctx.fillStyle = P.glow; ctx.fillRect(pX + 3, pY + 4, 20, 4);
    // Lightning bolt emblem on poster
    ctx.fillStyle = P.accent;
    ctx.fillRect(pX + 12, pY + 10, 5, 4); ctx.fillRect(pX + 9, pY + 14, 7, 4); ctx.fillRect(pX + 11, pY + 18, 4, 6);

    // Chunky 90s CRT TV on milk-crate stand (right) + phosphor glow + controller cord
    const tvX = Math.floor(vw * 0.68) + Math.floor(pan * 0.3), tvY = flY - 30;
    const tvW = compact ? 34 : 44, tvH = compact ? 24 : 30;
    if (is16) {
      ctx.fillStyle = "rgba(78, 242, 255, 0.14)";
      ctx.fillRect(tvX - 10, tvY - 4, tvW + 14, tvH + 14);
    }
    ctx.fillStyle = P.dark; ctx.fillRect(tvX, tvY, tvW, tvH);
    ctx.fillStyle = P.metal; ctx.fillRect(tvX + 1, tvY + 1, tvW - 2, tvH - 2);
    ctx.fillStyle = P.dark; ctx.fillRect(tvX + 3, tvY + 3, tvW - 10, tvH - 6);
    ctx.fillStyle = (t & 4) ? P.beam : P.accent;
    ctx.fillRect(tvX + 4, tvY + 4, tvW - 12, tvH - 8);
    // Rolling CRT scanline bar
    ctx.fillStyle = P.white;
    const scanY = tvY + 4 + ((t >> 1) % Math.max(4, tvH - 10));
    ctx.fillRect(tvX + 4, scanY, tvW - 12, 2);
    ctx.fillStyle = P.dark;
    for (let sy = tvY + 6; sy < tvY + tvH - 4; sy += 3) ctx.fillRect(tvX + 4, sy, tvW - 12, 1);
    // Dials & red power LED
    ctx.fillStyle = P.dark; ctx.fillRect(tvX + tvW - 5, tvY + 5, 3, 3); ctx.fillRect(tvX + tvW - 5, tvY + 10, 3, 3);
    ctx.fillStyle = P.shirt; ctx.fillRect(tvX + tvW - 5, tvY + tvH - 6, 2, 2);
    // Rabbit-ear antennas
    ctx.strokeStyle = P.white; ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(tvX + Math.floor(tvW * 0.4), tvY); ctx.lineTo(tvX + Math.floor(tvW * 0.2), tvY - 10);
    ctx.moveTo(tvX + Math.floor(tvW * 0.55), tvY); ctx.lineTo(tvX + Math.floor(tvW * 0.8), tvY - 10);
    ctx.stroke();
    // Tangled controller cord + gamepad on carpet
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
    // Shoebox holding the 4 Lost Floppies (3.5" disks sticking out!)
    const sbX = Math.floor(vw * 0.50), sbY = flY + 7;
    ctx.fillStyle = P.dark; ctx.fillRect(sbX - 1, sbY - 1, 22, 11);
    ctx.fillStyle = P.furHi; ctx.fillRect(sbX, sbY, 20, 9);
    for (let d = 0; d < 4; d++) {
      ctx.fillStyle = (d & 1) ? P.beam : P.glow;
      ctx.fillRect(sbX + 2 + d * 4, sbY - 4, 3, 5);
      ctx.fillStyle = P.white;
      ctx.fillRect(sbX + 3 + d * 4, sbY - 3, 1, 2);
    }
    // Dual-Deck 90s Boombox with pulsing speakers & floating notes
    const bx = Math.floor(vw * 0.72), by = flY + 7;
    const pulse = (t & 8) ? 1 : 0;
    ctx.fillStyle = P.dark; ctx.fillRect(bx - 1, by - 3, 28, 15);
    ctx.fillStyle = P.metal; ctx.fillRect(bx, by, 26, 11);
    ctx.fillStyle = P.dark; ctx.fillRect(bx + 5, by - 2, 16, 2);
    ctx.fillStyle = P.dark;
    ctx.fillRect(bx + 2 - pulse, by + 2 - pulse, 6 + pulse * 2, 6 + pulse * 2);
    ctx.fillRect(bx + 18 - pulse, by + 2 - pulse, 6 + pulse * 2, 6 + pulse * 2);
    ctx.fillStyle = P.beam;
    ctx.fillRect(bx + 4, by + 4, 2, 2); ctx.fillRect(bx + 20, by + 4, 2, 2);
    ctx.fillStyle = P.glow; ctx.fillRect(bx + 10, by + 3, 6, 4);
    const noteY = by - 5 - ((t >> 2) % 16);
    ctx.fillStyle = P.accent;
    ctx.fillRect(bx + 10, noteY, 3, 3); ctx.fillRect(bx + 12, noteY - 5, 1, 6); ctx.fillRect(bx + 12, noteY - 5, 4, 2);

    // DETAILED ROCKER YAK BOY with Flying-V Guitar (center-left hero!)
    const yx = Math.floor(vw * 0.27), yy = flY - 36;
    const bob = (t & 16) ? -1 : 0;
    const strum = (t & 8) ? 1 : 0;
    // Sweeping Curved Horns with shadow grooves
    ctx.fillStyle = P.dark;
    ctx.fillRect(yx - 14, yy - 7 + bob, 10, 12); ctx.fillRect(yx + 24, yy - 7 + bob, 10, 12);
    ctx.fillStyle = P.horn;
    ctx.fillRect(yx - 13, yy - 6 + bob, 4, 7); ctx.fillRect(yx - 10, yy - 1 + bob, 8, 5);
    ctx.fillRect(yx + 29, yy - 6 + bob, 4, 7); ctx.fillRect(yx + 22, yy - 1 + bob, 8, 5);
    ctx.fillStyle = P.hornSh;
    ctx.fillRect(yx - 10, yy + 2 + bob, 6, 2); ctx.fillRect(yx + 24, yy + 2 + bob, 6, 2);
    // Shaggy Head & Layered Rocker Mane
    ctx.fillStyle = P.dark; ctx.fillRect(yx - 5, yy - 1 + bob, 30, 24);
    ctx.fillStyle = P.fur; ctx.fillRect(yx - 4, yy + bob, 28, 22);
    ctx.fillStyle = P.furMid; ctx.fillRect(yx - 2, yy + 1 + bob, 24, 9);
    if (is16) { ctx.fillStyle = P.furHi; ctx.fillRect(yx + 1, yy + 2 + bob, 18, 4); }
    // Cool Half-Lidded Rocker Eyes + Snout
    ctx.fillStyle = P.dark; ctx.fillRect(yx + 1, yy + 9 + bob, 6, 4); ctx.fillRect(yx + 13, yy + 9 + bob, 6, 4);
    ctx.fillStyle = P.white; ctx.fillRect(yx + 2, yy + 11 + bob, 4, 2); ctx.fillRect(yx + 14, yy + 11 + bob, 4, 2);
    ctx.fillStyle = P.dark; ctx.fillRect(yx + 4, yy + 11 + bob, 2, 2); ctx.fillRect(yx + 16, yy + 11 + bob, 2, 2);
    ctx.fillStyle = P.furHi; ctx.fillRect(yx + 2, yy + 15 + bob, 16, 7);
    ctx.fillStyle = P.dark; ctx.fillRect(yx + 5, yy + 17 + bob, 3, 2); ctx.fillRect(yx + 12, yy + 17 + bob, 3, 2);
    // Plaid Flannel Torso & Denim Legs
    ctx.fillStyle = P.dark; ctx.fillRect(yx - 8, yy + 22, 36, 20);
    ctx.fillStyle = P.shirt; ctx.fillRect(yx - 7, yy + 23, 34, 18);
    ctx.fillStyle = P.shirtDk; ctx.fillRect(yx - 7, yy + 27, 34, 2); ctx.fillRect(yx - 7, yy + 34, 34, 2);
    ctx.fillStyle = P.accent; ctx.fillRect(yx + 1, yy + 23, 2, 18); ctx.fillRect(yx + 15, yy + 23, 2, 18);
    // Flying-V Electric Guitar with headstock & animated strumming!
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
    // Strumming hoof/hand
    ctx.fillStyle = P.furHi; ctx.fillRect(yx + 3, yy + 30 + strum, 6, 5);
  } else if (panel.art === "trouble_descends") {
    // === PANEL 2: MEGA-CLEAN CORP & THE REBOOTER DESCEND! ===
    const shake = (t % 14 < 4) ? ((t & 1) ? 2 : -2) : 0;
    fillSky(artY, artH, P.dark, P.sky1, P.sky2);

    // Multi-layered Storm Clouds with lit undersides
    for (let i = 0; i < 7; i++) {
      const clX = ((i * 46 + (t >> 1)) % (vw + 70)) - 40;
      const clY = artY + 4 + (i % 3) * 9;
      ctx.fillStyle = P.dark; ctx.fillRect(clX, clY, 48, 12);
      ctx.fillStyle = P.sky1; ctx.fillRect(clX + 3, clY + 2, 42, 8);
      if (is16) { ctx.fillStyle = P.sky2; ctx.fillRect(clX + 6, clY + 8, 36, 3); }
    }

    // Forked Jagged Lightning Bolts + Thunder Flash!
    const boltPhase = t % 42;
    if (boltPhase < 6) {
      if (boltPhase < 2) {
        ctx.fillStyle = "rgba(255,255,255,0.42)";
        ctx.fillRect(0, artY, vw, artH);
      }
      const bx = (t % 84 < 42) ? Math.floor(vw * 0.22) : Math.floor(vw * 0.78);
      ctx.strokeStyle = P.white; ctx.lineWidth = is16 ? 2 : 1.5;
      ctx.beginPath();
      ctx.moveTo(bx, artY); ctx.lineTo(bx - 8, artY + 18); ctx.lineTo(bx + 4, artY + 34);
      ctx.lineTo(bx - 10, artY + 56); ctx.lineTo(bx + 2, artY + 76);
      ctx.stroke();
      ctx.strokeStyle = P.beam; ctx.lineWidth = 1;
      ctx.beginPath(); ctx.moveTo(bx + 4, artY + 34); ctx.lineTo(bx + 18, artY + 50); ctx.stroke();
    }

    // Detailed Mega-Clean Rebooter Orbital Satellite Ship
    const shipY = artY + Math.min(Math.floor(artH * 0.18), Math.floor(t * 0.9)) + shake;
    // Solar / Dish Wings
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 46, shipY + 5, 92, 10);
    ctx.fillStyle = P.metal; ctx.fillRect(cx - 44, shipY + 6, 88, 8);
    ctx.fillStyle = P.beam; ctx.fillRect(cx - 42, shipY + 8, 14, 4); ctx.fillRect(cx + 28, shipY + 8, 14, 4);
    // Armored Central Hull + Glowing Core Lens
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 26, shipY, 52, 20);
    ctx.fillStyle = P.glow; ctx.fillRect(cx - 22, shipY + 2, 44, 15);
    ctx.fillStyle = P.metal; ctx.fillRect(cx - 18, shipY + 4, 36, 11);
    ctx.fillStyle = (t & 4) ? P.white : P.beam;
    ctx.fillRect(cx - 10, shipY + 6, 20, 7);
    ctx.fillStyle = P.accent; ctx.fillRect(cx - 4, shipY + 17, 8, 4);

    // Blinding Multi-Layer Vacuum Sanitize Beam + Loot Getting Sucked Upward!
    const houseY = artY + artH - 24;
    const beamW = 12 + ((t & 4) ? 5 : 0);
    ctx.fillStyle = is16 ? "rgba(240, 72, 160, 0.28)" : P.glow;
    ctx.fillRect(cx - Math.floor(beamW * 1.7), shipY + 20, Math.floor(beamW * 3.4), houseY - shipY);
    ctx.fillStyle = is16 ? "rgba(78, 242, 255, 0.48)" : P.beam;
    ctx.fillRect(cx - Math.floor(beamW * 1.1), shipY + 20, Math.floor(beamW * 2.2), houseY - shipY);
    ctx.fillStyle = P.white;
    ctx.fillRect(cx - Math.floor(beamW * 0.4), shipY + 20, Math.floor(beamW * 0.8), houseY - shipY);

    // Tiny Floppies, Boombox & Pizza Box rising up inside the tractor beam!
    const span = Math.max(20, houseY - (shipY + 24));
    for (let k = 0; k < 4; k++) {
      const ly = houseY - ((t * 2 + k * Math.floor(span / 4)) % span);
      const lx = cx - 6 + Math.floor(Math.sin(t * 0.15 + k * 2) * 7);
      ctx.fillStyle = P.dark; ctx.fillRect(lx - 1, ly - 1, 7, 7);
      ctx.fillStyle = (k === 0) ? P.accent : ((k === 1) ? P.glow : P.beam);
      ctx.fillRect(lx, ly, 5, 5);
      ctx.fillStyle = P.white; ctx.fillRect(lx + 1, ly + 1, 2, 2);
    }

    // Hoofdale Suburban Skyline: Pine Trees, Power Poles, and Yak Boy's House!
    ctx.fillStyle = P.dark;
    ctx.fillRect(0, houseY + 12, vw, 16);
    // Pine trees left & right
    for (const tx of [Math.floor(vw * 0.12), Math.floor(vw * 0.24), Math.floor(vw * 0.78), Math.floor(vw * 0.89)]) {
      ctx.beginPath(); ctx.moveTo(tx, houseY - 8); ctx.lineTo(tx - 10, houseY + 12); ctx.lineTo(tx + 10, houseY + 12); ctx.fill();
    }
    // Yak Boy's 2-story House
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 26, houseY - 2, 52, 18);
    ctx.fillStyle = P.wall; ctx.fillRect(cx - 24, houseY, 48, 16);
    ctx.fillStyle = P.shirt;
    ctx.beginPath(); ctx.moveTo(cx - 30, houseY); ctx.lineTo(cx, houseY - 14); ctx.lineTo(cx + 30, houseY); ctx.fill();
    ctx.fillStyle = P.shirtDk; ctx.fillRect(cx + 10, houseY - 13, 6, 8); // chimney
    ctx.fillStyle = P.accent; ctx.fillRect(cx - 14, houseY + 3, 9, 7); ctx.fillRect(cx + 6, houseY + 3, 9, 7);
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 3, houseY + 6, 6, 10);
  } else {
    // === PANEL 3: CLASSIC NINJA GAIDEN DRAMATIC YAK BOY CLOSE-UP ===
    fillSky(artY, artH, P.dark, P.sky0, P.sky1);
    // Dramatic lightning strobe & high-speed anime wind lines
    if ((t % 36) < 3) {
      ctx.fillStyle = "rgba(78, 242, 255, 0.25)";
      ctx.fillRect(0, artY, vw, artH);
    }
    for (let i = 0; i < 14; i++) {
      const lx = ((i * 33 + t * 6) % (vw + 50)) - 50;
      const ly = artY + 4 + ((i * 17) % Math.max(12, artH - 8));
      ctx.fillStyle = (i & 1) ? P.beam : P.glow;
      ctx.fillRect(lx, ly, 24 + (i % 3) * 10, (i % 3 === 0) ? 2 : 1);
    }

    const hy = cy - 22;
    // Giant Sweeping Curved Horns with Ninja Gaiden split-lighting
    ctx.fillStyle = P.dark;
    ctx.fillRect(cx - 64, hy - 14, 24, 28); ctx.fillRect(cx + 40, hy - 14, 24, 28);
    ctx.fillStyle = P.horn;
    ctx.fillRect(cx - 60, hy - 12, 12, 18); ctx.fillRect(cx - 50, hy + 2, 22, 12);
    ctx.fillRect(cx + 48, hy - 12, 12, 18); ctx.fillRect(cx + 28, hy + 2, 22, 12);
    ctx.fillStyle = P.hornSh;
    ctx.fillRect(cx - 50, hy + 9, 20, 4); ctx.fillRect(cx + 30, hy + 9, 20, 4);

    // Massive Shaggy Head with Wind-Whipped Mane Strands!
    ctx.fillStyle = P.dark; ctx.fillRect(cx - 38, hy - 10, 76, 52);
    ctx.fillStyle = P.fur; ctx.fillRect(cx - 35, hy - 8, 70, 48);
    ctx.fillStyle = P.furMid; ctx.fillRect(cx - 32, hy - 6, 42, 36);
    if (is16) {
      ctx.fillStyle = P.furHi; ctx.fillRect(cx - 28, hy - 5, 32, 10);
      // Cool cyan CRT rim-light along left edge!
      ctx.fillStyle = P.beam; ctx.fillRect(cx - 35, hy - 6, 2, 42);
    }
    // Animated wind-whipping hair tufts across forehead
    for (let h = 0; h < 5; h++) {
      const sway = Math.floor(Math.sin(t * 0.25 + h) * 2);
      ctx.fillStyle = (h < 3) ? P.furHi : P.fur;
      ctx.fillRect(cx - 24 + h * 10 + sway, hy - 4, 7, 11);
    }

    // Fierce Narrowed Ninja Gaiden Eyes + Gleaming Glint Star!
    ctx.fillStyle = P.dark;
    ctx.fillRect(cx - 27, hy + 11, 21, 9);
    ctx.fillRect(cx + 6, hy + 11, 21, 9);
    // Angry slanted brows
    ctx.fillStyle = P.fur;
    ctx.fillRect(cx - 27, hy + 10, 12, 3); ctx.fillRect(cx + 15, hy + 10, 12, 3);
    ctx.fillStyle = P.white;
    ctx.fillRect(cx - 22, hy + 14, 12, 4); ctx.fillRect(cx + 10, hy + 14, 12, 4);
    ctx.fillStyle = P.glow;
    ctx.fillRect(cx - 17, hy + 14, 5, 4); ctx.fillRect(cx + 13, hy + 14, 5, 4);
    ctx.fillStyle = P.white;
    ctx.fillRect(cx - 16, hy + 15, 2, 2); ctx.fillRect(cx + 14, hy + 15, 2, 2);
    if ((t % 30) < 8) {
      // Classic anime/Ninja Gaiden eye-flash glint!
      ctx.fillStyle = P.white;
      ctx.fillRect(cx - 15, hy + 11, 1, 9); ctx.fillRect(cx - 19, hy + 15, 9, 1);
    }

    // Wide Shaggy Snout + Animated Steam Snort Puffs!
    ctx.fillStyle = P.furHi; ctx.fillRect(cx - 20, hy + 24, 40, 15);
    ctx.fillStyle = P.furMid; ctx.fillRect(cx - 20, hy + 34, 40, 5);
    ctx.fillStyle = P.dark;
    ctx.fillRect(cx - 11, hy + 28, 6, 4); ctx.fillRect(cx + 5, hy + 28, 6, 4);
    // Steam puffs drifting from nostrils
    const puff = (t >> 1) % 14;
    ctx.fillStyle = is16 ? "rgba(255,255,255,0.75)" : P.white;
    ctx.fillRect(cx - 14 - puff, hy + 31 + Math.floor(puff * 0.3), 4, 3);
    ctx.fillRect(cx + 10 + puff, hy + 31 + Math.floor(puff * 0.3), 4, 3);

    // Billowing Red Plaid Flannel Collar
    ctx.fillStyle = P.shirt; ctx.fillRect(cx - 46, hy + 40, 92, 20);
    ctx.fillStyle = P.shirtDk; ctx.fillRect(cx - 46, hy + 46, 92, 3);
    ctx.fillStyle = P.accent; ctx.fillRect(cx - 24, hy + 40, 3, 20); ctx.fillRect(cx + 21, hy + 40, 3, 20);
  }

  // Crisp fade-in flash on panel cut
  if (t < 7) {
    ctx.fillStyle = "rgba(255, 255, 255, " + ((7 - t) / 9).toFixed(2) + ")";
    ctx.fillRect(0, artY, vw, artH);
  }
  ctx.restore();

  // Cinema letterbox trim + Skip hint
  ctx.fillStyle = P.beam;
  ctx.fillRect(0, artY, vw, 1);
  ctx.fillRect(0, artY + artH, vw, 1);
  ctx.font = compact ? "6px monospace" : "7px monospace";
  ctx.fillStyle = "#8ea0c4";
  ctx.textAlign = "left";
  ctx.fillText("SCENE " + (cs.panelIdx + 1) + "/" + cs.data.panels.length, 6, topBar - 5);
  ctx.textAlign = "right";
  ctx.fillText(compact ? "[A]NEXT [ENT]SKIP" : "[A] NEXT   [START] SKIP", vw - 6, topBar - 5);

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
"##;

