# 02 — Data Layer, Catalog/Codegen, Bit I/O, Compression and Auth Technology Research

> Date: 2026-12-06 · Scope: Rust rewrite of the UE5.8 MMORPG server emulator (single process, modular, target 3,000–5,000 CCU, tokio)
> **Platform decision (from the coordinator):** Production OS = **Linux**. The development environment stays Windows 11. The code must build and run on both OSes. Therefore dependencies that compile C sources (libz-sys static, rusqlite `bundled`) must build without problems in both environments: MSVC on Windows, gcc/clang on Linux. On Linux, **dynamically linking to the system library** should be specifically avoided (see §6, zlib).
> **Method:** Versions, dates and download counts were pulled **from the crates.io API on 2026-12-06**. The "Downloads (90d)" column is the crates.io `recent_downloads` value (last 90 days). Repo status was taken from the GitHub API and release/commit Atom feeds. Changelogs were read from the raw files. **The deflate byte-exactness results in §6 come from an experiment run on this machine** (480 one-shot vectors and 3 streaming scenarios against the zlib 1.3.1 reference). The experiment was done only in the scratchpad; no code was added to the repo.

## 0. Executive Summary

| # | Category | Recommendation | Short rationale |
|---|---|---|---|
| 1 | Postgres access | **sqlx 0.9.1** (only `postgres` + `runtime-tokio` + `macros` + `migrate`), `query!`/`query_as!` and a committed `.sqlx/` offline cache. Behind repository traits. **Plan B:** tokio-postgres 0.7.19 + deadpool-postgres 0.15 + **cornucopia 1.0** (SQL-first codegen). | Compile-time SQL checking, pool, transactions, migrations, `COPY` and `#[sqlx::test]` in a single crate. Pipelining is unnecessary since the persistence queue writes in bulk. The governance change (LaunchBadge → transact-rs) is a risk, but the project is active. |
| 2 | Migration | **sqlx migrate** (embedded `sqlx::migrate!()`, plain `.sql` files, separate folders for `content` and `game`). Optionally **Atlas** in dev (lint/diff only, community edition). | Same tool as the driver, compatible with offline builds, runs at boot or via an admin command. |
| 3 | Catalog and config format | **Catalog: TOML** (`toml` 1.2.3, TOML 1.1 spec), split into files. JSON Schema is generated with `schemars` and validated in the editor with **Tombi/Taplo**. Programmatic editing is done with `toml_edit`. **Config: TOML + `confique` 0.5** (alternative: figment). **No YAML.** | The most mature serde and editor support, and the ability to edit while preserving comments. serde_yaml is deprecated, serde_yml has a RustSec advisory. KDL has no mature serde support. RON's tooling is weak. |
| 4 | Codegen | **A separate generator binary (`ro-codegen`, xtask style)**; the generated code is **committed to the repo** and drift is checked in CI with `--check`. `quote` + `prettyplease 0.3` (syn 3). Docs with `minijinja`, tests with `insta` snapshots. **No proc-macro for replication**: impls are generated directly. | Reviewable in diffs, rust-analyzer friendly, no regeneration cost on every build, docs are generated from the same source. This means a revision of K14 (`build.rs`) in the decision log; user approval is required. |
| 5 | Bit I/O | **A hand-written `ro-bits` crate** (u64 accumulator, LSB-first, `serialize_int(value, max)` with UE method names, `serialize_int_packed`, packed vector/rotator, FString, NetGUID, persistent overflow flag). Test oracle: **bitstream-io 4.10** (`LittleEndian`) and the Node pcap corpus. bitter 0.9.1 can also be used for the reader. | No crate offers UE's `SerializeInt(max)` semantics (bit count varying by value) or the packed int byte layout. `Result`/`io::Read` overhead is not wanted on the hot path. |
| 6 | Compression | **zlib (opcode 0x04): stock zlib C, via `libz-sys` `static` + `stock-zlib`, through a thin wrapper (`ro-zlib`) without leaving it to flate2's backend selection.** Protected by golden tests and a startup self-check. Fallback plan: our own `-sys` crate vendoring zlib 1.3.1 with `Z_PREFIX`. **miniz_oxide, zlib-rs, zlib-ng, libdeflate are NOT byte-exact (measured).** **lz4: `lz4_flex` 0.14.2** (default `safe-decode`/`safe-encode` enabled). If byte-exact is required, `lz4` (C, liblz4 1.10.0). For inflate, flate2 (miniz_oxide or zlib-rs) is free to use. | In the experiment, stock zlib (1.3.1 and 1.4) matched Python's zlib 1.3.1 output exactly 464/464 (levels 1–9) and 3/3 in streaming. zlib-rs and zlib-ng matched 152/480, miniz_oxide 113/480; all three were 0/3 in streaming. |
| 7 | Password and JWT | **argon2 0.6.0** (Argon2id, `password-hash` 0.6, PHC string), bounded with `spawn_blocking` + a semaphore. **jsonwebtoken 12.0.0** with the `rust_crypto` backend (HS256). If the token's byte layout matters, sign HS256 by hand with `hmac`+`sha2`. | RustCrypto standard, OWASP recommendation. jsonwebtoken 12 includes the latest security fixes. The `rust_crypto` backend needs no C/NASM toolchain on Windows. |
| 8 | Import tools | **Schema:** run the `.sql` dump into an `:memory:` SQLite with **rusqlite 0.43 (`bundled`)** and read it with `PRAGMA table_info`. **Rows:** `serde_json` (line by line, `serde_path_to_error`) + `rayon` per file. Into Postgres with `UNNEST` batches or `COPY` inside a transaction. simd-json/sonic-rs unnecessary. | SQLite's own parser interprets the schema, so there is no need to parse SQL by hand. The data volume (tens of MB, ~12k files) is trivial for serde_json. For dirty data coming from a RAM dump, precise error reporting matters more than a speed advantage. |
| 9 | Serialization | **serde** everywhere. **No addition for now** for snapshot/cache. If needed, **bitcode 0.6.9** (cache) or **postcard 1.2** (stable format). **bincode should not be used** (3.0.0 tombstone, development stopped). | Content loading at boot from Postgres takes under a second. Premature optimization is unnecessary. |

---

## 1. Postgres Access

### 1.1 Candidates

