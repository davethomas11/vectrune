//! Sega Genesis / Mega Drive (SGDK / `m68k-elf-gcc`) 4bpp tile encoder,
//! 9-bit BGR palette quantizer, and C project emitter.

use crate::apps::retro::console_art::{self, is_art};
use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::picture;
use crate::apps::retro::look;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesCompiledGame, BEHAV_PLATFORMER_PLAYER, BEHAV_TOPDOWN_PLAYER, COLL_HAZARD,
    COLL_SOLID,
};
use crate::apps::retro::toolchain::DetectedToolchain;
use crate::rune_ast::RuneDocument;
use anyhow::{bail, ensure, Context, Result};
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RETRO_HAL_GENESIS_C: &str = include_str!("../../../runtime/retro/genesis/retro_hal_genesis.c");

/// Quantize a 24-bit RGB color (`0xRRGGBB`) to Genesis 9-bit BGR (`0000 BBB0 GGG0 RRR0`).
pub fn rgb_to_genesis_color(rgb: u32) -> u16 {
    let r = (((rgb >> 16) & 0xFF) >> 5) as u16;
    let g = (((rgb >> 8) & 0xFF) >> 5) as u16;
    let b = ((rgb & 0xFF) >> 5) as u16;
    (b << 9) | (g << 5) | (r << 1)
}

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

/// Encode an 8x8 tile of 4-bit palette indices (`0..=15`) into 32 bytes (8 `u32` rows)
/// of big-endian Genesis 4bpp packed nibbles.
pub fn encode_genesis_tile_4bpp(pixels: &[u8; 64]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for row in 0..8 {
        for pair in 0..4 {
            let left = pixels[row * 8 + pair * 2] & 0x0F;
            let right = pixels[row * 8 + pair * 2 + 1] & 0x0F;
            out[row * 4 + pair] = (left << 4) | right;
        }
    }
    out
}

fn nes_2bpp_to_genesis_4bpp(tile_2bpp: &[u8], slot: u8) -> [u8; 32] {
    encode_genesis_tile_4bpp(&crate::apps::retro::nes_assets::slotted_pixels(tile_2bpp, slot))
}

