# VectorMetal GPU graphics (experimental)

An `@App type = vectormetal` document with `@Window` selects the graphics
profile instead of the console instruction compiler. Graphics builds produce
a standalone native Rust executable using the reusable `wgpu`/`winit` host,
or a standalone browser JavaScript module using WebGPU. Both embed validated
app configuration and shaders; neither interprets the source at runtime.
Shader code is WGSL in this first milestone, **not yet a
Rune-native shader instruction language**.

```sh
vectrune vectormetal check examples/vectormetal/graphics/triangle.rune
vectrune vectormetal build examples/vectormetal/graphics/starfield.rune --target macos --arch arm64 -o starfield
./starfield
```

For the current host, `vectrune build examples/vectormetal/graphics/starfield.rune`
selects VectorMetal from `@App` and writes the executable next to the source
without the `.rune` extension. Use `-o PATH` to choose another output.

To run a VectorMetal graphics program directly in a browser without writing a
shell or compiling a separate module:

```sh
vectrune examples/vectormetal/graphics/header-starfield.rune -o web
```

Open `http://127.0.0.1:3000/`. The command starts a local server with a
full-window canvas and displays an error if WebGPU is unavailable. Ctrl-C
stops the server. Use `--port` to change the port.

For a browser preview of the same VectorMetal program in a Rune-Web shell:

```sh
mkdir -p /tmp/vectormetal-preview
vectrune examples/vectormetal/graphics/web-preview.rune -o html > /tmp/vectormetal-preview/index.html
python3 -m http.server 8000 --directory /tmp/vectormetal-preview
```

Open `http://localhost:8000/`. Alternatively, run the Rune-Web shell directly:
`vectrune examples/vectormetal/graphics/web-preview.rune`. The
`@VectorMetal/starfield` declaration compiles its source automatically.

The separate `vectrune vectormetal web` command exports an ES module and refuses
to overwrite an existing file. The module exports `await mount(canvas, options)`,
returning a cleanup function. `options.maxDevicePixelRatio` caps the canvas pixel ratio
(default 2); `options.onError(error)` receives runtime device/render failures
(default: console error). Initialization failures reject the promise. Canvas
coordinates supply `frame.pointer`, and the left mouse button supplies
`frame.pressed`. Reduced motion renders a still frame; hidden documents stop
advancing time. Browser execution requires WebGPU and a secure context such as
HTTPS or localhost. This target currently has **no Canvas 2D fallback**.
The teaching site's landing page uses the compiled `header-starfield.rune`
scene and supplies its own separate JavaScript Canvas 2D fallback.

For custom hosts, `options.beforeFrame` receives `growStorage(name, count)` and
`setDrawCount(pipeline, vertices, instances)` in addition to the device and
storage buffers. Growth preserves existing data, rounds capacity up to a power
of two, checks device limits, and updates pipeline bindings; the `storage`
array reflects the new buffer. Draw overrides apply only to that frame.
Shaders that index beyond the declared initial capacity must use runtime-sized
storage arrays. Guppie's experimental 3D browser host uses these capabilities.

For a standalone approximation of the teaching-site header, render
`examples/vectormetal/graphics/header-preview.rune` instead. The GPU scene
includes the moving teal and warm clouds, branching
lightning and energy blooms; the Rune-Web shell supplies the wordmark and links.
The teaching site adds its independent wordmark shine. The scene uses scroll
position to shift clouds and stars, and scroll velocity to accelerate and
stretch stars; the Canvas 2D fallback supplies its own scroll effects.

## Rune-Web integration and optional fallback

Declare a named source and reference its name in the page. Paths are relative
to the file containing the declaration, including imported Rune files:

```rune
@VectorMetal/stars
source = "./starfield.rune"

@Page/example
vectormetal = true
view:
    div data-vectormetal-module="stars":
        canvas data-vectormetal-canvas=true
        div data-vectormetal-fallback=true hidden=true:
            p "WebGPU is unavailable."
        p data-vectormetal-status=true role=status
```

The native server validates and compiles declared modules when starting; HTML
export compiles them before producing output. Invalid or missing sources fail
startup or export. By default the resulting module is embedded as a data URL,
so no companion file is needed. A Content Security Policy must allow inline
module scripts and `data:` script imports for this mode.
With `--watch`, changes trigger a restart only when the referenced source is
within a directory the server already watches.

To publish separate content-addressed program modules that import a shared
VectorMetal engine, use the existing shared-runtime options and serve all
generated assets at the matching URL. The engine is also reused by shared
Guppie exports:

```sh
vectrune examples/vectormetal/graphics/web-preview.rune -o html \
  --runtime-dir /tmp/vectormetal-preview/assets --runtime-url /assets \
  > /tmp/vectormetal-preview/index.html
```

Declared modules automatically enable the loader; `vectormetal = true` also
enables it when using a separately built module URL instead of a declaration.
The loader watches for hosts added or removed by client-side rendering. Names
not declared by `@VectorMetal` are treated as URLs relative to the document
base URL. The flag defaults to `false` and must be a boolean; `false` does not
disable a loader required by a declaration. For other pages, use
`vectrune vectormetal web-loader -o vectormetal-loader.js` and include that
script explicitly as a module. Do not include it explicitly when using a
declaration or enabling `vectormetal = true`. The browser compiler cannot
read and compile local `@VectorMetal` source files.

The loader logs initialization and runtime errors and displays them in the
optional status element. On failure it hides the canvas and reveals the
implementer's fallback element, if present. For an animated fallback, add
`data-vectormetal-fallback-module="./fallback.js"` to the host. That ES module
must export `async mount(element, { onError })`, returning a cleanup function;
the element is the fallback container, not the WebGPU canvas. This lets the
implementer use a different renderer, but does **not** export Sprite2D as a
module or supply a Sprite2D fallback automatically. Serve any separate graphics
and fallback modules with the page; the VectorMetal module itself never selects
a fallback.

`check` parses declarations and validates WGSL through Naga without a GPU.
Shader entry points, field types, resource bindings, counts and frame commands
are checked; GPU-specific limits, shader stage linking and pipeline creation
are also validated when the binary starts. Unsupported options, sections,
duplicates and shader errors are explicit errors.

## Toolchain and platforms

Graphics builds require a current stable Rust/Cargo toolchain, the selected Rust
target, and its platform linker and SDK/sysroot. They use a separate embedded
Cargo manifest and locked dependencies, not `--cc`. Build dependencies are
cached under `target/vectormetal-graphics` in the working directory; concurrent
builds serialize access through a build-cache lock. The output parent must
exist. Native builds reject existing outputs by default; `-f` or `--force`
replaces an output only after the new executable is built and validated. The
source file itself cannot be the output.

Build progress uses the CLI's AI-style animated spinner on stderr, or plain
stage messages when animation is unavailable. Stages include shader validation,
runtime preparation, waiting for the cache lock, Cargo compilation/linking,
executable verification and publication. The spinner remains active while
waiting or compiling; it does not estimate percentages or individual dependency
completion. Cargo diagnostics remain visible, and errors clear the spinner.

| Flags | Rust target |
| --- | --- |
| `--target macos --arch arm64` | `aarch64-apple-darwin` |
| `--target macos --arch x86_64` | `x86_64-apple-darwin` |
| `--target linux --arch arm64` | `aarch64-unknown-linux-gnu` |
| `--target linux --arch x86_64` | `x86_64-unknown-linux-gnu` |
| `--target windows --arch arm64` | `aarch64-pc-windows-msvc` |
| `--target windows --arch x86_64` | `x86_64-pc-windows-msvc` (or `x86_64-pc-windows-gnu` on GNU hosts) |

Linux remains the default target for `vectormetal build`; `vectrune build` and
`vectrune guppie build` default to the current host OS (including Windows, where
the default output uses `.exe`). On macOS install Xcode or the Command Line
Tools, including the macOS SDK. On Windows install the Visual Studio Build Tools
(MSVC) or a compatible Windows toolchain. Linux builds need a native/cross linker
and window-system development libraries for winit's X11/Wayland backends.
`rustup target add TARGET` installs a missing Rust standard library but does
not install a cross linker or platform SDK. Cross-building macOS from Linux
requires an independently configured Apple SDK and compatible linker.

At runtime a compatible GPU and graphics driver are required. wgpu selects a
backend and prints the adapter/backend to stderr; macOS uses Metal, Windows can
use Direct3D 12 or Vulkan, and Linux can use Vulkan. Software adapters may be selected by wgpu if the driver exposes
them, but there is no host-side CPU renderer fallback. The first milestone was
exercised on Apple Silicon/Metal; Linux/Vulkan and Intel GPU hardware still need
platform integration validation. No cross-platform FPS guarantee is made.

## Declarations

Each section is unique. `@App` only accepts `type = vectormetal`. Graphics
documents cannot mix `@Variables`/`@Program` console execution with GPU frame
commands. Blank lines and `#` comment lines are ignored.

`@Window` accepts `title` (default VectorMetal), `width` (default 1280) and
`height` (default 720). Dimensions are 1..8192 physical pixels. The window is
resizable and uses vsync. F toggles fullscreen; Esc and window close exit.

```rune
@Buffer/particles
count = 24000
fields:
    position = vec4f
```

`@Buffer/name` declares a zero-initialized GPU storage array. Names and fields
use ASCII identifiers. Up to four buffers, 1..1,000,000 elements per buffer
and 1..32 fields per element are supported, with a maximum 128 MiB per buffer.
Fields are `f32`, `u32`, `i32`, `vec2f`, `vec3f`, `vec4f`, or `vec4u`;
other unsigned vector widths are unsupported. WGSL struct alignment/padding
determines element stride. There are no CPU upload commands or host-side
per-particle simulation.

Every shader receives generated declarations for:

- `frame` at group 0, binding 0, a uniform with `resolution: vec2f`,
  `time: f32`, `delta: f32`, `pointer: vec2f`, `pressed: u32`, `index: u32`,
  `scroll: f32`, `scroll_velocity: f32`.
- Each buffer at group 0, binding 1 onwards in document order, as a fixed-size
  array whose elements expose its declared fields. `NAME_count` is its
  generated unsigned count constant; use it to guard compute invocations.

`frame.time` is elapsed seconds, `delta` is seconds since the previous frame
(clamped to 0.1 in a window), and `index` starts at zero. `pointer` is normalized
window coordinates (top-left origin), initially `[0.5, 0.5]`; `pressed` is 1
while the left mouse button is held and 0 otherwise, including after focus loss.
In browsers `scroll` is the non-negative document `scrollY` divided by the
viewport height (at least one pixel). `scroll_velocity` is signed viewport
heights per second: downward is positive, upward is negative. It is
exponentially smoothed with a 1/6-second time constant and clamped to -10..10;
it starts at zero and decays toward zero when scrolling stops. Its sample
interval is the frame `delta` and is therefore capped at 0.1 seconds. Velocity
resets when a hidden or unrenderable page resumes. Resizing changes the
position's normalization but does not itself produce velocity. With reduced
motion, a still frame is drawn initially and on resize only, with zero
velocity; scrolling does not trigger a redraw. Native windows and offscreen
captures have no document scrolling and provide zero for both fields.
Buffers persist between frames; shaders are responsible for initializing
application data, e.g. when `frame.index == 0u`.

`@Shader/name` has an indented `code:` block containing WGSL functions and
entry points. Keep all WGSL lines indented, including `@vertex`, `@fragment`
and `@compute` attributes. Do not redeclare generated buffers/uniforms or
create custom bindings. Compute and render entry points use separate shader
sections: storage is writable in compute and read-only in rendering.

```rune
@Pipeline/Update
shader = Simulation
compute = update

@Pipeline/Particles
shader = Starlight
vertex = vs_main
fragment = fs_main
vertices = 6
instances = 24000
blend = additive

@Pass/frame
run:
    dispatch Update 375
    draw Particles
```

`@Pipeline/name` selects a shader section. A compute pipeline specifies
`compute = ENTRY` and cannot include render options. A render pipeline uses
`vertex` (default `vs_main`), `fragment` (default `fs_main`), `vertices`
(default 3) and `instances` (default 1), each count 1..1,000,000.
It draws a triangle list without vertex buffers; use WGSL vertex/instance
builtins. Blend is `replace` (default), `alpha`, or `additive`.
Render pipelines can also set `depth = less` to test and write a shared
32-bit floating-point depth buffer, or `depth = equal` to test without writing
after a depth-writing draw; the default is `depth = none`. Depth uses
the WebGPU clip-space range 0..1. It is cleared to 1 at the first depth-tested
draw each frame and preserved across later depth-tested draws. Draws with
`depth = none` neither test nor update it. Equal-depth fragments do not pass
`depth = less`.
Depth testing does not sort transparent objects. See the MIT-licensed
`examples/vectormetal/graphics/depth.rune` for overlapping triangles.

Native output uses an sRGB surface. The WebGPU module preserves its existing
unorm canvas behavior by default; `mount(canvas, { linearColor: true })`
instead renders to an sRGB view so linear shader output and blending are encoded
like native output. Guppie 3D enables this option automatically, including
when enhanced lighting is disabled. User-authored 2D and alternate GPU shaders
retain their existing browser color behavior.

