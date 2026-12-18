# Guppie Pong (experimental)

Guppie is **Graphics Unit Processing PIE**, also known as the
**Game Unified Pew PewIe Engine**.
This one-player Pong example runs in a native GPU window or a WebGPU browser,
and can also build as a standalone native executable:

```sh
vectrune examples/games/guppie/pong/pong.rune
# Browser preview, or a self-contained HTML page:
vectrune examples/games/guppie/pong/pong.rune -o web
# Enable both optional renderer switches:
vectrune examples/games/guppie/pong/pong.rune -o web --show-web-fallback --show-alternate-renders
vectrune examples/games/guppie/pong/pong.rune -o html > pong.html
# Include the optional Canvas 2D switch in exported HTML:
vectrune examples/games/guppie/pong/pong.rune -o html --show-web-fallback > pong-with-fallback.html
# Or build a standalone executable:
vectrune build examples/games/guppie/pong/pong.rune -o pong
# Equivalent: vectrune guppie build examples/games/guppie/pong/pong.rune -o pong
./pong
```

The title screen's quiet music starts on the first focused game tick; it pauses
when the window loses focus. Press Enter to start. W/S or the arrow keys move
the left paddle, Space pauses, and R quits the match to the title and resets
the score. After a match, Enter or R returns to the title; Escape closes the
native game, while browser players can close the tab. The opponent is computer-controlled.
In the browser, touch players can use the on-screen controls. A gamepad uses
the left stick or D-pad up/down to move, A to start, Start to pause, Back to
return to the title, D-pad left/right for difficulty, and shoulder buttons for
match length. Pixel 3D also maps left/right on the left stick to movement
during play. Touch or click the game to unlock browser audio if required.
Native Guppie currently uses keyboard controls; it ignores the browser
gamepad and touch mappings in the shared profile.
On the title screen, use Left/Right or **1 Easy**, **2 Normal**, or **3 Hard**
to choose a difficulty. The highlighted card shows the current choice; Normal is the
default. Use **Q/E** to choose first to **3, 5, 7, or 11** points; the default
is 7. Both selections stay selected when returning to the title and can only
be changed there; closing the game resets them to the defaults. The selected difficulty appears above the court and the
target appears in the match message. The CPU
waits for the ball to enter its half and moves faster on higher difficulties.
It gets a temporary speed boost to return a serve; after the first paddle hit,
well-placed angled shots can beat it on every setting.

Hit the large glowing orbs with the ball to collect powers. Green widens the
last hitter's paddle; gold speeds up the ball for both sides. Blue charges a
freeze ball: when the opposing paddle returns it, that paddle is frozen for
three seconds. Pink shrinks the opponent's paddle. Red sets the opponent's
paddle on fire: it breaks after returning the ball twice, so it cannot return
another shot until the next point. Lime wraps the opponent in vines, halving
movement speed for five seconds. Purple activates Spread Shot for the rest of
the rally: every paddle return creates two more balls, up to 24 balls total.
New balls move on the next tick and inherit the returning player's ownership.
The first ball to reach a goal scores one point and clears all the balls; if
multiple balls cross in the same tick, the original ball is checked first,
then extra balls in creation order. The CPU tracks the rightmost incoming ball on
its half. Wide, shrink, and hyper effects last eight seconds of play; a freeze
charge lasts until the opposing paddle returns a ball. Hyper affects all balls,
and any ball can collect an orb or use the shared freeze charge. All effects
clear at the next point. A new size effect replaces any previous size effect
on that paddle.

Orbs select one of the seven powers and a court position pseudorandomly. The
first spawns after two seconds; another can spawn every two seconds until three
are on court. The spawn timer pauses while all three slots are occupied and
resumes when one opens. Each orb disappears after ten seconds if missed.
New orbs avoid overlapping existing ones; a crowded random position is retried
on the next tick. The sequence varies with title-screen
timing and player movement. Different effects can run together; collecting a
new size effect replaces the previous size effect on that paddle, while
recollecting a timed effect refreshes its timer. Orbs materialize over one-third of a second
before they can be collected, then burst when hit. Their hit area extends
42 court units from the center in each direction. Each power also has a
distinct rotating symbol: widening arrows, lightning, a snowflake, inward
arrows, a flame, a vine, or branching balls for Spread Shot. Each icon sits
inside a square, surrounded by a rotating 3D-style diamond. The HUD announces
the latest spawned orb and identifies active ball powers and affected paddles.
Before the first paddle hit, the serving side is
treated as the last hitter. Pausing freezes the match and its timers. Every
goal has a fanfare and a flash, including the winning point. A victory brings
fireworks, a victory banner, and a celebratory tune; a loss brings a dim rainy
arena, a defeat banner, and a descending tune. The result remains on screen
until Enter or R returns to the title.

