//! Phase 1 Web Preview (`retro-web`):
//! Compiles a `@App type = retro` `.rune` game into a self-contained single-file
//! HTML5 playable preview with AOT-generated JavaScript rules, live chipset
//! switching (resolution + `@Palette/<name>/<chipset>` + `@Hud/<name>/<chipset>`
//! + `@Target/<chipset>`), crisp pixelated Canvas rendering, and Web Audio API
//! 8-bit chiptune SFX.

use crate::apps::retro::assets::lay_edges;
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
        lay_edges(&project.assets.tiles, &mut nt, width_tiles);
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

/// Every `@Picture` as each console shows it, sized for the web player's screen of that console.
fn collect_web_pictures(doc: &RuneDocument, ir: &crate::apps::retro::nes_assets::NesCompiledGame, chipsets: &[Chipset]) -> Result<Json> {
    use crate::apps::retro::picture;
    let Some(rpg) = ir.rpg.as_ref() else { return Ok(json!({})) };
    let backdrops = picture::backdrop_ids(doc);
    let mut shown: std::collections::BTreeSet<&String> = backdrops.iter().collect();
    shown.extend(rpg.dialogs.values().filter_map(|d| d.art.as_ref()));
    shown.extend(rpg.cutscenes.values().flat_map(|c| c.panels.iter().map(|p| &p.art)));
    let draw = |chipset: Chipset| -> Result<Vec<(String, Json)>> {
        let b = chipset.budget();
        let (w, h) = (b.screen_width as usize, b.screen_height as usize);
        let mut out = Vec::new();
        for &id in shown.iter().filter(|id| rpg.pictures.all.contains_key(**id)) {
            let ground = backdrops.contains(id);
            // The same spaces as rpgBattleGround and the cut scenes in rpg.js
            let tall = if ground { h - if h <= 165 { 49 } else { 57 } } else { h - if w < 210 { 55 } else { 67 } };
            let keep = if ground { picture::Keep::Ground } else { picture::Keep::Middle };
            let Some(fitted) = picture::make(&rpg.pictures, id, chipset, w.div_ceil(8), tall.div_ceil(8), keep) else { continue };
            let image = |tock| -> Result<String> {
                Ok(format!("data:image/png;base64,{}", crate::util::base64::encode_standard(picture::png(&fitted.pixels(tock))?)))
            };
            let mut beats = vec![image(false)?];
            if !fitted.tock.is_empty() {
                beats.push(image(true)?);
            }
            out.push((id.clone(), json!(beats)));
        }
        Ok(out)
    };
    let drawn: Vec<Result<Vec<(String, Json)>>> = std::thread::scope(|scope| {
        let draw = &draw;
        let jobs: Vec<_> = chipsets.iter().map(|&c| scope.spawn(move || draw(c))).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| anyhow::bail!("could not draw the pictures"))).collect()
    });
    let mut out = Map::new();
    for (chipset, images) in chipsets.iter().zip(drawn) {
        for (id, beats) in images? {
            let entry = out
                .entry(id.clone())
                .or_insert_with(|| json!({ "banner": rpg.pictures.all[&id].banner, "on": {} }));
            entry["on"][chipset.id()] = beats;
        }
    }
    Ok(Json::Object(out))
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
                || last.eq_ignore_ascii_case("battle16")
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
    // Consoles with few colors show the same tiles and sprites as their ROMs.
    let few_colors = [Chipset::Gb, Chipset::Gbc, Chipset::Sms, Chipset::Gg, Chipset::Pce];
    let few_colors: Vec<Chipset> = few_colors.into_iter().filter(|c| project.supported.contains(c)).collect();
    let console_art_json = crate::apps::retro::console_art::for_web(doc, &project, &ir, &few_colors);

    let mut sorted_supported = project.supported.clone();
    sorted_supported.sort_by_key(|c| (c.release_year(), c.id()));

    let default_chipset = initial_chipset
        .filter(|c| sorted_supported.contains(c))
        .unwrap_or_else(|| sorted_supported[0]);

    let pictures_json = collect_web_pictures(doc, &ir, &sorted_supported)?;
    let palettes_json = collect_web_palettes(doc);
    let bg_tiles = decode_chr_tiles(&ir.chr_rom, 0, 256);
    let spr_tiles = decode_chr_tiles(&ir.chr_rom, 4096, 256);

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
            let pslot = ir.tile_slots[next_tid as usize] & 3;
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
            let mut spawn_cells: Vec<(usize, usize)> = Vec::new();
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
                        spawn_cells.push((tx, ty));
                    }
                }
            }
            // Fill walkable floor tiles underneath spawned actors/pickups so moving or collecting
            // never leaves a blank black tile hole in the map.
            let default_floor: Option<(u8, u8, u8)> = {
                let mut counts: BTreeMap<(u8, u8, u8), usize> = BTreeMap::new();
                for i in 0..(w * h) {
                    if nt[i] > 0 && (coll[i] & (COLL_SOLID | 0x20)) == 0 {
                        *counts.entry((nt[i], coll[i], tpal[i])).or_insert(0) += 1;
                    }
                }
                counts.into_iter().max_by_key(|&(_, c)| c).map(|(k, _)| k)
            };
            for (tx, ty) in spawn_cells {
                let cell = ty * w + tx;
                if nt[cell] != 0 {
                    continue;
                }
                let mut counts: BTreeMap<(u8, u8, u8), usize> = BTreeMap::new();
                for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = tx as i32 + dx;
                    let ny = ty as i32 + dy;
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                        let ni = ny as usize * w + nx as usize;
                        if nt[ni] > 0 && (coll[ni] & (COLL_SOLID | 0x20)) == 0 {
                            *counts.entry((nt[ni], coll[ni], tpal[ni])).or_insert(0) += 1;
                        }
                    }
                }
                let pick: Option<(u8, u8, u8)> =
                    if let Some((k, _)) = counts.into_iter().max_by_key(|&(_, c)| c) {
                        Some(k)
                    } else {
                        let mut dcounts: BTreeMap<(u8, u8, u8), usize> = BTreeMap::new();
                        for (dx, dy) in [(-1i32, -1), (1, -1), (-1, 1), (1, 1)] {
                            let nx = tx as i32 + dx;
                            let ny = ty as i32 + dy;
                            if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                                let ni = ny as usize * w + nx as usize;
                                if nt[ni] > 0 && (coll[ni] & (COLL_SOLID | 0x20)) == 0 {
                                    *dcounts.entry((nt[ni], coll[ni], tpal[ni])).or_insert(0) += 1;
                                }
                            }
                        }
                        dcounts
                            .into_iter()
                            .max_by_key(|&(_, c)| c)
                            .map(|(k, _)| k)
                            .or(default_floor)
                    };
                if let Some((tid, cf, tp)) = pick {
                    nt[cell] = tid;
                    coll[cell] = cf;
                    tpal[cell] = tp;
                }
            }
            lay_edges(&project.assets.tiles, &mut nt, w);
            for (cell, tid) in nt.iter().enumerate().filter(|(_, tid)| **tid != 0) {
                tpal[cell] = ir.tile_slots[*tid as usize] & 3;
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
    let choices = |m: &crate::apps::retro::nes_assets::NesMenu| -> Vec<Json> {
        m.items.iter().map(|(label, target)| json!({ "label": label, "target": target })).collect()
    };
    let title_items = menu.map(choices).unwrap_or_default();
    let go_items = ir.gameover_menu.and_then(|idx| ir.menus.get(idx as usize)).map(choices).unwrap_or_default();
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
        "paletteSlots": { "tiles": ir.tile_palettes, "sprites": ir.sprite_palettes },
        "consoleArt": console_art_json,
        "bgTiles": bg_tiles,
        "tileNames": tile_names_json,
        "tileOverrides": tile_overrides_json,
        "sprTiles": spr_tiles,
        "spriteOverrides": sprite_overrides_json,
        "pictures": pictures_json,
        "actors": actors_json,
        "rooms": rooms_json,
        "roomOverrides": room_overrides_json,
        "sounds": sounds_json,
        "musicTracks": tracks_json,
        "musicOverrides": music_overrides_json,
        "startIsMenu": ir.start_is_menu,
        "menu": { "title": title_text, "subtitle": subtitle_text, "intro": title_intro, "introVoice": title_intro_voice, "items": title_items, "music": title_music },
        "gameover": { "title": go_title, "subtitle": go_sub, "music": go_music, "items": go_items },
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
    let cab_footnote = cab_str("footnote").unwrap_or_else(|| {
        "This is an approximation and actual compiled ROMs will vary in quality compared to the web JS version.".to_string()
    });
    let cab_footnote_html = escape_html(&cab_footnote);
    let cab_bool = |key: &str| -> bool {
        web_cab
            .and_then(|s| s.kv.get(key))
            .map(|v| match v {
                Value::Bool(b) => *b,
                Value::String(st) => st.trim().eq_ignore_ascii_case("true"),
                _ => false,
            })
            .unwrap_or(false)
    };
    let cab_power = cab_bool("power_button");
    let cab_cart = cab_bool("cartridge");
    let cab_cart_shelf = cab_cart && cab_bool("cartridge_shelf");
    let cab_cart_unbox = cab_cart_shelf && cab_bool("cartridge_unbox");
    // Optional `@BoxArt` section for custom back-of-box write-ups & retail features!
    let box_art_sec = doc
        .sections
        .iter()
        .find(|s| s.path.first().map(String::as_str) == Some("BoxArt"));
    let box_str = |key: &str| -> String {
        box_art_sec
            .and_then(|s| s.kv.get(key))
            .and_then(Value::as_str)
            .map(|v| v.trim().trim_matches('"').to_string())
            .unwrap_or_default()
    };
    let box_features: Vec<String> = box_art_sec
        .and_then(|s| s.series.get("features"))
        .map(|vals| {
            vals.iter()
                .filter_map(|v| json_value(v).as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let cab_box_art_json = json!({
        "tagline": box_str("tagline"),
        "blurb": box_str("blurb"),
        "players": box_str("players"),
        "rating": box_str("rating"),
        "features": box_features,
    });
    let cab_cart_glitch_pct: u8 = web_cab
        .and_then(|s| s.kv.get("cartridge_glitch"))
        .map(|v| match v {
            Value::Bool(true) => 35,
            Value::Bool(false) => 0,
            Value::Number(n) if n.is_finite() => n.clamp(0.0, 100.0).round() as u8,
            Value::String(st) => {
                let s = st.trim().trim_end_matches('%');
                if s.eq_ignore_ascii_case("true") {
                    35
                } else {
                    s.parse::<f64>()
                        .map(|n| n.clamp(0.0, 100.0).round() as u8)
                        .unwrap_or(0)
                }
            }
            _ => 0,
        })
        .unwrap_or(0);
    let side_tabs_title = if cab_cart_shelf { "Cartridges" } else { "Systems" };
    let side_tabs_hint = if cab_cart_unbox {
        r#"<div class="side-tabs-hint">📦 Click box to unbox • Drag cart</div>"#
    } else if cab_cart_shelf {
        r#"<div class="side-tabs-hint">✋ Drag cart into slot</div>"#
    } else {
        ""
    };
    let trash_bin_html = if cab_cart_unbox {
        r#"<aside class="box-trash-bin" id="box-trash-bin" aria-label="Empty cartridge boxes">
    <div class="trash-bin-lid">🗑️ BOX BIN</div>
    <div class="trash-bin-hint">Click box to rebox</div>
    <div class="trash-bin-list" id="trash-bin-list"></div>
  </aside>"#
    } else {
        ""
    };
    let workspace_cls = if cab_cart_unbox { " has-trash-bin" } else { "" };
    let load_cab_art = |key: &str| -> String {
        cab_str(key)
            .and_then(|rel| {
                let base_dir = web_cab
                    .and_then(|s| s.source_file.as_deref())
                    .and_then(|p| std::path::Path::new(p).parent())
                    .unwrap_or_else(|| std::path::Path::new("."));
                let full = base_dir.join(&rel);
                let bytes = std::fs::read(&full).or_else(|_| std::fs::read(&rel)).ok()?;
                let mime = match full
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .as_deref()
                {
                    Some("svg") => "image/svg+xml",
                    Some("jpg") | Some("jpeg") => "image/jpeg",
                    Some("webp") => "image/webp",
                    _ => "image/png",
                };
                Some(format!(
                    "data:{mime};base64,{}",
                    crate::util::base64::encode_standard(&bytes)
                ))
            })
            .unwrap_or_default()
    };
    let cab_cart_art_uri = load_cab_art("cartridge_art");
    let cab_cart_art_wide_uri = load_cab_art("cartridge_art_wide");
    let cab_side_art_shared = load_cab_art("side_art");
    let cab_side_left_uri = {
        let l = load_cab_art("side_art_left");
        if l.is_empty() { cab_side_art_shared.clone() } else { l }
    };
    let cab_side_right_uri = {
        let r = load_cab_art("side_art_right");
        if r.is_empty() { cab_side_art_shared } else { r }
    };
    let (side_art_html, stage_fs_wings_html) = if !cab_side_left_uri.is_empty() || !cab_side_right_uri.is_empty() {
        let left_wing = if !cab_side_left_uri.is_empty() {
            format!(r#"<div class="cab-side-wing cab-side-left" aria-hidden="true"><img src="{cab_side_left_uri}" alt="" /></div>"#)
        } else {
            String::new()
        };
        let right_wing = if !cab_side_right_uri.is_empty() {
            format!(r#"<div class="cab-side-wing cab-side-right" aria-hidden="true"><img src="{cab_side_right_uri}" alt="" /></div>"#)
        } else {
            String::new()
        };
        (
            format!(r#"<div class="cab-side-art-backdrop" aria-hidden="true">{left_wing}{right_wing}</div>"#),
            format!(r#"<div class="stage-fs-wings" aria-hidden="true">{left_wing}{right_wing}</div>"#),
        )
    } else {
        (String::new(), String::new())
    };
    let power_btn_html = if cab_power {
        r#"<span class="hw-deck-ctrls"><button class="pwr-switch" id="btn-power" type="button" title="Toggle console power"><span class="pwr-track"><span class="pwr-knob"></span></span><span class="hw-lbl" id="pwr-text">POWER</span></button><button class="hw-reset-btn" id="btn-hw-reset" type="button" title="Reset console"><span class="rst-cap"></span><span class="hw-lbl">RESET</span></button></span>"#
    } else {
        ""
    };
    let util_reset_html = if cab_power {
        ""
    } else {
        r#"<button class="pad-btn util-btn" id="btn-reset">RESET</button>"#
    };
    let cart_bay_html = if cab_cart {
        let shell_art_uri = if !cab_cart_art_wide_uri.is_empty() {
            &cab_cart_art_wide_uri
        } else {
            &cab_cart_art_uri
        };
        let art_img = if !shell_art_uri.is_empty() {
            format!(r#"<img class="cart-label-img" src="{shell_art_uri}" alt="Cartridge Label" />"#)
        } else {
            format!(r#"<div class="cart-label-fallback">{safe_title}</div>"#)
        };
        format!(
            r#"<div class="cart-bay" id="cart-bay">
      <div class="cart-slot" id="cart-slot">
        <div class="cart-shell" id="cart-shell" title="Click to insert or eject cartridge">
          <div class="cart-grip"></div>
          <div class="cart-label">{art_img}</div>
        </div>
        <div class="cart-bay-info">
          <span class="cart-media-name" id="cart-media-name">GAME PAK</span>
          <button class="pad-btn util-btn cart-action-btn" id="btn-cart" type="button">⬇ INSERT CARTRIDGE</button>
        </div>
      </div>
    </div>"#
        )
    } else {
        String::new()
    };
    let is_4way = cab_str("dpad")
        .map(|d| d.eq_ignore_ascii_case("4way"))
        .unwrap_or_else(|| {
            project
                .actors
                .values()
                .any(|a| a.behavior == "topdown_player")
        });
    let dpad_cls = if is_4way { " is-4way" } else { "" };
    let dpad_html = if is_4way {
        r#"<button class="pad-btn dpad-btn dpad-up" data-btn="up" aria-label="Up">▲</button>
        <button class="pad-btn dpad-btn dpad-left" data-btn="left" aria-label="Left">◀</button>
        <span class="dpad-center" aria-hidden="true"></span>
        <button class="pad-btn dpad-btn dpad-right" data-btn="right" aria-label="Right">▶</button>
        <button class="pad-btn dpad-btn dpad-down" data-btn="down" aria-label="Down">▼</button>"#
    } else {
        r#"<button class="pad-btn dpad-btn dpad-left" data-btn="left" aria-label="Left">◀</button>
        <button class="pad-btn dpad-btn dpad-right" data-btn="right" aria-label="Right">▶</button>"#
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
{cabinet_css}
</style>
</head>
<body>
{side_art_html}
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
      <button class="era-btn settings-gear-btn" id="btn-settings" title="Cabinet Settings, Keys &amp; Gamepad" aria-label="Settings">⚙</button>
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
<div class="workspace{workspace_cls}">
  {trash_bin_html}
  <div class="stage" id="cabinet-stage">
    {stage_fs_wings_html}
    <div class="mobile-lock-bar" id="mobile-lock-bar">
      <button class="pad-btn util-btn" id="btn-mobile-unlock" type="button">🔓 UNLOCK</button>
      <label class="mobile-hotswap-chk" title="Keep live game state when switching carts">
        <input type="checkbox" id="chk-mobile-hotswap" checked />
        <span>⚡ HOT SWAP</span>
      </label>
      <div class="mobile-quick-cart" id="mobile-quick-cart"></div>
    </div>
    <div class="shell-bar">
      <span class="shell-left"><i class="power-led" id="power-led"></i><span id="shell-label">POWER</span>{power_btn_html}</span>
      <button class="pad-btn util-btn mobile-lock-btn" id="btn-mobile-lock" type="button" title="This is full screen mode for playing on your mobile">🔒 LOCK</button>
      <span class="shell-vents" aria-hidden="true"></span>
    </div>
    {cart_bay_html}
    <div class="screen-bezel crt-on" id="screen-bezel">
      <canvas id="screen" width="256" height="240"></canvas>
      <div class="hotswap-overlay" id="hotswap-overlay" aria-live="polite" aria-hidden="true">
        <div class="hotswap-card">
          <div class="hotswap-badge">⚡ HOT SWAPPING CART</div>
          <div class="hotswap-route" id="hotswap-route"></div>
          <div class="hotswap-sub" id="hotswap-sub">Keeping game state • Switching PPU &amp; audio...</div>
        </div>
      </div>
    </div>
    <div class="controls">
      <div class="ctrl-group ctrl-dpad{dpad_cls}" id="ctrl-dpad">
        {dpad_html}
      </div>
      <div class="ctrl-group ctrl-mid">
        <button class="pad-btn pill-mid" data-btn="select">{select_btn_label}</button>
        <button class="pad-btn pill-mid" data-btn="start">{start_btn_label}</button>
      </div>
      <div class="ctrl-group ctrl-ab">
        {b_btn_html}
        <button class="pad-btn" data-btn="a">{a_btn_label}</button>
      </div>
      <div class="ctrl-group ctrl-util">
        <div class="speed-dial-wrap" title="Adjust game speed (click SPEED to reset)">
          <button class="speed-dial-label" id="speed-reset" type="button">SPEED</button>
          <input class="speed-dial" id="speed-dial" type="range" min="0.5" max="2.0" step="0.1" value="1.0" aria-label="Game speed" />
          <span class="speed-dial-val" id="speed-value">1.0x</span>
        </div>
        {util_reset_html}
        <button class="pad-btn util-btn" id="btn-mute">SFX: ON</button>
        <button class="pad-btn util-btn" id="btn-crt" title="Toggle CRT scanlines, phosphor grille & glass vignette">CRT: ON</button>
        <button class="pad-btn util-btn" id="btn-tv" title="Toggle classic 4:3 CRT TV aspect ratio vs raw 1:1 pixels">TV 4:3: ON</button>
        <button class="pad-btn util-btn" id="btn-full" title="Toggle 4:3 TV cabinet fullscreen">FULLSCREEN</button>
      </div>
    </div>
  </div>
  <aside class="side-tabs{side_tabs_cls}" id="side-tabs" aria-label="{side_tabs_title}">
    <div class="side-tabs-title">{side_tabs_title}</div>
    {side_tabs_hint}
  </aside>
</div>
<div class="drag-hand-ghost" id="drag-hand-ghost" aria-hidden="true"></div>
<div class="meta" id="meta"></div>
<details class="keybinds-drawer" id="keybinds-drawer">
  <summary class="keybinds-summary">
    <span class="kb-title">⌨ KEY BINDINGS</span>
    <span class="kb-quick" id="kb-quick-preview"></span>
    <span class="kb-chevron">▼</span>
  </summary>
  <div class="keybinds-body" id="keybinds-body"></div>
</details>
<section class="era-card" id="era-card" aria-live="polite"></section>
<p class="cabinet-footnote" id="cabinet-footnote">{cab_footnote_html}</p>
<div class="settings-backdrop" id="settings-modal" aria-hidden="true">
  <div class="settings-dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title">
    <div class="settings-head">
      <span id="settings-title">⚙ CABINET SETTINGS</span>
      <button type="button" class="era-btn" id="btn-settings-close">✕ CLOSE</button>
    </div>
    <div class="settings-body" id="settings-body"></div>
  </div>
</div>
<script>
const RETRO_GAME = {game_json};
const COLL_SOLID = {coll_solid};
const COLL_HAZARD = {coll_hazard};
const COLL_ONE_WAY = {coll_one_way};
const BEHAV_PLATFORMER = {behav_plat};
const BEHAV_TOPDOWN = {behav_top};
const BEHAV_PATROL = {behav_pat};
const BEHAV_BOUNCE = {behav_bounce};
const CAB_HAS_POWER = {cab_power_js};
const CAB_HAS_CART = {cab_cart_js};
const CAB_CART_SHELF = {cab_cart_shelf_js};
const CAB_CART_UNBOX = {cab_cart_unbox_js};
const CAB_CART_GLITCH_PCT = {cab_cart_glitch_pct};
const CAB_CART_ART = {cab_cart_art_js};
const CAB_CART_ART_WIDE = {cab_cart_art_wide_js};
const CAB_BOX_ART = {cab_box_art_js};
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
</script>
<script>
{rpg_engine_js}
</script>
<script>
{gamepad_js}
</script>
<script>
{preview_js}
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
        rpg_engine_js = if project.rpg.is_some() {
            crate::util::runtime_assets::rune_retro_rpg()
        } else {
            "const rpg={active:false};"
        },
        dpad_html = dpad_html,
        dpad_cls = dpad_cls,
        select_btn_label = select_btn_label,
        start_btn_label = start_btn_label,
        b_btn_html = b_btn_html,
        a_btn_label = a_btn_label,
        power_btn_html = power_btn_html,
        util_reset_html = util_reset_html,
        cart_bay_html = cart_bay_html,
        cab_power_js = if cab_power { "true" } else { "false" },
        cab_cart_js = if cab_cart { "true" } else { "false" },
        cab_cart_shelf_js = if cab_cart_shelf { "true" } else { "false" },
        cab_cart_unbox_js = if cab_cart_unbox { "true" } else { "false" },
        cab_cart_glitch_pct = cab_cart_glitch_pct,
        cab_cart_art_js = serde_json::to_string(&cab_cart_art_uri)?,
        cab_cart_art_wide_js = serde_json::to_string(&cab_cart_art_wide_uri)?,
        cab_box_art_js = serde_json::to_string(&cab_box_art_json)?,
        side_art_html = side_art_html,
        stage_fs_wings_html = stage_fs_wings_html,
        trash_bin_html = trash_bin_html,
        workspace_cls = workspace_cls,
        side_tabs_cls = if cab_cart_shelf { " cart-shelf" } else { "" },
        side_tabs_title = side_tabs_title,
        side_tabs_hint = side_tabs_hint,
        cabinet_css = crate::util::runtime_assets::rune_retro_cabinet_css(),
        cab_footnote_html = cab_footnote_html,
        gamepad_js = crate::util::runtime_assets::rune_retro_gamepad(),
        preview_js = crate::util::runtime_assets::rune_retro_preview(),
    ))
}