For an offscreen color pass, declare one empty `@Target/name` section and set
`target = name` on its render pipeline. It is a viewport-sized `rgba8unorm`
texture, cleared to black on its first draw each frame and recreated on resize.
A later render pipeline can set `texture = name` and read it in WGSL as
`target_name: texture_2d<f32>`, for example with `textureLoad`. The pipeline
must actually use the texture, and cannot read and write the same target.
Target draws and screen draws have separate color clears but share the depth
buffer. Targets are limited to one, render pipelines only; custom textures,
samplers and HDR target formats are not supported.

`@Pass/frame run:` lists ordered `dispatch PIPELINE GROUPS` and
`draw PIPELINE` commands. Dispatch is one-dimensional (1..65535 workgroups);
the WGSL workgroup size is explicit, with at most 256 total invocations.
At least one draw is required. The first draw clears the framebuffer to black;
subsequent draws load existing color. Compute/render barriers and pipeline
resource bindings are handled by wgpu. Unused resources are excluded from each
pipeline's reflected bind group.

## Captures and validation

The generated executable accepts `--frames N` (1..36000), `--capture PATH.ppm`
and `--help`. With capture it renders offscreen, using fixed 1/60-second steps,
centered pointer, unpressed mouse, and one frame by default. Binary PPM output
is RGB with the declared window dimensions and cannot overwrite an existing
file. Captures require a working GPU backend, not a desktop window.

```sh
./starfield --capture stars.ppm --frames 60
cargo test --no-default-features --test vectormetal_graphics -- --include-ignored
```

The opt-in native test builds and runs graphics binaries, checks animation and
visible star pixels, and compares against the same app without compute dispatch
to verify that GPU particles actually contribute. Normal checks do not require
a GPU. Beyond the single offscreen target described above, this milestone has
no custom textures, HDR render targets, custom host controls, or Rune-native shader syntax.
The starfield's halos and nebula are authored in its shaders, not the host.

Sources: `src/cli/vectormetal_graphics.rs`, `runtime/vectormetal-graphics/web.js`,
`runtime/vectormetal-graphics/`, `examples/vectormetal/graphics/`,
`tests/vectormetal_graphics.rs`.

## Guppie (experimental)

Guppie is **Graphics Unit Processing PIE**, also known as the **Game Unified
Pew PewIe Engine**. It is Vectrune's experimental GPU-focused game engine:
Rune-authored game logic and controls can drive GPU presentation while
alternative views reuse existing ASCII Animator, Pixel and Pixel 3D engines.
Pong demonstrates switching these views without restarting the match.
The teaching site's Guppie engine guide connects this profile to VectorMetal,
native preview and compilation, browser export, and the playable Pong example.

### Compiling games with dynamic 3D records

Use `runtime = dynamic` in `@App` when gameplay records hold live worlds and
entity lists. [Starfall Protocol](../../examples/games/guppie/starfall/campaign.rune)
uses this for sector snapshots. Build it from the repository root with

```sh
vectrune build examples/games/guppie/starfall/campaign.rune -o StarfallProtocol
```

Native builds generate Rust functions for the game's actions, including
branches, loops, calls, expressions and mutations. Records, arrays and voxel
worlds retain shared identity when assigned or passed to another action.
The native GPU renderer, voxel movement, side maps and audio host are shared
with typed games. Ship the game license with the executable.

Use JSON literals for initial state, top-level model records and arrays for
`things`, a numeric camera record and an initially null world. Bind HUD text
through scalar state. Map keyboard inputs in the controls profile. Persistence
accepts a separate record of scalar fields and nested records. The dynamic
native profile currently supports single-variable loops, numeric ranges,
entity groups and proximity queries. It rejects match blocks, indexed loop
variables and dynamic light collections. Invalid field types can fail during
play. Native build errors never switch the game to interpreted actions.

`vectrune SOURCE` runs a native preview. Use `-o web` or `-o html` for WebGPU.
These hosts interpret game actions. The earlier `runtime = interpreted` option
remains available for preview and browser output only.

Omit `runtime` to keep the default typed compiler and its optimizations.
An initially empty map
in typed state can infer a scalar value type from an indexed literal write,
such as `flags[key] = true`. Inconsistent types and untyped empty maps fail.

[Relay Run](../../examples/games/guppie/starfall/starfall.rune) uses the default
profile. Export it with `-o web --show-alternate-renders` to switch between
WebGPU, Pixel and ASCII while the same simulation and music continue.

### Game persistence

Guppie can save one explicitly selected top-level record. Native builds,
native preview and 2D browser output use the same scene binding:

```rune
@System
storage = disk
file_type = json
folder = %user_folder%/.neon_circuit

@Scene/game
persistence = {"key":"neon-circuit-save-v1","state":"campaign"}
```

The host resolves `%user_folder%` from `HOME` on Unix or `USERPROFILE` on
Windows and writes `<folder>/<key>.json`. Folder components may contain ASCII
letters, digits, dots, underscores or hyphens, but cannot be empty, `.` or
`..`. Keys use 1–64 ASCII letters, digits, underscores or hyphens. The saved
record may contain nested records and string-keyed maps of booleans, finite
numbers or strings; arrays, nullable fields, inferred or optional fields,
shared records and host records are not supported. Other state is not saved.

The host restores the record before `initialize` and checks for changes after
initialization, input commands and simulation ticks. Unchanged snapshots skip
disk writes; changed snapshots are written using a temporary file and atomic
replacement. JSON uses `{"version":1,"data":...}` and is limited to 64 KiB.
Invalid saves and read/write errors stop the host rather than silently resetting
or overwriting progress. Browser Guppie stores the same version-1 JSON envelope
in localStorage under `rune-pixel-<key>`; it ignores the native folder and shares
the storage entry with Pixel/Pixel 3D only when the browser origin and key are
the same. Native disk saves and browser localStorage are separate. Browser
storage access errors and malformed saves are reported instead of falling back
to session memory. Pixel's optional
`interval_ticks` and `revision` fields are not yet supported in Guppie.

Guppie scenes may set `tick = frame` to run a different `@Logic` action on
each simulation tick instead of the default `tick`. The selected action must
take exactly one `input` parameter. This works in native builds, native
preview and browser output; existing scenes continue to use `tick(input)`.
The action may call `tick input` to delegate to existing logic. For example,
the [Neon Circuit Guppie entry](../../examples/games/guppie/neon_circuit/pause.rune)
uses its own frame action to freeze gameplay and run pause-menu controls.
It also switches the shared victory pose to a Guppie-only
[`@Model` prototype](../../examples/games/guppie/neon_circuit/model/hero.rune);
other poses and the original texture and sprite assets remain imported.

Experimental 2D and 3D Guppie games can also run in a WebGPU browser:

```sh
vectrune examples/games/guppie/pong/pong.rune -o web
vectrune examples/games/guppie/pong/pong.rune -o html > pong.html
vectrune examples/games/guppie/neon_circuit -o web
```

The first command serves a local preview; the second writes a self-contained
page with the game, shaders, logic and audio. WebGPU requires a secure context
(localhost, HTTPS, or a supported local file context). By default the game
scene uses WebGPU; state-bound text and
panels use a positioned HTML overlay, so fonts can differ from native preview.
The browser host runs interpreted logic in a worker, pauses updates on focus
loss, and unlocks audio on a keyboard or pointer gesture. The 3D host renders
the Guppie scene profile's models, voxel terrain, skies and point lights
using WebGPU. It does not replace the Pixel 3D browser engine; visual and
gameplay parity remain experimental. `--watch` and native runtime/target
options fail explicitly. The Canvas 2D fallback and alternate renderer flags
require a 2D `@Render`; 3D scenes have no fallback.

[Starfall Protocol Relay Run](../../examples/games/guppie/starfall/README.md)
imports the seven campaign maps into a Guppie scene. Its pilot, relay
and plasma bolt provide three moving point lights. Emissive block colors
identify the jet exhaust, bolt and relay marker with enhanced lighting on.

Append `?profile=1` to a Guppie WebGPU URL to display the render rate,
average worker round trip for frames with simulation updates, KiB uploaded
per displayed frame through Guppie state buffers, and 3D instance count.
The display updates every half second. Worker time includes message transfer
and scheduling. It does not measure GPU execution. Input samples are latched
until the next tick. Idle frames acknowledge the clock without copying state.
The renderer reuses identical terrain buffers until their contents or device change.

Browser Guppie reuses the shared `@Controls` gamepad and touch adapters.
Guppie accepts boolean gamepad inputs (buttons or directional axes), digital
touch joystick directions, touch buttons and taps; commands must name
parameterless game actions. Mouse, analog input channels, touch look and drag
are not supported. Touch visibility paths must name boolean game state.
Native Guppie projects the profile's keyboard mappings, including physical
`ShiftLeft` and `ShiftRight` keys. It retains the full mouse, gamepad, and touch
profile for browser use and future native device adapters, but the current
native runtime does not dispatch those device inputs or host commands. Inputs
mapped only to those devices need no keyboard binding and remain inactive in
native. A logic input may also be intentionally unbound; do not add a keyboard
alias just to satisfy native compilation. Browser audio still needs a keyboard
or pointer gesture.

Pong declares its browser controls in
[`pong.rune`](../../examples/games/guppie/pong/pong.rune): the left stick or
D-pad moves, A starts, Start pauses, Back returns to the title, left/right
change difficulty and the shoulder buttons change match length. Touch buttons
provide the same workflows. The shared input ledger combines devices and
releases them on focus loss or disconnect; a brief press is retained until a
logic tick, including keyboard presses in native and browser Guppie. Renderer
or effective control-case changes clear held controls,
and gamepad controls held through that transition must be released before use.
The host-neutral `InputBridge` and browser `mountSharedInput` adapter live in
[`runtime/rune-web/src/input/`](../../runtime/rune-web/src/input/). Hosts
provide state and command callbacks, sample inputs on their own clock, and
clear or dispose the adapter when focus or ownership changes. The adapter
reuses the existing input ledger and touch controls rather than owning the
game's state or renderer.

An optional `web_fallback = "./scene-canvas2d.rune"` on `@Render` refers to
an application-authored fallback relative to the declaring file. When present,
`--show-web-fallback` enables a **Use Canvas 2D** button for `-o web` or
`-o html`, including if WebGPU fails. It never switches automatically.
Clicking the button switches renderers without resetting game state. Without
the flag the browser output omits the switch and fallback data:

```sh
vectrune examples/games/guppie/pong/pong.rune -o web --show-web-fallback
vectrune examples/games/guppie/pong/pong.rune -o html --show-web-fallback > pong.html
```

For alternate styles, `@Render` may declare a named map:

```rune
alternate_render = {"ascii": "./pong-ascii.rune", "gpu3d": "./pong-gpu3d.rune", "pixel": "./pong-pixel.rune", "pixel3d": "./pong-pixel3d.rune"}
```

Paths are relative to the declaring file. `--show-alternate-renders` includes a
button for each entry, in name order, in either `-o web` or `-o html`. The
buttons are absent by default; this flag is independent of
`--show-web-fallback`. Switching keeps the same Guppie game state and audio;
an alternate can choose keyboard and gamepad overrides as described below. Switching does
not occur automatically on GPU failure. Both flags can be
combined. ASCII Animator alternates declare
`@App type = ascii-animator`, an `@AsciiAnimator` scene, and `@Logic` with
`initialize`, `tick`, a canvas array, and `action paint(game)` accepting one
snapshot argument. The host calls `paint` at the scene's FPS in an isolated
worker and renders its canvas records with the existing ASCII Animator browser
renderer. Use the `game` parameter to read Guppie state; assignments affect
only the snapshot, not the game. The existing Guppie UI remains overlaid.
The teaching site's Guppie Pong showcase exports the same game with both
`--show-web-fallback` and `--show-alternate-renders`, so its embedded and
standalone views offer the same manually selected renderers.
Pong's ASCII and Pixel alternates animate seven pickup types, trails, active
powers, impact and collection bursts, goal flashes and match results. Their
decoration phase advances during play and results and freezes while paused;
effects and power states come from the match snapshot.
Pixel and Pixel 3D alternates use their normal scene, assets, and `@Logic`,
including `start` and `tick` actions, plus a one-argument `paint(game)` action.
The engine runs `initialize` once when present; the host invokes `paint` for
each snapshot without invoking `start` or `tick`, then renders the authored
layers or 3D things with the corresponding Pixel engine in an isolated worker.
Ordinary Pixel scene controls, commands, persistence, audio, menus and
presentation UI, and logic keys and timers, are not
supported; the Guppie overlay remains in charge of the UI. Resolution must be
32–1024 pixels per axis and `tick_rate` must be 1–60. Only the selected
alternate's worker runs, and switches do not restart the match.
ASCII alternate scenes do not support keys, audio, commands, or ASCII 3D. Missing
files and unsupported app types fail explicitly when enabled. Up to 16 named
entries are supported; names use letters, digits, underscores, or hyphens.
See [`pong-ascii.rune`](../../examples/games/guppie/pong/pong-ascii.rune).
Pong's [`pong-pixel3d.rune`](../../examples/games/guppie/pong/pong-pixel3d.rune)
renders a 640×360 court with rotating pickup frames and distinct models for all
seven powers. Ball trails and markers show hyper, freeze charge and Spread Shot;
paddle markers show burn, freeze and vines, with broken paddles and a
collection spark. Paddle length reflects wide and shrink effects. Multiple
active effects can appear together.
Native builds ignore alternate renderers.

