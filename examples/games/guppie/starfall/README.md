# Starfall on Guppie

These are two separate games. Both use Starfall's [shared assets and maps](../../pixel-3d/starfall/). Run the following commands from the repository root after building the CLI.

## Relay Run

```sh
target/debug/vectrune examples/games/guppie/starfall/starfall.rune -o web --show-alternate-renders
```

Race through seven sectors to the gold relay. The title lets you pick a sector with ↑ and ↓. Enter starts a run or advances after a finish. Use R to race the same course again or Escape to change sectors. The browser's **Use pixel** and **Use ascii** buttons change the artwork mid-run. WebGPU is the default.

| Keys | Action |
| --- | --- |
| A / D or ← / → | Move |
| Space | Jump, hold for thrust, land to refill |
| J / X | Fire |
| Shift / K | Dash through patrols |
| P | Pause or resume |

The clock counts active simulation ticks at 30 Hz. Each sector has a gold target, silver allows 20% more time, and every other finish earns bronze. The best time for each sector lasts until you close or reload the game. Kills count separately. The original track *Ion Rush* runs at 156 BPM.

## Starfall Protocol

```sh
target/debug/vectrune build examples/games/guppie/starfall/campaign.rune -o StarfallProtocol
./StarfallProtocol
```

For WebGPU preview, run `target/debug/vectrune examples/games/guppie/starfall/campaign.rune -o web`.

The orbital title shows Kepler Station and the number of restored relays. Press Enter to begin or continue an expedition, then watch the 20-second Helios Ark crawl or press Enter again to skip to landing. The screen fades through black between scenes and fades back in before movement begins. Use A/D, Space, J or click to fire, W to aim up, S to duck, K to dash and E to interact. P or Escape opens the station map. Jump across the first gap near the edge and press E at the glowing portal in cargo to find the jet pack.

The campaign imports the original equipment, combat, boss, cinematic and sector logic. Its own save key is `starfall-guppie-v1`. The campaign opts into `runtime = dynamic` to retain live voxel worlds and entity groups when switching sectors. The standalone build compiles action bodies to native code. Preview and browser exports run the same Rune source through the action interpreter.

## Checks

```sh
target/debug/vectrune test examples/games/guppie/starfall/relay.logic.test.rune
target/debug/vectrune test examples/games/guppie/starfall/campaign.logic.test.rune
target/debug/vectrune examples/games/guppie/starfall/starfall.rune -o html --show-alternate-renders > /tmp/relay.html
node tests/browser/guppie_starfall.cjs /tmp/relay.html
target/debug/vectrune examples/games/guppie/starfall/campaign.rune -o html > /tmp/campaign.html
node tests/browser/guppie_starfall_campaign.cjs /tmp/campaign.html
cargo test --lib guppie::dynamic_scene
cargo test --lib guppie::native_logic::dynamic
```

Both games are covered by the [Vectrune Games Source-Available License](../../LICENSE.txt). Include it with permitted distributions.
