//! Atari 2600 / VCS codegen: a cut-down, single-screen build of a retro platformer.
//!
//! The 2600 has 128 bytes of RAM, no framebuffer, and 4 KB of unbanked ROM, so it does not
//! share the tile/entity runtime of the other consoles. Games opt in by declaring a 20x10
//! `@Room/<name>/atari2600` for each level they want on the cartridge. Rooms without that
//! override are left out. The display kernel lives in `runtime/retro/atari2600`.

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesCompiledGame, NesRule, NesRuleAction, BEHAV_BOUNCE, BEHAV_PATROL,
    BEHAV_PLATFORMER_PLAYER, COLL_HAZARD, COLL_ONE_WAY, COLL_SOLID,
};
use crate::apps::retro::parse_and_validate;
use crate::apps::retro::toolchain::DetectedToolchain;
use crate::rune_ast::{RuneDocument, Value};
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNTIME_C: &str = include_str!("../../../runtime/retro/atari2600/retro_atari2600.c");

pub const ROOM_COLS: usize = 20;
pub const ROOM_ROWS: usize = 10;
pub const ROM_BYTES: usize = 4096;
/// 128 bytes of RIOT RAM minus llvm-mos's 32 zero-page registers.
pub const RAM_BYTES: usize = 96;
/// RAM left untouched for the 6507's call stack, which shares the same 128 bytes.
const STACK_RESERVE: usize = 12;

/// Sprites start at least this far into their page so a pointer minus the row offset (up to
/// 72) never crosses a page, which would cost the kernel a cycle.
const MIN_SPRITE_BASE: usize = 72;
const MAX_KINDS: usize = 9;
/// Object x meaning "nothing in this row". Matches `GONE` in the runtime.
const GONE: u8 = 255;

/// NTSC TIA palette, 16 hues x 8 luminances.
const TIA_NTSC: [u32; 128] = [
    0x000000, 0x4A4A4A, 0x6F6F6F, 0x8E8E8E, 0xAAAAAA, 0xC0C0C0, 0xD6D6D6, 0xECECEC,
    0x484800, 0x69690F, 0x86861D, 0xA2A22A, 0xBBBB35, 0xD2D240, 0xE8E84A, 0xFCFC54,
    0x7C2C00, 0x904811, 0xA26221, 0xB47A30, 0xC3903D, 0xD2A44A, 0xDFB755, 0xECC860,
    0x901C00, 0xA33915, 0xB55328, 0xC66C3A, 0xD5824A, 0xE39759, 0xF0AA67, 0xFCBC74,
    0x940000, 0xA71A1A, 0xB83232, 0xC84848, 0xD65C5C, 0xE46F6F, 0xF08080, 0xFC9090,
    0x840064, 0x97197A, 0xA8308F, 0xB846A2, 0xC659B3, 0xD46CC3, 0xE07CD2, 0xEC8CE0,
    0x500084, 0x68199A, 0x7D30AD, 0x9246C0, 0xA459D0, 0xB56CE0, 0xC57CEE, 0xD48CFC,
    0x140090, 0x331AA3, 0x4E32B5, 0x6848C6, 0x7F5CD5, 0x956FE3, 0xA980F0, 0xBC90FC,
    0x000094, 0x181AA7, 0x2D32B8, 0x4248C8, 0x545CD6, 0x656FE4, 0x7580F0, 0x8490FC,
    0x001C88, 0x183B9D, 0x2D57B0, 0x4272C2, 0x548AD2, 0x65A0E1, 0x75B5EF, 0x84C8FC,
    0x003064, 0x185080, 0x2D6D98, 0x4288B0, 0x54A0C5, 0x65B7D9, 0x75CCEB, 0x84E0FC,
    0x004030, 0x18624E, 0x2D8169, 0x429E82, 0x54B899, 0x65D1AE, 0x75E7C2, 0x84FCD4,
    0x004400, 0x1A661A, 0x328432, 0x48A048, 0x5CBA5C, 0x6FD26F, 0x80E880, 0x90FC90,
    0x143C00, 0x355F18, 0x527E2D, 0x6E9C42, 0x87B754, 0x9ED065, 0xB4E775, 0xC8FC84,
    0x303800, 0x505916, 0x6D762B, 0x88923E, 0xA0AB4F, 0xB7C25F, 0xCCD86E, 0xE0EC7C,
    0x482C00, 0x694D14, 0x866A26, 0xA28638, 0xBB9F47, 0xD2B656, 0xE8CC63, 0xFCE070,
];

/// 3x5 digits, each row in the high nibble's top three bits.
const DIGITS: [[u8; 5]; 10] = [
    [0xE, 0xA, 0xA, 0xA, 0xE],
    [0x4, 0xC, 0x4, 0x4, 0xE],
    [0xE, 0x2, 0xE, 0x8, 0xE],
    [0xE, 0x2, 0x6, 0x2, 0xE],
    [0xA, 0xA, 0xE, 0x2, 0x2],
    [0xE, 0x8, 0xE, 0x2, 0xE],
    [0xE, 0x8, 0xE, 0xA, 0xE],
    [0xE, 0x2, 0x2, 0x4, 0x4],
    [0xE, 0xA, 0xE, 0xA, 0xE],
    [0xE, 0xA, 0xE, 0x2, 0xE],
];

