//! Commodore 64 codegen: multicolor character graphics, hardware sprites, and SID sound.
//!
//! The runtime lives in `runtime/retro/c64`. This module turns art into VIC-II data. Tiles and
//! actors that stand still become characters: crisp single-color ones where the art allows it,
//! and multicolor ones (with pixels twice as wide) where it does not. Actors that move become one sprite per color.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesActorDef, NesCompiledGame, BEHAV_BOUNCE, BEHAV_PATROL,
    BEHAV_PLATFORMER_PLAYER, BEHAV_TOPDOWN_PLAYER,
};
use crate::apps::retro::platformer;
use crate::apps::retro::{parse_and_validate, RetroProject};
use crate::apps::retro::toolchain::DetectedToolchain;
use crate::rune_ast::{RuneDocument, Section, Value};
use anyhow::{bail, ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNTIME_C: &str = include_str!("../../../runtime/retro/c64/retro_c64.c");

/// The VIC-II's 16 fixed colors (Pepto's measurements).
const PALETTE: [u32; 16] = [
    0x000000, 0xFFFFFF, 0x68372B, 0x70A4B2, 0x6F3D86, 0x588D43, 0x352879, 0xB8C76F,
    0x6F4F25, 0x433900, 0x9A6759, 0x444444, 0x6C6C6C, 0x9AD284, 0x6C5EB5, 0x959595,
];
/// Characters 0-127 are tiles and letters, and the last 16 are the blocks of the big title text.
const FIRST_STILL_CHAR: usize = 128;
const FIRST_BLOCK_CHAR: usize = 0xF0;
const SPRITES: usize = 8;
/// Free 64-byte blocks in VIC bank 3, around the charset and screen: $E800-$EFFF, $F400-$FFBF.
const SHAPE_BLOCKS: usize = 32 + 47;
const MAX_ROOM_TILES: usize = 2560;
const SID_CLOCK_NTSC: f64 = 1_022_730.0;

fn distance(a: u32, b: u32) -> u32 {
    (0..3)
        .map(|i| {
            let d = ((a >> (i * 8)) & 255) as i32 - ((b >> (i * 8)) & 255) as i32;
            (d * d) as u32
        })
        .sum()
}

fn nearest(rgb: u32) -> u8 {
    (0..16).min_by_key(|&i| distance(rgb, PALETTE[i])).unwrap_or(0) as u8
}

/// Row-major pixels as 24-bit colors. `None` is transparent.
#[derive(Clone)]
struct Art {
    w: usize,
    h: usize,
    px: Vec<Option<u32>>,
}

impl Art {
    fn at(&self, x: usize, y: usize) -> Option<u32> {
        if x < self.w && y < self.h { self.px[y * self.w + x] } else { None }
    }

    /// An 8x8 piece with transparent pixels shown as the black background.
    fn cell(&self, cx: usize, cy: usize) -> [u32; 64] {
        std::array::from_fn(|i| self.at(cx * 8 + i % 8, cy * 8 + i / 8).unwrap_or(0))
    }
}

fn find<'a>(doc: &'a RuneDocument, path: &[&str]) -> Option<&'a Section> {
    doc.sections.iter().find(|s| s.path.iter().map(String::as_str).eq(path.iter().copied()))
}

/// Read `@Tile`/`@Sprite` art, preferring `/c64` versions of both the art and its palette.
fn load_art(doc: &RuneDocument, head: &str, name: &str) -> Result<Art> {
    let mut path: Vec<&str> = vec![head];
    path.extend(name.split('/'));
    let mut over = path.clone();
    over.push("c64");
    let base = find(doc, &path);
    let section = find(doc, &over).or(base).with_context(|| format!("C64: missing @{head}/{name}"))?;
    let text = |s: &Section, key: &str| s.kv.get(key).and_then(|v| v.to_json().as_str().map(str::to_string));
    let palette = text(section, "palette").or_else(|| base.and_then(|s| text(s, "palette"))).unwrap_or_default();
    let colors = find(doc, &["Palette", &palette, "c64"])
        .or_else(|| find(doc, &["Palette", &palette]))
        .and_then(|s| s.kv.get("colors"))
        .and_then(|v| v.to_json().as_object().cloned())
        .unwrap_or_default();
    let rgb = |ch: char| {
        let hex = colors.get(&ch.to_string())?.as_str()?.strip_prefix('#')?;
        u32::from_str_radix(hex, 16).ok()
    };
    let rows: Vec<Vec<char>> = section
        .series
        .get("pixels")
        .map(|rows| rows.iter().map(|r| r.to_json().as_str().unwrap_or("").chars().collect()).collect())
        .unwrap_or_default();
    let (w, h) = (rows.iter().map(Vec::len).max().unwrap_or(0).max(1), rows.len().max(1));
    let mut px = vec![None; w * h];
    for (y, row) in rows.iter().enumerate() {
        for (x, &ch) in row.iter().enumerate() {
            px[y * w + x] = rgb(ch);
        }
    }
    Ok(Art { w, h, px })
}