| Crate | Latest version (date) | Maintenance | Downloads (total / 90d) | Strengths | Weaknesses | OS limits |
|---|---|---|---|---|---|---|
| **sqlx** | **0.9.1 (2026-11-18)**. 0.9.0 on crates.io 2026-05-21. MSRV **1.94** | Active, last commit 2026-12-04. 17.9k★, ~805 open issues+PRs. **Repo moved `launchbadge/sqlx` → `transact-rs/sqlx`**: according to the changelog, LaunchBadge stopped maintaining it. An `AI_POLICY.md` was added with 0.9.1. | 210 M / 67 M | `query!`/`query_as!` are checked at compile time against a live DB or the `.sqlx/` offline cache. Built-in pool, transactions, `sqlx migrate`, `#[sqlx::test]` (temporary DB per test). COPY via `copy_in_raw`/`copy_out_raw` (including binary format, raw bytes). In 0.9, type overrides and the location of the migration table can be configured with `sqlx.toml`. | **No pipelining API.** Behind tokio-postgres and diesel in benchmarks (diesel-rs/metrics). Macros increase compile time. 0.9 had breaking changes in the `Migrate` trait. Large number of open issues. | Windows/Linux fine. rustls if TLS is needed. Can work without TLS on a local DB. Unix sockets supported on Linux. |
| **tokio-postgres** (+ **deadpool-postgres** / bb8) | **0.7.19 (2026-12-03)**, MSRV 1.85. deadpool-postgres **0.15.0 (2026-12-02)**. bb8 0.9.1 (2025-11), bb8-postgres 0.9.0 (**2024-12**) | Active, last commit 2026-12-05. 4k★, 204 open | 98 M / 33 M (deadpool-pg 32 M / 10 M) | Fastest pure-Rust driver. **Automatic pipelining**: futures polled concurrently on the same client are pipelined. Typed binary COPY with `BinaryCopyInWriter`. Prepared statement control is yours. `query_typed*` added in 0.7.17. | No compile-time checking (solved with cornucopia). Row mapping is done by hand. Pool is in a separate crate. No migrations. | Windows/Linux fine. |
| **cornucopia** (clorinde merged back) | **1.0.1 (2026-08-14)**, 1.0.0 (2026-05-20), MSRV 1.88 | Active, last push 2026-11-20. 1.2k★, 38 open. **clorinde was archived on 2026-05-21**; according to its README it was merged back into Cornucopia. | 258 k / 109 k | SQL-first: generates typed Rust functions for tokio-postgres/deadpool from queries in `.sql` files. Queries are validated against a real PG at generation time. The generated crate is committed, so no DB is needed at build time. Performance close to hand-written tokio-postgres. Supports enums, arrays and custom types. | Small community. There was a 3.5-year gap between 0.9 → 1.0 (revived by the fork merge). Requires a codegen step (live DB or container). Escape hatch for dynamic queries is plain tokio-postgres. | Codegen requires PG: local PG19 on Windows, a container in Linux CI. |
| **diesel 2.4 + diesel-async 0.10** | diesel **2.4.1** and diesel-async **0.10.1** (both 2026-12-04), MSRV 1.88 | Active. **The separate diesel-async repo was archived on 2026-11-24; the code moved into the main diesel repo.** | diesel 50 M / 14 M, diesel-async 20 M / 7.7 M | Fully type-safe DSL, `print-schema`, strong compile-time guarantees. `AsyncPgConnection` **supports pipelining**. Integration with deadpool/bb8/mobc. Near the top in benchmarks. | Heaviest compile times and most complex type errors. DSL learning curve. Staying close to raw SQL and expressions like `FOR UPDATE`/CTE are sometimes cumbersome. COPY is undocumented in diesel-async. | Windows/Linux fine (`diesel_cli` also works on Windows). |
| **sea-orm** | **2.0.4 (2026-09-27)**. 2.0.0 released 2026-07-19. MSRV 1.94 | Active | 31 M / 6.9 M | High-level ORM (ActiveModel), on top of sqlx. Dynamic query builder (sea-query 1.0). Entity generation. | Two layers of abstraction (sea-orm → sqlx). No compile-time check of raw SQL. The ORM hides the explicit transaction/lock semantics needed for anti-dupe. Adds unnecessary overhead to the game server's hot persistence path. | Windows/Linux fine. |
| Others: toasty 0.12 (tokio-rs, early stage), ormlite 0.25, welds 0.5, rbatis 4.9 | — | Small or early | — | — | Insufficient maturity for a production MMO | — |

**PostgreSQL 19 note:** PG19 was released on **2026-11-19**. About a 2x speedup in bulk inserts and `REPACK (CONCURRENTLY)` stand out. MD5 password authentication now emits a warning (it was deprecated in PG18). **Role passwords must be SCRAM-SHA-256**, which is supported in both sqlx and tokio-postgres. No PG19-specific driver incompatibility was found.

### 1.2 Evaluation in context

- **Access pattern:** The game tick does not wait for the DB. Reads happen during login/character loading; writes go through the async persistence queue. The queue writes the dirty state of multiple characters in a single statement (`INSERT … SELECT * FROM UNNEST($1::bigint[], $2::int[] …) ON CONFLICT DO UPDATE`). This already reduces the number of round-trips, and **the advantage of pipelining (tokio-postgres/diesel-async) stays marginal in this architecture**.
- **Anti-dupe:** Regardless of the library, these rules should be put into the schema:
  - A unique `item_uid` per item (`UNIQUE`).
  - Slot uniqueness: `UNIQUE (owner_id, container, slot)`.
  - Multi-party operations such as trade, sale and mail should be done in a single transaction with `SELECT … FOR UPDATE` (fixed lock order, against deadlocks) or with optimistic concurrency using a `version` column.
  - An **idempotency key** (`operation_id UNIQUE`) should be used for queue retries.

  These are written naturally in both sqlx (`pool.begin()`) and tokio-postgres (`client.transaction()`). Staying close to raw SQL is an advantage here, and an ORM is a disadvantage.
- **Repository trait pattern:** Which driver sits behind traits like `AccountRepo`, `CharacterRepo`, `ItemRepo` does not affect calling code. Tests are written with in-memory stubs, while the real SQL is subjected to integration tests with `#[sqlx::test]` (against local PG19, a container in Linux CI). A driver change affects only the `ro-db` crate.
- **Compile-time checking and offline build:** In sqlx, the `.sqlx/` directory is committed via `cargo sqlx prepare`. In CI it builds without a DB with `SQLX_OFFLINE=true` (in 0.9, `SQLX_OFFLINE_DIR` takes precedence). In cornucopia the generated crate is already committed. Both paths build in Linux CI without requiring a DB.
- **Bulk import (COPY):** Content tables are between a few thousand and a few tens of thousands of rows. `UNNEST` batches inside a transaction finish in under a second. If COPY is needed, sqlx gives a raw CSV or binary stream with `copy_in_raw`, and tokio-postgres gives typed binary with `BinaryCopyInWriter`.

### 1.3 Recommendation

**sqlx 0.9.1** (Postgres-only feature set):
- All queries are written with `query!`/`query_as!`, dynamic ones with `QueryBuilder`.
- Bulk writes are done with `UNNEST`.
- `.sqlx/` is committed.
- The pool is set up with `PgPoolOptions`. The connection count is kept small (e.g. 8–16). The persistence queue uses a separate pool so that login traffic and the queue do not starve each other.
- The toolchain is pinned with `rust-toolchain.toml`: MSRV 1.94, rustc on the machine is 1.100.1.

**When Plan B (tokio-postgres + deadpool-postgres + cornucopia)?**
- If sqlx's row decoding or protocol overhead shows up in the profile,
- or if the project wants to carry the "everything is generated from the catalog/SQL" philosophy into the DB layer as well. cornucopia's "SQL file → generated, committed Rust" model is the same as the codegen approach in the protocol catalog.

Thanks to the repository traits, this switch affects only `ro-db`.

**Rejected:**
- **sea-orm:** Abstracts away the explicit lock/transaction control needed for anti-dupe and adds an extra layer.
- **diesel:** Technically strong, but the DSL and compile-time cost are too much for this project's "design the SQL by hand" approach (the `content`/`game` schemas are being redesigned by hand).

### 1.4 Risks
- **sqlx governance:** LaunchBadge stopped maintaining it, and the project moved to the transact-rs organization. It is currently active (November 2026 release, December 2026 commits), but long-term ownership is uncertain. Mitigation: the repository trait boundary and having Plan B ready.
- **sqlx 0.9 breaking changes:** Forcing generic plans may change `query!` nullability inference. The `Migrate` trait changed. `Cargo.lock` is no longer committed upstream, so `cargo install --locked sqlx-cli` does not work and the CLI version must be pinned by hand.
- **cornucopia (Plan B):** Small maintainer base (bus factor).