fn letter(ch: char) -> [u8; 5] {
    match ch.to_ascii_uppercase() {
        '0'..='9' => DIGITS[ch as usize - '0' as usize],
        'A' => [0x4, 0xA, 0xE, 0xA, 0xA],
        'B' => [0xC, 0xA, 0xC, 0xA, 0xC],
        'C' => [0xE, 0x8, 0x8, 0x8, 0xE],
        'D' => [0xC, 0xA, 0xA, 0xA, 0xC],
        'E' => [0xE, 0x8, 0xE, 0x8, 0xE],
        'F' => [0xE, 0x8, 0xE, 0x8, 0x8],
        'G' => [0xE, 0x8, 0xA, 0xA, 0xE],
        'H' => [0xA, 0xA, 0xE, 0xA, 0xA],
        'I' => [0xE, 0x4, 0x4, 0x4, 0xE],
        'J' => [0x2, 0x2, 0x2, 0xA, 0xE],
        'K' => [0xA, 0xA, 0xC, 0xA, 0xA],
        'L' => [0x8, 0x8, 0x8, 0x8, 0xE],
        'M' => [0xA, 0xE, 0xE, 0xA, 0xA],
        'N' => [0xC, 0xA, 0xA, 0xA, 0xA],
        'O' => [0xE, 0xA, 0xA, 0xA, 0xE],
        'P' => [0xE, 0xA, 0xE, 0x8, 0x8],
        'Q' => [0xE, 0xA, 0xA, 0xE, 0x2],
        'R' => [0xE, 0xA, 0xC, 0xA, 0xA],
        'S' => [0xE, 0x8, 0xE, 0x2, 0xE],
        'T' => [0xE, 0x4, 0x4, 0x4, 0x4],
        'U' => [0xA, 0xA, 0xA, 0xA, 0xE],
        'V' => [0xA, 0xA, 0xA, 0xA, 0x4],
        'W' => [0xA, 0xA, 0xE, 0xE, 0xA],
        'X' => [0xA, 0xA, 0x4, 0xA, 0xA],
        'Y' => [0xA, 0xA, 0x4, 0x4, 0x4],
        'Z' => [0xE, 0x2, 0x4, 0x8, 0xE],
        '!' => [0x4, 0x4, 0x4, 0x0, 0x4],
        _ => [0; 5],
    }
}

fn rgb_to_tia(rgb: u32) -> u8 {
    let split = |c: u32| [(c >> 16) as i32 & 255, (c >> 8) as i32 & 255, c as i32 & 255];
    let want = split(rgb);
    let best = (0..128usize)
        .min_by_key(|&i| {
            let have = split(TIA_NTSC[i]);
            (0..3).map(|k| (want[k] - have[k]).pow(2)).sum::<i32>()
        })
        .unwrap_or(0);
    (best as u8) << 1
}

fn luma(rgb: u32) -> u32 {
    (((rgb >> 16) & 255) * 299 + ((rgb >> 8) & 255) * 587 + (rgb & 255) * 114) / 1000
}

fn as_json(value: &Value) -> serde_json::Value {
    value.to_json()
}

/// A monochrome 8x8 shape plus its color, as the TIA would show it.
#[derive(Clone)]
struct Shape {
    rows: [u8; 8],
    tia_color: u8,
}

/// Read `@Sprite`/`@Tile` art, preferring `/atari2600` overrides for both art and palette.
/// Near-black pixels become holes, since a TIA object has a single color per line.
fn load_shape(doc: &RuneDocument, head: &str, name: &str) -> Result<Shape> {
    let mut path: Vec<&str> = vec![head];
    path.extend(name.split('/'));
    let find = |p: &[&str]| {
        doc.sections
            .iter()
            .find(|s| s.path.iter().map(String::as_str).eq(p.iter().copied()))
    };
    let mut over = path.clone();
    over.push("atari2600");
    let section = find(&over)
        .or_else(|| find(&path))
        .with_context(|| format!("Atari 2600: missing @{head}/{name}"))?;
    let palette = section
        .kv
        .get("palette")
        .or_else(|| find(&path).and_then(|s| s.kv.get("palette")))
        .map(as_json)
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    let colors = find(&["Palette", &palette, "atari2600"])
        .or_else(|| find(&["Palette", &palette]))
        .and_then(|s| s.kv.get("colors"))
        .map(as_json)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let rgb_of = |ch: char| -> Option<u32> {
        let hex = colors.get(&ch.to_string())?.as_str()?.strip_prefix('#')?;
        u32::from_str_radix(hex, 16).ok()
    };
    let grid: Vec<Vec<char>> = section
        .series
        .get("pixels")
        .map(|rows| {
            rows.iter()
                .map(|r| as_json(r).as_str().unwrap_or("").chars().collect())
                .collect()
        })
        .unwrap_or_default();
    let (h, w) = (grid.len().max(1), grid.iter().map(Vec::len).max().unwrap_or(1).max(1));
    let mut rows = [0u8; 8];
    let mut votes: BTreeMap<u32, usize> = BTreeMap::new();
    for (y, row) in rows.iter_mut().enumerate() {
        for x in 0..8 {
            let ch = grid.get(y * h / 8).and_then(|r| r.get(x * w / 8)).copied().unwrap_or('.');
            if let Some(rgb) = rgb_of(ch).filter(|&c| luma(c) >= 32) {
                *row |= 0x80 >> x;
                *votes.entry(rgb).or_default() += 1;
            }
        }
    }
    let rgb = votes.into_iter().max_by_key(|&(_, n)| n).map(|(c, _)| c).unwrap_or(0xECECEC);
    Ok(Shape { rows, tia_color: rgb_to_tia(rgb) })
}

/// The kernel shows lines 1-7 of a row's object, so drop a blank top line or the bottom one.
fn object_rows(shape: &Shape) -> [u8; 8] {
    let mut out = [0u8; 8];
    let skip = usize::from(shape.rows[0] == 0);
    out[1..8].copy_from_slice(&shape.rows[skip..skip + 7]);
    out
}

