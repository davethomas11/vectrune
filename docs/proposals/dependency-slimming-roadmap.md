# Proposal: Vectrune Dependency Slimming Roadmap

**Status:** Draft for Implementation  
**Scope:** Core `vectrune` Rust binary (`Cargo.toml`, `src/`)  
**Baseline (v0.4.2):** 59 direct non-Wasm dependencies, 662 transitive crates in default build (682 in `Cargo.lock`), ~33 MB release binary (`target/release/vectrune`).

---

## 1. Motivation

The `vectrune` binary currently bundles a large number of third-party crates for small, narrow capabilities (a 10-frame CLI spinner, embedding 2 language files, 3 local HTTP endpoints for AWS Lambda, file-watching a handful of extensions, one-off proc-macros, etc.) as well as unused dependencies.

Reducing this dependency surface improves:

1. **Cold compile times** (fewer crates, fewer proc-macros, fewer OS-specific FFI bindings).
2. **Release binary size** and distribution archive footprint.
3. **Supply-chain and maintenance burden** (including replacing deprecated crates like `serde_yaml 0.9.34+deprecated`).
4. **Core runtime boundaries** — keeping optional heavy integrations (such as SQL drivers via `sqlx`) out of the core binary via native add-ons.

---

## 2. Phased Plan

### Phase 0: Immediate Dead-Weight Removal (0 lines of replacement code)
Remove crates declared in `Cargo.toml` that have **zero references** across `src/`, `tests/`, `benches/`, and `build.rs`:

- `aws_lambda_events` (**-27 unique crates**, 109 subtree)
- `lazy_static` (0 unique, 1 subtree)

### Phase 1: High-Payoff Lightweight Homebrew & Stdlib Replacements
Detailed in [dependency-slimming-phase1.md](dependency-slimming-phase1.md).

| Crate | Unique Crates | Subtree | Replacement Strategy |
| --- | ---: | ---: | --- |
| `lambda_runtime` | 10 *(38 w/ `aws_lambda_events`)* | 83 | ~90-line AWS Lambda Runtime HTTP API client (`src/lambda_main/runtime_client.rs`). |
| `notify` | 17 | 36 | ~45-line polling watcher reusing the approach in `src/cli/test_watch.rs`. |
| `indicatif` | 4 | 41 | ~35-line ANSI stderr Braille spinner (`src/cli/spinner.rs`). |
| `rust-embed` | 3 *(+ proc-macro)* | 51 | `include_str!` lookup for `knowledge/languages/{en,fr}.rune`. |
| `once_cell` | 0 | 1 | `std::sync::LazyLock` and `std::cell::OnceCell`. |
| `async-recursion` | 1 *(+ proc-macro)* | 5 | Manual `Box::pin(async move { ... })` on the single recursive fn in `src/core/mod.rs`. |
| `thiserror` | 0 *(+ proc-macro)* | 6 | Manual `Display` + `std::error::Error` on `ParseError` in `src/rune_parser.rs`. |
| `dotenvy` | 0 | 1 | ~35-line `.env` parser in `src/environment.rs`. |
| `walkdir` | 0 | 5 | ~35-line recursive `std::fs::read_dir` helper in `src/util.rs`. |

**Phase 0 + Phase 1 expected impact:** **-11 direct dependencies**, **~63+ unique transitive crates removed**, and **3 proc-macros removed** (`rust-embed`, `async-recursion`, `thiserror`) for ~250–300 lines of straightforward stdlib Rust.

### Phase 2: Medium Homebrew Replacements (Follow-up)
Self-contained format/UI crates where Vectrune uses a clean subset:

| Crate | Unique Crates | Subtree | Notes |
| --- | ---: | ---: | --- |
| `crossterm` | 10 | 41 | Only used in `src/apps/ascii_animator.rs`. ANSI escapes for output + `nix::sys::termios` on Unix (plus Win32 console FFI if Windows terminal animation is kept). |
| `gltf` | 6 | 47 | Only `src/apps/guppie/game_models.rs` (triangle positions, normals, vertex colors, indices, base color, emissive, node transforms). ~220-line GLB/glTF 2.0 reader over `serde_json`. |
| `csv` | 2 | 11 | `src/builtins/builtin/csv.rs` — ~100-line RFC 4180 reader/writer. |
| `rmp-serde` | 2 | 12 | 3 files in `src/storage/` — ~150-line MessagePack codec for `serde_json::Value`. |
| `serde_yaml` | 2 | 16 | Deprecated upstream (`0.9.34+deprecated`). Replace with a minimal YAML subset or maintained parser. |
| `base64` | 0 | 1 | ~60-line standard + URL-safe base64 codec. |
| `semver` | 0 | 1 | 3 refs in `src/packages/` — ~100-line version & range parser. |

### Phase 3: Heavy Integrations — Native Add-Ons & Feature Gating
Large subsystems that should **not** be hand-rolled, but rather extracted or gated:

1. **`sqlx` → Native Add-On (`vectrune-sql`)** (**-27 unique crates**, 175 subtree): Detailed in [sqlx-native-addon.md](sqlx-native-addon.md). Moves Postgres and MySQL drivers/pools out of the core binary into a loadable native package following the `vectrune-kafka` model.
2. **`async-graphql` + `async-graphql-axum`** (**-38 unique crates**, 184 subtree): Either feature-gate (`graphql`) or build a focused dynamic GraphQL executor for Vectrune's `@GraphQL.Query`/`@GraphQL.Mutation` subset.
3. **`clap`** (**-13 unique crates**, 21 subtree + derive macro): Replaceable with a lightweight arg parser once CLI surface settles, though touching all 24 `src/cli/` files is mechanical.
4. **`jsonwebtoken`** (**-21 unique crates**, 96 subtree): Keep crypto libraries for RS256/ES256; only reducible by feature-gating asymmetric JWT or consolidating crypto backends.
5. **`guppie-preview` (`wgpu` + `winit` + `pollster`)** (**-101 unique crates**, 111 with `naga`): Already behind a Cargo feature flag; evaluate whether it stays in `default` or becomes opt-in for headless/server builds.
6. **`reqwest`** (**-16 unique crates**, 152 subtree): Evaluate sharing `hyper` + `rustls` (already pulled in by `axum`) or keeping as-is.

---

## 3. Verification Principles

Every phase must:

1. Preserve existing public Rune syntax, CLI flags, and Wasm builds (`cargo check --target wasm32-unknown-unknown` if installed, plus `#[cfg(not(target_arch = "wasm32"))]` discipline).
2. Pass `cargo test` for all affected subsystems before moving to the next batch.
3. Record before/after metrics: direct dependency count, `Cargo.lock` package count, and release binary size.
