//! Vectrune Retro (`@App type = retro`) compiler front-end, validator,
//! toolchain manager, and emulator launcher.

pub mod assets;
pub mod atari2600_codegen;
pub mod c64_codegen;
pub mod chipset;
pub mod console_art;
pub mod emulator;
pub mod gbdk_codegen;
pub mod genesis_codegen;
pub mod look;
pub mod screen;
pub mod nes_assets;
pub mod nes_codegen;
pub mod pce_codegen;
pub mod picture;
pub mod platformer;
pub mod rpg;
pub mod rpg_core;
pub mod snes_codegen;
pub mod targets;
pub mod test_runner;
pub mod tier1_codegen;
pub mod tier3_codegen;
pub mod toolchain;
pub mod web_emu;
pub mod web_preview;

use crate::apps::retro::assets::{compile_and_validate_assets, RetroAssetSummary};
use crate::apps::retro::chipset::{Chipset, HardwareBudget, VideoRegion};
use crate::apps::retro::targets::{resolve_targets, ResolvedTargetConfig};
use crate::rune_ast::{RuneDocument, Section, SourceStatement, Value};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, BTreeSet};

const DISALLOWED_SECTIONS: &[&str] = &[
    "Page",
    "Style",
    "Frontend",
    "Canvas2D",
    "Shader",
    "Pipeline",
    "Pass",
    "Buffer",
    "Window",
    "Model",
    "Mesh",
    "Ascii3D",
    "Voice",
    "AudioEffects",
    "DataSource",
    "Memory",
    "Websocket",
    "Route",
];

const VALID_BEHAVIORS: &[&str] = &[
    "platformer_player",
    "topdown_player",
    "shooter_player",
    "patrol",
    "chase",
    "bounce",
    "projectile",
    "collectible",
    "npc",
    "custom",
];

#[derive(Debug, Clone)]
pub struct RetroActor {
    pub name: String,
    pub sprite: String,
    pub behavior: String,
    pub max_instances: usize,
}

#[derive(Debug, Clone)]
pub struct RetroRoom {
    pub name: String,
    pub width_tiles: usize,
    pub height_tiles: usize,
    pub scroll: String,
    pub hud: Option<String>,
    pub music: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RetroMenu {
    pub name: String,
    pub title: String,
    pub targets: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RetroProject {
    pub name: String,
    pub supported: Vec<Chipset>,
    pub region: VideoRegion,
    pub tick_rate: u32,
    pub speed: f64,
    pub mapper: String,
    pub strictest_budget: HardwareBudget,
    pub assets: RetroAssetSummary,
    pub actors: BTreeMap<String, RetroActor>,
    pub rooms: BTreeMap<String, RetroRoom>,
    pub room_overrides: BTreeSet<(String, Chipset)>,
    pub menus: BTreeMap<String, RetroMenu>,
    pub huds: BTreeSet<String>,
    pub hud_overrides: BTreeSet<(String, Chipset)>,
    pub targets: BTreeMap<Chipset, ResolvedTargetConfig>,
    pub sounds: BTreeSet<String>,
    pub music: BTreeSet<String>,
    pub rules_count: usize,
    pub estimated_max_oam: usize,
    pub estimated_ram_bytes: usize,
    pub rpg: Option<rpg::RetroRpgData>,
    /// How windows and text look on each console (`@Look`).
    pub looks: look::Looks,
    pub screens: screen::Screens,
}

fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

fn parse_supported_chipsets(app: &Section) -> Result<Vec<Chipset>> {
    let raw = app
        .kv
        .get("supported")
        .context("@App type = retro requires supported = [nes, genesis, snes]")?;
    let items: Vec<String> = match raw {
        Value::List(list) => list
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                trimmed[1..trimmed.len() - 1]
                    .split(',')
                    .map(|part| part.trim().trim_matches('"').trim_matches('\'').to_string())
                    .filter(|part| !part.is_empty())
                    .collect()
            } else {
                vec![trimmed.to_string()]
            }
        }
        _ => bail!("@App supported must be a list of chipsets, e.g. [nes, genesis]"),
    };
    ensure!(
        !items.is_empty(),
        "@App supported must include at least one chipset (nes, genesis, snes)"
    );
    let mut chipsets = Vec::new();
    for item in items {
        let c = Chipset::parse(&item)?;
        if !chipsets.contains(&c) {
            chipsets.push(c);
        }
    }
    Ok(chipsets)
}

