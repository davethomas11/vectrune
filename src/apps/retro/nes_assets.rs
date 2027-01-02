//! Phase 2: NES asset compiler — NTSC 2C02 palette quantization, 2bpp planar
//! CHR-ROM encoding (with embedded `font8x8` ASCII glyphs), nametable +
//! attribute + collision compilation, and declarative actor/rule/HUD/menu/SFX IR.

use crate::apps::retro::parse_and_validate;
use crate::rune_ast::{RuneDocument, Section, SourceStatement, Value};
use anyhow::{ensure, Context, Result};
use font8x8::{UnicodeFonts, BASIC_FONTS};
use serde_json::{json, Value as Json};
use std::collections::HashMap;

/// Standard NTSC 2C02 NES master palette (64 RGB entries).
/// Index 0x0D is intentionally skipped during quantization because it outputs
/// an out-of-spec blacker-than-black voltage on real hardware.
pub const NES_MASTER_PALETTE: [u32; 64] = [
    0x626262, 0x001C95, 0x1904AC, 0x42009D, 0x61006B, 0x6E0025, 0x650500, 0x491E00,
    0x223700, 0x004900, 0x004F00, 0x004816, 0x00355E, 0x000000, 0x000000, 0x000000,
    0xABABAB, 0x0C4EDB, 0x3D2EFF, 0x7115F3, 0x9B0BB9, 0xB01262, 0xA92704, 0x894600,
    0x576600, 0x237F00, 0x008900, 0x008332, 0x006D90, 0x000000, 0x000000, 0x000000,
    0xFFFFFF, 0x57A5FF, 0x8287FF, 0xB46DFF, 0xDF60FF, 0xF863C6, 0xF8746D, 0xDE9020,
    0xB3AE00, 0x81C800, 0x56D522, 0x3DD36F, 0x3EC1C8, 0x4E4E4E, 0x000000, 0x000000,
    0xFFFFFF, 0xBEE0FF, 0xCDD4FF, 0xE0CAFF, 0xF1C4FF, 0xFCC4EF, 0xFDCACE, 0xF5D4AF,
    0xE6DF9C, 0xD3E99A, 0xC2EFA8, 0xB7EFC4, 0xB6EAE5, 0xB8B8B8, 0x000000, 0x000000,
];

/// Collision bitflags stored in the 32x30 room collision map.
pub const COLL_EMPTY: u8 = 0x00;
pub const COLL_SOLID: u8 = 0x01;
pub const COLL_HAZARD: u8 = 0x02;
pub const COLL_ONE_WAY: u8 = 0x04;
pub const COLL_LADDER: u8 = 0x08;
/// Random battles come faster here (`encounter = true`).
pub const COLL_ENCOUNTER: u8 = 0x10;
/// Tiles that must not be copied under a spawned actor: a coin above a bridge is not a bridge.
const NOT_FLOOR: u8 = COLL_SOLID | COLL_HAZARD | COLL_ONE_WAY | COLL_LADDER;

/// Actor behavior IDs matching the NES C runtime.
pub const BEHAV_CUSTOM: u8 = 0;
pub const BEHAV_PLATFORMER_PLAYER: u8 = 1;
pub const BEHAV_TOPDOWN_PLAYER: u8 = 2;
pub const BEHAV_COLLECTIBLE: u8 = 3;
pub const BEHAV_PATROL: u8 = 4;
pub const BEHAV_BOUNCE: u8 = 5;

#[derive(Debug, Clone)]
pub struct NesActorDef {
    pub name: String,
    pub sprite_name: String,
    pub sprite_tile: u8,
    pub is_16x16: bool,
    pub anim_tiles: [u8; 4],
    pub anim_frame_names: Vec<String>,
    pub anim_len: u8,
    pub palette_slot: u8,
    pub behavior: u8,
    pub hitbox_w: u8,
    pub hitbox_h: u8,
    pub speed: u8,
    pub gravity: u8,
    pub gravity_interval: u8,
    pub max_fall: u8,
    pub jump: u8,
    pub coyote_ticks: u8,
    pub jump_buffer: u8,
    pub hp: u8,
    pub invuln_ticks: u8,
    pub jump_sfx: i8,
    pub max_instances: u8,
}

#[derive(Debug, Clone)]
pub struct NesSpawn {
    pub actor_index: u8,
    pub x: u8,
    pub y: u8,
}

#[derive(Debug, Clone)]
pub struct NesRoomData {
    pub name: String,
    pub nametable: [u8; 960],
    pub attributes: [u8; 64],
    pub collision: [u8; 960],
    pub spawns: Vec<NesSpawn>,
    pub full_w: u8,
    pub full_h: u8,
    pub full_tiles: Vec<u8>,
    pub full_spawns: Vec<(u8, u8, u8)>,
    pub offset_x: u8,
    pub offset_y: u8,
    pub hud_index: i8,
    pub music_index: i8,
}

#[derive(Debug, Clone)]
pub enum NesRuleAction {
    AddScore(u16),
    DamagePlayer(u8),
    HealPlayer(u8),
    PlaySfx(u8),
    DestroyOther,
    BouncePlayer,
    Respawn,
    GotoRoom(u8),
    NextLevel,
}

#[derive(Debug, Clone)]
pub struct NesRule {
    pub subject_actor: u8,
    /// true = touches hazard tile; false = interacts with another actor (`target_id`)
    pub target_is_hazard: bool,
    /// true = `when <actor> stomps <actor>:`; false = `touches`
    pub is_stomp: bool,
    pub target_id: u8,
    pub actions: Vec<NesRuleAction>,
}

#[derive(Debug, Clone)]
pub struct NesHud {
    pub name: String,
    pub position_top: bool,
    pub left: String,
    pub center: String,
    pub right: String,
}

#[derive(Debug, Clone)]
pub struct NesMenu {
    pub name: String,
    pub title: String,
    pub subtitle: String,
    pub intro: String,
    pub intro_voice: String,
    pub items: Vec<(String, String)>,
    pub target_room: u8,
    pub music_index: i8,
}

#[derive(Debug, Clone)]
pub struct NesSound {
    pub name: String,
    /// 0 = Pulse 1, 1 = Triangle, 2 = Noise
    pub channel: u8,
    pub timer: u16,
    pub duration_frames: u8,
}

#[derive(Debug, Clone)]
pub struct NesMusicNote {
    /// NES 2A03 11-bit timer period (0 = rest).
    pub timer: u16,
    /// Frequency in Hz for Web Audio preview (0 = rest).
    pub freq_hz: u16,
    /// Duration in frames (at 60Hz).
    pub frames: u8,
}

#[derive(Debug, Clone)]
pub struct NesMusicTrack {
    pub name: String,
    pub loop_track: bool,
    pub lead: Vec<NesMusicNote>,
    pub bass: Vec<NesMusicNote>,
    pub harmony: Vec<NesMusicNote>,
    pub drums: Vec<NesMusicNote>,
}