/// Nearest TIA pitch: bit 6 = sounding, bit 5 = AUDC 4 (else AUDC 12), bits 0-4 = AUDF.
fn tia_note(freq_hz: u16) -> u8 {
    if freq_hz == 0 {
        return 0;
    }
    let want = f64::from(freq_hz);
    let mut best = (f64::MAX, 0u8);
    for (clock, flag) in [(31_440.0 / 6.0, 0u8), (31_440.0 / 2.0, 0x20)] {
        for f in 0..32u8 {
            let err = (clock / f64::from(f + 1) / want).ln().abs();
            if err < best.0 {
                best = (err, 0x40 | flag | f);
            }
        }
    }
    best.1
}

/// One screen's playfield and object tables.
struct Screen {
    pf: [[u8; 6]; ROOM_ROWS],
    color: [u8; ROOM_ROWS],
    solid: [u32; ROOM_ROWS],
    oneway: [u32; ROOM_ROWS],
    kind: [u8; ROOM_ROWS],
    x: [u8; ROOM_ROWS],
    lo: [u8; ROOM_ROWS],
    hi: [u8; ROOM_ROWS],
    width: [u8; ROOM_ROWS],
    spawn: (u8, u8),
    music: i8,
}

impl Screen {
    fn empty() -> Self {
        Screen {
            pf: [[0; 6]; ROOM_ROWS],
            color: [0; ROOM_ROWS],
            solid: [0; ROOM_ROWS],
            oneway: [0; ROOM_ROWS],
            kind: [0; ROOM_ROWS],
            x: [0; ROOM_ROWS],
            lo: [GONE; ROOM_ROWS],
            hi: [GONE; ROOM_ROWS],
            width: [8; ROOM_ROWS],
            spawn: (72, 64),
            music: -1,
        }
    }

    /// Light one of the 40 playfield pixels (PF0 and PF2 are bit-reversed on the TIA).
    fn plot(&mut self, row: usize, px: usize) {
        let (half, col) = (px / 20, px % 20);
        let (reg, bit) = match col {
            0..=3 => (0, 4 + col),
            4..=11 => (1, 11 - col),
            _ => (2, col - 12),
        };
        self.pf[row][half * 3 + reg] |= 1 << bit;
    }

    fn text(text: &str, color: u8, ground: u8, music: i8) -> Self {
        let mut s = Screen::empty();
        s.music = music;
        // Ten 4-pixel cells fit across the playfield; keep whole words only.
        let mut line = String::new();
        for word in text.split_whitespace() {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if next.chars().count() > 10 {
                break;
            }
            line = next;
        }
        if line.is_empty() {
            line = text.chars().take(10).collect();
        }
        let left = (40 - (line.chars().count() * 4 - 1)) / 2;
        for (i, ch) in line.chars().enumerate() {
            for (y, bits) in letter(ch).iter().enumerate() {
                for b in 0..3 {
                    if bits & (8 >> b) != 0 {
                        s.plot(1 + y, left + i * 4 + b);
                    }
                }
            }
        }
        s.color = [color; ROOM_ROWS];
        s.color[ROOM_ROWS - 1] = ground;
        for px in 0..40 {
            s.plot(ROOM_ROWS - 1, px);
        }
        s
    }
}

/// Keep only the rooms with an `/atari2600` version, promoted to the base room.
fn select_rooms(doc: &RuneDocument) -> Result<RuneDocument> {
    let is_room = |p: &[String]| matches!(p.first().map(String::as_str), Some("Room" | "Map"));
    let mut out = doc.clone();
    out.sections.retain(|s| {
        !is_room(&s.path)
            || (s.path.len() == 3 && Chipset::parse(&s.path[2]).ok() == Some(Chipset::Atari2600))
    });
    let mut kept = 0;
    for s in out.sections.iter_mut().filter(|s| is_room(&s.path)) {
        s.path.truncate(2);
        kept += 1;
    }
    ensure!(
        kept > 0,
        "The Atari 2600 needs its own single-screen levels. Add a {ROOM_COLS}x{ROOM_ROWS} \
         @Room/<name>/atari2600 grid for each level you want on the cartridge \
         (see examples/games/retro/cavern_hop/rooms.rune)."
    );
    Ok(out)
}

