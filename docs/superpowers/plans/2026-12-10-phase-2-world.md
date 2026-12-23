# Phase 2 — World: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two real clients on two PCs see each other appear, move, blink and disappear under server-side interest management, chat (general + whisper), travel by gate, town return, channel change and GM/admin teleport between Dorion, Lunaskar, Protean and Death Valley, with refused moves corrected and every state change persisted (spec §17 Phase 2 as amended by Task 2, K113).

**Architecture:** Phase 1 runs one Dorion instance per process with all level actors opened at join. Phase 2 adds a uniform interest grid per instance (`ro-game::interest`) that drives actor channel open/close and TCP observer fan-out. Every remote message is written by the entity from canonical `Unit` state (R-PROTO-6, R-PROTO-9). World learns channels as Rise runs them: channel *n* of zone *M* is zone number *M + n − 1* with its own UDP/TCP port pair from config (K113 Q2). It owns one transfer flow, used by gates, GM teleports and channel changes: final save, then `TeleportHash`, then a LoginType 2 reconnect. The Socket.IO chat service (`ro-social`) learns identity and presence from World by messages only (R-ARCH-3). Every Phase 2 wire record is first a catalog record (R-PROTO-4). The K112 implementation matrix tracks every Phase 2 row until the phase gate.

**Tech Stack:** As Phase 1 (spec §6.4): Rust 1.100.1, tokio 1.53 LTS, axum 0.8, rustls 0.23 + aws-lc-rs, socketioxide `=0.19.1`, sqlx 0.9, slotmap, arc-swap, glam, tracing, metrics; tests with cargo-nextest, insta, proptest. A new workspace dependency is named in the task that needs it, with the reason in the commit message (R-RUST-10). No new dependency is expected.

**Spec:** `docs/superpowers/specs/2026-12-06-rust-server-design.md` (§8 routing as amended by Task 2, §9.4 change tracking, §9.5 interest management, §10 backpressure, §11.4 persistence and handover, §13 anti-cheat, §14 admin, §17 Phase 2 criteria written by Task 2 = the exit gate, §20 channel defaults). Decisions: `docs/brainstorm/2026-12-06-decision-log.md`. For this phase the main ones are K12, K13, K18, K20, K22, K34, K63, K75, K91 (6)(7), K93, K94 P4/P7, K96, K98 O-3, K99, K103, K106–K112 and **K113 (the user's answers to this plan's questions)**. Planning inputs: `.superpowers/sdd/phase-2-planning/scope-and-questions.md` (scope rows P2-01…P2-26, RE needs R-01…R-15, risks) and `answers.md`. Phase 1 state: `.superpowers/sdd/2026-12-08-phase-1-enter-world/progress.md`, `docs/phase-0/gap-list.md` (rows G-P2-01…G-P2-16, G-P1-31/32/34), `docs/phase-1/{e2e-1.md, e2e-2.md, guessed-values.md, character-values.md}`.

## Global Constraints

- **Timers (controller ruling, Phase 1 Task 16 review):** waits and deadlines inside async tasks (transfer deadlines, chat rate buckets, reconnect grace, the tick interval) use tokio's timer, tested with paused tokio time. The injected `Clock` (R-ARCH-8) supplies every value that enters game state, logs or metrics (timestamps, expiries, protection windows, cooldowns). A test that needs a deadline drives paused time, never the wall clock.
- **Binding documents:** `docs/rules/code-and-architecture-rules.md` (compliance is mandatory), the decision log and the spec. Every subagent prompt contains their paths and the full text of its task (R-PROC-1). It also contains the graph rule (R-PROC-8: `graphify query/def/callers/outline` before grepping; the graph lags the Phase 1 code until the controller runs `graphify update .`, so fall back to `rg` when `def` finds nothing; implementers never run `graphify update`) and the parallel contract `C:\rizeonline\.superpowers\sdd\2026-12-06-phase-0-foundation\parallel-contract.md`. Reviews use the R-PROC-4 checklist.
- **Unresolved field = stop (R-PROTO-1/2).** A task must not code a field whose meaning, type, unit or range is missing from the catalog. Look it up in this order: the authoritative sources, the Node peer (`rizeonlinenodejs`), then pcap/dump/SDK. If it is still open, the implementer reports NEEDS_CONTEXT and the controller asks the user (K43). The K85 rule from Phase 1 still applies: struct arrays and members without meaning are sent **empty**.
- **K113, applied in the tasks named:** Q1 the evidence comes from existing captures, peer RE and live reads of our own client, plus **one** short proxied official session for the three open points: channel change, the zone number of channel 2 and the relevancy distance (Tasks 3–8, 13). Q2 channel *n* of zone *M* = zone number *M + n − 1* with its own UDP/TCP port pair from config, and spec §8 is amended (Tasks 2, 17, 24). Q3 channels are built so they can open and close at runtime; for now each zone has a fixed channel count from config (Task 17). Q4 relevancy uses a uniform grid with enter/exit radius from the client classes' `NetCullDistanceSquared` and the captures, plus hysteresis, a per-player cap and distance priority (Tasks 3, 10, 14, 19). Q5 chat is Socket.IO only: general (scope per R-08, default server-wide) and whisper; party/clan lines are accepted and logged, then delivered in Phase 6; TCP 0x27 is decoded and logged only (Tasks 8, 18, 30). Q6 the zones are Dorion 7000, Lunaskar 2000, Protean 1000 and Death Valley 6000 (Tasks 9, 24). Q7 the teleport sources are gates (c2s 0x05/0x03), town return (`TownForce`) and GM/admin teleport. The gate level range and click distance 2500 cm (K75, guessed) are enforced. The money functions (`has_gold` / `lose_gold` / `gain_gold`, HDKO style) are written now but always succeed until Phase 3 (K129; was Phase 4): the gate cost is computed and logged, never deducted (Tasks 25, 27, 29). Q8 a refused move is corrected (the last accepted position is sent) and the interval is capped. Phase 2 never kicks for movement: it only logs (Task 22). Q9 Phase 2 builds the s2c 0x24 speed push and the speed-modifier path; mount summon (0x33) is Phase 4 (Task 23). Q10 there is **no bot client**. Multi-player checks use two real clients on two PCs, and the development profile binds a LAN address for those checkpoints (Tasks 12, 26, 31, 32). Q11 GM commands come from the admin API (loopback) and the client's in-game GM RPCs, gated by account authority (K94 P4); there are no chat text commands (Task 29). Q12 the appearance RPCs (`ServerHideHelmet`, `HelmetHidingEquip_Server`, `ChangeCapeSkinBonusType`) are Phase 4 (Task 1). Q13 there is **no load test** in Phase 2: bandwidth metrics only, load in Phase 8.
- **Carried decisions:** K108 (the speed-check interval after idle starts at max(anchor, now − 1 s)) stays, and Task 22 adds correction on top of it. K109 test databases: one rollback DB plus a pool of at most 4, `TestDb::tx()` for normal DB tests and `TestDb::pooled()` only for tests that must commit. Snapshot-import tests are in the `heavy` category (`all` only, never `affected`). K110 `auto_register` stays on. K111 the blink is the abnormal type Blinking (4), ended by s2c 0x09 {state_tag 3, value 1} after 15.05 s; Phase 2 extends it to observers (G-P2-16, Task 20). K112: every record a task implements gets `impl = "implemented"` in the catalog and a registered test that proves the matrix's `tested` column, in the same task. A record whose owning phase changes is changed in the catalog with the reason in its `source`.
- **Catalog first (R-PROTO-4):** a new message, field, event, constant or fact goes into `catalog/` with `source` and `status`, then `cargo run -p ro-codegen -- generate`. Generated code (`crates/ro-protocol/src/generated/`, `docs/protocol/`) is never edited by hand. `ro-codegen check` must be clean before every commit. RE tasks (3–8, 13) write evidence into `docs/phase-2/blockers.md`. Only the catalog tasks (15, 16, and 11 for RPC 304) change catalog records.
- **No replay (R-PROTO-9):** no pcap bytes, hex strings or blobs in production code. Another player's spawn list, movement broadcast, blink and channel open are produced from that player's canonical `Unit`, never forwarded from the client's blob or copied from a capture (spec §4 anti-goal; `docs/brainstorm/authoritative-source-map.md` §10 "world events").
- **Guessed values (R-PROTO-10):** every value used with `status = guessed` gets one line in `docs/phase-2/guessed-values.md`: value, used in, source, why guessed, how to observe, task. This covers catalog records, content columns and config defaults we chose. Task 34 presents the register for approval. A guess is never silent.
- **Tick rules (R-ARCH-1/2/3):** no `await`, DB, file or lock wait inside a tick. Inbound uses `try_recv`, outbound `try_send`. Interest, movement, teleport and chat-presence systems produce `Effect`s, and only `apply` mutates. Instances talk to World, to each other and to `ro-social` only by messages.
- **Determinism (R-ARCH-8):** clock, RNG (RandomRadius placement, K98 O-3), credential generator (TeleportHash) and NetGUID allocation are injected. Tests use `ManualClock` and seeded RNGs.
- **Ports and addresses only from config (R-ARCH-9).** Phase 2 values (Task 24): Dorion ch1 7000/27000 and ch2 7001/27001; Lunaskar 2000/22000; Protean 1000/21000; Death Valley 6000/26000 (TCP = UDP + `tcp.port_offset`). Channel 2 numbers stay `guessed` until Task 13 confirms them. Admin stays on loopback in every profile (R-SEC-2).
- **Secrets (R-SEC-1):** `TeleportHash`, `GuidHash`, session keys and the Socket.IO `TKN` never appear in a log line, fixture or document. Log the credential kind and a short hash prefix at most. `captures/session-keys-*` and the key material of the Task 13 session are never opened, copied or cited by content.
- **Errors:** library crates use `thiserror`; `anyhow` only in `ro-server` and tools. No `unwrap`. Money, level, distance and counter arithmetic is `checked_*`/`saturating_*` (R-RUST-2/3). Decode never panics (R-PROTO-7). Violations are typed `ViolationKind` records (R-SEC-3).
- **Tests (R-TEST-1..6):** TDD, red for the right reason first. No soft skip (a DB test without `RO_TEST_DB_URL` fails). Every golden/corpus test calls `ro_pcap::assert_non_vacuous`. Byte-exact tests have no tolerance. Every message a task implements gets the R-PROTO-8 tests: golden where a capture exists, round trip, malformed input.
- **Test queue:** implementers never run `cargo build/test/nextest/clippy` or `scripts/ci.ps1` themselves. "**Queue run** `<cmd>`" means: `powershell -NoProfile -ExecutionPolicy Bypass -File C:\rizeonline\.superpowers\scripts\tq-submit.ps1 -Worktree <task worktree> -Name <task id> -Command "<cmd>"`, then `...\tq-wait.ps1 -Id <job id>`. The printed exit code and log path are the evidence quoted in the task report. "**Queue affected**" is the same submission with `-Scope affected`; never use `-Scope all`, which the controller runs after each merge. While editing, compile feedback comes only from `cargo check -p <crate>` with `CARGO_TARGET_DIR=C:\rizeonline\.superpowers\target-queue`.
- **New test binary:** add its binary id to exactly one category list of `.config/nextest.toml` (quick / db / golden / heavy) and one row to the table in `docs/tools/ci.md`; the category guard is red otherwise.
- **Worktrees (K48):** each task runs in `C:\rizeonline\.superpowers\wt\p2-task-<n>` on branch `phase-2/task-<n>`, created from the integration branch `phase-2-world`. The controller merges them one at a time, with `all` after each merge (run in the detached CI worktree `.superpowers/wt/p2-ci`).
- **Node stays off (R-PROC-6, K91 (10)).** The Task 13 capture proxy runs only while our server is stopped. The two never listen on the same ports at the same time.
- **Language (K42):** documents and comments are in English. Every new document gets one line in `docs/README.md` (index only).
- **Questions (K43, R-PROC-7):** implementers never ask the user; they report NEEDS_CONTEXT, and the controller asks with AskUserQuestion (batches of 4, K49). 🧑 marks a step that needs the user.
- **Target build:** `2026-12-04`. Config, catalog and content must agree, and boot refuses otherwise.
- **Commit message ending:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **Names in Interfaces blocks:** `TcpWriter` and `EncodeError` stand for the body writer and error type of the Phase 1 writers in `crates/ro-game/src/player/tcp_out.rs`; `Placement` is the content placement type (`location_cm`, `rotation`) Phase 1 Task 35 uses. Use the merged types; a name that differs only in spelling is not a plan deviation.

> **Controller additions to the Global Constraints (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):**
> - **K116 replaces "Ports and addresses only from config":** the server list, every listen/advertised address and every port (login, side services, zone/channel endpoints) are rows of the game-server tables (`game.game_server*`, Task 12 port; R-ARCH-9 rewritten). Config keeps the database connection, the loopback admin listener and non-network tunables (channel capacity, interest and correction tunables). Tasks 2, 17, 24, 26 and 27 follow this.
> - **K117 replaces "`all` after each merge":** before each merge the controller runs `-Scope quick,db,golden,codegen,deny` on the integration branch (plus `heavy` when a change touches the import, a mapping or a migration); `all` + `full` run after every fifth completed task and at the phase acceptance. Task worktrees keep `-Scope affected`.
> - **K119 (4) working mode:** RE by the peer; three fixed long-lived development implementers take the next task when they report; three queue slots.
> - **K120:** the development wire log is always on and logs every payload; only catalog `secret` fields are redacted. It is the first evidence source for "what does the client send" (Task 36). Committed documents quote counts, record names and line numbers from it, never payload lines.
> - **RE corrections (review X-7)** apply to every task that reads `docs/phase-2/re/*.md`: TCP = UDP + 20000 (UDP 7000 / TCP 27000); "0x05/0x03" means selector value 3 of the one 0x05 message; the official `/servers` has no channel list; `BeaconTeleportUser` is client-visible (`TeleportUserSucces`); the s2c 0x02/0x02 header carries `u64 actorId` and `blobLen`.
> - **New tasks** (numbered so existing numbers stay): 8a, 18a, 35–40, placed in their waves below.

### Reference sources

Each task lists its own **Sources**. Short names: `scope` = `.superpowers/sdd/phase-2-planning/scope-and-questions.md`; `ledger` = `.superpowers/sdd/2026-12-08-phase-1-enter-world/progress.md`; `T<n>r` / `T<n>rev` = that folder's `task-<n>-report.md` / `-review.md`; `peer-res` / `peer-mv` / `peer-blink` = `.superpowers/sdd/phase-1/peer-re-{results,movement-skillbar,blink}.md`; `cat/…` = `catalog/…`; `poc/…` = `C:/riseonlinepoc/…` (read-only, K2); `hdko/…` = `C:/ko/hdko/Server/…`.

- **What decides a value.** Wire format and values come only from Rise sources, in the order of `docs/brainstorm/authoritative-source-map.md` and R-PROTO-2: catalog, client RE, captures, live reads, the generated prototype matrices. The prototype is a behaviour reference: its docs explain what was found and why. HDKO is **inspiration only** (K9, K40), for designs such as AOI helpers in the world layer (`game/world/RegionVisibility.h`), warp flow (`docs/server/WarpSystem.md`), chat rooms (`docs/server/ChatRooms.md`), movement validation (`docs/server/MovementValidation.md`), GM commands (`docs/server/GMCommands.md`) and money helpers (`has_gold` / `lose_gold`). HDKO is never evidence for a value. Both trees are read-only.
- **Prototype docs for Phase 2** (paths under `C:/riseonlinepoc/`): `docs/network-architecture.md` (channels, `ServerChangeChannel`, `EDoTeleportType::Channel`, `ZoneKanalID`, lines 200–238: names only), `docs/rpc-interaction-handlers.md` (teleport RPCs, lines 40–53), `docs/auxiliary-sockets.md` (chat, lines 340–376), `docs/actor-channel-failure-loop.md` (what a mishandled close does), `docs/udp-channel-map.md`, `docs/replication-inventory.md`, `docs/pc-rpc-sequence.md`, `docs/tcp-field-matrix.md`, `docs/gm-features.md`, `server/components/zone-tcp-server.js:280-306` and `:904-1034` (teleport and movement behaviour only).
- **Captures (facts only, never bytes):** the crowded-zone proxy captures (TCP 22000 Lunaskar, 26000 Death Valley), the four captured zone changes (`cat/tcp/facts.toml:476-512`), `social-records-20261206`, `zone-20261204-141121-multi`. Fixture values reach tests only through `ro-pcap` fixtures under `tests/golden/2026-12-04/`.
- **Not valid for values:** as in the Phase 1 plan ("Reference sources"): `docs/tcp-opcode-reference.md`, `docs/opcodes-group-*.md`, the layouts of `docs/zone-tcp-protocol-v1.md`, status logs.

## Review Focus

1. **Actor channel churn at the interest edge.** A player walks back and forth across the enter/exit radius, or logs out while being opened. Expected: hysteresis means no open/close at every step. A closed channel's NetGUID is never referenced again, a reopen writes the full initial state, and no `ActorChannelFailure` loop occurs (prototype `docs/actor-channel-failure-loop.md`). Tests in Tasks 10, 14, 19.
2. **Many players enter view at once** (town entry, channel change into a crowd). Expected: the opens per connection per tick are capped by the open budget and ordered by distance priority. Unacknowledged packets never exceed the packet-notify window, and no datagram exceeds 1024 bytes (Phase 1 Review Focus 1). Tests in Tasks 14, 19.
3. **A client disappears in the middle of a transfer**: after `TeleportUserSucces`, before the new zone TCP login, or while getting "Teleport Wait". Expected: the character is never in two instances, the old instance's final save holds the destination, the TeleportHash expires after its lifetime and its reserved seat is freed, and a later normal login lands at the destination. Tests in Tasks 27, 28.
4. **Corrections fighting normal play.** Lag spikes, a teleport, a zone change, idle then run (K108), or a speed change pushed by 0x24 while the client still runs at the old cap. Expected: no correction for a move within the effective speed plus tolerance after any server-side position set or 0x24 push, corrections are rate-limited, and nobody is kicked. Tests in Tasks 22, 23.
5. **Whisper and chat edge cases**: whisper to an offline name, to a player in another zone or channel, to a name with different letter case; text with non-ASCII (Turkish) characters, empty or over-long text; a socket flooding messages; a socket whose session ended. Expected: the behaviour R-08 records, UTF-8 safe bounds, typed violations at a rate-limited `warn`, never a panic, and the text never in a log line above `debug`. Tests in Tasks 18, 30.


