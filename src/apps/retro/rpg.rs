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

const VALID_ITEM_KINDS: &[&str] = &[
    "heal_hp",
    "heal_mp",
    "revive",
    "camp",
    "key",
    "weapon",
    "armor",
    "accessory",
];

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
    pub price: i32,
    pub hp: i32,
    pub mp: i32,
    pub atk: i32,
    pub def: i32,
    pub spd: i32,
    pub jobs: Vec<String>,
    pub adventure: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RpgShop {
    pub id: String,
    pub name: String,
    pub items: Vec<String>,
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
    /// Item that breaks this enemy's guard when used in battle.
    pub guard_item: Option<String>,
    /// Story flag that means the guard is already broken when the battle starts.
    pub guard_flag: Option<String>,
    /// Clue shown while the guard shrugs off hits.
    pub guard_hint: Option<String>,
    /// Battle log line shown when the guard breaks.
    pub guard_break: Option<String>,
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
    pub art: Option<String>,
    pub unlock_job: Option<String>,
    pub recruit: Option<String>,
    pub give_item: Option<String>,
    pub give_gold: i32,
    pub inn_cost: i32,
    pub open_shop: Option<String>,
    pub heal_party: bool,
    pub start_battle: Option<String>,
    pub set_flag: Option<String>,
    pub requires_flag: Option<String>,
    /// Said until any of these flags (two at most) is set; then `alt_dialog` takes over.
    pub until_flags: Vec<String>,
    pub alt_dialog: Option<String>,
    pub goto_room: Option<String>,
    pub play_adventure: Option<String>,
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
    pub battle_bg: Option<String>,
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
pub struct RpgTextAdventureChoice {
    pub label: String,
    pub win: bool,
    pub result: String,
}

#[derive(Debug, Clone)]
pub struct RpgTextAdventureScene {
    pub prompt: String,
    pub choices: Vec<RpgTextAdventureChoice>,
}

#[derive(Debug, Clone)]
pub struct RpgTextAdventure {
    pub id: String,
    pub title: String,
    pub filename: String,
    pub intro_note: String,
    pub victory_text: String,
    pub code: Vec<String>,
    pub scenes: Vec<RpgTextAdventureScene>,
}

#[derive(Debug, Clone)]
pub struct RpgSceneArt {
    pub id: String,
    pub style: String,
    pub sprite: Option<String>,
    pub banner: Option<String>,
    pub accent: String,
    pub bg: String,
}

#[derive(Debug, Clone)]
pub struct RetroRpgData {
    pub skills: BTreeMap<String, RpgSkill>,
    pub jobs: Vec<RpgJob>,
    pub party: Vec<RpgPartyMember>,
    pub items: Vec<RpgItem>,
    pub shops: BTreeMap<String, RpgShop>,
    pub enemies: BTreeMap<String, RpgEnemy>,
    pub encounters: BTreeMap<String, RpgEncounter>,
    pub dialogs: BTreeMap<String, RpgDialog>,
    pub cutscenes: BTreeMap<String, RpgCutscene>,
    pub adventures: BTreeMap<String, RpgTextAdventure>,
    pub scene_arts: BTreeMap<String, RpgSceneArt>,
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

/// `a or b` as a list of flags.
fn until_flags(text: &str) -> Vec<String> {
    text.split(" or ")
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty())
        .collect()
}

/// The `next_step:` lines of a dialog, in order: `"hint" -> flag` shows until the flag is set.
/// A last line with no arrow shows once every flag is set.
fn next_steps(section: &Section, id: &str) -> Result<Vec<(String, Vec<String>)>> {
    let mut steps: Vec<(String, Vec<String>)> = Vec::new();
    for value in section.series.get("next_step").into_iter().flatten() {
        let Some(line) = value.as_str() else {
            bail!("@Dialog/{id}: cannot read this next_step: line: {value:?}");
        };
        ensure!(
            steps.last().map_or(true, |(_, flags)| !flags.is_empty()),
            "@Dialog/{id}: only the last next_step: line can go without '-> flag'"
        );
        let (hint, flags) = match line.rsplit_once("->") {
            Some((hint, flags)) => (hint, until_flags(flags)),
            None => (line, Vec::new()),
        };
        ensure!(
            line.contains("->") != flags.is_empty() && flags.len() <= 2,
            "@Dialog/{id}: next_step: takes one flag, or two joined with 'or', after '->'"
        );
        steps.push((hint.trim().trim_matches('"').to_string(), flags));
    }
    Ok(steps)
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
        let price = sec_i32(section, "price", 0)?.max(0);
        let hp = sec_i32(section, "hp", 0)?;
        let mp = sec_i32(section, "mp", 0)?;
        let atk = sec_i32(section, "atk", 0)?;
        let def = sec_i32(section, "def", 0)?;
        let spd = sec_i32(section, "spd", 0)?;
        let jobs = sec_list(section, "jobs");
        for j in &jobs {
            ensure!(job_ids.contains(j), "@Item/{id}: unknown job @Job/{j}");
        }
        let adventure = sec_str(section, "adventure").map(str::to_string);
        item_ids.insert(id.clone());
        items.push(RpgItem {
            id,
            name,
            kind,
            power,
            qty,
            price,
            hp,
            mp,
            atk,
            def,
            spd,
            jobs,
            adventure,
        });
    }

    // 4b. @Shop/<id>
    let mut shops = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Shop") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Shop/<id>");
        let id = section.path[1].clone();
        let name = sec_str(section, "name")
            .map(str::to_string)
            .unwrap_or_else(|| id.replace('_', " ").to_ascii_uppercase());
        let stock = sec_list(section, "items");
        ensure!(!stock.is_empty(), "@Shop/{id}: must list at least one item in items = [...]");
        for it in &stock {
            ensure!(item_ids.contains(it), "@Shop/{id}: unknown item @Item/{it}");
        }
        shops.insert(id.clone(), RpgShop { id, name, items: stock });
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
        let guard_item = sec_str(section, "guard_item").map(str::to_string);
        if let Some(ref gi) = guard_item {
            ensure!(
                item_ids.contains(gi),
                "@Enemy/{id}: unknown guard_item @Item/{gi}"
            );
        }
        let guard_flag = sec_str(section, "guard_flag").map(str::to_string);
        let guard_hint = sec_str(section, "guard_hint").map(str::to_string);
        let guard_break = sec_str(section, "guard_break").map(str::to_string);
        ensure!(
            guard_item.is_some()
                || guard_flag.is_some()
                || (guard_hint.is_none() && guard_break.is_none()),
            "@Enemy/{id}: guard_hint and guard_break need a guard_item or guard_flag"
        );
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
                guard_item,
                guard_flag,
                guard_hint,
                guard_break,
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

        let art = sec_str(section, "art").map(str::to_string);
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
        let give_gold = sec_i32(section, "give_gold", 0)?;
        let inn_cost = sec_i32(section, "inn_cost", 0)?.max(0);
        let open_shop = sec_str(section, "open_shop").map(str::to_string);
        if let Some(ref sh) = open_shop {
            ensure!(shops.contains_key(sh), "@Dialog/{id}: unknown open_shop @Shop/{sh}");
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
        let until_flags = until_flags(sec_str(section, "until_flag").unwrap_or_default());
        ensure!(
            until_flags.len() <= 2,
            "@Dialog/{id}: until_flag takes one flag, or two joined with 'or'"
        );
        let alt_dialog = sec_str(section, "alt_dialog").map(str::to_string);
        ensure!(
            until_flags.is_empty() || alt_dialog.is_some(),
            "@Dialog/{id}: until_flag needs alt_dialog = <dialog to say afterwards>"
        );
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
        let play_adventure = sec_str(section, "play_adventure").map(str::to_string);
        let victory = sec_bool(section, "victory", false);
        let steps = next_steps(section, &id)?;
        let dialog = RpgDialog {
                id: id.clone(),
                lines,
                art,
                unlock_job,
                recruit,
                give_item,
                give_gold,
                inn_cost,
                open_shop,
                heal_party,
                start_battle,
                set_flag,
                requires_flag,
                until_flags,
                alt_dialog,
                goto_room,
                play_adventure,
                victory,
        };
        if steps.is_empty() {
            dialogs.insert(id, dialog);
            continue;
        }
        ensure!(
            dialog.alt_dialog.is_none(),
            "@Dialog/{id}: use either next_step: or alt_dialog, not both"
        );
        // Each step becomes a dialog that hands over to the next one once its flag is set.
        let step_id = |n: usize| if n == 0 { id.clone() } else { format!("{id}#{}", n + 1) };
        let last = steps.len() - 1;
        for (n, (hint, flags)) in steps.into_iter().enumerate() {
            let mut step = dialog.clone();
            step.id = step_id(n);
            step.lines.push(hint);
            if n < last {
                step.until_flags = flags;
                step.alt_dialog = Some(step_id(n + 1));
            }
            dialogs.insert(step.id.clone(), step);
        }
    }

    // A misspelled flag would leave a dialog stuck on one step forever.
    let known_flags: BTreeSet<&str> = dialogs
        .values()
        .filter_map(|d| d.set_flag.as_deref())
        .chain(encounters.values().filter_map(|e| e.victory_flag.as_deref()))
        .collect();
    for d in dialogs.values() {
        for f in &d.until_flags {
            ensure!(
                known_flags.contains(f.as_str()) || f.starts_with("adv_done_"),
                "@Dialog/{}: nothing sets the flag '{f}'",
                d.id
            );
        }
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
        let battle_bg = sec_str(section, "battle_bg").map(str::to_string);
        room_meta.insert(
            rname,
            RpgRoomMeta {
                label,
                encounter,
                encounter_rate,
                battle_bg,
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

    // 12. @TextAdventure/<id> (Retro QBasic / DOS playable text adventure mini-games!)
    let mut adventures = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("TextAdventure") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @TextAdventure/<id>");
        let id = section.path[1].clone();
        let title = sec_str(section, "title")
            .unwrap_or(&id)
            .to_string();
        let filename = sec_str(section, "filename")
            .unwrap_or("GAME.BAS")
            .to_string();
        let intro_note = sec_str(section, "intro_note")
            .unwrap_or("WELL, IT WENT SOMETHING LIKE THIS... LET'S REWRITE THE PAST!")
            .to_string();
        let victory_text = sec_str(section, "victory_text")
            .unwrap_or("LEGEND RESTORED!")
            .to_string();
        let code: Vec<String> = section
            .series
            .get("code")
            .map(|vals| {
                vals.iter()
                    .filter_map(|v| json_value(v).as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let mut scenes = Vec::new();
        if let Some(vals) = section.series.get("scenes") {
            for v in vals {
                if let Some(raw) = json_value(v).as_str() {
                    let parts: Vec<&str> = raw.split('|').map(str::trim).filter(|s| !s.is_empty()).collect();
                    if parts.len() >= 2 {
                        let prompt = parts[0].to_string();
                        let mut choices = Vec::new();
                        for cpart in &parts[1..] {
                            if let Some((lbl, res)) = cpart.split_once("=>") {
                                let res_t = res.trim();
                                let (win, msg) = if let Some(rest) = res_t.strip_prefix("WIN:") {
                                    (true, rest.trim().to_string())
                                } else if let Some(rest) = res_t.strip_prefix("DEATH:") {
                                    (false, rest.trim().to_string())
                                } else {
                                    (false, res_t.to_string())
                                };
                                choices.push(RpgTextAdventureChoice {
                                    label: lbl.trim().to_string(),
                                    win,
                                    result: msg,
                                });
                            }
                        }
                        if !choices.is_empty() {
                            scenes.push(RpgTextAdventureScene { prompt, choices });
                        }
                    }
                }
            }
        }
        ensure!(
            !scenes.is_empty(),
            "@TextAdventure/{id}: scenes: must define at least one prompt with choices"
        );
        adventures.insert(
            id.clone(),
            RpgTextAdventure {
                id,
                title,
                filename,
                intro_note,
                victory_text,
                code,
                scenes,
            },
        );
    }

    for it in &items {
        if let Some(ref adv) = it.adventure {
            ensure!(
                adventures.contains_key(adv),
                "@Item/{}: unknown adventure @TextAdventure/{adv}",
                it.id
            );
        }
    }

    for (did, dlg) in &dialogs {
        if let Some(ref adv) = dlg.play_adventure {
            ensure!(
                adventures.contains_key(adv),
                "@Dialog/{did}: unknown play_adventure @TextAdventure/{adv}"
            );
        }
    }

    // 13. @SceneArt/<id> (Declarative 8-bit/16-bit cinema scenes — keeps runtime app-agnostic!)
    let mut scene_arts = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("SceneArt") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @SceneArt/<id>");
        let id = section.path[1].clone();
        let style = sec_str(section, "style")
            .unwrap_or("hero_join")
            .to_ascii_lowercase();
        let sprite = sec_str(section, "sprite").map(str::to_string);
        let banner = sec_str(section, "banner").map(str::to_string);
        let accent = sec_str(section, "accent").unwrap_or("#4ef2ff").to_string();
        let bg = sec_str(section, "bg").unwrap_or("#1b1442").to_string();
        scene_arts.insert(
            id.clone(),
            RpgSceneArt {
                id,
                style,
                sprite,
                banner,
                accent,
                bg,
            },
        );
    }

    Ok(Some(RetroRpgData {
        skills,
        jobs,
        party,
        items,
        shops,
        enemies,
        encounters,
        dialogs,
        cutscenes,
        adventures,
        scene_arts,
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
                "price": it.price,
                "hp": it.hp,
                "mp": it.mp,
                "atk": it.atk,
                "def": it.def,
                "spd": it.spd,
                "jobs": it.jobs,
                "adventure": it.adventure,
            })
        })
        .collect();

    let shops_json: BTreeMap<String, Json> = rpg
        .shops
        .iter()
        .map(|(k, sh)| {
            (
                k.clone(),
                json!({
                    "id": sh.id,
                    "name": sh.name,
                    "items": sh.items,
                }),
            )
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
                    "guardItem": e.guard_item,
                    "guardFlag": e.guard_flag,
                    "guardHint": e.guard_hint,
                    "guardBreak": e.guard_break,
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
                    "art": d.art,
                    "unlockJob": d.unlock_job,
                    "recruit": d.recruit,
                    "giveItem": d.give_item,
                    "giveGold": d.give_gold,
                    "innCost": d.inn_cost,
                    "openShop": d.open_shop,
                    "healParty": d.heal_party,
                    "startBattle": d.start_battle,
                    "setFlag": d.set_flag,
                    "requiresFlag": d.requires_flag,
                    "untilFlags": d.until_flags,
                    "altDialog": d.alt_dialog,
                    "gotoRoom": d.goto_room.as_ref().and_then(|r| room_indices.get(r).copied()),
                    "playAdventure": d.play_adventure,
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
                    "battleBg": m.battle_bg,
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

    let adventures_json: BTreeMap<String, Json> = rpg
        .adventures
        .iter()
        .map(|(k, adv)| {
            let scenes: Vec<Json> = adv
                .scenes
                .iter()
                .map(|sc| {
                    let choices: Vec<Json> = sc
                        .choices
                        .iter()
                        .map(|ch| {
                            json!({
                                "label": ch.label,
                                "win": ch.win,
                                "result": ch.result,
                            })
                        })
                        .collect();
                    json!({ "prompt": sc.prompt, "choices": choices })
                })
                .collect();
            (
                k.clone(),
                json!({
                    "id": adv.id,
                    "title": adv.title,
                    "filename": adv.filename,
                    "introNote": adv.intro_note,
                    "victoryText": adv.victory_text,
                    "code": adv.code,
                    "scenes": scenes,
                }),
            )
        })
        .collect();

    let scene_arts_json: BTreeMap<String, Json> = rpg
        .scene_arts
        .iter()
        .map(|(k, sa)| {
            (
                k.clone(),
                json!({
                    "id": sa.id,
                    "style": sa.style,
                    "sprite": sa.sprite,
                    "banner": sa.banner,
                    "accent": sa.accent,
                    "bg": sa.bg,
                }),
            )
        })
        .collect();

    json!({
        "skills": skills_json,
        "jobs": jobs_json,
        "party": party_json,
        "items": items_json,
        "shops": shops_json,
        "enemies": enemies_json,
        "encounters": encounters_json,
        "dialogs": dialogs_json,
        "cutscenes": cutscenes_json,
        "adventures": adventures_json,
        "sceneArts": scene_arts_json,
        "actorHooks": hooks_json,
        "roomMeta": room_meta_json,
    })
}

fn c_esc_rpg(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

/// Emit compact, hardware-friendly C RPG data tables (`RETRO_RPG_PARTY`, `RETRO_RPG_JOBS`,
/// `RETRO_RPG_ENEMIES`, `RETRO_RPG_WARPS`, `RETRO_RPG_DIALOGS`, `RETRO_RPG_ROOM_ENC`) into
/// `game_data.h` for native NES, SNES, GB, and Genesis ROM compilation.
pub fn emit_rpg_c_tables(out: &mut String, game: &crate::apps::retro::nes_assets::NesCompiledGame) {
    use std::fmt::Write as FmtWrite;
    let Some(ref rpg) = game.rpg else {
        out.push_str("#define RETRO_HAS_RPG 0\n\n");
        return;
    };
    out.push_str("/* --- Declarative Vectrune Retro RPG ROM Data Tables --- */\n");
    out.push_str("#define RETRO_HAS_RPG 1\n");

    let actor_indices: BTreeMap<&str, usize> = game
        .actors
        .iter()
        .enumerate()
        .map(|(i, a)| (a.name.as_str(), i))
        .collect();
    let room_indices: BTreeMap<&str, usize> = game
        .rooms
        .iter()
        .enumerate()
        .map(|(i, r)| (r.name.as_str(), i))
        .collect();
    let enemy_list: Vec<&RpgEnemy> = rpg.enemies.values().collect();
    let enemy_indices: BTreeMap<&str, usize> = enemy_list
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.as_str(), i))
        .collect();

    let job_idx_map: BTreeMap<&str, usize> = rpg
        .jobs
        .iter()
        .enumerate()
        .map(|(i, j)| (j.id.as_str(), i))
        .collect();

    // 1. Party members (with sprite tile, palette, 16x16 flag, and starting job index)
    let party_len = rpg.party.len().max(1);
    let _ = writeln!(out, "#define RETRO_RPG_PARTY_COUNT {}", rpg.party.len());
    out.push_str("typedef struct { const char *name; uint16_t hp; uint8_t mp; uint8_t atk; uint8_t def; uint8_t spd; uint8_t recruited; uint8_t sprite_tile; uint8_t pal_slot; uint8_t is_16x16; uint8_t job_idx; } RetroRpgMember;\n");
    let _ = writeln!(out, "static const RetroRpgMember RETRO_RPG_PARTY[{party_len}] = {{");
    for m in &rpg.party {
        let (stile, spal) = game.sprite_tile_map.get(&m.sprite).copied().unwrap_or((1, 0));
        let s16 = if game.sprite_16x16_map.contains(&m.sprite) { 1 } else { 0 };
        let jidx = job_idx_map.get(m.job.as_str()).copied().unwrap_or(0);
        let _ = writeln!(
            out,
            "    {{ \"{}\", {}, {}, {}, {}, {}, {}, {}, {}, {}, {} }},",
            c_esc_rpg(&m.name), m.hp, m.mp, m.atk, m.def, m.spd, if m.recruited { 1 } else { 0 }, stile, spal, s16, jidx
        );
    }
    if rpg.party.is_empty() {
        out.push_str("    { \"HERO\", 40, 10, 8, 5, 6, 1, 1, 0, 0, 0 },\n");
    }
    out.push_str("};\n\n");

    // 2. Jobs (with primary @Skill name, MP cost, power, and heal flag)
    let job_len = rpg.jobs.len().max(1);
    let _ = writeln!(out, "#define RETRO_RPG_JOB_COUNT {}", rpg.jobs.len());
    out.push_str("typedef struct { const char *name; int8_t hp; int8_t mp; int8_t atk; int8_t def; int8_t spd; const char *skill_name; uint8_t skill_mp; uint8_t skill_power; uint8_t skill_heal; } RetroRpgJob;\n");
    let _ = writeln!(out, "static const RetroRpgJob RETRO_RPG_JOBS[{job_len}] = {{");
    for j in &rpg.jobs {
        let sk = j.skills.first().and_then(|sid| rpg.skills.get(sid));
        let (sname, smp, spow, sheal) = if let Some(s) = sk {
            let is_heal = if s.kind == "heal" || s.kind == "revive" { 1 } else { 0 };
            (c_esc_rpg(&s.name), s.mp.max(0).min(255) as u8, s.power.max(1).min(255) as u8, is_heal)
        } else {
            (c_esc_rpg(&j.command), 3u8, 18u8, 0u8)
        };
        let _ = writeln!(
            out,
            "    {{ \"{}\", {}, {}, {}, {}, {}, \"{}\", {}, {}, {} }},",
            c_esc_rpg(&j.name), j.hp, j.mp, j.atk, j.def, j.spd, sname, smp, spow, sheal
        );
    }
    if rpg.jobs.is_empty() {
        out.push_str("    { \"BASE\", 0, 0, 0, 0, 0, \"STRIKE\", 3, 18, 0 },\n");
    }
    out.push_str("};\n\n");

    // 3. Enemies (with sprite tile, palette, and 16x16 flag for NES battle rendering)
    let enemy_len = enemy_list.len().max(1);
    let _ = writeln!(out, "#define RETRO_RPG_ENEMY_COUNT {}", enemy_list.len());
    out.push_str("typedef struct { const char *name; uint16_t hp; uint8_t atk; uint8_t def; uint8_t spd; uint16_t xp; uint16_t gold; uint8_t boss; uint8_t sprite_tile; uint8_t pal_slot; uint8_t is_16x16; } RetroRpgEnemy;\n");
    let _ = writeln!(out, "static const RetroRpgEnemy RETRO_RPG_ENEMIES[{enemy_len}] = {{");
    for e in &enemy_list {
        let (stile, spal) = game.sprite_tile_map.get(&e.sprite).copied().unwrap_or((1, 0));
        let s16 = if game.sprite_16x16_map.contains(&e.sprite) { 1 } else { 0 };
        let _ = writeln!(
            out,
            "    {{ \"{}\", {}, {}, {}, {}, {}, {}, {}, {}, {}, {} }},",
            c_esc_rpg(&e.name), e.hp, e.atk, e.def, e.spd, e.xp, e.gold, if e.boss { 1 } else { 0 }, stile, spal, s16
        );
    }
    if enemy_list.is_empty() {
        out.push_str("    { \"SLIME\", 20, 6, 2, 5, 10, 8, 0, 1, 0, 0 },\n");
    }
    out.push_str("};\n\n");

    // 4. Doorway / Room Warps (actor_def -> target_room, dest_x, dest_y adjusted by room centering offset)
    let mut warps: Vec<(usize, usize, u8, u8)> = Vec::new();
    for (aname, hook) in &rpg.actor_hooks {
        if let (Some(&adef), Some(ref wroom)) = (actor_indices.get(aname.as_str()), &hook.warp_room) {
            if let Some(&ridx) = room_indices.get(wroom.as_str()) {
                let (ox, oy) = game
                    .rooms
                    .get(ridx)
                    .map(|r| (r.offset_x as usize, r.offset_y as usize))
                    .unwrap_or((0, 0));
                let dx = (hook.warp_x.unwrap_or(2) + ox).min(63) as u8;
                let dy = (hook.warp_y.unwrap_or(2) + oy).min(47) as u8;
                warps.push((adef, ridx, dx, dy));
            }
        }
    }
    let warp_len = warps.len().max(1);
    let _ = writeln!(out, "#define RETRO_RPG_WARP_COUNT {}", warps.len());
    out.push_str("typedef struct { uint8_t actor_def; uint8_t target_room; uint8_t dest_x; uint8_t dest_y; } RetroRpgWarp;\n");
    let _ = writeln!(out, "static const RetroRpgWarp RETRO_RPG_WARPS[{warp_len}] = {{");
    for (adef, ridx, dx, dy) in &warps {
        let _ = writeln!(out, "    {{ {adef}, {ridx}, {dx}, {dy} }},");
    }
    if warps.is_empty() {
        out.push_str("    { 255, 0, 0, 0 },\n");
    }
    out.push_str("};\n\n");

    // 5. Collect story flags (0..31) used by dialogs & actor hooks
    let mut flag_indices: BTreeMap<String, i8> = BTreeMap::new();
    let mut register_flag = |name: &str| -> i8 {
        if let Some(&id) = flag_indices.get(name) {
            return id;
        }
        let next = flag_indices.len();
        if next < 32 {
            let id = next as i8;
            flag_indices.insert(name.to_string(), id);
            id
        } else {
            -1
        }
    };
    for d in rpg.dialogs.values() {
        if let Some(ref f) = d.set_flag {
            register_flag(f);
        }
        if let Some(ref f) = d.requires_flag {
            register_flag(f);
        }
    }
    for h in rpg.actor_hooks.values() {
        if let Some(ref f) = h.hide_if_flag {
            register_flag(f);
        }
        if let Some(ref f) = h.requires_flag {
            register_flag(f);
        }
    }

    let party_indices: BTreeMap<&str, i8> = rpg
        .party
        .iter()
        .enumerate()
        .map(|(i, m)| (m.id.as_str(), i as i8))
        .collect();
    let job_indices: BTreeMap<&str, i8> = rpg
        .jobs
        .iter()
        .enumerate()
        .map(|(i, j)| (j.id.as_str(), i as i8))
        .collect();

    // 5b. Reachable Dialogs & Multi-Line String Pool (actor_hooks + alt_dialog chains)
    let mut reachable_dlgs: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut dlg_queue: Vec<String> = rpg
        .actor_hooks
        .values()
        .filter_map(|h| h.dialog.clone())
        .collect();
    while let Some(did) = dlg_queue.pop() {
        if reachable_dlgs.insert(did.clone()) {
            if let Some(d) = rpg.dialogs.get(&did) {
                if let Some(ref alt) = d.alt_dialog {
                    dlg_queue.push(alt.clone());
                }
            }
        }
    }
    let dlg_list: Vec<&RpgDialog> = rpg
        .dialogs
        .values()
        .filter(|d| reachable_dlgs.contains(&d.id))
        .collect();
    let dlg_indices: BTreeMap<&str, usize> = dlg_list
        .iter()
        .enumerate()
        .map(|(i, d)| (d.id.as_str(), i))
        .collect();
    let mut all_lines: Vec<String> = Vec::new();
    let mut dlg_ranges: Vec<(usize, u8)> = Vec::new();
    for d in &dlg_list {
        let start = all_lines.len();
        let count = d.lines.len().min(6) as u8;
        for ln in d.lines.iter().take(6) {
            let clipped: String = ln.chars().take(120).collect();
            all_lines.push(c_esc_rpg(&clipped));
        }
        if count == 0 {
            all_lines.push(String::new());
            dlg_ranges.push((start, 1));
        } else {
            dlg_ranges.push((start, count));
        }
    }
    let lines_len = all_lines.len().max(1);
    let _ = writeln!(out, "#define RETRO_RPG_DLG_LINE_COUNT {}", all_lines.len());
    let _ = writeln!(out, "static const char * const RETRO_RPG_DLG_LINES[{lines_len}] = {{");
    for ln in &all_lines {
        let _ = writeln!(out, "    \"{ln}\",");
    }
    if all_lines.is_empty() {
        out.push_str("    \"\",\n");
    }
    out.push_str("};\n\n");

    let dlg_len = dlg_list.len().max(1);
    let _ = writeln!(out, "#define RETRO_RPG_DIALOG_COUNT {}", dlg_list.len());
    out.push_str("typedef struct {\n");
    out.push_str("    uint16_t line_start;\n    uint8_t line_count;\n    uint8_t heal;\n");
    out.push_str("    int8_t recruit;\n    int8_t unlock_job;\n    uint16_t give_gold;\n");
    out.push_str("    int16_t battle_enemy;\n    int8_t set_flag;\n    int8_t req_flag;\n");
    out.push_str("    int8_t alt_dialog;\n    int8_t goto_room;\n    uint8_t victory;\n");
    out.push_str("} RetroRpgDialog;\n");
    let _ = writeln!(out, "static const RetroRpgDialog RETRO_RPG_DIALOGS[{dlg_len}] = {{");
    for (idx, d) in dlg_list.iter().enumerate() {
        let (lstart, lcount) = dlg_ranges[idx];
        let heal = if d.heal_party { 1 } else { 0 };
        let recruit = d
            .recruit
            .as_deref()
            .and_then(|id| party_indices.get(id).copied())
            .unwrap_or(-1);
        let unlock_job = d
            .unlock_job
            .as_deref()
            .and_then(|id| job_indices.get(id).copied())
            .unwrap_or(-1);
        let give_gold = d.give_gold.min(65535) as u16;
        let battle_idx = d
            .start_battle
            .as_ref()
            .and_then(|eid| rpg.encounters.get(eid))
            .and_then(|enc| enc.enemies.first())
            .and_then(|en| enemy_indices.get(en.as_str()).copied())
            .map(|i| i as i16)
            .unwrap_or(-1);
        let set_flag = d
            .set_flag
            .as_deref()
            .and_then(|f| flag_indices.get(f).copied())
            .unwrap_or(-1);
        let req_flag = d
            .requires_flag
            .as_deref()
            .and_then(|f| flag_indices.get(f).copied())
            .unwrap_or(-1);
        let alt_dialog = d
            .alt_dialog
            .as_deref()
            .and_then(|ad| dlg_indices.get(ad).copied())
            .map(|i| i as i8)
            .unwrap_or(-1);
        let goto_room = d
            .goto_room
            .as_deref()
            .and_then(|r| room_indices.get(r).copied())
            .map(|i| i as i8)
            .unwrap_or(-1);
        let victory = if d.victory { 1 } else { 0 };
        let _ = writeln!(
            out,
            "    {{ {lstart}, {lcount}, {heal}, {recruit}, {unlock_job}, {give_gold}, {battle_idx}, {set_flag}, {req_flag}, {alt_dialog}, {goto_room}, {victory} }}, /* {} */",
            d.id
        );
    }
    if dlg_list.is_empty() {
        out.push_str("    { 0, 1, 0, -1, -1, 0, -1, -1, -1, -1, -1, 0 },\n");
    }
    out.push_str("};\n\n");

    // 5c. Actor -> Dialog mapping
    let mut actor_dlgs: Vec<(usize, usize)> = Vec::new();
    for (aname, hook) in &rpg.actor_hooks {
        if let (Some(&adef), Some(ref did)) = (actor_indices.get(aname.as_str()), &hook.dialog) {
            if let Some(&didx) = dlg_indices.get(did.as_str()) {
                actor_dlgs.push((adef, didx));
            }
        }
    }
    let adlg_len = actor_dlgs.len().max(1);
    let _ = writeln!(out, "#define RETRO_RPG_ACTOR_DLG_COUNT {}", actor_dlgs.len());
    out.push_str("typedef struct { uint8_t actor_def; uint8_t dialog_idx; } RetroRpgActorDlg;\n");
    let _ = writeln!(out, "static const RetroRpgActorDlg RETRO_RPG_ACTOR_DLGS[{adlg_len}] = {{");
    for (adef, didx) in &actor_dlgs {
        let _ = writeln!(out, "    {{ {adef}, {didx} }},");
    }
    if actor_dlgs.is_empty() {
        out.push_str("    { 255, 0 },\n");
    }
    out.push_str("};\n\n");

    // 5d. Actor visibility flag gating (`hide_if_flag`, `requires_flag`)
    let mut actor_vis: Vec<(usize, i8, i8)> = Vec::new();
    for (aname, hook) in &rpg.actor_hooks {
        if let Some(&adef) = actor_indices.get(aname.as_str()) {
            let hf = hook
                .hide_if_flag
                .as_deref()
                .and_then(|f| flag_indices.get(f).copied())
                .unwrap_or(-1);
            let rf = hook
                .requires_flag
                .as_deref()
                .and_then(|f| flag_indices.get(f).copied())
                .unwrap_or(-1);
            if hf >= 0 || rf >= 0 {
                actor_vis.push((adef, hf, rf));
            }
        }
    }
    let avis_len = actor_vis.len().max(1);
    let _ = writeln!(out, "#define RETRO_RPG_ACTOR_VIS_COUNT {}", actor_vis.len());
    out.push_str("typedef struct { uint8_t actor_def; int8_t hide_flag; int8_t req_flag; } RetroRpgActorVis;\n");
    let _ = writeln!(out, "static const RetroRpgActorVis RETRO_RPG_ACTOR_VIS[{avis_len}] = {{");
    for (adef, hf, rf) in &actor_vis {
        let _ = writeln!(out, "    {{ {adef}, {hf}, {rf} }},");
    }
    if actor_vis.is_empty() {
        out.push_str("    { 255, -1, -1 },\n");
    }
    out.push_str("};\n\n");

    emit_opening_table(out, game);

    // 6. Per-room random encounter enemy index & rate
    let room_len = game.rooms.len().max(1);
    out.push_str("typedef struct { int16_t enemy_idx; uint8_t rate; } RetroRpgRoomEnc;\n");
    let _ = writeln!(out, "static const RetroRpgRoomEnc RETRO_RPG_ROOM_ENC[{room_len}] = {{");
    for r in &game.rooms {
        let (eidx, rate) = rpg
            .room_meta
            .get(&r.name)
            .and_then(|rm| {
                let enc = rm.encounter.as_ref().and_then(|e| rpg.encounters.get(e))?;
                let first_e = enc.enemies.first().and_then(|en| enemy_indices.get(en.as_str()).copied())?;
                Some((first_e as i16, rm.encounter_rate.min(255) as u8))
            })
            .unwrap_or((-1, 0));
        let _ = writeln!(out, "    {{ {eidx}, {rate} }},");
    }
    out.push_str("};\n\n");
}

/// `@Cutscene/opening`, or the first declared `@Cutscene`, as C panels.
pub fn emit_opening_table(out: &mut String, game: &crate::apps::retro::nes_assets::NesCompiledGame) {
    use std::fmt::Write as FmtWrite;
    let Some(ref rpg) = game.rpg else { return };
    let room_indices: BTreeMap<&str, usize> =
        game.rooms.iter().enumerate().map(|(i, r)| (r.name.as_str(), i)).collect();
    let opening_cs = rpg
        .cutscenes
        .get("opening")
        .or_else(|| rpg.cutscenes.values().next());
    if let Some(cs) = opening_cs {
        let next_rm = room_indices.get(cs.next_room.as_str()).copied().unwrap_or(0);
        let pcount = cs.panels.len().max(1);
        let _ = writeln!(out, "#define RETRO_RPG_OPENING_COUNT {}", cs.panels.len());
        let _ = writeln!(out, "#define RETRO_RPG_OPENING_NEXT_ROOM {next_rm}");
        out.push_str("typedef struct { const char *banner; const char *line1; const char *line2; } RetroRpgScenePanel;\n");
        let _ = writeln!(out, "static const RetroRpgScenePanel RETRO_RPG_OPENING[{pcount}] = {{");
        for p in &cs.panels {
            let banner = rpg
                .scene_arts
                .get(&p.art)
                .and_then(|sa| sa.banner.clone())
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| p.art.replace('_', " ").to_ascii_uppercase());
            let l1 = p.lines.first().map(|s| s.chars().take(120).collect::<String>()).unwrap_or_default();
            let l2 = p.lines.get(1).map(|s| s.chars().take(120).collect::<String>()).unwrap_or_default();
            let _ = writeln!(
                out,
                "    {{ \"{}\", \"{}\", \"{}\" }},",
                c_esc_rpg(&banner),
                c_esc_rpg(&l1),
                c_esc_rpg(&l2)
            );
        }
        out.push_str("};\n\n");
    } else {
        out.push_str("#define RETRO_RPG_OPENING_COUNT 0\n");
        out.push_str("#define RETRO_RPG_OPENING_NEXT_ROOM 0\n");
        out.push_str("typedef struct { const char *banner; const char *line1; const char *line2; } RetroRpgScenePanel;\n");
        out.push_str("static const RetroRpgScenePanel RETRO_RPG_OPENING[1] = { { \"\", \"\", \"\" } };\n\n");
    }
}
