# Vectrune Retro (`@App type = retro`)

`vectrune retro` compiles declarative `.rune` games into playable ROMs across
**14 classic 8-bit and 16-bit console and computer architectures**, plus two
browser preview engines (`retro-web` AOT HTML5 and `retro-web-emu` WebAssembly).

Modular 3-level starter game:
[`examples/games/retro/cavern_hop/cavern_hop.rune`](../../examples/games/retro/cavern_hop/cavern_hop.rune).

## Supported Architectures

| Tier | Chipsets (`--chipset`) | Output | Toolchain |
|---|---|---|---|
| **Core** | `nes`, `genesis`, `snes` | `.nes`, `.bin`, `.sfc` | `llvm-mos` (`install nes`), `SGDK` (`install genesis`), `PVSnesLib` (`install snes`) |
| **Tier 1** | `c64`, `pce`, `atari7800`, `atari800` | `.prg`, `.pce`, `.a78`, `.xex` | `llvm-mos` (shared with NES) |
| **Tier 2** | `gb`, `gbc`, `sms`, `gg` | `.gb`, `.gbc`, `.sms`, `.gg` | `GBDK-2020` (`install gb`) |
| **Tier 3** | `gba`, `neogeo`, `amiga` | `.gba`, `.neo`, `.adf` | `arm-none-eabi-gcc` / `devkitARM`, `NGDevKit`, `Amiga GCC` |

## Commands

```sh
# Validate assets, multi-chipset hardware budgets, viewport, and Work RAM
vectrune retro check examples/games/retro/cavern_hop/cavern_hop.rune

# Compile ROMs (or inspect generated C/CHR/tilemaps with --emit-c)
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset nes -o cavern_hop.nes
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset gbc -o cavern_hop.gbc
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset nes --emit-c /tmp/cavern_c

# Native emulator playback
vectrune retro run cavern_hop.nes

# Phase 1 Web Preview (retro-web): zero-toolchain AOT HTML5 with live chipset switcher
vectrune examples/games/retro/cavern_hop/cavern_hop.rune -o web
vectrune examples/games/retro/cavern_hop/cavern_hop.rune -o html > cavern_hop.html
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset gb -o cavern_gb.html

# Phase 2 Web Preview (retro-web-emu): run real compiled ROMs in browser via WebAssembly
vectrune retro emulators install-web
vectrune retro run cavern_hop.nes --web             # offline via ~/.vectrune/web-emus
vectrune retro run cavern_hop.nes --web --cdn       # instant via cdn.emulatorjs.org
vectrune retro build examples/games/retro/cavern_hop/cavern_hop.rune --chipset nes -o web-emu
```

The emulator page lists its keys under the game. **⚙ CONTROLS** rebinds keys and gamepad buttons,
and each console remembers its own set in the browser. Space is the main action button on every
console, and so is the bottom face button of a gamepad.

Both web players take a gamepad through the browser's Gamepad API, with the D-pad and the left
stick for movement. Press any button once after connecting it, because browsers hide a gamepad
until then. Rebind it in the GAMEPAD column of the settings (**⚙** in the web preview). Every
connected gamepad plays as player 1. The shared code is `runtime/rune-web/src/retro/gamepad.js`.
The emulator page still needs a click on **Start Game**, which a gamepad press cannot replace in
Safari.

## Toolchains & Emulators

```sh
vectrune retro toolchain list                       # alias: status
vectrune retro toolchain install nes                # llvm-mos (NES, C64, PCE, Atari 7800/800)
vectrune retro toolchain install gb                 # GBDK-2020 (GB, GBC, SMS, GG)
vectrune retro toolchain install snes               # PVSnesLib (SNES)
vectrune retro toolchain install genesis            # SGDK (Sega Genesis / Mega Drive)
vectrune retro toolchain install nes --version <TAG> --sha256 <64-CHAR-HEX>

vectrune retro emulators list                       # alias: status
vectrune retro emulators install mesen              # GitHub release + SHA-256 + macOS SDL2 check
vectrune retro emulators install ares               # Homebrew / Flatpak / winget
vectrune retro emulators install-web                # Local EmulatorJS WASM bundle
```

Every automated installer prints the upstream repository, clickable release/homepage
link, exact download URL or package-manager command, SHA-256 digest (for archives),
archive path-traversal checks, and interactive `[y/N]` confirmation gates (`-y` for CI).

## Declarative Sections

`type = retro` reuses `@Palette`, `@Sprite`, `@Animation`, `@Sound`, `@Music`,
`@Controls`, and `@Scene`, and adds:

