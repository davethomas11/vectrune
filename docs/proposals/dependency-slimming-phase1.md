# Proposal: Dependency Slimming — Phase 0 & Phase 1 Implementation Spec

**Status:** Ready for Implementation  
**Parent Roadmap:** [dependency-slimming-roadmap.md](dependency-slimming-roadmap.md)  
**Target Impact:** -11 direct dependencies, ~63+ unique transitive crates removed, 3 proc-macros removed.

---

## 1. Phase 0: Delete Unused Dependencies

Remove the following from `Cargo.toml`:
- `aws_lambda_events = "0.13"`
- `lazy_static = "1.4"`

**Verification:** `cargo check` and `cargo test --no-run`.

---

## 2. Phase 1: Lightweight Replacements

### 2.1 Replace `lambda_runtime` (~90 lines)
**Files:** `src/lambda_main.rs`, `src/lambda_main/aws_lambda.rs`, `tests/lambda_handler.rs`, `tests/lambda_kafka.rs`, `tests/lambda_background_jobs.rs`

**Current usage:**
- `src/lambda_main.rs` calls `lambda_runtime::run(service_fn(execution_event)).await`.
- `src/lambda_main/aws_lambda.rs` defines `execution_event(event: LambdaEvent<Value>) -> Result<Value, Error>`, calling `event.into_parts()` and ignoring `_context`.
- The 3 Lambda tests construct `LambdaEvent::new(payload, Context::default())` and call `execution_event`.

**Replacement design:**
- Define a small local `LambdaContext` and `LambdaEvent<T>` (with `new(payload, context)` and `into_parts(self) -> (T, LambdaContext)`) plus `type Error = Box<dyn std::error::Error + Send + Sync>;` in `src/lambda_main.rs` so handler and tests stay source-compatible.
- Implement `run_runtime_loop` using the documented AWS Lambda Runtime API (`AWS_LAMBDA_RUNTIME_API` env var, e.g. `127.0.0.1:9001`):
  1. `GET http://{api}/2018-06-01/runtime/invocation/next` — read `Lambda-Runtime-Aws-Request-Id` header and JSON body.
  2. Invoke `execution_event(LambdaEvent::new(payload, ctx)).await`.
  3. On `Ok(val)`: `POST http://{api}/2018-06-01/runtime/invocation/{request_id}/response` with JSON body.
  4. On `Err(err)`: `POST http://{api}/2018-06-01/runtime/invocation/{request_id}/error` with `{"errorMessage": ..., "errorType": "VectruneError"}`.
  5. Use `reqwest::Client` (already in the tree, with no timeout on `/next` since Lambda long-polls) or a tiny `tokio::net::TcpStream` HTTP/1.1 client. Using `reqwest::Client::builder().no_proxy().build()` is ~50 lines and handles chunked transfer / keep-alive automatically.

**Tests:** Run `cargo test --test lambda_handler --test lambda_kafka --test lambda_background_jobs` plus a unit test spinning up a local mock `axum` Runtime API server to verify `/next` → `/response` and `/next` → `/error`.

---

### 2.2 Replace `notify` (~45 lines)
**Files:** `src/cli/watch.rs`

**Current usage:**
- `start_file_watcher(script_paths: Vec<&str>) -> anyhow::Result<mpsc::Receiver<()>>` watches directories recursively for modifications/creations of `.rune`, `.json`, `.yaml`, `.vect`, `.vectrune`, `vectrune.toml`, and `vectrune.lock`, sending `()` on `mpsc::Sender<()>`.

**Replacement design:**
- Reuse the same polling pattern already proven in `src/cli/test_watch.rs` (`snapshot()`):
  - Collect watched roots using the existing `project_root` / parent-dir resolution.
  - Walk recursively (skipping `target`, `node_modules`, `.git`, `.venv`, `.vectrune`, `_site`, `dist`, `build`), recording `(PathBuf -> (len, modified_time))` for matching extensions/filenames.
  - Background thread polls every `300ms`; when the map differs from the previous snapshot, send `()` on `tx` (exiting cleanly if `rx` is dropped — fixing the current infinite sleep thread leak too).

**Tests:** Unit test in `src/cli/watch.rs` creating a `tempfile::TempDir`, starting the watcher, modifying a `.rune` file, and asserting `rx.recv_timeout(Duration::from_secs(2))` receives `()`.