fn build_level(
    ir: &NesCompiledGame,
    index: usize,
    player: usize,
    kinds: &mut Vec<Option<u8>>,
    tile_colors: &BTreeMap<u8, u8>,
) -> Result<Screen> {
    let room = &ir.rooms[index];
    let label = format!("@Room/{}/atari2600", room.name);
    let (w, h) = (room.full_w as usize, room.full_h as usize);
    ensure!(
        w == ROOM_COLS && h == ROOM_ROWS,
        "{label} is {w}x{h} tiles. An Atari 2600 screen is {ROOM_COLS}x{ROOM_ROWS}."
    );
    let mut s = Screen::empty();
    s.music = room.music_index;
    let mut kind_of = |actor: Option<u8>| -> Result<u8> {
        if let Some(i) = kinds.iter().position(|k| *k == actor) {
            return Ok(i as u8 + 1);
        }
        ensure!(
            kinds.len() < MAX_KINDS,
            "{label}: more than {MAX_KINDS} kinds of object do not fit in the Atari 2600 sprite page"
        );
        kinds.push(actor);
        Ok(kinds.len() as u8)
    };
    // The room compiler copies a neighboring tile under each actor. Here that would draw a
    // block behind it, so clear those cells.
    let mut tiles = room.full_tiles.clone();
    for &(_, cx, ry) in &room.full_spawns {
        tiles[ry as usize * w + cx as usize] = 0;
    }
    for row in 0..ROOM_ROWS {
        let mut hazards = Vec::new();
        for col in 0..ROOM_COLS {
            let tile = tiles[row * w + col];
            let flags = ir.tile_flags[tile as usize];
            if tile == 0 {
                continue;
            }
            if flags & COLL_HAZARD != 0 {
                hazards.push(col);
                continue;
            }
            if flags & COLL_SOLID != 0 {
                s.solid[row] |= 1 << col;
            } else if flags & COLL_ONE_WAY != 0 {
                s.oneway[row] |= 1 << col;
            }
            s.plot(row, col * 2);
            s.plot(row, col * 2 + 1);
            if s.color[row] == 0 {
                s.color[row] = tile_colors.get(&tile).copied().unwrap_or(0x0E);
            }
        }
        let actors: Vec<(u8, usize)> = room
            .full_spawns
            .iter()
            .filter(|&&(a, _, ry)| ry as usize == row && a as usize != player)
            .map(|&(a, cx, _)| (a, cx as usize))
            .collect();
        ensure!(
            actors.len() + usize::from(!hazards.is_empty()) <= 1,
            "{label} row {}: the Atari 2600 can show one object per row besides the hero, found {}",
            row + 1,
            actors.len() + hazards.len()
        );
        if let (Some(&first), Some(&last)) = (hazards.first(), hazards.last()) {
            ensure!(
                last - first + 1 == hazards.len() && matches!(hazards.len(), 1 | 2 | 4),
                "{label} row {}: hazards must be one unbroken run of 1, 2, or 4 tiles on the Atari 2600",
                row + 1
            );
            s.kind[row] = kind_of(None)?;
            s.x[row] = (first * 8) as u8;
            s.lo[row] = s.x[row];
            s.hi[row] = s.x[row];
            s.width[row] = (hazards.len() * 8) as u8;
        } else if let Some(&(actor, col)) = actors.first() {
            s.kind[row] = kind_of(Some(actor))?;
            s.x[row] = (col * 8) as u8;
            let def = &ir.actors[actor as usize];
            let blocked = |c: usize| {
                ir.tile_flags[tiles[row * w + c] as usize] & (COLL_SOLID | COLL_HAZARD) != 0
            };
            let floor = |c: usize| {
                row + 1 >= h
                    || ir.tile_flags[tiles[(row + 1) * w + c] as usize]
                        & (COLL_SOLID | COLL_ONE_WAY)
                        != 0
            };
            let roams = |c: usize| match def.behavior {
                BEHAV_PATROL => !blocked(c) && floor(c),
                BEHAV_BOUNCE => !blocked(c),
                _ => false,
            };
            let (mut lo, mut hi) = (col, col);
            while lo > 0 && roams(lo - 1) && roams(col) {
                lo -= 1;
            }
            while hi + 1 < ROOM_COLS && roams(hi + 1) && roams(col) {
                hi += 1;
            }
            s.lo[row] = (lo * 8) as u8;
            s.hi[row] = (hi * 8) as u8;
        }
    }
    for row in 0..ROOM_ROWS {
        ensure!(
            s.solid[row] == 0 || s.oneway[row] == 0,
            "{label} row {}: a row can hold solid or one-way tiles on the Atari 2600, not both",
            row + 1
        );
        ensure!(
            row < 8 || s.lo[row] == s.hi[row] || s.lo[row - 8] == s.hi[row - 8],
            "{label}: rows {} and {} cannot both hold moving enemies on the Atari 2600",
            row - 7,
            row + 1
        );
    }
    let spawns: Vec<_> = room.full_spawns.iter().filter(|s| s.0 as usize == player).collect();
    ensure!(spawns.len() == 1, "{label} needs exactly one player, found {}", spawns.len());
    s.spawn = (spawns[0].1 * 8, spawns[0].2 * 8);
    Ok(s)
}

/// Packs every constant table into whole 256-byte pages at the start of the cartridge.
///
/// Tables the kernel indexes while the beam is drawing may not straddle a page, because the
/// 6507 spends an extra cycle on that. Everything else fills the gaps, and what is left over
/// goes in an unaligned tail.
#[derive(Default)]
struct Cartridge {
    pages: Vec<u8>,
    /// Unused (start, end) ranges inside `pages`.
    free: Vec<(usize, usize)>,
    symbols: Vec<(String, usize)>,
    loose: Vec<(String, Vec<u8>)>,
}

impl Cartridge {
    /// Add a page whose bytes outside `free` are already spoken for.
    fn page(&mut self, name: &str, mut bytes: Vec<u8>, free: &[(usize, usize)]) {
        let at = self.pages.len();
        bytes.resize(256, 0);
        self.pages.extend(bytes);
        self.symbols.push((name.to_string(), at));
        self.free.extend(free.iter().map(|&(a, b)| (at + a, at + b)));
    }

    fn fit(&mut self, name: &str, bytes: &[u8]) -> bool {
        let n = bytes.len();
        // Free ranges never cross a page, so neither does anything placed in one.
        let Some(slot) = self
            .free
            .iter_mut()
            .filter(|(a, b)| b - a >= n)
            .min_by_key(|(a, b)| b - a)
        else {
            return false;
        };
        let at = slot.0;
        slot.0 += n;
        self.pages[at..at + n].copy_from_slice(bytes);
        self.symbols.push((name.to_string(), at));
        true
    }