fn section_str<'a>(section: &'a Section, key: &str) -> Option<&'a str> {
    section.kv.get(key).and_then(Value::as_str)
}

fn section_usize(section: &Section, key: &str, default: usize) -> Result<usize> {
    let Some(val) = section.kv.get(key) else {
        return Ok(default);
    };
    match val {
        Value::Number(n) if *n >= 0.0 && n.fract() == 0.0 => Ok(*n as usize),
        Value::String(s) => s
            .trim()
            .parse::<usize>()
            .with_context(|| format!("Invalid integer for {key}: '{s}'")),
        _ => bail!("Expected non-negative integer for {key}"),
    }
}

fn section_f64(section: &Section, key: &str, default: f64) -> Result<f64> {
    let Some(val) = section.kv.get(key) else {
        return Ok(default);
    };
    match val {
        Value::Number(n) if n.is_finite() => Ok(*n),
        Value::String(s) => s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .with_context(|| format!("Invalid number for {key}: '{s}'")),
        _ => bail!("Expected finite number for {key}"),
    }
}

/// Validate a parsed `RuneDocument` as a `@App type = retro` project.
pub fn parse_and_validate(doc: &RuneDocument) -> Result<RetroProject> {
    let app = doc.get_section("App").context("Retro game requires @App")?;
    let app_type = section_str(app, "type").context("@App requires type = retro")?;
    ensure!(
        app_type.eq_ignore_ascii_case("retro"),
        "Expected @App type = retro, found '{app_type}'"
    );

    // Reject incompatible modern/web/3D sections early with clear guidance.
    for section in &doc.sections {
        if let Some(head) = section.path.first().map(String::as_str) {
            if DISALLOWED_SECTIONS.contains(&head) {
                bail!(
                    "Section @{} is not supported in @App type = retro (classic console targets do not support web, GPU shader, or server runtime sections)",
                    section.path.join("/")
                );
            }
        }
    }

    let name = section_str(app, "name")
        .unwrap_or("Untitled Retro Game")
        .to_string();
    let supported = parse_supported_chipsets(app)?;
    let region = match section_str(app, "region") {
        Some(r) => VideoRegion::parse(r)?,
        None => VideoRegion::Ntsc,
    };
    let default_tick_rate = match region {
        VideoRegion::Ntsc => 60,
        VideoRegion::Pal => 50,
    };
    let tick_rate = section_usize(app, "tick_rate", default_tick_rate)? as u32;
    ensure!(
        (15..=120).contains(&tick_rate),
        "@App tick_rate must be between 15 and 120 Hz (got {tick_rate})"
    );
    let speed = section_f64(app, "speed", 1.0)?;
    ensure!(
        (0.25..=4.0).contains(&speed),
        "@App speed must be between 0.25 and 4.0 (got {speed})"
    );
    let mapper = section_str(app, "mapper").unwrap_or("nrom").to_string();
    let strictest_budget = Chipset::strictest_budget(&supported);

    // Resolve `@Target/<chipset|8bit|16bit|handheld>` launch & hardware setups.
    let targets = resolve_targets(doc, &supported)?;

    // Compile & validate palettes, sprites, animations (via `pixel::assets`) + `@Tile`.
    let assets = compile_and_validate_assets(doc, &strictest_budget)?;

    let looks = look::Looks::read(doc)?;
    let screens = screen::Screens::read(doc)?;
    looks.check(&supported, |sprite| assets.sprites.contains_key(sprite))?;

    // Collect `@Sound`, `@Music`, `@Hud` (and `@Hud/<name>/<chipset>` overrides).
    let mut sounds = BTreeSet::new();
    let mut music = BTreeSet::new();
    let mut huds = BTreeSet::new();
    let mut hud_overrides = BTreeSet::new();
    for section in &doc.sections {
        match section.path.first().map(String::as_str) {
            Some("Sound") if section.path.len() >= 2 => {
                sounds.insert(section.path[1..].join("/"));
            }
            Some("Music") if section.path.len() >= 2 => {
                music.insert(section.path[1..].join("/"));
            }
            Some("Hud") if section.path.len() == 2 => {
                huds.insert(section.path[1].clone());
            }
            Some("Hud") if section.path.len() == 3 => {
                let target_chipset = Chipset::parse(&section.path[2]).with_context(|| {
                    format!("@Hud/{}/{}: unknown chipset override", section.path[1], section.path[2])
                })?;
                hud_overrides.insert((section.path[1].clone(), target_chipset));
            }
            _ => {}
        }
    }
    for (base_hud, target_chipset) in &hud_overrides {
        ensure!(
            huds.contains(base_hud),
            "@Hud/{base_hud}/{} overrides unknown base @Hud/{base_hud}",
            target_chipset.id()
        );
    }

    // Parse & validate `@Actor/<name>`.
    let mut actors = BTreeMap::new();
    let mut actor_oam = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Actor") {
            continue;
        }
        ensure!(section.path.len() == 2, "Expected @Actor/<name>");
        let actor_name = section.path[1].clone();
        let sprite = section_str(section, "sprite")
            .with_context(|| format!("@Actor/{actor_name}: missing sprite"))?
            .to_string();
        let sprite_meta = assets.sprites.get(&sprite).with_context(|| {
            format!("@Actor/{actor_name}: unknown sprite '{sprite}'")
        })?;
        let behavior = section_str(section, "behavior")
            .unwrap_or("custom")
            .to_string();
        ensure!(
            VALID_BEHAVIORS.contains(&behavior.as_str()),
            "@Actor/{actor_name}: unknown behavior '{behavior}'. Valid behaviors: {}",
            VALID_BEHAVIORS.join(", ")
        );
        let max_instances = section_usize(section, "max_instances", 1)?;
        ensure!(
            max_instances >= 1,
            "@Actor/{actor_name}: max_instances must be at least 1"
        );
        actor_oam.insert(actor_name.clone(), max_instances * sprite_meta.oam_tiles);
        actors.insert(
            actor_name.clone(),
            RetroActor {
                name: actor_name,
                sprite,
                behavior,
                max_instances,
            },
        );
    }

    // Parse & validate `@Room/<name>` (and `@Room/<name>/<chipset>` overrides).
    let mut rooms = BTreeMap::new();
    let mut room_overrides = BTreeSet::new();
    let mut room_actors: Vec<BTreeSet<String>> = Vec::new();
    for section in &doc.sections {
        let head = section.path.first().map(String::as_str);
        if head != Some("Room") && head != Some("Map") {
            continue;
        }
        ensure!(
            section.path.len() == 2 || section.path.len() == 3,
            "Expected @Room/<name> or @Room/<name>/<chipset>, got @{}",
            section.path.join("/")
        );
        let room_name = section.path[1].clone();
        let override_chipset = if section.path.len() == 3 {
            Some(Chipset::parse(&section.path[2]).with_context(|| {
                format!(
                    "@Room/{room_name}/{}: unknown chipset override",
                    section.path[2]
                )
            })?)
        } else {
            None
        };
        let room_label = match override_chipset {
            Some(c) => format!("{room_name}/{}", c.id()),
            None => room_name.clone(),
        };
        let scroll = section_str(section, "scroll").unwrap_or("none").to_string();
        ensure!(
            matches!(scroll.as_str(), "none" | "horizontal" | "vertical" | "free"),
            "@Room/{room_label}: scroll must be none, horizontal, vertical, or free"
        );
        let hud = section_str(section, "hud").map(str::to_string);
        if let Some(ref h) = hud {
            ensure!(
                huds.contains(h),
                "@Room/{room_label}: unknown @Hud/{h}"
            );
        }
        let room_music = section_str(section, "music").map(str::to_string);
        if let Some(ref m) = room_music {
            ensure!(
                music.contains(m),
                "@Room/{room_label}: unknown @Music/{m}"
            );
        }

        let legend_obj = section
            .kv
            .get("legend")
            .map(json_value)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        for (sym, target) in &legend_obj {
            ensure!(
                sym.chars().count() == 1,
                "@Room/{room_label}: legend symbol '{sym}' must be a single character"
            );
            if let Some(target_name) = target.as_str() {
                ensure!(
                    assets.tiles.contains_key(target_name) || actors.contains_key(target_name),
                    "@Room/{room_label}: legend '{sym}' references unknown @Tile or @Actor '{target_name}'"
                );
            }
        }

        let grid = section
            .series
            .get("grid")
            .with_context(|| format!("@Room/{room_label}: missing grid:"))?;
        ensure!(!grid.is_empty(), "@Room/{room_label}: grid: cannot be empty");
        let mut width_tiles = None;
        let mut placed = BTreeSet::new();
        for (r_idx, row_val) in grid.iter().enumerate() {
            let row_json = json_value(row_val);
            let row = row_json
                .as_str()
                .with_context(|| format!("@Room/{room_label}: grid row {} must be a string", r_idx + 1))?;
            let w = *width_tiles.get_or_insert(row.chars().count());
            ensure!(
                row.chars().count() == w,
                "@Room/{room_label}: grid row {} has length {}, expected {w}",
                r_idx + 1,
                row.chars().count()
            );
            for ch in row.chars() {
                if ch == '.' || ch == ' ' {
                    continue;
                }
                let key = ch.to_string();
                ensure!(
                    legend_obj.contains_key(&key),
                    "@Room/{room_label}: grid row {} uses symbol '{ch}' which is missing from legend",
                    r_idx + 1
                );
                if let Some(name) = legend_obj[&key].as_str().filter(|n| actors.contains_key(*n)) {
                    placed.insert(name.to_string());
                }
            }
        }
        room_actors.push(placed);
        let width_tiles = width_tiles.unwrap_or(0);
        let height_tiles = grid.len();
        let effective_budget = override_chipset
            .map(Chipset::budget)
            .unwrap_or(strictest_budget);
        if scroll == "none" {
            let max_cols = (effective_budget.screen_width / 8) as usize;
            let max_rows = (effective_budget.screen_height / 8) as usize;
            ensure!(
                width_tiles <= max_cols && height_tiles <= max_rows,
                "@Room/{room_label} has scroll = none with {width_tiles}x{height_tiles} tiles, exceeding viewport of {max_cols}x{max_rows} tiles ({}x{} px). Set scroll = horizontal|vertical|free or reduce the grid size.",
                effective_budget.screen_width,
                effective_budget.screen_height
            );
        }
        if let Some(c) = override_chipset {
            room_overrides.insert((room_name, c));
        } else {
            rooms.insert(
                room_name.clone(),
                RetroRoom {
                    name: room_name,
                    width_tiles,
                    height_tiles,
                    scroll,
                    hud,
                    music: room_music,
                },
            );
        }
    }
    for (base_room, target_chipset) in &room_overrides {
        ensure!(
            rooms.contains_key(base_room),
            "@Room/{base_room}/{} overrides unknown base @Room/{base_room}",
            target_chipset.id()
        );
    }

    // Only one room is loaded at a time, so budgets follow the busiest room.
    // Actors no room places (projectiles, drops) can appear in any of them.
    let busiest_room = |cost: &dyn Fn(&str) -> usize| -> usize {
        let unplaced: usize = actors
            .keys()
            .filter(|n| !room_actors.iter().any(|r| r.contains(*n)))
            .map(|n| cost(n))
            .sum();
        let placed = room_actors
            .iter()
            .map(|r| r.iter().map(|n| cost(n)).sum::<usize>())
            .max()
            .unwrap_or(0);
        unplaced + placed
    };
    let estimated_max_oam = busiest_room(&|n| actor_oam[n]);
    let effective_max_sprites = supported
        .iter()
        .map(|c| {
            let base = c.budget().max_hardware_sprites;
            let multiplex = targets
                .get(c)
                .and_then(|t| t.settings.get("sprite_multiplex"))
                .map(|v| v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            if multiplex {
                base.saturating_mul(4)
            } else {
                base
            }
        })
        .min()
        .unwrap_or(strictest_budget.max_hardware_sprites);

    ensure!(
        estimated_max_oam <= effective_max_sprites,
        "Actors in the busiest room can allocate up to {estimated_max_oam} hardware sprites (OAM), exceeding the strictest supported chipset limit of {effective_max_sprites}. Lower max_instances, shrink sprite dimensions, or enable `sprite_multiplex = true` in @Target/<chipset>."
    );

    // Parse `@Menu/<name>` and validate target rooms/menus.
    let mut menus = BTreeMap::new();
    for decl in &doc.declarations {
        if decl.path.first().map(String::as_str) != Some("Menu") {
            continue;
        }
        ensure!(decl.path.len() == 2, "Expected @Menu/<name>");
        let menu_name = decl.path[1].clone();
        let mut title = menu_name.clone();
        let mut targets = Vec::new();
        for stmt in &decl.statements {
            match stmt {
                SourceStatement::Assignment { name, value } if name == "title" => {
                    title = value.trim().trim_matches('"').to_string();
                }
                SourceStatement::Block { name, body } if name == "items" => {
                    for item in body {
                        if let SourceStatement::Arrow { right, .. } = item {
                            targets.push(right.trim().to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        menus.insert(
            menu_name.clone(),
            RetroMenu {
                name: menu_name,
                title,
                targets,
            },
        );
    }

    for menu in menus.values() {
        for target in &menu.targets {
            ensure!(
                rooms.contains_key(target)
                    || menus.contains_key(target)
                    || target.eq_ignore_ascii_case("load")
                    || doc.sections.iter().any(|s| {
                        s.path.first().map(String::as_str) == Some("Cutscene")
                            && s.path.get(1).map(String::as_str) == Some(target.as_str())
                    }),
                "@Menu/{}: item target '{target}' is not a declared @Room, @Menu, @Cutscene, or 'load'",
                menu.name
            );
        }
    }

    // Count `@Rule/<name>` triggers (`when ...:` blocks).
    let mut rules_count = 0usize;
    for decl in &doc.declarations {
        if decl.path.first().map(String::as_str) == Some("Rule") {
            for stmt in &decl.statements {
                match stmt {
                    SourceStatement::Block { name, .. }
                        if name.trim_start().starts_with("when ") =>
                    {
                        rules_count += 1;
                    }
                    SourceStatement::Text(line) if line.trim_start().starts_with("when ") => {
                        rules_count += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    if rules_count == 0 {
        for section in &doc.sections {
            if section.path.first().map(String::as_str) == Some("Rule") {
                rules_count += section
                    .series
                    .keys()
                    .filter(|k| k.trim_start().starts_with("when "))
                    .count();
            }
        }
    }

    // Validate `@Scene/<name>` start reference if declared.
    for section in &doc.sections {
        if section.path.first().map(String::as_str) == Some("Scene") {
            if let Some(start) = section_str(section, "start") {
                ensure!(
                    rooms.contains_key(start) || menus.contains_key(start),
                    "@Scene/{}: start = '{start}' is not a declared @Room or @Menu",
                    section.path.get(1).map(String::as_str).unwrap_or("main")
                );
            }
        }
    }

    ensure!(
        !rooms.is_empty(),
        "Retro game requires at least one @Room/<name> (or @Map/<name>)"
    );

    // Estimate Work RAM footprint:
    // - 512 bytes base (256B OAM shadow + stack + HAL/input/audio state)
    // - 16 bytes per live actor instance slot in the busiest room
    // - 8 bytes per `@Logic` state variable (if any)
    // - 64 bytes per room with mutable `breakable` tiles (bitfield for broken tiles)
    let total_actor_instances: usize = busiest_room(&|n| actors[n].max_instances);
    let mut logic_state_vars_decl = 0usize;
    for decl in &doc.declarations {
        if decl.path.first().map(String::as_str) == Some("Logic") {
            for stmt in &decl.statements {
                if let SourceStatement::Block { name, body } = stmt {
                    if name == "state" {
                        logic_state_vars_decl += body.len();
                    }
                }
            }
        }
    }
    let mut logic_state_vars_sec = 0usize;
    for section in &doc.sections {
        if section.path.first().map(String::as_str) == Some("Logic") {
            if let Some(entries) = section.series.get("state") {
                logic_state_vars_sec += entries.len();
            }
        }
    }
    let logic_state_vars = logic_state_vars_decl.max(logic_state_vars_sec);
    let has_breakable_tiles = assets.tiles.values().any(|t| t.breakable);
    let breakable_ram = if has_breakable_tiles { rooms.len() * 64 } else { 0 };
    let estimated_ram_bytes =
        512 + (total_actor_instances * 16) + (logic_state_vars * 8) + breakable_ram;
    ensure!(
        estimated_ram_bytes <= strictest_budget.work_ram_bytes,
        "Estimated Work RAM ({estimated_ram_bytes} bytes) exceeds the strictest supported chipset limit of {} bytes. Reduce actor max_instances or @Logic state variables.",
        strictest_budget.work_ram_bytes
    );

    let rpg = rpg::parse_and_validate_rpg(doc, &assets, &actors, &rooms, &music, &sounds)?;

    Ok(RetroProject {
        name,
        supported,
        region,
        tick_rate,
        speed,
        mapper,
        strictest_budget,
        assets,
        actors,
        rooms,
        room_overrides,
        menus,
        huds,
        hud_overrides,
        targets,
        sounds,
        music,
        rules_count,
        estimated_max_oam,
        estimated_ram_bytes,
        rpg,
        looks,
        screens,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_parser::load_rune_document_from_path;
    use std::path::Path;

    #[test]
    fn cavern_hop_parses_tick_rate_and_speed_and_renders_fixed_timestep_dial() {
        let doc = load_rune_document_from_path(Path::new(
            "examples/games/retro/cavern_hop/cavern_hop.rune",
        ))
        .unwrap();
        let project = parse_and_validate(&doc).unwrap();
        assert_eq!(project.tick_rate, 60);
        assert!((project.speed - 1.0).abs() < 1e-9);
        let html = web_preview::compile_retro_web_html(&doc, None).unwrap();
        assert!(html.contains("\"tickRate\":60"));
        assert!(html.contains("\"speed\":1.0"));
        assert!(html.contains("id=\"speed-dial\""));
        assert!(html.contains("tickAccumulator"));
    }

    #[test]
    fn yak_boy_rpg_validates_and_compiles_atb_jobs_and_dialogs() {
        let doc = load_rune_document_from_path(Path::new(
            "examples/games/retro/yak_boy/yak_boy.rune",
        ))
        .unwrap();
        let project = parse_and_validate(&doc).unwrap();
        let rpg = project.rpg.as_ref().expect("expected RetroRpgData");
        assert_eq!(rpg.jobs.len(), 12);
        assert_eq!(rpg.party.len(), 4);
        assert_eq!(project.rooms.len(), 19);
        assert!(project.rooms.contains_key("south_vancouver"));
        assert!(project.rooms.contains_key("greater_vancouver"));
        assert!(project.rooms.contains_key("canada_overworld"));
        assert!(project.rooms.contains_key("kamloops"));
        assert!(project.rooms.contains_key("shuswap_lake"));
        assert!(project.rooms.contains_key("greater_toronto"));
        assert!(project.rooms.contains_key("toronto_ice_vault"));
        assert!(project.rooms.contains_key("rockies_cavern"));
        assert!(rpg.encounters.contains_key("roomba_boss_fight"));
        assert_eq!(rpg.enemies["roomba_boss"].guard_item.as_deref(), Some("gym_sock"));
        assert_eq!(rpg.enemies["mall_cop_boss"].guard_flag.as_deref(), Some("stereo_mall_got"));
        assert!(rpg.adventures.len() == 4);
        assert!(rpg.pictures.all.contains_key("join_gordy"));
        assert!(rpg.pictures.all.contains_key("boss_roomba"));

        // Verify native NES & SNES C/ROM codegen compiles the full RPG project and emits RPG ROM tables!
        let nes_ir = crate::apps::retro::nes_codegen::compile(&doc).unwrap();
        let tmp_nes = tempfile::tempdir().unwrap();
        crate::apps::retro::nes_codegen::emit_nes_c_project(&nes_ir, tmp_nes.path()).unwrap();
        let nes_hdr = std::fs::read_to_string(tmp_nes.path().join("game_data.h")).unwrap();
        assert!(nes_hdr.contains("#define RETRO_HAS_RPG 1"));
        assert!(nes_hdr.contains("RPG_PARTY"));
        assert!(nes_hdr.contains("RPG_JOBS"));
        assert!(nes_hdr.contains("RPG_FOES"));
        assert!(nes_hdr.contains("RPG_HOOKS"));
        assert!(nes_hdr.contains("RPG_DIALOGS"));

        let tmp_snes = tempfile::tempdir().unwrap();
        crate::apps::retro::snes_codegen::emit_snes_c_project(&doc, tmp_snes.path()).unwrap();
        let snes_hdr = std::fs::read_to_string(tmp_snes.path().join("game_data.h")).unwrap();
        assert!(snes_hdr.contains("#define RETRO_HAS_RPG 1"));
        for table in ["RPG_HOOKS", "RPG_ENCS", "RPG_FOES", "RPG_ITEMS", "RPG_SHOPS", "RPG_DIALOGS"] {
            assert!(snes_hdr.contains(table), "{table} missing");
        }
        // Dialogs reached only by winning a battle, and guard clues, come from the game's own files.
        assert!(snes_hdr.contains("/* room_wave_2_intro */"));
        assert!(snes_hdr.contains("IT ATE THE SOCK! IT'S CHOKING!"));
        // The engine itself must stay free of any one game's words.
        let engine = crate::apps::retro::rpg_core::core_c().to_ascii_uppercase();
        for word in ["YAK", "GORDY", "SOCK", "FLOPPY", "MIXTAPE", "ROOMBA"] {
            assert!(!engine.contains(word), "{word} is hard-coded in rpg_core.c");
        }
        let web = include_str!("../../../runtime/rune-web/src/retro/rpg.js").to_ascii_uppercase();
        for word in ["YAK_BOY", "GORDY", "SOCK", "MIXTAPE", "SQUAD", "56K"] {
            assert!(!web.contains(word), "{word} is hard-coded in rpg.js");
        }
        assert!(snes_hdr.contains("RPG_SAY_NEW_JOB(name) do { rpg_s(\"MIXTAPE UNLOCKED: \"); rpg_s(name);"));
        assert!(rpg.encounters.contains_key("mall_cop_fight"));
        assert!(rpg.encounters.contains_key("hoa_dozer_fight"));
        assert!(rpg.encounters.contains_key("vance_final_fight"));
        assert!(rpg.dialogs.contains_key("gordy_join"));
        assert!(rpg.dialogs.contains_key("final_ending"));
        let html = web_preview::compile_retro_web_html(&doc, None).unwrap();
        assert!(html.contains("rpgRenderBattle"));
        assert!(html.contains("\"METALHEAD\""));
        assert!(html.contains("\"BMX RIDER\""));
        assert!(html.contains("\"MEGA-ROOMBA\""));
        assert!(html.contains("\"HOA DOZER\""));
        assert!(html.contains("\"DIR. VANCE\""));
        assert!(html.contains("\"REBOOTER\""));
        assert!(html.contains("A • ACTION"));
        assert!(html.contains("B • BACK"));
        assert!(!html.contains("A • JUMP"));
        assert!(html.contains("\"crt_slam\""));
        assert!(html.contains("\"YAK BOY!\""));
        assert!(html.contains("playRetroVoice"));
        assert!(html.contains("rpgRenderCutscene"));
        assert!(html.contains("\"messy_room\""));
        assert!(html.contains("\"trouble_descends\""));
        assert!(html.contains("id=\"btn-power\""));
        assert!(html.contains("id=\"cart-bay\""));
        assert!(html.contains("drag-hand-ghost"));
        assert!(html.contains("Cartridges"));
        assert!(html.contains("data:image/jpeg;base64,"));
        assert!(
            html.contains("selectMusic(RETRO_GAME.menu.music,!0)")
                || html.contains("selectMusic(RETRO_GAME.menu.music, true)")
        );
        assert!(html.contains("\"THE NEXT FRONTIER\""));
        assert!(html.contains("\"LOAD\""));
        assert!(html.contains("YAK BOY"));
    }
}
