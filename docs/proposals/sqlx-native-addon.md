# Proposal: Extracting `sqlx` (Postgres & MySQL) into a Native Add-On (`vectrune-sql`)

**Status:** Draft / Future Phase (Phase 3)  
**Parent Roadmap:** [dependency-slimming-roadmap.md](dependency-slimming-roadmap.md)  
**Reference Architecture:** `vectrune-kafka` (`vectrune.toml` `[native]` manifest + `src/native/` host ABI)  
**Expected Impact on Core `vectrune`:** Removes `sqlx` (**-27 unique transitive crates**, 175 subtree, including Postgres/MySQL wire protocols, RSA auth, and SQLx connection pool machinery) from the core binary.

---

## 1. Motivation

`sqlx` with `features = ["runtime-tokio", "postgres", "mysql-rsa"]` is one of the heaviest non-GPU dependencies in `Cargo.toml`. Every `vectrune` binary pays the compile-time and binary-size cost for both PostgreSQL and MySQL drivers even when running static sites, REST APIs backed by `redb`/JSON/HTTP, CLI tools, or Guppie games.

Vectrune already has a first-class **native package system** (`src/native/`, demonstrated by `vectrune-kafka`) that lets external Rust packages register sections, actions, and long-lived worker state without bloating the core runtime. SQL database drivers are an ideal fit for this boundary.

---

## 2. Current Coupling in Core

Today, `sqlx` is used in three files under `src/builtins/builtin/`:
- `src/builtins/builtin/data_source.rs`: `@DataSource` dispatch (`postgres`, `mysql`), `SqlParam` binding, query/execute routing, and `Pool<Postgres>` / `Pool<MySql>` integration tests.
- `src/builtins/builtin/postgres.rs`: `POSTGRES_POOLS` (`HashMap<String, Pool<Postgres>>`), `create_or_reuse_postgres_pool`, `create_table_postgres`, query/execute/row-to-JSON conversion.
- `src/builtins/builtin/mysql.rs`: `MYSQL_POOLS` (`HashMap<String, Pool<MySql>>`), `create_or_reuse_mysql_pool`, `create_table_mysql`, query/execute/row-to-JSON conversion.

Everything else in the runtime talks to SQL through `@DataSource` sections and builtin actions (`postgres.*`, `mysql.*`, or datasource queries) using JSON values (`serde_json::Value`).

---

## 3. Proposed Native Add-On Architecture (`vectrune-sql`)

Follow the `vectrune-kafka` native package pattern:

```toml
version = 1

[package]
name = "vectrune-sql"
version = "0.1.0"
description = "PostgreSQL and MySQL drivers for Vectrune"
license = "MIT"

[compatibility]
vectrune = ">=0.5.0"
hosts = ["native"]
app_types = ["REST", "GraphQL", "CLI"]

[native]
owner = "sql"
actions = [
  "sql.query",
  "sql.execute",
  "sql.create_table",
  "postgres.query",
  "postgres.execute",
  "mysql.query",
  "mysql.execute",
]

[native.sections]
Postgres = "postgres"
MySql = "mysql"
```

### 3.1 Worker & Connection Pooling
- The `vectrune-sql` native worker owns the `sqlx` `Pool<Postgres>` and `Pool<MySql>` map internally (initialized lazily per connection string, identical to the current `POSTGRES_POOLS` / `MYSQL_POOLS`).
- Core `vectrune` passes parameterized queries and `SqlParam` values across the native action ABI as JSON (`{ "connection": "...", "sql": "...", "params": [...] }`).
- The worker executes parameterized queries with `sqlx` and returns rows serialized as JSON arrays of objects (`Vec<Map<String, Value>>`) or affected row counts.

### 3.2 `@DataSource` Integration
Two options for `@DataSource` sections with `type = postgres` / `type = mysql`:

1. **Option A — Native DataSource Provider Hook (Recommended):** Extend `src/native/contributions.rs` so a native package can claim `@DataSource` driver types (e.g. `drivers = ["postgres", "mysql"]`). Existing `.rune` files using `@DataSource/MainDB { type = postgres ... }` continue working unchanged once `vectrune-sql` is declared in `vectrune.toml`.
2. **Option B — Explicit Package Sections (`@Postgres`, `@MySql`):** Require apps to import `pkg:vectrune-sql` and call `sql.query` / `postgres.query` actions directly. Simpler host ABI, but requires migrating existing `@DataSource` SQL apps.

Option A preserves backward compatibility for `.rune` apps while keeping the host ABI generic (any future driver—SQLite, DuckDB, ClickHouse, Redis—can use the exact same provider hook).

---

## 4. Migration Plan

1. **Host ABI extension:** Add a generic `datasource_drivers` registration hook to `src/native/` (reusable by any future storage/DB native add-on, per `AGENTS.md` runtime boundary rules).
2. **Scaffold `vectrune-sql` repo/package:** Move `postgres.rs` and `mysql.rs` pool + row-mapping logic into `vectrune-sql` with `sqlx`.
3. **Transition window (optional feature flag):** Keep `sqlx` behind an optional Cargo feature `builtin-sql` in core for one release while `vectrune-sql` stabilizes, emitting a clear message when a `.rune` file uses `postgres`/`mysql` without the add-on installed.
4. **Remove `sqlx` from core `Cargo.toml`:** Drop `sqlx` (and its 27 unique transitive crates) from `vectrune` once `vectrune-sql` passes the existing Postgres/MySQL integration test suite.

---

## 5. Open Questions

- Should `vectrune-sql` be one package covering both Postgres and MySQL (and optionally SQLite), or split into `vectrune-postgres` and `vectrune-mysql`?
- How should transactions (multi-statement `BEGIN`/`COMMIT` across Rune steps) be represented over the native action ABI — explicit session handle IDs or a single batch-transaction action?
- What is the Lambda story? (`src/lambda_main/aws_lambda.rs` currently rejects native packages in Lambda; if SQL is needed in Lambda, either native packages need Lambda support or a separate SQL Lambda build profile is needed.)
