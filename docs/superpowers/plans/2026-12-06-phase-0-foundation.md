# Phase 0 — Foundation: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Set up everything needed before starting Phase 1: protocol catalog and codegen, redesigned and imported Postgres schemas, UE bit/zlib core, golden test infrastructure, admin API and server boot skeleton.

**Architecture:** Cargo workspace (`crates/ro-*`, `tools/ro-*`). `ro-protocol` and `docs/protocol/` are generated from the catalog TOML files with `ro-codegen`. Data is loaded into the `content` schema with `ro-import` from the `data/builds/<build>/` snapshot produced by the external pipeline. The source of truth (test oracle) for the Rust implementations is the test vectors exported from the Node prototype and the pcap fixtures.

**Tech Stack:** Rust 1.100 (edition 2024), tokio 1.53 LTS, axum 0.8, sqlx 0.9 (Postgres), libz-sys (static, stock-zlib, libc), toml + toml_edit, schemars, confique, quote + prettyplease, insta, proptest, cargo-nextest, cargo-deny, tracing, metrics + metrics-exporter-prometheus, rusqlite (bundled), serde_json + serde_path_to_error.

**Spec:** `docs/superpowers/specs/2026-12-06-rust-server-design.md` (§17 Phase 0 table: 0.1–0.11). Decisions: `docs/brainstorm/2026-12-06-decision-log.md`. Sources: `docs/brainstorm/authoritative-source-map.md` (especially §1, §9a, §9c), `docs/data/live-ram-tables.md`, **`docs/data/db-design-sources.md` (base source is Rise; HDKO is only inspiration, K40)**.

## Global Constraints

- **The rule set is binding:** `docs/rules/code-and-architecture-rules.md` (K39). Every task's implementer and reviewer reads this document. Subagent prompts include the document's path, the decision log, the spec and the task text (R-PROC-1). Reviews are done with the R-PROC-4 checklist.
- Toolchain `1.100.1`, pinned with `rust-toolchain.toml`; edition 2024; workspace `resolver = "3"`.
- Code builds and passes tests on Windows 11 (dev) and Linux (prod). Platform-specific code is behind `cfg`, with both paths present.
- A Clippy warning is an error (`-D warnings`); `cargo fmt --check` clean.
- **No replay:** no packets or blobs copied from pcap in production code. Unavoidable constants are defined only in `catalog/udp/constants.toml`, with `source`.
- `source` (string) and `status` (`verified` | `observed` | `guessed`) are mandatory in every catalog record.
- DB names are English snake_case (K17). Original Rise/KO names are kept in the mapping file.
- `game` → `content` foreign keys are never `ON DELETE CASCADE`.
- zlib only via `libz-sys`, features `static` + `stock-zlib`. `zlib-ng`, `libz-ng-sys`, `zlib-rs`, `libz-rs-sys` are banned with cargo-deny.
- Files containing live credentials (`C:\riseonlinepoc\captures\session-keys-*`) never go into any fixture, snapshot or commit.
- `data/builds/*` does not go into git; only `data/builds/<build>/manifest.toml` is committed. `tmp/` does not go into git.
- Generated code (`crates/ro-protocol/src/generated/`, `docs/protocol/`) is not edited by hand.
- Documents and code comments are in English (K42). Every new document is added to the `docs/README.md` index with one line; the README is only an index.
- Target build ID of this phase: `2026-12-04` (the client build that the RAM and dump data belong to).
- Commit message ending: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **Last byte being zero (`ZeroLastByte`):** UE drops the connection if the last byte of the packet is 0 (this happened in Node and led to a kick). `BitWriter::finish(true)` must produce a non-zero last byte for every length that falls on a byte boundary. Tested in Task 4.
2. **Windows CRLF:** with git checkout, `.toml`/`.rs` files may be CRLF; `ro-codegen --check` must not report false "drift" because of line ending differences. `.gitattributes` in Task 1, CRLF test in Task 7.
3. **Corrupt JSONL row:** a row containing a null column, a missing field or a non-UTF-8 string must not make the import panic. The error must be reported with file, line number and JSON path, and that table's transaction must be rolled back. Tested in Task 13.
4. **Catalog inconsistency:** the same opcode id in two group files, or an override in the build layer that overrides a record not present in the base, must not be silently accepted; it must give a validation error. Tested in Task 6.
5. **Admin being exposed externally:** if `admin.bind = "0.0.0.0:9130"` is given without a token or CIDR, the server must not start. Tested in Task 15.

---

## File structure (at the end of this phase)

```
Cargo.toml  rust-toolchain.toml  deny.toml  .gitattributes  clippy.toml
scripts/ci.ps1  scripts/ci.sh  scripts/phase0-acceptance.ps1
config/development.toml  config/production.toml
crates/
  ro-util/        src/{lib.rs, clock.rs, ids.rs, build.rs}
  ro-bitstream/   src/{lib.rs, writer.rs, reader.rs, error.rs}   tests/vectors.rs
  ro-zlib/        src/lib.rs                                       tests/vectors.rs
  ro-protocol/    src/{lib.rs, generated/*.rs}                     tests/tcp_roundtrip.rs
  ro-net-ue/      src/{lib.rs, nmt.rs}                             tests/nmt_golden.rs
  ro-db/          src/{lib.rs, pool.rs, migrate.rs, settings.rs}   tests/migrate.rs
  ro-admin/       src/{lib.rs, server.rs, commands.rs, guard.rs}   tests/admin.rs
  ro-server/      src/{main.rs, config.rs, logging.rs, boot.rs}    tests/boot.rs
tools/
  node-vectors/   export.mjs                     (Node; oracle vectors for the Rust tests)
  ro-codegen/     src/{lib.rs, main.rs, model/*.rs, load.rs, validate.rs, gen/*.rs, legacy/*.rs}  tests/
  ro-import/      src/{lib.rs, main.rs, snapshot.rs, mapping.rs, sync.rs, report.rs}           tests/
  ro-pcap/        src/{lib.rs, main.rs, fixture.rs}                                             tests/
catalog/  (enums/ tcp/ udp/ http/ socketio/ builds/2026-12-04/)
migrations/content/  migrations/game/
docs/data/{naming-standard.md, tables/*.md, mapping/*.toml, poi-cross-check.md}
docs/protocol/ (generated)   docs/phase-0/{gap-list.md, socketio-spike.md, acceptance-report.md}
tests/golden/2026-12-04/{vectors/*.json, tcp-frames.jsonl, nmt.jsonl}
data/builds/2026-12-04/manifest.toml (commit) + snapshot files (ignore)
```

## Task order and user checkpoints

| Workstream | Tasks | Dependency |
|---|---|---|
| A Skeleton | 1, 2 | — |
| B Bit/zlib | 3, 4, 5 | 1 |
| C Catalog/codegen | 6, 7, 8, 9, 10 | 1, 4 |
| D Data | 11, 12, 13, 14a–14g | 1; for 14x, 12 + 13 |
| E Golden | 16, 17, 18 | 4, 7, 8, 9 |
| F Service | 15, 19 | 2, 11 |
| G Verification/closure | 20, 21, 22 | all |

🧑 **User checkpoints:**
- Task 14a–14g: design approval of each table group (7 approvals).
- Task 20: running the real client for the Socket.IO spike.
- Task 21: review of the gap list.
- Task 22: Phase 0 acceptance.

---

### Task 1: Workspace, toolchain and CI script

**Rules:** R-RUST-1, R-RUST-3, R-RUST-10, R-ARCH-8, R-PROC-3 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `deny.toml`, `clippy.toml`, `.gitattributes`, `scripts/ci.ps1`, `scripts/ci.sh`
- Create: `crates/ro-util/Cargo.toml`, `crates/ro-util/src/{lib.rs,clock.rs,ids.rs,build.rs}`
- Delete: `crates/ro-util/.gitkeep`

**Interfaces:**
- Produces (`ro-util`):
  - `pub struct ClientBuild(String)` with `ClientBuild::new(&str) -> Result<ClientBuild, BuildIdError>` (allowed characters `[A-Za-z0-9._-]`, length 1–64), `as_str()`, `Display`, `serde` (transparent).
  - `pub trait Clock: Send + Sync + 'static { fn now(&self) -> std::time::Instant; fn unix_millis(&self) -> i64; }` + `SystemClock` + `ManualClock { fn advance(&self, d: Duration) }`
  - `pub struct AccountId(pub i64)`, `pub struct CharacterId(pub i64)`: `Copy`, `Eq`, `Hash`, `serde`.

- [ ] **Step 1: Installations**

Run: `cargo install cargo-nextest cargo-deny --locked`
Expected: `cargo nextest --version` and `cargo deny --version` print a version.