> **Controller additions to the Review Focus (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** 6. **Churn at the cap and at the timeout.** Two subjects near the cap rank, or a subject that steps out and back within `RelevantTimeout`, must not open/close channels every interest tick (Tasks 10, 14). 7. **Requests answered by the same rule as pushes.** A c2s 0x03/0x05 for a visible id is always answered, for an invisible id never; the client must not be left re-requesting (Task 20; HDKO `game/world/RegionVisibility.h:64-79`).

---

## Execution setup (controller, before Wave 0)

- Phase 1 is accepted (Phase 1 Task 40) and squashed onto `main` (K87 pattern). Create the integration branch `phase-2-world` from that `main` commit. Never push without the user's approval.
- **Early start:** the documentation-only tasks of Wave 0 (2, 3, 4, 5, 6, 7, 8) write only `docs/phase-2/*` and spec text, so they may start while Phase 1 closes (Tasks 39–40). Their documents are committed on `phase-2-world` once it exists. Task 13 needs the real client and waits until the user's Phase 1 sessions are over. The code tasks start after the Phase 1 acceptance.
- Change the default `-Base`/`--base` of `scripts/ci.ps1` and `scripts/ci.sh` to `phase-2-world` in the main checkout, in one commit `chore(ci): affected base for phase 2`.
- Create `docs/phase-2/guessed-values.md` (header and columns as Phase 1) and `docs/phase-2/blockers.md` (one section per R-xx). Add both to `docs/README.md`.
- Send the first peer requests on day one, in this order: **R-01** (Task 3), **R-05** (Task 5), **R-06/R-07** (Task 6), **R-08** (Task 8). They gate the critical path. The others follow when their task starts.
- New questions that come up during execution go through AskUserQuestion (batches of 4, K49) and become K-decisions.


> **Controller additions to the Execution setup (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) The `-Base` default of `scripts/ci.ps1`/`ci.sh` is still `phase-1-enter-world` (Task 1 report, concern 4): make the planned `chore(ci): affected base for phase 2` commit. (2) Create `docs/phase-2/blockers.md` (it does not exist) with one section per R-xx pointing to `docs/phase-2/re/*.md`; copy the newer peer results from `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md` into `docs/phase-2/re/` (review X-13). (3) Day-one requests now: Task 8a to the peer; Task 36 to the user (our server already runs the `phase-2-world` build with the wire log on); Task 37 as soon as an implementer is free. (4) Gate tests need gold on the test characters (client-side check); change gold only while the characters are offline.

## File structure (at the end of this phase)

```
catalog/tcp/opcodes/{actor,movement,other,login,system}.toml  (Task 15)   Phase 2 TCP records
catalog/socketio/events.toml                                  (Task 15)   chatMessage s2c, pmBlock, ClientRegistration
catalog/udp/rpcs/*.toml, catalog/udp/structs.toml, catalog/udp/classes/*.toml,
catalog/builds/2026-12-04/udp/*.toml                          (Tasks 11, 16) Phase 2 RPCs, structs, relevancy facts
crates/
  ro-content/   src/{gate.rs (Task 9), zone.rs (default levels, Task 9)}
  ro-db/        src/repo/character.rs (skill bar save, Task 11; destination save, Task 27)
  ro-game/      src/interest/{mod.rs, grid.rs, visible.rs}           (Tasks 10, 14)
                src/instance/{observers.rs, budget.rs}               (Task 14)
                src/zone/{remote_actors.rs (Task 19), channel_info.rs (Task 17)}
                src/player/{remote_tcp.rs (Task 20), money.rs (Task 27), shortcuts.rs (Task 11)}
                src/movement/{broadcast.rs (Task 21), correction.rs, history.rs, policy.rs,
                              server_set.rs (Task 22), speed_push.rs (Task 23)}
                src/teleport/{mod.rs, town.rs (Task 25), gate.rs (Task 27)}
                src/world/{channels.rs (Task 17), transfer.rs (Task 27), channel_change.rs (Task 28)}
                src/gm/{mod.rs, command.rs, rpc.rs}                  (Task 29)
  ro-social/    src/chat/{mod.rs, binding.rs, route.rs, limit.rs, presence.rs}   (Tasks 18, 30)
  ro-server/    src/{config.rs, wiring.rs, admin_commands.rs}       (Tasks 12, 17, 24, 29)
config/{development.toml, development-lan.toml, production.toml}    (Tasks 12, 24)
docs/phase-2/{guessed-values.md, blockers.md, two-pc-setup.md, official-session.md,
              e2e-a.md, e2e-b.md, e2e-c.md, gap-list.md, acceptance-report.md}
scripts/{phase2-acceptance.ps1, phase2-acceptance.sh}
```

## Dependency graph and parallel waves

| Wave | Tasks (size) | Depends on |
|---|---|---|
| 0 | **1** K112 Phase 2 rows + gate (S), **2** spec §8/§17 amendment (S 🧑), **3** RE relevancy (M, 🧑 optional live read), **4** RE remote players + broadcast (M), **5** RE zone change, gates, town return (M), **6** RE channels offline (M), **7** RE correction, walk/run, 0x24 (M, 🧑 optional live read), **8** RE chat, reconnect, GM RPCs (M), **9** content for the Phase 2 zones (M 🧑), **10** interest grid (M), **11** skill-bar save (S), **12** two-PC development profile (S) | 1: Phase 1 Task 39 · others: — |
| 1 | **13** one proxied official session (S 🧑), **14** instance multi-player core (L) | 13: 3, 6 · 14: 10 |
| 2 | **15** catalog TCP + Socket.IO (M), **16** catalog UDP (M) | 15: 4–8, 13 · 16: 3, 5–8, 13 |
| 3 | **17** World channels (L), **18** chat service core (L), **19** remote players UDP (L), **20** remote players TCP (M), **21** movement broadcast (M), **22** movement validation completion (M) | 17: 2, 6, 13, 16 · 18: 8, 15 · 19: 3, 14, 16 · 20: 4, 14, 15 · 21: 4, 14, 15 · 22: 7, 15, 16 |
| 4 | **23** 0x24 speed push (S), **24** zone endpoints for the Phase 2 zones (M), **25** town return + in-zone teleport (M), **26** 🧑 E2E-A two clients in Dorion (M) | 23: 7, 15, 22 · 24: 9, 17 · 25: 5, 9, 15, 16, 22 · 26: 12, 18, 19, 20, 21 |
| 5 | **27** zone change via gate + money functions (L) | 5, 9, 15, 16, 22, 24, 25 |
| 6 | **28** channel change (L), **29** admin + GM commands (M), **30** chat across zone change and restart (S) | 28: 6, 13, 17, 27 · 29: 8, 16, 25, 27 · 30: 18, 27 |
| 7 | **31** 🧑 E2E-B zones, teleports, channels, GM (M) | 23, 26, 27, 28, 29, 30 |
| 8 | **32** 🧑 E2E-C 30 minutes, live correction, reconnect, skill bar (M) | 11, 22, 23, 31 |
| 9 | **33** 🧑 Phase 2 gap list and guessed-value register (S) | 32 |
| 10 | **34** 🧑 Phase 2 acceptance scripts, report and K112 gate (M) | 33 |

Critical path: 6 → 13 → 16 → 17 → 24 → 27 → 28 → 31 → 32 → 33 → 34. The multiplayer branch (10 → 14 → 19 → 26) runs in parallel and reaches the user first.

> **Controller additions to the waves (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):**
>
> | Wave | New task (size) | Depends on |
> |---|---|---|
> | 0 | **8a** RE residuals, peer batch 2 (M) · **35** K112 Phase 2 row triage (M) · **36** 🧑 live request probe on our server (S) · **38** Phase 1 carry-overs: flaky tests, morph data check (S) · **39** token claims as official (S) | 8a: 3–8 · 35: 1 · 36, 38, 39: — |
> | 1 | **37** 🧑 correction candidates: dev command + live test (S/M) | — (Phase 1 code) |
> | 3 | **18a** clan `teleport-event` reply (S) · **40** admission id on `InstanceInput::Tcp` (S) | 18a: 15, 36 · 40: 14 |
>
> Changed dependencies: 13 also on 8a, 36 · 15 also on 8a, 36, 37 · 16 also on 8a, 36 · 20 also on 8a · 22 also on 37 · 25 also on 36, 37 · 27 also on 8a, 36, 40 · 28 also on 8a, 36, 40 · 31 also on 18a (if U-6 = A) · 34 also on 35.
>
> **Critical path (changed):** 8a/36 → 13 → 16 → 17 → 24 → 27 → 28 → 31 → 32 → 33 → 34 (Task 6 is done by the peer). 35 runs in parallel and must finish before 34; 37 before 22; 40 before 27.
>
> **New user checkpoints:** Task 36 (one session on our server: travel window, gate, town return, GM panel, whisper, social restart, skill bar; optional RPC 95 experiment). Task 37 (the user's client stands still while the server sends each correction candidate; the peer watches the pawn). Questions U-1…U-8 of the review (two AskUserQuestion batches).

🧑 **User checkpoints:**
- Task 2: approve the spec amendment (§8 routing per K113 Q2, §17 Phase 2 criteria).
- Tasks 3 and 7: at most one shared short session with our own client running and UE5CEDumper attached (read-only, no official login), only if the peer cannot do the read.
- Task 9: approve the content changes for the four zones (K46).
- Task 13: the one short proxied official session (K113 Q1).
- Task 26: two clients on two PCs in Dorion (appear, move, blink, disappear, chat).
- Task 31: gates, town return, channel change, GM/admin teleport, persistence.
- Task 32: 30 minutes with two clients, live correction, social reconnect after a restart, skill bar.
- Task 33: gap list and guessed-value review. Task 34: Phase 2 acceptance and the K112 gate.

## Spec §17 Phase 2 acceptance → tasks

The criteria are written into spec §17 by Task 2. This table maps them.

| Criterion | Built in | Proven in |
|---|---|---|
| 1. Two real clients on two PCs in Dorion ch1 see each other appear (name, nation, appearance, equipment visual), move and turn, blink on arrival until it ends, and disappear on logout, disconnect and leaving the interest radius (and reappear) | 10, 14, 19, 20, 21 | 26, 32 |
| 2. Chat: general and whisper with the right sender name and nation; whisper to an offline name; `pmBlock`; party/clan lines logged only; Socket.IO reconnects after a server restart and after a zone change without `invalid URI` | 18, 30 | 26, 32 |
| 3. Zone change by gate Dorion ↔ (Lunaskar, Protean, Death Valley as the gate chain allows), town return, GM/admin teleport. Each lands within the point's RandomRadius, the other client sees the departure or arrival, level range and click distance are enforced, the cost is computed and logged, and the state persists across relogin and restart | 9, 24, 25, 27, 29 | 31 |
| 4. Channels: Dorion ch1 → ch2 → ch1. Different channels do not see each other, 0x35 and the zone name show the channel, the wire zone number is *M + n − 1*, and fill-first uses a small configured capacity | 17, 24, 28 | 31 |
| 5. Movement validation: a too-fast move is refused and corrected (snap back), nobody is kicked, there are no false refusals in 30 minutes of normal play (walk, run, teleports, zone changes), and the anchor is re-seeded at every server-side position set. 0x24 is sent whenever the run cap changes | 22, 23 | 32 |
| 6. Interest: actors outside the radius are not opened (visible-count metric), the login burst no longer opens every level actor, and the packet-notify window never overflows | 10, 14, 19 | 19 (tests), 26 |
| 7. Skill-bar edits survive logout and restart | 11 | 32 |
| 8. Golden (where a capture exists), round-trip and malformed tests for every Phase 2 message; vacuum guards | all | 34 |
| 9. K112 gate: every `phase = 2` record is implemented and tested; no record is without a phase | 1, all | 34 |
| 10. Anti-goal: replay guard green; guessed values listed and approved | all | 33, 34 |

## K112 matrix rows Phase 2 owns

Task 1 sets `phase = 2` on these records. A row marked *(if R-xx)* is conditional. When the named RE shows that the official flow does not use the record, the catalog task (15 or 16) reassigns it with the evidence in `source`, so no record is left without a phase. Records that do not exist yet are created by Tasks 15/16 with `phase = 2`.

- **TCP:** c2s 0x03/0x05 (player-id path); s2c 0x03/0x06 `actor_spawn_compact_remote_list`; s2c 0x02/0x01 `position_set_facing_yaw` *(if R-04/R-05)*; s2c 0x02/0x02 broadcast to observers; s2c 0x05 self transform (correction/teleport); c2s 0x05/0x01 and 0x03/0x0A (G-P1-31/32, unless Phase 1 Task 39 closed them); s2c 0x09 to observers (G-P2-16); s2c 0x24 `actor_max_walk_speed_set`; s2c 0x38 `town_teleport_reject`; c2s 0x05/0x03 gate teleport request (new record); s2c 0x29 `equip_item_visual_multicast` to observers; c2s/s2c 0x27/0x10–0x14 chat subs (decode and log only); s2c 0x27/0x27 and 0x27/0x28 GM message; s2c 0x36 `game_loading_screen` and s2c 0x17 `client_mode_flag_toggle` *(if R-05)*; c2s/s2c 0x01 LoginType 2 path and the "Teleport Wait" refusal; s2c 0x35 per channel.
- **UDP RPCs:** `MMOPlayerState_C.TeleportUserSucces`; `MMOPlayerController_C.ClinetTravelZone`, `ClientCancelPendingMapChange` *(if R-05)*; `ModularPlayerCharacter_C.TeleportFinishServer`, `Client_GateTeleportCostError`, `Client_TeleportBlockStatusRep`, `serverSetMovementMode`, `multiCastSetMovementMode`, the `ServerMove*` family (decoded, or explicitly ignored with evidence), the `ClientAdjustPosition` family *(if R-04)*, `ServerSaveShortCut` (RPC 304), `ChatWhoResponse`; `CharacterHelperComponent_C.TownForce`; `SocialSystemComponent_C.Server_JoinChannelID` *(if R-06)*, `Server_GmTeleport`, `Server_GmUpdateUserPositionByValue`, `Server_GmNotice`, `Server_GmNoticeGlobal`, `Server_GmDisconnectPlayer`, `Server_GmGetUserInfo`, `ReportPMChat`; `ChatArea_Base_C` / `ChatAreaMaradon_C.ReloadZoneClinet`.
- **UDP replication:** remote `ModularPlayerCharacter_C` and `MMOPlayerState_C` opens and closes; `SocialGameState_C.zoneChannelInfo`; NMT `DestructionInfo` *(if R-01/R-15 show a close needs it)*.
- **Socket.IO:** `ClientRegistration`, `chatMessage` c2s/s2c, `pmBlock`, reconnect.
- **Assigned elsewhere by Task 1:** appearance RPCs `ServerHideHelmet`, `HelmetHidingEquip_Server`, `ChangeCapeSkinBonusType` → 4 (K113 Q12); 0x33 mount c2s/s2c → 4 (Q9); 0x27 party/clan subs → 6; 0x84, 0x07, 0x15, 0x26, 0x18/0x01, combat → 3; other 0x29 subs, 0x30, 0x34, 0x40, 0x83 → 4; 0x37, 0x41 → 7; GM RPCs for spawn, kill, level, class and rewards → their system's phase.

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** The matrix holds **187** Phase 2 rows, not the ~60 listed above (engine `MMOPlayerController_C` RPCs, `NPC_C` movement RPCs, `SocialSystemComponent_C` command/PM RPCs, TCP 0x79, NMT `CloseReason`, …). The new **Task 35** gives every one an owning task, an evidence-backed reassignment (K115) or the terminal state the user picks (question U-1); Task 34 depends on it. Corrections to the list above from the RE: remote `MMOPlayerState_C` opens and closes are not a Phase 2 row (R-15: never replicated); `Server_JoinChannelID` is the chat channel, the zone-channel request is the uncatalogued `ServerChangeChannel`; `ServerPlayerGateTeleport`, the clan `teleport-event` and its reply, `ClientGetUserInfo`/`ClientGetUserInfoFailed` are new Phase 2 records; `Client_GateTeleportCostError` follows U-1 (never sent while money always succeeds).

---

## Wave 0 — evidence, matrix and spec

RE tasks (3–8) are controller work run as subagents and peer requests (R-PROC-1 applies to them). Each one writes its section in `docs/phase-2/blockers.md` with evidence (file:line, frame numbers, handler addresses, live-read object paths, never bytes). Each also writes a **catalog change list** consumed by Task 15 or 16, a **conditional-row verdict** for the K112 list above, and the `guessed-values.md` lines for what stays guessed. A point that stays open after offline RE goes into the Task 13 checklist only if it is one of the three K113 Q1 points; any other open point is a question to the user.

### Task 1: K112 — Phase 2 rows in the implementation matrix and the phase gate

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`) — for the running implementer; the steps stay as written:** (1) The matrix has 187 Phase 2 rows, the test table about 60: list every Phase 2 row that is not in `PHASE_TWO_ROWS` in the task report (input for the new Task 35); reassign nothing here (review X-1, T1-1). (2) Name in the report, as "expected, created by Tasks 15/16 with `phase = 2`": c2s 0x05/0x03 gate request, s2c `chatMessage`, `pmBlock`, `ServerChangeChannel`, `ServerPlayerGateTeleport`, `ClientGetUserInfo` / `ClientGetUserInfoFailed`, the clan `teleport-event` and its `message` reply (T1-2). (3) Evidence already moving rows (`Server_JoinChannelID` is the chat channel; `Client_GateTeleportCostError` is never sent while money always succeeds; remote `MMOPlayerState_C` opens disappear, R-15) is Task 15/16/35 work, not Task 1 (T1-3).

**Rules:** K112, R-PROTO-4, R-TEST-2 (plus Global Constraints).

**Sources:** Phase 1 Task 39 (the matrix generator, catalog keys `phase` / implementation state, `docs/protocol/implementation-matrix.md`, the test registry that fills `tested`); this plan's "K112 matrix rows Phase 2 owns"; `scope` §2.3.

**Files:**
- Modify: the catalog records listed above (`catalog/tcp/opcodes/*.toml`, `catalog/udp/rpcs/*.toml`, `catalog/udp/classes/*.toml`, `catalog/socketio/events.toml`), the matrix's phase table (the file Task 39 introduced for open/closed phases)
- Test: `tools/ro-codegen/tests/implementation_matrix.rs` (quick; extend the Task 39 test binary if it exists)

**Interfaces:**
- Consumes: the Phase 1 Task 39 keys and generator. Use the exact key names Task 39 merged. If Task 39 has not merged, stop and report NEEDS_CONTEXT (the controller decides whether to fall back to a hand list checked by a codegen test, scope risk table).
- Produces: every record above has `phase = 2`, and the "assigned elsewhere" records have their phase. The test `every_record_has_a_phase` (hard, always on) and the test `closed_phase_records_are_implemented_and_tested` (hard for every phase marked closed; Phase 2 is open until Task 34). A report line `phase 2: <open> of <total> rows not implemented+tested`, printed by `ro-codegen check`.

- [ ] **Step 1: Tests.** `phase_two_rows_are_assigned` (the list above, as a table in the test, compared with the catalog: every listed record has `phase = 2`; for a conditional row the test accepts either `phase = 2` or a reassignment whose `source` names the R-xx verdict), `appearance_rpcs_belong_to_phase_four`, `mount_records_belong_to_phase_four`, `open_phase_two_reports_and_does_not_fail`, `closing_phase_two_fails_while_a_row_is_open` (temporary phase table in the test).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-codegen --test implementation_matrix` → red.
- [ ] **Step 3: Set the phases in the catalog;** `cargo run -p ro-codegen -- generate`; the matrix doc shows the Phase 2 rows as `stub`.
- [ ] **Step 4: Queue run** the test → green; `ro-codegen check` clean; Queue affected → green.
- [ ] **Step 5: Commit** — `feat(catalog): phase 2 rows of the implementation matrix (K112)`.

### Task 2: 🧑 Spec amendment — channel routing per Rise (§8) and the Phase 2 criteria (§17)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) K116 and K119 (1): the per-channel UDP/TCP port pair comes from the **game-server tables**, not from config; write §8 accordingly and keep it consistent with R-ARCH-9 as rewritten by Task 12 (T2-1). (2) K119 (1) approved the content: Step 3 shows the written diff for confirmation only (T2-2). (3) §8 names both channel carriers as the evidence has them: at login the server picks the channel and returns its endpoint in `/select-character` `ZoneIP`/`ZonePort` (the official `/servers` body has only `ID`, `High`, `Name`; the prototype's "KanalList" is a static reading the capture contradicts); in game the list is `SocialGameState_C.zoneChannelInfo` (wire zone number, "`<Zone> n`", rule flags, **no load**) and the request is `ServerChangeChannel(ChannelNumber 1..n)`, handled as a teleport of type `EDoTeleportType::Channel` (T2-3). (4) Criterion 1's "nation" stays; its wire source comes from Task 8a (T2-4).

**Rules:** K113 Q2/Q3, K12, K34, R-PROC-5, R-PROC-7.

**Sources:** spec §7.2, §8 "Capacity" and "Network routing", §17, §20 (channel defaults); `docs/data/tables/zone_definition.md` §4 decisions 2–3, §5 question 2; `docs/data/event-spawn-model.md:52` ("Dorion 7" = 7006); `cat/udp/structs.toml:47-87` (`BeaconTeleportUser.ZonePort`, `ZoneKanalID`); `scope` §2.4.

**Files:**
- Modify: `docs/superpowers/specs/2026-12-06-rust-server-design.md` (§7.2, §8, §17, §20)

- [ ] **Step 1: Write the §8 amendment.** In "Capacity (K34)": channel *n* of a ZoneDefinition with main zone number *M* runs as its own instance with wire zone number *M + n − 1* (checked arithmetic; a configuration whose channel numbers collide with another zone's number is refused at boot). World picks the channel by fill-first unless the player asks for one (channel change) and binds the result to the credential. In "Network routing": every channel has its own endpoint, a UDP/TCP port pair from config (ZonePort = wire zone number in Rise, TCP = UDP + `tcp.port_offset`). The endpoint still resolves the credential through World, and an endpoint may still serve more than one instance (events, dungeons), so K12 stays true. Replace "the client does not need to know the channel, the same ZonePort serves all channels" with "the client connects to the channel's own port, named in `BeaconTeleportUser.ZonePort` on a transfer and by the login API at selection". Channels are designed to open and close at runtime (World `open_channel` / `close_channel`); Phase 2 opens a fixed count per zone from config at boot (K113 Q3).
- [ ] **Step 2: Write the Phase 2 criteria** into §17 (a "Phase 2 — World" subsection after Phase 1) as the ten criteria of this plan's acceptance table; note K113 Q10 (two real clients on two PCs, no bot client) and Q13 (no load test). Update §20: the two Phase 2 risk lines point to Tasks 13/19 (relevancy) and 27 (TeleportHash), and the channel defaults say which ones K113 settled.
- [ ] **Step 3: 🧑 Approval.** The controller shows the diff to the user (AskUserQuestion); record the approval date in the spec's change note.
- [ ] **Step 4: Commit** — `docs(spec): channel routing per Rise and the Phase 2 criteria (K113)`.

### Task 3: RE — relevancy distances and remote PlayerState (R-01, R-15; 🧑 optional live read)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Close-out (review X-13): the peer delivered this task in `docs/phase-2/re/*.md` and the newer `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md` (git-ignored). The controller copies the newer results and the corrections of review X-7 into `docs/phase-2/re/` (or `docs/phase-2/blockers.md`, created in Execution setup, points there), writes the catalog change list and the register lines, and commits. Residual points go to the new **Task 8a**, the official-only ones to Task 13. (2) Verdict for Tasks 16/19: CDO values verified (pawn, PlayerState, `NPC_C` 80 m, 5/2/5 Hz, priority 3; `MerchantProxyLite_C` 150 m = player stalls, Phase 4); only `WorldSettings` and `SocialGameState_C` are always relevant; **remote `MMOPlayerState_C` is never replicated** (owner only) — remote identity comes over TCP 0x03/0x06 (T3-1). (3) Not read: the chat-area classes (`ChatAreaMaradon_C`, `ChatArea_Base_C`; the official join opened `ChatAreaMaradon_2` on channel 45) and the net driver's `RelevantTimeout` (Unreal closes a channel only after the actor has been non-relevant that long; engine default 5 s) → Task 8a (T3-2, T3-3). (4) Offline parity input for Task 19: the official join opened the 7 of 47 `NPC_C` within about 5.3 k units (`docs/data/tables/map_replicated_actor.md:70`) (T3-4). (5) The per-player cap guess must be ≥ 33, the concurrent movers the official server delivered in the Dorion crowded capture (T3-5).

**Rules:** R-PROTO-1/2, R-PROTO-10, R-PROTO-11, K113 Q1/Q4.

**Sources:** `peer-res:39-40` (peer pawns open on ch 4..27 as SimulatedProxy); the crowded captures (positions from 0x02/0x02, channel opens/closes); `cat/udp/classes/{modular_player_character_c,mmo_player_state_c,npc_c,merchant_proxy_lite_c}.toml`; `docs/brainstorm/authoritative-source-map.md` §10, :144; gap G-P2-05, G-X-04 (`DestructionInfo`); prototype `docs/replication-inventory.md`, `docs/actor-channel-failure-loop.md`, `docs/ue5cedumper-ue58-port.md`.

**Files:**
- Modify: `docs/phase-2/blockers.md` ("R-01 relevancy", "R-15 remote PlayerState"), `docs/phase-2/guessed-values.md`

**Interfaces:**
- Produces for Tasks 10, 14, 16, 19: per class (`ModularPlayerCharacter_C`, `MMOPlayerState_C`, `NPC_C`, `MerchantProxyLite_C`, `WorldSettings`, `SocialGameState_C`, chat areas): `NetCullDistanceSquared`, `bAlwaysRelevant`, `bOnlyRelevantToOwner`, `bNetUseOwnerRelevancy`, `NetUpdateFrequency`, `NetPriority` (CDO values, build-layer facts). The open and close distance of peer pawns measured in the crowded captures (open distance = distance at the channel open bunch; close distance = at the close bunch; sample count and spread written down before measuring, R-TEST-5). Whether a channel close carries `DestructionInfo` or only a close bunch. Which `MMOPlayerState_C` fields render another player's name tag, nation and clan, and whether PlayerStates are always relevant (R-15). The per-player visible count in the crowdiest capture (input for the cap guess).

- [ ] **Step 1: Peer request R-01 + R-15** (send on day one): the CDO values above from the client (class defaults in the pak or a live read), and the R-15 field list.
- [ ] **Step 2: Capture analysis.** With the `ro-pcap` walkers: for every peer pawn channel in the crowded captures, the viewer and subject positions at open and close (0x02/0x02 positions on TCP aligned by time), the close reason, and the visible count over time. Write the table (capture, frames, distance) into `blockers.md`.
- [ ] **Step 3: 🧑 Live read (only if the peer cannot do it):** our client running with our server, UE5CEDumper `read_class` / `read_object` on the CDOs (read-only tools only), batched with Task 7's live read.
- [ ] **Step 4: Verdict.** Enter radius = √`NetCullDistanceSquared` per class (verified when the CDO is read); compare with the measured open distances. If the two disagree by more than the spread written down in Step 2, the radius is one of the K113 Q1 points for Task 13. Write the exit-radius hysteresis and the per-player cap as `guessed` lines with the measured numbers that support them; write the catalog change list for Task 16 (relevancy facts in `catalog/builds/2026-12-04/udp/`).
- [ ] **Step 5: Commit** — `docs(phase-2): relevancy evidence R-01, R-15`.

### Task 4: RE — remote players on TCP and the movement broadcast (R-02, R-03)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Close-out (review X-13): the peer delivered this task in `docs/phase-2/re/*.md` and the newer `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md` (git-ignored). The controller copies the newer results and the corrections of review X-7 into `docs/phase-2/re/` (or `docs/phase-2/blockers.md`, created in Execution setup, points there), writes the catalog change list and the register lines, and commits. Residual points go to the new **Task 8a**, the official-only ones to Task 13. (2) The s2c 0x02/0x02 layout is `[0x02][sub 2][actorKind][u64 actorId][u8 blobLen][SmoothSync blob]` (`phase2-tasks-3-8.md:304-308`; the table at `:265` omits id and length); c2s own movement uses subs 0x22/0x1f (T4-1). (3) Both happen: c2s 0x03/0x05 requests (39/12) **and** s2c 0x03/0x06 pushes (23/9); no TCP remove opcode exists (removal = UDP channel close); `actorKind` 1 is a non-player kind; cadence ≈ 5.7 Hz per sender in Dorion; no self-echo (T4-2, T4-3, T4-5). (4) Open → Task 8a: which ids the client requests (hypothesis after HDKO `game/world/RegionVisibility.h:64-79`: ids it sees but holds no spawn for), the 0x03/0x06 inner sub 0x01 meaning, the nation/clan carriers (T4-2, T4-4). Timestamp re-basing stays open; Task 21 writes the validated owner timestamp (guessed) (T4-6).

**Rules:** R-PROTO-1/2, R-PROTO-6, R-PROTO-9, R-PROTO-10.

**Sources:** `cat/tcp/opcodes/actor.toml:1792-1795` (0x03/0x06), `:2030-2033`; `cat/tcp/opcodes/inventory.toml:850` (0x29 multicast); `cat/tcp/opcodes/movement.toml:203-211` (0x02/0x02); T32r:51, T38ar:36, :85 (Phase 1 Task 38a: 0x03/0x05 answered for level NPCs), T38bb:13; `peer-blink` (0x09 set before the spawn list, frames 1045 → 1063; 28 entries with `abnormal_type_normal`); gap G-P2-16; prototype `server/components/zone-tcp-server.js:904-1034` (behaviour only).

**Files:**
- Modify: `docs/phase-2/blockers.md` ("R-02 remote players on TCP", "R-03 movement broadcast"), `docs/phase-2/guessed-values.md`

**Interfaces:**
- Produces for Tasks 15, 20, 21: when s2c 0x03/0x06 is sent (pushed when a player enters view, or the answer to c2s 0x03/0x05 with player ids); what the official server answers to 0x03/0x05 for player ids; whether any TCP message removes a player (or only the UDP channel close); when 0x29 `equip_item_visual_multicast` and 0x09 reach observers. For 0x02/0x02 s2c: the cadence per observer (every client state, or throttled per tick), whether the sender receives its own, how the s2c blob differs from the c2s one (timestamp re-basing, `actor_kind` values, which fields the server fills), and whether a standing player is re-sent.

- [ ] **Step 1: Peer request R-02 + R-03** (when the task starts).
- [ ] **Step 2: Capture analysis** of the crowded captures and `zone-20261204-141121-multi`: sequence diagrams (frame numbers only) for a peer entering view, moving, standing still and leaving; statistics of 0x02/0x02 intervals per subject per observer (sample size written first).
- [ ] **Step 3: Verdict and catalog change list** for Task 15: every field of the s2c 0x02/0x02 blob with its value source (canonical `Unit` field, server clock, constant fact). A field without a source is a stop.
- [ ] **Step 4: Commit** — `docs(phase-2): remote players on TCP and broadcast evidence R-02, R-03`.

### Task 5: RE — zone change, gates and town return (R-05, R-12)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Close-out (review X-13): the peer delivered this task in `docs/phase-2/re/*.md` and the newer `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md` (git-ignored). The controller copies the newer results and the corrections of review X-7 into `docs/phase-2/re/` (or `docs/phase-2/blockers.md`, created in Execution setup, points there), writes the catalog change list and the register lines, and commits. Residual points go to the new **Task 8a**, the official-only ones to Task 13. (2) **`BeaconTeleportUser` is client-visible**: it is the `TeleportInfo` parameter of the client RPC `MMOPlayerState_C.TeleportUserSucces` (`catalog/udp/rpcs/mmo_player_state_c.toml:918-935`, meanings empty); the peer note "server↔server beacon" is wrong. Its meanings and the completion order come from the client handler and the UDP netconn of the four captured zone changes → Task 8a (T5-1). (3) Gate request carriers: TCP 0x05/0x03 (captured), UDP `ServerPlayerGateTeleport(SelectGateIndex, GateGUID)` (not catalogued), and the travel window's clan Socket.IO `teleport-event {action:"servers", self}` (official reply `message {type:"success", results:[], event:"global-server", self}`, prototype `docs/auxiliary-sockets.md:386`) → Task 36 decides (T5-2). (4) The client refuses a gate locally without the gold ("7000 gold required" seen live); the server's cost must equal the client's `finalCost` (T5-3). (5) 0x38 `TownTeleportReject` = `[flag==1][u8 reason][u32 value]` verified, reason values open (T5-6); `EDoTeleportType {None 0, Channel 1, Gate 2}` (T5-7); `IsBlockedTeleportUsage` / `Client_TeleportBlockStatusRep` exist (T5-5).

**Rules:** R-PROTO-1/2, R-PROTO-9, R-PROTO-10, K63, K75, K98 O-3, K113 Q7.

**Sources:** the four captured zone changes (`cat/tcp/facts.toml:432` "Teleport Wait", `:456-512` token facts and gate GUID); `cat/udp/structs.toml:47-87` (`BeaconTeleportUser`); `cat/udp/rpcs/mmo_player_state_c.toml:845` (`TeleportUserSucces`), `cat/udp/rpcs/mmo_player_controller_c.toml:1783` (`ClinetTravelZone`), `cat/udp/rpcs/modular_player_character_c.toml:1269` (`Client_GateTeleportCostError`), `:5139` (`TeleportFinishServer`); `cat/udp/rpcs/character_helper_component_c.toml:101` (`TownForce`); `cat/tcp/opcodes/movement.toml:538-554` (0x38, guessed); `docs/data/tables/{map_gate,map_gate_destination,teleport_gate,map_start_point,map_level_setting}.md` (teleport_gate.md:39, :71 currency guessed, :77 Dorion cost 10000; map_gate.md:85, :93 GUID duplicates); gap G-P2-01, -02, -06; prototype `docs/rpc-interaction-handlers.md:40-53`, `server/components/zone-tcp-server.js:280-306`; HDKO `docs/server/WarpSystem.md` (inspiration).

**Files:**
- Modify: `docs/phase-2/blockers.md` ("R-05 zone change", "R-12 town return"), `docs/phase-2/guessed-values.md`

**Interfaces:**
- Produces for Tasks 15, 16, 25, 27: the full layout of c2s 0x05/0x03 (string flag, length, the static gate GUID); the meaning of every `BeaconTeleportUser` field (`TeleportError`, `PlayerSesIdx`, `ZoneKanalID`, `ZoneAdress`, `ZonePort`, `TeleportHash`); the exact order of `TeleportUserSucces` / `ReloadZoneClinet` / `SetZoneName` / UDP close / TCP close and any s2c 0x36 or 0x17 in that sequence; whether `ClinetTravelZone`, `TeleportFinishServer` and `ClientCancelPendingMapChange` are used; what triggers `Client_GateTeleportCostError` and what is sent for a level-range refusal or a too-far click; what a same-zone gate does (TCP 0x05 self transform? s2c 0x02/0x01?); the `TownForce` checks and the 0x38 reasons; which start point town return and a cross-zone arrival use (`IsAlwaysSpawnTown`, `IsResetPosition`, nation; G-P2-06); the conditional-row verdicts for 0x36, 0x17, `ClinetTravelZone`, `ClientCancelPendingMapChange`.

- [ ] **Step 1: Peer request R-05** (day one) and **R-12** (with it).
- [ ] **Step 2: Offline replay of the four captured changes as one sequence each** (frame numbers, message names, field meanings; no bytes copied) into `blockers.md`.
- [ ] **Step 3: Gate tables.** For the four Phase 2 zones, list every gate, its destination and `teleport_gate` row (level range, cost, zone), and mark which gates connect the four zones (input for Task 9's chain check).
- [ ] **Step 4: Verdict and catalog change lists** for Tasks 15 and 16. The click distance stays 2500 cm `guessed` (K75) unless a client check is found (then verified with the handler address).
- [ ] **Step 5: Commit** — `docs(phase-2): zone change, gate and town return evidence R-05, R-12`.

### Task 6: RE — channels offline (R-06, R-07)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Close-out (review X-13): the peer delivered this task in `docs/phase-2/re/*.md` and the newer `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md` (git-ignored). The controller copies the newer results and the corrections of review X-7 into `docs/phase-2/re/` (or `docs/phase-2/blockers.md`, created in Execution setup, points there), writes the catalog change list and the register lines, and commits. Residual points go to the new **Task 8a**, the official-only ones to Task 13. (2) Verified: `zoneChannelInfo` = `TArray<ZoneNetworkChannel {m_nZoneNumber, ZoneName, ZoneSpesificParameters: ChannelSpesificRulesData}>` (handle 27, empty in a single-channel zone) plus `CurrentChannelSpesificRules`; **no load field**; the zone-channel request is `MMO_Native_Player.ServerChangeChannel(ChannelNumber)` (1..n), and `Server_JoinChannelID` is the **chat** channel (T6-1, T6-2). (3) Neither `ServerChangeChannel` nor `ServerPlayerGateTeleport` is in the catalog: their RPC index is a Task 8a/36 item (review X-4). (4) `bCanChangeChannelState` (replicated or client-local?) → Task 8a; server-side conditions per question U-8; relogin channel per U-4 (T6-3, T6-4).

**Rules:** R-PROTO-1/2, R-PROTO-10, K34, K113 Q1–Q3.

**Sources:** `cat/udp/classes/social_game_state_c.toml:575` (`zoneChannelInfo`); `cat/udp/rpcs/social_system_component_c.toml:2952` (`Server_JoinChannelID`); `cat/udp/structs.toml:47-87`; `docs/data/tables/zone_definition.md:34-35, :111, :119`, `zone_channel_rule.md`; `docs/data/event-spawn-model.md:52`; prototype `docs/network-architecture.md:200-238` (`ServerChangeChannel`, `EDoTeleportType::Channel`, `ZoneKanalID`: names only); gap G-P2-03, G-P2-07, G-P8-11 (d); Phase 1 Task 34 controller addition (World `Selection.channel`, "Dorion 2").

**Files:**
- Modify: `docs/phase-2/blockers.md` ("R-06 channel change", "R-07 channel numbering"), `docs/phase-2/guessed-values.md`

**Interfaces:**
- Produces for Tasks 13, 16, 17, 28: the `zoneChannelInfo` struct (fields, meaning, how the UI lists channels and their load); what the client sends when the player picks a channel (candidates `Server_JoinChannelID`, a TCP message, `EDoTeleportType::Channel`) and the reply it expects; the conditions and cooldown if any; whether channel 2 of Dorion is zone number 7001 on port 7001/27001; the 0x35 and NMT_Welcome of channel *n*; the "Dorion n" naming; which number `PlayerInfoDb.Zone` / our `game.character.zone` stores (main zone or channel number). Each point is marked *settled offline* or *for Task 13*.

- [ ] **Step 1: Peer request R-06 + R-07** (day one): client BP/native RE of the channel list UI and its request; `ZoneNetWork.KanalID` use.
- [ ] **Step 2: Search the existing captures** for any session not in channel 1 (0x35 zone numbers, `ZoneKanalID` values in `BeaconTeleportUser`).
- [ ] **Step 3: Verdict, Task 13 checklist items** (only the K113 Q1 points still open) **and catalog change list** for Tasks 15/16.
- [ ] **Step 4: Commit** — `docs(phase-2): channel evidence R-06, R-07`.

### Task 7: RE — correction message, walk/run and 0x24 (R-04, R-10, R-11; 🧑 optional live read)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Close-out (review X-13): the peer delivered this task in `docs/phase-2/re/*.md` and the newer `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md` (git-ignored). The controller copies the newer results and the corrections of review X-7 into `docs/phase-2/re/` (or `docs/phase-2/blockers.md`, created in Execution setup, points there), writes the catalog change list and the register lines, and commits. Residual points go to the new **Task 8a**, the official-only ones to Task 13. (2) 0x24 verified (13 bytes; resets `SpeedPercend` to 1.0, so percent modifiers are re-sent after it); no entry push (never captured; the Phase 1 client ran at 450 without it) (T7-2, T7-3). (3) The correction carrier is settled live by the new **Task 37** before Task 22, not only in Task 32: the catalog already says the 0x05 handler performs a SmoothSync teleport of the owner (`catalog/tcp/opcodes/movement.toml:404`), and its selector byte decides the teleport FX (2/3) (T7-1). (4) `ServerMove*` absence is confirmed from our wire log in Task 36 (T7-4).

**Rules:** R-PROTO-1/2, R-PROTO-10, K96, K108, K113 Q8/Q9.

**Sources:** `peer-mv:29-38` (0x24 writes `MaxWalkSpeed` and resets `SpeedPercend` to 1.0; actorId u64 + f32), `:40-49` (no walk/run toggle on the wire; `ServerMove*` RPC 36–42 carry `ClientLoc`/flags); ledger "Peer: discrepancy resolved" (players 450 run / 150 walk; walk cap untouched by 0x24); `cat/tcp/opcodes/movement.toml:175-177` (0x02/0x01, guessed), `:396` (0x05 self transform, G-P1-32), `:518-520` (0x24, never captured); `cat/udp/rpcs/modular_player_character_c.toml:646` (`ClientAdjustPosition`), `:3983` (`ServerMove*`), `:5604` (`serverSetMovementMode`); client handlers 0x145649A50 (0x02), 0x14563E780 (0x24); gap G-P2-11, G-P2-12, G-P1-32; `docs/phase-1/character-values.md` §5.

**Files:**
- Modify: `docs/phase-2/blockers.md` ("R-04 correction", "R-10 walk/run", "R-11 0x24"), `docs/phase-2/guessed-values.md`

**Interfaces:**
- Produces for Tasks 15, 16, 22, 23, 25: which server message moves the own pawn and is honoured by SmoothSync owner authority (s2c 0x05 self transform with `actor_kind` 1 or 3, s2c 0x02/0x01, UDP `ClientAdjustPosition`), with the handler evidence; the 0x24 layout verified from its handler and when the official server sends it (entry? only on change?); whether a custom `CompressedMoveFlags` bit is the run flag and whether the Rise client sends UDP `ServerMove*` at all (our Phase 1 server logs); the verdict for the `ServerMove*` family (decode and use, or decode and ignore with evidence) and the conditional `ClientAdjustPosition` row.

- [ ] **Step 1: Peer request R-04 + R-10 + R-11.**
- [ ] **Step 2: Phase 1 logs:** count `ServerMove*` RPCs received in the e2e sessions (server-e2e1/2 logs; names and counts only).
- [ ] **Step 3: 🧑 Live read (only if the peer cannot do it), batched with Task 3's session:** read-only reads of the pawn's movement component (`MaxWalkSpeed`, SmoothSync authority settings). No write is made: whether the client honours the chosen correction message is proven live in Task 32 Step 2; until then the choice rests on the handler evidence, written down here.
- [ ] **Step 4: Verdict and catalog change lists.**
- [ ] **Step 5: Commit** — `docs(phase-2): correction, walk/run and 0x24 evidence R-04, R-10, R-11`.

### Task 8: RE — chat binding and payloads, Socket.IO reconnect, GM RPC replies (R-08, R-09, R-14 GM part)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Close-out (review X-13): the peer delivered this task in `docs/phase-2/re/*.md` and the newer `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md` (git-ignored). The controller copies the newer results and the corrections of review X-7 into `docs/phase-2/re/` (or `docs/phase-2/blockers.md`, created in Execution setup, points there), writes the catalog change list and the register lines, and commits. Residual points go to the new **Task 8a**, the official-only ones to Task 13. (2) **Whisper targets character ids** (`IRP`), not names; the name→id step is open (candidate Phase 2 rows `Server_isOnline`, `ChatWhoResponse`, `Server_CreatePrivateMessage`) → Tasks 36 and 8a (T8-1). (3) s2c `chatMessage.address` is the sender's ip:port sent to every receiver → question U-3 (T8-2). (4) The handshake keys and the reconnect URL are built in the WebUI JavaScript: the restart repro on our server (Task 36) and an offline read of the WebUI JS (Task 8a) replace the official session for R-09 (T8-3). (5) GM: authority 0 on both 0x03/01/01 and 0x31 or the client's anti-cheat quits; Get* reply names verified, structs open; `Server_Gm*` owning class in doubt (T8-4); the notice carrier stays guessed (T8-5).

**Rules:** R-PROTO-1/2, R-PROTO-10, R-SEC-1, K22, K113 Q5/Q11.

**Sources:** `cat/socketio/events.toml:288-357`; prototype `docs/auxiliary-sockets.md:340-376` (general chat "global, channelId 0"), §6; `docs/phase-0/socketio-spike.md:34, :45-48` (`IRP` 9 strings, open points); captures `social-records-20261206`; `cat/tcp/opcodes/other.toml:478-542` (c2s 0x27 subs, guessed), `:924` (s2c); gap G-P2-09, G-P2-13 (E2E2-2 `payload rejected class=Data`), G-P2-14 (`invalid URI`); `docs/phase-1/e2e-2.md`; T27rev:175, T27-rereview:17; `cat/udp/rpcs/social_system_component_c.toml:2531, :2738, :2878, :2918` (GM RPCs); prototype `docs/gm-features.md`; HDKO `docs/server/ChatRooms.md`, `docs/server/GMCommands.md` (inspiration).

**Files:**
- Modify: `docs/phase-2/blockers.md` ("R-08 chat", "R-09 reconnect", "R-14 GM RPCs"), `docs/phase-2/guessed-values.md`

**Interfaces:**
- Produces for Tasks 15, 16, 18, 29, 30: the meaning of the handshake query `GUID`, `RND`, `TKN` and how the official server binds a socket to a character; the exact c2s `chatMessage` shape the real client sends (E2E2-2; names and types only); the s2c `chatMessage` fields (`PlayerId`, `PlayerName`, `PlayerNation`, `channelId`, `isGM`, `MessageType`, `Message`, `address`) with meanings; message types (1 whisper, 2 general, 5 clan, 8 party; 3/4/6/7 meanings); the general-chat scope (server, zone or channel; default server-wide per K113 Q5); whisper to an offline or unknown name (reply or silence); `pmBlock` shape and effect; `ReportPMChat`; whether the client ever sends TCP 0x27 chat subs; the reconnect URL after a server restart (query keys, path, transport) that ends in `invalid URI`; the replies and multicasts of the GM RPCs (`Server_GmTeleport`, `Server_GmUpdateUserPositionByValue`, `Server_GmNotice`, `Server_GmNoticeGlobal`, `Server_GmDisconnectPlayer`, `Server_GmGetUserInfo`) and the authority value that unlocks the GM UI.

- [ ] **Step 1: Peer request R-08** (day one), **R-09** and **R-14 (GM part)**.
- [ ] **Step 2: Social capture analysis** (event names, key names and types, counts; never chat text or tokens).
- [ ] **Step 3: Verdict and catalog change lists** for Tasks 15 (Socket.IO, 0x27) and 16 (GM RPCs, `ChatWhoResponse`, `ReportPMChat`).
- [ ] **Step 4: Commit** — `docs(phase-2): chat, reconnect and GM RPC evidence R-08, R-09, R-14`.

### Task 8a: RE residuals — peer batch 2 (new)

> **Controller additions:** new task (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`).

**Rules:** R-PROTO-1/2, R-PROTO-10, R-SEC-1, K93, K113 Q1.

**Sources:** the "open" lists of `docs/phase-2/re/*.md` and `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md`; `catalog/udp/rpcs/mmo_player_state_c.toml:918-935` (`TeleportUserSucces` with empty meanings); the UDP netconn of the four captured zone changes; the crowded captures (22000/26000, ids anonymised); `docs/data/tables/map_replicated_actor.md:21` (chat area opened on channel 45); HDKO `game/world/RegionVisibility.h:64-79` (inspiration for the 0x03/0x05 hypothesis).

**Files:**
- Modify: `docs/phase-2/re/*.md` (or `docs/phase-2/blockers.md`), `docs/phase-2/guessed-values.md`

**Interfaces:**
- Produces for Tasks 13, 15, 16, 19, 20, 25, 27, 28, 29: (1) `BeaconTeleportUser` field meanings (`TeleportError`, `PlayerSesIdx`, `ZoneKanalID`, `ZoneAdress`, `ZonePort`, `TeleportHash`) and `ZoneNamePacket`, from the client's `TeleportUserSucces` handler and the UDP netconn of the four zone changes, plus the client-visible order of `TeleportUserSucces` / `ReloadZoneClinet` / `SetZoneName` / UDP close / TCP close; (2) RPC field index and owning class of `ServerChangeChannel`, `ServerPlayerGateTeleport` and the `Server_Gm*` set (class net cache); (3) the ids of each c2s 0x03/0x05 vs the following s2c 0x03/0x06 / 0x03/0x05 in the crowded capture (are requested ids the ones seen without a spawn?); (4) the 0x03/0x06 inner sub 0x01 (u32 + u8) and where a remote player's nation and clan come from (0x03/0x06 field or a replicated pawn field); (5) chat-area CDOs (`bAlwaysRelevant`, `NetCullDistanceSquared`); (6) the net driver's `RelevantTimeout`; (7) `bCanChangeChannelState` (replicated? which class?); (8) the replication condition of `mana`/`MaxMana` (G-P2-18, live `FRepLayout` read); (9) 0x38 reason values (BP/UI table); (10) the GM Get* reply structs and the notice carrier; (11) how the client turns a whisper name into the `IRP` id; (12) the WebUI JavaScript chat handshake (`GUID`/`RND`/`TKN`) and reconnect URL builder, read offline from the pak.

- [ ] **Step 1: Peer request** with the twelve items, ordered by the tasks they unblock (1, 2 for Tasks 16/27/28 first).
- [ ] **Step 2: Record** each answer with source and status; an item that stays open goes to Task 13 only if it is a K113 Q1 point or approved by question U-5, else it is a NEEDS_CONTEXT for the user.
- [ ] **Step 3: Commit** — `docs(phase-2): RE residuals (teleport beacon, RPC indices, remote identity)`.

### Task 9: 🧑 Content for the Phase 2 zones (Dorion, Lunaskar, Protean, Death Valley)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) K119 (2): choose by evidence (peer live reads allowed); every choice without evidence is `guessed` and the controller presents all of them in **one** table (T9-1). (2) Gates are placed, non-replicated level actors (`map_gate`: location, capsule, `click_distance` 2500 guessed): the click-distance check anchors on `map_gate.location_*` (T9-2). (3) Check that the client's "7000 gold required" (live test) matches a `teleport_gate.teleport_cost` row; report it either way (T9-3). (4) Load `content.zone_channel_rule` (0 rows) for Task 17's `ChannelSpesificRulesData`: no row → flags false, `ChannelId` = channel number, `IsRowEnable` guessed (T9-4). (5) Add a pure `resolve_gate(...) -> GateOutcome` helper on top of the lookups (HDKO `docs/server/WarpSystem.md:12-19`) if Task 27 has not (T9-5).

**Rules:** K46, K63, K98 O-3, K106, R-DATA-1..6, R-PROTO-10, K113 Q6/Q7.

**Sources:** `docs/data/tables/{zone_definition,zone_map,map_start_point,map_level_setting,map_gate,map_gate_destination,teleport_gate,map_replicated_actor}.md`; gap G-P2-03, -04, -06, -10; K106 (level actors of all levels; `map_replicated_actor` holds 492 rows / 65 levels); ledger Task 22 (level export v4 at `.superpowers/uexport/2026-12-04-v4`); `crates/ro-content/src/{zone.rs, npc.rs, placement.rs}`.

**Files:**
- Modify: `migrations/content/00NN_phase2_zones.sql` (next free number; only if a table changes), `docs/data/tables/*.md` touched, `docs/data/tables/_approvals.md`
- Create: `crates/ro-content/src/gate.rs`; Modify `crates/ro-content/src/{lib.rs, load.rs, zone.rs}`
- Test: `crates/ro-content/tests/phase2_zones.rs` (db), `tools/ro-import/tests/group_14k.rs` (heavy, only if the import changes)

**Interfaces:**
- Produces for Tasks 24, 25, 27: `ZoneTable::default_level(zone) -> Option<&ZoneLevel>` set for 7000, 2000, 1000, 6000 (the live level per zone; for 2000, 1000 and 6000 chosen among the candidates in zone_definition.md §7, `guessed` unless proven); `ZoneTable::start_points(level_path, nation)` for the four levels; `GateTable::gate(level_path, gate_guid: &str) -> Option<&Gate { position_cm: Vec3, destinations: Vec<GateDestinationId> }>`, `GateTable::destination(id) -> Option<&GateDestination { zone: ZoneId, start_point: StartPointRef, min_level: i16, max_level: i16, cost: u64 }>`; the gate chain report (which of the four zones are reachable from Dorion by gates; a zone not reachable is reached by GM/admin teleport in Task 31).

- [ ] **Step 1: Inventory.** For the four zones: default level candidates and the evidence for each, start points per nation, `map_replicated_actor` rows of each level, gates and destinations (with Task 5 Step 3 when it is ready), GateGUID duplicates (map_gate.md:93).
- [ ] **Step 2: 🧑 Approval (K46):** present the choices (default level per zone, start points, any table change) through the controller; record in `_approvals.md` with the date.
- [ ] **Step 3: Tests:** `default_level_is_set_for_the_four_phase_two_zones`, `every_phase_two_level_has_start_points_for_both_nations`, `gate_lookup_by_level_and_guid`, `gate_destination_carries_level_range_and_cost`, `duplicate_gate_guid_resolves_per_level`, `level_actors_exist_for_every_phase_two_level`.
- [ ] **Step 4: Queue run** `cargo nextest run -p ro-content --test phase2_zones` → red → implement loader (and migration if approved) → green.
- [ ] **Step 5: Register binary; Queue affected → green.**
- [ ] **Step 6: Commit** — `feat(content): zones, start points and gates of the phase 2 zones (K113 Q6)`.

### Task 10: `ro-game` interest grid

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`) — for the running implementer; the steps stay as written:** (1) Radii differ per class (80 m pawn/NPC now, 150 m `MerchantProxyLite_C` later): `candidates()` is queried with the largest exit radius present, then filtered per subject; add a test with two radius classes (T10-1). (2) Cap churn: a visible subject still inside its exit radius must not flap in and out at the cap boundary; evict only for a subject nearer by a margin (or cap new entries only) and add `cap_boundary_does_not_flap`; always-relevant subjects do not count toward the cap (T10-2). (3) Squared 3D distance without a square root (Unreal compares with `NetCullDistanceSquared`); a test that height counts (T10-3). The time hysteresis (`RelevantTimeout`) belongs to Task 14, not here.

**Rules:** spec §9.5, K13, K113 Q4, R-RUST-7, R-ARCH-8, R-TEST-1.

**Sources:** spec §9.5, §6.4; HDKO `game/world/RegionVisibility.h:1-11` (inspiration: AOI helpers in the world layer); Task 3's interfaces (values arrive later through config/facts; the structure does not wait for them).

**Files:**
- Create: `crates/ro-game/src/interest/{mod.rs, grid.rs, visible.rs}`; Modify `crates/ro-game/src/lib.rs`
- Test: `crates/ro-game/tests/interest_grid.rs` (quick, with proptest)

**Interfaces:**
- Produces:
  - `pub struct InterestConfig { pub cell_size_cm: u32, pub hysteresis_pct: u32, pub max_visible: u16, pub update_every_ticks: u16 }` with `validate()` (cell size > 0, max_visible > 0, update_every_ticks > 0); the enter radius is per subject class and comes from the relevancy facts of Task 16 (`InterestRadius { enter_cm: u32 }`, exit = enter × (100 + hysteresis_pct) / 100, checked)
  - `pub struct InterestGrid` with `insert(&mut self, unit: UnitRef, pos: Vec3)`, `relocate(&mut self, unit: UnitRef, from: Vec3, to: Vec3)`, `remove(&mut self, unit: UnitRef, pos: Vec3)`, `candidates(&self, center: Vec3, radius_cm: u32) -> impl Iterator<Item = UnitRef> + '_` (cells overlapping the radius)
  - `pub fn update_visible(current: &VisibleSet, viewer: Vec3, subjects: &[Subject { unit: UnitRef, pos: Vec3, radius: InterestRadius, always_relevant: bool }], cfg: &InterestConfig) -> VisibleDiff { enter: Vec<UnitRef>, leave: Vec<UnitRef> }`: a subject enters inside its enter radius, leaves only outside its exit radius, always-relevant subjects never leave; when more than `max_visible` qualify, the nearest win (ties by `UnitRef` order); `enter` is sorted nearest first
  - `VisibleSet` (ordered, deterministic iteration)

- [ ] **Step 1: Tests:** `subject_inside_enter_radius_enters`, `subject_between_enter_and_exit_radius_stays_and_does_not_enter`, `subject_outside_exit_radius_leaves`, `walking_across_the_edge_does_not_flap` (Review Focus 1), `cap_keeps_the_nearest`, `enter_list_is_sorted_by_distance`, `always_relevant_never_leaves`, `relocate_across_cells_keeps_one_entry`, `candidates_cover_cells_overlapping_the_radius`, proptest `grid_candidates_equal_brute_force_within_radius`, `config_validate_refuses_zero_values`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test interest_grid` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): uniform interest grid with hysteresis, cap and distance priority`.

### Task 11: Skill-bar save (UDP RPC 304 `ServerSaveShortCut`, G-P1-34)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** The empty-slot encoding can be read from a live save on our server (the wire log records RPC 304 payloads, K120) — Task 36 collects it; a NEEDS_CONTEXT here waits for that (T11-1).

**Rules:** R-PROTO-4, R-PROTO-7, R-PROTO-8, R-ARCH-2, spec §11.4, K100/K109.

**Sources:** gap G-P1-34; `peer-mv:78-79`; `cat/udp/rpcs/modular_player_character_c.toml:4463`; G-P1-33 closure (Task 29b: `SkillShortCutDb` = 80 × {`Colum` u8, `slot` u8, 2 fill bytes, `SkillNo` i32}; `game.character_skillbar`); `crates/ro-db/src/repo/character.rs:240` (`CharacterSnapshot`), `:427` (`save_snapshot`).

**Files:**
- Modify: `cat/udp/rpcs/modular_player_character_c.toml` (RPC 304 parameter struct, `phase = 2`), `catalog/udp/structs.toml`; `crates/ro-game/src/zone/udp_join.rs` (dispatch), `crates/ro-db/src/repo/{character.rs, memory.rs}`
- Create: `crates/ro-game/src/player/shortcuts.rs`
- Test: `crates/ro-game/tests/shortcuts.rs` (quick), `crates/ro-db/tests/skillbar_save.rs` (db, `TestDb::tx()`)

**Interfaces:**
- Produces: `pub fn decode_shortcuts(rpc: &ServerSaveShortCut, magic: &MagicTable) -> Result<Vec<Shortcut>, ShortcutError>` with bounds: at most 80 entries, bar 0–7, slot 0–9, no duplicate (bar, slot), `SkillNo` in `content.magic` (the empty-slot encoding from the peer RE; if it is not documented → NEEDS_CONTEXT); a refused message changes nothing and records `MalformedPacket` (R-SEC-3). `Effect::SetShortcuts { unit, shortcuts }` applied to `Player.skill_bar`; `CharacterSnapshot.shortcuts` written in the same save transaction (rows of the character replaced).

- [ ] **Step 1: Catalog** RPC 304's array element struct with `source` (peer RE) → `generate` + `check`.
- [ ] **Step 2: Tests:** `valid_bar_is_applied_and_saved`, `eighty_one_entries_are_refused`, `bar_or_slot_out_of_range_is_refused`, `duplicate_slot_is_refused`, `unknown_magic_id_is_refused`, `refused_message_keeps_the_old_bar`, golden/round-trip/malformed for RPC 304 (golden only if a capture carries it; otherwise round trip + malformed with the reason in the test doc); db `skill_bar_survives_save_and_load`, `save_replaces_previous_rows`.
- [ ] **Step 3: Queue run** both binaries → red → implement → green.
- [ ] **Step 4: Register binaries; Queue affected → green;** matrix row `ServerSaveShortCut` implemented.
- [ ] **Step 5: Commit** — `feat(game): save the edited skill bar (RPC 304, G-P1-34)`.

### Task 12: Two-PC development profile (LAN bind for multi-player checkpoints)

> **Controller additions:** **Replaced by decision K116 (2026-12-10).** The server list and every listen/advertised address and port move to database tables (HDKO GAMESERVER_LIST style); no `development-lan.toml`, no `RO_LAN_IP`. The work started early on branch `phase-2/task-12` (brief `.superpowers/sdd/2026-12-08-phase-1-enter-world/task-12-k116-brief.md`) and merges at the start of Phase 2. `docs/phase-2/two-pc-setup.md` (hosts entries, CA, firewall) stays in scope. The steps below are superseded where they conflict with K116.

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`) — for the running implementer; the steps stay as written:** (1) `docs/phase-2/two-pc-setup.md` covers the setup proven at the Phase 1 close: certificate with the server's LAN IP in the SAN (development CA, git-ignored `certs/`, never committed), the login shim build that targets the server IP (or hosts entries only), `lan_public_ip` (pre-login ticket `ip` claim) as a server-row value, firewall rules for exactly the configured ports, and how to change `advertised_ip` with the admin command when DHCP moves the server (T12-1). (2) Boot warns (not refuses, NAT) when `advertised_ip` is not an address of a local interface (HDKO drops self and unreachable rows at load, `game/world/ZoneServerMap.h:39-55`) (T12-2). (3) K119 (3): `/servers` lists only this process's own open row; add the gap row (multi-server listing) and a test that a second open row is not listed (T12-3). (4) Ruling for Task 17: channel capacity stays a config tunable per (zone, channel), validated against the channel rows (K116) (T12-4).

**Rules:** K113 Q10, R-ARCH-9, R-SEC-2, R-SEC-1, spec §18.2.

**Sources:** `config/development.toml`; Phase 1 Task 34 review I-1 (public_ip checks); `docs/phase-1/e2e-1.md` (redirect: hosts entries + login-URL shim to 127.0.0.1; the client does not check the TLS host name); ledger "Peer: hand-over approved" (ports in use).

**Files:**
- Create: `config/development-lan.toml`, `docs/phase-2/two-pc-setup.md`; Modify `crates/ro-server/src/config.rs`, `docs/README.md`
- Test: `crates/ro-server/tests/config_lan.rs` (quick)

**Interfaces:**
- Produces: a development profile that binds login, social listeners and zone endpoints to a LAN address given by one environment variable (`RO_LAN_IP`, read by the config loader; the address is not committed) with `public_ip` = that address; admin stays on loopback (R-SEC-2); boot refuses a LAN profile whose `public_ip` is loopback or unspecified, and refuses `RO_LAN_IP` missing. `two-pc-setup.md`: what the user does on each PC (hosts entries pointing the login and side-service host names to the server's LAN IP, the CA certificate where the client needs it, Windows firewall rules for exactly the configured ports, `scripts\start.bat development-lan`).

- [ ] **Step 1: Tests:** `lan_profile_binds_every_listener_to_the_lan_ip`, `lan_profile_keeps_admin_on_loopback`, `lan_profile_refuses_loopback_public_ip`, `lan_profile_refuses_missing_lan_ip`.
- [ ] **Step 2: Queue run** → red → implement → green; `scripts\start.bat` accepts the profile name.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(server): development profile for two-PC checkpoints (K113 Q10)`.


### Task 41: Phase 2 enum and struct review (K124, new — wave 0)

> **Controller addition (2026-12-10, user decision K124, amended):** reason/result/mode values are most likely client enums. The review belongs at the START of a phase: in Phase 2 it runs now (wave 0, before Tasks 18, 20–29 code against the records); it covers enums AND the structs/classes/data tables of the Phase 2 systems. Every later phase plan starts with the same task.

**Rules:** K124, R-PROTO-1/2, R-PROTO-4, R-PROTO-10.

**Sources:** `catalog/enums/rise/*.toml` (character, client, npc_world, social, system, trade_economy, …), `catalog/enums/blueprint.toml`, relevant engine enums (ETravelFailure, ENetworkFailure, EChannelCloseReason, ETeleportType); Phase 2 RE (`docs/phase-2/re/*.md`, `.superpowers/sdd/phase-2-re/phase2-tasks-3-8.md`); the Phase 2 rows in `docs/phase-2/row-triage.md`.

**Files:** catalog record fields (enum references), `docs/phase-2/enum-review.md`, `docs/README.md`.

- [ ] **Step 1:** list every enum that belongs to a Phase 2 system (movement, relevancy, zone/channel/gate/teleport, chat/social messages, GM, system messages): e.g. EDoTeleportType, EGateObjectType, EMessageType, EChatChannel(Type), EChatMessageType, ENativeSystemMessageType, EPlayerStateMessageType, EObjectErrorMessageType, MMO_ESystemMessageType, ETravelFailure, ENetworkFailure.
- [ ] **Step 2:** for every Phase 2 wire field that carries a code (0x38 reason, teleport errors, BeaconTeleportUser.TeleportError, chat MessageType, system message types, refusal codes), link it to its enum where the evidence allows (catalog `enum` reference + meaning + status, source cited); where no enum fits, say so (e.g. 0x38: no reject enum found in the net cache — BP-hardcoded, peer 2026-12-10).
- [ ] **Step 3:** list the Phase 2 enums no field uses yet, with the likely owner task.
- [ ] **Step 4:** regenerate (ro-codegen), tests for the enum links (exact values), affected run, commit `feat(catalog): phase 2 enum review (K124)`.

### Task 35: K112 — Phase 2 row triage (new)

> **Controller additions:** new task (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`); depends on Task 1 and question U-1.

**Rules:** K112, K115, R-PROTO-4, R-TEST-2.

**Sources:** `docs/protocol/implementation-matrix.md` (187 Phase 2 rows), Task 1 report (list of rows outside `PHASE_TWO_ROWS`), the RE files, the wire log of Task 36 (which RPCs the client really sends).

**Files:**
- Create: `docs/phase-2/row-triage.md` (one line per Phase 2 row: owning task, or reassignment with evidence, or the U-1 terminal state); Modify: `catalog/**` (`phase`, `source` of reassigned rows; the U-1 state if A), `tools/ro-codegen` (only if U-1 = A adds a state), `docs/README.md`
- Test: `tools/ro-codegen/tests/implementation_matrix.rs` (extend: every Phase 2 row is named in `row-triage.md`)

**Interfaces:**
- Produces: for each of the 187 rows one of: *owned by Task N*; *reassigned to phase P* (K115, evidence in `source`, e.g. `Client_GateTeleportCostError` → 4 with K113 Q7); *U-1 terminal state* (e.g. engine `ClientSetCameraFade`, `ServerPause` never sent/used by Rise: evidence = absent from every capture and from our wire log, test that an incoming one is ignored without effect). The test `every_phase_two_row_is_triaged` (hard) compares the catalog with the document.

- [ ] **Step 1: 🧑 Question U-1** answered (controller).
- [ ] **Step 2: Triage** the rows into `row-triage.md` (groups: engine PlayerController, `NPC_C` movement, `ModularPlayerCharacter_C` extras, social commands/PM, TCP 0x27/0x79, NMT).
- [ ] **Step 3: Test** `every_phase_two_row_is_triaged` → red → apply the catalog changes → green; `ro-codegen check` clean; Queue affected → green.
- [ ] **Step 4: Commit** — `feat(catalog): triage of the phase 2 matrix rows (K112, K115)`.

### Task 36: 🧑 Live request probe on our own server (new)

> **Controller additions:** new task (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`). Our server runs the `phase-2-world` build with the always-on wire log (K120); no code change is needed unless Step 0 finds a gap.

> **Controller additions (Task 35 review, 2026-12-10):** The Task 35 triage moved rows pending this probe (`docs/phase-2/row-triage.md`, take-back rule): every row marked "to be confirmed by Task 36's wire log" that the wire log shows moves back to phase 2 with the evidence (grep the log for all moved phase 8 ids); the seven R-05 rows (`ClientCancelPendingMapChange`, `ClientCommitMapChange`, `ClientPrepareMapChange`, `ClientTravelInternal`, `ServerNotifyLoadedWorld`, TCP 0x36, TCP 0x17) go back to Task 27 if a zone change shows them; check that the client starts with teleports unblocked (`IsBlockedTeleportUsage`), else `Client_TeleportBlockStatusRep` goes back to phase 2 (Task 25).

**Rules:** K120, R-SEC-1, R-PROC-7, R-PROTO-9 (the probe only observes).

**Sources:** `logs/wire.log.<date>`, `docs/tools/wire-dump.md`, `docs/tools/logging.md`; the user's earlier finding (travel window → clan `teleport-event`); prototype `docs/auxiliary-sockets.md:386`.

**Files:**
- Create: `docs/phase-2/live-probe.md` (facts only: class, RPC index and name, parameter names and types, event names and key names, counts, line numbers; never payload values of sensitive fields, never chat text, never `secret` values); Modify `docs/README.md`

**Interfaces:**
- Produces for Tasks 8a, 11, 13, 15, 16, 18, 18a, 25, 27, 28, 29, 30, 35: which carrier the client uses for a gate (TCP 0x05/0x03, UDP `ServerPlayerGateTeleport`, travel window), what the travel window sends after `teleport-event`, `TownForce` parameters, the GM panel's RPCs (class, index, parameters) with authority 0, what the client sends when the user whispers a typed name, the Socket.IO reconnect request after a server restart (path and query key names), the RPC 304 empty-slot encoding, whether any `ServerMove*` arrives, whether the client starts with teleports unblocked (`IsBlockedTeleportUsage`).

- [ ] **Step 0: Check the wire log covers unknown inbound RPC indices** (the class net cache of a pawn RPC not in the catalog). If it does not, the controller adds a development-only line for them first (like G-Q-63/64 for TCP/NMT).
- [ ] **Step 1: Prepare** (controller): one test character with gold (set while offline), one account with authority 0 (SQL), a written script of at most 20 minutes, AskUserQuestion for a time.
- [ ] **Step 2: 🧑 Session:** open the travel window and pick a destination; walk to a gate and use it; town return; open the GM panel (Alt+J) and use teleport, position, notice and user info on the second character; whisper a typed name; general chat; edit and save the skill bar; the controller restarts the server while the client is in game (reconnect); optional: the carried RPC 95 experiment (Cheat Engine clean vs present), if the user wants it.
- [ ] **Step 3: Analyse** the wire log into `live-probe.md` (facts only).
- [ ] **Step 4: Commit** — `docs(phase-2): live request probe on our server (K120)`.

### Task 38: Phase 1 carry-overs — flaky tests G-Q-62 and the morph data check G-P2-21 (new)

> **Controller additions:** new task (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`).

**Rules:** R-TEST-1, R-TEST-4, K105, K109.

**Sources:** `docs/phase-1/gap-list.md` G-Q-62 (runs `20261210102357726`, `20261210104147695`; the sweep test failed merge CI again at the Phase 1 close), G-P2-21 (`docs/data/tables/morph_slider_limit.md` §5 q3).

**Files:**
- Modify: `crates/ro-db/src/test_support.rs` (sweep test), `crates/ro-login/tests/api.rs` (racing-login test), `docs/phase-1/gap-list.md`; Create (if needed) a data-check test under `crates/ro-content/tests/`

**Interfaces:**
- Produces: `sweep_keeps_another_set_used_within_half_an_hour_and_a_rollback_database_in_use` waits for the backend to leave (poll with a bound), never a wall-clock race; the racing-login test uses a deadline independent of debug-build Argon2 under parallel load; G-P2-21 checked offline (every random-button morph value against the K105 union); if any value lies outside, NEEDS_CONTEXT (the user decides widen or clamp).

- [ ] **Step 1:** reproduce each flake under load (queue run with `--test-threads` raised), red for the right reason.
- [ ] **Step 2:** fix both; ten consecutive green runs under load (queue).
- [ ] **Step 3:** G-P2-21 data check test → result in the gap list.
- [ ] **Step 4: Commit** — `test: make the sweep and racing-login tests independent of timing (G-Q-62)`.

### Task 39: Session and character token claims as official (new)

> **Controller additions:** new task (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`). Phase 1 Task 42 removed `kind` from the pre-login ticket (it broke the second-PC login); the session and character tokens still carry it (Task 42 review minor).

**Rules:** R-PROTO-10, R-SEC-1, R-PROTO-4.

**Sources:** `catalog/http/endpoints.toml` (token claim sets of `/login` and the `/characters` ticket), Task 42 report and review, prototype `login-http-api.js:783-818` (character ticket claims).

**Files:**
- Modify: `crates/ro-login/src/` (token issue/verify), the catalog claim records if a claim is missing
- Test: `crates/ro-login/tests/tokens.rs` (quick; or the existing token test binary)

**Interfaces:**
- Produces: the session token and the character ticket carry exactly the official claim sets, in the official order; token kinds stay apart through separate signing keys derived per kind (HKDF of the one secret with a kind label), so a pre-login ticket, a session token and a character ticket cannot be used for one another.

- [ ] **Step 1: Tests:** `session_token_claims_match_the_official_set`, `character_ticket_claims_match_the_official_set`, `a_ticket_of_one_kind_is_refused_as_another` (all pairs).
- [ ] **Step 2: Queue run** → red → implement → green; Queue affected → green.
- [ ] **Step 3: Commit** — `fix(login): official token claims, kinds kept apart by key (R-PROTO-10)`.

---

## Wave 1

### Task 13: 🧑 One short proxied official session (K113 Q1)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) **K114 moved G-P2-26 here:** record the per-route official HTTP samples (`/check`, `/pre-login`, `/servers`, `/characters`, `/create-character`, `/select-character`, `/logout`) in the same session (the login flow already passes through them) (T13-1). (2) Point (c) needs the UDP netconn decoded by the peer (the TCP stream has no viewer position): the proxy captures UDP too. Point (b) records `/select-character` (`ZoneIP`/`ZonePort`) for channel 2, `zoneChannelInfo` with ≥ 2 rows, 0x35 "Dorion 2" and NMT_Welcome (T13-2). (3) Extra points (a gate zone change, a refused town return, a refused channel change) only if the user approves question U-5; drop every point Tasks 8a and 36 already settled (T13-3). (4) The official character needs gold for a gate (T13-4). Depends also on Tasks 8a and 36.

**Rules:** K113 Q1, K93 (no other observation), R-SEC-1, R-PROC-6, R-PROC-7, R-PROTO-9, R-TEST-5.

**Sources:** the checklists of Tasks 3 and 6 (only the points still open); prototype `docs/full-proxy-capture-and-key-extraction.md` ("2026-12-06 UPDATE": hosts and certificate setup), `docs/pcap-all-ports-inventory.md`.

**Files:**
- Create: `docs/phase-2/official-session.md`; Modify `docs/phase-2/blockers.md`, `docs/phase-2/guessed-values.md`, `docs/README.md`

**Interfaces:**
- Produces for Tasks 15, 16, 17, 19, 28: the answers to the three K113 Q1 points only: (a) the channel-change request and its reply, (b) the wire zone number, 0x35 and NMT_Welcome of Dorion channel 2, (c) the open/close distance of another player's pawn (and NPC) measured by walking away and back. Every number with frame references (never bytes, never key material).

- [ ] **Step 1: Prepare.** Our server stopped; the capture proxy prepared for the official server; a written script for the user of at most 15 minutes: log in, note channel 1, open the channel list (screenshot of the list), change to channel 2, stand next to another player, walk straight away until the player disappears, walk back until they reappear, change back to channel 1, log out. Ask the user (AskUserQuestion) for a time.
- [ ] **Step 2: 🧑 Session.** The user runs it with their own account; the controller records start/end times.
- [ ] **Step 3: Analyse** (facts only) into `official-session.md` and the R-01/R-06/R-07 sections; key material and `captures/session-keys-*` are never opened by any agent (R-SEC-1).
- [ ] **Step 4: Restore** the client redirect to our server (user) and confirm.
- [ ] **Step 5: Commit** — `docs(phase-2): official session for channels and relevancy (K113 Q1)`.

### Task 14: Instance multi-player core — visible sets, appear/disappear, observer fan-out, open budget

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Unreal's time hysteresis: a subject outside its exit radius disappears only after `relevant_timeout_ms` (config, guessed 5000 = engine default until Task 8a reads the live value); tests `brief_exit_does_not_close_before_the_timeout`, `return_within_the_timeout_keeps_the_channel` (T14-1). (2) Viewer readiness: no `Appear` for a viewer before it is net-ready (Phase 1 `is_net_ready` / join complete); queued appears flush in distance order when it is (HDKO: what is sent before the client's level load is lost, `docs/server/WarpSystem.md:42-62`); tests `no_appear_before_the_viewer_is_ready`, `appears_flush_in_distance_order_when_ready` (T14-2). (3) Visible sets are recomputed from positions, never only on a cell change (HDKO missed spawns inside one cell, `game/world/World.cpp:351-360`); test `spawn_or_teleport_inside_one_cell_is_seen` (T14-3). (4) Per-class radii use config defaults (80 m, R-01) until Task 16's facts (T14-4).

**Rules:** spec §9.3–§9.5, §10, R-ARCH-1/2/3, R-PROTO-6, K91 (7), K113 Q4.

**Sources:** Task 10 interfaces; `crates/ro-game/src/{effect.rs, instance/*, zone/level_actors.rs}`; T35r:78, T35rev:106 (all-at-join to replace); Phase 1 Review Focus 1.

**Files:**
- Create: `crates/ro-game/src/instance/{observers.rs, budget.rs}`; Modify `crates/ro-game/src/{effect.rs, instance/mod.rs, instance/tick.rs, instance/metrics.rs}`
- Test: `crates/ro-game/tests/visibility.rs` (quick)

**Interfaces:**
- Consumes: Task 10 `InterestGrid`, `update_visible`, `InterestConfig`.
- Produces:
  - The instance keeps one `InterestGrid` of every unit (players, level actors with a placement); `MoveTo` in apply relocates the unit in the grid.
  - Every `update_every_ticks` ticks the compute phase produces `Effect::Appear { viewer: PlayerId, subject: UnitRef }` and `Effect::Disappear { viewer: PlayerId, subject: UnitRef, reason: DisappearReason }` (`OutOfRange`, `Left`, `Removed`); a player that leaves the instance produces `Disappear { reason: Left }` for every viewer in the same tick.
  - `Observers` reverse index: `observers_of(subject: UnitRef) -> &[PlayerId]`, updated only in apply.
  - `OpenBudget { per_connection_per_tick: u16 }` (config, guessed): appears beyond the budget wait for the next tick in distance order; disappears are never delayed.
  - Seams for Tasks 19–21: `trait AppearSink { fn appear(&mut self, viewer, subject, ctx); fn disappear(&mut self, viewer, subject, reason, ctx); }` called in apply in a fixed order (disappears first, then appears).
  - Metrics: `ro_visible_actors` (histogram per connection), `ro_appear_total`, `ro_disappear_total`, `ro_appear_deferred_total`.

- [ ] **Step 1: Tests:** `two_players_in_range_see_each_other`, `player_out_of_range_is_not_visible`, `leaving_the_instance_disappears_for_every_viewer`, `appear_beyond_the_budget_is_deferred_in_distance_order`, `disappear_is_never_deferred`, `observers_index_matches_visible_sets` (proptest over random moves), `visibility_changes_only_in_apply`, `no_appear_for_self`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test visibility` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): per-connection visible sets, observer index and open budget`.

### Task 37: 🧑 Correction candidates — development command and live test (R-04, new)

> **Controller additions:** new task (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`); its verdict gates Task 22 and the teleport selector of Tasks 25/27.

**Rules:** K113 Q8, R-PROTO-1, R-PROTO-6, R-SEC-2, R-PROC-7.

**Sources:** `docs/phase-2/re/R-04-10-11-own-pawn-movement.md`; `catalog/tcp/opcodes/movement.toml:401-431` (0x05: one message, selector byte; 2/3 play `OnTpPlayerFx`; the handler teleports the owner's SmoothSync), `:175-177` (0x02/0x01, guessed); `catalog/udp/rpcs/modular_player_character_c.toml` (`ClientAdjustPosition`); `crates/ro-admin/src/commands.rs`.

**Files:**
- Create: `crates/ro-server/src/dev_commands.rs` (or extend the admin command module); Modify `crates/ro-server/src/wiring.rs`; Create `docs/phase-2/correction-test.md`
- Test: `crates/ro-server/tests/dev_commands.rs` (quick)

**Interfaces:**
- Produces: development-only `POST /cmd/dev_send_position <character> <candidate> <x> <y> <z> [selector]` with `candidate` ∈ {`transform_0x05`, `facing_0x02_01`, `client_adjust_position`}; each message is written by the player entity from catalog codecs (R-PROTO-6); refused in production at boot and at call time; one `admin:` audit line per call. A candidate whose fields are not resolved in the catalog is not offered (0x02/0x01 only if its fields resolve).
- Verdict in `correction-test.md`: which candidate (and which 0x05 selector) moves the owning client's pawn, whether the teleport FX plays, whether the client keeps sending moves from the new position.

- [ ] **Step 1: Tests:** `dev_send_position_is_refused_in_production`, `each_candidate_is_written_by_the_entity`, `unknown_candidate_is_refused`, `admin_only_on_loopback`.
- [ ] **Step 2: Queue run** → red → implement → green; Queue affected → green; merge.
- [ ] **Step 3: 🧑 Live test:** the user's client stands in Dorion; the controller sends each candidate (selector 1 and 3 for 0x05) to a point a few metres away; the peer reads the pawn position (read-only UE5CEDumper), the user reports what the screen shows; the wire log shows the client's next moves.
- [ ] **Step 4: Record** the verdict; Task 22 uses it. **Commit** — `feat(server): development correction candidates for the R-04 live test`.

---

## Wave 2 — catalog and codegen

### Task 15: Catalog and codegen — Phase 2 TCP and Socket.IO records

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Use the corrected s2c 0x02/0x02 layout (`[0x02][sub 2][actorKind][u64 actorId][u8 blobLen][blob]`) and the RE corrections of review X-7; relabel 0x24 (`ACTOR_VISIBLE`/alpha superseded); 0x05 stays one message with a selector byte (catalog D2), selector meanings from Task 37 (T15-1). (2) New or changed records: c2s 0x05/0x03 (`strFlag` 0x02, u16 length 35, static gate GUID); 0x38 `TownTeleportReject` (`flag`, `reason`, `value`; reason values only if Task 8a found them); Socket.IO c2s `ClientRegistration {clanID, zoneID}`, c2s `chatMessage {IRP?, Message, MessageType}`, s2c `chatMessage` (value sources from R-08; `address` per question U-3), `pmBlock {action?}`; clan `teleport-event` and its `message {event:"global-server"}` reply (Task 18a); authority facts (G-P2-25: 0 GM, 250 limited GM, 1 player, 255 client penalty) (T15-2). (3) Enums `EDoTeleportType` and Socket.IO `MessageType` (1/2/5/8; 3/4/6/7 decode and log) (T15-3). (4) Records whose Phase 2 behaviour is decode-and-log follow the answer to question U-1 (review X-2). Depends also on Tasks 8a, 36 and 37 (T15-4).

**Rules:** R-PROTO-1..5, R-PROTO-8, R-PROTO-10, R-PROTO-11, K112.

**Sources:** the catalog change lists of Tasks 4, 5, 6, 7, 8 and 13 in `docs/phase-2/blockers.md`.

**Files:**
- Modify: `catalog/tcp/opcodes/{actor,movement,other,login,system}.toml`, `catalog/tcp/facts.toml`, `catalog/socketio/events.toml`, `catalog/socketio/facts.toml`, `catalog/builds/2026-12-04/tcp/*.toml` (frame types per K94 P3), generated files
- Test: `crates/ro-protocol/tests/phase2_tcp.rs` (quick), `crates/ro-protocol/tests/phase2_tcp_golden.rs` (golden)

**Interfaces:**
- Produces generated types and codecs for every TCP and Socket.IO row of "K112 matrix rows Phase 2 owns" with a resolved meaning: c2s 0x05/0x03 gate request, s2c 0x03/0x06 (player entries), s2c 0x02/0x02 server form, s2c 0x02/0x01 *(if used)*, s2c 0x05 self transform kinds, s2c 0x09 observer form, s2c 0x24, s2c 0x38 reasons, 0x27 chat subs (decode only), 0x27/0x27–0x28 GM message, 0x36/0x17 *(if used)*, 0x01 LoginType 2 + "Teleport Wait" facts, 0x35 per channel, Socket.IO `ClientRegistration` (corrected), c2s/s2c `chatMessage` (E2E2-2 shape corrected), `pmBlock`, reconnect facts. Each with `source`, `status`, unit, range, frame type and the conditional-row verdicts applied (reassigned rows get their new phase).

- [ ] **Step 1: Write the records** from the change lists; a field with no meaning is a stop (NEEDS_CONTEXT), never a placeholder.
- [ ] **Step 2: Tests:** golden decode/encode of every record with a capture counterpart (`assert_non_vacuous`, NetGUID/actor-id normalised), round trip and malformed input for every record (R-PROTO-8), `chat_message_accepts_the_real_client_shape` (E2E2-2 shape from Task 8, values constructed).
- [ ] **Step 3: Queue run** `cargo run -p ro-codegen -- validate`, `generate`, `check`; the two test binaries → green.
- [ ] **Step 4: Register binaries; guessed lines into the register; Queue affected → green.**
- [ ] **Step 5: Commit** — `feat(catalog): phase 2 TCP and Socket.IO records`.

### Task 16: Catalog and codegen — Phase 2 UDP RPCs, structs, classes and relevancy facts

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) New records: `ServerChangeChannel(ChannelNumber)`, `ServerPlayerGateTeleport(SelectGateIndex, GateGUID)` (index and owning class from Tasks 8a/36; a record without its index is a stop), structs `ZoneNetworkChannel` and `ChannelSpesificRulesData`, `SocialGameState_C.zoneChannelInfo` (handle 27) and `CurrentChannelSpesificRules`, `ClientGetUserInfo` / `ClientGetUserInfoFailed` / `Client_GetActiveZoneList` (structs if decoded), `BeaconTeleportUser` and `ZoneNamePacket` meanings (Task 8a), relevancy facts incl. `MerchantProxyLite_C` and the chat areas; `TeleportHash` marked `secret` (T16-1). (2) **Drop the remote `MMOPlayerState_C` open property set** (R-15); the remote pawn's open set excludes `owner_only` fields, and G-P2-18 (`mana`/`MaxMana` condition) is resolved by Task 8a before remote pawns open (T16-2). (3) Verify the `Server_Gm*` owning class before generating their codecs (T16-3); `bCanChangeChannelState` if it is replicated (T16-4). Depends also on Tasks 8a and 36.

**Rules:** R-PROTO-1..5, R-PROTO-8, R-PROTO-10, R-PROTO-11, K112.

**Sources:** the catalog change lists of Tasks 3, 5, 6, 7, 8 and 13.

**Files:**
- Modify: `catalog/udp/rpcs/*.toml`, `catalog/udp/structs.toml` (`BeaconTeleportUser` meanings, the `zoneChannelInfo` element), `catalog/udp/classes/{modular_player_character_c,mmo_player_state_c,social_game_state_c}.toml` (remote-open fields, `zoneChannelInfo`), `catalog/udp/nmt.toml` (`DestructionInfo` codec *if needed*), `catalog/builds/2026-12-04/udp/*.toml` (relevancy facts per class, handles), generated files
- Test: `crates/ro-protocol/tests/phase2_udp.rs` (quick), `crates/ro-protocol/tests/phase2_udp_golden.rs` (golden)

**Interfaces:**
- Produces generated RPC types and replicated-field codecs for every UDP row of the K112 list with a resolved meaning (teleport RPCs, `TownForce`, movement-mode RPCs, `ServerMove*` decode, `ClientAdjustPosition` *(if R-04)*, `Server_JoinChannelID` *(if R-06)*, GM RPCs, `ChatWhoResponse`, `ReportPMChat`, `ReloadZoneClinet`); relevancy facts `udp.relevancy.<class>.{net_cull_distance_sq, always_relevant, only_relevant_to_owner, net_update_frequency, net_priority}` in the build layer; the remote-open property set of the pawn (`RemoteRole` SimulatedProxy) and PlayerState (R-15).

- [ ] **Step 1: Write the records**; unresolved = stop.
- [ ] **Step 2: Tests:** golden for every RPC/field with a capture counterpart (peer pawn opens on ch 4..27, `TeleportUserSucces` from the four zone changes; values constructed, NetGUID-normalised, `assert_non_vacuous`), round trip + malformed for each (R-PROTO-8).
- [ ] **Step 3: Queue run** validate, generate, check; the two binaries → green.
- [ ] **Step 4: Register binaries; register lines; Queue affected → green.**
- [ ] **Step 5: Commit** — `feat(catalog): phase 2 UDP RPCs, structs and relevancy facts`.

---

## Wave 3 — channels, chat, multiplayer, validation

### Task 17: World channels — numbering, endpoints per channel, open/close, `zoneChannelInfo`

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) **K116:** channels are rows of the game-server tables (endpoint, endpoint-zone and the channel column added by the Task 12 port), not `[[zones]] … channels = […]` in config; the boot checks (colliding wire numbers, duplicate ports, channel gaps) run on the rows inside `validate_network`. Capacity per (zone, channel) lives in config with a default, validated against the rows (K116: non-network tunables stay in config) (T17-1, T12-4). (2) `zoneChannelInfo` has **no load**: replace `ChannelOverview`/`ChannelLoad` → `zoneChannelInfo` by a channel list (wire zone number, "`<Zone> n`", rule flags from `content.zone_channel_rule`) that World sends to every instance of the zone when a channel opens or closes; a one-channel zone sends an empty array (as the official single-channel session); `CurrentChannelSpesificRules` per instance; load feeds only fill-first (T17-2). (3) `/select-character` returns the chosen channel's endpoint; the stored zone follows question U-4 (T17-3). (4) A transfer to a zone no instance serves gets `WorldError::ZoneNotServed` (HDKO `game/world/ZoneServerMap.h:9-16`) (T17-4). Tests to replace: `channel_overview_reaches_every_instance_of_the_zone` → `channel_list_reaches_every_instance_when_a_channel_opens`; `zone_channel_info_reflects_the_overview` → `zone_channel_info_lists_number_name_and_rules`; add `single_channel_zone_sends_an_empty_channel_list`.

**Rules:** spec §8 (as amended by Task 2), K34, K113 Q2/Q3, R-ARCH-3, R-ARCH-9, R-RUST-3.

**Sources:** Task 2, Task 6, Task 13; `crates/ro-game/src/world/{routing.rs, mod.rs, handle.rs}` (`Selection.channel` from registration order today, `Registry::fill_first`); `crates/ro-game/src/zone/mod.rs:78` (`ZoneEndpointConfig`); `crates/ro-server/src/{config.rs, wiring.rs}`; gap G-P2-07, G-P8-11 (d).

**Files:**
- Create: `crates/ro-game/src/world/channels.rs`, `crates/ro-game/src/zone/channel_info.rs`; Modify `crates/ro-game/src/world/{routing.rs, mod.rs, handle.rs}`, `crates/ro-game/src/zone/mod.rs`, `crates/ro-server/src/{config.rs, wiring.rs}`, `config/development.toml`, `config/production.toml`
- Test: `crates/ro-game/tests/channels.rs` (quick), `crates/ro-server/tests/config_channels.rs` (quick)

**Interfaces:**
- Produces:
  - `pub struct ChannelKey { pub zone: ZoneId, pub channel: ChannelNo }` (`ChannelNo(NonZeroU16)`), `pub fn wire_zone_number(zone: ZoneId, channel: ChannelNo) -> Option<ZoneId>` = zone + channel − 1 (checked)
  - Config: per zone `[[zones]] zone = 7000, channels = [{ channel = 1, endpoint = 1, udp_port = 7000 }, { channel = 2, endpoint = 2, udp_port = 7001 }]`, `capacity` per channel; boot refuses a wire zone number that equals another configured zone or channel, a duplicate port, a channel gap (1, 3)
  - World: the channel number comes from config, not registration order; `Registry::fill_first(zone, capacity, taken)` walks channels in number order; `WorldRequest::OpenChannel { key, endpoint, handle }` / `CloseChannel { key }` (close refused while players or reserved seats remain: `WorldError::ChannelBusy`); Phase 2 calls only `OpenChannel` at boot (K113 Q3)
  - `Selection { instance, zone_endpoint, zone, channel: ChannelNo }` and the login API's zone ticket carry the channel's endpoint address (`public_ip`, `udp_port`)
  - `ChannelOverview { zone, channels: Vec<ChannelLoad { channel, players, capacity }> }` sent by World to every instance of the zone when the load changes (rate-limited, guessed interval); `zone::channel_info` turns it into the `SocialGameState_C.zoneChannelInfo` value (layout from Task 16) in apply
  - 0x35 and the zone name of channel *n* use `wire_zone_number` and the "Name n" rule from Task 6

- [ ] **Step 1: Tests:** `channel_two_of_dorion_is_7001`, `wire_number_overflow_is_refused`, `config_refuses_colliding_wire_numbers`, `config_refuses_duplicate_ports_and_gaps`, `fill_first_uses_channel_order_from_config`, `full_channel_sends_the_next_player_to_channel_two` (capacity 2), `close_channel_refused_while_occupied`, `selection_names_the_channel_endpoint`, `channel_overview_reaches_every_instance_of_the_zone`, `zone_channel_info_reflects_the_overview`, `zone_info_0x35_carries_the_wire_number`.
- [ ] **Step 2: Queue run** both binaries → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green;** matrix row `zoneChannelInfo` implemented.
- [ ] **Step 4: Commit** — `feat(game): channels per Rise with their own ports, open/close and zoneChannelInfo (K113 Q2/Q3)`.

### Task 18: Chat service core (`ro-social`) — binding, routing, `pmBlock`, limits

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) **Whisper routing by `IRP` character ids**: deliver to each bound target id and echo to the sender; the name→id step follows Tasks 36/8a. Replace `whisper_to_offline_name_gets_the_offline_reply` and `whisper_name_match_follows_the_client_rule` by `whisper_reaches_every_irp_target_and_echoes_the_sender`, `whisper_to_an_unbound_id_follows_r08` (T18-1). (2) `address` per question U-3 (T18-2). (3) `ClientRegistration {clanID, zoneID}` binds the scope from World's identity, never the client's values; a mismatch is a violation (T18-3). (4) G-P2-24: the side-service session-mismatch line goes to `debug` or is rate-limited, with an R-SEC-3 violation (T18-4). (5) `isGM` = account authority 0; `channelId` = clan id for type 5, else "0" (R-08).

**Rules:** K22, K113 Q5, R-ARCH-3, R-ARCH-5, R-SEC-1, R-SEC-3, R-SEC-4, R-PROTO-7, R-LOG-7/8.

**Sources:** Task 8, Task 15; `crates/ro-social/src/{chat.rs, sio.rs, shape.rs, actor.rs}`; Phase 1 Task 34 controller addition (3) (character directory resolves the session key, never trusts the claim); gap G-P2-09, G-P2-13; T27rev:175, T27-rereview:17 (warn-level flood); HDKO `docs/server/ChatRooms.md` (inspiration).

**Files:**
- Create: `crates/ro-social/src/chat/{mod.rs, binding.rs, route.rs, limit.rs}` (replacing `chat.rs`); Modify `crates/ro-social/src/{lib.rs, config.rs}`, `crates/ro-server/src/wiring.rs` (directory implementation over World)
- Test: `crates/ro-social/tests/chat.rs` (quick)

**Interfaces:**
- Produces:
  - `pub trait ChatDirectory: Send + Sync { fn bind(&self, handshake: &ChatHandshake) -> impl Future<Output = Option<ChatIdentity>> + Send; fn by_name(&self, name: &str) -> impl Future<Output = Option<CharacterId>> + Send; }` with `ChatIdentity { character, name, nation, is_gm, zone, channel }` (implemented in `ro-server` over `WorldHandle`; `ro-social` does not depend on `ro-game`, R-ARCH-5)
  - One chat task owns the socket registry `HashMap<CharacterId, SocketRef>` and a name index (SipHash, R-SEC-4; the name comparison rule from Task 8); a socket that fails binding is disconnected with the Task 8 behaviour
  - Routing: whisper (1) to the bound socket of the name, else the R-08 reply for offline; general (2) to the R-08 scope (default every bound socket); clan (5) and party (8) accepted and logged at `debug` (no text), not delivered (Phase 6); other types per R-08 or `UnexpectedMessage`
  - s2c `chatMessage` built from the sender's `ChatIdentity` (never from client claims); `pmBlock` per Task 8 (a blocked sender's whisper is not delivered)
  - `ChatLimits { messages_per_s, burst, max_text_chars }` (guessed, config): over-limit → `ChatFlood` violation, rate-limited `warn`; bad shape → `MalformedPacket` with the shape (names and types) at `debug`, never the text above `debug`
  - New `ViolationKind` variants are added in `ro-social`'s own violation type (no dependency on `ro-game`)

- [ ] **Step 1: Tests:** `binding_resolves_the_character_from_the_session_not_the_claim`, `unbound_socket_messages_are_refused`, `whisper_reaches_only_the_target`, `whisper_to_offline_name_gets_the_offline_reply`, `whisper_name_match_follows_the_client_rule`, `general_reaches_every_bound_socket` (or the R-08 scope), `sender_fields_come_from_the_identity`, `party_and_clan_lines_are_logged_not_delivered`, `pm_block_stops_whispers_from_the_blocked_name`, `flood_is_limited_and_recorded`, `over_long_and_empty_text_is_refused`, `non_ascii_text_round_trips`, `real_client_shape_is_accepted` (E2E2-2), `text_never_logged_above_debug` (trace-capture test).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-social --test chat` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green;** matrix rows `ClientRegistration`, `chatMessage`, `pmBlock` implemented.
- [ ] **Step 4: Commit** — `feat(social): chat binding, general and whisper routing, pmBlock and limits (K22, K113 Q5)`.

### Task 18a: Clan socket `teleport-event` reply (travel window, new)

> **Controller additions:** new task (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`); only if question U-6 = A and Task 36 shows the travel window uses it.

**Rules:** K22, K119 (3), R-PROTO-4, R-SEC-1.

**Sources:** Task 36; prototype `docs/auxiliary-sockets.md:386`, `server/components/clan-social-server.js:123-126`; `catalog/socketio/events.toml:32` (`teleport-event` in the clan vocabulary, not modeled).

**Files:**
- Modify: `catalog/socketio/events.toml` (records, by Task 15), `crates/ro-social/src/` (clan service handler)
- Test: `crates/ro-social/tests/clan_teleport.rs` (quick)

**Interfaces:**
- Produces: c2s `teleport-event {action:"servers", self}` → s2c `message {type:"success", results:[…], event:"global-server", self}` listing only this process's own shard (as `/servers`, K119 (3)); any other `action` is decoded and logged per Task 36's evidence; the follow-up request of the travel window is routed to Task 27's gate path.

- [ ] **Step 1: Tests:** `servers_action_lists_only_the_own_shard`, `unknown_action_is_logged_not_answered`, round trip + malformed.
- [ ] **Step 2: Queue run** → red → implement → green; Queue affected → green.
- [ ] **Step 3: Commit** — `feat(social): answer the travel window's teleport-event (own shard)`.

### Task 19: Remote players and level actors on UDP — open/close by interest

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) **Never open a remote `MMOPlayerState_C`** (R-15, owner only); open only the remote pawn (SimulatedProxy). Drop "and its `MMOPlayerState_C` (unless always relevant per R-15, then opened at join)" and the test part "and player state" (T19-1). (2) The join keeps only `WorldSettings` and `SocialGameState_C` (plus the chat area if Task 8a finds it always relevant); `NPC_C` open by the 80 m rule. Add the parity test `official_join_opens_the_seven_nearby_npcs` (player position and placements of `map_replicated_actor.md:70`, R-TEST-5) (T19-2). (3) Per-class `NetUpdateFrequency` (pawn/NPC 5 Hz, PlayerState 2 Hz) replaces the 10 Hz guess (closes G-P2-20) (T19-3). (4) `owner_only` fields never reach non-owners (G-P2-18); every replicated level-actor class needs a relevancy fact and boot refuses one without; G-P2-22 (export split, lost-changelist resend with many actors) is in scope (T19-4). (5) Removal is the channel close; `DestructionInfo` only with evidence (Task 13 or E2E-A).

**Rules:** spec §9.4–§9.5, R-PROTO-6, R-PROTO-9, R-ARCH-2/4, R-TEST-3/4, K106.

**Sources:** Tasks 3, 13, 14, 16; `crates/ro-game/src/zone/{level_actors.rs, world_actors.rs, udp_join.rs}`, `crates/ro-game/src/player/replicated.rs`; `peer-res:39-40`; prototype `docs/actor-channel-failure-loop.md`, `docs/udp-channel-map.md`; Phase 1 Task 26/30/33 controller additions (exports never split across partial bunches; `is_net_ready` / `is_replication_paused`; NetGUID cache per instance).

**Files:**
- Create: `crates/ro-game/src/zone/remote_actors.rs`; Modify `crates/ro-game/src/zone/{level_actors.rs, udp_join.rs}`, `crates/ro-game/src/player/replicated.rs`
- Test: `crates/ro-game/tests/remote_actors.rs` (quick), `crates/ro-game/tests/remote_actors_golden.rs` (golden)

**Interfaces:**
- Consumes: Task 14 `AppearSink`; Task 16 remote-open property sets and relevancy facts.
- Produces:
  - `Appear` of a player subject opens its `ModularPlayerCharacter_C` channel (role SimulatedProxy, full initial state from the subject's `Unit`) and its `MMOPlayerState_C` (unless always relevant per R-15, then opened at join); `Disappear` closes them (close bunch; `DestructionInfo` only if Task 3 found it)
  - Level NPC_C actors are opened by `Appear`, not at join (the join keeps only always-relevant actors: WorldSettings, SocialGameState_C, chat area, per Task 3)
  - Change tracking per connection for remote actors (changes the connection has not seen; spec §9.4), replicated only while open
  - No reference to a NetGUID whose export has not been sent to that connection; a reopen re-exports as the engine does

- [ ] **Step 1: Tests:** `appear_opens_pawn_and_player_state_with_full_state`, `disappear_closes_and_releases_the_channel`, `reopen_after_close_sends_full_state_again`, `edge_walking_does_not_churn_channels` (Review Focus 1, 100 cycles), `mass_appear_respects_window_and_datagram_size` (Review Focus 2: 200 subjects, unacked ≤ window, every datagram ≤ 1024 bytes, none ends in a zero byte), `level_npcs_open_by_distance_not_at_join`, `always_relevant_actors_open_at_join`, `no_reference_to_unexported_guid`, `remote_changes_replicate_only_while_open`; golden `remote_pawn_open_matches_capture_layout` (NetGUID-normalised, constructed values, `assert_non_vacuous`).
- [ ] **Step 2: Queue run** both binaries → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green;** matrix rows for remote pawn/PlayerState opens implemented.
- [ ] **Step 4: Commit** — `feat(game): remote players and level actors opened and closed by interest`.

### Task 20: Remote players on zone TCP — spawn list, actor list, equipment visual, blink to observers

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) c2s 0x03/0x05 is answered with the **same predicate as the push** (the visible set; HDKO `game/world/RegionVisibility.h:64-79`); requests are normal traffic (39 in one official session), so a request for a visible id is never a violation; an invisible id gets no answer and at most one Low violation per id. The answer's form (0x03/0x06 or s2c 0x03/0x05) follows Task 8a (T20-1). (2) There is no TCP removal message: drop "Any TCP removal message per Task 4 on `Disappear`" (T20-2). (3) The nation/clan carriers and the 0x03/0x06 inner sub 0x01 (and the 0x03/0x05 post-spawn tail, G-P2-19) are R-PROTO-1 stops until Task 8a; send only resolved members (K85) (T20-3). Depends also on Task 8a.

**Rules:** R-PROTO-6, R-PROTO-9, R-PROTO-8, K111, R-ARCH-2.

**Sources:** Tasks 4, 14, 15; `crates/ro-game/src/zone/tcp_session.rs` (0x03/0x05 answered for level NPCs, Task 38a), `crates/ro-game/src/player/{tcp_out.rs, abnormal.rs}`; gap G-P2-16; `peer-blink`.

**Files:**
- Create: `crates/ro-game/src/player/remote_tcp.rs`; Modify `crates/ro-game/src/zone/tcp_session.rs`, `crates/ro-game/src/player/abnormal.rs`
- Test: `crates/ro-game/tests/remote_tcp.rs` (quick), `crates/ro-game/tests/remote_tcp_golden.rs` (golden)

**Interfaces:**
- Produces:
  - `Player::write_remote_spawn_entry(&self, w: &mut TcpWriter) -> Result<(), EncodeError>` (0x03/0x06 entry from the subject's state, `is_blinking` from its abnormal type) sent to a viewer on `Appear` or as the answer to c2s 0x03/0x05 with player ids, per Task 4
  - c2s 0x03/0x05 with a player id the viewer cannot see → no answer + `UnexpectedMessage` (Low) once per id
  - 0x29 equipment visual multicast to observers when the subject's visible equipment changes (Phase 2 source: the K102 equip path)
  - G-P2-16: a viewer that sees a spawning player gets the 0x09 set before the spawn entry and the 0x09 clear when the subject's protection ends; players already present carry `abnormal_type_normal`
  - Any TCP removal message per Task 4 on `Disappear`

- [ ] **Step 1: Tests:** `appear_sends_the_spawn_entry_from_the_subject_state`, `actor_list_request_for_visible_player_is_answered`, `actor_list_request_for_invisible_player_is_refused_once`, `blink_set_precedes_spawn_entry_for_arriving_player`, `blink_clear_reaches_every_observer`, `present_players_are_not_blinking`, `equipment_change_reaches_observers_only`; golden `remote_spawn_entry_matches_capture` (constructed values, `assert_non_vacuous`); round trip + malformed per message.
- [ ] **Step 2: Queue run** both binaries → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green;** matrix rows 0x03/0x05 (players), 0x03/0x06, 0x09 observers, 0x29 multicast implemented.
- [ ] **Step 4: Commit** — `feat(game): remote players on zone TCP, equipment visual and blink to observers (G-P2-16)`.

### Task 21: Movement broadcast s2c 0x02/0x02 from the validated state

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Corrected layout `[0x02][sub 2][actorKind][u64 actorId][u8 blobLen][blob]` (T21-1). (2) Broadcast per accepted state (the client sends ≈ 5.7 Hz; no extra throttle), no self-echo, `actorKind` 0 for players; keep the accepted state's owner timestamp and world time in `Unit` (checked monotonic per sender) and write them — register line (verbatim vs re-based is open); G-P2-19 angular velocity form stays guessed (T21-2). Replace `cadence_matches_the_evidence` by `every_accepted_state_is_broadcast_once` and add `owner_timestamps_are_monotonic_per_sender`.

**Rules:** R-PROTO-6, R-PROTO-9, R-ARCH-6, R-ARCH-2, R-RUST-7.

**Sources:** Tasks 4, 14, 15; `crates/ro-game/src/zone/tcp_session.rs` (c2s 0x02 → `MoveTo` / `Turn` / `MovementState`), `crates/ro-game/src/movement/speed.rs`; `cat/tcp/opcodes/movement.toml:203-206`.

**Files:**
- Create: `crates/ro-game/src/movement/broadcast.rs`; Modify `crates/ro-game/src/player/tcp_out.rs`
- Test: `crates/ro-game/tests/broadcast.rs` (quick), `crates/ro-game/tests/broadcast_golden.rs` (golden)

**Interfaces:**
- Produces: `Player::write_position_broadcast(&self, w: &mut TcpWriter, now: ServerTime) -> Result<(), EncodeError>` from the accepted `Unit` position, yaw, velocity and mode (never the client blob); sent to `observers_of(unit)` at the cadence Task 4 found (per accepted state or throttled; config only if Task 4 says the official cadence is a rate, guessed otherwise); a refused move is not broadcast; the sender gets its own only if Task 4 says so; a standing player per Task 4.

- [ ] **Step 1: Tests:** `accepted_move_reaches_observers`, `refused_move_is_not_broadcast`, `turn_only_state_is_broadcast_as_turn`, `broadcast_uses_server_state_not_client_blob` (client blob with a different position/timestamp → broadcast carries the accepted values), `non_observers_receive_nothing`, `cadence_matches_the_evidence`; golden `broadcast_layout_matches_capture` (constructed values); round trip + malformed.
- [ ] **Step 2: Queue run** both binaries → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green;** matrix row 0x02/0x02 (s2c broadcast) implemented.
- [ ] **Step 4: Commit** — `feat(game): movement broadcast to observers from the validated state`.

### Task 22: Movement validation — correction, interval cap, history, policy, server-side set

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) **Depends on Task 37** (correction carrier and selector verdict) (T22-1). (2) KO exempts GMs from both speed checks (HDKO `docs/server/MovementValidation.md:17-18, :41`); Rise's rule follows question U-7 — if B, add `gm_mode_moves_are_logged_not_corrected` (T22-2). (3) Positions beyond level bounds: optional, Phase 8 unless cheap (non-finite positions are already refused, `zone/tcp_session.rs:481`) (T22-3).

**Rules:** K18, K94 P7, K96, K108, K113 Q8, spec §13, R-ARCH-2, R-ARCH-6, R-SEC-3, R-PROTO-10.

**Sources:** Tasks 7, 15, 16; gap G-P2-11 (a/b/c); T36r:41, :89-91, :113-116; `crates/ro-game/src/movement/{speed.rs, effective.rs}`, `crates/ro-game/src/effect.rs` (`MoveTo`, `SpeedAnchor`, `RejectMove`); HDKO `docs/server/MovementValidation.md` (inspiration).

**Files:**
- Create: `crates/ro-game/src/movement/{correction.rs, history.rs, policy.rs, server_set.rs}`; Modify `crates/ro-game/src/movement/speed.rs`, `crates/ro-game/src/effect.rs`, `crates/ro-game/src/zone/tcp_session.rs`, `crates/ro-server/src/config.rs`
- Test: `crates/ro-game/tests/correction.rs` (quick)

**Interfaces:**
- Produces:
  - `pub fn server_set_position(unit: UnitRef, to: Placement, now: Instant) -> [Effect; 2]` = `MoveTo` + `SpeedAnchor` (K94 P7, G-P2-11 c); every server-side position set in Phase 2 (correction, town return, gates, GM moves, channel/zone arrival) must use it — Tasks 25, 27, 28, 29 test it on their paths
  - `MoveHistory` (ring of accepted moves, size from config, guessed) and the window check over the history, which removes the two-windows-at-a-boundary allowance (G-P2-11 b)
  - `Effect::CorrectPosition { unit, to: AcceptedMove }`: in apply, the player's connection gets the R-04 message (s2c 0x05 self transform or the message Task 7 chose) with the last accepted position; corrections rate-limited per player (`correction_min_interval_ms`, guessed)
  - `ViolationPolicy` per kind from config: `log` or `correct` (default `correct` for `SpeedExceeded`); `kick` is refused by config validation in Phase 2 (K113 Q8; Phase 8)
  - The interval cap after a correction: the measured interval restarts at the correction time (K108 extended)

- [ ] **Step 1: Tests:** `refused_move_sends_the_last_accepted_position`, `corrections_are_rate_limited`, `no_kick_in_phase_two` (any count of refusals → connection stays; config with `kick` refused), `history_closes_the_window_boundary_allowance`, `interval_restarts_after_a_correction`, `server_set_position_reseeds_the_anchor`, `first_move_after_server_set_is_measured_from_the_destination`, `normal_walk_run_and_turns_are_never_corrected` (recorded speeds at 450/150 with jitter), `correction_message_round_trip_and_malformed`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test correction` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green;** matrix rows s2c 0x05 (correction), `ClientAdjustPosition` *(if used)*, `ServerMove*` (decoded/ignored per Task 7) implemented.
- [ ] **Step 4: Commit** — `feat(game): position correction, move history and server-side position sets (G-P2-11, K113 Q8)`.

### Task 40: Admission id on `InstanceInput::Tcp` (G-P2-23, new)

> **Controller additions:** new task (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`); prerequisite of Tasks 27 and 28 (channel change and re-entry make connection replacements frequent).

**Rules:** R-ARCH-2, R-ARCH-3, R-SEC-3.

**Sources:** `docs/phase-1/gap-list.md` G-P2-23 (R32 M8); `crates/ro-game/src/instance/*` (`PlayerLeave` / `DetachUdp` already carry the admission).

**Files:**
- Modify: `crates/ro-game/src/instance/{mod.rs, input.rs}` (names as merged), `crates/ro-game/src/zone/tcp_session.rs`
- Test: `crates/ro-game/tests/admission.rs` (quick)

**Interfaces:**
- Produces: every `InstanceInput::Tcp` carries the `AdmissionId` of the connection that read it; the instance drops a frame whose admission is not the player's current one (counted metric, `debug` line), like `PlayerLeave` / `DetachUdp`.

- [ ] **Step 1: Tests:** `frame_of_a_replaced_connection_is_dropped`, `frame_of_the_current_connection_is_applied`, `stale_actor_id_from_an_old_connection_is_not_a_violation`.
- [ ] **Step 2: Queue run** → red → implement → green; Queue affected → green.
- [ ] **Step 3: Commit** — `fix(game): ignore TCP frames of a replaced connection (G-P2-23)`.

---

## Wave 4

### Task 23: s2c 0x24 speed-cap push and the speed-modifier path

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** 0x24 resets the client's `SpeedPercend` to 1.0: every percent modifier is re-sent after a 0x24 (none exists in Phase 2; MAGIC_TYPE4 is Phase 3, G-P3-14) and the check judges base × 1.0 from that tick; no push at entry (never captured; the Phase 1 client ran at 450 without it; register line). Tests `percent_modifiers_are_resent_after_0x24` (test-only modifier) and `no_0x24_at_entry` replace `entry_push_follows_the_evidence` (T23-1).

**Rules:** K96, K99, K113 Q9, R-PROTO-6, R-ARCH-2.

**Sources:** Task 7; `peer-mv:29-38`; ledger "Peer: discrepancy resolved"; `crates/ro-game/src/movement/effective.rs` (`SpeedModifierSource`, `EffectiveSpeed`), `crates/ro-game/src/unit.rs`; gap G-P2-12.

**Files:**
- Create: `crates/ro-game/src/movement/speed_push.rs`; Modify `crates/ro-game/src/movement/effective.rs`, `crates/ro-game/src/player/tcp_out.rs`
- Test: `crates/ro-game/tests/speed_push.rs` (quick), `crates/ro-game/tests/speed_push_golden.rs` (golden, only if Task 7 found a capture; else round trip + malformed)

**Interfaces:**
- Produces: `Player::write_max_walk_speed(&self, w: &mut TcpWriter) -> Result<(), EncodeError>` (actor id u64 + f32 run cap from `EffectiveSpeed`); `Effect::SpeedChanged { unit }` produced whenever a `SpeedModifierSource` change moves the effective run cap; in apply the 0x24 is pushed in the same tick (K99) and the speed check uses the same value from that tick, with the anchor re-seeded (`SpeedAnchor`) so the old cap never refuses the first moves at the new cap; sent at entry only if Task 7 says so. Walk/run: judged at the run base unless Task 7 found the run flag (then `Unit::speed.walk_type` from it). Mount summon (0x33) and `walk_type = Mound` are Phase 4 (gap row moved by Task 33).

- [ ] **Step 1: Tests:** `cap_change_pushes_0x24_in_the_same_tick`, `unchanged_cap_pushes_nothing`, `speed_check_follows_the_pushed_cap`, `lowered_cap_does_not_refuse_moves_sent_before_it` (Review Focus 4), `walk_run_judgement_follows_the_evidence`, `entry_push_follows_the_evidence`; round trip + malformed for 0x24.
- [ ] **Step 2: Queue run** → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green;** matrix row 0x24 implemented.
- [ ] **Step 4: Commit** — `feat(game): push the run cap with s2c 0x24 when the effective speed changes (K96, K113 Q9)`.

### Task 24: Zone endpoints for the Phase 2 zones

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) **K116:** the Phase 2 endpoints are game-server rows — the development seed through `ro-import` (never overwriting an existing row) plus SQL/admin commands for an existing dev DB — not `config/development.toml` / `development-lan.toml` (never existed) / `production.toml`; the Files list changes accordingly (T24-1). (2) Document the steps to add Dorion ch2, Lunaskar, Protean and Death Valley to an existing dev DB in `docs/tools/game-servers.md` (T24-2).

**Rules:** K113 Q2/Q6, K106, R-ARCH-9, R-PROTO-9, spec §7.2, §8.

**Sources:** Tasks 9, 17; `crates/ro-server/src/{config.rs, wiring.rs, boot.rs}`; `crates/ro-game/src/zone/{world_actors.rs, level_actors.rs}`; Phase 1 Task 34/35 controller additions (`ZoneSetup::from_content`, the WorldSettings actor name from the level's `map_replicated_actor` row, NPC/player actor id ranges); `docs/data/tables/zone_definition.md` §4 decision 3 (ZonePort = zone number).

**Files:**
- Modify: `config/development.toml`, `config/development-lan.toml`, `config/production.toml`, `crates/ro-server/src/{config.rs, wiring.rs}`, `crates/ro-game/src/zone/world_actors.rs`
- Test: `crates/ro-server/tests/zones_boot.rs` (quick), `crates/ro-game/tests/zone_setup_db.rs` (db)

**Interfaces:**
- Produces: development config with Dorion ch1 7000 + ch2 7001 (capacity 2 each in development for the fill-first check, guessed; production 500, K34), Lunaskar 2000, Protean 1000, Death Valley 6000 (one channel each; production counts from config); each instance built with its zone's default level (Task 9), level actors, WorldSettings name, start points, 0x35 values and NMT_Welcome level; boot refuses a configured zone without a default level or without level actors. Note for production (K29 Linux): ports below 1024 (Protean 1000, login 443) need the bind capability, documented in `docs/tools/` deploy notes.

- [ ] **Step 1: Tests:** `boot_opens_every_configured_channel_endpoint`, `each_instance_uses_its_zone_default_level`, `welcome_names_the_zone_level`, `zone_info_matches_the_zone_row_and_channel`, `boot_refuses_a_zone_without_default_level`, db `level_actors_load_for_each_phase_two_zone`.
- [ ] **Step 2: Queue run** both binaries → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(server): zone endpoints for Dorion, Lunaskar, Protean and Death Valley (K113 Q6)`.

### Task 25: Town return and in-zone teleport

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) `TownForce` = c2s RPC 7; its parameters come from Task 36; the 0x38 reason values are open — until Task 8a finds them a refused town return sends nothing and records a violation (R-PROTO-1). Rise's gates come from R-12; guessed ones go into the register (HDKO's gates and its throttle unit bug, `game/core/GameSession.cpp:10142-10161`, show what to test) (T25-1). (2) The 0x05 selector for a teleport comes from Task 37; honour `IsBlockedTeleportUsage` (T25-2). Depends also on Tasks 36 and 37.

**Rules:** K98 O-3, K94 P7, K113 Q7, R-ARCH-2, R-ARCH-8, R-SEC-3.

**Sources:** Tasks 5, 9, 15, 16, 22; `cat/udp/rpcs/character_helper_component_c.toml:101` (`TownForce`); `cat/tcp/opcodes/movement.toml:538-554` (0x38); `crates/ro-content/src/placement.rs` (`random_point_within`); gap G-P2-06.

**Files:**
- Create: `crates/ro-game/src/teleport/{mod.rs, town.rs}`; Modify the UDP RPC dispatch (`crates/ro-game/src/zone/udp_join.rs`)
- Test: `crates/ro-game/tests/town_return.rs` (quick)

**Interfaces:**
- Produces: `pub fn teleport_within_zone(unit: UnitRef, to: Placement, now: Instant) -> Vec<Effect>` = `server_set_position` (Task 22) + the self-transform message for the player's own client (Task 7's message) — the interest update at the next interest tick produces the observers' `Disappear`/`Appear`; `TownForce` → the R-12 checks → start point of the player's nation (Task 9) with RandomRadius (injected RNG) → `teleport_within_zone`; a refused request sends 0x38 with the R-12 reason; Task 27 reuses `teleport_within_zone` for same-zone gates.

- [ ] **Step 1: Tests:** `town_return_lands_within_the_random_radius`, `town_return_uses_the_nation_start_point`, `town_return_reseeds_the_anchor`, `refused_town_return_sends_0x38_with_the_reason`, `observers_see_departure_and_arrival`, `teleport_within_zone_keeps_the_connection`; round trip + malformed for `TownForce` and 0x38.
- [ ] **Step 2: Queue run** → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green;** matrix rows `TownForce`, 0x38 implemented.
- [ ] **Step 4: Commit** — `feat(game): town return and in-zone teleport (K113 Q7)`.

### Task 26: 🧑 E2E-A — two clients on two PCs in Dorion

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Step 1 is stale (K116): there is no `development-lan` profile and no `RO_LAN_IP`; start normally with game-server rows advertising the LAN IP and run the `docs/phase-2/two-pc-setup.md` preflight (certificate SAN, shim, firewall, `advertised_ip` = current LAN IP) (T26-1). (2) Extra checks: the remote pawn vanishes on a plain channel close (no `DestructionInfo`), the client's 0x03/0x05 requests are answered (wire-log counts), no self-echo, whisper by id (T26-2). (3) Evidence from the wire log as counts, record names and line numbers only; never payload lines (K120 logs sensitive data) (T26-3).

> **Controller additions (Task 35 review, 2026-12-10):** `nmt:DestructionInfo` was moved to phase 3 pending evidence (K121 U-1, G-X-04: plain close bunch or DestructionInfo for a remote player's removal). If the two-client check shows the remote pawn needs DestructionInfo to vanish, take the row back to phase 2 (catalog `phase` and `source` with the evidence, `docs/phase-2/row-triage.md`) and implement it in Task 19's close path.

**Rules:** K113 Q10, R-PROC-6, R-PROC-7, spec §18.2.

**Sources:** `docs/phase-2/two-pc-setup.md` (Task 12); `docs/phase-1/e2e-1.md` (method); prototype `docs/live-kick-investigation.md`, `docs/actor-channel-failure-loop.md`.

**Files:**
- Create: `docs/phase-2/e2e-a.md`; Modify `docs/README.md`

- [ ] **Step 1: Prepare.** Integration branch at the merge of Tasks 12, 14 and 18–21 (and everything merged before them), `all` green; release build through the queue; dev DB migrated and content imported; server started with `scripts\start.bat development-lan` (`RO_LAN_IP` set); tracing `debug` for `ro_game::interest`, `ro_game::zone`, `ro_social::chat`.
- [ ] **Step 2: 🧑 Checkpoint** (AskUserQuestion): PC A and PC B log in with two accounts, enter Dorion ch1 at the same spot. Check: each sees the other appear with name, nation, appearance and equipment visual; the arriving player blinks for the other and the blink ends after ~15 s; walking and turning look smooth on the other screen; walk away until the other disappears, walk back until they reappear; general chat both ways; whisper both ways; whisper to an offline name; PC B logs out → disappears on PC A; PC B reconnects, then pulls its network cable → disappears on PC A after the timeout.
- [ ] **Step 3: Read the logs** into `e2e-a.md` (no credentials, no chat text): appears/disappears, visible counts, violations, close reasons, chat routing lines.
- [ ] **Step 4: Fix rounds:** each failure is a failing test first (R-TEST-1) in the owning crate, fixed through the normal worktree/review/merge cycle, then the checkpoint repeats.
- [ ] **Step 5: Commit** — `docs(phase-2): two clients in Dorion (E2E-A)`.

---

## Wave 5

### Task 27: Zone change via gate — transfer flow, TeleportHash, LoginType 2, money functions

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Accept every gate carrier Task 36 sees (TCP 0x05/0x03, UDP `ServerPlayerGateTeleport`, the travel-window path); code `TeleportUserSucces` only with Task 8a's meanings; the logged cost equals the client's `finalCost` (T27-1). (2) Never save a character that is not fully loaded (HDKO `docs/server/PersistenceSystem.md:33-35`): test `arrival_is_not_saved_before_the_load_completes`; the World answer carries old and new neighbours together (HDKO `game/world/World.h:150-156`) (T27-2). (3) The beacon endpoint (`ZoneAdress`, `ZonePort`, `ZoneKanalID`) comes from the channel rows (K116); `TeleportHash` is `secret` in the catalog and its generator injected (T27-3). (4) `Client_GateTeleportCostError` follows question U-1 (never sent while `AlwaysSucceed`) (T5-4). Characters need gold for the client to send the request (client-side check). Depends also on Tasks 8a, 36 and 40.

> **Controller additions (Task 35 review, 2026-12-10):** (1) Seven rows were moved to phase 8 pending the R-05 completion order (K121 U-1): `MMOPlayerController_C.ClientCancelPendingMapChange`, `ClientCommitMapChange`, `ClientPrepareMapChange`, `ClientTravelInternal`, `ServerNotifyLoadedWorld`, TCP 0x36 `game_loading_screen`, TCP 0x17 `client_mode_flag_toggle`. If Task 36's wire log or the Task 13 order shows any of them in a zone change, take it back to phase 2 (catalog `phase` and `source` with the evidence, `docs/phase-2/row-triage.md`) and implement it here. (2) `Client_GateTeleportCostError` is a phase 4 row now (K113 Q7, K122: money always succeeds until Phase 3 (K129), so the refusal is never sent; the computed cost is logged); Step 4 no longer registers it.

**Rules:** spec §8 (amended), §11.4, K63, K75, K98 O-3, K113 Q7, R-ARCH-3, R-ARCH-7, R-ARCH-8, R-SEC-1, R-RUST-3, R-PROTO-10.

**Sources:** Tasks 5, 9, 15, 16, 22, 24, 25; gap G-P2-01, G-P2-02; `cat/tcp/facts.toml:432, :456-512`; `crates/ro-game/src/world/{credential.rs, session.rs, handle.rs}` (single-use credentials, handover barrier); `crates/ro-game/src/zone/endpoint_tcp/login.rs` (LoginType 1 today); `crates/ro-db/src/repo/character.rs`; HDKO `docs/server/WarpSystem.md`, money helpers (inspiration).

**Files:**
- Create: `crates/ro-game/src/world/transfer.rs`, `crates/ro-game/src/teleport/gate.rs`, `crates/ro-game/src/player/money.rs`; Modify `crates/ro-game/src/world/{mod.rs, handle.rs, credential.rs}`, `crates/ro-game/src/zone/endpoint_tcp/login.rs`, `crates/ro-game/src/zone/tcp_session.rs`, `crates/ro-game/src/persist/*` (destination on final save)
- Test: `crates/ro-game/tests/transfer.rs` (quick), `crates/ro-game/tests/gate.rs` (quick), `crates/ro-game/tests/transfer_db.rs` (db, `TestDb::pooled()` if it must commit)

**Interfaces:**
- Produces:
  - **Money (K113 Q7):** `pub enum MoneyPolicy { AlwaysSucceed }` (the only variant in Phase 2; Phase 3 adds enforcement, K129); `has_gold(player: &Player, amount: u64, policy: MoneyPolicy) -> bool` (true; logs `enough` from the real balance at `debug`), `Effect::LoseGold { unit, amount, reason }` / `Effect::GainGold { … }` applied with the policy (AlwaysSucceed: balance unchanged, one `info` line `gold: cost computed, not deducted` with amount and reason); checked arithmetic for the real computation
  - **Gate:** c2s 0x05/0x03 → `GateTable::gate(level, guid)` (unknown → `UnexpectedMessage`) → click distance ≤ `gate.click_distance_cm` = 2500 (K75, guessed; too far → violation + Task 5 reply) → destination level range (refusal per Task 5) → `has_gold` + `LoseGold` (cost logged) → same zone: Task 25 `teleport_within_zone`; other zone: transfer
  - **Transfer (World-owned):** `WorldRequest::Transfer { character, admission, destination: Destination { zone, channel: Option<ChannelNo>, placement: Placement } }` → World picks the channel (fill-first or the given one), reserves the seat, issues a single-use `TeleportHash` bound to (account, character, target instance) with the credential TTL → the old instance sends `TeleportUserSucces` (`BeaconTeleportUser` from Task 16: endpoint `public_ip`, channel UDP port, channel number, the hash) and the rest of the Task 5 sequence, then removes the player with `LeaveReason::Transfer` and a final save that **writes the destination zone and position** (a client that never arrives logs in at the destination)
  - **LoginType 2:** the endpoint resolves `TeleportHash` + session key through World; while the old instance's final save is pending → s2c 0x01 result 0 with the "Teleport Wait" fact, credential not consumed; after the save → admitted at the destination with `server_set_position` and RandomRadius placement
  - Arrival and departure are seen by observers through Task 14

- [ ] **Step 1: Tests (gate):** `gate_in_range_with_level_starts_the_transfer`, `too_far_click_is_refused_and_recorded`, `level_outside_range_is_refused`, `cost_is_computed_and_logged_not_deducted`, `unknown_gate_guid_is_refused`, `same_zone_gate_uses_teleport_within_zone`, `has_gold_and_lose_gold_always_succeed_in_phase_two`.
- [ ] **Step 2: Tests (transfer):** `teleport_hash_is_single_use_and_expires`, `teleport_wait_does_not_consume_the_hash`, `arrival_waits_for_the_old_final_save`, `final_save_holds_the_destination`, `client_never_arriving_frees_the_seat_and_logs_in_at_destination` (Review Focus 3), `disconnect_between_success_and_login_never_duplicates_the_character`, `beacon_names_the_channel_port_and_number`, `arrival_reseeds_the_anchor`; db `destination_survives_restart`.
- [ ] **Step 3: Queue run** the three binaries → red → implement → green.
- [ ] **Step 4: Register binaries; Queue affected → green;** matrix rows c2s 0x05/0x03, `TeleportUserSucces`, `TeleportFinishServer`, `ReloadZoneClinet`, 0x01 LoginType 2 and the conditional rows that Task 5 confirmed implemented; guessed lines (click distance, cost currency) in the register.
- [ ] **Step 5: Commit** — `feat(game): zone change by gate with TeleportHash, LoginType 2 and money functions (K113 Q7)`.

---

## Wave 6

### Task 28: Channel change flow (+ admin `channel` command)

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) The request is `MMO_Native_Player.ServerChangeChannel(ChannelNumber)` on the pawn's RPC path (index from Tasks 8a/36), not a TCP message and not `Server_JoinChannelID` (chat); the "reply" is the teleport flow; no refusal RPC is known, so a refused change is silent plus a violation; the client gate `bCanChangeChannelState` per Task 8a; conditions per question U-8 (T28-1). (2) `ChannelNumber` is 1..n, validated against the zone's channel rows; same, full and unknown channels are refused (T28-2). Depends also on Tasks 8a, 36 and 40.

> **Official evidence for the change (Task 16b walker and `phase-2/official-align`, controller 2026-12-11):** send `BeaconTeleportUser.ZoneKanalID` = **1**, the observed value: both captured changes carry 1, the change from Dorion 1 to Dorion 2 included (official session 2, frames 5314 and 7990; `docs/phase-2/blockers.md` R-05 #3, register row `BeaconTeleportUser`). It is not the destination channel; its meaning stays open, so the value is registered, not derived. The destination is told by `ZoneID`/`ZonePort` (the channel's wire zone number and port), as captured.

**Rules:** spec §8 (amended), §20, K34, K113 Q2/Q3, R-ARCH-3.

**Sources:** Tasks 6, 13, 17, 27; `cat/udp/rpcs/social_system_component_c.toml:2952` (`Server_JoinChannelID`, if R-06 confirms); gap G-P2-07.

**Files:**
- Create: `crates/ro-game/src/world/channel_change.rs`; Modify the request dispatch named by Task 6 (UDP RPC dispatch or `zone/tcp_session.rs`), `crates/ro-server/src/admin_commands.rs` (create if Task 29 has not)
- Test: `crates/ro-game/tests/channel_change.rs` (quick)

**Interfaces:**
- Produces: the client's channel request (Task 6/13) → conditions and cooldown from the evidence (guessed if not observed) → `WorldRequest::Transfer` with the same zone, the asked channel and the current position (Task 27) → reconnect to that channel's own port pair; refusals (full channel, same channel, cooldown) with the reply Task 6 found; admin `POST /cmd/channel { character, channel }` triggers the same flow. Party/clan same-channel placement is Phase 6 (gap row).

- [ ] **Step 1: Tests:** `channel_change_moves_the_player_to_the_asked_channel`, `full_channel_is_refused`, `same_channel_is_refused`, `cooldown_follows_the_evidence`, `position_is_kept_across_the_change`, `players_in_different_channels_do_not_see_each_other`, `admin_channel_command_uses_the_same_flow`; round trip + malformed for the request.
- [ ] **Step 2: Queue run** → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green;** matrix row of the channel request implemented.
- [ ] **Step 4: Commit** — `feat(game): channel change through the transfer flow (K113 Q2)`.

### Task 29: Admin and in-game GM commands

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Add `POST /cmd/authority <account> <value>` (loopback, one `admin:` audit line, applies at the next login) — Task 31 Step 4 needs it — and the test `authority_is_the_same_on_0x03_and_0x31` (the client's anti-cheat quits otherwise) (T29-1). (2) Get* replies: names verified, structs open → implement the action RPCs; a Get* without a decoded reply stays open for Task 35 / question U-1, never a guessed reply (T29-2). (3) One registry for both carriers, admin answers "accepted, not completed" for a player mutation, dashboard-only verbs refused from the GM RPC carrier (HDKO `docs/server/GMCommands.md:86-101`); add development `POST /cmd/summon <character> <to-character>` so E2E sessions can put two characters together (HDKO `summonuser`/`tpon`, `GMCommands.md:212-218`) (T29-3). (4) GM and movement validation per question U-7 (T29-4).

**Rules:** spec §14, K20, K94 P4, K113 Q11, R-SEC-2, R-SEC-3, R-ARCH-5.

**Sources:** Tasks 8, 16, 25, 27; `crates/ro-admin/src/commands.rs` (`CommandRegistry`), `crates/ro-server/src/wiring.rs`; `cat/udp/rpcs/social_system_component_c.toml:2531, :2738, :2878, :2918`; prototype `docs/gm-features.md`; HDKO `docs/server/GMCommands.md` (inspiration).

**Files:**
- Create: `crates/ro-game/src/gm/{mod.rs, command.rs, rpc.rs}`, `crates/ro-server/src/admin_commands.rs` (if not created by Task 28); Modify `crates/ro-game/src/zone/udp_join.rs` (GM RPC dispatch), `crates/ro-server/src/wiring.rs`
- Test: `crates/ro-game/tests/gm.rs` (quick), `crates/ro-server/tests/admin_commands.rs` (quick)

**Interfaces:**
- Produces:
  - `pub enum GmCommand { Players, Teleport { character, zone, position: Option<Vec3> }, MoveToPosition { character, position }, Notice { text, global: bool }, Disconnect { character }, UserInfo { character }, SpeedLimitOverride { character, run_cm_s: Option<u32> } }` executed by World/instances, shared by both carriers (spec §14)
  - Admin API (loopback): `GET /cmd/players`, `POST /cmd/teleport`, `POST /cmd/notice`, `POST /cmd/kick`, and the development-only `POST /cmd/speed_limit_override` (changes only the server's judging limit for one character, never sends 0x24; refused in production) for Task 32's live correction check
  - GM RPCs (`Server_GmTeleport`, `Server_GmUpdateUserPositionByValue`, `Server_GmNotice`, `Server_GmNoticeGlobal`, `Server_GmDisconnectPlayer`, `Server_GmGetUserInfo`) accepted only when the account's authority is the GM value from Task 8 (K94 P4); otherwise `UnauthorizedGm` violation (High) and nothing happens; replies per R-14
  - Notices go out as s2c 0x27/0x27–0x28 (Task 15) and/or Socket.IO per Task 8
  - Every teleport path uses `teleport_within_zone` or `Transfer`, so the anchor is always re-seeded

- [ ] **Step 1: Tests:** `gm_rpc_from_non_gm_is_refused_and_recorded`, `gm_teleport_same_zone_and_cross_zone`, `gm_position_update_reseeds_the_anchor`, `notice_reaches_every_player_of_the_scope`, `gm_disconnect_closes_the_session_with_a_final_save`, `admin_and_gm_share_one_command_path`, `speed_limit_override_refused_in_production`, `admin_commands_only_on_loopback`; round trip + malformed per GM RPC.
- [ ] **Step 2: Queue run** both binaries → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green;** matrix rows GM RPCs, 0x27/0x27–0x28 implemented.
- [ ] **Step 4: Commit** — `feat(game): admin API and in-game GM commands gated by authority (K113 Q11)`.

### Task 30: Chat across zone change and restart — re-registration, reconnect, presence

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** The reconnect URL form comes from Task 36 (restart repro on our server, query key names only); `ClientRegistration` after a transfer carries the new `zoneID` (the channel's wire zone number) and rebinds the scope (T30-1). HDKO retracts zone-wide lists on a zone change but not on a same-zone teleport (`game/world/RegionVisibility.h:51-58`): presence updates only on zone/channel change and logout.

**Rules:** K22, K113 Q5, R-ARCH-3, R-SEC-1.

**Sources:** Tasks 8, 18, 27; gap G-P2-14 (`invalid URI`); `crates/ro-social/src/{sio.rs, listener.rs}`; `docs/phase-0/socketio-spike.md:48`.

**Files:**
- Create: `crates/ro-social/src/chat/presence.rs`; Modify `crates/ro-social/src/{sio.rs, chat/binding.rs}`, `crates/ro-server/src/wiring.rs`
- Test: `crates/ro-social/tests/chat_presence.rs` (quick)

**Interfaces:**
- Produces: World → social presence messages on zone/channel change and logout (`PresenceUpdate { character, zone, channel, online }`), so whisper and general scope follow the player; `ClientRegistration` again after a zone change rebinds the same socket or a new one without losing the name index; the reconnect URL form from R-09 accepted after a server restart (the binding is re-resolved through World, never trusted from the URL); TCP 0x27 chat subs decoded and logged at `debug` only (K113 Q5).

- [ ] **Step 1: Tests:** `whisper_follows_a_zone_change`, `re_registration_after_transfer_keeps_one_binding`, `reconnect_after_restart_is_accepted` (the R-09 URL form), `reconnect_with_ended_session_is_refused`, `logout_removes_presence`, `tcp_0x27_chat_is_decoded_and_logged_only`.
- [ ] **Step 2: Queue run** → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green;** matrix rows reconnect, 0x27 subs (decode-only) implemented.
- [ ] **Step 4: Commit** — `feat(social): chat presence across zone change and reconnect after restart (G-P2-14)`.

---

## Waves 7–10 — real clients, gap list, acceptance

### Task 31: 🧑 E2E-B — gates, town return, channel change, GM/admin teleport, persistence

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** (1) Characters need gold before Session A (client-side check); set it while they are offline (an online final save overwrites) (T31-1). (2) Session C: set authority 0 with `POST /cmd/authority` (Task 29); the GM panel opens with Alt+J. Session B: Dorion channel rows and capacity 2 per channel in development; the client's channel list comes from `zoneChannelInfo` (T31-2). (3) Include the travel window if Task 36 shows it is the in-game gate UI (question U-6) (T31-3). Evidence rules of Task 26 (3).

**Rules:** spec §17 Phase 2 criteria 2–4, R-PROC-7.

**Sources:** Task 9 gate chain report; `docs/phase-2/two-pc-setup.md`.

**Files:**
- Create: `docs/phase-2/e2e-b.md`; Modify `docs/README.md`

- [ ] **Step 1: Prepare** as Task 26 Step 1 at the merge of Tasks 1–30.
- [ ] **Step 2: 🧑 Session A (zones):** with both PCs. PC A takes a gate from Dorion to each zone the gate chain reaches (Lunaskar, Protean, Death Valley; the ones it does not reach by admin teleport) and back; PC B watches the departure and arrival; a gate refused by level range (a level-1 character at a higher gate) and a click from too far; the gate cost line appears in the log while the gold does not change. Town return in each zone.
- [ ] **Step 3: 🧑 Session B (channels):** with Dorion capacity 2 per channel: two characters fill ch1, a third account goes to ch2 (fill-first); PC A changes ch1 → ch2 → ch1; players in different channels do not see each other; the channel list and zone name show the channel.
- [ ] **Step 4: 🧑 Session C (GM):** a GM account (authority set by the admin) uses the client's GM UI to teleport, move to a position, send a notice and disconnect the other player; the non-GM account's GM attempt is refused (log). Admin API teleport and notice.
- [ ] **Step 5: 🧑 Persistence:** after a gate change and a channel change: logout/login → same zone, channel rules, position; server restart (admin `shutdown`) → login → same.
- [ ] **Step 6: Record** in `e2e-b.md`; failures → fix rounds as Task 26. **Commit** — `docs(phase-2): zones, teleports, channels and GM (E2E-B)`.

### Task 32: 🧑 E2E-C — thirty minutes, live correction, social reconnect, skill bar

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** Step 2 confirms Task 37's verdict end to end. Thirty minutes with two clients and the wire log on: check rotation and free disk before and after; evidence as counts only (T32-1).

**Rules:** spec §17 Phase 2 criteria 2, 5–7, K108, K113 Q8.

**Files:**
- Create: `docs/phase-2/e2e-c.md`; Modify `docs/README.md`

- [ ] **Step 1: 🧑 Thirty minutes** with both clients: walk, run, gates, town return, channel change. Pass: zero `SpeedExceeded` refusals and zero corrections for normal play, no kick, no `NMT_Failure` or close reason except the users' own.
- [ ] **Step 2: 🧑 Live correction:** the admin sets `speed_limit_override` for PC A's character to a value below its run speed (development only); PC A runs → the server refuses and corrects; the user reports the snap back; the override is removed; the log shows the violations, the corrections and no kick.
- [ ] **Step 3: 🧑 Social reconnect:** with both clients in game, restart the server; both clients' chat sockets reconnect without `invalid URI` (or after the documented client behaviour); chat works again after re-entry.
- [ ] **Step 4: 🧑 Skill bar:** edit the bar, log out and in, restart the server, log in → the edited bar is back.
- [ ] **Step 5: Record** in `e2e-c.md`; failures → fix rounds. **Commit** — `docs(phase-2): thirty minutes, live correction, reconnect and skill bar (E2E-C)`.

### Task 33: 🧑 Phase 2 gap list and guessed-value register

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** Add as mandatory items: the dispositions of G-P2-17…G-P2-28 and G-P1-28 (review X-9), Task 35 leftovers, the `address` decision (U-3), the RPC 95 experiment status, "money enforcement refuses, never clamps" (HDKO clamps, `game/unit/Upc.cpp:10561-10570`), `Client_GateTeleportCostError` with the Phase 4 enforcement (T33-1).

**Rules:** R-PROTO-2, R-PROTO-10, R-PROC-5, R-PROC-7.

**Files:**
- Create: `docs/phase-2/gap-list.md` (open items carried to Phase 3+; same columns as Phase 0); Modify `docs/phase-0/gap-list.md` (G-P2-* statuses), `docs/phase-1/gap-list.md` (items Phase 2 closed), `docs/README.md`

- [ ] **Step 1: Close what Phase 2 resolved** (G-P2-01 … G-P2-16, G-P1-31/32/34, every R-xx) with the task/commit that closed each.
- [ ] **Step 2: Carry the rest** with phase, resolution path and owner, plus every new unknown from Tasks 1–32 (NEEDS_CONTEXT reports, review minors left open as G-Q items). Mandatory new items: money functions switch from `AlwaysSucceed` to enforcement (Phase 3 per K129, with a test that a missing amount refuses the gate); mount summon 0x33, `Unit::speed.mount` and `walk_type = Mound` (G-P2-08, G-P2-12 b → Phase 4; R-13); appearance RPCs (G-P2-15 → Phase 4, K113 Q12); movement kick policy (Phase 8, K113 Q8); party/clan chat delivery and same-channel placement (Phase 6); channel open/close at runtime by load (Phase 8, K113 Q3); load test and bot client (Phase 8, K113 Q10/Q13); world-map tiles (G-P2-10) if still open; zones beyond the four (G-P2-03/-04, opened by config once proven).
- [ ] **Step 3: 🧑 Review with the user** (AskUserQuestion) together with `docs/phase-2/guessed-values.md`; record the approval date as a K-decision.
- [ ] **Step 4: Commit** — `docs(phase-2): gap list and guessed values for phase 2`.

### Task 34: 🧑 Phase 2 acceptance scripts, report and K112 gate

> **Controller additions (plan review 2026-12-10, `.superpowers/sdd/phase-2-planning/plan-review-opus.md`):** **Depends on Task 35** and the answer to question U-1: Step 2 (`closed_phase_records_are_implemented_and_tested`) cannot go green while the ~127 untriaged Phase 2 rows are open (review X-1, T34-1).

**Rules:** R-PROC-4, R-PROC-7, R-TEST-2, R-PROTO-9, R-PROTO-10, K112.

**Files:**
- Create: `scripts/phase2-acceptance.ps1`, `scripts/phase2-acceptance.sh`, `docs/phase-2/acceptance-report.md`
- Modify: the matrix's phase table (mark Phase 2 closed), `docs/superpowers/specs/2026-12-06-rust-server-design.md` (§17 Phase 2 done), `docs/README.md`

**Interfaces:**
- Produces: one report line per step, ✅ or ❌, with the evidence (counts, compared samples, exit codes).

- [ ] **Step 1: Write `phase2-acceptance.ps1` and `.sh`** (same steps, same report format):
  1. `ci all` and `full`
  2. `ro-codegen check`; matrix report `phase 2: 0 open`
  3. Golden: remote pawn and PlayerState opens, 0x03/0x06, 0x02/0x02 broadcast, `TeleportUserSucces`, chat shapes — compared sample counts
  4. Replay guard green (Phase 1 test, extended to `crates/ro-social/src`)
  5. Boot of every Phase 2 endpoint + admin `/health`; shutdown drains persistence
  6. Guessed-value register printed for approval; the count of `status = guessed` records used by Phase 2 code equals the register
  7. Links: `e2e-a.md`, `e2e-b.md`, `e2e-c.md`, `official-session.md`, the gap list approval, the Task 9 table approval
- [ ] **Step 2: Close Phase 2 in the matrix phase table;** Queue run `cargo nextest run -p ro-codegen --test implementation_matrix` → `closed_phase_records_are_implemented_and_tested` green (a red row is a fix round, never a reassignment without a user decision).
- [ ] **Step 3: Run** both scripts through the queue (Git Bash for `.sh`; a Linux run when the user provides a machine).
- [ ] **Step 4: 🧑 Present to the user** (AskUserQuestion): the report, the guessed-value register (R-PROTO-10) and the end-to-end documents. On acceptance add the date and the approval note, mark spec §17 Phase 2 as done, record a K-decision.
- [ ] **Step 5: Commit** — `docs(phase-2): acceptance scripts, report and K112 gate`.
