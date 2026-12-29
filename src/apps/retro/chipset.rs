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
    Atari2600,
    C64,
    Pce,
    Atari7800,
    Atari800,
    // Tier 2 (GBDK-2020 / Z80)
    ZxSpectrum,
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
pub struct EraProfile {
    pub era: &'static str,
    pub cpu: &'static str,
    pub video: &'static str,
    pub audio: &'static str,
    pub story: &'static str,
    pub preview_note: &'static str,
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
    pub const ALL: [Chipset; 16] = [
        Chipset::Nes,
        Chipset::Genesis,
        Chipset::Snes,
        Chipset::Atari2600,
        Chipset::C64,
        Chipset::Pce,
        Chipset::Atari7800,
        Chipset::Atari800,
        Chipset::ZxSpectrum,
        Chipset::Gb,
        Chipset::Gbc,
        Chipset::Sms,
        Chipset::Gg,
        Chipset::Gba,
        Chipset::Neogeo,
        Chipset::Amiga,
    ];

    pub const ALL_IDS: [&'static str; 16] = [
        "nes",
        "genesis",
        "snes",
        "atari2600",
        "c64",
        "pce",
        "atari7800",
        "atari800",
        "zxspectrum",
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
            "atari2600" | "a2600" | "2600" | "vcs" => Ok(Self::Atari2600),
            "c64" | "commodore64" | "commodore-64" => Ok(Self::C64),
            "pce" | "tg16" | "turbografx" | "pc-engine" => Ok(Self::Pce),
            "atari7800" | "a7800" | "7800" => Ok(Self::Atari7800),
            "atari800" | "atari8" | "a800" | "xl" => Ok(Self::Atari800),
            "zxspectrum" | "zx" | "spectrum" | "speccy" => Ok(Self::ZxSpectrum),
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
            Self::Atari2600 => "atari2600",
            Self::C64 => "c64",
            Self::Pce => "pce",
            Self::Atari7800 => "atari7800",
            Self::Atari800 => "atari800",
            Self::ZxSpectrum => "zxspectrum",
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
            Self::Atari2600 => "Atari 2600 / VCS (6507 / TIA)",
            Self::C64 => "Commodore 64 (6510 / VIC-II / SID)",
            Self::Pce => "PC Engine / TurboGrafx-16 (HuC6280 / VDC / PSG)",
            Self::Atari7800 => "Atari 7800 (6502 / MARIA / TIA+POKEY)",
            Self::Atari800 => "Atari 800 / XL / XE (6502 / ANTIC+GTIA / POKEY)",
            Self::ZxSpectrum => "ZX Spectrum (Z80 / ULA / Beeper+AY)",
            Self::Gb => "Game Boy (SM83 / 2bpp DMG)",
            Self::Gbc => "Game Boy Color (SM83 / 2bpp + BGR555)",
            Self::Sms => "Sega Master System (Z80 / VDP 4bpp / PSG)",
            Self::Gg => "Sega Game Gear (Z80 / VDP 4bpp / BGR444)",
            Self::Gba => "Game Boy Advance (ARM7TDMI / Mode 0 / 4bpp)",
            Self::Neogeo => "Neo Geo (68000 / LSPC / YM2610)",
            Self::Amiga => "Commodore Amiga (68000 / OCS+ECS / Paula)",
        }
    }

    pub fn release_year(self) -> u16 {
        match self {
            Self::Atari2600 => 1977,
            Self::Atari800 => 1979,
            Self::C64 => 1982,
            Self::ZxSpectrum => 1982,
            Self::Nes => 1983,
            Self::Sms => 1985,
            Self::Amiga => 1985,
            Self::Atari7800 => 1986,
            Self::Pce => 1987,
            Self::Genesis => 1988,
            Self::Gb => 1989,
            Self::Snes => 1990,
            Self::Gg => 1990,
            Self::Neogeo => 1990,
            Self::Gbc => 1998,
            Self::Gba => 2001,
        }
    }

    pub fn lifespan_end(self) -> u16 {
        match self {
            Self::Atari2600 => 1992,
            Self::Atari800 => 1992,
            Self::C64 => 1994,
            Self::ZxSpectrum => 1992,
            Self::Nes => 1995,
            Self::Amiga => 1994,
            Self::Sms => 1996,
            Self::Atari7800 => 1992,
            Self::Pce => 1994,
            Self::Genesis => 1997,
            Self::Gb => 2003,
            Self::Gg => 1997,
            Self::Neogeo => 2004,
            Self::Snes => 1999,
            Self::Gbc => 2003,
            Self::Gba => 2008,
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            Self::Atari800 | Self::C64 | Self::ZxSpectrum | Self::Amiga => "computer",
            Self::Gb | Self::Gg | Self::Gbc | Self::Gba => "handheld",
            Self::Neogeo => "arcade",
            _ => "console",
        }
    }

    pub fn era_profile(self) -> EraProfile {
        match self {
            Self::Atari2600 => EraProfile {
                era: "2nd Generation • Cartridge Pioneer (1977–1992)",
                cpu: "MOS 6507 @ 1.19 MHz",
                video: "TIA — 40-block playfield, 2 players, 2 missiles, 1 ball (no framebuffer)",
                audio: "TIA — 2-channel 5-bit polynomial tone & noise",
                story: "The Atari 2600 brought interchangeable ROM cartridges into millions of living rooms. With only 128 bytes of internal RAM and no video framebuffer, programmers had to 'race the beam'—updating color and sprite registers scanline by scanline as the TV electron gun drew the screen.",
                preview_note: "Ultra-chunky 4:1 playfield bars, minimal 2:1 hero silhouettes, Pitfall-inspired earth tones, and raw TIA buzz audio.",
            },
            Self::Atari800 => EraProfile {
                era: "8-Bit Home Computer Pioneer (1979–1992)",
                cpu: "MOS 6502 @ 1.79 MHz",
                video: "ANTIC + GTIA — 128 colors, hardware scrolling, 4 players + 4 missiles",
                audio: "POKEY — 4-channel programmable square & distortion",
                story: "Designed by Jay Miner's team at Atari, the Atari 800 introduced dedicated custom graphics and sound coprocessors years before the NES. Its Display List coprocessor (ANTIC) let developers mix graphics modes and swap palettes mid-screen on any scanline.",
                preview_note: "Authentic 2:1 double-wide ANTIC Mode 4 multicolor pixels, warm amber/turquoise GTIA palette, CRT border, and punchy POKEY tones.",
            },
            Self::C64 => EraProfile {
                era: "8-Bit Home Computer Boom (1982–1994)",
                cpu: "MOS 6510 @ 1.02 MHz",
                video: "VIC-II — 16 fixed colors, 8 hardware sprites (24×21), raster IRQs",
                audio: "SID 6581/8580 — 3-voice analog-filtered synthesizer",
                story: "The best-selling single computer model in history, the Commodore 64 paired 64 KB of RAM with the legendary SID sound chip and VIC-II graphics. Clever programmers multiplexed its 8 hardware sprites across raster interrupts to fill the screen with arcade-grade action.",
                preview_note: "Classic Pepto 16-color VIC-II blues, 2:1 chunky multicolor pixels, iconic light-blue overscan border, and resonant low-pass SID synth.",
            },
            Self::ZxSpectrum => EraProfile {
                era: "British 8-Bit Microcomputer Revolution (1982–1992)",
                cpu: "Zilog Z80A @ 3.5 MHz",
                video: "ULA — 256×192 bitmap, 8 colors × 2 brightness (2 colors per 8×8 cell)",
                audio: "1-bit ULA Beeper (later 128K added AY-3-8912 3-ch PSG)",
                story: "Affordable, compact, and endlessly hackable, Sinclair's ZX Spectrum launched the UK games industry from bedroom coders. Its signature high-contrast electric colors and 8×8 attribute cells gave Spectrum games an unmistakable graphic punch.",
                preview_note: "Pure-black backdrop with vivid Sinclair cyan, yellow, and magenta, plus crisp nasal 1-bit ULA Beeper pulse audio.",
            },
            Self::Nes => EraProfile {
                era: "3rd Generation • 8-Bit Console Revival (1983–1995)",
                cpu: "Ricoh 2A03 (6502) @ 1.79 MHz",
                video: "2C02 PPU — 256×240, 64 sprites, smooth hardware tile scrolling",
                audio: "2A03 APU — 2 pulse, 1 triangle, 1 noise, 1 DPCM sample channel",
                story: "Following the 1983 North American crash, the Famicom/NES standardized smooth 60 FPS tile scrolling, tight D-pad platforming, and cartridge mappers that expanded graphics and memory over a decade of hits.",
                preview_note: "Crisp 8×8 2bpp tiles, strict 3-color sub-palettes, animated OAM sprites, and classic pulse-lead + triangle-bass 2A03 chiptune.",
            },
            Self::Amiga => EraProfile {
                era: "16-Bit Multimedia Computer Era (1985–1994)",
                cpu: "Motorola 68000 @ 7.16 MHz",
                video: "OCS/ECS — 4,096-color palette, Copper coprocessor, hardware Blitter",
                audio: "Paula — 4-channel 8-bit DMA stereo PCM samples",
                story: "Another breakthrough from Jay Miner, the Amiga stunned the 1985 computer world with preemptive multitasking, 4-channel sampled stereo audio, and a Copper coprocessor that painted rainbow gradients behind games for free.",
                preview_note: "Signature horizontal Copper-bar sky bands, 4bpp shaded sprites, and warm Paula-style multi-channel music with harmony and drums.",
            },
            Self::Sms => EraProfile {
                era: "3rd Generation • Sega's 8-Bit Challenger (1985–1996)",
                cpu: "Zilog Z80A @ 3.58 MHz",
                video: "YM2602 VDP — 256×192, 4bpp (15 colors/tile!) from 64-color RGB",
                audio: "SN76489 PSG — 3 square + 1 noise (FM add-on in Japan)",
                story: "Sega's Mark III / Master System boasted 4bpp color depth—four times the colors per tile of the NES—producing bright, saturated arcade conversions and huge popularity across Europe and Brazil well into the 1990s.",
                preview_note: "Saturated 6-bit RGB colors, 4bpp shaded sprites, and crisp all-square SN76489 PSG melodies.",
            },
            Self::Atari7800 => EraProfile {
                era: "3rd Generation • Arcade Sprite Specialist (1986–1992)",
                cpu: "Atari SALLY 6502C @ 1.79 MHz",
                video: "MARIA — 320×240/160×240 display-list engine, 100+ sprites",
                audio: "TIA (2-ch) + optional on-cartridge POKEY (4-ch)",
                story: "Built to be backward-compatible with Atari 2600 cartridges while rivaling the NES, the 7800's MARIA chip could push huge numbers of arcade sprites simultaneously—making it a powerhouse for shooters and classic arcade ports.",
                preview_note: "Wide 320×240 MARIA viewport with vibrant cobalt/gold palettes and punchy POKEY audio.",
            },
            Self::Pce => EraProfile {
                era: "4th Generation • Compact 16-Bit Graphics (1987–1994)",
                cpu: "Hudson HuC6280 @ 7.16 MHz",
                video: "HuC6270 VDC — 512 colors, 64 large sprites, 16-bit VRAM",
                audio: "6-channel programmable wavetable PSG",
                story: "Tiny enough to fit in one hand, NEC & Hudson's PC Engine (TurboGrafx-16) kicked off the 16-bit graphics era in Japan, pioneering credit-card HuCards and the first console CD-ROM add-on.",
                preview_note: "Vivid 9-bit emerald & coral palette, 4bpp shaded sprites, and full 4-channel HuC6280 wavetable arrangements.",
            },
            Self::Genesis => EraProfile {
                era: "4th Generation • 16-Bit Console Wars (1988–1997)",
                cpu: "Motorola 68000 @ 7.67 MHz + Z80 audio coprocessor",
                video: "VDP — 320×224 widescreen, 2 scrolling BG layers, 80 sprites",
                audio: "Yamaha YM2612 6-ch FM synth + SN76489 PSG",
                story: "Sega's Mega Drive / Genesis brought true arcade 68000 speed home—famous for 'Blast Processing', wide 320px action screens, dual-layer parallax, and the unmistakable gritty punch of Yamaha FM synthesis.",
                preview_note: "Expanded 40-tile (320px) widescreen rooms, parallax cavern backdrop, 5-color shaded sprites, and dry punchy YM2612 FM bass & drums.",
            },
            Self::Gb => EraProfile {
                era: "4th Generation • Handheld Revolution (1989–2003)",
                cpu: "Sharp SM83 (Z80-like) @ 4.19 MHz",
                video: "DMG LCD — 160×144, 4 olive-green shades, 40 sprites",
                audio: "4-channel stereo DMG PSG (2 pulse, 1 wave, 1 noise)",
                story: "Gunpei Yokoi's 'lateral thinking with withered technology' prioritized 15+ hours of AA battery life and pocket durability over color, turning Tetris and Pokémon into a global portable phenomenon.",
                preview_note: "Authentic 160×144 follow-camera viewport, 4-shade olive DMG dot-matrix LCD grid, compact HUD, and crisp DMG pulse audio.",
            },
            Self::Gg => EraProfile {
                era: "4th Generation • Backlit Color Handheld (1990–1997)",
                cpu: "Zilog Z80 @ 3.58 MHz",
                video: "Backlit TFT LCD — 160×144, 4,096-color palette (Master System core)",
                audio: "SN76489 stereo PSG",
                story: "Essentially a pocket-sized Sega Master System with a backlit color screen and a 4,096-color palette, the Game Gear delivered bright living-room visuals on the go—at the cost of six AA batteries.",
                preview_note: "160×144 follow-camera viewport, vibrant 4bpp backlit handheld sprites, subtle LCD grid, and crisp Sega PSG music.",
            },
            Self::Neogeo => EraProfile {
                era: "4th Generation • Arcade Hardware at Home (1990–2004)",
                cpu: "Motorola 68000 @ 12 MHz + Z80 @ 4 MHz",
                video: "LSPC — 320×224, 380 hardware sprites, 4,096 simultaneous colors",
                audio: "Yamaha YM2610 — 4-ch FM, 3-ch SSG, 7-ch ADPCM samples",
                story: "SNK's Neo Geo put identical arcade MVS hardware directly into a home console with massive multi-megabit cartridges—defining 1990s 2D fighters and run-and-gun shooters for 14 years.",
                preview_note: "High-contrast arcade twilight palette, 320px widescreen framing, parallax cavern depth, and punchy YM2610 FM music.",
            },
            Self::Snes => EraProfile {
                era: "4th Generation • 16-Bit Art & Audio Masterpiece (1990–1999)",
                cpu: "Ricoh 5A22 (65c816) @ 3.58 MHz",
                video: "S-PPU — 32,768 colors, 4 BG layers, Mode 7 scaling/rotation, 128 sprites",
                audio: "Sony SPC700 / S-DSP — 8-ch ADPCM wavetable + hardware echo",
                story: "Nintendo's Super Famicom / SNES paired lush 15-bit color palettes, multi-layer transparency, and Mode 7 scaling with Ken Kutaragi's Sony SPC700 sound chip—giving 16-bit RPGs and platformers orchestral, reverb-kissed soundtracks.",
                preview_note: "Deep indigo parallax cavern, beveled 16-bit bricks, 5-color shaded sprites, and warm SPC700 synth with subtle S-DSP echo.",
            },
            Self::Gbc => EraProfile {
                era: "5th Generation • Color Pocket Upgrade (1998–2003)",
                cpu: "Sharp SM83 @ 8.38 MHz (double-speed mode)",
                video: "Reflective TFT LCD — 160×144, 56 colors on screen from 32,768",
                audio: "4-channel DMG PSG",
                story: "Doubling the original Game Boy's CPU speed and adding 15-bit color palettes while keeping full backward compatibility, the Game Boy Color extended the Game Boy dynasty into the late 1990s.",
                preview_note: "160×144 follow-camera color handheld view with crisp sub-pixel LCD grid and bright 8-bit chiptune.",
            },
            Self::Gba => EraProfile {
                era: "6th Generation • 32-Bit Portable SNES (2001–2008)",
                cpu: "ARM7TDMI (32-bit) @ 16.78 MHz",
                video: "240×160 widescreen LCD — 4 BG layers, 128 sprites, hardware affine",
                audio: "2× 8-bit DMA PCM channels + legacy Game Boy PSG",
                story: "Putting 32-bit ARM power into a pocketable 3:2 widescreen handheld, the Game Boy Advance became the golden-age home for 2D pixel art, delivering SNES-class (and beyond) platformers and RPGs anywhere.",
                preview_note: "240×160 widescreen follow-camera, vibrant azure parallax cavern, 16-bit shaded sprites, and full 4-channel PCM arrangement.",
            },
        }
    }

    pub fn default_rom_extension(self) -> &'static str {
        match self {
            Self::Nes => "nes",
            Self::Genesis => "bin",
            Self::Snes => "sfc",
            Self::Atari2600 => "a26",
            Self::C64 => "prg",
            Self::Pce => "pce",
            Self::Atari7800 => "a78",
            Self::Atari800 => "xex",
            Self::ZxSpectrum => "tap",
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
            "a26" => Some(Self::Atari2600),
            "prg" | "d64" => Some(Self::C64),
            "pce" => Some(Self::Pce),
            "a78" => Some(Self::Atari7800),
            "xex" | "atr" => Some(Self::Atari800),
            "tap" | "tzx" | "sna" => Some(Self::ZxSpectrum),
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
            Self::Atari2600 => HardwareBudget {
                screen_width: 160,
                screen_height: 192,
                max_colors_per_palette: 3,
                max_hardware_sprites: 5,
                max_bg_tiles_per_bank: 64,
                max_sprite_tiles_per_bank: 64,
                bg_layers: 1,
                work_ram_bytes: 2 * 1024,
            },
            Self::ZxSpectrum => HardwareBudget {
                screen_width: 256,
                screen_height: 192,
                max_colors_per_palette: 3,
                max_hardware_sprites: 32,
                max_bg_tiles_per_bank: 256,
                max_sprite_tiles_per_bank: 256,
                bg_layers: 1,
                work_ram_bytes: 48 * 1024,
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
