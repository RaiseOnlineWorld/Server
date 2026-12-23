# Code and Architecture Rules

These rules are binding for **everyone** who writes code in the project: the main Claude session, every subagent, every reviewer, and humans.

**Order of precedence:**
1. Decision log (`docs/brainstorm/2026-12-06-decision-log.md`, K-decisions)
2. Spec (`docs/superpowers/specs/2026-12-06-rust-server-design.md`)
3. This document
4. General Rust guidelines (Rust API Guidelines, clippy)

If you see a conflict, change the lower-precedence one or stop and ask. Never silently break any rule.

Rules are numbered in the form `R-<area>-<no>`. In reviews and commit messages they are referred to by their number (e.g. "R-PROTO-1 violation").

Rules marked **(B)** are Claude's proposals; the user can change them.

---

## 1. Protocol rules (opcode, sub-opcode, RPC, replicated field)

**R-PROTO-1 — A field whose meaning is unresolved is not coded.** Before an opcode, sub-opcode, RPC parameter or replicated field is implemented, the following must be established in the catalog for each of its fields:
- What it means (a meaningful name)
- Its type
- Its unit (ms, uu, percent, count…)
- Its valid range
- Which game data it is filled from, or which game data it is written to

Names such as `unknown_3`, `field7`, `val`, `data`, `flag2`, `tmp` are **forbidden**.

**R-PROTO-2 — No guessing on an unknown field; stop.** If a field's meaning is unknown, it is resolved in this order:
1. Authoritative sources: `docs/brainstorm/authoritative-source-map.md`, `tcp-field-matrix`, `rpc-value-matrix`, `class-net-field-tables`
2. The Node peer session (`rizeonlinenodejs`)
3. pcap / dump / SDK header inspection

If these do not resolve it, work stops and the matter is brought to the user. The field is written to the gap list.

**R-PROTO-3 — Truly meaningless fields are marked with evidence.** If a field is proven to be padding or reserved (the client never reads it, it is always constant), it is written with the name `reserved_<position>`. The evidence is stated in the `source` field of the catalog entry. If there is no evidence, R-PROTO-2 applies.

**R-PROTO-4 — Catalog first, then code.** Every message and field is first written under `catalog/` with `source` and `status` fields, then `ro-codegen generate` is run. Generated code (`crates/ro-protocol/src/generated/`, `docs/protocol/`) is **not edited by hand**. No commit is made until `ro-codegen check` is clean.

**R-PROTO-5 — No magic numbers.** Opcodes, sub-opcodes, enum values, ports, bit widths and handles are not written as literals in production code. All of them come from generated constants or enums, or from config. This rule does not apply to tests and catalog files.

**R-PROTO-6 — Encoding lives in the entity (K24).** The packet body is written by the relevant entity with its own method (`player.write_self_state(&mut pkt)`). Assembling bytes by hand in a handler, a system or the transport layer is forbidden. Framing, cipher and sending are the transport layer's job.

**R-PROTO-7 — Decode never panics and never trusts the client.** For every value coming from the client, the following are checked:
- Length and buffer bounds
- Enum validity
- Numeric range
- Game rules (range, cooldown, ownership)

Invalid input returns `Result::Err`. As a result, a violation record is logged (R-SEC-3) and the packet is dropped. Malformed input never brings down the server under any condition.

**R-PROTO-8 — Tests for every message.** Three tests are written for every implemented message:
- **Golden test:** byte-exact comparison if it has a counterpart in a pcap
- **Round-trip:** decode → encode → same bytes
- **Malformed input:** short buffer, out-of-range value, invalid enum; these must produce an error, not a panic

**R-PROTO-9 — No replay.** Production code contains no packets, blobs or hex strings copied from pcaps. If a constant is unavoidable, it is written to `catalog/udp/constants.toml` with a `source`.

**R-PROTO-10 — One-to-one with official Rise (K33).** Values and formulas come from observation. A `status = guessed` value may be used, but it is listed at phase acceptance and the user approves it. When a guess is made, this is clearly marked; it is never silently coded.