For a GPU alternate, declare a `guppie-render` document with a `@Render` whose
name matches `scene`. Its `source` names a VectorMetal graphics file relative
to the declaration, and `bindings` use the same validated Guppie state-to-buffer
syntax as the main renderer:

```rune
@App
type = guppie-render
scene = court

@Render/court
source = "./arena.rune"
bindings:
    court[0].position = [ball_x, ball_y]
```

The shader and its own buffer layout are compiled and embedded in web and HTML
output when alternates are enabled. Its optional `controls` map follows the
same profile rules below. Selecting it manually requires WebGPU; failure is
displayed and does not automatically select another renderer. GPU alternates
run only while selected and show an FPS estimate. See Pong's
[`pong-gpu3d.rune`](../../examples/games/guppie/pong/pong-gpu3d.rune) and
[`pong-gpu3d-shader.rune`](../../examples/games/guppie/pong/pong-gpu3d-shader.rune)
for a perspective 3D arena with a fast-moving nebula, animated paddle and ball
lighting, orbiting pickups, state-driven trails and power effects. The goal
posts and line at the scored-on end flash for either player, including the
winning point. Its projection maps decreasing game Y to upward screen movement
for paddles, balls and pickups.

An alternate may select keyboard and gamepad overrides according to a string field in the
Guppie game state. Declare `@Render/<scene>` using the alternate's scene name,
and define the referenced `@Controls` profiles in the alternate file:

```rune
@Render/court
controls = {"state":"status","cases":{"playing":"pong_3d"},"hints":{"playing":"MOVE: LEFT / RIGHT OR W / S"}}

@Controls/pong_3d
keys:
    ArrowLeft -> up
    ArrowRight -> down
gamepad:
    Axis0- -> up
    Axis0+ -> down
```

Each case starts with the Guppie scene's keyboard and gamepad mappings. An override replaces
the inherited input or command for the same key; `null` unbinds it. Override
profiles may use `extends` to inherit other profiles in the alternate document.
Inputs must be used by the game and commands must name parameterless game
actions. Gamepad mappings use the same `@Controls` syntax as other engines;
touch remains inherited from the base profile. The `state` must name a non-array string
state path; there may be 1–16 cases. Unmatched states use the original controls.
Optional `hints` map case names to ASCII text of at most 120 characters.
Changing renderer or effective case clears held keys; the game, audio and clock
continue. GPU and Canvas 2D views use the original scene controls. Pong's Pixel
3D view uses Left/Right and the horizontal gamepad stick for movement while
playing, but retains the keyboard keys for difficulty selection on the title
screen.

The fallback file has one `@Canvas2D` section with `size = [width, height]`
(the same aspect ratio as the game)
and an ordered `draw:` list of JSON objects. Supported `type` values are
`rect`, `circle`, `diamond`, `line`, `text`, and `fps`. Every shape has
center `x`, `y` and hex `color` (`#RRGGBB` or `#RRGGBBAA`). Rectangles
require `width` and `height`, circles and diamonds require `radius`, lines
require `x2` and `y2`, and text requires printable ASCII `text`. Geometry
values may be numeric literals or strings naming numeric game-state paths.
`for_each` repeats a shape for an object array and `item.field` refers to the
current item. `when` names a numeric path: positive values show the shape, or
`equals` selects an exact numeric value or `not_equals` excludes one. Optional `stroke`, `line_width`,
`glow`, `rotation` (radians per second), `height_scale`, and `font_size` style
the shape. `fps` displays the render-frame estimate, clamped to 999 and shown
as `<=10` when the frame interval reaches the 0.1-second clamp. Colors are CSS
sRGB. Up to 512 shapes and 1024 collection items are supported. Invalid
declarations fail export; invalid runtime values display an error. This is a
simplified renderer, not a WGSL translator. See
[`pong-canvas2d.rune`](../../examples/games/guppie/pong/pong-canvas2d.rune).
Native builds ignore the browser fallback.

The [Guppie Pong example](../../examples/games/guppie/pong/README.md) uses
CPU-side game logic with a VectorMetal renderer. For in-process testing,
run `vectrune examples/games/guppie/pong/pong.rune`; this uses the Rune
interpreter and does not invoke Cargo or create a game executable. It requires
the default `guppie-preview` feature and a compatible GPU. 3D scenes support individual unshared top-level model records and shared SideLevel host records as well as
fixed and bounded dynamic model collections, for example
`vectrune examples/games/guppie/dynamic_gallery/gallery.rune`. The same
same live scene limits and checked index rules apply in preview and standalone builds.
The direct preview reports setup stages on stderr while it prepares the
interpreted game and opens the native window; it does not start a web server.
Build with
`vectrune build examples/games/guppie/pong/pong.rune -o pong` or
`vectrune guppie build examples/games/guppie/pong/pong.rune -o pong`.
Native builds report logic, controls, UI, scene/shader and native compilation
stages on stderr. They reject an existing output path before compiling game
logic unless `-f` or `--force` is supplied. Rebuild the CLI from the current checkout if an older installed
executable does not recognize newer Guppie features.
For inferred custom scalar fields on dynamic model instances, direct field
truthiness and equality checks in `if`, `else if`, or `stop when`, including
within logical expressions, treat absent fields as missing; `!` reverses
truthiness. Other direct reads and compound updates still report a missing or
invalid field.
The browser host uses the fixed-step and keyboard lifecycle in
`runtime/guppie/lifecycle.js`. An experimental native lifecycle core is in `runtime/guppie/native.rs`;
`src/apps/guppie/native_logic.rs` generates Rust for a restricted action profile.
The experimental native scene compiler maps keyboard controls to compiled
actions and generates validated CPU-to-GPU state bindings. A presentation-neutral
host drives that scene and calls the native VectorMetal buffer upload primitive;
a GPU integration test renders the Pong shader after a simulated keypress.
The `runtime/guppie/window.rs` adapter connects these components to a native
window. Standalone game actions compile to machine code; the direct preview
interprets them in QuickJS. The GPU text overlay draws application-authored positions,
scales, linear RGBA colors and bound state. Text supports printable ASCII and
newlines only; unsupported characters fail explicitly.

Guppie action blocks can trigger declared `@Sound` and `@Music` assets with
`sound.play`, `music.play`, `music.stop`, `music.pause`, and `music.resume`.
`sound.play` accepts one non-null string expression, so a local, state field,
action parameter, or conditional can select a sound:

```rune
local cue = urgent ? "alarm_fast" : "alarm"
sound.play cue
```

Sound names resolve case-insensitively against declared `@Sound` assets.
Unknown literal names fail compilation; unknown computed names fault the
running action before subsequent statements execute. A second sound argument
is not supported in Guppie.
`music.play("theme", 4, 0.45)` starts at beat 4 and crossfades for 0.45
seconds; the beat and fade are optional numeric expressions. Fades are clamped
to 0–5 seconds, and non-finite beat or fade values become zero. Assign
`music.tempo = 140` to change the running tempo at a scheduled beat; values
outside 20–400 BPM (including the endpoints) and non-finite values are ignored.
These actions use the shared Rune-Web synthesizer with Web Audio in the browser
and native PCM output in native games; if no native audio device is available,
the game logs a warning and continues silently.
Pong demonstrates an ambient title loop with a wordless synthesized choir that
begins on the first focused tick, a separate match theme, and paddle, wall,
pickup, point, and match-result effects. Its
Rune state tracks ball trails, impacts, and timed power-ups for the neon arena
shader. Green orbs widen the last hitter's paddle, gold orbs speed the ball,
blue orbs charge a freeze ball that freezes the opposing paddle for three seconds
after its return, and pink orbs shrink the opponent's paddle. Red orbs ignite
the opponent's paddle: its second return still bounces the ball, then the paddle
breaks and cannot return another shot until the next point. Lime orbs halve
opponent movement for five seconds. Purple orbs enable Spread Shot for the
rest of the rally: each paddle return adds two balls up to a total of 24.
New balls start moving on the next tick. Any ball can collect an orb or consume
the shared freeze charge; hyper changes all balls' horizontal speeds. The first
goal clears all balls and scores once. Balls crossing in the same tick are
checked in deterministic order (original ball first, then extra-ball creation order).
Size and speed effects last eight seconds;
a freeze charge lasts until the opposing return.
All clear at a point. Different effects can coexist; size effects replace each
other on a paddle and timed effects can be refreshed. Pong selects pickup types
and positions pseudorandomly, influenced by title timing and movement. A pickup
can spawn every two seconds up to three at once; the timer pauses when full,
and placement retries when an existing pickup is too close. Each expires after
ten seconds. Pickups materialize and burst on collection; goals trigger
a fanfare and banner. Winning the match adds animated fireworks and a victory
banner; losing darkens the arena with animated rain and a defeat banner. Each
result has its own sound and remains until Enter or R returns to the title.
During play or pause, R quits the match to the title; Escape closes the game.
Each pickup has its own rotating symbol and color,
including branching balls for Spread Shot, inside a square and a rotating
3D-style diamond. Pong's upper-right FPS display
estimates render FPS from the most recent `frame.delta`, not the fixed logic
tick rate. It displays `---` without a sample, caps the value at 999, and shows
`<=10` when the window's 0.1-second delta clamp prevents an exact lower reading.
The
title screen lets players choose CPU difficulty using Left/Right or 1 (Easy),
2 (Normal, the default), or 3 (Hard). The highlighted card shows the choice,
which remains selected when resetting a match. Q/E selects the match target:
first to 3, 5, 7 (the default), or 11 points. The target also remains selected
on return to the title and cannot be changed during a match. Both settings
are in memory only and reset to defaults when the game closes.
The CPU tracks the rightmost incoming ball on its half at a difficulty-dependent speed,
with a temporary speed boost until the first paddle hit of a serve. The
[example README](../../examples/games/guppie/pong/README.md) lists controls
and pickup timing. The native
audio scheduler continues pumping declared `loop = true` tracks until stopped
or paused; resume continues playback.

The initial 2D profile requires one game, scene, keyboard controls, logic, camera,
render source and text UI. Tick rate is 1–120 Hz; actions and expressions are
restricted to the subset in `src/apps/guppie/native_logic.rs`. Render sources
are VectorMetal graphics documents, resolved relative to their declaration.
Structured native state supports homogeneous scalar maps when an object
contains keys that are not Rune/Rust identifiers, or when an action indexes a
top-level or dotted state object with brackets. In the latter case its initial
values must all have the same scalar type, even if its keys are identifiers.
Keys remain strings, so
numeric-looking keys such as `"01"` are accessed as `campaign.defeated[code]`
where `code` is a string. Reads and assignments support a string key
expression, including a field of an indexed record such as
`campaign.weapons[stages[selected].unlocks] = true`. Identifier keys can
also be accessed using dotted paths such as `campaign.weapons.volt`. A
missing boolean key does not compare equal to either boolean
value, and evaluates to false in a boolean condition. Assigning a missing key
creates it; missing numeric or string keys fault the action. Map values must
all be booleans, numbers, or strings of one type. Nested objects
inside these maps and mixed value types are not supported. Maps may be replaced
with a same-typed object literal, including an empty literal, either directly
or inside a replacement of their containing record. Map aliasing, compound
updates and objects nested inside arrays as maps are not supported. The native compiler
uses an ordered map, so lookup is logarithmic in the number of keys; small
campaign maps do not require linear scans. Map lookup faults propagate through
native initialization, ticks, and commands to the presentation host.

Top-level scalar state initialized to `null` is inferred from its action
assignments and compiled to Rust `Option<bool>`, `Option<f64>`, or
`Option<String>`. All non-null assignments must use the same scalar type.
Assignment, `==`/`!=`, and nullable ternary branches preserve null without
substituting zero, false, or an empty string. A nullable boolean is false in a
condition when absent. Text UI displays absent scalar state as `"null"`.
Logical operators accept both `and`/`or` and `&&`/`||`, with short-circuit
evaluation. Numeric arithmetic, ordered comparisons, and supported math
functions accept optional numbers, except nullable fields in generic local
collections. Explicit `null` coerces to zero; a missing field or a field read
from a null record produces `NaN`. For example:

```rune
state:
    value = null
    result = 0
action update():
    result = value + 2
    value = 3
```

`result` is 2. Numeric compound assignment to an optional scalar remains
unsupported. Native shared host-record fields reject non-finite writes; the
interpreted snapshot serializes non-finite numbers as null, so this edge case
does not yet have full native/preview parity.

An undeclared numeric state variable assigned in multiple actions can also be
inferred when an action reads and reassigns it, for example:

```rune
action reset():
    counter = 0
action tick():
    counter = min(30, counter + 1)
```

The compiler can also infer an undeclared numeric state variable from a direct
assignment of another numeric state variable, including another inferred
number. This copies the value at assignment time; later changes to the source
do not change the copy:

```rune
action setup():
    counter = 30
    maximum = counter
```

Copies and their sources remain absent until assigned. Copying an absent
inferred number preserves an absent value; dependencies can be inferred even
when the copy's name sorts before its source.