    fn kernel_table(&mut self, name: &str, bytes: &[u8]) {
        if !self.fit(name, bytes) {
            let at = self.pages.len();
            self.pages.resize(at + 256, 0);
            self.free.push((at, at + 256));
            self.fit(name, bytes);
        }
    }

    fn table(&mut self, name: &str, bytes: Vec<u8>) {
        self.loose.push((name.to_string(), bytes));
    }

    fn finish(mut self, out: &mut String) {
        let mut tail = Vec::new();
        let mut tail_symbols = Vec::new();
        let mut loose = std::mem::take(&mut self.loose);
        loose.sort_by_key(|(_, b)| std::cmp::Reverse(b.len()));
        for (name, bytes) in loose {
            if !self.fit(&name, &bytes) {
                tail_symbols.push((name, tail.len()));
                tail.extend(bytes);
            }
        }
        dump(out, "__attribute__((used, aligned(256), section(\".rodata.pages\"))) const uint8_t RETRO_PAGES", &self.pages);
        dump(out, "static const __attribute__((section(\".rodata.retro\"))) uint8_t RETRO_TAIL", &tail);
        for (name, at) in &self.symbols {
            let _ = writeln!(out, "#define RETRO_{name} (RETRO_PAGES + {at})");
            let _ = writeln!(out, "__asm__(\".set RETRO_{name}, RETRO_PAGES+{at}\\n\");");
        }
        for (name, at) in &tail_symbols {
            let _ = writeln!(out, "#define RETRO_{name} (RETRO_TAIL + {at})");
        }
    }
}

fn dump(out: &mut String, decl: &str, bytes: &[u8]) {
    let _ = write!(out, "{decl}[{}] = {{", bytes.len().max(1));
    for (i, b) in bytes.iter().enumerate() {
        if i % 20 == 0 {
            out.push_str("\n   ");
        }
        let _ = write!(out, " {b},");
    }
    if bytes.is_empty() {
        out.push('0');
    }
    out.push_str("\n};\n");
}

fn bcd(n: u16) -> (u8, u8) {
    let n = n.min(9999);
    let pair = |v: u16| ((v / 10) << 4 | (v % 10)) as u8;
    (pair(n / 100), pair(n % 100))
}

/// Encode one rule as the runtime's 5-byte `Rule`: BCD score (low, high), sfx, flags, warp.
fn rule_bytes(rule: Option<&NesRule>) -> [u8; 5] {
    const DESTROY: u8 = 1;
    const RESPAWN: u8 = 2;
    const BOUNCE: u8 = 4;
    const DAMAGE: u8 = 8;
    const HEAL: u8 = 16;
    const SFX: u8 = 32;
    const ACTIVE: u8 = 128;
    let Some(rule) = rule else { return [0; 5] };
    let (mut score, mut sfx, mut flags, mut warp) = (0u16, 0u8, ACTIVE, 0u8);
    for act in &rule.actions {
        match act {
            NesRuleAction::AddScore(n) => score = *n,
            NesRuleAction::DamagePlayer(_) => flags |= DAMAGE,
            NesRuleAction::HealPlayer(_) => flags |= HEAL,
            NesRuleAction::PlaySfx(id) => {
                sfx = *id;
                flags |= SFX;
            }
            NesRuleAction::DestroyOther => flags |= DESTROY,
            NesRuleAction::BouncePlayer => flags |= BOUNCE,
            NesRuleAction::Respawn => flags |= RESPAWN,
            NesRuleAction::GotoRoom(r) => warp = r + 1,
            NesRuleAction::NextLevel => warp = 255,
        }
    }
    let (hi, lo) = bcd(score);
    [lo, hi, sfx, flags, warp]
}

fn sanitize(s: &str) -> String {
    s.replace("*/", "").replace(['\n', '\r'], " ")
}

