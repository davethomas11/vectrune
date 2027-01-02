//! Tier 2 (`GBDK-2020`) tile encoders, HAL, and ROM build driver:
//! - Game Boy (`gb` -> `.gb`, `lcc -msm83:gb`)
//! - Game Boy Color (`gbc` -> `.gbc`, `lcc -msm83:gb -Wm-yc`)
//! - Sega Master System (`sms` -> `.sms`, `lcc -mz80:sms`)
//! - Sega Game Gear (`gg` -> `.gg`, `lcc -mz80:gg`)

use crate::apps::retro::console_art::{self, is_art};
use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesCompiledGame, BEHAV_PLATFORMER_PLAYER, BEHAV_TOPDOWN_PLAYER, COLL_HAZARD,
    COLL_SOLID,
};
use crate::apps::retro::parse_and_validate;
use crate::apps::retro::look;
use crate::apps::retro::picture::{self, Cell, Fitted};
use crate::apps::retro::rpg_core;
use crate::apps::retro::snes_codegen::rgb_to_snes_color;
use crate::apps::retro::toolchain::DetectedToolchain;
use crate::rune_ast::RuneDocument;
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RETRO_HAL_GB_C: &str = include_str!("../../../runtime/retro/gb/retro_hal_gb.c");

/// Encode 64 2-bit pixel indices (8x8 row-major, values `0..=3`) into a 16-byte
/// Game Boy / GBC row-interleaved 2bpp tile (`[row0_lo, row0_hi, row1_lo, row1_hi, ...]`).
pub fn encode_gb_tile_2bpp(pixels_8x8: &[u8]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for y in 0..8 {
        let mut lo = 0u8;
        let mut hi = 0u8;
        for x in 0..8 {
            let v = pixels_8x8.get(y * 8 + x).copied().unwrap_or(0) & 0x03;
            let bit = 7 - x;
            if (v & 1) != 0 {
                lo |= 1 << bit;
            }
            if (v & 2) != 0 {
                hi |= 1 << bit;
            }
        }
        out[y * 2] = lo;
        out[y * 2 + 1] = hi;
    }
    out
}

/// Encode 64 4-bit pixel indices (8x8 row-major) into a 32-byte Sega Master System /
/// Game Gear 4bpp row-interleaved planar tile (`[row_p0, row_p1, row_p2, row_p3]` per row).
pub fn encode_sms_tile_4bpp(pixels_8x8: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for y in 0..8 {
        let mut p = [0u8; 4];
        for x in 0..8 {
            let v = pixels_8x8.get(y * 8 + x).copied().unwrap_or(0) & 0x0F;
            let bit = 7 - x;
            for plane in 0..4 {
                if (v & (1 << plane)) != 0 {
                    p[plane] |= 1 << bit;
                }
            }
        }
        out[y * 4..y * 4 + 4].copy_from_slice(&p);
    }
    out
}

/// A color as the Master System or Game Gear holds it.
fn sega_color(chipset: Chipset, c: u32) -> u16 {
    let (r, g, b) = ((c >> 16 & 255) as u16, (c >> 8 & 255) as u16, (c & 255) as u16);
    match chipset {
        Chipset::Gg => r >> 4 | (g >> 4) << 4 | (b >> 4) << 8,
        _ => r >> 6 | (g >> 6) << 2 | (b >> 6) << 4,
    }
}

/// A tile of color numbers 0 to 3. A blank room tile holds 255, which shows as black.
fn gb_2bpp(pixels: &[u8; 64]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for (i, &c) in pixels.iter().enumerate().filter(|(_, &c)| c < 4) {
        out[i / 8 * 2] |= (c & 1) << (7 - i % 8);
        out[i / 8 * 2 + 1] |= (c >> 1) << (7 - i % 8);
    }
    out
}

fn nes_2bpp_to_gb_2bpp(tile_nes: &[u8]) -> [u8; 16] {
    let mut out = [0u8; 16];
    for y in 0..8 {
        out[y * 2] = tile_nes[y];
        out[y * 2 + 1] = tile_nes[8 + y];
    }
    out
}

fn write_u8_array(out: &mut String, bytes: &[u8]) {
    for (idx, b) in bytes.iter().enumerate() {
        if idx % 16 == 0 {
            out.push_str("\n    ");
        }
        let _ = write!(out, "0x{b:02X},");
    }
    out.push('\n');
}

