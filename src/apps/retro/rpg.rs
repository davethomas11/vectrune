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

use crate::apps::retro::picture::Pictures;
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
    /// What the battle log says for a plain attack: `YAK BOY <hit_word> DUST BUNNY`.
    pub hit_word: String,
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
    /// What a friend shouts when the party has the trick but has not used it yet.
    pub guard_help: Option<String>,
    /// What a friend says when the party still has to find the trick.
    pub guard_help_without: Option<String>,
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
    pub play_cutscene: Option<String>,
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
    /// How it stands in the room in the web preview: one of [`IDLES`]. People breathe by default.
    pub idle: Option<String>,
}

const IDLES: &[&str] = &["still", "float", "glow"];

/// Lines the engine says itself: key, placeholders, and what it says unless `@Words/rpg` sets it.
const WORDS: &[(&str, &[&str], &str)] = &[
    ("battle_start", &[], "HERE THEY COME!"),
    ("battle_lost", &[], "THE PARTY HAS FALLEN..."),
    ("party_hit", &["name", "skill"], "{name} HITS EVERYONE WITH {skill}!"),
    ("friend_joins", &["name"], "{name} JOINED THE PARTY!"),
    ("new_job", &["name"], "NEW JOB: {name}!"),
    ("change_job", &[], "CHANGE JOBS:"),
];

fn parse_words(doc: &RuneDocument) -> Result<BTreeMap<String, String>> {
    let mut words: BTreeMap<String, String> =
        WORDS.iter().map(|(k, _, text)| (k.to_string(), text.to_string())).collect();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Words") {
            continue;
        }
        ensure!(section.path.join("/") == "Words/rpg", "Expected @Words/rpg, got @{}", section.path.join("/"));
        for key in section.kv.keys() {
            let Some((_, holes, _)) = WORDS.iter().find(|(k, _, _)| k == key) else {
                let known: Vec<&str> = WORDS.iter().map(|(k, _, _)| *k).collect();
                bail!("@Words/rpg: unknown line '{key}'. Lines are: {}", known.join(", "));
            };
            let text = sec_str(section, key).unwrap_or_default().to_string();
            for hole in *holes {
                ensure!(text.contains(&format!("{{{hole}}}")), "@Words/rpg: {key} needs {{{hole}}} in it");
            }
            words.insert(key.clone(), text);
        }
    }
    Ok(words)
}

/// `RPG_SAY_<LINE>(...)` macros that append each `@Words/rpg` line to the message buffer.
pub fn emit_words(out: &mut String, rpg: &RetroRpgData, text: impl Fn(&str) -> String) {
    for (key, holes, _) in WORDS {
        let mut line = rpg.words[*key].clone();
        let mut code = String::new();
        while let Some((at, hole)) = holes
            .iter()
            .filter_map(|h| line.find(&format!("{{{h}}}")).map(|at| (at, *h)))
            .min()
        {
            if at > 0 {
                code += &format!("rpg_s(\"{}\"); ", text(&line[..at]));
            }
            code += &format!("rpg_s({hole}); ");
            line = line[at + hole.len() + 2..].to_string();
        }
        code += &format!("rpg_s(\"{}\")", text(&line));
        let args = if holes.is_empty() { String::new() } else { holes.join(", ") };
        out.push_str(&format!("#define RPG_SAY_{}({args}) do {{ {code}; }} while (0)\n", key.to_ascii_uppercase()));
    }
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
    /// The `@Room` or `@Credits` that comes after the last panel.
    pub next: String,
    pub panels: Vec<RpgCutscenePanel>,
}

/// A credit roll. The game is finished when it ends: back to the title, with `new_game_plus` open.
#[derive(Debug, Clone)]
pub struct RpgCredits {
    pub id: String,
    pub music: Option<String>,
    /// `text`, or `sprite | text`. An empty line is a gap.
    pub lines: Vec<(Option<String>, String)>,
}

