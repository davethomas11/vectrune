# Sprite 2D Engine, Cutscenes and Logic AOT

`type = sprite2d` is a high-fidelity 2D vector/PNG game engine. Sprites are
authored in the compact Rune Vector syntax (or imported PNG atlases), baked once
on a HiDPI Canvas 2D surface, and drawn in batches each frame.

Runnable example: [`examples/games/star_viper/star_viper.rune`](../../examples/games/star_viper/star_viper.rune).

```sh
vectrune check examples/games/star_viper/star_viper.rune
vectrune examples/games/star_viper/star_viper.rune -o html > star_viper.html
```

## Assets

- `defs:` declares named gradients; shapes refer to them by bare name (`fill=hull`, `stroke=ring/10`).
- `shapes:` lists vector primitives; `extends = <parent>` inherits a sprite.
- `type = png` with `@Atlas` slices a PNG sheet; `@Animation` sequences frames
  (`group flip=y` is used for the barrel roll).
- A native `starfield` layer needs no sprites.

## Cutscenes

`@Cutscene` declares beats with a speaker, portrait and text. Talking portraits
animate automatically while a line types out, so no lip-sync frames are needed.

## Input

`onKey` and `onClick` hooks feed `@Logic`; the HTML export adds touch controls
for directional movement and action buttons.

## Logic AOT (Tier 2)

For `rune-web`, `pixel`, `pixel-3d` and `sprite2d`, eligible `@Logic` actions are
compiled to JavaScript at Rust compile time. An action that uses an unsupported
construct falls back to the interpreter on its own, so behavior never changes.
Star Viper simulates about 26× faster (347.7 ms → 13.3 ms for 600 ticks).
Compiled actions preserve shared state for bare assignments that have no local
binding. Other actions can read those values, as Neon Circuit's HUD does with
the weapon wheel built by a separate action.

AOT is on by default. Opt out per app:

```rune
@Logic
aot = disabled
```

Any new `@Logic` statement syntax must either be handled in
`src/apps/rune_web/aot.rs` or be rejected there so it falls back. The test
`aot_matches_interpreted_star_viper_simulation` compares both paths.