fn c_esc(s: &str) -> String {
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

/// Convert a note frequency in Hz to a Game Boy Channel 2 (pulse) 11-bit period register value.
/// Formula: `f = 131072 / (2048 - x)` -> `x = 2048 - round(131072 / f)`. Returns `0` for rests.
pub fn freq_to_gb_pulse_period(freq_hz: u16) -> u16 {
    if freq_hz == 0 {
        return 0;
    }
    let mut f = freq_hz as f64;
    while f < 65.0 {
        f *= 2.0;
    }
    let raw = (2048.0 - (131_072.0 / f)).round();
    raw.clamp(1.0, 2047.0) as u16
}

/// Convert a note frequency in Hz to a Game Boy Channel 3 (wave) 11-bit period register value.
/// Formula: `f = 65536 / (2048 - x)` -> `x = 2048 - round(65536 / f)`. Returns `0` for rests.
pub fn freq_to_gb_wave_period(freq_hz: u16) -> u16 {
    if freq_hz == 0 {
        return 0;
    }
    let mut f = freq_hz as f64;
    while f < 33.0 {
        f *= 2.0;
    }
    let raw = (2048.0 - (65_536.0 / f)).round();
    raw.clamp(1.0, 2047.0) as u16
}

/// Convert a note frequency in Hz to a Sega Master System / Game Gear SN76489 PSG 10-bit divider.
/// Formula (NTSC 3.579545 MHz): `N = round(111860.78 / f)`. Returns `0` for rests.
pub fn freq_to_sms_psg_period(freq_hz: u16) -> u16 {
    if freq_hz == 0 {
        return 0;
    }
    let mut f = freq_hz as f64;
    while f < 110.0 {
        f *= 2.0;
    }
    let raw = (111_860.78 / f).round();
    raw.clamp(1.0, 1023.0) as u16
}

/// ROM banks of an RPG. 1 is music (Game Boy only) and 2 is tiles and room maps.
const RPG_BANK_HOME: u8 = 3;
const RPG_BANK_FIGHT: u8 = 4;
const RPG_BANK_MENUS: u8 = 5;
const RPG_BANK_TEXT: u8 = 6;
const RPG_BANK_TEXT_2: u8 = 7;
const RPG_BANK_PICTURES: u8 = 8;

/// The C prototype or `extern` line for a definition that starts with `static ` in `rpg_core.c`.
fn extern_decl(def: &str) -> String {
    let body = def.find('(').filter(|&p| def.find('=').map_or(true, |e| p < e));
    if body.is_some() {
        let end = def.find(") {").map_or(def.len(), |e| e + 1);
        return format!("{};", &def[..end]);
    }
    let names: Vec<&str> =
        def.trim_end_matches(';').split(',').map(|d| d.split('=').next().unwrap_or(d).trim_end()).collect();
    format!("extern {};", names.join(","))
}

/// Write the shared RPG engine as one C file per ROM bank, because SDCC places whole files.
///
/// `rpg_data.h` declares everything the files share. Returns the C that must always be mapped,
/// which goes into `main.c`.
fn emit_rpg_parts(dir: &Path, chipset: Chipset, ir: &NesCompiledGame, victory_music: i8) -> Result<String> {
    let (cols, rows) = if chipset == Chipset::Sms { (32, 24) } else { (20, 18) };
    let sega = matches!(chipset, Chipset::Sms | Chipset::Gg);
    let (btn_a, btn_b) = if sega { ("1", "2") } else { ("A", "B") };
    let map = if sega { "SWITCH_ROM2" } else { "SWITCH_ROM" };
    let cart_ram = if sega { "0x8000u" } else { "0xA000u" };

    let mut tables = String::new();
    let mut text = Vec::new();
    rpg_core::emit_tables_far(&mut tables, ir, chipset, &mut text, true);
    ensure!(text.len() <= 2 * rpg_core::TEXT_BANK, "Dialog text needs {} bytes, and 32768 fit", text.len());

    let mut hdr = format!(
        "#ifndef VECTRUNE_RPG_DATA_H\n#define VECTRUNE_RPG_DATA_H\n#include <stdint.h>\n\
         #define RETRO_VICTORY_MUSIC {victory_music}\n\
         #define MAX_ENTITIES 20\n\
         typedef struct {{ uint8_t active; uint8_t def; uint16_t x; uint16_t y; uint16_t base_y; int8_t vx; int8_t vy; uint8_t grounded; }} Entity;\n\
         extern Entity entities[MAX_ENTITIES];\n\
         extern uint8_t current_room;\n\
         extern const int8_t RETRO_ROOM_MUSIC[];\n\
         uint8_t tile_flags_at(uint16_t px, uint16_t py);\n\
         #define RPG_COLS {cols}\n#define RPG_ROWS {rows}\n#define RPG_TOP 0\n\
         #define RPG_BTN_A \"{btn_a}\"\n#define RPG_BTN_B \"{btn_b}\"\n\
         #define RPG_FAR\n\
         #define RPG_CART_RAM {cart_ram}\n\
         #define RPG_BANK(n) {map}(n)\n\
         #define RPG_BANK_HOME() RPG_BANK({RPG_BANK_HOME})\n\
         #define RPG_BANK_FIGHT() RPG_BANK({RPG_BANK_FIGHT})\n\
         #define RPG_BANK_MENUS() RPG_BANK({RPG_BANK_MENUS})\n\
         extern const uint8_t RPG_TEXT_{RPG_BANK_TEXT}[], RPG_TEXT_{RPG_BANK_TEXT_2}[];\n"
    );
    // Parts: 0 always mapped, then one per bank. Tables go with the only part that reads them.
    let mut parts = [String::new(), String::new(), String::new(), String::new()];
    let mut part = 0;
    let mut in_table = false;
    for line in tables.lines() {
        if let Some(def) = line.strip_prefix("static const ").filter(|d| d.contains('=')) {
            let decl = def.split('=').next().unwrap_or(def).trim();
            part = match decl.split('[').next().and_then(|d| d.split_whitespace().last()).unwrap_or("") {
                "RPG_HOOKS" | "RPG_ROOMS" | "RPG_DIALOGS" | "RPG_LINE_AT" | "RPG_DISKS" | "RPG_SCENES" | "RPG_BANNERS"
                | "RPG_CUTS" | "RPG_CREDITS" | "RPG_ROLL_ART" => 1,
                "RPG_ENCS" | "RPG_FOES" => 2,
                "RPG_SHOPS" => 3,
                _ => 0,
            };
            let _ = writeln!(hdr, "extern const {decl};");
            let _ = writeln!(parts[part], "const {def}");
            in_table = !line.trim_end().ends_with(';');
        } else if in_table {
            let _ = writeln!(parts[part], "{line}");
            in_table = line.trim_end() != "};";
        } else {
            let _ = writeln!(hdr, "{line}");
        }
    }

    hdr.push_str(RPG_BACKEND_H);

    // The engine's own macros and types come before its first variable.
    let core = rpg_core::core_c();
    let core = core.trim_start_matches("#if RETRO_HAS_RPG\n").trim_end().trim_end_matches("#endif /* RETRO_HAS_RPG */");
    let (types, code) = core.split_once("RPG_SAVE static ").context("rpg_core.c has no RPG_SAVE state")?;
    hdr.push_str(types);
    let code = format!("RPG_SAVE static {code}");
    part = 0;
    for line in code.lines() {
        match line {
            "/* @bank common */" => part = 0,
            "/* @bank home */" => part = 1,
            "/* @bank fight */" => part = 2,
            "/* @bank menus */" => part = 3,
            _ => {
                let def = line.trim_start_matches("RPG_SAVE ").trim_start_matches("RPG_FAR ");
                if let Some(def) = def.strip_prefix("static ") {
                    let _ = writeln!(hdr, "{}", extern_decl(def));
                    let _ = writeln!(parts[part], "{def}");
                } else {
                    let _ = writeln!(parts[part], "{line}");
                }
            }
        }
    }
    hdr.push_str("#endif /* VECTRUNE_RPG_DATA_H */\n");
    fs::write(dir.join("rpg_data.h"), hdr).context("writing rpg_data.h")?;
    for (i, (name, bank)) in
        [("rpg_home.c", RPG_BANK_HOME), ("rpg_fight.c", RPG_BANK_FIGHT), ("rpg_menus.c", RPG_BANK_MENUS)].iter().enumerate()
    {
        let src = format!("#pragma bank {bank}\n#include <gbdk/platform.h>\n#include \"rpg_data.h\"\n\n{}", parts[i + 1]);
        fs::write(dir.join(name), src).with_context(|| format!("writing {name}"))?;
    }
    let (first, second) = text.split_at(text.len().min(rpg_core::TEXT_BANK));
    for (name, bank, part) in [("rpg_text.c", RPG_BANK_TEXT, first), ("rpg_text2.c", RPG_BANK_TEXT_2, second)] {
        let part = if part.is_empty() { &[0] } else { part };
        let mut text_c = format!("#pragma bank {bank}\n#include <stdint.h>\nconst uint8_t RPG_TEXT_{bank}[{}] = {{", part.len());
        write_u8_array(&mut text_c, part);
        text_c.push_str("};\n");
        fs::write(dir.join(name), text_c).with_context(|| format!("writing {name}"))?;
    }
    Ok(std::mem::take(&mut parts[0]))
}

/// A picture as the console stores it: colors, tiles, map, then the cells that move.
///
/// Tiles go where no text needs them (on Game Boy see [`look::around_windows`], on Sega 128..=255
/// and then 96..=127). Room tiles among those come back with the room. Returns the bytes and the number of tiles.
fn picture_data(chipset: Chipset, p: &Fitted) -> (Vec<u8>, usize) {
    let sega = matches!(chipset, Chipset::Sms | Chipset::Gg);
    let mut data = Vec::new();
    if chipset != Chipset::Gb {
        let (palettes, colors) = if sega { (1, 12) } else { (6, 4) };
        for slot in 0..palettes {
            for i in 0..colors {
                let c = p.palettes.get(slot).and_then(|p| p.get(i)).copied().unwrap_or(0);
                let value = if sega { sega_color(chipset, c) } else { rgb_to_snes_color(c) };
                data.extend(value.to_le_bytes());
            }
        }
    }
    for t in &p.tiles {
        if sega {
            // Text keeps the first four colors.
            data.extend(encode_sms_tile_4bpp(&t.map(|c| c + 4)));
        } else if chipset == Chipset::Gb {
            let shade = |c: u8| picture::GB_SHADES.iter().position(|s| *s == p.palettes[0][c as usize]).unwrap_or(0) as u8;
            data.extend(encode_gb_tile_2bpp(&t.map(shade)));
        } else {
            data.extend(encode_gb_tile_2bpp(t));
        }
    }
    let cell = |c: &Cell| -> [u8; 2] {
        let tile = match c.tile {
            n if sega => if n < 128 { 128 + n } else { n - 32 },
            n => look::around_windows(n),
        } as u8;
        let flags = match chipset {
            Chipset::Gb => 0,
            Chipset::Gbc => (c.palette + 1) | (c.flip_x as u8) << 5 | (c.flip_y as u8) << 6,
            // The tile map takes the room of background tiles 192 to 255, so 128 to 255 here are
            // the sprite page's.
            _ => (c.flip_x as u8) << 1 | (c.flip_y as u8) << 2 | (c.tile < 128) as u8,
        };
        [tile, flags]
    };
    if sega {
        data.extend(p.cells.iter().flat_map(cell));
    } else {
        data.extend(p.cells.iter().map(|c| cell(c)[0]));
        if chipset == Chipset::Gbc {
            data.extend(p.cells.iter().map(|c| cell(c)[1]));
        }
    }
    for (at, c) in &p.tock {
        data.extend([(at / p.cols) as u8, (at % p.cols) as u8]);
        data.extend(cell(&p.cells[*at]));
        data.extend(cell(c));
    }
    data.push(255);
    (data, p.tiles.len())
}

/// Write the pictures into ROM banks from [`RPG_BANK_PICTURES`] on, a C file for each.
fn emit_pictures(dir: &Path, chipset: Chipset, ir: &NesCompiledGame, hdr: &mut String) -> Result<()> {
    let pictures = ir.rpg.as_ref().map(|r| picture::rom_pictures(r, chipset)).unwrap_or_default();
    let (mut bank, mut used) = (RPG_BANK_PICTURES, 0);
    let mut files: BTreeMap<u8, String> = BTreeMap::new();
    let mut table = String::new();
    for (n, p) in pictures.iter().enumerate() {
        let (data, tiles) = picture_data(chipset, p);
        if used + data.len() > 0x3FF0 {
            (bank, used) = (bank + 1, 0);
        }
        used += data.len();
        let file = files.entry(bank).or_insert_with(|| format!("#pragma bank {bank}\n#include <stdint.h>\n"));
        let _ = write!(file, "const uint8_t RPG_PIC_{n}[{}] = {{", data.len());
        write_u8_array(file, &data);
        file.push_str("};\n");
        let _ = writeln!(hdr, "extern const uint8_t RPG_PIC_{n}[];");
        let _ = write!(table, " {{ {bank}, {tiles}, {}, RPG_PIC_{n} }},", p.rows);
    }
    // A kept C folder may hold banks from a longer build.
    for bank in RPG_BANK_PICTURES..=63 {
        let _ = fs::remove_file(dir.join(format!("rpg_pics_{bank}.c")));
    }
    for (bank, file) in files {
        fs::write(dir.join(format!("rpg_pics_{bank}.c")), file).context("writing pictures")?;
    }
    if !pictures.is_empty() {
        let _ = writeln!(
            hdr,
            "typedef struct {{ uint8_t bank; uint8_t tiles; uint8_t rows; const uint8_t *data; }} RpgPicDef;\n\
             #ifndef RETRO_DATA_BANK1_DEFS_ONLY\nstatic const RpgPicDef RPG_PICS[{}] = {{{table} }};\n#endif",
            pictures.len()
        );
    }
    Ok(())
}

/// What `main.c` offers the RPG engine, whose files sit in other ROM banks.
const RPG_BACKEND_H: &str = r#"
void rpgb_print(uint8_t col, uint8_t row, const char *s);
void rpgb_tile(uint8_t col, uint8_t row, uint8_t tile);
uint8_t rpgb_tile_under(uint16_t x, uint16_t y);
void rpgb_clear(void);
void rpgb_oam_begin(void);
void rpgb_sprite(int16_t x, int16_t y, uint8_t tile, uint8_t is16, uint8_t pal);
void rpgb_oam_end(void);
void rpgb_beep(void);
void rpgb_redraw(void);
int16_t rpgb_screen_y(int16_t y);
const char *rpgb_line(uint16_t n);
void rpgb_battery(uint8_t *cart, uint8_t *ram, uint16_t n, uint8_t store);
void rpgb_end(uint8_t won);
void rpgb_picture(uint8_t n, uint8_t row);
void rpgb_picture_step(void);
void select_music(int8_t track_id);
void load_room(uint8_t room_id, int16_t at_x, int16_t at_y);
void draw_actors(void);
#define RPG_UP J_UP
#define RPG_DOWN J_DOWN
#define RPG_LEFT J_LEFT
#define RPG_RIGHT J_RIGHT
#define RPG_A J_A
#define RPG_B J_B
#define RPG_START J_START
#define RPG_PRINT(c, r, s) rpgb_print(c, r, s)
#define RPG_TILE(c, r, t) rpgb_tile(c, r, t)
#define RPG_TILE_UNDER(x, y) rpgb_tile_under(x, y)
#define RPG_CLEAR() rpgb_clear()
#define RPG_OAM_BEGIN() rpgb_oam_begin()
#define RPG_SPRITE(x, y, t, big, pal) rpgb_sprite(x, y, t, big, pal)
#define RPG_OAM_END() rpgb_oam_end()
#define RPG_BEEP() rpgb_beep()
#define RPG_MUSIC(m) select_music(m)
#define RPG_LOAD_ROOM(r, x, y) load_room(r, x, y)
#define RPG_REDRAW_ROOM() rpgb_redraw()
#define RPG_DRAW_ACTORS() draw_actors()
#define RPG_PLAYER_SY(y) rpgb_screen_y((int16_t)(y))
#define RPG_LINE(n) rpgb_line(n)
#define RPG_STORE(at, src, n) rpgb_battery((uint8_t *)(RPG_CART_RAM + (at)), (uint8_t *)(src), n, 1)
#define RPG_FETCH(at, dst, n) rpgb_battery((uint8_t *)(RPG_CART_RAM + (at)), dst, n, 0)
#if RPG_PIC_N
#define RPG_PICTURE(n, row) rpgb_picture(n, row)
#define RPG_PICTURE_STEP() rpgb_picture_step()
#endif
#define RPG_WIN() rpgb_end(1)
#define RPG_LOSE() rpgb_end(0)
#define RPG_TITLE() rpgb_end(2)
"#;

/// Emit a complete GBDK-2020 C project (`retro_hal_gb.c`, `game_data.h`, `main.c`)
/// for Game Boy (`gb`), Game Boy Color (`gbc`), Master System (`sms`), or Game Gear (`gg`).
pub fn emit_gbdk_c_project(
    doc: &RuneDocument,
    chipset: Chipset,
    dir: &Path,
) -> Result<PathBuf> {
    let project = parse_and_validate(doc)?;
    ensure!(
        project.supported.contains(&chipset),
        "{} does not list `{}` in @App supported",
        project.name,
        chipset.id()
    );
    let mut ir = compile_nes_game(doc)?;
    let room_art = console_art::room_tiles(doc, &project, chipset);
    let sprite_art = console_art::sprites(doc, &ir, chipset);

    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    fs::write(dir.join("retro_hal_gb.c"), RETRO_HAL_GB_C).context("writing retro_hal_gb.c")?;

    let look = look::add_to_tiles(doc, &mut ir, chipset)?;
    // Encode BG tiles up to the highest non-zero tile (at least 0x60 so ASCII 0x20..0x5F is always present)
    // and up to 128 Sprite tiles (loaded at tile 0..127 on GB/GBC; BG 0..127 lives at 0x9000, leaving 128..255 free).
    let mut bg_tile_count: usize = 0x60;
    for t in 0x60..128usize {
        if ir.chr_rom[t * 16..(t + 1) * 16].iter().any(|&b| b != 0) {
            bg_tile_count = t + 1;
        }
    }
    let mut max_spr_tile: usize = 16;
    for a in &ir.actors {
        let end = (a.sprite_tile as usize) + if a.is_16x16 { 4 } else { 1 };
        if end > max_spr_tile {
            max_spr_tile = end;
        }
    }
    for &(tid, _) in ir.sprite_tile_map.values() {
        let end = (tid as usize) + 4;
        if end > max_spr_tile {
            max_spr_tile = end;
        }
    }
    let spr_tile_count = max_spr_tile.min(128);

    // The font has two planes on every console, and art has four on the Master System and Game Gear.
    let is_sega = matches!(chipset, Chipset::Sms | Chipset::Gg);
    let mut bg_tiles = Vec::with_capacity(bg_tile_count * 32);
    let mut spr_tiles = Vec::with_capacity(spr_tile_count * 32);
    for t in 0..bg_tile_count {
        if is_sega {
            // Colors 0 to 3 are for text.
            let px = if is_art(t) {
                room_art.tiles[t].map(|c| if c == 0 { 0 } else { c + 3 })
            } else {
                let font = &ir.chr_rom[t * 16..(t + 1) * 16];
                std::array::from_fn(|i| (font[i / 8] >> (7 - i % 8) & 1) | (font[i / 8 + 8] >> (7 - i % 8) & 1) << 1)
            };
            bg_tiles.extend_from_slice(&encode_sms_tile_4bpp(&px));
        } else if is_art(t) {
            bg_tiles.extend_from_slice(&gb_2bpp(&room_art.tile(t)));
        } else {
            bg_tiles.extend_from_slice(&nes_2bpp_to_gb_2bpp(&ir.chr_rom[t * 16..(t + 1) * 16]));
        }
    }
    for t in 0..spr_tile_count {
        if is_sega {
            spr_tiles.extend_from_slice(&encode_sms_tile_4bpp(&sprite_art.tiles[t]));
        } else {
            spr_tiles.extend_from_slice(&gb_2bpp(&sprite_art.tiles[t]));
        }
    }

    let text_colors = look.as_ref().map(look::colors_2bpp);
    let cgb_pal = text_colors.unwrap_or([0x0F0F1B, 0x38B764, 0xFFCD75, 0xF4F4F4]).map(rgb_to_snes_color);

    let mut hdr = String::with_capacity(48 * 1024);
    let _ = writeln!(
        hdr,
        "/* Auto-generated by Vectrune Retro ({}) for {} */",
        chipset.display_name(),
        ir.name
    );
    hdr.push_str("#ifndef VECTRUNE_GBDK_GAME_DATA_H\n#define VECTRUNE_GBDK_GAME_DATA_H\n\n#include <stdint.h>\n\n");
    let _ = writeln!(
        hdr,
        "static const uint16_t RETRO_CGB_PAL0[4] = {{ 0x{:04X}, 0x{:04X}, 0x{:04X}, 0x{:04X} }};",
        cgb_pal[0], cgb_pal[1], cgb_pal[2], cgb_pal[3]
    );
    if let Some(colors) = text_colors.filter(|_| is_sega) {
        let words = colors.map(|c| sega_color(chipset, c) as u32);
        let _ = writeln!(hdr, "/* Colors of the windows */\nstatic const uint16_t RETRO_INK_PAL[4] = {{{}}};", picture::c_words(words));
    }
    // Rooms and pictures take turns with the palettes after the text.
    let words = |w: Vec<u16>| picture::c_words(w.into_iter().map(u32::from));
    match chipset {
        Chipset::Gbc => {
            let _ = writeln!(hdr, "#define RETRO_ROOM_PAL_N 7\nstatic const uint16_t RETRO_ROOM_PAL[28] = {{{}}};", words(room_art.palette_words(7, 4, 0, rgb_to_snes_color)));
            let _ = writeln!(hdr, "static const uint16_t RETRO_SPR_PAL[32] = {{{}}};", words(sprite_art.palette_words(8, 4, 1, rgb_to_snes_color)));
            hdr.push_str("#ifndef RETRO_DATA_BANK1_DEFS_ONLY\n");
            let _ = writeln!(hdr, "static const uint8_t RETRO_TILE_PAL[128] = {{{}}};", picture::c_words(room_art.cells(|_| 0, |_, p| p + 1)));
            let _ = writeln!(hdr, "static const uint8_t RETRO_SPR_PAL_OF[128] = {{{}}};\n#endif", picture::c_words(sprite_art.palette_of.iter().map(|&p| p as u32)));
        }
        Chipset::Sms | Chipset::Gg => {
            let color = |rgb: u32| sega_color(chipset, rgb);
            let _ = writeln!(hdr, "static const uint16_t RETRO_ROOM_PAL[12] = {{{}}};", words(room_art.palette_words(1, 12, 0, color)));
            let _ = writeln!(hdr, "static const uint16_t RETRO_SPR_PAL[16] = {{{}}};", words(sprite_art.palette_words(1, 16, 1, color)));
        }
        _ => {}
    }
    // Put BG & Sprite tile data in ROM Bank 2 (`tiles_data.c`) on all GBDK targets so Bank 0+1
    // stays well below 0x7FF0 (SMS TMR SEGA header) and large RPGs fit cleanly.
    // On GB/GBC, we also place music & RPG tables in ROM Bank 1 (`data_bank1.c`,
    // mapped by default at 0x4000..0x7FFF) so `main.c` + GBDK `_HOME` stay strictly in Bank 0
    // (< 0x4000), making `SWITCH_ROM(2)` inside `retro_load_bank2_tiles()` 100% safe!
    let mut bank1_c = String::with_capacity(32 * 1024);
    bank1_c.push_str("#pragma bank 1\n#define RETRO_DATA_BANK1_DEFS_ONLY\n#include <stdint.h>\n#include <gbdk/platform.h>\n#include \"game_data.h\"\n\n");
    let _ = writeln!(hdr, "#define RETRO_MAPS_ALWAYS_MAPPED {}", is_sega as u8);
    let _ = writeln!(hdr, "#define RETRO_GB_BG_COUNT {bg_tile_count}");
    let _ = writeln!(hdr, "#define RETRO_GB_SPR_COUNT {spr_tile_count}");
    let mut tiles_c = String::with_capacity(32 * 1024);
    tiles_c.push_str("#pragma bank 2\n#include <stdint.h>\n\n");
    let _ = write!(tiles_c, "const uint8_t RETRO_GB_BG_TILES[{}] = {{", bg_tiles.len());
    write_u8_array(&mut tiles_c, &bg_tiles);
    tiles_c.push_str("};\n\n");
    if look.is_some() {
        // Window tiles, for the characters below 32.
        let tiles = ir.chr_rom[look::UI_BASE * 16..][..512].chunks(16);
        let bytes: Vec<u8> = tiles
            .flat_map(|t| {
                let px: [u8; 64] = std::array::from_fn(|i| (t[i / 8] >> (7 - i % 8) & 1) | (t[i / 8 + 8] >> (7 - i % 8) & 1) << 1);
                if is_sega { encode_sms_tile_4bpp(&px).to_vec() } else { nes_2bpp_to_gb_2bpp(t).to_vec() }
            })
            .collect();
        let _ = write!(tiles_c, "const uint8_t RETRO_UI_TILES[{}] = {{", bytes.len());
        write_u8_array(&mut tiles_c, &bytes);
        tiles_c.push_str("};\n\n");
        hdr.push_str("extern const uint8_t RETRO_UI_TILES[];\n");
    }
    let _ = write!(tiles_c, "const uint8_t RETRO_GB_SPR_TILES[{}] = {{", spr_tiles.len());
    write_u8_array(&mut tiles_c, &spr_tiles);
    tiles_c.push_str("};\n");
    hdr.push_str("extern const uint8_t RETRO_GB_BG_TILES[];\n");
    hdr.push_str("extern const uint8_t RETRO_GB_SPR_TILES[];\n");
    if !is_sega {
        let ui_tiles = if look.is_some() { "set_bkg_data(128, 32, RETRO_UI_TILES);" } else { "" };
        let loader_c = format!(
            "#include <stdint.h>\n#include <gbdk/platform.h>\n\
             extern const uint8_t RETRO_GB_BG_TILES[];\n\
             extern const uint8_t RETRO_GB_SPR_TILES[], RETRO_UI_TILES[];\n\
             void retro_load_bank2_tiles(void) NONBANKED {{\n\
                 uint8_t saved = CURRENT_BANK;\n\
                 SWITCH_ROM(2);\n\
                 set_bkg_data(0, {bg_tile_count}, RETRO_GB_BG_TILES); {ui_tiles}\n\
                 set_sprite_data(0, {spr_tile_count}, RETRO_GB_SPR_TILES);\n\
                 SWITCH_ROM(saved);\n\
             }}\n"
        );
        fs::write(dir.join("bank0_loader.c"), loader_c).context("writing GBDK bank0_loader.c")?;
        hdr.push_str("void retro_load_bank2_tiles(void) NONBANKED;\n");
    }
    hdr.push('\n');

    // 128-byte BG tile collision flags table (only needed in main.c, not duplicated in data_bank1.c)
    hdr.push_str("#ifndef RETRO_DATA_BANK1_DEFS_ONLY\n");
    hdr.push_str("static const uint8_t RETRO_TILE_FLAGS[128] = {");
    write_u8_array(&mut hdr, &ir.tile_flags[..128]);
    hdr.push_str("};\n\n");

    // Actor definitions
    hdr.push_str("typedef struct { uint8_t sprite_tile; uint8_t is_16x16; uint8_t pal_slot; uint8_t behavior; uint8_t hitbox_w; uint8_t hitbox_h; uint8_t speed; uint8_t gravity; uint8_t jump; uint8_t hp; uint8_t gravity_interval; uint8_t max_fall; } RetroActorDef;\n");
    let actor_count = ir.actors.len().max(1);
    let _ = writeln!(hdr, "#define RETRO_ACTOR_DEF_COUNT {actor_count}");
    hdr.push_str("static const RetroActorDef RETRO_ACTOR_DEFS[RETRO_ACTOR_DEF_COUNT] = {\n");
    for a in &ir.actors {
        let stile = if (a.sprite_tile as usize) < spr_tile_count { a.sprite_tile } else { 1 };
        let is16 = if a.is_16x16 && ((stile as usize) + 3) < spr_tile_count { 1 } else { 0 };
        let _ = writeln!(
            hdr,
            "    {{ {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {} }}, /* {} */",
            stile, is16, a.palette_slot, a.behavior, a.hitbox_w, a.hitbox_h, a.speed, a.gravity, a.jump, a.hp,
            a.gravity_interval, a.max_fall, a.name
        );
    }
    if ir.actors.is_empty() {
        hdr.push_str("    { 1, 0, 0, 0, 8, 8, 2, 1, 5, 3, 4, 4 },\n");
    }
    hdr.push_str("};\n\n");
    hdr.push_str(&console_art::walk_c(&ir, spr_tile_count));

    // Compile all rooms as RLE-compressed full-size maps (up to 64x40) with full tile-coord spawns.
    let room_count = ir.rooms.len();
    let _ = writeln!(hdr, "#define RETRO_ROOM_COUNT {room_count}");
    hdr.push_str("typedef struct { uint8_t actor_def; uint8_t tx; uint8_t ty; } RetroSpawn;\n\n");

    for (ridx, room) in ir.rooms.iter_mut().enumerate() {
        let mut rle = Vec::with_capacity(256);
        let mut i = 0usize;
        while i < room.full_tiles.len() {
            let raw = room.full_tiles[i];
            let val = if raw < 128 { raw } else { 0 };
            let mut run = 1u8;
            while i + (run as usize) < room.full_tiles.len() && run < 255 {
                let nxt = room.full_tiles[i + (run as usize)];
                if (if nxt < 128 { nxt } else { 0 }) != val {
                    break;
                }
                run += 1;
            }
            rle.push(run);
            rle.push(val);
            i += run as usize;
        }
        rle.push(0);
        // Maps share ROM bank 2 with the tiles, and are only read while a room loads.
        let _ = write!(tiles_c, "const uint8_t RETRO_ROOM_{ridx}_MAP[] = {{");
        write_u8_array(&mut tiles_c, &rle);
        tiles_c.push_str("};\n");
        let _ = writeln!(hdr, "extern const uint8_t RETRO_ROOM_{ridx}_MAP[];");

        let spawn_len = room.full_spawns.len().max(1);
        let _ = writeln!(hdr, "#define RETRO_ROOM_{ridx}_SPAWN_COUNT {}", room.full_spawns.len());
        let _ = writeln!(hdr, "static const RetroSpawn RETRO_ROOM_{ridx}_SPAWNS[{spawn_len}] = {{");
        if room.full_spawns.is_empty() {
            hdr.push_str("    { 0, 2, 2 },\n");
        } else {
            for &(aid, stx, sty) in &room.full_spawns {
                let _ = writeln!(hdr, "    {{ {aid}, {stx}, {sty} }},");
            }
        }
        hdr.push_str("};\n");

        // Full-map coordinates have zero offset so warps land on exact (tx, ty) tiles!
        room.offset_x = 0;
        room.offset_y = 0;
    }

    hdr.push_str("static const uint8_t RETRO_ROOM_W[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms {
        let _ = write!(hdr, " {},", r.full_w);
    }
    hdr.push_str(" };\nstatic const uint8_t RETRO_ROOM_H[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms {
        let _ = write!(hdr, " {},", r.full_h);
    }
    fs::write(dir.join("tiles_data.c"), tiles_c).context("writing GBDK tiles_data.c")?;
    hdr.push_str(" };\nstatic const uint8_t * const RETRO_ROOM_MAPS[RETRO_ROOM_COUNT] = {");
    for idx in 0..room_count {
        let _ = write!(hdr, " RETRO_ROOM_{idx}_MAP,");
    }
    hdr.push_str(" };\n");
    hdr.push_str("static const RetroSpawn * const RETRO_ROOM_SPAWNS[RETRO_ROOM_COUNT] = {");
    for idx in 0..room_count {
        let _ = write!(hdr, " RETRO_ROOM_{idx}_SPAWNS,");
    }
    hdr.push_str(" };\n");
    hdr.push_str("static const uint8_t RETRO_ROOM_SPAWN_COUNTS[RETRO_ROOM_COUNT] = {");
    for idx in 0..room_count {
        let _ = write!(hdr, " RETRO_ROOM_{idx}_SPAWN_COUNT,");
    }
    hdr.push_str(" };\n");
    hdr.push_str("const int8_t RETRO_ROOM_MUSIC[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms {
        let _ = write!(hdr, " {},", r.music_index);
    }
    hdr.push_str(" };\n\n");

    // Compact 2-channel music sequencer tables (GB: CH2 pulse + CH3 wave; SMS/GG: SN76489 CH0 + CH1)
    // Each note is stored as 2 bytes: { lut_index, exact_frames } so multi-tempo soundtracks stay
    // 100% rhythm-accurate with zero duration quantization drift.
    let lead_period = |hz: u16| -> u16 {
        if is_sega { freq_to_sms_psg_period(hz) } else { freq_to_gb_pulse_period(hz) }
    };
    let bass_period = |hz: u16| -> u16 {
        if is_sega { freq_to_sms_psg_period(hz) } else { freq_to_gb_wave_period(hz) }
    };
    let mut lead_lut: Vec<u16> = vec![0];
    let mut bass_lut: Vec<u16> = vec![0];
    for track in &ir.music {
        for n in &track.lead {
            let p = lead_period(n.freq_hz);
            if !lead_lut.contains(&p) && lead_lut.len() < 255 {
                lead_lut.push(p);
            }
        }
        for n in &track.bass {
            let p = bass_period(n.freq_hz);
            if !bass_lut.contains(&p) && bass_lut.len() < 255 {
                bass_lut.push(p);
            }
        }
    }
    let lut_to_idx = |lut: &[u16], period: u16| -> u8 {
        if period == 0 {
            return 0;
        }
        lut.iter()
            .enumerate()
            .skip(1)
            .min_by_key(|(_, &p)| (p as i32 - period as i32).abs())
            .map(|(i, _)| i as u8)
            .unwrap_or(0)
    };
    let music_count = ir.music.len();
    let _ = writeln!(hdr, "#define RETRO_MUSIC_COUNT {music_count}");
    let _ = write!(hdr, "static const uint16_t RETRO_LEAD_LUT[{}] = {{", lead_lut.len());
    for p in &lead_lut {
        let _ = write!(hdr, " {p},");
    }
    let _ = write!(hdr, " }};\nstatic const uint16_t RETRO_BASS_LUT[{}] = {{", bass_lut.len());
    for p in &bass_lut {
        let _ = write!(hdr, " {p},");
    }
    hdr.push_str(" };\n");
    for (idx, track) in ir.music.iter().enumerate() {
        let target_buf = if is_sega { &mut hdr } else { &mut bank1_c };
        let storage = if is_sega { "static const" } else { "const" };
        let _ = write!(target_buf, "{storage} uint8_t RETRO_MUSIC_{idx}_LEAD[] = {{");
        if track.lead.is_empty() {
            target_buf.push_str(" 0, 1");
        } else {
            for n in &track.lead {
                let ni = lut_to_idx(&lead_lut, lead_period(n.freq_hz));
                let fr = n.frames.max(1);
                let _ = write!(target_buf, " {ni}, {fr},");
            }
        }
        let _ = write!(target_buf, " }};\n{storage} uint8_t RETRO_MUSIC_{idx}_BASS[] = {{");
        if track.bass.is_empty() {
            target_buf.push_str(" 0, 1");
        } else {
            for n in &track.bass {
                let ni = lut_to_idx(&bass_lut, bass_period(n.freq_hz));
                let fr = n.frames.max(1);
                let _ = write!(target_buf, " {ni}, {fr},");
            }
        }
        target_buf.push_str(" };\n");
        if !is_sega {
            let _ = writeln!(hdr, "extern const uint8_t RETRO_MUSIC_{idx}_LEAD[];");
            let _ = writeln!(hdr, "extern const uint8_t RETRO_MUSIC_{idx}_BASS[];");
        }
    }
    let music_tbl_len = music_count.max(1);
    let _ = writeln!(hdr, "static const uint8_t * const RETRO_MUSIC_LEAD[{music_tbl_len}] = {{");
    if music_count == 0 {
        hdr.push_str("    0,\n");
    } else {
        for i in 0..music_count {
            let _ = writeln!(hdr, "    RETRO_MUSIC_{i}_LEAD,");
        }
    }
    let _ = writeln!(hdr, "}};\nstatic const uint8_t RETRO_MUSIC_LEAD_LEN[{music_tbl_len}] = {{");
    if music_count == 0 {
        hdr.push_str("    0,\n");
    } else {
        for t in &ir.music {
            let _ = writeln!(hdr, "    {},", t.lead.len().min(127));
        }
    }
    let _ = writeln!(hdr, "}};\nstatic const uint8_t * const RETRO_MUSIC_BASS[{music_tbl_len}] = {{");
    if music_count == 0 {
        hdr.push_str("    0,\n");
    } else {
        for i in 0..music_count {
            let _ = writeln!(hdr, "    RETRO_MUSIC_{i}_BASS,");
        }
    }
    let _ = writeln!(hdr, "}};\nstatic const uint8_t RETRO_MUSIC_BASS_LEN[{music_tbl_len}] = {{");
    if music_count == 0 {
        hdr.push_str("    0,\n");
    } else {
        for t in &ir.music {
            let _ = writeln!(hdr, "    {},", t.bass.len().min(127));
        }
    }
    let _ = writeln!(hdr, "}};\nstatic const uint8_t RETRO_MUSIC_LOOPS[{music_tbl_len}] = {{");
    if music_count == 0 {
        hdr.push_str("    0,\n");
    } else {
        for t in &ir.music {
            let _ = writeln!(hdr, "    {},", if t.loop_track { 1 } else { 0 });
        }
    }
    hdr.push_str("};\n\n");

    // Menu metadata
    let (title, subtitle, menu_target, title_music, has_crt_intro, has_voice, item0, item1, item_count) =
        if let Some(m) = ir.menus.first() {
            let i0 = m.items.first().map(|(l, _)| c_esc(l)).unwrap_or_else(|| "NEW GAME".to_string());
            let i1 = m.items.get(1).map(|(l, _)| c_esc(l)).unwrap_or_else(|| "CONTINUE".to_string());
            (
                c_esc(&m.title),
                c_esc(&m.subtitle),
                m.target_room,
                m.music_index,
                if m.intro == "crt_slam" { 1 } else { 0 },
                if !m.intro_voice.is_empty() { 1 } else { 0 },
                i0,
                i1,
                m.items.len().min(2),
            )
        } else {
            (c_esc(&ir.name), "PRESS START".to_string(), 0, -1, 0, 0, "NEW GAME".to_string(), "CONTINUE".to_string(), 0)
        };
    let gameover_music: i8 = ir
        .gameover_menu
        .and_then(|idx| ir.menus.get(idx as usize))
        .map(|m| m.music_index)
        .unwrap_or(-1);
    let victory_music: i8 = ir
        .victory_menu
        .and_then(|idx| ir.menus.get(idx as usize))
        .map(|m| m.music_index)
        .unwrap_or(-1);
    let battle_music: i8 = ir
        .music
        .iter()
        .position(|t| {
            let n = t.name.to_ascii_lowercase();
            n.contains("battle") || n.contains("boss")
        })
        .map(|i| i as i8)
        .unwrap_or(-1);
    let _ = writeln!(hdr, "#define RETRO_START_IS_MENU {}", if ir.start_is_menu { 1 } else { 0 });
    let _ = writeln!(hdr, "#define RETRO_START_INDEX {}", ir.start_index);
    let _ = writeln!(hdr, "#define RETRO_MENU_TITLE \"{title}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_SUBTITLE \"{subtitle}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_TARGET_ROOM {menu_target}");
    let _ = writeln!(hdr, "#define RETRO_MENU_TITLE_MUSIC {title_music}");
    let _ = writeln!(hdr, "#define RETRO_GAMEOVER_MUSIC {gameover_music}");
    if ir.rpg.is_none() {
        let _ = writeln!(hdr, "#define RETRO_VICTORY_MUSIC {victory_music}");
    }
    let _ = writeln!(hdr, "#define RETRO_BATTLE_MUSIC {battle_music}");
    let _ = writeln!(hdr, "#define RETRO_MENU_CRT_INTRO {has_crt_intro}");
    let _ = writeln!(hdr, "#define RETRO_MENU_HAS_VOICE {has_voice}");
    let _ = writeln!(hdr, "#define RETRO_MENU_ITEM_COUNT {item_count}");
    let _ = writeln!(hdr, "#define RETRO_MENU_ITEM_0 \"{item0}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_ITEM_1 \"{item1}\"");
    hdr.push_str("#endif /* !RETRO_DATA_BANK1_DEFS_ONLY */\n\n");

    if !is_sega {
        fs::write(dir.join("data_bank1.c"), bank1_c).context("writing GBDK data_bank1.c")?;
    }
    let rpg_common = if ir.rpg.is_some() {
        hdr.push_str("#include \"rpg_data.h\"\n");
        let common = emit_rpg_parts(dir, chipset, &ir, victory_music)?;
        emit_pictures(dir, chipset, &ir, &mut hdr)?;
        common
    } else {
        hdr.push_str("#define RETRO_HAS_RPG 0\n");
        String::new()
    };

    hdr.push_str("#endif /* VECTRUNE_GBDK_GAME_DATA_H */\n");
    fs::write(dir.join("game_data.h"), hdr).context("writing GBDK game_data.h")?;

    let rules = crate::apps::retro::platformer::rules_c(&ir.rules, "uint8_t", "invuln", "retro_gb_beep()");

    let target_cfg = project.targets.get(&chipset);
    let gbc_double_speed = chipset == Chipset::Gbc
        && target_cfg.and_then(|c| c.get("double_speed")) == Some("true");
    let gbc_speed_stmt = if gbc_double_speed {
        "        cpu_fast();\n"
    } else {
        ""
    };

    // Declarative @Target settings: music_volume, music_duty
    let music_vol: u8 = match target_cfg
        .and_then(|c| c.get("music_volume"))
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("low") => 5,
        Some("medium") | Some("med") => 9,
        Some("high") | Some("loud") => 13,
        Some(num) => num.parse::<u8>().unwrap_or(9).clamp(1, 15),
        None => 9,
    };
    let music_duty: u8 = match target_cfg
        .and_then(|c| c.get("music_duty"))
        .map(|s| s.trim())
    {
        Some("12") | Some("12.5") => 0x00,
        Some("25") => 0x40,
        Some("75") => 0xC0,
        _ => 0x80,
    };
    // Declarative @Target button controls: swap_ab, btn_1, btn_2, menu_button, pause_button
    let swap_ab: u8 = match target_cfg.and_then(|c| c.get("swap_ab")) {
        Some(v) => if v.eq_ignore_ascii_case("true") { 1 } else { 0 },
        None => {
            if chipset == Chipset::Sms {
                let b1 = target_cfg.and_then(|c| c.get("btn_1")).unwrap_or("action");
                if b1.eq_ignore_ascii_case("back") || b1.eq_ignore_ascii_case("menu") { 0 } else { 1 }
            } else {
                0
            }
        }
    };
    let menu_btn_expr: &str = match target_cfg
        .and_then(|c| c.get("menu_button"))
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("b") | Some("btn_2") | Some("button2") | Some("2") => "J_B",
        Some("select") => "J_SELECT",
        Some("start") => "J_START",
        _ => {
            let b2 = target_cfg
                .and_then(|c| c.get("btn_2"))
                .map(|s| s.to_ascii_lowercase());
            if chipset == Chipset::Sms || b2.as_deref() == Some("menu") {
                "J_B"
            } else {
                "J_START"
            }
        }
    };
    let pause_btn_expr: &str = match target_cfg
        .and_then(|c| c.get("pause_button"))
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("none") | Some("pause") | Some("console") => "0",
        Some("start") => "J_START",
        Some("select") => "J_SELECT",
        // Sega pads have no Select, and GBDK reports J_SELECT alongside button 2, so it must not pause.
        _ => match chipset {
            Chipset::Sms => "0",
            Chipset::Gg => "J_START",
            _ => "J_SELECT",
        },
    };

    let has_platformer = u8::from(ir.actors.iter().any(|a| a.behavior == BEHAV_PLATFORMER_PLAYER));
    let has_rules = u8::from([&rules.hazard, &rules.stomp, &rules.touch].iter().any(|r| !r.trim().is_empty()));
    // On Sega consoles GBDK reports J_SELECT alongside button 2, which would move and pick at once.
    let title_move =
        if matches!(chipset, Chipset::Sms | Chipset::Gg) { "J_UP | J_DOWN" } else { "J_UP | J_DOWN | J_SELECT" };
    let is_color = (chipset == Chipset::Gbc) as u8;
    let main_c = format!(
        r#"/* Auto-generated by Vectrune Retro — GBDK-2020 ({display}) */
#include <stdint.h>
#define RETRO_GB_MUSIC_VOL  {music_vol}u
#define RETRO_GB_MUSIC_DUTY 0x{music_duty:02X}u
#define RETRO_GB_SWAP_AB {swap_ab}
#define RETRO_GB_COLOR {is_color}
#define RETRO_GB_TITLE_MOVE ({title_move})
/* 0 drops the platformer physics, which a full RPG has no room for in the 16 KB Bank 0. */
#define RETRO_HAS_PLATFORMER {has_platformer}
#define RETRO_HAS_TOUCH_RULES {has_rules}
#define RETRO_GB_MENU_BTN {menu_btn_expr}
#define RETRO_GB_PAUSE_BTN {pause_btn_expr}
#include "retro_hal_gb.c"
#include "game_data.h"

/* An RPG's engine sits in other ROM banks and files, and shares what is not static. */
#if RETRO_HAS_RPG
#define RETRO_SHARED
#else
#define RETRO_SHARED static
#define MAX_ENTITIES 20
typedef struct {{ uint8_t active; uint8_t def; uint16_t x; uint16_t y; uint16_t base_y; int8_t vx; int8_t vy; uint8_t grounded; }} Entity;
#endif
#define COLL_SOLID   0x{coll_solid:02X}
#define COLL_HAZARD  0x{coll_hazard:02X}
#define COLL_ONE_WAY 0x04
#define BEHAV_PLATFORMER_PLAYER {behav_plat}
#define BEHAV_TOPDOWN_PLAYER    {behav_top}

static uint8_t grav_tick = 0;
RETRO_SHARED Entity entities[MAX_ENTITIES];
static uint8_t entity_count = 0;
RETRO_SHARED uint8_t current_room = 0;
static uint8_t cur_map[2560];
static uint16_t row_offsets[64];
static uint8_t cur_w = 20, cur_h = 17, cam_x = 0, cam_y = 0, pad_x = 0, pad_y = 1;
/* 0=title, 1=play, 2=gameover, 3=victory */
static uint8_t screen_mode = RETRO_START_IS_MENU ? 0 : 1;
static uint8_t title_phase = 0, title_timer = 0, title_cursor = 0, voice_timer = 0;
static volatile uint8_t paused = 0;
static uint8_t player_hp = 3, invuln = 0, prev_pad = 0, frame_count = 0;
static uint16_t spawn_x = 16, spawn_y = 64, score = 0, hud_score = 0;
static uint8_t hud_hp = 0, level_req = 0; /* level_req is set by rules: 1 = next level, 2 + n = room n */
static volatile uint8_t music_lock = 0;
static int8_t current_track = -1;
static uint8_t lead_idx = 0, lead_left = 1, lead_done = 0;
static uint8_t bass_idx = 0, bass_left = 1, bass_done = 0;

RETRO_SHARED void select_music(int8_t track_id) {{
    if (track_id == current_track && !lead_done) {{
        return;
    }}
    music_lock = 1;
    current_track = track_id;
    lead_idx = 0; lead_left = 1; lead_done = 0;
    bass_idx = 0; bass_left = 1; bass_done = 0;
    if (track_id < 0 || track_id >= RETRO_MUSIC_COUNT) {{
        retro_gb_music_lead(0);
        retro_gb_music_bass(0);
    }}
    music_lock = 0;
}}

static void step_music_notes(void) {{
    uint8_t t;
#if defined(SEGA)
    if (retro_sms_sfx_timer > 0) {{
        if (--retro_sms_sfx_timer == 0) {{
            PSG = 0xDFu;
            PSG = 0xFFu;
        }}
    }}
#endif
    if (music_lock || paused || current_track < 0 || current_track >= RETRO_MUSIC_COUNT) {{
        return;
    }}
    t = (uint8_t)current_track;
    if (!lead_done && RETRO_MUSIC_LEAD_LEN[t] > 0) {{
        if (--lead_left == 0) {{
            if (lead_idx >= RETRO_MUSIC_LEAD_LEN[t]) {{
                if (RETRO_MUSIC_LOOPS[t]) {{
                    lead_idx = 0;
                }} else {{
                    retro_gb_music_lead(0);
                    lead_done = 1;
                }}
            }}
            if (!lead_done) {{
                const uint8_t *p = &RETRO_MUSIC_LEAD[t][(uint16_t)lead_idx << 1];
                retro_gb_music_lead(RETRO_LEAD_LUT[p[0]]);
                lead_left = p[1];
                ++lead_idx;
            }}
        }}
    }}
    if (!bass_done && RETRO_MUSIC_BASS_LEN[t] > 0) {{
        if (--bass_left == 0) {{
            if (bass_idx >= RETRO_MUSIC_BASS_LEN[t]) {{
                if (RETRO_MUSIC_LOOPS[t]) {{
                    bass_idx = 0;
                }} else {{
                    retro_gb_music_bass(0);
                    bass_done = 1;
                }}
            }}
            if (!bass_done) {{
                const uint8_t *p = &RETRO_MUSIC_BASS[t][(uint16_t)bass_idx << 1];
                retro_gb_music_bass(RETRO_BASS_LUT[p[0]]);
                bass_left = p[1];
                ++bass_idx;
            }}
        }}
    }}
}}

/* VBlank handler. Notes live in bank 1, but a room load may have bank 2 mapped. */
static void step_music(void) {{
#if RETRO_MAPS_ALWAYS_MAPPED
    step_music_notes();
#else
    uint8_t saved = CURRENT_BANK;
    SWITCH_ROM(1);
    step_music_notes();
    SWITCH_ROM(saved);
#endif
}}

/* Colors of the room's tiles, which pictures borrow. */
static void room_palettes(void) {{
#if defined(SEGA)
    uint8_t i;
    for (i = 0; i < 12; ++i) set_palette_entry(0, (uint8_t)(i + 4), RETRO_ROOM_PAL[i]);
#elif RETRO_GB_COLOR
    if (_cpu == CGB_TYPE) set_bkg_palette(1, 7, RETRO_ROOM_PAL);
#endif
}}

#if RETRO_HAS_RPG
static void draw_hud(void);
{rpg_common}
#if RPG_PIC_N
/* The picture on screen (255: none), and where its animation is. */
static uint8_t pic_on = 255, pic_row = 0, pic_beat = 0, pic_wait = 0;
static const uint8_t *pic_moves, *pic_at;

static void pic_cells(uint8_t row, uint8_t rows, const uint8_t *map) {{
#if defined(SEGA)
    set_tile_map(0, row, RETRO_SCR_W, rows, map);
#else
    set_bkg_tiles(0, row, RETRO_SCR_W, rows, map);
#endif
}}
/* Called with the home bank mapped. */
void rpgb_picture(uint8_t n, uint8_t row) {{
    const uint8_t *d = RPG_PICS[n].data;
    uint8_t tiles = RPG_PICS[n].tiles;
#if defined(SEGA)
    uint8_t i, first = (tiles < 128) ? tiles : 128;
#endif
    DISPLAY_OFF;
    RPG_BANK(RPG_PICS[n].bank);
#if defined(SEGA)
    for (i = 4; i < 16; ++i) {{ set_palette_entry(0, i, *(const uint16_t *)d); d += 2; }}
    set_native_tile_data(384, first, d); /* above the sprites: the tile map sits at 192 */
    d += (uint16_t)first << 5;
    if (tiles > 128) {{ set_native_tile_data(96, (uint8_t)(tiles - 128), d); d += (uint16_t)(uint8_t)(tiles - 128) << 5; }}
#else
#if RETRO_GB_COLOR
    if (_cpu == CGB_TYPE) set_bkg_palette(1, 6, (const palette_color_t *)d);
    d += 48;
#endif
    /* The window tiles stay at 128 to 144 (see look::around_windows). */
    set_bkg_data(96, (tiles < 32) ? tiles : 32, d);
    if (tiles > 32) set_bkg_data(145, (tiles < 143) ? (uint8_t)(tiles - 32) : 111, d + 32 * 16);
    if (tiles > 143) set_bkg_data(1, (uint8_t)(tiles - 143), d + 143 * 16);
    d += (uint16_t)tiles << 4;
#endif
    pic_cells(row, RPG_PICS[n].rows, d);
    d += (uint16_t)RETRO_SCR_W * RPG_PICS[n].rows;
#if defined(SEGA)
    d += (uint16_t)RETRO_SCR_W * RPG_PICS[n].rows;
#elif RETRO_GB_COLOR
    if (_cpu == CGB_TYPE) {{ VBK_REG = 1; pic_cells(row, RPG_PICS[n].rows, d); VBK_REG = 0; }}
    d += (uint16_t)RETRO_SCR_W * RPG_PICS[n].rows;
#endif
    RPG_BANK_HOME();
    DISPLAY_ON;
    pic_on = n;
    pic_row = row;
    pic_beat = 1;
    pic_wait = 30;
    pic_moves = pic_at = d;
}}
/* Swaps a few moving cells a frame, then rests until the next beat. */
void rpgb_picture_step(void) {{
    uint8_t n;
    const uint8_t *d = pic_at, *c;
    if (pic_on == 255) return;
    if (pic_wait) --pic_wait;
    RPG_BANK(RPG_PICS[pic_on].bank);
    if (*d == 255) {{
        if (!pic_wait) {{ pic_wait = 30; pic_beat ^= 1; d = pic_moves; }}
    }} else for (n = 0; n < 8 && *d != 255; ++n) {{
        c = d + 2 + (pic_beat << 1);
#if defined(SEGA)
        set_tile_map(d[1], (uint8_t)(pic_row + d[0]), 1, 1, c);
#else
        set_bkg_tiles(d[1], (uint8_t)(pic_row + d[0]), 1, 1, c);
#if RETRO_GB_COLOR
        if (_cpu == CGB_TYPE) {{ VBK_REG = 1; set_bkg_tiles(d[1], (uint8_t)(pic_row + d[0]), 1, 1, c + 1); VBK_REG = 0; }}
#endif
#endif
        d += 6;
    }}
    pic_at = d;
    RPG_BANK_HOME();
}}
/* Blanks the screen and brings back the room tiles that shared space with the picture. */
static void pic_off(void) {{
#if defined(SEGA)
    uint8_t bank = MAP_FRAME2;
#else
    uint8_t bank = CURRENT_BANK;
#endif
    if (pic_on == 255) return;
    pic_on = 255;
#if defined(SEGA)
    /* The other map calls write tile numbers only, and leave the mirror and page bits alone. */
    {{
        static const uint8_t blank[RETRO_SCR_W * 2] = {{ 0 }};
        uint8_t r;
        for (r = 0; r < RETRO_SCR_H; ++r) set_tile_map(0, r, RETRO_SCR_W, 1, blank);
    }}
#endif
    retro_gb_clear_screen();
    RPG_BANK(2);
#if defined(SEGA)
#if RETRO_GB_BG_COUNT > 96
    set_bkg_native_data(96, RETRO_GB_BG_COUNT - 96, RETRO_GB_BG_TILES + 96 * 32);
#endif
#else
#if RETRO_GB_BG_COUNT > 96
    set_bkg_data(96, RETRO_GB_BG_COUNT - 96, RETRO_GB_BG_TILES + 96 * 16);
#endif
    set_bkg_data(1, 17, RETRO_GB_BG_TILES + 16);
#endif
    RPG_BANK(bank); /* the caller's own code may be in it */
    room_palettes();
}}
#else
#define pic_off()
#endif
#endif

static void fmt3(char *d, uint16_t v) {{
    if (v > 999) v = 999;
    d[2] = (char)('0' + (v % 10)); v /= 10;
    d[1] = (char)('0' + (v % 10)); v /= 10;
    d[0] = (char)('0' + (v % 10));
}}

static void fmt4(char *d, uint16_t v) {{
    if (v > 9999) v = 9999;
    d[3] = (char)('0' + (v % 10)); v /= 10;
    d[2] = (char)('0' + (v % 10)); v /= 10;
    d[1] = (char)('0' + (v % 10)); v /= 10;
    d[0] = (char)('0' + (v % 10));
}}

static void fmt2(char *d, uint8_t v) {{
    if (v > 99) v = 99;
    d[1] = (char)('0' + (v % 10));
    d[0] = (char)('0' + (v / 10));
}}

static void print_centered(uint8_t row, const char *s) {{
    uint8_t len = 0;
    while (s[len] != '\0' && len < RETRO_SCR_W) ++len;
    retro_gb_print_text((uint8_t)((RETRO_SCR_W - len) >> 1), row, s);
}}

static void draw_hline(uint8_t row, uint8_t ch) {{
    uint8_t buf[32];
    uint8_t i;
    if (row >= RETRO_SCR_H) return;
    for (i = 0; i < RETRO_SCR_W; ++i) buf[i] = ch;
    set_bkg_tiles(0, row, RETRO_SCR_W, 1, buf);
    retro_gb_text_palette(0, row, RETRO_SCR_W);
}}

/* The Game Boy's lighter sprite palette, for fighters in front of a dark backdrop. */
static uint8_t sprite_light = 0;
#if RETRO_GB_COLOR
#define SPR_PAL(n) RETRO_SPR_PAL_OF[(uint8_t)(n)] /* each 8x8 part has its own palette */
#else
#define SPR_PAL(n) pal
#endif

static void draw_actor_sprite(uint8_t x, uint8_t y, uint8_t tile, uint8_t pal, uint8_t is16) {{
    pal = sprite_light;
    if (is16) {{
        uint8_t dx = (x >= 4) ? (uint8_t)(x - 4) : 0;
        uint8_t dy = (y >= 8) ? (uint8_t)(y - 8) : 0;
        retro_gb_oam_sprite(dx, dy, tile, SPR_PAL(tile));
        retro_gb_oam_sprite((uint8_t)(dx + 8), dy, (uint8_t)(tile + 1), SPR_PAL(tile + 1));
        retro_gb_oam_sprite(dx, (uint8_t)(dy + 8), (uint8_t)(tile + 2), SPR_PAL(tile + 2));
        retro_gb_oam_sprite((uint8_t)(dx + 8), (uint8_t)(dy + 8), (uint8_t)(tile + 3), SPR_PAL(tile + 3));
    }} else {{
        retro_gb_oam_sprite(x, y, tile, SPR_PAL(tile));
    }}
}}

RETRO_SHARED uint8_t tile_flags_at(uint16_t px, uint16_t py) {{
    uint8_t tx = (uint8_t)(px >> 3), ty = (uint8_t)(py >> 3);
    uint8_t t;
    if (tx >= cur_w || ty >= cur_h || ty >= 64) return COLL_SOLID;
    t = cur_map[row_offsets[ty] + tx];
    return (t < 128) ? RETRO_TILE_FLAGS[t] : 0;
}}

/* A row of room tiles, and their palettes on the Game Boy Color. */
static void room_row(uint8_t row, const uint8_t *tiles) {{
    set_bkg_tiles(0, row, RETRO_SCR_W, 1, tiles);
#if RETRO_GB_COLOR
    if (_cpu == CGB_TYPE) {{
        uint8_t pal[RETRO_SCR_W], i;
        for (i = 0; i < RETRO_SCR_W; ++i) pal[i] = RETRO_TILE_PAL[tiles[i] & 127];
        VBK_REG = 1;
        set_bkg_tiles(0, row, RETRO_SCR_W, 1, pal);
        VBK_REG = 0;
    }}
#endif
}}

static void draw_viewport(void) {{
    uint8_t sy, sx;
    if (pad_x == 0 && pad_y == 1 && (uint8_t)(cam_x + RETRO_SCR_W) <= cur_w && (uint8_t)(cam_y + RETRO_VIEW_H) <= cur_h) {{
        /* Fast path for scrolling rooms: zero multiplies and zero row buffer copies */
        uint16_t off = row_offsets[cam_y] + cam_x;
        for (sy = 1; sy < RETRO_SCR_H; ++sy) {{
            room_row(sy, &cur_map[off]);
            off += cur_w;
        }}
        return;
    }}
    {{
        uint8_t row_buf[32];
        for (sy = 1; sy < RETRO_SCR_H; ++sy) {{
            if (sy >= pad_y && (uint8_t)(cam_y + (sy - pad_y)) < cur_h) {{
                uint8_t my = (uint8_t)(cam_y + (sy - pad_y));
                uint16_t roff = row_offsets[my];
                for (sx = 0; sx < RETRO_SCR_W; ++sx) {{
                    if (sx >= pad_x && (uint8_t)(cam_x + (sx - pad_x)) < cur_w) {{
                        row_buf[sx] = cur_map[roff + (uint8_t)(cam_x + (sx - pad_x))];
                    }} else {{
                        row_buf[sx] = 0;
                    }}
                }}
            }} else {{
                for (sx = 0; sx < RETRO_SCR_W; ++sx) row_buf[sx] = 0;
            }}
            room_row(sy, row_buf);
        }}
    }}
}}

static void update_camera_for(uint16_t px, uint16_t py, uint8_t force_draw) {{
    uint8_t ncx = 0, ncy = 0;
    uint8_t ptx = (uint8_t)(px >> 3), pty = (uint8_t)(py >> 3);
    if (cur_w > RETRO_SCR_W) {{
        uint8_t half_w = (uint8_t)(RETRO_SCR_W >> 1);
        ncx = (ptx > half_w) ? (uint8_t)(ptx - half_w) : 0;
        if (ncx > (uint8_t)(cur_w - RETRO_SCR_W)) ncx = (uint8_t)(cur_w - RETRO_SCR_W);
    }}
    if (cur_h > RETRO_VIEW_H) {{
        uint8_t half_h = (uint8_t)(RETRO_VIEW_H >> 1);
        ncy = (pty > half_h) ? (uint8_t)(pty - half_h) : 0;
        if (ncy > (uint8_t)(cur_h - RETRO_VIEW_H)) ncy = (uint8_t)(cur_h - RETRO_VIEW_H);
    }}
    if (force_draw || ncx != cam_x || ncy != cam_y) {{
        cam_x = ncx;
        cam_y = ncy;
        draw_viewport();
    }}
}}

static void load_room_map(uint8_t rid) {{
    const uint8_t *rle = RETRO_ROOM_MAPS[rid];
    uint16_t idx = 0, total, roff = 0;
    uint8_t r;
    cur_w = RETRO_ROOM_W[rid];
    cur_h = RETRO_ROOM_H[rid];
    for (r = 0; r < cur_h && r < 64; ++r) {{
        row_offsets[r] = roff;
        roff += cur_w;
    }}
    pad_x = (cur_w < RETRO_SCR_W) ? (uint8_t)((RETRO_SCR_W - cur_w) >> 1) : 0;
    pad_y = (cur_h < RETRO_VIEW_H) ? (uint8_t)(1 + ((RETRO_VIEW_H - cur_h) >> 1)) : 1;
    total = (uint16_t)cur_w * (uint16_t)cur_h;
    if (total > 2560) total = 2560;
#if RETRO_HAS_RPG
    RPG_BANK(2);
#elif !RETRO_MAPS_ALWAYS_MAPPED
    SWITCH_ROM(2);
#endif
    while (*rle != 0 && idx < total) {{
        uint8_t cnt = *rle++;
        uint8_t t = *rle++;
        while (cnt-- && idx < total) cur_map[idx++] = t;
    }}
#if RETRO_HAS_RPG
    RPG_BANK_HOME();
#elif !RETRO_MAPS_ALWAYS_MAPPED
    SWITCH_ROM(1);
#endif
    while (idx < total) cur_map[idx++] = 0;
}}

static void draw_hud(void) {{
#if RETRO_HAS_RPG
    draw_hline(0, 0x20);
    if (paused) {{
        print_centered(0, "PAUSED [SEL]PLAY");
    }} else {{
        rpg_hud(0);
    }}
#else
    char buf[21];
    uint8_t hx = (uint8_t)((RETRO_SCR_W - 20u) >> 1);
    draw_hline(0, 0x20);
    buf[0]='H'; buf[1]='P'; buf[2]=':'; buf[3]=(char)('0'+(player_hp%10));
    buf[4]=' '; buf[5]='S'; buf[6]='C'; buf[7]=':'; fmt4(&buf[8], score);
    buf[12]='\0';
    retro_gb_print_text((uint8_t)(hx + 1), 0, buf);
    hud_score = score; hud_hp = player_hp;
#endif
}}

RETRO_SHARED void load_room(uint8_t room_id, int16_t at_x, int16_t at_y);
#if defined(__TARGET_sms)
#define RETRO_START_TEXT "PRESS BUTTON 1"
#else
#define RETRO_START_TEXT "PRESS START"
#endif

#ifndef RPG_TITLE_LOAD
#define RPG_TITLE_LOAD(label) (label)
#endif
#if RETRO_HAS_RPG
#define RETRO_CURSOR "\017"
#else
#define RETRO_CURSOR ">"
#endif
static void draw_title_stage(uint8_t st) {{
    uint8_t cx = (uint8_t)(RETRO_SCR_W << 2);
    uint8_t uy = (uint8_t)((RETRO_SCR_H - 18u) >> 1);
    uint8_t ux = (uint8_t)((RETRO_SCR_W - 20u) >> 1);
    retro_gb_clear_screen();
    retro_gb_oam_begin();
#if RETRO_HAS_RPG
    if (st < 2) rpg_panel(0, (uint8_t)(uy + (st ? 5 : 7)), RETRO_SCR_W, st ? 8 : 4);
#else
    if (st == 0) {{
        draw_hline((uint8_t)(uy + 8), '=');
    }} else if (st == 1) {{
        draw_hline((uint8_t)(uy + 5), '=');
        draw_hline((uint8_t)(uy + 12), '=');
    }}
#endif
    else {{
#if RETRO_HAS_RPG
        rpg_panel(0, (uint8_t)(uy + 1), RETRO_SCR_W, 16);
#else
        draw_hline((uint8_t)(uy + 1), '=');
        draw_hline((uint8_t)(uy + 16), '=');
#endif
        print_centered((uint8_t)(uy + 3), RETRO_MENU_TITLE);
        draw_actor_sprite((uint8_t)(cx - 16), (uint8_t)((uy + 7) << 3), RETRO_ACTOR_DEFS[0].sprite_tile, RETRO_ACTOR_DEFS[0].pal_slot, RETRO_ACTOR_DEFS[0].is_16x16);
        if (RETRO_ACTOR_DEF_COUNT > 1) {{
            draw_actor_sprite((uint8_t)(cx + 8), (uint8_t)((uy + 7) << 3), RETRO_ACTOR_DEFS[1].sprite_tile, RETRO_ACTOR_DEFS[1].pal_slot, RETRO_ACTOR_DEFS[1].is_16x16);
        }}
        if (st >= 3) {{
            print_centered((uint8_t)(uy + 10), RETRO_MENU_SUBTITLE);
            if (RETRO_MENU_ITEM_COUNT >= 2) {{
                retro_gb_print_text((uint8_t)(ux + 5), (uint8_t)(uy + 12), (title_cursor == 0) ? RETRO_CURSOR : " ");
                retro_gb_print_text((uint8_t)(ux + 7), (uint8_t)(uy + 12), RETRO_MENU_ITEM_0);
                retro_gb_print_text((uint8_t)(ux + 5), (uint8_t)(uy + 13), (title_cursor == 1) ? RETRO_CURSOR : " ");
                retro_gb_print_text((uint8_t)(ux + 7), (uint8_t)(uy + 13), RPG_TITLE_LOAD(RETRO_MENU_ITEM_1));
            }} else {{
                print_centered((uint8_t)(uy + 12), "> " RETRO_START_TEXT);
            }}
#if defined(__TARGET_sms)
            print_centered((uint8_t)(uy + 15), "D-PAD + 1 ACT  2 MENU");
#else
            print_centered((uint8_t)(uy + 15), "D-PAD + A ACTION");
#endif
        }}
    }}
    retro_gb_oam_end();
}}

static void load_menu(void) {{
    screen_mode = 0;
#if RETRO_HAS_RPG
    title_cursor = rpg_load();
#else
    title_cursor = 0;
#endif
    if (RETRO_MENU_CRT_INTRO) {{
        title_phase = 0; title_timer = 0;
        select_music(-1);
        retro_gb_sfx(0);
        draw_title_stage(0);
    }} else {{
        title_phase = 3;
        select_music(RETRO_MENU_TITLE_MUSIC);
        draw_title_stage(3);
    }}
}}

static void load_end_screen(uint8_t mode, const char *title) {{
    screen_mode = mode;
    select_music((mode == 3) ? RETRO_VICTORY_MUSIC : RETRO_GAMEOVER_MUSIC);
    retro_gb_clear_screen();
    retro_gb_oam_begin();
    retro_gb_oam_end();
#if RETRO_HAS_RPG
    rpg_panel(0, 4, RETRO_SCR_W, 9);
#endif
    print_centered(6, title);
    print_centered(10, RETRO_START_TEXT);
}}

{topdown_step}
{enemy_step}
RETRO_SHARED void draw_actors(void) {{
    uint8_t i;
    const Entity *e = entities;
    int16_t ox = ((int16_t)pad_x - (int16_t)cam_x) << 3, oy = ((int16_t)pad_y - (int16_t)cam_y) << 3;
    retro_gb_oam_begin();
    for (i = 0; i < entity_count; ++i, ++e) {{
        const RetroActorDef *def;
        int16_t sx, sy;
        if (!e->active) continue;
        sx = (int16_t)e->x + ox;
        sy = (int16_t)e->y + oy;
        if (sx < 0 || sx >= ((int16_t)RETRO_SCR_W << 3) || sy < 8 || sy >= ((int16_t)RETRO_SCR_H << 3)) continue;
        def = &RETRO_ACTOR_DEFS[e->def];
#if RETRO_HAS_RPG
        if (rpg_hidden(def->is_16x16 ? (int16_t)(sy - 8) : sy)) continue;
#endif
        draw_actor_sprite((uint8_t)sx, (uint8_t)sy, (def->behavior == BEHAV_TOPDOWN_PLAYER || def->behavior == BEHAV_PLATFORMER_PLAYER)
            ? walk_tile(e->def, (prev_pad & (J_UP | J_DOWN | J_LEFT | J_RIGHT)) != 0) : def->sprite_tile, def->pal_slot, def->is_16x16);
    }}
    retro_gb_oam_end();
}}

#if RETRO_HAS_RPG
void rpgb_print(uint8_t col, uint8_t row, const char *s) {{ retro_gb_print_text(col, row, s); }}
void rpgb_tile(uint8_t col, uint8_t row, uint8_t tile) {{
    set_bkg_tiles(col, row, 1, 1, &tile);
#if RETRO_GB_COLOR
    if (_cpu == CGB_TYPE) {{ VBK_REG = 1; set_bkg_tiles(col, row, 1, 1, &RETRO_TILE_PAL[tile & 127]); VBK_REG = 0; }}
#endif
}}
uint8_t rpgb_tile_under(uint16_t x, uint16_t y) {{ return cur_map[row_offsets[(uint8_t)(y >> 3)] + (uint8_t)(x >> 3)]; }}
void rpgb_clear(void) {{ pic_off(); retro_gb_clear_screen(); }}
void rpgb_oam_begin(void) {{ retro_gb_oam_begin(); }}
/* draw_actor_sprite takes the map position a 16x16 character stands on. */
void rpgb_sprite(int16_t x, int16_t y, uint8_t tile, uint8_t is16, uint8_t pal) {{
    if (is16) {{ x += 4; y += 8; }}
    sprite_light = 0x10;
    draw_actor_sprite((uint8_t)x, (uint8_t)y, tile, pal, is16);
    sprite_light = 0;
}}
void rpgb_oam_end(void) {{ retro_gb_oam_end(); }}
void rpgb_beep(void) {{ retro_gb_sfx(0); }}
void rpgb_redraw(void) {{ pic_off(); draw_viewport(); draw_hud(); }}
int16_t rpgb_screen_y(int16_t y) {{ return (int16_t)(y - ((int16_t)cam_y << 3) + ((int16_t)pad_y << 3)); }}
/* Dialog text fills banks 6 and 7, so a line is copied before it is drawn. */
const char *rpgb_line(uint16_t n) {{
    static char line[RPG_LINE_SIZE];
    uint16_t at = RPG_LINE_AT[n];
    const uint8_t *src = &RPG_TEXT_6[at];
    uint8_t i;
    if (at & 0x4000) {{ src = &RPG_TEXT_7[at & 0x3FFF]; RPG_BANK(7); }} else RPG_BANK(6);
    for (i = 0; i < RPG_LINE_SIZE - 1 && src[i]; ++i) line[i] = (char)src[i];
    line[i] = 0;
    RPG_BANK_HOME();
    return line;
}}
/* Cartridge RAM. On Sega consoles it covers the switched ROM bank, so nothing else may run. */
void rpgb_battery(uint8_t *cart, uint8_t *ram, uint16_t n, uint8_t store) {{
    disable_interrupts();
    ENABLE_RAM;
    if (store) {{ while (n) {{ *cart++ = *ram++; --n; }} }}
    else {{ while (n) {{ *ram++ = *cart++; --n; }} }}
    DISABLE_RAM;
    enable_interrupts();
}}
void rpgb_end(uint8_t won) {{
    pic_off();
    if (won == 2) {{ load_menu(); return; }}
    if (won) load_end_screen(3, "VICTORY!"); else load_end_screen(2, "GAME OVER");
}}
#endif

RETRO_SHARED void load_room(uint8_t room_id, int16_t at_x, int16_t at_y) {{
    uint8_t i, count;
    const RetroSpawn *sp;
    uint16_t px = 16, py = 16;
    current_room = (room_id < RETRO_ROOM_COUNT) ? room_id : 0;
    select_music(RETRO_ROOM_MUSIC[current_room]);
    screen_mode = 1;
    load_room_map(current_room);
    for (i = 0; i < MAX_ENTITIES; ++i) {{ entities[i].active = 0; entities[i].def = 255; }}
    count = RETRO_ROOM_SPAWN_COUNTS[current_room];
    entity_count = (count < MAX_ENTITIES) ? count : MAX_ENTITIES;
    sp = RETRO_ROOM_SPAWNS[current_room];
    for (i = 0; i < entity_count; ++i) {{
        uint8_t d = sp[i].actor_def;
        entities[i].active = 1;
        entities[i].def = d;
        entities[i].x = (uint16_t)sp[i].tx << 3;
        entities[i].y = (uint16_t)sp[i].ty << 3;
        entities[i].vx = 0; entities[i].vy = 0; entities[i].grounded = 0;
#if !RETRO_HAS_RPG
        entities[i].base_y = entities[i].y;
        if (IS_ENEMY(d)) {{ entities[i].vx = 1; entities[i].vy = 1; }}
#endif
        if (RETRO_ACTOR_DEFS[d].behavior == BEHAV_PLATFORMER_PLAYER ||
            RETRO_ACTOR_DEFS[d].behavior == BEHAV_TOPDOWN_PLAYER) {{
            if (at_x >= 0 && at_y >= 0) {{ entities[i].x = (uint16_t)at_x; entities[i].y = (uint16_t)at_y; }}
            spawn_x = entities[i].x; spawn_y = entities[i].y;
            px = entities[i].x; py = entities[i].y;
            if (player_hp == 0) player_hp = RETRO_ACTOR_DEFS[d].hp;
        }}
    }}
#if RETRO_HAS_RPG
    pic_off();
    retro_gb_oam_begin(); retro_gb_oam_end();
    rpg_room_entered(at_x, at_y);
#endif
    update_camera_for(px, py, 1);
    draw_hud();
}}

static void step_gameplay(uint8_t pad, uint8_t pressed) {{
    uint8_t i, j;
    uint16_t max_px = (uint16_t)cur_w << 3;
    uint16_t max_py = (uint16_t)cur_h << 3;
#if RETRO_HAS_RPG
    uint8_t hero = 255;
    ++frame_count;
    if (rpg_frame(pressed)) return;
#else
    ++frame_count;
#endif
    if (invuln > 0) --invuln;
    for (i = 0; i < entity_count; ++i) {{
        const RetroActorDef *def;
        if (!entities[i].active) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        if (RETRO_HAS_PLATFORMER && def->behavior == BEHAV_PLATFORMER_PLAYER) {{
            uint8_t pbw = def->hitbox_w ? def->hitbox_w : 8, pbh = def->hitbox_h ? def->hitbox_h : 8;
            uint8_t pspd = def->speed ? def->speed : 1;
            if ((pad & J_LEFT) && entities[i].x >= pspd) {{
                uint16_t c = entities[i].x - pspd;
                if (!(tile_flags_at(c, entities[i].y + 1) & COLL_SOLID) &&
                    !(tile_flags_at(c, entities[i].y + pbh - 2) & COLL_SOLID)) entities[i].x = c;
            }}
            if ((pad & J_RIGHT) && entities[i].x + pbw + pspd <= max_px) {{
                uint16_t c = entities[i].x + pspd;
                if (!(tile_flags_at(c + pbw - 1, entities[i].y + 1) & COLL_SOLID) &&
                    !(tile_flags_at(c + pbw - 1, entities[i].y + pbh - 2) & COLL_SOLID)) entities[i].x = c;
            }}
            if ((pressed & J_A) && entities[i].grounded) {{ entities[i].vy = -(int8_t)def->jump; entities[i].grounded = 0; }}
            if (++grav_tick >= (def->gravity_interval ? def->gravity_interval : 1)) {{
                grav_tick = 0;
                if (entities[i].vy < (int8_t)(def->max_fall ? def->max_fall : 4)) entities[i].vy += (def->gravity ? def->gravity : 1);
            }}
            if (entities[i].vy >= 0) {{
                uint16_t ny = entities[i].y + (uint16_t)entities[i].vy;
                uint16_t top = (ny + pbh) & (uint16_t)0xFFF8u;
                uint8_t under = tile_flags_at(entities[i].x + 1, ny + pbh) | tile_flags_at(entities[i].x + pbw - 2, ny + pbh);
                /* One-way tiles only catch feet that were above them. */
                if ((under & COLL_SOLID) || ((under & COLL_ONE_WAY) && entities[i].y + pbh <= top)) {{
                    entities[i].y = top - pbh;
                    entities[i].vy = 0; entities[i].grounded = 1;
                }} else {{
                    entities[i].y = ny; entities[i].grounded = 0;
                }}
            }} else {{
                /* Unsigned rise distance: SDCC's z80 backend drops the sign extension of a negative int8_t here. */
                uint8_t rise = (uint8_t)(0u - (uint8_t)entities[i].vy);
                uint16_t ny = (entities[i].y > rise) ? (uint16_t)(entities[i].y - rise) : 0;
                if ((tile_flags_at(entities[i].x + 1, ny) & COLL_SOLID) ||
                    (tile_flags_at(entities[i].x + pbw - 2, ny) & COLL_SOLID)) {{
                    entities[i].vy = 0;
                }} else {{
                    entities[i].y = ny;
                }}
                entities[i].grounded = 0;
            }}
            update_camera_for(entities[i].x, entities[i].y, 0);
        }} else if (def->behavior == BEHAV_TOPDOWN_PLAYER) {{
            uint8_t moved = step_topdown(&entities[i], def, pad & J_LEFT, pad & J_RIGHT, pad & J_UP, pad & J_DOWN);
            if (moved) {{
                update_camera_for(entities[i].x, entities[i].y, 0);
            }}
#if RETRO_HAS_RPG
            hero = i;
#endif
        }}
        if (def->behavior != BEHAV_PLATFORMER_PLAYER && def->behavior != BEHAV_TOPDOWN_PLAYER) {{
#if !RETRO_HAS_RPG
            if (IS_ENEMY(entities[i].def)) step_enemy(&entities[i], def);
#endif
            continue;
        }}
#if RETRO_HAS_TOUCH_RULES
        if (tile_flags_at(entities[i].x + 3, entities[i].y + 4) & COLL_HAZARD) {{
{rules_hazard}        }}
        {{
            uint16_t ex = entities[i].x, ey = entities[i].y;
            uint16_t ex2 = ex + def->hitbox_w, ey2 = ey + def->hitbox_h;
            for (j = 0; j < entity_count; ++j) {{
                const RetroActorDef *odef;
                if (i == j || !entities[j].active) continue;
                odef = &RETRO_ACTOR_DEFS[entities[j].def];
                if (ex < entities[j].x + odef->hitbox_w &&
                    ex2 > entities[j].x &&
                    ey < entities[j].y + odef->hitbox_h &&
                    ey2 > entities[j].y) {{
                    uint8_t stomped = 0;
                    if (entities[i].vy > 0 && ey < entities[j].y) {{
{rules_stomp}                    }}
                    if (!stomped) {{
{rules_touch}                    }}
                }}
            }}
        }}
#endif
    }}
#if RETRO_HAS_RPG
    if (hero != 255 && rpg_explore(hero, pad, pressed)) return;
#else
    ++enemy_tick;
    if (player_hp == 0) {{ load_end_screen(2, "GAME OVER"); return; }}
    if (level_req != 0) {{
        uint8_t next = (level_req == 1) ? (uint8_t)(current_room + 1) : (uint8_t)(level_req - 2);
        level_req = 0;
        if (next < RETRO_ROOM_COUNT) load_room(next, -1, -1);
        else load_end_screen(3, "VICTORY!");
        return;
    }}
    if (score != hud_score || player_hp != hud_hp) draw_hud();
#endif
    draw_actors();
}}

void main(void) {{
    DISPLAY_OFF;
#if defined(SEGA)
    SWITCH_ROM2(2);
    set_bkg_native_data(0, RETRO_GB_BG_COUNT, RETRO_GB_BG_TILES);
#if RETRO_HAS_RPG
    set_bkg_native_data(128, 32, RETRO_UI_TILES);
#endif
    set_sprite_native_data(RETRO_SPR_TILE_BASE, RETRO_GB_SPR_COUNT, RETRO_GB_SPR_TILES);
#else
    retro_load_bank2_tiles();
#endif
#if !defined(SEGA)
    if (_cpu == CGB_TYPE) {{
{gbc_speed_stmt}        set_bkg_palette(0, 1, RETRO_CGB_PAL0);
#if RETRO_GB_COLOR
        set_sprite_palette(0, 8, RETRO_SPR_PAL);
#else
        set_sprite_palette(0, 1, RETRO_CGB_PAL0);
#endif
    }}
#endif
    retro_gb_init();
#if defined(SEGA)
#if RETRO_HAS_RPG
    {{ uint8_t i; for (i = 0; i < 4; ++i) set_palette_entry(0, i, RETRO_INK_PAL[i]); }}
#endif
    /* Sprites never show color 0, but the screen does while a picture loads: keep it dark. */
    set_palette_entry(1, 0, RGB8(0, 0, 0));
    {{ uint8_t i; for (i = 1; i < 16; ++i) set_palette_entry(1, i, RETRO_SPR_PAL[i]); }}
#endif
    room_palettes();
    add_VBL(step_music);
#if RETRO_HAS_RPG
    RPG_BANK_HOME();
    player_hp = 9; /* hit points live in the party, and rules leave this alone */
    rpg_new_game();
#endif
    if (RETRO_START_IS_MENU) load_menu();
    else load_room(RETRO_START_INDEX, -1, -1);

    while (1) {{
        uint8_t pad = joypad();
#if RETRO_GB_SWAP_AB
        {{
            uint8_t b1 = (pad & J_B) ? J_A : 0;
            uint8_t b2 = (pad & J_A) ? J_B : 0;
            pad = (uint8_t)((pad & (uint8_t)~(J_A | J_B)) | b1 | b2);
        }}
#endif
        uint8_t pressed = (uint8_t)(pad & (uint8_t)(~prev_pad));
        prev_pad = pad;

        if (voice_timer > 0) {{
            --voice_timer;
            retro_gb_voice_step(voice_timer);
        }}

#if RETRO_HAS_RPG
#endif
        if (screen_mode == 0) {{
            if (title_phase < 3) {{
                ++title_timer;
                if (title_phase == 0 && title_timer >= 14) {{ title_phase = 1; title_timer = 0; retro_gb_sfx(2); draw_title_stage(1); }}
                else if (title_phase == 1 && title_timer >= 12) {{ title_phase = 2; title_timer = 0; if (RETRO_MENU_HAS_VOICE) voice_timer = 26; else retro_gb_sfx(2); draw_title_stage(2); }}
                else if (title_phase == 2 && title_timer >= 28) {{ title_phase = 3; title_timer = 0; select_music(RETRO_MENU_TITLE_MUSIC); draw_title_stage(3); }}
            }} else {{
                if (RETRO_MENU_ITEM_COUNT >= 2 && (pressed & RETRO_GB_TITLE_MOVE)) {{
                    title_cursor = (uint8_t)(!title_cursor); retro_gb_sfx(0); draw_title_stage(3);
                }}
                if (pressed & (J_START | J_A)) {{
                    paused = 0; score = 0; player_hp = 0;
#if RETRO_HAS_RPG
                    player_hp = 9;
                    if (title_cursor == 1) {{ if (rpg_resume()) screen_mode = 1; else retro_gb_sfx(2); }}
                    else {{ screen_mode = 1; rpg_begin(RETRO_MENU_TARGET_ROOM); }}
#else
                    load_room(RETRO_MENU_TARGET_ROOM, -1, -1);
#endif
                }}
            }}
        }} else if (screen_mode != 1) {{
            if (pressed & (J_START | J_A)) {{
                paused = 0; score = 0; player_hp = 0;
#if RETRO_HAS_RPG
                player_hp = 9;
                if (!(screen_mode == 2 && rpg_continue())) load_menu();
#else
                load_room(RETRO_MENU_TARGET_ROOM, -1, -1);
#endif
            }}
        }} else {{
#if RETRO_HAS_RPG
            if (rpg_mode != RPG_EXPLORE) step_gameplay(pad, pressed);
            else if (!paused && (pressed & (RETRO_GB_MENU_BTN))) step_gameplay(pad, J_START);
            else
#endif
            if (RETRO_GB_PAUSE_BTN && (pressed & (RETRO_GB_PAUSE_BTN))) {{
                paused = (uint8_t)(!paused);
                if (paused) {{ retro_gb_music_lead(0); retro_gb_music_bass(0); }}
                draw_hud();
            }}
            else if (!paused) step_gameplay(pad, (uint8_t)(pressed & (uint8_t)~J_START));
        }}
        wait_vbl_done();
    }}
}}
"#,
        display = chipset.display_name(),
        coll_solid = COLL_SOLID,
        coll_hazard = COLL_HAZARD,
        behav_plat = BEHAV_PLATFORMER_PLAYER,
        behav_top = BEHAV_TOPDOWN_PLAYER,
        rpg_common = rpg_common,
        rules_hazard = rules.hazard,
        rules_stomp = rules.stomp,
        rules_touch = rules.touch,
        topdown_step = crate::apps::retro::platformer::topdown_step_c("uint8_t", "int16_t"),
        enemy_step = crate::apps::retro::platformer::enemy_step_c("uint8_t", "int16_t"),
    );

    let main_path = dir.join("main.c");
    fs::write(&main_path, main_c).context("writing GBDK main.c")?;
    Ok(main_path)
}

