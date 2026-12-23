# CLAUDE.md — rizeonline (RiseOnline Rust server)

This repo is the Rust rewrite of the RiseOnline (UE5.8) dedicated server. Read before writing code:

1. **Rules (binding):** `docs/rules/code-and-architecture-rules.md`
2. **User decisions K1–K43 (highest priority):** `docs/brainstorm/2026-12-06-decision-log.md`
3. **Spec:** `docs/superpowers/specs/2026-12-06-rust-server-design.md`
4. **Plans:** `docs/superpowers/plans/`
5. **Which source file is authoritative:** `docs/brainstorm/authoritative-source-map.md`

## Never to be violated

Details and rule numbers are in the rules document.

- **A field whose meaning is not resolved is not coded** (R-PROTO-1/2). Names like `unknown_3`, `field7` are forbidden. If the meaning cannot be found, check the authoritative sources, then the Node peer (`rizeonlinenodejs`), in that order; if it still cannot be found, stop and ask the user.
- **Catalog first, then `ro-codegen`** (R-PROTO-4). Generated code is not edited by hand. No magic numbers (R-PROTO-5).
- **The entity writes its own packet** (R-PROTO-6). Decode never panics and never trusts the client (R-PROTO-7).
- **No replay** (R-PROTO-9). **Mechanics identical to official Rise:** every guessed value is marked as `guessed` (R-PROTO-10).
- **No `await` or blocking call inside the tick** (R-ARCH-1). State changes only in the apply phase (R-ARCH-2). No shared mutable state (R-ARCH-3).
- **No `unwrap` in production code.** `checked`/`saturating` arithmetic is used for money, exp and HP calculations (R-RUST-2/3).
- **TDD. No soft-skip. Vacuum guard mandatory. No arbitrary tolerance** (R-TEST-1..4).
- **Secrets never appear in code, logs or fixtures** (R-SEC-1). `captures/session-keys-*` is never copied anywhere.
- **Subagent prompts** include the path of the rules document, the decision log, the spec and the task text (R-PROC-1).
- **Language (K42):** all documents and code comments are in English; `docs/README.md` is an index only. Chat with the user stays Turkish.
- **Questions (K43, R-PROC-7):** every question or approval request to the user goes through the AskUserQuestion tool.
- **Knowledge graph (R-PROC-8):** query `graphify-out/` before grepping or reading raw files; update it after changes.

## Commands

- CI: `./scripts/ci.ps1 [-Scope <name>]` (Windows) / `./scripts/ci.sh [--scope <name>]` (Linux); default `all`. Scopes (`docs/tools/ci.md`); a fix round runs only the failed and touched tests, a batch runs `affected` once, and `all` + `full` run once on the joined tree before every push to main (K260):
  - `quick`: fmt, clippy, category guard, tests needing neither the test DB nor fixtures
  - `db`: tests needing `RO_TEST_DB_URL` (fails if unset, never skips)
  - `golden`: byte-exact round trips against `tests/golden/` and pcap fixtures
  - `heavy`: DB tests that import the real build snapshot (K109); run by `all`, not by `affected` (run `-Scope affected,heavy` when a change touches the import, a mapping or a migration)
  - `codegen`: sqlx offline check, `ro-codegen validate` and `check`, `ro-import check-mappings`
  - `deny`: `cargo deny check`
  - `full`: the `#[ignore]` full-data tests (needs `C:/riseonlinepoc`)
  - `all`: everything (the pre-K72 gate plus the category guard, `heavy` included)
  - `affected`: fmt + clippy, then `quick`/`db`/`golden` for crates changed versus `-Base` (default `phase-0-foundation`) and their dependents, plus the categories changed files outside the crates map to
- Build the server: `scripts\build.bat` (Windows) / `scripts/build.sh` (Linux); `--debug` for a debug build
- Start the server: `scripts\start.bat` / `scripts/start.sh` `[development|production] [--debug]` (secrets come from `.env`)
- Codegen: `cargo run -p ro-codegen -- generate` / `-- check`
- DB tests require the `RO_TEST_DB_URL` environment variable. Example: `postgres://postgres:<password>@127.0.0.1:5432/rizeonline_test`

## graphify

This project has a knowledge graph at graphify-out/ with god nodes, community structure, and cross-file relationships.

Rules:
- When graphify-out/graph.json exists, use the graph before your first grep, search or source-file read for a codebase question, and put this rule in every subagent prompt that explores code. For a precise structural lookup, run a terse `file:line` command — `graphify def NAME`, `graphify callers NAME` / `graphify callees NAME` (add `--depth 3` for callers of callers), `graphify chain FROM TO`, `graphify importers FILE`, `graphify tests NAME`, or `graphify outline FILE`; `callers` already cross-checks with rg, so do not grep again to confirm. Use `graphify query "<question>"` for a broad question about how a feature spans files. Read raw files only for the lines these commands point to. Use `graphify path "<A>" "<B>"` for relationships and `graphify explain "<concept>"` for focused concepts. When the answer is under a Markdown heading, `graphify section "<heading>"` prints that section's text, so the .md need not be opened. These return a scoped subgraph, usually much smaller than GRAPH_REPORT.md or raw grep output.
- If graphify-out/wiki/index.md exists, use it for broad navigation instead of raw source browsing.
- Read graphify-out/GRAPH_REPORT.md only for broad architecture review or when query/path/explain do not surface enough context.
- After modifying code, run `graphify update .` to keep the graph current (AST-only, no API cost).
- `graphify-out/` is built locally and is not part of the repository (git-ignored since 2026-12-22). A worktree has none: run the graph commands in the main checkout `C:\rizeonline`.