**R-PROTO-11 — Build-specific values live in the build layer (K36).** Values such as the export checksum, the NetGUID base and RepLayout handles are kept under `catalog/builds/<build>/`, not in the base layer.

## 2. Architecture rules (from the spec, inviolable)

**R-ARCH-1 — The tick does not block.** Inside an instance tick there is no `await`, no DB, file or network wait, and no lock wait. The incoming queue is read with `try_recv`, and the outgoing queue is written with `try_send`. Heavy work is sent to `spawn_blocking`, and its result comes back as a message (spec §9.3, §10).

**R-ARCH-2 — State changes only in the apply phase.** Systems (movement, combat, AI, event, Lua) run read-only and produce `Effect`s. Only the apply phase changes state (spec §9.3).

**R-ARCH-3 — No shared mutable state.** Communication between instances and between World ↔ instance happens only via messages. Static content is shared read-only via `Arc`; reload is done with `arc-swap` and read once at the start of the tick (spec §10).

**R-ARCH-4 — `Unit` is canonical.** Game logic reads and writes `Unit` and entity fields. The generated replicated struct is their projection: it is updated only in the apply phase, and systems do not read it (spec §9.4).

**R-ARCH-5 — The dependency direction is one-way.** Rules:
- `ro-util ← ro-bitstream ← ro-protocol ← ro-net-*`
- `ro-zlib ← ro-net-tcp`; `ro-zlib ← ro-protocol` (K58: the catalog field type `zlib_message` is decoded inside `decode_tcp`)
- `ro-db ← ro-content ← ro-game ← ro-script`
- `ro-protocol ← ro-content` (the catalog enums of the content model: race, nation, class, zone and room types)
- `ro-net-*` does not know game types.
- `ro-login` does not import `ro-game`.
- Only `ro-server` ties everything together (spec §7.1).

**R-ARCH-6 — The server is authoritative.** Damage, position, speed, inventory, money and time are computed on the server. Timestamps sent by the client are not trusted; the server clock is used for measuring durations (spec §13).

**R-ARCH-7 — Anti-dupe rules (spec §11.4):**
- Lock first, apply after commit.
- Per-character write order is preserved.
- There is a barrier on handover between instances.
- The serial generator is persistent.
- Transactions are not merged and not skipped.

**R-ARCH-8 — Determinism.** The clock (`ro_util::Clock`), RNG, nonce and NetGUID allocation are injected. Production code does not call `SystemTime::now()`, `Instant::now()` or `rand::thread_rng()` directly; these are used only inside `SystemClock` and the RNG provider (spec §15).

**R-ARCH-9 — Ports and addresses come from the game-server tables (K116, amending "from config").** Every listen address, advertised address and port is a row of `game.game_server` and its listener and zone endpoint tables; the config's `server_id` selects the row, and the config keeps only the database connection, the admin listener (always loopback, R-SEC-2) and non-network tunables. There is no "just in case" port list and no port sweep (spec §4).

**R-ARCH-10 — A panic does not bring down the server (K41).** A panic counts as a bug, but on its own it must not kill the process:
- World monitors instance tasks via `JoinHandle`.
- If a panic occurs, World logs it at `error` level, closes the instance and disconnects the players.
- The players' last saved state remains in the DB.

**R-ARCH-11 — Lua only produces Effects.** Script APIs do not change state directly. The cost of every API function is bounded; no loop or query that could lengthen the tick is exposed (spec §12).

## 3. Security rules

**R-SEC-1 — Secrets are not in code or logs.** The following do not go into source code, config files, logs or test fixtures: passwords, JWT secret, session key, token, the contents of `captures/session-keys-*`. Secret values come via env (`RO_*`).
- Exception (K47): constants compiled identically into every client (for example the JWT signing literal of the login flow and the fixed key of the 0x78 nonce frame) are protocol constants, not secrets; they may be stored in the catalog with their address as provenance.

**R-SEC-2 — Admin only on loopback.** Binding outside loopback requires a token and a CIDR (spec §14).

**R-SEC-3 — Violations are recorded with a type.** Suspected cheating or invalid input is recorded with `ViolationKind` + severity + context. It is not silently corrected and passed over (spec §13).