- [ ] **Step 2: Write the workspace files**
  - `Cargo.toml`: `[workspace] resolver = "3"`, `members = ["crates/ro-util"]`. Every task that adds a new crate also adds it to this list; glob is not used, because empty folders with `.gitkeep` break cargo.
  - `[workspace.package]`: `edition = "2024"`, `rust-version = "1.100"`.
  - `[workspace.dependencies]`: the versions in §6.4. tokio `1.53` (features `rt-multi-thread,macros,time,net,sync,signal`), axum `0.8`, sqlx `0.9` (`runtime-tokio`, `postgres`, `macros`, `migrate`; no TLS feature since the DB is local), libz-sys `default-features = false, features = ["static","stock-zlib","libc"]`, toml, toml_edit, serde, serde_json, serde_path_to_error, thiserror, anyhow, ipnet, futures, tracing, tracing-subscriber (`json,env-filter`), tracing-appender, metrics, metrics-exporter-prometheus, confique, quote, prettyplease, syn, proc-macro2, insta, proptest, rusqlite (`bundled`), schemars, sha2, hex, clap (`derive`), jiff. Test dependencies (dev-dependencies): reqwest (`rustls-tls`, `json`), tokio-tungstenite, tempfile.
  - `rust-toolchain.toml`: `channel = "1.100.1"`, components `rustfmt, clippy`.
  - `[workspace.lints]` (R-RUST-1): `rust.unsafe_code = "deny"`. `clippy`: `unwrap_used`, `expect_used`, `panic`, `todo`, `dbg_macro`, `print_stdout`, `cast_possible_truncation`, `cast_sign_loss` → `deny`. Every crate uses `[lints] workspace = true`. In tests `#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]`; `ro-zlib` locally `allow`s `unsafe_code` (R-RUST-9).
  - `[profile.release]`: `overflow-checks = true` (R-RUST-3).
  - `.gitattributes`: `* text=auto eol=lf`, `*.bin binary`, `*.sqlite binary`, `*.pcap binary`.
  - `deny.toml`: `[bans] deny = [{ name = "libz-ng-sys" }, { name = "zlib-rs" }, { name = "libz-rs-sys" }]`, license allow-list (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0).

- [ ] **Step 3: Write the `ro-util` tests** (`#[cfg(test)]` inside `crates/ro-util/src/build.rs`)

```rust
#[test] fn client_build_accepts_date_id() { assert_eq!(ClientBuild::new("2026-12-04").unwrap().as_str(), "2026-12-04"); }
#[test] fn client_build_rejects_bad_chars() { assert!(ClientBuild::new("2026/12/04").is_err()); assert!(ClientBuild::new("").is_err()); }
#[test] fn manual_clock_advances() { let c = ManualClock::new(1_000); c.advance(Duration::from_millis(250)); assert_eq!(c.unix_millis(), 1_250); }
```

- [ ] **Step 4: Run the test, see it red** — Run: `cargo nextest run -p ro-util` → compile error (types missing).
- [ ] **Step 5: Write `ClientBuild`, `Clock`, `SystemClock`, `ManualClock` (internal state `AtomicI64` + starting `Instant`), and the id types.**
- [ ] **Step 6: Write `scripts/ci.ps1` and `scripts/ci.sh`.** Both run in the same order:
  1. `cargo fmt --all --check`
  2. `cargo clippy --workspace --all-targets -- -D warnings`
  3. `cargo nextest run --workspace`
  4. `cargo deny check`
  5. if the `ro-codegen` crate exists, `cargo run -p ro-codegen -- check`

  Stops at the first error exit.
- [ ] **Step 7: Verify** — Run: `./scripts/ci.ps1` → Expected: all steps green.
- [ ] **Step 8: Commit** — `git add -A && git commit -m "build: workspace, toolchain, CI script and ro-util"`

---

### Task 2: `ro-server` skeleton — config and logging

**Rules:** R-RUST-2, R-RUST-8, R-ARCH-9, R-SEC-1 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `crates/ro-server/{Cargo.toml, src/main.rs, src/config.rs, src/logging.rs}`, `config/development.toml`, `config/production.toml`
- Test: `crates/ro-server/tests/config.rs`

**Interfaces:**
- Consumes: `ro_util::ClientBuild`
- Produces:
  - `pub struct Config` (confique `#[derive(Config)]`) — fields:
    - `client_build: ClientBuild`
    - `mode: Mode` (`Development` | `Production`)
    - `db.url: String` (env `RO_DB_URL`)
    - `admin.bind: SocketAddr` (default `127.0.0.1:9130`)
    - `admin.token: Option<String>` (env `RO_ADMIN_TOKEN`)
    - `admin.allowed_cidrs: Vec<String>`
    - `log.dir: PathBuf`
    - `log.level: String` (default `info`)
    - `tick_hz: u32` (default `20`)
  - `pub fn load_config(path: &Path) -> anyhow::Result<Config>`
  - `pub fn init_logging(cfg: &LogConfig) -> anyhow::Result<WorkerGuard>`: JSON line format, daily rotating file (`tracing-appender`) + stderr.

- [ ] **Step 1: Write the tests**

```rust
#[test] fn development_config_parses() {
    let c = load_config(Path::new("../../config/development.toml")).unwrap();
    assert_eq!(c.client_build.as_str(), "2026-12-04"); assert_eq!(c.tick_hz, 20); assert_eq!(c.mode, Mode::Development);
    assert_eq!(c.admin.bind, "127.0.0.1:9130".parse().unwrap());
}
#[test] fn env_overrides_db_url() { /* when RO_DB_URL is set, c.db.url takes the env value */ }
#[test] fn invalid_build_id_is_rejected() { /* temporary file containing client_build = "a/b" → Err */ }
```

- [ ] **Step 2: See it red** — `cargo nextest run -p ro-server`
- [ ] **Step 3: Write `Config`, `load_config`, `init_logging` and the two config files.** In `development.toml`, `db.url = "postgres://postgres@127.0.0.1:5432/rizeonline_dev"` (no password; the full URL comes from `RO_DB_URL` in `.env`). For now `main.rs` loads the config, starts logging, logs `ro_server started client_build=…` and exits.
- [ ] **Step 4: See it green** — `cargo nextest run -p ro-server` PASS; `cargo run -p ro-server -- --config config/development.toml` → JSON log line on stderr.
- [ ] **Step 5: Commit** — `feat(server): config and JSON logging skeleton`

---

### Task 3: Oracle test vectors from Node

**Rules:** R-PROTO-9, R-SEC-1, R-TEST-3 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

The correctness of the bit and zlib implementations in Rust is measured against the output of the working Node prototype. This task generates those vectors once and puts them in the repo. Nothing is written to the Node code; the files are only read with `require`.

**Files:**
- Create: `tools/node-vectors/export.mjs`, `tools/node-vectors/README.md`
- Create (generated, committed): `tests/golden/2026-12-04/vectors/bitstream.json`, `tests/golden/2026-12-04/vectors/zlib.json`

**Interfaces:**
- Produces:
  - `bitstream.json` = `{ "build":"2026-12-04", "source":"riseonlinepoc/server/components/zone-udp-server.js BitWriter", "cases":[{ "name":String, "ops":[{ "op":"bit"|"bits"|"bytes"|"u16le"|"u32le"|"f64le"|"int_packed"|"net_guid"|"fvector_f64"|"frotator_f64"|"raw_bits", "args":[...] }], "finish_termination":bool, "hex":String, "num_bits":u32 }] }`
  - `zlib.json` = `{ "build":"2026-12-04", "source":"zlib-deflate-1.3.1.js vanillaDeflate (compress2 level 6)", "cases":[{ "name":String, "input_hex":String, "output_hex":String }] }`

- [ ] **Step 1: Write `export.mjs`.**
  - Loads the Node modules with `createRequire`: `C:/riseonlinepoc/server/components/zone-udp-server.js` → `BitWriter`, `zlib-deflate-1.3.1.js` → `vanillaDeflate`.
  - **Bit cases:**
    - Each op on its own; for `bits`, widths 1, 3, 7, 8, 13, 31, 32
    - For `int_packed`, values 0, 1, 127, 128, 16383, 16384, 2^32−1
    - For `net_guid`, 0, 1, 2, 141892
    - Mixed sequences ending at a half byte
    - `finish(true)` and `finish(false)`; lengths 7, 8, 9, 64 bits
    - At least 200 random op sequences with a seeded PRNG (`mulberry32(0x52495345)` ("RISE"))
  - **zlib cases:**
    - Empty input; 1, 100, 101, 4096, 65535 bytes; filled with zeros; seeded random
    - The inner payload of the 65 s2c frames in `C:/riseonlinepoc/tests/pcap-golden/frames.jsonl` with `proto == "TCP"` and `plain_opcode == 4`. The inner payload is obtained like this: the first 3 bytes of `plaintext_hex` (opcode + u16 length) are skipped, the rest is decompressed with Node `zlib.inflateSync`. Inflate output is unique, so Node's own zlib is safe here
    - **At least 432 cases in total.**
- [ ] **Step 2: Run** — `node tools/node-vectors/export.mjs --out tests/golden/2026-12-04/vectors` → two files are written, case counts appear on stdout (zlib ≥ 432).
- [ ] **Step 3: Check** — verify that the `captures/session-keys` content did not get into the vectors: `grep -ri "session" tests/golden` must return empty.
- [ ] **Step 4: Commit** — `test: bit and zlib oracle vectors from the Node prototype`

---

### Task 4: `ro-bitstream` — UE FBitWriter/FBitReader semantics

**Rules:** R-PROTO-7, R-RUST-1, R-RUST-3, R-TEST-1, R-TEST-3, R-TEST-4 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `crates/ro-bitstream/{Cargo.toml, src/lib.rs, src/writer.rs, src/reader.rs, src/error.rs}`
- Test: `crates/ro-bitstream/tests/vectors.rs`, `crates/ro-bitstream/tests/props.rs`

**Interfaces:**
- Produces:
  - `BitWriter` methods:
    - `new()`, `num_bits() -> usize`
    - `write_bit(bool)`, `write_bits(value: u64, n: u32)` (LSB-first, `n ≤ 64`)
    - `write_bytes(&[u8])`, `write_u16_le`, `write_u32_le`, `write_f64_le`
    - `write_int_packed(u32)`, `write_int_wrapped(value: u32, max: u32)` (UE `SerializeInt`)
    - `write_net_guid(u32)`, `write_fvector_f64(f64,f64,f64)`, `write_frotator_f64(f64,f64,f64)`
    - `write_raw_bits(&[u8], n: usize)`, `append(&BitWriter)`
    - `finish(termination_bit: bool) -> Vec<u8>`
  - `BitReader<'a>` methods:
    - `new(&'a [u8], num_bits: usize)`, `remaining() -> usize`
    - `read_bit`, `read_bits(n) -> Result<u64, BitError>`
    - `read_int_packed() -> Result<u32,_>`, `read_int_wrapped(max) -> Result<u32,_>`
    - `read_fstring(max_bytes: usize) -> Result<String,_>`, `read_fname() -> Result<FName,_>`
  - `pub enum BitError { Overrun { wanted: usize, remaining: usize }, InvalidString, ValueTooLarge }`