The variable remains absent until assigned; an absent read compares equal to
`null` and numeric arithmetic produces `NaN`. A direct local copy retains
this absent behavior. Assignments require numbers or another supported implicit
number; explicit null and compound assignments are unsupported. Initialize
the variable before arithmetic: non-finite values do not have full native and
preview snapshot parity. Direct UI, GPU and 3D bindings to implicit numeric
state are unsupported; after initialization, assign a numeric expression such
as `display_counter = counter + 0` to declared state for presentation.
An inferred number or its direct local copy can also be assigned to a
non-null top-level numeric state field or fixed record field, for example
`camera.angle = heading`. If the source is absent, native and Guppie preview
fault before updating the destination. This direct assignment does not yet
cover dynamic array elements, local record fields, shared host records, or
explicitly nullable numeric state as destinations. A direct numeric field of a
nullable SideLevel host record can also be copied into a non-null top-level
numeric state field or fixed record field, for example `player.z = boss.z`.
The assignment faults before the destination is changed if the host record or
field is missing or null. Arithmetic on nullable fields follows the separate
nullable numeric rules rather than this checked-copy behavior.

Guppie supports `distance(ax, ay, bx, by)` for numeric expressions and
`distance(a, b)` for supported record paths with present numeric `x` and `y`
fields. Both forms use two-dimensional Euclidean distance; `z` is ignored.
Record paths can include collection elements with a literal or simple numeric
variable index, including loop variables. An absent implicit model state point
returns zero as in Rune-Web; when either point is such a model state, neither
point may be indexed. Other nullable records, missing or nullable coordinates,
computed index expressions, and nonnumeric coercions are not supported in
the native profile. Array bounds remain checked. As with other numeric
expressions, non-finite results do not have full native/preview snapshot parity.
The `+` operator concatenates strings with strings, booleans, or numbers in
either operand order. Numbers use ECMAScript text formatting, including
exponents and non-finite results. Concatenation with nullable values is not yet
supported. String concatenation allocates as needed, so repeatedly rebuilding
long text in a game tick may incur allocation costs. The native compiler
borrows literal and simple scalar-state string operands where possible instead
of allocating temporary copies. For text that changes infrequently, keep the
cached value in app state and rebuild it when any of its inputs changes; take
care to include all dependencies so the display does not become stale.
Nested nullable scalar fields and voxel-world host objects are not yet
supported; these still block the experimental Neon Circuit native entry.

String expressions can also be selected directly from a nonempty string-array
literal, for example `local color = ["red", "blue"][choice]`. All elements
are evaluated before the numeric index. In the Guppie profile, a non-finite,
fractional, negative, or out-of-range index faults the action in both preview
and native builds; unlike ordinary Rune-Web, it does not yield an undefined
value. Numeric and mixed-type indexed literals are not supported.

Actions can declare mutable `local` or `let` scalar values using non-null
numbers, booleans, or strings. Locals declared at the action top level can be
read and updated in branches and loops and used to infer top-level nullable
scalar or record fields:

```rune
local remaining = limit
if input.spend:
    remaining -= 1
panel = {"count": remaining}
```

A scalar local may shadow a scalar state field within its action. Other actions
still see the state field. A local cannot shadow an existing local, array or
record. A record parameter cannot mask a different state record.
Declarations inside a
branch or loop are supported when all uses stay within that branch or loop;
unlike the browser's action-wide branch locals, they cannot be read after the
branch. A local may also contain an object literal with flat, non-null scalar
fields; its fields can be read and updated within the local's scope:

```rune
local move = {"target": position, "blocked": false}
move.target += speed
```

Local objects can be aliased without copying:

```rune
local selected = move
selected.blocked = true
```

Both names refer to the same stack-backed record. Neither the alias nor its
source can be reassigned while the alias is in scope. A flat local record or its
alias can also be passed by reference to a one-record-parameter action as
described below. Called actions cannot otherwise access caller locals. Local
objects cannot be copied. A local record with an inferred compatible nullable
state-record shape can be transferred into that state record, including inside
a whole-record literal. This is an ownership move, not a copy: the local must
have no aliases, must not be used after the transfer, and before the transfer
may only be reassigned with compatible record literals. The transfer must occur
in the local's own scope. The destination must already have an inferred shape;
nullable fields and shared nested arrays are not supported for this transfer.
Flat local records otherwise cannot be reassigned as a whole; nested objects
and nullable fields are not supported. Nullable locals and locals used to
infer nullable fields nested inside another record are also unsupported.

A local record may instead contain literal string arrays or literal arrays of
flat scalar records. Each array needs a nonempty initializer to infer its item
type and can hold at most 1024 items. Record-array items must all have the
same fields and non-null scalar types. Such a record can be replaced with
another matching literal record, and its arrays can be replaced with literal
arrays or read using `.length` and `len`. Array indexing, element mutation,
and array aliases are not supported. The record itself can be aliased subject
to the lifetime restrictions above, or moved into a compatible nullable record
when the exclusive-transfer restrictions hold.

```rune
local menu = {"choices":["START"],"actions":[{"action":"start"}]}
if ready:
    menu = {"choices":["START","BACK"],"actions":[{"action":"start"},{"action":"back"}]}
count = menu.choices.length
```

For example, the following transfers a local after its last use:

```rune
@Logic/game
state:
    panel = null
    ready = false
action template():
    panel = {"title":"READY","choices":["START"]}
action show():
    local menu = {"title":"READY","choices":["START"]}
    if ready:
        menu = {"title":"PAUSED","choices":["START"]}
    panel = menu
```

For a top-level fixed-shape state record, a local can instead alias the state
record without copying it, including when the state record is nullable:

```rune
local hero = player
hero.health += 1
```

Writes through `hero` update `player`. To preserve reference identity, native
compilation rejects reassignment of the alias or replacement of `player` while
the alias is in scope. Calls are allowed when the compiler can prove that
neither the called action nor any action it calls can replace `player`; field
updates remain visible through the alias. Calls that may replace the record are
rejected, even in a conditional branch. State-record aliases cannot yet refer
to nested records or be stored.
Nullable record reads and writes have the same behavior as direct state access.

Two top-level state records with the same nonempty, flat scalar fields can also
share an object by assignment:

```rune
state:
    source = {"x": 1, "label": "ready"}
    selected = {"x": 0, "label": ""}
action select():
    selected = source
    source.x = 2
```

After `select`, `selected.x` is 2. Replacing either state record with a new
literal does not replace the object held by the other. Native UI, GPU bindings,
and 3D cameras read the current shared value. This support requires identical
field names and scalar types; nullable, nested, and model-shaped records are
not supported by this mechanism. A separate restricted path supports nullable
SideLevel host records; see [voxel worlds](voxel-worlds.md).

Native Guppie supports a restricted implicit model state record when an
undeclared name is assigned a model object literal, used by another action,
and directly pushed into a scene-bound dynamic model collection:

```rune
action create():
    marker = {"x": 1, "y": 2, "model": "crate"}
    models.push(marker)
action move():
    marker.x += 1
```

The state record and collection share the same model. Reassigning `marker` to
another model literal leaves the existing scene object unchanged. Before its
first assignment, native access faults. Objects require `x`, `y`, and `model`
and may contain the renderer fields above; other fields, null assignment,
record aliases, and indirect model-record discovery through implicit arrays
are not supported by this path. Missing optional fields become the renderer
defaults when pushed to the scene; a native read or compound update before
that faults.

A separately declared, unshared top-level model-shaped record can infer a
missing renderer field from a direct field assignment:

```rune
@Logic/game
state:
    actor = {"x":1,"y":2,"model":"hero"}
action tilt():
    actor.pitch = 30
action reset():
    actor = {"x":1,"y":2,"model":"hero"}
```

The inferred field is absent until assigned and becomes absent again if a
whole-record replacement omits it. Supported inferred fields are `x`, `y`,
`z`, `model`, `angle`, `pitch`, `scale`, `visible`, and `dissolve`, with their
usual non-null scalar types. Null assignments, compound updates, and UI/GPU
bindings to the potentially absent field are unsupported, except when the
record itself is listed as an individual model in `@Scene things`.
Numeric expressions use NaN for an absent inferred numeric field; as with
implicit numeric state, non-finite snapshot behavior is not fully equivalent
between native and preview. This facility does not infer arbitrary custom
fields from direct assignment.

An unshared top-level model record may be listed directly in `things`:

```rune
@Scene/demo
camera = camera
things = ["actor", "scenery"]

@Logic/demo
state:
    actor = {"x":2,"y":1,"model":"hero","visible":true}
    scenery = []
```

In native builds and in-process 3D preview, changing the record's model,
transform, or visibility updates its GPU instance. The record requires
numeric `x` and `y` and a string `model` in its inferred schema. Visible
instances require present coordinates and a declared model; absent `z`,
`angle`, `pitch`, `scale`, `visible`, and `dissolve` use the same defaults as
model collections. A record with `visible = false` is not drawn and may omit
its other renderer fields. A top-level shared SideLevel host record may also
be bound directly in `things`; null or hidden records are not drawn, and a
visible record must provide valid coordinates and a declared model. Updates
through shared aliases are reflected in the next snapshot. Nested records and
other shared record types cannot be used as individual models. These instances
count toward the scene's existing instance and live model-part limits.

An implicit model array can also be shared across actions when its model
objects are linked to a scene-bound dynamic collection:

```rune
action create():
    pending = []
    local marker = {"x": 1, "y": 2, "model": "crate", "lane": 0}
    pending.push(marker)
    models.push(marker)
action move():
    for marker in pending:
        marker.lane += 1
```

The local record or a collection-element transfer must establish the link to
the scene collection. Model objects share identity, including custom scalar
fields; `pending = []` replaces the array without changing models already in
the scene. Before initialization, iteration and pushes do nothing, while
indexed access faults in a native build. Omitted renderer fields receive defaults
when the object is inserted into a scene collection, not into the implicit
array. Arrays support indexing, bounded iteration, and pushes, but only `[]`
replacement is supported. Array aliases, `delete`, `remove_at`, `slice`, null
assignment, GPU/UI bindings, and passing the array itself as an action
argument are not supported. Model fields follow the local-model restrictions below, including
non-null `x`, `y`, and `model` and a 1024-element capacity. Other implicit
structured state, including arrays without a scene-model link, remains
unsupported, except for the fixed-shape flat records and arrays below.

An implicitly created flat scalar record can be captured in one action and
used by another:

```rune
action capture():
    saved = {"x": camera.x, "y": camera.y}
action move():
    camera.x = saved.x + 1
```

The compiler infers a fixed, nonempty shape of numeric, boolean, or string
fields. Subsequent replacements must be object literals with the same fields
and types. Before the first assignment the property is absent; reads follow
nullable-record semantics and writes to its fields fault. Declare aliases with
`local` to keep them within the action. Local aliases and
supported record-action arguments can mutate the same record, but replacing the
record while such an alias is in use is rejected. Escaping or persisting an
alias, null assignment, nested fields, and model-shaped records are not
supported by this path, except for the implicit-array fields described below.
See `tests/guppie_interpreter.rs` for preview and native examples.

An implicit array can also hold flat records constructed with object literals:

```rune
action capture():
    saved = []
    for model in models:
        saved.push({"x": model.x, "visible": model.visible})
action reset():
    saved = [{"x": camera.x, "visible": true}]
action move():
    for item in saved:
        item.x += 1
```

An implicit array can also be created and used within one action; it remains
state after the action returns. The compiler gathers record constructions
across actions and infers a compatible shape. Scalar fields omitted by some
records are optional: absence is distinct from `false`, zero, and an empty
string. Explicit null and nullable values cannot be assigned to these
optional fields. Non-null scalar fields may also be read from supported scene
models and SideLevel entities. Inference follows supported loop indices, collection
element aliases, and scalar locals, including when a source collection is
inferred later. A field may also be a literal string array, for example
`{"label": "Buster", "args": ["buster"]}`, or a literal numeric array such as
`{"label": stage.name, "args": [i]}` inside a supported loop. Numeric arrays
require finite values and hold at most 1024 items. Such fields currently support
only `.length` reads; indexing, mutation, passing or storing their array
references are rejected. Array-valued fields cannot be omitted from individual
records.

The outer array can be indexed
and iterated across actions, and its elements can be mutated through a
short-lived local alias or supported record-action argument. Before the
assignment, pushes and loops do nothing and indexed access faults. A literal
array of matching object literals or `[]` can replace the array; the literal
items are evaluated before replacement. Array aliases, transferring object
references into other collections, `delete`, `remove_at`, `slice`, null
assignment, GPU/UI bindings, and passing the array itself as an action
argument are unsupported. The capacity is 1024 records.

An implicit array can be stored in a field of an implicit record or an
initially null top-level record:

```rune
action build_menu():
    entries = [{"label": "START", "args": ["play"]}]
    menu = {"title": "MENU", "items": entries}
action add_entry():
    entries.push({"label": "QUIT", "args": ["quit"]})
action replace_entries():
    entries = []
```

The field shares the original array: pushes and element changes are visible
through the record, and replacing `entries` does not replace the array stored
in `menu`. The source must have been initialized before capture. The record
field currently supports only `.length` reads; direct indexing, mutation,
array aliases, nested records, and capturing a different array source in that
field are not supported. Replacing the record must use a literal referring to
the same source. The retained array cannot be bound directly to GPU or UI.