### 1.5 Sources
- https://crates.io/crates/sqlx · https://github.com/transact-rs/sqlx · https://github.com/transact-rs/sqlx/blob/main/CHANGELOG.md
- https://docs.rs/sqlx-postgres/0.9.0/sqlx_postgres/trait.PgPoolCopyExt.html
- https://crates.io/crates/tokio-postgres · https://github.com/rust-postgres/rust-postgres/blob/master/tokio-postgres/CHANGELOG.md · https://crates.io/crates/deadpool-postgres · https://crates.io/crates/bb8
- https://github.com/cornucopia-rs/cornucopia · https://github.com/halcyonnouveau/clorinde (archive note)
- https://crates.io/crates/diesel-async · https://docs.rs/diesel-async/latest/diesel_async/pg/struct.AsyncPgConnection.html · https://github.com/weiznich/diesel_async
- https://crates.io/crates/sea-orm · https://github.com/diesel-rs/metrics (continuous benchmark)
- https://www.postgresql.org/about/news/postgresql-19-released-3449/

---

## 2. Migration Tools

### 2.1 Candidates

| Tool | Latest version (date) | Maintenance | Strengths | Weaknesses | OS limits |
|---|---|---|---|---|---|
| **sqlx migrate** (`sqlx::migrate!()` + `sqlx-cli`) | 0.9.1 (2026-11-18) | Together with sqlx | Plain `.sql` files, checksums, optionally reversible (`.up`/`.down`). Embedded in the binary and runs at boot or via an admin command. In 0.9 the migration table can be relocated with `sqlx.toml` (a separate table per schema is possible). | No declarative diff. You are the one who writes and verifies the migration. | Everywhere |
| **refinery** | 0.10.0 (2026-10-02), refinery-core 0.10.1 (2026-10-26) | Active | Driver-independent (tokio-postgres, postgres, rusqlite, mysql, tiberius). Embedded or CLI. SQL or Rust migrations. | **No sqlx driver**: if sqlx is chosen, a second connection library is needed. The natural choice for Plan B (tokio-postgres). | Everywhere |
| **sea-orm-migration** | 2.0.4 (2026-09-27) | Active | Schema via a Rust DSL | Ties you to the sea-orm ecosystem. Contrary to SQL-first design. | Everywhere |
| **diesel_migrations** | 2.4.0 (2026-11-13) | Active | Embeddable | Tied to diesel | Everywhere |
| **Atlas** (Go, external) | v1.4.0 (2026-11-17) | Very active (Ariga) | Declarative "schema-as-code", migration generation via diff, `migrate lint` (destructive change detection). | **Open-core**: the default binary is under the Atlas EULA. Some features are disabled in the Community (Apache-2) build. Advanced lint (PG rules) moved to Pro (secondary source); Pro is $9 per seat per month. | Windows/Linux binaries available |
| **dbmate** (Go, external) | v2.38.2 (2026-11-19) | Active | Single binary, plain SQL up/down, simple. | Requires `pg_dump` for the `schema.sql` dump. Not embedded in the Rust binary. | Windows/Linux |
| **sqitch** (Perl, external) | v1.6.1 (2026-01-06) | Slow but active | Dependency-based plan, `verify` scripts | Requires a Perl runtime. Low familiarity on the team. | Cumbersome to install on Windows |

### 2.2 Recommendation
- **sqlx migrate**: with separate folders, `migrations/game/` and `migrations/content/`, and separate migration tables if needed (`sqlx.toml`). The `server_settings` table is also part of the `game` migrations.
- Since the **content schema** is static and filled by import, schema changes can be made in one of two ways:
  - (a) Normal migration + re-import,
  - (b) "drop schema content cascade → create → import" (dev only).

  In production, (a) should always be used.
- **Optional:** `atlas schema diff` and simple lint in dev with the Atlas community build. It should not be made a mandatory CI dependency (licensing risk).
- If Plan B is chosen, the migration tool becomes **refinery**.

### 2.3 Risks
- Embedded migrations running automatically at boot in production can be dangerous. Recommendation: in production they should run only with the `--migrate` flag or an admin command, and at boot only a "is the schema version the expected one" check should be done.

### 2.4 Sources
- https://crates.io/crates/sqlx-cli · https://crates.io/crates/refinery · https://github.com/rust-db/refinery
- https://github.com/ariga/atlas/releases · https://atlasgo.io/features · https://atlasgo.io/faq/tags/community-release · https://atlasgo.io/pricing
- https://github.com/amacneil/dbmate · https://github.com/sqitchers/sqitch

---

## 3. Catalog and Config File Format

### 3.1 Format candidates

| Format / crate | Latest version (date) | Maintenance | Downloads (total / 90d) | Strengths | Weaknesses |
|---|---|---|---|---|---|
| **TOML** — `toml` / `toml_edit` | **1.2.3+spec-1.1.0** / 0.25.21 (2026-11-25) | Very active (toml-rs). TOML **1.1** spec supported | 1.25 B / 366 M | The de facto standard of the Rust ecosystem (Cargo). Comments supported. `toml_edit` allows **programmatic editing while preserving comments and order** (important when import tools update the catalog). Errors are reported with line/column info via `serde_spanned`. Strong editor support: the Tombi and Taplo LSPs do **validation and autocompletion with JSON Schema**. | Long and repetitive in deeply nested structures (`[[actor.field]]`). Inline tables were single-line before 1.1 (became multi-line with 1.1). Enums and tagged unions are expressed via serde attributes. |
| **RON** — `ron` | 0.12.3 (2026-10-28) | Active | 137 M / 26 M | One-to-one with Rust types (enum, tuple, struct names). serde-native. | **Weak editor and schema validation tooling**. No format-preserving editing tool. Unfamiliar to people who don't know Rust. Error messages not as good as TOML's. |
| **KDL v2** — `kdl` | 6.7.1 (2026-05-31) | Active | 3.3 M / 1.5 M | Readable node syntax. Has a format-preserving document model. | **No serde in the `kdl` crate.** `knuffel` (derive) has had no release since 2023 and is tied to KDL v1. `facet-kdl` 0.42 is at an early stage with a very low download count. Small ecosystem. |
| **YAML** | `serde_yaml` **0.9.34+deprecated (2024-03)**. `serde_yml` **RUSTSEC-2025-0068 (unsound)**, 0.0.13 is a shim redirecting to noyalib. `serde_norway` 0.9.42 (2024-12). `serde_yaml_ng` 0.10.0 (2024-05, depends on the unmaintained `unsafe-libyaml`). **`serde-saphyr` 2.2.0 (2026-11-18), 3.0.0-rc.2** (pure Rust, active) | Fragmented | serde-saphyr 27 M / 21 M | Widespread, readable | The serde-YAML situation in Rust has been **fragmented and risky** since 2024. YAML's own pitfalls (indentation, 1.1/1.2 differences, the "Norway problem"). serde-saphyr has no `Value` type. **Not recommended for the catalog.** |
| **JSON5** — `json5` | 1.3.8 (2026-11-21) | Active | 97 M / 21 M | Comment and trailing comma support. Natural fit with JSON Schema. | No format-preserving editing. Not as comfortable as TOML for hand editing. `serde_json5` (Google) has had no release since 2025-02. |
| **JSON / JSONL** | serde_json 1.0.154 | — | — | Ideal for machine-generated evidence files (already present: `tcp-opcode-registry.jsonl`, `replication-inventory.jsonl`) | Bad for hand editing |

