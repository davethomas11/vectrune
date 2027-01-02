//! Tier 3 (ARM7 & 68000 family) codegen & ROM build driver:
//! - Game Boy Advance (`gba` -> `.gba`, standalone `arm-none-eabi-gcc` with custom crt0 & linker script)
//! - Neo Geo (`neogeo` -> `.neo`, `NGDevKit` / `m68k-elf-gcc`)
//! - Commodore Amiga (`amiga` -> `.adf`, `Amiga GCC` / `m68k-elf-gcc`)

use crate::apps::retro::console_art::{self, is_art};
use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::picture;
use crate::apps::retro::look;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesCompiledGame, BEHAV_PLATFORMER_PLAYER, BEHAV_TOPDOWN_PLAYER, COLL_HAZARD, COLL_SOLID,
};
use crate::apps::retro::parse_and_validate;
use crate::apps::retro::snes_codegen::rgb_to_snes_color;
use crate::apps::retro::toolchain::DetectedToolchain;
use crate::rune_ast::RuneDocument;
use anyhow::{bail, ensure, Context, Result};
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

/// Encode 64 4-bit pixel indices into a 32-byte GBA 4bpp tile (low nibble = left pixel, high nibble = right pixel).
pub fn encode_gba_tile_4bpp(pixels_8x8: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for row in 0..8 {
        for pair in 0..4 {
            let left = pixels_8x8.get(row * 8 + pair * 2).copied().unwrap_or(0) & 0x0F;
            let right = pixels_8x8.get(row * 8 + pair * 2 + 1).copied().unwrap_or(0) & 0x0F;
            out[row * 4 + pair] = (right << 4) | left;
        }
    }
    out
}