A parameterized action can receive one flat local record, top-level state
record, or top-level dynamic collection element, including an alias or a
nullable state record:

```rune
action heal(target):
    target.health += 1

action heal_twice(target):
    call heal target
    call heal target

action tick(input):
    local hero = player
    call heal_twice hero
```

The parameter refers to the original record; updates are not copied. This
subset specializes the action at each call site, so `stop` returns from the
called action rather than its caller. An action receiving a state record can
call parameterless actions or forward the record to another supported
record-parameter action, provided none can replace the source. Recursion is
rejected; record-parameter action expansion is limited to 128 nested calls and
4096 expansions per compiled action. The parameter cannot shadow state, and
neither it nor its source can be reassigned. These record-reference actions
cannot receive fixed-array elements, nested records, or additional scalar
arguments, except for the SideLevel spawn form below. An action receiving a local record cannot call
other actions or access the caller's record by its original name unless that
name is also its parameter. Each such action must have a supported
call site. Record-parameter actions are not host commands.

The native host also exposes `command_with_args` for external actions with up
to six parameters whose types are uniquely inferred as booleans, numbers, or
strings. It checks the argument count and each argument's type, and rejects
non-finite numbers. These scalar actions are not keyboard or browser commands:
`@Controls` command bindings still require parameterless actions. Record
actions can also expose one flat record parameter with up to six uniquely
inferred optional boolean, number, or string fields. The host accepts a
`BTreeMap<String, ActionValue>` for that parameter, treats omitted and null
fields as absent, rejects unknown fields and mismatched types, and rejects
non-finite numbers. Record fields are not nested; these actions are not
keyboard or browser commands.

```rust
host.command_with_args(
    "select_stage",
    &[lifecycle::ActionArgument::Number(3.0)],
)?;
```

A call can also pass a SideLevel result's `spawn` record alongside scalar
arguments and fixed two-string array fields:

```rune
action describe(origin, colors):
    marker_x = origin.x
    marker_color = colors[0]
action load():
    local level = side_level("level_fg")
    local style = styles[0]
    call describe level.spawn, style.colors
```

In this form the host record is read-only. Array arguments are copied at the
call site and are read-only; the callee cannot access their original
collections or shared aliases directly. The callee cannot call other actions
or refer to the caller's SideLevel local by name. These restrictions also
apply to fixed two-string array arguments in scalar-only calls. Other nested
record arguments and mutable array arguments are not supported.

A scalar action argument can also be a direct numeric field of a nullable
SideLevel host record, for example `call show_boss boss.x, 2`. The value is
captured at the call site and can be forwarded to another scalar action or
compared with `null`. Copying it into fixed numeric state or a non-null
model field faults when it is missing or null. Arithmetic or ordered
comparisons on the nullable parameter are rejected because a missing field
and an explicit null have different numeric behavior. Compute arithmetic
directly on the host field before passing the result when needed; that
expression follows the host-record arithmetic rules. As with other nullable
model fields, preview validates collection snapshots after an action, while
native model construction checks immediately.

An element argument is checked and its index captured once before the action
runs. Field updates through the parameter affect the original element even if
the index variable changes. While the element is borrowed, actions and their
callees cannot resize any dynamic collection; the called action cannot contain
loops. It may forward the element to another supported record-parameter action.

A local can also alias an element of a top-level dynamic collection:

```rune
local selected = objects[index]
selected.x += 1
```

The index is checked and captured when the alias is declared, so later changes
to `index` do not redirect it. Mutations through the alias affect the original
element. While it is in scope, native compilation rejects alias reassignment,
nested loops, and resizing any dynamic collection. Calls with no arguments or a
single record argument are allowed only when all transitively called actions
preserve collection lengths and ordering. These restrictions keep the captured element stable. Aliasing fixed-array elements,
nested collections, or local collections is not supported.

Native `match` supports non-null number, boolean, and string subjects with
same-type case expressions, comma-separated alternatives, and `else`, `_`,
`default`, or `*` as a catch-all. The subject is evaluated once and the
first matching case runs. Mixed-type and nullable matches are rejected.

State initialized to `null`, including a field within a non-nullable record,
can also infer a fixed-shape record from object-literal assignments, including
ternary branches and replacements of its containing record. Every replacement
must have exactly the same fields and fixed array lengths, except for the
restricted variable arrays described below. Fields may be
non-null boolean, numeric, or string values, fixed arrays, or nested
non-nullable records. Their types must be inferable from a record assignment
using expressions supported by the native profile.
The generated `Option<Record>` stores the record inline; null checks do not
clone its fields. Records support `== null`, `!= null`, boolean conditions,
literal replacement, clearing to null, and individual scalar-field updates.
A field read from an absent record produces an absent scalar; writing a field
of an absent record faults the native host. Guard updates with `!= null`.
Whole-record copying, record equality, nullable fields inside nullable
records, and nullable-record GPU bindings are not supported yet. UI bindings
can explicitly read supported nullable-record fields as described below.
Conditional object or array fields can supply the inferred shape when all
branches have the same fixed shape; only the selected branch is evaluated.
For a supported array inside a nullable record, `.length` is absent when the
record is null, while `len(path)` faults if the record is null.

```rune
@Logic/game
state:
    hud = {"panel":null}
action tick(input):
    hud = {"panel":input.hide ? null : {"title":"PAUSED","selected":0,"choices":["RESUME","QUIT"]}}
    if hud.panel != null:
        hud.panel.selected += 1
        if hud.panel.choices.length == 2:
            hud.panel.selected = 0
```

An inferred nullable record can also contain a variable-length array of
strings or flat records with matching non-null boolean, numeric, and string
fields. Inference recognizes literal replacements across actions and branches with
different lengths, including empty arrays, and conditional literals with
different lengths. It can also promote a literal-inferred field when a
later assignment uses a read-only conditional local array. At least one branch
must provide the element type. Replacements accept array literals, conditional
array literals, or compatible read-only local arrays; each is limited to 1024
items. Local transfers copy the array and record fields. Array aliases,
indexed access and mutation, and other element types are not supported;
`.length`, `len(path)`, and whole-array replacement are supported. These
restrictions prevent observing differences in array or record identity.

```rune
@Logic/game
state:
    panel = null
    ready = false
action update():
    local choices = ready ? ["ENTER", "BACK"] : ["BACK"]
    panel = {"choices":choices}
action template():
    panel = {"choices":["BACK"]}
action longer():
    panel = {"choices":["ENTER","BACK","QUIT"]}
```

In this example, the literal assignment supplies the record shape and the
conditional local array identifies `choices` as variable-length.

Fixed arrays may be nested in records or other arrays. Literal-index reads
and writes work at any supported nesting level; `.length` and `len(path)`
also work for nested arrays, with literal indices in `len` paths.
Each fixed array keeps its initial length, including zero, and each has at
most 1024 elements within the existing nesting and total-state limits.
Nested empty arrays use a zero-sized Rust tuple: assigning `[]` is allowed,
unless an array directly inside an unshared top-level record is inferred as a
variable record array as described below. Otherwise, adding elements,
indexing them, and assigning array lengths are rejected. Fixed arrays
introduce no heap allocation. Top-level empty arrays retain
their existing dynamic collection inference; computed nested indices remain
unsupported.

An initially empty array directly inside an unshared top-level record can
infer a variable-length array of flat scalar records from literal
replacements. The compiler merges their boolean, number, and string fields;
fields omitted by some elements remain absent. A field initialized from an
inferred numeric state value is also absent when that value has not yet been
assigned. Every supplied value must have a consistent type, and explicit
`null`, nested values, indexed access, element mutation, and aliasing are
unsupported. Arrays support whole-array literal replacement, including
conditional literals, and length reads, up to 1024 elements. These
restrictions preserve field presence; UI and GPU bindings to these arrays are
not supported. Such a field may also capture one implicit generic array by
reference, either directly or in a whole-record replacement. Mutations of the
source array remain visible; rebinding it does not change the captured array.
Capturing before the array is initialized faults. The field may subsequently
be replaced with a supported literal array, whose record shape is inferred
independently. Other array sources and nested array aliases remain unsupported.

```rune
@Logic/game
state:
    hud = {"rows":[]}
action show():
    hud = {"rows":[{"label":"HP","value":8,"icon":"full"},
                   {"label":"ENERGY","value":3}]}
action clear():
    hud.rows = []
```

```rune
@Logic/game
state:
    hud = {"rows":[]}
    count = 0
action build():
    entries = [{"label":"HP"}]
    hud = {"rows":entries}
action append():
    entries.push({"label":"ENERGY"})
    count = hud.rows.length
```

Non-nullable records and fixed arrays accept whole literal replacements,
including ternary branches and nested literal-index targets. Replacements must
preserve record field types and fixed array lengths. For an unshared top-level
record, replacements may omit scalar fields declared in its initial value or
introduce boolean, number, and string fields that were initially absent. Added
fields must have one consistent, non-null scalar type across the literal
replacements used for inference. Fields remain absent until assigned and may
be omitted again in a later replacement. They support null comparisons and
direct scalar writes; newly added fields cannot be assigned `null` or copied
from a nullable scalar. Potentially absent numeric fields do not support
arithmetic or ordered comparisons, and potentially absent fields cannot be
bound to native UI or GPU. Inference follows supported action and branch-local
scalar variables and numeric loop indices at each replacement; locals do not
escape their scope. Omitting initially declared structured fields is
not supported by this facility:

```rune
@Logic/game
state:
    hud = {"title":"ready","active":true}
action hide_title():
    hud = {"active":true}
    if hud.title == null:
        hud.title = "paused"
action show_indicator():
    hud = {"title":"ready","active":true,"indicator":true}
action show_countdown():
    local remaining = 30
    hud = {"title":"ready","active":true,"countdown":remaining / 30}
```

An unshared top-level record may also gain an array field when all supplied
values for it are empty array literals. The field stays absent until supplied,
and omitting it in a later whole-record replacement removes it. For example:

```rune
@Logic/game
state:
    hud = {"title":"ready"}
action show():
    hud = {"title":"open","slots":[]}
action hide():
    hud = {"title":"ready"}
```

`hud.slots.length` is absent before `show` and after `hide`; when present it is
zero. `len(hud.slots)` faults when the field is absent. Direct replacement
with `[]` is supported, but nonempty arrays, null, indexed access, mutation,
array aliases, direct iteration, and UI/GPU bindings are not supported. An
empty-only field does not infer a future element type.

Numeric and boolean values and fixed-array storage remain inline; new string values still
allocate their string contents. Record literal fields are evaluated in source
order, including in nullable and nested records. The compiler builds a
replacement before assigning it, so a failed checked read leaves the target
unchanged rather than partially updating its fields. Whole-record/array copying
and map replacement are not supported. Preview snapshots validate record fields
and array lengths.

An unshared top-level record can also gain a new optional record field through
a direct object-literal assignment or whole-record literal replacements. Each
supplied value must be a nonempty object with compatible boolean, number,
string, string-array, or supported shared model-array fields. Scalar
fields may be omitted in some replacements; string arrays must appear in every
replacement and have at most 1024 elements. Differing string-array lengths are
inferred as variable-length arrays, with whole-array replacement and length
reads only. The added record and omitted scalar fields remain absent until
supplied. They support null comparisons and scalar writes, but cannot be
explicitly assigned `null` or copied from nullable scalar values. Potentially
absent numeric fields do not support arithmetic or ordered comparisons. The
record cannot be aliased or bound to native UI or GPU bindings. Nested objects,
literal arrays of records, and omitted array fields are not supported by this
inference. For fixed-length arrays the existing fixed-array restrictions apply.
An array field may instead capture one implicit generic record array by
reference, provided every supplied version of the added record names the same
initialized array source. Changes to the source array remain visible; rebinding
the source does not replace the captured array. The captured field permits
length reads only, not indexing, mutation, aliases, or UI/GPU binding. Omitting
the added record in a replacement removes it.

```rune
@Logic/game
state:
    hud = {"title":"ready"}
action show():
    hud = {"title":"paused","overlay":{"lines":["PAUSED"],"scale":2}}
action transition():
    hud = {"title":"loading","overlay":{"lines":[]}}
action hide():
    hud = {"title":"ready"}
```

For example, `entries = [{"label":"START"}]` followed by
`hud = {"title":"menu","grid":{"items":entries}}` retains `entries` in
`hud.grid.items`; later pushes to `entries` are visible through the grid.

An added field of an unshared top-level record may instead capture one implicit
record by reference in whole-record literal replacements. Every supplied value
for that field must name the same implicit record. The implicit record may
contain a supported shared implicit array. Capturing an uninitialized record
leaves the field absent; otherwise, changes through the source record or its
shared array remain visible through the captured object. Rebinding the source
does not change the captured object. Omitting the field from a later
replacement removes it. Direct field replacement, nested access through the
captured field, aliases, and UI or GPU bindings to the captured record are not
supported; access the source using its existing supported operations.

```rune
@Logic/game
state:
    hud = {"title":"ready"}
action build():
    entries = [{"label":"one"}]
    panel = {"title":"menu","items":entries}
action show():
    hud = {"title":"open","panel":panel}
action hide():
    hud = {"title":"ready"}
```

