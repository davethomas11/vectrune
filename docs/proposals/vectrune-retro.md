# Vectrune Retro (`vectrune retro`) Specification

Status: Complete (14 Chipsets, `@Target` & Scoped Overrides, Multi-Track Music, `retro-web` & `retro-web-emu`)
Targets: NES (`nes`), Genesis (`genesis`), SNES (`snes`), C64 (`c64`), PC Engine (`pce`), Atari 7800 (`atari7800`), Atari 800 (`atari800`), Game Boy (`gb`), Game Boy Color (`gbc`), Master System (`sms`), Game Gear (`gg`), GBA (`gba`), Neo Geo (`neogeo`), Amiga (`amiga`)

## 1. Overview

`vectrune retro` compiles declarative `.rune` games (`@App type = retro`) into authentic, playable ROMs for classic 8-bit and 16-bit console hardware:

```sh
vectrune retro check ./mygame.rune
vectrune retro build ./mygame.rune --chipset nes -o mygame.nes
vectrune retro build ./mygame.rune --chipset genesis -o mygame.bin
vectrune retro build ./mygame.rune --chipset snes -o mygame.sfc
vectrune retro run ./mygame.nes
vectrune retro toolchain status
vectrune retro toolchain install nes
vectrune retro emulators
```

A single `.rune` project declares which consoles it supports:

```rune
@App
name = Cavern Hop
type = retro
supported = [nes, genesis]
region = ntsc
```

`vectrune retro check` validates the project against the **strictest hardware budget** across every chipset listed in `supported`, so one source file can compile cleanly for all declared consoles while allowing 16-bit-only enhancements (such as secondary parallax layers or extra buttons) to degrade gracefully when targeting NES.

---

## 2. Reusing Existing Vectrune Engines

`vectrune retro` intentionally leans on existing Vectrune modules rather than duplicating parsers or formats:

| Source Module | Reused Capability |
|---|---|
| `src/apps/pixel/mod.rs` | `pixel::assets(doc)` for `@Palette/<name>`, character-grid `@Sprite/<name>`, and `@Animation/<name>` indexed pixel compilation. |
| `src/apps/rune_web/parser.rs` & `ast.rs` | `@Music/<name>` (`type = 8bit`), `@Sound/<name>`, and bounded `@Logic/<name>` parsing. |
| `src/cli/vectormetal.rs` & `src/cli/spinner.rs` | Build-progress spinner and C-lowering + external cross-compiler invocation pattern. |
| `src/apps/pixel3d/` | `@Map` `legend` + ASCII `grid:` convention (adapted to 2D tilemaps in `@Room`). |

### Disallowed Sections in `type = retro`
Web, GPU/3D, and dynamic server sections are rejected at `check` time with clear diagnostics:
`@Page`, `@Style`, `@Frontend`, `@Canvas2D`, `@Shader`, `@Pipeline`, `@Pass`, `@Buffer`, `@Window`, `@Model`, `@Mesh`, `@Ascii3D`, `@Voice`, `@AudioEffects`, `@DataSource`, `@Memory`, `@Websocket`, `@Route`.

---

## 3. Declarative `@Sections`

### Existing Sections Kept
- **`@App`**: `name`, `type = retro`, `supported = [nes, genesis, snes]`, optional `region = ntsc | pal`, optional `mapper = nrom | uxrom | mmc1 | mmc3`.
- **`@Palette/<name>`**: `colors = { ".": "transparent", ... }` — quantized to each chipset's master palette at build time.
- **`@Sprite/<name>[/frame]`**: `palette`, `size = [w, h]`, `pixels:` — sliced into 8×8 hardware tiles with automatic deduplication and metasprite tables.
- **`@Animation/<name>`**: `frames = [...]`, `fps = N`.
- **`@Controls/<name>`**: Classic gamepad bindings (`up`, `down`, `left`, `right`, `a`, `b`, `start`, `select`; plus `c`, `x`, `y`, `l`, `r` when NES is not in `supported`).
- **`@Music/<name>`**: `type = 8bit`, `tempo`, `loop`, `lead:`, `bass:`, `drums:` (and optional `harmony:`).
- **`@Sound/<name>`**: `wave = square | triangle | noise | sawtooth`, `freq`, `duration`, `sequence`.
- **`@Scene/<name>`**: `start = <menu-or-room>`, optional `logic = <name>`, `controls = <name>`.
- **`@Logic/<name>`**: Optional escape hatch restricted to bounded integer / 8.8 fixed-point statements (no heap, no floats, no dynamic strings).