#[derive(Debug, Clone)]
pub struct NesCompiledGame {
    pub name: String,
    pub chr_rom: [u8; 8192],
    pub tile_flags: [u8; 256],
    /// Palette slot (0..=3) of each BG tile.
    pub tile_slots: [u8; 256],
    pub bg_palettes: [u8; 16],
    pub spr_palettes: [u8; 16],
    /// Names of the palettes in the slots, first four of each.
    pub tile_palettes: Vec<String>,
    pub sprite_palettes: Vec<String>,
    pub actors: Vec<NesActorDef>,
    pub rooms: Vec<NesRoomData>,
    pub rules: Vec<NesRule>,
    pub huds: Vec<NesHud>,
    pub menus: Vec<NesMenu>,
    pub sounds: Vec<NesSound>,
    pub music: Vec<NesMusicTrack>,
    pub music_overrides: std::collections::BTreeMap<String, NesMusicTrack>,
    pub start_is_menu: bool,
    pub start_index: u8,
    pub gameover_menu: Option<u8>,
    pub victory_menu: Option<u8>,
    pub sprite_tile_map: std::collections::BTreeMap<String, (u8, u8)>,
    pub sprite_16x16_map: std::collections::BTreeSet<String>,
    pub rpg: Option<crate::apps::retro::rpg::RetroRpgData>,
    pub looks: crate::apps::retro::look::Looks,
    pub screens: crate::apps::retro::screen::Screens,
}

impl NesCompiledGame {
    /// How wrong each of the first 128 tiles looks in each background palette, 0 to 63 by slot,
    /// so four of them fit in a byte.
    pub fn tile_clash(&self) -> Vec<[u8; 4]> {
        let color = |slot: usize, v: usize| {
            let c = NES_MASTER_PALETTE[(self.bg_palettes[slot * 4 + v] & 0x3F) as usize];
            [16, 8, 0].map(|s| (c >> s & 255) as i32)
        };
        (0..128)
            .map(|t| {
                let chr = &self.chr_rom[t * 16..(t + 1) * 16];
                let own = (self.tile_slots[t] & 3) as usize;
                std::array::from_fn(|slot| {
                    let off = |i: usize| {
                        let bit = 7 - i % 8;
                        let v = (chr[i / 8] >> bit & 1) as usize | ((chr[i / 8 + 8] >> bit & 1) as usize) << 1;
                        let (a, b) = (color(own, v), color(slot, v));
                        (0..3).map(|k| (a[k] - b[k]).pow(2)).sum::<i32>()
                    };
                    let total: i32 = (0..64).map(off).sum();
                    (total / 64 / 512).min(63) as u8
                })
            })
            .collect()
    }

    /// Palette slot of each sprite tile, for backends that show all four slots at once.
    pub fn sprite_slots(&self) -> [u8; 256] {
        let mut slots = [0u8; 256];
        for (name, &(tile, slot)) in &self.sprite_tile_map {
            let n = if self.sprite_16x16_map.contains(name) { 4 } else { 1 };
            for t in tile as usize..(tile as usize + n).min(256) {
                slots[t] = slot & 3;
            }
        }
        slots
    }
}

/// Decode a 2bpp tile for a 16-color console: the four 3-color slots share one palette as
/// colors 1..=12, in the order [`slotted_palette`] returns them. Color 0 stays transparent.
pub fn slotted_pixels(tile_2bpp: &[u8], slot: u8) -> [u8; 64] {
    let mut pixels = [0u8; 64];
    for (i, px) in pixels.iter_mut().enumerate() {
        let (row, bit) = (i / 8, 7 - i % 8);
        let v = (tile_2bpp[row] >> bit & 1) | (tile_2bpp[row + 8] >> bit & 1) << 1;
        *px = if v == 0 { 0 } else { (slot & 3) * 3 + v };
    }
    pixels
}

/// NES colors for [`slotted_pixels`]: the backdrop, then three per slot.
pub fn slotted_palette(pals: &[u8; 16]) -> [u8; 13] {
    let mut out = [pals[0]; 13];
    for slot in 0..4 {
        out[slot * 3 + 1..slot * 3 + 4].copy_from_slice(&pals[slot * 4 + 1..slot * 4 + 4]);
    }
    out
}

/// Quantize a 24-bit `#RRGGBB` color to the nearest safe NTSC NES 2C02 palette byte.
pub fn rgb_to_nes_color(rgb: u32) -> u8 {
    let r = ((rgb >> 16) & 0xFF) as i32;
    let g = ((rgb >> 8) & 0xFF) as i32;
    let b = (rgb & 0xFF) as i32;

    if r < 18 && g < 18 && b < 18 {
        return 0x0F; // Safe canonical NES black
    }

    let mut best_idx = 0x0Fu8;
    let mut best_dist = i32::MAX;
    for (idx, &entry) in NES_MASTER_PALETTE.iter().enumerate() {
        // Skip forbidden 0x0D and duplicate black slots (keep 0x0F).
        if matches!(idx, 0x0D | 0x0E | 0x1D | 0x1E | 0x1F | 0x2E | 0x2F | 0x3E | 0x3F) {
            continue;
        }
        let er = ((entry >> 16) & 0xFF) as i32;
        let eg = ((entry >> 8) & 0xFF) as i32;
        let eb = (entry & 0xFF) as i32;
        let dr = r - er;
        let dg = g - eg;
        let db = b - eb;
        let dist = dr * dr + dg * dg + db * db;
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx as u8;
        }
    }
    best_idx
}

/// Encode 64 2-bit pixel indices (row-major 8x8, values `0..=3`) into a 16-byte NES CHR tile.
pub fn encode_nes_tile_2bpp(pixels_8x8: &[u8]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for y in 0..8 {
        let mut plane0 = 0u8;
        let mut plane1 = 0u8;
        for x in 0..8 {
            let v = pixels_8x8.get(y * 8 + x).copied().unwrap_or(0) & 0x03;
            let bit = 7 - x;
            if (v & 1) != 0 {
                plane0 |= 1 << bit;
            }
            if (v & 2) != 0 {
                plane1 |= 1 << bit;
            }
        }
        out[y] = plane0;
        out[8 + y] = plane1;
    }
    out
}

fn encode_font_glyph(ch: char) -> [u8; 16] {
    let rows = BASIC_FONTS.get(ch).unwrap_or([0u8; 8]);
    let mut pixels = [0u8; 64];
    for (y, &byte) in rows.iter().enumerate() {
        for x in 0..8 {
            // font8x8 stores LSB = leftmost pixel.
            if (byte & (1 << x)) != 0 {
                pixels[y * 8 + x] = 3; // Brightest palette color
            }
        }
    }
    encode_nes_tile_2bpp(&pixels)
}

fn json_value(value: &Value) -> Json {
    match value {
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!(s)),
        _ => value.to_json(),
    }
}

fn section_str<'a>(section: &'a Section, key: &str) -> Option<&'a str> {
    section.kv.get(key).and_then(Value::as_str)
}

fn section_u8(section: &Section, key: &str, default: u8) -> u8 {
    match section.kv.get(key) {
        Some(Value::Number(n)) if *n >= 0.0 => (*n as u64).min(255) as u8,
        Some(Value::String(s)) => s.trim().parse::<u8>().unwrap_or(default),
        _ => default,
    }
}