```rune
@Logic/game
state:
    hud = {"title":"READY","meters":[],"panel":{"selected":0}}
action tick(input):
    hud = {"title":"PAUSED","meters":[],"panel":{"selected":hud.panel.selected + 1}}
```

```rune
@Logic/game
state:
    hud = {"meters":[],"rows":[{"values":[2,4]}]}
    count = 0
action tick(input):
    hud.meters = []
    hud.rows[0].values[1] += 1
    count = len(hud.meters) + len(hud.rows[0].values)
```

```rune
@Logic/game
state:
    message = null
action start():
    message = "READY"
action tick(input):
    message = input.dismiss ? null : "READY"
```

```rune
@Logic/game
state:
    defeated = {"01":false,"02":false}
    stage_code = "02"
action tick(input):
    if defeated[stage_code] != true:
        defeated[stage_code] = true
```

UI styles use `[x, y, glyph_scale, r, g, b, a]` in game window coordinates;
they scale to a centered contain canvas. Camera declarations are restricted to
`fit = contain`, `origin = top-left`, and the game aspect ratio; shaders must
implement their own coordinate transform, as the host does not apply the camera.
For a perspective crawl, set `crawl = story` and `crawl_progress = travel`
under `@UI`. Bind `story` to multiline text and `travel` to a number from
0 to 1. Rows enter at the canvas bottom and shrink toward the story style's
center X and horizon Y. The style sets their initial size and color. Blank
lines preserve paragraph spacing. The last row disappears at 1.

Set `fade = veil` independently to fade the scene and HUD to black. Bind
`veil` to a number from 0 (clear) to 1 (black). Each effect needs a distinct
binding and a style. Numeric control styles are ignored. Rune actions drive
timing and scene changes. See the [Starfall campaign](../../examples/games/guppie/starfall/campaign.rune)
for a working example in native builds, preview and web exports.

An optional `panels:` block on `@UI` draws colored rectangles behind all text.
Each row names an existing text binding and has
`[x, y, width, height, r, g, b, a]` in the same contain-scaled coordinates:

```rune
@UI/hud
layout = top
bindings:
    prompt = prompt
styles:
    prompt = [420, 400, 2, 1, 1, 1, 1]
panels:
    prompt = [400, 380, 300, 70, 0.05, 0.15, 0.2, 0.9]
```

Panels appear only while their binding's displayed text is nonempty, and are
drawn in declaration order. Multiple panels may share one binding; a maximum
of 1024 panels is supported. Dimensions must be positive, values finite, and
colors linear RGBA in 0–1. To hide a panel, bind it to a string state set to
`""`; numeric and boolean bindings are displayed as text and remain visible.
Panels are presentation only: applications implement selection and keyboard
actions in Rune. An optional `cards:` block adds a selection card using two
existing text bindings, for the label and selection marker:

```rune
cards:
    normal = normal_selected, [530, 338, 220, 82, 0.04, 0.09, 0.15, 0.95, 0.12, 0.45, 0.44, 0.65]
```

The array is `[x, y, width, height, base RGBA, accent RGBA]`. The base is
visible when the label binding is nonempty; the accent and top stripe are
visible when the selection binding is nonempty. Clear both strings to hide a
card. Cards draw after panels and before text, in declaration order; each card
counts as three panels toward the 1024-panel limit. Their label and marker
positions still use ordinary `styles:`. Pong implements selection and keyboard
navigation in Rune.
Bindings may explicitly read a scalar field of one non-shared nullable record
or an omitted scalar field of an unshared top-level record with
`optional(record.field)`. A missing or null record or field produces empty
text. `optional(record.items[0])` also reads an inferred variable-length string
array; a missing index produces empty text. Indices must be literal integers
from 0 to 1023. `paragraphs(record.field)` behaves like `optional` for a string,
but converts `|` to line breaks. `selected(record.index, 0)` renders `>` when
the nullable record's numeric index equals the given literal index and renders
empty text otherwise. These bindings work in native, preview, and 2D browser
Guppie; nested nullable records and shared nullable records remain unsupported.

`meter(record.array, 0)` renders a 16-cell ASCII bar and numeric value from
an inferred flat record array captured by an unshared top-level record. Both
the local and captured array variants must provide a string `label` and numeric
`value` and `max`; numeric fields may be optional. A missing index renders
empty text, while absent/non-finite values or a nonpositive maximum render
`[INVALID METER]`. The filled portion is clamped to 0–16 cells. The literal
index must be in 0–1023. This binding works in native, in-process preview and
2D browser Guppie; it does not draw the source record's icon or use its color.
For example:

```rune
bindings:
    health = meter(ui.meters, 0)
styles:
    health = [20, 100, 1, 0.3, 0.9, 1, 1]
```

The experimental Guppie Neon Circuit entry uses these bindings to display
its existing title and other game-state panels, including five choice rows and
selection markers, along with detail, objective, notice, prompt, and up to three
life, weapon, boss, or escape meters. The meters use text bars rather than the
original HUD sprites. Enter
inherits the game's context-dependent `advance` command. The stage grid,
weapon wheel, pointer actions, and the separate pause overlay are not
yet supported by this entry.
State can also contain JSON-literal objects and nonempty fixed-size arrays.
Actions may read and assign scalar properties using literal indices, for example
`things[0].x += 1`, and read their size with `things.length` or `len(things)`.
Top-level fixed arrays also support computed numeric indices, for example
`things[selected].x = things[selected - 1].x` or `values[selected] = 3`.
The accessed scalar or object property must exist with the same type in every
element. Indices must be finite integers within bounds; otherwise the action
faults in preview and standalone builds. Literal out-of-bounds indices are
rejected at compile time. These fixed arrays do not support adding or removing
elements. Whole-object assignment, null, and empty arrays
are not supported there; the 3D collection profile below is an exception. Object keys
must be identifiers; nesting is limited to 16, arrays to 1024 elements, and
state to 4096 scalar leaves.

Actions can iterate a top-level fixed array of scalar values or objects with
Rune-Web's loop syntax, including an optional zero-based index:

```rune
for ball, i in balls:
    ball.x = ball.x + ball.speed
    total += balls[i].x
```

Literal lists of non-null JSON scalar values can also be iterated:

```rune
for offset in [-9, 0, 9]:
    aim = heading + offset
```

Literal lists must contain 1–1024 numbers, booleans, or strings; expressions,
objects, arrays, and null are not supported as elements. Iterations are
statically expanded, and item and index assignments affect local copies.
Calls are rejected if an item or index shadows state.

`for i in range(0, balls.length)` is also supported with one to three
arguments; numeric literals and fixed-array lengths are statically expanded,
with a limit of 4096 expanded iterations per action. For a dynamic collection,
`range(items.length)`, `range(0, items.length)`, and
`range(0, len(items), 1)` iterate over a snapshot of its initial length without
unrolling. They follow the same restrictions as dynamic collection loops:
no nested loops or resizing a dynamic collection in the body, and only calls
proven not to resize collections.
Native Guppie also accepts runtime numeric bounds and steps for non-nested
range loops. Bounds are evaluated once, must be finite, and the step must be
nonzero. A range exceeding 4096 iterations faults before its body runs; the
native host reports the error. This native limit is smaller than Rune-Web's.
An object loop variable refers to its array
element; assigning a scalar loop variable, range value, or index changes only
its local copy, not the array or the next iteration:

```rune
for ball, i in balls:
    i = balls.length - 1 - i
    ball.x = balls[i].x
```

An assigned index used to access a fixed array must meet the computed-index
rules above. `stop` exits the innermost loop. Computed indices for nested arrays
remain unsupported.

An empty top-level array not bound to `@Scene things` can hold a dynamic
collection of flat objects with scalar number, boolean, or string fields:

```rune
state:
    balls = []
    speed = 3
action spawn():
    balls.push({"x":0,"vx":speed})
action advance():
    for ball in balls:
        ball.x += ball.vx
```

The compiler infers the object's field types from an object-literal push whose
field expressions use literals or ordinary scalar state. Every object-literal
push in a collection must provide exactly the same fields and types. Nested
objects, scalar elements, untyped empty arrays without an inferable object
push, and inference from input are not supported. A collection holds at most 1024 objects; exceeding capacity faults
the action. The supported operations are `.length`, `len`, checked indexed field
reads and writes, `items.push({...})`, `array.push(items, {...})`,
`delete items[index]`, `items = remove_at(items, index)`,
`items = items.slice(start, end)`, and `items = []`.
`remove_at` truncates its index toward zero and leaves out-of-range or
non-finite indices unchanged, unlike checked `delete`.
Slice assignment accepts zero, one, or two numeric indices; the end is
exclusive. Indices truncate toward zero, negative indices count from the end,
and bounds are clamped to the collection length. The result is a new array
containing the same objects, so shared objects retain their identity. Only
assignment back to the same collection is supported; nullable model-array
aliases and direct replacement of record model arrays are excluded. As with
other collection replacements, slicing a collection in use by an active loop
or element alias is rejected.

Compatible top-level generic collections can share objects by pushing a checked
indexed element, or by pushing the current element of a collection loop:

```rune
state:
    physics = []
    render_data = []
action spawn():
    physics.push({"x": 1, "y": 2})
    for item in physics:
        render_data.push(item)
action move():
    physics[0].x += 1
```

Both collections reference the same object, so the change is visible through
`render_data` and its GPU bindings. A linked group needs an inferable
object-literal push and must use one exact flat scalar schema. During the loop,
only this specific transfer to another compatible collection is allowed;
resizing the iterated collection and other resizing remain rejected. Removing
an element from one collection does not remove it from the others.
Shared objects use reference-counted storage: creating each object allocates,
while adding a reference does not allocate unless the destination vector grows.
Unshared collections retain their original value storage.
Sharing between generic collections and local collections, record fields, or
3D model collections is not yet supported.

An action can also construct a non-escaping local collection of flat scalar
objects whose fields may differ:

```rune
local pieces = []
for i in range(0, 3):
    pieces.push({"x": i, "visible": true})
pieces.push({"x": 4})
for piece in pieces:
    if !piece.visible:
        piece.visible = true
    piece.angle = 90
```

The compiler infers the union of fields from pushes and array-literal
replacements, plus simple assignments through indexed elements, element
aliases, and collection loop variables. Inference uses literals, visible scalar
state or locals, and numeric range variables. Each field needs an inferable
boolean, number, or string type; fields added after construction are nullable.
Fields omitted from some objects become nullable; missing values compare equal
to `null`, and missing boolean values are false in boolean expressions.
Nullable numeric arithmetic and ordered comparisons, and nullable scalar
compound writes, in these generic local collections remain unsupported.
Supported operations include
method-style `push`, `length`, `len`, checked element field access, iteration,
`delete`, `remove_at`, replacement with object array literals, and clearing
with `[]`. Construction is conservatively
limited to 1024 expanded steps per action, including statically unrolled loops;
it can reject a smaller collection when those loops consume the budget.
Storage uses a growable vector and can allocate as elements are added.
Boolean and numeric fields are stored inline, including fields added later;
string fields can allocate.
These generic objects cannot be copied or shared into state, other collections,
or action arguments, and generic local collections cannot be aliased or passed. A
restricted local model collection can share with a scene collection as
described below. Nested fields and scalar elements in these generic object
collections are not yet supported.
Neon Circuit's `return_challenge.pieces` also needs variable model shapes and
other operations beyond these subsets.

An initially empty, action-local string array supports method-style `push`,
checked numeric indexing, `length`, `join`, and `slice(...).join(...)`:

```rune
local labels = []
labels.push("KEY")
labels.push("LOCKED")
notice = labels.slice(0, 2).join(" / ")
notice = labels[0]
```

Pushes must be string expressions. Slice bounds are numeric and follow
Rune-Web's truncation and clamping rules, including negative indices; the
join separator is a string and defaults to a comma. Indices must be finite,
nonnegative integers within the current array length; invalid or missing
indices fault in both native and preview execution. The array cannot escape
its action, and indexed writes, iteration, replacement, and other mutations
are not yet supported. Unlike local object collections, these string arrays
have no separate element cap; storage grows as items are pushed.

A read-only local string array can also be selected by a conditional:

```rune
local options = ready ? ["ENTER", "BACK"] : ["BACK"]
notice = options.join(" / ")
```

Both branches must be string-array literals (which may be empty) or nested
conditionals of the same form, with at most 1024 strings per branch; only the
selected branch is evaluated. Such arrays support checked numeric indexing,
`length`, `join`, and
`slice(...).join(...)`, and can be passed
directly as `voxel_world` materials or copied into compatible restricted
variable-length record fields, but cannot be mutated, rebound,
aliased, or passed to actions. `voxel_world` still rejects empty materials.
Nonempty read-only literal local string arrays also support checked numeric
indexing.

Read-only local arrays of flat records can also use conditional literals:

```rune
local options = ready ? [{"action": "start"}, {"action": "back"}] : [{"action": "back"}]
notice = options[0].action
```

All records in both branches must have the same nonempty set of boolean,
number, or string fields; empty branches are allowed if another branch
provides a schema. Each branch is limited to 1024 records and all branches
together to 4096. Only the selected branch is evaluated, in source order.
The array supports `length` and checked indexed field reads. It cannot be
mutated, rebound, aliased, iterated, or passed to actions. It can be copied
into compatible restricted variable-length record fields as described above;
other state-array transfers remain unsupported.

