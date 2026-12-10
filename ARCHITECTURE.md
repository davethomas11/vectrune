# Vectrune Architecture Overview

Vectrune is structured so contributors can work on `.rune` examples, browser studios, documentation, add-ons, or Rust runtime internals without needing to understand the entire stack at once.

## High-Level Pipeline

```text
  .rune / .vect / .vectrune Source Files
                   │
                   ▼
  ┌─────────────────────────────────────────┐
  │ Parsing & Language Front-Ends           │
  │  src/rune_parser.rs, src/rune_ast.rs,   │
  │  src/object_syntax.rs, src/vectrune/    │
  └────────────────┬────────────────────────┘
                   │
                   ▼
  ┌─────────────────────────────────────────┐
  │ Core Execution, Builtins & State        │
  │  src/execution/, src/builtins/,         │
  │  src/schema_validation.rs, src/memory/, │
  │  src/storage/, src/cache.rs,            │
  │  src/partitions.rs                      │
  └────────────────┬────────────────────────┘
                   │
     ┌─────────────┼──────────────────┬────────────────────────┐
     ▼             ▼                  ▼                        ▼
┌──────────┐ ┌─────────────┐ ┌─────────────────┐ ┌────────────────────────┐
│ Native   │ │ Rune-Web &  │ │ Games, Pixel-3D │ │ Packages & Native      │
│ CLI &    │ │ Browser     │ │ & ASCII         │ │ Add-ons                │
│ Servers  │ │ Studios     │ │ src/apps/pixel, │ │ src/packages/,         │
│ src/cli/ │ │ runtime/    │ │ pixel3d,        │ │ src/native/            │
│ rest,    │ │ rune-web/,  │ │ sprite2d,       │ │ (vectrune-* libraries  │
│ graphql, │ │ src/apps/   │ │ ascii_animator, │ │  & native connectors)  │
│ mcp,     │ │ rune_web/,  │ │ pixel-desktop   │ └────────────────────────┘
│ lambda   │ │ src/wasm.rs │ └─────────────────┘
└──────────┘ └─────────────┘
```

## Repository Map

| Path | What lives here |
| --- | --- |
| `src/` | Rust compiler, parser, AST, builtins, execution engine, CLI (`vectrune`), HTTP/GraphQL/MCP servers, game hosts, storage, and package/native-extension loaders. |
| `runtime/` | Embedded and target-specific runtimes: `rune-web/` (JavaScript runtime for browser apps and games), `rune-mobile-web/`, `rune-emulator/`, and `tiny-rune/`. |
| `examples/` | Self-contained `.rune`, `.vect`, and `.vectrune` programs: `beginner/`, `api/`, `data/`, `rune-web/`, `rune-web/tools/` (browser studios), `games/`, `ascii/`, `language/`, `packages/`, and `testing/`. |
| `teaching_website/` | Static site generator (`build_site.py`), reference inventory (`reference_inventory.py`), man page generator, and localized bundles (English, Español, Français) powering [vectrune.com](https://vectrune.com/). |
| `knowledge/` | Shared documentation source (`knowledge/manifest.yaml`, language/runtime guides, `reference/library.json`, `reference/api-docs.json`) used by the teaching site, manuals, and AI exports. |
| `tests/` | Rust integration tests, CLI/logic test suites, and browser/manual verification tests (`tests/browser/`). |
| `tools/` | Standalone source-available tools such as `mcp-worker/` and `storage-bench/`. |
| `rune-vscode/`, `intellij_plugin/` | Editor extensions and language support for VS Code and IntelliJ IDEA. |

## Inside `src/` (Rust Core)

- **Parsing & syntax:** `rune_parser.rs`, `rune_ast.rs`, `object_syntax.rs`, and `vectrune/` (portable `.vect` / `.vectrune` front-end and localized syntax definitions).
- **Execution & builtins:** `execution/` (IR, runtime, script execution), `builtins.rs` and `builtins/`, `arithmetic.rs`, `equality.rs`, and `schema_validation.rs`.
- **State, persistence & background work:** `memory/`, `storage/`, `cache.rs`, `partitions.rs`, `background_jobs/`, and `service_supervisor.rs`.
- **Application hosts (`src/apps/`):**
  - Services: `rest/`, `graphql/`, `mcp/` (plus `lambda_main/` for AWS Lambda).
  - Web & interactive apps: `rune_web/`, `dynamic_ai_web/`, `crud_web_fe.rs`, `wasm.rs`.
  - Games & visuals: `pixel/`, `pixel3d/`, `sprite2d/`, `ascii_animator/`, `game_controls.rs`, `native_controls.rs` (with optional desktop windowing behind `--features pixel-desktop`).
- **CLI (`src/cli/`):** Command routing, `serve`, `watch`, `repl`, `testing` / `logic_testing`, `diagnostics`, `formatting`, `package_command`, `native`, `knowledge`, `ai`, and target exporters.
- **Extensibility (`src/packages/` & `src/native/`):** Package resolution, scaffolding, git/registry loading, and the native extension ABI, approval, dispatch, and worker host.

## Browser Studios & Games

The interactive browser studios and playable games are authored as Vectrune applications rather than hardcoded into the runtime:

- **Browser studios** live under `examples/rune-web/tools/`:
  - `api_studio/` — Rune API Studio
  - `model_studio/` — Pixel-3D Model Studio
  - `studio/` — Rune Studio (8-bit Web Audio DAW)
  - `voice_modeler/` — Voice Modeler
- **Playable games** live under `examples/games/` and `examples/ascii/games/`.

## Application vs. Runtime Boundaries

Vectrune separates **application behavior** from **reusable host capabilities**:

- Keep app state, event actions, rendering, presets, controls, and storage workflows in the app's `.rune` / `.vect` / `.vectrune` files.
- Keep `src/` and `runtime/` independent of individual apps. Any new runtime or host API should expose a general capability that any Vectrune app can call and test independently.

See [AGENTS.md](AGENTS.md#vectrune-application-and-runtime-boundaries) for the full boundary guidelines and [licensing rules](AGENTS.md#licensing-games-tools-and-examples).

## Add-on & Package Ecosystem

Heavy or domain-specific integrations stay outside the core `vectrune` binary as standalone `vectrune-*` repositories:

- **Pure Rune libraries** (e.g., `vectrune-health`): Reusable `.rune` modules and tests packaged for other Vectrune apps.
- **Native connectors** (e.g., `vectrune-kafka`): External Rust crates with a `vectrune.toml` manifest that load through `src/native/` without bloating the core single-binary footprint.

See the [add-on authoring guide](https://vectrune.com/artifacts/authoring/) for manifest format, ABI details, and catalog publishing.

## Contributor Quick-Start Paths

- **Write `.rune` examples or mini-games:** Start in `examples/beginner/` or `examples/games/` and run locally with `cargo run -- <file>.rune`.
- **Improve a browser studio:** Explore `examples/rune-web/tools/` and `runtime/rune-web/`.
- **Improve Rust DX, diagnostics, or builtins:** Look in `src/rune_parser.rs`, `src/cli/diagnostics.rs`, `src/builtins/`, and `tests/`.
- **Build an external add-on:** Follow the [add-on authoring guide](https://vectrune.com/artifacts/authoring/) and use `vectrune-<domain>` naming.
- **Contribute docs or translations:** Check `knowledge/`, `teaching_website/`, and preview locally with `python3 teaching_website/build_site.py --output /tmp/vectrune-site --serve`.