### 3.2 Schema validation
- **`schemars` 1.2.3 (2026-10-12):** Automatically generates a JSON Schema from the catalog's Rust types (serde derive). This schema is used in two places:
  - (1) Instant validation and completion in the editor with **Tombi** or **Taplo** (VS Code/Zed). Tombi is newer and offers richer features with schema metadata. Zed's TOML support now comes via Tombi.
  - (2) An extra check in CI with `jsonschema` 0.64.1 (optional).
- **Semantic validation** is done in codegen's `check` step. Examples: uniqueness of opcodes and sub-opcodes, resolution of enum references, replication field handles being ordered, `verified`/provenance fields being filled. Errors are reported in `file:line:column` format via `serde_spanned`.
- `garde` 0.23 / `validator` 0.21 are for runtime struct validation and are not required for the catalog.

### 3.3 Config loaders

| Crate | Latest version (date) | Status | Note |
|---|---|---|---|
| **figment** | 0.10.19 (**2024-05-17**) | Commits on master (2026-11), but **no release for 2.5 years** | Best provenance-aware error messages, layered sources (toml + env). The lack of releases is a risk. |
| figment2 | 0.11.5 (2026-04-20) | Community fork (lmmx) | Fork; low adoption (393 k total) |
| **config** (config-rs) | 0.15.27 (2026-09-30) | Active | Mature but its API is loosely typed (string keys) |
| **confique** | 0.5.0 (2026-11-22) | Active | Derive-based, layered (file + env, `#[config(env = "...")]`, defaults). **Generates a commented example config template** (documentation for `development.toml`/`production.toml` comes out automatically). Moderate download count (711 k). |
| schematic | 0.21.3 (2026-11-24) | Active (moonrepo) | Powerful but heavy |

### 3.4 Recommendation
- **Catalog: TOML**, split into per-area files under `catalog/` (`framing.toml`, `tcp/*.toml`, `udp/rpc/*.toml`, `replication/<ActorClass>.toml`, `enums/*.toml`, `constants.toml`). Evidence and corpus data (pcap, dump) **stay as JSONL**; the catalog references them as provenance. Rust catalog types are defined in the `ro-catalog` crate (serde + schemars). The `ro-codegen schema` command writes the JSON Schema to `catalog/schema/*.json` files. Editor mapping is done with `.tombi.toml`/`.taplo.toml`.
- **RON assessment:** RON is better only in terms of "expressing Rust enums one-to-one". But for a large catalog that is hand-edited and updated by tools, TOML's tooling (toml_edit, LSP, JSON Schema) is decisive.
- **Config: TOML + confique.** figment as an alternative, but the lack of releases is a risk. Secret values (DB password, JWT secret) are overridden via env and not kept in the file.

### 3.5 Risks
- Very deeply nested structures in TOML can become unreadable. Mitigation: keep the catalog schema flat (field lists as `[[fields]]` arrays, references by name).
- The race between Tombi and Taplo continues. Since JSON Schema works in both, the risk is low.

### 3.6 Sources
- https://crates.io/crates/toml · https://crates.io/crates/toml_edit · https://crates.io/crates/ron · https://crates.io/crates/kdl · https://crates.io/crates/knuffel · https://crates.io/crates/facet-kdl
- https://crates.io/crates/serde_yaml · https://rustsec.org/advisories/RUSTSEC-2025-0068 · https://crates.io/crates/serde-saphyr · https://crates.io/crates/serde_norway · https://crates.io/crates/json5
- https://crates.io/crates/schemars · https://tombi-toml.github.io/tombi/docs/json-schema · https://tombi-toml.github.io/tombi/docs/reference/difference-taplo · https://zed.dev/docs/languages/toml
- https://crates.io/crates/figment · https://crates.io/crates/figment2 · https://crates.io/crates/config · https://crates.io/crates/confique

---

## 4. Codegen Approach

### 4.1 Options

| Approach | Strengths | Weaknesses | Fit for this project |
|---|---|---|---|
| **`build.rs`** (`OUT_DIR` + `include!`) | No manual step, automatically regenerated when the catalog changes | The generated code is **not visible in diffs** (protocol changes cannot be reviewed). It must not write outside `OUT_DIR`, so doc generation (`docs/protocol/`) is unsuitable. Reruns on every clean build and on catalog changes. Go-to-definition in rust-analyzer goes into `target/`. Hard to debug. | Medium |
| **Separate generator + committed output** (xtask/`ro-codegen` binary) | The generated Rust and docs are **visible in the PR diff**; protocol changes can be reviewed. rust-analyzer indexes it like normal source. No extra build cost. Drift is caught in CI with `ro-codegen --check`. The same run also generates docs and a coverage report. rust-analyzer and cornucopia use the same pattern. | Risk of forgetting to run the command when the catalog changes (CI `--check` catches this). There are generated files in the repo. | **High** |
| **Proc-macro** (`#[derive(Replicate)]` + field attributes) | Hand-written structs are compact. Field attributes sit next to the code. | The catalog stops being the single source of truth (field order and bit width move into the Rust source), or the macro has to read the catalog during the build, which is fragile. Compile time increases with syn. Macro expansion is opaque in the IDE. **The syn 3.0 (2026-07-18) transition is ongoing**: syn 2 and 3 are compiled side by side in the ecosystem. | Low–medium |

### 4.2 Tools

| Crate | Version (date) | Note |
|---|---|---|
| `quote` | 1.0.47 (2026-07-19) | Token generation |
| `proc-macro2` | 1.0.107 | — |
| `syn` | **3.0.10 (2026-11-09)**. 3.0.0 released 2026-07-18. 2.0.119 still published | prettyplease 0.3 requires syn 3 |
| `prettyplease` | **0.3.0 (2026-07-18)**, syn ^3 | Turns the generated `TokenStream` into a readable `.rs` file. No need to call `rustfmt`. |
| `genco` | 0.20.2 (2026-11-28) | Whitespace-aware quasi-quoting. Also suitable for non-Rust languages (e.g. Node test fixtures or TS) |
| `minijinja` | 3.1.0 (2026-11-07) | Markdown doc templates (`docs/protocol/`) |
| `insta` | 1.49.0 (2026-10-03) | Snapshot testing of the generated code and docs |
| `typify` | 0.10.2 (2026-11-25) | JSON Schema → Rust type. Here the reverse direction (Rust → schema, schemars) is more suitable. For information. |

### 4.3 Recommendation
- **`ro-codegen`** should be a separate binary crate (`cargo xtask codegen` or `cargo run -p ro-codegen`). Flow:
  1. `catalog/*.toml` is read and validated.
  2. `crates/ro-protocol/src/generated/*.rs` is written with `quote` + `prettyplease`. A `// @generated` header and the catalog hash are put in each file.
  3. `docs/protocol/*.md` and the coverage report are written with `minijinja`.
  4. In CI, `--check` verifies "is the generated file up to date".
- **Replication:** For each replicated actor, the struct, the `Replicated` impl (`write_props`/`read_props`) and the field handle table are **generated directly**; no proc-macro is needed. Game-logic-specific behavior is added via hand-written `impl` blocks on top of the generated struct (in a separate file). Generated and hand-written code thus stay separate.
- A proc-macro may be considered only for small ergonomic jobs (e.g. hand-written admin DTOs). It should not be used in the protocol layer.
- This recommendation changes **K14** (`build.rs`) in the decision log to a "committed generator" and **requires user approval**.

### 4.4 Risks
- Hand-editing of generated files. Mitigation: the `@generated` header, CI `--check` and `.gitattributes linguist-generated` if needed.
- The syn 2/3 duality increases compile time slightly. Since the generator binary is not on the critical path of the main build, the impact is limited.