/// Build a `.gb`, `.gbc`, `.sms`, or `.gg` ROM using GBDK-2020 `lcc`.
pub fn build_gbdk_rom(
    doc: &RuneDocument,
    chipset: Chipset,
    toolchain: &DetectedToolchain,
    output: &Path,
    emit_c_dir: Option<&Path>,
) -> Result<()> {
    let temp_dir;
    let work_dir: &Path = match emit_c_dir {
        Some(d) => d,
        None => {
            temp_dir = tempfile::tempdir().context("creating temporary GBDK build directory")?;
            temp_dir.path()
        }
    };
    let main_c = emit_gbdk_c_project(doc, chipset, work_dir)?;
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut cmd = Command::new(&toolchain.compiler_path);
    if let Some(gbdk_root) = toolchain.compiler_path.parent().and_then(Path::parent) {
        let mut root_str = gbdk_root.to_string_lossy().into_owned();
        if !root_str.ends_with(std::path::MAIN_SEPARATOR) {
            root_str.push(std::path::MAIN_SEPARATOR);
        }
        cmd.env("GBDKDIR", &root_str);
        let inc_dir = gbdk_root.join("include");
        if inc_dir.is_dir() {
            cmd.arg(format!("-I{}", inc_dir.display()));
        }
    }
    let has_rpg = work_dir.join("rpg_data.h").is_file();
    let pics = |bank: u8| work_dir.join(format!("rpg_pics_{bank}.c"));
    // Banked code runs at 0x8000, so the first 32 KB stay mapped.
    let slot2_banks = |cmd: &mut Command| {
        if has_rpg {
            for bank in (RPG_BANK_HOME..=63).take_while(|b| *b < RPG_BANK_PICTURES || pics(*b).is_file()) {
                cmd.arg(format!("-Wl-b_CODE_{bank}=0x{bank:X}8000"));
            }
        }
    };
    match chipset {
        Chipset::Gb => {
            cmd.args(["-msm83:gb", if has_rpg { "-Wm-yt3" } else { "-Wm-yt1" }, "-Wm-yoA"]);
        }
        Chipset::Gbc => {
            cmd.args(["-msm83:gb", "-Wm-yc", if has_rpg { "-Wm-yt3" } else { "-Wm-yt1" }, "-Wm-yoA"]);
        }
        Chipset::Sms => {
            cmd.args(["-mz80:sms", "-Wm-yoA", "-Wl-b_CODE_2=0x8000"]);
            slot2_banks(&mut cmd);
        }
        Chipset::Gg => {
            cmd.args(["-mz80:gg", "-Wm-yoA", "-Wl-b_CODE_2=0x8000"]);
            slot2_banks(&mut cmd);
        }
        _ => bail!("Unsupported GBDK chipset {}", chipset.id()),
    }
    if has_rpg && matches!(chipset, Chipset::Gb | Chipset::Gbc) {
        cmd.arg("-Wm-ya1"); // one bank of battery RAM, for the save
    }
    cmd.arg(format!("-I{}", work_dir.display()))
        .arg("-o")
        .arg(output);
    if !matches!(chipset, Chipset::Sms | Chipset::Gg) {
        // Link bank0_loader.c FIRST so `retro_load_bank2_tiles` is guaranteed in Bank 0 (0x0200),
        // and data_bank1.c holds room maps, music, and RPG tables in Bank 1 (0x4000..0x7FFF).
        cmd.arg(work_dir.join("bank0_loader.c"))
            .arg(work_dir.join("data_bank1.c"));
    }
    cmd.arg(&main_c).arg(work_dir.join("tiles_data.c"));
    for name in ["rpg_home.c", "rpg_fight.c", "rpg_menus.c", "rpg_text.c", "rpg_text2.c"] {
        let path = work_dir.join(name);
        if has_rpg && path.is_file() {
            cmd.arg(path);
        }
    }
    cmd.args((RPG_BANK_PICTURES..=63).map(pics).take_while(|p| has_rpg && p.is_file()));
    let status = cmd
        .status()
        .with_context(|| format!("invoking GBDK lcc ({})", toolchain.compiler_path.display()))?;
    if !status.success() {
        bail!("GBDK-2020 lcc failed with exit status {:?}", status.code());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gb_2bpp_interleaved_tile_encoding() {
        let mut pixels = [0u8; 64];
        // Row 0: [3, 2, 1, 0, 3, 2, 1, 0] -> lo = 0xAA, hi = 0xCC
        pixels[0..8].copy_from_slice(&[3, 2, 1, 0, 3, 2, 1, 0]);
        let tile = encode_gb_tile_2bpp(&pixels);
        assert_eq!(tile[0], 0xAA);
        assert_eq!(tile[1], 0xCC);
        assert_eq!(tile[2], 0x00);
        assert_eq!(tile[3], 0x00);
    }

    #[test]
    fn sms_4bpp_planar_tile_encoding() {
        let mut pixels = [0u8; 64];
        // Pixel (0,0) = 0b1010 -> bit 7 set in plane 1 and plane 3
        pixels[0] = 0b1010;
        let tile = encode_sms_tile_4bpp(&pixels);
        assert_eq!(tile[0], 0x00);
        assert_eq!(tile[1], 0x80);
        assert_eq!(tile[2], 0x00);
        assert_eq!(tile[3], 0x80);
    }

    #[test]
    fn gb_period_conversion_matches_hardware_formulas() {
        assert_eq!(freq_to_gb_pulse_period(0), 0);
        assert_eq!(freq_to_gb_wave_period(0), 0);
        // A4 = 440 Hz: pulse = 2048 - round(131072 / 440) = 2048 - 298 = 1750
        assert_eq!(freq_to_gb_pulse_period(440), 1750);
        // E2 = 82 Hz: wave = 2048 - round(65536 / 82) = 2048 - 799 = 1249
        assert_eq!(freq_to_gb_wave_period(82), 1249);
    }
}