**R-SEC-4 — Client-controlled keys.** String keys determined by the client (name, chat channel, etc.) are kept in a HashMap with SipHash (the std default). foldhash is used elsewhere.

## 4. Rust coding standards

**R-RUST-1 — Formatting and lint:**
- `cargo fmt` is applied.
- `cargo clippy --workspace --all-targets -- -D warnings` must be clean.
- Workspace lints (`[workspace.lints]`):
  - `unsafe_code = "deny"` (exception: R-RUST-9)
  - `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::todo`, `clippy::dbg_macro`, `clippy::print_stdout`: `deny` in production code, `allow` in tests
  - `clippy::indexing_slicing`: `deny` in decoder modules
  - `clippy::cast_possible_truncation`, `clippy::cast_sign_loss`: `deny`

**R-RUST-2 — Error handling:**
- Library crates use typed errors with `thiserror`. `anyhow` is used only in binaries (`ro-server`, `tools/*`).
- `unwrap()` is forbidden.
- `expect()` is used only for provable invariants; its message explains why ("slotmap key was obtained in the same tick").
- Errors are propagated upward with context (`?`), not swallowed.

**R-RUST-3 — Integer safety:**
- `checked_*` / `saturating_*` are used in money, exp, HP, item count and stat calculations. In these areas, overflow is a dupe or exploit vector.
- `overflow-checks = true` is enabled in the release profile (K41).
- `TryFrom` is used instead of narrowing `as` casts.
- Money and large numbers are `i64` (even if they are `FString` in the SDK, spec §11.3).

**R-RUST-4 — Types carry meaning:**
- IDs and quantities are newtypes: `CharacterId`, `ItemId`, `ItemSerial`, `Gold`, `Exp`, `NetGuid`, `ZonePort`…
- Discrete values are enums (generated or handwritten).
- Units appear in the type or the name: `cooldown_ms`, `range_uu`, `bonus_pct`.
- Where documents say "f32 coordinate", glam `Vec3` is used.
- Floats are not used for money.

**R-RUST-5 — Naming (Rust API Guidelines):**
- Types are `UpperCamelCase`, functions and variables `snake_case`, constants `SCREAMING_SNAKE_CASE`.
- Getters have no `get_` prefix.
- Conversion methods follow the `as_` / `to_` / `into_` convention.
- Meaningful lifetime names are used (`'pkt`, `'src`).
- No abbreviations; the Hungarian prefixes in HDKO/KO (`sz`, `by`, `sh`, `n`) are not carried over to Rust.
- All in-code names are in English.

**R-RUST-6 — Async and concurrency:**
- No blocking calls are made inside async code; argon2 hashing, large file reads and compression loops go to `spawn_blocking`.
- Locks are not held across an `await` point.
- Channels are bounded.
- If a lock is used, std `Mutex`/`RwLock` is chosen (spec §6.4); the lock order is written in the module documentation.
- Atomics are used for simple counters and flags.

**R-RUST-7 — Hot path performance:**
- No unnecessary per-packet allocation; buffers are reused, and `Vec::with_capacity` is preferred.
- No `String` formatting inside the tick; log fields are given in structured form.
- Optimization is driven by measurement: no "optimization" commit is made without a criterion benchmark or a Tracy capture.

**R-RUST-8 — Logging and metrics:**
- Logs are written only with `tracing`; `println!` and `dbg!` are not used.
- Log fields are structured: `instance_id`, `session_id`, `character_id`, `opcode`.
- Levels:
  - `error`: a bug or a risk of data loss
  - `warn`: a violation or unexpected client behavior
  - `info`: lifecycle events
  - `debug`/`trace`: packet detail
- Metric names start with the `ro_` prefix (`ro_tick_duration_seconds`, `ro_violations_total{kind=…}`).
- Line pattern, subsystem prefixes, console/file/ring outputs and the boot banner: section 8 (R-LOG-1..9, K95).

