# Starfall Protocol • Relay Run

Fly all seven Starfall sectors in Guppie. Each flight starts with a full jet pack. Reach the pulsing gold marker on the right. Land between long jumps to refill the pack. Firing plasma lights the corridor and a dash can carry you through a patrol.

Run `target/debug/vectrune examples/games/guppie/starfall/starfall.rune -o web` from the repository root and open the localhost URL in a WebGPU browser. Add `?profile=1` to inspect rendering and worker cost.

| Keys | Action |
| --- | --- |
| ↑ / ↓ | Choose a sector at the title |
| Enter | Launch, retry or advance after reaching a relay |
| A / D or ← / → | Move |
| Space | Jump, hold for thrust |
| J / X | Fire |
| Shift / K | Dash |
| P / R / Escape | Pause, restart or return to sector selection |

The map layers, terrain materials, pilot, enemies, gate and sounds come from the [Pixel 3D campaign](../../pixel-3d/starfall/). The Guppie version has its own flight challenges, animated light sources, HUD and combat. It has no campaign saves, scripted bosses, gear progression or cutscenes. The campaign's sector snapshots contain live collections that the Guppie native state compiler cannot currently represent. The two games leave each other's progress alone.

Run the logic checks and the input-only route test using a locally built export.

```sh
target/debug/vectrune test examples/games/guppie/starfall/relay.logic.test.rune
target/debug/vectrune examples/games/guppie/starfall/starfall.rune -o html > /tmp/relay.html
node tests/browser/guppie_starfall.cjs /tmp/relay.html
```

Covered by the [Vectrune Games Source-Available License](../../LICENSE.txt). Include that license with any permitted distribution.