fn write_u32_tiles(out: &mut String, bytes: &[u8]) {
    let mut i = 0usize;
    let mut col = 0usize;
    while i + 3 < bytes.len() {
        if col % 8 == 0 {
            out.push_str("\n    ");
        }
        let w = u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        let _ = write!(out, "0x{w:08X},");
        i += 4;
        col += 1;
    }
    out.push('\n');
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

/// Pictures for plane B: two palettes of their own, and tiles from `base` on.
fn emit_pictures(hdr: &mut String, ir: &NesCompiledGame, base: usize) {
    let pictures = ir.rpg.as_ref().map(|r| picture::rom_pictures(r, Chipset::Genesis)).unwrap_or_default();
    if pictures.is_empty() {
        return;
    }
    let mut table = String::new();
    for (n, p) in pictures.iter().enumerate() {
        let (map, moves) = p.map_words(|c| {
            (c.palette as u16 + 2) << 13 | (c.flip_y as u16) << 12 | (c.flip_x as u16) << 11 | (base as u16 + c.tile)
        });
        for (kind, name, words) in [
            ("u16", "PAL", picture::c_words(p.palette_words(2, rgb_to_genesis_color).into_iter().map(u32::from))),
            ("u32", "TILES", picture::c_words(p.tiles.iter().flat_map(picture::packed_4bpp))),
            ("u16", "MAP", picture::c_words(map.into_iter().map(u32::from))),
            ("u16", "MOVES", picture::c_words(moves.into_iter().map(u32::from))),
        ] {
            let _ = writeln!(hdr, "static const {kind} RPG_PIC_{n}_{name}[] = {{{words} }};");
        }
        let _ = writeln!(table, "    {{ RPG_PIC_{n}_PAL, RPG_PIC_{n}_TILES, RPG_PIC_{n}_MAP, RPG_PIC_{n}_MOVES, {}, {} }},", p.tiles.len(), p.rows);
    }
    let _ = writeln!(
        hdr,
        "typedef struct {{ const u16 *pal; const u32 *tiles; const u16 *map; const u16 *moves; u16 tile_n; u16 rows; }} RpgPicDef;\n\
         static const RpgPicDef RPG_PICS[{}] = {{\n{table}}};\n#define RPG_PIC_TILE_BASE {base}",
        pictures.len()
    );
}

/// Emit a complete SGDK C project (`retro_hal_genesis.c`, `game_data.h`, `main.c`, `Makefile`).
pub fn emit_genesis_c_project(doc: &RuneDocument, dir: &Path) -> Result<PathBuf> {
    let mut ir = compile_nes_game(doc)?;
    let room_art = console_art::room_tiles(doc, &crate::apps::retro::parse_and_validate(doc)?, Chipset::Genesis);
    let sprite_art = console_art::sprites(doc, &ir, Chipset::Genesis);
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    fs::write(dir.join("retro_hal_genesis.c"), RETRO_HAL_GENESIS_C)
        .context("writing retro_hal_genesis.c")?;

    let bg_tile_count: usize = 128;
    let mut max_spr_tile: usize = 32;
    for a in &ir.actors {
        let end = (a.sprite_tile as usize) + if a.is_16x16 { 4 } else { 1 };
        if end > max_spr_tile { max_spr_tile = end; }
    }
    for &(tid, _) in ir.sprite_tile_map.values() {
        let end = (tid as usize) + 4;
        if end > max_spr_tile { max_spr_tile = end; }
    }
    let spr_tile_count = max_spr_tile.min(128);

    let mut bg_tiles_4bpp = Vec::with_capacity(bg_tile_count * 32);
    let bytes = |t: [u8; 64]| picture::packed_4bpp(&t).iter().flat_map(|w| w.to_be_bytes()).collect::<Vec<u8>>();
    for t in 0..bg_tile_count {
        if is_art(t) {
            bg_tiles_4bpp.extend_from_slice(&bytes(room_art.tile(t)));
        } else {
            bg_tiles_4bpp.extend_from_slice(&nes_2bpp_to_genesis_4bpp(&ir.chr_rom[t * 16..(t + 1) * 16], ir.tile_slots[t]));
        }
    }
    let spr_tiles_4bpp: Vec<u8> = (0..spr_tile_count).flat_map(|t| bytes(sprite_art.tile(t))).collect();

    // Sprites use palettes 0 and 1, and rooms and pictures 2 and 3. SGDK writes text in color 15.
    let mut sprite_pal = sprite_art.palette_words(2, 16, 1, rgb_to_genesis_color);
    sprite_pal[15] = rgb_to_genesis_color(0xF4F4A4);
    sprite_pal[31] = rgb_to_genesis_color(0xFFFFFF);
    // Windows share palette 0 with the sprites: the fill is the backdrop, text is color 15, and
    // the other inks take the nearest color there is. Palette 1 has the highlighted text.
    let ui = look::ui(doc, &ir, Chipset::Genesis)?;
    let mut ink_at = [0u8; 7];
    if let Some(ui) = &ui {
        sprite_pal[0] = rgb_to_genesis_color(ui.look.fill[0]);
        sprite_pal[15] = rgb_to_genesis_color(ui.look.text);
        sprite_pal[31] = rgb_to_genesis_color(ui.look.highlight);
        let color = |p: usize, i: usize| match (p, i) {
            (0, 15) => Some(ui.look.text),
            (_, 15) => Some(ui.look.highlight),
            _ => sprite_art.palettes.get(p)?.get(i - 1).copied(),
        };
        let inks = look::colors_4bpp(&ui.look, false);
        for (n, &ink) in inks.iter().enumerate().skip(1) {
            let wrong = |&i: &usize| {
                let off = |p: usize| color(p, i).map_or(1 << 24, |c| look::far_apart(c, ink));
                // Ink 1, what lies outside the windows, is never highlighted.
                if n == 1 { off(0) } else { off(0) * 8 + off(1) }
            };
            ink_at[n] = (1..16).min_by_key(wrong).unwrap_or(15) as u8;
        }
        ink_at[4] = 15;
        bg_tiles_4bpp.splice(..32, bytes(ui.windows[0].map(|c| ink_at[c as usize].wrapping_sub(1))));
    }
    let (pal0, pal1) = sprite_pal.split_at(16);
    let room_pal = room_art.palette_words(2, 16, 1, rgb_to_genesis_color);

    let mut hdr = String::with_capacity(96 * 1024);
    let _ = writeln!(hdr, "/* Auto-generated by Vectrune Retro (Genesis / SGDK) for {} */", ir.name);
    hdr.push_str("#ifndef VECTRUNE_GENESIS_GAME_DATA_H\n#define VECTRUNE_GENESIS_GAME_DATA_H\n\n");

    hdr.push_str("static const u16 RETRO_GEN_PAL0[16] = {");
    for c in pal0 { let _ = write!(hdr, " 0x{c:04X},"); }
    hdr.push_str(" };\nstatic const u16 RETRO_GEN_PAL1[16] = {");
    for c in pal1 { let _ = write!(hdr, " 0x{c:04X},"); }
    hdr.push_str(" };\n\n");
    let words = |w: Vec<u16>| picture::c_words(w.into_iter().map(u32::from));
    let _ = writeln!(hdr, "static const u16 RETRO_GEN_ROOM_PAL[32] = {{{}}};", words(room_pal));
    let cells = room_art.cells(|n| if n == 0 && ui.is_none() { 0 } else { 16 + n as u32 }, |n, p| (p + 2) << 13 | (16 + n as u32));
    let _ = writeln!(hdr, "/* Each tile as the tile map holds it */\nstatic const u16 RETRO_TILE_CELL[128] = {{{}}};", picture::c_words(cells));
    let _ = writeln!(hdr, "static const u8 RETRO_SPR_PAL_OF[128] = {{{}}};\n", picture::c_words(sprite_art.palette_of.iter().map(|&p| p as u32)));

    let _ = writeln!(hdr, "#define RETRO_GEN_BG_TILE_BASE 16");
    let _ = writeln!(hdr, "#define RETRO_GEN_BG_COUNT {bg_tile_count}");
    let _ = writeln!(hdr, "#define RETRO_GEN_SPR_TILE_BASE {}", 16 + bg_tile_count);
    let _ = writeln!(hdr, "#define RETRO_GEN_SPR_COUNT {spr_tile_count}");
    let _ = write!(hdr, "static const u32 RETRO_GEN_BG_TILES[{} * 8] = {{", bg_tile_count);
    write_u32_tiles(&mut hdr, &bg_tiles_4bpp);
    let _ = write!(hdr, "}};\n\nstatic const u32 RETRO_GEN_SPR_TILES[{} * 8] = {{", spr_tile_count);
    write_u32_tiles(&mut hdr, &spr_tiles_4bpp);
    hdr.push_str("};\n\n");

    let mut free_tile = 16 + bg_tile_count + spr_tile_count;
    if let Some(ui) = &ui {
        let faces = look::faces(&ir, &ui.look, &sprite_art);
        let face_tiles: Vec<[u8; 64]> = faces.iter().flat_map(|f| f.0.iter().copied()).collect();
        let inked = |t: &[u8; 64]| t.map(|c| ink_at[c as usize]);
        let mut tiles: Vec<[u8; 64]> = ui.windows.iter().chain(&ui.small).chain(&ui.tall).map(inked).collect();
        let _ = writeln!(hdr, "#define RETRO_GEN_UI_BASE {free_tile}\n#define RETRO_GEN_FACE_BASE {}", free_tile + tiles.len());
        tiles.extend(face_tiles);
        free_tile += tiles.len();
        let all: Vec<u8> = tiles.iter().flat_map(|t| bytes(t.map(|c| c.wrapping_sub(1)))).collect();
        let _ = write!(hdr, "#define RETRO_GEN_UI_COUNT {}\nstatic const u32 RETRO_GEN_UI_TILES[RETRO_GEN_UI_COUNT * 8] = {{", tiles.len());
        write_u32_tiles(&mut hdr, &all);
        hdr.push_str("};\n");
        let _ = writeln!(hdr, "static const u8 RETRO_FACE_PAL[] = {{{} 0 }};", picture::c_words(faces.iter().flat_map(|f| f.1).map(u32::from)));
        let _ = writeln!(hdr, "/* The fill of a window from top to bottom */\n#define RETRO_FADE_N {}\nstatic const u16 RETRO_FADE[RETRO_FADE_N] = {{{}}};", look::FADE, picture::c_words(ui.look.fade().map(|c| rgb_to_genesis_color(c) as u32)));
    }
    hdr.push_str("static const u8 RETRO_TILE_FLAGS[128] = {");
    write_u8_array(&mut hdr, &ir.tile_flags[..128]);
    hdr.push_str("};\n\n");

    hdr.push_str("typedef struct { u8 sprite_tile; u8 is_16x16; u8 pal_slot; u8 behavior; u8 hitbox_w; u8 hitbox_h; u8 speed; u8 gravity; u8 jump; u8 hp; u8 gravity_interval; u8 max_fall; } RetroActorDef;\n");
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

    // RLE rooms
    let room_count = ir.rooms.len();
    let _ = writeln!(hdr, "#define RETRO_ROOM_COUNT {room_count}");
    hdr.push_str("typedef struct { u8 actor_def; u8 tx; u8 ty; } RetroSpawn;\n\n");
    for (ridx, room) in ir.rooms.iter_mut().enumerate() {
        let mut rle = Vec::with_capacity(256);
        let mut i = 0usize;
        while i < room.full_tiles.len() {
            let raw = room.full_tiles[i];
            let val = if raw < 128 { raw } else { 0 };
            let mut run = 1u8;
            while i + (run as usize) < room.full_tiles.len() && run < 255 {
                let nxt = room.full_tiles[i + (run as usize)];
                if (if nxt < 128 { nxt } else { 0 }) != val { break; }
                run += 1;
            }
            rle.push(run);
            rle.push(val);
            i += run as usize;
        }
        rle.push(0);
        let _ = write!(hdr, "static const u8 RETRO_ROOM_{ridx}_MAP[] = {{");
        write_u8_array(&mut hdr, &rle);
        hdr.push_str("};\n");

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
    hdr.push_str("static const u8 RETRO_ROOM_W[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms { let _ = write!(hdr, " {},", r.full_w); }
    hdr.push_str(" };\nstatic const u8 RETRO_ROOM_H[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms { let _ = write!(hdr, " {},", r.full_h); }
    hdr.push_str(" };\nstatic const u8 * const RETRO_ROOM_MAPS[RETRO_ROOM_COUNT] = {");
    for idx in 0..room_count { let _ = write!(hdr, " RETRO_ROOM_{idx}_MAP,"); }
    hdr.push_str(" };\nstatic const RetroSpawn * const RETRO_ROOM_SPAWNS[RETRO_ROOM_COUNT] = {");
    for idx in 0..room_count { let _ = write!(hdr, " RETRO_ROOM_{idx}_SPAWNS,"); }
    hdr.push_str(" };\nstatic const u8 RETRO_ROOM_SPAWN_COUNTS[RETRO_ROOM_COUNT] = {");
    for idx in 0..room_count { let _ = write!(hdr, " RETRO_ROOM_{idx}_SPAWN_COUNT,"); }
    hdr.push_str(" };\nstatic const s8 RETRO_ROOM_MUSIC[RETRO_ROOM_COUNT] = {");
    for r in &ir.rooms { let _ = write!(hdr, " {},", r.music_index); }
    hdr.push_str(" };\n\n");

    // 2-channel SN76489 PSG music tables (Hz directly for SGDK PSG_setFrequency!)
    let mut lead_lut: Vec<u16> = vec![0];
    let mut bass_lut: Vec<u16> = vec![0];
    for track in &ir.music {
        for n in &track.lead {
            let f = if n.freq_hz >= 110 { n.freq_hz } else if n.freq_hz > 0 { n.freq_hz * 2 } else { 0 };
            if !lead_lut.contains(&f) && lead_lut.len() < 255 { lead_lut.push(f); }
        }
        for n in &track.bass {
            let f = if n.freq_hz >= 110 { n.freq_hz } else if n.freq_hz > 0 { n.freq_hz * 2 } else { 0 };
            if !bass_lut.contains(&f) && bass_lut.len() < 255 { bass_lut.push(f); }
        }
    }
    let lut_idx = |lut: &[u16], hz: u16| -> u8 {
        if hz == 0 { return 0; }
        let adj = if hz >= 110 { hz } else { hz * 2 };
        lut.iter().enumerate().skip(1)
            .min_by_key(|(_, &p)| (p as i32 - adj as i32).abs())
            .map(|(i, _)| i as u8).unwrap_or(0)
    };
    let music_count = ir.music.len();
    let _ = writeln!(hdr, "#define RETRO_MUSIC_COUNT {music_count}");
    let _ = write!(hdr, "static const u16 RETRO_LEAD_LUT[{}] = {{", lead_lut.len());
    for p in &lead_lut { let _ = write!(hdr, " {p},"); }
    let _ = write!(hdr, " }};\nstatic const u16 RETRO_BASS_LUT[{}] = {{", bass_lut.len());
    for p in &bass_lut { let _ = write!(hdr, " {p},"); }
    hdr.push_str(" };\n");
    for (idx, track) in ir.music.iter().enumerate() {
        let _ = write!(hdr, "static const u8 RETRO_MUSIC_{idx}_LEAD[] = {{");
        if track.lead.is_empty() { hdr.push_str(" 0, 1"); } else {
            for n in &track.lead { let _ = write!(hdr, " {}, {},", lut_idx(&lead_lut, n.freq_hz), n.frames.max(1)); }
        }
        let _ = write!(hdr, " }};\nstatic const u8 RETRO_MUSIC_{idx}_BASS[] = {{");
        if track.bass.is_empty() { hdr.push_str(" 0, 1"); } else {
            for n in &track.bass { let _ = write!(hdr, " {}, {},", lut_idx(&bass_lut, n.freq_hz), n.frames.max(1)); }
        }
        hdr.push_str(" };\n");
    }
    let mtbl = music_count.max(1);
    let _ = writeln!(hdr, "static const u8 * const RETRO_MUSIC_LEAD[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str("    0,\n"); } else { for i in 0..music_count { let _ = writeln!(hdr, "    RETRO_MUSIC_{i}_LEAD,"); } }
    let _ = writeln!(hdr, "}};\nstatic const u8 RETRO_MUSIC_LEAD_LEN[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str("    0,\n"); } else { for t in &ir.music { let _ = writeln!(hdr, "    {},", t.lead.len().min(127)); } }
    let _ = writeln!(hdr, "}};\nstatic const u8 * const RETRO_MUSIC_BASS[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str("    0,\n"); } else { for i in 0..music_count { let _ = writeln!(hdr, "    RETRO_MUSIC_{i}_BASS,"); } }
    let _ = writeln!(hdr, "}};\nstatic const u8 RETRO_MUSIC_BASS_LEN[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str("    0,\n"); } else { for t in &ir.music { let _ = writeln!(hdr, "    {},", t.bass.len().min(127)); } }
    let _ = writeln!(hdr, "}};\nstatic const u8 RETRO_MUSIC_LOOPS[{mtbl}] = {{");
    if music_count == 0 { hdr.push_str("    0,\n"); } else { for t in &ir.music { let _ = writeln!(hdr, "    {},", if t.loop_track { 1 } else { 0 }); } }
    hdr.push_str("};\n\n");

    let (title, subtitle, menu_target, title_music) = if let Some(m) = ir.menus.first() {
        (c_escape(&m.title), c_escape(&m.subtitle), m.target_room, m.music_index)
    } else {
        (c_escape(&ir.name), "PRESS START".to_string(), 0, -1)
    };
    let _ = writeln!(hdr, "#define RETRO_START_IS_MENU {}", if ir.start_is_menu { 1 } else { 0 });
    let _ = writeln!(hdr, "#define RETRO_START_INDEX {}", ir.start_index);
    let _ = writeln!(hdr, "#define RETRO_MENU_TITLE \"{title}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_SUBTITLE \"{subtitle}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_TARGET_ROOM {menu_target}");
    let _ = writeln!(hdr, "#define RETRO_MENU_TITLE_MUSIC {title_music}\n");

    crate::apps::retro::rpg_core::emit_tables(&mut hdr, &ir, crate::apps::retro::chipset::Chipset::Genesis);
    emit_pictures(&mut hdr, &ir, free_tile);
    hdr.push_str("#endif /* VECTRUNE_GENESIS_GAME_DATA_H */\n");
    fs::write(dir.join("game_data.h"), hdr).context("writing Genesis game_data.h")?;

    let rules = crate::apps::retro::platformer::rules_c(&ir.rules, "u8", "invuln", "retro_gen_beep()");

    let main_c = format!(
        r#"/* Auto-generated by Vectrune Retro — Sega Genesis (SGDK) Runtime ({name}) */
#include <genesis.h>
#include "retro_hal_genesis.c"
#include "game_data.h"

#define MAX_ENTITIES 24
#define COLL_SOLID   0x{coll_solid:02X}
#define COLL_HAZARD  0x{coll_hazard:02X}
#define BEHAV_PLATFORMER_PLAYER {behav_plat}
#define BEHAV_TOPDOWN_PLAYER    {behav_top}

typedef struct {{ u8 active; u8 def; s16 x; s16 y; s16 base_y; s8 vx; s8 vy; u8 grounded; }} Entity;
static Entity entities[MAX_ENTITIES];
static u8 entity_count = 0;
static u8 current_room = 0;
static u8 screen_mode = 0; /* 0=title, 1=play, 2=gameover, 3=victory */
static u8 player_hp = 58;
static s16 spawn_x = 16, spawn_y = 16;
static u8 invuln = 0;
static u16 score = 0, prev_pad = 0;
static s8 active_music = -1;
static u8 cam_x = 0, cam_y = 0, pad_x = 4, pad_y = 2, room_w = 20, room_h = 18;
static u8 room_tiles[40 * 26];
static u16 hud_score = 0;
static u8 hud_hp = 0;
{rpg_decls}
static void select_music(s8 idx) {{
    if (idx == active_music) return;
    active_music = idx;
    if (idx < 0 || idx >= RETRO_MUSIC_COUNT) retro_gen_music_stop();
    else retro_gen_music_start(
        RETRO_LEAD_LUT, RETRO_BASS_LUT,
        RETRO_MUSIC_LEAD[idx], RETRO_MUSIC_LEAD_LEN[idx],
        RETRO_MUSIC_BASS[idx], RETRO_MUSIC_BASS_LEN[idx],
        RETRO_MUSIC_LOOPS[idx]
    );
}}

#if RETRO_HAS_RPG
/* The fill of windows is the backdrop color, and an interrupt changes it every four lines. That
   must not come between the two halves of another access to the video chip. */
static vu16 fade_line[57];
static vu16 fade_at;
static u8 fade_top[2], fade_rows[2];
HINTERRUPT_CALLBACK fade_hint(void) {{
    *((vu32 *)VDP_CTRL_PORT) = VDP_WRITE_CRAM_ADDR(0);
    *((vu16 *)VDP_DATA_PORT) = fade_line[fade_at];
    if (fade_at < 56) ++fade_at;
}}
static void fade_vint(void) {{ fade_at = 1; }}
static void fade_window(u8 n, u8 row, u8 rows) {{
    u16 y, i, c = RETRO_FADE[0];
    fade_top[n] = row;
    fade_rows[n] = rows;
    for (y = 0; y < 56; ++y) {{
        for (i = 0; i < 2; ++i) {{
            u16 top = (u16)(fade_top[i] << 1), h = (u16)(fade_rows[i] << 1);
            if (y >= top && y < top + h) c = RETRO_FADE[(y - top) * RETRO_FADE_N / h];
        }}
        fade_line[y] = c;
    }}
    fade_line[56] = fade_line[0]; /* for the top of the next frame */
}}
#define RPG_SHADE(n, row, rows) fade_window(n, row, rows)
#define RETRO_QUIET(call) do {{ SYS_disableInts(); call; SYS_enableInts(); }} while (0)
#define VDP_setTileMapXY(a, b, c, d) RETRO_QUIET((VDP_setTileMapXY)(a, b, c, d))
#define VDP_fillTileMapRect(a, b, c, d, e, f) RETRO_QUIET((VDP_fillTileMapRect)(a, b, c, d, e, f))
#define VDP_setTileMapDataRect(a, b, c, d, e, f, g, h) RETRO_QUIET((VDP_setTileMapDataRect)(a, b, c, d, e, f, g, h))
#define VDP_loadTileData(a, b, c, d) RETRO_QUIET((VDP_loadTileData)(a, b, c, d))
#define PAL_setColors(a, b, c, d) RETRO_QUIET((PAL_setColors)(a, b, c, d))
#define retro_gen_oam_end() RETRO_QUIET((retro_gen_oam_end)())
#define retro_gen_clear_screen() RETRO_QUIET((retro_gen_clear_screen)())
/* Text sits on plane A, and plane B must be empty behind it to let the fill through. */
static u16 text_ink = 0; /* the palette of text, as the map has it */
static void rpg_print(u16 col, u16 row, const char *txt) {{
    u16 line[40], n = 0;
    while (txt[n] && col + n < 40) {{
        u8 ch = (u8)txt[n];
        line[n++] = (u16)(RETRO_GEN_UI_BASE + ch) | text_ink;
    }}
    if (!n) return;
    VDP_fillTileMapRect(BG_B, 0, col, row, n, 1);
    VDP_setTileMapDataRect(BG_A, line, col, row, n, 1, n, CPU);
}}
/* Letters two tiles high. */
static void rpg_print_tall(u16 col, u16 row, const char *txt) {{
    u16 line[80], n = 0, w = 0;
    while (txt[w] && col + w < 40) ++w;
    if (!w) return;
    for (; n < w; ++n) {{
        u8 ch = (u8)txt[n];
        if (ch < 0x20) {{
            line[n] = RETRO_GEN_UI_BASE + 5;
            line[w + n] = (u16)(RETRO_GEN_UI_BASE + ch) | text_ink;
        }} else {{
            line[n] = (u16)(RETRO_GEN_UI_BASE + 96 + ((u16)(ch - 0x20) << 1)) | text_ink;
            line[w + n] = (u16)(line[n] + 1);
        }}
    }}
    VDP_fillTileMapRect(BG_B, 0, col, row, w, 2);
    VDP_setTileMapDataRect(BG_A, line, col, row, w, 2, w, CPU);
}}
#define retro_gen_print(c, r, s) rpg_print(c, r, s)
#endif
static void draw_actor_sprite(s16 sx, s16 sy, u8 stile, u8 pal, u8 is16) {{
    u16 base = (u16)(RETRO_GEN_SPR_TILE_BASE + stile);
    const u8 *p = &RETRO_SPR_PAL_OF[stile]; /* each 8x8 part has its own palette */
    (void)pal;
#if RETRO_HAS_RPG
    /* 16x16 characters stand on their 8x8 map tile, as on the other consoles. */
    if (is16) {{ sx -= 4; sy -= 8; }}
#endif
    if (sx < -16 || sx >= 320 || sy < -16 || sy >= 224) return;
    if (is16) {{
        retro_gen_oam_sprite(sx, sy, base, p[0]);
        retro_gen_oam_sprite(sx + 8, sy, base + 1, p[1]);
        retro_gen_oam_sprite(sx, sy + 8, base + 2, p[2]);
        retro_gen_oam_sprite(sx + 8, sy + 8, base + 3, p[3]);
    }} else {{
        retro_gen_oam_sprite(sx, sy, base, p[0]);
    }}
}}

static u8 rle_next(const u8 **p, u8 *cnt, u8 *val) {{
    if (*cnt == 0) {{
        u8 c = **p;
        if (c == 0) return 0;
        *cnt = c; *val = *(*p + 1); *p += 2;
    }}
    --(*cnt);
    return *val;
}}

static void rle_skip(const u8 **p, u8 *cnt, u8 *val, u16 n) {{
    while (n > 0) {{
        if (*cnt == 0) {{
            u8 c = **p;
            if (c == 0) return;
            *cnt = c; *val = *(*p + 1); *p += 2;
        }}
        if (n >= *cnt) {{ n -= *cnt; *cnt = 0; }}
        else {{ *cnt = (u8)(*cnt - (u8)n); n = 0; }}
    }}
}}

static void render_viewport(void) {{
    const u8 *rle = RETRO_ROOM_MAPS[current_room];
    u8 rcnt = 0, rval = 0;
    u8 vis_w = (room_w < 40) ? room_w : 40;
    u8 vis_h = (room_h < 26) ? room_h : 26;
    u16 vy, vx;
    if (cam_y > 0) rle_skip(&rle, &rcnt, &rval, (u16)cam_y * (u16)room_w);
    for (vy = 0; vy < 26; ++vy) {{
        if (vy < (u16)(pad_y - 2) || (vy - (u16)(pad_y - 2)) >= vis_h) {{
            for (vx = 0; vx < 40; ++vx) {{
                room_tiles[vy * 40 + vx] = 0;
                VDP_setTileMapXY(BG_B, RETRO_TILE_CELL[0], vx, vy + 2);
            }}
        }} else {{
            if (cam_x > 0) rle_skip(&rle, &rcnt, &rval, cam_x);
            for (vx = 0; vx < pad_x; ++vx) {{
                room_tiles[vy * 40 + vx] = 0;
                VDP_setTileMapXY(BG_B, RETRO_TILE_CELL[0], vx, vy + 2);
            }}
            for (vx = 0; vx < vis_w; ++vx) {{
                u8 t = rle_next(&rle, &rcnt, &rval);
                room_tiles[vy * 40 + pad_x + vx] = t;
                VDP_setTileMapXY(BG_B, RETRO_TILE_CELL[t & 127], pad_x + vx, vy + 2);
            }}
            for (vx = (u16)(pad_x + vis_w); vx < 40; ++vx) {{
                room_tiles[vy * 40 + vx] = 0;
                VDP_setTileMapXY(BG_B, RETRO_TILE_CELL[0], vx, vy + 2);
            }}
            if ((u16)cam_x + (u16)vis_w < (u16)room_w) {{
                rle_skip(&rle, &rcnt, &rval, (u16)room_w - (u16)cam_x - (u16)vis_w);
            }}
        }}
    }}
}}

/* The room tile at a pixel position, or 255 outside the visible part of the room. */
static u8 tile_at(s16 px, s16 py) {{
    s16 vx = (px >> 3) - (s16)cam_x + (s16)pad_x;
    s16 vy = (py >> 3) - (s16)cam_y + (s16)(pad_y - 2);
    if (vx < 0 || vx >= 40 || vy < 0 || vy >= 26) return 255;
    return room_tiles[vy * 40 + vx];
}}

static u8 tile_flags_at(s16 px, s16 py) {{
    u8 t = tile_at(px, py);
    if (t == 255) return COLL_SOLID;
    return (t < 128) ? RETRO_TILE_FLAGS[t] : 0;
}}

{platformer_step}
{topdown_step}
static void center_camera(s16 px, s16 py) {{
    u8 ptx = (u8)(px >> 3), pty = (u8)(py >> 3);
    pad_x = (room_w < 40) ? (u8)((40 - room_w) >> 1) : 0;
    pad_y = (room_h < 26) ? (u8)(2 + ((26 - room_h) >> 1)) : 2;
    if (room_w > 40) {{
        cam_x = (ptx > 20) ? (u8)(ptx - 20) : 0;
        if (cam_x > (u8)(room_w - 40)) cam_x = (u8)(room_w - 40);
    }} else cam_x = 0;
    if (room_h > 26) {{
        cam_y = (pty > 13) ? (u8)(pty - 13) : 0;
        if (cam_y > (u8)(room_h - 26)) cam_y = (u8)(room_h - 26);
    }} else cam_y = 0;
}}

#if RPG_PIC_N
/* Pictures use the room's palettes 2 and 3, and the tiles after the sprites. `clear_screen` takes them down. */
static u16 pic_on = 255, pic_row = 0, pic_beat = 0, pic_wait = 0;
static void pic_show(u16 n, u16 row) {{
    const RpgPicDef *p = &RPG_PICS[n];
    u16 r;
    VDP_loadTileData(p->tiles, RPG_PIC_TILE_BASE, p->tile_n, DMA);
    PAL_setColors(32, p->pal, 32, CPU);
    for (r = 0; r < p->rows; ++r) VDP_setTileMapDataRect(BG_B, p->map + r * 40, 0, row + r, 40, 1, 40, CPU);
    pic_on = n; pic_row = row; pic_beat = 0; pic_wait = 30;
}}
static void pic_step(void) {{
    const u16 *m;
    if (pic_on == 255 || --pic_wait) return;
    pic_wait = 30;
    pic_beat ^= 1;
    for (m = RPG_PICS[pic_on].moves; *m != 0xFFFF; m += 3) VDP_setTileMapXY(BG_B, m[1 + pic_beat], m[0] % 40, pic_row + m[0] / 40);
}}
#endif
static void clear_screen(void) {{
    retro_gen_clear_screen();
#if RETRO_HAS_RPG
    VDP_fillTileMapRect(BG_B, RETRO_TILE_CELL[0], 0, 0, 40, 28);
#endif
#if RPG_PIC_N
    if (pic_on != 255) PAL_setColors(32, RETRO_GEN_ROOM_PAL, 32, CPU);
    pic_on = 255;
#endif
}}

static void draw_hud(void) {{
#if RETRO_HAS_RPG
    rpg_hud(0);
#else
    char line[40];
    sprintf(line, "HP:%02u                  SC:%05u", player_hp, score);
    retro_gen_print(2, 0, line);
#endif
    hud_score = score; hud_hp = player_hp;
}}

#if RETRO_HAS_RPG
static u8 title_cursor = 0;
static void draw_title_cursor(void) {{
    retro_gen_print(14, 17, title_cursor ? " " : "\017");
    retro_gen_print(14, 19, title_cursor ? "\017" : " ");
}}
static void retro_gen_store(u16 at, const u8 *src, u16 n) {{
    SRAM_enable();
    while (n) {{ SRAM_writeByte(at++, *src++); --n; }}
    SRAM_disable();
}}
static void retro_gen_fetch(u16 at, u8 *dst, u16 n) {{
    SRAM_enableRO();
    while (n) {{ *dst++ = SRAM_readByte(at++); --n; }}
    SRAM_disable();
}}
#define RPG_STORE(at, src, n) retro_gen_store(at, src, n)
#define RPG_FETCH(at, dst, n) retro_gen_fetch(at, dst, n)
#endif
static void draw_title(void) {{
    screen_mode = 0;
    clear_screen();
#if RETRO_HAS_RPG
    RPG_SHADE(0, 1, 26);
    RPG_SHADE(1, 0, 0);
    rpg_panel(3, 1, 34, 26);
    text_ink = TILE_ATTR(PAL1, 0, 0, 0);
#if RPG_TALL
    rpg_print_tall(16, 5, RETRO_MENU_TITLE);
#else
    rpg_print(16, 6, RETRO_MENU_TITLE);
#endif
    text_ink = 0;
#else
    retro_gen_print(4, 3, "================================");
    retro_gen_print(16, 6, RETRO_MENU_TITLE);
    retro_gen_print(4, 24, "================================");
#endif
    retro_gen_print(11, 13, RETRO_MENU_SUBTITLE);
#if RETRO_HAS_RPG
    title_cursor = rpg_load();
    draw_title_cursor();
    retro_gen_print(16, 19, RPG_TITLE_LOAD("LOAD"));
#else
    retro_gen_print(14, 17, ">");
#endif
    retro_gen_print(16, 17, "START");
    retro_gen_print(8, 22, "D-PAD MOVE   A/START GO");
    retro_gen_oam_begin();
    draw_actor_sprite(152, 72, RETRO_ACTOR_DEFS[0].sprite_tile, RETRO_ACTOR_DEFS[0].pal_slot, RETRO_ACTOR_DEFS[0].is_16x16);
    retro_gen_oam_end();
    select_music(RETRO_MENU_TITLE_MUSIC);
}}

{end_screen_defines}
static void load_end_screen(u8 mode) {{
    screen_mode = mode;
    clear_screen();
    retro_gen_oam_begin(); retro_gen_oam_end();
#if RETRO_HAS_RPG
    RPG_SHADE(0, 8, 13);
    RPG_SHADE(1, 0, 0);
    rpg_panel(3, 8, 34, 13);
#endif
    if (mode == 3) {{
        retro_gen_print((40 - RETRO_VICTORY_TITLE_LEN) / 2, 10, RETRO_VICTORY_TITLE);
        retro_gen_print((40 - RETRO_VICTORY_SUBTITLE_LEN) / 2, 14, RETRO_VICTORY_SUBTITLE);
        select_music(RETRO_VICTORY_MUSIC);
    }} else {{
        retro_gen_print((40 - RETRO_GAMEOVER_TITLE_LEN) / 2, 10, RETRO_GAMEOVER_TITLE);
        retro_gen_print((40 - RETRO_GAMEOVER_SUBTITLE_LEN) / 2, 14, RETRO_GAMEOVER_SUBTITLE);
        select_music(RETRO_GAMEOVER_MUSIC);
    }}
    retro_gen_print(14, 18, "PRESS START");
}}

{enemy_step}
{apply_rules}
static void load_room_at(u8 rid, s16 px, s16 py) {{
    u8 i, sc;
    const RetroSpawn *sp;
    if (rid >= RETRO_ROOM_COUNT) rid = 0;
    current_room = rid;
    screen_mode = 1;
    room_w = RETRO_ROOM_W[rid];
    room_h = RETRO_ROOM_H[rid];
    sc = RETRO_ROOM_SPAWN_COUNTS[rid];
    sp = RETRO_ROOM_SPAWNS[rid];
    entity_count = sc < MAX_ENTITIES ? sc : MAX_ENTITIES;
    for (i = 0; i < MAX_ENTITIES; ++i) {{ entities[i].active = 0; entities[i].def = 255; }}
    for (i = 0; i < entity_count; ++i) {{
        entities[i].active = 1;
        entities[i].def = sp[i].actor_def;
        entities[i].x = (s16)sp[i].tx << 3;
        entities[i].y = (s16)sp[i].ty << 3;
        entities[i].vx = 0; entities[i].vy = 0; entities[i].grounded = 0;
#if !RETRO_HAS_RPG
        entities[i].base_y = entities[i].y;
        if (IS_ENEMY(entities[i].def)) {{ entities[i].vx = 1; entities[i].vy = 1; }}
#endif
    }}
    /* The player always lives in slot 0 (camera and respawn rely on it). */
    for (i = 1; i < entity_count; ++i) {{
        u8 b = RETRO_ACTOR_DEFS[entities[i].def].behavior;
        if (b == BEHAV_PLATFORMER_PLAYER || b == BEHAV_TOPDOWN_PLAYER) {{
            u8 b0 = RETRO_ACTOR_DEFS[entities[0].def].behavior;
            if (b0 != BEHAV_PLATFORMER_PLAYER && b0 != BEHAV_TOPDOWN_PLAYER) {{
                Entity tmp = entities[0]; entities[0] = entities[i]; entities[i] = tmp;
            }}
            break;
        }}
    }}
    if (entity_count > 0) {{
        if (px >= 0 && py >= 0) {{ entities[0].x = px; entities[0].y = py; }}
        spawn_x = entities[0].x; spawn_y = entities[0].y;
        center_camera(entities[0].x, entities[0].y);
    }} else center_camera(0, 0);
    clear_screen();
#if RETRO_HAS_RPG
    rpg_room_entered(px, py);
#endif
    draw_hud();
    render_viewport();
    select_music(RETRO_ROOM_MUSIC[rid]);
}}

static void load_room(u8 rid) {{ load_room_at(rid, -1, -1); }}

static void render_sprites(void) {{
    u8 i;
    retro_gen_oam_begin();
    for (i = 0; i < entity_count; ++i) {{
        const RetroActorDef *def;
        s16 sx, sy;
        if (!entities[i].active) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        sx = entities[i].x - ((s16)cam_x << 3) + ((s16)pad_x << 3);
        sy = entities[i].y - ((s16)cam_y << 3) + ((s16)pad_y << 3);
#if RETRO_HAS_RPG
        if (rpg_hidden((s16)(sy - (def->is_16x16 ? 8 : 0)))) continue;
#endif
        draw_actor_sprite(sx, sy, (def->behavior == BEHAV_TOPDOWN_PLAYER || def->behavior == BEHAV_PLATFORMER_PLAYER)
            ? walk_tile(entities[i].def, (prev_pad & (RETRO_BTN_UP | RETRO_BTN_DOWN | RETRO_BTN_LEFT | RETRO_BTN_RIGHT)) != 0) : def->sprite_tile, def->pal_slot, def->is_16x16);
    }}
#if RPG_FACES
    rpg_draw_face();
#endif
    retro_gen_oam_end();
}}

#if RETRO_HAS_RPG
#if RPG_FACES
/* A party member at twice the size, as 16 sprites. */
static void draw_face(s16 x, s16 y, u8 who) {{
    u16 i;
    for (i = 0; i < 16; ++i) {{
        retro_gen_oam_sprite(x + (s16)((i & 3) << 3), y + (s16)((i >> 2) << 3), (u16)(RETRO_GEN_FACE_BASE + who * 16 + i),
            RETRO_FACE_PAL[who * 4 + ((i >> 2) & 2) + ((i >> 1) & 1)]);
    }}
}}
#define RPG_FACE(x, y, who) draw_face(x, y, who)
#endif
#define RPG_DARK 31
#define RPG_HUD_TALL
#define RPG_BOX_TOP 2
#define RPG_INK(on) text_ink = (on) ? TILE_ATTR(PAL1, 0, 0, 0) : 0
#define RPG_PRINT_TALL(c, r, s) rpg_print_tall(c, r, s)
#define RPG_COLS 40
#define RPG_ROWS 28
#define RPG_TOP 1
#define RPG_UP RETRO_BTN_UP
#define RPG_DOWN RETRO_BTN_DOWN
#define RPG_LEFT RETRO_BTN_LEFT
#define RPG_RIGHT RETRO_BTN_RIGHT
#define RPG_A RETRO_BTN_A
#define RPG_B RETRO_BTN_B
#define RPG_START RETRO_BTN_START
#define RPG_PRINT(c, r, s) rpg_print(c, r, s)
#define RPG_TILE(c, r, t) VDP_setTileMapXY(BG_B, RETRO_TILE_CELL[(t) & 127], c, r)
#define RPG_TILE_UNDER(x, y) tile_at(x, y)
#define RPG_CLEAR() clear_screen()
#if RPG_PIC_N
#define RPG_PICTURE(n, row) pic_show(n, row)
#define RPG_PICTURE_STEP() pic_step()
#endif
#define RPG_OAM_BEGIN() retro_gen_oam_begin()
/* draw_actor_sprite takes the map position a 16x16 character stands on. */
#define RPG_SPRITE(x, y, t, big, pal) draw_actor_sprite((s16)((x) + ((big) ? 4 : 0)), (s16)((y) + ((big) ? 8 : 0)), t, 0, big)
#define RPG_OAM_END() retro_gen_oam_end()
#define RPG_BEEP() retro_gen_beep()
#define RPG_MUSIC(m) select_music(m)
#define RPG_LOAD_ROOM(r, x, y) load_room_at(r, x, y)
#define RPG_REDRAW_ROOM() do {{ clear_screen(); draw_hud(); render_viewport(); }} while (0)
#define RPG_DRAW_ACTORS() render_sprites()
#define RPG_PLAYER_SY(y) ((s16)((y) - ((s16)cam_y << 3) + ((s16)pad_y << 3)))
#define RPG_WIN() load_end_screen(3)
#define RPG_LOSE() load_end_screen(2)
#define RPG_TITLE() draw_title()
#endif
{rpg_core}

static void step_gameplay(u16 pad, u16 pressed) {{
    u8 i;
#if RETRO_HAS_RPG
    if (rpg_frame(pressed)) return;
#endif
    if (invuln > 0) --invuln;
    for (i = 0; i < entity_count; ++i) {{
        const RetroActorDef *def;
        if (!entities[i].active) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        if (def->behavior == BEHAV_TOPDOWN_PLAYER || def->behavior == BEHAV_PLATFORMER_PLAYER) {{
            if (def->behavior == BEHAV_PLATFORMER_PLAYER) {{
                step_platformer(&entities[i], def, (pad & RETRO_BTN_LEFT) != 0, (pad & RETRO_BTN_RIGHT) != 0, (pressed & RETRO_BTN_A) != 0);
            }} else {{
                step_topdown(&entities[i], def, (pad & RETRO_BTN_LEFT) != 0, (pad & RETRO_BTN_RIGHT) != 0, (pad & RETRO_BTN_UP) != 0, (pad & RETRO_BTN_DOWN) != 0);
            }}
            if (i == 0) {{
                u8 ocx = cam_x, ocy = cam_y;
                center_camera(entities[0].x, entities[0].y);
                if (cam_x != ocx || cam_y != ocy) render_viewport();
            }}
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
        u8 next = (level_req == 1) ? (u8)(current_room + 1) : (u8)(level_req - 2);
        level_req = 0;
        if (next < RETRO_ROOM_COUNT) load_room(next);
        else load_end_screen(3);
        return;
    }}
#if RETRO_HAS_RPG
    if (entity_count > 0 && rpg_explore(0, pad, pressed)) return;
#endif
    if (score != hud_score || player_hp != hud_hp) draw_hud();
    render_sprites();
}}

int main(bool hard) {{
    (void)hard;
    retro_gen_init();
    retro_gen_load_palettes(RETRO_GEN_PAL0, RETRO_GEN_PAL1);
    PAL_setColors(32, RETRO_GEN_ROOM_PAL, 32, CPU);
    VDP_loadTileData(RETRO_GEN_BG_TILES, RETRO_GEN_BG_TILE_BASE, RETRO_GEN_BG_COUNT, DMA);
    VDP_loadTileData(RETRO_GEN_SPR_TILES, RETRO_GEN_SPR_TILE_BASE, RETRO_GEN_SPR_COUNT, DMA);

#if RETRO_HAS_RPG
    VDP_loadTileData(RETRO_GEN_UI_TILES, RETRO_GEN_UI_BASE, RETRO_GEN_UI_COUNT, DMA);
    fade_window(0, 0, 28);
    SYS_disableInts();
    SYS_setVIntCallback(fade_vint);
    SYS_setHIntCallback(fade_hint);
    VDP_setHIntCounter(3);
    VDP_setHInterrupt(TRUE);
    SYS_enableInts();
    rpg_new_game();
#endif
    if (RETRO_START_IS_MENU) draw_title();
    else load_room(RETRO_START_INDEX);

    while (1) {{
        u16 pad = retro_gen_read_pad1();
        u16 pressed = pad & (u16)(~prev_pad);
        prev_pad = pad;

        if (screen_mode == 0) {{
#if RETRO_HAS_RPG
            if (pressed & (RETRO_BTN_UP | RETRO_BTN_DOWN)) {{
                title_cursor ^= 1;
                draw_title_cursor();
                retro_gen_beep();
            }}
            if (title_cursor == 1 && (pressed & (RETRO_BTN_START | RETRO_BTN_A))) {{
                retro_gen_beep();
                if (rpg_resume()) screen_mode = 1;
            }} else
#endif
            if (pressed & (RETRO_BTN_START | RETRO_BTN_A)) {{
                retro_gen_beep();
#if RETRO_HAS_RPG
                score = 0;
                screen_mode = 1;
                rpg_begin(RETRO_MENU_TARGET_ROOM);
#else
                score = 0;
                load_room(RETRO_MENU_TARGET_ROOM);
                player_hp = RETRO_ACTOR_DEFS[entities[0].def].hp;
#endif
            }}
        }} else if (screen_mode != 1) {{
            if (pressed & (RETRO_BTN_START | RETRO_BTN_A)) {{
#if RETRO_HAS_RPG
                if (!(screen_mode == 2 && rpg_continue()))
#endif
                draw_title();
            }}
        }} else {{
            step_gameplay(pad, pressed);
        }}

        retro_gen_music_step();
        SYS_doVBlankProcess();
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
        topdown_step = crate::apps::retro::platformer::topdown_step_c("u8", "s16"),
        platformer_step = crate::apps::retro::platformer::platformer_step_c("u8", "s8", "s16"),
        enemy_step = crate::apps::retro::platformer::enemy_step_c("u8", "s16"),
        apply_rules = crate::apps::retro::platformer::apply_rules_c(&rules, "u8", "s16"),
        end_screen_defines = crate::apps::retro::platformer::end_screen_defines(&ir),
    );

    let main_path = dir.join("main.c");
    fs::write(&main_path, main_c).context("writing Genesis main.c")?;
    Ok(main_path)
}

/// Build a Sega Genesis `.bin` ROM using SGDK (`$GDK/makefile.gen`).
pub fn build_genesis_rom(
    doc: &RuneDocument,
    toolchain: &DetectedToolchain,
    output: &Path,
    emit_c_dir: Option<&Path>,
) -> Result<()> {
    let temp_dir;
    let work_dir: &Path = match emit_c_dir {
        Some(d) => d,
        None => {
            temp_dir = tempfile::tempdir().context("creating temporary Genesis build directory")?;
            temp_dir.path()
        }
    };

    // SGDK compiles both the project folder and its src/. An emitted project already has its
    // sources at the top, so a second copy in src/ would define everything twice.
    let src_dir = match emit_c_dir {
        Some(_) => work_dir.to_path_buf(),
        None => work_dir.join("src"),
    };
    emit_genesis_c_project(doc, &src_dir)?;
    fs::write(
        work_dir.join("Makefile"),
        "include $(GDK)/makefile.gen\npadROM:\n\t@true\n",
    )?;

    let gdk = toolchain
        .sdk_root
        .as_ref()
        .context("SGDK root directory (GDK) is required to build Genesis ROMs")?;

    let make_bin = crate::apps::retro::toolchain::find_make(Some(gdk));
    let gdk_env = gdk.to_string_lossy().replace('\\', "/");
    let status = Command::new(&make_bin)
        .current_dir(work_dir)
        .env("GDK", &gdk_env)
        .status()
        .with_context(|| format!("invoking {} with SGDK makefile.gen", make_bin.display()))?;
    if !status.success() {
        bail!("SGDK build failed with exit status {:?}", status.code());
    }

    let built_rom = work_dir.join("out").join("rom.bin");
    ensure!(
        built_rom.is_file(),
        "SGDK finished without producing {}",
        built_rom.display()
    );
    // Align to 128 KB boundary and patch the Mega Drive header ROM-end (0x1A4) & 16-bit checksum (0x18E).
    let mut rom = fs::read(&built_rom)
        .with_context(|| format!("reading {}", built_rom.display()))?;
    let align = 131_072usize;
    let padded_len = ((rom.len() + align - 1) / align) * align;
    if rom.len() < padded_len {
        rom.resize(padded_len, 0xFF);
    }
    if rom.len() >= 0x200 {
        let end_addr = (rom.len() - 1) as u32;
        rom[0x1A4..0x1A8].copy_from_slice(&end_addr.to_be_bytes());
        let mut sum: u16 = 0;
        let mut off = 0x200usize;
        while off + 1 < rom.len() {
            let word = u16::from_be_bytes([rom[off], rom[off + 1]]);
            sum = sum.wrapping_add(word);
            off += 2;
        }
        rom[0x18E..0x190].copy_from_slice(&sum.to_be_bytes());
    }
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output, &rom)
        .with_context(|| format!("writing {}", output.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genesis_9bit_bgr_color_encoding() {
        assert_eq!(rgb_to_genesis_color(0x000000), 0x0000);
        assert_eq!(rgb_to_genesis_color(0xFFFFFF), 0x0EEE);
        assert_eq!(rgb_to_genesis_color(0xFF0000), 0x000E);
        assert_eq!(rgb_to_genesis_color(0x00FF00), 0x00E0);
        assert_eq!(rgb_to_genesis_color(0x0000FF), 0x0E00);
    }

    #[test]
    fn genesis_4bpp_nibble_tile_encoding() {
        let mut pixels = [0u8; 64];
        pixels[0] = 0xA;
        pixels[1] = 0x5;
        let tile = encode_genesis_tile_4bpp(&pixels);
        assert_eq!(tile[0], 0xA5);
    }
}