**R-RUST-9 — `unsafe`:**
- Used only in FFI and platform syscall wrappers: `ro-zlib` and, later, Linux `recvmmsg`/`sendmmsg`.
- Every `unsafe` block has a `// SAFETY:` comment above it explaining what is guaranteed.
- `#![deny(unsafe_op_in_unsafe_fn)]` is enabled in these crates.

**R-RUST-10 — Dependencies:**
- Versions are defined only in `[workspace.dependencies]`.
- The rationale for adding a new dependency is written in the commit message.
- `cargo deny check` must be clean; zlib-ng and zlib-rs are forbidden.
- Going outside the selection in spec §6.4 (e.g. another runtime or HTTP framework) requires user approval.

**R-RUST-11 — Documentation and comments:**
- Every `pub` item has a `///` doc comment; generated code is the exception.
- The module's responsibility is written at the top of the module with `//!`.
- Comments explain the "why", not the "what".
- Protocol-related code references the catalog entry or the source (e.g. `// catalog: tcp/opcodes/login.toml#0x01`).
- Code comments and all project documents (`docs/`, `CLAUDE.md`) are in English (K41, K42).

**R-RUST-12 — File and module size.** Each file has a single responsibility. A handwritten file that exceeds ~500 lines needs to be split (generated code excluded). No "does everything" file is written; Node's 364 KB `zone-udp-server.js` is not repeated.

## 5. Testing rules

**R-TEST-1 — TDD.** The failing test is written first, then the code. Before a bug is fixed, a test that catches it is written.

**R-TEST-2 — No soft-skip.**
- A test whose precondition is missing (no DB, no fixture) goes **red**; it is not silently skipped.
- Long tests are marked with `#[ignore = "<reason>"]`, and the acceptance script runs them.

**R-TEST-3 — Vacuum protection.** A golden or corpus test reports how many samples it compared, and goes red if that is below the lower bound (`ro_pcap::assert_non_vacuous`).

**R-TEST-4 — No arbitrary tolerance.** No "approximate" threshold is added to byte-exact tests. If there is a difference, the catalog or the code is fixed. A fixture is not changed to make a test pass.

**R-TEST-5 — Parity tests (K33).** Deterministic values match the official values exactly. For statistical values, the sample size and threshold are written down before data is collected, and the user approves them.

**R-TEST-6 — Test names describe behavior.** Good: `reimport_does_not_delete_referenced_rows`. Bad: `test1`.

## 6. Data and DB rules

**R-DATA-1 — Naming and meaning:**
- Table and column names are English snake_case (K17).
- The original Rise/KO name is kept in the mapping file and in `COMMENT ON COLUMN`.
- A column's meaning and unit are not changed (K33).

**R-DATA-2 — Cascading delete is forbidden.** `game` → `content` foreign keys are never `ON DELETE CASCADE`.

**R-DATA-3 — Raw SQL and migrations:**
- Queries are checked at compile time with `sqlx::query!` / `query_as!` (K81): every fixed-text SELECT/INSERT/UPDATE/DELETE,
  tools included. Runtime `sqlx::query` only for SQL built from mappings or identifiers, lock and transaction-control
  statements, and tests.
- An applied migration file is not changed; a new migration is written for the fix.

**R-DATA-4 — Separation of imported and server-owned data.**
- Tables imported from the client are not edited by hand.
- Server-owned tables are not touched by the import tool.
- Overrides are kept in separate tables (spec §11.1.1).

**R-DATA-5 — Tables without row data** are proposed table by table in the relevant phase and filled with user approval (K27).

**R-DATA-6 — Base source Rise, HDKO as inspiration (K40).** The meaning and values of tables and columns come only from Rise sources: original structs, DataTables, SQLite, pcaps, enums. HDKO only provides ideas for server-side structures that have no counterpart in Rise. A value that comes from HDKO is marked `guessed` and stays that way until it is verified by observation.

## 7. Process rules (including agents)

**R-PROC-1 — Every subagent prompt contains (and R-PROC-7/R-PROC-8 apply to every subagent):**
1. The path of this document and the statement "compliance with these rules is mandatory"
2. The decision log and spec paths
3. The full text of the plan task being implemented

Reviewers use the checklist in R-PROC-4.