The upper-right FPS display estimates the rendered frame rate from the most
recent frame interval, rather than the fixed logic tick rate. It can fluctuate
from frame to frame and is limited to 999; `---` means no interval is available.
Because the host clamps frame intervals at 0.1 seconds, `<=10` indicates 10 FPS
or less rather than an exact value. Window focus loss pauses updates and rendering.

Logic advances at 60 fixed ticks per second. Paddle, wall, power-up,
point and win/loss cues live in [`pong-sounds.rune`](pong-sounds.rune). The
slow ambient title loop with a wordless synthesized choir, soft pad and sparse
bells, the original 16-bar match theme and their custom `@Voice`
instruments live in [`pong-music.rune`](pong-music.rune). The neon arena has
animated stars, orbital rings and color, a ball trail, glowing pickups, and
impact rings on paddle and wall hits. The game logic
triggers them through `sound.play` and
`music.play`/`music.pause`/`music.resume`/`music.stop`. Audio uses the shared
native PCM synthesizer or browser Web Audio; browsers require a keyboard or
pointer gesture before audio can play. The native host gracefully falls back to
silence if no output device is available. The example's Rune files define the rules, controls, audio,
GPU state bindings and text styles.
The declarations are split between [`pong-state.rune`](pong-state.rune),
[`pong-ui.rune`](pong-ui.rune), and the action, audio, and shader files.
Pong stores extra balls in a dynamic array, mapped to its GPU buffer by one
array binding. It uses a bounded indexed loop for action calls, since dynamic
object loops do not yet support calls or resizing; the separate
[`dynamic-balls.logic.test.rune`](dynamic-balls.logic.test.rune) demonstrates
experimental dynamic object collections without changing the game.

Direct preview requires the default `guppie-preview` feature and a compatible
GPU, but not Cargo or a separate game executable. The standalone build requires
Rust/Cargo, the target toolchain and platform SDK. The binary embeds its shader
and font; `./pong --licenses`
prints the font license. Its GPU UI currently supports printable ASCII and
newlines. Camera coordinates and letterboxing are implemented by the example
shader; the host does not transform shader coordinates.

Browser preview starts with WebGPU in a secure context. `--show-web-fallback`
adds a button for the simplified, Rune-authored Canvas 2D fallback.
`--show-alternate-renders` adds buttons for ASCII Animator, GPU 3D, Pixel, and
Pixel 3D renditions. GPU 3D uses WebGPU; the other alternates render in an
isolated worker.
GPU 3D shows a perspective neon court against a fast-moving nebula, with
animated paddle lighting, a glowing ball, orbiting power-ups, trails and impact
sparks. The posts and goal line at the scored-on end flash for either player,
including on the winning point. Fireworks or rain follow the match, and an FPS
estimate appears in the corner. W/Up moves the paddle toward the top of the
screen and S/Down moves it toward the bottom. It needs WebGPU and
does not switch automatically if WebGPU is unavailable.
In Pixel 3D, Left/Right also move the paddle during play; W/S and Up/Down
still work. On the title screen Left/Right continue to choose difficulty.
The ASCII and Pixel views animate all seven distinct pickup symbols, ball
trails, active powers, impacts, collection bursts and goal effects. They also
show broken paddles and animated victory or defeat effects; their decorative
animation pauses with the match. The Pixel 3D view renders a 640×360 court, with distinct rotating-framed
pickups and markers for active ball and paddle powers. Wide and shrunk paddles
change size; broken paddles and pickup bursts are visible too. The result banner
remains in the shared overlay; Pixel 3D does not recreate fireworks or rain.
Both flags work with `-o web` and `-o html`, and both are off by default.
They remain usable when WebGPU is unavailable; switching preserves the match.
The UI is an HTML overlay.
Browser export currently supports 2D scenes only and does not support `--watch`.

This is an experimental, restricted profile, not a general Guppie
implementation. The native window has been launched on Apple Metal, while
complete interactive gameplay and other GPU/OS combinations need further
validation. See
[`knowledge/runtime/vectormetal-graphics.md`](../../../../knowledge/runtime/vectormetal-graphics.md#guppie-experimental)
for the supported profile.

The game logic can also be exercised with:

```sh
vectrune test examples/games/guppie/pong/pong.logic.test.rune --type logic
vectrune test examples/games/guppie/pong/dynamic-balls.logic.test.rune --type logic
vectrune test examples/games/guppie/pong/pong-ascii.logic.test.rune --type logic
vectrune test examples/games/guppie/pong/pong-pixel.logic.test.rune --type logic
```

Native builds bundle the Rune audio runtime. The runtime can be rebuilt with
`npm run build` from `runtime/rune-web` after changing its audio adapter.

This game and its shader are covered by the
[Vectrune Games Source-Available License](../../LICENSE.txt).
