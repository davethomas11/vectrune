# Crystal Run

Catch ten approaching crystals before three get past you. Press Enter to start,
hold A/D or the left/right arrows to move between the three lanes, Space to
pause or resume, and R to restart. Escape exits.

```sh
vectrune build examples/games/guppie/crystal_run/game.rune -o crystal-run
./crystal-run
vectrune test examples/games/guppie/crystal_run/game.logic.test.rune --type logic
```

The standalone native build needs Rust/Cargo, the platform SDK, and a compatible
GPU. The game rules, controls, models, sound cues, and HUD are authored in Rune.
The crystals use Pixel 3D sphere and cylinder primitives; the track uses
opaque boxes. Crystal Run uses fixed-size instance arrays, so crystals are
repositioned when caught or missed rather than inserted or removed.

This game is covered by the [Vectrune Games Source-Available License](../../LICENSE.txt).
