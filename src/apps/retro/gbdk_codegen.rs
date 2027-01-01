//! Tier 2 (`GBDK-2020`) tile encoders, HAL, and ROM build driver:
//! - Game Boy (`gb` -> `.gb`, `lcc -msm83:gb`)
//! - Game Boy Color (`gbc` -> `.gbc`, `lcc -msm83:gb -Wm-yc`)
//! - Sega Master System (`sms` -> `.sms`, `lcc -mz80:sms`)
//! - Sega Game Gear (`gg` -> `.gg`, `lcc -mz80:gg`)

use crate::apps::retro::chipset::Chipset;
use crate::apps::retro::nes_assets::{
    compile_nes_game, NesRuleAction, BEHAV_PLATFORMER_PLAYER, BEHAV_TOPDOWN_PLAYER, COLL_HAZARD,
    COLL_SOLID,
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

    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    fs::write(dir.join("retro_hal_gb.c"), RETRO_HAL_GB_C).context("writing retro_hal_gb.c")?;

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

    // GBDK-2020's `set_bkg_data` and `set_sprite_data` take 16-byte 2bpp tiles on all four targets
    // (GB, GBC, SMS, and GG — on SMS/GG, GBDK expands 2bpp -> 4bpp via `_current_2bpp_palette`).
    let mut bg_tiles = Vec::with_capacity(bg_tile_count * 16);
    let mut spr_tiles = Vec::with_capacity(spr_tile_count * 16);
    for t in 0..bg_tile_count {
        bg_tiles.extend_from_slice(&nes_2bpp_to_gb_2bpp(&ir.chr_rom[t * 16..(t + 1) * 16]));
    }
    for t in 0..spr_tile_count {
        let off = 4096 + t * 16;
        spr_tiles.extend_from_slice(&nes_2bpp_to_gb_2bpp(&ir.chr_rom[off..off + 16]));
    }

    let cgb_pal: [u16; 4] = [
        rgb_to_snes_color(0x0F0F1B),
        rgb_to_snes_color(0x38B764),
        rgb_to_snes_color(0xFFCD75),
        rgb_to_snes_color(0xF4F4F4),
    ];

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
    // Put BG & Sprite tile data in ROM Bank 2 (`tiles_data.c`) on all GBDK targets so Bank 0+1
    // stays well below 0x7FF0 (SMS TMR SEGA header) and large RPGs fit cleanly.
    // On GB/GBC, we also place large room maps & music tables in ROM Bank 1 (`data_bank1.c`,
    // mapped by default at 0x4000..0x7FFF) so `main.c` + GBDK `_HOME` stay strictly in Bank 0
    // (< 0x4000), making `SWITCH_ROM(2)` inside `retro_load_bank2_tiles()` 100% safe!
    let is_sega = matches!(chipset, Chipset::Sms | Chipset::Gg);
    let mut bank1_c = String::with_capacity(32 * 1024);
    bank1_c.push_str("#pragma bank 1\n#define RETRO_DATA_BANK1_DEFS_ONLY\n#include <stdint.h>\n#include <gbdk/platform.h>\n#include \"game_data.h\"\n\n");
    let _ = writeln!(hdr, "#define RETRO_GB_BG_COUNT {bg_tile_count}");
    let _ = writeln!(hdr, "#define RETRO_GB_SPR_COUNT {spr_tile_count}");
    let mut tiles_c = String::with_capacity(32 * 1024);
    tiles_c.push_str("#pragma bank 2\n#include <stdint.h>\n\n");
    let _ = write!(tiles_c, "const uint8_t RETRO_GB_BG_TILES[{}] = {{", bg_tiles.len());
    write_u8_array(&mut tiles_c, &bg_tiles);
    tiles_c.push_str("};\n\n");
    let _ = write!(tiles_c, "const uint8_t RETRO_GB_SPR_TILES[{}] = {{", spr_tiles.len());
    write_u8_array(&mut tiles_c, &spr_tiles);
    tiles_c.push_str("};\n");
    fs::write(dir.join("tiles_data.c"), tiles_c).context("writing GBDK tiles_data.c")?;
    hdr.push_str("extern const uint8_t RETRO_GB_BG_TILES[];\n");
    hdr.push_str("extern const uint8_t RETRO_GB_SPR_TILES[];\n");
    if !is_sega {
        let loader_c = format!(
            "#include <stdint.h>\n#include <gbdk/platform.h>\n\
             extern const uint8_t RETRO_GB_BG_TILES[];\n\
             extern const uint8_t RETRO_GB_SPR_TILES[];\n\
             void retro_load_bank2_tiles(void) NONBANKED {{\n\
                 uint8_t saved = CURRENT_BANK;\n\
                 SWITCH_ROM(2);\n\
                 set_bkg_data(0, {bg_tile_count}, RETRO_GB_BG_TILES);\n\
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
        if is_sega {
            let _ = write!(hdr, "static const uint8_t RETRO_ROOM_{ridx}_MAP[] = {{");
            write_u8_array(&mut hdr, &rle);
            hdr.push_str("};\n");
        } else {
            let _ = write!(bank1_c, "const uint8_t RETRO_ROOM_{ridx}_MAP[] = {{");
            write_u8_array(&mut bank1_c, &rle);
            bank1_c.push_str("};\n");
            let _ = writeln!(hdr, "extern const uint8_t RETRO_ROOM_{ridx}_MAP[];");
        }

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
    hdr.push_str("static const int8_t RETRO_ROOM_MUSIC[RETRO_ROOM_COUNT] = {");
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
    let _ = writeln!(hdr, "#define RETRO_VICTORY_MUSIC {victory_music}");
    let _ = writeln!(hdr, "#define RETRO_BATTLE_MUSIC {battle_music}");
    let _ = writeln!(hdr, "#define RETRO_MENU_CRT_INTRO {has_crt_intro}");
    let _ = writeln!(hdr, "#define RETRO_MENU_HAS_VOICE {has_voice}");
    let _ = writeln!(hdr, "#define RETRO_MENU_ITEM_COUNT {item_count}");
    let _ = writeln!(hdr, "#define RETRO_MENU_ITEM_0 \"{item0}\"");
    let _ = writeln!(hdr, "#define RETRO_MENU_ITEM_1 \"{item1}\"");
    hdr.push_str("#endif /* !RETRO_DATA_BANK1_DEFS_ONLY */\n\n");

    let mut rpg_buf = String::new();
    crate::apps::retro::rpg::emit_rpg_c_tables(&mut rpg_buf, &ir);
    if is_sega {
        hdr.push_str(&rpg_buf);
    } else {
        // On GB/GBC, put the RPG dialog strings & structs in Bank 1 (`data_bank1.c`) so Bank 0
        // (`main.c` + GBDK `_HOME`) stays well under 16 KB (0x4000)!
        let mut rpg_hdr = String::new();
        let mut rpg_b1 = String::new();
        let mut in_array = false;
        for line in rpg_buf.lines() {
            if !in_array && line.starts_with("static const ") && line.contains('=') {
                let decl_part = line.split('=').next().unwrap().trim();
                let pub_decl = decl_part.replacen("static const ", "const ", 1);
                let _ = writeln!(rpg_hdr, "extern {pub_decl};");
                let _ = writeln!(rpg_b1, "{}", line.replacen("static const ", "const ", 1));
                if !line.trim_end().ends_with(';') {
                    in_array = true;
                }
            } else if in_array {
                let _ = writeln!(rpg_b1, "{line}");
                if line.trim_end().ends_with("};") {
                    in_array = false;
                }
            } else {
                let _ = writeln!(rpg_hdr, "{line}");
            }
        }
        hdr.push_str(&rpg_hdr);
        bank1_c.push_str(&rpg_b1);
        fs::write(dir.join("data_bank1.c"), bank1_c).context("writing GBDK data_bank1.c")?;
    }

    hdr.push_str("#endif /* VECTRUNE_GBDK_GAME_DATA_H */\n");
    fs::write(dir.join("game_data.h"), hdr).context("writing GBDK game_data.h")?;

    let mut rules_actor_c = String::new();
    let mut rules_hazard_c = String::new();
    for rule in &ir.rules {
        let mut body = String::new();
        for act in &rule.actions {
            match act {
                NesRuleAction::AddScore(n) => {
                    let _ = writeln!(body, "                score += {n};");
                }
                NesRuleAction::DamagePlayer(n) => {
                    let _ = writeln!(
                        body,
                        "                if (invuln == 0) {{ player_hp = (player_hp > {n}) ? (uint8_t)(player_hp - {n}) : 0; invuln = 45; }}"
                    );
                }
                NesRuleAction::HealPlayer(n) => {
                    let _ = writeln!(
                        body,
                        "                if (player_hp < 9) {{ player_hp = (uint8_t)(player_hp + {n}); }}"
                    );
                }
                NesRuleAction::PlaySfx(_) => {
                    body.push_str("                retro_gb_beep();\n");
                }
                NesRuleAction::DestroyOther => {
                    body.push_str("                entities[j].active = 0;\n");
                }
                NesRuleAction::BouncePlayer => {
                    body.push_str("                entities[i].vy = -5;\n");
                }
                NesRuleAction::Respawn => {
                    body.push_str("                entities[i].x = spawn_x; entities[i].y = spawn_y; entities[i].vy = 0;\n");
                }
                NesRuleAction::GotoRoom(rid) => {
                    let _ = writeln!(body, "                load_room({rid}); return;");
                }
                NesRuleAction::NextLevel => {}
            }
        }
        if rule.target_is_hazard {
            let _ = writeln!(
                rules_hazard_c,
                "            if (entities[i].def == {}) {{\n{}            }}",
                rule.subject_actor, body
            );
        } else {
            let _ = writeln!(
                rules_actor_c,
                "            if (entities[i].def == {} && entities[j].def == {}) {{\n{}            }}",
                rule.subject_actor, rule.target_id, body
            );
        }
    }

    let target_cfg = project.targets.get(&chipset);
    let gbc_double_speed = chipset == Chipset::Gbc
        && target_cfg.and_then(|c| c.get("double_speed")) == Some("true");
    let gbc_speed_stmt = if gbc_double_speed {
        "        cpu_fast();\n"
    } else {
        ""
    };

    // Declarative @Target settings: font / font_size, music_volume, music_duty, dialog_rows
    let font_setting = target_cfg
        .and_then(|c| c.get("font").or_else(|| c.get("font_size")))
        .unwrap_or("normal")
        .to_ascii_lowercase();
    let small_font: u8 = if matches!(font_setting.as_str(), "small" | "compact" | "4x6" | "4") {
        1
    } else {
        0
    };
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
    let dialog_rows: u8 = target_cfg
        .and_then(|c| c.get("dialog_rows"))
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(4)
        .clamp(2, 6);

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
    let main_c = format!(
        r#"/* Auto-generated by Vectrune Retro — GBDK-2020 ({display}) */
#include <stdint.h>
#define RETRO_GB_SMALL_FONT {small_font}
#define RETRO_GB_MUSIC_VOL  {music_vol}u
#define RETRO_GB_MUSIC_DUTY 0x{music_duty:02X}u
#define RETRO_GB_DIALOG_ROWS {dialog_rows}
#define RETRO_GB_SWAP_AB {swap_ab}
/* 0 drops the platformer physics, which a full RPG has no room for in the 16 KB Bank 0. */
#define RETRO_HAS_PLATFORMER {has_platformer}
#define RETRO_GB_MENU_BTN {menu_btn_expr}
#define RETRO_GB_PAUSE_BTN {pause_btn_expr}
#include "retro_hal_gb.c"
#include "game_data.h"

#define MAX_ENTITIES 20
#define COLL_SOLID   0x{coll_solid:02X}
#define COLL_HAZARD  0x{coll_hazard:02X}
#define BEHAV_PLATFORMER_PLAYER {behav_plat}
#define BEHAV_TOPDOWN_PLAYER    {behav_top}

typedef struct {{ uint8_t active; uint8_t def; uint16_t x; uint16_t y; int8_t vy; uint8_t grounded; }} Entity;
static uint8_t grav_tick = 0;
static Entity entities[MAX_ENTITIES];
static uint8_t entity_count = 0;
static uint8_t current_room = 0;
static uint8_t cur_map[2560];
static uint16_t row_offsets[64];
static uint8_t cur_w = 20, cur_h = 17, cam_x = 0, cam_y = 0, pad_x = 0, pad_y = 1;
/* 0=title, 1=play, 2=gameover, 3=victory, 4=battle, 5=dialog, 6=menu, 7=cutscene */
static uint8_t screen_mode = RETRO_START_IS_MENU ? 0 : 1;
static uint8_t title_phase = 0, title_timer = 0, title_cursor = 0, voice_timer = 0;
static volatile uint8_t paused = 0;
static uint8_t player_hp = 3, invuln = 0, prev_pad = 0, frame_count = 0;
static uint16_t spawn_x = 16, spawn_y = 64, score = 0;
static volatile uint8_t music_lock = 0;
static int8_t current_track = -1;
static uint8_t lead_idx = 0, lead_left = 1, lead_done = 0;
static uint8_t bass_idx = 0, bass_left = 1, bass_done = 0;

static void select_music(int8_t track_id) {{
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

static void step_music(void) {{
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

#if RETRO_HAS_RPG
static uint16_t rpg_p_hp[4], rpg_p_mhp[4];
static uint8_t  rpg_p_mp[4], rpg_p_mmp[4], rpg_p_job[4], rpg_p_atb[4], rpg_p_def[4];
static uint8_t  rpg_lv = 1, rpg_warp_cd = 0, rpg_cur_job = 0, rpg_party_mask = 1, rpg_cs_idx = 0;
static uint16_t rpg_xp = 0, rpg_gold = 30, rpg_steps = 0, rpg_jobs_mask = 1;
static uint32_t rpg_flags = 0;
static uint8_t  rpg_dlg_idx = 0, rpg_dlg_page = 0, rpg_dlg_join = 0;
static int16_t  rpg_battle_enemy = -1;
static uint16_t rpg_enemy_hp = 20, rpg_enemy_max_hp = 20;
static uint8_t  rpg_en_atb = 0, rpg_battle_over = 0, rpg_b_cmd = 0, rpg_hit_flash = 0;
static int8_t   rpg_active_p = -1;
static char     rpg_bmsg[20] = "FOE APPROACHES!    ";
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
}}

static void draw_actor_sprite(uint8_t x, uint8_t y, uint8_t tile, uint8_t pal, uint8_t is16) {{
    if (is16) {{
        uint8_t dx = (x >= 4) ? (uint8_t)(x - 4) : 0;
        uint8_t dy = (y >= 8) ? (uint8_t)(y - 8) : 0;
        retro_gb_oam_sprite(dx, dy, tile, pal);
        retro_gb_oam_sprite((uint8_t)(dx + 8), dy, (uint8_t)(tile + 1), pal);
        retro_gb_oam_sprite(dx, (uint8_t)(dy + 8), (uint8_t)(tile + 2), pal);
        retro_gb_oam_sprite((uint8_t)(dx + 8), (uint8_t)(dy + 8), (uint8_t)(tile + 3), pal);
    }} else {{
        retro_gb_oam_sprite(x, y, tile, pal);
    }}
}}

static void draw_wrapped(uint8_t col, uint8_t start_row, uint8_t max_rows, const char *src) {{
    uint8_t p = 0, row;
#if RETRO_GB_SMALL_FONT
    uint8_t max_chars = (uint8_t)((20 - col - 1) << 1);
    char lb[39];
    if (max_chars > 38) max_chars = 38;
    for (row = start_row; row < (uint8_t)(start_row + max_rows) && src[p] != '\0'; ++row) {{
        uint8_t n = 0, sp = 0, k;
        while (src[p] == ' ') ++p;
        while (src[p + n] != '\0' && n < max_chars) {{
            if (src[p + n] == ' ') sp = n;
            ++n;
        }}
        if (src[p + n] != '\0' && sp > 8) n = sp;
        for (k = 0; k < n; ++k) lb[k] = src[p + k];
        lb[n] = '\0';
        p = (uint8_t)(p + n);
        retro_gb_print_small(col, row, lb);
    }}
#else
    uint8_t max_chars = (uint8_t)(RETRO_SCR_W - col - 1);
    char lb[32];
    if (max_chars > 30) max_chars = 30;
    for (row = start_row; row < (uint8_t)(start_row + max_rows) && src[p] != '\0'; ++row) {{
        uint8_t n = 0, sp = 0, k;
        while (src[p] == ' ') ++p;
        while (src[p + n] != '\0' && n < max_chars) {{
            if (src[p + n] == ' ') sp = n;
            ++n;
        }}
        if (src[p + n] != '\0' && sp > 5) n = sp;
        for (k = 0; k < n; ++k) lb[k] = src[p + k];
        lb[n] = '\0';
        p = (uint8_t)(p + n);
        retro_gb_print_text(col, row, lb);
    }}
#endif
}}

static uint8_t tile_flags_at(uint16_t px, uint16_t py) {{
    uint8_t tx = (uint8_t)(px >> 3), ty = (uint8_t)(py >> 3);
    uint8_t t;
    if (tx >= cur_w || ty >= cur_h || ty >= 64) return COLL_SOLID;
    t = cur_map[row_offsets[ty] + tx];
    return (t < 128) ? RETRO_TILE_FLAGS[t] : 0;
}}

static void draw_viewport(void) {{
    uint8_t sy, sx;
    if (pad_x == 0 && pad_y == 1 && (uint8_t)(cam_x + RETRO_SCR_W) <= cur_w && (uint8_t)(cam_y + RETRO_VIEW_H) <= cur_h) {{
        /* Fast path for scrolling rooms: zero multiplies and zero row buffer copies */
        uint16_t off = row_offsets[cam_y] + cam_x;
        for (sy = 1; sy < RETRO_SCR_H; ++sy) {{
            set_bkg_tiles(0, sy, RETRO_SCR_W, 1, &cur_map[off]);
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
            set_bkg_tiles(0, sy, RETRO_SCR_W, 1, row_buf);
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
    while (*rle != 0 && idx < total) {{
        uint8_t cnt = *rle++;
        uint8_t t = *rle++;
        while (cnt-- && idx < total) cur_map[idx++] = t;
    }}
    while (idx < total) cur_map[idx++] = 0;
}}

static void draw_hud(void) {{
    char buf[21];
    uint8_t hx = (uint8_t)((RETRO_SCR_W - 20u) >> 1);
    draw_hline(0, 0x20);
#if RETRO_HAS_RPG
    if (paused) {{
        print_centered(0, "PAUSED [SEL]PLAY");
    }} else {{
        buf[0]='H'; buf[1]='P'; buf[2]=':'; fmt3(&buf[3], rpg_p_hp[0]);
        buf[6]=' '; buf[7]='L'; buf[8]='V'; buf[9]=':'; fmt2(&buf[10], rpg_lv);
        buf[12]=' '; buf[13]='G'; buf[14]=':'; fmt4(&buf[15], rpg_gold);
        buf[19]=' '; buf[20]='\0';
        retro_gb_print_text(hx, 0, buf);
    }}
#else
    buf[0]='H'; buf[1]='P'; buf[2]=':'; buf[3]=(char)('0'+(player_hp%10));
    buf[4]=' '; buf[5]='S'; buf[6]='C'; buf[7]=':'; fmt4(&buf[8], score);
    buf[12]='\0';
    retro_gb_print_text((uint8_t)(hx + 1), 0, buf);
#endif
}}

static void load_room(uint8_t room_id);

static void draw_title_stage(uint8_t st) {{
    uint8_t cx = (uint8_t)(RETRO_SCR_W << 2);
    uint8_t uy = (uint8_t)((RETRO_SCR_H - 18u) >> 1);
    uint8_t ux = (uint8_t)((RETRO_SCR_W - 20u) >> 1);
    retro_gb_clear_screen();
    retro_gb_oam_begin();
    if (st == 0) {{
        draw_hline((uint8_t)(uy + 8), '=');
    }} else if (st == 1) {{
        draw_hline((uint8_t)(uy + 5), '=');
        draw_hline((uint8_t)(uy + 12), '=');
    }} else {{
        draw_hline((uint8_t)(uy + 1), '=');
        draw_hline((uint8_t)(uy + 16), '=');
        print_centered((uint8_t)(uy + 3), RETRO_MENU_TITLE);
        draw_actor_sprite((uint8_t)(cx - 16), (uint8_t)((uy + 7) << 3), RETRO_ACTOR_DEFS[0].sprite_tile, RETRO_ACTOR_DEFS[0].pal_slot, RETRO_ACTOR_DEFS[0].is_16x16);
        if (RETRO_ACTOR_DEF_COUNT > 1) {{
            draw_actor_sprite((uint8_t)(cx + 8), (uint8_t)((uy + 7) << 3), RETRO_ACTOR_DEFS[1].sprite_tile, RETRO_ACTOR_DEFS[1].pal_slot, RETRO_ACTOR_DEFS[1].is_16x16);
        }}
        if (st >= 3) {{
            print_centered((uint8_t)(uy + 10), RETRO_MENU_SUBTITLE);
            if (RETRO_MENU_ITEM_COUNT >= 2) {{
                retro_gb_print_text((uint8_t)(ux + 5), (uint8_t)(uy + 12), (title_cursor == 0) ? ">" : " ");
                retro_gb_print_text((uint8_t)(ux + 7), (uint8_t)(uy + 12), RETRO_MENU_ITEM_0);
                retro_gb_print_text((uint8_t)(ux + 5), (uint8_t)(uy + 13), (title_cursor == 1) ? ">" : " ");
                retro_gb_print_text((uint8_t)(ux + 7), (uint8_t)(uy + 13), RETRO_MENU_ITEM_1);
            }} else {{
                print_centered((uint8_t)(uy + 12), "> PRESS START");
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
    title_cursor = 0;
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
    print_centered(6, title);
    print_centered(10, "PRESS START");
}}

#if RETRO_HAS_RPG
static void rpg_start_battle(int16_t eidx);

static void rpg_recalc_stats(void) {{
    uint8_t p;
    for (p = 0; p < RETRO_RPG_PARTY_COUNT && p < 4; ++p) {{
        uint8_t ji = rpg_p_job[p];
        const RetroRpgJob *j = &RETRO_RPG_JOBS[(ji < RETRO_RPG_JOB_COUNT) ? ji : 0];
        int16_t hp = (int16_t)RETRO_RPG_PARTY[p].hp + (int16_t)((rpg_lv - 1) * 8) + j->hp;
        int16_t mp = (int16_t)RETRO_RPG_PARTY[p].mp + (int16_t)((rpg_lv - 1) * 2) + j->mp;
        rpg_p_mhp[p] = (hp > 10) ? (uint16_t)hp : 10;
        rpg_p_mmp[p] = (mp > 2) ? (uint8_t)mp : 2;
        if (rpg_p_hp[p] > rpg_p_mhp[p]) rpg_p_hp[p] = rpg_p_mhp[p];
        if (rpg_p_mp[p] > rpg_p_mmp[p]) rpg_p_mp[p] = rpg_p_mmp[p];
    }}
}}

static void rpg_init_party(void) {{
    uint8_t i;
    rpg_lv = 1; rpg_xp = 0; rpg_gold = 30; rpg_steps = 0; rpg_warp_cd = 15; rpg_flags = 0;
    rpg_party_mask = 0;
    for (i = 0; i < RETRO_RPG_PARTY_COUNT && i < 4; ++i) {{
        if (RETRO_RPG_PARTY[i].recruited) rpg_party_mask |= (uint8_t)(1u << i);
        rpg_p_job[i] = RETRO_RPG_PARTY[i].job_idx;
        rpg_p_hp[i] = RETRO_RPG_PARTY[i].hp;
        rpg_p_mp[i] = RETRO_RPG_PARTY[i].mp;
        rpg_p_atb[i] = 0; rpg_p_def[i] = 0;
    }}
    if (rpg_party_mask == 0) rpg_party_mask = 1;
    rpg_jobs_mask = 1;
    rpg_cur_job = rpg_p_job[0];
    rpg_recalc_stats();
    for (i = 0; i < RETRO_RPG_PARTY_COUNT && i < 4; ++i) {{
        rpg_p_hp[i] = rpg_p_mhp[i]; rpg_p_mp[i] = rpg_p_mmp[i];
    }}
    player_hp = 9;
}}

static uint8_t rpg_actor_visible(uint8_t actor_def) {{
    uint8_t i;
    for (i = 0; i < RETRO_RPG_ACTOR_VIS_COUNT; ++i) {{
        if (RETRO_RPG_ACTOR_VIS[i].actor_def == actor_def) {{
            int8_t hf = RETRO_RPG_ACTOR_VIS[i].hide_flag;
            int8_t rf = RETRO_RPG_ACTOR_VIS[i].req_flag;
            if (hf >= 0 && (rpg_flags & (1UL << (uint8_t)hf))) return 0;
            if (rf >= 0 && !(rpg_flags & (1UL << (uint8_t)rf))) return 0;
        }}
    }}
    return 1;
}}

static void rpg_restore_room_view(void) {{
    uint8_t i;
    screen_mode = 1;
    select_music(RETRO_ROOM_MUSIC[current_room]);
    for (i = 0; i < entity_count; ++i) entities[i].active = rpg_actor_visible(entities[i].def);
    draw_viewport();
    draw_hud();
}}

static void rpg_draw_cutscene(void) {{
    char hdr[12];
    const RetroRpgScenePanel *p = &RETRO_RPG_OPENING[rpg_cs_idx];
    uint8_t cx = (uint8_t)(RETRO_SCR_W << 2);
    uint8_t mid_row = (uint8_t)(RETRO_SCR_H - 9u);
    retro_gb_clear_screen();
    retro_gb_small_reset();
    hdr[0]='S'; hdr[1]='C'; hdr[2]='E'; hdr[3]='N'; hdr[4]='E'; hdr[5]=' ';
    hdr[6]=(char)('1'+rpg_cs_idx); hdr[7]='/'; hdr[8]=(char)('0'+RETRO_RPG_OPENING_COUNT); hdr[9]='\0';
    retro_gb_print_text(1, 0, hdr);
    retro_gb_print_text((uint8_t)(RETRO_SCR_W - 8u), 0, "[A]NEXT");
    draw_hline(1, '=');
    print_centered(3, p->banner);
    draw_hline(mid_row, '=');
    draw_wrapped(1, (uint8_t)(mid_row + 1u), 4, p->line1);
    if (p->line2[0] != '\0') draw_wrapped(1, (uint8_t)(mid_row + 5u), 3, p->line2);
    retro_gb_oam_begin();
    draw_actor_sprite((uint8_t)(cx - 4), (uint8_t)((mid_row - 3u) << 3), RETRO_ACTOR_DEFS[0].sprite_tile, RETRO_ACTOR_DEFS[0].pal_slot, RETRO_ACTOR_DEFS[0].is_16x16);
    retro_gb_oam_end();
}}

static void rpg_start_opening(void) {{
    if (RETRO_RPG_OPENING_COUNT == 0) {{ load_room(RETRO_MENU_TARGET_ROOM); return; }}
    rpg_cs_idx = 0;
    screen_mode = 7;
    rpg_draw_cutscene();
}}

static void rpg_draw_dialog_box(const char *src, uint8_t page, uint8_t total) {{
    uint8_t r;
    uint8_t top = (uint8_t)(RETRO_SCR_H - 3u - RETRO_GB_DIALOG_ROWS);
    char pb[9];
    retro_gb_small_reset();
    draw_hline(top, '=');
    for (r = (uint8_t)(top + 1u); r < (uint8_t)(RETRO_SCR_H - 1u); ++r) draw_hline(r, 0x20);
    draw_hline((uint8_t)(RETRO_SCR_H - 1u), '=');
    draw_wrapped(1, (uint8_t)(top + 1u), RETRO_GB_DIALOG_ROWS, src);
    pb[0]='['; pb[1]='A'; pb[2]=']'; pb[3]=' ';
    if (total > 1) {{ pb[4]=(char)('1'+(page%9)); pb[5]='/'; pb[6]=(char)('0'+(total%10)); pb[7]='\0'; }}
    else {{ pb[4]='O'; pb[5]='K'; pb[6]='\0'; }}
    retro_gb_print_text((uint8_t)(RETRO_SCR_W - 8u), (uint8_t)(RETRO_SCR_H - 2u), pb);
}}

static void rpg_open_dialog(uint8_t didx) {{
    const RetroRpgDialog *d = &RETRO_RPG_DIALOGS[didx];
    if (d->set_flag >= 0 && (rpg_flags & (1UL << (uint8_t)d->set_flag)) && d->alt_dialog >= 0) {{
        didx = (uint8_t)d->alt_dialog; d = &RETRO_RPG_DIALOGS[didx];
    }} else if (d->req_flag >= 0 && !(rpg_flags & (1UL << (uint8_t)d->req_flag)) && d->alt_dialog >= 0) {{
        didx = (uint8_t)d->alt_dialog; d = &RETRO_RPG_DIALOGS[didx];
    }}
    rpg_dlg_idx = didx; rpg_dlg_page = 0; rpg_dlg_join = 0; screen_mode = 5;
    retro_gb_sfx(0);
    rpg_draw_dialog_box(RETRO_RPG_DLG_LINES[d->line_start], 0, d->line_count);
}}

static void step_rpg_dialog(uint8_t pressed) {{
    const RetroRpgDialog *d = &RETRO_RPG_DIALOGS[rpg_dlg_idx];
    if (!(pressed & (J_A | J_B))) return;
    if (rpg_dlg_join) {{ rpg_dlg_join = 0; rpg_restore_room_view(); return; }}
    ++rpg_dlg_page;
    if (rpg_dlg_page < d->line_count) {{
        retro_gb_sfx(0);
        rpg_draw_dialog_box(RETRO_RPG_DLG_LINES[d->line_start + rpg_dlg_page], rpg_dlg_page, d->line_count);
        return;
    }}
    if (d->set_flag >= 0) rpg_flags |= (1UL << (uint8_t)d->set_flag);
    if (d->unlock_job >= 0 && d->unlock_job < 16) rpg_jobs_mask |= (uint16_t)(1u << (uint8_t)d->unlock_job);
    if (d->give_gold > 0) rpg_gold += d->give_gold;
    if (d->heal) {{
        uint8_t p;
        for (p = 0; p < RETRO_RPG_PARTY_COUNT && p < 4; ++p) {{ rpg_p_hp[p] = rpg_p_mhp[p]; rpg_p_mp[p] = rpg_p_mmp[p]; }}
        retro_gb_sfx(1);
    }}
    if (d->recruit >= 0 && d->recruit < RETRO_RPG_PARTY_COUNT &&
        !(rpg_party_mask & (uint8_t)(1u << (uint8_t)d->recruit))) {{
        char jb[20]; const char *nm = RETRO_RPG_PARTY[d->recruit].name; const char *sf = " JOINED!";
        uint8_t k = 0, m = 0;
        rpg_party_mask |= (uint8_t)(1u << (uint8_t)d->recruit);
        rpg_recalc_stats();
        while (nm[k] != '\0' && k < 10) {{ jb[k] = nm[k]; ++k; }}
        while (sf[m] != '\0' && k < 19) {{ jb[k++] = sf[m++]; }}
        jb[k] = '\0';
        retro_gb_sfx(1);
        rpg_dlg_join = 1;
        rpg_draw_dialog_box(jb, 0, 1);
        return;
    }}
    if (d->victory) load_end_screen(3, "VICTORY!");
    else if (d->battle_enemy >= 0) rpg_start_battle(d->battle_enemy);
    else if (d->goto_room >= 0) load_room((uint8_t)d->goto_room);
    else rpg_restore_room_view();
}}

static void rpg_draw_menu(void) {{
    uint8_t p, r = 3;
    uint8_t ux = (uint8_t)((RETRO_SCR_W - 20u) >> 1);
    char buf[20];
    retro_gb_clear_screen();
    retro_gb_oam_begin(); retro_gb_oam_end();
    buf[0]='L'; buf[1]='V'; buf[2]=':'; fmt2(&buf[3], rpg_lv);
    buf[5]=' '; buf[6]='G'; buf[7]=':'; fmt4(&buf[8], rpg_gold); buf[12]='\0';
    retro_gb_print_text((uint8_t)(ux + 1), 0, "PARTY");
    retro_gb_print_text((uint8_t)(ux + 7), 0, buf);
    draw_hline(1, '=');
    for (p = 0; p < RETRO_RPG_PARTY_COUNT && p < 4; ++p) {{
        if (!(rpg_party_mask & (uint8_t)(1u << p))) continue;
        retro_gb_print_text((uint8_t)(ux + 1), r, RETRO_RPG_PARTY[p].name);
        buf[0]='H'; buf[1]='P'; fmt3(&buf[2], rpg_p_hp[p]); buf[5]='/'; fmt3(&buf[6], rpg_p_mhp[p]); buf[9]='\0';
        retro_gb_print_text((uint8_t)(ux + 10), r, buf);
        r = (uint8_t)(r + 2);
    }}
    draw_hline(11, '-');
    retro_gb_print_text((uint8_t)(ux + 1), 13, "JOB:");
    retro_gb_print_text((uint8_t)(ux + 6), 13, RETRO_RPG_JOBS[rpg_cur_job].name);
#if defined(__TARGET_sms)
    print_centered((uint8_t)(RETRO_SCR_H - 2u), "[1]JOB [2]BACK");
#else
    print_centered((uint8_t)(RETRO_SCR_H - 2u), "[A]JOB [B/ST]BACK");
#endif
}}

static void rpg_set_bmsg(const char *s) {{
    uint8_t i = 0;
    while (s[i] != '\0' && i < 19) {{ rpg_bmsg[i] = s[i]; ++i; }}
    while (i < 19) rpg_bmsg[i++] = ' ';
    rpg_bmsg[19] = '\0';
}}

static void rpg_set_bmsg_val(const char *w, const char *v, uint16_t n) {{
    uint8_t i = 0, k = 0;
    while (w[k] != '\0' && i < 8) rpg_bmsg[i++] = w[k++];
    k = 0;
    while (v[k] != '\0' && i < 16) rpg_bmsg[i++] = v[k++];
    if (i <= 16) {{ fmt3(&rpg_bmsg[i], n); i = (uint8_t)(i + 3); }}
    while (i < 19) rpg_bmsg[i++] = ' ';
    rpg_bmsg[19] = '\0';
}}

static void rpg_update_battle_oam(void) {{
    uint8_t p, slot = 0;
    uint8_t ox = (uint8_t)((RETRO_SCR_W - 20u) << 2);
    uint8_t oy = (uint8_t)((RETRO_SCR_H - 18u) << 2);
    const RetroRpgEnemy *en = &RETRO_RPG_ENEMIES[rpg_battle_enemy];
    retro_gb_oam_begin();
    if (rpg_enemy_hp > 0 && !(rpg_hit_flash & 1)) {{
        uint8_t ex = (uint8_t)(ox + 28 + ((rpg_hit_flash & 2) ? 4 : 0));
        draw_actor_sprite(ex, (uint8_t)(oy + 40), en->sprite_tile, en->pal_slot, en->is_16x16);
    }}
    for (p = 0; p < RETRO_RPG_PARTY_COUNT && p < 4; ++p) {{
        if (!(rpg_party_mask & (uint8_t)(1u << p))) continue;
        if (rpg_p_hp[p] > 0) {{
            uint8_t px = (uint8_t)(ox + ((rpg_active_p == (int8_t)p) ? 116 : 132));
            uint8_t py = (uint8_t)(oy + 24 + slot * 14);
            draw_actor_sprite(px, py, RETRO_RPG_PARTY[p].sprite_tile, RETRO_RPG_PARTY[p].pal_slot, RETRO_RPG_PARTY[p].is_16x16);
        }}
        ++slot;
    }}
    retro_gb_oam_end();
}}

static void rpg_draw_battle(void) {{
    uint8_t p, slot = 0;
    uint8_t ux = (uint8_t)((RETRO_SCR_W - 20u) >> 1);
    uint8_t by = (uint8_t)(RETRO_SCR_H - 9u);
    char buf[16];
    const RetroRpgEnemy *en = &RETRO_RPG_ENEMIES[rpg_battle_enemy];
    retro_gb_clear_screen();
    retro_gb_print_text(ux, 0, en->name);
    buf[0]='H'; buf[1]='P'; fmt3(&buf[2], rpg_enemy_hp); buf[5]='\0';
    retro_gb_print_text((uint8_t)(ux + 14), 0, buf);
    draw_hline(by, '-');
    retro_gb_print_text(ux, (uint8_t)(by + 1), rpg_bmsg);
    draw_hline((uint8_t)(by + 2), '-');
    if (rpg_battle_over) {{
        retro_gb_print_text((uint8_t)(ux + 1), (uint8_t)(by + 5), "[A] NEXT");
    }} else if (rpg_active_p < 0) {{
        retro_gb_print_text((uint8_t)(ux + 1), (uint8_t)(by + 5), "ATB...");
    }} else {{
        uint8_t ji = rpg_p_job[(uint8_t)rpg_active_p], k = 0;
        const RetroRpgJob *jb = &RETRO_RPG_JOBS[(ji < RETRO_RPG_JOB_COUNT) ? ji : 0];
        while (jb->skill_name[k] != '\0' && k < 6) {{ buf[k] = jb->skill_name[k]; ++k; }}
        buf[k] = '\0';
        retro_gb_print_text(ux, (uint8_t)(by + 3), (rpg_b_cmd == 0) ? ">FIGHT" : " FIGHT");
        retro_gb_print_text(ux, (uint8_t)(by + 4), (rpg_b_cmd == 1) ? ">" : " ");
        retro_gb_print_text((uint8_t)(ux + 1), (uint8_t)(by + 4), buf);
        retro_gb_print_text(ux, (uint8_t)(by + 5), (rpg_b_cmd == 2) ? ">DEF" : " DEF");
        retro_gb_print_text(ux, (uint8_t)(by + 6), (rpg_b_cmd == 3) ? ">RUN" : " RUN");
    }}
    for (p = 0; p < RETRO_RPG_PARTY_COUNT && p < 4; ++p) {{
        const char *nm;
        if (!(rpg_party_mask & (uint8_t)(1u << p))) continue;
        nm = RETRO_RPG_PARTY[p].name;
        buf[0] = (rpg_active_p == (int8_t)p) ? '>' : ' ';
        buf[1] = nm[0]; buf[2] = nm[1] ? nm[1] : ' '; buf[3] = ' ';
        fmt3(&buf[4], rpg_p_hp[p]);
        buf[7] = ' ';
        if (rpg_p_hp[p] == 0) {{ buf[8]='K'; buf[9]='O'; buf[10]=' '; buf[11]='\0'; }}
        else if (rpg_p_atb[p] >= 64) {{ buf[8]='R'; buf[9]='D'; buf[10]='Y'; buf[11]='\0'; }}
        else {{
            uint8_t b = (uint8_t)(rpg_p_atb[p] >> 4);
            buf[8] = (b>=1)?'=':'-'; buf[9]=(b>=2)?'=':'-'; buf[10]=(b>=3)?'=':'-'; buf[11]='\0';
        }}
        retro_gb_print_text((uint8_t)(ux + 8), (uint8_t)(by + 3 + slot), buf);
        ++slot;
    }}
    rpg_update_battle_oam();
}}

static void rpg_start_battle(int16_t eidx) {{
    uint8_t p;
    if (eidx < 0 || eidx >= RETRO_RPG_ENEMY_COUNT) eidx = 0;
    rpg_battle_enemy = eidx;
    rpg_enemy_max_hp = RETRO_RPG_ENEMIES[eidx].hp;
    rpg_enemy_hp = rpg_enemy_max_hp;
    rpg_battle_over = 0; rpg_en_atb = 0; rpg_active_p = -1; rpg_b_cmd = 0; rpg_hit_flash = 0;
    for (p = 0; p < 4; ++p) {{ rpg_p_atb[p] = (uint8_t)(16 + p * 8); rpg_p_def[p] = 0; }}
    screen_mode = 4;
    if (RETRO_BATTLE_MUSIC >= 0) select_music(RETRO_BATTLE_MUSIC);
    rpg_set_bmsg(RETRO_RPG_ENEMIES[eidx].boss ? "BOSS BATTLE!" : "FOE APPROACHES!");
    retro_gb_sfx(2);
    rpg_draw_battle();
}}

static void rpg_battle_win(const RetroRpgEnemy *en) {{
    rpg_enemy_hp = 0; rpg_active_p = -1;
    rpg_xp += en->xp; rpg_gold += en->gold;
    if (rpg_xp >= (uint16_t)rpg_lv * 30u) {{
        uint8_t p;
        ++rpg_lv; rpg_recalc_stats();
        for (p = 0; p < RETRO_RPG_PARTY_COUNT && p < 4; ++p) {{ rpg_p_hp[p] = rpg_p_mhp[p]; rpg_p_mp[p] = rpg_p_mmp[p]; }}
        rpg_set_bmsg_val("LEVEL UP", " LV:", rpg_lv);
    }} else {{
        rpg_set_bmsg_val("WIN!", " +GOLD:", en->gold);
    }}
    rpg_battle_over = 1;
    retro_gb_sfx(1);
    rpg_draw_battle();
}}

static void step_rpg_battle(uint8_t pressed) {{
    const RetroRpgEnemy *en = &RETRO_RPG_ENEMIES[rpg_battle_enemy];
    uint8_t p;
    if (rpg_hit_flash > 0) --rpg_hit_flash;
    rpg_update_battle_oam();
    if (rpg_battle_over) {{
        if (pressed & (J_A | J_B | J_START)) rpg_restore_room_view();
        return;
    }}
    if (rpg_active_p < 0) {{
        if ((frame_count & 3) == 0) {{
            for (p = 0; p < RETRO_RPG_PARTY_COUNT && p < 4; ++p) {{
                if (!(rpg_party_mask & (uint8_t)(1u << p)) || rpg_p_hp[p] == 0) continue;
                rpg_p_atb[p] = (uint8_t)(rpg_p_atb[p] + 2 + (RETRO_RPG_PARTY[p].spd >> 2));
                if (rpg_p_atb[p] >= 64) {{
                    rpg_p_atb[p] = 64; rpg_p_def[p] = 0; rpg_active_p = (int8_t)p; rpg_b_cmd = 0;
                    retro_gb_sfx(0); rpg_draw_battle(); return;
                }}
            }}
            rpg_en_atb = (uint8_t)(rpg_en_atb + 2 + (en->spd >> 2));
            if (rpg_en_atb >= 64) {{
                uint8_t target = 0, alive = 0;
                rpg_en_atb = 0;
                for (p = 0; p < 4; ++p) {{
                    uint8_t idx = (uint8_t)((p + frame_count) & 3);
                    if ((rpg_party_mask & (uint8_t)(1u << idx)) && rpg_p_hp[idx] > 0) {{ target = idx; alive = 1; break; }}
                }}
                if (alive) {{
                    uint8_t ji = rpg_p_job[target];
                    const RetroRpgJob *jb = &RETRO_RPG_JOBS[(ji < RETRO_RPG_JOB_COUNT) ? ji : 0];
                    int16_t pd = (int16_t)RETRO_RPG_PARTY[target].def + (int16_t)(rpg_lv - 1) + jb->def;
                    uint8_t edmg = ((int16_t)en->atk > pd) ? (uint8_t)((int16_t)en->atk - pd + (frame_count & 1) + 1) : 2;
                    if (rpg_p_def[target]) edmg = (uint8_t)((edmg + 1) >> 1);
                    if (edmg >= rpg_p_hp[target]) {{ rpg_p_hp[target] = 0; rpg_p_atb[target] = 0; }}
                    else rpg_p_hp[target] = (uint16_t)(rpg_p_hp[target] - edmg);
                    retro_gb_sfx(2); rpg_set_bmsg_val("FOE", " DMG:", edmg);
                    alive = 0;
                    for (p = 0; p < 4; ++p) if ((rpg_party_mask & (uint8_t)(1u << p)) && rpg_p_hp[p] > 0) alive = 1;
                    if (!alive) {{ load_end_screen(2, "GAME OVER"); return; }}
                    rpg_draw_battle(); return;
                }}
            }}
            if ((frame_count & 15) == 0) rpg_draw_battle();
        }}
        return;
    }}
    if (pressed & J_UP) {{ rpg_b_cmd = (rpg_b_cmd == 0) ? 3 : (uint8_t)(rpg_b_cmd - 1); retro_gb_sfx(0); rpg_draw_battle(); return; }}
    if (pressed & J_DOWN) {{ rpg_b_cmd = (rpg_b_cmd >= 3) ? 0 : (uint8_t)(rpg_b_cmd + 1); retro_gb_sfx(0); rpg_draw_battle(); return; }}
    if (pressed & J_A) {{
        uint8_t ap = (uint8_t)rpg_active_p, ji = rpg_p_job[ap];
        const RetroRpgJob *jb = &RETRO_RPG_JOBS[(ji < RETRO_RPG_JOB_COUNT) ? ji : 0];
        int16_t patk = (int16_t)RETRO_RPG_PARTY[ap].atk + (int16_t)((rpg_lv - 1) * 2) + jb->atk;
        if (rpg_b_cmd == 0) {{
            uint8_t dmg = (patk > (int16_t)en->def) ? (uint8_t)(patk - (int16_t)en->def + (frame_count & 3) + 2) : 3;
            rpg_p_atb[ap] = 0; rpg_active_p = -1; rpg_hit_flash = 10; retro_gb_sfx(0);
            if (dmg >= rpg_enemy_hp) {{ rpg_battle_win(en); return; }}
            rpg_enemy_hp = (uint16_t)(rpg_enemy_hp - dmg);
            rpg_set_bmsg_val(RETRO_RPG_PARTY[ap].name, " HIT:", dmg); rpg_draw_battle();
        }} else if (rpg_b_cmd == 1) {{
            if (rpg_p_mp[ap] < jb->skill_mp) {{ rpg_set_bmsg("NO MP!"); rpg_draw_battle(); return; }}
            rpg_p_mp[ap] = (uint8_t)(rpg_p_mp[ap] - jb->skill_mp);
            rpg_p_atb[ap] = 0; rpg_active_p = -1;
            if (jb->skill_heal) {{
                for (p = 0; p < 4; ++p) {{
                    if (!(rpg_party_mask & (uint8_t)(1u << p)) || rpg_p_hp[p] == 0) continue;
                    rpg_p_hp[p] = (uint16_t)(rpg_p_hp[p] + jb->skill_power);
                    if (rpg_p_hp[p] > rpg_p_mhp[p]) rpg_p_hp[p] = rpg_p_mhp[p];
                }}
                retro_gb_sfx(1); rpg_set_bmsg_val(RETRO_RPG_PARTY[ap].name, " +HP:", jb->skill_power); rpg_draw_battle();
            }} else {{
                uint8_t dmg = (uint8_t)((patk > 0 ? (uint8_t)patk : 4) + (jb->skill_power >> 1) + (frame_count & 3));
                rpg_hit_flash = 12; retro_gb_sfx(1);
                if (dmg >= rpg_enemy_hp) {{ rpg_battle_win(en); return; }}
                rpg_enemy_hp = (uint16_t)(rpg_enemy_hp - dmg);
                rpg_set_bmsg_val(RETRO_RPG_PARTY[ap].name, " SKL:", dmg); rpg_draw_battle();
            }}
        }} else if (rpg_b_cmd == 2) {{
            rpg_p_def[ap] = 1; if (rpg_p_mp[ap] + 2 <= rpg_p_mmp[ap]) rpg_p_mp[ap] = (uint8_t)(rpg_p_mp[ap] + 2);
            rpg_p_atb[ap] = 0; rpg_active_p = -1; retro_gb_sfx(1); rpg_set_bmsg("DEFEND! +2 MP"); rpg_draw_battle();
        }} else {{
            if (!en->boss) {{ retro_gb_sfx(2); rpg_restore_room_view(); }}
            else {{ rpg_set_bmsg("NO FLEE BOSS!"); rpg_draw_battle(); }}
        }}
    }}
}}
#endif

static void load_room(uint8_t room_id) {{
    uint8_t i, count;
    const RetroSpawn *sp;
    uint16_t px = 16, py = 16;
    current_room = (room_id < RETRO_ROOM_COUNT) ? room_id : 0;
    select_music(RETRO_ROOM_MUSIC[current_room]);
    screen_mode = 1;
    load_room_map(current_room);
    for (i = 0; i < MAX_ENTITIES; ++i) entities[i].active = 0;
    count = RETRO_ROOM_SPAWN_COUNTS[current_room];
    entity_count = (count < MAX_ENTITIES) ? count : MAX_ENTITIES;
    sp = RETRO_ROOM_SPAWNS[current_room];
    for (i = 0; i < entity_count; ++i) {{
        uint8_t d = sp[i].actor_def;
        entities[i].active = 1;
#if RETRO_HAS_RPG
        entities[i].active = rpg_actor_visible(d);
#endif
        entities[i].def = d;
        entities[i].x = (uint16_t)sp[i].tx << 3;
        entities[i].y = (uint16_t)sp[i].ty << 3;
        entities[i].vy = 0; entities[i].grounded = 0;
        if (RETRO_ACTOR_DEFS[d].behavior == BEHAV_PLATFORMER_PLAYER ||
            RETRO_ACTOR_DEFS[d].behavior == BEHAV_TOPDOWN_PLAYER) {{
            spawn_x = entities[i].x; spawn_y = entities[i].y;
            px = entities[i].x; py = entities[i].y;
        }}
    }}
    update_camera_for(px, py, 1);
    draw_hud();
}}

static void step_gameplay(uint8_t pad, uint8_t pressed) {{
    uint8_t i, j;
    uint16_t max_px = (uint16_t)cur_w << 3;
    uint16_t max_py = (uint16_t)cur_h << 3;
    ++frame_count;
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
                if ((tile_flags_at(entities[i].x + 1, ny + pbh) & COLL_SOLID) ||
                    (tile_flags_at(entities[i].x + pbw - 2, ny + pbh) & COLL_SOLID)) {{
                    entities[i].y = (uint16_t)(((ny + pbh) & (uint16_t)0xFFF8u) - pbh);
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
            uint8_t moved = 0, bw = def->hitbox_w ? def->hitbox_w : 8, bh = def->hitbox_h ? def->hitbox_h : 8;
            uint8_t spd = def->speed ? def->speed : 1;
            if ((pad & J_LEFT) && entities[i].x >= spd) {{
                uint16_t c = entities[i].x - spd;
                if (!(tile_flags_at(c + 1, entities[i].y + 1) & COLL_SOLID) &&
                    !(tile_flags_at(c + 1, entities[i].y + bh - 2) & COLL_SOLID)) {{ entities[i].x = c; moved = 1; }}
            }}
            if ((pad & J_RIGHT) && entities[i].x + bw + spd <= max_px) {{
                uint16_t c = entities[i].x + spd;
                if (!(tile_flags_at(c + bw - 2, entities[i].y + 1) & COLL_SOLID) &&
                    !(tile_flags_at(c + bw - 2, entities[i].y + bh - 2) & COLL_SOLID)) {{ entities[i].x = c; moved = 1; }}
            }}
            if ((pad & J_UP) && entities[i].y >= spd) {{
                uint16_t c = entities[i].y - spd;
                if (!(tile_flags_at(entities[i].x + 1, c + 1) & COLL_SOLID) &&
                    !(tile_flags_at(entities[i].x + bw - 2, c + 1) & COLL_SOLID)) {{ entities[i].y = c; moved = 1; }}
            }}
            if ((pad & J_DOWN) && entities[i].y + bh + spd <= max_py) {{
                uint16_t c = entities[i].y + spd;
                if (!(tile_flags_at(entities[i].x + 1, c + bh - 2) & COLL_SOLID) &&
                    !(tile_flags_at(entities[i].x + bw - 2, c + bh - 2) & COLL_SOLID)) {{ entities[i].y = c; moved = 1; }}
            }}
            if (moved) {{
                update_camera_for(entities[i].x, entities[i].y, 0);
            }}
#if RETRO_HAS_RPG
            if (rpg_warp_cd > 0) --rpg_warp_cd;
            if (pressed & J_A) {{
                uint8_t k, di;
                for (k = 0; k < entity_count; ++k) {{
                    int16_t dx, dy;
                    if (k == i || !entities[k].active) continue;
                    dx = (int16_t)entities[i].x - (int16_t)entities[k].x; if (dx < 0) dx = -dx;
                    dy = (int16_t)entities[i].y - (int16_t)entities[k].y; if (dy < 0) dy = -dy;
                    if (dx <= 18 && dy <= 18) {{
                        for (di = 0; di < RETRO_RPG_ACTOR_DLG_COUNT; ++di) {{
                            if (RETRO_RPG_ACTOR_DLGS[di].actor_def == entities[k].def) {{
                                rpg_open_dialog(RETRO_RPG_ACTOR_DLGS[di].dialog_idx);
                                return;
                            }}
                        }}
                    }}
                }}
            }}
            if (moved && RETRO_RPG_ROOM_ENC[current_room].rate > 0 && RETRO_RPG_ROOM_ENC[current_room].enemy_idx >= 0) {{
                uint16_t th = (RETRO_RPG_ROOM_ENC[current_room].rate < 12) ? (uint16_t)(180u - (uint16_t)RETRO_RPG_ROOM_ENC[current_room].rate * 10u) : 60u;
                if (++rpg_steps >= th) {{
                    rpg_steps = 0;
                    rpg_start_battle(RETRO_RPG_ROOM_ENC[current_room].enemy_idx);
                    return;
                }}
            }}
#endif
        }}
        if (def->behavior != BEHAV_PLATFORMER_PLAYER && def->behavior != BEHAV_TOPDOWN_PLAYER) {{
            continue;
        }}
        if (tile_flags_at(entities[i].x + 3, entities[i].y + 4) & COLL_HAZARD) {{
{rules_hazard_c}        }}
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
{rules_actor_c}
#if RETRO_HAS_RPG
                    if (def->behavior == BEHAV_TOPDOWN_PLAYER && rpg_warp_cd == 0) {{
                        uint8_t wi;
                        for (wi = 0; wi < RETRO_RPG_WARP_COUNT; ++wi) {{
                            if (RETRO_RPG_WARPS[wi].actor_def == entities[j].def) {{
                                uint8_t tgt = RETRO_RPG_WARPS[wi].target_room;
                                uint16_t dx = (uint16_t)RETRO_RPG_WARPS[wi].dest_x << 3;
                                uint16_t dy = (uint16_t)RETRO_RPG_WARPS[wi].dest_y << 3;
                                rpg_warp_cd = 20; rpg_steps = 0;
                                load_room(tgt);
                                for (i = 0; i < entity_count; ++i) {{
                                    if (entities[i].active && RETRO_ACTOR_DEFS[entities[i].def].behavior == BEHAV_TOPDOWN_PLAYER) {{
                                        entities[i].x = dx; entities[i].y = dy;
                                        update_camera_for(dx, dy, 1);
                                        break;
                                    }}
                                }}
                                return;
                            }}
                        }}
                    }}
#endif
                }}
            }}
        }}
    }}
    retro_gb_oam_begin();
    for (i = 0; i < entity_count; ++i) {{
        const RetroActorDef *def;
        int16_t sx, sy;
        if (!entities[i].active) continue;
        sx = (int16_t)entities[i].x - ((int16_t)cam_x << 3) + ((int16_t)pad_x << 3);
        sy = (int16_t)entities[i].y - ((int16_t)cam_y << 3) + ((int16_t)pad_y << 3);
        if (sx < 0 || sx >= ((int16_t)RETRO_SCR_W << 3) || sy < 8 || sy >= ((int16_t)RETRO_SCR_H << 3)) continue;
        def = &RETRO_ACTOR_DEFS[entities[i].def];
        draw_actor_sprite((uint8_t)sx, (uint8_t)sy, def->sprite_tile, def->pal_slot, def->is_16x16);
    }}
    retro_gb_oam_end();
}}

void main(void) {{
    DISPLAY_OFF;
#if defined(SEGA)
    set_2bpp_palette(COMPAT_PALETTE(0, 1, 2, 3));
    SWITCH_ROM2(2);
    set_bkg_data(0, RETRO_GB_BG_COUNT, RETRO_GB_BG_TILES);
    set_sprite_data(RETRO_SPR_TILE_BASE, RETRO_GB_SPR_COUNT, RETRO_GB_SPR_TILES);
#else
    retro_load_bank2_tiles();
#endif
#if !defined(SEGA)
    if (_cpu == CGB_TYPE) {{
{gbc_speed_stmt}        set_bkg_palette(0, 1, RETRO_CGB_PAL0);
        set_sprite_palette(0, 1, RETRO_CGB_PAL0);
    }}
#endif
    retro_gb_init();
    add_VBL(step_music);
#if RETRO_HAS_RPG
    rpg_init_party();
#endif
    if (RETRO_START_IS_MENU) load_menu();
    else load_room(RETRO_START_INDEX);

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
        if (screen_mode == 7) {{
            if (pressed & (J_A | J_START)) {{
                retro_gb_sfx(0);
                ++rpg_cs_idx;
                if (rpg_cs_idx >= RETRO_RPG_OPENING_COUNT) load_room(RETRO_RPG_OPENING_NEXT_ROOM);
                else rpg_draw_cutscene();
            }}
        }} else if (screen_mode == 6) {{
            if (pressed & (RETRO_GB_MENU_BTN | J_B)) {{ retro_gb_sfx(0); rpg_restore_room_view(); }}
            else if (pressed & (J_A | J_RIGHT | J_LEFT)) {{
                uint8_t t;
                for (t = 0; t < RETRO_RPG_JOB_COUNT; ++t) {{
                    rpg_cur_job = (uint8_t)((rpg_cur_job + 1) % RETRO_RPG_JOB_COUNT);
                    if (rpg_jobs_mask & (uint16_t)(1u << rpg_cur_job)) break;
                }}
                rpg_p_job[0] = rpg_cur_job;
                rpg_recalc_stats(); retro_gb_sfx(1); rpg_draw_menu();
            }}
        }} else if (screen_mode == 5) {{
            step_rpg_dialog(pressed);
        }} else if (screen_mode == 4) {{
            ++frame_count;
            step_rpg_battle(pressed);
        }} else
#endif
        if (screen_mode == 0) {{
            if (title_phase < 3) {{
                ++title_timer;
                if (title_phase == 0 && title_timer >= 14) {{ title_phase = 1; title_timer = 0; retro_gb_sfx(2); draw_title_stage(1); }}
                else if (title_phase == 1 && title_timer >= 12) {{ title_phase = 2; title_timer = 0; if (RETRO_MENU_HAS_VOICE) voice_timer = 26; else retro_gb_sfx(2); draw_title_stage(2); }}
                else if (title_phase == 2 && title_timer >= 28) {{ title_phase = 3; title_timer = 0; select_music(RETRO_MENU_TITLE_MUSIC); draw_title_stage(3); }}
            }} else {{
                if (RETRO_MENU_ITEM_COUNT >= 2 && (pressed & (J_UP | J_DOWN | J_SELECT))) {{
                    title_cursor = (uint8_t)(!title_cursor); retro_gb_sfx(0); draw_title_stage(3);
                }}
                if (pressed & (J_START | J_A)) {{
                    paused = 0; score = 0;
#if RETRO_HAS_RPG
                    rpg_init_party(); rpg_start_opening();
#else
                    load_room(RETRO_MENU_TARGET_ROOM);
#endif
                }}
            }}
        }} else if (screen_mode != 1) {{
            if (pressed & (J_START | J_A)) {{
                paused = 0; score = 0;
#if RETRO_HAS_RPG
                rpg_init_party(); rpg_start_opening();
#else
                load_room(RETRO_MENU_TARGET_ROOM);
#endif
            }}
        }} else {{
#if RETRO_HAS_RPG
            if (!paused && (pressed & (RETRO_GB_MENU_BTN))) {{ screen_mode = 6; retro_gb_sfx(0); rpg_draw_menu(); }}
            else
#endif
            if (RETRO_GB_PAUSE_BTN && (pressed & (RETRO_GB_PAUSE_BTN))) {{
                paused = (uint8_t)(!paused);
                if (paused) {{ retro_gb_music_lead(0); retro_gb_music_bass(0); }}
                draw_hud();
            }}
            else if (!paused) step_gameplay(pad, pressed);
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
        rules_hazard_c = rules_hazard_c,
        rules_actor_c = rules_actor_c,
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
    match chipset {
        Chipset::Gb => {
            cmd.args(["-msm83:gb", "-Wm-yt1", "-Wm-yoA"]);
        }
        Chipset::Gbc => {
            cmd.args(["-msm83:gb", "-Wm-yc", "-Wm-yt1", "-Wm-yoA"]);
        }
        Chipset::Sms => {
            cmd.args(["-mz80:sms", "-Wm-yoA", "-Wl-b_CODE_2=0x8000"]);
        }
        Chipset::Gg => {
            cmd.args(["-mz80:gg", "-Wm-yoA", "-Wl-b_CODE_2=0x8000"]);
        }
        _ => bail!("Unsupported GBDK chipset {}", chipset.id()),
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