### 4.5 Sources
- https://crates.io/crates/syn · https://crates.io/crates/prettyplease · https://crates.io/crates/quote · https://crates.io/crates/genco · https://crates.io/crates/minijinja · https://crates.io/crates/insta · https://crates.io/crates/typify
- https://matklad.github.io/2022/03/26/self-modifying-code.html (committed codegen + drift-check-by-test pattern)

---

## 5. Bit-Level I/O (UE FBitWriter/FBitReader compatibility)

### 5.1 UE semantics to comply with (checklist)
The following is the behavior of UE's `FBitWriter`/`FBitReader`. Definitive verification should be done with the Node prototype's decoded formats and the pcap golden corpus.
1. **Bit order LSB-first**: Bit *i* is written to bit number `(i & 7)` of byte `Buffer[i>>3]`. Multi-bit values are also written starting from the low bit.
2. **`SerializeInt(Value, ValueMax)`**: **Not** fixed-width. For `Mask = 1, 2, 4…`, a bit is written as long as `NewValue + Mask < ValueMax`. That is, the number of bits written **depends on the value and the max** (at most `ceil(log2(ValueMax))`). The reader applies the same loop. No existing crate offers this primitive.
3. **`SerializeIntPacked` (bit stream variant)**: 7-bit groups. Each byte is `((v & 0x7F) << 1) | continuation_bit`, with the **continuation bit in the byte's LSB**. Bytes can be written bit by bit at unaligned positions. UE5 also has a 64-bit variant (`SerializeIntPacked64`). Which variant NetGUID is written with should be verified from the catalog according to the engine version.
4. **Packed vector and rotator**: After UE5 LWC (double), the `FVector_NetQuantize*` format differs from UE4 (per-component bit count header, full precision flag). Rotators have an "is zero" flag per component followed by 8 or 16 bits (`SerializeCompressed`/`SerializeCompressedShort`). These should be defined as separate "wire types" in the catalog.
5. **FString**: int32 length (a negative value means UTF-16), including the null terminator, followed by the bytes. Can be **unaligned** inside the bit stream.
6. **Overflow behavior**: UE does not panic on read/write overflow; it sets a persistent **error/overflow flag**. In Rust too, instead of a `Result` on every call, a persistent flag with a check at the end of the packet should be used (hot path friendly, same as UE).

### 5.2 Candidates

| Crate | Latest version (date) | Maintenance | Downloads (total / 90d) | Strengths | Weaknesses | UE compatibility |
|---|---|---|---|---|---|---|
| **bitstream-io** | 4.10.0 (2026-04-14), MSRV 1.83 | Active (last commit 2026-04) | 78 M / 27 M | `LittleEndian` = LSB-first, both BE/LE available. `read::<N, T>()` const-generic checking, signed, checked write. Mature. | Works over `io::Read`/`io::Write`, every call returns `io::Result`. That means extra branches and cost on the hot path. No UE-specific primitives. | Compatible only at the raw bit level. **Ideal as a test oracle.** |
| **bitter** | 0.9.1 (2026-06-26) | Active (single maintainer) | 1.2 M / 0.8 M | "Multi-GiB/s" reader. `LittleEndianReader` is LSB-first. Manual mode (`refill_lookahead`/`peek`/`consume`) and unchecked mode. **Also has `LittleEndianWriter` since 0.9.** no_std, zero dependencies. From the same author as boxcars, the Unreal replay parser. | Single maintainer. At most 64 bits per read. No UE primitives. | Compatible at the raw bit level. Can be used directly as the reader. |
| **bitvec** | 1.1.1 (2026-06-18) | Last commit on the main branch 2023 | 354 M / 81 M | General-purpose bit collection (`BitVec<u8, Lsb0>`) | A collection API, not a stream. Slow and complex on the hot path. | Not suitable |
| **bitbuffer** | 0.11.3 (2025-09-16) | Low (Codeberg) | 81 k / 11 k | Derive support. Used in Source engine demo parsing. | Small community | Partial |
| **deku** / **binrw** | 0.20.3 (2026-01) / 0.15.2 (2026-07) | Active | 8.7 M / 20 M | Declarative derive-based binary format. deku is bit-level and supports `bit_order`. | Custom code is needed for `SerializeInt(max)` and packed int. Becomes a second "schema" layer that conflicts with catalog-codegen. Limited performance control. | Not recommended |
| **Hand-written (`ro-bits`)** | — | In-project | — | One-to-one with UE method names and semantics. u64 accumulator, `Vec<u8>` or fixed `[u8; MTU]` buffer. Persistent overflow flag. Inlinable, `Result`-free hot path. Becomes codegen's target API. | Maintenance falls on us (a few hundred lines). There is a testing burden. | **Full** |

### 5.3 Recommendation
- **`ro-bits` (hand-written)**: `BitWriter`/`BitReader` + UE primitives:
  - `write_bit`, `write_bits(u64, n)`, `serialize_int(v, max)`, `serialize_int_packed(32/64)`, `write_bytes` (unaligned), `fstring`, `net_guid`, `packed_vector<SCALE, MAXBITS>`, `rotator_compressed[_short]`
  - Their mirrors on the reader side.
- **Test strategy:**
  - (1) With `proptest`, raw bit writing is compared against the output of **bitstream-io `BitWriter<_, LittleEndian>`** (oracle).
  - (2) UE primitives are tested with vectors taken from the reference implementation in the Node prototype.
  - (3) Whole packets are compared bit by bit from the `tests/pcap-golden` corpus (with a minimum sample count requirement against vacuous passes).
- For the reader, bitter's `LittleEndianReader` could also be used in the first version. But symmetric code in the same crate as the writer is more consistent for testing and maintenance. Recommendation: our own reader, with bitter as a benchmark reference.

### 5.4 Risks
- There may be a version difference in UE5.8-specific quantize and NetGUID formats. Mitigation: each primitive is defined as a "wire type" in the catalog, and golden tests are bound to that type.
- Not checking the overflow flag leads to silent corruption. Mitigation: the `finish()` method returns a `Result`, so there is a single check point per packet.

### 5.5 Sources
- https://docs.rs/bitstream-io/latest/bitstream_io/ · https://crates.io/crates/bitstream-io
- https://docs.rs/bitter/latest/bitter/ · https://github.com/nickbabcock/bitter
- https://crates.io/crates/bitvec · https://codeberg.org/icewind/bitbuffer · https://crates.io/crates/deku · https://crates.io/crates/binrw
- UE source reference (requires Epic GitHub access): `Engine/Source/Runtime/Core/Private/Serialization/BitWriter.cpp`, `BitReader.cpp`, `Engine/Source/Runtime/Engine/Classes/Engine/NetSerialization.h`

---

## 6. Compression

### 6.1 Hard requirement: opcode 0x04 deflate output must be **byte-exact with zlib 1.3.1**
This is why the Node prototype had to use the `zlib-deflate-1.3.1.js` port instead of Node's own zlib (see `brainstorm/authoritative-source-map.md`). The deflate format does not define a single output for a given input. The match finder, hash, lazy matching and block splitting decisions are implementation-specific. That is why "valid deflate" and "the same bytes as zlib 1.3.1" are very different things.

#### 6.1.1 Experiment (on this machine, 2026-12-06)
- **Reference (oracle):** CPython 3.12.10's embedded zlib (`ZLIB_RUNTIME_VERSION = 1.3.1`, stock zlib).
- **Corpus:** 24 inputs (game-packet-like binary structs, JSON text, random, repetitive; 40 B–300 KB). Each was compressed with levels 0–9 and `windowBits` 15 (zlib header) / −15 (raw), for a total of **480 one-shot vectors**. A **streaming scenario** was also tried: 60 packets on a single persistent stream, `Z_SYNC_FLUSH` at the end of each packet, levels 1/6/9. memLevel 8 and `Z_DEFAULT_STRATEGY` were used.
- **Candidates:** Different backends via flate2 1.1.11. memLevel and strategy are fixed in flate2 (8, default), so they are the same as the reference.