Dynamic object loops have the same restrictions as dynamic model loops below:
no nested loops or resizing any dynamic collection inside a loop.
UI can bind their length, but not individual elements. See the runnable
[`dynamic-balls.logic.test.rune`](../../examples/games/guppie/pong/dynamic-balls.logic.test.rune)
for an example. Pong uses a dynamic extra-ball array and a bounded indexed
range loop.

In 2D Guppie, a render binding can map a fixed or dynamic object array to all
elements of a GPU buffer field:

```rune
bindings:
    particles[].position = [balls[].x, balls[].y, balls[].active, balls[].active]
    info[0].count = [balls.length]
```

Declare `particles` as an `@Buffer` with a `vec4f` field `position`; the list
must match the field's component count. All components must name numeric,
flat fields of the same state array. They are packed as `f32` in buffer element
order, respecting the buffer's stride and field alignment. Unused slots of
the bound field are zeroed every snapshot; other buffer fields are unchanged.
The array length may be bound to a scalar `f32` field for shaders that need the
live count. A fixed array must fit at build time; a dynamic array exceeding the
declared buffer count faults the snapshot instead of truncating. Individual
dynamic indices cannot be bound directly. Overlapping wildcard and indexed
bindings to the same buffer field are rejected. This mapping works in preview
and standalone builds; Pong uses it for its dynamic extra-ball array.

<a id="pixel-3d-box-models-in-guppie"></a>

### Pixel 3D models in Guppie

The [model gallery](../../examples/games/guppie/model_gallery/README.md)
imports Rune Crypt's unchanged `@Model/world/stairs` and rotates an instance
in Rune logic. The playable [Crystal Run](../../examples/games/guppie/crystal_run/README.md)
demonstrates moving models, lane-based catching, sound, and a native HUD.
Build and run either example with:

```sh
vectrune build examples/games/guppie/model_gallery/gallery.rune -o model-gallery
./model-gallery
vectrune build examples/games/guppie/crystal_run/game.rune -o crystal-run
./crystal-run
```

Native Guppie may compose multiple `@Logic/<name>` sections for one logic
module. State names and inline action names must be unique across those
sections. This enables importing modular logic, but does not expand the
restricted native profile's supported state types or builtins.

In Crystal Run, press Enter to start, A/D or the arrow keys to move, Space to
pause, and R to restart. Its fixed instance slots are repositioned when a
crystal is caught or missed; this is not dynamic collection support.

In this 3D profile, `@Scene` binds `camera` to an object in logic state and
`things` to a list of state paths naming arrays of model instances. An optional
`world = world` binds a nullable voxel-world state alongside those models. Each
world material must name a compiled `@Texture` asset. Native Guppie packs
sparse chunks into a growable `vec4u` storage buffer, samples tiled textures,
and depth-composes terrain with model surfaces. A null world draws no terrain.
The renderer accepts square power-of-two material textures up to 256 pixels per
side. Model `contact_shadow` radii shade supporting terrain; emissive blocks
retain their base color. Optional scene point lights illuminate
both model surfaces and voxel terrain with colored distance falloff. Glass panes
are supported as a separate GPU pass. Terrain is a separate full-screen ray
pass, so it remains visible outside model bounds and shares depth with model
geometry. It does not use the 2D `@Camera` or `@Render` declarations.
`@Controls` and the
`initialize()` and `tick(input)` actions remain required; `@UI` is optional.
The camera accepts numeric `x`, `y`, `angle`, optional `pitch`, and either
`height` or Pixel 3D's `z` field for eye height; declaring both vertical
fields is rejected.

### Static triangle meshes

Experimental Guppie 3D models may reference one `@Mesh` in addition to
their existing blocks and shapes, or use a mesh by itself:

```rune
@Mesh/sign
vertices:
    [0,-0.5,0]
    [0,0.5,0]
    [0,0,1]
triangles:
    {"vertices":[0,1,2],"color":"#5af5ff","emissive":true}

@Model/sign
mesh = sign
```

Vertices are model-local `[x,y,z]` coordinates in world units, independent of
the `unit` used by blocks and shapes. Model position, yaw, pitch, scale,
visibility and dissolve apply to the entire model. A mesh has 3–1024 vertices
and 1–256 non-degenerate triangles; coordinates must be finite and in
`[-32, 32]`. Each triangle has three zero-based indices, a `#rrggbb` color,
and optional boolean `emissive` (default false). Triangles render on both
sides, so winding does not cull a face. Normals are flat per triangle; there
are no textures, vertex normals, transparency, or skeletal animation.
After conversion to GPU `f32` coordinates, the magnitude of the cross product
of each triangle's two edges must exceed `1e-8`; tiny or collapsed faces fail
validation.

An existing primitive model can add `mesh = sign`; its palette, `unit`,
shapes, blocks and model metadata retain their usual behavior. A mesh-only
model accepts `mesh` and optional `contact_shadow`, but not primitive-only
properties. The same mesh can be referenced by multiple models. Each live
triangle counts as one model part toward the scene's 8192-part limit.
Triangles participate in depth, point lights, haze and opt-in emissive bloom.
The current renderer ray-tests the triangles within each model's bounding box
per pixel rather than using a conventional triangle rasterization pipeline;
large meshes and many instances can therefore be expensive. This is a static
prototype rather than a general-purpose high-polygon asset importer. See
[`hero.rune`](../../examples/games/guppie/neon_circuit/model/hero.rune)
for a working combined mesh-and-primitives example with tapered armor, rounded
limbs and emissive details. Its run frames alternate a planted foot and a
raised passing foot, with each shin aligned to its foot. Gameplay poses use
small visor and chest mesh accents. The twelve stage bosses and the Master
Dragon's body and head use two-sided armor and emissive accents alongside
their existing primitives.

An optional `lights = lights` scene binding names a top-level dynamic
flat-object state array. Each light has numeric `x`, `y`, `z`, `radius`, and
`intensity` fields and a `color` field containing either `"#rrggbb"` strings
or RGB integers (one color type per array). Declare it empty and populate it
with `push` in game logic. Up to eight lights are accepted; radius must be
greater than zero and at most 64, intensity must be from 0 to 1, and all
coordinates must be finite and representable on the GPU. Invalid values fault
the snapshot. Point lights add colored illumination to visible model surfaces
and voxel terrain with distance falloff; updates and removals are reflected on
the next snapshot in native builds, interpreted preview, and WebGPU browser
output. For example:

```rune
@Scene/demo
camera = camera
things = ["models"]
lights = lamps

@Logic/demo
state:
    lamps = []
action initialize:
    lamps.push({"x":2,"y":1,"z":2,"radius":5,"intensity":0.8,"color":"#20e9ff"})
```

This is a scene/logic excerpt; the runnable
[`lighting-probe.rune`](../../examples/guppie/lighting-probe.rune) pulses a
light and changes its color with Space. The Neon Circuit Guppie entry bridges
its title-only light array to its scene-bound array; its other states use the
shared game logic's active lights.

Set `enhanced_lighting = true` on a Guppie 3D `@Scene` to opt into model
emissive bloom, distance haze, and model contact shadows on horizontal glass. It defaults
to `false`; terrain contact shadows and point lights do not require it. For
example:

```rune
@Scene/demo
camera = camera
things = ["models"]
lights = lamps
enhanced_lighting = true
```

The effect adds a depth-tested model emission pass, a viewport-sized texture,
and a full-screen blur/composite, so it increases GPU work and memory. Only
visible emissive model geometry contributes to bloom; terrain does not emit.
The GPU's per-pixel glass and bloom blending differ from Pixel 3D's tiled sRGB
pipeline and do not provide exact visual parity.
Native Guppie logic also supports numeric `sin(degrees)` and `cos(degrees)`,
using the same degree-based convention as Rune-Web.
Nonempty initial arrays are fixed-size and actions may address their elements
with literal or computed indices. Each instance requires numeric `x`, `y`, and a `model` name. Optional
`z`, `angle`, `pitch`, `scale`, `visible`, and `dissolve` default to 0, 0, 0, 1, true, and 0.
Declare an optional property in the initial object if logic needs to update it.
Angles are degrees; yaw rotates local +x toward +y, pitch rotates about local
y, and scale is uniform. `z` is world height. The initial model name cannot
change in a fixed array; attempting to change it reports an error.
`dissolve` must be finite and between 0 and 1 inclusive. It uses Pixel 3D's
deterministic 2-by-2 screen-space noise to discard fragments before depth is
written: 0 is solid and 1 removes the model completely. For example, declare
`"dissolve":0` in a fixed instance, then set `objects[0].dissolve = 0.5`
in an action. Invalid values fail snapshot validation.

A top-level state array initialized to `[]` and named in its logic-bound
scene's `things` is a dynamic model collection. The
[dynamic gallery](../../examples/games/guppie/dynamic_gallery/README.md)
shows insertion, rotation, and removal. Actions can use `items.push({...})` or
`array.push(items, {...})`, `delete items[index]`,
`items = remove_at(items, index)`, `items = items.slice(start, end)`,
`items = []`, and
`items = items.filter(item => item.visible)` (also `item.visible == true`).
They can read `items.length` or `len(items)` and read or assign an instance field with an
integer index expression. Length is read-only. Indices must be finite,
nonnegative integers within the current collection, or the action faults.
UI may bind collection length, but not individual dynamic elements. Deletion
shifts following entries down. Unlike `delete`, `remove_at` follows Rune-Web:
it truncates a fractional index toward zero and leaves the array unchanged for
an out-of-range or non-finite index. The assignment must use the same
collection as its first argument. The supported fields are `x`, `y`,
`z`, `model`, `angle`, `pitch`, `scale`, `visible`, and `dissolve`, with the same
requirements and defaults as fixed instances. Dynamic model names can change,
but must name a declared model when the snapshot is validated. Other collection
operations are rejected.

Scene-bound dynamic model objects can also carry custom numeric, boolean, and
string fields for logic, for example
`items.push({"x":0,"y":0,"model":"crate","speed":3})` followed by
`items[0].speed += 1`. The native compiler must be able to infer each field's
scalar type from supported assignments or object literals; expressions using
only action parameters or locals may need another inferable assignment. Shared
model collections use compatible field types and expose mutations through
either collection. Objects need not all contain every custom field, but reading
or applying a compound assignment to a missing field faults natively. Nullable
custom fields, nested values, and missing-field truthiness are not supported.
Local model arrays have the more restricted shape described below.

Model literals and top-level generic collection object literals constructed in
actions can copy nullable number, boolean, or string values into matching
non-null fields, for example
`models.push({"x":selected.x,"y":0,"model":"crate"})`. Native Guppie checks
the value when constructing the object and faults if it is null or missing;
it does not coerce it to a default. A failed push or literal-array replacement
does not modify the destination collection. Unlike native Guppie, the
interpreter can temporarily retain a null or missing field and repair it within
the same action before snapshot validation. Nullable model extra gameplay
fields and copying nullable values into existing model fields remain unsupported.

Two dynamic model collections can share an instance using
`mirrors.push(items[index])`, or `mirrors.push(item)` inside a loop over
`items`. Both arrays then reference the same instance: changing a transform,
model name, or visibility through either array changes both. Each occurrence
is rendered separately in `things` order and counts toward the instance and
model-part budgets. Removing an occurrence does not remove other references.
The host resolves model names and packs instance values into render snapshots;
the snapshot does not replace the game objects. Shared instances allocate
reference-counted storage on creation; adding a reference allocates only if
the destination vector grows. Unshared collections continue to store instances by value.

An action-local model array can also collect existing scene objects by index or
by iterating over a scene collection. It retains references to the original
objects, even if the scene array is subsequently rebound:

```rune
local selected = []
for item in scene_objects:
    if item.x < 4:
        selected.push(item)
selected[0].y = 7
```

These local record arrays hold at most 1024 objects; exceeding the limit
faults before the push. They follow the same model-field, alias, and lifetime
restrictions described below.

An action-local collection can also transfer objects to a model collection by
index or by looping over it:

```rune
local pieces = []
pieces.push({"x": 1, "y": 2, "model": "crate"})
if pieces[0].visible == null:
    pieces[0].visible = false
for piece in pieces:
    scene_objects.push(piece)
pieces[0].x += 1
```

Each local object requires `x`, `y`, and `model`, and can omit `z`, `angle`,
`pitch`, `scale`, `visible`, and `dissolve`. Omitted fields compare equal to `null` until
the object enters a top-level dynamic model collection, where the model guard
adds the usual defaults in place. If any constructor omits a field, that field
is nullable to the native type checker; assigning it requires a non-null
scalar and compound writes are unsupported. Extra scalar fields are not
supported. A local model collection that transfers to a scene can have local
array aliases:

```rune
local pieces = []
pieces.push({"x": 1, "y": 2, "model": "crate"})
local saved = pieces
scene_objects.push(saved[0])
pieces = []
# saved still holds the original array and its scene object
```