/// Scale art down (or pad it) to `size` x `size`, as the NES asset compiler does.
fn fit(art: &Art, size: usize) -> Art {
    let (w, h) = (art.w.max(size), art.h.max(size));
    let px = (0..size * size).map(|i| art.at((i % size) * w / size, (i / size) * h / size)).collect();
    Art { w: size, h: size, px }
}

/// One character: its 8 bytes, its color RAM value, and how far it is from the source art.
struct Char {
    bytes: [u8; 8],
    color: u8,
    error: u32,
}

fn encode_char(cell: &[u32; 64], shared: (u8, u8)) -> Char {
    let light: BTreeSet<u8> = cell.iter().map(|&c| nearest(c)).filter(|&c| !is_dark(c)).collect();
    if light.len() > 1 {
        return encode_multicolor(cell, shared);
    }
    // One color over dark details stays crisp: the details become gaps in full-width pixels.
    let inks = || cell.iter().filter(|&&c| light.is_empty() == is_dark(nearest(c)) && c != 0);
    let color = (1..8u8)
        .min_by_key(|&i| inks().map(|&c| u64::from(distance(c, PALETTE[i as usize]))).sum::<u64>())
        .unwrap_or(1);
    let mut bytes = [0u8; 8];
    for (i, &c) in cell.iter().enumerate() {
        if c != 0 && (light.is_empty() || !is_dark(nearest(c))) {
            bytes[i / 8] |= 0x80 >> (i % 8);
        }
    }
    Char { bytes, color, error: 0 }
}

/// Four colors, in pixels twice as wide.
fn encode_multicolor(cell: &[u32; 64], shared: (u8, u8)) -> Char {
    let mut best = Char { bytes: [0; 8], color: 8, error: u32::MAX };
    // Color RAM holds 0-7 here: bit 3 is what switches a character to multicolor.
    for ink in 0..8u8 {
        let mut multi = Char { bytes: [0; 8], color: ink | 8, error: 0 };
        let choices = [0, shared.0, shared.1, ink];
        for y in 0..8 {
            for x in 0..4 {
                // On a tie the pixel nearer the middle wins, which keeps shapes symmetric.
                let (a, b) = (cell[y * 8 + x * 2], cell[y * 8 + x * 2 + 1]);
                let inner = if x < 2 { b } else { a };
                let (code, error) = (0..4)
                    .map(|c| {
                        let rgb = PALETTE[choices[c] as usize];
                        (c, distance(a, rgb) + distance(b, rgb), distance(inner, rgb))
                    })
                    .min_by_key(|&(_, e, i)| (e, i))
                    .map(|(c, e, _)| (c as u8, e))
                    .unwrap_or((0, 0));
                multi.bytes[y] |= code << (6 - x * 2);
                multi.error += error;
            }
        }
        if multi.error < best.error {
            best = multi;
        }
    }
    best
}

/// The two colors every multicolor character shares, chosen to bring all the art closest.
fn shared_colors(cells: &[[u32; 64]]) -> (u8, u8) {
    (1..16u8)
        .flat_map(|a| (a + 1..16).map(move |b| (a, b)))
        .min_by_key(|&pair| cells.iter().map(|c| u64::from(encode_char(c, pair).error)).sum::<u64>())
        .unwrap_or((11, 12))
}

/// A mover's sprite shapes for one frame: whole outline, then first, second, and dark color.
type Shapes = [[u8; 63]; 4];

fn sprite_shapes(art: &Art, colors: &[u8; 4]) -> Shapes {
    let mut out = [[0u8; 63]; 4];
    for y in 0..art.h.min(21) {
        for x in 0..art.w.min(24) {
            let Some(rgb) = art.at(x, y) else { continue };
            let color = nearest(rgb);
            let mut set = |layer: usize| out[layer][y * 3 + x / 8] |= 0x80 >> (x % 8);
            if is_dark(color) {
                set(3);
            } else {
                set(0);
                set(if color == colors[1] { 1 } else { 2 });
            }
        }
    }
    out
}