- [ ] **Step 1: Write the vector tests**

```rust
#[test] fn writer_matches_node_vectors() {
    let v: Vectors = load("../../tests/golden/2026-12-04/vectors/bitstream.json");
    assert!(v.cases.len() >= 200, "vacuum: {}", v.cases.len());
    for c in &v.cases { let mut w = BitWriter::new(); apply(&mut w, &c.ops);
        let out = w.finish(c.finish_termination);
        assert_eq!(hex::encode(&out), c.hex, "{}", c.name); }
}
#[test] fn finish_with_termination_never_ends_in_zero_byte() {           // Review Focus 1
    for n in [0usize, 7, 8, 15, 16, 64, 8191, 8192] { let mut w = BitWriter::new();
        for _ in 0..n { w.write_bit(false); }
        let out = w.finish(true); assert_ne!(*out.last().unwrap(), 0, "n={n}"); }
}
#[test] fn reader_overrun_is_error_not_panic() { let b = [0xFFu8]; let mut r = BitReader::new(&b, 8);
    assert!(matches!(r.read_bits(9), Err(BitError::Overrun { wanted: 9, remaining: 8 }))); }
```

`props.rs` (proptest): for a random op sequence, values are read back via `writer → reader` (int_packed, int_wrapped, bits, fstring).

- [ ] **Step 2: Red** — `cargo nextest run -p ro-bitstream`
- [ ] **Step 3: Implement.**
  - Storage is `Vec<u8>` + a bit counter; an array per bit is not used as in Node.
  - `write_int_packed`: UE5 layout; 7-bit groups, each byte `(group << 1) | continuation_bit`.
  - `write_int_wrapped`: writes bits as long as `mask < max` (UE `SerializeInt`).
  - `finish(true)`: appends a `1` bit at the end and pads with zeros to the byte boundary.
- [ ] **Step 4: Green** — `cargo nextest run -p ro-bitstream` → PASS.
- [ ] **Step 5: Commit** — `feat(bitstream): UE bit writer/reader, byte-exact with Node vectors`

---

### Task 5: `ro-zlib` — byte-exact stock zlib wrapper

**Rules:** R-RUST-9, R-RUST-10, R-TEST-4 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `crates/ro-zlib/{Cargo.toml, src/lib.rs}`; Test: `crates/ro-zlib/tests/vectors.rs`

**Interfaces:**
- Produces:
  - `pub fn compress_level6(input: &[u8]) -> Vec<u8>`: produces the same bytes as zlib `compress2(level 6)`
  - `pub fn decompress(input: &[u8], expected_len: usize) -> Result<Vec<u8>, ZlibError>`: windowBits 15; returns an error if the output length is not `expected_len`
  - `pub fn self_check() -> Result<(), ZlibError>`: compresses an embedded vector and compares; the server calls it at boot (Task 19)
  - `pub fn linked_zlib_version() -> &'static str`
  - `pub enum ZlibError { Corrupt, LengthMismatch { expected: usize, actual: usize }, SelfCheckFailed }`

- [ ] **Step 1: Write the test**

```rust
#[test] fn compress_matches_all_node_vectors() {
    let v = load("../../tests/golden/2026-12-04/vectors/zlib.json"); assert!(v.cases.len() >= 432);
    let ok = v.cases.iter().filter(|c| hex::encode(compress_level6(&unhex(&c.input_hex))) == c.output_hex).count();
    assert_eq!(ok, v.cases.len(), "byte-exact: {ok}/{}", v.cases.len());
}
#[test] fn decompress_roundtrip_and_length_check() { /* compress→decompress equal; wrong expected_len → LengthMismatch */ }
#[test] fn linked_version_is_stock_1_x() { assert!(linked_zlib_version().starts_with("1.")); assert!(!linked_zlib_version().contains("ng")); }
#[test] fn self_check_passes() { self_check().unwrap(); }
```

- [ ] **Step 2: Red** — `cargo nextest run -p ro-zlib`
- [ ] **Step 3: Implement via `libz-sys` FFI with `compress2` / `inflateInit2_` + `inflate(Z_FINISH)`.** Allocate the memory buffer with `compressBound`.
- [ ] **Step 4: Green** + `cargo deny check` → no banned crates.
- [ ] **Step 5: Commit** — `feat(zlib): stock zlib wrapper, 432+/432+ byte-exact`

---

### Task 6: Catalog model, loading, layering and validation

**Rules:** R-PROTO-1, R-PROTO-4, R-PROTO-11, R-RUST-2 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `tools/ro-codegen/{Cargo.toml, src/lib.rs, src/main.rs, src/model/{mod.rs,meta.rs,enums.rs,tcp.rs,udp.rs,http.rs,socketio.rs,facts.rs}, src/load.rs, src/validate.rs}`
- Test: `tools/ro-codegen/tests/{load.rs, validate.rs}`, fixture: `tools/ro-codegen/tests/fixtures/mini/` (a small catalog that contains at least one example of every file type)

**Interfaces:**
- Produces:
  - `pub struct Meta { pub source: String, pub status: Status }`; `pub enum Status { Verified, Observed, Guessed }`
  - Record types (each carries `meta: Meta`):
    - `EnumDef { name, underlying: IntTy, values: Vec<EnumValue{name, value: i64}> }`
    - `TcpOpcode { id: u8, name, group, sub_opcodes: Vec<TcpMessage>, phase: Option<u8> }`
    - `TcpMessage { sub_id: Option<u16>, direction: Dir(S2C|C2S), fields: Vec<TcpField{name, ty: TcpTy, len: Option<LenSpec>, cond: Option<String>}> }`
    - `UdpClass { name, path, checksum: Option<u32>, fields: Vec<RepField{name, handle: u16, ty: RepTy, bits: Option<u8>, cond: Option<String>}>, phase: Option<u8> }`
    - `Rpc { class, name, index: u16, direction: Dir, params: Vec<RpcParam{name, ty: RepTy}>, implemented_in_node: bool }`
    - `NmtMessage { id: u8, name, params: Vec<NmtParam{name, ty: NmtTy}> }`
    - `Constant { name, value: ConstValue(Int|Hex|Str), meta }`
    - `Fact { key, value: toml::Value, meta }` (`catalog/**/facts`, 0.9c results)
  - `pub struct Catalog { build: ClientBuild, enums, tcp, udp_classes, rpcs, nmt, constants, facts }`
  - `pub fn load(root: &Path, build: &ClientBuild) -> Result<Catalog, LoadError>`: reads the base first, then the `builds/<build>/` layer. The layer finds the record by its key and overrides it: `name` for enum, `id` for opcode, `name` for class, `(class, name)` for rpc.
  - `pub fn validate(c: &Catalog) -> Vec<ValidationError>`: the checks are:
    - Duplicate id/name
    - Override that overrides a record not present in the base
    - Unknown type
    - Empty `source`
    - Records with `phase = Some(1)` and `status != Verified` as `Phase1NotVerified`; this is a warning, not an error, and goes into the coverage report
  - CLI skeleton: `ro-codegen validate --catalog catalog --build 2026-12-04`

- [ ] **Step 1: Write the tests**

```rust
#[test] fn loads_mini_catalog_with_build_layer() { let c = load(fx("mini"), &b("2026-12-04")).unwrap();
    assert_eq!(c.tcp.iter().find(|o| o.id == 0x01).unwrap().meta.status, Status::Verified); /* layer overrode */ }
#[test] fn duplicate_opcode_across_files_is_error() { assert!(validate(&load(fx("dup-opcode"), &b("x")).unwrap())
    .iter().any(|e| matches!(e, ValidationError::Duplicate { kind: "tcp_opcode", key, .. } if key == "0x12"))); } // Review Focus 4
#[test] fn override_without_base_is_error() { /* class in builds/x/ not present in the base → ValidationError::DanglingOverride */ }
#[test] fn missing_source_is_load_error() { /* record without a source field → LoadError::Parse (serde) */ }
```

- [ ] **Step 2: Red.**
- [ ] **Step 3: Write the model, `load` and `validate`.**
  - Files are found with the `catalog/**/*.toml` glob; each file may contain one or more of the `[[enum]]`, `[[opcode]]`, `[[class]]`, `[[rpc]]`, `[[nmt]]`, `[[constant]]`, `[[fact]]` tables.
  - `catalog/schema.json` is generated with `schemars` (`ro-codegen schema` subcommand); `#:schema ./schema.json` can be added to the files.
- [ ] **Step 4: Green.** `tools/ro-codegen` is added to the workspace.
- [ ] **Step 5: Commit** — `feat(codegen): catalog model, layering and validation`

---

### Task 7: Codegen output and `check` mode

**Rules:** R-PROTO-4, R-PROTO-5, R-RUST-11, R-RUST-12 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `tools/ro-codegen/src/gen/{mod.rs, enums.rs, tcp.rs, udp.rs, rpcs.rs, nmt.rs, constants.rs, facts.rs, build.rs, docs.rs, coverage.rs}`
- Create: `crates/ro-protocol/{Cargo.toml, src/lib.rs}`; files written by codegen: `crates/ro-protocol/src/generated/*.rs`, `docs/protocol/*.md`, `docs/protocol/coverage.md`
- Test: `tools/ro-codegen/tests/{gen_snapshot.rs, check.rs}`