| Backend | One-shot exact (480) | Levels 1–9 exact | Streaming `Z_SYNC_FLUSH` (3) | Note |
|---|---|---|---|---|
| **stock zlib 1.3.1** (libz-sys 1.1.24, `static`) | 464 | **432/432 (100%)** | **3/3 exact** | The 16 differences at level 0 are caused by the harness (see below) |
| **stock zlib 1.4** (libz-sys 1.1.33, `static`, current) | 464 | **432/432 (100%)** | **3/3 exact** | Same result as 1.3.1. No deflate algorithm change in the 1.3.2/1.4 changelog |
| **zlib-rs** 0.6.9 (flate2 `zlib-rs`) | 152 | ~136/432 | **0/3** | Results follow **exactly the same pattern** as zlib-ng, i.e. zlib-ng-derived deflate. Matches only on very small or random inputs. |
| **zlib-ng** (flate2 `zlib-ng`, libz-ng-sys) | 152 | ~136/432 | **0/3** | The zlib-ng maintainers say the different output is by design |
| **miniz_oxide** 0.9.1 (flate2 default) | 113 | ~97/432 | **0/3** | A completely different implementation |
| **libdeflate** (libdeflater 1.27.0) | — | — | — | **Could not be built on Windows (MSVC 14.52 / VS 18)**: `libdeflate-sys` gave a C11 atomics error. It uses a different algorithm from zlib anyway and is not expected to be byte-exact (ports like zenflate are exact to libdeflate, not zlib). |
| **zlib-bitexact-rs** 0.131.1 (2026-06-27) | not tried | — | — | "A bit-exact pure-Rust port of zlib 1.3.1 deflate", but **only level 9, raw (−15), memLevel 8, single `Z_FINISH`** is documented. 402 total downloads, written for MAME CHD. Worth watching if the opcode 0x04 parameters are exactly these, otherwise out of scope. |
| cloudflare-zlib 0.2.10 (2023) | not tried | — | — | Uses an optimized match finder, so output different from stock is expected. Unmaintained. |

**Level 0 note:** All 16 differences are at level 0 (stored blocks) and are the same in both the 1.3.1 and 1.4 builds. zlib's `deflate_stored` output determines block boundaries according to **the output buffer size given per call (`avail_out`) and the call pattern**. Since CPython and flate2 use different buffer growth strategies, the difference comes from the harness. This also teaches an important lesson: **byte-exactness depends not only on the library but also on the same parameters and the same call and flush pattern.**

#### 6.1.2 Parameter list for byte-exactness (to be extracted from the Node port)
`level`, `method`, `windowBits` (zlib header or raw, is it 15), `memLevel`, `strategy`, whether there is a preset dictionary, whether the stream is **persistent across packets** (`Z_SYNC_FLUSH`/`Z_FULL_FLUSH`) or per packet (`Z_FINISH`), how the input is split into `deflate()` calls, and the output buffer sizes. **flate2's `Compress` API does not allow setting memLevel and strategy** (fixed at 8 and default). If either of these values is different, the zlib C API (`deflateInit2`) is needed directly.

#### 6.1.3 Critical pitfalls (Linux production and the dependency graph)
- **The system zlib must not be used.** Without `libz-sys` `static`, on Linux it links to the system zlib via `pkg-config`. **Fedora 40+ (and derivatives) ship `zlib-ng-compat` as the system zlib**. On these distributions a "zlib" call produces zlib-ng bytes. In addition, the `LIBZ_SYS_STATIC=0` env variable can override the `static` feature.
- **flate2 backend selection is open to feature unification.** According to the flate2 docs, when multiple backends are enabled the priority order is "unstable". If another crate in the graph enables `flate2/zlib-rs`, our output may silently change. For this reason 0x04 compression should be done **not via flate2, but directly via the libz-sys C API**.
- **libz-sys `links = "z"`**: There can be only one libz-sys version in the graph. An exact pin (`=1.1.24`) locks updates of other crates.
- A memory bug on the inflate side (`inflateGetDictionary`) was reported in zlib 1.3.1 and 1.3.2 and fixed in 1.4. It does not affect a copy used only for deflate, but doing inflate from the same library is also a reason to stay on the current version.

#### 6.1.4 Recommendation (zlib)
1. **`ro-zlib` internal crate**: a thin, safe wrapper on top of `libz-sys` (`default-features = false`, `features = ["static", "stock-zlib", "libc"]`). Exposes all `deflateInit2` parameters (level, windowBits, memLevel, strategy). Implements the persistent stream and flush mode the same way as the Node port. **Only the opcode 0x04 encoder uses it.**
2. **Protection layers:**
   - (a) Golden tests: byte-by-byte comparison with Node `zlib-deflate-1.3.1.js` outputs and real server pcaps.
   - (b) **Startup self-check**: is `zlibVersion()` the expected value, and does a known vector give the expected bytes? If not, the server does not start.
   - (c) `cargo-deny` bans `libz-sys`'s `zlib-ng` feature and `libz-ng-sys`.
   - (d) The Linux CI build verifies static linking.
3. **Fallback plan:** If a libz-sys or zlib update breaks the golden tests, the zlib 1.3.1 source (`deflate.c`, `trees.c`, `adler32.c`, `zutil.c` + headers) is vendored into our own `ro-zlib131-sys` crate compiled with `cc`. To avoid symbol clashes it is compiled with **`Z_PREFIX`**, so it does not clash with the libz-sys in the graph. This provides full isolation.
4. **Inflate** (client→server or elsewhere): Since inflate is deterministic, **flate2** can be used. zlib-rs (fastest) or the default miniz_oxide is chosen as the backend.

### 6.2 lz4

| Crate | Latest version (date) | Maintenance | Downloads (total / 90d) | Strengths | Weaknesses |
|---|---|---|---|---|---|
| **lz4_flex** | **0.14.2 (2026-11-15)**, MSRV 1.81 | Active. **Security:** RUSTSEC-2026-0041 / CVE-2026-32829 (March 2026, uninitialized memory leak in block decompress; fixed in 0.11.6/0.12.1) and GHSA-9pg8-3269-vfrc (November 2026, UB when `safe-decode` is disabled; fixed in 0.14.1). Both are **either ineffective or limited with the default `safe-decode` enabled**. | 191 M / 58 M | Pure Rust. Block and frame formats. In benchmarks decompress is equal to or faster than the C bindings (up to 5.5 GiB/s). Compiles fast. | No HC (high compression) mode. Its output is **not claimed to be byte-exact** with the reference C lz4 (ratios are very close). |
| **lz4** (C binding, lz4-sys → liblz4 1.10.0) | 1.28.1 (**2025-01-07**), lz4-sys 1.11.1 (2024-09) | Slow | 92 M / 19 M | Reference C implementation: if the same version and level as the C server are used, the output is the same. Has HC mode. | Requires a C compiler (MSVC/gcc). Infrequent releases. |

**Recommendation (lz4):** By default **`lz4_flex` 0.14.2**, with the default safe features (untrusted client data is being decompressed; `safe-decode` must not be disabled). **lz4's role in the protocol and whether byte-exactness is required should be verified from the Node prototype.** If the server *compresses* with lz4 and the client or golden tests expect byte-exact output, the `lz4` (C) crate with the liblz4 version used by the real server, plus golden tests, should be used. If only decompression is done, lz4_flex is enough.