/// Black and blue barely show on the black background, so they get a sprite last.
fn is_dark(color: u8) -> bool {
    matches!(color, 0 | 6 | 9 | 11)
}

/// Colors for the four shapes of [`Shapes`], and how many sprites show the whole actor.
fn sprite_colors(frames: &[Art]) -> ([u8; 4], u8) {
    let mut votes: BTreeMap<u8, usize> = BTreeMap::new();
    for rgb in frames.iter().flat_map(|a| a.px.iter().flatten()) {
        *votes.entry(nearest(*rgb)).or_default() += 1;
    }
    let mut ranked: Vec<(u8, usize)> = votes.into_iter().collect();
    ranked.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
    let dark = ranked.iter().find(|(c, _)| is_dark(*c)).map_or(0, |v| v.0);
    let light: Vec<u8> = ranked.iter().map(|v| v.0).filter(|&c| !is_dark(c)).collect();
    let first = light.first().copied().unwrap_or(1);
    let second = light.get(1).copied().unwrap_or(first);
    // Black on black needs no sprite of its own.
    let layers = match (light.len() > 1, dark != 0) {
        (_, true) => 3,
        (true, false) => 2,
        (false, false) => 1,
    };
    ([first, first, second, dark], layers)
}

fn moves(a: &NesActorDef) -> bool {
    matches!(a.behavior, BEHAV_PLATFORMER_PLAYER | BEHAV_TOPDOWN_PLAYER | BEHAV_PATROL | BEHAV_BOUNCE)
}

fn sid_freq(hz: f64) -> u16 {
    (hz * 16_777_216.0 / SID_CLOCK_NTSC).round().clamp(0.0, 65535.0) as u16
}

/// A `@Sound` as one SID frequency per frame, plus its waveform. Understands the same
/// `sequence` and `freq = a -> b` forms as the web preview.
fn sound_effect(section: Option<&Section>, fallback_frames: u8) -> (Vec<u16>, u8) {
    let text = |key: &str| {
        section.and_then(|s| s.kv.get(key)).map(|v| match v {
            Value::String(s) => s.clone(),
            other => other.to_json().to_string(),
        })
    };
    let frames = |ms: &str| {
        let ms: f64 = ms.trim().trim_end_matches("ms").trim().parse().unwrap_or(80.0);
        ((ms * 60.0 / 1000.0).round() as usize).clamp(1, 60)
    };
    let wave = match text("wave").as_deref() {
        Some("triangle" | "sine") => 0x10,
        Some("sawtooth") => 0x20,
        Some("noise") => 0x80,
        _ => 0x40,
    };
    let mut out = Vec::new();
    if let Some(seq) = text("sequence") {
        for part in seq.split(',') {
            let (note, ms) = part.trim().split_once(':').unwrap_or((part.trim(), "80ms"));
            let hz = crate::apps::retro::nes_assets::note_name_to_freq_and_nes_timer(note, false).0;
            out.extend(std::iter::repeat_n(sid_freq(f64::from(hz)), frames(ms)));
        }
    } else if let Some(freq) = text("freq") {
        let ends: Vec<f64> = freq.split("->").filter_map(|p| p.trim().trim_end_matches("Hz").trim().parse().ok()).collect();
        let (from, to) = (ends.first().copied().unwrap_or(440.0), ends.last().copied().unwrap_or(440.0));
        let n = text("duration").map_or(usize::from(fallback_frames.max(1)), |d| frames(&d));
        // Noise sounds dull at the low pitches that suit the other waves.
        let scale = if wave == 0x80 { 12.0 } else { 1.0 };
        out.extend((0..n).map(|i| sid_freq(scale * (from + (to - from) * i as f64 / n as f64))));
    }
    if out.is_empty() {
        out = vec![sid_freq(660.0); usize::from(fallback_frames.clamp(1, 30))];
    }
    out.truncate(255);
    // A last frame with the gate off lets the voice fade instead of clicking.
    out.push(*out.last().unwrap_or(&0));
    (out, wave)
}

