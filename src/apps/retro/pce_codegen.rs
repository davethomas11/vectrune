//! PC Engine / TurboGrafx-16 (`pce` -> `.pce`) native HuC6280 / HuC6270 VDC / VCE / PSG
//! compiler backend via `llvm-mos` (`mos-pce-clang`).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, ensure, Context, Result};

use crate::apps::retro::console_art::{self, is_art};
use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::look;
use crate::apps::retro::picture;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesCompiledGame, BEHAV_PLATFORMER_PLAYER, BEHAV_TOPDOWN_PLAYER, COLL_HAZARD,
    COLL_SOLID,
};
use crate::apps::retro::toolchain::DetectedToolchain;
use crate::rune_ast::RuneDocument;

const RETRO_HAL_PCE_C: &str = include_str!("../../../runtime/retro/pce/retro_hal_pce.c");

/// Convert 24-bit RGB (`0xRRGGBB`) into PC Engine HuC6260 VCE 9-bit GRB333: `(b3) | (r3 << 3) | (g3 << 6)`.
pub fn rgb_to_pce_vce(rgb: u32) -> u16 {
    let r3 = (((rgb >> 16) & 0xFF) >> 5) as u16;
    let g3 = (((rgb >> 8) & 0xFF) >> 5) as u16;
    let b3 = ((rgb & 0xFF) >> 5) as u16;
    b3 | (r3 << 3) | (g3 << 6)
}

/// Standard NES 2C02 64-color RGB table so NES-compiled palettes map cleanly to PCE 9-bit VCE color.
const NES_PALETTE_RGB: [u32; 64] = [
    0x666666, 0x002A88, 0x1412A7, 0x3B00A4, 0x5C007E, 0x6E0040, 0x6C0600, 0x561D00,
    0x333500, 0x0B4800, 0x005200, 0x004F08, 0x00404D, 0x000000, 0x000000, 0x000000,
    0xADADAD, 0x155FD9, 0x4240FF, 0x7527FE, 0xA01ACC, 0xB71E7B, 0xB53120, 0x994E00,
    0x6B6D00, 0x388700, 0x0C9300, 0x008F32, 0x007C8D, 0x000000, 0x000000, 0x000000,
    0xFFFEFF, 0x64B0FF, 0x9290FF, 0xC676FF, 0xF36AFF, 0xFE6ECC, 0xFE8170, 0xEA9E22,
    0xBCBE00, 0x88D800, 0x5CE430, 0x45E082, 0x48CDDE, 0x4F4F4F, 0x000000, 0x000000,
    0xFFFEFF, 0xC0DFFF, 0xD3D2FF, 0xE8C8FF, 0xFBC2FF, 0xFEC4EA, 0xFECCC5, 0xF7D8A5,
    0xE4E594, 0xCFEF96, 0xBDF4AB, 0xB3F3CC, 0xB5EBF2, 0xB8B8B8, 0x000000, 0x000000,
];

fn nes_idx_to_pce_vce(idx: u8) -> u16 {
    rgb_to_pce_vce(NES_PALETTE_RGB[(idx & 0x3F) as usize])
}

/// Convert Hz to HuC6280 PSG 12-bit period: `round(111861 / freq_hz)`.
pub fn freq_to_pce_psg_period(freq_hz: u16) -> u16 {
    if freq_hz == 0 {
        return 0;
    }
    let period = (111_861.0 / (freq_hz as f64)).round() as i32;
    period.clamp(1, 4095) as u16
}

