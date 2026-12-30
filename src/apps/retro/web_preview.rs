//! Phase 1 Web Preview (`retro-web`):
//! Compiles a `@App type = retro` `.rune` game into a self-contained single-file
//! HTML5 playable preview with AOT-generated JavaScript rules, live chipset
//! switching (resolution + `@Palette/<name>/<chipset>` + `@Hud/<name>/<chipset>`
//! + `@Target/<chipset>`), crisp pixelated Canvas rendering, and Web Audio API
//! 8-bit chiptune SFX.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesRuleAction, BEHAV_BOUNCE, BEHAV_PATROL, BEHAV_PLATFORMER_PLAYER,
    BEHAV_TOPDOWN_PLAYER, COLL_HAZARD, COLL_ONE_WAY, COLL_SOLID,
};
use crate::apps::retro::parse_and_validate;
use crate::rune_ast::{RuneDocument, Value};
use anyhow::Result;
use serde_json::{json, Map, Value as Json};
use std::collections::BTreeMap;
use std::fmt::Write as FmtWrite;

fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

/// Extract RGB hex palettes for base `@Palette/<name>` and `@Palette/<name>/<chipset>` overrides.
fn collect_web_palettes(doc: &RuneDocument) -> Json {
    let mut base = Map::new();
    let mut overrides = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Palette") {
            continue;
        }
        let Some(colors_obj) = section
            .kv
            .get("colors")
            .map(json_value)
            .and_then(|v| v.as_object().cloned())
        else {
            continue;
        };
        let mut color_list: Vec<(u32, String)> = Vec::new();
        for val in colors_obj.values().filter_map(Json::as_str) {
            if val == "transparent" {
                continue;
            }
            if val.len() == 7 && val.starts_with('#') {
                if let Ok(rgb) = u32::from_str_radix(&val[1..], 16) {
                    let r = (rgb >> 16) & 0xFF;
                    let g = (rgb >> 8) & 0xFF;
                    let b = rgb & 0xFF;
                    color_list.push((r * 299 + g * 587 + b * 114, val.to_string()));
                }
            }
        }
        color_list.sort_by_key(|(lum, _)| *lum);
        let hexes: Vec<String> = color_list.into_iter().map(|(_, h)| h).collect();
        if section.path.len() == 2 {
            base.insert(section.path[1].clone(), json!(hexes));
        } else if section.path.len() == 3 {
            let key = format!("{}/{}", section.path[1], section.path[2].to_ascii_lowercase());
            overrides.insert(key, json!(hexes));
        }
    }
    json!({ "base": base, "overrides": overrides })
}

/// Extract decoded 8x8 tile and sprite pixel arrays (`0..=3`) from the compiled CHR-ROM.
fn decode_chr_tiles(chr: &[u8; 8192], base_offset: usize, count: usize) -> Vec<Vec<u8>> {
    let mut out = Vec::with_capacity(count);
    for t in 0..count {
        let off = base_offset + t * 16;
        let mut px = Vec::with_capacity(64);
        for y in 0..8 {
            let p0 = chr[off + y];
            let p1 = chr[off + 8 + y];
            for x in 0..8 {
                let bit = 7 - x;
                px.push(((p0 >> bit) & 1) | (((p1 >> bit) & 1) << 1));
            }
        }
        out.push(px);
    }
    out
}

/// Generate AOT JavaScript functions for `@Rule` stomp, actor-vs-actor, and hazard triggers.
fn generate_aot_rules_js(
    rules: &[crate::apps::retro::nes_assets::NesRule],
) -> (String, String, String) {
    let mut stomp_js = String::new();
    let mut actor_js = String::new();
    let mut hazard_js = String::new();

    for rule in rules {
        let mut body = String::new();
        for action in &rule.actions {
            match action {
                NesRuleAction::AddScore(n) => {
                    let _ = writeln!(
                        body,
                        "      state.score += {n}; spawnPopup((typeof other !== 'undefined' ? other.x : ent.x), (typeof other !== 'undefined' ? other.y : ent.y) - 4, '+{n}', '#ffcd75');"
                    );
                }
                NesRuleAction::DamagePlayer(n) => {
                    let _ = writeln!(
                        body,
                        "      if (state.invuln <= 0) {{ state.hp = Math.max(0, state.hp - {n}); state.invuln = 45; state.shake = 6; spawnBurst(ent.x + 4, ent.y + 4, '#ff4d6d', 10); spawnPopup(ent.x, ent.y - 6, 'OUCH!', '#ff5577'); }}"
                    );
                }
                NesRuleAction::HealPlayer(n) => {
                    let _ = writeln!(
                        body,
                        "      state.hp = Math.min(5, state.hp + {n}); spawnBurst((typeof other !== 'undefined' ? other.x : ent.x) + 4, (typeof other !== 'undefined' ? other.y : ent.y) + 4, '#4ae396', 10); spawnPopup(ent.x, ent.y - 8, '+{n} HP', '#4ae396');"
                    );
                }
                NesRuleAction::PlaySfx(sid) => {
                    let _ = writeln!(body, "      playSfx({sid});");
                }
                NesRuleAction::DestroyOther => {
                    body.push_str("      spawnBurst(other.x + 4, other.y + 4, '#73eff7', 7); other.active = false;\n");
                }
                NesRuleAction::BouncePlayer => {
                    body.push_str("      ent.vy = -4; state.gravTick = 0; state.shake = 4;\n");
                }
                NesRuleAction::Respawn => {
                    body.push_str("      ent.x = state.spawnX; ent.y = state.spawnY; ent.vy = 0;\n");
                }
                NesRuleAction::GotoRoom(rid) => {
                    let _ = writeln!(body, "      loadRoom({rid}); return;");
                }
                NesRuleAction::NextLevel => {
                    body.push_str("      advanceLevel(); return;\n");
                }
            }
        }
        if rule.target_is_hazard {
            let _ = writeln!(
                hazard_js,
                "    if (ent.def === {}) {{\n{}    }}",
                rule.subject_actor, body
            );
        } else if rule.is_stomp {
            let _ = writeln!(
                stomp_js,
                "    if (ent.def === {} && other.def === {}) {{\n{}      return true;\n    }}",
                rule.subject_actor, rule.target_id, body
            );
        } else {
            let _ = writeln!(
                actor_js,
                "    if (ent.def === {} && other.def === {}) {{\n{}    }}",
                rule.subject_actor, rule.target_id, body
            );
        }
    }
    (stomp_js, actor_js, hazard_js)
}

/// Compile scoped `@Room/<name>/<chipset>` overrides (supporting 40-tile / 320px widescreen rooms).
fn collect_web_room_overrides(
    doc: &RuneDocument,
    project: &crate::apps::retro::RetroProject,
    ir: &crate::apps::retro::nes_assets::NesCompiledGame,
) -> Json {
    let mut tile_ids = BTreeMap::new();
    let mut tile_flags = BTreeMap::new();
    let mut next_tid: u8 = 1;
    for (tname, tile) in &project.assets.tiles {
        if next_tid == 0x20 {
            next_tid = 0x60;
        }
        tile_ids.insert(tname.clone(), next_tid);
        let mut f = 0u8;
        if tile.solid {
            f |= COLL_SOLID;
        }
        if tile.hazard {
            f |= COLL_HAZARD;
        }
        if tile.one_way {
            f |= COLL_ONE_WAY;
        }
        tile_flags.insert(tname.clone(), f);
        next_tid = next_tid.saturating_add(1);
    }
    let actor_indices: BTreeMap<String, usize> = ir
        .actors
        .iter()
        .enumerate()
        .map(|(i, a)| (a.name.clone(), i))
        .collect();
    let music_indices: BTreeMap<String, i8> = ir
        .music
        .iter()
        .enumerate()
        .map(|(i, m)| (m.name.clone(), i as i8))
        .collect();

    let mut overrides = Map::new();
    for section in &doc.sections {
        let head = section.path.first().map(String::as_str);
        if (head != Some("Room") && head != Some("Map")) || section.path.len() != 3 {
            continue;
        }
        let room_name = &section.path[1];
        let chipset_id = section.path[2].to_ascii_lowercase();
        let Some(grid) = section.series.get("grid") else {
            continue;
        };
        let legend = section
            .kv
            .get("legend")
            .map(json_value)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        let width_tiles = grid
            .first()
            .and_then(|r| json_value(r).as_str().map(|s| s.chars().count()))
            .unwrap_or(32)
            .clamp(16, 64);
        let height_tiles = 28usize;
        let rows_count = grid.len().min(height_tiles);
        let y_offset = height_tiles.saturating_sub(rows_count);

        let mut nt = vec![0u8; width_tiles * height_tiles];
        let mut coll = vec![0u8; width_tiles * height_tiles];
        let mut spawns = Vec::new();
        for (r_idx, row_val) in grid.iter().take(height_tiles).enumerate() {
            let row_json = json_value(row_val);
            let row = row_json.as_str().unwrap_or("");
            let ty = y_offset + r_idx;
            for (tx, ch) in row.chars().take(width_tiles).enumerate() {
                if ch == '.' || ch == ' ' {
                    continue;
                }
                let sym = ch.to_string();
                let Some(target) = legend.get(&sym).and_then(Json::as_str) else {
                    continue;
                };
                if let Some(&tid) = tile_ids.get(target) {
                    let cell = ty * width_tiles + tx;
                    nt[cell] = tid;
                    coll[cell] = tile_flags.get(target).copied().unwrap_or(0);
                } else if let Some(&aid) = actor_indices.get(target) {
                    spawns.push(json!({ "def": aid, "x": tx * 8, "y": ty * 8 }));
                }
            }
        }
        let music = section
            .kv
            .get("music")
            .and_then(Value::as_str)
            .and_then(|m| music_indices.get(m).copied())
            .unwrap_or(-1);
        overrides.insert(
            format!("{room_name}/{chipset_id}"),
            json!({
                "name": room_name,
                "w": width_tiles,
                "h": height_tiles,
                "nt": nt,
                "coll": coll,
                "spawns": spawns,
                "music": music,
            }),
        );
    }
    Json::Object(overrides)
}

/// Compile rich 4bpp `@Sprite/<name>/<chipset|16bit>` overrides directly into RGB pixel grids
/// so 16-bit consoles (Genesis, SNES, GBA, Neo Geo, Amiga) display multi-color shaded sprites.
fn collect_web_sprite_overrides(doc: &RuneDocument) -> Json {
    let mut raw_pals: BTreeMap<String, BTreeMap<u8, String>> = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Palette") {
            continue;
        }
        let key = section.path[1..].join("/").to_ascii_lowercase();
        let Some(colors_obj) = section
            .kv
            .get("colors")
            .map(json_value)
            .and_then(|v| v.as_object().cloned())
        else {
            continue;
        };
        let mut sym_map = BTreeMap::new();
        for (sym, val) in colors_obj {
            if let (Some(b), Some(hex)) = (sym.bytes().next(), val.as_str()) {
                if hex != "transparent" {
                    sym_map.insert(b, hex.to_string());
                }
            }
        }
        raw_pals.insert(key, sym_map);
    }

    let mut overrides = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Sprite") || section.path.len() < 2 {
            continue;
        }
        let last = section.path.last().map(String::as_str).unwrap_or("");
        let is_ov = section.path.len() >= 3
            && (last.eq_ignore_ascii_case("16bit")
                || last.eq_ignore_ascii_case("8bit")
                || last.eq_ignore_ascii_case("handheld")
                || Chipset::parse(last).is_ok());
        let Some(rows) = section.series.get("pixels") else {
            continue;
        };
        let h = rows.len();
        let w = rows
            .first()
            .and_then(|r| json_value(r).as_str().map(|s| s.len()))
            .unwrap_or(8)
            .max(1);
        // Include all scoped overrides AND any base sprites larger than 8x8 (e.g. 16x16 characters & portraits)
        if !is_ov && w <= 8 && h <= 8 {
            continue;
        }
        let key = section.path[1..].join("/");
        let pal_name = section
            .kv
            .get("palette")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let sym_map = if is_ov {
            raw_pals
                .get(&format!("{pal_name}/{}", last.to_ascii_lowercase()))
                .or_else(|| raw_pals.get(&format!("{pal_name}/snes")))
                .or_else(|| raw_pals.get(&format!("{pal_name}/genesis")))
                .or_else(|| raw_pals.get(&pal_name))
        } else {
            raw_pals.get(&pal_name)
        };
        let Some(sym_map) = sym_map else {
            continue;
        };
        let mut px: Vec<Option<String>> = Vec::new();
        for row_val in rows {
            let rj = json_value(row_val);
            let row = rj.as_str().unwrap_or("");
            for b in row.bytes() {
                px.push(sym_map.get(&b).cloned());
            }
        }
        overrides.insert(key, json!({ "w": w, "h": h, "px": px }));
    }
    Json::Object(overrides)
}

/// Compile rich 4bpp `@Tile/<name>/<chipset|16bit>` overrides directly into RGB pixel grids
/// so 16-bit consoles (SNES, Genesis, GBA, SMS, PCE) display multi-color shaded background tiles.
fn collect_web_tile_overrides(doc: &RuneDocument) -> Json {
    let mut raw_pals: BTreeMap<String, BTreeMap<u8, String>> = BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Palette") {
            continue;
        }
        let key = section.path[1..].join("/").to_ascii_lowercase();
        let Some(colors_obj) = section
            .kv
            .get("colors")
            .map(json_value)
            .and_then(|v| v.as_object().cloned())
        else {
            continue;
        };
        let mut sym_map = BTreeMap::new();
        for (sym, val) in colors_obj {
            if let (Some(b), Some(hex)) = (sym.bytes().next(), val.as_str()) {
                if hex != "transparent" {
                    sym_map.insert(b, hex.to_string());
                }
            }
        }
        raw_pals.insert(key, sym_map);
    }

    let mut overrides = Map::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Tile") || section.path.len() != 3 {
            continue;
        }
        let last = section.path[2].as_str();
        let is_ov = last.eq_ignore_ascii_case("16bit")
            || last.eq_ignore_ascii_case("8bit")
            || last.eq_ignore_ascii_case("handheld")
            || Chipset::parse(last).is_ok();
        if !is_ov {
            continue;
        }
        let key = format!("{}/{}", section.path[1], last.to_ascii_lowercase());
        let pal_name = section
            .kv
            .get("palette")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let sym_map = raw_pals
            .get(&format!("{pal_name}/{}", last.to_ascii_lowercase()))
            .or_else(|| raw_pals.get(&format!("{pal_name}/snes")))
            .or_else(|| raw_pals.get(&format!("{pal_name}/genesis")))
            .or_else(|| raw_pals.get(&pal_name));
        let Some(sym_map) = sym_map else {
            continue;
        };
        let Some(rows) = section.series.get("pixels") else {
            continue;
        };
        let h = rows.len();
        let mut w = 8usize;
        let mut px: Vec<Option<String>> = Vec::new();
        for row_val in rows {
            let rj = json_value(row_val);
            let row = rj.as_str().unwrap_or("");
            w = row.len().max(1);
            for b in row.bytes() {
                px.push(sym_map.get(&b).cloned());
            }
        }
        overrides.insert(key, json!({ "w": w, "h": h, "px": px }));
    }
    Json::Object(overrides)
}