fn behavior_to_id(name: &str) -> u8 {
    match name {
        "platformer_player" => BEHAV_PLATFORMER_PLAYER,
        "topdown_player" => BEHAV_TOPDOWN_PLAYER,
        "collectible" => BEHAV_COLLECTIBLE,
        "patrol" => BEHAV_PATROL,
        "bounce" => BEHAV_BOUNCE,
        _ => BEHAV_CUSTOM,
    }
}

/// Convert a musical note name (e.g. `E4`, `F#5`, `C2`, `-`) into `(freq_hz, nes_2a03_timer)`.
pub fn note_name_to_freq_and_nes_timer(note: &str, is_triangle: bool) -> (u16, u16) {
    let trimmed = note.trim();
    if trimmed.is_empty() || trimmed == "-" || trimmed.eq_ignore_ascii_case("rest") {
        return (0, 0);
    }
    let bytes = trimmed.as_bytes();
    let base_semi: i32 = match bytes[0].to_ascii_uppercase() {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return (0, 0),
    };
    let mut idx = 1;
    let mut accidental = 0i32;
    if idx < bytes.len() && bytes[idx] == b'#' {
        accidental = 1;
        idx += 1;
    } else if idx < bytes.len() && bytes[idx] == b'b' {
        accidental = -1;
        idx += 1;
    }
    let octave: i32 = trimmed[idx..].parse().unwrap_or(4);
    let midi = (octave + 1) * 12 + base_semi + accidental;
    let freq = 440.0_f64 * 2.0_f64.powf((midi - 69) as f64 / 12.0);
    if freq < 30.0 {
        return (0, 0);
    }
    // NTSC 2A03 CPU clock = 1,789,773 Hz. Pulse divisor = 16, Triangle divisor = 32.
    let div = if is_triangle { 32.0 } else { 16.0 };
    let timer = ((1_789_773.0 / (div * freq)) - 1.0).round().clamp(8.0, 2047.0) as u16;
    (freq.round() as u16, timer)
}

fn snapped_whole_frames(tempo_bpm: f64) -> f64 {
    // Snap bar length to an exact multiple of 8 frames so whole, half, quarter,
    // and eighth notes divide cleanly with zero cumulative rounding drift.
    let eighth = (14400.0 / tempo_bpm.clamp(60.0, 240.0) / 8.0).round().max(4.0);
    eighth * 8.0
}

fn parse_music_channel(
    rows: Option<&Vec<Value>>,
    tempo_bpm: f64,
    is_triangle: bool,
) -> Vec<NesMusicNote> {
    let Some(rows) = rows else {
        return Vec::new();
    };
    let whole_frames = snapped_whole_frames(tempo_bpm);
    let mut out = Vec::new();
    for val in rows {
        let line = val.as_str().unwrap_or("");
        for token in line.split_whitespace() {
            if token == "|" {
                continue;
            }
            let (note_part, dur_part) = token.split_once(':').unwrap_or((token, "8"));
            let denom: f64 = dur_part.parse::<f64>().unwrap_or(8.0).clamp(1.0, 32.0);
            let frames = (whole_frames / denom).round().clamp(4.0, 120.0) as u8;
            let (freq_hz, timer) = note_name_to_freq_and_nes_timer(note_part, is_triangle);
            out.push(NesMusicNote {
                timer,
                freq_hz,
                frames,
            });
            if out.len() >= 128 {
                return out;
            }
        }
    }
    out
}

fn parse_drum_channel(rows: Option<&Vec<Value>>, tempo_bpm: f64) -> Vec<NesMusicNote> {
    let Some(rows) = rows else {
        return Vec::new();
    };
    let whole_frames = snapped_whole_frames(tempo_bpm);
    let mut out = Vec::new();
    for val in rows {
        let line = val.as_str().unwrap_or("");
        for token in line.split_whitespace() {
            if token == "|" {
                continue;
            }
            let (hit_part, dur_part) = token.split_once(':').unwrap_or((token, "8"));
            let denom: f64 = dur_part.parse::<f64>().unwrap_or(8.0).clamp(1.0, 32.0);
            let frames = (whole_frames / denom).round().clamp(4.0, 120.0) as u8;
            let (freq_hz, timer) = match hit_part.trim().to_ascii_uppercase().as_str() {
                "K" | "BD" | "KICK" => (90, 1),
                "S" | "SD" | "SNARE" => (240, 2),
                "H" | "HH" | "HAT" => (800, 3),
                _ => (0, 0),
            };
            out.push(NesMusicNote {
                timer,
                freq_hz,
                frames,
            });
            if out.len() >= 128 {
                return out;
            }
        }
    }
    out
}

fn parse_palette_entries(doc: &RuneDocument) -> Result<HashMap<String, Vec<u8>>> {
    let mut out = HashMap::new();
    let for_nes = |s: &Section| s.path.get(2).is_some_and(|c| c.eq_ignore_ascii_case("nes"));
    // `@Palette/<name>/nes` comes last, in place of the plain one.
    let (plain, own): (Vec<&Section>, Vec<&Section>) = doc
        .sections
        .iter()
        .filter(|s| s.path.first().map(String::as_str) == Some("Palette") && (s.path.len() == 2 || for_nes(s)))
        .partition(|s| s.path.len() == 2);
    for section in plain.into_iter().chain(own) {
        let name = section.path[1].clone();
        let colors_obj = section
            .kv
            .get("colors")
            .map(json_value)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        let mut rgb_entries: Vec<(u32, u8)> = Vec::new();
        for hex in colors_obj.values().filter_map(Json::as_str) {
            if hex == "transparent" {
                continue;
            }
            if hex.len() == 7 && hex.starts_with('#') {
                if let Ok(rgb) = u32::from_str_radix(&hex[1..], 16) {
                    rgb_entries.push((rgb, rgb_to_nes_color(rgb)));
                }
            }
        }
        // Sort darkest -> brightest so index 3 is always the brightest highlight (also legible for font).
        rgb_entries.sort_by_key(|(rgb, _)| {
            let r = (rgb >> 16) & 0xFF;
            let g = (rgb >> 8) & 0xFF;
            let b = rgb & 0xFF;
            r * 299 + g * 587 + b * 114
        });
        let nes_colors: Vec<u8> = rgb_entries.into_iter().map(|(_, nes)| nes).collect();
        out.insert(name, nes_colors);
    }
    Ok(out)
}