**R-PROC-2 — Fidelity to the plan.**
- The files, names and signatures in the plan are used.
- If deviating from the plan is necessary, the rationale is written first. A deviation that affects the spec or a K-decision is put to the user as a question.

**R-PROC-3 — Commit:**
- Commits are small, single-purpose and conventional (`feat(net-ue): …`).
- `scripts/ci.ps1` (or `ci.sh`) must be green before committing.
- A `Co-Authored-By` line is added at the end of the message.
- `tmp/`, `data/builds/*` snapshots and `.env` are not committed.

**R-PROC-4 — Review checklist.** Every review answers the following questions:
- [ ] Is there a field whose meaning is unresolved? (R-PROTO-1/2)
- [ ] Is there a magic number? (R-PROTO-5)
- [ ] Is there hand-edited generated code? Is `check` clean? (R-PROTO-4)
- [ ] Is there `unwrap`, `panic` or indexing in the decode path? (R-PROTO-7, R-RUST-1)
- [ ] Is there an `await` or a blocking call inside the tick? Do state changes happen only in apply? (R-ARCH-1/2)
- [ ] Is checked/saturating arithmetic used in money, exp and HP calculations? (R-RUST-3)
- [ ] Is there a replay blob? (R-PROTO-9)
- [ ] Did the tests go from red to green? Is there vacuum and soft-skip protection? (R-TEST-1/2/3)
- [ ] Is there secret information in the logs? (R-SEC-1)
- [ ] Is the dependency direction preserved? (R-ARCH-5)

**R-PROC-5 — Documentation:**
- Every new document is added with one line to the `docs/README.md` index; the README is only an index.
- New user decisions are added to the decision log with a K-number.

**R-PROC-6 — Node (K38).** When the Rust server starts running, the Node server is shut down. The two do not listen on the same ports at the same time. Node's files and data remain as a readable reference; no development is done on Node code (K2). Asking the Node peer session questions is allowed.


**R-PROC-7 — Questions go through the tool (K43).** Every question to the user and every approval request (table-group designs, gap list, spike checkpoints, phase acceptance, any choice the plan leaves to the user) is asked with the **AskUserQuestion** tool, never as plain text at the end of a message. Subagents do not ask the user directly: they report the question to the coordinating session, which asks it with the tool.

**R-PROC-8 — Use the knowledge graph first.** The repo has a graphify graph in `graphify-out/`. Before grepping or reading raw files for a question about the project, query it (`graphify query "<question>"`; for code once it exists: `graphify def/callers/callees/chain/importers/tests/outline`; `graphify section "<heading>"` for a Markdown section). Read raw files only for the lines the graph points to. After changing docs or code, update the graph (`graphify update .` for code; `/graphify . --update` for docs). R-PROC-1 subagent prompts include this rule.

## 8. Logging and console output (K95)

The server adopts the logging and console standard of the HDKO server (`C:/ko/hdko/Server/core/util/Log.h/.cpp`, K95). Implementation: `crates/ro-server/src/logging/`; operator guide: `docs/tools/logging.md`. R-RUST-8 (only `tracing`, structured fields, level meanings) still applies.

**R-LOG-1 — The human line pattern.** Console, ring and the development log file use one pattern:
`[YYYY-MM-DD HH:MM:SS.mmm] [level] [thread] subsystem: message key=value … [span{fields} > span{fields}]`
- Local wall-clock time with milliseconds; the level name is coloured only when the output is a terminal (error bold red, warn bold yellow, info green, debug cyan, trace white).
- `thread` is the thread name (`main`, `ro-admin`, …) or `t<id>` for an unnamed thread.
- Fields follow the message as `key=value`; enclosing spans are listed at the end.

**R-LOG-2 — Levels.** Names `trace`, `debug`, `info`, `warn`, `error`; their meaning is R-RUST-8. The minimum level comes from `log.level` in the configuration and applies to every output.

**R-LOG-3 — Subsystem prefixes.** Every line names its subsystem. The one list is `logging::subsystem` (`ALL`, `CRATES`):

