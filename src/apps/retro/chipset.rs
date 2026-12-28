//! Classic console chipset definitions and hardware budgets across Core + Tiers 1–3.

use anyhow::{bail, Result};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Chipset {
    // Core
    Nes,
    Genesis,
    Snes,
    // Tier 1 (llvm-mos 6502 family)
    C64,
    Pce,
    Atari7800,
    Atari800,
    // Tier 2 (GBDK-2020)
    Gb,
    Gbc,
    Sms,
    Gg,
    // Tier 3 (ARM / 68000)
    Gba,
    Neogeo,
    Amiga,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoRegion {
    Ntsc,
    Pal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareBudget {
    pub screen_width: u16,
    pub screen_height: u16,
    /// Maximum visible non-transparent colors per sub-palette.
    pub max_colors_per_palette: usize,
    /// Maximum simultaneous hardware sprites (OAM entries).
    pub max_hardware_sprites: usize,
    /// Maximum unique 8x8 background tiles in a single pattern bank.
    pub max_bg_tiles_per_bank: usize,
    /// Maximum unique 8x8 sprite tiles in a single pattern bank.
    pub max_sprite_tiles_per_bank: usize,
    /// Number of independent scrolling background planes.
    pub bg_layers: u8,
    /// Work RAM in bytes.
    pub work_ram_bytes: usize,
}

impl Chipset {
    pub const ALL: [Chipset; 14] = [
        Chipset::Nes,
        Chipset::Genesis,
        Chipset::Snes,
        Chipset::C64,
        Chipset::Pce,
        Chipset::Atari7800,
        Chipset::Atari800,
        Chipset::Gb,
        Chipset::Gbc,
        Chipset::Sms,
        Chipset::Gg,
        Chipset::Gba,
        Chipset::Neogeo,
        Chipset::Amiga,
    ];

    pub const ALL_IDS: [&'static str; 14] = [
        "nes",
        "genesis",
        "snes",
        "c64",
        "pce",
        "atari7800",
        "atari800",
        "gb",
        "gbc",
        "sms",
        "gg",
        "gba",
        "neogeo",
        "amiga",
    ];

    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "nes" | "famicom" => Ok(Self::Nes),
            "genesis" | "megadrive" | "mega-drive" | "md" => Ok(Self::Genesis),
            "snes" | "sfc" | "super-nintendo" => Ok(Self::Snes),
            "c64" | "commodore64" | "commodore-64" => Ok(Self::C64),
            "pce" | "tg16" | "turbografx" | "pc-engine" => Ok(Self::Pce),
            "atari7800" | "a7800" | "7800" => Ok(Self::Atari7800),
            "atari800" | "atari8" | "a800" | "xl" => Ok(Self::Atari800),
            "gb" | "gameboy" | "dmg" => Ok(Self::Gb),
            "gbc" | "gameboy-color" | "gameboycolor" => Ok(Self::Gbc),
            "sms" | "mastersystem" | "master-system" => Ok(Self::Sms),
            "gg" | "gamegear" | "game-gear" => Ok(Self::Gg),
            "gba" | "gameboy-advance" => Ok(Self::Gba),
            "neogeo" | "neo-geo" => Ok(Self::Neogeo),
            "amiga" | "a500" | "ocs" => Ok(Self::Amiga),
            other => bail!(
                "Unknown retro chipset '{other}'. Supported chipsets: {}",
                Self::ALL_IDS.join(", ")
            ),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Nes => "nes",
            Self::Genesis => "genesis",
            Self::Snes => "snes",
            Self::C64 => "c64",
            Self::Pce => "pce",
            Self::Atari7800 => "atari7800",
            Self::Atari800 => "atari800",
            Self::Gb => "gb",
            Self::Gbc => "gbc",
            Self::Sms => "sms",
            Self::Gg => "gg",
            Self::Gba => "gba",
            Self::Neogeo => "neogeo",
            Self::Amiga => "amiga",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Nes => "NES (6502 / PPU / 2A03)",
            Self::Genesis => "Sega Genesis / Mega Drive (68000 / VDP / YM2612+PSG)",
            Self::Snes => "SNES (65c816 / PPU Mode 1 / SPC700)",
            Self::C64 => "Commodore 64 (6510 / VIC-II / SID)",
            Self::Pce => "PC Engine / TurboGrafx-16 (HuC6280 / VDC / PSG)",
            Self::Atari7800 => "Atari 7800 (6502 / MARIA / TIA+POKEY)",
            Self::Atari800 => "Atari 800 / XL / XE (6502 / ANTIC+GTIA / POKEY)",
            Self::Gb => "Game Boy (SM83 / 2bpp DMG)",
            Self::Gbc => "Game Boy Color (SM83 / 2bpp + BGR555)",
            Self::Sms => "Sega Master System (Z80 / VDP 4bpp / PSG)",
            Self::Gg => "Sega Game Gear (Z80 / VDP 4bpp / BGR444)",
            Self::Gba => "Game Boy Advance (ARM7TDMI / Mode 0 / 4bpp)",
            Self::Neogeo => "Neo Geo (68000 / LSPC / YM2610)",
            Self::Amiga => "Commodore Amiga (68000 / OCS+ECS / Paula)",
        }
    }

    pub fn default_rom_extension(self) -> &'static str {
        match self {
            Self::Nes => "nes",
            Self::Genesis => "bin",
            Self::Snes => "sfc",
            Self::C64 => "prg",
            Self::Pce => "pce",
            Self::Atari7800 => "a78",
            Self::Atari800 => "xex",
            Self::Gb => "gb",
            Self::Gbc => "gbc",
            Self::Sms => "sms",
            Self::Gg => "gg",
            Self::Gba => "gba",
            Self::Neogeo => "neo",
            Self::Amiga => "adf",
        }
    }

    pub fn from_rom_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "nes" => Some(Self::Nes),
            "bin" | "gen" | "md" | "smd" => Some(Self::Genesis),
            "sfc" | "smc" => Some(Self::Snes),
            "prg" | "d64" => Some(Self::C64),
            "pce" => Some(Self::Pce),
            "a78" => Some(Self::Atari7800),
            "xex" | "atr" => Some(Self::Atari800),
            "gb" => Some(Self::Gb),
            "gbc" => Some(Self::Gbc),
            "sms" => Some(Self::Sms),
            "gg" => Some(Self::Gg),
            "gba" => Some(Self::Gba),
            "neo" => Some(Self::Neogeo),
            "adf" => Some(Self::Amiga),
            _ => None,
        }
    }

    pub fn budget(self) -> HardwareBudget {
        match self {
            Self::Nes => HardwareBudget {
                screen_width: 256,
                screen_height: 240,
                max_colors_per_palette: 3,
                max_hardware_sprites: 64,
                max_bg_tiles_per_bank: 256,
                max_sprite_tiles_per_bank: 256,
                bg_layers: 1,
                work_ram_bytes: 2 * 1024,
            },
            Self::Genesis => HardwareBudget {
                screen_width: 320,
                screen_height: 224,
                max_colors_per_palette: 15,
                max_hardware_sprites: 80,
                max_bg_tiles_per_bank: 1024,
                max_sprite_tiles_per_bank: 1024,
                bg_layers: 2,
                work_ram_bytes: 64 * 1024,
            },
            Self::Snes => HardwareBudget {
                screen_width: 256,
                screen_height: 224,
                max_colors_per_palette: 15,
                max_hardware_sprites: 128,
                max_bg_tiles_per_bank: 1024,
                max_sprite_tiles_per_bank: 512,
                bg_layers: 3,
                work_ram_bytes: 128 * 1024,
            },
            Self::C64 => HardwareBudget {
                screen_width: 320,
                screen_height: 200,
                max_colors_per_palette: 3,
                max_hardware_sprites: 8,
                max_bg_tiles_per_bank: 256,
                max_sprite_tiles_per_bank: 256,
                bg_layers: 1,
                work_ram_bytes: 64 * 1024,
            },
            Self::Pce => HardwareBudget {
                screen_width: 256,
                screen_height: 224,
                max_colors_per_palette: 15,
                max_hardware_sprites: 64,
                max_bg_tiles_per_bank: 1024,
                max_sprite_tiles_per_bank: 512,
                bg_layers: 1,
                work_ram_bytes: 8 * 1024,
            },
            Self::Atari7800 => HardwareBudget {
                screen_width: 320,
                screen_height: 240,
                max_colors_per_palette: 3,
                max_hardware_sprites: 64,
                max_bg_tiles_per_bank: 256,
                max_sprite_tiles_per_bank: 256,
                bg_layers: 1,
                work_ram_bytes: 4 * 1024,
            },
            Self::Atari800 => HardwareBudget {
                screen_width: 320,
                screen_height: 192,
                max_colors_per_palette: 4,
                max_hardware_sprites: 8,
                max_bg_tiles_per_bank: 128,
                max_sprite_tiles_per_bank: 64,
                bg_layers: 1,
                work_ram_bytes: 48 * 1024,
            },
            Self::Gb | Self::Gbc => HardwareBudget {
                screen_width: 160,
                screen_height: 144,
                max_colors_per_palette: 3,
                max_hardware_sprites: 40,
                max_bg_tiles_per_bank: 256,
                max_sprite_tiles_per_bank: 256,
                bg_layers: 1,
                work_ram_bytes: if matches!(self, Self::Gbc) { 32 * 1024 } else { 8 * 1024 },
            },
            Self::Sms => HardwareBudget {
                screen_width: 256,
                screen_height: 192,
                max_colors_per_palette: 15,
                max_hardware_sprites: 64,
                max_bg_tiles_per_bank: 448,
                max_sprite_tiles_per_bank: 256,
                bg_layers: 1,
                work_ram_bytes: 8 * 1024,
            },
            Self::Gg => HardwareBudget {
                screen_width: 160,
                screen_height: 144,
                max_colors_per_palette: 15,
                max_hardware_sprites: 64,
                max_bg_tiles_per_bank: 448,
                max_sprite_tiles_per_bank: 256,
                bg_layers: 1,
                work_ram_bytes: 8 * 1024,
            },
            Self::Gba => HardwareBudget {
                screen_width: 240,
                screen_height: 160,
                max_colors_per_palette: 15,
                max_hardware_sprites: 128,
                max_bg_tiles_per_bank: 1024,
                max_sprite_tiles_per_bank: 1024,
                bg_layers: 4,
                work_ram_bytes: 288 * 1024,
            },
            Self::Neogeo => HardwareBudget {
                screen_width: 320,
                screen_height: 224,
                max_colors_per_palette: 15,
                max_hardware_sprites: 380,
                max_bg_tiles_per_bank: 2048,
                max_sprite_tiles_per_bank: 2048,
                bg_layers: 2,
                work_ram_bytes: 64 * 1024,
            },
            Self::Amiga => HardwareBudget {
                screen_width: 320,
                screen_height: 256,
                max_colors_per_palette: 15,
                max_hardware_sprites: 64,
                max_bg_tiles_per_bank: 1024,
                max_sprite_tiles_per_bank: 512,
                bg_layers: 2,
                work_ram_bytes: 512 * 1024,
            },
        }
    }

    /// Compute the strictest hardware budget across a non-empty list of supported chipsets.
    pub fn strictest_budget(chipsets: &[Chipset]) -> HardwareBudget {
        let mut iter = chipsets.iter().map(|c| c.budget());
        let first = iter.next().unwrap_or_else(|| Chipset::Nes.budget());
        iter.fold(first, |acc, b| HardwareBudget {
            screen_width: acc.screen_width.min(b.screen_width),
            screen_height: acc.screen_height.min(b.screen_height),
            max_colors_per_palette: acc.max_colors_per_palette.min(b.max_colors_per_palette),
            max_hardware_sprites: acc.max_hardware_sprites.min(b.max_hardware_sprites),
            max_bg_tiles_per_bank: acc.max_bg_tiles_per_bank.min(b.max_bg_tiles_per_bank),
            max_sprite_tiles_per_bank: acc.max_sprite_tiles_per_bank.min(b.max_sprite_tiles_per_bank),
            bg_layers: acc.bg_layers.min(b.bg_layers),
            work_ram_bytes: acc.work_ram_bytes.min(b.work_ram_bytes),
        })
    }
}

impl fmt::Display for Chipset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

impl VideoRegion {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ntsc" => Ok(Self::Ntsc),
            "pal" => Ok(Self::Pal),
            other => bail!("Unknown retro region '{other}'. Expected 'ntsc' or 'pal'"),
        }
    }
}
