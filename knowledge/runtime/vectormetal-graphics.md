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
a GPU. This milestone has no textures, depth targets, HDR render targets,
full bloom postprocessing, custom host controls, or Rune-native shader syntax.
The starfield's halos and nebula are authored in its shaders, not the host.

Sources: `src/cli/vectormetal_graphics.rs`, `runtime/vectormetal-graphics/web.js`,
`runtime/vectormetal-graphics/`, `examples/vectormetal/graphics/`,
`tests/vectormetal_graphics.rs`.