### New Retro-Native Sections
- **`@Tile/<name>`**: 8×8 or 16×16 background tile with `palette`, `pixels:`, and declarative physics flags (`solid`, `one_way`, `hazard`, `ladder`, `water`, `breakable`).
- **`@Room/<name>`**: Level/screen with `scroll = none | horizontal | vertical | free`, `hud`, `music`, `legend = { ... }`, `grid:`, optional `exits:` and `parallax:`.
- **`@Actor/<name>`**: Entity blueprint with `sprite`, `behavior` (`platformer_player`, `topdown_player`, `shooter_player`, `patrol`, `chase`, `bounce`, `projectile`, `collectible`, `npc`), `hitbox = [w, h]`, `speed`, `gravity`, `jump`, `hp`, `max_instances`.
- **`@Rule/<name>`**: Declarative collision and event rules (`when <actor> touches <actor|tile>:`, `when <actor> stomps <actor>:`, with actions like `add score 10`, `damage player 1`, `play <sfx>`, `destroy other`, `bounce player`, `respawn`, `goto <room>`).
- **`@Hud/<name>`**: Fixed tile-row status bar (`position = top | bottom`, `font = retro_8x8`, `slots:` for `left`, `center`, `right`). Compiles to NES sprite-0 split, Genesis Window plane, or SNES BG3.
- **`@Menu/<name>`**: Title / pause / game-over screen (`title`, `subtitle`, `cursor`, `music`, `items:` mapping labels to rooms or commands).
- **`@Dialog/<name>`**: Lightweight tile-box dialogue with `speaker`, optional `portrait`, `sfx`, and `lines:`.
- **`@Font/<name>`** *(optional)*: Custom 8×8 bitmap font (defaults to built-in `retro_8x8`).
- **`@Save`** *(optional)*: Battery-backed cartridge SRAM fields (`fields = [level, high_score]`).

---

## 4. Hardware Budgets Enforced by `vectrune retro check`

| Constraint | NES (`nes`) | Genesis (`genesis`) | SNES (`snes`) |
|---|---|---|---|
| Resolution (NTSC) | 256×240 (32×30 tiles) | 320×224 (40×28 tiles) | 256×224 (32×28 tiles) |
| Colors per sub-palette (excl. transparent) | 3 (4 total) | 15 (16 total) | 15 (16 total) |
| Max hardware sprites (OAM) | 64 | 80 | 128 |
| Max sprite size (hardware unit) | 8×8 (metasprites auto-sliced) | up to 32×32 | up to 64×64 |
| Background layers | 1 | 2 (+ Window) | 3 (Mode 1) |
| Audio channels | 2 Pulse + 1 Tri + 1 Noise | 6 FM + 4 PSG | 8 ADPCM (SPC700) |
| Work RAM | 2 KB | 64 KB | 128 KB |

---

## 5. Toolchain Management & Missing-Toolchain Diagnostics

Target toolchains are stored under `~/.vectrune/toolchains/<chipset>/` (or detected from `PATH` / environment variables):

- **NES (`nes`)**: `llvm-mos` (`mos-nes-nrom-clang`, `mos-nes-mmc1-clang`, etc.) — **auto-installable via `vectrune retro toolchain install nes`** (downloads official GitHub release archive for macOS/Linux/Windows into `~/.vectrune/toolchains/llvm-mos/`), with `cc65` (`cl65`) also detected as a fallback.
- **Genesis (`genesis`)**: `SGDK` (`$GDK` + `m68k-elf-gcc` or Docker/Marsdev) — detected automatically, with step-by-step OS install instructions via `vectrune retro toolchain install genesis`.
- **SNES (`snes`)**: `PVSnesLib` (`$PVSNESLIB_HOME` + `816-tcc` + `wla-65816`) — detected automatically, with step-by-step OS install instructions via `vectrune retro toolchain install snes`.