fn write_u8_array(out: &mut String, bytes: &[u8]) {
    for (i, b) in bytes.iter().enumerate() {
        if i % 16 == 0 {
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

/// Move the table of where each dialog line starts out of the 48 KB that stay mapped.
fn move_line_table(hdr: &mut String, far: &mut Vec<u8>) -> Result<()> {
    const START: &str = "static const uint16_t RPG_LINE_AT[";
    let Some(at) = hdr.find(START) else { return Ok(()) };
    let end = at + hdr[at..].find("};").context("RPG_LINE_AT has no end")? + 2;
    let open = at + hdr[at..end].find('{').context("RPG_LINE_AT has no start")? + 1;
    let table = far.len();
    for word in hdr[open..end - 2].split(',').map(str::trim).filter(|w| !w.is_empty()) {
        far.extend(word.parse::<u16>().context("RPG_LINE_AT entry")?.to_le_bytes());
    }
    hdr.replace_range(at..end, &format!("#define RPG_LINE_AT_FAR {table}u"));
    Ok(())
}

/// Move a table of plain numbers out of the 48 KB that stay mapped. Its rows are laid out like
/// the C struct `row`, which the HAL copies them back into, and `<table>_FAR` says where.
fn move_table(hdr: &mut String, far: &mut Vec<u8>, table: &str, row: &str) -> Result<()> {
    let Some(at) = hdr.find(&format!("static const {row} {table}[")) else { return Ok(()) };
    let end = at + hdr[at..].find("\n};").with_context(|| format!("{table} has no end"))? + 3;
    let close = hdr.find(&format!("}} {row};")).with_context(|| format!("{row} is not declared"))?;
    let open = hdr[..close].rfind('{').with_context(|| format!("{row} has no fields"))? + 1;
    let wide = hdr[open..close].split(';').map(str::trim).filter(|f| !f.is_empty())
        .map(|f| match f.split(' ').next() {
            Some("uint8_t" | "int8_t") => Ok(false),
            Some("uint16_t" | "int16_t") => Ok(true),
            _ => bail!("{row}: {f} cannot move to far data"),
        })
        .collect::<Result<Vec<bool>>>()?;
    let start = far.len();
    for line in hdr[at..end].lines().skip(1).filter(|l| l.trim_start().starts_with('{')) {
        let (_, rest) = line.split_once('{').unwrap_or_default();
        let (cells, _) = rest.split_once('}').with_context(|| format!("{table} row: {line}"))?;
        let cells = cells.split(',').map(|c| c.trim().parse::<i32>()).collect::<Result<Vec<_>, _>>()
            .with_context(|| format!("{table} row: {line}"))?;
        ensure!(cells.len() == wide.len(), "{table} row does not match {row}: {line}");
        for (value, &wide) in cells.iter().zip(&wide) {
            far.extend(&value.to_le_bytes()[..if wide { 2 } else { 1 }]);
        }
    }
    let size: usize = wide.iter().map(|&w| 1 + w as usize).sum();
    hdr.replace_range(at..end, &format!(
        "#define {table}_FAR {start}u\n_Static_assert(sizeof({row}) == {size}, \"{row} and its far rows differ\");"
    ));
    Ok(())
}

/// Put the pictures in far data of their own: palettes, map, tiles, and moves of each.
fn emit_pictures(hdr: &mut String, ir: &NesCompiledGame, far: &mut Vec<u8>) {
    let pictures = ir.rpg.as_ref().map(|r| picture::rom_pictures(r, Chipset::Pce)).unwrap_or_default();
    if pictures.is_empty() {
        return;
    }
    let mut table = String::new();
    for p in &pictures {
        let (map, moves) = p.map_words(|c| (c.palette as u16 + 4) << 12 | (0x500 + c.tile));
        let _ = write!(table, " {{ {}, {}, {}, {} }},", FAR_BANK + far.len() / 0x2000, far.len() % 0x2000, p.tiles.len(), p.rows);
        for w in p.palette_words(6, rgb_to_pce_vce).into_iter().chain(map) {
            far.extend(w.to_le_bytes());
        }
        far.extend(p.tiles.iter().flat_map(picture::planar_4bpp));
        far.extend(moves.into_iter().flat_map(u16::to_le_bytes));
    }
    let _ = writeln!(
        hdr,
        "typedef struct {{ uint8_t bank; uint16_t at; uint16_t tiles; uint8_t rows; }} RpgPicDef;\n\
         static const RpgPicDef RPG_PICS[{}] = {{{table} }};",
        pictures.len()
    );
}

/// Emit PC Engine C sources (`retro_hal_pce.c`, `game_data.h`, `main.c`) into `dir`.
pub fn emit_pce_c_project(doc: &RuneDocument, dir: &Path) -> Result<PathBuf> {
    let mut ir = compile_nes_game(doc)?;
    let room_art = console_art::room_tiles(doc, &crate::apps::retro::parse_and_validate(doc)?, Chipset::Pce);
    let sprite_art = console_art::sprites(doc, &ir, Chipset::Pce);
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    fs::write(dir.join("retro_hal_pce.c"), RETRO_HAL_PCE_C)
        .context("writing retro_hal_pce.c")?;

    // BG tiles 0..256 (0..127 game tiles + 160..223 built-in 8x8 ASCII font at 0x80 + ASCII)
    let look = look::add_to_tiles(doc, &mut ir, Chipset::Pce)?;
    if look.is_some() {
        // The backdrop is the windows' fill, so what lies outside a room is a black tile.
        ir.chr_rom[..16].fill(0xFF);
    }
    let bg_tile_count: usize = 256;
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

    let mut hdr = String::with_capacity(64 * 1024);
    let _ = writeln!(hdr, "/* Auto-generated by Vectrune Retro (PC Engine) for {} */", ir.name);
    hdr.push_str("#ifndef VECTRUNE_PCE_GAME_DATA_H\n#define VECTRUNE_PCE_GAME_DATA_H\n\n#include <stdint.h>\n\n");

    hdr.push_str("/* Colors of the text, in palette 0 */\nstatic const uint16_t RETRO_PCE_TEXT_PAL[4] = {");
    let text_pal: Vec<u16> = match &look {
        Some(look) => look::colors_2bpp(look).into_iter().map(rgb_to_pce_vce).collect(),
        None => ir.bg_palettes[..4].iter().map(|&idx| nes_idx_to_pce_vce(idx)).collect(),
    };
    for c in &text_pal {
        let _ = write!(hdr, "0x{c:04X},");
    }
    hdr.push_str("};\n\n");
    if let Some(look) = &look {
        let _ = writeln!(hdr, "#define RETRO_PCE_HIGHLIGHT 0x{:04X}", rgb_to_pce_vce(look.highlight));
    }

    let _ = writeln!(hdr, "#define RETRO_PCE_BG_COUNT {bg_tile_count}");
    let _ = writeln!(hdr, "#define RETRO_PCE_SPR_COUNT {spr_tile_count}");
    // Only 48 KB stay mapped, so art, room maps, and dialog go to far banks, read through
    // `pce_far_copy`.
    let mut far: Vec<u8> = Vec::new();
    for t in 0..bg_tile_count {
        if is_art(t) {
            far.extend(picture::planar_4bpp(&room_art.tile(t)));
        } else {
            // The font has two planes.
            let chr = &ir.chr_rom[t * 16..(t + 1) * 16];
            far.extend((0..8).flat_map(|row| [chr[row], chr[row + 8]]).chain([0; 16]));
        }
    }
    let _ = writeln!(hdr, "#define RETRO_PCE_BG_FAR 0\n#define RETRO_PCE_SPR_FAR {}", far.len());
    far.extend((0..spr_tile_count).flat_map(|t| picture::planar_4bpp(&sprite_art.tile(t))));
    // Rooms use palettes 10 to 15, after the text and the pictures, and sprites all of theirs.
    let _ = writeln!(hdr, "#define RETRO_PCE_PAL_FAR {}\n", far.len());
    let words = room_art.palette_words(6, 16, 1, rgb_to_pce_vce).into_iter().chain(sprite_art.palette_words(8, 16, 1, rgb_to_pce_vce));
    far.extend(words.flat_map(u16::to_le_bytes));

    hdr.push_str("static const uint8_t RETRO_TILE_FLAGS[128] = {");
    write_u8_array(&mut hdr, &ir.tile_flags[..128]);
    hdr.push_str("};\n/* BAT palette bits (bits 12-15) of each tile, as a high byte */\nstatic const uint8_t RETRO_TILE_PAL[128] = {");
    let pal_bits: Vec<u8> = room_art.cells(|n| if n == 0 && look.is_some() { 2 << 4 } else { 0 }, |_, p| (10 + p) << 4).into_iter().map(|b| b as u8).collect();
    write_u8_array(&mut hdr, &pal_bits);
    hdr.push_str("};\nstatic const uint8_t RETRO_SPR_PAL_OF[128] = {");
    write_u8_array(&mut hdr, &sprite_art.palette_of);
    hdr.push_str("};\n\n");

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

    // RLE-compressed full-size rooms
    let room_count = ir.rooms.len();
    let _ = writeln!(hdr, "#define RETRO_ROOM_COUNT {room_count}");
    hdr.push_str("typedef struct { uint8_t actor_def; uint8_t tx; uint8_t ty; } RetroSpawn;\n\n");

    let mut room_at = Vec::with_capacity(room_count);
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
        room_at.push(far.len());
        far.extend_from_slice(&rle);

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
        room.offset_x = 0;
        room.offset_y = 0;
    }

    hdr.push_str("static const uint8_t RETRO_ROOM_W[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms { let _ = write!(hdr, " {},", r.full_w); }
    hdr.push_str(" };\nstatic const uint8_t RETRO_ROOM_H[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms { let _ = write!(hdr, " {},", r.full_h); }
    hdr.push_str(" };\nstatic const uint16_t RETRO_ROOM_MAPS[RETRO_ROOM_COUNT] = {");
    for at in &room_at { let _ = write!(hdr, " {at},"); }
    hdr.push_str(" };\nstatic const RetroSpawn * const RETRO_ROOM_SPAWNS[RETRO_ROOM_COUNT] = {");
    for idx in 0..room_count { let _ = write!(hdr, " RETRO_ROOM_{idx}_SPAWNS,"); }
    hdr.push_str(" };\nstatic const uint8_t RETRO_ROOM_SPAWN_COUNTS[RETRO_ROOM_COUNT] = {");
    for idx in 0..room_count { let _ = write!(hdr, " RETRO_ROOM_{idx}_SPAWN_COUNT,"); }
    hdr.push_str(" };\nstatic const int8_t RETRO_ROOM_MUSIC[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms { let _ = write!(hdr, " {},", r.music_index); }
    hdr.push_str(" };\n\n");

    // 2-channel PSG music tables
    let mut lead_lut: Vec<u16> = vec![0];
    let mut bass_lut: Vec<u16> = vec![0];
    for track in &ir.music {
        for n in &track.lead {
            let p = freq_to_pce_psg_period(n.freq_hz);
            if !lead_lut.contains(&p) && lead_lut.len() < 255 { lead_lut.push(p); }
        }
        for n in &track.bass {
            let p = freq_to_pce_psg_period(n.freq_hz);
            if !bass_lut.contains(&p) && bass_lut.len() < 255 { bass_lut.push(p); }
        }
    }
    let lut_idx = |lut: &[u16], period: u16| -> u8 {
        if period == 0 { return 0; }
        lut.iter().enumerate().skip(1)
            .min_by_key(|(_, &p)| (p as i32 - period as i32).abs())
            .map(|(i, _)| i as u8).unwrap_or(0)
    };
    let music_count = ir.music.len();
    let _ = writeln!(hdr, "#define RETRO_MUSIC_COUNT {music_count}");
    let _ = write!(hdr, "static const uint16_t RETRO_LEAD_LUT[{}] = {{", lead_lut.len());
    for p in &lead_lut { let _ = write!(hdr, " {p},"); }
    let _ = write!(hdr, " }};\nstatic const uint16_t RETRO_BASS_LUT[{}] = {{", bass_lut.len());
    for p in &bass_lut { let _ = write!(hdr, " {p},"); }
    hdr.push_str(" };\n");
    // Notes are far data too, and the track that plays has a copy in RAM.
    let (mut lead_at, mut bass_at) = (String::new(), String::new());
    for track in &ir.music {
        for (notes, lut, at) in [(&track.lead, &lead_lut, &mut lead_at), (&track.bass, &bass_lut, &mut bass_at)] {
            let _ = write!(at, " {},", far.len());
            for n in notes {
                far.extend([lut_idx(lut, freq_to_pce_psg_period(n.freq_hz)) as u8, n.frames.max(1) as u8]);
            }
        }
    }
    let mtbl = music_count.max(1);
    let _ = writeln!(hdr, "static const uint16_t RETRO_MUSIC_LEAD[{mtbl}] = {{{}", if music_count == 0 { " 0," } else { &lead_at });
    let _ = writeln!(hdr, "}};\nstatic const uint8_t RETRO_MUSIC_LEAD_LEN[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str("    0,\n"); } else { for t in &ir.music { let _ = writeln!(hdr, "    {},", t.lead.len().min(127)); } }
    let _ = writeln!(hdr, "}};\nstatic const uint16_t RETRO_MUSIC_BASS[{mtbl}] = {{{}", if music_count == 0 { " 0," } else { &bass_at });
    let _ = writeln!(hdr, "}};\nstatic const uint8_t RETRO_MUSIC_BASS_LEN[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str("    0,\n"); } else { for t in &ir.music { let _ = writeln!(hdr, "    {},", t.bass.len().min(127)); } }
    let _ = writeln!(hdr, "}};\nstatic const uint8_t RETRO_MUSIC_LOOPS[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str("    0,\n"); } else { for t in &ir.music { let _ = writeln!(hdr, "    {},", if t.loop_track { 1 } else { 0 }); } }
    hdr.push_str("};\n\n");

    let (title, subtitle, menu_target, title_music, item0, item1) = if let Some(m) = ir.menus.first() {
        let i0 = m.items.first().map(|(l, _)| c_esc(l)).unwrap_or_else(|| "NEW GAME".to_string());
        let i1 = m.items.get(1).map(|(l, _)| c_esc(l)).unwrap_or_else(|| "CONTINUE".to_string());
        (c_esc(&m.title), c_esc(&m.subtitle), m.target_room, m.music_index, i0, i1)
    } else {
        (c_esc(&ir.name), "PRESS RUN".to_string(), 0, -1, "NEW GAME".to_string(), "CONTINUE".to_string())
    };
    let _ = writeln!(hdr, "#define RETRO_START_IS_MENU {}", if ir.start_is_menu { 1 } else { 0 });
    let _ = writeln!(hdr, "#define RETRO_START_INDEX {}", ir.start_index);
    let _ = writeln!(hdr, "#define RETRO_MENU_TITLE \"{title}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_SUBTITLE \"{subtitle}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_TARGET_ROOM {menu_target}");
    let _ = writeln!(hdr, "#define RETRO_MENU_TITLE_MUSIC {title_music}");
    let _ = writeln!(hdr, "#define RETRO_MENU_ITEM_0 \"{item0}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_ITEM_1 \"{item1}\"\n");

    crate::apps::retro::rpg_core::emit_tables_far(&mut hdr, &ir, crate::apps::retro::chipset::Chipset::Pce, &mut far, false);
    move_line_table(&mut hdr, &mut far)?;
    move_table(&mut hdr, &mut far, "RPG_DIALOGS", "RpgDialogDef")?;
    move_table(&mut hdr, &mut far, "RPG_HOOKS", "RpgHookDef")?;
    ensure!(far.len() <= 0xFFFF, "PC Engine dialog and art need {} bytes, and 65535 fit", far.len());
    emit_pictures(&mut hdr, &ir, &mut far);
    hdr.push_str("#endif /* VECTRUNE_PCE_GAME_DATA_H */\n");
    fs::write(dir.join("game_data.h"), hdr).context("writing PCE game_data.h")?;
    fs::write(dir.join(FAR_DATA), &far).context("writing PCE far data")?;

    let rules = crate::apps::retro::platformer::rules_c(&ir.rules, "uint8_t", "invuln_timer", "retro_pce_beep()");

    let main_c = format!(
        r#"/* Auto-generated by Vectrune Retro — PC Engine / TurboGrafx-16 */
#include <stdint.h>
#include "retro_hal_pce.c"
#include "game_data.h"

#define MAX_ENTITIES 24
#define COLL_SOLID   0x{coll_solid:02X}
#define COLL_HAZARD  0x{coll_hazard:02X}
#define BEHAV_PLATFORMER_PLAYER {behav_plat}
#define BEHAV_TOPDOWN_PLAYER    {behav_top}

typedef struct {{
    uint8_t active;
    uint8_t def;
    int16_t x;
    int16_t y;
    int16_t base_y;
    int8_t  vx;
    int8_t  vy;
    uint8_t grounded;
}} Entity;

static Entity entities[MAX_ENTITIES];
static uint8_t entity_count = 0;
static uint8_t current_room = 0;
static uint8_t screen_mode = 0; /* 0=title, 1=play, 2=gameover, 3=victory */
static uint8_t paused = 0;
static uint8_t prev_pad = 0;
static uint16_t score = 0, hud_score = 0;
static uint8_t hud_hp = 0;
static uint8_t player_hp = 3;
static uint8_t invuln_timer = 0;
static uint8_t grav_tick = 0;
static int16_t spawn_x = 16, spawn_y = 16;
static uint16_t frame_count = 0;
static int8_t active_music = -1;
static uint8_t cam_x = 0, cam_y = 0;
static uint8_t pad_x = 0, pad_y = 2;
static uint8_t room_w = 20, room_h = 18;
static uint8_t room_tiles[32 * 26]; /* current visible 32x26 viewport tile cache */
static uint8_t title_cursor = 0;
{rpg_decls}
static void select_music(int8_t idx) {{
    if (idx == active_music) return;
    active_music = idx;
    if (idx < 0 || idx >= RETRO_MUSIC_COUNT) {{
        retro_pce_music_stop();
    }} else {{
        static uint8_t lead[254], bass[254];
        pce_far_copy(lead, RETRO_MUSIC_LEAD[idx], 254);
        pce_far_copy(bass, RETRO_MUSIC_BASS[idx], 254);
        retro_pce_music_start(
            RETRO_LEAD_LUT, RETRO_BASS_LUT,
            lead, RETRO_MUSIC_LEAD_LEN[idx],
            bass, RETRO_MUSIC_BASS_LEN[idx],
            RETRO_MUSIC_LOOPS[idx]
        );
        pce_music_vbl_step();
    }}
}}

static void draw_u16(uint8_t x, uint8_t y, uint16_t v, uint8_t digits) {{
    static const uint16_t pow10[5] = {{ 10000u, 1000u, 100u, 10u, 1u }};
    uint8_t start = (uint8_t)(5u - digits);
    uint8_t i;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, (uint16_t)(((uint16_t)y << 5) + x));
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    for (i = 0; i < digits; ++i) {{
        uint16_t p = pow10[start + i];
        uint8_t d = 0;
        while (v >= p) {{ v -= p; ++d; }}
        pce_vram_write16((uint16_t)(0x0100u + (uint8_t)('0' + d)));
    }}
}}

static void draw_hline(uint8_t y, char ch) {{
    uint8_t x;
    uint8_t tile = (uint8_t)ch;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, (uint16_t)((uint16_t)y << 5));
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    for (x = 0; x < 32u; ++x) pce_vram_write16((uint16_t)(0x0100u + tile));
}}

static void draw_actor_sprite(int16_t sx, int16_t sy, uint8_t tile, uint8_t pal, uint8_t is16) {{
    (void)pal; /* each 8x8 part has its own palette */
#if RETRO_HAS_RPG
    /* 16x16 characters stand on their 8x8 map tile, as on the other consoles. */
    if (is16) {{ sx -= 4; sy -= 8; }}
#endif
    if (sx < -16 || sx >= 256 || sy < 0 || sy >= 224) return;
    if (is16) {{
        retro_pce_oam_sprite((uint8_t)sx, (uint8_t)sy, tile, RETRO_SPR_PAL_OF[tile]);
        retro_pce_oam_sprite((uint8_t)(sx + 8), (uint8_t)sy, (uint8_t)(tile + 1u), RETRO_SPR_PAL_OF[tile + 1u]);
        retro_pce_oam_sprite((uint8_t)sx, (uint8_t)(sy + 8), (uint8_t)(tile + 2u), RETRO_SPR_PAL_OF[tile + 2u]);
        retro_pce_oam_sprite((uint8_t)(sx + 8), (uint8_t)(sy + 8), (uint8_t)(tile + 3u), RETRO_SPR_PAL_OF[tile + 3u]);
    }} else {{
        retro_pce_oam_sprite((uint8_t)sx, (uint8_t)sy, tile, RETRO_SPR_PAL_OF[tile]);
    }}
}}

static uint8_t rle_cnt = 0, rle_val = 0;
static uint16_t rle_at = 0;      /* far offset after the buffered runs */
static uint8_t rle_buf[32];
static uint8_t rle_pos = 32;

/* Load the next run into rle_cnt and rle_val; 0 at the end of the map. */
static uint8_t rle_run(void) {{
    if (rle_pos >= sizeof(rle_buf)) {{
        pce_far_copy(rle_buf, rle_at, sizeof(rle_buf));
        rle_at += sizeof(rle_buf);
        rle_pos = 0;
    }}
    if (rle_buf[rle_pos] == 0) return 0;
    rle_cnt = rle_buf[rle_pos];
    rle_val = rle_buf[(uint8_t)(rle_pos + 1u)];
    rle_pos += 2u;
    return 1;
}}

static uint8_t rle_next(void) {{
    if (rle_cnt == 0 && !rle_run()) return 0;
    --rle_cnt;
    return rle_val;
}}

static void rle_skip(uint16_t n) {{
    while (n > 0) {{
        if (rle_cnt == 0 && !rle_run()) return;
        if (n >= rle_cnt) {{ n -= rle_cnt; rle_cnt = 0; }}
        else {{ rle_cnt = (uint8_t)(rle_cnt - (uint8_t)n); n = 0; }}
    }}
}}

static void render_viewport(void) {{
    uint8_t vis_w = (room_w < 32u) ? room_w : 32u;
    uint8_t vis_h = (room_h < 26u) ? room_h : 26u;
    uint8_t vy, vx;
    rle_at = RETRO_ROOM_MAPS[current_room];
    rle_pos = sizeof(rle_buf);
    rle_cnt = 0;
    rle_val = 0;

    if (cam_y > 0) rle_skip((uint16_t)cam_y * (uint16_t)room_w);
    for (vy = 0; vy < 26u; ++vy) {{
        vdc_reg(VDC_REG_VRAM_WRITE_ADDR, (uint16_t)((uint16_t)(vy + 2u) << 5));
        *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
        if (vy < (uint8_t)(pad_y - 2u) || (uint8_t)(vy - (pad_y - 2u)) >= vis_h) {{
            for (vx = 0; vx < 32u; ++vx) {{
                room_tiles[((uint16_t)vy << 5) + vx] = 0;
                pce_vram_write16(retro_pce_blank);
            }}
        }} else {{
            if (cam_x > 0) rle_skip(cam_x);
            for (vx = 0; vx < pad_x; ++vx) {{
                room_tiles[((uint16_t)vy << 5) + vx] = 0;
                pce_vram_write16(retro_pce_blank);
            }}
            for (vx = 0; vx < vis_w; ++vx) {{
                uint8_t t = rle_next();
                room_tiles[((uint16_t)vy << 5) + (uint8_t)(pad_x + vx)] = t;
                pce_vram_write16((uint16_t)((0x0100u + t) | ((uint16_t)RETRO_TILE_PAL[t] << 8)));
            }}
            for (vx = (uint8_t)(pad_x + vis_w); vx < 32u; ++vx) {{
                room_tiles[((uint16_t)vy << 5) + vx] = 0;
                pce_vram_write16(retro_pce_blank);
            }}
            if ((uint16_t)cam_x + (uint16_t)vis_w < (uint16_t)room_w) {{
                rle_skip((uint16_t)room_w - (uint16_t)cam_x - (uint16_t)vis_w);
            }}
        }}
    }}
}}

/* The room tile at a pixel position, or 255 outside the visible part of the room. */
static uint8_t tile_at(int16_t px, int16_t py) {{
    int16_t vx = (px >> 3) - (int16_t)cam_x + (int16_t)pad_x;
    int16_t vy = (py >> 3) - (int16_t)cam_y + (int16_t)(pad_y - 2u);
    if (vx < 0 || vx >= 32 || vy < 0 || vy >= 26) return 255u;
    return room_tiles[((uint16_t)vy << 5) + (uint16_t)vx];
}}

static uint8_t tile_flags_at(int16_t px, int16_t py) {{
    uint8_t t = tile_at(px, py);
    if (t == 255u) return COLL_SOLID;
    return (t < 128u) ? RETRO_TILE_FLAGS[t] : 0u;
}}

static void center_camera(int16_t px, int16_t py) {{
    uint8_t ptx = (uint8_t)(px >> 3), pty = (uint8_t)(py >> 3);
    pad_x = (room_w < 32u) ? (uint8_t)((32u - room_w) >> 1) : 0u;
    pad_y = (room_h < 26u) ? (uint8_t)(2u + ((26u - room_h) >> 1)) : 2u;
    if (room_w > 32u) {{
        cam_x = (ptx > 16u) ? (uint8_t)(ptx - 16u) : 0u;
        if (cam_x > (uint8_t)(room_w - 32u)) cam_x = (uint8_t)(room_w - 32u);
    }} else cam_x = 0u;
    if (room_h > 26u) {{
        cam_y = (pty > 13u) ? (uint8_t)(pty - 13u) : 0u;
        if (cam_y > (uint8_t)(room_h - 26u)) cam_y = (uint8_t)(room_h - 26u);
    }} else cam_y = 0u;
}}

static void draw_hud(void);
static void load_room(uint8_t rid);
static void load_gameover(void);
static void load_victory(void);

#if RPG_PIC_N
/* Pictures use palettes 4 to 9 and the tiles at 0x5000. `clear_screen` takes them down. */
static uint8_t pic_on = 255, pic_row = 0, pic_beat = 0, pic_wait = 0;
static uint16_t pic_at;
/* Send `n` far bytes of picture `pic_on` to video memory. */
static void pic_send(uint16_t from, uint16_t to, uint16_t n) {{
    uint8_t buf[32], i;
    vdc_reg(VDC_REG_VRAM_WRITE_ADDR, to);
    *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
    for (; n; n -= 32, from += 32) {{
        pce_far_copy(buf, from, 32);
        for (i = 0; i < 32; i += 2) {{ *IO_VDC_DATA_LO = buf[i]; *IO_VDC_DATA_HI = buf[i + 1]; }}
    }}
}}
__attribute__((noinline)) static void pic_show(uint8_t n, uint8_t row) {{
    uint16_t color[16], from;
    uint8_t p, i;
    pic_on = n; pic_row = row; pic_beat = 1; pic_wait = 30;
    retro_pce_display_off();
    pce_far_base = RPG_PICS[n].bank;
    from = RPG_PICS[n].at;
    for (p = 4; p < 10; ++p) {{
        pce_far_copy((uint8_t *)color, from, 32);
        for (i = 1; i < 16; ++i) pce_vce_write(VCE_COLOR_INDEX(p, i), color[i]);
        from += 32;
    }}
    pic_send(from, (uint16_t)row << 5, (uint16_t)RPG_PICS[n].rows << 6);
    from += (uint16_t)RPG_PICS[n].rows << 6;
    pic_send(from, 0x5000u, (uint16_t)RPG_PICS[n].tiles << 5);
    pic_at = (uint16_t)(from + ((uint16_t)RPG_PICS[n].tiles << 5));
    pce_far_base = PCE_FAR_BANK;
    retro_pce_display_on();
}}
__attribute__((noinline)) static void pic_step(void) {{
    uint16_t move[3], from;
    if (pic_on == 255 || --pic_wait) return;
    pic_wait = 30;
    pce_far_base = RPG_PICS[pic_on].bank;
    for (from = pic_at;; from += 6) {{
        pce_far_copy((uint8_t *)move, from, 6);
        if (move[0] == 0xFFFFu) break;
        vdc_reg(VDC_REG_VRAM_WRITE_ADDR, (uint16_t)(((uint16_t)pic_row << 5) + move[0]));
        *IO_VDC_INDEX = VDC_REG_VRAM_DATA;
        pce_vram_write16(pic_beat ? move[2] : move[1]);
    }}
    pic_beat ^= 1;
    pce_far_base = PCE_FAR_BANK;
}}
#endif
static void clear_screen(void) {{
#if RPG_PIC_N
    pic_on = 255;
#endif
    retro_pce_clear();
}}

static void draw_hud(void) {{
    retro_pce_text(0, 0, "                                ");
    retro_pce_text(0, 1, "                                ");
#if RETRO_HAS_RPG
    rpg_hud(1);
#else
    retro_pce_text(1, 0, "SC:"); draw_u16(4, 0, score, 5);
    retro_pce_text(12, 0, "HP:"); draw_u16(15, 0, player_hp, 2);
    hud_score = score; hud_hp = player_hp;
#endif
}}

#ifndef RPG_TITLE_LOAD
#define RPG_TITLE_LOAD(label) (label)
#endif
#if RETRO_HAS_RPG
#define RETRO_CURSOR "\017 "
#else
#define RETRO_CURSOR "> "
#endif
static void draw_title(void) {{
    clear_screen();
    retro_pce_hide_sprites();
#if RETRO_HAS_RPG
    rpg_panel(0, 2, 32, 25);
    retro_pce_ink = 0x1000u;
#else
    draw_hline(3, '=');
    draw_hline(25, '=');
#endif
    retro_pce_text(12, 6, RETRO_MENU_TITLE);
    retro_pce_ink = 0;
    draw_actor_sprite(116, 80, RETRO_ACTOR_DEFS[0].sprite_tile, RETRO_ACTOR_DEFS[0].pal_slot, RETRO_ACTOR_DEFS[0].is_16x16);
    retro_pce_oam_end();
    retro_pce_text(7, 14, RETRO_MENU_SUBTITLE);
    retro_pce_text(10, 18, title_cursor == 0 ? RETRO_CURSOR : "  ");
    retro_pce_text(12, 18, RETRO_MENU_ITEM_0);
    retro_pce_text(10, 20, title_cursor == 1 ? RETRO_CURSOR : "  ");
    retro_pce_text(12, 20, RPG_TITLE_LOAD(RETRO_MENU_ITEM_1));
    retro_pce_text(6, 23, "D-PAD MOVE  I ACTION");
}}

static void load_menu(void) {{
    screen_mode = 0;
#if RETRO_HAS_RPG
    title_cursor = rpg_load();
#else
    title_cursor = 0;
#endif
    select_music(RETRO_MENU_TITLE_MUSIC);
    draw_title();
}}

{end_screen_defines}
static void load_gameover(void) {{
    screen_mode = 2;
    select_music(RETRO_GAMEOVER_MUSIC);
    clear_screen();
    retro_pce_hide_sprites();
#if RETRO_HAS_RPG
    rpg_panel(0, 8, 32, 11);
#endif
    retro_pce_text((32 - RETRO_GAMEOVER_TITLE_LEN) / 2, 11, RETRO_GAMEOVER_TITLE);
    retro_pce_text((32 - RETRO_GAMEOVER_SUBTITLE_LEN) / 2, 13, RETRO_GAMEOVER_SUBTITLE);
    retro_pce_text(7, 15, "PRESS RUN TO RETRY");
}}

static void load_victory(void) {{
    screen_mode = 3;
    select_music(RETRO_VICTORY_MUSIC);
    clear_screen();
    retro_pce_hide_sprites();
#if RETRO_HAS_RPG
    rpg_panel(0, 8, 32, 11);
#endif
    retro_pce_text((32 - RETRO_VICTORY_TITLE_LEN) / 2, 11, RETRO_VICTORY_TITLE);
    retro_pce_text((32 - RETRO_VICTORY_SUBTITLE_LEN) / 2, 13, RETRO_VICTORY_SUBTITLE);
    retro_pce_text(8, 15, "PRESS RUN TO PLAY");
}}

{topdown_step}
{enemy_step}
{apply_rules}
static void load_room_at(uint8_t rid, int16_t px, int16_t py) {{
    uint8_t i, sc;
    const RetroSpawn *sp;
    if (rid >= RETRO_ROOM_COUNT) rid = 0;
    current_room = rid;
    screen_mode = 1;
    room_w = RETRO_ROOM_W[rid];
    room_h = RETRO_ROOM_H[rid];
    sc = RETRO_ROOM_SPAWN_COUNTS[rid];
    sp = RETRO_ROOM_SPAWNS[rid];
    entity_count = sc < MAX_ENTITIES ? sc : MAX_ENTITIES;
    for (i = 0; i < MAX_ENTITIES; ++i) {{ entities[i].active = 0; entities[i].def = 255u; }}
    for (i = 0; i < entity_count; ++i) {{
        entities[i].active = 1;
        entities[i].def = sp[i].actor_def;
        entities[i].x = (int16_t)sp[i].tx << 3;
        entities[i].y = (int16_t)sp[i].ty << 3;
        entities[i].vx = 0;
        entities[i].vy = 0;
#if !RETRO_HAS_RPG
        entities[i].base_y = entities[i].y;
        if (IS_ENEMY(entities[i].def)) {{ entities[i].vx = 1; entities[i].vy = 1; }}
#endif
        entities[i].grounded = 0;
    }}
    /* The player always lives in slot 0 (camera, respawn, and RPG interaction rely on it). */
    for (i = 0; i < entity_count; ++i) {{
        uint8_t b = RETRO_ACTOR_DEFS[entities[i].def].behavior;
        if (b == BEHAV_PLATFORMER_PLAYER || b == BEHAV_TOPDOWN_PLAYER) {{
            if (i != 0) {{ Entity tmp = entities[0]; entities[0] = entities[i]; entities[i] = tmp; }}
            break;
        }}
    }}
    if (entity_count > 0) {{
        if (px >= 0 && py >= 0) {{ entities[0].x = px; entities[0].y = py; }}
        spawn_x = entities[0].x;
        spawn_y = entities[0].y;
        center_camera(entities[0].x, entities[0].y);
    }} else {{
        center_camera(0, 0);
    }}
    retro_pce_display_off();
    clear_screen();
#if RETRO_HAS_RPG
    rpg_room_entered(px, py);
#endif
    draw_hud();
    render_viewport();
    retro_pce_display_on();
    select_music(RETRO_ROOM_MUSIC[rid]);
}}

static void load_room(uint8_t rid) {{ load_room_at(rid, -1, -1); }}

static void render_sprites(void) {{
    uint8_t i;
    retro_pce_oam_begin();
    for (i = 0; i < entity_count; ++i) {{
        const RetroActorDef *def;
        int16_t sx, sy;
        if (!entities[i].active) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        sx = entities[i].x - ((int16_t)cam_x << 3) + ((int16_t)pad_x << 3);
        sy = entities[i].y - ((int16_t)cam_y << 3) + ((int16_t)pad_y << 3);
#if RETRO_HAS_RPG
        if (rpg_hidden((int16_t)(sy - (def->is_16x16 ? 8 : 0)))) continue;
#endif
        draw_actor_sprite(sx, sy, (def->behavior == BEHAV_TOPDOWN_PLAYER || def->behavior == BEHAV_PLATFORMER_PLAYER)
            ? walk_tile(entities[i].def, (prev_pad & (RETRO_BTN_UP | RETRO_BTN_DOWN | RETRO_BTN_LEFT | RETRO_BTN_RIGHT)) != 0) : def->sprite_tile, def->pal_slot, def->is_16x16);
    }}
    retro_pce_oam_end();
}}

#if RETRO_HAS_RPG
static char rpg_line_buf[RPG_LINE_SIZE];
static const char *rpg_line(uint16_t n) {{
    uint16_t at;
    pce_far_copy((uint8_t *)&at, (uint16_t)(RPG_LINE_AT_FAR + (n << 1)), 2);
    pce_far_copy((uint8_t *)rpg_line_buf, at, RPG_LINE_SIZE - 1);
    rpg_line_buf[RPG_LINE_SIZE - 1] = 0;
    return rpg_line_buf;
}}
#define RPG_LINE(n) rpg_line(n)
/* The story tables are far data too: one row at a time has a copy in RAM. */
static RpgDialogDef rpg_dialog_row;
static RpgHookDef rpg_hook_row;
static const RpgDialogDef *rpg_dialog_at(uint16_t n) {{
    pce_far_copy((uint8_t *)&rpg_dialog_row, (uint16_t)(RPG_DIALOGS_FAR + n * sizeof(RpgDialogDef)), sizeof(RpgDialogDef));
    return &rpg_dialog_row;
}}
static const RpgHookDef *rpg_hook_at(uint8_t n) {{
    pce_far_copy((uint8_t *)&rpg_hook_row, (uint16_t)(RPG_HOOKS_FAR + n * sizeof(RpgHookDef)), sizeof(RpgHookDef));
    return &rpg_hook_row;
}}
#define RPG_DIALOG_AT(n) rpg_dialog_at((uint16_t)(n))
#define RPG_HOOK_AT(n) rpg_hook_at(n)
#define RPG_DARK 31
#define RPG_BOX_TOP 3
#define RPG_INK(on) retro_pce_ink = (on) ? 0x1000u : 0
#define RPG_COLS 32
#define RPG_ROWS 28
#define RPG_TOP 1
#define RPG_UP RETRO_BTN_UP
#define RPG_DOWN RETRO_BTN_DOWN
#define RPG_LEFT RETRO_BTN_LEFT
#define RPG_RIGHT RETRO_BTN_RIGHT
#define RPG_A RETRO_BTN_A
#define RPG_B RETRO_BTN_B
#define RPG_START RETRO_BTN_START
#define RPG_PRINT(c, r, s) retro_pce_text(c, r, s)
#define RPG_TILE(c, r, t) retro_pce_tile(c, r, t, (uint8_t)(RETRO_TILE_PAL[(t) & 127u] >> 4))
#define RPG_TILE_UNDER(x, y) tile_at(x, y)
#define RPG_CLEAR() clear_screen()
#define RPG_OAM_BEGIN() retro_pce_oam_begin()
/* draw_actor_sprite takes the map position a 16x16 character stands on. */
#define RPG_SPRITE(x, y, t, big, pal) draw_actor_sprite((int16_t)((x) + ((big) ? 4 : 0)), (int16_t)((y) + ((big) ? 8 : 0)), t, pal, big)
#define RPG_OAM_END() retro_pce_oam_end()
#define RPG_BEEP() retro_pce_beep()
#define RPG_MUSIC(m) select_music(m)
#define RPG_LOAD_ROOM(r, x, y) load_room_at(r, x, y)
#if RPG_PIC_N
#define RPG_PICTURE(n, row) pic_show(n, row)
#define RPG_PICTURE_STEP() pic_step()
#define RPG_PICTURE_OFF() do {{ if (pic_on != 255) clear_screen(); }} while (0)
#else
#define RPG_PICTURE_OFF()
#endif
#define RPG_REDRAW_ROOM() do {{ RPG_PICTURE_OFF(); draw_hud(); render_viewport(); }} while (0)
#define RPG_DRAW_ACTORS() render_sprites()
#define RPG_PLAYER_SY(y) ((int16_t)((y) - ((int16_t)cam_y << 3) + ((int16_t)pad_y << 3)))
#define RPG_WIN() load_victory()
#define RPG_LOSE() load_gameover()
#define RPG_TITLE() load_menu()
#endif
{rpg_core}

static void step_gameplay(uint8_t pad, uint8_t pressed) {{
    uint8_t i;
#if RETRO_HAS_RPG
    if (rpg_frame(pressed)) return;
#endif
    ++frame_count;
    if (invuln_timer > 0) --invuln_timer;

    for (i = 0; i < entity_count; ++i) {{
        const RetroActorDef *def;
        if (!entities[i].active) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        if (def->behavior == BEHAV_TOPDOWN_PLAYER || def->behavior == BEHAV_PLATFORMER_PLAYER) {{
            int16_t nx = entities[i].x, ny = entities[i].y;
            uint8_t spd = def->speed ? def->speed : 2u;
            if (pad & RETRO_BTN_LEFT)  nx -= spd;
            if (pad & RETRO_BTN_RIGHT) nx += spd;
            if (def->behavior == BEHAV_TOPDOWN_PLAYER) {{
                step_topdown(&entities[i], def, (pad & RETRO_BTN_LEFT) != 0, (pad & RETRO_BTN_RIGHT) != 0, (pad & RETRO_BTN_UP) != 0, (pad & RETRO_BTN_DOWN) != 0);
            }} else if (nx != entities[i].x) {{
                if (!(tile_flags_at(nx + 2, entities[i].y + 2) & COLL_SOLID) &&
                    !(tile_flags_at(nx + def->hitbox_w - 2, entities[i].y + def->hitbox_h - 2) & COLL_SOLID)) {{
                    entities[i].x = nx;
                }}
            }}
            if (def->behavior == BEHAV_PLATFORMER_PLAYER) {{
                uint8_t pbw = def->hitbox_w ? def->hitbox_w : 8u, pbh = def->hitbox_h ? def->hitbox_h : 8u;
                int16_t px = entities[i].x;
                if ((pressed & RETRO_BTN_A) && entities[i].grounded) {{ entities[i].vy = (int8_t)(-(int8_t)def->jump); entities[i].grounded = 0; }}
                if (++grav_tick >= (def->gravity_interval ? def->gravity_interval : 1u)) {{
                    grav_tick = 0;
                    if (entities[i].vy < (int8_t)(def->max_fall ? def->max_fall : 4u)) entities[i].vy += (int8_t)(def->gravity ? def->gravity : 1u);
                }}
                ny = entities[i].y + entities[i].vy;
                entities[i].grounded = 0;
                if (entities[i].vy >= 0) {{
                    int16_t top = (int16_t)((ny + pbh) & ~7);
                    uint8_t under = tile_flags_at(px + 1, ny + pbh) | tile_flags_at(px + pbw - 2, ny + pbh);
                    /* One-way tiles (0x04) only catch feet that were above them. */
                    if ((under & COLL_SOLID) || ((under & 0x04u) && entities[i].y + pbh <= top)) {{
                        entities[i].y = (int16_t)(top - pbh);
                        entities[i].vy = 0; entities[i].grounded = 1;
                    }} else {{
                        entities[i].y = ny;
                    }}
                }} else {{
                    if (ny < 0) ny = 0;
                    if ((tile_flags_at(px + 1, ny) & COLL_SOLID) ||
                        (tile_flags_at(px + pbw - 2, ny) & COLL_SOLID)) {{
                        entities[i].vy = 0;
                    }} else {{
                        entities[i].y = ny;
                    }}
                }}
            }}
            if (i == 0) {{
                uint8_t ocx = cam_x, ocy = cam_y;
                center_camera(entities[0].x, entities[0].y);
                if (cam_x != ocx || cam_y != ocy) render_viewport();
            }}
        }}
#if !RETRO_HAS_RPG
        if (IS_ENEMY(entities[i].def)) step_enemy(&entities[i], def);
        apply_rules(i);
#endif
    }}
#if !RETRO_HAS_RPG
    ++enemy_tick;
    if (player_hp == 0) {{ load_gameover(); return; }}
    if (level_req != 0) {{
        uint8_t next = (level_req == 1) ? (uint8_t)(current_room + 1) : (uint8_t)(level_req - 2);
        level_req = 0;
        if (next < RETRO_ROOM_COUNT) load_room(next);
        else load_victory();
        return;
    }}
    if (score != hud_score || player_hp != hud_hp) draw_hud();
#else
    if (entity_count > 0 && rpg_explore(0, pad, pressed)) return;
#endif
    render_sprites();
}}

int main(void) {{
    retro_pce_init_data();
    active_music = -1;
    retro_pce_init();
    retro_pce_load_palettes(RETRO_PCE_TEXT_PAL, RETRO_PCE_PAL_FAR);
    retro_pce_upload_bg_tiles(RETRO_PCE_BG_FAR, RETRO_PCE_BG_COUNT);
    retro_pce_upload_spr_tiles(RETRO_PCE_SPR_FAR, RETRO_PCE_SPR_COUNT);

#if RETRO_HAS_RPG
    {{
        uint8_t i;
        for (i = 1; i < 3; ++i) pce_vce_write(VCE_COLOR_INDEX(1, i), RETRO_PCE_TEXT_PAL[i]);
        pce_vce_write(VCE_COLOR_INDEX(1, 2), RETRO_PCE_HIGHLIGHT);
        pce_vce_write(VCE_COLOR_INDEX(1, 3), RETRO_PCE_HIGHLIGHT);
        pce_vce_write(VCE_COLOR_INDEX(2, 3), 0);
        pce_vce_write(0x0100u, 0); /* around the picture */
        retro_pce_blank = 0x2100u;
    }}
    rpg_new_game();
#endif
    if (RETRO_START_IS_MENU) load_menu();
    else load_room(RETRO_START_INDEX);
    retro_pce_display_on();

    for (;;) {{
        uint8_t pad = retro_pce_read_pad();
        uint8_t pressed = (uint8_t)(pad & (uint8_t)(~prev_pad));
        prev_pad = pad;

        if (screen_mode == 0) {{
            if (pressed & (RETRO_BTN_UP | RETRO_BTN_DOWN)) {{
                title_cursor ^= 1u;
                retro_pce_beep();
                draw_title();
            }}
            if (pressed & (RETRO_BTN_START | RETRO_BTN_A)) {{
                retro_pce_beep();
#if RETRO_HAS_RPG
                if (title_cursor == 1) {{
                    screen_mode = rpg_resume() ? 1 : 0;
                    retro_pce_wait_vblank();
                    continue;
                }}
                screen_mode = 1;
                rpg_begin(RETRO_MENU_TARGET_ROOM);
#else
                score = 0;
                load_room(RETRO_MENU_TARGET_ROOM);
                player_hp = RETRO_ACTOR_DEFS[entities[0].def].hp;
                draw_hud();
#endif
            }}
        }} else if (screen_mode == 1) {{
            if (!paused) {{
                step_gameplay(pad, pressed);
            }}
        }} else {{
            if (pressed & (RETRO_BTN_START | RETRO_BTN_A)) {{
#if RETRO_HAS_RPG
                if (!(screen_mode == 2 && rpg_continue()))
#endif
                load_menu();
            }}
        }}

        retro_pce_wait_vblank();
    }}
}}
"#,
        coll_solid = COLL_SOLID,
        coll_hazard = COLL_HAZARD,
        behav_plat = BEHAV_PLATFORMER_PLAYER,
        behav_top = BEHAV_TOPDOWN_PLAYER,
        rpg_decls = crate::apps::retro::rpg_core::DECLS_C,
        rpg_core = crate::apps::retro::rpg_core::core_c(),
        end_screen_defines = crate::apps::retro::platformer::end_screen_defines(&ir),
        topdown_step = crate::apps::retro::platformer::topdown_step_c("uint8_t", "int16_t"),
        enemy_step = crate::apps::retro::platformer::enemy_step_c("uint8_t", "int16_t"),
        apply_rules = crate::apps::retro::platformer::apply_rules_c(&rules, "uint8_t", "int16_t"),
    );

    let main_path = dir.join("main.c");
    fs::write(&main_path, main_c).context("writing PCE main.c")?;
    Ok(main_path)
}

/// Data the build appends to the HuCard after the 48 KB that stay mapped.
const FAR_DATA: &str = "far_data.bin";
/// `PCE_FAR_BANK` in the HAL.
const FAR_BANK: usize = 6;

/// Build a `.pce` HuCard ROM using `llvm-mos` (`mos-pce-clang`).
pub fn build_pce_rom(
    doc: &RuneDocument,
    toolchain: &DetectedToolchain,
    output: &Path,
    emit_c_dir: Option<&Path>,
) -> Result<()> {
    let temp_dir;
    let work_dir: &Path = match emit_c_dir {
        Some(d) => d,
        None => {
            temp_dir = tempfile::tempdir().context("creating temporary PCE build directory")?;
            temp_dir.path()
        }
    };
    let main_c = emit_pce_c_project(doc, work_dir)?;
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let status = Command::new(&toolchain.compiler_path)
        .args([
            "-Oz",
            "-mlto-zp=0",
            "-Wl,--defsym=__rom_bank0=0x4000",
            "-Wl,--defsym=__rom_bank0_size=0xC000",
        ])
        .arg("-I")
        .arg(work_dir)
        .arg(&main_c)
        .arg("-o")
        .arg(output)
        .status()
        .with_context(|| format!("invoking mos-pce-clang ({})", toolchain.compiler_path.display()))?;
    if !status.success() {
        bail!("mos-pce-clang failed with exit status {:?}", status.code());
    }
    // Pad HuCard ROM to a standard power-of-two size (minimum 64 KB) for Mednafen/Ares compatibility.
    let mut rom = fs::read(output).with_context(|| format!("reading {}", output.display()))?;
    let far = fs::read(work_dir.join(FAR_DATA)).context("reading PCE far data")?;
    ensure!(rom.len() <= 0xC000, "PC Engine code and tables must fit in 48 KB");
    rom.resize(0xC000, 0xFF);
    rom.extend_from_slice(&far);
    fs::write(output, &rom).with_context(|| format!("writing {}", output.display()))?;
    let mut target_size = 65536usize;
    while target_size < rom.len() {
        target_size *= 2;
    }
    if rom.len() < target_size {
        rom.resize(target_size, 0xFF);
        fs::write(output, &rom).with_context(|| format!("padding {}", output.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_table_keeps_its_rows_and_its_place() {
        let mut hdr = String::from(
            "typedef struct { uint16_t line; uint8_t n; int16_t set; } Row;\nstatic const Row ROWS[2] = {\n    { 258, 3, -1 }, /* first, {odd} */\n    { 0, 255, 7 }\n};\nint after;\n",
        );
        let mut far = vec![9, 9];
        move_table(&mut hdr, &mut far, "ROWS", "Row").unwrap();
        assert_eq!(far, [9, 9, 2, 1, 3, 255, 255, 0, 0, 255, 7, 0]);
        assert!(hdr.contains("#define ROWS_FAR 2u\n_Static_assert(sizeof(Row) == 5,"));
        assert!(!hdr.contains("ROWS[2]") && hdr.contains("int after;"));

        // Text has an address, so a table with names must stay where it is.
        let mut named = String::from("typedef struct { const char *name; } Row;\nstatic const Row ROWS[1] = {\n    { \"A\" }\n};\n");
        assert!(move_table(&mut named, &mut far, "ROWS", "Row").is_err());
    }


    #[test]
    fn pce_vce_color_encodes_grb333() {
        // Pure red (0xFF0000): r3=7 -> 7 << 3 = 0x0038
        assert_eq!(rgb_to_pce_vce(0xFF0000), 0x0038);
        // Pure green (0x00FF00): g3=7 -> 7 << 6 = 0x01C0
        assert_eq!(rgb_to_pce_vce(0x00FF00), 0x01C0);
        // Pure blue (0x0000FF): b3=7 -> 0x0007
        assert_eq!(rgb_to_pce_vce(0x0000FF), 0x0007);
        // White (0xFFFFFF): 0x01FF
        assert_eq!(rgb_to_pce_vce(0xFFFFFF), 0x01FF);
    }

    #[test]
    fn pce_psg_period_matches_huc6280_formula() {
        assert_eq!(freq_to_pce_psg_period(0), 0);
        // A4 = 440 Hz -> round(111861 / 440) = 254
        assert_eq!(freq_to_pce_psg_period(440), 254);
    }
}