/// How much tougher enemies get in `new_game_plus`, where the squad keeps its levels and gear.
#[derive(Debug, Clone)]
pub struct RpgNewGamePlus {
    /// Percent of an enemy's normal health.
    pub enemy_hp: i32,
    /// Added for every level the squad's leader had at the end of the last game.
    pub hp_per_level: i32,
    pub atk_per_level: i32,
    pub def_per_level: i32,
    /// Percent of the normal experience.
    pub xp: i32,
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
    /// The button that leaves the adventure, such as `RETURN TO 1996`.
    pub exit_text: String,
    pub code: Vec<String>,
    pub scenes: Vec<RpgTextAdventureScene>,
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
    /// The `@Cutscene` that tells a lost battle, before the game over menu.
    pub lost_scene: Option<String>,
    pub credits: BTreeMap<String, RpgCredits>,
    pub new_game_plus: RpgNewGamePlus,
    pub adventures: BTreeMap<String, RpgTextAdventure>,
    pub pictures: Pictures,
    pub actor_hooks: BTreeMap<String, RpgActorHook>,
    pub room_meta: BTreeMap<String, RpgRoomMeta>,
    pub words: BTreeMap<String, String>,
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
            hit_word: sec_str(section, "hit_word").unwrap_or("HITS").to_string(),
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
        let guard_help = sec_str(section, "guard_help").map(str::to_string);
        let guard_help_without = sec_str(section, "guard_help_without").map(str::to_string);
        ensure!(
            guard_item.is_some()
                || guard_flag.is_some()
                || [&guard_hint, &guard_break, &guard_help, &guard_help_without].iter().all(|l| l.is_none()),
            "@Enemy/{id}: guard_hint, guard_break and guard_help need a guard_item or guard_flag"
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
                guard_help,
                guard_help_without,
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
        let play_cutscene = sec_str(section, "play_cutscene").map(str::to_string);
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
                play_cutscene,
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
        let idle = sec_str(section, "idle").map(str::to_string);
        if let Some(ref i) = idle {
            ensure!(
                IDLES.contains(&i.as_str()),
                "@Actor/{aname}: unknown idle '{i}'. Use one of: {}",
                IDLES.join(", ")
            );
        }
        if dialog.is_some()
            || idle.is_some()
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
                    idle,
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

    // 11. @Credits/<id>: the roll after an ending
    let mut credits = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Credits") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Credits/<id>");
        let id = section.path[1].clone();
        let roll_music = sec_str(section, "music").map(str::to_string);
        if let Some(ref m) = roll_music {
            ensure!(music.contains(m), "@Credits/{id}: unknown @Music/{m}");
        }
        let mut lines = Vec::new();
        for v in section.series.get("lines").into_iter().flatten() {
            let raw = json_value(v);
            let raw = raw.as_str().unwrap_or_default();
            lines.push(match raw.split_once('|') {
                Some((sprite, text)) => {
                    let sprite = sprite.trim();
                    ensure!(assets.sprites.contains_key(sprite), "@Credits/{id}: unknown @Sprite/{sprite}");
                    (Some(sprite.to_string()), text.trim().to_string())
                }
                None => (None, raw.trim().to_string()),
            });
        }
        ensure!(!lines.is_empty(), "@Credits/{id}: missing lines:");
        credits.insert(id.clone(), RpgCredits { id, music: roll_music, lines });
    }

    // @NewGamePlus: what the title item `"NEW GAME+" -> new_game_plus` changes
    let plus = doc.sections.iter().find(|s| s.path.len() == 1 && s.path[0] == "NewGamePlus");
    let plus_num = |key: &str, default: i32| plus.map_or(Ok(default), |s| sec_i32(s, key, default)).map(|v| v.max(0));
    let new_game_plus = RpgNewGamePlus {
        enemy_hp: plus_num("enemy_hp", 130)?,
        hp_per_level: plus_num("hp_per_level", 8)?,
        atk_per_level: plus_num("atk_per_level", 1)?,
        def_per_level: plus_num("def_per_level", 1)?,
        xp: plus_num("xp", 200)?,
    };
    // Larger ones overflow the 16-bit sums of the small consoles.
    ensure!(
        (1..=300).contains(&new_game_plus.enemy_hp) && new_game_plus.xp <= 300,
        "@NewGamePlus: enemy_hp and xp are percents, up to 300"
    );
    ensure!(
        new_game_plus.hp_per_level <= 100 && new_game_plus.atk_per_level <= 20 && new_game_plus.def_per_level <= 20,
        "@NewGamePlus: hp_per_level goes up to 100, atk_per_level and def_per_level up to 20"
    );

    // `cutscene = <id>` on the game over menu tells the loss before the menu shows.
    let menus = || doc.sections.iter().filter(|s| s.path.len() == 2 && s.path[0] == "Menu");
    let lost_scene = menus().find(|s| s.path[1] == "gameover").and_then(|s| sec_str(s, "cutscene")).map(str::to_string);
    if let Some(menu) = menus().find(|s| s.path[1] != "gameover" && s.kv.contains_key("cutscene")) {
        bail!("@Menu/{}: only @Menu/gameover takes a cutscene", menu.path[1]);
    }

    // @Cutscene/<id> (Ninja Gaiden-style cinema scenes)
    let mut cutscenes = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Cutscene") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Cutscene/<id>");
        let id = section.path[1].clone();
        let after_loss = lost_scene.as_deref() == Some(id.as_str());
        let next = match sec_str(section, "next") {
            Some(next) => next.to_string(),
            None if after_loss => String::new(),
            None => bail!("@Cutscene/{id}: missing next = <room or credits>"),
        };
        ensure!(
            after_loss != section.kv.contains_key("next"),
            "@Cutscene/{id}: the game over menu follows it, so leave out next"
        );
        ensure!(
            after_loss || rooms.contains_key(&next) || credits.contains_key(&next),
            "@Cutscene/{id}: next = {next} is not a @Room or @Credits"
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
                next,
                panels,
            },
        );
    }

    if let Some(ref id) = lost_scene {
        ensure!(cutscenes.contains_key(id), "@Menu/gameover: unknown @Cutscene/{id}");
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
        let exit_text = sec_str(section, "exit_text").unwrap_or("CONTINUE").to_string();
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
                exit_text,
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
        if let Some(ref cs) = dlg.play_cutscene {
            ensure!(cutscenes.contains_key(cs), "@Dialog/{did}: unknown play_cutscene @Cutscene/{cs}");
        }
    }

    // 13. @Picture/<id>: battle backdrops and cut-scene art
    ensure!(
        !doc.sections.iter().any(|s| s.path.first().map(String::as_str) == Some("SceneArt")),
        "@SceneArt is now @Picture/<id>, with paint: steps (see knowledge/runtime/retro.md)"
    );
    let pictures = Pictures::read(doc)?;
    for (who, art) in dialogs
        .values()
        .map(|d: &RpgDialog| (format!("@Dialog/{}: art", d.id), &d.art))
        .chain(room_meta.iter().map(|(id, m): (&String, &RpgRoomMeta)| (format!("@Room/{id}: battle_bg"), &m.battle_bg)))
    {
        if let Some(art) = art {
            ensure!(pictures.all.contains_key(art), "{who} = {art}: unknown @Picture/{art}");
        }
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
        lost_scene,
        credits,
        new_game_plus,
        adventures,
        pictures,
        actor_hooks,
        room_meta,
        words: parse_words(doc)?,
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
                "hitWord": p.hit_word,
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
                    "guardHelp": e.guard_help,
                    "guardHelpWithout": e.guard_help_without,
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
                    "playCutscene": d.play_cutscene,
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
                    "idle": h.idle,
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
                    "nextRoom": room_indices.get(&cs.next),
                    "nextCredits": rpg.credits.contains_key(&cs.next).then_some(&cs.next),
                    "panels": panels,
                }),
            )
        })
        .collect();

    let credits_json: BTreeMap<String, Json> = rpg
        .credits
        .iter()
        .map(|(k, c)| {
            let lines: Vec<Json> = c
                .lines
                .iter()
                .map(|(sprite, text)| {
                    let (tile, pal) = sprite.as_ref().and_then(|s| sprite_tiles.get(s)).copied().unwrap_or((0, 0));
                    json!({ "text": text, "spriteName": sprite, "spriteTile": tile, "palSlot": pal })
                })
                .collect();
            let music = c.music.as_ref().and_then(|m| music_indices.get(m).copied()).unwrap_or(-1);
            (k.clone(), json!({ "music": music, "lines": lines }))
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
                    "exitText": adv.exit_text,
                    "code": adv.code,
                    "scenes": scenes,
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
        "lostScene": rpg.lost_scene,
        "credits": credits_json,
        "newGamePlus": {
            "enemyHp": rpg.new_game_plus.enemy_hp,
            "hpPerLevel": rpg.new_game_plus.hp_per_level,
            "atkPerLevel": rpg.new_game_plus.atk_per_level,
            "defPerLevel": rpg.new_game_plus.def_per_level,
            "xp": rpg.new_game_plus.xp,
        },
        "adventures": adventures_json,
        "actorHooks": hooks_json,
        "roomMeta": room_meta_json,
        "words": rpg.words,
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