/// Compile a `@App type = retro` `.rune` document into a standalone single-file
/// `retro-web` HTML5 playable preview.
pub fn compile_retro_web_html(
    doc: &RuneDocument,
    initial_chipset: Option<Chipset>,
) -> Result<String> {
    let project = parse_and_validate(doc)?;
    let ir = compile_nes_game(doc)?;
    let room_overrides_json = collect_web_room_overrides(doc, &project, &ir);
    let sprite_overrides_json = collect_web_sprite_overrides(doc);
    let tile_overrides_json = collect_web_tile_overrides(doc);

    let mut sorted_supported = project.supported.clone();
    sorted_supported.sort_by_key(|c| (c.release_year(), c.id()));

    let default_chipset = initial_chipset
        .filter(|c| sorted_supported.contains(c))
        .unwrap_or_else(|| sorted_supported[0]);

    let palettes_json = collect_web_palettes(doc);
    let bg_tiles = decode_chr_tiles(&ir.chr_rom, 0, 32);
    let spr_tiles = decode_chr_tiles(&ir.chr_rom, 4096, 32);

    let chipsets_meta: Vec<Json> = sorted_supported
        .iter()
        .map(|&c| {
            let b = c.budget();
            let target_cfg: BTreeMap<String, String> = project
                .targets
                .get(&c)
                .map(|t| t.settings.clone())
                .unwrap_or_default();
            let audio_chip = match c {
                Chipset::Atari2600 => "tia",
                Chipset::Atari800 | Chipset::Atari7800 => "pokey",
                Chipset::C64 => "sid",
                Chipset::ZxSpectrum => "beeper",
                Chipset::Genesis => "ym2612",
                Chipset::Neogeo => "ym2610",
                Chipset::Snes => "spc700",
                Chipset::Amiga => "paula",
                Chipset::Gba => "pcm",
                Chipset::Pce => "huc6280",
                Chipset::Sms | Chipset::Gg => "psg",
                Chipset::Gb | Chipset::Gbc => "dmg",
                Chipset::Nes => "2a03",
            };
            let chunky_pixels = matches!(c, Chipset::Atari2600 | Chipset::C64 | Chipset::Atari800);
            let tile_step: u8 = match c {
                Chipset::Atari2600 => 4,
                Chipset::C64 | Chipset::Atari800 => 2,
                _ => 1,
            };
            let border_color = target_cfg
                .get("border")
                .cloned()
                .or_else(|| match c {
                    Chipset::Atari2600 => Some("#1e1208".to_string()),
                    Chipset::C64 => Some("#6c5eb5".to_string()),
                    Chipset::Atari800 => Some("#2c2016".to_string()),
                    Chipset::ZxSpectrum => Some("#000000".to_string()),
                    _ => None,
                });
            let is_16bit_audio = matches!(
                c,
                Chipset::Amiga
                    | Chipset::Pce
                    | Chipset::Genesis
                    | Chipset::Neogeo
                    | Chipset::Snes
                    | Chipset::Gba
            );
            let profile = c.era_profile();
            json!({
                "id": c.id(),
                "label": c.id().to_ascii_uppercase(),
                "year": c.release_year(),
                "yearEnd": c.lifespan_end(),
                "category": c.category(),
                "name": c.display_name(),
                "era": profile.era,
                "cpu": profile.cpu,
                "video": profile.video,
                "audio": profile.audio,
                "story": profile.story,
                "previewNote": profile.preview_note,
                "width": b.screen_width,
                "height": b.screen_height,
                "maxColors": b.max_colors_per_palette,
                "is16Bit": b.max_colors_per_palette >= 15,
                "is16BitAudio": is_16bit_audio,
                "audioChip": audio_chip,
                "chunkyPixels": chunky_pixels,
                "tileStep": tile_step,
                "borderColor": border_color,
                "maxOam": b.max_hardware_sprites,
                "ramBytes": b.work_ram_bytes,
                "target": target_cfg,
                "compactHud": project.hud_overrides.iter().any(|(_, hc)| *hc == c),
            })
        })
        .collect();

    let actors_json: Vec<Json> = ir
        .actors
        .iter()
        .map(|a| {
            json!({
                "name": a.name,
                "spriteName": a.sprite_name,
                "spriteTile": a.sprite_tile,
                "animTiles": a.anim_tiles[..a.anim_len as usize].to_vec(),
                "animFrames": a.anim_frame_names,
                "palSlot": a.palette_slot,
                "behavior": a.behavior,
                "w": a.hitbox_w,
                "h": a.hitbox_h,
                "speed": a.speed,
                "gravity": a.gravity,
                "gravityInterval": a.gravity_interval,
                "maxFall": a.max_fall,
                "jump": a.jump,
                "coyoteTicks": a.coyote_ticks,
                "jumpBuffer": a.jump_buffer,
                "hp": a.hp,
                "invulnTicks": a.invuln_ticks,
                "jumpSfx": a.jump_sfx,
            })
        })
        .collect();

    let rooms_json: Vec<Json> = if project.rpg.is_some() {
        // For RPG projects, preserve full 2D room dimensions (up to 64x64), top-aligned,
        // plus per-tile palette slot and encounter flag (0x10).
        let mut tile_ids = BTreeMap::new();
        let mut tile_flags = BTreeMap::new();
        let mut tile_pals = BTreeMap::new();
        let pal_order: Vec<String> = project.assets.palettes.keys().cloned().collect();
        let mut next_tid: u8 = 1;
        for (tname, tile) in &project.assets.tiles {
            if next_tid == 0x20 {
                next_tid = 0x60;
            }
            tile_ids.insert(tname.clone(), next_tid);
            let mut f = 0u8;
            if tile.solid {
                f |= COLL_SOLID;
            }
            if tile.hazard {
                f |= COLL_HAZARD;
            }
            if tile.one_way {
                f |= COLL_ONE_WAY;
            }
            if tile.encounter {
                f |= 0x10;
            }
            if tile.water {
                f |= 0x20;
            }
            tile_flags.insert(tname.clone(), f);
            let pslot = pal_order
                .iter()
                .position(|p| p == &tile.palette)
                .map(|i| (i & 3) as u8)
                .unwrap_or(0);
            tile_pals.insert(tname.clone(), pslot);
            next_tid = next_tid.saturating_add(1);
        }
        let actor_indices: BTreeMap<String, usize> = ir
            .actors
            .iter()
            .enumerate()
            .map(|(i, a)| (a.name.clone(), i))
            .collect();
        let music_indices: BTreeMap<String, i8> = ir
            .music
            .iter()
            .enumerate()
            .map(|(i, m)| (m.name.clone(), i as i8))
            .collect();
        let mut out = Vec::new();
        for section in &doc.sections {
            let head = section.path.first().map(String::as_str);
            if (head != Some("Room") && head != Some("Map")) || section.path.len() != 2 {
                continue;
            }
            let rname = section.path[1].clone();
            let Some(grid) = section.series.get("grid") else {
                continue;
            };
            let legend = section
                .kv
                .get("legend")
                .map(json_value)
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            let w = grid
                .first()
                .and_then(|r| json_value(r).as_str().map(|s| s.chars().count()))
                .unwrap_or(32)
                .clamp(8, 64);
            let h = grid.len().clamp(8, 64);
            let mut nt = vec![0u8; w * h];
            let mut coll = vec![0u8; w * h];
            let mut tpal = vec![0u8; w * h];
            let mut spawns = Vec::new();
            for (ty, row_val) in grid.iter().take(h).enumerate() {
                let row_json = json_value(row_val);
                let row = row_json.as_str().unwrap_or("");
                for (tx, ch) in row.chars().take(w).enumerate() {
                    if ch == '.' || ch == ' ' {
                        continue;
                    }
                    let sym = ch.to_string();
                    let Some(target) = legend.get(&sym).and_then(Json::as_str) else {
                        continue;
                    };
                    if let Some(&tid) = tile_ids.get(target) {
                        let cell = ty * w + tx;
                        nt[cell] = tid;
                        coll[cell] = tile_flags.get(target).copied().unwrap_or(0);
                        tpal[cell] = tile_pals.get(target).copied().unwrap_or(0);
                    } else if let Some(&aid) = actor_indices.get(target) {
                        spawns.push(json!({ "def": aid, "x": tx * 8, "y": ty * 8 }));
                    }
                }
            }
            let music = section
                .kv
                .get("music")
                .and_then(Value::as_str)
                .and_then(|m| music_indices.get(m).copied())
                .unwrap_or(-1);
            out.push(json!({
                "name": rname,
                "w": w,
                "h": h,
                "nt": nt,
                "coll": coll,
                "tilePal": tpal,
                "spawns": spawns,
                "music": music,
            }));
        }
        out
    } else {
        ir.rooms
            .iter()
            .map(|r| {
                let spawns: Vec<Json> = r
                    .spawns
                    .iter()
                    .map(|s| json!({ "def": s.actor_index, "x": s.x, "y": s.y }))
                    .collect();
                json!({
                    "name": r.name,
                    "w": 32,
                    "h": 30,
                    "nt": r.nametable.to_vec(),
                    "coll": r.collision.to_vec(),
                    "spawns": spawns,
                    "music": r.music_index,
                })
            })
            .collect()
    };

    let rpg_json: Json = if let Some(ref rpg_data) = project.rpg {
        let music_indices: BTreeMap<String, i8> = ir
            .music
            .iter()
            .enumerate()
            .map(|(i, m)| (m.name.clone(), i as i8))
            .collect();
        let sound_indices: BTreeMap<String, u8> = ir
            .sounds
            .iter()
            .enumerate()
            .map(|(i, s)| (s.name.clone(), i as u8))
            .collect();
        let room_indices: BTreeMap<String, usize> = rooms_json
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.get("name").and_then(Json::as_str).map(|n| (n.to_string(), i)))
            .collect();
        crate::apps::retro::rpg::rpg_to_json(
            rpg_data,
            &ir.sprite_tile_map,
            &music_indices,
            &sound_indices,
            &room_indices,
        )
    } else {
        Json::Null
    };

    let sounds_json: Vec<Json> = ir
        .sounds
        .iter()
        .map(|s| {
            json!({
                "name": s.name,
                "channel": s.channel,
                "timer": s.timer,
                "duration": s.duration_frames,
            })
        })
        .collect();

    let menu = ir.menus.first();
    let title_text = menu
        .map(|m| m.title.clone())
        .unwrap_or_else(|| project.name.clone());
    let subtitle_text = menu
        .map(|m| m.subtitle.clone())
        .unwrap_or_else(|| "PRESS START".to_string());
    let title_intro = menu.map(|m| m.intro.clone()).unwrap_or_default();
    let title_intro_voice = menu.map(|m| m.intro_voice.clone()).unwrap_or_default();
    let title_items: Vec<Json> = menu
        .map(|m| {
            m.items
                .iter()
                .map(|(label, target)| json!({ "label": label, "target": target }))
                .collect()
        })
        .unwrap_or_default();
    let title_music = menu.map(|m| m.music_index).unwrap_or(-1);
    let (go_title, go_sub, go_music) = ir
        .gameover_menu
        .and_then(|idx| ir.menus.get(idx as usize))
        .map(|m| (m.title.clone(), m.subtitle.clone(), m.music_index))
        .unwrap_or_else(|| ("GAME OVER".to_string(), "PRESS START TO RETRY".to_string(), -1));
    let (vic_title, vic_sub, vic_music) = ir
        .victory_menu
        .and_then(|idx| ir.menus.get(idx as usize))
        .map(|m| (m.title.clone(), m.subtitle.clone(), m.music_index))
        .unwrap_or_else(|| ("VICTORY!".to_string(), "YOU ESCAPED THE CAVERN".to_string(), -1));

    let encode_track = |m: &crate::apps::retro::nes_assets::NesMusicTrack| {
        let lead: Vec<Json> = m.lead.iter().map(|n| json!([n.freq_hz, n.frames])).collect();
        let bass: Vec<Json> = m.bass.iter().map(|n| json!([n.freq_hz, n.frames])).collect();
        let harmony: Vec<Json> = m.harmony.iter().map(|n| json!([n.freq_hz, n.frames])).collect();
        let drums: Vec<Json> = m.drums.iter().map(|n| json!([n.freq_hz, n.frames])).collect();
        json!({ "name": m.name, "loop": m.loop_track, "lead": lead, "bass": bass, "harmony": harmony, "drums": drums })
    };
    let tracks_json: Vec<Json> = ir.music.iter().map(encode_track).collect();
    let music_overrides_json: Map<String, Json> = ir
        .music_overrides
        .iter()
        .map(|(k, v)| (k.clone(), encode_track(v)))
        .collect();

    let tile_names_json: Map<String, Json> = {
        let mut m = Map::new();
        let mut next_tid: u8 = 1;
        for tname in project.assets.tiles.keys() {
            if next_tid == 0x20 {
                next_tid = 0x60;
            }
            m.insert(next_tid.to_string(), json!(tname));
            next_tid = next_tid.saturating_add(1);
        }
        m
    };

    let game_json = serde_json::to_string(&json!({
        "name": project.name,
        "tickRate": project.tick_rate,
        "speed": project.speed,
        "defaultChipset": default_chipset.id(),
        "chipsets": chipsets_meta,
        "palettes": palettes_json,
        "bgTiles": bg_tiles,
        "tileNames": tile_names_json,
        "tileOverrides": tile_overrides_json,
        "sprTiles": spr_tiles,
        "spriteOverrides": sprite_overrides_json,
        "actors": actors_json,
        "rooms": rooms_json,
        "roomOverrides": room_overrides_json,
        "sounds": sounds_json,
        "musicTracks": tracks_json,
        "musicOverrides": music_overrides_json,
        "startIsMenu": ir.start_is_menu,
        "menu": { "title": title_text, "subtitle": subtitle_text, "intro": title_intro, "introVoice": title_intro_voice, "items": title_items, "music": title_music },
        "gameover": { "title": go_title, "subtitle": go_sub, "music": go_music },
        "victory": { "title": vic_title, "subtitle": vic_sub, "music": vic_music },
        "ramEstimate": project.estimated_ram_bytes,
        "oamEstimate": project.estimated_max_oam,
        "rpg": rpg_json,
    }))?;

    let (aot_stomp_rules, aot_actor_rules, aot_hazard_rules) = generate_aot_rules_js(&ir.rules);
    let safe_title = project
        .name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");

    let escape_html = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let web_cab = doc.get_section("WebCabinet");
    let cab_str = |key: &str| -> Option<String> {
        web_cab
            .and_then(|s| s.kv.get(key))
            .and_then(Value::as_str)
            .map(|v| v.trim().trim_matches('"').to_string())
            .filter(|v| !v.is_empty())
    };
    let cab_a = cab_str("a").unwrap_or_else(|| "JUMP".to_string());
    let cab_b = cab_str("b").or_else(|| project.rpg.as_ref().map(|_| "BACK".to_string()));
    let cab_select = cab_str("select").unwrap_or_else(|| "SELECT".to_string());
    let cab_start = cab_str("start").unwrap_or_else(|| "START".to_string());
    let is_4way = cab_str("dpad")
        .map(|d| d.eq_ignore_ascii_case("4way"))
        .unwrap_or_else(|| {
            project
                .actors
                .values()
                .any(|a| a.behavior == "topdown_player")
        });
    let dpad_html = if is_4way {
        r#"<button class="pad-btn" data-btn="left">◀</button>
        <button class="pad-btn" data-btn="up">▲</button>
        <button class="pad-btn" data-btn="down">▼</button>
        <button class="pad-btn" data-btn="right">▶</button>"#
    } else {
        r#"<button class="pad-btn" data-btn="left">◀</button>
        <button class="pad-btn" data-btn="right">▶</button>"#
    };
    let b_btn_html = match cab_b {
        Some(lbl) => format!(
            r#"<button class="pad-btn" data-btn="b">B • {}</button>"#,
            escape_html(&lbl.to_ascii_uppercase())
        ),
        None => String::new(),
    };
    let a_btn_label = format!("A • {}", escape_html(&cab_a.to_ascii_uppercase()));
    let select_btn_label = escape_html(&cab_select.to_ascii_uppercase());
    let start_btn_label = escape_html(&cab_start.to_ascii_uppercase());

    Ok(format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>{safe_title} — Vectrune Retro Web Preview</title>
<style>
  :root {{ --bg: #0b0e17; --bg-top: #182238; --panel: #141a29; --border: #28344f; --accent: #73eff7; --text: #edf2ff; --muted: #8ea0c4; --shell-bg: #121622; --shell-border: #2c3856; --shell-stripe: linear-gradient(90deg, #3b5dc9, #73eff7); --led: #ff4757; --btn-bg: #1c2640; --btn-act: #2c4370; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; min-height: 100vh; background: radial-gradient(circle at top, var(--bg-top), var(--bg) 68%); color: var(--text); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; display: flex; flex-direction: column; align-items: center; padding: 18px 14px 28px; gap: 14px; transition: background 0.35s ease; }}
  header {{ width: 100%; max-width: 860px; display: flex; flex-direction: column; gap: 10px; }}
  .head-row {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px; }}
  .title {{ font-size: 18px; font-weight: 700; letter-spacing: 0.06em; color: var(--accent); }}
  .badge {{ font-size: 11px; padding: 3px 8px; border-radius: 999px; background: #1e2a45; color: #b7d2ff; border: 1px solid var(--border); }}
  .era-nav {{ display: flex; align-items: center; gap: 6px; }}
  .era-btn {{ background: var(--panel); color: var(--text); border: 1px solid var(--border); border-radius: 6px; padding: 4px 10px; font: inherit; font-size: 11px; font-weight: 700; cursor: pointer; }}
  .era-btn:hover {{ border-color: var(--accent); color: var(--accent); }}
  .timeline-wrap {{ width: 100%; background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 8px 12px; display: flex; flex-direction: column; gap: 6px; }}
  .year-axis {{ position: relative; height: 16px; border-bottom: 1px solid #263455; font-size: 10px; color: #7e92ba; cursor: pointer; user-select: none; }}
  .year-tick {{ position: absolute; top: 0; transform: translateX(-50%); white-space: nowrap; }}
  .timeline {{ position: relative; width: 100%; height: 30px; overflow: hidden; transition: height 0.3s cubic-bezier(0.22, 1, 0.36, 1); }}
  .playhead {{ position: absolute; top: 0; bottom: 0; width: 2px; background: linear-gradient(180deg, #ffcd75, rgba(115,239,247,0.35)); pointer-events: none; z-index: 6; transition: left 0.16s ease; }}
  .chip-btn {{ position: absolute; top: 4px; height: 20px; background: #182238; color: #9ab0d8; border: 1px solid #2a3a5c; border-left-width: 3px; padding: 0 6px; border-radius: 5px; cursor: pointer; font: inherit; font-size: 10px; font-weight: 700; display: flex; align-items: center; justify-content: space-between; gap: 4px; overflow: hidden; white-space: nowrap; transition: top 0.3s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.22s ease, border-color 0.14s ease, background 0.14s ease; }}
  .timeline-wrap:not(.expanded) .chip-btn:not(.active) {{ opacity: 0.22; pointer-events: none; }}
  .timeline-wrap:not(.expanded) .chip-btn.active {{ z-index: 5; opacity: 0.96; }}
  .chip-btn.cat-computer {{ border-left-color: #f5b841; }}
  .chip-btn.cat-console {{ border-left-color: #73eff7; }}
  .chip-btn.cat-handheld {{ border-left-color: #4ae396; }}
  .chip-btn.cat-arcade {{ border-left-color: #f26ca7; }}
  .chip-btn .yr {{ font-size: 9px; opacity: 0.78; }}
  .chip-btn:hover {{ background: #223254; color: #ffffff; z-index: 4; }}
  .chip-btn.contemporary {{ background: #1c2a46; border-color: #3d5688; color: #c7d9f8; }}
  .chip-btn.active {{ background: #213c6b; color: #ffffff; border-color: var(--accent); box-shadow: 0 0 0 1px rgba(115,239,247,0.35); z-index: 5; }}
  .chip-btn.active .yr {{ color: #ffcd75; opacity: 1; }}
  .yr-cluster {{ position: absolute; top: 50%; transform: translate(-50%, -50%); z-index: 7; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; padding: 3px 4px; background: rgba(11, 14, 23, 0.75); border: 1px solid #35476e; border-radius: 999px; cursor: pointer; transition: opacity 0.2s ease, transform 0.14s ease, border-color 0.14s ease; }}
  .yr-cluster:hover {{ transform: translate(-50%, -50%) scale(1.2); border-color: var(--accent); z-index: 8; }}
  .yr-cluster.has-active {{ border-color: #ffcd75; box-shadow: 0 0 8px rgba(255, 205, 117, 0.45); }}
  .timeline-wrap.expanded .yr-cluster {{ opacity: 0; pointer-events: none; }}
  .yr-pip {{ width: 6px; height: 6px; border-radius: 999px; display: block; }}
  .yr-pip.cat-computer {{ background: #f5b841; }}
  .yr-pip.cat-console {{ background: #73eff7; }}
  .yr-pip.cat-handheld {{ background: #4ae396; }}
  .yr-pip.cat-arcade {{ background: #f26ca7; }}
  .yr-pip.is-active {{ outline: 1.5px solid #ffffff; }}
  .legend-row {{ display: flex; flex-wrap: wrap; gap: 10px; font-size: 10px; color: #7e92ba; align-items: center; justify-content: space-between; overflow: hidden; max-height: 0; opacity: 0; margin-top: -4px; transition: max-height 0.28s ease, opacity 0.22s ease, margin-top 0.28s ease; }}
  .timeline-wrap.expanded .legend-row {{ max-height: 44px; opacity: 1; margin-top: 2px; }}
  .legend-dots {{ display: flex; flex-wrap: wrap; gap: 10px; }}
  .legend-dots span {{ display: inline-flex; align-items: center; gap: 4px; }}
  .swatch {{ width: 8px; height: 8px; border-radius: 2px; display: inline-block; }}
  .workspace {{ width: 100%; max-width: 860px; display: flex; align-items: stretch; justify-content: center; gap: 12px; }}
  .stage {{ flex: 1 1 auto; min-width: 0; background: var(--shell-bg); border: 2px solid var(--shell-border); border-radius: 16px; padding: 12px 16px 14px; box-shadow: 0 20px 55px rgba(0,0,0,0.6), inset 0 1px 0 rgba(255,255,255,0.08); display: flex; flex-direction: column; align-items: center; gap: 10px; position: relative; overflow: hidden; transition: background 0.35s ease, border-color 0.35s ease; }}
  .stage::before {{ content: ""; position: absolute; top: 0; left: 0; right: 0; height: 5px; background: var(--shell-stripe); }}
  .shell-bar {{ width: 100%; display: flex; align-items: center; justify-content: space-between; gap: 8px; padding-top: 2px; font-size: 10px; letter-spacing: 0.1em; color: var(--muted); text-transform: uppercase; }}
  .shell-left {{ display: inline-flex; align-items: center; gap: 7px; }}
  .power-led {{ width: 8px; height: 8px; border-radius: 999px; background: var(--led); box-shadow: 0 0 8px var(--led); display: inline-block; }}
  .shell-vents {{ width: 46px; height: 8px; background: repeating-linear-gradient(90deg, rgba(255,255,255,0.14) 0 2px, transparent 2px 6px); border-radius: 2px; opacity: 0.7; }}
  .screen-bezel {{ position: relative; width: 100%; background: #05070c; border: 3px solid rgba(0,0,0,0.6); border-radius: 11px; padding: 7px; box-shadow: inset 0 3px 14px rgba(0,0,0,0.92), 0 1px 0 rgba(255,255,255,0.08); display: flex; justify-content: center; overflow: hidden; }}
  .screen-bezel.crt-on canvas {{ border-radius: 12px / 10px; filter: contrast(1.07) saturate(1.12) brightness(1.03); }}
  .screen-bezel.crt-on::after {{ content: ""; position: absolute; inset: 7px; pointer-events: none; border-radius: 12px / 10px; background: repeating-linear-gradient(0deg, rgba(0,0,0,0.20) 0 1px, transparent 1px 3px), repeating-linear-gradient(90deg, rgba(255,0,0,0.03) 0 1px, rgba(0,255,0,0.03) 1px 2px, rgba(0,120,255,0.03) 2px 3px), radial-gradient(ellipse at center, transparent 58%, rgba(0,0,0,0.52) 100%), linear-gradient(145deg, rgba(255,255,255,0.08) 0%, transparent 28%); box-shadow: inset 0 0 26px rgba(0,0,0,0.62); }}
  .screen-bezel.switching::before {{ content: ""; position: absolute; inset: 0; pointer-events: none; z-index: 5; background: linear-gradient(180deg, transparent 42%, rgba(255,255,255,0.35) 50%, transparent 58%); animation: chSwitch 0.18s ease-out forwards; }}
  @keyframes chSwitch {{ 0% {{ opacity: 0.9; transform: scaleY(0.15); }} 60% {{ opacity: 0.45; transform: scaleY(1.1); }} 100% {{ opacity: 0; transform: scaleY(1); }} }}
  canvas {{ image-rendering: pixelated; image-rendering: crisp-edges; background: #000; border: 1px solid #26314c; border-radius: 3px; width: 100%; max-width: 640px; height: auto; aspect-ratio: 4 / 3; transition: border-radius 0.2s ease, filter 0.2s ease; }}
  .stage:fullscreen, .stage:-webkit-full-screen {{ width: 100vw; height: 100vh; max-width: none; border-radius: 0; border-width: 0; padding: 16px 24px 18px; justify-content: center; gap: 12px; }}
  .stage:fullscreen .shell-bar, .stage:-webkit-full-screen .shell-bar,
  .stage:fullscreen .controls, .stage:-webkit-full-screen .controls {{ max-width: min(1040px, calc(100vw - 48px)); }}
  .stage:fullscreen .screen-bezel, .stage:-webkit-full-screen .screen-bezel {{ width: auto; height: min(calc(100vh - 134px), calc((100vw - 64px) * 3 / 4)); max-width: calc(100vw - 48px); aspect-ratio: 4 / 3; padding: 12px; border-width: 6px; border-radius: 18px; align-items: center; }}
  .stage:fullscreen canvas, .stage:-webkit-full-screen canvas {{ width: 100%; height: 100%; max-width: none; object-fit: contain; }}
  .side-tabs {{ width: 162px; flex: 0 0 162px; background: var(--panel); border: 1px solid var(--border); border-radius: 14px; padding: 8px; display: flex; flex-direction: column; gap: 4px; max-height: 560px; overflow-y: auto; }}
  .side-tabs-title {{ font-size: 10px; font-weight: 700; letter-spacing: 0.08em; color: #7e92ba; padding: 2px 4px 4px; border-bottom: 1px solid #263455; text-transform: uppercase; }}
  .sys-tab {{ width: 100%; background: #182238; color: #9ab0d8; border: 1px solid #263455; border-left-width: 3px; border-radius: 7px; padding: 6px 8px; font: inherit; font-size: 11px; font-weight: 700; cursor: pointer; display: flex; align-items: center; justify-content: space-between; gap: 6px; text-align: left; transition: background 0.12s ease, border-color 0.12s ease, color 0.12s ease, transform 0.1s ease; }}
  .sys-tab.cat-computer {{ border-left-color: #f5b841; }}
  .sys-tab.cat-console {{ border-left-color: #73eff7; }}
  .sys-tab.cat-handheld {{ border-left-color: #4ae396; }}
  .sys-tab.cat-arcade {{ border-left-color: #f26ca7; }}
  .sys-tab .tab-yr {{ font-size: 10px; opacity: 0.72; }}
  .sys-tab:hover {{ background: #223254; color: #ffffff; border-color: #466094; }}
  .sys-tab.active {{ background: #213c6b; color: #ffffff; border-color: var(--accent); box-shadow: 0 0 0 1px rgba(115,239,247,0.32); transform: translateX(-2px); }}
  .sys-tab.active .tab-yr {{ color: #ffcd75; opacity: 1; }}
  @media (max-width: 740px) {{
    .workspace {{ flex-direction: column; }}
    .side-tabs {{ width: 100%; flex: none; max-height: none; flex-direction: row; flex-wrap: wrap; }}
    .side-tabs-title {{ width: 100%; }}
    .sys-tab {{ width: auto; flex: 1 1 110px; }}
  }}
  .meta {{ width: 100%; max-width: 860px; background: var(--panel); border: 1px solid var(--border); border-radius: 10px; padding: 10px 14px; font-size: 12px; color: var(--muted); display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; }}
  .era-card {{ width: 100%; max-width: 860px; background: linear-gradient(180deg, #151d30, #101624); border: 1px solid var(--border); border-radius: 14px; padding: 18px 20px; display: flex; flex-direction: column; gap: 12px; box-shadow: 0 10px 30px rgba(0,0,0,0.35); }}
  .era-card-head {{ display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 8px; border-bottom: 1px solid #243250; padding-bottom: 10px; }}
  .era-card-title {{ font-size: 16px; font-weight: 700; color: #ffffff; }}
  .era-card-tag {{ font-size: 11px; font-weight: 700; color: #ffcd75; background: rgba(255,205,117,0.1); border: 1px solid rgba(255,205,117,0.28); padding: 3px 9px; border-radius: 999px; }}
  .era-story {{ margin: 0; font-size: 13px; line-height: 1.6; color: #d3e0f7; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; }}
  .era-specs {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 8px; }}
  .era-spec {{ background: #0d1320; border: 1px solid #222f4b; border-radius: 8px; padding: 8px 10px; font-size: 11px; color: #a9bee3; line-height: 1.45; }}
  .era-spec b {{ display: block; font-size: 10px; text-transform: uppercase; letter-spacing: 0.06em; color: var(--accent); margin-bottom: 3px; }}
  .era-preview-note {{ background: rgba(115,239,247,0.07); border: 1px solid rgba(115,239,247,0.24); border-left: 3px solid var(--accent); border-radius: 8px; padding: 9px 12px; font-size: 12px; color: #c7f6fa; line-height: 1.5; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; }}
  .era-preview-note b {{ color: var(--accent); }}
  .controls {{ width: 100%; display: flex; flex-wrap: wrap; gap: 8px; align-items: center; justify-content: space-between; padding: 6px 4px 2px; border-top: 1px solid rgba(255,255,255,0.06); }}
  .ctrl-group {{ display: inline-flex; align-items: center; gap: 6px; }}
  .pad-btn {{ background: var(--btn-bg); color: var(--text); border: 1px solid var(--border); border-radius: 8px; padding: 8px 12px; font: inherit; font-size: 11px; font-weight: 700; cursor: pointer; user-select: none; box-shadow: 0 2px 0 rgba(0,0,0,0.45); transition: background 0.2s ease, border-color 0.2s ease, transform 0.06s ease; }}
  .pad-btn.pill-mid {{ border-radius: 999px; padding: 5px 10px; font-size: 10px; letter-spacing: 0.05em; opacity: 0.9; }}
  .pad-btn[data-btn="a"] {{ background: var(--btn-act); border-color: var(--accent); border-radius: 999px; padding: 9px 16px; }}
  .pad-btn.util-btn {{ padding: 6px 9px; font-size: 10px; opacity: 0.85; }}
  .pad-btn:active {{ filter: brightness(1.22); border-color: var(--accent); transform: translateY(1px); box-shadow: none; }}
  .speed-dial-wrap {{ display: inline-flex; align-items: center; gap: 6px; background: var(--btn-bg); border: 1px solid var(--border); border-radius: 999px; padding: 4px 10px; font-size: 10px; color: var(--muted); }}
  .speed-dial-label {{ background: none; border: 0; padding: 0; color: var(--muted); font: inherit; font-weight: 700; letter-spacing: 0.05em; cursor: pointer; }}
  .speed-dial-label:hover {{ color: var(--accent); }}
  .speed-dial {{ -webkit-appearance: none; appearance: none; width: 78px; height: 4px; border-radius: 999px; background: #263455; outline: none; cursor: pointer; accent-color: var(--accent); }}
  .speed-dial::-webkit-slider-thumb {{ -webkit-appearance: none; appearance: none; width: 14px; height: 14px; border-radius: 50%; background: var(--accent); border: 2px solid #0b0e17; box-shadow: 0 0 6px rgba(115,239,247,0.65); cursor: pointer; }}
  .speed-dial::-moz-range-thumb {{ width: 14px; height: 14px; border-radius: 50%; background: var(--accent); border: 2px solid #0b0e17; box-shadow: 0 0 6px rgba(115,239,247,0.65); cursor: pointer; }}
  .speed-dial-val {{ min-width: 30px; text-align: right; color: var(--accent); font-weight: 700; font-variant-numeric: tabular-nums; }}
</style>
</head>
<body>
<header>
  <div class="head-row">
    <div>
      <span class="title">{safe_title}</span>
      <span class="badge" id="era-badge">retro-web AOT</span>
    </div>
    <div class="era-nav">
      <button class="era-btn" id="btn-prev-era" title="Shift + Left Arrow">◀ Shift+◀</button>
      <button class="era-btn" id="btn-toggle-tl" title="Expand or collapse staggered timeline">▼ TIMELINE</button>
      <button class="era-btn" id="btn-next-era" title="Shift + Right Arrow">Shift+▶ ▶</button>
    </div>
  </div>
  <div class="timeline-wrap" id="timeline-wrap">
    <div class="year-axis" id="year-axis" title="Click to expand/collapse timeline"></div>
    <div class="timeline" id="chipsets" role="tablist" aria-label="Console lifespan timeline">
      <div class="playhead" id="playhead"></div>
    </div>
    <div class="legend-row">
      <div class="legend-dots">
        <span><i class="swatch" style="background:#f5b841"></i>Computer</span>
        <span><i class="swatch" style="background:#73eff7"></i>Console</span>
        <span><i class="swatch" style="background:#4ae396"></i>Handheld</span>
        <span><i class="swatch" style="background:#f26ca7"></i>Arcade</span>
      </div>
      <span>Stacked dots = same launch year • Shift+◀/▶ to switch • P to pause</span>
    </div>
  </div>
</header>
<div class="workspace">
  <div class="stage" id="cabinet-stage">
    <div class="shell-bar">
      <span class="shell-left"><i class="power-led"></i><span id="shell-label">POWER</span></span>
      <span class="shell-vents" aria-hidden="true"></span>
    </div>
    <div class="screen-bezel crt-on" id="screen-bezel">
      <canvas id="screen" width="256" height="240"></canvas>
    </div>
    <div class="controls">
      <div class="ctrl-group">
        {dpad_html}
      </div>
      <div class="ctrl-group">
        <button class="pad-btn pill-mid" data-btn="select">{select_btn_label}</button>
        <button class="pad-btn pill-mid" data-btn="start">{start_btn_label}</button>
      </div>
      <div class="ctrl-group">
        {b_btn_html}
        <button class="pad-btn" data-btn="a">{a_btn_label}</button>
      </div>
      <div class="ctrl-group">
        <div class="speed-dial-wrap" title="Adjust game speed (click SPEED to reset)">
          <button class="speed-dial-label" id="speed-reset" type="button">SPEED</button>
          <input class="speed-dial" id="speed-dial" type="range" min="0.5" max="2.0" step="0.1" value="1.0" aria-label="Game speed" />
          <span class="speed-dial-val" id="speed-value">1.0x</span>
        </div>
        <button class="pad-btn util-btn" id="btn-reset">RESET</button>
        <button class="pad-btn util-btn" id="btn-mute">SFX: ON</button>
        <button class="pad-btn util-btn" id="btn-crt" title="Toggle CRT scanlines, phosphor grille & glass vignette">CRT: ON</button>
        <button class="pad-btn util-btn" id="btn-tv" title="Toggle classic 4:3 CRT TV aspect ratio vs raw 1:1 pixels">TV 4:3: ON</button>
        <button class="pad-btn util-btn" id="btn-full" title="Toggle 4:3 TV cabinet fullscreen">FULLSCREEN</button>
      </div>
    </div>
  </div>
  <aside class="side-tabs" id="side-tabs" aria-label="Systems">
    <div class="side-tabs-title">Systems</div>
  </aside>
</div>
<div class="meta" id="meta"></div>
<section class="era-card" id="era-card" aria-live="polite"></section>
<script>
const RETRO_GAME = {game_json};
const COLL_SOLID = {coll_solid};
const COLL_HAZARD = {coll_hazard};
const COLL_ONE_WAY = {coll_one_way};
const BEHAV_PLATFORMER = {behav_plat};
const BEHAV_TOPDOWN = {behav_top};
const BEHAV_PATROL = {behav_pat};
const BEHAV_BOUNCE = {behav_bounce};

const canvas = document.getElementById("screen");
const ctx = canvas.getContext("2d");
ctx.imageSmoothingEnabled = false;

let activeChipset = RETRO_GAME.chipsets.find(c => c.id === RETRO_GAME.defaultChipset) || RETRO_GAME.chipsets[0];
let muted = false;
let crtEnabled = true;
let tvScale = true;
let audioCtx = null;
const hiKey = "vectrune_retro_hi_" + RETRO_GAME.name;
let hiScore = 0;
try {{ hiScore = Number(localStorage.getItem(hiKey) || 0) || 0; }} catch (_) {{}}

function playSfx(id) {{
  if (muted) return;
  try {{
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    ensureAudioFx();
    const chip = activeChipset.audioChip || "2a03";
    const s = RETRO_GAME.sounds[id] || {{ channel: 0, timer: 180, duration: 8 }};
    const now = audioCtx.currentTime;
    const f0 = s.channel === 2 ? 150 : 480;
    const f1 = s.channel === 2 ? 55 : 920;

    if (chip === "ym2612" || chip === "ym2610") {{
      const car = audioCtx.createOscillator(), mod = audioCtx.createOscillator();
      const mg = audioCtx.createGain(), out = audioCtx.createGain();
      car.frequency.setValueAtTime(f0, now);
      car.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      mod.frequency.setValueAtTime(f0 * 2.5, now);
      mg.gain.setValueAtTime(f0 * 2.0, now);
      mg.gain.exponentialRampToValueAtTime(20, now + 0.09);
      out.gain.setValueAtTime(0.085, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
      mod.connect(mg); mg.connect(car.frequency); car.connect(out); out.connect(audioCtx.destination);
      car.start(now); mod.start(now); car.stop(now + 0.11); mod.stop(now + 0.11);
    }} else if (chip === "spc700" || chip === "pcm" || chip === "paula") {{
      const osc = audioCtx.createOscillator(), flt = audioCtx.createBiquadFilter(), gain = audioCtx.createGain();
      osc.type = s.channel === 2 ? "sawtooth" : "triangle";
      osc.frequency.setValueAtTime(f0, now);
      osc.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      flt.type = "lowpass"; flt.frequency.value = 2800;
      gain.gain.setValueAtTime(0.085, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.12);
      osc.connect(flt); flt.connect(gain); gain.connect(audioCtx.destination);
      if (snesEchoIn) gain.connect(snesEchoIn);
      osc.start(now); osc.stop(now + 0.12);
    }} else if (chip === "sid") {{
      const osc = audioCtx.createOscillator(), flt = audioCtx.createBiquadFilter(), gain = audioCtx.createGain();
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(f0, now);
      osc.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      flt.type = "lowpass"; flt.Q.value = 6.5;
      flt.frequency.setValueAtTime(3200, now);
      flt.frequency.exponentialRampToValueAtTime(600, now + 0.1);
      gain.gain.setValueAtTime(0.08, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
      osc.connect(flt); flt.connect(gain); gain.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + 0.11);
    }} else {{
      const osc = audioCtx.createOscillator(), gain = audioCtx.createGain();
      osc.type = s.channel === 1 ? "triangle" : (s.channel === 2 ? "sawtooth" : "square");
      osc.frequency.setValueAtTime(f0, now);
      osc.frequency.exponentialRampToValueAtTime(f1, now + 0.09);
      gain.gain.setValueAtTime(0.075, now);
      gain.gain.exponentialRampToValueAtTime(0.001, now + 0.11);
      osc.connect(gain); gain.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + 0.11);
    }}
  }} catch (_) {{}}
}}

function playPauseChime(isPausing) {{
  if (muted) return;
  try {{
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    const now = audioCtx.currentTime;
    const notes = isPausing ? [659, 523] : [523, 784];
    notes.forEach((f, idx) => {{
      const osc = audioCtx.createOscillator(), gain = audioCtx.createGain();
      osc.type = "square";
      osc.frequency.setValueAtTime(f, now + idx * 0.055);
      gain.gain.setValueAtTime(0.06, now + idx * 0.055);
      gain.gain.exponentialRampToValueAtTime(0.001, now + idx * 0.055 + 0.05);
      osc.connect(gain); gain.connect(audioCtx.destination);
      osc.start(now + idx * 0.055); osc.stop(now + idx * 0.055 + 0.055);
    }});
  }} catch (_) {{}}
}}

// Procedural era-accurate crunchy retro digitized voice shout (NES DPCM / Genesis DAC / SNES BRR / GB 4-bit)
let pendingVoiceText = null;
function playRetroVoice(text) {{
  if (muted || !text) return;
  try {{
    if (!audioCtx) audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    if (audioCtx.state === "suspended") {{
      pendingVoiceText = text;
      audioCtx.resume().then(() => {{
        if (pendingVoiceText) {{ const t = pendingVoiceText; pendingVoiceText = null; playRetroVoice(t); }}
      }}).catch(() => {{}});
      return;
    }}
    ensureAudioFx();
    const chip = activeChipset.audioChip || "2a03";
    // Era-authentic sample rate & bit-depth crunch!
    const targetRate = (chip === "spc700" || chip === "pcm" || chip === "paula") ? 11025
      : ((chip === "ym2612" || chip === "ym2610") ? 8200 : 6200);
    const bitLevels = (chip === "spc700" || chip === "pcm") ? 48
      : ((chip === "ym2612" || chip === "ym2610") ? 28 : 14);
    const sr = audioCtx.sampleRate;
    const dur = 0.78;
    const total = Math.floor(sr * dur);
    const buf = audioCtx.createBuffer(1, total, sr);
    const out = buf.getChannelData(0);

    // Formant timeline for a punchy 90s arcade shout ("YAK BOY!" or generic 2-syllable shout)
    // Each segment: [t0, t1, f0_start, f0_end, F1a, F1b, F2a, F2b, F3, noiseAmt, amp]
    const segs = [
      [0.00, 0.08, 175, 225, 300, 740, 2250, 1720, 2750, 0.08, 0.85], // "Y-" glide
      [0.08, 0.24, 225, 255, 760, 780, 1720, 1620, 2600, 0.12, 1.00], // "-AA-" shout
      [0.24, 0.29, 210, 190, 500, 400, 1800, 2100, 2800, 0.90, 0.55], // "-K" crisp burst
      [0.29, 0.34, 150, 150, 300, 300,  900,  900, 2400, 0.00, 0.02], // punchy gap
      [0.34, 0.39, 170, 215, 320, 560,  750,  920, 2350, 0.65, 0.85], // "B-" plosive
      [0.39, 0.58, 220, 240, 580, 420,  920, 1750, 2550, 0.10, 1.00], // "-AW-" belted
      [0.58, 0.76, 235, 165, 360, 290, 1950, 2300, 2850, 0.14, 0.88], // "-OY!" rising-front drop
    ];

    // Simple 3-formant parallel resonator state
    let pPhase = 0;
    let y1a = 0, y1b = 0, y2a = 0, y2b = 0, y3a = 0, y3b = 0;
    const holdStep = Math.max(1, Math.round(sr / targetRate));
    let held = 0;
    let seed = 1337;
    const rand = () => {{ seed = (seed * 16807) % 2147483647; return (seed / 1073741823.5) - 1; }};

    for (let i = 0; i < total; i++) {{
      const t = i / sr;
      let seg = segs[segs.length - 1];
      for (let s = 0; s < segs.length; s++) {{
        if (t >= segs[s][0] && t < segs[s][1]) {{ seg = segs[s]; break; }}
      }}
      const u = Math.max(0, Math.min(1, (t - seg[0]) / Math.max(0.001, seg[1] - seg[0])));
      const vib = 1 + 0.018 * Math.sin(t * 42);
      const f0 = (seg[2] + (seg[3] - seg[2]) * u) * vib;
      const F1 = seg[4] + (seg[5] - seg[4]) * u;
      const F2 = seg[6] + (seg[7] - seg[6]) * u;
      const F3 = seg[8];
      const nAmt = seg[9];
      const amp = seg[10] * (t > dur - 0.06 ? (dur - t) / 0.06 : 1);

      pPhase += f0 / sr;
      if (pPhase >= 1) pPhase -= 1;
      // Gritty asymmetric glottal pulse + raspy noise
      const glottal = (pPhase < 0.28 ? 1.0 : -0.45) + (1 - 2 * pPhase) * 0.5;
      const exc = (glottal * (1 - nAmt * 0.7) + rand() * nAmt * 1.15) * amp;

      const stepRes = (x, freq, bw, ya, yb) => {{
        const r = Math.exp(-Math.PI * bw / sr);
        const c = 2 * r * Math.cos(2 * Math.PI * freq / sr);
        const y = (1 - r) * x + c * ya - r * r * yb;
        return [y, ya];
      }};
      [y1a, y1b] = stepRes(exc, F1, 110, y1a, y1b);
      [y2a, y2b] = stepRes(exc, F2, 140, y2a, y2b);
      [y3a, y3b] = stepRes(exc, F3, 190, y3a, y3b);

      // Combine formants + soft arcade overdrive + sample-rate & bit-depth crunch
      if (i % holdStep === 0) {{
        const raw = Math.tanh((y1a * 1.6 + y2a * 1.3 + y3a * 0.7 + rand() * nAmt * 0.18) * 1.45);
        held = Math.round(raw * bitLevels) / bitLevels;
      }}
      out[i] = held * 0.42;
    }}

    const src = audioCtx.createBufferSource();
    src.buffer = buf;
    const flt = audioCtx.createBiquadFilter();
    flt.type = "bandpass";
    flt.frequency.value = chip === "spc700" ? 1350 : 1650;
    flt.Q.value = 0.75;
    const gain = audioCtx.createGain();
    gain.gain.value = 0.78;
    src.connect(flt); flt.connect(gain); gain.connect(audioCtx.destination);
    if (chip === "spc700" && snesEchoIn) gain.connect(snesEchoIn);
    src.start();
  }} catch (_) {{}}
}}

function activePalette(name) {{
  const ov = RETRO_GAME.palettes.overrides[name + "/" + activeChipset.id];
  if (ov && ov.length) return ov;
  return RETRO_GAME.palettes.base[name] || ["#0f0f1b", "#3b5dc9", "#73eff7"];
}}

function resolveColors() {{
  const names = Object.keys(RETRO_GAME.palettes.base);
  const p0 = activePalette(names[0] || "");
  const p1 = activePalette(names[1] || names[0] || "");
  const p2 = activePalette(names[2] || names[0] || "");
  const p3 = activePalette(names[3] || names[1] || names[0] || "");
  const shades = activeChipset.target && activeChipset.target.shades;
  if (activeChipset.id === "gb" && Array.isArray(shades) && shades.length >= 4) {{
    const g = [null, shades[1], shades[2], shades[3]];
    return {{ bg: shades[0], p0: g, p1: g, p2: g, p3: g, slots: [g, g, g, g] }};
  }}
  const bg = p0[0] || "#0f0f1b";
  const pick3 = (arr, f0, f1, f2) => {{
    if (!arr || !arr.length) return [null, f0, f1, f2];
    if (arr.length <= 3) return [null, arr[0] || f0, arr[1] || f1, arr[2] || f2];
    return [null, arr[0], arr[Math.floor(arr.length / 2)], arr[arr.length - 1]];
  }};
  const s0 = pick3(p0, "#1a2038", "#3b5dc9", "#73eff7");
  const s1 = pick3(p1, "#1a2038", "#b13e53", "#ffcd75");
  const s2 = pick3(p2, "#1a2038", "#3b8c52", "#8ef7ff");
  const s3 = pick3(p3, "#1a2038", "#e03e6b", "#ffe07d");
  return {{
    bg,
    p0: s0,
    p1: s1,
    p2: s2,
    p3: s3,
    slots: [s0, s1, s2, s3],
  }};
}}

const state = {{
  // 0 = title, 1 = play, 2 = gameover, 3 = victory
  mode: RETRO_GAME.startIsMenu ? 0 : 1,
  paused: false,
  titleTick: 0,
  titleCursor: 0,
  titleSparks: [],
  roomIdx: 0,
  score: 0,
  hp: 3,
  invuln: 0,
  coyote: 0,
  jumpBuf: 0,
  spawnX: 16,
  spawnY: 160,
  frame: 0,
  gravTick: 0,
  trackIdx: RETRO_GAME.startIsMenu ? RETRO_GAME.menu.music : (RETRO_GAME.rooms[0] ? RETRO_GAME.rooms[0].music : -1),
  leadIdx: 0,
  leadLeft: 1,
  leadDone: false,
  bassIdx: 0,
  bassLeft: 1,
  bassDone: false,
  harmIdx: 0,
  harmLeft: 1,
  harmDone: false,
  drumIdx: 0,
  drumLeft: 1,
  drumDone: false,
  shake: 0,
  bannerTimer: 0,
  bannerText: "",
  particles: [],
  popups: [],
  entities: [],
  keys: {{ left: false, right: false, up: false, down: false, a: false, start: false, select: false }},
  prevKeys: {{}},
}};

function spawnBurst(x, y, color, count) {{
  for (let i = 0; i < count; i++) {{
    const ang = (Math.PI * 2 * i) / count + (Math.random() * 0.4);
    const spd = 0.6 + Math.random() * 1.4;
    state.particles.push({{ x, y, vx: Math.cos(ang) * spd, vy: Math.sin(ang) * spd - 0.6, life: 16 + Math.floor(Math.random() * 10), color }});
  }}
}}

function spawnPopup(x, y, text, color) {{
  state.popups.push({{ x, y, text, color, life: 32 }});
}}

let snesEchoIn = null;
let noiseBuf = null;

function ensureAudioFx() {{
  if (!audioCtx) return;
  if (!noiseBuf) {{
    noiseBuf = audioCtx.createBuffer(1, Math.floor(audioCtx.sampleRate * 0.12), audioCtx.sampleRate);
    const ch = noiseBuf.getChannelData(0);
    for (let i = 0; i < ch.length; i++) ch[i] = Math.random() * 2 - 1;
  }}
  if (!snesEchoIn) {{
    const delay = audioCtx.createDelay(0.4);
    delay.delayTime.value = 0.11;
    const fb = audioCtx.createGain();
    fb.gain.value = 0.14;
    const lp = audioCtx.createBiquadFilter();
    lp.type = "lowpass";
    lp.frequency.value = 1800;
    const wet = audioCtx.createGain();
    wet.gain.value = 0.14;
    snesEchoIn = audioCtx.createGain();
    snesEchoIn.connect(delay);
    delay.connect(lp);
    lp.connect(fb);
    fb.connect(delay);
    lp.connect(wet);
    wet.connect(audioCtx.destination);
  }}
}}

function selectMusic(idx) {{
  if (idx === state.trackIdx && !state.leadDone) return;
  state.trackIdx = idx;
  state.leadIdx = 0; state.leadLeft = 1; state.leadDone = false;
  state.bassIdx = 0; state.bassLeft = 1; state.bassDone = false;
  state.harmIdx = 0; state.harmLeft = 1; state.harmDone = false;
  state.drumIdx = 0; state.drumLeft = 1; state.drumDone = false;
}}

function activeMusicTrack() {{
  const base = (state.trackIdx >= 0 && RETRO_GAME.musicTracks) ? RETRO_GAME.musicTracks[state.trackIdx] : null;
  if (!base) return null;
  const ovs = RETRO_GAME.musicOverrides || {{}};
  const exact = ovs[base.name + "/" + activeChipset.id];
  const fam = activeChipset.is16BitAudio ? ovs[base.name + "/16bit"] : null;
  return exact || fam || base;
}}

function playChipNote(freq, frames, role) {{
  if (muted || !freq || !audioCtx) return;
  try {{
    ensureAudioFx();
    const chip = activeChipset.audioChip || "2a03";
    const now = audioCtx.currentTime;
    const rawDur = Math.max(0.05, frames / Math.max(10, baseTickRate * gameSpeed));
    const gate = role === "harmony" ? 0.88 : (role === "bass" ? 0.76 : 0.82);
    const dur = Math.max(0.04, rawDur * gate);
    const vol = role === "bass" ? 0.050 : (role === "harmony" ? 0.022 : 0.036);

    if (chip === "ym2612" || chip === "ym2610") {{
      // Genesis YM2612 / Neo Geo YM2610: dry, tight, punchy 2-op FM synthesis (zero echo wash)
      const car = audioCtx.createOscillator();
      const mod = audioCtx.createOscillator();
      const modGain = audioCtx.createGain();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      car.type = "sine";
      mod.type = "sine";
      car.frequency.setValueAtTime(freq, now);
      mod.frequency.setValueAtTime(freq * (role === "bass" ? 2 : 1), now);
      const peakMod = freq * (role === "bass" ? 1.5 : (role === "harmony" ? 0.45 : 0.95));
      modGain.gain.setValueAtTime(peakMod, now);
      modGain.gain.exponentialRampToValueAtTime(Math.max(10, peakMod * 0.14), now + dur * 0.55);
      flt.type = "lowpass";
      flt.frequency.value = role === "bass" ? 1400 : 3800;
      out.gain.setValueAtTime(0.001, now);
      out.gain.linearRampToValueAtTime(vol * 1.15, now + 0.006);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      mod.connect(modGain);
      modGain.connect(car.frequency);
      car.connect(flt);
      flt.connect(out);
      out.connect(audioCtx.destination);
      car.start(now); mod.start(now);
      car.stop(now + dur + 0.01); mod.stop(now + dur + 0.01);
    }} else if (chip === "spc700" || chip === "pcm" || chip === "paula") {{
      // SNES SPC700 / Amiga Paula / GBA: warm clean synth + subtle 14% echo shimmer on lead only
      const o1 = audioCtx.createOscillator();
      const o2 = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      o1.type = role === "bass" ? "triangle" : "sawtooth";
      o2.type = "triangle";
      o1.frequency.setValueAtTime(freq, now);
      o2.frequency.setValueAtTime(freq * 1.0025, now);
      flt.type = "lowpass";
      flt.frequency.setValueAtTime(role === "bass" ? 780 : (role === "harmony" ? 1600 : 2400), now);
      out.gain.setValueAtTime(0.001, now);
      out.gain.linearRampToValueAtTime(vol, now + 0.010);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      o1.connect(flt); o2.connect(flt);
      flt.connect(out);
      out.connect(audioCtx.destination);
      if (snesEchoIn && role === "lead") out.connect(snesEchoIn);
      o1.start(now); o2.start(now);
      o1.stop(now + dur + 0.01); o2.stop(now + dur + 0.01);
    }} else if (chip === "sid") {{
      // C64 SID 6581: lush warm sawtooth/pulse + smooth resonant filter sweep
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = role === "bass" ? "square" : "sawtooth";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "lowpass";
      flt.Q.value = 3.2;
      flt.frequency.setValueAtTime(Math.min(4200, freq * 3.8), now);
      flt.frequency.exponentialRampToValueAtTime(Math.max(220, freq * 1.35), now + dur * 0.85);
      out.gain.setValueAtTime(0.001, now);
      out.gain.linearRampToValueAtTime(vol, now + 0.006);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    }} else if (chip === "tia") {{
      // 1977 Atari 2600 TIA: punchy raw retro pulse-saw timbre (musical pitch)
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = role === "bass" ? "sawtooth" : "square";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "lowpass";
      flt.frequency.value = role === "bass" ? 900 : 2100;
      out.gain.setValueAtTime(vol * 0.88, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur * 0.82);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    }} else if (chip === "beeper") {{
      // 1982 ZX Spectrum ULA Beeper: crisp bright nasal pulse
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = "square";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "bandpass";
      flt.frequency.value = Math.min(3200, Math.max(450, freq * 2.0));
      flt.Q.value = 1.2;
      out.gain.setValueAtTime(vol * (role === "bass" ? 0.65 : 0.95), now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur * 0.86);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    }} else if (chip === "pokey") {{
      // Atari 800 / 7800 POKEY: tight groovy 8-bit square lead + filtered saw bass
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = role === "bass" ? "sawtooth" : "square";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "lowpass";
      flt.frequency.value = role === "bass" ? 1100 : 2800;
      out.gain.setValueAtTime(vol * 0.92, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur * 0.85);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    }} else if (chip === "psg" || chip === "huc6280") {{
      // SMS / GG SN76489 & PC Engine HuC6280: clean crisp PSG with warm filtered bass
      const osc = audioCtx.createOscillator();
      const flt = audioCtx.createBiquadFilter();
      const out = audioCtx.createGain();
      osc.type = "square";
      osc.frequency.setValueAtTime(freq, now);
      flt.type = "lowpass";
      flt.frequency.value = role === "bass" ? 950 : 3400;
      out.gain.setValueAtTime(vol * (role === "bass" ? 0.82 : 0.95), now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      osc.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    }} else {{
      // NES 2A03 / Game Boy DMG: classic clean pulse lead + warm round triangle bass
      const osc = audioCtx.createOscillator();
      const out = audioCtx.createGain();
      osc.type = role === "bass" ? "triangle" : "square";
      osc.frequency.setValueAtTime(freq, now);
      out.gain.setValueAtTime(vol, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      osc.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + dur + 0.01);
    }}
  }} catch (_) {{}}
}}

function playDrumHit(kind) {{
  if (muted || !kind || !audioCtx) return;
  try {{
    ensureAudioFx();
    const now = audioCtx.currentTime;
    if (kind <= 100) {{
      // Kick drum
      const osc = audioCtx.createOscillator();
      const out = audioCtx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(150, now);
      osc.frequency.exponentialRampToValueAtTime(42, now + 0.085);
      out.gain.setValueAtTime(0.085, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + 0.095);
      osc.connect(out); out.connect(audioCtx.destination);
      osc.start(now); osc.stop(now + 0.1);
    }} else if (noiseBuf) {{
      // Snare (240) or Hi-Hat (800)
      const src = audioCtx.createBufferSource();
      src.buffer = noiseBuf;
      const flt = audioCtx.createBiquadFilter();
      flt.type = kind >= 600 ? "highpass" : "bandpass";
      flt.frequency.value = kind >= 600 ? 6000 : 1800;
      const out = audioCtx.createGain();
      const dur = kind >= 600 ? 0.035 : 0.09;
      out.gain.setValueAtTime(kind >= 600 ? 0.032 : 0.055, now);
      out.gain.exponentialRampToValueAtTime(0.001, now + dur);
      src.connect(flt); flt.connect(out); out.connect(audioCtx.destination);
      src.start(now); src.stop(now + dur);
    }}
  }} catch (_) {{}}
}}

function stepMusic() {{
  const track = activeMusicTrack();
  if (!track) return;
  const stepCh = (arr, idxKey, leftKey, doneKey, role) => {{
    if (!arr || !arr.length) return;
    if (!state[doneKey] && --state[leftKey] <= 0) {{
      if (state[idxKey] >= arr.length) {{
        if (track.loop) state[idxKey] = 0; else state[doneKey] = true;
      }}
      if (!state[doneKey]) {{
        const [freq, frames] = arr[state[idxKey]++];
        if (role === "drums") playDrumHit(freq);
        else playChipNote(freq, frames, role);
        state[leftKey] = frames;
      }}
    }}
  }};
  stepCh(track.lead, "leadIdx", "leadLeft", "leadDone", "lead");
  stepCh(track.bass, "bassIdx", "bassLeft", "bassDone", "bass");
  stepCh(track.harmony, "harmIdx", "harmLeft", "harmDone", "harmony");
  stepCh(track.drums, "drumIdx", "drumLeft", "drumDone", "drums");
}}

function activeRoom(idx) {{
  const base = RETRO_GAME.rooms[idx < RETRO_GAME.rooms.length ? idx : 0];
  const ov = RETRO_GAME.roomOverrides && RETRO_GAME.roomOverrides[base.name + "/" + activeChipset.id];
  return ov || base;
}}

{rpg_engine_js}

function loadRoom(idx) {{
  state.roomIdx = idx < RETRO_GAME.rooms.length ? idx : 0;
  state.mode = 1;
  state.invuln = 0;
  state.gravTick = 0;
  state.shake = 0;
  state.particles = [];
  state.popups = [];
  const room = activeRoom(state.roomIdx);
  state.bannerText = "LEVEL " + (state.roomIdx + 1) + " • " + (room.name || "").replace(/_/g, " ").toUpperCase();
  state.bannerTimer = 95;
  selectMusic(room.music);
  state.entities = room.spawns.map(sp => {{
    const def = RETRO_GAME.actors[sp.def] || RETRO_GAME.actors[0];
    if (def.behavior === BEHAV_PLATFORMER || def.behavior === BEHAV_TOPDOWN) {{
      state.spawnX = sp.x; state.spawnY = sp.y;
      if (state.roomIdx === 0 && state.hp <= 0) state.hp = def.hp || 3;
    }}
    return {{ active: true, def: sp.def, x: sp.x, y: sp.y, baseY: sp.y, vx: (def.behavior === BEHAV_PATROL || def.behavior === BEHAV_BOUNCE) ? 1 : 0, vy: def.behavior === BEHAV_BOUNCE ? 1 : 0, grounded: false, facing: 1, moving: false }};
  }});
}}

function advanceLevel() {{
  if (state.roomIdx + 1 < RETRO_GAME.rooms.length) {{
    loadRoom(state.roomIdx + 1);
  }} else {{
    state.mode = 3;
    selectMusic(RETRO_GAME.victory.music);
  }}
}}

function tileFlagsAt(px, py) {{
  const room = activeRoom(state.roomIdx);
  const rw = room.w || 32, rh = room.h || 30;
  const tx = Math.floor(px / 8), ty = Math.floor(py / 8);
  if (tx < 0 || tx >= rw || ty < 0 || ty >= rh) return COLL_SOLID;
  return room.coll[ty * rw + tx] || 0;
}}

// AOT-compiled @Rule functions
function runHazardRules(ent) {{
{aot_hazard_rules}
}}
function runStompRules(ent, other) {{
{aot_stomp_rules}
  return false;
}}
function runActorRules(ent, other) {{
{aot_actor_rules}
}}

function tick() {{
  const pressed = {{}};
  for (const k in state.keys) pressed[k] = state.keys[k] && !state.prevKeys[k];
  state.prevKeys = {{ ...state.keys }};

  if (state.mode !== 1) {{
    state.frame++;
    stepMusic();
    const isCrtIntro = state.mode === 0 && RETRO_GAME.menu && RETRO_GAME.menu.intro === "crt_slam";
    const menuItems = (state.mode === 0 && RETRO_GAME.menu && Array.isArray(RETRO_GAME.menu.items) && RETRO_GAME.menu.items.length)
      ? RETRO_GAME.menu.items
      : null;
    if (isCrtIntro) {{
      state.titleTick++;
      if (state.titleTick === 46) {{
        state.titleSparks = Array.from({{ length: 14 }}, (_, idx) => {{
          const ang = (Math.PI * 2 * idx) / 14;
          const spd = 1.1 + (idx % 3) * 0.55;
          return {{ x: 0, y: 0, vx: Math.cos(ang) * spd, vy: Math.sin(ang) * spd, life: 24, color: (idx & 1) ? "#ffcd75" : "#73eff7" }};
        }});
        if (RETRO_GAME.menu && RETRO_GAME.menu.introVoice) playRetroVoice(RETRO_GAME.menu.introVoice);
        else if (typeof rpgPlayBeep === "function") rpgPlayBeep(110, 0.14, "sawtooth", 0.08);
      }}
      for (let i = state.titleSparks.length - 1; i >= 0; i--) {{
        const sp = state.titleSparks[i];
        sp.x += sp.vx; sp.y += sp.vy; sp.vy += 0.04;
        if (--sp.life <= 0) state.titleSparks.splice(i, 1);
      }}
      if (state.titleTick < 88 && (pressed.start || pressed.a)) {{
        state.titleTick = 92;
        return;
      }}
      if (state.titleTick < 88) return;
    }}
    if (menuItems && menuItems.length > 1) {{
      if (pressed.up || pressed.left) {{
        state.titleCursor = (state.titleCursor + menuItems.length - 1) % menuItems.length;
        if (typeof rpgPlayBeep === "function") rpgPlayBeep(540, 0.04, "square", 0.05);
      }}
      if (pressed.down || pressed.right) {{
        state.titleCursor = (state.titleCursor + 1) % menuItems.length;
        if (typeof rpgPlayBeep === "function") rpgPlayBeep(540, 0.04, "square", 0.05);
      }}
    }}
    if (pressed.start || pressed.a) {{
      if (!audioCtx) try {{ audioCtx = new (window.AudioContext || window.webkitAudioContext)(); }} catch (_) {{}}
      const picked = menuItems ? menuItems[state.titleCursor % menuItems.length] : null;
      if (picked && String(picked.target).toLowerCase() === "load") {{
        if (rpg.active && rpgLoad()) return;
        if (typeof rpgPlayBeep === "function") rpgPlayBeep(170, 0.08, "sawtooth", 0.06);
        return;
      }}
      state.paused = false;
      state.score = 0;
      state.hp = (RETRO_GAME.actors[0] && RETRO_GAME.actors[0].hp) || 3;
      if (rpg.active) rpgInit();
      if (rpg.active && picked && RETRO_GAME.rpg.cutscenes && RETRO_GAME.rpg.cutscenes[picked.target]) {{
        state.mode = 1;
        rpgStartCutscene(picked.target);
        return;
      }}
      loadRoom(0);
      if (rpg.active) {{
        rpgRefreshRoomActors();
        const r0 = activeRoom(0);
        const m0 = RETRO_GAME.rpg.roomMeta && RETRO_GAME.rpg.roomMeta[r0.name];
        if (m0 && m0.label) {{ state.bannerText = m0.label; state.bannerTimer = 110; }}
      }}
    }}
    return;
  }}

  if (rpg.active) {{
    rpgTick(pressed);
    return;
  }}

  if (pressed.select) {{
    state.paused = !state.paused;
    playPauseChime(state.paused);
    return;
  }}
  if (state.paused) return;

  state.frame++;
  stepMusic();
  if (state.invuln > 0) state.invuln--;
  if (state.shake > 0) state.shake--;
  if (state.bannerTimer > 0) state.bannerTimer--;
  if (state.score > hiScore) {{
    hiScore = state.score;
    try {{ localStorage.setItem(hiKey, String(hiScore)); }} catch (_) {{}}
  }}
  for (let p = state.particles.length - 1; p >= 0; p--) {{
    const pt = state.particles[p];
    pt.x += pt.vx; pt.y += pt.vy; pt.vy += 0.08;
    if (--pt.life <= 0) state.particles.splice(p, 1);
  }}
  for (let p = state.popups.length - 1; p >= 0; p--) {{
    const pop = state.popups[p];
    pop.y -= 0.35;
    if (--pop.life <= 0) state.popups.splice(p, 1);
  }}

  for (let i = 0; i < state.entities.length; i++) {{
    const ent = state.entities[i];
    if (!ent.active) continue;
    const def = RETRO_GAME.actors[ent.def];
    if (def.behavior === BEHAV_PLATFORMER) {{
      ent.moving = false;
      if (state.keys.left && ent.x > def.speed) {{
        ent.facing = -1; ent.moving = true;
        const cand = ent.x - def.speed;
        if (!(tileFlagsAt(cand, ent.y + 2) & COLL_SOLID) && !(tileFlagsAt(cand, ent.y + def.h - 1) & COLL_SOLID)) ent.x = cand;
      }}
      const roomPxW = (activeRoom(state.roomIdx).w || 32) * 8;
      if (state.keys.right && ent.x < roomPxW - 8 - def.speed) {{
        ent.facing = 1; ent.moving = true;
        const cand = ent.x + def.speed;
        if (!(tileFlagsAt(cand + def.w, ent.y + 2) & COLL_SOLID) && !(tileFlagsAt(cand + def.w, ent.y + def.h - 1) & COLL_SOLID)) ent.x = cand;
      }}
      if (pressed.a) state.jumpBuf = def.jumpBuffer || 5;
      else if (state.jumpBuf > 0) state.jumpBuf--;
      if (ent.grounded) state.coyote = def.coyoteTicks || 5;
      else if (state.coyote > 0) state.coyote--;

      if (state.jumpBuf > 0 && state.coyote > 0) {{
        ent.vy = -(def.jump || 4);
        ent.grounded = false;
        state.coyote = 0;
        state.jumpBuf = 0;
        state.gravTick = 0;
        if (def.jumpSfx >= 0) playSfx(def.jumpSfx);
      }}
      if (!state.keys.a && ent.vy < -1) ent.vy = -1;
      if (++state.gravTick >= (def.gravityInterval || 4)) {{
        state.gravTick = 0;
        if (ent.vy < (def.maxFall || 4)) ent.vy += (def.gravity || 1);
      }}
      const ny = ent.y + ent.vy;
      if (ent.vy >= 0) {{
        const oldBot = ent.y + def.h, newBot = ny + def.h;
        const fl = tileFlagsAt(ent.x + 1, newBot), fr = tileFlagsAt(ent.x + def.w - 1, newBot);
        const hitSolid = (fl | fr) & COLL_SOLID;
        const hitOneWay = ((fl | fr) & COLL_ONE_WAY) && (oldBot <= Math.floor(newBot / 8) * 8);
        if (hitSolid || hitOneWay) {{
          ent.y = (Math.floor(newBot / 8) * 8) - def.h; ent.vy = 0; ent.grounded = true;
        }} else {{ ent.y = ny; ent.grounded = false; }}
      }} else {{
        if (ny < 16 || (tileFlagsAt(ent.x + 1, ny) & COLL_SOLID) || (tileFlagsAt(ent.x + def.w - 1, ny) & COLL_SOLID)) ent.vy = 0;
        else ent.y = ny;
      }}
    }} else if (def.behavior === BEHAV_TOPDOWN) {{
      if (state.keys.left) ent.x -= def.speed;
      if (state.keys.right) ent.x += def.speed;
      if (state.keys.up) ent.y -= def.speed;
      if (state.keys.down) ent.y += def.speed;
    }} else if (def.behavior === BEHAV_PATROL) {{
      if ((state.frame & 1) === 0) {{
        const nextX = ent.x + ent.vx;
        const probeX = ent.vx > 0 ? nextX + def.w : nextX;
        const wall = tileFlagsAt(probeX, ent.y + 4) & (COLL_SOLID | COLL_HAZARD);
        const floorAhead = tileFlagsAt(probeX, ent.y + def.h + 1) & (COLL_SOLID | COLL_ONE_WAY);
        const roomMaxX = (activeRoom(state.roomIdx).w || 32) * 8 - 16;
        if (nextX <= 8 || nextX >= roomMaxX || wall || !floorAhead) ent.vx = -ent.vx;
        else ent.x = nextX;
      }}
    }} else if (def.behavior === BEHAV_BOUNCE) {{
      if ((state.frame & 1) === 0) {{
        const nextX = ent.x + ent.vx;
        const probeX = ent.vx > 0 ? nextX + def.w : nextX;
        const roomMaxX = (activeRoom(state.roomIdx).w || 32) * 8 - 24;
        if (nextX <= 16 || nextX >= roomMaxX || (tileFlagsAt(probeX, ent.y + 4) & COLL_SOLID)) ent.vx = -ent.vx;
        else ent.x = nextX;
      }}
      if ((state.frame & 3) === 0) {{
        const nextY = ent.y + ent.vy;
        if (nextY <= ent.baseY - 6 || nextY >= ent.baseY + 6) ent.vy = -ent.vy;
        else ent.y = nextY;
      }}
    }}
    if (tileFlagsAt(ent.x + 3, ent.y + 4) & COLL_HAZARD) runHazardRules(ent);
    for (let j = 0; j < state.entities.length; j++) {{
      if (i === j) continue;
      const other = state.entities[j];
      if (!other.active) continue;
      const odef = RETRO_GAME.actors[other.def];
      if (ent.x < other.x + odef.w && ent.x + def.w > other.x && ent.y < other.y + odef.h && ent.y + def.h > other.y) {{
        let stomped = false;
        if (ent.vy > 0 && ent.y < other.y) stomped = runStompRules(ent, other);
        if (!stomped) runActorRules(ent, other);
      }}
    }}
  }}
  if (state.hp <= 0) {{ state.mode = 2; selectMusic(RETRO_GAME.gameover.music); }}
}}

function drawTile(pixels, dx, dy, pal, flipX) {{
  const step = activeChipset.tileStep || (activeChipset.chunkyPixels ? 2 : 1);
  for (let y = 0; y < 8; y++) {{
    for (let x = 0; x < 8; x += step) {{
      const sx = flipX ? (7 - x) : x;
      const idx = pixels[y * 8 + sx];
      if (idx && pal[idx]) {{
        ctx.fillStyle = pal[idx];
        ctx.fillRect(dx + x, dy + y, step, 1);
      }}
    }}
  }}
}}

function drawRgbSprite(ov, dx, dy, flipX) {{
  const step = activeChipset.chunkyPixels ? 2 : 1;
  for (let y = 0; y < ov.h; y++) {{
    for (let x = 0; x < ov.w; x += step) {{
      const sx = flipX ? (ov.w - 1 - x) : x;
      const hex = ov.px[y * ov.w + sx];
      if (hex) {{
        ctx.fillStyle = hex;
        ctx.fillRect(dx + x, dy + y, step, 1);
      }}
    }}
  }}
}}

function drawActorSprite(def, dx, dy, pal, ent) {{
  const frames = def.animFrames || [def.spriteName];
  const tiles = def.animTiles || [def.spriteTile];
  let fi = frames.length > 1 ? ((state.frame >> 3) % frames.length) : 0;
  let flipX = false;
  let bobY = 0;
  if (ent && (def.behavior === BEHAV_PLATFORMER || def.behavior === BEHAV_TOPDOWN)) {{
    flipX = ent.facing < 0;
    if (def.behavior === BEHAV_PLATFORMER && !ent.grounded && frames.length > 1) fi = 1;
    else if (!ent.moving) fi = 0;
    else if (def.behavior === BEHAV_TOPDOWN && (state.frame & 8)) bobY = -1;
  }} else if (rpg.active && ent) {{
    // Subtle idle life: floating mixtapes bob gently; NPCs & bosses breathe!
    if (def.spriteName === "mixtape") {{
      bobY = Math.round(Math.sin(state.frame * 0.1 + ent.x) * 1.5);
    }} else if (def.behavior === 0 && def.spriteName !== "crt_tv" && def.spriteName !== "pizza_box") {{
      bobY = ((state.frame + Math.floor(ent.x)) & 32) ? -1 : 0;
    }}
  }}
  const fname = frames[fi] || def.spriteName;
  const ovs = RETRO_GAME.spriteOverrides || {{}};
  const exactOv = ovs[fname + "/" + activeChipset.id];
  const familyOv = activeChipset.is16Bit ? ovs[fname + "/16bit"] : null;
  const baseOv = ovs[fname];
  const ov = exactOv || familyOv || baseOv;
  if (rpg.active && ent) {{
    if (def.spriteName === "warp_pad") {{
      // Pulsing doorway / portal aura so warps stand out clearly
      const pulse = 0.25 + 0.22 * Math.sin(state.frame * 0.12);
      ctx.fillStyle = "rgba(78, 242, 255, " + pulse.toFixed(2) + ")";
      ctx.fillRect(dx - 1, dy - 1, 10, 10);
    }} else if (def.behavior === BEHAV_TOPDOWN || def.behavior === 0) {{
      // Crisp ground shadow sized to 8x8 or 16x16 sprite
      const sw = (ov && ov.w >= 16) ? 10 : 6;
      const sx = (ov && ov.w >= 16) ? dx - 1 : dx + 1;
      ctx.fillStyle = "rgba(0, 0, 0, 0.36)";
      ctx.fillRect(sx, dy + 6, sw, 2);
    }}
  }}
  if (ov) {{
    const ox = ov.w > 8 ? dx - Math.floor((ov.w - 8) / 2) : dx;
    const oy = ov.h > 8 ? dy - (ov.h - 8) + bobY : dy + bobY;
    drawRgbSprite(ov, ox, oy, flipX);
    if (rpg.active && ent && def.spriteName === "mixtape" && (state.frame & 16)) {{
      ctx.fillStyle = "#ffe46b";
      ctx.fillRect(dx + 6, dy - 2 + bobY, 2, 2);
    }}
  }} else {{
    drawTile(RETRO_GAME.sprTiles[tiles[fi] || def.spriteTile] || RETRO_GAME.sprTiles[1], dx, dy + bobY, pal, flipX);
    if (rpg.active && ent && def.spriteName === "mixtape" && (state.frame & 16)) {{
      ctx.fillStyle = "#ffe46b";
      ctx.fillRect(dx + 6, dy - 2 + bobY, 2, 2);
    }}
  }}
}}

function drawParallaxBackdrop(vw, vh, scrollX, cols) {{
  // 16-bit atmospheric cavern gradient + two scrolling depth layers
  if (activeChipset.id === "amiga") {{
    // Classic Amiga OCS Copper-bar horizontal color bands
    const bands = ["#0c0c24", "#12183a", "#1a2452", "#24346c", "#1c2a5a", "#141c3c", "#0e1226"];
    const bh = Math.ceil((vh - 14) / bands.length);
    bands.forEach((hex, idx) => {{
      ctx.fillStyle = hex;
      ctx.fillRect(0, 14 + idx * bh, vw, bh);
    }});
  }} else {{
    const grad = ctx.createLinearGradient(0, 14, 0, vh);
    if (activeChipset.id === "snes") {{
      grad.addColorStop(0, "#120c2c");
      grad.addColorStop(0.55, "#1a234e");
      grad.addColorStop(1, "#0d1022");
    }} else if (activeChipset.id === "neogeo") {{
      grad.addColorStop(0, "#180828");
      grad.addColorStop(0.55, "#2d1454");
      grad.addColorStop(1, "#12081c");
    }} else if (activeChipset.id === "gba") {{
      grad.addColorStop(0, "#152344");
      grad.addColorStop(0.6, "#1f3564");
      grad.addColorStop(1, "#12182c");
    }} else {{
      grad.addColorStop(0, "#090e22");
      grad.addColorStop(0.55, "#162448");
      grad.addColorStop(1, "#0b0f1c");
    }}
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, vw, vh);
  }}

  // Far layer: stalactite ridge silhouettes (0.2x scroll)
  const farOff = Math.floor(scrollX * 0.2) % 32;
  ctx.fillStyle = "rgba(10, 14, 34, 0.55)";
  for (let x = -farOff - 32; x < vw + 32; x += 32) {{
    ctx.beginPath();
    ctx.moveTo(x, 14);
    ctx.lineTo(x + 12, 44 + ((x * 7) & 15));
    ctx.lineTo(x + 26, 14);
    ctx.fill();
  }}

  // Mid layer: distant cavern pillars & twinkling crystal dust (0.45x scroll)
  const midOff = Math.floor(scrollX * 0.45) % 48;
  ctx.fillStyle = "rgba(42, 68, 128, 0.26)";
  for (let x = -midOff - 48; x < vw + 48; x += 48) {{
    ctx.fillRect(x + 14, 14, 10, vh);
    ctx.fillStyle = cols.p0[3] || "#73eff7";
    ctx.globalAlpha = 0.22 + 0.14 * Math.sin(state.frame * 0.06 + x);
    ctx.fillRect(x + 18, 42 + ((x * 3) & 31), 2, 2);
    ctx.fillRect(x + 34, 78 + ((x * 5) & 31), 1, 1);
    ctx.globalAlpha = 1;
    ctx.fillStyle = "rgba(42, 68, 128, 0.26)";
  }}
}}

function drawDisplayOverlay(vw, vh) {{
  if (crtEnabled) {{
    if (activeChipset.id === "gb") {{
      // Authentic 1989 DMG olive LCD dot-matrix pixel grid
      ctx.fillStyle = "rgba(15, 56, 15, 0.14)";
      for (let y = 0; y < vh; y += 2) ctx.fillRect(0, y, vw, 1);
      for (let x = 0; x < vw; x += 2) ctx.fillRect(x, 0, 1, vh);
    }} else if (activeChipset.id === "gbc" || activeChipset.id === "gba" || activeChipset.id === "gg") {{
      // Subtle handheld LCD sub-pixel grid
      ctx.fillStyle = "rgba(0, 0, 0, 0.08)";
      for (let y = 0; y < vh; y += 2) ctx.fillRect(0, y, vw, 1);
    }} else {{
      // Subtle CRT scanlines for home consoles & 8-bit computers
      ctx.fillStyle = "rgba(0, 0, 0, 0.13)";
      for (let y = 1; y < vh; y += 2) ctx.fillRect(0, y, vw, 1);
    }}
  }}
  if (activeChipset.borderColor) {{
    ctx.strokeStyle = activeChipset.borderColor;
    ctx.lineWidth = 6;
    ctx.strokeRect(3, 3, vw - 6, vh - 6);
  }}
}}

function render() {{
  const cols = resolveColors();
  const vw = activeChipset.width, vh = activeChipset.height;
  const hasParallax = activeChipset.target && activeChipset.target.parallax === "true";
  const playerForBg = state.entities.find(e => e.active && (RETRO_GAME.actors[e.def].behavior === BEHAV_PLATFORMER || RETRO_GAME.actors[e.def].behavior === BEHAV_TOPDOWN));
  if (hasParallax) {{
    drawParallaxBackdrop(vw, vh, playerForBg ? playerForBg.x : state.frame * 0.5, cols);
  }} else {{
    ctx.fillStyle = cols.bg;
    ctx.fillRect(0, 0, vw, vh);
  }}

  if (state.mode !== 1) {{
    const scr = state.mode === 2 ? RETRO_GAME.gameover : (state.mode === 3 ? RETRO_GAME.victory : RETRO_GAME.menu);
    const compactTitle = vw < 200;
    if (state.mode === 0 && scr.intro === "crt_slam") {{
      const t = state.titleTick || 0;
      const cx = Math.floor(vw / 2), cy = Math.floor(vh / 2);
      // Phase 1: CRT TV Power-On Flash & Thin Line Opening (frames 0..28)
      if (t < 28) {{
        ctx.fillStyle = "#04050a";
        ctx.fillRect(0, 0, vw, vh);
        if (t < 8) {{
          const r = 1 + Math.floor(t * 0.4);
          ctx.fillStyle = "#ffffff";
          ctx.fillRect(cx - r, cy - 1, r * 2, 2);
        }} else if (t < 18) {{
          const p = (t - 8) / 10;
          const bw = Math.max(4, Math.floor(vw * p));
          ctx.fillStyle = "rgba(115, 239, 247, 0.35)";
          ctx.fillRect(cx - Math.floor(bw / 2), cy - 3, bw, 6);
          ctx.fillStyle = "#ffffff";
          ctx.fillRect(cx - Math.floor(bw / 2), cy - 1, bw, 2);
        }} else {{
          const p = (t - 18) / 10;
          const oh = Math.max(2, Math.floor(vh * p));
          ctx.fillStyle = "#120c28";
          ctx.fillRect(0, cy - Math.floor(oh / 2), vw, oh);
          ctx.fillStyle = "rgba(255, 255, 255, " + (1 - p * 0.85).toFixed(2) + ")";
          ctx.fillRect(0, cy - Math.floor(oh / 2), vw, oh);
        }}
        drawDisplayOverlay(vw, vh);
        return;
      }}

      // 90s Neon Retro Horizon Backdrop
      const bgGrad = ctx.createLinearGradient(0, 0, 0, vh);
      bgGrad.addColorStop(0, "#0b0820");
      bgGrad.addColorStop(0.55, "#1b1442");
      bgGrad.addColorStop(1, "#090b16");
      ctx.fillStyle = bgGrad;
      ctx.fillRect(0, 0, vw, vh);
      // Subtle horizon synth grid
      ctx.strokeStyle = "rgba(78, 242, 255, 0.14)";
      ctx.lineWidth = 1;
      for (let gy = Math.floor(vh * 0.62); gy < vh; gy += 9) {{
        ctx.beginPath(); ctx.moveTo(0, gy); ctx.lineTo(vw, gy); ctx.stroke();
      }}
      // Brief post-flash bloom
      if (t < 36) {{
        ctx.fillStyle = "rgba(255, 255, 255, " + ((36 - t) / 14).toFixed(2) + ")";
        ctx.fillRect(0, 0, vw, vh);
      }}

      const shake = (t >= 46 && t < 56) ? (((t & 1) ? 2 : -2)) : 0;
      const logoY = Math.floor(vh * 0.30) + shake;

      // Phase 2: Stylized Title Slamming Forward (frames 28..46)
      const slamP = Math.min(1, Math.max(0, (t - 28) / 18));
      const easeIn = slamP * slamP * slamP;
      const scale = 2.6 - 1.6 * easeIn;
      ctx.save();
      ctx.translate(cx + shake, logoY);
      ctx.scale(scale, scale);
      ctx.font = compactTitle ? "900 16px monospace" : "900 24px monospace";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      // 3D Extruded Rock Shadow
      ctx.fillStyle = "#0a0618";
      ctx.fillText(scr.title, 2, 3);
      ctx.fillStyle = "#e84393";
      ctx.fillText(scr.title, 1, 2);
      // Stylized Neon-Gold Gradient Fill + Crisp Rim
      const lg = ctx.createLinearGradient(0, -10, 0, 10);
      lg.addColorStop(0, "#fff8d6");
      lg.addColorStop(0.45, "#ffd166");
      lg.addColorStop(1, "#ff6b35");
      ctx.fillStyle = lg;
      ctx.fillText(scr.title, 0, 0);
      ctx.lineWidth = 0.8;
      ctx.strokeStyle = "#4ef2ff";
      ctx.strokeText(scr.title, 0, 0);
      ctx.restore();
      ctx.textBaseline = "alphabetic";

      // Impact Sparks
      for (const sp of state.titleSparks) {{
        ctx.fillStyle = sp.color;
        ctx.fillRect(cx + Math.floor(sp.x), logoY + Math.floor(sp.y), 2, 2);
      }}

      // Phase 3: Subtitle Words Popping in Drop-Like Style (frames 54..90)
      if (t >= 52 && scr.subtitle) {{
        const words = scr.subtitle.split(" ");
        const subY = Math.floor(vh * 0.49);
        ctx.font = compactTitle ? "bold 7px monospace" : "bold 10px monospace";
        const charW = compactTitle ? 4.8 : 6.6;
        const fullW = scr.subtitle.length * charW;
        let curX = Math.floor(cx - fullW / 2);
        ctx.textAlign = "left";
        words.forEach((word, wi) => {{
          const wt = t - (54 + wi * 10);
          if (wt >= 0) {{
            const wp = Math.min(1, wt / 12);
            const drop = wp < 0.7
              ? (1 - (wp / 0.7) * (wp / 0.7)) * -22
              : -Math.sin(((wp - 0.7) / 0.3) * Math.PI) * 4;
            ctx.fillStyle = "#0b0820";
            ctx.fillText(word, curX + 1, Math.floor(subY + drop) + 1);
            ctx.fillStyle = (wi % 2 === 0) ? "#4ef2ff" : "#ffd166";
            ctx.fillText(word, curX, Math.floor(subY + drop));
          }}
          curX += (word.length + 1) * charW;
        }});
      }}

      // Phase 4: Character Cameos + Selectable START / LOAD Menu (frames 88+)
      if (t >= 88) {{
        const sprY = Math.floor(vh * 0.54);
        if (RETRO_GAME.actors[0]) drawActorSprite(RETRO_GAME.actors[0], cx - (compactTitle ? 44 : 62), sprY, (cols.slots && cols.slots[RETRO_GAME.actors[0].palSlot & 3]) || cols.p0);
        if (RETRO_GAME.actors[2]) drawActorSprite(RETRO_GAME.actors[2], cx + (compactTitle ? 36 : 54), sprY, (cols.slots && cols.slots[RETRO_GAME.actors[2].palSlot & 3]) || cols.p1);
        const items = (Array.isArray(scr.items) && scr.items.length) ? scr.items : [{{ label: "START", target: "start" }}];
        const hasSave = (typeof rpgHasSave === "function") && rpgHasSave();
        const boxW = compactTitle ? 96 : 122;
        const boxH = items.length * (compactTitle ? 12 : 14) + 10;
        const bx = cx - Math.floor(boxW / 2);
        const by = Math.floor(vh * 0.65);
        ctx.fillStyle = "rgba(10, 14, 34, 0.90)";
        ctx.fillRect(bx, by, boxW, boxH);
        ctx.strokeStyle = "#4ef2ff";
        ctx.lineWidth = 1.2;
        ctx.strokeRect(bx + 1, by + 1, boxW - 2, boxH - 2);
        ctx.font = compactTitle ? "bold 7px monospace" : "bold 9px monospace";
        ctx.textAlign = "left";
        items.forEach((it, i) => {{
          const isLoad = String(it.target).toLowerCase() === "load";
          const sel = i === (state.titleCursor % items.length);
          const lbl = isLoad && !hasSave ? (it.label + (compactTitle ? " -" : " (NONE)")) : it.label;
          ctx.fillStyle = isLoad && !hasSave ? "#64748b" : (sel ? "#ffd166" : "#edf2ff");
          ctx.fillText((sel ? "▶ " : "  ") + lbl, bx + 10, by + (compactTitle ? 12 : 14) + i * (compactTitle ? 12 : 14));
        }});
      }}
      drawDisplayOverlay(vw, vh);
      return;
    }}
    ctx.strokeStyle = cols.p0[2];
    ctx.lineWidth = 2;
    ctx.strokeRect(8, 10, vw - 16, vh - 20);
    ctx.fillStyle = cols.p0[3];
    ctx.font = compactTitle ? "bold 8px monospace" : "bold 11px monospace";
    ctx.textAlign = "center";
    const maxTitleChars = compactTitle ? 20 : 28;
    ctx.fillText(scr.title.slice(0, maxTitleChars), vw / 2, Math.floor(vh * 0.34));
    ctx.fillStyle = cols.p1[3];
    ctx.font = compactTitle ? "6px monospace" : "9px monospace";
    const maxSubChars = compactTitle ? 24 : 34;
    ctx.fillText(scr.subtitle.slice(0, maxSubChars), vw / 2, Math.floor(vh * 0.58));
    if (state.mode === 2 || state.mode === 3) {{
      ctx.fillStyle = cols.p0[3];
      ctx.fillText("SCORE:" + String(state.score).padStart(5, "0") + " HI:" + String(hiScore).padStart(5, "0"), vw / 2, Math.floor(vh * 0.74));
    }} else if (hiScore > 0) {{
      ctx.fillStyle = cols.p0[3];
      ctx.font = compactTitle ? "6px monospace" : "9px monospace";
      ctx.fillText("HIGH SCORE: " + String(hiScore).padStart(5, "0"), vw / 2, Math.floor(vh * 0.74));
    }}
    if (RETRO_GAME.actors[0]) drawActorSprite(RETRO_GAME.actors[0], Math.floor(vw / 2) - 12, Math.floor(vh * 0.42), cols.p0);
    if (RETRO_GAME.actors[1]) drawActorSprite(RETRO_GAME.actors[1], Math.floor(vw / 2) + 4, Math.floor(vh * 0.42), cols.p1);
    drawDisplayOverlay(vw, vh);
    return;
  }}

  if (rpg.active && rpg.mode === "cutscene" && rpg.cutscene) {{
    rpgRenderCutscene(cols, vw, vh);
    drawDisplayOverlay(vw, vh);
    return;
  }}

  if (rpg.active && rpg.mode === "battle" && rpg.battle) {{
    rpgRenderBattle(cols, vw, vh);
    drawDisplayOverlay(vw, vh);
    return;
  }}

  const room = activeRoom(state.roomIdx);
  const rw = room.w || 32, rh = room.h || 30, roomPxW = rw * 8, roomPxH = rh * 8;
  // Follow player camera on narrower viewports (e.g. Game Boy 160x144, GBA 240x160),
  // or center smaller rooms with framed cavern pillars on wider consoles (e.g. Genesis 320x224).
  let camX = 0, camY = 0;
  const padX = vw > roomPxW ? Math.floor((vw - roomPxW) / 2) : 0;
  const padY = rpg.active ? (vh - 14 > roomPxH ? 14 + Math.floor((vh - 14 - roomPxH) / 2) : 14) : 0;
  const player = playerForBg;
  if (vw < roomPxW && player) camX = Math.max(0, Math.min(roomPxW - vw, Math.floor(player.x - vw / 2)));
  if (rpg.active) {{
    if (vh - 14 < roomPxH && player) camY = Math.max(0, Math.min(roomPxH - (vh - 14), Math.floor(player.y - (vh - 14) / 2)));
  }} else if (vh < 240) {{
    camY = Math.max(0, 224 - vh);
  }}

  if (!rpg.active && padX > 0 && RETRO_GAME.bgTiles[1]) {{
    for (let y = 16; y < vh; y += 8) {{
      for (let x = 0; x < padX; x += 8) {{
        drawTile(RETRO_GAME.bgTiles[1], x, y, cols.p0);
        drawTile(RETRO_GAME.bgTiles[1], vw - padX + x, y, cols.p0);
      }}
    }}
  }}

  for (let ty = 0; ty < rh; ty++) {{
    for (let tx = 0; tx < rw; tx++) {{
      const tid = room.nt[ty * rw + tx];
      if (tid > 0 && tid < RETRO_GAME.bgTiles.length) {{
        const dx = tx * 8 - camX + padX, dy = ty * 8 - camY + padY;
        if (dx < -8 || dx > vw || dy < -8 || dy > vh) continue;
        const tname = RETRO_GAME.tileNames && RETRO_GAME.tileNames[String(tid)];
        const tovs = RETRO_GAME.tileOverrides || {{}};
        const tov = tname ? (tovs[tname + "/" + activeChipset.id] || (activeChipset.is16Bit ? tovs[tname + "/16bit"] : null)) : null;
        const isWater = (room.coll[ty * rw + tx] & 0x20) !== 0;
        if (tov) {{
          drawRgbSprite(tov, dx, dy, isWater && ((state.frame >> 5) & 1) === 1);
        }} else {{
          const tpal = room.tilePal ? room.tilePal[ty * rw + tx] : ((room.coll[ty * rw + tx] & COLL_HAZARD) ? 1 : 0);
          const pal = (cols.slots && cols.slots[tpal & 3]) || (tpal === 1 ? cols.p1 : cols.p0);
          drawTile(RETRO_GAME.bgTiles[tid], dx, dy, pal, isWater && ((state.frame >> 5) & 1) === 1);
        }}
        // Subtle 16-bit top bevel highlight on solid blocks
        if (activeChipset.is16Bit && !tov && (room.coll[ty * rw + tx] & COLL_SOLID)) {{
          ctx.fillStyle = "rgba(255,255,255,0.22)";
          ctx.fillRect(dx, dy, 8, 1);
          ctx.fillStyle = "rgba(0,0,0,0.28)";
          ctx.fillRect(dx, dy + 7, 8, 1);
        }}
      }}
    }}
  }}
  const shakeX = state.shake > 0 ? ((state.shake & 1) ? 2 : -2) : 0;
  const shakeY = state.shake > 0 ? ((state.shake & 2) ? 1 : -1) : 0;
  for (const ent of state.entities) {{
    if (!ent.active) continue;
    const def = RETRO_GAME.actors[ent.def];
    if (def.behavior === BEHAV_PLATFORMER && (state.invuln & 4)) continue;
    const pal = (cols.slots && cols.slots[def.palSlot & 3]) || (def.palSlot === 1 ? cols.p1 : cols.p0);
    drawActorSprite(def, Math.floor(ent.x) - camX + padX + shakeX, Math.floor(ent.y) - camY + padY + shakeY, pal, ent);
  }}
  for (const pt of state.particles) {{
    ctx.fillStyle = pt.color;
    ctx.fillRect(Math.floor(pt.x) - camX + padX, Math.floor(pt.y) - camY + padY, 2, 2);
  }}
  ctx.font = "bold 7px monospace";
  ctx.textAlign = "center";
  for (const pop of state.popups) {{
    ctx.fillStyle = pop.color;
    ctx.fillText(pop.text, Math.floor(pop.x) - camX + padX + 4, Math.floor(pop.y) - camY + padY);
  }}

  if (rpg.active) {{
    // Subtle ambient world life (fireflies outdoors, neon data-bits in sky-world, dust motes indoors)
    const rname = (room && room.name) || "";
    const isSky = rname.includes("frontier") || rname.includes("tower");
    const isOutdoor = rname.includes("overworld") || rname.includes("woods");
    const moteCount = isSky ? 12 : (isOutdoor ? 8 : 4);
    for (let m = 0; m < moteCount; m++) {{
      const mx = Math.floor((m * 59 + state.frame * (isSky ? 0.35 : 0.22) + Math.sin(state.frame * 0.03 + m) * 12) % vw);
      const my = 16 + Math.floor((m * 37 + (isSky ? -state.frame * 0.25 : Math.cos(state.frame * 0.025 + m) * 10) + vh * 4) % Math.max(20, vh - 20));
      const blink = ((state.frame + m * 11) & 32) ? 0.72 : 0.28;
      ctx.fillStyle = isSky ? ("rgba(78,242,255," + blink + ")") : (isOutdoor ? ("rgba(255,232,120," + blink + ")") : ("rgba(255,255,255," + (blink * 0.5) + ")"));
      ctx.fillRect(mx < 0 ? mx + vw : mx, my, isSky ? 2 : 1, 1);
    }}
    rpgRenderExploreOverlay(cols, vw, vh, camX, camY, padX, padY);
    if (rpg.mode === "menu" && rpg.menu) rpgRenderMenu(cols, vw, vh);
    if (state.bannerTimer > 0 && rpg.mode === "explore") {{
      ctx.save();
      ctx.globalAlpha = Math.min(1, state.bannerTimer / 20);
      rpgDrawBox(Math.floor(vw * 0.14), 20, Math.floor(vw * 0.72), 16, cols.p0[3]);
      ctx.fillStyle = cols.p1[3];
      ctx.font = "bold 8px monospace";
      ctx.textAlign = "center";
      ctx.fillText(state.bannerText, vw / 2, 31);
      ctx.restore();
    }}
    drawDisplayOverlay(vw, vh);
    return;
  }}

  // HUD bar (compact on Game Boy / @Hud/<name>/<chipset>)
  ctx.fillStyle = "rgba(0,0,0,0.65)";
  ctx.fillRect(0, 0, vw, 14);
  ctx.fillStyle = cols.p0[3];
  ctx.font = "9px monospace";
  ctx.textAlign = "left";
  ctx.fillText("HP:" + state.hp, 4, 10);
  if (!activeChipset.compactHud && vw >= 220) {{
    ctx.textAlign = "center";
    ctx.fillText(state.paused ? "PAUSED" : ("LVL:" + (state.roomIdx + 1) + "/" + RETRO_GAME.rooms.length), vw / 2, 10);
  }}
  ctx.textAlign = "right";
  ctx.fillText((activeChipset.compactHud ? "SC:" : "SCORE:") + String(state.score).padStart(activeChipset.compactHud ? 4 : 5, "0"), vw - 4, 10);

  if (state.bannerTimer > 0 && !state.paused) {{
    ctx.save();
    ctx.globalAlpha = Math.min(1, state.bannerTimer / 20);
    ctx.fillStyle = "rgba(6, 10, 20, 0.78)";
    ctx.fillRect(Math.floor(vw * 0.16), 22, Math.floor(vw * 0.68), 16);
    ctx.strokeStyle = cols.p0[3];
    ctx.lineWidth = 1;
    ctx.strokeRect(Math.floor(vw * 0.16), 22, Math.floor(vw * 0.68), 16);
    ctx.fillStyle = cols.p1[3];
    ctx.font = "bold 8px monospace";
    ctx.textAlign = "center";
    ctx.fillText(state.bannerText, vw / 2, 33);
    ctx.restore();
  }}

  if (state.paused) {{
    ctx.fillStyle = "rgba(6, 10, 20, 0.62)";
    ctx.fillRect(0, 14, vw, vh - 14);
    ctx.fillStyle = cols.p0[3];
    ctx.font = "bold 13px monospace";
    ctx.textAlign = "center";
    ctx.fillText("PAUSED", vw / 2, Math.floor(vh * 0.48));
    ctx.fillStyle = cols.p1[3];
    ctx.font = "9px monospace";
    ctx.fillText("SELECT / P TO RESUME", vw / 2, Math.floor(vh * 0.60));
  }}

  drawDisplayOverlay(vw, vh);
}}

const ERA_THEMES = {{
  atari2600: {{ bg: "#140c06", bgTop: "#2c190c", panel: "#1f140c", border: "#5c361a", accent: "#f29d38", shellBg: "repeating-linear-gradient(90deg, #3b200e 0 10px, #4a2812 10px 22px, #331b0c 22px 30px)", shellBorder: "#7a4722", stripe: "linear-gradient(90deg, #d96b1f, #f2b138)", led: "#ff7b24", btnBg: "#2a1a0e", btnAct: "#9c4314" }},
  atari800:  {{ bg: "#18130d", bgTop: "#2f2519", panel: "#231c14", border: "#5c4a36", accent: "#e8b858", shellBg: "linear-gradient(180deg, #3a3025, #272018)", shellBorder: "#6e5a42", stripe: "linear-gradient(90deg, #c48428, #58d0c8)", led: "#ffb838", btnBg: "#33281d", btnAct: "#7c4b1a" }},
  c64:       {{ bg: "#121024", bgTop: "#241f46", panel: "#1b1833", border: "#4a427a", accent: "#88a4ff", shellBg: "linear-gradient(180deg, #3a332e, #282320)", shellBorder: "#6c5eb5", stripe: "linear-gradient(90deg, #d64541 0 20%, #e67e22 20% 40%, #f1c40f 40% 60%, #2ecc71 60% 80%, #3498db 80% 100%)", led: "#ff3b30", btnBg: "#2a2548", btnAct: "#4a3f94" }},
  zxspectrum:{{ bg: "#090a0e", bgTop: "#151822", panel: "#11131b", border: "#2f3548", accent: "#00e5e5", shellBg: "linear-gradient(180deg, #16181f, #0d0e13)", shellBorder: "#3a4054", stripe: "linear-gradient(115deg, #e01b24 0 25%, #f6d32d 25% 50%, #2ec27e 50% 75%, #00d7d7 75% 100%)", led: "#00e5e5", btnBg: "#1b1e28", btnAct: "#8c187e" }},
  nes:       {{ bg: "#111216", bgTop: "#23262e", panel: "#1a1c22", border: "#424652", accent: "#ff4d5a", shellBg: "linear-gradient(180deg, #2d3038, #1d1f26)", shellBorder: "#5b606e", stripe: "linear-gradient(90deg, #d62839, #ff4d5a)", led: "#ff2a3c", btnBg: "#262932", btnAct: "#a61c28" }},
  amiga:     {{ bg: "#0d1220", bgTop: "#1a2540", panel: "#141d33", border: "#394d78", accent: "#77ccee", shellBg: "linear-gradient(180deg, #2b3242, #1c2230)", shellBorder: "#566b96", stripe: "linear-gradient(90deg, #ff5e5b, #ffbe0b, #3a86ff)", led: "#38d9a9", btnBg: "#1f2b46", btnAct: "#2c5ca8" }},
  sms:       {{ bg: "#0e0c10", bgTop: "#22161c", panel: "#171218", border: "#4b2632", accent: "#ff385c", shellBg: "linear-gradient(180deg, #18161c, #0f0e13)", shellBorder: "#6e2234", stripe: "linear-gradient(90deg, #e01e37, #0077ff)", led: "#ff2a4b", btnBg: "#241922", btnAct: "#a81832" }},
  atari7800: {{ bg: "#0c0e14", bgTop: "#1c2230", panel: "#151924", border: "#475269", accent: "#98e8ff", shellBg: "linear-gradient(180deg, #1b1e26, #101218)", shellBorder: "#7a8599", stripe: "linear-gradient(90deg, #9aa4b8, #eef3fc, #9aa4b8)", led: "#5ce1ff", btnBg: "#222736", btnAct: "#2f4ea8" }},
  pce:       {{ bg: "#0c141c", bgTop: "#162a3a", panel: "#12202c", border: "#2f546e", accent: "#6fffe9", shellBg: "linear-gradient(180deg, #2a333d, #1b222a)", shellBorder: "#5a768c", stripe: "linear-gradient(90deg, #ff595e, #6fffe9)", led: "#ff595e", btnBg: "#1b2e3d", btnAct: "#b83244" }},
  genesis:   {{ bg: "#080b12", bgTop: "#141e36", panel: "#101624", border: "#2c3f6b", accent: "#4da6ff", shellBg: "linear-gradient(180deg, #151822, #0b0d14)", shellBorder: "#3a568f", stripe: "linear-gradient(90deg, #1f5eff, #73eff7, #ffd166)", led: "#ff3344", btnBg: "#172138", btnAct: "#1f4ea8" }},
  gb:        {{ bg: "#141814", bgTop: "#262e24", panel: "#1d221c", border: "#4e594a", accent: "#9bbc0f", shellBg: "linear-gradient(180deg, #323632, #222622)", shellBorder: "#636b61", stripe: "linear-gradient(90deg, #7c1f5c, #2f3b8c)", led: "#ff3344", btnBg: "#292e29", btnAct: "#7c1f5c" }},
  gg:        {{ bg: "#0b0d14", bgTop: "#191e2e", panel: "#141824", border: "#353e59", accent: "#68e8ff", shellBg: "linear-gradient(180deg, #1c202c, #11141c)", shellBorder: "#444f6e", stripe: "linear-gradient(90deg, #ff3355 0 33%, #2ee67a 33% 66%, #3399ff 66% 100%)", led: "#ff3355", btnBg: "#1e2436", btnAct: "#2255aa" }},
  neogeo:    {{ bg: "#0e0814", bgTop: "#241236", panel: "#170e22", border: "#54347a", accent: "#ffd166", shellBg: "linear-gradient(180deg, #181020, #0d0814)", shellBorder: "#8c6b22", stripe: "linear-gradient(90deg, #f4c430, #ff4d6d, #7b2cbf)", led: "#ffd166", btnBg: "#241636", btnAct: "#a82442" }},
  snes:      {{ bg: "#100f1c", bgTop: "#221e3b", panel: "#19172b", border: "#4d457a", accent: "#b8a8ff", shellBg: "linear-gradient(180deg, #2d2b3a, #1d1b28)", shellBorder: "#6a5fa3", stripe: "linear-gradient(90deg, #6c5ce7, #a29bfe, #74b9ff)", led: "#ff4757", btnBg: "#262340", btnAct: "#5a46b8" }},
  gbc:       {{ bg: "#0b161c", bgTop: "#153240", panel: "#11242e", border: "#2c5f78", accent: "#4ae396", shellBg: "linear-gradient(180deg, #163747, #0e2430)", shellBorder: "#3988a8", stripe: "linear-gradient(90deg, #ff595e, #ffca3a, #8ac926, #1982c4, #6a4c93)", led: "#ff4757", btnBg: "#183342", btnAct: "#238068" }},
  gba:       {{ bg: "#0c1022", bgTop: "#1a2552", panel: "#141b38", border: "#3d4f96", accent: "#8cb4ff", shellBg: "linear-gradient(180deg, #212c63, #151c42)", shellBorder: "#566ec7", stripe: "linear-gradient(90deg, #4b6bfb, #8cb4ff)", led: "#4ae396", btnBg: "#1d2754", btnAct: "#3854c4" }},
}};

function applyEraTheme(c) {{
  const t = ERA_THEMES[c.id] || ERA_THEMES.nes;
  const r = document.documentElement.style;
  r.setProperty("--bg", t.bg);
  r.setProperty("--bg-top", t.bgTop);
  r.setProperty("--panel", t.panel);
  r.setProperty("--border", t.border);
  r.setProperty("--accent", t.accent);
  r.setProperty("--shell-bg", t.shellBg);
  r.setProperty("--shell-border", t.shellBorder);
  r.setProperty("--shell-stripe", t.stripe);
  r.setProperty("--led", t.led);
  r.setProperty("--btn-bg", t.btnBg);
  r.setProperty("--btn-act", t.btnAct);
  const sl = document.getElementById("shell-label");
  if (sl) sl.textContent = c.year + " • " + c.label + " • " + (c.category || "console").toUpperCase();
}}

function updateCanvasAspect() {{
  if (tvScale) {{
    canvas.style.aspectRatio = "4 / 3";
  }} else {{
    canvas.style.aspectRatio = activeChipset.width + " / " + activeChipset.height;
  }}
}}

function selectChipset(c) {{
  const changed = activeChipset && activeChipset.id !== c.id;
  activeChipset = c;
  applyEraTheme(c);
  if (changed) {{
    const bz = document.getElementById("screen-bezel");
    if (bz) {{ bz.classList.remove("switching"); void bz.offsetWidth; bz.classList.add("switching"); }}
  }}
  canvas.width = c.width;
  canvas.height = c.height;
  updateCanvasAspect();
  ctx.imageSmoothingEnabled = false;
  state.leadIdx = 0; state.leadLeft = 1; state.leadDone = false;
  state.bassIdx = 0; state.bassLeft = 1; state.bassDone = false;
  state.harmIdx = 0; state.harmLeft = 1; state.harmDone = false;
  state.drumIdx = 0; state.drumLeft = 1; state.drumDone = false;
  if (state.mode === 1) loadRoom(state.roomIdx);
  document.querySelectorAll(".chip-btn").forEach(b => {{
    const y0 = Number(b.dataset.year), y1 = Number(b.dataset.yearend);
    b.classList.toggle("active", b.dataset.id === c.id);
    b.classList.toggle("contemporary", b.dataset.id !== c.id && c.year >= y0 && c.year <= y1);
  }});
  document.querySelectorAll(".yr-cluster").forEach(cl => {{
    const ids = (cl.dataset.ids || "").split(",");
    cl.classList.toggle("has-active", ids.includes(c.id));
    cl.querySelectorAll(".yr-pip").forEach(p => p.classList.toggle("is-active", p.dataset.id === c.id));
  }});
  document.querySelectorAll(".sys-tab").forEach(t => {{
    const isAct = t.dataset.id === c.id;
    t.classList.toggle("active", isAct);
    if (isAct && t.scrollIntoView) t.scrollIntoView({{ block: "nearest", behavior: "smooth" }});
  }});
  const ph = document.getElementById("playhead");
  if (ph) ph.style.left = (((c.year - tlMinYear) / tlSpan) * 100).toFixed(2) + "%";
  const badge = document.getElementById("era-badge");
  if (badge) badge.textContent = c.year + "–" + c.yearEnd + " • " + c.label + " • retro-web AOT";
  const targetPairs = Object.entries(c.target || {{}}).map(([k, v]) => k + "=" + v).join(", ") || "defaults";
  document.getElementById("meta").innerHTML =
    "<span><b>" + c.year + "–" + c.yearEnd + " — " + c.name + "</b> (" + c.width + "×" + c.height + (c.chunkyPixels ? ", 2:1 multicolor" : "") + ")</span>" +
    "<span>Audio: <b>" + (c.audioChip || "2a03").toUpperCase() + "</b> | OAM: " + RETRO_GAME.oamEstimate + "/" + c.maxOam + " | RAM: " + RETRO_GAME.ramEstimate + "/" + c.ramBytes + "B</span>" +
    "<span>@Target/" + c.id + ": " + targetPairs + "</span>";
  const eraCard = document.getElementById("era-card");
  if (eraCard) {{
    eraCard.innerHTML =
      "<div class='era-card-head'>" +
        "<div class='era-card-title'>" + c.name + "</div>" +
        "<div class='era-card-tag'>" + (c.era || c.year) + "</div>" +
      "</div>" +
      "<p class='era-story'>" + (c.story || "") + "</p>" +
      "<div class='era-specs'>" +
        "<div class='era-spec'><b>Processor</b>" + (c.cpu || "—") + "</div>" +
        "<div class='era-spec'><b>Graphics</b>" + (c.video || "—") + "</div>" +
        "<div class='era-spec'><b>Sound Hardware</b>" + (c.audio || "—") + "</div>" +
      "</div>" +
      "<div class='era-preview-note'><b>In this preview:</b> " + (c.previewNote || "") + "</div>";
  }}
}}

const tlMinYear = Math.min(...RETRO_GAME.chipsets.map(c => c.year));
const tlMaxYear = Math.max(...RETRO_GAME.chipsets.map(c => c.yearEnd || (c.year + 6)));
const tlSpan = Math.max(1, tlMaxYear - tlMinYear);

const yearAxis = document.getElementById("year-axis");
const firstTick = Math.ceil(tlMinYear / 5) * 5;
const tickYears = [tlMinYear];
for (let y = firstTick; y <= tlMaxYear; y += 5) if (y - tlMinYear >= 2) tickYears.push(y);
tickYears.forEach(y => {{
  const t = document.createElement("span");
  t.className = "year-tick";
  t.style.left = (((y - tlMinYear) / tlSpan) * 100).toFixed(2) + "%";
  t.textContent = String(y);
  yearAxis.appendChild(t);
}});

// Greedy interval-packing for expanded staggered lanes + collapsed overlapping rail
const tlWrap = document.getElementById("timeline-wrap");
const chipBar = document.getElementById("chipsets");
const toggleBtn = document.getElementById("btn-toggle-tl");
const lanes = [];
const byYear = new Map();
const pillEls = [];

RETRO_GAME.chipsets.forEach(c => {{
  const left = ((c.year - tlMinYear) / tlSpan) * 100;
  const rawW = (((c.yearEnd || (c.year + 5)) - c.year) / tlSpan) * 100;
  const width = Math.min(100 - left, Math.max(13, rawW));
  const right = left + width;
  let laneIdx = lanes.findIndex(endPct => endPct + 0.8 <= left);
  if (laneIdx === -1) {{
    laneIdx = lanes.length;
    lanes.push(0);
  }}
  lanes[laneIdx] = right;

  const b = document.createElement("button");
  b.className = "chip-btn cat-" + (c.category || "console");
  b.dataset.id = c.id;
  b.dataset.lane = String(laneIdx);
  b.dataset.year = String(c.year);
  b.dataset.yearend = String(c.yearEnd || (c.year + 5));
  b.title = c.year + "–" + (c.yearEnd || (c.year + 5)) + ": " + c.name;
  b.style.left = left.toFixed(2) + "%";
  b.style.width = width.toFixed(2) + "%";
  b.style.top = "4px";
  b.innerHTML = "<span class='lbl'>" + c.label + "</span><span class='yr'>" + String(c.year).slice(-2) + "–" + String(c.yearEnd || c.year).slice(-2) + "</span>";
  b.onclick = () => {{
    if (!tlExpanded) setTimelineExpanded(true);
    else selectChipset(c);
  }};
  chipBar.appendChild(b);
  pillEls.push(b);

  const sideTab = document.createElement("button");
  sideTab.className = "sys-tab cat-" + (c.category || "console");
  sideTab.dataset.id = c.id;
  sideTab.title = c.year + "–" + (c.yearEnd || (c.year + 5)) + ": " + c.name;
  sideTab.innerHTML = "<span>" + c.label + "</span><span class='tab-yr'>" + c.year + "</span>";
  sideTab.onclick = () => selectChipset(c);
  document.getElementById("side-tabs").appendChild(sideTab);

  if (!byYear.has(c.year)) byYear.set(c.year, []);
  byYear.get(c.year).push(c);
}});

// Stacked launch-year pip clusters on the collapsed rail (handles same-year overlaps cleanly!)
byYear.forEach((group, year) => {{
  const left = ((year - tlMinYear) / tlSpan) * 100;
  const cl = document.createElement("button");
  cl.className = "yr-cluster";
  cl.dataset.ids = group.map(g => g.id).join(",");
  cl.style.left = Math.min(98.5, Math.max(1.5, left)).toFixed(2) + "%";
  cl.title = year + ": " + group.map(g => g.label).join(", ") + (group.length > 1 ? " (click to cycle)" : "");
  group.forEach(g => {{
    const pip = document.createElement("span");
    pip.className = "yr-pip cat-" + (g.category || "console");
    pip.dataset.id = g.id;
    cl.appendChild(pip);
  }});
  cl.onclick = (e) => {{
    e.stopPropagation();
    const curIdx = group.findIndex(g => g.id === activeChipset.id);
    const next = group[(curIdx + 1) % group.length];
    selectChipset(next);
  }};
  chipBar.appendChild(cl);
}});

let tlExpanded = false;
function setTimelineExpanded(expanded) {{
  tlExpanded = expanded;
  tlWrap.classList.toggle("expanded", expanded);
  chipBar.style.height = expanded ? (lanes.length * 24 + 4) + "px" : "30px";
  pillEls.forEach(b => {{
    const laneIdx = Number(b.dataset.lane);
    b.style.top = expanded ? (laneIdx * 24 + 2) + "px" : "4px";
  }});
  toggleBtn.textContent = expanded ? "▲ COLLAPSE" : "▼ TIMELINE (" + RETRO_GAME.chipsets.length + ")";
}}
toggleBtn.onclick = () => setTimelineExpanded(!tlExpanded);
yearAxis.onclick = () => setTimelineExpanded(!tlExpanded);
setTimelineExpanded(false);

function stepEra(delta) {{
  const idx = RETRO_GAME.chipsets.findIndex(x => x.id === activeChipset.id);
  const next = idx + delta;
  if (next >= 0 && next < RETRO_GAME.chipsets.length) selectChipset(RETRO_GAME.chipsets[next]);
}}
document.getElementById("btn-prev-era").onclick = () => stepEra(-1);
document.getElementById("btn-next-era").onclick = () => stepEra(1);
selectChipset(activeChipset);

const keyMap = {{ ArrowLeft: "left", KeyA: "left", ArrowRight: "right", KeyD: "right", ArrowUp: "up", KeyW: "up", ArrowDown: "down", KeyS: "down", Space: "a", KeyZ: "a", KeyX: "b", Backspace: "b", Enter: "start", KeyP: "select", KeyM: "select", Tab: "select", Escape: "b" }};
window.addEventListener("keydown", e => {{
  if (pendingVoiceText) {{ const t = pendingVoiceText; pendingVoiceText = null; playRetroVoice(t); }}
  if (e.shiftKey && e.code === "ArrowLeft") {{ stepEra(-1); e.preventDefault(); return; }}
  if (e.shiftKey && e.code === "ArrowRight") {{ stepEra(1); e.preventDefault(); return; }}
  if (keyMap[e.code]) {{ state.keys[keyMap[e.code]] = true; e.preventDefault(); }}
}});
window.addEventListener("keyup", e => {{ if (keyMap[e.code]) {{ state.keys[keyMap[e.code]] = false; e.preventDefault(); }} }});
document.querySelectorAll("[data-btn]").forEach(btn => {{
  const k = btn.dataset.btn;
  btn.addEventListener("pointerdown", () => {{ state.keys[k] = true; }});
  btn.addEventListener("pointerup", () => {{ state.keys[k] = false; }});
  btn.addEventListener("pointerleave", () => {{ state.keys[k] = false; }});
}});
window.addEventListener("pointerdown", () => {{
  if (pendingVoiceText) {{ const t = pendingVoiceText; pendingVoiceText = null; playRetroVoice(t); }}
}});
document.getElementById("btn-reset").onclick = () => {{ state.score = 0; state.mode = 0; state.titleTick = 0; state.titleCursor = 0; state.titleSparks = []; selectMusic(RETRO_GAME.menu.music); }};
document.getElementById("btn-mute").onclick = (e) => {{ muted = !muted; e.target.textContent = muted ? "SFX: OFF" : "SFX: ON"; }};
document.getElementById("btn-crt").onclick = (e) => {{
  crtEnabled = !crtEnabled;
  e.target.textContent = crtEnabled ? "CRT: ON" : "CRT: OFF";
  const bz = document.getElementById("screen-bezel");
  if (bz) bz.classList.toggle("crt-on", crtEnabled);
}};
document.getElementById("btn-tv").onclick = (e) => {{
  tvScale = !tvScale;
  e.target.textContent = tvScale ? "TV 4:3: ON" : "TV 4:3: OFF";
  updateCanvasAspect();
}};
const cabinetStage = document.getElementById("cabinet-stage");
const fullBtn = document.getElementById("btn-full");
function syncFullBtn() {{
  const isFull = !!(document.fullscreenElement || document.webkitFullscreenElement);
  if (fullBtn) fullBtn.textContent = isFull ? "EXIT FULLSCREEN" : "FULLSCREEN";
}}
if (fullBtn && cabinetStage) {{
  fullBtn.onclick = () => {{
    const isFull = !!(document.fullscreenElement || document.webkitFullscreenElement);
    if (isFull) {{
      if (document.exitFullscreen) document.exitFullscreen();
      else if (document.webkitExitFullscreen) document.webkitExitFullscreen();
    }} else {{
      if (cabinetStage.requestFullscreen) cabinetStage.requestFullscreen();
      else if (cabinetStage.webkitRequestFullscreen) cabinetStage.webkitRequestFullscreen();
    }}
  }};
  document.addEventListener("fullscreenchange", syncFullBtn);
  document.addEventListener("webkitfullscreenchange", syncFullBtn);
}}

const baseTickRate = Math.max(15, Math.min(120, Number(RETRO_GAME.tickRate) || 60));
const defaultSpeed = Math.max(0.25, Math.min(4.0, Number(RETRO_GAME.speed) || 1.0));
const minDialSpeed = Math.min(0.5, defaultSpeed);
const maxDialSpeed = Math.max(2.0, defaultSpeed);
let gameSpeed = defaultSpeed;
const speedDial = document.getElementById("speed-dial");
const speedValue = document.getElementById("speed-value");
const speedReset = document.getElementById("speed-reset");
if (speedDial) {{
  speedDial.min = minDialSpeed.toFixed(2);
  speedDial.max = maxDialSpeed.toFixed(2);
}}
function applyGameSpeed(next) {{
  const clamped = Math.round(Math.max(minDialSpeed, Math.min(maxDialSpeed, Number(next) || defaultSpeed)) * 100) / 100;
  gameSpeed = clamped;
  if (speedDial) speedDial.value = String(clamped);
  if (speedValue) speedValue.textContent = clamped.toFixed(1) + "x";
}}
applyGameSpeed(defaultSpeed);
if (speedDial) {{
  speedDial.addEventListener("input", () => applyGameSpeed(speedDial.value));
  speedDial.addEventListener("change", () => speedDial.blur());
}}
if (speedReset) {{
  speedReset.addEventListener("click", () => {{ applyGameSpeed(defaultSpeed); speedReset.blur(); }});
}}

let lastFrameTime = null;
let tickAccumulator = 0;
function loop(now) {{
  if (lastFrameTime === null) lastFrameTime = now;
  const dt = Math.min(Math.max((now - lastFrameTime) / 1000, 0), 0.1);
  lastFrameTime = now;
  tickAccumulator += dt * baseTickRate * gameSpeed;
  let steps = 0;
  while (tickAccumulator >= 1 && steps < 5) {{
    tick();
    tickAccumulator -= 1;
    steps++;
  }}
  if (steps >= 5 && tickAccumulator > 1) tickAccumulator = 0;
  render();
  requestAnimationFrame(loop);
}}
requestAnimationFrame(loop);
document.documentElement.dataset.runeGameState = "ready";
try {{ if (window.parent && window.parent !== window) window.parent.postMessage({{ type: "rune-game-ready" }}, "*"); }} catch (_) {{}}
</script>
</body>
</html>
"##,
        safe_title = safe_title,
        game_json = game_json,
        coll_solid = COLL_SOLID,
        coll_hazard = COLL_HAZARD,
        coll_one_way = COLL_ONE_WAY,
        behav_plat = BEHAV_PLATFORMER_PLAYER,
        behav_top = BEHAV_TOPDOWN_PLAYER,
        behav_pat = BEHAV_PATROL,
        behav_bounce = BEHAV_BOUNCE,
        aot_hazard_rules = aot_hazard_rules,
        aot_stomp_rules = aot_stomp_rules,
        aot_actor_rules = aot_actor_rules,
        rpg_engine_js = crate::apps::retro::rpg::RETRO_RPG_ENGINE_JS,
        dpad_html = dpad_html,
        select_btn_label = select_btn_label,
        start_btn_label = start_btn_label,
        b_btn_html = b_btn_html,
        a_btn_label = a_btn_label,
    ))
}
