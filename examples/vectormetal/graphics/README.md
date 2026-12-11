# VectorMetal GPU graphics

These focused teaching demonstrations use the repository's [MIT license](../../../LICENSE).
The application shaders and frame workflow live in the Rune files; the shared
native host provides reusable GPU and window capabilities.

`triangle.rune` is the smallest animated GPU example. `starfield.rune` draws
a procedural nebula and 24,000 GPU-simulated stars with warm/cool color variation,
soft halos, diffraction-like spikes and interactive warp trails.

## Build on Apple Silicon

Install Rust/Cargo and Xcode or the Apple Command Line Tools, then build with a
Vectrune binary containing the experimental graphics profile:

```sh
vectrune vectormetal check examples/vectormetal/graphics/starfield.rune
vectrune vectormetal build examples/vectormetal/graphics/starfield.rune --target macos --arch arm64 -o starfield
./starfield
```

Move the pointer to steer the camera, hold the left mouse button for warp
speed, press F for fullscreen, and Esc to exit. The binary embeds its shader
code and app configuration; it does not need a Vectrune installation at runtime.

For Intel macOS use `--arch x86_64` and install the Rust
`x86_64-apple-darwin` target. For Linux use `--target linux` and the matching
Rust target, native linker, window-system development libraries and Vulkan
driver. Cross-compilation needs a compatible platform SDK/sysroot and linker;
`--cc` is for console programs, not this Cargo-based graphics profile.

## GPU captures

```sh
./starfield --capture stars.ppm --frames 60
./starfield --frames 120
```

Capture renders offscreen on the GPU with fixed 1/60-second simulation steps
and writes a binary PPM image; the second command exercises a native window
for 120 frames. Existing images and binaries are never overwritten.

This is a first graphics milestone, not the final graphics language: resource,
pipeline and frame declarations are Rune, while `@Shader/code` bodies use WGSL.
There is no CPU simulation fallback, full HDR bloom/postprocessing, texture
asset system or universal performance guarantee. See the
[graphics guide](../../../knowledge/runtime/vectormetal-graphics.md) for the
supported contract and limitations.