fn emit_game_data(doc: &RuneDocument, ir: &NesCompiledGame) -> Result<String> {
    let player = ir
        .actors
        .iter()
        .position(|a| a.behavior == BEHAV_PLATFORMER_PLAYER)
        .context("The Atari 2600 backend only supports platformers: no actor has behavior = platformer_player")?;
    let hero = &ir.actors[player];

    let mut tile_colors = BTreeMap::new();
    let mut hazard_shape = None;
    // `compile_nes_game` numbers tiles in name order, skipping the font at 0x20-0x5F.
    let project = parse_and_validate(doc)?;
    let mut next_tid = 1u8;
    for (name, tile) in &project.assets.tiles {
        if next_tid == 0x20 {
            next_tid = 0x60;
        }
        let shape = load_shape(doc, "Tile", name)?;
        tile_colors.insert(next_tid, shape.tia_color);
        if tile.hazard && hazard_shape.is_none() {
            hazard_shape = Some(shape);
        }
        next_tid = next_tid.saturating_add(1);
    }

    let mut kinds: Vec<Option<u8>> = Vec::new();
    let mut screens = Vec::new();
    for i in 0..ir.rooms.len() {
        screens.push(build_level(ir, i, player, &mut kinds, &tile_colors)?);
    }
    let levels = screens.len();
    let hero_shape = load_shape(doc, "Sprite", &hero.sprite_name)?;
    let ground = screens[0].color[ROOM_ROWS - 1];
    let menu = |name: Option<u8>, fallback: &str| -> (String, i8) {
        name.and_then(|i| ir.menus.get(i as usize))
            .map(|m| (m.title.clone(), m.music_index))
            .unwrap_or((fallback.to_string(), -1))
    };
    let (victory, victory_music) = menu(ir.victory_menu, "THE END");
    let (title, title_music) =
        menu(if ir.start_is_menu { Some(ir.start_index) } else { None }, &ir.name);
    let (over, over_music) = menu(ir.gameover_menu, "GAME OVER");
    let text_color = hero_shape.tia_color;
    screens.push(Screen::text(&victory, text_color, ground, victory_music));
    screens.push(Screen::text(&title, text_color, ground, title_music));
    screens.push(Screen::text(&over, text_color, ground, over_music));
    ensure!(
        screens.len() * ROOM_ROWS <= 256,
        "The Atari 2600 backend can index at most {} levels",
        256 / ROOM_ROWS - 3
    );

    let mut h = String::with_capacity(16 * 1024);
    let _ = writeln!(h, "/* Auto-generated by Vectrune Retro (Atari 2600) for {} */", sanitize(&ir.name));
    let _ = writeln!(h, "#define RETRO_LEVELS {levels}");
    let _ = writeln!(h, "#define RETRO_SCREEN_TITLE {}", levels + 1);
    let _ = writeln!(h, "#define RETRO_SCREEN_GAMEOVER {}", levels + 2);
    for (name, v) in [
        ("HP", hero.hp.clamp(1, 3)),
        ("SPEED", hero.speed.clamp(1, 4)),
        ("JUMP", hero.jump.clamp(1, 7)),
        ("GRAVITY", hero.gravity.max(1)),
        ("GRAVITY_INTERVAL", hero.gravity_interval.max(1)),
        ("MAX_FALL", hero.max_fall.clamp(1, 7)),
        ("INVULN", hero.invuln_ticks.max(1)),
        ("JUMP_SFX", hero.jump_sfx.max(0) as u8),
        ("HERO_COLOR", hero_shape.tia_color),
        ("HURT_COLOR", 0x42),
        ("HEART_COLOR", 0x44),
        ("SCORE_COLOR", 0x0E),
        ("BACK_COLOR", 0x00),
    ] {
        let _ = writeln!(h, "#define RETRO_{name} {v}");
    }

    // Kernel tables are indexed by screen * 10 + row.
    let level_rows = levels * ROOM_ROWS;
    let mut cart = Cartridge::default();
    let column = |f: &dyn Fn(&Screen, usize) -> u8, count: usize| -> Vec<u8> {
        screens
            .iter()
            .take(count)
            .flat_map(|s| (0..ROOM_ROWS).map(move |r| (s, r)))
            .map(|(s, r)| f(s, r))
            .collect()
    };
    // Three 8-column bitmaps; bit 7 of the third marks a row of one-way tiles.
    let mut solid = Vec::new();
    for b in 0..3 {
        for s in &screens[..levels] {
            for r in 0..ROOM_ROWS {
                let one_way = u32::from(s.oneway[r] != 0) << 23;
                solid.push(((s.solid[r] | s.oneway[r] | one_way) >> (b * 8)) as u8);
            }
        }
    }
    ensure!(solid.len() <= 256, "The Atari 2600 backend supports at most 8 levels, found {levels}");
    cart.table("COLUMN", vec![0, level_rows as u8, (2 * level_rows) as u8]);

    // Sprite page: blank shape, then two frames per kind. The start of the page is never
    // shown, so it holds collision data when that fits.
    let frame_bytes = 8 + kinds.len() * 16;
    let shared_base = solid.len().next_multiple_of(8).max(MIN_SPRITE_BASE);
    let in_page = shared_base + frame_bytes <= 256;
    let sprite_base = if in_page { shared_base } else { MIN_SPRITE_BASE };
    let mut page = vec![0u8; sprite_base + 8];
    if in_page {
        page[..solid.len()].copy_from_slice(&solid);
        cart.symbols.push(("SOLID".to_string(), 0));
    } else {
        cart.table("SOLID", solid);
    }
    let mut kind_lo = vec![sprite_base as u8];
    for k in &kinds {
        kind_lo.push(page.len() as u8);
        let frames = match k {
            Some(a) => {
                let def = &ir.actors[*a as usize];
                let first = load_shape(doc, "Sprite", &def.sprite_name)?;
                let second = def
                    .anim_frame_names
                    .iter()
                    .find(|n| **n != def.sprite_name)
                    .map(|n| load_shape(doc, "Sprite", n))
                    .transpose()?
                    .unwrap_or_else(|| first.clone());
                [first, second]
            }
            None => {
                let s = hazard_shape.clone().context("Atari 2600: hazard tile has no art")?;
                [s.clone(), s]
            }
        };
        for f in &frames {
            page.extend_from_slice(&object_rows(f));
        }
    }
    ensure!(page.len() <= 256, "Too many kinds of object for the Atari 2600 sprite page");
    let used = page.len();
    cart.page("SPRITES", page, &[(used, 256)]); // must stay the first page: SOLID is at offset 0
    let _ = writeln!(h, "#define RETRO_BLANK_LO {sprite_base}");
    cart.table("KIND_LO", kind_lo);

    // Hero page: 80 blank lines either side of each frame, so the kernel never tests bounds.
    let walk = hero
        .anim_frame_names
        .iter()
        .find(|n| **n != hero.sprite_name)
        .map(|n| load_shape(doc, "Sprite", n))
        .transpose()?
        .unwrap_or_else(|| hero_shape.clone());
    let mut hero_page = vec![0u8; 256];
    hero_page[80..88].copy_from_slice(&hero_shape.rows);
    hero_page[168..176].copy_from_slice(&walk.rows);
    cart.page("HERO", hero_page, &[(0, 7), (247, 256)]);
    h.push_str("#define RETRO_HERO_1 80\n#define RETRO_HERO_2 168\n");

    for (i, name) in ["PF0L", "PF1L", "PF2L", "PF0R", "PF1R", "PF2R"].iter().enumerate() {
        cart.kernel_table(name, &column(&|s, r| s.pf[r][i], screens.len()));
    }
    cart.kernel_table("PF_COLOR", &column(&|s, r| s.color[r], screens.len()));
    let obj_colors: Vec<u8> = {
        let mut v = vec![0u8];
        for k in &kinds {
            v.push(match k {
                Some(a) => load_shape(doc, "Sprite", &ir.actors[*a as usize].sprite_name)?.tia_color,
                None => hazard_shape.as_ref().map_or(0x44, |s| s.tia_color),
            });
        }
        v
    };
    cart.kernel_table("OBJ_COLOR", &column(&|s, r| obj_colors[s.kind[r] as usize], levels));
    let nusiz = |s: &Screen, r: usize| match s.width[r] {
        16 => 5, // double-width player
        32 => 7, // quad-width player
        _ => 0,
    };
    cart.kernel_table("OBJ_SIZE", &column(&nusiz, levels));
    cart.table("OBJ_KIND", column(&|s, r| s.kind[r], levels));
    cart.table("OBJ_LO", column(&|s, r| s.lo[r], levels));
    cart.table("OBJ_HI", column(&|s, r| s.hi[r], levels));
    // Rightmost overlap for NUSIZ 0 (8 px), 5 & 3 (16 px), 7 & 3 (32 px).
    cart.table("SIZE_W", vec![6, 14, 0, 30]);

    let spawn_x: Vec<u8> = screens.iter().map(|s| s.spawn.0).collect();
    let spawn_y: Vec<u8> = screens.iter().map(|s| s.spawn.1).collect();
    cart.table("SPAWN_X", spawn_x);
    cart.table("SPAWN_Y", spawn_y);
    // Rows are stored bottom-up because the HUD loop counts down.
    cart.kernel_table("HEART", &[0x10, 0x38, 0x7C, 0xFE, 0x6C]);
    cart.table("LIVES", vec![0, 0, 1, 3]);
    cart.table("BIT", vec![1, 2, 4, 8, 16, 32, 64, 128]);
    let digits: Vec<u8> =
        DIGITS.iter().flat_map(|d| d.iter().rev()).map(|d| d << 4 | (d << 4).reverse_bits()).collect();
    cart.table("DIGIT", digits);
    cart.table("TIMES5", (0..10).map(|n| n * 5).collect());
    let bases: Vec<u8> = (0..screens.len()).map(|i| (i * ROOM_ROWS) as u8).collect();
    cart.table("BASE", bases);

    // Music: (note, frames) pairs, ended by (loops, 0). Entry 0 is silence.
    let mut music = vec![0u8, 0];
    let mut starts = BTreeMap::from([(-1i8, 0u8)]);
    let used: std::collections::BTreeSet<i8> = screens.iter().map(|s| s.music).filter(|m| *m >= 0).collect();
    for id in used {
        let track = &ir.music[id as usize];
        ensure!(
            music.len() + 2 * track.lead.len() + 2 <= 256,
            "@Music/{}: Atari 2600 music is limited to 256 bytes (about 120 lead notes) in total",
            track.name
        );
        starts.insert(id, music.len() as u8);
        for n in &track.lead {
            music.extend([tia_note(n.freq_hz), n.frames.max(2)]);
        }
        music.extend([u8::from(track.loop_track), 0]);
    }
    cart.table("MUSIC", music);
    let room_music: Vec<u8> = screens.iter().map(|s| starts[&s.music.max(-1)]).collect();
    cart.table("ROOM_MUSIC", room_music);

    let (mut sc, mut sf, mut st) = (Vec::new(), Vec::new(), Vec::new());
    for s in &ir.sounds {
        let freq = (1_789_773.0 / (16.0 * (f64::from(s.timer) + 1.0))).clamp(60.0, 15_000.0) as u16;
        let note = tia_note(freq);
        sc.push(match (s.channel, note & 0x20) {
            (2, _) => 8,
            (_, 0) => 12,
            _ => 4,
        });
        sf.push(note & 0x1F);
        st.push(s.duration_frames.clamp(4, 40));
    }
    cart.table("SFX_C", sc);
    cart.table("SFX_F", sf);
    cart.table("SFX_T", st);

    // Touch rules for every kind, then stomp rules. Kind 0 is "nothing here".
    let _ = writeln!(h, "#define RETRO_KINDS {}", kinds.len() + 1);
    let mut rules = Vec::new();
    for stomp in [false, true] {
        rules.extend(rule_bytes(None));
        for k in &kinds {
            rules.extend(rule_bytes(ir.rules.iter().find(|r| {
                r.subject_actor as usize == player
                    && r.is_stomp == stomp
                    && match k {
                        Some(a) => !r.target_is_hazard && r.target_id == *a,
                        None => r.target_is_hazard,
                    }
            })));
        }
    }
    cart.table("RULES", rules);
    cart.finish(&mut h);
    Ok(h)
}