---

### 2.3 Replace `indicatif` (~35 lines)
**Files:** `src/cli/spinner.rs` (new), `src/cli/ai.rs`, `src/cli/vectormetal.rs`

**Current usage:**
- `ai.rs::progress_spinner(message: String)` creates a Braille spinner (`⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`, 120 ms tick) with `.set_message(...)`, `.abandon()`, `.finish_and_clear()`, and `.is_hidden()`.
- `vectormetal.rs::BuildProgress` wraps it and falls back to `eprintln!("{message}")` when stderr is not a terminal (`is_hidden()`).

**Replacement design:**
- Create `src/cli/spinner.rs` with `pub struct Spinner`:
  - Checks `std::io::stderr().is_terminal()`. When non-TTY, `is_hidden()` returns `true` and no background thread is spawned.
  - When TTY, spawns a lightweight thread ticking every 120 ms, writing `\r\x1b[2K\x1b[36m{frame}\x1b[0m {msg}` to `stderr` using shared `Arc<(AtomicBool, Mutex<String>)>`.
  - `set_message`, `finish_and_clear` (clears line + stops thread), `abandon` (stops thread + newline), and `Drop` guard to ensure the thread always stops.

---

### 2.4 Replace `rust-embed` (~10 lines)
**Files:** `src/vectrune/manifest_engine.rs`

**Current usage:**
- `#[derive(RustEmbed)] #[folder = "knowledge/languages/"] struct Asset;`
- `knowledge/languages/` contains only `en.rune` and `fr.rune`.

**Replacement design:**
- Replace `struct Asset` with a const slice or match helper:
  ```rust
  const EMBEDDED_LANGUAGES: &[(&str, &str)] = &[
      ("en.rune", include_str!("../../knowledge/languages/en.rune")),
      ("fr.rune", include_str!("../../knowledge/languages/fr.rune")),
  ];
  ```
- Implement `Asset::get(name)` and `Asset::iter()` directly over `EMBEDDED_LANGUAGES`.

---

### 2.5 Stdlib & Tiny-Helper Cleanups

1. **`once_cell` → `std`**
   - `src/util.rs`, `src/storage/provider.rs`, `src/apps/rest/ws.rs`: `once_cell::sync::Lazy` → `std::sync::LazyLock`.
   - `src/execution/script.rs:62`: `once_cell::unsync::OnceCell` → `std::cell::OnceCell`.
2. **`async-recursion` → `Box::pin`**
   - `src/core/mod.rs:522`: Remove `#[async_recursion]` and wrap the recursive call(s) in `Box::pin(...)` (returning `Pin<Box<dyn Future<Output = ...> + Send + '_>>` or splitting a tiny inner helper).
3. **`thiserror` → manual `Display` + `Error`**
   - `src/rune_parser.rs:12-20`: Replace `#[derive(thiserror::Error)]` with explicit `impl fmt::Display` and `impl std::error::Error` (~20 lines).
4. **`dotenvy` → inline `.env` parser**
   - `src/environment.rs:135`: Replace `dotenvy::from_read_iter(file)` with a ~35-line line parser supporting `KEY=VALUE`, optional `export ` prefix, `#` comments, single/double quoted values, and basic escapes (`\n`, `\r`, `\t`, `\"`, `\\`). Preserve existing unit tests in `src/environment.rs`.
5. **`walkdir` → recursive `std::fs::read_dir` helper**
   - Add a small `walk_dir` / `walk_dir_filtered` utility in `src/util.rs` (~35 lines, returning `(PathBuf, fs::FileType, usize /* depth */)` without following symlinks) and migrate the 4 call sites: `src/cli/test_watch.rs`, `src/cli/lambda.rs`, `src/cli/developer.rs`, `src/packages/mod.rs`.

---

## 3. Execution Order

1. Commit/verify Phase 0 (unused removals).
2. Implement 2.5 (stdlib & tiny helpers: `once_cell`, `async-recursion`, `thiserror`, `dotenvy`, `walkdir`) + `rust-embed`.
3. Implement 2.3 (`indicatif` → `src/cli/spinner.rs`) and 2.2 (`notify` → polling watcher).
4. Implement 2.1 (`lambda_runtime` → local Runtime API client).
5. Run full `cargo test` and measure final `Cargo.lock` count and binary size delta.