fn bytes_c(out: &mut String, decl: &str, bytes: &[u8]) {
    let _ = write!(out, "{decl} = {{");
    for (i, b) in bytes.iter().enumerate() {
        out.push_str(if i % 20 == 0 { "\n    " } else { "" });
        let _ = write!(out, "{b},");
    }
    out.push_str(if bytes.is_empty() { " 0 };\n" } else { "\n};\n" });
}

fn list_c<T: std::fmt::Display>(out: &mut String, decl: &str, items: impl IntoIterator<Item = T>) {
    let text: Vec<String> = items.into_iter().map(|i| i.to_string()).collect();
    let _ = writeln!(out, "{decl} = {{ {} }};", if text.is_empty() { "0".to_string() } else { text.join(", ") });
}

fn c_escape(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_graphic() || c == ' ' { c } else { ' ' })
        .collect::<String>()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

fn emit_game_data(doc: &RuneDocument, project: &RetroProject, ir: &NesCompiledGame) -> Result<String> {
    // Charset source cells, by character code.
    let mut cells: BTreeMap<usize, [u32; 64]> = BTreeMap::new();
    let mut ground = 0usize;
    // The NES asset compiler numbers tiles in this order and skips the letters at 0x20-0x5F.
    for (i, (name, tile)) in project.assets.tiles.iter().enumerate() {
        let id = if i < 0x1F { i + 1 } else { i - 0x1F + 0x60 };
        ensure!(id < FIRST_STILL_CHAR, "The C64 build has room for 63 kinds of tile, and this game has more");
        cells.insert(id, fit(&load_art(doc, "Tile", name)?, 8).cell(0, 0));
        if ground == 0 && tile.solid {
            ground = id;
        }
    }

    let mut next_char = FIRST_STILL_CHAR;
    let mut shapes: Vec<[u8; 63]> = Vec::new();
    let mut shape_sets: Vec<[usize; 4]> = Vec::new();
    let (mut frames_c, mut colors_c, mut layers, mut masks) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut dx, mut dy) = (Vec::new(), Vec::new());
    for a in &ir.actors {
        let names: Vec<&str> = if a.anim_frame_names.len() > 1 {
            a.anim_frame_names.iter().map(String::as_str).collect()
        } else {
            vec![a.sprite_name.as_str()]
        };
        // Frame lookups use a mask, so an animation has 1, 2, or 4 frames.
        let count = match names.len() { 0 | 1 => 1, 2 | 3 => 2, _ => 4 };
        let mut ids = Vec::new();
        if moves(a) {
            let art: Vec<Art> = names[..count]
                .iter()
                .map(|n| load_art(doc, "Sprite", n).map(|art| if art.w > 24 || art.h > 21 { fit(&art, 16) } else { art }))
                .collect::<Result<_>>()?;
            let (colors, n) = sprite_colors(&art);
            for frame in &art {
                let set = sprite_shapes(frame, &colors).map(|shape| {
                    shapes.iter().position(|s| *s == shape).unwrap_or_else(|| {
                        shapes.push(shape);
                        shapes.len() - 1
                    })
                });
                ids.push(shape_sets.len());
                shape_sets.push(set);
            }
            colors_c.push(colors);
            layers.push(n);
            dx.push(art[0].w.saturating_sub(8) / 2);
            dy.push(art[0].h.saturating_sub(8));
        } else {
            let side = if a.is_16x16 { 2 } else { 1 };
            for name in &names[..count] {
                let art = fit(&load_art(doc, "Sprite", name)?, side * 8);
                ids.push(next_char);
                for i in 0..side * side {
                    cells.insert(next_char, art.cell(i % side, i / side));
                    next_char += 1;
                }
            }
            ensure!(next_char <= FIRST_BLOCK_CHAR, "The C64 build ran out of characters for actors that stand still");
            colors_c.push([0; 4]);
            layers.push(0);
            dx.push(0);
            dy.push(0);
        }
        masks.push(count - 1);
        while ids.len() < 4 {
            ids.push(ids[ids.len() % count]);
        }
        frames_c.push(ids);
    }
    ensure!(
        shapes.len() <= SHAPE_BLOCKS,
        "The C64 build needs {} sprite shapes, and only {SHAPE_BLOCKS} fit",
        shapes.len()
    );

    let shared = shared_colors(&cells.values().copied().collect::<Vec<_>>());
    let mut charset = [0u8; 2048];
    let mut char_color = [0u8; 256];
    for ch in 0x20..0x60 {
        for y in 0..8 {
            charset[ch * 8 + y] = ir.chr_rom[ch * 16 + y] | ir.chr_rom[ch * 16 + y + 8];
        }
        char_color[ch] = 1;
    }
    for (&ch, cell) in &cells {
        let c = encode_char(cell, shared);
        charset[ch * 8..ch * 8 + 8].copy_from_slice(&c.bytes);
        char_color[ch] = c.color;
    }
    for n in 0..16usize {
        let half = |bits: usize| (if bits & 2 != 0 { 0xF0 } else { 0 }) | (if bits & 1 != 0 { 0x0F } else { 0 });
        for y in 0..8 {
            charset[(FIRST_BLOCK_CHAR + n) * 8 + y] = half(if y < 4 { n >> 2 } else { n & 3 });
        }
    }

    let mut h = String::with_capacity(64 * 1024);
    let _ = writeln!(h, "/* Auto-generated by Vectrune Retro (Commodore 64) for {} */", ir.name);
    h.push_str("#ifndef VECTRUNE_C64_GAME_DATA_H\n#define VECTRUNE_C64_GAME_DATA_H\n#include <stdint.h>\n\n#define RETRO_HAS_RPG 0\n");
    let _ = writeln!(h, "#define BEHAV_PLATFORMER_PLAYER {BEHAV_PLATFORMER_PLAYER}\n#define BEHAV_TOPDOWN_PLAYER {BEHAV_TOPDOWN_PLAYER}");
    h.push_str("#define IS_PLAYER(d) (RETRO_ACTOR_DEFS[d].behavior == BEHAV_PLATFORMER_PLAYER || RETRO_ACTOR_DEFS[d].behavior == BEHAV_TOPDOWN_PLAYER)\n");
    let border = project.targets.get(&Chipset::C64).and_then(|t| t.get("border")).and_then(|s| {
        u32::from_str_radix(s.trim().trim_matches('"').strip_prefix('#')?, 16).ok()
    });
    let _ = writeln!(h, "#define C64_BORDER {}", border.map_or(0, nearest));
    let _ = writeln!(h, "#define C64_SHARED_1 {}\n#define C64_SHARED_2 {}\n#define C64_GROUND_CHAR {ground}", shared.0, shared.1);
    bytes_c(&mut h, "static const uint8_t C64_CHARSET[2048]", &charset);
    bytes_c(&mut h, "static const uint8_t C64_CHAR_COLOR[256]", &char_color);
    bytes_c(&mut h, "static const uint8_t RETRO_TILE_FLAGS[128]", &ir.tile_flags[..128]);

    // Sprite shapes, named by the 64-byte block of VIC bank 3 that each is copied to.
    let block = |i: usize| if i < 32 { 0xA0 + i } else { 0xD0 + i - 32 };
    let shape_count = shapes.len().max(1);
    let _ = writeln!(h, "#define C64_SHAPE_COUNT {}", shapes.len());
    let _ = writeln!(h, "static const uint8_t C64_SHAPE_DATA[{shape_count}][63] = {{");
    for s in &shapes {
        let _ = writeln!(h, "    {{ {} }},", s.map(|b| b.to_string()).join(","));
    }
    h.push_str("};\n");
    list_c(&mut h, &format!("static const uint8_t C64_SHAPE_BLOCK[{shape_count}]"), (0..shapes.len()).map(block));
    let _ = writeln!(h, "static const uint8_t C64_SHAPES[{}][4] = {{", shape_sets.len().max(1));
    for s in &shape_sets {
        let _ = writeln!(h, "    {{ {} }},", s.map(|i| block(i).to_string()).join(", "));
    }
    h.push_str("};\n");

    ensure!(!ir.actors.is_empty(), "The C64 build needs at least one @Actor");
    h.push_str("typedef struct { uint8_t behavior, hitbox_w, hitbox_h, speed, gravity, gravity_interval, max_fall, jump, hp; } RetroActorDef;\n");
    h.push_str("static const RetroActorDef RETRO_ACTOR_DEFS[] = {\n");
    for a in &ir.actors {
        let _ = writeln!(
            h,
            "    {{ {}, {}, {}, {}, {}, {}, {}, {}, {} }}, /* {} */",
            a.behavior, a.hitbox_w, a.hitbox_h, a.speed, a.gravity, a.gravity_interval, a.max_fall, a.jump, a.hp, a.name
        );
    }
    h.push_str("};\n");
    for (name, ty, rows) in [
        ("C64_ACTOR_FRAMES", "uint8_t", frames_c.iter().map(|f| f.iter().map(ToString::to_string).collect::<Vec<_>>()).collect::<Vec<_>>()),
        ("C64_ACTOR_COLORS", "uint8_t", colors_c.iter().map(|f| f.iter().map(ToString::to_string).collect()).collect()),
    ] {
        let rows: Vec<String> = rows.iter().map(|r| format!("{{ {} }}", r.join(", "))).collect();
        list_c(&mut h, &format!("static const {ty} {name}[][4]"), rows);
    }
    list_c(&mut h, "static const uint8_t C64_ACTOR_ANIM_MASK[]", &masks);
    list_c(&mut h, "static const uint8_t C64_ACTOR_LAYERS[]", &layers);
    list_c(&mut h, "static const uint8_t C64_ACTOR_MOVES[]", ir.actors.iter().map(|a| u8::from(moves(a))));
    list_c(&mut h, "static const uint8_t C64_ACTOR_BIG[]", ir.actors.iter().map(|a| u8::from(a.is_16x16)));
    list_c(&mut h, "static const uint8_t C64_ACTOR_DX[]", &dx);
    list_c(&mut h, "static const uint8_t C64_ACTOR_DY[]", &dy);
    let hero = ir.actors.iter().position(|a| matches!(a.behavior, BEHAV_PLATFORMER_PLAYER | BEHAV_TOPDOWN_PLAYER));
    let _ = writeln!(h, "#define C64_HERO {}", hero.or_else(|| ir.actors.iter().position(moves)).unwrap_or(0));
    let _ = writeln!(h, "#define C64_JUMP_SFX {}", hero.map_or(-1, |i| ir.actors[i].jump_sfx));

    // Rooms, run-length encoded.
    h.push_str("typedef struct { uint8_t actor_def, tx, ty; } RetroSpawn;\n");
    let (mut max_tiles, mut max_rows, mut max_spawns) = (1usize, 1usize, 1usize);
    for (i, room) in ir.rooms.iter().enumerate() {
        ensure!(
            room.full_tiles.len() <= MAX_ROOM_TILES,
            "Room `{}` is {}x{}, and the C64 build holds rooms of up to {MAX_ROOM_TILES} tiles",
            room.name, room.full_w, room.full_h
        );
        let movers = room.full_spawns.iter().filter(|s| ir.actors.get(s.0 as usize).is_some_and(moves)).count();
        ensure!(
            movers <= SPRITES,
            "Room `{}` has {movers} moving actors, and the C64 has {SPRITES} hardware sprites. Remove some",
            room.name
        );
        max_tiles = max_tiles.max(room.full_tiles.len());
        max_rows = max_rows.max(room.full_h as usize);
        max_spawns = max_spawns.max(room.full_spawns.len());
        let mut rle: Vec<u8> = Vec::new();
        for &t in &room.full_tiles {
            let t = if (t as usize) < FIRST_STILL_CHAR { t } else { 0 };
            match rle.len() {
                n if n >= 2 && rle[n - 1] == t && rle[n - 2] < 255 => rle[n - 2] += 1,
                _ => rle.extend([1, t]),
            }
        }
        rle.push(0);
        bytes_c(&mut h, &format!("static const uint8_t ROOM_{i}_MAP[]"), &rle);
        let spawns: Vec<String> = room.full_spawns.iter().map(|(a, x, y)| format!("{{{a},{x},{y}}}")).collect();
        list_c(&mut h, &format!("static const RetroSpawn ROOM_{i}_SPAWNS[]"), if spawns.is_empty() { vec!["{0,0,0}".into()] } else { spawns });
    }
    let n = ir.rooms.len();
    let _ = writeln!(
        h,
        "#define RETRO_ROOM_COUNT {n}\n#define MAX_ROOM_TILES {max_tiles}\n#define MAX_ROOM_ROWS {max_rows}\n#define MAX_ENTITIES {max_spawns}"
    );
    list_c(&mut h, "static const uint8_t * const RETRO_ROOM_MAPS[]", (0..n).map(|i| format!("ROOM_{i}_MAP")));
    list_c(&mut h, "static const RetroSpawn * const RETRO_ROOM_SPAWNS[]", (0..n).map(|i| format!("ROOM_{i}_SPAWNS")));
    list_c(&mut h, "static const uint8_t RETRO_ROOM_SPAWN_COUNTS[]", ir.rooms.iter().map(|r| r.full_spawns.len()));
    list_c(&mut h, "static const uint8_t RETRO_ROOM_W[]", ir.rooms.iter().map(|r| r.full_w));
    list_c(&mut h, "static const uint8_t RETRO_ROOM_H[]", ir.rooms.iter().map(|r| r.full_h));
    list_c(&mut h, "static const int8_t RETRO_ROOM_MUSIC[]", ir.rooms.iter().map(|r| r.music_index));

    // Music: pairs of note number and length in frames, for each of the three voices.
    let mut notes = vec![0u16];
    let (mut ptrs, mut lens) = (Vec::new(), Vec::new());
    for (t, track) in ir.music.iter().enumerate() {
        let (mut p, mut l) = (Vec::new(), Vec::new());
        for (v, voice) in [&track.lead, &track.bass, &track.harmony].into_iter().enumerate() {
            let mut data = Vec::new();
            for note in voice {
                let f = if note.freq_hz == 0 { 0 } else { sid_freq(f64::from(note.freq_hz)) };
                let id = notes.iter().position(|&n| n == f).unwrap_or_else(|| {
                    notes.push(f);
                    notes.len() - 1
                });
                ensure!(id < 256, "The C64 build allows 255 different notes");
                data.extend([id as u8, note.frames.max(1)]);
            }
            bytes_c(&mut h, &format!("static const uint8_t MUSIC_{t}_{v}[]"), &data);
            p.push(format!("MUSIC_{t}_{v}"));
            l.push(data.len().to_string());
        }
        ptrs.push(format!("{{ {} }}", p.join(", ")));
        lens.push(format!("{{ {} }}", l.join(", ")));
    }
    if ptrs.is_empty() {
        ptrs.push("{ 0, 0, 0 }".into());
        lens.push("{ 0, 0, 0 }".into());
    }
    list_c(&mut h, "static const uint8_t * const C64_MUSIC[][3]", ptrs);
    list_c(&mut h, "static const uint16_t C64_MUSIC_LEN[][3]", lens);
    list_c(&mut h, "static const uint8_t C64_MUSIC_LOOPS[]", ir.music.iter().map(|t| u8::from(t.loop_track)));
    list_c(&mut h, "static const uint16_t C64_NOTES[]", &notes);

    let effects: Vec<(Vec<u16>, u8)> =
        ir.sounds.iter().map(|s| sound_effect(find(doc, &["Sound", &s.name]), s.duration_frames)).collect();
    for (i, (freqs, _)) in effects.iter().enumerate() {
        list_c(&mut h, &format!("static const uint16_t SFX_{i}[]"), freqs);
    }
    list_c(&mut h, "static const uint16_t * const C64_SFX[]", (0..effects.len()).map(|i| format!("SFX_{i}")));
    list_c(&mut h, "static const uint8_t C64_SFX_LEN[]", effects.iter().map(|e| e.0.len()));
    list_c(&mut h, "static const uint8_t C64_SFX_WAVE[]", effects.iter().map(|e| e.1));

    let menu = ir.menus.first();
    let _ = writeln!(h, "#define RETRO_START_IS_MENU {}", u8::from(ir.start_is_menu));
    let start = if ir.start_is_menu { menu.map_or(0, |m| m.target_room) } else { ir.start_index };
    let _ = writeln!(h, "#define RETRO_START_ROOM {start}");
    let _ = writeln!(h, "#define RETRO_MENU_TITLE \"{}\"", c_escape(menu.map_or(&ir.name, |m| &m.title)));
    // A joystick has no Start button, so a "PRESS START" subtitle becomes the prompt to press fire.
    let subtitle = menu.map_or("", |m| &m.subtitle);
    let subtitle = if subtitle.to_ascii_uppercase().contains("PRESS START") { "" } else { subtitle };
    let _ = writeln!(h, "#define RETRO_MENU_SUBTITLE \"{}\"", c_escape(subtitle));
    let _ = writeln!(h, "#define RETRO_TITLE_MUSIC {}", menu.map_or(-1, |m| m.music_index));
    h.push_str(&platformer::end_screen_defines(ir));
    h.push_str("#endif\n");
    Ok(h)
}