/// Compile a validated `@App type = retro` document into the shared retro tile/room/actor/rule IR
/// (2bpp CHR-ROM, palettes, rooms, actors, rules, HUDs, menus, and sound effects).
pub fn compile_nes_game(doc: &RuneDocument) -> Result<NesCompiledGame> {
    let project = parse_and_validate(doc)?;

    // 1. Build 16-byte BG and Sprite palettes (4 slots x 4 bytes, universal backdrop = 0x0F).
    let raw_palettes = parse_palette_entries(doc)?;
    let mut bg_palettes = [0x0Fu8; 16];
    let mut spr_palettes = [0x0Fu8; 16];
    // Slot 0 default (also used for HUD/Menu font): black, dark gray, light gray, white.
    bg_palettes[1] = 0x00;
    bg_palettes[2] = 0x10;
    bg_palettes[3] = 0x30;

    // Up to four palettes serve tiles and sprites alike. With more, each side gets its own four.
    let tile_palettes: std::collections::BTreeSet<&str> = project.assets.tiles.values().map(|t| t.palette.as_str()).collect();
    let sprite_palettes: std::collections::BTreeSet<&str> = doc
        .sections
        .iter()
        .filter(|s| s.path.first().map(String::as_str) == Some("Sprite"))
        .filter(|s| project.assets.sprites.contains_key(&s.path[1..].join("/")))
        .filter_map(|s| section_str(s, "palette"))
        .collect();
    let all: Vec<&str> = project.assets.palettes.keys().map(String::as_str).collect();
    let (tile_side, sprite_side): (Vec<&str>, Vec<&str>) = if all.len() > 4 {
        (tile_palettes.into_iter().collect(), sprite_palettes.into_iter().collect())
    } else {
        (all.clone(), all)
    };
    let fill = |names: &[&str], palettes: &mut [u8; 16]| -> HashMap<String, u8> {
        let mut slots = HashMap::new();
        for (idx, name) in names.iter().enumerate() {
            let slot = idx.min(3);
            slots.insert(name.to_string(), slot as u8);
            if let Some(colors) = raw_palettes.get(*name) {
                palettes[slot * 4] = 0x0F;
                for (i, &color) in colors.iter().take(3).enumerate() {
                    palettes[slot * 4 + 1 + i] = color;
                }
            }
        }
        slots
    };
    let palette_slots = fill(&tile_side, &mut bg_palettes);
    let sprite_slots = fill(&sprite_side, &mut spr_palettes);
    // The HUD and menu font uses slot 0 color 3, which must show on black.
    if bg_palettes[3] == 0x0F || tile_side.first().and_then(|n| raw_palettes.get(*n)).is_some_and(|c| c.len() < 3) {
        bg_palettes[3] = 0x30;
    }

    // 2. Build 8KB CHR-ROM: Pattern Table 0 (BG + ASCII font 0x20..=0x5F), Pattern Table 1 (Sprites).
    let mut chr_rom = [0u8; 8192];

    // Embed ASCII printable uppercase/digits/punctuation (`0x20..=0x5F`) into BG tiles 0x20..=0x5F.
    for code in 0x20u8..=0x5Fu8 {
        let tile = encode_font_glyph(code as char);
        let offset = (code as usize) * 16;
        chr_rom[offset..offset + 16].copy_from_slice(&tile);
    }

    // Encode `@Tile/<name>` into BG tiles starting at index 1 (avoiding 0x20..=0x5F font range).
    let mut tile_ids: HashMap<String, u8> = HashMap::new();
    let mut tile_flags: HashMap<String, u8> = HashMap::new();
    let mut tile_flags_by_id = [COLL_EMPTY; 256];
    let mut tile_pal_slot: HashMap<String, u8> = HashMap::new();
    let mut tile_slots_by_id = [0u8; 256];
    let mut next_bg_tile: u8 = 1;
    for (tile_name, tile) in &project.assets.tiles {
        if next_bg_tile == 0x20 {
            next_bg_tile = 0x60;
        }
        ensure!(
            next_bg_tile < 255,
            "NES CHR BG pattern table full (exceeded available 8x8 tiles)"
        );
        let id = next_bg_tile;
        next_bg_tile = next_bg_tile.saturating_add(1);
        let encoded = encode_nes_tile_2bpp(&tile.pixels[..64.min(tile.pixels.len())]);
        let offset = (id as usize) * 16;
        chr_rom[offset..offset + 16].copy_from_slice(&encoded);
        tile_ids.insert(tile_name.clone(), id);

        let mut flags = COLL_EMPTY;
        if tile.solid {
            flags |= COLL_SOLID;
        }
        if tile.hazard {
            flags |= COLL_HAZARD;
        }
        if tile.one_way {
            flags |= COLL_ONE_WAY;
        }
        if tile.ladder {
            flags |= COLL_LADDER;
        }
        tile_flags.insert(tile_name.clone(), flags);
        // Encounter tiles matter to the RPG engine but never to movement or `on tile` rules.
        tile_flags_by_id[id as usize] = flags | if tile.encounter { COLL_ENCOUNTER } else { 0 };
        let pal_slot = palette_slots.get(&tile.palette).copied().unwrap_or(0);
        tile_pal_slot.insert(tile_name.clone(), pal_slot);
        tile_slots_by_id[id as usize] = pal_slot;
    }

    // Encode `@Sprite/<name>` into Pattern Table 1 (CHR offset 0x1000 + tile_id * 16).
    let base_sections: Vec<_> = doc
        .sections
        .iter()
        .filter(|s| {
            let is_pal_ov = s.path.first().map(String::as_str) == Some("Palette") && s.path.len() == 3;
            let is_spr_ov = s.path.first().map(String::as_str) == Some("Sprite")
                && s.path.len() >= 3
                && s.path.last().is_some_and(|last| {
                    last.eq_ignore_ascii_case("16bit")
                        || last.eq_ignore_ascii_case("battle16")
                        || last.eq_ignore_ascii_case("8bit")
                        || last.eq_ignore_ascii_case("handheld")
                        || crate::apps::retro::chipset::Chipset::parse(last).is_ok()
                });
            !is_pal_ov && !is_spr_ov
        })
        .cloned()
        .collect();
    let base_doc = RuneDocument::new(base_sections);
    let pixel_assets = crate::apps::pixel::assets(&base_doc)?;
    let mut sprite_tile_ids: HashMap<String, u8> = HashMap::new();
    let mut sprite_is_16x16: HashMap<String, bool> = HashMap::new();
    let mut sprite_pal_slots: HashMap<String, u8> = HashMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) == Some("Sprite") && section.path.len() >= 2 {
            let sname = section.path[1..].join("/");
            let pal = section_str(section, "palette").unwrap_or_default();
            sprite_pal_slots.insert(sname, sprite_slots.get(pal).copied().unwrap_or(0));
        }
    }
    // Prioritize sprites directly referenced by @Actor, @Party, and @Enemy so they get full 16x16 CHR slots first.
    let mut actor_sprite_priority: std::collections::HashSet<String> = std::collections::HashSet::new();
    for section in &doc.sections {
        let head = section.path.first().map(String::as_str);
        if matches!(head, Some("Actor") | Some("Party") | Some("Enemy")) && section.path.len() == 2 {
            if let Some(sp) = section_str(section, "sprite") {
                actor_sprite_priority.insert(sp.to_string());
            }
            if let Some(anim) = section_str(section, "animation") {
                if let Some(frames) = project.assets.animations.get(anim) {
                    for f in frames.iter().take(4) {
                        actor_sprite_priority.insert(f.clone());
                    }
                }
            }
        }
    }
    let (color_sets, _) = crate::apps::retro::assets::parse_palettes(doc)?;
    let sprite_colors: HashMap<String, &str> = doc
        .sections
        .iter()
        .filter(|s| s.path.first().map(String::as_str) == Some("Sprite"))
        .filter_map(|s| Some((s.path[1..].join("/"), section_str(s, "palette")?)))
        .collect();
    let mut next_spr_tile: u8 = 1;
    if let Some(spr_map) = pixel_assets.get("sprites").and_then(Json::as_object) {
        let mut ordered_sprites: Vec<(&String, &Json)> = spr_map.iter().collect();
        ordered_sprites.sort_by_key(|(sname, _)| (!actor_sprite_priority.contains(*sname), (*sname).as_str()));
        for (sname, data) in ordered_sprites {
            if next_spr_tile >= 255 {
                break;
            }
            let w = data.get("width").and_then(Json::as_u64).unwrap_or(8) as usize;
            let h = data.get("height").and_then(Json::as_u64).unwrap_or(8) as usize;
            // `pixel::assets` numbers colors as it meets them: use the palette's own order.
            let rank: Vec<u8> = {
                let palette = sprite_colors.get(sname.as_str()).and_then(|p| color_sets.get(*p));
                let of = |c: &Json| {
                    let rgb = c.as_u64().map(|n| n as u32).or_else(|| c.as_str().and_then(|s| u32::from_str_radix(s.trim_start_matches('#').get(..6)?, 16).ok()))?;
                    crate::apps::retro::assets::color_rank(palette?, rgb)
                };
                let colors = data.get("colors").and_then(Json::as_array).map(Vec::as_slice).unwrap_or_default();
                colors.iter().enumerate().map(|(i, c)| of(c).unwrap_or(i as u8)).collect()
            };
            let pixels_u8: Vec<u8> = data
                .get("pixels")
                .and_then(Json::as_array)
                .map(|arr| arr.iter().map(|v| v.as_u64().and_then(|i| rank.get(i as usize)).copied().unwrap_or(0)).collect())
                .unwrap_or_default();
            if w == 16 && h == 16 && pixels_u8.len() >= 256 && next_spr_tile <= 251 && actor_sprite_priority.contains(sname) {
                let id = next_spr_tile;
                next_spr_tile = next_spr_tile.saturating_add(4);
                let quadrants = [(0usize, 0usize), (8, 0), (0, 8), (8, 8)];
                for (qi, (qx, qy)) in quadrants.iter().enumerate() {
                    let mut tile8 = [0u8; 64];
                    for y in 0..8 {
                        for x in 0..8 {
                            tile8[y * 8 + x] = pixels_u8[(qy + y) * 16 + (qx + x)];
                        }
                    }
                    let encoded = encode_nes_tile_2bpp(&tile8);
                    let offset = 4096 + ((id as usize) + qi) * 16;
                    chr_rom[offset..offset + 16].copy_from_slice(&encoded);
                }
                sprite_tile_ids.insert(sname.clone(), id);
                sprite_is_16x16.insert(sname.clone(), true);
            } else {
                let id = next_spr_tile;
                next_spr_tile = next_spr_tile.saturating_add(1);
                let tile8: [u8; 64] = if (w > 8 || h > 8) && w > 0 && h > 0 && pixels_u8.len() >= w * h {
                    let mut ds = [0u8; 64];
                    for y in 0..8 {
                        let sy = (y * h) / 8;
                        for x in 0..8 {
                            let sx = (x * w) / 8;
                            ds[y * 8 + x] = pixels_u8[sy * w + sx];
                        }
                    }
                    ds
                } else {
                    let mut raw = [0u8; 64];
                    let n = 64.min(pixels_u8.len());
                    raw[..n].copy_from_slice(&pixels_u8[..n]);
                    raw
                };
                let encoded = encode_nes_tile_2bpp(&tile8);
                let offset = 4096 + (id as usize) * 16;
                chr_rom[offset..offset + 16].copy_from_slice(&encoded);
                sprite_tile_ids.insert(sname.clone(), id);
                sprite_is_16x16.insert(sname.clone(), false);
            }
        }
    }

    // 3. Compile `@Sound/<name>` into 2A03 APU macros.
    let mut sounds = Vec::new();
    let mut sound_indices: HashMap<String, u8> = HashMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Sound") || section.path.len() < 2 {
            continue;
        }
        let sname = section.path[1..].join("/");
        let wave = section_str(section, "wave").unwrap_or("square");
        let channel = match wave {
            "triangle" => 1,
            "noise" => 2,
            _ => 0,
        };
        let timer = match channel {
            1 => 0x00A0, // Crisp triangle arpeggio pitch
            2 => 0x000B, // Short noise burst period
            _ => 0x00D5, // Pulse 1 mid-high pitch
        };
        let idx = sounds.len() as u8;
        sound_indices.insert(sname.clone(), idx);
        sounds.push(NesSound {
            name: sname,
            channel,
            timer,
            duration_frames: 8,
        });
    }

    // 3b. Compile `@Music/<name>` (and scoped `@Music/<name>/<chipset|16bit>` overrides).
    let mut music = Vec::new();
    let mut music_indices: HashMap<String, i8> = HashMap::new();
    let mut music_overrides: std::collections::BTreeMap<String, NesMusicTrack> =
        std::collections::BTreeMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Music") || section.path.len() < 2 {
            continue;
        }
        let mname = section.path[1..].join("/");
        let tempo: f64 = section
            .kv
            .get("tempo")
            .and_then(|v| match v {
                Value::Number(n) => Some(*n),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            })
            .unwrap_or(132.0);
        let loop_track = match section.kv.get("loop") {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => !s.trim().eq_ignore_ascii_case("false"),
            _ => true,
        };
        let lead = parse_music_channel(section.series.get("lead"), tempo, false);
        let bass = parse_music_channel(section.series.get("bass"), tempo, true);
        let harmony = parse_music_channel(section.series.get("harmony"), tempo, false);
        let drums = parse_drum_channel(section.series.get("drums"), tempo);
        if !lead.is_empty() || !bass.is_empty() || !harmony.is_empty() || !drums.is_empty() {
            let track = NesMusicTrack {
                name: mname.clone(),
                loop_track,
                lead,
                bass,
                harmony,
                drums,
            };
            if section.path.len() == 2 {
                let idx = music.len() as i8;
                music_indices.insert(mname, idx);
                music.push(track);
            } else {
                music_overrides.insert(mname.to_ascii_lowercase(), track);
            }
        }
    }

    // 4. Compile `@Hud/<name>`.
    let mut huds = Vec::new();
    let mut hud_indices: HashMap<String, i8> = HashMap::new();
    for decl in &doc.declarations {
        if decl.path.first().map(String::as_str) != Some("Hud") || decl.path.len() != 2 {
            continue;
        }
        let hname = decl.path[1].clone();
        let mut position_top = true;
        let mut left = String::new();
        let mut center = String::new();
        let mut right = String::new();
        for stmt in &decl.statements {
            match stmt {
                SourceStatement::Assignment { name, value } if name == "position" => {
                    position_top = !value.trim().eq_ignore_ascii_case("bottom");
                }
                SourceStatement::Block { name, body } if name == "slots" => {
                    for s in body {
                        if let SourceStatement::Assignment { name, value } = s {
                            let v = value.trim().trim_matches('"').to_string();
                            match name.as_str() {
                                "left" => left = v,
                                "center" => center = v,
                                "right" => right = v,
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let idx = huds.len() as i8;
        hud_indices.insert(hname.clone(), idx);
        huds.push(NesHud {
            name: hname,
            position_top,
            left,
            center,
            right,
        });
    }

    // 5. Compile `@Actor/<name>`.
    let mut actors = Vec::new();
    let mut actor_indices: HashMap<String, u8> = HashMap::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Actor") || section.path.len() != 2 {
            continue;
        }
        let aname = section.path[1].clone();
        let sprite = section_str(section, "sprite").unwrap_or_default();
        let sprite_tile = sprite_tile_ids.get(sprite).copied().unwrap_or(1);
        let is_16x16 = sprite_is_16x16.get(sprite).copied().unwrap_or(false);
        let palette_slot = sprite_pal_slots.get(sprite).copied().unwrap_or(0);
        let behavior = behavior_to_id(section_str(section, "behavior").unwrap_or("custom"));

        let mut anim_tiles = [sprite_tile; 4];
        let mut anim_frame_names = vec![sprite.to_string()];
        let mut anim_len = 1u8;
        if let Some(anim_name) = section_str(section, "animation") {
            if let Some(frames) = project.assets.animations.get(anim_name) {
                if !frames.is_empty() {
                    anim_frame_names = frames.clone();
                    anim_len = frames.len().min(4) as u8;
                    for (fi, fname) in frames.iter().take(4).enumerate() {
                        let f_16 = sprite_is_16x16.get(fname).copied().unwrap_or(false);
                        anim_tiles[fi] = if f_16 == is_16x16 {
                            sprite_tile_ids.get(fname).copied().unwrap_or(sprite_tile)
                        } else {
                            sprite_tile
                        };
                    }
                }
            }
        }

        let (hitbox_w, hitbox_h) = section
            .kv
            .get("hitbox")
            .map(json_value)
            .and_then(|v| v.as_array().cloned())
            .filter(|a| a.len() == 2)
            .map(|a| {
                (
                    a[0].as_u64().unwrap_or(8).clamp(1, 32) as u8,
                    a[1].as_u64().unwrap_or(8).clamp(1, 32) as u8,
                )
            })
            .unwrap_or((8, 8));

        let jump_sfx = section_str(section, "jump_sfx")
            .and_then(|s| sound_indices.get(s).copied())
            .map(|id| id as i8)
            .unwrap_or(-1);

        let idx = actors.len() as u8;
        actor_indices.insert(aname.clone(), idx);
        actors.push(NesActorDef {
            name: aname,
            sprite_name: sprite.to_string(),
            sprite_tile,
            is_16x16,
            anim_tiles,
            anim_frame_names,
            anim_len,
            palette_slot,
            behavior,
            hitbox_w,
            hitbox_h,
            speed: section_u8(section, "speed", 2),
            gravity: section_u8(section, "gravity", 1),
            gravity_interval: section_u8(section, "gravity_interval", 4).max(1),
            max_fall: section_u8(section, "max_fall", 4).max(1),
            jump: section_u8(section, "jump", 4),
            coyote_ticks: section_u8(section, "coyote_ticks", 5),
            jump_buffer: section_u8(section, "jump_buffer", 5),
            hp: section_u8(section, "hp", 3),
            invuln_ticks: section_u8(section, "invuln_ticks", 45),
            jump_sfx,
            max_instances: section_u8(section, "max_instances", 1),
        });
    }

    // 6. Compile `@Room/<name>` (and `@Map/<name>`).
    let mut rooms = Vec::new();
    let mut room_indices: HashMap<String, u8> = HashMap::new();
    for section in &doc.sections {
        let head = section.path.first().map(String::as_str);
        if (head != Some("Room") && head != Some("Map")) || section.path.len() != 2 {
            continue;
        }
        let rname = section.path[1].clone();
        let legend = section
            .kv
            .get("legend")
            .map(json_value)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        let grid = section
            .series
            .get("grid")
            .with_context(|| format!("@Room/{rname}: missing grid:"))?;

        let mut nametable = [0u8; 960];
        let mut attributes = [0u8; 64];
        let mut collision = [COLL_EMPTY; 960];
        let mut spawns = Vec::new();

        // Center smaller RPG rooms inside the 32x28 playfield (below the 2-row HUD);
        // bottom-align platformer rooms so floors sit cleanly at the bottom of the viewport.
        let rows_count = grid.len().min(28);
        let max_cols = grid
            .iter()
            .take(28)
            .map(|rv| json_value(rv).as_str().unwrap_or("").chars().count())
            .max()
            .unwrap_or(0)
            .min(32);
        let (x_offset, y_offset) = if project.rpg.is_some() {
            let xo = (32usize.saturating_sub(max_cols) / 2) & !1;
            let yo = 2 + ((28usize.saturating_sub(rows_count) / 2) & !1);
            (xo, yo.min(30usize.saturating_sub(rows_count)))
        } else {
            (0usize, 28usize.saturating_sub(rows_count))
        };

        let mut spawn_cells: Vec<(usize, usize)> = Vec::new();
        for (r_idx, row_val) in grid.iter().take(28).enumerate() {
            let row_json = json_value(row_val);
            let row = row_json.as_str().unwrap_or("");
            let ty = y_offset + r_idx;
            if ty >= 30 {
                continue;
            }
            for (c_idx, ch) in row.chars().take(32).enumerate() {
                let tx = x_offset + c_idx;
                if tx >= 32 || ch == '.' || ch == ' ' {
                    continue;
                }
                let sym = ch.to_string();
                let Some(target) = legend.get(&sym).and_then(Json::as_str) else {
                    continue;
                };
                if let Some(&tid) = tile_ids.get(target) {
                    let cell = ty * 32 + tx;
                    nametable[cell] = tid;
                    collision[cell] = tile_flags.get(target).copied().unwrap_or(COLL_EMPTY);
                    let pal = tile_pal_slot.get(target).copied().unwrap_or(0) & 0x03;
                    let attr_idx = (ty / 4) * 8 + (tx / 4);
                    let shift = ((ty % 4) / 2) * 4 + ((tx % 4) / 2) * 2;
                    attributes[attr_idx] = (attributes[attr_idx] & !(0x03 << shift)) | (pal << shift);
                } else if let Some(&aid) = actor_indices.get(target) {
                    spawns.push(NesSpawn {
                        actor_index: aid,
                        x: (tx * 8) as u8,
                        y: (ty * 8) as u8,
                    });
                    spawn_cells.push((tx, ty));
                }
            }
        }
        // Backfill non-solid floor tiles under spawned actors so moving/collecting doesn't leave blank spots.
        for (tx, ty) in spawn_cells {
            let cell = ty * 32 + tx;
            if nametable[cell] != 0 {
                continue;
            }
            for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                let nx = tx as i32 + dx;
                let ny = ty as i32 + dy;
                if nx >= 0 && nx < 32 && ny >= 0 && ny < 30 {
                    let ni = ny as usize * 32 + nx as usize;
                    if nametable[ni] > 0 && (collision[ni] & NOT_FLOOR) == 0 {
                        nametable[cell] = nametable[ni];
                        collision[cell] = collision[ni];
                        break;
                    }
                }
            }
        }

        crate::apps::retro::assets::lay_edges(&project.assets.tiles, &mut nametable, 32);

        // Full unclipped tile grid & spawns for scrolling RPG maps (up to 64x48)
        let full_h = grid.len().min(48);
        let full_w = grid
            .iter()
            .take(full_h)
            .map(|rv| json_value(rv).as_str().unwrap_or("").chars().count())
            .max()
            .unwrap_or(1)
            .clamp(1, 64);
        let mut full_tiles = vec![0u8; full_w * full_h];
        let mut full_spawns: Vec<(u8, u8, u8)> = Vec::new();
        for (ry, row_val) in grid.iter().take(full_h).enumerate() {
            let row_json = json_value(row_val);
            let row = row_json.as_str().unwrap_or("");
            for (rx, ch) in row.chars().take(full_w).enumerate() {
                if ch == '.' || ch == ' ' {
                    continue;
                }
                let sym = ch.to_string();
                let Some(target) = legend.get(&sym).and_then(Json::as_str) else {
                    continue;
                };
                if let Some(&tid) = tile_ids.get(target) {
                    full_tiles[ry * full_w + rx] = tid;
                } else if let Some(&aid) = actor_indices.get(target) {
                    full_spawns.push((aid, rx as u8, ry as u8));
                }
            }
        }
        for &(_, sx, sy) in &full_spawns {
            let cell = sy as usize * full_w + sx as usize;
            if full_tiles[cell] != 0 {
                continue;
            }
            for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                let nx = sx as i32 + dx;
                let ny = sy as i32 + dy;
                if nx >= 0 && nx < full_w as i32 && ny >= 0 && ny < full_h as i32 {
                    let ni = ny as usize * full_w + nx as usize;
                    let nt = full_tiles[ni];
                    if nt > 0 && (tile_flags_by_id[nt as usize] & NOT_FLOOR) == 0 {
                        full_tiles[cell] = nt;
                        break;
                    }
                }
            }
        }

        crate::apps::retro::assets::lay_edges(&project.assets.tiles, &mut full_tiles, full_w);

        let hud_index = section_str(section, "hud")
            .and_then(|h| hud_indices.get(h).copied())
            .unwrap_or(-1);
        let music_index = section_str(section, "music")
            .and_then(|m| music_indices.get(m).copied())
            .unwrap_or(-1);
        let idx = rooms.len() as u8;
        room_indices.insert(rname.clone(), idx);
        rooms.push(NesRoomData {
            name: rname,
            nametable,
            attributes,
            collision,
            spawns,
            full_w: full_w as u8,
            full_h: full_h as u8,
            full_tiles,
            full_spawns,
            offset_x: x_offset as u8,
            offset_y: y_offset as u8,
            hud_index,
            music_index,
        });
    }

    // 7. Compile `@Menu/<name>`.
    let mut menus = Vec::new();
    let mut menu_indices: HashMap<String, u8> = HashMap::new();
    for decl in &doc.declarations {
        if decl.path.first().map(String::as_str) != Some("Menu") || decl.path.len() != 2 {
            continue;
        }
        let mname = decl.path[1].clone();
        let mut title = mname.to_uppercase();
        let mut subtitle = "PRESS START".to_string();
        let mut intro = String::new();
        let mut intro_voice = String::new();
        let mut items = Vec::new();
        let mut target_room = 0u8;
        let mut found_target = false;
        let mut music_index = -1i8;
        for stmt in &decl.statements {
            match stmt {
                SourceStatement::Assignment { name, value } if name == "title" => {
                    title = value.trim().trim_matches('"').to_string();
                }
                SourceStatement::Assignment { name, value } if name == "subtitle" => {
                    subtitle = value.trim().trim_matches('"').to_string();
                }
                SourceStatement::Assignment { name, value } if name == "intro" => {
                    intro = value.trim().trim_matches('"').to_ascii_lowercase();
                }
                SourceStatement::Assignment { name, value } if name == "intro_voice" => {
                    intro_voice = value.trim().trim_matches('"').to_string();
                }
                SourceStatement::Assignment { name, value } if name == "music" => {
                    let m = value.trim().trim_matches('"');
                    if let Some(&mid) = music_indices.get(m) {
                        music_index = mid;
                    }
                }
                SourceStatement::Block { name, body } if name == "items" => {
                    for item in body {
                        let parsed = match item {
                            SourceStatement::Arrow { left, right } => {
                                let lbl = match left.as_ref() {
                                    SourceStatement::Text(t) => t.trim().trim_matches('"').to_string(),
                                    _ => right.trim().to_ascii_uppercase(),
                                };
                                Some((lbl, right.trim().to_string()))
                            }
                            SourceStatement::Text(line) => line.split_once("->").map(|(l, r)| {
                                (
                                    l.trim().trim_matches('"').to_string(),
                                    r.trim().trim_matches('"').to_string(),
                                )
                            }),
                            _ => None,
                        };
                        if let Some((label, tgt)) = parsed {
                            if !found_target {
                                if let Some(&r_idx) = room_indices.get(tgt.as_str()) {
                                    target_room = r_idx;
                                    found_target = true;
                                }
                            }
                            items.push((label, tgt));
                        }
                    }
                }
                SourceStatement::Arrow { left, right } => {
                    let label = match left.as_ref() {
                        SourceStatement::Text(t) => t.trim().trim_matches('"').to_string(),
                        _ => right.trim().to_ascii_uppercase(),
                    };
                    let tgt = right.trim().to_string();
                    if !found_target {
                        if let Some(&r_idx) = room_indices.get(tgt.as_str()) {
                            target_room = r_idx;
                            found_target = true;
                        }
                    }
                    items.push((label, tgt));
                }
                SourceStatement::Text(raw) => {
                    for line in raw.lines() {
                        if let Some((l, r)) = line.split_once("->") {
                            let label = l.trim().trim_matches('"').to_string();
                            let tgt = r.trim().trim_matches('"').to_string();
                            if !label.is_empty() && !tgt.is_empty() {
                                if !found_target {
                                    if let Some(&r_idx) = room_indices.get(tgt.as_str()) {
                                        target_room = r_idx;
                                        found_target = true;
                                    }
                                }
                                items.push((label, tgt));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let idx = menus.len() as u8;
        menu_indices.insert(mname.clone(), idx);
        menus.push(NesMenu {
            name: mname,
            title,
            subtitle,
            intro,
            intro_voice,
            items,
            target_room,
            music_index,
        });
    }

    // 8. Compile `@Rule/<name>` blocks into `NesRule` entries.
    let mut rules = Vec::new();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) != Some("Rule") {
            continue;
        }
        for (header, body) in &section.series {
            let trimmed = header.trim();
            if !trimmed.starts_with("when ") {
                continue;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() < 4 || (parts[2] != "touches" && parts[2] != "stomps") {
                continue;
            }
            let is_stomp = parts[2] == "stomps";
            let Some(&subject_actor) = actor_indices.get(parts[1]) else {
                continue;
            };
            let target_name = parts[3].trim_end_matches(':');
            let (target_is_hazard, target_id) = if let Some(&aid) = actor_indices.get(target_name) {
                (false, aid)
            } else if tile_flags
                .get(target_name)
                .is_some_and(|f| (f & COLL_HAZARD) != 0)
            {
                (true, 0)
            } else {
                continue;
            };

            let mut actions = Vec::new();
            for val in body {
                let line = val.as_str().unwrap_or("").trim();
                let toks: Vec<&str> = line.split_whitespace().collect();
                match toks.as_slice() {
                    ["add", "score", amount] => {
                        if let Ok(n) = amount.parse::<u16>() {
                            actions.push(NesRuleAction::AddScore(n));
                        }
                    }
                    ["damage", _, amount] => {
                        if let Ok(n) = amount.parse::<u8>() {
                            actions.push(NesRuleAction::DamagePlayer(n));
                        }
                    }
                    ["heal", _, amount] => {
                        if let Ok(n) = amount.parse::<u8>() {
                            actions.push(NesRuleAction::HealPlayer(n));
                        }
                    }
                    ["play", sfx] => {
                        if let Some(&sid) = sound_indices.get(*sfx) {
                            actions.push(NesRuleAction::PlaySfx(sid));
                        }
                    }
                    ["destroy", "other"] => actions.push(NesRuleAction::DestroyOther),
                    ["bounce", _] => actions.push(NesRuleAction::BouncePlayer),
                    ["respawn"] => actions.push(NesRuleAction::Respawn),
                    ["goto", room] => {
                        if let Some(&rid) = room_indices.get(*room) {
                            actions.push(NesRuleAction::GotoRoom(rid));
                        }
                    }
                    ["next_level"] => actions.push(NesRuleAction::NextLevel),
                    _ => {}
                }
            }
            rules.push(NesRule {
                subject_actor,
                target_is_hazard,
                is_stomp,
                target_id,
                actions,
            });
        }
    }

    // 9. Determine initial, gameover, and victory screens from `@Scene/<name>` (or menu names).
    let mut start_is_menu = !menus.is_empty();
    let mut start_index = 0u8;
    let mut gameover_menu = menu_indices.get("gameover").copied();
    let mut victory_menu = menu_indices.get("victory").copied();
    for section in &doc.sections {
        if section.path.first().map(String::as_str) == Some("Scene") {
            if let Some(start) = section_str(section, "start") {
                if let Some(&m_idx) = menu_indices.get(start) {
                    start_is_menu = true;
                    start_index = m_idx;
                } else if let Some(&r_idx) = room_indices.get(start) {
                    start_is_menu = false;
                    start_index = r_idx;
                }
            }
            if let Some(go) = section_str(section, "gameover") {
                gameover_menu = menu_indices.get(go).copied();
            }
            if let Some(vic) = section_str(section, "victory") {
                victory_menu = menu_indices.get(vic).copied();
            }
        }
    }

    let sprite_tile_map = sprite_tile_ids
        .iter()
        .map(|(name, &tid)| {
            let pal = sprite_pal_slots.get(name).copied().unwrap_or(0);
            (name.clone(), (tid, pal))
        })
        .collect();
    let sprite_16x16_map = sprite_is_16x16
        .into_iter()
        .filter_map(|(k, v)| if v { Some(k) } else { None })
        .collect();

    Ok(NesCompiledGame {
        name: project.name,
        chr_rom,
        tile_flags: tile_flags_by_id,
        tile_slots: tile_slots_by_id,
        bg_palettes,
        spr_palettes,
        actors,
        rooms,
        rules,
        huds,
        menus,
        sounds,
        music,
        music_overrides,
        start_is_menu,
        start_index,
        gameover_menu,
        victory_menu,
        sprite_tile_map,
        sprite_16x16_map,
        tile_palettes: tile_side.iter().map(|n| n.to_string()).collect(),
        sprite_palettes: sprite_side.iter().map(|n| n.to_string()).collect(),
        rpg: project.rpg,
        looks: project.looks,
        screens: project.screens,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Floor art continues under actors, but a coin above a bridge must not leave a bridge behind.
    #[test]
    fn spawn_cells_copy_plain_floor_but_never_bridges_or_spikes() {
        let src = r##"#!RUNE
@App
name = Backfill
type = retro
supported = [nes]

@Palette/p
colors = { ".": "transparent", "a": "#ffffff" }

@Tile/bridge
palette = p
one_way = true
pixels:
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"

@Tile/spike
palette = p
hazard = true
pixels:
    "a......a"
    "a......a"
    "a......a"
    "a......a"
    "a......a"
    "a......a"
    "a......a"
    "a......a"

@Tile/grass
palette = p
pixels:
    "a.a.a.a."
    "a.a.a.a."
    "a.a.a.a."
    "a.a.a.a."
    "a.a.a.a."
    "a.a.a.a."
    "a.a.a.a."
    "a.a.a.a."

@Sprite/coin
palette = p
size = [8, 8]
pixels:
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"
    "aaaaaaaa"

@Actor/coin
sprite = coin
behavior = collectible
hitbox = [8, 8]

@Room/r
scroll = none
legend = {"=": "bridge", "^": "spike", "g": "grass", "o": "coin"}
grid:
    ".o......"
    "===..^o."
    "........"
    ".gog...."

@Scene/main
start = r
"##;
        let doc = crate::rune_parser::parse_rune(src).unwrap();
        let game = compile_nes_game(&doc).unwrap();
        let room = &game.rooms[0];
        let at = |x: usize, y: usize| room.full_tiles[y * room.full_w as usize + x];
        assert_eq!(at(1, 0), 0, "a coin above a bridge");
        assert_eq!(at(6, 1), 0, "a coin beside a spike");
        assert_ne!(at(1, 3), 0);
        assert_eq!(at(2, 3), at(1, 3), "a coin in the grass");
    }

    #[test]
    fn nes_palette_quantizer_maps_black_white_and_never_emits_0x0d() {
        assert_eq!(rgb_to_nes_color(0x000000), 0x0F);
        assert_eq!(rgb_to_nes_color(0x0F0F1B), 0x0F);
        assert_eq!(rgb_to_nes_color(0xFFFFFF), 0x20);
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    let c = rgb_to_nes_color((r << 16) | (g << 8) | b);
                    assert_ne!(c, 0x0D, "0x0D must never be emitted");
                }
            }
        }
    }

    #[test]
    fn nes_2bpp_tile_encoder_packs_bitplanes_correctly() {
        let mut pixels = [0u8; 64];
        // Row 0: [3, 2, 1, 0, 3, 2, 1, 0]
        // plane0 bits: 1 0 1 0 1 0 1 0 = 0xAA
        // plane1 bits: 1 1 0 0 1 1 0 0 = 0xCC
        pixels[0..8].copy_from_slice(&[3, 2, 1, 0, 3, 2, 1, 0]);
        let tile = encode_nes_tile_2bpp(&pixels);
        assert_eq!(tile[0], 0xAA);
        assert_eq!(tile[8], 0xCC);
        assert_eq!(tile[1], 0x00);
        assert_eq!(tile[9], 0x00);
    }
}