**Interfaces:**
- Consumes: Task 6 `Catalog`; `ro-bitstream` (for UDP types)
- Produces:
  - `ro_protocol::CLIENT_BUILD: &str`
  - For each enum `#[repr(..)] pub enum X` + `TryFrom<int>`
  - For each TCP message:
    - `pub struct <Opcode><Sub><Dir>`
    - `encode(&self, out: &mut Vec<u8>)`
    - `decode(&[u8]) -> Result<Self, DecodeError>`
    - Works at the payload level; framing and cipher in Phase 1
  - `pub fn decode_tcp(dir: Dir, payload: &[u8]) -> Result<TcpMessage, DecodeError>`: dispatcher by opcode and sub-opcode
  - For each UDP class `pub const <CLASS>_FIELDS: &[RepFieldInfo]` (handle, name, type). The replicated struct and the `Replicated` trait are generated in Phase 1.
  - RPC parameter structs and the NMT message enum. NMT encode/decode is done with `ro-bitstream`.
  - `ro_protocol::facts`: one `pub const` for each `[[fact]]` record (key dots are converted to `_`, e.g. `TCP_ZLIB_LEVEL: i64 = 6`). Task 10 fills this module.
  - `decode_tcp` returns `DecodeError::UnknownLayout { opcode, sub, dir }` for an (opcode, sub, direction) without a layout.
  - CLI:
    - `ro-codegen generate --catalog catalog --build 2026-12-04`
    - `ro-codegen check`: builds the output to be generated in memory and compares it with the files on disk. Line endings are normalized to LF before comparison. If there is a difference, exits 1 together with the file list.
  - Coverage report `docs/protocol/coverage.md`: total / `verified` / `observed` / `guessed` counts per kind + the list of those that are "required for Phase 1" and not `verified`.

- [ ] **Step 1: Write the tests**

```rust
#[test] fn generated_code_snapshot() { insta::assert_snapshot!(generate_to_string(&mini()).rust["tcp.rs"]); }
#[test] fn check_detects_drift() { let dir = tmp_with_generated(); std::fs::write(dir.join("crates/ro-protocol/src/generated/tcp.rs"), "// edited").unwrap();
    assert!(!check(&mini(), &dir).unwrap().is_clean()); }
#[test] fn check_ignores_crlf() { let dir = tmp_with_generated(); to_crlf(dir.join("crates/ro-protocol/src/generated/enums.rs"));   // Review Focus 2
    assert!(check(&mini(), &dir).unwrap().is_clean()); }
#[test] fn unsupported_tcp_type_fails_generation() { /* unknown TcpTy → GenError::UnsupportedType{ty} */ }
```

- [ ] **Step 2: Red.**
- [ ] **Step 3: Write the generators.**
  - Code is built with `quote` and formatted with `prettyplease`.
  - Every generated file starts with the header `// @generated by ro-codegen — DO NOT EDIT (catalog build 2026-12-04)`.
  - Markdown documents are generated in table form, with source and status columns.
- [ ] **Step 4: Green.** `ro-protocol` is added to the workspace and builds with the mini catalog (`cargo build -p ro-protocol`).
- [ ] **Step 5: Commit** — `feat(codegen): Rust and document generation, check mode`

---

### Task 8: Legacy converter (1) — enums and TCP

**Rules:** R-PROTO-1, R-PROTO-2, R-PROTO-3, R-PROTO-10, R-PROTO-11 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

This task converts the authoritative sources in riseonlinepoc into catalog TOML. The converter can be rerun on every client patch (K36). Build-independent records are written to the base layer, and build-specific values to the `builds/<build>/` layer.

**Files:**
- Create: `tools/ro-codegen/src/legacy/{mod.rs, enums.rs, tcp.rs}`
- Create (generated, committed, can be maintained by hand afterwards): `catalog/enums/*.toml`, `catalog/tcp/opcodes/*.toml`
- Test: `tools/ro-codegen/tests/legacy_tcp.rs`; as fixtures, small samples cut from the real files: `tools/ro-codegen/tests/fixtures/legacy/{dump-enums-sample.jsonl, tcp-field-matrix-sample.json}`

**Interfaces:**
- Produces:
  - `ro-codegen import-legacy enums --dump <jsonl> --out catalog/enums`: groups the `kind == "enum"` records in the dump by name; one group per file, grouping is done by enum name prefix. `source = "dump-20261204-193545-Ingame.jsonl"`, `status = verified`.
  - `ro-codegen import-legacy tcp --matrix <C:/riseonlinepoc/data/tcp-field-matrix.json> --out catalog/tcp/opcodes`:
    - One record per opcode; the group files are: `login`, `character`, `movement`, `actor`, `combat`, `inventory`, `system`, `other`
    - Layouts in the matrix that passed the pcap round-trip are `verified`
    - Those in the `unresolved` list (0x33 `mountChangeType`, 0x82 protected value) are marked `guessed` and noted in the field note
  - Phase 1 marker (`phase = 1`), rule: every (opcode, sub, direction) layout seen in the Dorion login pcap (`zone-20261204-141121-multi`, `frames.jsonl`) until the player spawn completes. The list is computed in the converter from this rule, not written by hand. At least the login burst (0x01, 0x35, 0x08, 0x12, 0x13, 0x03), 0x02, 0x04, 0x05/03 and 0x31 must fall into this set; if they do not, the rule or the boundary is wrong.

- [ ] **Step 1: Cut the fixture samples.** Create small sample files from the real files that contain a few records of each kind. Write the command used for the cutting into `tools/ro-codegen/tests/fixtures/legacy/CUT.md`.
- [ ] **Step 2: Write the tests**

```rust
#[test] fn enum_sample_converts() { /* AuthorityTypes in the sample → values: GM=0, player=1, muted=11, attack-disabled=12, limited GM=250, banned=255 (names as in the dump) */ }
#[test] fn tcp_sample_converts_with_status() { /* layout that passed round-trip → Verified; unresolved field → Guessed */ }
#[test] #[ignore = "full data; run by the phase0-acceptance script"] fn full_counts() {
    let c = load_after_full_import(); assert_eq!(c.enums.len(), 2677); assert_eq!(c.tcp.len(), 44);
    assert_eq!(c.tcp.iter().map(|o| o.sub_opcodes.len()).sum::<usize>(), 143 /* tcp-field-matrix: 143 layouts, 1519 fields */); }
```

- [ ] **Step 3: Red → write the converter → green.**
- [ ] **Step 4: Run the full import.**
  - `cargo run -p ro-codegen -- import-legacy enums --dump C:/riseonlinepoc/docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl --out catalog/enums`
  - `cargo run -p ro-codegen -- import-legacy tcp --matrix C:/riseonlinepoc/data/tcp-field-matrix.json --out catalog/tcp/opcodes`
  - Then: `cargo nextest run -p ro-codegen --run-ignored all -E 'test(full_counts)'` → PASS.
- [ ] **Step 5: `ro-codegen generate` + `cargo build -p ro-protocol` + `ro-codegen check` clean.**
- [ ] **Step 6: Commit** — `feat(catalog): 2677 enums and 44 TCP opcodes in the catalog`

---

### Task 9: Legacy converter (2) — UDP classes, RPCs, NMT, constants

**Rules:** R-PROTO-1, R-PROTO-2, R-PROTO-9, R-PROTO-11 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `tools/ro-codegen/src/legacy/{udp.rs, rpc.rs, nmt.rs, constants.rs}`; generated: `catalog/udp/{classes/*.toml, rpcs/*.toml, nmt.toml, constants.toml}` and build-specific values `catalog/builds/2026-12-04/udp/*.toml`
- Test: `tools/ro-codegen/tests/legacy_udp.rs` + cut sample fixtures

**Interfaces:**
- Produces:
  - `import-legacy udp --class-net <data/class-net-field-tables.json> --cmd <data/replayout-cmd-tables.json> --rpc-types <data/rpc-param-types-live.json>`:
    - Base layer: class name, field names, types
    - Build layer: handle values and export checksums (`data/static-actor-classes.json`)
    - The 46 BP parameters with unknown type are marked `guessed`
  - `import-legacy rpc --registry <data/c2s-rpc-registry.json> --values <data/rpc-value-matrix.json>`: 359 c2s RPCs; the 31 implemented in Node have `implemented_in_node = true`.
  - `import-legacy nmt --corpus <data/nmt-corpus.jsonl> --docs <docs/nmt-wire-formats.md>`: NMT messages. Source `nmt-wire-formats.md` + corpus.
  - `import-legacy constants --static <data/static-actor-classes.json>`: unavoidable constants, with provenance.
  - Phase 1 marker (`phase = 1`), rule: the class of every actor channel opened in the same Dorion pcap until the spawn completes (`data/udp-channel-map.json`) and every RPC in the pawn/PC RPC sequence in `docs/pc-rpc-sequence.md`. Class names are exactly the same as in the catalog (including the `_C` suffix on BP classes).

- [ ] **Step 1: Cut the sample fixtures, write the tests.**

```rust
#[test] fn class_sample_splits_base_and_build_layer() { /* handle values in the builds/2026-12-04 layer, name/type in the base */ }
#[test] fn untyped_bp_param_is_guessed() { }
#[test] #[ignore = "full data"] fn full_counts() { let c = load_after_full_import(); assert_eq!(c.rpcs.iter().filter(|r| r.direction == Dir::C2S).count(), 359);
    assert_eq!(c.rpcs.iter().filter(|r| r.implemented_in_node).count(), 31); }
```