/// Write `main.c` and `game_data.h` for the C64.
pub fn emit_c64_c_project(doc: &RuneDocument, dir: &Path) -> Result<PathBuf> {
    let project = parse_and_validate(doc)?;
    ensure!(
        project.supported.contains(&Chipset::C64),
        "{} does not list `c64` in @App supported",
        project.name
    );
    ensure!(project.rpg.is_none(), "The C64 build plays platformers and top-down games, not role-playing games with @Party or @Dialog yet");
    let ir = compile_nes_game(doc)?;
    let data = emit_game_data(doc, &project, &ir)?;
    let rules = platformer::rules_c(&ir.rules, "uint8_t", "invuln", "c64_sfx({n})");
    let logic = [
        platformer::platformer_step_c("uint8_t", "int8_t", "int16_t"),
        platformer::enemy_step_c("uint8_t", "int16_t"),
        // Entities are packed at the front here, so there is no need to look at empty slots.
        platformer::apply_rules_c(&rules, "uint8_t", "int16_t").replace("MAX_ENTITIES", "entity_count"),
    ]
    .join("\n");
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    fs::write(dir.join("game_data.h"), data).context("writing C64 game_data.h")?;
    let main_path = dir.join("main.c");
    fs::write(&main_path, RUNTIME_C.replace("/*@GAME_RULES@*/", &logic)).context("writing C64 main.c")?;
    Ok(main_path)
}