When `vectrune retro build --chipset <target>` runs without the required toolchain installed, Vectrune stops cleanly and prints:
1. Which binary/SDK was looked for (and where).
2. The exact `vectrune retro toolchain install <target>` command.
3. Manual install instructions and environment variables (`VECTRUNE_LLVM_MOS`, `GDK`, `PVSNESLIB_HOME`).

---

## 6. ROM Playback & Emulator Integration

`vectrune retro emulators` scans for installed emulators and prints OS-specific install recommendations for any missing chipset:

| Chipset | Recommended Emulators (in detection order) |
|---|---|
| **`nes`** | **Mesen** (best accuracy + debugger), **FCEUX**, **ares**, **RetroArch** (`mesen` / `nestopia` / `fceumm` cores) |
| **`genesis`** | **BlastEm** (cycle-accurate), **ares**, **RetroArch** (`genesis_plus_gx` core) |
| **`snes`** | **Mesen**, **ares**, **bsnes**, **Snes9x**, **RetroArch** (`bsnes` / `snes9x` cores) |

`vectrune retro run <file.nes|file.bin|file.sfc|game.rune> [--chipset ...] [--emulator ...]` detects the chipset from the ROM extension (or builds `.rune` first), locates an installed emulator, and launches the ROM directly. If no emulator is found, it prints tailored install commands (Homebrew on macOS, `apt`/`flatpak` on Linux, `winget`/URLs on Windows).

---

## 7. Directory Layout

```text
docs/proposals/vectrune-retro.md        # This specification
src/apps/retro/
  mod.rs                                # RetroSpec, section parser, hardware budget validator
  chipset.rs                            # Chipset definitions & hardware limits (nes, genesis, snes)
  assets.rs                             # Tile/Sprite/Palette compilation (reusing pixel::assets)
  toolchain.rs                          # Toolchain detection, llvm-mos installer, install guides
  emulator.rs                           # Emulator detection, launch, and install recommendations
src/cli/retro.rs                        # `vectrune retro` CLI subcommands
runtime/retro/
  README.md                             # Shared C HAL contract
  nes/                                  # NES C HAL (llvm-mos / cc65)
  genesis/                              # Genesis C HAL (SGDK)
  snes/                                 # SNES C HAL (PVSnesLib)
examples/games/retro/
  cavern_hop/                           # Starter multi-chipset retro game + LICENSE notice
tests/retro_cli.rs                      # Unit & CLI integration tests
```

---

## 8. Phased Rollout

1. **Phase 1 (Complete):** Spec doc, directory layout, `src/apps/retro/` parser & multi-chipset hardware budget validator (reusing `pixel::assets`), `vectrune retro check`, `vectrune retro build` preflight & missing-toolchain diagnostics, `vectrune retro toolchain status|install` (with interactive Yes/No gates, clickable repo/release links, SHA-256 verification, and path-traversal checks), `vectrune retro emulators`, `vectrune retro run`, example game, and tests.
2. **Phase 2 (Complete):** NES asset compiler (`src/apps/retro/nes_assets.rs`) emitting NTSC 2C02 quantized palettes, 8KB 2bpp planar CHR-ROM with embedded `font8x8` ASCII glyphs, nametables, attributes, collision grids, spawns, actors, rules, HUDs, menus, and 2A03 SFX tables.
3. **Phase 3 (Complete):** NES C HAL (`runtime/retro/nes/retro_hal_nes.c`) + C codegen (`src/apps/retro/nes_codegen.rs`) with `--emit-c <dir>` inspection and `llvm-mos` (`mos-nes-nrom-clang -Os`) iNES ROM build & `NES\x1a` header verification.
4. **Phase 4 (Complete):** Genesis (`SGDK`) 9-bit BGR + 4bpp packed-nibble encoder & HAL, SNES (`PVSnesLib`) 15-bit BGR555 + 4bpp planar encoder & HAL, Tier 1 (`c64`, `pce`, `atari7800`, `atari800`), Tier 2 (`gb`, `gbc`, `sms`, `gg` via `GBDK-2020`), Tier 3 (`gba`, `neogeo`, `amiga`), `@Target` & scoped `@Palette`/`@Hud` overrides, multi-track `@Music`, `retro-web` AOT preview, `retro-web-emu` WebAssembly runner, and `knowledge/runtime/retro.md`.