fn nes_2bpp_to_gba_4bpp(tile_2bpp: &[u8], slot: u8) -> [u8; 32] {
    encode_gba_tile_4bpp(&crate::apps::retro::nes_assets::slotted_pixels(tile_2bpp, slot))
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

fn c_escape(s: &str) -> String {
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

fn freq_to_gb_period(hz: u16) -> u16 {
    if hz < 64 {
        return 0;
    }
    let div = 131072u32 / (hz as u32);
    if div >= 2048 {
        0
    } else {
        (2048 - div) as u16
    }
}

const GBA_LINKER_SCRIPT: &str = r#"MEMORY {
    ROM   (rx)  : ORIGIN = 0x08000000, LENGTH = 32M
    IWRAM (rwx) : ORIGIN = 0x03000000, LENGTH = 32K
}
ENTRY(_header)
SECTIONS {
    .text : {
        KEEP(*(.gba_header))
        *(.text .text.*)
        *(.rodata .rodata.*)
        . = ALIGN(4);
    } > ROM

    __data_load = LOADADDR(.data);
    .data : {
        __data_start = .;
        *(.data .data.*)
        . = ALIGN(4);
        __data_end = .;
    } > IWRAM AT> ROM

    .bss (NOLOAD) : {
        __bss_start = .;
        *(.bss .bss.* COMMON)
        . = ALIGN(4);
        __bss_end = .;
    } > IWRAM
}
"#;

const GBA_CRT0_S: &str = r#"    .section .gba_header, "ax"
    .arm
    .global _header
_header:
    b _start
    /* 156-byte logo area + 32-byte title/code/checksum area (patched by Vectrune) */
    .space 188, 0

    .text
    .arm
    .global _start
_start:
    ldr sp, =0x03007F00

    /* Copy .data from ROM to IWRAM */
    ldr r0, =__data_load
    ldr r1, =__data_start
    ldr r2, =__data_end
1:
    cmp r1, r2
    bge 2f
    ldr r3, [r0], #4
    str r3, [r1], #4
    b 1b
2:
    /* Zero .bss */
    ldr r1, =__bss_start
    ldr r2, =__bss_end
    mov r3, #0
3:
    cmp r1, r2
    bge 4f
    str r3, [r1], #4
    b 3b
4:
    ldr r0, =main
    bx r0
5:
    b 5b
"#;

fn emit_pictures(hdr: &mut String, ir: &NesCompiledGame) {
    let pictures = ir.rpg.as_ref().map(|r| picture::rom_pictures(r, Chipset::Gba)).unwrap_or_default();
    if pictures.is_empty() {
        return;
    }
    let mut table = String::new();
    for (n, p) in pictures.iter().enumerate() {
        let (map, moves) = p.map_words(|c| {
            (c.palette as u16 + 1) << 12 | (c.flip_y as u16) << 11 | (c.flip_x as u16) << 10 | (128 + c.tile)
        });
        // The left pixel sits in the low bits here.
        let tiles = p.tiles.iter().flat_map(picture::packed_4bpp).map(|w| w.swap_bytes() >> 4 & 0x0F0F_0F0F | (w.swap_bytes() & 0x0F0F_0F0F) << 4);
        for (kind, name, words) in [
            ("uint16_t", "PAL", picture::c_words(p.palette_words(8, rgb_to_snes_color).into_iter().map(u32::from))),
            ("uint32_t", "TILES", picture::c_words(tiles)),
            ("uint16_t", "MAP", picture::c_words(map.into_iter().map(u32::from))),
            ("uint16_t", "MOVES", picture::c_words(moves.into_iter().map(u32::from))),
        ] {
            let _ = writeln!(hdr, "static const {kind} RPG_PIC_{n}_{name}[] = {{{words} }};");
        }
        let _ = writeln!(table, "    {{ RPG_PIC_{n}_PAL, RPG_PIC_{n}_TILES, RPG_PIC_{n}_MAP, RPG_PIC_{n}_MOVES, {}, {} }},", p.tiles.len(), p.rows);
    }
    let _ = writeln!(
        hdr,
        "typedef struct {{ const uint16_t *pal; const uint32_t *tiles; const uint16_t *map; const uint16_t *moves; uint16_t tile_n; uint16_t rows; }} RpgPicDef;\n\
         static const RpgPicDef RPG_PICS[{}] = {{\n{table}}};",
        pictures.len()
    );
}

/// Emit a complete Tier 3 C project (`game_data.h`, `main.c`, `Makefile`, plus `crt0.s`/`gba.ld` for GBA).
pub fn emit_tier3_c_project(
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

    let bg_tile_count: usize = 128;
    let mut max_spr_tile: usize = 32;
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

    let mut bg_tiles = Vec::with_capacity(bg_tile_count * 32);
    // The GBA keeps the left pixel in the low bits.
    let packed = |t: [u8; 64]| picture::packed_4bpp(&t).into_iter().flat_map(|w| w.to_be_bytes().map(|b| b.rotate_left(4)));
    for t in 0..bg_tile_count {
        if is_art(t) {
            bg_tiles.extend(packed(room_art.tile(t)));
        } else {
            bg_tiles.extend_from_slice(&nes_2bpp_to_gba_4bpp(&ir.chr_rom[t * 16..(t + 1) * 16], ir.tile_slots[t]));
        }
    }
    // An RPG's letters and windows have palette 0 to themselves, with the look's own inks.
    let plain = |t: &[u8; 64]| packed(t.map(|c| c.wrapping_sub(1)));
    let ui = look::ui(doc, &ir, chipset)?.filter(|_| chipset == Chipset::Gba);
    if let Some(ui) = &ui {
        bg_tiles.splice(..32, plain(&ui.windows[0]));
        bg_tiles.splice(0x20 * 32..0x60 * 32, ui.small.iter().flat_map(plain));
    }
    let spr_tiles: Vec<u8> = (0..spr_tile_count).flat_map(|t| packed(sprite_art.tile(t))).collect();

    // Palette 0 is for text. Rooms and pictures take turns with the next ones.
    let bg_colors = crate::apps::retro::nes_assets::slotted_palette(&ir.bg_palettes);
    let mut bg_pal = [0u16; 16];
    for i in 0..13 {
        bg_pal[i] = rgb_to_snes_color(NES_PALETTE_RGB[(bg_colors[i] & 0x3F) as usize]);
    }
    bg_pal[15] = rgb_to_snes_color(0xFFFFFF);
    if let Some(ui) = &ui {
        bg_pal[..7].copy_from_slice(&look::colors_4bpp(&ui.look, false).map(rgb_to_snes_color));
    }

    let mut hdr = String::with_capacity(64 * 1024);
    let _ = writeln!(
        hdr,
        "/* Auto-generated by Vectrune Retro ({}) for {} */",
        chipset.display_name(),
        ir.name
    );
    hdr.push_str("#ifndef VECTRUNE_TIER3_GAME_DATA_H\n#define VECTRUNE_TIER3_GAME_DATA_H\n\n#include <stdint.h>\n\n");
    hdr.push_str("static const uint16_t RETRO_BG_PAL[16] = {");
    for c in bg_pal {
        let _ = write!(hdr, " 0x{c:04X},");
    }
    hdr.push_str(" };\n");
    let words = |w: Vec<u16>| picture::c_words(w.into_iter().map(u32::from));
    let _ = writeln!(hdr, "static const uint16_t RETRO_ROOM_PAL[96] = {{{}}};", words(room_art.palette_words(6, 16, 1, rgb_to_snes_color)));
    let _ = writeln!(hdr, "static const uint16_t RETRO_SPR_PAL[128] = {{{}}};", words(sprite_art.palette_words(8, 16, 1, rgb_to_snes_color)));
    let cells = room_art.cells(|n| n as u32, |n, p| (p + 1) << 12 | n as u32);
    let _ = writeln!(hdr, "/* Each tile as the tile map holds it */\nstatic const uint16_t RETRO_TILE_CELL[128] = {{{}}};", picture::c_words(cells));
    let _ = writeln!(hdr, "static const uint8_t RETRO_SPR_PAL_OF[128] = {{{}}};\n", picture::c_words(sprite_art.palette_of.iter().map(|&p| p as u32)));
    if let Some(ui) = &ui {
        let faces = look::faces(&ir, &ui.look, &sprite_art);
        let face_tiles: Vec<[u8; 64]> = faces.iter().flat_map(|f| f.0.iter().copied()).collect();
        for (name, tiles) in [("UI", &ui.windows), ("TALL", &ui.tall), ("FACE", &face_tiles)] {
            let bytes: Vec<u8> = tiles.iter().flat_map(plain).collect();
            let _ = writeln!(hdr, "static const uint8_t RETRO_{name}_TILES[{}] __attribute__((aligned(4))) = {{", bytes.len().max(4));
            write_u8_array(&mut hdr, &bytes);
            hdr.push_str("};\n");
        }
        let _ = writeln!(hdr, "static const uint16_t RETRO_INK_PAL[7] = {{{}}};", words(look::colors_4bpp(&ui.look, true).map(rgb_to_snes_color).to_vec()));
        let _ = writeln!(hdr, "static const uint8_t RETRO_FACE_PAL[{}] = {{{}}};", faces.len() * 4 + 1, picture::c_words(faces.iter().flat_map(|f| f.1).map(u32::from)));
        let _ = writeln!(hdr, "/* The fill of a window from top to bottom */\n#define RETRO_FADE_N {}\nstatic const uint16_t RETRO_FADE[RETRO_FADE_N] = {{{}}};", look::FADE, words(ui.look.fade().map(rgb_to_snes_color).to_vec()));
    }
    let _ = writeln!(hdr, "static const uint8_t RETRO_BG_TILES[{} * 32] __attribute__((aligned(4))) = {{", bg_tile_count);
    write_u8_array(&mut hdr, &bg_tiles);
    let _ = writeln!(hdr, "}};\nstatic const uint8_t RETRO_SPR_TILES[{} * 32] __attribute__((aligned(4))) = {{", spr_tile_count);
    write_u8_array(&mut hdr, &spr_tiles);
    hdr.push_str("};\nstatic const uint8_t RETRO_TILE_FLAGS[128] = {");
    write_u8_array(&mut hdr, &ir.tile_flags[..128]);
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
            "    {{ {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {} }},",
            stile, is16, a.palette_slot, a.behavior, a.hitbox_w, a.hitbox_h, a.speed, a.gravity, a.jump, a.hp,
            a.gravity_interval, a.max_fall
        );
    }
    if ir.actors.is_empty() {
        hdr.push_str("    { 1, 0, 0, 0, 8, 8, 2, 1, 5, 3, 4, 4 },\n");
    }
    hdr.push_str("};\n\n");
    hdr.push_str(&console_art::walk_c(&ir, spr_tile_count));

    // RLE rooms
    let room_count = ir.rooms.len().max(1);
    let _ = writeln!(hdr, "#define RETRO_ROOM_COUNT {room_count}");
    hdr.push_str("typedef struct { uint8_t actor_def; uint8_t tx; uint8_t ty; } RetroSpawn;\n");
    for (ri, rm) in ir.rooms.iter_mut().enumerate() {
        let mut rle = Vec::with_capacity(256);
        let mut i = 0usize;
        while i < rm.full_tiles.len() {
            let raw = rm.full_tiles[i];
            let val = if raw < 128 { raw } else { 0 };
            let mut run = 1u8;
            while i + (run as usize) < rm.full_tiles.len() && run < 255 {
                let nxt = rm.full_tiles[i + (run as usize)];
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
        let _ = writeln!(hdr, "static const uint8_t RETRO_ROOM_{ri}_MAP[{}] = {{", rle.len());
        write_u8_array(&mut hdr, &rle);
        hdr.push_str("};\n");
        let sp_len = rm.full_spawns.len().max(1);
        let _ = writeln!(hdr, "#define RETRO_ROOM_{ri}_SPAWN_COUNT {}", rm.full_spawns.len());
        let _ = writeln!(hdr, "static const RetroSpawn RETRO_ROOM_{ri}_SPAWNS[{sp_len}] = {{");
        if rm.full_spawns.is_empty() {
            hdr.push_str("    { 0, 2, 2 },\n");
        } else {
            for &(aid, stx, sty) in &rm.full_spawns {
                let _ = writeln!(hdr, "    {{ {aid}, {stx}, {sty} }},");
            }
        }
        hdr.push_str("};\n");
        rm.offset_x = 0;
        rm.offset_y = 0;
    }
    hdr.push_str("static const uint8_t RETRO_ROOM_W[RETRO_ROOM_COUNT] = { ");
    for rm in &ir.rooms { let _ = write!(hdr, "{}, ", rm.full_w); }
    hdr.push_str("};\nstatic const uint8_t RETRO_ROOM_H[RETRO_ROOM_COUNT] = { ");
    for rm in &ir.rooms { let _ = write!(hdr, "{}, ", rm.full_h); }
    hdr.push_str("};\nstatic const uint8_t * const RETRO_ROOM_MAPS[RETRO_ROOM_COUNT] = { ");
    for ri in 0..room_count { let _ = write!(hdr, "RETRO_ROOM_{ri}_MAP, "); }
    hdr.push_str("};\nstatic const RetroSpawn * const RETRO_ROOM_SPAWNS[RETRO_ROOM_COUNT] = { ");
    for ri in 0..room_count { let _ = write!(hdr, "RETRO_ROOM_{ri}_SPAWNS, "); }
    hdr.push_str("};\nstatic const uint8_t RETRO_ROOM_SPAWN_COUNTS[RETRO_ROOM_COUNT] = { ");
    for ri in 0..room_count { let _ = write!(hdr, "RETRO_ROOM_{ri}_SPAWN_COUNT, "); }
    hdr.push_str("};\nstatic const int8_t RETRO_ROOM_MUSIC[RETRO_ROOM_COUNT] = { ");
    for rm in &ir.rooms { let _ = write!(hdr, "{}, ", rm.music_index); }
    hdr.push_str("};\n\n");

    // 2-channel DMG/GBA PSG music tables (direct 11-bit GB periods!)
    let mut period_lut: Vec<u16> = vec![0];
    for track in &ir.music {
        for n in track.lead.iter().chain(track.bass.iter()) {
            let p = freq_to_gb_period(n.freq_hz);
            if p > 0 && !period_lut.contains(&p) && period_lut.len() < 255 {
                period_lut.push(p);
            }
        }
    }
    let lut_idx = |hz: u16| -> u8 {
        let p = freq_to_gb_period(hz);
        if p == 0 { return 0; }
        period_lut.iter().enumerate().skip(1)
            .min_by_key(|(_, &v)| (v as i32 - p as i32).abs())
            .map(|(i, _)| i as u8).unwrap_or(0)
    };
    let music_count = ir.music.len();
    let (title, subtitle, title_music) = if let Some(m) = ir.menus.first() {
        (c_escape(&m.title), c_escape(&m.subtitle), m.music_index)
    } else {
        (c_escape(&ir.name), "PRESS START".to_string(), -1)
    };
    let _ = writeln!(hdr, "#define RETRO_MUSIC_COUNT {music_count}");
    let _ = writeln!(hdr, "#define RETRO_TITLE_MUSIC_INDEX {title_music}");
    let _ = write!(hdr, "static const uint16_t RETRO_GB_PERIOD_LUT[{}] = {{", period_lut.len());
    for p in &period_lut { let _ = write!(hdr, " {p},"); }
    hdr.push_str(" };\n");
    for (idx, track) in ir.music.iter().enumerate() {
        let _ = write!(hdr, "static const uint8_t RETRO_MUSIC_{idx}_LEAD[] = {{");
        if track.lead.is_empty() { hdr.push_str(" 0, 8"); } else {
            for n in &track.lead { let _ = write!(hdr, " {}, {},", lut_idx(n.freq_hz), n.frames.max(1)); }
        }
        let _ = write!(hdr, " }};\nstatic const uint8_t RETRO_MUSIC_{idx}_BASS[] = {{");
        if track.bass.is_empty() { hdr.push_str(" 0, 8"); } else {
            for n in &track.bass { let _ = write!(hdr, " {}, {},", lut_idx(n.freq_hz), n.frames.max(1)); }
        }
        hdr.push_str(" };\n");
    }
    let mtbl = music_count.max(1);
    let _ = writeln!(hdr, "static const uint8_t * const RETRO_MUSIC_LEAD[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str(" 0,"); } else { for i in 0..music_count { let _ = write!(hdr, " RETRO_MUSIC_{i}_LEAD,"); } }
    let _ = writeln!(hdr, " }};\nstatic const uint16_t RETRO_MUSIC_LEAD_LEN[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str(" 0,"); } else { for t in &ir.music { let _ = write!(hdr, " {},", t.lead.len() * 2); } }
    let _ = writeln!(hdr, " }};\nstatic const uint8_t * const RETRO_MUSIC_BASS[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str(" 0,"); } else { for i in 0..music_count { let _ = write!(hdr, " RETRO_MUSIC_{i}_BASS,"); } }
    let _ = writeln!(hdr, " }};\nstatic const uint16_t RETRO_MUSIC_BASS_LEN[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str(" 0,"); } else { for t in &ir.music { let _ = write!(hdr, " {},", t.bass.len() * 2); } }
    let _ = writeln!(hdr, " }};\nstatic const uint8_t RETRO_MUSIC_LOOPS[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str(" 0,"); } else { for t in &ir.music { let _ = write!(hdr, " {},", if t.loop_track { 1 } else { 0 }); } }
    hdr.push_str(" };\n\n");

    let _ = writeln!(hdr, "#define RETRO_START_IS_MENU {}", if ir.start_is_menu { 1 } else { 0 });
    let _ = writeln!(hdr, "#define RETRO_MENU_TITLE \"{title}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_TARGET_ROOM {}", ir.menus.first().map_or(0, |m| m.target_room));
    let _ = writeln!(hdr, "#define RETRO_MENU_SUBTITLE \"{subtitle}\"");
    crate::apps::retro::rpg_core::emit_tables(&mut hdr, &ir, crate::apps::retro::chipset::Chipset::Gba);
    emit_pictures(&mut hdr, &ir);
    let max_tiles = ir.rooms.iter().map(|r| r.full_w as usize * r.full_h as usize).max().unwrap_or(0).max(360);
    let _ = writeln!(hdr, "#define RETRO_ROOM_TILES_MAX {max_tiles}");
    hdr.push_str("#endif /* VECTRUNE_TIER3_GAME_DATA_H */\n");
    fs::write(dir.join("game_data.h"), hdr).context("writing Tier 3 game_data.h")?;

    let rules = crate::apps::retro::platformer::rules_c(&ir.rules, "uint8_t", "invuln", "gba_beep()");

    let (main_c, makefile) = match chipset {
        Chipset::Gba => {
            fs::write(dir.join("gba.ld"), GBA_LINKER_SCRIPT).context("writing gba.ld")?;
            fs::write(dir.join("crt0.s"), GBA_CRT0_S).context("writing crt0.s")?;
            (
                format!(
                    r#"/* Auto-generated by Vectrune Retro — Game Boy Advance ({name}) */
#include <stdint.h>
#include "game_data.h"

#define REG_DISPCNT    (*(volatile uint16_t *)0x04000000)
#define REG_VCOUNT     (*(volatile uint16_t *)0x04000006)
#define REG_BG0CNT     (*(volatile uint16_t *)0x04000008)
#define REG_SOUND1CNT_L (*(volatile uint16_t *)0x04000060)
#define REG_SOUND1CNT_H (*(volatile uint16_t *)0x04000062)
#define REG_SOUND1CNT_X (*(volatile uint16_t *)0x04000064)
#define REG_SOUND2CNT_L (*(volatile uint16_t *)0x04000068)
#define REG_SOUND2CNT_H (*(volatile uint16_t *)0x0400006C)
#define REG_SOUNDCNT_L (*(volatile uint16_t *)0x04000080)
#define REG_SOUNDCNT_H (*(volatile uint16_t *)0x04000082)
#define REG_SOUNDCNT_X (*(volatile uint16_t *)0x04000084)
#define REG_KEYINPUT   (*(volatile uint16_t *)0x04000130)

#define MEM_BG_PAL     ((volatile uint16_t *)0x05000000)
#define MEM_OBJ_PAL    ((volatile uint16_t *)0x05000200)
#define MEM_VRAM       ((volatile uint16_t *)0x06000000)
#define MEM_BG0_MAP    ((volatile uint16_t *)0x0600F000)
#define MEM_OBJ_TILES  ((volatile uint16_t *)0x06010000)
#define MEM_OAM        ((volatile uint16_t *)0x07000000)

#define KEY_A      0x0001
#define KEY_B      0x0002
#define KEY_SELECT 0x0004
#define KEY_START  0x0008
#define KEY_RIGHT  0x0010
#define KEY_LEFT   0x0020
#define KEY_UP     0x0040
#define KEY_DOWN   0x0080

#define MAX_ENTITIES 24
#define COLL_SOLID   0x{coll_solid:02X}
#define COLL_HAZARD  0x{coll_hazard:02X}
#define BEHAV_PLATFORMER_PLAYER {behav_plat}
#define BEHAV_TOPDOWN_PLAYER    {behav_top}

typedef struct {{ uint8_t active; uint8_t def; int16_t x; int16_t y; int16_t base_y; int8_t vx; int8_t vy; uint8_t grounded; }} Entity;
static Entity entities[MAX_ENTITIES];
static uint8_t room_tiles[RETRO_ROOM_TILES_MAX];
static uint8_t room_w = 20;
static uint8_t room_h = 18;
static uint8_t room_off_x = 0;
static uint8_t room_off_y = 0;
static uint8_t cam_x = 0;
static uint8_t cam_y = 0;
static uint8_t game_mode = RETRO_START_IS_MENU ? 0 : 2;
static uint8_t player_hp = 58;
static uint16_t score = 0, hud_score = 0;
static uint8_t hud_hp = 0, invuln = 0, current_room = 0;
static int16_t spawn_x = 16, spawn_y = 16;
static uint16_t prev_keys = 0;
static uint8_t oam_slot = 0;
{rpg_decls}
/* 2-channel DMG/GBA PSG sequencer */
static const uint8_t *m_lead = 0;
static uint16_t m_lead_len = 0, m_lead_pos = 0;
static uint8_t m_lead_wait = 0;
static const uint8_t *m_bass = 0;
static uint16_t m_bass_len = 0, m_bass_pos = 0;
static uint8_t m_bass_wait = 0;
static uint8_t m_loop = 1, m_on = 0;
static int8_t active_music = -2;

#if RETRO_HAS_RPG
/* The fill of windows is the backdrop color, and DMA changes it after every line. */
#define REG_DMA0SAD    (*(volatile uint32_t *)0x040000B0)
#define REG_DMA0DAD    (*(volatile uint32_t *)0x040000B4)
#define REG_DMA0CNT    (*(volatile uint32_t *)0x040000B8)
static uint16_t fade_line[161];
static uint8_t fade_top[2], fade_rows[2];
static void fade_window(uint8_t n, uint8_t row, uint8_t rows) {{
    uint16_t y, i, c = RETRO_FADE[0];
    fade_top[n] = row;
    fade_rows[n] = rows;
    for (y = 0; y < 160; ++y) {{
        for (i = 0; i < 2; ++i) {{
            uint16_t top = (uint16_t)(fade_top[i] << 3), h = (uint16_t)(fade_rows[i] << 3);
            if (y >= top && y < top + h) c = RETRO_FADE[(y - top) * RETRO_FADE_N / h];
        }}
        fade_line[y] = c;
    }}
    fade_line[160] = c;
}}
#define RPG_SHADE(n, row, rows) fade_window(n, row, rows)
#endif
static void gba_wait_vblank(void) {{
    while (REG_VCOUNT >= 160) {{}}
    while (REG_VCOUNT < 160) {{}}
#if RETRO_HAS_RPG
    REG_DMA0CNT = 0;
    MEM_BG_PAL[0] = fade_line[0];
    REG_DMA0SAD = (uint32_t)&fade_line[1];
    REG_DMA0DAD = (uint32_t)MEM_BG_PAL;
    REG_DMA0CNT = 0xA2400001; /* one color a line, to the same place, again every line */
#endif
}}

static void gba_audio_init(void) {{
    REG_SOUNDCNT_X = 0x0080;
    REG_SOUNDCNT_L = 0xFF77;
    REG_SOUNDCNT_H = 0x0002;
    REG_SOUND1CNT_L = 0x0000;
}}

static void select_music(int8_t idx) {{
    if (idx == active_music) return;
    active_music = idx;
    if (idx >= 0 && idx < RETRO_MUSIC_COUNT) {{
        uint8_t ui = (uint8_t)idx;
        m_lead = RETRO_MUSIC_LEAD[ui];
        m_lead_len = RETRO_MUSIC_LEAD_LEN[ui];
        m_lead_pos = 0;
        m_lead_wait = 1;
        m_bass = RETRO_MUSIC_BASS[ui];
        m_bass_len = RETRO_MUSIC_BASS_LEN[ui];
        m_bass_pos = 0;
        m_bass_wait = 1;
        m_loop = RETRO_MUSIC_LOOPS[ui];
        m_on = 1;
    }} else {{
        m_on = 0;
        REG_SOUND1CNT_H = 0x0000;
        REG_SOUND2CNT_L = 0x0000;
    }}
}}

static void music_tick(void) {{
    if (!m_on) return;
    if (m_lead && m_lead_len > 0) {{
        if (m_lead_wait > 0) m_lead_wait--;
        if (m_lead_wait == 0) {{
            if (m_lead_pos + 1 >= m_lead_len) {{
                if (m_loop) m_lead_pos = 0;
                else {{ m_on = 0; return; }}
            }}
            uint8_t idx = m_lead[m_lead_pos];
            uint8_t dur = m_lead[m_lead_pos + 1];
            m_lead_pos += 2;
            m_lead_wait = dur ? dur : 8;
            if (idx > 0) {{
                REG_SOUND1CNT_H = 0xA080;
                REG_SOUND1CNT_X = (uint16_t)(0x8000 | RETRO_GB_PERIOD_LUT[idx]);
            }} else {{
                REG_SOUND1CNT_H = 0x0000;
            }}
        }}
    }}
    if (m_bass && m_bass_len > 0) {{
        if (m_bass_wait > 0) m_bass_wait--;
        if (m_bass_wait == 0) {{
            if (m_bass_pos + 1 >= m_bass_len) {{
                if (m_loop) m_bass_pos = 0;
                else return;
            }}
            uint8_t idx = m_bass[m_bass_pos];
            uint8_t dur = m_bass[m_bass_pos + 1];
            m_bass_pos += 2;
            m_bass_wait = dur ? dur : 8;
            if (idx > 0) {{
                REG_SOUND2CNT_L = 0x7080;
                REG_SOUND2CNT_H = (uint16_t)(0x8000 | RETRO_GB_PERIOD_LUT[idx]);
            }} else {{
                REG_SOUND2CNT_L = 0x0000;
            }}
        }}
    }}
}}

/* A short blip on channel 1; the next music note takes the channel back. */
static void gba_beep(void) {{
    REG_SOUND1CNT_H = 0xF180;
    REG_SOUND1CNT_X = 0x8000 | 1850;
}}

#if RPG_PIC_N
/* Pictures use palettes 1 to 8 and the tiles after the font. `clear_screen` takes them down. */
static uint8_t pic_on = 255, pic_row = 0, pic_beat = 0, pic_wait = 0;
static void pic_show(uint8_t n, uint8_t row) {{
    const RpgPicDef *p = &RPG_PICS[n];
    uint32_t i;
    for (i = 0; i < (uint32_t)p->tile_n * 16; ++i) MEM_VRAM[128 * 16 + i] = ((const uint16_t *)p->tiles)[i];
    for (i = 0; i < 8 * 16; ++i) MEM_BG_PAL[16 + i] = p->pal[i];
    for (i = 0; i < (uint32_t)p->rows * 30; ++i) MEM_BG0_MAP[((row + i / 30) << 5) + i % 30] = p->map[i];
    pic_on = n; pic_row = row; pic_beat = 0; pic_wait = 30;
}}
static void pic_step(void) {{
    const uint16_t *m;
    if (pic_on == 255 || --pic_wait) return;
    pic_wait = 30;
    pic_beat ^= 1;
    for (m = RPG_PICS[pic_on].moves; *m != 0xFFFF; m += 3) {{
        MEM_BG0_MAP[((pic_row + m[0] / 30) << 5) + m[0] % 30] = m[1 + pic_beat];
    }}
}}
#endif

static void clear_screen(void) {{
    uint32_t i;
    for (i = 0; i < 1024; ++i) MEM_BG0_MAP[i] = 0;
#if RPG_PIC_N
    if (pic_on != 255) for (i = 0; i < 96; ++i) MEM_BG_PAL[16 + i] = RETRO_ROOM_PAL[i];
    pic_on = 255;
#endif
}}

static uint16_t text_ink = 0; /* the palette of text, as the map has it */
static void print_at(uint16_t col, uint16_t row, const char *txt) {{
    uint16_t c = col;
    if (!txt || row >= 20) return;
    while (*txt && c < 30) {{
        uint8_t ch = (uint8_t)(*txt++);
        if (ch >= 'a' && ch <= 'z') ch = (uint8_t)(ch - 32);
        if (ch > 0x5F) ch = 0x20;
        MEM_BG0_MAP[(row << 5) + c] = (uint16_t)((ch < 0x20 ? 448 + ch : ch) | text_ink);
        c++;
    }}
}}
#if RETRO_HAS_RPG
/* Letters two tiles high. */
static void print_tall(uint16_t col, uint16_t row, const char *txt) {{
    volatile uint16_t *d = &MEM_BG0_MAP[(row << 5) + col];
    for (; *txt && col < 30; ++txt, ++d, ++col) {{
        uint16_t ch = (uint8_t)*txt;
        if (ch < 0x20) {{
            d[0] = 448 + 5;
            d[32] = (uint16_t)((448 + ch) | text_ink);
        }} else {{
            d[0] = (uint16_t)((480 + ((ch - 0x20) << 1)) | text_ink);
            d[32] = (uint16_t)(d[0] + 1);
        }}
    }}
}}
#endif

static void print_u16(uint16_t col, uint16_t row, uint16_t val, uint8_t digits) {{
    char buf[8];
    int8_t i;
    if (digits > 6) digits = 6;
    buf[digits] = '\0';
    for (i = (int8_t)digits - 1; i >= 0; --i) {{
        buf[i] = (char)('0' + (val % 10));
        val = (uint16_t)(val / 10);
    }}
    print_at(col, row, buf);
}}

static void oam_begin(void) {{ oam_slot = 0; }}

static void oam_sprite(int16_t x, int16_t y, uint16_t tile) {{
    if (oam_slot >= 64 || x < -8 || x >= 240 || y < -8 || y >= 160) return;
    uint32_t base = (uint32_t)oam_slot * 4;
    MEM_OAM[base + 0] = (uint16_t)(y & 0x00FF);
    MEM_OAM[base + 1] = (uint16_t)(x & 0x01FF);
    MEM_OAM[base + 2] = tile;
    oam_slot++;
}}

static void oam_end(void) {{
    while (oam_slot < 48) {{
        MEM_OAM[(uint32_t)oam_slot * 4] = 0x0200; /* hide */
        oam_slot++;
    }}
}}

/* A sprite tile with its palette: each 8x8 part has its own. */
#define SPR(n) ((uint16_t)((n) | RETRO_SPR_PAL_OF[n] << 12))

static void draw_sprite_entry(int16_t sx, int16_t sy, uint8_t t, uint8_t is16) {{
    if (is16) {{
        oam_sprite(sx, sy, SPR(t));
        oam_sprite(sx + 8, sy, SPR(t + 1));
        oam_sprite(sx, sy + 8, SPR(t + 2));
        oam_sprite(sx + 8, sy + 8, SPR(t + 3));
    }} else {{
        oam_sprite(sx, sy, SPR(t));
    }}
}}

static void rle_unpack(const uint8_t *src, uint8_t *dst, uint16_t max_out) {{
    uint16_t out = 0;
    while (out < max_out) {{
        uint8_t run = *src++;
        if (run == 0) break;
        uint8_t val = *src++;
        while (run-- && out < max_out) dst[out++] = val;
    }}
    while (out < max_out) dst[out++] = 0;
}}

static uint8_t tile_flags_at(int16_t px, int16_t py) {{
    int16_t tx = px >> 3;
    int16_t ty = py >> 3;
    if (tx < 0 || tx >= room_w || ty < 0 || ty >= room_h) return COLL_SOLID;
    uint8_t t = room_tiles[(uint16_t)ty * (uint16_t)room_w + (uint16_t)tx];
    return (t < 128) ? RETRO_TILE_FLAGS[t] : 0;
}}

static void draw_hud(void) {{
#if RETRO_HAS_RPG
    rpg_hud(0);
#else
    print_at(0, 0, "HP:");
    print_u16(3, 0, player_hp, 2);
    print_at(21, 0, "SC:");
    print_u16(24, 0, score, 5);
#endif
    hud_score = score; hud_hp = player_hp;
}}

#if RETRO_HAS_RPG
/* Emulators and flash carts look for this text to know the cartridge has battery RAM. */
__attribute__((used, aligned(4))) static const char gba_save_type[] = "SRAM_V113";
#define GBA_SRAM ((volatile uint8_t *)0x0E000000)
static void gba_sram_copy(volatile uint8_t *dst, const volatile uint8_t *src, uint16_t n) {{
    while (n) {{ *dst++ = *src++; --n; }}
}}
#define RPG_STORE(at, src, n) gba_sram_copy(GBA_SRAM + (at), src, n)
#define RPG_FETCH(at, dst, n) gba_sram_copy(dst, GBA_SRAM + (at), n)
static uint8_t title_cursor = 0;
static void draw_title_cursor(void) {{
    print_at(10, 12, title_cursor ? " " : "\017");
    print_at(10, 14, title_cursor ? "\017" : " ");
}}
#endif
static void draw_title_screen(void) {{
    const RetroActorDef *pdef = &RETRO_ACTOR_DEFS[0];
    clear_screen();
#if RETRO_HAS_RPG
    RPG_SHADE(0, 0, 20);
    RPG_SHADE(1, 0, 0);
    rpg_panel(0, 0, 30, 20);
    text_ink = 0xF000;
#if RPG_TALL
    print_tall(11, 3, RETRO_MENU_TITLE);
#else
    print_at(11, 3, RETRO_MENU_TITLE);
#endif
    text_ink = 0;
#else
    print_at(1, 1, "============================");
    print_at(11, 3, RETRO_MENU_TITLE);
    print_at(1, 18, "============================");
#endif
    print_at(6, 9, RETRO_MENU_SUBTITLE);
#if RETRO_HAS_RPG
    title_cursor = rpg_load();
    draw_title_cursor();
    print_at(12, 14, RPG_TITLE_LOAD("LOAD"));
#else
    print_at(10, 12, ">");
#endif
    print_at(12, 12, "START");
    print_at(3, 16, "D-PAD MOVE   A/START GO");
    oam_begin();
    draw_sprite_entry(112, 44, pdef->sprite_tile, pdef->is_16x16);
    oam_end();
    if (RETRO_TITLE_MUSIC_INDEX >= 0) select_music((int8_t)RETRO_TITLE_MUSIC_INDEX);
    else if (RETRO_MUSIC_COUNT > 0) select_music(0);
}}

{platformer_step}
{topdown_step}
static uint8_t player_start_hp(void) {{
    uint8_t k;
    for (k = 0; k < RETRO_ACTOR_DEF_COUNT; ++k) {{
        if (RETRO_ACTOR_DEFS[k].behavior == BEHAV_PLATFORMER_PLAYER ||
            RETRO_ACTOR_DEFS[k].behavior == BEHAV_TOPDOWN_PLAYER) return RETRO_ACTOR_DEFS[k].hp;
    }}
    return 3;
}}

/* Follow the player in rooms larger than the 30x19 tile view. */
static uint8_t center_camera(int16_t px, int16_t py) {{
    int16_t cx = 0, cy = 0;
    uint8_t moved;
    if (room_w > 30) {{
        cx = (int16_t)((px >> 3) - 15);
        if (cx < 0) cx = 0;
        if (cx > room_w - 30) cx = (int16_t)(room_w - 30);
    }}
    if (room_h > 19) {{
        cy = (int16_t)((py >> 3) - 10);
        if (cy < 0) cy = 0;
        if (cy > room_h - 19) cy = (int16_t)(room_h - 19);
    }}
    moved = (cx != cam_x || cy != cam_y);
    cam_x = (uint8_t)cx;
    cam_y = (uint8_t)cy;
    return moved;
}}

static void draw_room(void) {{
    uint8_t r, c;
    for (r = 0; r + cam_y < room_h && (room_off_y + r) < 20; ++r) {{
        for (c = 0; c + cam_x < room_w && (room_off_x + c) < 30; ++c) {{
            uint8_t t = room_tiles[(uint16_t)(r + cam_y) * (uint16_t)room_w + (uint16_t)(c + cam_x)];
            MEM_BG0_MAP[((uint16_t)(room_off_y + r) << 5) + (uint16_t)(room_off_x + c)] = RETRO_TILE_CELL[t & 127];
        }}
    }}
}}

{end_screen_defines}
static void load_end_screen(uint8_t mode) {{
    game_mode = (uint8_t)(mode + 1); /* 3 = game over, 4 = victory */
    clear_screen();
    oam_begin(); oam_end();
#if RETRO_HAS_RPG
    RPG_SHADE(0, 6, 12);
    RPG_SHADE(1, 0, 0);
    rpg_panel(0, 6, 30, 12);
#endif
    if (mode == 3) {{
        print_at((30 - RETRO_VICTORY_TITLE_LEN) / 2, 8, RETRO_VICTORY_TITLE);
        print_at((30 - RETRO_VICTORY_SUBTITLE_LEN) / 2, 11, RETRO_VICTORY_SUBTITLE);
        select_music(RETRO_VICTORY_MUSIC);
    }} else {{
        print_at((30 - RETRO_GAMEOVER_TITLE_LEN) / 2, 8, RETRO_GAMEOVER_TITLE);
        print_at((30 - RETRO_GAMEOVER_SUBTITLE_LEN) / 2, 11, RETRO_GAMEOVER_SUBTITLE);
        select_music(RETRO_GAMEOVER_MUSIC);
    }}
    print_at((30 - 11) / 2, 15, "PRESS START");
}}

{enemy_step}
{apply_rules}
static void load_room_at(uint8_t idx, int16_t px, int16_t py) {{
    uint8_t i;
    uint16_t total;
    if (idx >= RETRO_ROOM_COUNT) idx = 0;
    current_room = idx;
    game_mode = 2;
    room_w = RETRO_ROOM_W[idx];
    room_h = RETRO_ROOM_H[idx];
    if (room_w == 0 || room_h == 0 || (uint16_t)room_w * (uint16_t)room_h > RETRO_ROOM_TILES_MAX) {{ room_w = 20; room_h = 18; }}
    total = (uint16_t)room_w * (uint16_t)room_h;
    rle_unpack(RETRO_ROOM_MAPS[idx], room_tiles, total);
    room_off_x = (room_w < 30) ? (uint8_t)((30 - room_w) >> 1) : 0;
    room_off_y = (room_h < 19) ? (uint8_t)(1 + ((19 - room_h) >> 1)) : 1;

    cam_x = 0;
    cam_y = 0;
    for (i = 0; i < MAX_ENTITIES; ++i) {{ entities[i].active = 0; entities[i].def = 255; }}
    for (i = 0; i < RETRO_ROOM_SPAWN_COUNTS[idx] && i < MAX_ENTITIES; ++i) {{
        const RetroSpawn *sp = &RETRO_ROOM_SPAWNS[idx][i];
        entities[i].active = 1;
        entities[i].def = sp->actor_def;
        entities[i].x = (int16_t)sp->tx << 3;
        entities[i].y = (int16_t)sp->ty << 3;
        entities[i].vx = 0;
        entities[i].vy = 0;
#if !RETRO_HAS_RPG
        entities[i].base_y = entities[i].y;
        if (IS_ENEMY(entities[i].def)) {{ entities[i].vx = 1; entities[i].vy = 1; }}
#endif
        entities[i].grounded = 0;
        if (RETRO_ACTOR_DEFS[sp->actor_def].behavior == BEHAV_PLATFORMER_PLAYER ||
            RETRO_ACTOR_DEFS[sp->actor_def].behavior == BEHAV_TOPDOWN_PLAYER) {{
            if (px >= 0 && py >= 0) {{ entities[i].x = px; entities[i].y = py; }}
            spawn_x = entities[i].x; spawn_y = entities[i].y;
            center_camera(entities[i].x, entities[i].y);
        }}
    }}
    clear_screen();
#if RETRO_HAS_RPG
    rpg_room_entered(px, py);
#endif
    draw_hud();
    draw_room();
    if (RETRO_ROOM_MUSIC[idx] >= 0) select_music(RETRO_ROOM_MUSIC[idx]);
    else if (RETRO_MUSIC_COUNT > 0) select_music(0);
}}

static void load_room(uint8_t idx) {{ load_room_at(idx, -1, -1); }}

static void draw_actors(void) {{
    uint8_t i;
    oam_begin();
    for (i = 0; i < MAX_ENTITIES; ++i) {{
        const RetroActorDef *def;
        int16_t sx, sy;
        if (!entities[i].active) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        sx = (int16_t)(entities[i].x + (((int16_t)room_off_x - cam_x) << 3));
        sy = (int16_t)(entities[i].y + (((int16_t)room_off_y - cam_y) << 3));
#if RETRO_HAS_RPG
        /* 16x16 characters stand on their 8x8 map tile, as on the other consoles. */
        if (def->is_16x16) {{ sx -= 4; sy -= 8; }}
        if (rpg_hidden(sy)) continue;
#endif
        draw_sprite_entry(sx, sy, (def->behavior == BEHAV_TOPDOWN_PLAYER || def->behavior == BEHAV_PLATFORMER_PLAYER)
            ? walk_tile(entities[i].def, (prev_keys & (KEY_UP | KEY_DOWN | KEY_LEFT | KEY_RIGHT)) != 0) : def->sprite_tile, def->is_16x16);
    }}
#if RPG_FACES
    rpg_draw_face();
#endif
    oam_end();
}}
#if RPG_FACES
/* A party member at twice the size, as 16 sprites. */
static void draw_face(int16_t x, int16_t y, uint8_t who) {{
    uint8_t i;
    for (i = 0; i < 16; ++i) {{
        oam_sprite((int16_t)(x + ((i & 3) << 3)), (int16_t)(y + ((i >> 2) << 3)),
            (uint16_t)((256 + who * 16 + i) | RETRO_FACE_PAL[who * 4 + ((i >> 2) & 2) + ((i >> 1) & 1)] << 12));
    }}
}}
#define RPG_FACE(x, y, who) draw_face(x, y, who)
#endif

#if RETRO_HAS_RPG
#define RPG_DARK 31
#define RPG_INK(on) text_ink = (on) ? 0xF000 : 0
#define RPG_PRINT_TALL(c, r, s) print_tall(c, r, s)
#define RPG_COLS 30
#define RPG_ROWS 20
#define RPG_TOP 0
#define RPG_UP KEY_UP
#define RPG_DOWN KEY_DOWN
#define RPG_LEFT KEY_LEFT
#define RPG_RIGHT KEY_RIGHT
#define RPG_A KEY_A
#define RPG_B KEY_B
#define RPG_START KEY_START
#define RPG_PRINT(c, r, s) print_at(c, r, s)
#define RPG_TILE(c, r, t) MEM_BG0_MAP[((uint16_t)(r) << 5) + (c)] = RETRO_TILE_CELL[(t) & 127]
#define RPG_TILE_UNDER(x, y) room_tiles[(uint16_t)((y) >> 3) * (uint16_t)room_w + (uint16_t)((x) >> 3)]
#define RPG_CLEAR() clear_screen()
#if RPG_PIC_N
#define RPG_PICTURE(n, row) pic_show(n, row)
#define RPG_PICTURE_STEP() pic_step()
#endif
#define RPG_OAM_BEGIN() oam_begin()
#define RPG_SPRITE(x, y, t, big, pal) draw_sprite_entry(x, y, t, big)
#define RPG_OAM_END() oam_end()
#define RPG_BEEP() gba_beep()
#define RPG_MUSIC(m) select_music(m)
#define RPG_LOAD_ROOM(r, x, y) load_room_at(r, x, y)
#define RPG_REDRAW_ROOM() do {{ clear_screen(); draw_hud(); draw_room(); }} while (0)
#define RPG_DRAW_ACTORS() draw_actors()
#define RPG_PLAYER_SY(y) ((int16_t)((y) + (((int16_t)room_off_y - cam_y) << 3)))
#define RPG_WIN() load_end_screen(3)
#define RPG_LOSE() load_end_screen(2)
#define RPG_TITLE() do {{ game_mode = 0; draw_title_screen(); }} while (0)
#endif
{rpg_core}

static void step_gameplay(uint16_t keys, uint16_t pressed) {{
    uint8_t i;
#if RETRO_HAS_RPG
    uint8_t hero = 255;
    if (rpg_frame(pressed)) return;
#endif
    if (invuln > 0) --invuln;
    for (i = 0; i < MAX_ENTITIES; ++i) {{
        if (!entities[i].active) continue;
        const RetroActorDef *def = &RETRO_ACTOR_DEFS[entities[i].def];
        if (def->behavior == BEHAV_PLATFORMER_PLAYER) {{
            step_platformer(&entities[i], def, (keys & KEY_LEFT) != 0, (keys & KEY_RIGHT) != 0, (pressed & KEY_A) != 0);
            if (center_camera(entities[i].x, entities[i].y)) draw_room();
        }} else if (def->behavior == BEHAV_TOPDOWN_PLAYER) {{
            step_topdown(&entities[i], def, (keys & KEY_LEFT) != 0, (keys & KEY_RIGHT) != 0, (keys & KEY_UP) != 0, (keys & KEY_DOWN) != 0);
#if RETRO_HAS_RPG
            hero = i;
#endif
            if (center_camera(entities[i].x, entities[i].y)) draw_room();
        }}
#if !RETRO_HAS_RPG
        if (IS_ENEMY(entities[i].def)) step_enemy(&entities[i], def);
#endif
        apply_rules(i);
    }}
#if !RETRO_HAS_RPG
    ++enemy_tick;
#endif
    if (player_hp == 0) {{ load_end_screen(2); return; }}
    if (level_req != 0) {{
        uint8_t next = (level_req == 1) ? (uint8_t)(current_room + 1) : (uint8_t)(level_req - 2);
        level_req = 0;
        if (next < RETRO_ROOM_COUNT) load_room(next);
        else load_end_screen(3);
        return;
    }}
#if RETRO_HAS_RPG
    if (hero != 255 && rpg_explore(hero, keys, pressed)) return;
#endif
    if (score != hud_score || player_hp != hud_hp) draw_hud();
    draw_actors();
}}

int main(void) {{
    uint32_t i;
    REG_DISPCNT = 0x1140; /* Mode 0, BG0 + 1D OBJ sprites */
    REG_BG0CNT  = 0x1E00; /* Screenbase 30, Charbase 0, 4bpp */

    for (i = 0; i < 16; ++i) {{
        MEM_BG_PAL[i] = RETRO_BG_PAL[i];
    }}
    for (i = 0; i < 96; ++i) MEM_BG_PAL[16 + i] = RETRO_ROOM_PAL[i];
    for (i = 0; i < 128; ++i) MEM_OBJ_PAL[i] = RETRO_SPR_PAL[i];
    for (i = 0; i < sizeof(RETRO_BG_TILES) / 2; ++i) {{
        MEM_VRAM[i] = ((const uint16_t *)RETRO_BG_TILES)[i];
    }}
    for (i = 0; i < sizeof(RETRO_SPR_TILES) / 2; ++i) {{
        MEM_OBJ_TILES[i] = ((const uint16_t *)RETRO_SPR_TILES)[i];
    }}
    gba_audio_init();

#if RETRO_HAS_RPG
    for (i = 0; i < 7; ++i) MEM_BG_PAL[240 + i] = RETRO_INK_PAL[i];
    for (i = 0; i < sizeof(RETRO_UI_TILES) / 2; ++i) MEM_VRAM[448 * 16 + i] = ((const uint16_t *)RETRO_UI_TILES)[i];
    for (i = 0; i < sizeof(RETRO_TALL_TILES) / 2; ++i) MEM_VRAM[480 * 16 + i] = ((const uint16_t *)RETRO_TALL_TILES)[i];
    for (i = 0; i < sizeof(RETRO_FACE_TILES) / 2; ++i) MEM_OBJ_TILES[256 * 16 + i] = ((const uint16_t *)RETRO_FACE_TILES)[i];
    fade_window(0, 0, 20);
    rpg_new_game();
#endif
    if (game_mode == 0) draw_title_screen();
    else load_room(0);

    while (1) {{
        uint16_t keys = (uint16_t)(~REG_KEYINPUT);
        uint16_t pressed = (uint16_t)(keys & (uint16_t)(~prev_keys));
        prev_keys = keys;

        music_tick();

        if (game_mode == 0) {{
#if RETRO_HAS_RPG
            if (pressed & (KEY_UP | KEY_DOWN)) {{ title_cursor ^= 1; draw_title_cursor(); }}
            if (title_cursor == 1 && (pressed & (KEY_A | KEY_B | KEY_START))) {{ if (rpg_resume()) game_mode = 2; }}
            else
#endif
            if (pressed & (KEY_A | KEY_B | KEY_START)) {{
                score = 0;
                player_hp = player_start_hp();
#if RETRO_HAS_RPG
                game_mode = 2;
                rpg_begin(RETRO_MENU_TARGET_ROOM);
#else
                load_room(0);
#endif
            }}
        }} else if (game_mode >= 3) {{
            if (pressed & (KEY_A | KEY_START)) {{
#if RETRO_HAS_RPG
                if (game_mode == 3 && rpg_continue()) continue;
#endif
                game_mode = 0;
                draw_title_screen();
            }}
        }} else {{
            step_gameplay(keys, pressed);
        }}
        gba_wait_vblank();
    }}
    return 0;
}}
"#,
                    name = ir.name,
                    coll_solid = COLL_SOLID,
                    coll_hazard = COLL_HAZARD,
                    behav_plat = BEHAV_PLATFORMER_PLAYER,
                    behav_top = BEHAV_TOPDOWN_PLAYER,
                    rpg_decls = crate::apps::retro::rpg_core::DECLS_C,
                    rpg_core = crate::apps::retro::rpg_core::core_c(),
                    topdown_step = crate::apps::retro::platformer::topdown_step_c("uint8_t", "int16_t"),
                    platformer_step = crate::apps::retro::platformer::platformer_step_c("uint8_t", "int8_t", "int16_t"),
                    enemy_step = crate::apps::retro::platformer::enemy_step_c("uint8_t", "int16_t"),
                    apply_rules = crate::apps::retro::platformer::apply_rules_c(&rules, "uint8_t", "int16_t"),
                    end_screen_defines = crate::apps::retro::platformer::end_screen_defines(&ir),
                ),
                "CC := arm-none-eabi-gcc\nOBJCOPY := arm-none-eabi-objcopy\n\
                 all: game.gba\n\
                 game.elf: crt0.s main.c game_data.h gba.ld\n\
                 \t$(CC) -mcpu=arm7tdmi -marm -O2 -ffreestanding -nostdlib -T gba.ld crt0.s main.c -lgcc -o game.elf\n\
                 game.gba: game.elf\n\
                 \t$(OBJCOPY) -O binary game.elf game.gba\n",
            )
        }
        Chipset::Neogeo => (
            format!(
                r#"/* Auto-generated by Vectrune Retro — Neo Geo ({name}) */
#include <stdint.h>
#include "game_data.h"

#define REG_LSPCMODE (*(volatile uint16_t *)0x3C0006)
#define REG_WATCHDOG (*(volatile uint8_t *)0x300001)
#define REG_P1CNT    (*(volatile uint8_t *)0x300000)

int main(void) {{
    int16_t px = 32, py = 160;
    for (;;) {{
        uint8_t pad = (uint8_t)(~REG_P1CNT);
        if ((pad & 0x04) && px > 2) px -= 2;
        if ((pad & 0x08) && px < 304) px += 2;
        if ((pad & 0x01) && py > 2) py -= 2;
        if ((pad & 0x02) && py < 208) py += 2;
        REG_WATCHDOG = 0;
        (void)REG_LSPCMODE;
    }}
    return 0;
}}
"#,
                name = ir.name
            ),
            "CC := m68k-elf-gcc\nall: main.o\nmain.o: main.c game_data.h\n\t$(CC) -m68000 -O2 -c main.c -o main.o\n",
        ),
        _ => (
            format!(
                r#"/* Auto-generated by Vectrune Retro — Commodore Amiga ({name}) */
#include <stdint.h>
#include "game_data.h"

#define CUSTOM_VHPOSR  (*(volatile uint16_t *)0xDFF006)
#define CUSTOM_COLOR00 (*(volatile uint16_t *)0xDFF180)
#define CUSTOM_JOY1DAT (*(volatile uint16_t *)0xDFF00C)

static void amiga_wait_vblank(void) {{
    while ((CUSTOM_VHPOSR >> 8) != 0xFF) {{}}
}}

int main(void) {{
    uint16_t frame = 0;
    for (;;) {{
        amiga_wait_vblank();
        CUSTOM_COLOR00 = (uint16_t)(RETRO_BG_PAL[0] & 0x0FFF);
        (void)CUSTOM_JOY1DAT;
        ++frame;
    }}
    return 0;
}}
"#,
                name = ir.name
            ),
            "CC := m68k-elf-gcc\nall: main.o\nmain.o: main.c game_data.h\n\t$(CC) -m68000 -O2 -c main.c -o main.o\n",
        ),
    };

    let main_path = dir.join("main.c");
    fs::write(&main_path, main_c).context("writing Tier 3 main.c")?;
    fs::write(dir.join("Makefile"), makefile).context("writing Tier 3 Makefile")?;
    Ok(main_path)
}

/// Patch the GBA cartridge header (`0xA0..0xBF`) with title, fixed `0x96` byte, and complement checksum.
fn finalize_gba_rom(rom: &mut Vec<u8>, title: &str) {
    if rom.len() < 0xC0 {
        rom.resize(0xC0, 0);
    }
    // 12-byte uppercase ASCII title at 0xA0..0xAB
    let upper: Vec<u8> = title
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() { b.to_ascii_uppercase() } else { b' ' })
        .take(12)
        .collect();
    for i in 0..12 {
        rom[0xA0 + i] = upper.get(i).copied().unwrap_or(0);
    }
    // Game code (4 bytes) + maker code (2 bytes) + fixed 0x96
    rom[0xAC..0xB0].copy_from_slice(b"VCTR");
    rom[0xB0..0xB2].copy_from_slice(b"00");
    rom[0xB2] = 0x96;
    rom[0xB3] = 0x00;
    rom[0xB4] = 0x00;
    for b in &mut rom[0xB5..0xBD] {
        *b = 0;
    }
    // Complement check at 0xBD: -(sum(0xA0..=0xBC) + 0x19) & 0xFF
    let mut sum: u8 = 0;
    for &b in &rom[0xA0..=0xBC] {
        sum = sum.wrapping_add(b);
    }
    rom[0xBD] = 0u8.wrapping_sub(sum.wrapping_add(0x19));
    rom[0xBE] = 0;
    rom[0xBF] = 0;
    // Pad to 32 KB minimum, 4-byte aligned
    let min_len = 32 * 1024;
    if rom.len() < min_len {
        rom.resize(min_len, 0xFF);
    } else if rom.len() % 4 != 0 {
        let pad = 4 - (rom.len() % 4);
        rom.resize(rom.len() + pad, 0xFF);
    }
}

/// Build a Tier 3 ROM/binary (`gba`, `neogeo`, `amiga`).
pub fn build_tier3_rom(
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
            temp_dir = tempfile::tempdir().context("creating temporary Tier 3 build directory")?;
            temp_dir.path()
        }
    };
    emit_tier3_c_project(doc, chipset, work_dir)?;

    if chipset == Chipset::Gba {
        let cc = &toolchain.compiler_path;
        let objcopy_name = if cfg!(windows) {
            "arm-none-eabi-objcopy.exe"
        } else {
            "arm-none-eabi-objcopy"
        };
        let objcopy = cc
            .parent()
            .map(|p| p.join(objcopy_name))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("arm-none-eabi-objcopy"));

        let status = Command::new(cc)
            .current_dir(work_dir)
            .args([
                "-mcpu=arm7tdmi",
                "-marm",
                "-O2",
                "-ffreestanding",
                "-nostdlib",
                "-T",
                "gba.ld",
                "crt0.s",
                "main.c",
                "-lgcc",
                "-o",
                "game.elf",
            ])
            .status()
            .with_context(|| format!("invoking {} for GBA", cc.display()))?;
        if !status.success() {
            bail!("GBA arm-none-eabi-gcc failed with exit status {:?}", status.code());
        }

        let status = Command::new(&objcopy)
            .current_dir(work_dir)
            .args(["-O", "binary", "game.elf", "game.gba"])
            .status()
            .with_context(|| format!("invoking {} for GBA", objcopy.display()))?;
        if !status.success() {
            bail!("GBA objcopy failed with exit status {:?}", status.code());
        }

        let built = work_dir.join("game.gba");
        let mut rom = fs::read(&built)
            .with_context(|| format!("reading built GBA ROM {}", built.display()))?;
        let title = parse_and_validate(doc)
            .map(|p| p.name)
            .unwrap_or_else(|_| "VECTRUNE".to_string());
        finalize_gba_rom(&mut rom, &title);
        if let Some(parent) = output.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        fs::write(output, &rom)
            .with_context(|| format!("writing GBA ROM {}", output.display()))?;
        return Ok(());
    }

    let make_bin = crate::apps::retro::toolchain::find_make(toolchain.sdk_root.as_deref());
    let status = Command::new(&make_bin)
        .current_dir(work_dir)
        .env("CC", &toolchain.compiler_path)
        .status()
        .with_context(|| format!("invoking {} for {}", make_bin.display(), chipset.display_name()))?;
    if !status.success() {
        bail!(
            "{} build failed with exit status {:?}",
            chipset.display_name(),
            status.code()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gba_4bpp_tile_encoding_packs_low_nibble_left() {
        let mut pixels = [0u8; 64];
        pixels[0] = 0x3; // left pixel -> low nibble
        pixels[1] = 0xA; // right pixel -> high nibble
        let tile = encode_gba_tile_4bpp(&pixels);
        assert_eq!(tile[0], 0xA3);
        assert_eq!(tile[1], 0x00);
    }
}