- [ ] **Step 2: Red → implement → green.**
- [ ] **Step 3: Run the full import**, then `generate` and `check` → `full_counts` PASS, `docs/protocol/coverage.md` generated.
- [ ] **Step 4: Commit** — `feat(catalog): UDP classes, 359 RPCs, NMT and constants`

---

### Task 10: Verifying protocol facts (spec 0.9c)

**Rules:** R-PROTO-2, R-PROTO-10, R-PROC-7 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

This is a research task: the results are kept in the catalog as `[[fact]]` records with `verified` status. The sources are the Node code, riseonlinepoc documents and pcap/capture files.

**Files:**
- Create: `catalog/tcp/facts.toml`, `catalog/http/facts.toml`, `catalog/udp/facts.toml`
- Test: `tools/ro-codegen/tests/facts.rs`

**Interfaces:**
- Produces (fact keys — `ro-codegen` generates these as `ro_protocol::facts::*` constants):
  - `tcp.zlib.mode = "compress2-oneshot"`, `tcp.zlib.level = 6`, `tcp.zlib.inflate_window_bits = 15`, `tcp.zlib.persistent_stream = false`
    - Source: `zone-tcp-server.js:515-535`, Ghidra `0x1456C6500` / `0x141445C30`
    - Status: **already verified**; written as a record
  - `tcp.zlib.client_send_min_body = 101` (client send threshold; source is the same comment block)
  - `tcp.cipher.key_md5_input = "Getlasterror() = 1042019"`, `tcp.cipher.nonce_opcode = 0x78`, `tcp.cipher.nonce_len = 8` (source: top of `zone-tcp-server.js`, `docs/cipher-SOLVED.md`)
  - `tcp.frame.stx = 0x7419`, `tcp.frame.etx = 0x1974`, `tcp.frame.len = "u16le"`, `tcp.port_offset = 20000`
  - `lz4.usage`: where it is used and the direction (search for `lz4js` in Node: `grep -rn lz4 C:/riseonlinepoc/server/components`)
  - `http.jwt.byte_exact_required`: does the client verify the token signature?
    - Sources `docs/full-proxy-capture-and-key-extraction.md`, `docs/jwt-secret-hunt.md`
    - If the value is `true`, `http.jwt.header_order` is recorded too
  - `http.login.password_form`: raw or derived (`docs/pre-login-secret-algo.md`, `login-http-api.js`)
  - `udp.netguid.scope = "session" | "instance"` (`docs/session-netguid-allocation.md`, `docs/fnetguidcache-determinism.md`)
  - `udp.token.wire`: the location of the teleport/session token in the `?TeleportHash=` field of TCP 0x01 and in the UDP NMT Login
  - `udp.net_update_hz`: the update rate the client expects (docs or pcap intervals); if unknown, the value measured from pcap is written as `observed`

- [ ] **Step 1: Write the test**

```rust
#[test] fn all_phase0_facts_present_and_verified() {
    let c = load(Path::new("../../catalog"), &b("2026-12-04")).unwrap();
    for k in ["tcp.zlib.mode","tcp.zlib.level","tcp.zlib.persistent_stream","tcp.cipher.key_md5_input","tcp.cipher.nonce_len",
              "tcp.frame.stx","tcp.port_offset","lz4.usage","http.jwt.byte_exact_required","http.login.password_form",
              "udp.netguid.scope","udp.token.wire","udp.net_update_hz"] {
        let f = c.facts.iter().find(|f| f.key == k).unwrap_or_else(|| panic!("missing fact {k}"));
        assert!(matches!(f.meta.status, Status::Verified | Status::Observed), "{k} cannot remain guessed"); }
}
```

- [ ] **Step 2: Red.**
- [ ] **Step 3: For each fact, read the source and write the record.** If a question cannot be answered from riseonlinepoc, ask the Node peer session (`rizeonlinenodejs`). If there is still no answer, the fact is written as `observed` with an explanation; it is also added to Task 21's gap list.
- [ ] **Step 4: Green + `generate` + `check`.**
- [ ] **Step 5: Commit** — `docs(catalog): 0.9c protocol facts verified`

---

### Task 11: Postgres, `ro-db` skeleton and migration runner

**Rules:** R-DATA-2, R-DATA-3, R-SEC-1, R-TEST-2 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `crates/ro-db/{Cargo.toml, src/lib.rs, src/pool.rs, src/migrate.rs, src/settings.rs}`
- Create: `migrations/game/0001_init.sql`, `migrations/content/0001_init.sql`
- Test: `crates/ro-db/tests/migrate.rs`

**Interfaces:**
- Produces:
  - `pub async fn connect(url: &str) -> Result<PgPool, DbError>`
  - `pub async fn migrate_all(pool: &PgPool) -> Result<(), DbError>`: first `CREATE SCHEMA IF NOT EXISTS content; CREATE SCHEMA IF NOT EXISTS game;` runs. Then each folder is applied with `sqlx::migrate::Migrator` on a separate connection whose `search_path` is set to that schema (`SET search_path TO content` / `game`). This way the tracking tables are `content._sqlx_migrations` and `game._sqlx_migrations`; neither counts the other's versions as "missing" (the rule in spec §6.4; an API-independent method instead of `sqlx.toml`). Migration files always qualify table names with the schema (`content.x`, `game.y`).
  - `pub async fn schema_versions_match(pool: &PgPool) -> Result<SchemaStatus, DbError>`: used at prod boot; `SchemaStatus::Behind` if there are pending migrations.
  - `pub trait ServerSettingsRepo { async fn get(&self, key: &str) -> Result<Option<String>, DbError>; async fn get_bool(&self, key: &str) -> Result<Option<bool>, DbError>; }` + `PgServerSettings` + `MemServerSettings`
  - SQL:
    - `game.server_settings(key text primary key, value text not null, description text not null default '', updated_at timestamptz not null default now())`, seed `('auto_register','true','K21: login with an unknown username creates an account')`
    - `content.import_meta(table_name text primary key, client_build text not null, row_count bigint not null, source_sha256 text not null, imported_at timestamptz not null)`
    - `content.build_info(id smallint primary key check (id = 1), client_build text not null)`

- [ ] **Step 1: Start Postgres and create the test DBs.**
  - The Postgres 19 cluster is in `C:\pgdata19` and runs as the Windows service `postgresql-x64-19` (automatic start; see `docs/data/postgres-setup.md`). If it is not running: `Start-Service postgresql-x64-19` (elevated).
  - `psql -U postgres -h 127.0.0.1 -c "create database rizeonline_dev"` (the password is in `.env`)
  - `psql -U postgres -h 127.0.0.1 -c "create database rizeonline_test"`
  - Expected: both DBs are created.
- [ ] **Step 2: Write the tests** (`RO_TEST_DB_URL` is mandatory; if absent, the test **fails**, it is not silently skipped)

```rust
#[tokio::test] async fn migrations_apply_and_are_idempotent() { let p = fresh_db().await; migrate_all(&p).await.unwrap(); migrate_all(&p).await.unwrap();
    assert!(table_exists(&p, "content._sqlx_migrations").await && table_exists(&p, "game._sqlx_migrations").await); }
#[tokio::test] async fn auto_register_seed_is_true() { let p = migrated().await; assert_eq!(PgServerSettings::new(p).get_bool("auto_register").await.unwrap(), Some(true)); }
#[tokio::test] async fn behind_schema_is_detected() { /* DB with only content applied → SchemaStatus::Behind */ }
```

- [ ] **Step 3: Red → implement → green** — `cargo nextest run -p ro-db` (`RO_TEST_DB_URL` comes from `.env`)
- [ ] **Step 3b: Open the HDKO inspiration DB (K40; not the base source).** The commands are in `docs/data/db-design-sources.md` §B: `createdb hdko_ref` and then `pg_restore --no-owner --no-privileges`. Expected: `psql -d hdko_ref -c "select count(*) from information_schema.tables where table_schema not in ('pg_catalog','information_schema')"` → 237. This DB is only for reading and analysis; the server does not connect to it.
- [ ] **Step 4: sqlx offline data** — `cargo sqlx prepare --workspace` → `.sqlx/` is committed; a build with `SQLX_OFFLINE=true` is added to the CI script.
- [ ] **Step 5: Commit** — `feat(db): ro-db, migrations with separate tracking tables, and server_settings`

---

### Task 12: Naming standard, mapping format and design template

**Rules:** R-DATA-1, R-DATA-6, R-PROC-5 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `docs/data/naming-standard.md`, `docs/data/tables/_template.md`, `docs/data/mapping/_format.md`
- Modify: `docs/README.md` (index lines)

**Interfaces:**
- Produces:
  - **Naming rules:**
    - Tables singular and snake_case (`item_template`)
    - Keys: `*_id`, time `*_at timestamptz`, bool `is_*`
    - Percentage values: integer column + `_pct` suffix; the unit is written explicitly as "percent × 1" or "basis points" and the source unit is preserved (K33: the meaning does not change)
    - Money and large numbers `bigint` (including fields that are `FString` in the SDK)
    - Hungarian prefixes (`s`, `sh`, `by`, `str`, `n`, `i`) are dropped
    - The original name is kept in the mapping file
  - **Mapping format** `docs/data/mapping/<target_table>.toml`:

