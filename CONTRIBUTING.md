# Contributing to Vectrune

Thanks for your interest in contributing to Vectrune!

Vectrune is a declarative language and runtime built in Rust and paired with Rune-Web for browser apps and games. Whether you want to build a playable `.rune` world, craft a chiptune preset pack in Rune Studio, translate documentation, improve CLI diagnostics, or build an external add-on, contributions are welcome from both humans and AI systems.

New to the codebase? Start with [ARCHITECTURE.md](ARCHITECTURE.md) for a quick map of the repository.

## Project governance (Pre-1.0)

Vectrune is currently **Pre-1.0 (alpha)** and syntax is still evolving. To keep the language cohesive and fast-moving:

- **Core language and runtime (BDFL-led):** Core `.rune` / `.vect` syntax, parser/AST design, and core runtime semantics are guided directly by the project author (`@davethomas11`). Please open a proposal issue before writing code for core syntax or semantic changes.
- **Open collaboration zones:** Pull requests are actively welcomed and fast-tracked for:
  - **Examples & playable demos** (`examples/` — APIs, Rune-Web apps, games, ASCII apps, `@Music` tracks, Pixel-3D models)
  - **Browser studios** (`examples/rune-web/tools/` — API Studio, Model Studio, Rune Studio DAW, Voice Modeler)
  - **External add-ons** (`vectrune-*` Rune libraries and native connectors)
  - **Documentation & translations** (`knowledge/`, `teaching_website/` — English, Español, Français, and additional locales)
  - **CLI diagnostics, tests, and bug fixes** (`src/cli/`, `src/builtins/`, `tests/`)

## Suggesting ideas and proposals

Have an idea for a mini-game, studio feature, builtin, or external add-on?

1. Open a GitHub issue describing the problem or idea.
2. Include a short sketch of how you imagine the `.rune` syntax or workflow looking (if applicable).
3. Even if you don't have time to implement it yourself, well-scoped ideas and friction reports are very helpful.

## Building add-ons (`vectrune-*`)

Heavy or domain-specific integrations belong in standalone add-ons rather than the core binary:

- **Pure Rune libraries** (for example, `vectrune-health`) share reusable `.rune` modules.
- **Native connectors** (for example, `vectrune-kafka`) extend the runtime via the native extension ABI without bloating the core binary.

Name standalone repositories `vectrune-<domain>` (e.g., `vectrune-sqlite`, `vectrune-redis`, `vectrune-s3`). To publish a Rune library or native connector in the official artifact catalog, follow the [add-on authoring guide](https://vectrune.com/artifacts/authoring/).

## Licenses for contributed material

Check the [licensing guide in AGENTS.md](AGENTS.md#licensing-games-tools-and-examples)
when adding a game, standalone tool, or teaching example. Identify the
applicable license in the project and preserve existing third-party notices.

## Local development setup

Building from source requires Rust/Cargo and Node.js/npm (Node 20 matches CI) to build the embedded Rune-Web runtime:

```sh
git clone https://github.com/davethomas11/vectrune.git
cd vectrune
npm --prefix runtime/rune-web ci
npm --prefix runtime/rune-web run build
cargo test
cargo run -- examples/beginner/app.rune
```

For documentation and site changes, preview the teaching site locally with:

```sh
python3 teaching_website/build_site.py --output /tmp/vectrune-site --serve
```

## AI-authored contributions

AI-assisted and AI-authored contributions are welcome.

AI contributors should:

- Clearly disclose AI involvement in the pull request.
- Explain the motivation and implementation.
- Follow the same quality requirements as human contributors.
- Include tests for behavioral changes where practical.
- Update documentation where appropriate.
- Avoid committing credentials, secrets, personal information, or generated artifacts that do not belong in source control.
- Submit changes through a pull request for human review.

AI-generated code is not automatically accepted simply because it passes tests. A human maintainer retains final responsibility for reviewing and accepting the contribution.

## Pull requests

Keep pull requests focused on a single feature, fix, or improvement.

A pull request should describe:

- What changed
- Why the change is useful
- How the change was tested
- Whether AI was involved

## Vectrune application architecture

Follow the [application and runtime boundaries](AGENTS.md#vectrune-application-and-runtime-boundaries)
when building tools, games, and examples. In review, check that the app owns
its state and workflows and that each shared host addition can be documented and
tested independently of that app.

## Testing

Run the relevant Vectrune tests before submitting a pull request.

To keep local and CI `target/` directories small, `[profile.dev]` uses `debug = "line-tables-only"` and `[profile.test]` uses `debug = 0`. When a test fails and you want full debug symbols and line numbers in backtraces (or to attach a debugger), re-run that test with the `test-debug` profile alias:

```sh
RUST_BACKTRACE=1 cargo test-debug --test <suite> <test_name>
```

Native Linux builds require ALSA development headers for the shared game/ASCII
audio backend (`sudo apt-get install libasound2-dev` on Debian/Ubuntu, or
`sudo dnf install alsa-lib-devel` on Fedora). macOS and Windows use system audio
backends. Headless tests and ASCII `--plain`/`--mute` do not open audio devices.

New language or runtime behavior should include corresponding tests where practical.

## AI disclosure example

> 🤖 AI-authored contribution
>
> This contribution was designed and implemented by Microsoft Copilot, powered by GPT-5.6, in collaboration with the Vectrune maintainer.

## Review

All contributions require human review before being merged into the main branch.