- **`@Tile/<name>`**: 8×8 or 16×16 background tile with `solid`, `hazard`, `one_way`, `ladder`, `water`, `breakable`. `top = <tile>` and `bottom = <tile>` name the tile to show where a different tile begins above or below, so a pond gets its shore and a roof its house front without touching the map (in `.pixelz`: `tile roof town solid bottom=house_front : …`). An edge tile counts as solid, water, and so on like the tile it ends.
- **Art for each console**: draw a tile or sprite in 3 colors for the NES, and again as `<name>/16bit` with up to 15. Every other console starts from the rich drawing, in its ROM and in the web preview, and keeps as many colors as its hardware allows (`src/apps/retro/console_art.rs`). Add `<name>/<chipset>` to draw one console's version by hand, and `@Palette/<name>/nes` to choose the NES colors yourself. A game with more than four palettes gets four for tiles and four for sprites; with four or fewer they share. On the NES, 2×2 blocks of tiles share a palette, so two palettes with the same brightest color blend where they meet.
- **`@Room/<name>`**: Level grid with `scroll`, `hud`, `music`, `legend`, `grid:`.
- **`@Actor/<name>`**: Entity blueprint with `sprite`, `behavior` (`platformer_player`, `topdown_player`, `patrol`, `collectible`, `bounce`, ...), `hitbox`, `speed`, `gravity`, `gravity_interval`, `max_fall`, `jump`, `jump_sfx`, `hp`, `invuln_ticks`, `max_instances`. Sprite and RAM budgets count the actors placed in the busiest room, plus actors no room places (projectiles, drops).
- **`@Rule/<name>`**: Declarative triggers (`when <actor> touches <actor|tile>:`) with actions `add score`, `damage`, `play`, `destroy other`, `bounce`, `respawn`, `goto`, `next_level`.
- **`@Hud/<name>`**: Status bar (`position`, `font`, `slots:`).
- **`@Menu/<name>`**: Title, Game Over, and Victory screens (`title`, `subtitle`, `music`, `items:`), wired via `@Scene` `start`, `gameover`, `victory`.
- **`@Target/<chipset|8bit|16bit|handheld>`**: Per-architecture launch & hardware setups (`mapper`, `cartridge`, `double_speed`, `shades`, `hud_mode`, `camera`, `parallax`, `audio`, `border`, `music_volume`, `music_duty`, `btn_1`, `btn_2`, `menu_button`, `pause_button`, `swap_ab`). Exact `@Target/<chipset>` overrides family groups.
- **Scoped overrides (`@Palette/<name>/<chipset>`, `@Hud/<name>/<chipset>`)**: Hand-tuned per-console palettes or compact HUDs; each override is validated against its own target chipset’s hardware budget.
- **`@Words/rpg`**: The lines the RPG engine says by itself, on the web and on consoles: `battle_start`, `battle_lost`, `party_hit` (needs `{name}` and `{skill}`), `friend_joins` and `new_job` (need `{name}`), and `change_job`. Each has a plain default. A party member's `hit_word` (default `HITS`) is the verb for a plain attack, and a text adventure's `exit_text` (default `CONTINUE`) labels the button that leaves it. An `@Actor` in an RPG can set `idle = still | float | glow` for the web preview; people breathe and doors glow without it.
- **Declarative Top-Down RPG sections** (`@Skill/<id>`, `@Job/<id>`, `@Party/<id>`, `@Item/<id>`, `@Shop/<id>`, `@Enemy/<id>`, `@Encounter/<id>`, `@Dialog/<id>`): Reusable FF5-style job system with job mastery, job-geared equipment (`kind = weapon | armor | accessory`, `jobs = [...]`, `price`), BUY/SELL shops (`open_shop`), party recruitment, retro dialog boxes, room warps (`warp`, `warp_x`, `warp_y`), encounter tiles (`encounter = true`), and Active ATB battles. A dialog can hand over to `alt_dialog` once its `set_flag` is set, while `requires_flag` is missing, or with `until_flag = <flag>` (two flags join with `or`); alternates can chain, so a character can step through a story. A `next_step:` list adds one hint to a dialog, the first whose flag is not set yet: `"HINT" -> flag`, with an optional last line without an arrow for when everything is done. `art = <@Picture id>` shows a dialog as a cut scene. In the web preview, an enemy can be guarded by a story clue: set `guard_item = <item id>` (used from ITEM in battle, never consumed) or `guard_flag = <story flag>`, with optional `guard_hint` and `guard_break` lines of up to 35 characters. A guarded enemy takes 1 damage a hit, strikes harder, and always lets the party flee. The GEAR menu lists owned gear the member's job cannot use in grey with the jobs it needs, walking straight into the edge of a doorway slides the player into line with it, a player's `anim` frames play while a direction is held and the first one shows at rest, and battle sprites stand on the ground between the backdrop's horizon and the command box (see [`examples/games/retro/yak_boy/yak_boy.rune`](../../examples/games/retro/yak_boy/yak_boy.rune)).
- **Saves and text adventures on consoles**: An RPG ROM saves by itself at every safe point (entering a room, finishing a talk or battle) to battery-backed cartridge memory on NES, SNES, Game Boy, GBC, Master System, Game Gear, Genesis, and GBA, and the title screen starts on `LOAD` when a save is there. PC Engine HuCards have no battery, so there `LOAD` only works until the console is switched off. A save is ignored once the game's rooms, party, jobs, items, dialogs, or flags change. `@TextAdventure` disks play on every RPG console as full-screen text, and can be replayed from ITEMS. In a `.retro.test.rune` file, `power_cycle = true` on a `@Step` switches the console off and on, keeping only the battery save.
- **`@Look/<name>`**: How the windows of a compiled RPG look: dialogs, menus, shops, battles, the title and the credits. A game has one look, and each console shows the closest it can. Every setting is optional, and a game without a look gets white text on black in a thin frame. The web preview keeps its own windows and ignores the look.

  ```rune
  @Look/arcade
  font = tall                      # small (default) or tall
  frame = rounded                  # line (default), double, rounded, or none
  text = "#f5fbff"
  shadow = "#101030"               # behind the letters
  highlight = "#ffe066"            # the chosen line and the name of who speaks
  border = ["#ffffff", "#8cc8ff"]  # outer line, then inner line
  fill = ["#3c50b8", "#101848"]    # top to bottom, or one flat color
  bar = "#3484ec"                  # battle gauges
  cursor = arrow                   # or the name of an 8x8 @Sprite
  portrait = left                  # who is talking, or none (default)

  @Look/arcade/gbc
  fill = "#5c2a10"
  ```

  - `@Look/<name>/<console | 8bit | 16bit | handheld>` changes single settings there. A console's own change wins over its family's.
  - The tall font, letter shadows, faded fills, and portraits show on SNES, Genesis, and GBA. Portraits need the tall font. The others use the small font and the one end of the fade that is easier to read on. NES windows are always filled with black, because all of its background palettes share one backdrop.
  - Text that would be hard to read in a console's real colors turns black or white. The build stops if neither works.
