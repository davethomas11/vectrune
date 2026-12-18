# VectorMetal (experimental)

VectorMetal is a small, low-level portable instruction language for standalone
Linux and macOS console programs. It compiles to C and delegates optimization, machine
code generation and linking to an external C compiler; it is not direct
assembly, does not expose registers, and makes no performance guarantee. This
first profile targets Linux and macOS x86-64 and ARM64, not other operating
systems or CPU architectures. The instruction set and integer semantics are
the same on all four targets.

An optional, separate [GPU graphics profile](vectormetal-graphics.md) uses
`@Window`, `@Buffer`, `@Shader`, `@Pipeline` and `@Pass/frame` declarations
to build a native GPU app through Cargo instead of C. The console instruction
set described below is unchanged; graphics shader bodies currently use WGSL.

## Why VectorMetal

The console profile explores a declarative, assembly-style language with named
values and explicit arithmetic, branches, and loops. Small standalone programs
help test the instruction model before using it as a building block for larger
native applications. The graphics profile is an early step toward a future
native GPU game engine. Its resource and frame declarations explore how to
describe buffers, pipelines, and rendering passes at a similar level.

```sh
vectrune vectormetal check examples/vectormetal/sum.rune
vectrune vectormetal build examples/vectormetal/sum.rune --arch x86_64 -o sum
./sum
```

`build` reports its stages on stderr using the same cyan animated spinner as
the CLI's AI thinking indicator. When animation is unavailable (for example,
redirected output), it prints plain stage messages instead. It shows validation,
native compilation/linking, executable verification and publication; it is not
a percentage estimate. The spinner clears on success or error, compiler
diagnostics remain visible, and stdout retains the final `Built OUTPUT` line.
`check` keeps its existing validation-only output.

The last command targets Linux (the default) and runs on a compatible Linux
x86-64 machine with the C runtime required by the cross-compiler. Use
`--arch arm64` for Linux ARM64. On a matching Linux host the default compiler
is `cc`; for cross-compilation it is `x86_64-linux-gnu-gcc` or
`aarch64-linux-gnu-gcc`, respectively.
Install a suitable cross-compiler and Linux C library/sysroot separately, or
select a compatible compiler executable with `--cc PATH`. It must accept
`-std=c11 -O2 SOURCE -o OUTPUT` without additional arguments.

On macOS, install Xcode or the Apple Command Line Tools, including Clang and
the macOS SDK, then choose the target architecture:

```sh
vectrune vectormetal build examples/vectormetal/sum.rune --target macos --arch arm64 -o sum-mac
./sum-mac
vectrune vectormetal build examples/vectormetal/sum.rune --target macos --arch x86_64 -o sum-intel
```

Choose `--arch arm64` on Apple Silicon or `--arch x86_64` for Intel. Intel
executables may also run on Apple Silicon with Rosetta installed. The default
macOS compiler is `clang`; `--cc PATH` selects a compatible Clang driver, which
must accept `-std=c11 -O2 -target ARCH-apple-macos SOURCE -o OUTPUT` and find
the macOS SDK and linker. Cross-building macOS binaries from other operating
systems requires an independently configured compatible toolchain and SDK.

The resulting 64-bit ELF or macOS Mach-O executable architecture is checked
before publishing; the compiler and SDK/sysroot remain responsible for ABI and
runtime dependencies. The output parent directory must exist and an existing
output is never overwritten. Running the source directly with `vectrune
source.rune` is not supported.

The sum example prints `55`. Programs have exactly `@App` with
`type = vectormetal`, `@Program` with an indented `run:` block, and optionally
one `@Variables` section. Names use
ASCII letters, digits and underscores and start with a letter or underscore.
Instructions and names are case-sensitive. Blank lines and lines beginning with
`#` are ignored; other sections, options and inline comments are rejected.

All values are unsigned 64-bit integers. Literals are decimal from 0 through
18446744073709551615. Declare variables with literal initial values in
`@Variables`, or use `let NAME = VALUE` inside `run:`. Each name may be
declared only once across both forms. `@Variables` initializers are applied on
program entry, regardless of section order; `let` variables start at zero and
the assignment runs when execution reaches that instruction. Variables have
program-wide scope, including a `let` inside a block. A variable may be
referenced before its declaration, including after a jump. Values wrap modulo 2^64 on addition,
subtraction and multiplication. Division and modulo use unsigned integer
arithmetic; a zero divisor prints an error to stderr and exits with status 1.

```rune
@App
type = vectormetal

@Variables
count = 1
total = 0

@Program
run:
    while count <= 10:
        add total count
        increment count
    if total == 55:
        print total
    else:
        exit 1
    exit 0
```

`if LEFT OP RIGHT:` runs its indented body if the comparison is true. An
optional `else:` at the same indentation runs otherwise. `while LEFT OP RIGHT:`
repeats its indented body while the comparison is true, checking before every
iteration. OP is `==`, `!=`, `<`, `<=`, `>` or `>=`, and operands are
unsigned literals or variables. Blocks must contain instructions, may nest up
to 64 levels, and their siblings must use equal indentation; use spaces
consistently. Blank lines and comments do not break an `if`/`else` pair.
Existing non-structured programs keep their previous indentation behavior.
Labels are program-wide, and explicit jumps may enter or leave blocks,
including bypassing a condition; use structured control flow alone when this
would be surprising.

| Instruction | Effect |
| --- | --- |
| `let name = value` | Declare and assign a variable. |
| `set name = value` | Assign an existing variable. |
| `add name value`, `subtract name value`, `multiply name value` | Update a variable with wrapping arithmetic. |
| `increment name`, `decrement name`, `negate name` | Add or subtract one, or compute zero minus the value, wrapping modulo 2^64. |
| `divide name value`, `modulo name value` | Update a variable with the quotient or remainder. |
| `bit-and name value`, `bit-or name value`, `bit-xor name value` | Update a variable with the bitwise AND, OR or XOR. |
| `bit-not name` | Complement all 64 bits. |
| `shift-left name value`, `shift-right name value` | Logical shifts using the low 6 bits of the shift count, so 64 means 0 and 65 means 1. Left shift discards bits beyond 64. |
| `if left OP right:`, `else:`, `while left OP right:` | Structured conditional and loop blocks. |
| `label name` | Declare a unique jump destination. |
| `jump name` | Jump to a label. |
| `when left OP right jump name` | Conditional jump; OP is `==`, `!=`, `<`, `<=`, `>` or `>=`. |
| `print value` | Print an unsigned decimal integer and newline to stdout. |
| `exit value` | Return the low 8 bits as the process exit status. |

Operands are integer literals or declared variables. Reaching the end of the
program exits with status 0. Labels and variables have separate namespaces.
Imports, strings, explicit memory access, functions, system calls and regular
Rune runtime commands are not supported in this profile.

See [`examples/vectormetal/`](../../examples/vectormetal/) for runnable sum,
greatest-common-divisor and bit-flag programs. The original
`examples/beginner/vectormetal.rune` remains a label-and-jump example.

Source: `src/cli/vectormetal.rs`, `examples/vectormetal/`.
