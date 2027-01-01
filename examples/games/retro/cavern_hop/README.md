# Cavern Hop (Vectrune Retro Example)

A 3-level declarative retro platformer targeting **NES**, **Game Boy**,
**Game Boy Color**, and **Sega Genesis** from one modular `.rune` codebase.

## Project Files

- `cavern_hop.rune` — `@App`, `@Target/*` per-console setups, `@Scene/main`, and imports.
- `art.rune` — `@Palette/*` (base + `/gb` & `/genesis` overrides), `@Tile/*`, `@Sprite/*`, `@Animation/*`.
- `actors.rune` — `@Actor/*` (configurable jump, gravity, patrol, invulnerability, SFX), `@Rule/gameplay`, `@Hud/*`.
- `music.rune` — `@Sound/*` and 4 distinct `@Music` tracks (`title_theme`, `cave_theme`, `gameover_theme`, `victory_theme`).
- `rooms.rune` — 3 levels (`level_1`, `level_2`, `level_3`) plus `title`, `gameover`, and `victory` screens. Each level also has a 20x10 `/atari2600` version for the 4 KB cartridge.

## Commands

```sh
# Check budgets, target setups, and scoped overrides
vectrune retro check examples/games/retro/cavern_hop/cavern_hop.rune

# Build & play NES ROM in a native emulator (Mesen / FCEUX / ares)
vectrune retro toolchain install nes
vectrune retro emulators install mesen
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset nes -o /tmp/cavern_hop.nes --force
vectrune retro run /tmp/cavern_hop.nes

# Play the compiled NES ROM in your browser via WebAssembly (retro-web-emu)
vectrune retro run /tmp/cavern_hop.nes --web --cdn

# Instant zero-toolchain AOT browser preview with live chipset switcher (retro-web)
vectrune examples/games/retro/cavern_hop/cavern_hop.rune -o web
```

## License

This standalone game example is covered by the Vectrune Games Source-Available
License ([`examples/games/LICENSE.txt`](../../LICENSE.txt)).