- **`@Screen/<name>`**: Where those windows go. `@Screen/talk` has `window = auto | bottom | top` (auto stays clear of the player) and `lines = auto | 1..6` (at most 3 in the tall font), `@Screen/battle` has `commands = left | right`, and `@Screen/room` has `status = top | none`. `@Screen/<name>/<console or family>` changes single settings, as with `@Look`. The web preview ignores it.
- **`@Picture/<id>`**: Battle backdrops and cut-scene art, painted once and refitted to each console's real colors, palettes, and tile count by `src/apps/retro/picture.rs`. The web preview and the ROMs show the same result. `paint:` lists steps, back to front, on a stage 160 wide and 80 high. Any other `name = "#rrggbb"` on the picture is a color the steps can use, and `banner` is its title.
  - Steps: `fill COLOR`, `fade TOP BOTTOM COLOR COLOR ...`, `box X,Y WxH COLOR` (several places and sizes may share a color by repeating the pair), `oval X,Y WxH COLOR` (X,Y is the middle), `shape COLOR X,Y X,Y X,Y ...`, `line COLOR THICKNESS X,Y X,Y ...`, `glow X,Y WxH COLOR`, `dots COUNT X,Y WxH SIZE COLOR ...`, `peaks` or `hills BASE HEIGHT WIDTH COLOR LIT_COLOR`, `sprite NAME X,Y HEIGHT` (X,Y is the feet; a color paints its silhouette), and `draw PICTURE X,Y SCALE`, which paints another picture as a part, using this picture's colors where the names match.
  - Any step can end with `every N` (repeat to the right), `mirror`, `half`, `faint` or `thick` (see-through), and `tick` or `tock`, which take turns on screen.
  - In ROMs, a battle stands on its room's backdrop, and the opening and every dialog with `art` fill the top of the screen with their picture. The cartridge holds only the pictures the game uses. A banner too long for the screen is left out.
  - `vectrune retro pictures game.rune -o sheet.png [-c nes,snes] [--only meadow,sewer] [--tock]` draws every picture as each console shows it.