### 6.3 Risks
- If the real 0x04 parameters (especially the persistent stream and flush pattern) are inferred incorrectly, even the right library will produce different bytes. That is why the parameters should be locked down with golden tests.
- Persistent deflate streams hold roughly 256 KB of memory per connection (memLevel 8 + window 32 KB × 2…). At 5k connections this comes to roughly **1.3 GB**. Capacity planning should be done once it is clear whether the stream is really persistent.

### 6.4 Sources
- https://github.com/rust-lang/flate2-rs (backend notes in Cargo.toml) · https://github.com/rust-lang/libz-sys · https://crates.io/crates/libz-sys
- https://github.com/trifectatechfoundation/zlib-rs · https://github.com/zlib-ng/zlib-ng/discussions/905 · https://docs.rs/zlib-bitexact-rs
- https://raw.githubusercontent.com/madler/zlib/master/ChangeLog · https://www.zlib.net/
- https://fedoraproject.org/wiki/Changes/ZlibNGTransition
- https://github.com/PSeitz/lz4_flex · https://rustsec.org/advisories/RUSTSEC-2026-0041 · https://github.com/PSeitz/lz4_flex/blob/main/CHANGELOG.md · https://crates.io/crates/lz4

---

## 7. Password Hashing and JWT

### 7.1 Candidates

| Crate | Latest version (date) | Maintenance | Downloads (total / 90d) | Note |
|---|---|---|---|---|
| **argon2** (RustCrypto) | **0.6.0 (2026-08-27)**, MSRV 1.85 | Active | 88 M / 37 M | Argon2id. PHC string (`$argon2id$v=19$m=…`) with `password-hash` 0.6.1 (2026-04-08). In 0.6 the `std` feature was removed, the `simple` feature was renamed to `password-hash`, the `parallel` feature came back (it was found unsound in the past; should not be used). Includes allocation failure detection and parameter validation fixes. |
| rust-argon2 | 3.0.0 (2025-07) | Slow | 25 M / 4 M | Alternative, not needed |
| bcrypt | 0.19.3 (2026-07) | Active | 27 M / 9.7 M | Only if legacy hashes need to be verified |
| scrypt / pbkdf2 | 0.12 / 0.13 (2026-04) | Active | — | Not needed |
| **jsonwebtoken** | **12.0.0 (2026-11-13)**, MSRV 1.88 | Active | 270 M / 86 M | Since 10.0, **choosing a crypto backend is mandatory** (`aws_lc_rs` or `rust_crypto`). 12.0: `sub`/`iss`/`aud` type-confusion fix, rejection of unknown `crit` extensions, rejection of empty HMAC keys. `exp`/`nbf` type-confusion was fixed in 10.3. |
| jwt-simple | 0.15.1 (2026-11-18) | Active (jedisct1) | 7.8 M / 1.7 M | Pure Rust, secure defaults. Alternative. |
| josekit / pasetors | 0.11.1 / 0.8.1 | Active | — | Unnecessary unless JWE and PASETO are needed. PASETO is out since the client expects JWT. |

### 7.2 Notes in context
- **Login load:** Argon2id (OWASP recommendation, e.g. m=19 MiB, t=2, p=1) costs tens of ms of CPU and 19 MiB of RAM per hash. When the server restarts, thousands of concurrent logins can arrive. Therefore hashing should be done on `tokio::task::spawn_blocking` (or a separate rayon pool) with **concurrency limited by a `Semaphore`** (e.g. to the number of cores). The memory ceiling is calculated accordingly. Since the parameters are stored in the PHC string, a gradual upgrade (rehash-on-login) can be done later.
- **How the client sends the password:** `pre-login-secret-algo.md` and `local-token-formula.md` suggest that the client may be sending a derived value instead of the raw password. The hash stored on the server is then the Argon2id of **the value the client sends**. This flow should be clarified in Phase 1.
- **JWT (HS256):** The `rust_crypto` backend is enough (aws-lc is not needed for HMAC-SHA256). It needs no C, CMake or NASM on Windows dev, and is also fine on Linux. If the network layer (report 01) chose aws-lc-rs for rustls, the `aws_lc_rs` backend can also be used in jsonwebtoken. If a single crypto provider is preferred, this is a coordination decision.
- **Byte-level compatibility:** Rust `jsonwebtoken`'s `Header` struct serializes the `typ` field before `alg` (`eyJ0eXAiOiJKV1Qi…`). Node `jsonwebtoken` produces `{"alg":"HS256","typ":"JWT"}` (`eyJhbGciOiJIUzI1NiIs…`). Signature validity is not affected, but **if login responses are compared byte by byte in golden tests, or if the client processes the header as a string**, the tokens will look different. In that case either (a) tests should decode the token and compare claims, or (b) HS256 should be signed by hand with `hmac` + `sha2` + `serde_json`. (b) is roughly a 30-line job, and the header/claim order is fully under control.

### 7.3 Recommendation
- **argon2 0.6.0** (Argon2id, PHC string, `password-hash` 0.6.1). Hashing on `spawn_blocking`, bounded by a semaphore. `parallel` feature disabled.
- **jsonwebtoken 12.0.0 + `rust_crypto`**. Hand-written HS256 if the token byte layout needs to be fixed. The algorithm is pinned with `Validation::new(Algorithm::HS256)`, the secret comes from env/config.

### 7.4 Sources
- https://crates.io/crates/argon2 · https://github.com/RustCrypto/password-hashes/blob/master/argon2/CHANGELOG.md · https://crates.io/crates/password-hash
- https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html
- https://crates.io/crates/jsonwebtoken · https://github.com/Keats/jsonwebtoken/blob/master/CHANGELOG.md · https://crates.io/crates/jwt-simple

---

## 8. Import Tools (client SQLite schema + JSONL extracted from RAM)

### 8.1 Data reality
According to the authoritative source map:
- **The schema** is in the `signature_scan/sqlite_master_game_db.sql` file: 88 `CREATE TABLE`s, i.e. not a populated SQLite DB but **a `.sql` dump**.
- **Row data** is in `live_ram_<TABLE>.jsonl` files, extracted from RAM. `pcache_*.jsonl` is partial.
- `RiseOnline_InZone_*.sqlite` is **corrupt/stale**, `pakchunk0-game-decrypted.sqlite` is **empty**.

The import job is essentially "**interpret the SQL schema + convert the JSONL rows into typed form + map to the new `content` schema**". Speed is secondary. Detecting and reporting dirty data (missing columns, type mismatches, unidentified tables) is primary.

### 8.2 Candidates

| Crate | Latest version (date) | Note |
|---|---|---|
| **rusqlite** | **0.43.0 (2026-11-15)**, MSRV 1.89 | The `bundled` feature compiles SQLite from source (MSVC on Windows, gcc on Linux), with no system dependency. Running the `.sql` dump into an `:memory:` DB with `execute_batch` and reading the schema with `PRAGMA table_info`/`foreign_key_list` using **SQLite's own parser** is the most robust way. If needed, the JSONL can also be loaded into this DB for preliminary analysis with SQL. |
| sqlx-sqlite | 0.9.1 | An alternative if sqlx is already in use. But the import tool is a synchronous, one-off CLI. rusqlite is simpler and does not require async. |
| sqlparser (Apache DataFusion) | 0.64.0 (2026-11-09) | SQL AST with a SQLite dialect. Used if the schema needs to be analyzed or transformed without running it in SQLite. Not the first choice. |
| **serde_json** | 1.0.154 (2026-10-11) | `BufRead::lines()` + `from_str` per line, or `StreamDeserializer`. `serde_path_to_error` 0.1.20 gives the error location (line + field path). |
| simd-json | 0.19.0 (2026-10-27), MSRV 1.88 | 2–4x parse speed, but requires a mutable copy of the input. serde compatibility is not complete. |
| sonic-rs | 0.5.12 (2026-11-19) | Very fast, but depends on SIMD (x86_64/aarch64). Unnecessary for this job. |
| serde-jsonlines | 0.7.0 (2025-01) | A small convenience crate. Not needed. |