Aliases share pushes, deletes and element mutations. Assigning an array literal,
`[]`, another compatible local alias, or `remove_at` rebinds the target;
`remove_at` creates a new array whose remaining model objects are still shared.
Resizing through an alias while iterating or holding a checked element alias is
rejected. Only aliased or record-stored local model arrays incur an additional
reference-counted array allocation.

A nullable top-level state record can store a local model array that is also
transferred to a scene. Access its elements directly or through a local alias
in later actions:

```rune
# state: challenge = null
local pieces = []
pieces.push({"x": 1, "y": 2, "model": "crate"})
challenge = {"pieces": pieces, "age": 0}
scene_objects.push(pieces[0])

# In a later action:
for piece in challenge.pieces:
    piece.x += 1
challenge.pieces[0].visible = false
```

An added optional record on an unshared top-level record can likewise capture
a compatible scene-linked local model array, including one populated from
existing scene objects:

```rune
# state: camera = {"x": 1}
local selected = []
for item in scene_objects:
    if item.x < 4:
        selected.push(item)
camera.backdrop = {"x": camera.x, "things": selected}
```

The added record is absent until assigned and becomes absent again if a
replacement of its parent omits it. Explicit null and direct replacement of
the stored array are unsupported. Each supplied version of the record must
provide a compatible scene-linked local array. The shared array and objects survive rebinding of
the local or scene array. This is logic-state support, not backdrop rendering.

The record and local alias share the array and its model objects; rebinding an
alias does not replace the record's array. Record aliases and supported record
arguments can also use direct indexed access, `length`, `len`, range loops,
iteration, and method-style `push`. Direct indexed and loop elements may be
transferred to a compatible scene collection without copying them. Resizing an
array or replacing its parent record while a loop or checked element alias is
live is rejected, including through record aliases and called actions.
For a null record, the array is null: iteration and `push`
do nothing, and `remove_at` returns an empty array. Its `.length` is nullable
to the native type checker; `len` requires a non-null array. Indexed
access faults if the array is null or the index is invalid. The array can hold
the renderer fields above and the restricted nested model references described
below, but not extra scalar fields.
Direct `delete`, record-field array replacement, and passing the array itself
as an action argument remain unsupported; use a local array alias for `delete`
or `remove_at`.

A local object declared directly from a literal can also be shared with a model collection:

```rune
local base = {"x": 1, "y": 2, "z": 0, "model": "crate", "lane": 2}
scene_objects.push(base)
base.lane += 1
```

The local record requires `x`, `y`, and `model`, and can omit `z`, `angle`,
`pitch`, `scale`, `visible`, and `dissolve`. Omitted fields compare equal to `null` until
the model is inserted in a scene collection, at which point the Guppie model
guard fills in the usual defaults. Assigning an omitted field a non-null
scalar before insertion preserves that value. Such fields remain nullable to
the native type checker; compound writes and assigning `null` to them are not
supported. Shared local model records can also carry inferred numeric, boolean,
or string custom fields, with the same missing-field and type restrictions as
scene models. Types can be inferred from literals, state, scalar locals, and
range-loop values; expressions that cannot be inferred may require another
inferable assignment. The record remains shared with each destination and can
be passed to a supported local-record action. Shared local
collection elements cannot yet be passed as action arguments, stored in
nullable record fields, or shared with generic collections.

A local model collection can include a named reference to a compatible shared
local model record in some or all objects. The referenced record must itself be
inserted into a compatible model collection, and the parent collection must be
shared with a model collection. Accessing or updating a referenced scalar
field changes the same object seen by the scene:

```rune
local pieces = []
local base = {"x": 1, "y": 2, "model": "crate"}
scene_objects.push(base)
pieces.push({"x": 1, "y": 2, "z": 1, "model": "crate",
    "angle": 0, "pitch": 0, "scale": 1, "visible": true, "base": base})
for piece in pieces:
    scene_objects.push(piece)
    piece.base.model = "crate"
```

Referenced optional renderer fields are nullable to the type checker;
assignment requires a non-null scalar and compound assignment is unsupported.
The collection can be captured in a supported nullable or added record and
accessed in later actions, retaining the referenced object. Accessing or
updating a nested field when the reference is absent faults the action; it
does not create a replacement object. Explicit null, reference replacement,
deeper references, and arbitrary nested records are not supported. A parent
with references allocates storage for its reference map; the reference points
to the existing model rather than copying it.

When a supported nullable or added record captures a scene-linked local model
array, its object literals can also supply custom boolean, numeric, or string
fields in only some elements. At least one value must be inferable from a
literal or available state, and all supplied values must have compatible types.
Omitted fields remain absent, compare equal to `null`, and an absent boolean
is false in conditions and under `!`. For example:

```rune
pieces.push({"x": 1, "y": 2, "model": "crate", "real": true})
pieces.push({"x": 3, "y": 2, "model": "crate"})
challenge = {"pieces": pieces}
```

The captured array and its aliases retain the same objects as the scene.
Assignments to these optional custom fields require a non-null scalar;
explicit null, nullable assignments and compound assignments are unsupported.
This inference does not apply to arbitrary uncaptured local model arrays.

Dynamic model collections also support `for item, i in items:` in preview and
compiled logic. The item refers to the current model instance and `i` is a
zero-based local copy; `stop` ends the loop. Native model loops can nest up to
eight levels and resize collections other than the one currently iterated. If a
nested action can resize the active model collection, native code iterates a
snapshot of its shared model references; generic dynamic arrays still cannot
resize the active array. These rules also apply to called actions and their
callees, except for transferring the current item to another compatible shared
collection as described above:

```rune
action note_move(item):
    item.x += 1
    moved += 1
action advance():
    for item in items:
        call note_move item
```

Calling an action is rejected if a loop variable in scope shadows state, since
browser actions can see caller locals. Calls may update model fields and other
scalar state.

Each dynamic collection can hold up to 1024 instances; exceeding that limit
faults the action. At snapshot time, all fixed and dynamic instances together
must fit within 1024 instances and 8192 model parts. The parts budget counts
each live instance's selected model, including invisible instances. The host
packs instances in `things` order, grows GPU storage as needed, and draws only
the current instances. All declared models are compiled when a dynamic
collection is present. Invalid model names and transforms fail before upload.

Camera `x`, `y`, and `angle` are required. Angle zero faces +x and positive
angles turn toward +y. `height` is the absolute eye height above the floor,
default 0.5, and must be positive. `pitch` defaults to zero, is limited to
-85..85 degrees, and positive pitch looks upward. `@Scene fov` is a horizontal
field of view in degrees, default 66 and strictly between 0 and 180. Resizing
preserves the original vertical field of view, as in Pixel 3D. Camera and
transform numbers must be finite and have absolute value at most 1,000,000;
scale must be positive. Include `height` or `pitch` in initial state to update
them from logic. Invalid state fails before GPU upload.

The shared Pixel 3D asset compiler supplies palette colors, `blocks`, and
`shapes` (`sphere`, `cylinder`, and `ramp`). Surfaces use Pixel 3D's ascending
`order` and stable load order, including its same-model depth tolerance for
overlapping faces. Separate instances use strict depth testing. The gallery
demonstrates all three shapes; its stairs remain an unchanged imported model.
Intersections and depth use GPU 32-bit floats rather than Pixel 3D's native
64-bit calculations, so precision-sensitive results can differ. The near
plane is 0.001 world units, and distant geometry is subject to depth precision.
Geometry whose bounds collapse in 32-bit GPU coordinates and scales that
underflow to zero are rejected rather than silently disappearing.
Each covered fragment intersects the model's parts; large models and scenes can
be expensive. `emissive` palette symbols render without face shading and can
produce bloom with enhanced lighting enabled. `contact_shadow` darkens nearby
terrain when a voxel world is bound and horizontal glass with enhanced lighting enabled.
Model `glass = [width, height]` adds a translucent pane centered on
local XY at Z=0, scaled by the model's `unit` and the instance's `scale`;
instance `angle` and `pitch` rotate it. For example:

```rune
@Palette/colors
colors = {"w":"#ffffff"}
@Model/window
palette = colors
unit = 0.25
glass = [8, 8]
blocks:
    {"from":[-4,-4,0],"size":[1,8,1],"color":"w"}
```

The GPU intersects panes per pixel after opaque models and terrain, blends the
nearest visible pane, and respects opaque depth. Fully dissolved or hidden
instances do not render a pane; partial dissolve does not affect the pane.
The glass pass scans live instances per pixel, so large scenes can be expensive.
Unlike Pixel 3D's tiled sRGB blend, native Guppie uses per-pixel intersections
and alpha blending in linear color, so the appearance differs. Without a sky map, the scene has a black
background. Map geometry, sprites, animations, and collision are not rendered.
Unsupported sections
and instance properties fail explicitly.
Native 3D scenes may import unused Pixel 3D `@Sprite` assets alongside models;
their palette, dimensions, origin and pixel rows are validated, but the
sprites are not drawn. For example, an imported asset library can include:

```rune
@Sprite/icon
palette = colors
size = [2, 2]
pixels:
    "ww"
    "ww"
```

Scene weapon bindings and sprite instances remain unsupported; an imported
sprite declaration alone does not display a weapon or HUD icon.
To render a Pixel 3D procedural sky behind models and terrain, bind an
`@Map` with a `sky` to the 3D scene:

```rune
@Scene/demo
logic = demo
controls = demo
camera = player
things = ["objects"]
map = sky

@Map/sky
floor = "#070917"
sky = {"seed":101,"zenith":"#060814","horizon":"#0d2038","cloud":"#16385e"}
legend = {".":{}}
grid:
    "..."
```

The map's sky is evaluated on the GPU with the camera's direction and frame
time. If logic declares top-level string state `level_map`, it selects a sky
map dynamically, as in Pixel 3D. Every selected map must exist and declare
`sky`; unknown or skyless names fail snapshot validation. If `level_map` is
absent, `map` stays fixed. Map floor, ceiling, and grid geometry are not
rendered; terrain comes from a separately bound voxel world. With no `below`
color the sky uses its horizon color below the horizon. Sky calculations use
GPU 32-bit floats and can differ slightly from Pixel 3D's CPU output. Imported
maps are validated, including their textures, and their grid rows must be
nonempty ASCII strings.
Scenes support at most 1024 instances and 8192 total model blocks and shapes.
This experimental 3D profile is available in native and WebGPU browser hosts.
For native Guppie controls, a command target that names a logic input and not
an action is treated as a held keyboard input; command targets naming actions
still require parameterless actions. This supports profiles that list inputs
under `commands` without changing the source profile. Inherited profiles are
resolved transitively; a `null` keyboard mapping removes the inherited binding.
Implicit model collections can be copied into compatible scene-bound model
collections while preserving object identity. Optional built-in model fields
accessed through implicit collections or nullable record arrays preserve
missing values until assigned. Read-only conditional aliases of compatible
model collections currently snapshot the selected collection's object references:
updates to those objects are shared, but later changes to the source array's
membership are not reflected in the alias. This differs from a live array alias
and should not be relied on when source collections can be resized.
Escape quits when it is not mapped. If mapped in `@Controls`, Escape dispatches
the app's command or held input instead; other app-defined keys work the same
way. Focus loss and occlusion clear held keys and suspend the update clock.

The generated window has been launched on Apple Metal; complete interactive
gameplay and other GPU/OS combinations still need validation.

## True 3D game models in Guppie (`@GameModel`)

`@GameModel/<name>` compiles smooth-shaded triangle meshes into a dedicated
GPU-rasterized VectorMetal pipeline (`@Pipeline/GameModels`) shared by native
`wgpu` and browser WebGPU hosts, depth-testing alongside `@Pipeline/Sky` and
`@Pipeline/Models`.

Three authoring modes are supported (up to 65,536 vertices/triangles per model):

- **glTF 2.0 / GLB import (`source`)**: loads `.glb` or `.gltf` files with node
  transforms, `POSITION`, `NORMAL`, `COLOR_0`, and PBR `baseColorFactor` /
  `emissiveFactor`. Defaults to `y_up = true` (converting Y-up glTF to Vectrune's
  Z-up coordinate system), with optional `scale`, `offset`, `rotate`, `color`
  tint, `contact_shadow`, and `wind` (`0.0..=2.0`, height-weighted GPU vertex
  sway for foliage and banners).
- **Richer native meshes (`vertices:` + `triangles:`)**: supports `smooth = true`
  area-weighted vertex normal averaging and optional per-vertex `colors`.
- **Procedural rolling terrain (`terrain = { ... }`)**: compiles a smooth-shaded
  heightfield mesh with analytic normals and height/slope vertex color blending
  from sinusoidal hill `waves`.
- **Shader lighting & atmosphere**: `@Shader/GameModels` evaluates world-space
  procedural surface detail, sunlit hemisphere + rim/specular lighting, soft
  ground `contact_shadow` discs, scene point `lights`, and atmospheric distance
  fog on both native `wgpu` and WebGPU.

Instances reference `@GameModel/<name>` by name in `things` with standard
`x`, `y`, `z`, `angle`, `pitch`, `scale`, and `visible` properties. See
`examples/games/guppie/highland_hunt/highland_hunt.rune`.
Sources: `src/apps/guppie/game_models.rs`, `src/apps/guppie/native_models.rs`,
`src/apps/guppie/native_3d.rs`, `runtime/guppie/web-3d.js`, `runtime/guppie/web.js`.
