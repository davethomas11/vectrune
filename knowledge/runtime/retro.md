# Vectrune Retro (`@App type = retro`)

`vectrune retro` compiles declarative `.rune` games into classic console ROMs
for **NES** (`nes`), **Sega Genesis / Mega Drive** (`genesis`), and
**Super Nintendo** (`snes`) from a single source file.

Runnable starter game: [`examples/games/retro/cavern_hop/cavern_hop.rune`](../../examples/games/retro/cavern_hop/cavern_hop.rune).

## Quick Commands

```sh
vectrune retro check examples/games/retro/cavern_hop/cavern_hop.rune
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset nes -o cavern_hop.nes
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset genesis -o cavern_hop.bin
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset snes -o cavern_hop.sfc
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset nes --emit-c /tmp/cavern_c
vectrune retro run cavern_hop.nes
```

## Toolchains & Emulators

```sh
vectrune retro toolchain status
vectrune retro toolchain install nes            # Interactive Yes/No gates + repo/release inspection + SHA-256
vectrune retro toolchain install nes --latest
vectrune retro toolchain install nes --version <TAG> --sha256 <64-CHAR-HEX>
vectrune retro emulators
```

- **Core**: **NES** (`nes`, `llvm-mos`), **Sega Genesis** (`genesis`, `SGDK`), **SNES** (`snes`, `PVSnesLib`).
- **Tier 1 (`llvm-mos`, zero extra compiler)**: **Commodore 64** (`c64` → `.prg`), **PC Engine** (`pce` → `.pce`), **Atari 7800** (`atari7800` → `.a78`), **Atari 800/XL/XE** (`atari800` → `.xex`).
- **Tier 2 (`GBDK-2020`, installable via `vectrune retro toolchain install gb`)**: **Game Boy** (`gb` → `.gb`), **Game Boy Color** (`gbc` → `.gbc`), **Sega Master System** (`sms` → `.sms`), **Game Gear** (`gg` → `.gg`).
- **Tier 3 (ARM7 / 68000)**: **Game Boy Advance** (`gba` → `.gba`, `devkitARM`), **Neo Geo** (`neogeo` → `.neo`, `NGDevKit`), **Commodore Amiga** (`amiga` → `.adf`, `Amiga GCC`).
- **Emulators**: Detects **Mesen**, **ares**, **FCEUX**, **BlastEm**, **SameBoy**, **mGBA**, **VICE**, **Atari800**, **FS-UAE**, **Snes9x**, and **RetroArch**, and prints OS-specific install commands when none are installed.

## Declarative Sections

Reuses `@Palette`, `@Sprite`, `@Animation`, `@Controls`, `@Music`, `@Sound`, and `@Scene`, and adds:
- `@Tile/<name>` (`solid`, `hazard`, `one_way`, `ladder`, `water`, `breakable`)
- `@Room/<name>` (`scroll`, `hud`, `music`, `legend`, `grid:`)
- `@Actor/<name>` (`sprite`, `behavior`, `hitbox`, `speed`, `gravity`, `jump`, `hp`, `max_instances`)
- `@Rule/<name>` (`when <actor> touches <actor|tile>:`)
- `@Hud/<name>` (`position`, `font`, `slots:`)
- `@Menu/<name>` (`title`, `subtitle`, `music`, `items:`)
- `@Target/<chipset|8bit|16bit|handheld>` — per-architecture launch & hardware setup (`mapper`, `cartridge`, `double_speed`, `shades`, `hud_mode`, `camera`, `parallax`, `audio`, `border`). Exact `@Target/<chipset>` overrides family groups (`8bit`, `16bit`, `handheld`).
- Scoped overrides (`@Palette/<name>/<chipset>`, `@Hud/<name>/<chipset>`) — hand-tune palettes or compact HUDs per console; each override is validated against its own target chipset’s hardware budget.

`vectrune retro check` enforces the strictest hardware budget across every
chipset listed in `@App supported = [...]`.

Source: `src/apps/retro/`, `src/cli/retro.rs`, `runtime/retro/`, `tests/retro_cli.rs`.