```toml
target = "content.level_exp"
kind = "imported"            # imported | server_owned | schema_only | dynamic
source = { file = "live_ram_LEVEL_UP.jsonl", table = "LEVEL_UP" }
key = ["level"]
[[column]]
target = "level"   ; source = "Level"   ; ty = "smallint" ; note = ""
[[column]]
target = "max_exp" ; source = "MaxExp"  ; ty = "bigint"
```

  - Table document template sections: Sources (base: Rise schema, live_ram, SDK struct, DataTable, pcap, enum; inspiration: HDKO counterpart), Columns (new ↔ old ↔ type ↔ meaning), Decisions, Open questions, `status` (verified/observed/guessed).

- [ ] **Step 1: Write the three documents, add them to the README.**
- [ ] **Step 2: Commit** — `docs(data): naming standard, mapping format, table template`

---

### Task 13: Snapshot format and `ro-import` core

**Rules:** R-DATA-2, R-DATA-4, R-RUST-2, R-SEC-1, R-TEST-2 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `tools/ro-import/{Cargo.toml, src/lib.rs, src/main.rs, src/snapshot.rs, src/mapping.rs, src/sync.rs, src/report.rs}`
- Create: `data/builds/2026-12-04/manifest.toml` (committed)
- Test: `tools/ro-import/tests/{snapshot.rs, sync.rs}`, fixture: `tools/ro-import/tests/fixtures/snap-mini/`

**Interfaces:**
- Consumes: `ro_db::{connect, migrate_all}`, Task 12 mapping format
- Produces:
  - `ro-import snapshot --from C:/riseonlinepoc --build 2026-12-04`:
    - Copies the authoritative files under `data/builds/2026-12-04/`: `live_ram_*.jsonl` (58), `pcache_*.jsonl` (5), `signature_scan/sqlite_master_game_db.sql`, `data/quests/quests_joined.jsonl`, `data/worldmap/worldmap-pois.jsonl`, `data/worldmap/worldmap-maps.json`, `data/character-creation-rules.json`, `data/character-initial-values.json`, `data/database/monster-info.jsonl`, `data/database/pak_mmo_datatables.jsonl`
    - The file list is fixed in `snapshot.rs` and references the source map
    - Writes `manifest.toml`: `client_build`, `created_at`, `source_root`, `[[file]] path, sha256, rows`
    - Rejects every file whose path contains `captures`
  - `ro-import import --build 2026-12-04 --db <url> [--only <table>]`:
    - Opens a single transaction per table for every mapping with `kind = "imported"` in `docs/data/mapping/*.toml`
    - **Sync logic (spec §11.1.1):** source rows are upserted by key; rows no longer in the source are deleted
    - If a row to be deleted has an FK from the `game` schema, the import stops and `BlockedDelete { table, keys }` is reported
    - `server_owned` and `schema_only` tables are not touched
    - After success, `content.import_meta` and `content.build_info` are updated
  - `ro-import report --build 2026-12-04 --db <url>`: a table of `source_rows`, `db_rows`, `diff` per table; `schema_only` tables in a separate list. Exit 1 if diff ≠ 0.
  - `pub enum ImportError { Row { file: String, line: usize, path: String, msg: String }, BlockedDelete { table: String, keys: Vec<String> }, Manifest(String), Db(sqlx::Error) }`

- [ ] **Step 1: Write the tests** (`RO_TEST_DB_URL` mandatory)

```rust
#[tokio::test] async fn import_mini_snapshot_reaches_parity() { let r = run_import(fx("snap-mini")).await.unwrap(); assert!(r.tables.iter().all(|t| t.diff == 0)); }
#[tokio::test] async fn reimport_is_idempotent_and_deletes_removed_rows() { /* one row missing in the 2nd snapshot → deleted from db, diff 0 */ }
#[tokio::test] async fn referenced_row_blocks_delete() { /* a game table has an FK to the row → Err(BlockedDelete{..}), table unchanged */ }
#[tokio::test] async fn bad_jsonl_row_reports_location_and_rolls_back() {              // Review Focus 3
    let e = run_import(fx("snap-bad-row")).await.unwrap_err();
    assert!(matches!(e, ImportError::Row { line: 3, ref path, .. } if path.contains("MaxExp"))); assert_eq!(count("content.level_exp").await, 0); }
#[tokio::test] async fn server_owned_tables_untouched() { /* row in a server_owned table is the same after import */ }
#[test] fn snapshot_refuses_captures_paths() { assert!(snapshot_file_allowed(Path::new("captures/session-keys-20261206.md")).is_err()); }
```

- [ ] **Step 2: Red → implement → green.**
  - Bulk writes are done with `UNNEST`.
  - The JSONL row is parsed with `serde_path_to_error`.
  - Non-UTF-8 strings are reported losslessly as a `Row` error.
- [ ] **Step 3: Take the real snapshot** — `cargo run -p ro-import -- snapshot --from C:/riseonlinepoc --build 2026-12-04` → about 72 files in the manifest (58 live_ram + 5 pcache + 9 others); `git status` shows only `manifest.toml`.
- [ ] **Step 4: Commit** — `feat(import): snapshot format and sync import core`

---

### Task 14a–14h: Table groups (each a separate task, same steps)

**Rules:** R-DATA-1, R-DATA-4, R-DATA-5, R-DATA-6, R-PROTO-10, R-PROC-7 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

The steps are the same for every group; the group list and sources are below.

**Steps of each group:**
- [ ] **Step 1: Source analysis.** For each table in the group, put the sources side by side (spec §11.3):
  - The schema in `sqlite_master_game_db.sql`
  - `live_ram`/`pcache` sample rows
  - The `TableRowBase` struct in the SDK: `C:\riseonlinepoc\docs\RiseOnline-Win64-Shipping_SDK-Ingame.h`
  - **Inspiration source** (K40; not the base): the HDKO counterpart in the `hdko_ref` DB (Task 11 Step 3b) and `core/db/I*Repository.h`. Only gives ideas for server-side structure that has no counterpart in Rise. Every value taken from HDKO is marked `status = guessed` and stays so until verified by observation (K33). The initial mapping is in `docs/data/db-design-sources.md` §B.
- [ ] **Step 2: For each table, write `docs/data/tables/<table>.md` and `docs/data/mapping/<table>.toml`** (Task 12 template).
- [ ] **Step 3: 🧑 User approval.** Present the group's table list, new names, types and open questions in a single message. When approval comes, write the date of the approval and what the user said into `docs/data/tables/_approvals.md`.
- [ ] **Step 4: Write the migration.** `migrations/content/00NN_<group>.sql` or `migrations/game/00NN_<group>.sql`. The original name is added as a column comment: `COMMENT ON COLUMN ... IS 'Rise: MaxExp'`.
- [ ] **Step 5: Write the tests** — two tests in `tools/ro-import/tests/group_<group>.rs`:
  - **Parity:** import the group from the real snapshot (`data/builds/2026-12-04`); every table's diff must be 0.
  - **Sample row:** at least one row from each table must be equal, column by column, to the value in the source JSONL. The sample row's key is hard-coded in the test (e.g. `level = 50` for `LEVEL_UP`).
- [ ] **Step 6: Red → fix the migration and mapping → green.**
- [ ] **Step 7: `ro-import report` exit 0. Commit** — `feat(data): <group> tables`

**Groups** (order by Phase 1 need):