| Prefix | Covers |
|---|---|
| `boot` | process start, config, checks, banner (`ro-server` by default) |
| `shutdown` | the shutdown sequence and its steps |
| `admin` | admin API (`ro-admin`) |
| `db` | database, migrations, repositories (`ro-db`) |
| `content` | static content loaded at boot (`ro-content`) |
| `login` | login HTTP API (`ro-login`) |
| `zone` | game instances, tick, world (`ro-game`) |
| `tcp` | zone TCP connection (`ro-net-tcp`) |
| `udp` | UE UDP packet layer and replication (`ro-net-ue`, `ro-bitstream`) |
| `proto` | generated protocol code (`ro-protocol`) |
| `script` | Lua (`ro-script`) |
| `social` | side services (`ro-social`) |
| `zlib` | zlib wrapper (`ro-zlib`) |
| `util` | shared helpers (`ro-util`) |

- The prefix comes from the `tracing` target: a call site inside a crate gets its crate's prefix automatically; a different subsystem is named with `target: subsystem::<NAME>` (e.g. `tracing::info!(target: subsystem::SHUTDOWN, "closing the database pool")`). The message text never repeats the prefix.
- A crate outside the workspace prints its crate root (`sqlx:`, `hyper:`).
- A new workspace crate gets a row in `CRATES` in the same commit; a unit test fails while a crate under `crates/` has none.

**R-LOG-4 — Console and file.**
- Console: stdout, human pattern, on unless `log.console = false` (service setups that only want the file).
- File: `log.dir/ro-server.log.<YYYY-MM-DD>`, rotated daily, `log.max_files` files kept (0 = all). Format `log.file_format`: `json` (default, **required in production**; the config loader rejects anything else) or `human` (development only).
- JSON line: `{"ts":"<RFC 3339 local time with ms and offset>","level":"…","thread":"…","subsystem":"…","msg":"…","fields":{…}[,"spans":[{"name":"…","fields":"…"}]]}`. The message is stored without the prefix; `subsystem` carries it.

**R-LOG-5 — Ring and `/logs/tail`.**
- The last `log.ring_lines` lines (default 1000, 0 = off, at most 100 000) are kept in memory in the human pattern without colour.
- The admin API serves them as `GET /logs/tail?n=` → `{"enabled":true,"count":k,"lines":[oldest … newest]}`; `n` defaults to 200 and is capped at 5000; a non-numeric `n` is 400; without a ring the answer is `{"enabled":false,"count":0,"lines":[]}`.
- Loopback peers only: every other peer gets 403, even inside the CIDR allow-list and with a valid token.

**R-LOG-6 — Banner and shutdown steps.** After a successful boot the server logs `boot: ro-server running (mode=<mode>, config=<path>). Ctrl+C to stop.` Shutdown logs each step under `shutdown:` (signal received, shutdown requested, stopping the admin API, closing the database pool, …, `shutdown complete`). New shutdown steps (persistence drain, zone close) log their own line.

**R-LOG-7 — Message style.** Messages are short, static, lower-case English text; variable data goes into structured fields (`instance_id = %id`), never into the message with `format!`. Inside the tick this is mandatory (R-RUST-7); outside it, formatting the message is allowed only for one-off lines such as the banner. A fatal boot error is logged before the process exits whenever logging is already installed.

**R-LOG-8 — Secrets.** No password, token, session key, JWT secret or full database URL appears in a message, a field or a span (R-SEC-1). Configuration values that hold secrets are `Secret` (Debug prints `<redacted>`), and the admin token's Debug is redacted too; log them only through these types. The ring and `/logs/tail` serve the same lines, so this rule covers them as well.

**R-LOG-9 — UTF-8 console.** Rust's standard library writes to a Windows console with `WriteConsoleW` and reads it with `ReadConsoleW`, so UTF-8 text shows correctly whatever the console code page is; redirected output gets the UTF-8 bytes unchanged. The server therefore does not change the code page (`SetConsoleOutputCP` would need `unsafe`, which R-RUST-9 does not allow here). On Windows the console is switched to virtual-terminal mode for colour; when that fails the level is printed without colour.
