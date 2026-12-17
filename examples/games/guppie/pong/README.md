# Guppie Pong (experimental)

Guppie means **Games with Unified Processing, Presentation, Input & Events**.
This one-player Pong example builds as a standalone native executable with
compiled CPU game logic and a VectorMetal GPU window:

```sh
vectrune examples/games/guppie/pong/pong.rune
# Or build a standalone executable:
vectrune build examples/games/guppie/pong/pong.rune -o pong
# Equivalent: vectrune guppie build examples/games/guppie/pong/pong.rune -o pong
./pong
```

W/S or the arrow keys move the left paddle; Enter starts, Space pauses, R
restarts, and Escape quits. The opponent is computer-controlled. First to
seven points wins. Logic advances at 60 fixed ticks per second. Paddle, wall,
point and win/loss cues live in [`pong-sounds.rune`](pong-sounds.rune), and the
original 16-bar, 32-second looping theme and its three custom `@Voice`
instruments live in [`pong-music.rune`](pong-music.rune). The neon arena has
animated stars and color, a ball trail following recent positions, and brief
impact rings on paddle and wall hits. The game logic
triggers them through `sound.play` and
`music.play`/`music.pause`/`music.resume`/`music.stop`. Audio uses the shared
native PCM synthesizer and gracefully falls back to silence if no output device
is available. The example's Rune files define the rules, controls, audio,
GPU state bindings and text styles.

Direct preview requires the default `guppie-preview` feature and a compatible
GPU, but not Cargo or a separate game executable. The standalone build requires
Rust/Cargo, the target toolchain and platform SDK. The binary embeds its shader
and font; `./pong --licenses`
prints the font license. Its GPU UI currently supports printable ASCII and
newlines. Camera coordinates and letterboxing are implemented by the example
shader; the host does not transform shader coordinates.

This is an experimental, restricted native profile, not a general Guppie
implementation. The native window has been launched on Apple Metal, while
complete interactive gameplay and other GPU/OS combinations need further
validation. The separate JavaScript lifecycle is a web prototype, not part of
the native executable. See
[`knowledge/runtime/vectormetal-graphics.md`](../../../../knowledge/runtime/vectormetal-graphics.md#guppie-experimental)
for the supported profile.

The game logic can also be exercised with:

```sh
vectrune test examples/games/guppie/pong/pong.logic.test.rune --type logic
```

Native builds bundle the Rune audio runtime. The runtime can be rebuilt with
`npm run build` from `runtime/rune-web` after changing its audio adapter.

This game and its shader are covered by the
[Vectrune Games Source-Available License](../../LICENSE.txt).