- **Losing, saves, and battle screens**: `cutscene = <@Cutscene id>` on `@Menu/gameover` tells that scene when the party falls; leave `next` out of it, because the menu follows. The menu's `items:` can lead to `load` (the save list) and `title`. An RPG never shows a score. In the web preview `load` opens a list of every save slot, on the title too, and a save picked after a loss comes back rested. The ROMs have one save, so there the scene leads to the title with LOAD selected. Every battle opens with a screen wipe and ends with a victory screen that shows XP, levels, and stat gains; these need nothing in the game's files.
- **Battle hints, endings and New Game+**: on a guarded `@Enemy`, `guard_help` is what a friend says in battle when the party already holds the guard's item, and `guard_help_without` is what they say when it does not. The line shows after the first useless hit and again every fourth one. A dialog's `play_cutscene = <@Cutscene id>` tells a cut scene when it closes, and a cut scene's `next` is a room or a `@Credits` id. `@Credits/<id>` has `music` and `lines:`; a line after an empty one is a heading, and `"sprite | text"` puts a sprite beside the text. The web preview scrolls the credits and the ROMs show one card per group. When the credits end, the game returns to the title. Add `"NEW GAME+" -> new_game_plus` to the title `@Menu` and it appears once the game was finished: the party keeps its levels, jobs, gear, gold, and supplies, while story flags, friends, and story items start over. `@NewGamePlus` makes the enemies catch up with `enemy_hp` and `xp` (percents, up to 300) and `hp_per_level`, `atk_per_level`, and `def_per_level` (added for each level the party leader had at the start). A ROM has one save, so there NEW GAME+ takes the place of LOAD until a new save is made.
- **RPG rooms and staged battles**: `battle_bg = <@Picture id>` on `@Room` picks the battle backdrop. Chain waves by giving an `@Encounter` a `victory_dialog` whose `start_battle` names the next one. **ROM support**: Genesis, SNES, GBA, PC Engine, NES (MMC1 with cartridge RAM), Game Boy, Game Boy Color, Master System, and Game Gear run the shared engine in `src/apps/retro/rpg_core.c`, which covers the full rule set: whole encounters, guards, `victory_dialog` chains, jobs, gear, shops, inns, and a restart from the last safe point after a defeat. It reads everything from tables that `rpg_core.rs` writes from the `.rune` files, so never put one game's names or text in it; a console joins by defining the `RPG_*` macros listed there. On the 20-column handhelds (Game Boy, Game Boy Color, Game Gear), long dialog lines are split into boxes at sentence ends or words, and names are cut at a word. Add new rooms last, because web saves store the room number.
- **`@WebCabinet` & `@BoxArt`**: Customize the `-o web` virtual gamepad button labels (`a`, `b`, `select`, `start`, `dpad = "4way"`), optional cabinet `footnote`, and opt-in generation-matched hardware controls (`power_button = true`, `cartridge = true`, `cartridge_shelf = true`, `cartridge_unbox = true`, `cartridge_glitch = 35`, `cartridge_art`, `cartridge_art_wide`, `side_art` / `side_art_left` / `side_art_right`). Add an optional `@BoxArt` section (`tagline`, `blurb`, `players`, `rating`, `features:`) for custom rotatable 3D back-of-box write-ups during unboxing.
- **Hybrid `.pixelz` art sheets (`import "art"` / `import "art.pixelz"`)**: Shared across all Vectrune game types (`pixel`, `pixel-3d`, `sprite2d`, `retro`, `rune-web`). Supports both human-readable RLE Text (`PIXELZ 1`, declaring `bits = 8, 16` in the header) and packed Binary (`PXZ1`), auto-detected by magic bytes (see [`examples/games/retro/yak_boy/art/art.pixelz`](../../examples/games/retro/yak_boy/art/art.pixelz)).

Multi-track `@Music` supports distinct tracks per `@Menu` and `@Room`, with
`loop = true | false` for looping themes vs. one-shot Game Over / Victory jingles.

## Atari 2600: Cut-Down Cartridges

The 2600 has 128 bytes of RAM and no framebuffer, so it gets its own 4 KB single-screen
platformer runtime (`runtime/retro/atari2600`) instead of the one the other consoles share.
A game opts in per level with a 20x10 `@Room/<name>/atari2600` grid. Levels without one are
left off the cartridge, and a game with none fails to build with a message saying so.

