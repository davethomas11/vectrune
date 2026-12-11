# VectorMetal examples

These focused teaching examples use the repository's [MIT license](../../LICENSE).
They require a Vectrune source build with VectorMetal support and a C compiler
for the selected target. See the [VectorMetal guide](../../knowledge/runtime/vectormetal.md)
for toolchain setup and instruction semantics.

| Program | Demonstrates | Output |
| --- | --- | --- |
| `sum.rune` | Declarative variables, increment and a loop | `55` |
| `gcd.rune` | Euclid's algorithm and modulo | `21` |
| `flags.rune` | Bitwise operations, shifts and conditionals | `8`, then `18446744073709551610` |

On Apple Silicon macOS:

```sh
vectrune vectormetal check examples/vectormetal/sum.rune
vectrune vectormetal build examples/vectormetal/sum.rune --target macos --arch arm64 -o sum
./sum
```

For Intel macOS use `--arch x86_64`; for Linux omit `--target macos` and
select the appropriate architecture. Output files are never overwritten.

The [graphics examples](graphics/) add a native GPU triangle and starfield.
They use the separate Cargo-based graphics profile with Rune declarations
and embedded WGSL shaders rather than console instructions.