pub fn emit_atari2600_c_project(doc: &RuneDocument, dir: &Path) -> Result<PathBuf> {
    let project = parse_and_validate(doc)?;
    ensure!(
        project.supported.contains(&Chipset::Atari2600),
        "{} does not list `atari2600` in @App supported",
        project.name
    );
    let doc = select_rooms(doc)?;
    let ir = compile_nes_game(&doc)?;
    let data = emit_game_data(&doc, &ir)?;
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    fs::write(dir.join("game_data.h"), data).context("writing Atari 2600 game_data.h")?;
    let main_path = dir.join("main.c");
    fs::write(&main_path, RUNTIME_C).context("writing Atari 2600 main.c")?;
    Ok(main_path)
}

/// Pages first, then the kernel on a page boundary, then ordinary code: no alignment gaps.
const LINKER_SCRIPT: &str = "INCLUDE vcs.ld
MEMORY { perm : ORIGIN = 0xF000, LENGTH = 0x1000 }
REGION_ALIAS(\"c_readonly\", perm)
SECTIONS {
  .pages : { *(.rodata.pages) KEEP(*(.text.kernel)) } >perm
  INCLUDE c.ld
  .vector 0xFFFC : { SHORT(_start) SHORT(_start) } >perm
}
OUTPUT_FORMAT { FULL(perm) }
";

/// Largest `overflowed by N bytes` the linker reported for a memory region.
fn overflow(stderr: &str, region: &str) -> Option<usize> {
    stderr
        .lines()
        .filter(|l| l.contains(&format!("region '{region}'")))
        .filter_map(|l| l.split("overflowed by ").nth(1)?.split_whitespace().next()?.parse().ok())
        .max()
}

/// Build a 4 KB `.a26` cartridge and report how much of the ROM and RAM it uses.
pub fn build_atari2600_rom(
    doc: &RuneDocument,
    toolchain: &DetectedToolchain,
    output: &Path,
    emit_c_dir: Option<&Path>,
) -> Result<()> {
    let temp = tempfile::tempdir().context("creating temporary Atari 2600 build directory")?;
    let work_dir = emit_c_dir.unwrap_or_else(|| temp.path());
    let main_c = emit_atari2600_c_project(doc, work_dir)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let bin = toolchain.compiler_path.parent().unwrap_or_else(|| Path::new(""));
    let tool = |name: &str| bin.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let clang = [tool("mos-atari2600-4k-clang"), bin.join("mos-atari2600-4k-clang.bat")]
        .into_iter()
        .find(|p| p.is_file())
        .with_context(|| format!("mos-atari2600-4k-clang is missing from {}", bin.display()))?;
    let rom = temp.path().join("game.a26");
    let script = temp.path().join("atari2600.ld");
    fs::write(&script, LINKER_SCRIPT).context("writing Atari 2600 linker script")?;
    let out = Command::new(&clang)
        // There is no room for a soft stack, so locals must be allocated statically.
        .args(["-Oz", "-fnonreentrant", "-T"])
        .arg(&script)
        .arg("-I")
        .arg(work_dir)
        .arg(&main_c)
        .arg("-o")
        .arg(&rom)
        .output()
        .with_context(|| format!("invoking {}", clang.display()))?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        let mut over = Vec::new();
        if let Some(n) = overflow(&stderr, "perm") {
            over.push(format!("{n} bytes over its {ROM_BYTES}-byte ROM (trim levels, music, or object kinds)"));
        }
        if let Some(n) = overflow(&stderr, "zp") {
            over.push(format!("{n} bytes over its {RAM_BYTES} bytes of RAM"));
        }
        if !over.is_empty() {
            bail!("Over the Atari 2600 budget: {}", over.join(" and "));
        }
        bail!("{} failed:\n{stderr}", clang.display());
    }
    let sizes = Command::new(tool("llvm-size")).arg("-A").arg(temp.path().join("game.a26.elf")).output();
    if let Some(text) = sizes.ok().filter(|o| o.status.success()) {
        let (mut rom_used, mut ram_used) = (0usize, 0usize);
        for line in String::from_utf8_lossy(&text.stdout).lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            if let [_, size, addr] = f[..] {
                if let (Ok(size), Ok(addr)) = (size.parse::<usize>(), addr.parse::<usize>()) {
                    if addr >= 0xF000 {
                        rom_used += size;
                    } else if (0x80..0x100).contains(&addr) {
                        ram_used += size;
                    }
                }
            }
        }
        ensure!(
            ram_used + STACK_RESERVE <= RAM_BYTES,
            "Over the Atari 2600 budget: {ram_used} bytes of variables leave less than {STACK_RESERVE} of {RAM_BYTES} bytes for the call stack"
        );
        println!("Atari 2600 budget: ROM {rom_used} / {ROM_BYTES} bytes, RAM {ram_used} / {RAM_BYTES} bytes");
    }
    fs::copy(&rom, output).with_context(|| format!("writing {}", output.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playfield_bits_follow_tia_order() {
        let mut s = Screen::empty();
        for px in [0, 4, 12, 20, 39] {
            s.plot(0, px);
        }
        assert_eq!(s.pf[0], [0x10, 0x80, 0x01, 0x10, 0x00, 0x80]);
    }

    #[test]
    fn notes_colors_and_scores_convert_to_2600_formats() {
        assert_eq!(tia_note(0), 0);
        assert_eq!(tia_note(330), 0x40 | 15); // E4 on AUDC 12
        assert_eq!(rgb_to_tia(0x000000), 0x00);
        assert_eq!(rgb_to_tia(0xC84848), 0x46);
        assert_eq!(bcd(1250), (0x12, 0x50));
    }

    #[test]
    fn linker_overflow_is_read_per_region() {
        let log = "ld.lld: error: section '.rodata' will not fit in region 'perm': overflowed by 72 bytes\n\
                   ld.lld: error: section '.bss' will not fit in region 'zp': overflowed by 4 bytes\n";
        assert_eq!(overflow(log, "perm"), Some(72));
        assert_eq!(overflow(log, "zp"), Some(4));
        assert_eq!(overflow("", "zp"), None);
    }
}