pub fn build_c64_prg(
    doc: &RuneDocument,
    toolchain: &DetectedToolchain,
    output: &Path,
    emit_c_dir: Option<&Path>,
) -> Result<()> {
    let temp = tempfile::tempdir().context("creating temporary C64 build directory")?;
    let work_dir = emit_c_dir.unwrap_or_else(|| temp.path());
    let main_c = emit_c64_c_project(doc, work_dir)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    // The linker leaves an .elf beside its output, so it writes to the temporary folder.
    let prg = temp.path().join("game.prg");
    let status = Command::new(&toolchain.compiler_path)
        .args(["-O2", "-fnonreentrant", "-I"])
        .arg(work_dir)
        .arg(&main_c)
        .arg("-o")
        .arg(&prg)
        .status()
        .with_context(|| format!("invoking {}", toolchain.compiler_path.display()))?;
    if !status.success() {
        bail!("{} failed with exit status {:?}", toolchain.name, status.code());
    }
    fs::copy(&prg, output).with_context(|| format!("writing {}", output.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_color_characters_stay_in_high_resolution() {
        // Yellow over dark blue: the blue pixels turn into gaps.
        let cell: [u32; 64] = std::array::from_fn(|i| PALETTE[if i % 3 == 0 { 7 } else { 6 }]);
        let c = encode_char(&cell, (11, 12));
        assert_eq!((c.color, c.error), (7, 0));
        assert_eq!(c.bytes[0], 0b1001_0010);
    }

    #[test]
    fn multicolor_characters_mix_shared_and_own_colors() {
        // Two-pixel-wide columns of black, light blue, grey, and yellow: exactly one multicolor cell.
        let want = [0u8, 14, 12, 7];
        let cell: [u32; 64] = std::array::from_fn(|i| PALETTE[want[i % 8 / 2] as usize]);
        let c = encode_char(&cell, (14, 12));
        assert_eq!((c.color, c.error), (7 | 8, 0));
        assert_eq!(c.bytes, [0b00_01_10_11; 8]);
        assert_eq!(shared_colors(&[cell]), (12, 14));
    }

    #[test]
    fn sprites_split_into_one_shape_per_color() {
        let (w, r) = (Some(0xFFFFFF), Some(PALETTE[2]));
        let art = Art { w: 4, h: 1, px: vec![w, w, r, Some(0x352879)] };
        let (colors, layers) = sprite_colors(std::slice::from_ref(&art));
        assert_eq!((colors, layers), ([1, 1, 2, 6], 3));
        let shapes = sprite_shapes(&art, &colors);
        assert_eq!(shapes.map(|s| s[0]), [0b1110_0000, 0b1100_0000, 0b0010_0000, 0b0001_0000]);
    }

    #[test]
    fn notes_use_the_sid_clock() {
        assert_eq!(sid_freq(440.0), 7218);
        let (freqs, wave) = sound_effect(None, 3);
        assert_eq!((freqs.len(), wave), (4, 0x40));
    }
}
