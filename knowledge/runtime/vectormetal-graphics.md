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

To publish separate content-addressed modules, use the existing shared-runtime
options and serve that directory at the matching URL:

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
exist, and existing executables are never overwritten.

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

Linux remains the default target. On macOS install Xcode or the Command Line
Tools, including the macOS SDK. Linux builds need a native/cross linker and
window-system development libraries for winit's X11/Wayland backends.
`rustup target add TARGET` installs a missing Rust standard library but does
not install a cross linker or platform SDK. Cross-building macOS from Linux
requires an independently configured Apple SDK and compatible linker.

At runtime a compatible GPU and graphics driver are required. wgpu selects a
backend and prints the adapter/backend to stderr; macOS uses Metal and Linux
can use Vulkan. Software adapters may be selected by wgpu if the driver exposes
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
Fields are `f32`, `u32`, `i32`, `vec2f`, `vec3f` or `vec4f`; WGSL struct
alignment/padding determines element stride. There are no CPU upload commands
or host-side per-particle simulation.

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
32-bit floating-point depth buffer; the default is `depth = none`. Depth uses
the WebGPU clip-space range 0..1. It is cleared to 1 at the first depth-tested
draw each frame and preserved across later depth-tested draws. Draws with
`depth = none` neither test nor update it. Equal-depth fragments do not pass.
Depth testing does not sort transparent objects. See the MIT-licensed
`examples/vectormetal/graphics/depth.rune` for overlapping triangles.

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
a GPU. This milestone has no textures, HDR render targets,
full bloom postprocessing, custom host controls, or Rune-native shader syntax.
The starfield's halos and nebula are authored in its shaders, not the host.

Sources: `src/cli/vectormetal_graphics.rs`, `runtime/vectormetal-graphics/web.js`,
`runtime/vectormetal-graphics/`, `examples/vectormetal/graphics/`,
`tests/vectormetal_graphics.rs`.

## Guppie (experimental)

The [Guppie Pong example](../../examples/games/guppie/pong/README.md) uses
CPU-side game logic with a VectorMetal renderer. For in-process testing,
run `vectrune examples/games/guppie/pong/pong.rune`; this uses the Rune
interpreter and does not invoke Cargo or create a game executable. It requires
the default `guppie-preview` feature and a compatible GPU. 3D scenes support
fixed and bounded dynamic model collections, for example
`vectrune examples/games/guppie/dynamic_gallery/gallery.rune`. The same
same live scene limits and checked index rules apply in preview and standalone builds.
Build with
`vectrune build examples/games/guppie/pong/pong.rune -o pong` or
`vectrune guppie build examples/games/guppie/pong/pong.rune -o pong`.
An internal JavaScript fixed-step and keyboard-input prototype for the web lives
in `runtime/guppie/lifecycle.js`; it is not connected to a Guppie compiler or
host. An experimental native lifecycle core is in `runtime/guppie/native.rs`;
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
These actions use the shared Rune-Web synthesizer and native PCM output; if no
audio device is available, the game logs a warning and continues silently.
Pong demonstrates paddle, wall, point, and match-result effects with a
16-bar looping theme using three custom `@Voice` instruments in its separate
`pong-music.rune` source file. Its Rune state tracks recent ball positions and
impacts for the animated neon arena shader. The native
audio scheduler continues pumping declared `loop = true` tracks until stopped
or paused; resume continues playback. `music.play`
currently accepts a declared track name only;
runtime scheduling controls such as tempo changes and fades are not part of the
native Guppie profile.

The initial 2D profile requires one game, scene, keyboard controls, logic, camera,
render source and text UI. Tick rate is 1–120 Hz; actions and expressions are
restricted to the subset in `src/apps/guppie/native_logic.rs`. Render sources
are VectorMetal graphics documents, resolved relative to their declaration.
UI styles use `[x, y, glyph_scale, r, g, b, a]` in game window coordinates;
they scale to a centered contain canvas. Camera declarations are restricted to
`fit = contain`, `origin = top-left`, and the game aspect ratio; shaders must
implement their own coordinate transform, as the host does not apply the camera.
State can also contain JSON-literal objects and nonempty fixed-size arrays.
Actions may read and assign scalar properties using literal indices, for example
`things[0].x += 1`. These fixed arrays do not support adding or removing
elements or dynamic indices. Whole-object assignment, null, and empty arrays
are not supported there; the 3D collection profile below is an exception. Object keys
must be identifiers; nesting is limited to 16, arrays to 1024 elements, and
state to 4096 scalar leaves.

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

In Crystal Run, press Enter to start, A/D or the arrow keys to move, Space to
pause, and R to restart. Its fixed instance slots are repositioned when a
crystal is caught or missed; this is not dynamic collection support.

In this 3D profile, `@Scene` binds `camera` to an object in logic state and
`things` to a list of state paths naming arrays of model instances. It does
not use the 2D `@Camera` or `@Render` declarations. `@Controls` and the
`initialize()` and `tick(input)` actions remain required; `@UI` is optional.
Nonempty initial arrays are fixed-size and actions address their elements with
literal indices. Each instance requires numeric `x`, `y`, and a `model` name. Optional
`z`, `angle`, `pitch`, `scale`, and `visible` default to 0, 0, 0, 1, and true.
Declare an optional property in the initial object if logic needs to update it.
Angles are degrees; yaw rotates local +x toward +y, pitch rotates about local
y, and scale is uniform. `z` is world height. The initial model name cannot
change in a fixed array; attempting to change it reports an error.

A top-level state array initialized to `[]` and named in its logic-bound
scene's `things` is a dynamic model collection. The
[dynamic gallery](../../examples/games/guppie/dynamic_gallery/README.md)
shows insertion, rotation, and removal. Actions can use `items.push({...})` or
`array.push(items, {...})`, `delete items[index]`, `items = []`, and
`items = items.filter(item => item.visible)` (also `item.visible == true`).
They can read `items.length` and read or assign an instance field with an
integer index expression. Length is read-only. Indices must be finite,
nonnegative integers within the current collection, or the action faults.
UI may bind collection length, but not individual dynamic elements. Deletion
shifts following entries down. The supported fields are `x`, `y`,
`z`, `model`, `angle`, `pitch`, `scale`, and `visible`, with the same
requirements and defaults as fixed instances. Dynamic model names can change,
but must name a declared model when the snapshot is validated. Other
collection operations and fields are rejected.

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
be expensive. Emissive materials, `glass`, and contact shadows are rejected.
The scene has a
black background and no map, sky, lights, sprites, animations, dissolve,
collision, or voxel world. Unsupported sections and instance properties fail
explicitly. Scenes support at most 1024 instances and 8192 total blocks and shapes.
This is a native-only profile; Guppie's web lifecycle is still a prototype.
Escape quits; app-defined keys drive game actions. Focus loss and occlusion
clear held keys and suspend the update clock.

The generated window has been launched on Apple Metal; complete interactive
gameplay and other GPU/OS combinations still need validation. The separate web
lifecycle remains a prototype and is not connected to this build path.
