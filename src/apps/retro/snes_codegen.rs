//! Phase 4: Super Nintendo (SNES) 15-bit BGR555 palette encoder, 4bpp planar
//! tile encoder, BRR square-wave sample generator, and PVSnesLib C codegen.

use crate::apps::retro::console_art::{self, is_art};
use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::picture;
use crate::apps::retro::look;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesCompiledGame, BEHAV_PLATFORMER_PLAYER,
    BEHAV_TOPDOWN_PLAYER, COLL_HAZARD, COLL_SOLID,
};
use crate::apps::retro::parse_and_validate;
use crate::apps::retro::toolchain::DetectedToolchain;
use crate::rune_ast::RuneDocument;
use anyhow::{bail, ensure, Context, Result};
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const RETRO_HAL_SNES_C: &str = include_str!("../../../runtime/retro/snes/retro_hal_snes.c");

/// Convert a 24-bit `#RRGGBB` color to SNES 15-bit CGRAM BGR555 format:
/// `0 BBBBB GGGGG RRRRR`.
pub fn rgb_to_snes_color(rgb: u32) -> u16 {
    let r = (((rgb >> 16) & 0xFF) >> 3) as u16;
    let g = (((rgb >> 8) & 0xFF) >> 3) as u16;
    let b = ((rgb & 0xFF) >> 3) as u16;
    (b << 10) | (g << 5) | r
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

/// Encode 64 4-bit pixel indices (8x8 row-major, values `0..=15`) into a 32-byte
/// SNES Mode 1 4bpp planar tile:
/// - Bytes 0..16:  interleaved bitplanes 0 and 1 per row (`row*2` = p0, `row*2+1` = p1)
/// - Bytes 16..32: interleaved bitplanes 2 and 3 per row (`16 + row*2` = p2, `16 + row*2+1` = p3)
pub fn encode_snes_tile_4bpp(pixels_8x8: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for y in 0..8 {
        let mut p0 = 0u8;
        let mut p1 = 0u8;
        let mut p2 = 0u8;
        let mut p3 = 0u8;
        for x in 0..8 {
            let v = pixels_8x8.get(y * 8 + x).copied().unwrap_or(0) & 0x0F;
            let bit = 7 - x;
            if (v & 1) != 0 {
                p0 |= 1 << bit;
            }
            if (v & 2) != 0 {
                p1 |= 1 << bit;
            }
            if (v & 4) != 0 {
                p2 |= 1 << bit;
            }
            if (v & 8) != 0 {
                p3 |= 1 << bit;
            }
        }
        out[y * 2] = p0;
        out[y * 2 + 1] = p1;
        out[16 + y * 2] = p2;
        out[16 + y * 2 + 1] = p3;
    }
    out
}

fn nes_2bpp_to_snes_4bpp(tile_2bpp: &[u8], slot: u8) -> [u8; 32] {
    encode_snes_tile_4bpp(&crate::apps::retro::nes_assets::slotted_pixels(tile_2bpp, slot))
}

/// Generate a raw SNES SPC700 BRR square-wave sample (9 bytes per 16-sample block).
fn generate_brr_square(period_samples: usize, num_blocks: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(num_blocks * 9);
    let half = (period_samples / 2).max(1);
    let mut sample_idx = 0usize;
    for b in 0..num_blocks {
        // Shift=12 (0xC0), filter=0, loop=0, end=1 on final block.
        let header: u8 = if b + 1 == num_blocks { 0xC1 } else { 0xC0 };
        out.push(header);
        for _ in 0..8 {
            let s0: u8 = if (sample_idx % period_samples) < half { 0x06 } else { 0x0A };
            sample_idx += 1;
            let s1: u8 = if (sample_idx % period_samples) < half { 0x06 } else { 0x0A };
            sample_idx += 1;
            out.push((s0 << 4) | s1);
        }
    }
    out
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

fn write_u8_array(out: &mut String, bytes: &[u8]) {
    for (idx, b) in bytes.iter().enumerate() {
        if idx % 16 == 0 {
            out.push_str("\n    ");
        }
        let _ = write!(out, "0x{b:02X},");
    }
    out.push('\n');
}

/// Write the pictures, a 32 KB bank to a file, and their table. Returns how many banks they take.
fn emit_pictures(hdr: &mut String, ir: &NesCompiledGame, dir: &Path) -> Result<usize> {
    // A kept C folder may hold files from a longer build.
    for bank in 0..32 {
        let _ = fs::remove_file(dir.join(format!("rpg_pics_{bank}.c")));
    }
    let pictures = ir.rpg.as_ref().map(|r| picture::rom_pictures(r, Chipset::Snes)).unwrap_or_default();
    if pictures.is_empty() {
        return Ok(0);
    }
    let mut table = String::new();
    let mut files = vec![(0, String::from("#include <snes.h>\n"))];
    for (n, p) in pictures.iter().enumerate() {
        let (map, moves) = p.map_words(|c| {
            (c.flip_y as u16) << 15 | (c.flip_x as u16) << 14 | (c.palette as u16 + 1) << 10 | (128 + c.tile)
        });
        let size = 192 + p.tiles.len() * 32 + map.len() * 2 + moves.len() * 2;
        if files.last().is_some_and(|(used, _)| used + size > 0x7F00) {
            files.push((0, String::from("#include <snes.h>\n")));
        }
        let (used, file) = files.last_mut().expect("a picture file");
        *used += size;
        for (kind, name, len, words) in [
            ("u16", "PAL", 96, picture::c_words(p.palette_words(6, rgb_to_snes_color).into_iter().map(u32::from))),
            ("u8", "TILES", p.tiles.len() * 32, picture::c_words(p.tiles.iter().flat_map(picture::planar_4bpp).map(u32::from))),
            ("u16", "MAP", map.len(), picture::c_words(map.iter().map(|&w| w as u32))),
            ("u16", "MOVES", moves.len(), picture::c_words(moves.iter().map(|&w| w as u32))),
        ] {
            let _ = writeln!(file, "const {kind} RPG_PIC_{n}_{name}[{len}] = {{{words} }};");
            let _ = writeln!(hdr, "extern const {kind} RPG_PIC_{n}_{name}[{len}];");
        }
        let _ = writeln!(
            table,
            "    {{ RPG_PIC_{n}_PAL, RPG_PIC_{n}_TILES, RPG_PIC_{n}_MAP, RPG_PIC_{n}_MOVES, {}, {} }},",
            p.tiles.len() * 32, map.len()
        );
    }
    for (bank, (_, file)) in files.iter().enumerate() {
        fs::write(dir.join(format!("rpg_pics_{bank}.c")), file).context("writing SNES pictures")?;
    }
    let _ = writeln!(
        hdr,
        "typedef struct {{ const u16 *pal; const u8 *tiles; const u16 *map; const u16 *moves; u16 tile_bytes; u16 cells; }} RpgPicDef;\n\
         static const RpgPicDef RPG_PICS[{}] = {{\n{table}}};",
        pictures.len()
    );
    Ok(files.len())
}

/// Write the window tiles, the tall font, and the portraits into a file of their own.
fn emit_ui(hdr: &mut String, ir: &NesCompiledGame, ui: &look::Ui, art: &console_art::ConsoleArt, dir: &Path) -> Result<()> {
    let mut file = String::from("#include <snes.h>\n");
    let mut array = |hdr: &mut String, name: &str, tiles: &[[u8; 64]]| {
        let bytes: Vec<u8> = tiles.iter().flat_map(picture::planar_4bpp_plain).collect();
        let len = bytes.len().max(1);
        let _ = writeln!(hdr, "extern const u8 {name}[{len}];");
        let _ = writeln!(file, "const u8 {name}[{len}] = {{");
        write_u8_array(&mut file, if bytes.is_empty() { &[0] } else { &bytes });
        file.push_str("};\n");
    };
    array(hdr, "RETRO_SNES_UI_TILES", &ui.windows);
    array(hdr, "RETRO_SNES_TALL_TILES", &ui.tall);
    let faces = look::faces(ir, &ui.look, art);
    array(hdr, "RETRO_SNES_FACE_TILES", &faces.iter().flat_map(|f| f.0.iter().copied()).collect::<Vec<_>>());
    fs::write(dir.join("game_ui.c"), file).context("writing SNES game_ui.c")?;
    let words = |w: Vec<u32>| picture::c_words(w);
    let color = |c: u32| rgb_to_snes_color(c) as u32;
    let _ = writeln!(hdr, "static const u16 RETRO_SNES_INK_PAL[7] = {{{}}};", words(look::colors_4bpp(&ui.look, true).map(color).to_vec()));
    let _ = writeln!(hdr, "static const u8 RETRO_FACE_PAL[{}] = {{{}}};", faces.len() * 4, words(faces.iter().flat_map(|f| f.1).map(u32::from).collect()));
    let _ = writeln!(hdr, "#define RETRO_FACE_N {}", faces.iter().filter(|_| ui.look.portrait).count());
    let _ = writeln!(hdr, "/* The fill of a window from top to bottom */\nstatic const u16 RETRO_FADE[{}] = {{{}}};\n#define RETRO_FADE_N (16)\n", look::FADE, words(ui.look.fade().map(color).to_vec()));
    Ok(())
}

/// Emit a complete PVSnesLib C project (`retro_hal_snes.c`, `game_data.h`, `main.c`, `Makefile`).
pub fn emit_snes_c_project(doc: &RuneDocument, dir: &Path) -> Result<PathBuf> {
    let project = parse_and_validate(doc)?;
    ensure!(
        project.supported.contains(&Chipset::Snes),
        "{} does not list `snes` in @App supported",
        project.name
    );
    let mut ir: NesCompiledGame = compile_nes_game(doc)?;
    let room_art = console_art::room_tiles(doc, &crate::apps::retro::parse_and_validate(doc)?, Chipset::Snes);
    let sprite_art = console_art::sprites(doc, &ir, Chipset::Snes);

    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    fs::write(dir.join("retro_hal_snes.c"), RETRO_HAL_SNES_C)
        .context("writing retro_hal_snes.c")?;

    // 128 BG tiles (tiles 0..31 room art + 0x20..0x5F ASCII font)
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

    let mut bg_tiles_bytes = Vec::with_capacity(bg_tile_count * 32);
    for t in 0..bg_tile_count {
        if is_art(t) {
            bg_tiles_bytes.extend_from_slice(&picture::planar_4bpp(&room_art.tile(t)));
        } else {
            bg_tiles_bytes.extend_from_slice(&nes_2bpp_to_snes_4bpp(&ir.chr_rom[t * 16..(t + 1) * 16], ir.tile_slots[t]));
        }
    }
    // An RPG's letters and windows have palette 0 to themselves, with the look's own inks.
    let ui = look::ui(doc, &ir, Chipset::Snes)?;
    if let Some(ui) = &ui {
        bg_tiles_bytes[..32].copy_from_slice(&picture::planar_4bpp_plain(&ui.windows[0]));
        for (n, tile) in ui.small.iter().enumerate() {
            bg_tiles_bytes[(0x20 + n) * 32..][..32].copy_from_slice(&picture::planar_4bpp_plain(tile));
        }
    }
    let spr_tiles_bytes: Vec<u8> = (0..spr_tile_count).flat_map(|t| picture::planar_4bpp(&sprite_art.tile(t))).collect();

    // Palette 0 is for text. Rooms and pictures take turns with 1 to 6.
    let bg_colors = crate::apps::retro::nes_assets::slotted_palette(&ir.bg_palettes);
    let mut bg_pal = [0u16; 16];
    for i in 0..13 {
        bg_pal[i] = rgb_to_snes_color(NES_PALETTE_RGB[(bg_colors[i] & 0x3F) as usize]);
    }
    bg_pal[15] = rgb_to_snes_color(0xFFFFFF);
    if let Some(ui) = &ui {
        bg_pal[..7].copy_from_slice(&look::colors_4bpp(&ui.look, false).map(rgb_to_snes_color));
    }

    let brr0 = generate_brr_square(16, 28);
    let brr1 = generate_brr_square(14, 28);
    let brr2 = generate_brr_square(12, 28);
    let brr3 = generate_brr_square(10, 28);

    let mut hdr = String::with_capacity(64 * 1024);
    let _ = writeln!(hdr, "/* Auto-generated by Vectrune Retro (SNES / PVSnesLib) for {} */", ir.name);
    hdr.push_str("#ifndef VECTRUNE_SNES_GAME_DATA_H\n#define VECTRUNE_SNES_GAME_DATA_H\n\n#include <snes.h>\n\n");

    hdr.push_str("static const u16 RETRO_SNES_BG_PAL[16] = {");
    for c in bg_pal {
        let _ = write!(hdr, " 0x{c:04X},");
    }
    hdr.push_str(" };\n");
    let words = |w: Vec<u16>| picture::c_words(w.into_iter().map(u32::from));
    let _ = writeln!(hdr, "static const u16 RETRO_SNES_ROOM_PAL[96] = {{{}}};", words(room_art.palette_words(6, 16, 1, rgb_to_snes_color)));
    let _ = writeln!(hdr, "static const u16 RETRO_SNES_SPR_PAL[128] = {{{}}};", words(sprite_art.palette_words(8, 16, 1, rgb_to_snes_color)));
    let cells = room_art.cells(|n| n as u32, |n, p| (p + 1) << 10 | n as u32);
    let _ = writeln!(hdr, "/* Each tile as the tile map holds it */\nstatic const u16 RETRO_TILE_CELL[128] = {{{}}};", picture::c_words(cells));
    let _ = writeln!(hdr, "static const u8 RETRO_SPR_PAL_OF[128] = {{{}}};\n", picture::c_words(sprite_art.palette_of.iter().map(|&p| p as u32)));

    // 816-tcc keeps one file's constants in one 32 KB bank, so art and maps get their own file.
    let mut data = String::from("/* Auto-generated by Vectrune Retro: tiles and room maps */\n#include <snes.h>\n\n");
    let _ = writeln!(hdr, "extern const u8 RETRO_SNES_BG_TILES[{} * 32];", bg_tile_count);
    let _ = writeln!(hdr, "extern const u8 RETRO_SNES_SPR_TILES[{} * 32];\n", spr_tile_count);
    let _ = writeln!(data, "const u8 RETRO_SNES_BG_TILES[{} * 32] = {{", bg_tile_count);
    write_u8_array(&mut data, &bg_tiles_bytes);
    let _ = writeln!(data, "}};\nconst u8 RETRO_SNES_SPR_TILES[{} * 32] = {{", spr_tile_count);
    write_u8_array(&mut data, &spr_tiles_bytes);
    data.push_str("};\n\n");

    if let Some(ui) = &ui {
        emit_ui(&mut hdr, &ir, ui, &sprite_art, dir)?;
    }

    for (idx, brr) in [&brr0, &brr1, &brr2, &brr3].iter().enumerate() {
        let _ = writeln!(hdr, "static const u8 RETRO_SNES_BRR_{idx}[{}] = {{", brr.len());
        write_u8_array(&mut hdr, brr);
        hdr.push_str("};\n");
    }
    hdr.push('\n');

    hdr.push_str("static const u8 RETRO_TILE_FLAGS[128] = {");
    write_u8_array(&mut hdr, &ir.tile_flags[..128]);
    hdr.push_str("};\n\n");

    hdr.push_str("typedef struct { u8 sprite_tile; u8 pal_slot; u8 behavior; u8 hitbox_w; u8 hitbox_h; u8 speed; u8 gravity; u8 jump; u8 hp; u8 is_16x16; u8 gravity_interval; u8 max_fall; } RetroActorDef;\n");
    let actor_count = ir.actors.len().max(1);
    let _ = writeln!(hdr, "#define RETRO_ACTOR_DEF_COUNT {actor_count}");
    hdr.push_str("static const RetroActorDef RETRO_ACTOR_DEFS[RETRO_ACTOR_DEF_COUNT] = {\n");
    for a in &ir.actors {
        let stile = if (a.sprite_tile as usize) < spr_tile_count { a.sprite_tile } else { 1 };
        let is16 = if a.is_16x16 && ((stile as usize) + 3) < spr_tile_count { 1 } else { 0 };
        let _ = writeln!(
            hdr,
            "    {{ {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {} }}, /* {} */",
            stile,
            a.palette_slot,
            a.behavior,
            a.hitbox_w,
            a.hitbox_h,
            a.speed,
            a.gravity,
            a.jump,
            a.hp,
            is16,
            a.gravity_interval,
            a.max_fall,
            a.name
        );
    }
    if ir.actors.is_empty() {
        hdr.push_str("    { 1, 0, 0, 8, 8, 2, 1, 5, 3, 0, 4, 4 },\n");
    }
    hdr.push_str("};\n\n");
    hdr.push_str(&console_art::walk_c(&ir, spr_tile_count));

    // RLE-compressed rooms
    let room_count = ir.rooms.len().max(1);
    let _ = writeln!(hdr, "#define RETRO_ROOM_COUNT {room_count}");
    hdr.push_str("typedef struct { u8 actor_def; u8 tx; u8 ty; } RetroSpawn;\n");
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
        let _ = writeln!(hdr, "extern const u8 RETRO_ROOM_{ri}_MAP[{}];", rle.len());
        let _ = writeln!(data, "const u8 RETRO_ROOM_{ri}_MAP[{}] = {{", rle.len());
        write_u8_array(&mut data, &rle);
        data.push_str("};\n");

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
    hdr.push_str("static const u8 RETRO_ROOM_W[RETRO_ROOM_COUNT] = { ");
    for rm in &ir.rooms {
        let _ = write!(hdr, "{}, ", rm.full_w);
    }
    hdr.push_str("};\nstatic const u8 RETRO_ROOM_H[RETRO_ROOM_COUNT] = { ");
    for rm in &ir.rooms {
        let _ = write!(hdr, "{}, ", rm.full_h);
    }
    hdr.push_str("};\nstatic const u8 * const RETRO_ROOM_MAPS[RETRO_ROOM_COUNT] = { ");
    for ri in 0..room_count {
        let _ = write!(hdr, "RETRO_ROOM_{ri}_MAP, ");
    }
    hdr.push_str("};\nstatic const RetroSpawn * const RETRO_ROOM_SPAWNS[RETRO_ROOM_COUNT] = { ");
    for ri in 0..room_count {
        let _ = write!(hdr, "RETRO_ROOM_{ri}_SPAWNS, ");
    }
    hdr.push_str("};\nstatic const u8 RETRO_ROOM_SPAWN_COUNTS[RETRO_ROOM_COUNT] = { ");
    for ri in 0..room_count {
        let _ = write!(hdr, "RETRO_ROOM_{ri}_SPAWN_COUNT, ");
    }
    hdr.push_str("};\nstatic const s8 RETRO_ROOM_MUSIC[RETRO_ROOM_COUNT] = { ");
    for rm in &ir.rooms {
        let _ = write!(hdr, "{}, ", rm.music_index);
    }
    hdr.push_str("};\n\n");

    // Music tracks (lead note streams: [pitch_bucket_1_to_4_or_0_rest, frames])
    let song_count = ir.music.len();
    let (title, subtitle, title_music) = if let Some(m) = ir.menus.first() {
        (c_escape(&m.title), c_escape(&m.subtitle), m.music_index)
    } else {
        (c_escape(&ir.name), "PRESS START".to_string(), -1)
    };
    let _ = writeln!(hdr, "#define RETRO_MUSIC_COUNT {song_count}");
    let _ = writeln!(hdr, "#define RETRO_TITLE_MUSIC_INDEX {title_music}");
    for (si, song) in ir.music.iter().enumerate() {
        let lead_bytes = (song.lead.len() * 2).max(2);
        let _ = writeln!(hdr, "static const u8 RETRO_SONG_{si}_LEAD[{lead_bytes}] = {{");
        if song.lead.is_empty() {
            hdr.push_str("\n    0, 30,\n");
        } else {
            let mut stream = Vec::with_capacity(song.lead.len() * 2);
            for n in &song.lead {
                let bucket: u8 = if n.freq_hz == 0 {
                    0
                } else if n.freq_hz < 300 {
                    1
                } else if n.freq_hz < 420 {
                    2
                } else if n.freq_hz < 560 {
                    3
                } else {
                    4
                };
                stream.push(bucket);
                stream.push(n.frames.max(2));
            }
            write_u8_array(&mut hdr, &stream);
        }
        hdr.push_str("};\n");
    }
    let arr_len = song_count.max(1);
    let _ = writeln!(hdr, "static const u8 * const RETRO_MUSIC_LEAD[{arr_len}] = {{");
    for si in 0..song_count {
        let _ = write!(hdr, " RETRO_SONG_{si}_LEAD,");
    }
    if song_count == 0 {
        hdr.push_str(" 0,");
    }
    let _ = writeln!(hdr, " }};\nstatic const u16 RETRO_MUSIC_LEAD_LEN[{arr_len}] = {{");
    for song in &ir.music {
        let _ = write!(hdr, " {},", song.lead.len() * 2);
    }
    if song_count == 0 {
        hdr.push_str(" 0,");
    }
    let _ = writeln!(hdr, " }};\nstatic const u8 RETRO_MUSIC_LOOPS[{arr_len}] = {{");
    for song in &ir.music {
        let _ = write!(hdr, " {},", if song.loop_track { 1 } else { 0 });
    }
    if song_count == 0 {
        hdr.push_str(" 0,");
    }
    hdr.push_str(" };\n\n");

    let _ = writeln!(hdr, "#define RETRO_START_IS_MENU {}", if ir.start_is_menu { 1 } else { 0 });
    let _ = writeln!(hdr, "#define RETRO_MENU_TITLE \"{title}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_TARGET_ROOM {}", ir.menus.first().map_or(0, |m| m.target_room));
    let _ = writeln!(hdr, "#define RETRO_MENU_SUBTITLE \"{subtitle}\"");
    // A LoROM bank holds 32 KB, so dialog text gets a file, and with it a bank, of its own.
    let mut text = Vec::new();
    crate::apps::retro::rpg_core::emit_tables_far(&mut hdr, &ir, crate::apps::retro::chipset::Chipset::Snes, &mut text, false);
    if !text.is_empty() {
        ensure!(text.len() <= 0x7F00, "SNES dialog text needs {} bytes, and 32512 fit", text.len());
        let _ = writeln!(hdr, "extern const u8 RPG_TEXT[{}];\n#define RPG_LINE(n) ((const char *)&RPG_TEXT[RPG_LINE_AT[n]])", text.len());
        let mut text_c = format!("#include <snes.h>\nconst u8 RPG_TEXT[{}] = {{", text.len());
        write_u8_array(&mut text_c, &text);
        text_c.push_str("};\n");
        fs::write(dir.join("rpg_text.c"), text_c).context("writing SNES rpg_text.c")?;
    }
    let picture_banks = emit_pictures(&mut hdr, &ir, dir)?;
    let max_tiles = ir.rooms.iter().map(|r| r.full_w as usize * r.full_h as usize).max().unwrap_or(0).max(360);
    let _ = writeln!(hdr, "#define RETRO_ROOM_TILES_MAX {max_tiles}");
    hdr.push_str("#endif /* VECTRUNE_SNES_GAME_DATA_H */\n");
    fs::write(dir.join("game_data.h"), hdr).context("writing SNES game_data.h")?;
    fs::write(dir.join("game_art.c"), data).context("writing SNES game_art.c")?;

    let rules = crate::apps::retro::platformer::rules_c(&ir.rules, "u8", "invuln", "retro_snes_beep()");

    let main_c = format!(
        r#"/* Auto-generated by Vectrune Retro — SNES (PVSnesLib) Runtime ({name}) */
#include <snes.h>
#include "retro_hal_snes.c"
#include "game_data.h"

#define MAX_ENTITIES 24
#define COLL_SOLID   0x{coll_solid:02X}
#define COLL_HAZARD  0x{coll_hazard:02X}
#define BEHAV_PLATFORMER_PLAYER {behav_plat}
#define BEHAV_TOPDOWN_PLAYER    {behav_top}

typedef struct {{ u8 active; u8 def; s16 x; s16 y; s16 base_y; s8 vx; s8 vy; u8 grounded; }} Entity;
static Entity entities[MAX_ENTITIES];
static u8 room_tiles[RETRO_ROOM_TILES_MAX];
static u8 cam_x = 0, cam_y = 0;
static u8 room_w = 20;
static u8 room_h = 18;
static u8 current_room = 0;
static u8 room_off_x = 0;
static u8 room_off_y = 0;
static u8 game_mode = RETRO_START_IS_MENU ? 0 : 2; /* 0=title, 2=room */
static u8 player_hp = 58;
static s16 spawn_x = 16, spawn_y = 16;
static u8 invuln = 0;
static u16 score = 0, prev_pad = 0;
static s8 active_music = -2;
static u16 hud_score = 0;
static u8 hud_hp = 0;
{rpg_decls}
static void select_music(s8 idx) {{
    if (idx == active_music) return;
    active_music = idx;
    if (idx >= 0 && idx < RETRO_MUSIC_COUNT) {{
        u8 ui = (u8)idx;
        retro_snes_music_start(
            RETRO_MUSIC_LEAD[ui],
            RETRO_MUSIC_LEAD_LEN[ui],
            RETRO_MUSIC_LOOPS[ui]
        );
    }} else {{
        retro_snes_music_start(0, 0, 0);
    }}
}}

static void rle_unpack(const u8 *src, u8 *dst, u16 max_out) {{
    u16 out = 0;
    while (out < max_out) {{
        u8 run = *src++;
        if (run == 0) break;
        {{
            u8 val = *src++;
            while (run-- && out < max_out) {{
                dst[out++] = val;
            }}
        }}
    }}
    while (out < max_out) dst[out++] = 0;
}}

static u8 tile_flags_at(s16 px, s16 py) {{
    s16 tx = px >> 3;
    s16 ty = py >> 3;
    u8 t;
    if (tx < 0 || tx >= room_w || ty < 0 || ty >= room_h) return COLL_SOLID;
    t = room_tiles[(u16)ty * (u16)room_w + (u16)tx];
    return (t < 128) ? RETRO_TILE_FLAGS[t] : 0;
}}

static void draw_sprite_entry(s16 sx, s16 sy, u8 tile, u8 pal, u8 is16) {{
    const u8 *p = &RETRO_SPR_PAL_OF[tile]; /* each 8x8 part has its own palette */
    (void)pal;
    if (is16) {{
        retro_snes_oam_sprite(sx, sy, tile, p[0]);
        retro_snes_oam_sprite(sx + 8, sy, (u16)(tile + 1), p[1]);
        retro_snes_oam_sprite(sx, sy + 8, (u16)(tile + 2), p[2]);
        retro_snes_oam_sprite(sx + 8, sy + 8, (u16)(tile + 3), p[3]);
    }} else {{
        retro_snes_oam_sprite(sx, sy, tile, p[0]);
    }}
}}

#if RETRO_HAS_RPG
/* The fill of windows is the backdrop color, and HDMA channel 6 changes it every four lines. */
static u8 fade_table[56 * 5 + 1];
static u8 fade_top[2], fade_rows[2];
static void fade_window(u8 n, u8 row, u8 rows) {{
    u8 *d = &fade_table[3];
    u8 r, k, i, at, size;
    u16 c, pos, step;
    fade_top[n] = row;
    fade_rows[n] = rows;
    pos = 0; step = 0; size = 0;
    for (r = 0; r < 28; ++r) {{
        for (i = 0; i < 2; ++i) if (fade_rows[i] && r == fade_top[i]) {{
            pos = 0;
            size = fade_rows[i];
            step = (RETRO_FADE_N << 7) / size;
        }}
        for (k = 0; k < 2; ++k) {{
            at = (u8)(pos >> 8);
            if (at >= RETRO_FADE_N) at = RETRO_FADE_N - 1;
            c = RETRO_FADE[at];
            d[0] = (u8)c;
            d[1] = (u8)(c >> 8);
            d += 5;
            pos += step;
        }}
    }}
}}
static void fade_init(void) {{
    u16 i;
    u8 *d = fade_table;
    for (i = 0; i < 56; ++i) {{ d[0] = 4; d[1] = 0; d[2] = 0; d += 5; }}
    *d = 0;
    fade_window(0, 0, 28);
    REG_DMAP6 = 3; /* two bytes to the color number, then two to the color */
    REG_BBAD6 = 0x21;
    REG_A1T6LH = (u16)fade_table;
    REG_A1B6 = 0x7E; /* where the compiler puts variables */
    REG_HDMAEN = 0x40;
}}
#define RPG_SHADE(n, row, rows) fade_window(n, row, rows)
#endif
#if RPG_PIC_N
/* Pictures use the room's palettes 1 to 6, and the tiles after the font. `clear_screen` takes them down. */
static u8 pic_on = 255, pic_beat = 0, pic_wait = 0;
static u16 pic_at = 0;
static void pic_show(u8 n, u8 row) {{
    const u16 *map = RPG_PICS[n].map;
    u16 i, cells = RPG_PICS[n].cells;
    WaitForVBlank();
    REG_HDMAEN = 0; /* it writes colors too */
    setScreenOff();
    dmaCopyVram((u8 *)RPG_PICS[n].tiles, 0x2800, RPG_PICS[n].tile_bytes);
    dmaCopyCGram((u8 *)RPG_PICS[n].pal, 16, 192);
    pic_at = (u16)row << 5;
    for (i = 0; i < cells; ++i) retro_snes_bg_map[pic_at + i] = map[i];
    dmaCopyVram((u8 *)retro_snes_bg_map, 0x0000, 2048);
    retro_snes_bg_dirty = 1;
    pic_on = n; pic_beat = 0; pic_wait = 30;
    WaitForVBlank();
    REG_HDMAEN = 0x40;
    setScreenOn();
}}
static void pic_step(void) {{
    const u16 *m;
    if (pic_on == 255) return;
    --pic_wait;
    if (pic_wait) return;
    pic_wait = 30;
    pic_beat ^= 1;
    m = RPG_PICS[pic_on].moves;
    while (*m != 0xFFFF) {{
        retro_snes_bg_map[pic_at + m[0]] = m[1 + pic_beat];
        m += 3;
    }}
    retro_snes_bg_dirty = 1;
}}
#endif
static void clear_screen(void) {{
    retro_snes_clear_screen();
#if RPG_PIC_N
    if (pic_on != 255) {{
        WaitForVBlank();
        REG_HDMAEN = 0;
        dmaCopyVram((u8 *)retro_snes_bg_map, 0x0000, 2048);
        dmaCopyCGram((u8 *)RETRO_SNES_ROOM_PAL, 16, 192);
        pic_on = 255;
        REG_HDMAEN = 0x40;
    }}
#endif
}}

static void draw_hud(void) {{
#if RETRO_HAS_RPG
    rpg_hud(1);
#else
    retro_snes_print(1, 1, "HP:");
    retro_snes_print_u16(4, 1, player_hp, 2);
    retro_snes_print(22, 1, "SC:");
    retro_snes_print_u16(25, 1, score, 5);
#endif
    hud_score = score; hud_hp = player_hp;
}}

#if RETRO_HAS_RPG
static u8 title_cursor = 0;
static void draw_title_cursor(void) {{
    retro_snes_print(10, 17, title_cursor ? " " : "\017");
    retro_snes_print(10, 19, title_cursor ? "\017" : " ");
}}
#endif
static void draw_title_screen(void) {{
    const RetroActorDef *pdef = &RETRO_ACTOR_DEFS[0];
    clear_screen();
#if RETRO_HAS_RPG
    RPG_SHADE(0, 1, 26);
    RPG_SHADE(1, 0, 0);
    rpg_panel(1, 1, 30, 26);
    retro_snes_ink = 0x1C00;
#if RPG_TALL
    retro_snes_print_tall(11, 5, RETRO_MENU_TITLE);
#else
    retro_snes_print(11, 6, RETRO_MENU_TITLE);
#endif
    retro_snes_ink = 0;
#else
    retro_snes_print(2, 3, "============================");
    retro_snes_print(11, 6, RETRO_MENU_TITLE);
    retro_snes_print(2, 24, "============================");
#endif
    retro_snes_print(6, 13, RETRO_MENU_SUBTITLE);
#if RETRO_HAS_RPG
    title_cursor = rpg_load();
    draw_title_cursor();
    retro_snes_print(12, 19, RPG_TITLE_LOAD("LOAD"));
#else
    retro_snes_print(10, 17, ">");
#endif
    retro_snes_print(12, 17, "START");
    retro_snes_print(4, 22, "D-PAD MOVE   A/START GO");

    retro_snes_oam_begin();
    draw_sprite_entry(120, 76, pdef->sprite_tile, 0, pdef->is_16x16);
    retro_snes_oam_end();

    if (RETRO_TITLE_MUSIC_INDEX >= 0) {{
        select_music((s8)RETRO_TITLE_MUSIC_INDEX);
    }} else if (RETRO_MUSIC_COUNT > 0) {{
        select_music(0);
    }}
}}

{platformer_step}
{topdown_step}
static u8 player_start_hp(void) {{
    u8 k;
    for (k = 0; k < RETRO_ACTOR_DEF_COUNT; ++k) {{
        if (RETRO_ACTOR_DEFS[k].behavior == BEHAV_PLATFORMER_PLAYER ||
            RETRO_ACTOR_DEFS[k].behavior == BEHAV_TOPDOWN_PLAYER) return RETRO_ACTOR_DEFS[k].hp;
    }}
    return 3;
}}

{end_screen_defines}
static void load_end_screen(u8 mode) {{
    game_mode = (u8)(mode + 1); /* 3 = game over, 4 = victory */
    clear_screen();
    retro_snes_oam_begin(); retro_snes_oam_end();
#if RETRO_HAS_RPG
    RPG_SHADE(0, 6, 12);
    RPG_SHADE(1, 0, 0);
    rpg_panel(1, 6, 30, 12);
#endif
    if (mode == 3) {{
        retro_snes_print((32 - RETRO_VICTORY_TITLE_LEN) / 2, 8, RETRO_VICTORY_TITLE);
        retro_snes_print((32 - RETRO_VICTORY_SUBTITLE_LEN) / 2, 11, RETRO_VICTORY_SUBTITLE);
        select_music(RETRO_VICTORY_MUSIC);
    }} else {{
        retro_snes_print((32 - RETRO_GAMEOVER_TITLE_LEN) / 2, 8, RETRO_GAMEOVER_TITLE);
        retro_snes_print((32 - RETRO_GAMEOVER_SUBTITLE_LEN) / 2, 11, RETRO_GAMEOVER_SUBTITLE);
        select_music(RETRO_GAMEOVER_MUSIC);
    }}
    retro_snes_print((32 - 11) / 2, 15, "PRESS START");
}}

{enemy_step}
{apply_rules}
/* Follow the player in rooms larger than the 32x24 tile view. Redrawing is slow here, so the
   view only jumps when the player gets near its edge. Returns 1 if it moved. */
static u8 center_camera(s16 px, s16 py, u8 force) {{
    s16 cx = cam_x, cy = cam_y, tx = px >> 3, ty = py >> 3;
    u8 moved;
    if (room_w <= 32) cx = 0;
    else if (force || tx - cx < 6 || tx - cx > 25) {{
        cx = tx - 16;
        if (cx < 0) cx = 0;
        if (cx > room_w - 32) cx = room_w - 32;
    }}
    if (room_h <= 24) cy = 0;
    else if (force || ty - cy < 5 || ty - cy > 18) {{
        cy = ty - 12;
        if (cy < 0) cy = 0;
        if (cy > room_h - 24) cy = room_h - 24;
    }}
    moved = (cx != cam_x || cy != cam_y) ? 1 : 0;
    cam_x = (u8)cx;
    cam_y = (u8)cy;
    return moved;
}}

static void draw_room(void) {{
    u8 r, c, w = (room_w < 32) ? room_w : 32, h = (room_h < 24) ? room_h : 24;
    for (r = 0; r < h; ++r) {{
        u8 *src = &room_tiles[(u16)(r + cam_y) * (u16)room_w + (u16)cam_x];
        u16 *dst = &retro_snes_bg_map[((u16)(room_off_y + r) << 5) + (u16)room_off_x];
        for (c = 0; c < w; ++c) {{ *dst = RETRO_TILE_CELL[*src & 127]; ++dst; ++src; }}
    }}
    retro_snes_bg_dirty = 1;
}}

static void load_room(u8 idx, s16 ov_x, s16 ov_y) {{
    u8 i;
    u16 total;
    const RetroSpawn *spawns;
    u8 sp_cnt;
    if (idx >= RETRO_ROOM_COUNT) idx = 0;
    current_room = idx;
    game_mode = 2;

    room_w = RETRO_ROOM_W[idx];
    room_h = RETRO_ROOM_H[idx];
    total = (u16)room_w * (u16)room_h;
    if (total == 0 || total > RETRO_ROOM_TILES_MAX) {{ room_w = 20; room_h = 18; total = 360; }}
    rle_unpack(RETRO_ROOM_MAPS[idx], room_tiles, total);

    room_off_x = (room_w < 32) ? (u8)((32 - room_w) >> 1) : 0;
    room_off_y = (room_h < 24) ? (u8)(3 + ((24 - room_h) >> 1)) : 3;

    cam_x = 0;
    cam_y = 0;
    for (i = 0; i < MAX_ENTITIES; ++i) {{ entities[i].active = 0; entities[i].def = 255; }}
    spawns = RETRO_ROOM_SPAWNS[idx];
    sp_cnt = RETRO_ROOM_SPAWN_COUNTS[idx];
    for (i = 0; i < sp_cnt && i < MAX_ENTITIES; ++i) {{
        u8 d = spawns[i].actor_def;
        entities[i].active = 1;
        entities[i].def = d;
        entities[i].x = (s16)spawns[i].tx << 3;
        entities[i].y = (s16)spawns[i].ty << 3;
        entities[i].vx = 0;
        entities[i].vy = 0;
#if !RETRO_HAS_RPG
        entities[i].base_y = entities[i].y;
        if (IS_ENEMY(entities[i].def)) {{ entities[i].vx = 1; entities[i].vy = 1; }}
#endif
        entities[i].grounded = 0;
        if (RETRO_ACTOR_DEFS[d].behavior == BEHAV_PLATFORMER_PLAYER ||
            RETRO_ACTOR_DEFS[d].behavior == BEHAV_TOPDOWN_PLAYER) {{
            if (ov_x >= 0 && ov_y >= 0) {{
                entities[i].x = ov_x;
                entities[i].y = ov_y;
            }}
            spawn_x = entities[i].x;
            spawn_y = entities[i].y;
            center_camera(spawn_x, spawn_y, 1);
        }}
    }}
    clear_screen();
#if RETRO_HAS_RPG
    rpg_room_entered(ov_x, ov_y);
#endif
    draw_hud();
    draw_room();

    if (RETRO_ROOM_MUSIC[idx] >= 0) {{
        select_music(RETRO_ROOM_MUSIC[idx]);
    }} else if (RETRO_MUSIC_COUNT > 0) {{
        select_music(0);
    }}
}}

static void draw_actors(void) {{
    u8 i;
    retro_snes_oam_begin();
    for (i = 0; i < MAX_ENTITIES; ++i) {{
        const RetroActorDef *def;
        s16 sx, sy;
        if (!entities[i].active) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        sx = (s16)(entities[i].x + (((s16)room_off_x - (s16)cam_x) << 3));
        sy = (s16)(entities[i].y + (((s16)room_off_y - (s16)cam_y) << 3));
#if RETRO_HAS_RPG
        /* 16x16 characters stand on their 8x8 map tile, as on the other consoles. */
        if (def->is_16x16) {{ sx -= 4; sy -= 8; }}
        if (rpg_hidden(sy)) continue;
#endif
        draw_sprite_entry(sx, sy, (def->behavior == BEHAV_TOPDOWN_PLAYER || def->behavior == BEHAV_PLATFORMER_PLAYER)
            ? walk_tile(entities[i].def, (prev_pad & (RETRO_BTN_UP | RETRO_BTN_DOWN | RETRO_BTN_LEFT | RETRO_BTN_RIGHT)) != 0) : def->sprite_tile, 0, def->is_16x16);
    }}
#if RPG_FACES
    rpg_draw_face();
#endif
    retro_snes_oam_end();
}}

#if RETRO_HAS_RPG
#if RPG_FACES
/* A party member at twice the size, as 16 sprites. */
static void draw_face(s16 x, s16 y, u8 who) {{
    u8 i;
    for (i = 0; i < 16; ++i) {{
        retro_snes_oam_sprite(x + ((s16)(i & 3) << 3), y + ((s16)(i >> 2) << 3), 256 + ((u16)who << 4) + i,
            RETRO_FACE_PAL[((u16)who << 2) + ((i >> 2) & 2) + ((i >> 1) & 1)]);
    }}
}}
#define RPG_FACE(x, y, who) draw_face(x, y, who)
#endif
#define RPG_DARK 31
#define RPG_HUD_BOX
#define RPG_BOX_TOP 3
#define RPG_INK(on) retro_snes_ink = (on) ? 0x1C00 : 0
#define RPG_PRINT_TALL(c, r, s) retro_snes_print_tall(c, r, s)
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
#define RPG_PRINT(c, r, s) retro_snes_print(c, r, s)
#define RPG_TILE(c, r, t) retro_snes_set_tile(c, r, RETRO_TILE_CELL[(t) & 127])
#define RPG_TILE_UNDER(x, y) room_tiles[(u16)((y) >> 3) * (u16)room_w + (u16)((x) >> 3)]
#define RPG_CLEAR() clear_screen()
#if RPG_PIC_N
#define RPG_PICTURE(n, row) pic_show(n, row)
#define RPG_PICTURE_STEP() pic_step()
#endif
#define RPG_OAM_BEGIN() retro_snes_oam_begin()
#define RPG_SPRITE(x, y, t, big, pal) draw_sprite_entry(x, y, t, 0, big)
#define RPG_OAM_END() retro_snes_oam_end()
#define RPG_BEEP() retro_snes_beep()
#define RPG_STORE(at, src, n) consoleCopySramWithOffset((u8 *)(src), n, at)
#define RPG_FETCH(at, dst, n) consoleLoadSramWithOffset(dst, n, at)
#define RPG_MUSIC(m) select_music(m)
#define RPG_LOAD_ROOM(r, x, y) load_room(r, x, y)
#define RPG_REDRAW_ROOM() do {{ clear_screen(); draw_hud(); draw_room(); }} while (0)
#define RPG_DRAW_ACTORS() draw_actors()
#define RPG_PLAYER_SY(y) ((s16)((y) + (((s16)room_off_y - (s16)cam_y) << 3)))
#define RPG_WIN() load_end_screen(3)
#define RPG_LOSE() load_end_screen(2)
#define RPG_TITLE() do {{ game_mode = 0; draw_title_screen(); }} while (0)
#endif
{rpg_core}
static void step_gameplay(u16 pad, u16 pressed) {{
    u8 i;
#if RETRO_HAS_RPG
    u8 hero = 255;
    if (rpg_frame(pressed)) return;
#endif
    if (invuln > 0) --invuln;
    for (i = 0; i < MAX_ENTITIES; ++i) {{
        const RetroActorDef *def;
        if (!entities[i].active) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        if (def->behavior == BEHAV_PLATFORMER_PLAYER) {{
            step_platformer(&entities[i], def, (pad & RETRO_BTN_LEFT) ? 1 : 0, (pad & RETRO_BTN_RIGHT) ? 1 : 0, (pressed & RETRO_BTN_A) ? 1 : 0);
            if (center_camera(entities[i].x, entities[i].y, 0)) draw_room();
        }} else if (def->behavior == BEHAV_TOPDOWN_PLAYER) {{
            step_topdown(&entities[i], def, (pad & RETRO_BTN_LEFT) != 0, (pad & RETRO_BTN_RIGHT) != 0, (pad & RETRO_BTN_UP) != 0, (pad & RETRO_BTN_DOWN) != 0);
#if RETRO_HAS_RPG
            hero = i;
#endif
            if (center_camera(entities[i].x, entities[i].y, 0)) draw_room();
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
        if (next < RETRO_ROOM_COUNT) load_room(next, -1, -1);
        else load_end_screen(3);
        return;
    }}
#if RETRO_HAS_RPG
    if (hero != 255 && rpg_explore(hero, pad, pressed)) return;
#endif
    if (score != hud_score || player_hp != hud_hp) draw_hud();
    draw_actors();
}}

int main(void) {{
    retro_snes_init();
    retro_snes_audio_init(
        RETRO_SNES_BRR_0, (u16)sizeof(RETRO_SNES_BRR_0),
        RETRO_SNES_BRR_1, (u16)sizeof(RETRO_SNES_BRR_1),
        RETRO_SNES_BRR_2, (u16)sizeof(RETRO_SNES_BRR_2),
        RETRO_SNES_BRR_3, (u16)sizeof(RETRO_SNES_BRR_3)
    );
    dmaCopyCGram((u8 *)RETRO_SNES_BG_PAL, 0, 32);
    dmaCopyCGram((u8 *)RETRO_SNES_ROOM_PAL, 16, 192);
    dmaCopyVram((u8 *)RETRO_SNES_BG_TILES, 0x2000, sizeof(RETRO_SNES_BG_TILES));
#if RETRO_HAS_RPG
    dmaCopyCGram((u8 *)RETRO_SNES_INK_PAL, 112, 14);
    dmaCopyVram((u8 *)RETRO_SNES_UI_TILES, 0x3C00, sizeof(RETRO_SNES_UI_TILES));
    dmaCopyVram((u8 *)RETRO_SNES_TALL_TILES, 0x4800, sizeof(RETRO_SNES_TALL_TILES));
#endif
    oamInitGfxSet(
        (u8 *)RETRO_SNES_SPR_TILES,
        sizeof(RETRO_SNES_SPR_TILES),
        (u8 *)RETRO_SNES_SPR_PAL,
        256,
        0,
        0x4000,
        OBJ_SIZE8_L16
    );
#if RPG_FACES
    dmaCopyVram((u8 *)RETRO_SNES_FACE_TILES, 0x5000, sizeof(RETRO_SNES_FACE_TILES));
#endif
#if RETRO_HAS_RPG
    fade_init();
#endif

#if RETRO_HAS_RPG
    rpg_new_game();
#endif
    if (game_mode == 0) {{
        draw_title_screen();
    }} else {{
        load_room(0, -1, -1);
    }}
    dmaCopyVram((u8 *)retro_snes_bg_map, 0x0000, 2048);
    retro_snes_bg_dirty = 0;
    setScreenOn();

    while (1) {{
        u16 pad = retro_snes_read_pad1();
        u16 pressed = (u16)(pad & (u16)(~prev_pad));
        prev_pad = pad;

        retro_snes_music_tick();

        if (game_mode == 0) {{
#if RETRO_HAS_RPG
            if (pressed & (RETRO_BTN_UP | RETRO_BTN_DOWN)) {{
                title_cursor ^= 1;
                draw_title_cursor();
                retro_snes_beep();
            }}
            if (title_cursor == 1 && (pressed & (RETRO_BTN_START | RETRO_BTN_A))) {{
                retro_snes_beep();
                if (rpg_resume()) game_mode = 2;
            }} else
#endif
            if (pressed & (RETRO_BTN_START | RETRO_BTN_A)) {{
                retro_snes_beep();
                score = 0;
                player_hp = player_start_hp();
#if RETRO_HAS_RPG
                game_mode = 2;
                rpg_begin(RETRO_MENU_TARGET_ROOM);
#else
                load_room(0, -1, -1);
#endif
            }}
        }} else if (game_mode == 1) {{
#if RETRO_RPG_OPENING_COUNT > 0
            if (pressed & (RETRO_BTN_A | RETRO_BTN_START)) {{
                retro_snes_beep();
                cutscene_idx++;
                if (cutscene_idx >= RETRO_RPG_OPENING_COUNT) {{
                    load_room(RETRO_RPG_OPENING_NEXT_ROOM, -1, -1);
                }} else {{
                    draw_cutscene_frame();
                }}
            }}
#else
            load_room(0, -1, -1);
#endif
        }} else if (game_mode >= 3) {{
            if (pressed & (RETRO_BTN_START | RETRO_BTN_A)) {{
#if RETRO_HAS_RPG
                if (!(game_mode == 3 && rpg_continue()))
#endif
                {{ game_mode = 0; draw_title_screen(); }}
            }}
        }} else {{
            step_gameplay(pad, pressed);
        }}
        retro_snes_flush_vblank();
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
    fs::write(&main_path, main_c).context("writing SNES main.c")?;
    // LoROM with 2 KB of battery RAM, for RPG saves.
    let cart = if ir.rpg.is_some() { "CARTRIDGETYPE := 02\nSRAMSIZE := 01\n" } else { "" };
    // 256 KB, or the next size up when the pictures need it.
    let size = match picture_banks {
        0..=3 => "",
        4..=11 => "ROMSIZE := 09\nROMBANKS := 16\n",
        _ => "ROMSIZE := 0A\nROMBANKS := 32\n",
    };
    fs::write(
        dir.join("Makefile"),
        format!("{cart}{size}ifeq ($(strip $(PVSNESLIB_HOME)),)\n$(error Please set PVSNESLIB_HOME)\nendif\n\
         ROMNAME := retro_game\n\
         CFILES := main.c\n\
         include $(PVSNESLIB_HOME)/devkitsnes/snes_rules\n\
         ifdef VECTRUNE_LIBDIRSOBJSW\n\
         LIBDIRSOBJSW := $(VECTRUNE_LIBDIRSOBJSW)\n\
         endif\n\
         all: $(ROMNAME).sfc\n"),
    )
    .context("writing SNES Makefile")?;

    Ok(main_path)
}

/// Build a SNES `.sfc` ROM using PVSnesLib (`$PVSNESLIB_HOME/devkitsnes/snes_rules`).
pub fn build_snes_rom(
    doc: &RuneDocument,
    toolchain: &DetectedToolchain,
    output: &Path,
    emit_c_dir: Option<&Path>,
) -> Result<()> {
    let temp_dir;
    let work_dir: &Path = match emit_c_dir {
        Some(d) => d,
        None => {
            temp_dir = tempfile::tempdir().context("creating temporary SNES build directory")?;
            temp_dir.path()
        }
    };

    emit_snes_c_project(doc, work_dir)?;
    let home = toolchain
        .sdk_root
        .as_ref()
        .context("PVSNESLIB_HOME directory is required to build SNES ROMs")?;

    let make_bin = crate::apps::retro::toolchain::find_make(Some(home));
    let raw_home = home.to_string_lossy().replace('\\', "/");
    // PVSnesLib's snes_rules runs under MSYS/Git bash, which expects `/c/...` instead of `C:/...`.
    let home_env = if cfg!(windows) && raw_home.len() >= 2 && raw_home.as_bytes()[1] == b':' {
        let drive = (raw_home.as_bytes()[0] as char).to_ascii_lowercase();
        format!("/{drive}{}", &raw_home[2..])
    } else {
        raw_home
    };
    let mut cmd = Command::new(&make_bin);
    let lib_objs_win = home
        .join("pvsneslib")
        .join("lib")
        .join("LoROM_SlowROM")
        .to_string_lossy()
        .replace('\\', "/");
    cmd.current_dir(work_dir)
        .env("PVSNESLIB_HOME", &home_env)
        .env("VECTRUNE_LIBDIRSOBJSW", &lib_objs_win);
    #[cfg(windows)]
    {
        let mut extra = Vec::new();
        for cand in [
            r"C:\Program Files\Git\usr\bin",
            r"C:\Program Files (x86)\Git\usr\bin",
            r"C:\msys64\usr\bin",
        ] {
            if Path::new(cand).is_dir() {
                extra.push(cand.to_string());
            }
        }
        if !extra.is_empty() {
            let cur = std::env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{};{}", extra.join(";"), cur));
        }
    }
    let status = cmd
        .status()
        .with_context(|| format!("invoking {} with PVSnesLib", make_bin.display()))?;
    if !status.success() {
        bail!("PVSnesLib build failed with exit status {:?}", status.code());
    }

    let built_rom = work_dir.join("retro_game.sfc");
    ensure!(
        built_rom.is_file(),
        "PVSnesLib finished without producing {}",
        built_rom.display()
    );
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::copy(&built_rom, output)
        .with_context(|| format!("copying {} to {}", built_rom.display(), output.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snes_15bit_bgr555_color_encoding() {
        assert_eq!(rgb_to_snes_color(0x000000), 0x0000);
        assert_eq!(rgb_to_snes_color(0xFFFFFF), 0x7FFF);
        assert_eq!(rgb_to_snes_color(0xFF0000), 0x001F); // Red
        assert_eq!(rgb_to_snes_color(0x00FF00), 0x03E0); // Green
        assert_eq!(rgb_to_snes_color(0x0000FF), 0x7C00); // Blue
    }

    #[test]
    fn snes_4bpp_planar_tile_encoding() {
        let mut pixels = [0u8; 64];
        pixels[0] = 0b1011;
        let tile = encode_snes_tile_4bpp(&pixels);
        assert_eq!(tile[0], 0x80);
        assert_eq!(tile[1], 0x80);
        assert_eq!(tile[16], 0x00);
        assert_eq!(tile[17], 0x80);
    }
}