### 8.3 Recommendation
- **`ro-import` CLI** (synchronous, parallel per file with `rayon`). Flow:
  1. Schema: rusqlite `bundled` + `:memory:`.
  2. Rows: first read as `serde_json::Value` with `serde_json`, then converted into typed structs with a per-table **explicit conversion layer**. Examples: `nZoneNo` → `zone_id: i32`, controlled conversion of ints that arrived as floats, reporting of missing ITEMEXT tables.
  3. Errors are collected with file, line and column info; no "stop at the first error".
  4. Written to Postgres inside a **single transaction** with per-table `UNNEST` batches or `COPY`. The acceptance criterion check "source row count = target row count" is done within the same transaction.
- If the RAM dump contains non-standard JSON values such as `NaN`/`Infinity`, serde_json rejects them. In that case the extraction script needs to be fixed or a pre-cleaning step is needed (the json5 parser accepts `NaN`/`Infinity` but is slow). Should be measured on the first import attempt.
- simd-json and sonic-rs **should not be added**: the data volume (largest dump 44 MB, ~12k small files in total) is processed in seconds with serde_json.

### 8.4 Sources
- https://crates.io/crates/rusqlite · https://crates.io/crates/sqlparser · https://crates.io/crates/serde_json · https://crates.io/crates/serde_path_to_error · https://crates.io/crates/simd-json · https://crates.io/crates/sonic-rs

---

## 9. General Serialization

### 9.1 Candidates

| Crate | Latest version (date) | Maintenance | Note |
|---|---|---|---|
| **serde** + serde_json | 1.0.154 | Standard | Admin API, config, catalog, import |
| **bitcode** | 0.6.9 (2025-12-18) | Active (last commit 2026-06) | In rust_serialization_benchmark (2026-11-05 update), **1st in size on 4 out of 4 datasets** and near the top in speed. The format is not stable across versions, so it is suitable for a cache, not for a persistent archive. |
| **rkyv** | 0.8.18 (2026-08-05) | Active | Zero-copy (direct access from mmap). At the top of deserialize benchmarks. The API is complex and duplicates types with the `Archive` derive. |
| **postcard** | 1.2.0 (2026-11-21), 2.0.0-rc.2 | Active | Stable and documented wire format, compact. A safe choice for a persistent binary format. |
| wincode | 0.6.3 (2026-10-13) | Active (anza) | bincode-compatible, fast. One of the candidates to succeed bincode. |
| **bincode** | **3.0.0 (2025-12-16) = tombstone** | **Stopped** | README: development stopped due to a harassment incident; 3.0.0 is a deliberately non-compiling release. wincode, postcard and rkyv are recommended as alternatives. **Should not be used** (should also be monitored in transitive dependencies with `cargo-deny`). |
| musli / speedy | 0.2.1 / 0.8.7 (2024) | Niche | Not needed |

### 9.2 Recommendation
- **No additional format for now.** Content is loaded from Postgres at boot (a few tens of thousands of rows, under a second), and the reload command uses the same path.
- If profiling shows a need:
  - `bitcode` for a **content snapshot cache** (speeding up boot, DB-less test fixtures). The format version and catalog/schema hash are written to the file header, and it is regenerated on mismatch.
  - `postcard` 1.x if a **persistent binary file portable across versions** is needed.
- Game state snapshots (crash recovery) are Postgres's job. Keeping them in a separate binary format increases consistency risk.

### 9.3 Sources
- https://github.com/djkoloski/rust_serialization_benchmark · https://docs.rs/crate/bincode/3.0.0 · https://crates.io/crates/bitcode · https://crates.io/crates/rkyv · https://crates.io/crates/postcard · https://crates.io/crates/wincode

---

## 10. OS Notes (Windows dev / Linux production)

| Component | Windows 11 (dev) | Linux (production) |
|---|---|---|
| libz-sys `static` + `stock-zlib` | Compiled from source with MSVC (verified on this machine) | Compiled from source with gcc/clang. **Must not link dynamically to the system zlib (possibly zlib-ng-compat).** The `LIBZ_SYS_STATIC` env should be fixed in CI. |
| rusqlite `bundled` | MSVC | gcc. The import tool may not be needed in production. |
| libdeflate-sys | **Could not be built** (VS 18 / MSVC 14.52, C11 atomics error) | Not in the recommendation anyway |
| sqlx / tokio-postgres | Local PG19 (TCP) | Unix socket possible on the same host. SCRAM-SHA-256 mandatory (MD5 gives a warning in PG19). |
| jsonwebtoken `rust_crypto` | Pure Rust | Pure Rust |
| argon2 | Pure Rust | Pure Rust |
| cornucopia codegen (Plan B) | Local PG19 | PG container in CI |

---

## Decisions for the user

1. **Postgres driver:** Recommendation is **sqlx 0.9.1**, with tokio-postgres + deadpool + cornucopia 1.0 kept ready as Plan B. To be evaluated: is sqlx's governance change (LaunchBadge → transact-rs) acceptable, or should we start with cornucopia, which better fits the codegen philosophy?
2. **K14 revision (codegen):** Is the recommendation of a **committed generator (`ro-codegen`) + CI `--check`** instead of `build.rs` approved? Is direct impl generation instead of a proc-macro for replication accepted?
3. **Catalog format:** TOML (recommended) or RON? Config loader confique (recommended) or figment?
4. **Opcode 0x04 deflate parameters:** The following should be extracted from the `zlib-deflate-1.3.1.js` usage in Node and confirmed: level, windowBits/raw, memLevel, strategy, dictionary, **whether the stream is persistent across packets**, flush mode. These determine the `ro-zlib` design and the memory plan (~1.3 GB for 5k connections with a persistent stream).
5. **zlib source policy:** Recommendation is current **libz-sys (stock zlib 1.4, exact match with 1.3.1 in the experiment) + golden tests + startup self-check**, with vendored 1.3.1 (`Z_PREFIX`) if it breaks. The alternative is maximum isolation with vendored 1.3.1 from the start. Which is preferred?
6. **lz4's role:** Does the server compress with lz4, or only decompress? Is byte-exact required? (If not, lz4_flex; if so, C `lz4`.)
7. **JWT byte layout:** Will the tokens in login responses be compared byte by byte in golden tests, and does the client process the header as a string? (If yes, hand-written HS256; if no, jsonwebtoken.) Also, should the jsonwebtoken backend be `rust_crypto`, or `aws_lc_rs` shared with the network layer?
8. **Password flow:** Does the client send the raw password or a derived value (`pre-login-secret-algo`)? Will existing or legacy account hashes be migrated? What should the Argon2id parameters and the login concurrency limit be?
9. **How migrations run in production:** Automatically at boot, or only via `--migrate`/an admin command (recommendation: the latter)? Should Atlas (community) be added as a dev tool?
10. **Snapshot/cache format:** Not adding one for now is recommended. If a content cache is wanted later, bitcode; if a persistent format is needed, postcard.