- One object per row besides the hero. A run of 1, 2, or 4 spikes counts as one object.
- A row is either solid or one-way tiles, in one color. Rows 1 and 9 (and 2 and 10) cannot both hold moving enemies.
- Up to 9 kinds of object and 8 levels, if they fit. Sprites are one color and two frames.
- `@Rule` actions, hearts, a 4-digit score, music (lead voice only), sound effects, and the title, victory, and game-over menus all work. Menu titles show up to 10 characters.
- Jumping is the joystick button. The Reset switch also starts the game.

The build prints the ROM and RAM used, and an oversized game stops with
`Over the Atari 2600 budget: N bytes over its 4096-byte ROM`.

## Commodore 64

The C64 has its own runtime (`runtime/retro/c64`) and plays the same levels, rules, enemies, music,
sound effects, title, victory, and game-over screens as the other consoles. Use a joystick in port 2;
fire jumps and starts the game. Role-playing games (`@Party`, `@Dialog`) do not build for it yet.

- Actors that move are hardware sprites, one sprite per color. A room may hold up to 8 of them, and the build stops with a message if it holds more. Extra colors are dropped first when a room is full.
- Tiles and actors that stand still are characters. Art with one light color stays sharp; art with more uses pixels twice as wide.
- Give a tile, sprite, or palette its own C64 version with `@Tile/<name>/c64`, `@Sprite/<name>/c64`, or `@Palette/<name>/c64`.
- Everything moves one step per frame, so the game runs a sixth slower on 50 Hz (PAL) machines. Music keeps its speed.

## Frame-Rate-Independent Timing & Game Speed

`@App` accepts optional timing configuration:

- `tick_rate = 60` (`15..=120` Hz; defaults to `60` for `region = ntsc` and `50` for `region = pal`).
- `speed = 1.0` (`0.25..=4.0` multiplier; defaults to `1.0`).

The `retro-web` HTML5 preview runs a fixed-timestep accumulator (`tick_rate * speed`)
so gameplay, animations, and music play at identical speed on 60 Hz, 120 Hz, 144 Hz,
and 240 Hz displays, and includes an interactive **SPEED** dial in the console control
bar (click `SPEED` to reset to the game's configured default).

## Declarative Integration Tests (`vectrune retro test`)

Verify compiled ROMs and the `-o web` preview end-to-end with `.retro.test.rune` suites:

```sh
vectrune retro test examples/games/retro/yak_boy/yak_boy.retro.test.rune --cdn
vectrune retro test examples/games/retro/yak_boy/yak_boy.retro.test.rune --targets gb,gbc,sms,gg,web --cdn
vectrune retro test examples/games/retro/yak_boy/yak_boy.retro.test.rune --strict --out target/retro-tests
```

A `.retro.test.rune` suite declares `@RetroTest` (`game`, `targets`, `timeout_secs`, `strict_audio`)
and ordered `@Step/<name>` blocks (`press`, `hold`, `wait_frames`, `expect_screen = non_blank`,
`expect_screen_changed = true`, `expect_min_colors`, `expect_audio = active | melody`, `screenshot`).
`vectrune retro test` compiles each requested target, hosts it over a local COOP/COEP HTTP server
with EmulatorJS WASM cores (`--cdn` or local `vectrune retro emulators install-web` cache), and
drives Playwright (`tools/retro_test_runner.py`) to verify visual output, screen diffs, Web Audio
RMS/spectral activity, FPS, and PNG screenshots plus a JSON report (`report.json`).

Screen changes are measured as the largest difference seen at any moment of the step, so a short jump is
caught even on a slow emulator. Use `min_diff` (the fraction of pixels `expect_screen_changed` needs),
`max_diff` (the most a step may change, for a control step without input), and `region = [left, top, right,
bottom]` (percent) to watch only the part of the screen the player is in. Otherwise, animated enemies can
make a broken control look like it works.

`tests/fixtures/retro/rules_course/rules_course.retro.test.rune` is a three-room game that is won, and then
lost, by following a fixed script. It fails if bridges, stomps, coins, moving enemies, exit doors, victory,
or spikes stop working on a console, so run it after changing a backend. Its timing needs a computer that is not
busy: if a step fails with a low FPS, run that target again on its own.

The run ends with a summary of every requested target as `PASSED`, `FAILED`, `BUILD FAILED`, `SKIPPED`
(toolchain not installed) or `NOT RUN` (compiled, but EmulatorJS has no core for it, such as `atari800`).
Skipped and not-run targets are never counted as passing. They fail the run only with `--strict`, and
`report.json` records them under `outcomes` with `complete = false`.

Source: `src/apps/retro/`, `src/cli/retro.rs`, `runtime/retro/`, `tools/retro_test_runner.py`, `tests/retro_cli.rs`.