| Task | Group | Source tables → target (proposal; approved in Step 3) | Kind |
|---|---|---|---|
| 14a | Character / level / account | `LEVEL_UP` → `content.level_exp`; `COEFFICIENT` → `content.class_coefficient`; `character-creation-rules.json` + `character-initial-values.json` → `content.class_start` (a `status` column on each value row: verified/observed/guessed; the unknown L1 values of Mage/Priest/Kurian are derived from `COEFFICIENT` + `LEVEL_UP` and written as `guessed`, K37); SDK `PlayerInfoDb` → `game.character`; `game.account` (from the HDKO schema; argon2 hash column); `PunishmentDetails` → `game.character_punishment`; `SKILLSHOTCUT` → `game.character_skillbar` | imported + dynamic. The class list covers all of Warrior/Rogue/Mage/Priest/Kurian (K37) |
| 14b | Item | `ITEMBASE` → `content.item_template`; `ITEMEXT_0..40` (even-numbered) + `pcache` `ITEMEXT_31` → `content.item_ext` (single table, with an `ext_no` column). The other 23 `ITEMEXT_n` tables in the schema (odd numbers except 31, `22`, `41`–`44`) have no rows and get no table of their own; instead the import reports every `ITEMBASE` row whose `Ext` points to an ext number without rows (count + item ids) and those items go to the gap list (Task 21). The group test asserts this count is printed, not that it is zero; `SET_ITEM`, `SET_ITEMEXTRA` → `content.item_set`, `content.item_set_extra`; `CHANGE_ITEM`, `ITEM_RUNEGEARSCORE` → first raw slot decode, then `content.item_change`, `content.item_rune_gear_score`; `game.item_instance` (serial), `game.inventory_slot` | imported + dynamic |
| 14c | Skill / magic | schema table `MAGIC` (RAM file `live_ram_MAGIC_TABLE.jsonl`; the mapping's `source.table` is `MAGIC`) → `content.skill`; `MAGIC_TYPE1..9` → `content.skill_melee` / `skill_ranged` / `skill_direct` / `skill_buff` / `skill_resurrect` / `skill_transform` / `skill_summon_type7` / `skill_warp` / `skill_state`; `MAGIC_TYPE18` → raw decode, then `content.skill_type18`; `MAGIC_TRIGGER` → `content.skill_trigger` | imported |
| 14d | Quest | `QUEST_MANAGER` + 7 sub-containers → `content.quest` + `content.quest_list(list_kind)`; `quests_joined.jsonl` → asset fields; `game.quest_progress` | imported + dynamic |
| 14e | Economy | `SELLINGITEM` → `content.npc_shop_item`; `PREMIUM_ITEM`, `PREMIUM_ITEM_EXP` → `content.premium_type`, `content.premium_exp`; **schema only (K27):** `RATE_INFO_MONSTER(_POOL)`, `RATE_INFO_UPGRADE`, `RATE_INFO_EXCHANGE(_POOL)`, `ZONE_BONUS`, `GATHERING_*`, `RANK_REWARDS`, `BONUS_CLAMPLIMIT`, `BONUS_MAXLIMIT`, `CLASS_REDUCE`, `ItemList`, `SPESIFIC_TITLE_BONUS`, `EVENTGIFT_MANAGER` (RAM file exists but has 0 rows) → `server_owned` empty tables | imported + server_owned |
| 14f | World, NPC and others | `monster-info.jsonl` → `content.npc_template` (key = DataTable row key; `SSID` is not taken; second rows like `"8325_0"` are kept with a `variant` column; combat stat columns empty, not `status = guessed` but **NULL + observation list**) and `content.npc_ai_setting` (AISetting); `worldmap-pois.jsonl` → `content.map_poi` (layer, label, x, y, z, subtype, identifier, source_id, source_count; 1764 rows); `worldmap-maps.json` → `content.map`; zone list (`zone-manager.js` 28 zones + umapPath) → `content.zone_definition` (server_owned seed); `DMCharacterData` → `content.deathmatch_character`; `TB_SHARED_SETTINGS` schema → note only; `UNK_*` / `TARRAY_*` → identification is attempted, if unsuccessful written to the gap list | imported + server_owned |
| 14g | Pak DataTables | `pak_mmo_datatables.jsonl` (154 tables, 94,301 rows; the LAST record for each `path`). In Step 1 each table is classified as **server-required** or **client-only** and written to `docs/data/pak-datatable-classification.md`. Server-required: rune values, equipment groups, QuestAssetDB, crafting/exchange, dungeon, mount, pet, skill tree, teleport gate, zone/career/awake, deathmatch. Client-only: VFX, material, camera, anim, UI. The user approval in Step 3 also covers this classification. Only server-required tables are designed and imported; the per-table target name is in the mapping file. For tables that overlap with `live_ram` (e.g. QuestAssetDB ↔ quests_joined), which one is authoritative is written in the table document | imported |
| 14h | Events, schedules, spawns (K44) | Server-side structures for events, schedules, scheduled bosses, and normal and event-based monster spawns, on top of the zone and instance model of spec §8 (K7, K12, K15). Base: Rise enums, structs, DataTables, POIs and protocol (event rooms, boss timers, announcements); inspiration for the structure: HDKO (`events`, `event_*`, `world_boss_calendar`, `monster_respawnloops`, `monster_summons`, `monster_boss_random_*` and others, K40). Tables are designed and created in Phase 0; the behavior comes in Phases 3–7 | server_owned + dynamic |

**14f extra step — POI cross-check (spec 0.9b):**
- Compare mob positions for Lunaskar and DeathValley:
  - Source: TCP 0x03 spawn records in `C:\riseonlinepoc\logs\decoded\proxy-zone-*.jsonl` + the first 0x02 position of the same actor
  - Target: `content.map_poi` (layer Mob)
  - Method: nearest neighbor
- Tolerance = 0x02 position quantization (from the `tcp-field-matrix` field definition) + spawn radius uncertainty; the value is written into the report.
- Output `docs/data/poi-cross-check.md`: matched / unmatched counts and the list of unmatched ones. This is a report; unmatched ones go to the gap list, they do not break the test.

---

### Task 15: `ro-admin` skeleton

**Rules:** R-SEC-2, R-RUST-6, R-RUST-8 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `crates/ro-admin/{Cargo.toml, src/lib.rs, src/server.rs, src/commands.rs, src/guard.rs}`; Test: `crates/ro-admin/tests/admin.rs`

**Interfaces:**
- Produces:
  - `pub struct AdminConfig { bind: SocketAddr, token: Option<String>, allowed_cidrs: Vec<IpNet> }`
  - `pub fn validate_exposure(cfg: &AdminConfig) -> Result<(), AdminError>`: if the bind address is not loopback, a token **and** at least one CIDR are mandatory; if either is missing, `AdminError::UnsafeBind`.
  - `pub struct CommandRegistry`, `register(name: &'static str, handler: Arc<dyn Fn(Vec<String>) -> BoxFuture<'static, Result<serde_json::Value, String>> + Send + Sync>)`
  - Built-in command: `ping` → `"pong"`.
  - `pub fn spawn_admin(cfg: AdminConfig, registry: CommandRegistry, events: broadcast::Sender<AdminEvent>, metrics: PrometheusHandle) -> Result<AdminHandle, AdminError>`: opens its own current-thread tokio runtime on a separate OS thread.
  - Endpoints:
    - `GET /health` → `{"status":"ok"}`
    - `GET /metrics` → Prometheus text; containing `ro_up 1`
    - `GET /sessions` → `[]`
    - `GET /world/instances` → `[]`
    - `WS /events`
    - `POST /cmd/<name>` body `{"args":[...]}`; unknown command 404
  - On non-loopback requests, `Authorization: Bearer <token>` and the source CIDR are checked.

- [ ] **Step 1: Write the tests**

```rust
#[test] fn public_bind_without_token_is_refused() {                                   // Review Focus 5
    assert!(matches!(validate_exposure(&cfg("0.0.0.0:9130", None, vec![])), Err(AdminError::UnsafeBind)));
    assert!(matches!(validate_exposure(&cfg("0.0.0.0:9130", Some("t"), vec![])), Err(AdminError::UnsafeBind))); }
#[tokio::test] async fn health_metrics_and_ping() { let h = start_loopback(); assert_eq!(get(&h,"/health").await.status(), 200);
    assert!(get(&h,"/metrics").await.text().await.unwrap().contains("ro_up 1"));
    assert_eq!(post(&h,"/cmd/ping", json!({"args":[]})).await.json::<Value>().await.unwrap(), json!("pong"));
    assert_eq!(post(&h,"/cmd/nope", json!({"args":[]})).await.status(), 404); }
#[tokio::test] async fn events_ws_receives_broadcast() { }
```

- [ ] **Step 2: Red → implement → green.**
- [ ] **Step 3: Commit** — `feat(admin): admin API skeleton, command registry, exposure guard`

---

### Task 16: `ro-pcap` — golden fixtures and vacuum guard

**Rules:** R-TEST-3, R-PROTO-9, R-SEC-1 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `tools/ro-pcap/{Cargo.toml, src/lib.rs, src/main.rs, src/fixture.rs}`; generated: `tests/golden/2026-12-04/{tcp-frames.jsonl, nmt.jsonl, fixtures.toml}`
- Test: `tools/ro-pcap/tests/fixture.rs`

**Interfaces:**
- Produces:
  - `ro-pcap convert --frames C:/riseonlinepoc/tests/pcap-golden/frames.jsonl --nmt C:/riseonlinepoc/data/nmt-corpus.jsonl --build 2026-12-04 --out tests/golden/2026-12-04`:
    - The input `frames.jsonl` mixes TCP and UDP (1048 TCP, 9694 UDP). Only the records with `proto == "TCP"` and non-empty `plaintext_hex` (1042) are written to `tcp-frames.jsonl`, fields: `dir` (← `direction`), `opcode` (← `plain_opcode`), `payload_hex` (← `plaintext_hex`), `source_ref` (← `pcap` + `frame`)
    - `nmt-corpus.jsonl` (29 records) is written to `nmt.jsonl`, fields: `name` (← `nmt_name`), `index` (← `nmt_index`), `bits` (← `body_bits_full`), `hex` (← `body_hex_full`; 8-bit NMT index + body), `source_ref`
    - `fixtures.toml`: `tcp-frames.min_samples = 948` (the number of frames Node can decode; `docs/tcp-field-matrix.md` line 7), `nmt.min_samples = 29`
    - Rejects if the input path contains `captures/session-keys`
  - `pub fn load_fixture(build: &str, name: &str) -> Fixture`, `pub struct Fixture { pub records: Vec<serde_json::Value>, pub min_samples: usize }`
  - `pub fn assert_non_vacuous(compared: usize, fx: &Fixture)`: panics if `compared < min_samples` (message: `"vacuum: {compared} < {min}"`).

- [ ] **Step 1: Write the test** — `assert_non_vacuous(10, &fx_with_min(948))` panics; `convert` writes the correct fields on mini input; a `captures` path is rejected.
- [ ] **Step 2: Red → implement → green → run the real conversion** (stdout: `tcp 1042, nmt 29`).
- [ ] **Step 3: Commit** — `feat(pcap): golden fixture converter and vacuum guard`

---

### Task 17: TCP payload golden round-trip

**Rules:** R-PROTO-8, R-TEST-3, R-TEST-4 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Test: `crates/ro-protocol/tests/tcp_roundtrip.rs` (dev-dependency `ro-pcap`)

**Interfaces:**
- Consumes: `ro_protocol::decode_tcp`, generated `encode`; `ro_pcap::{load_fixture, assert_non_vacuous}`

- [ ] **Step 1: Write the test**

```rust
#[test] fn every_pcap_tcp_payload_roundtrips_byte_exact() {
    let fx = load_fixture("2026-12-04", "tcp-frames"); let mut ok = 0; let mut fails = vec![];
    let mut no_layout = std::collections::BTreeMap::new();
    for r in &fx.records { let p = unhex(&r["payload_hex"]); match decode_tcp(dir(r), &p) {
        Ok(m) => { let mut out = vec![]; m.encode(&mut out); if out == p { ok += 1 } else { fails.push(r["source_ref"].clone()) } }
        Err(DecodeError::UnknownLayout { opcode, sub, dir }) => *no_layout.entry((opcode, sub, dir)).or_insert(0) += 1,
        Err(e) => fails.push(json!({"ref": r["source_ref"], "err": e.to_string()})) } }
    eprintln!("frames without layout (to the gap list): {no_layout:?}");
    assert!(fails.is_empty(), "{} failures: {:?}", fails.len(), &fails[..fails.len().min(20)]); assert_non_vacuous(ok, &fx); // ok >= 948
}
```

- [ ] **Step 2: Run** → if red, the differences are fixed in the catalog (type, length, condition) or in codegen. **The fixture is not changed, no tolerance is added.** Frames without a layout (e.g. c2s 0xdf) are not errors; their list is written to Task 21's gap list.
- [ ] **Step 3: Green + `ro-codegen check` clean.**
- [ ] **Step 4: Commit** — `test(protocol): 948+ TCP payload byte-exact round-trip`

---

### Task 18: `ro-net-ue` NMT codec and golden test

**Rules:** R-PROTO-6, R-PROTO-7, R-PROTO-8, R-TEST-3 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `crates/ro-net-ue/{Cargo.toml, src/lib.rs, src/nmt.rs}`; Test: `crates/ro-net-ue/tests/nmt_golden.rs`

**Interfaces:**
- Consumes: generated `ro_protocol::nmt::NmtMessage` (encode/decode with `ro-bitstream`)
- Produces: `pub fn encode_nmt(msg: &NmtMessage, w: &mut BitWriter)`, `pub fn decode_nmt(r: &mut BitReader) -> Result<NmtMessage, NmtError>`. These are thin wrappers over the generated code; in Phase 1 the control channel uses them.

- [ ] **Step 1: Write the test** — each of the 29 messages in `nmt.jsonl`: read from `hex`/`bits` → `decode_nmt` → `encode_nmt` → the first `bits` bits of the output and the bit count are exactly the same; the message name matches `name`; `assert_non_vacuous(ok, &fx)` (min 29).
- [ ] **Step 2: Red → fix catalog/codegen → green.**
- [ ] **Step 3: Commit** — `feat(net-ue): NMT codec, corpus byte-exact`

---

### Task 19: `ro-server` boot flow

**Rules:** R-ARCH-9, R-ARCH-10, R-RUST-2, R-RUST-8 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `crates/ro-server/src/boot.rs`; Modify: `crates/ro-server/src/main.rs`; Test: `crates/ro-server/tests/boot.rs`

**Interfaces:**
- Consumes: `Config` (Task 2), `ro_zlib::self_check`, `ro_db::{connect, migrate_all, schema_versions_match}`, `ro_protocol::CLIENT_BUILD`, `ro_admin::spawn_admin`
- Produces:
  - `pub async fn boot(cfg: Config) -> Result<Running, BootError>`. Order:
    1. Logging
    2. `ro_zlib::self_check`
    3. DB connection
    4. In dev mode `migrate_all`; in prod mode `schema_versions_match` and an error if `Behind`
    5. Build compatibility check
    6. Admin
  - `pub enum BootError { BuildMismatch { config: String, catalog: String, db: Option<String> }, SchemaBehind, Zlib(ZlibError), Db(DbError), Admin(AdminError) }`
  - Build compatibility rule (spec §18.4): `config.client_build == ro_protocol::CLIENT_BUILD == content.build_info.client_build`. If there is no row in the DB (`None`), a warning is given in dev mode, an error in prod mode.
  - Shutdown: when `ctrl_c` or, on Unix, `SIGTERM` arrives, new work is stopped, admin is closed, and the process exits cleanly. The persistence queue is added to this flow in Phase 1.

- [ ] **Step 1: Write the tests**

```rust
#[tokio::test] async fn build_mismatch_refuses_boot() { let e = boot(cfg_with_build("2099-01-01")).await.unwrap_err();
    assert!(matches!(e, BootError::BuildMismatch { ref config, ref catalog, .. } if config == "2099-01-01" && catalog == "2026-12-04")); }
#[tokio::test] async fn dev_boot_migrates_and_serves_health() { let r = boot(dev_cfg()).await.unwrap(); assert_eq!(get(&r, "/health").await.status(), 200); }
#[tokio::test] async fn prod_boot_with_behind_schema_fails() { /* empty DB + mode=Production → SchemaBehind */ }
```

- [ ] **Step 2: Red → implement → green.** These tests need a DB: `RO_TEST_DB_URL` is mandatory, if absent the test fails (same rule as Task 11).
- [ ] **Step 3: Verify by hand** — while `cargo run -p ro-server -- --config config/development.toml` is running, `curl http://127.0.0.1:9130/health` → `{"status":"ok"}`. Ctrl+C → `shutdown complete` in the log.
- [ ] **Step 4: Commit** — `feat(server): boot flow, build compatibility check, shutdown`

---

### Task 20: Socket.IO spike (spec 0.9d) — 🧑 real client required

**Rules:** R-PROC-3, R-PROC-6, R-PROC-7 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

This is a **spike**: the code is written under `tmp/spike-socketio/` (does not go into git). The only permanent output is the result document.

**Files:**
- Create: `tmp/spike-socketio/` (throwaway crate), `docs/phase-0/socketio-spike.md`

- [ ] **Step 1: Write the spike server.** Technical details:
  - Version: socketioxide `=0.19.1`, axum.
  - TLS: rustls; certificates are read from `C:\riseonlinepoc\certs\` (`*.riseonlineworld.com`).
  - Transport: websocket only.
  - Ports: 8444 (chat+auction) and 2097 (clan).

  Behavior, per the minimum in `docs/auxiliary-sockets.md` §6:
  - When the connection opens, send the clan `handshake_login` message.
  - Respond to these requests: `get-server`, `get-members`, `buffs`, and `pazarMessage` with `MessageType = 1`.
  - Log every incoming event as JSON.
- [ ] **Step 2: Resolve the port conflict.** Node (`server/index.js`) also listens on ports 8443/8444 and 2096/2097; the spike cannot open these ports. Ask the Node peer (`rizeonlinenodejs`) whether there is an existing way to start Node with the auxiliary services off. If not, report the situation to the user; whether to make a change in Node is their decision (K2). Do not move on to Step 3 until this is resolved.
- [ ] **Step 3: 🧑 Checkpoint.** Ask the user for the following: the Node server (login and zone, auxiliary services off) and the spike are up; enter the game with the client and stay for 5 minutes.
- [ ] **Step 4: Write the result.** `docs/phase-0/socketio-spike.md` contains:
  - Was the connection successful?
  - The list of events the client sent
  - Errors seen
  - **Decision:** continue with socketioxide, or Plan B (hand-written EIO4)?

  The document is added to the README.
- [ ] **Step 5: Commit** — `docs(phase-0): Socket.IO spike result`

---

### Task 21: Finalizing the gap list and source inventory (0.1, 0.10) — 🧑 review

**Rules:** R-PROTO-2, R-PROC-5, R-PROC-7 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `docs/phase-0/gap-list.md`; Modify: `docs/brainstorm/source-inventory.md`, `docs/README.md`

- [ ] **Step 1: Compile the gap list.** Sources:
  - `guessed` / `observed` records in the catalog coverage report
  - Facts that could not be answered in Task 10
  - Tables that could not be decoded in Task 14 (`UNK_*`, `TARRAY_*`, `CHANGE_ITEM` if needed)
  - Unmatched ones in the POI cross-check
  - "Things not to copy from Node" in `authoritative-source-map.md` §10
  - 46 untyped BP parameters
  - `guessed` L1 values of Mage/Priest/Kurian

  For each item, these columns are filled in: **affected phase**, **resolution path** (observation / RE / peer question), **owner**.
- [ ] **Step 2: Update the source inventory.** Mark the authoritative source row for every file that went into the snapshot.
- [ ] **Step 3: 🧑 Review with the user.** Write the approval with the date at the end of `docs/phase-0/gap-list.md`.
- [ ] **Step 4: Commit** — `docs(phase-0): gap list and final source inventory`

---

### Task 22: Phase 0 acceptance script and report — 🧑 acceptance

**Rules:** R-PROC-4, R-PROC-7, R-TEST-2 (plus everything in Global Constraints). Full text: `docs/rules/code-and-architecture-rules.md`.

**Files:**
- Create: `scripts/phase0-acceptance.ps1`, `docs/phase-0/acceptance-report.md`

- [ ] **Step 1: Write the script.** Each step's output becomes one line in the report. Steps:
  1. `scripts/ci.ps1`
  2. `cargo nextest run --workspace --run-ignored all`: including the `full_counts` tests
  3. `ro-import report --build 2026-12-04`: diff 0 for every imported table; schema-only tables in a separate list
  4. `ro-codegen check`
  5. In the coverage report, the count of "required for Phase 1 and not verified" is 0
  6. zlib vector count ≥ 432 and all passed
  7. NMT and TCP golden tests green; the compared sample counts are written into the report
  8. `ro-server` dev boot + `/health` response

  The script is PowerShell and runs on the dev machine. The Linux equivalent is added in Phase 1.
- [ ] **Step 2: Run** — `./scripts/phase0-acceptance.ps1` → `docs/phase-0/acceptance-report.md` is generated. All lines in the report must be ✅, and it also includes:
  - Links to the user approval records: 7 table groups, gap list
  - The Socket.IO spike decision
- [ ] **Step 3: 🧑 Present to the user.** When acceptance comes, add the date and approval note to the report; mark the Phase 0 items in spec §17 as completed.
- [ ] **Step 4: Commit** — `docs(phase-0): acceptance report`
