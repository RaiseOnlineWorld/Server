# Phase 8 — Hardening: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: use superpowers:subagent-driven-development to run this plan task by task. Each task's steps use checkboxes (`- [ ]`).

**Goal:** make the server ready for 3,000 to 5,000 players at once on one Linux machine (K13, K29). Prove it by a load and a soak test. Leave no row of the protocol matrix without an implementation, a test or a recorded refusal (K112, K215).

**Architecture:** refusals are data: the catalog names the decision and the severity, `ro-codegen` generates one table, and three dispatch points apply it (TCP, RPC, engine control messages). Limits at the edge use one per-source limiter. Everything that stops a player goes through one violation policy and one audit table. Load is measured first inside the process, then over the network against our own server only.

**Tech stack:** the workspace as it is (tokio, axum, sqlx, metrics with the Prometheus exporter, socketioxide). No new framework (R-RUST-10). Operations: systemd, nftables, PostgreSQL's own tools; Prometheus, Grafana and Loki if the user approves (Q8). The spec names three crates the workspace does not have yet: `tracing-tracy` (§16, behind a feature, T8), `tikv-jemallocator` and `mimalloc` (§6.4, T31).

**Branch:** `phase-8-hardening`, from `main` after the Phase 7 squash. Code is written before that, unbuilt, each task on `phase-8/p8-<task>`: see "Working ahead" (K225). It merges by the rules under "Waves and dependencies".

**Binding sources (R-PROC-1):**
- `docs/rules/code-and-architecture-rules.md`
- `docs/brainstorm/2026-12-06-decision-log.md` (K1–K228; K13, K18, K20, K29, K30, K32, K36, K52, K112–K115, K121, K132 Q9, K136, K171, K178, K193, K198, K206 (4), K207 (1), K210 (5), K213, K215, K218, K219 (2), (5), (7), K220 (1), (2), (4), K223, K224, K225, K228 (5), (6) set this phase)
- `docs/superpowers/specs/2026-12-06-rust-server-design.md` (§10 concurrency and numeric targets, §11.4 access and anti-dupe, §13 anti-cheat, §14 admin API, §16 observability, §18.4 client version tracking)
- `docs/superpowers/plans/2026-12-06-roadmap.md` (Phase 8), `docs/superpowers/plans/future-phase-row-coverage.md`
- the controller's rulings between the four plans (2026-12-22): items plus points, the game day, migration numbers, counts by script
- `docs/phase-8/re-gm.md`, `re-anticheat.md`, `re-nft.md`; `docs/phase-3/pending-rows.md`, `row-triage.md`; `docs/phase-4/residual-triage.md`

---

## Global constraints

- **Defence only.** This phase detects, limits, logs and refuses on our own server. No task touches, patches, imitates or defeats the client's or anyone else's protection. Captured verdict texts and hardware data are inputs our server receives, never a recipe.
- **Protocol:** catalog first, generated code never edited by hand, no magic numbers (R-PROTO-4/5). A field without a resolved meaning is not coded (R-PROTO-1/2). Decoding never panics (R-PROTO-7). No replay (R-PROTO-9). Guessed values are registered (R-PROTO-10).
- **Architecture:** nothing awaits or blocks in the tick (R-ARCH-1), state changes only in apply (R-ARCH-2), no shared mutable state (R-ARCH-3), injected clock and randomness (R-ARCH-8). An instance panic closes one instance only (R-ARCH-10).
- **Items, money, experience, points:** every path goes through `item::txn` (lock, commit, apply, economy log in the same transaction; spec §11.4). An unknown commit outcome is never retried: the player is disconnected and the next entry loads what the database holds (K145); the leave then writes the final save, which must not overwrite what that transaction may have written. Points and experience that belong to an exchange travel in it: this phase uses the `PointChange { loyalty, loyalty_monthly, exp }` rider and the save rule of Phase 6 Task 12 (while such a transaction is pending, and after an unknown outcome, a save leaves out level, experience and points). It builds no second way.
- **Client evidence:** the peer's answers (RE8, 2026-12-22) say what the client reads, sends and shows. They prove no rule of the server: a trigger, an amount or a limit that only the server knows is marked guessed. A client report is a claim by the player's own machine and can be forged.
- **Memory first (K171):** no database write per routine event. New tables below hold rare, durable facts only.
- **Security:** no secret in code, config, log, fixture or doc (R-SEC-1, R-LOG-8). Admin listener on loopback (R-SEC-2). No server address, no person's name and no e-mail address in any committed file.
- **The load client stays out of the public repository (K228 (5)).** Its code, documents and address list live in a folder of their own that is never pushed. No committed file names that folder, and the leak scan refuses a tracked file that carries the tool.
- **Evidence (user's rule):** a gap of TCP, HTTP or Socket.IO is answered by reverse engineering, then online research, then HDKO as an idea (guessed). The user records official play for UDP gaps only.
- **Rust:** no `unwrap` in production code; checked or saturating arithmetic for money, experience and HP (R-RUST-2/3); files around 500 lines (R-RUST-12). An optimisation needs a measurement in the same commit (R-RUST-7).
- **Tests:** red first; no soft skip; a vacuum guard; no arbitrary tolerance (R-TEST-1..4). A performance limit is fixed in this plan before it is measured (R-TEST-5); a missed limit is reported, never moved quietly.
- **Tables (K27, K46):** the proposals below are not approvals. Additive ones and the one that is not (P4) are asked separately.
- **Migration numbers** are given out by the controller at the merge; no task here fixes one.
- **Game day:** `game_day(now)` and `daily_reset_minute_utc` of Phase 5 Task 13; no second definition.
- **Process:** subagents on Opus, one worktree each; builds and tests only through the test queue; every merge gets CI `quick,db,golden,codegen,deny`, every fifth `all,full` (K117; `heavy` also when a change touches the import, a mapping or a migration); questions through AskUserQuestion (K43); documents in English (K42); graphify before grep, `graphify update .` after each merge (R-PROC-8). Load runs never share the machine with the test queue.

## Review focus

Reviewers check these first:
1. A refused call changes nothing: no state and no unbounded log; no reply either, unless it is an answered refusal (T2).
2. A limit cannot be turned against innocent players: lock-out by name, a shared address (carrier NAT), a spoofed source, one player filling a queue of all.
3. The per-source tables themselves are bounded.
4. No personal data (hardware id, address, account name) reaches a log, a metric label or a table in readable form unless this plan says so.
5. The GM and panel paths check authority on the server at the moment of use, and are audited.
6. A claimed performance number comes from Linux, a release build and the scenario named here.
7. A failed deployment, a restore or a database outage never loses what players had saved.

---

## What exists and what is new (checked in the code, 2026-12-22)

| Area | Exists | New here |
|---|---|---|
| Unserved calls | `udp_join/sub_objects.rs` logs an unserved RPC at `debug` ("client call not served in Phase 1"); `zone/tcp_session.rs` drops an unserved message | a decided refusal per record, counted and tested (T2) |
| Violations | `ro-game/src/violation.rs`: 8 kinds, 3 severities, `ro_violations_total{kind}`; records only | the policy: log, correct, kick (T19) |
| Movement checks | speed window and history, correction by s2c 0x05; `kick` is refused by the config | kick, vertical check (T18, T19) |
| Navigation | `ro-game/src/nav.rs`: `NavValidator` with `AlwaysWalkable` only; `GroundHeight` over the 37 grids in `data/zones/` | navmesh export and validation (T9, T18). 33 of 34 zone levels hold a cooked `RecastNavMesh` (`docs/phase-4/ground-height.md` 2c) |
| Rate limits | per TCP connection (`ro-net-tcp/src/rate.rs`: 50 packets/s, 16 KiB/s); a global RestartHandshake budget of 512 per 300 s; places of login and shop and 256 connections per address (`ro-login/src/places.rs`, constants). **Nothing per attached UDP link** | per UDP link (T4); per source, for login, TCP accept, UDP and the side services (T3, T4) |
| Password hashing | `ro-db/src/password.rs`: Argon2id behind a semaphore with an unbounded wait | a bounded wait, equal work for unknown names, throttling (T3) |
| Admin API | `/health /metrics /sessions /world/instances /game-servers /logs/tail /events /cmd/*`, loopback, token | GM remainder, live settings (T21) |
| Metrics | about 40 `ro_*` series: tick, queues, persistence, zone sockets, AI, visibility, violations | latency, bytes, memory, login, database pool; dashboards and alerts (T6) |
| Shutdown | one bounded path, worst case 60 s, drains persistence (K94) | proof by killing the process and the database (T11) |
| Deployment | `scripts/build.sh`, `start.sh`, `ci.sh`; no systemd unit, no backup, never accepted on Linux | T5, T7 |
| Database roles | none; append-only `economy_log` is guarded by the code only | T5 |
| Content reload | `ro_content::ContentHandle::replace` exists; no production caller | live GM edits (T22) |
| Punishments | table `game.character_punishment` approved (K68) and created; nothing reads it | T19 completes what Phase 6 builds |
| Client reports | 0x82 and `Server_SetMyMacAddressAndHardwareID` decoded and logged (stubs) | T20 |
| Test client | `ro-game/tests/common/ue_client.rs`, test code only; stays where it is | `tools/ro-bench` (T8); the load client, outside the repository (T30) |
| Web | the web shop on the login listener (`ro-login/src/webshop`, merged) | the account panel (T12) |

**Limits found that the target breaks today** (T8 and T31 prove the fix):
- `social.max_connections` is 1024, counted per listener. How many sockets one client holds, and on which of the two chat and two clan listeners, is counted from an E2E wire log first (T4).
- `persistence.queue_capacity` is 4096. A shutdown queues up to 5,000 final saves at once.
- Saves do not use the main pool of 10 but the writer's own pool of 2, and the writer runs one job at a time (`ro-db/src/pool.rs`, `for_writer`). 5,000 final saves within the 30 s drain need 167 per second, so 6 ms per save one after the other.
- An attached UDP link has no limit: every datagram goes to the instance's one queue of 4,096 inputs, and a full queue drops everybody's (`zone/endpoint_udp.rs`, `InstanceHandle::try_submit`).
- 1,024 UDP links may be logging in at once (`udp_max_pending`), and a side-service listener has no cap per address: one address can fill both.
- `max_connections` of a zone endpoint is a column of its row (default 4,096); `world.instance_capacity` is 500, so 5,000 players need at least ten open instances.
- The admission of 5,000 clients from one test machine meets every per-source limit; the load run needs its own allowance (T3).

---

## Measurable limits

Test condition (spec §10): 500 players per instance, 5,000 connections, release build on Linux.

| # | Limit | Value | Source |
|---|---|---|---|
| L1 | Tick duration p99, per instance | ≤ 50 % of the period: **16.6 ms at 30 Hz** (25 ms if the tick were 20 Hz) | spec §10; the period from K91 (2), which this phase revisits |
| L2 | Latency added by the server, packet arrival to send, p99 | ≤ 2 ticks: 66.6 ms at 30 Hz | spec §10 |
| L3 | `ro_tick_budget_overruns_total` during the measured window | does not increase | spec §10 |
| L4 | Resident memory per connected player: (RSS at 5,000 − RSS at 0) / 5,000 | ≤ 1 MiB | **guessed**: 5,000 players then cost under 5 GiB; T8 measures the first real value |
| L5 | UDP receive memory of one connection (`in_queue` + `in_partial`) | ≤ 4 MiB, then the connection closes | **guessed**: 64 full 64 KiB partial bunches; a real join is measured first (T4) |
| L6 | Periodic saves, steady state, 5,000 players | ≤ 100 save transactions per second | derived: 5,000 / `save_interval_s` 60 = 84; the margin of 20 % is **guessed** |
| L7 | Writes caused by walking, fighting, using potions and wear between two saves | 0 | K171, K173, K176 |
| L8 | Shutdown with 5,000 players | every save committed within `drain_deadline_s` (30 s), `ro_persist_unsaved_at_shutdown_total` = 0. Over the writer's 2 connections, one job at a time; T8 measures the time per save | spec §11.4, `config/production.toml` |
| L9 | `ro_persist_db_latency_seconds` p99 | ≤ 50 ms | **guessed** |
| L10 | `ro_persist_queue_depth` in steady state | ≤ 10 % of the capacity | **guessed** |
| L11 | Login burst: 5,000 logins in 10 minutes, and the return after a restart: 5,000 within 60 s | every login answered; p99 ≤ 2 s in the first case; in the second everybody is in after 5 minutes and nobody is refused for good | **guessed**; the hard bound is the 10 s request timeout (G-P8-14) |
| L12 | Soak: 24 h at 3,000 players with coming and going: 30 logins and logouts a minute, channel changes, instances opened and closed | RSS at the end ≤ RSS after 2 h + 512 MiB; 0 panics; L1–L3 hold | **guessed**; 3,000 is the lower end of K13 |
| L14 | Loss at a crash | what was played since the last commit: `save_interval_s` (60) plus the measured wait in the queue; during a database outage bounded by T11's rule | spec §11.4; Q19 |
| L13 | Bandwidth per player | recorded, no limit | no source; the number feeds the hosting choice |

The guessed rows go to `docs/phase-8/guessed-values.md`. They are shown to the user before the first measured run.

---

## Tables and columns proposed (approval separate)

P1 to P3, P5 and P6 are new tables (additive). **P4 replaces an existing check, so it is not purely additive and K213 (2) does not cover it: asked separately.** P1 is created by T5, P2 by T20, P3 and P5 by T22c, P4 and P6 by T12.

| # | Object | Columns, keys | Reason |
|---|---|---|---|
| P1 | `game.account_event` (append-only) | `account_event_id bigint identity` PK; `occurred_at timestamptz`; `account_id bigint` FK; `character_id bigint null` FK; `kind smallint` (server enum `AccountEventKind`: Kick, PunishmentGiven, PunishmentLifted, AuthorityChanged, CaptchaPassed, CaptchaFailed, PlayerReport (only `ServerReportingPlayer`; reports of chat lines stay in Phase 6's `game.chat_report`), SealPasswordChanged, PasswordChanged, GmCommand, ContentEdited); `source smallint` (Policy, Gm, Panel, Admin); `actor_account_id bigint null` FK; `violation_kind smallint null`; `count integer null`; `detail text` ≤ 200, never a secret. Indexes `(account_id, occurred_at)`, `(character_id)`, `(actor_account_id)` | actions against a player and by a GM exist only in rotating logs; rare rows, so K171 holds |
| P2 | `game.account_hardware` | `account_id bigint` FK, `hardware_hash bytea` (32 bytes), PK both; `mac_hash bytea null`; `first_seen_at`, `last_seen_at timestamptz`; `sightings integer`. At most 5 rows per account (guessed), written once per session. Index `(hardware_hash)` | `character_punishment.is_hardware_affected` (approved) has nothing to compare with. Keyed hashes, never the raw id (Q6) |
| P3 | `content.imported_value_override` (server_owned) | `override_id bigint identity` PK; `table_name text`; `row_key jsonb`; `column_name text`; `value jsonb`; `is_enabled boolean`; `changed_by_account_id bigint` (no FK: content never points at game); `updated_at timestamptz`. UNIQUE `(table_name, row_key, column_name)` | K52: changed imported values live apart, the import never touches them. One table instead of one per imported table; an allow-list in the code names the tables and columns |
| P4 | `game.game_server_listener.service` check | one more allowed value `account_panel`. **Replaces an existing check, not purely additive; asked separately** | the panel's own listener row (K116). The shop's way (told apart by its host name on the login listener) does not fit: a browser outside the game needs a certificate it accepts, the login's is the game's own |
| P5 | `game.content_edit` (append-only) | `content_edit_id bigint identity` PK; `occurred_at timestamptz`; `account_id bigint` FK (the GM); `table_name text`; `row_key jsonb`; `column_name text`; `old_value jsonb null`; `new_value jsonb null`; `reverts_edit_id bigint null` FK to itself. Index `(table_name, occurred_at)` | P3 keeps only the present value and drop edits overwrite their row, so an edit could not be undone or explained |
| P6 | `game.cash_shop_order_item` (append-only) | `cash_shop_order_id bigint` FK, `line smallint`, PK both; `item_id integer null` FK; `premium_type smallint null`; `item_count integer null`; `uses integer null`; `hours integer null`; check: an item or a premium | an order keeps what was bought (G-P4-182); written in the purchase's transaction, read by the send. Old waiting orders are filled by the migration from today's products |

No new table for load tests, metrics, navmesh (files) or panel sessions (memory).

---

## Waves and dependencies

| Wave | When | Tasks |
|---|---|---|
| **0** | written now; built and merged after Phase 4, beside Phases 5 to 7 (see the two tables below) | T2 refusals · T3 login limits · T4 network limits · T5 database operations · T6 metrics and logs · T7 Linux · T8 in-process load · T9 navmesh export · T10 build diff · T11 crash safety · T12 web panel · T30 load client · T34 hostile input before the login |
| **1** | written after T2's keys exist; built after T2 | T13 NPC copies · T14 engine calls · T15 engine movement · T16 debug leftovers · T17 NFT |
| **2** | after Phase 7 is accepted, except T28b (before Phase 7) | T1 first; then T18 navmesh in the game · T19 violation policy · T20 client reports, captcha · T21 GM tools · T22c, then T22a and T22b GM editors · T23 chat paths · T24 session and travel · T25 channels by load · T26a to T26e combat records · T27 item records · T28 evidence and goldens · T29 zones and data · T35 character information |
| **3** | after wave 2 | T31 load and soak, then one task per optimisation found (T31a, T31b, …) · T32 the real client · T33 closing scan and acceptance |

### Working ahead (K225)

Until Phase 4 is finished a task is **written, not built**: rules in `.superpowers/sdd/ahead/BRIEF.md`. Commits `wip(unbuilt):`, no cargo, no test queue, no `ro-codegen`, no dotnet, no merge, no migration number of our own; the shared places of Phase 4 are listed in the report instead of edited. Every checkbox "Test red", "Gate", "generate", "measure" or "drill" below belongs to the right column: it is ticked only after a real run.

| Task | Write now | Build and prove later | Start |
|---|---|---|---|
| T2 | keys in the model and the validation, `refusal.rs`, the two dispatch points, tests | generated table and matrix; red and green runs | **now, first** |
| T3 | all code, tests | runs; the number of sockets of a real shop window | **now** |
| T4 | UDP rate, budgets, limits per source, tests | the peak of an honest link from our wire logs, then the values; runs | after T3's `SourceKey` is written |
| T5 | `roles.sql`, grant script, `ro-server migrate`, backup and restore scripts, tests; P1 as a proposal | db tests, every drill, restore on another machine | **now** (P1's code after its approval) |
| T6 | metrics, read-only token, dashboards, alert rules, tests | runs, the exposition scan | **now** |
| T7 | units, `deploy.sh`, firewall generator, maintenance switch, secrets list, tests | everything that needs Linux; acceptance on the rented machine (K228 (6): none yet), before that on a local Linux VM | **now** |
| T8 | the tool, scenarios, tests | every number | **now** |
| T9 | the exporter's C# and the loader, tests | the export itself (dotnet), sizes | **now**; the loader by a made-up mesh |
| T10 | both diff commands, tests | runs | **now** |
| T11 | tests, the outage rule, the held-back character | every run: nothing is proven before | **now** |
| T12 | panel, gift refusal, order lines, tests; P4 and P6 as proposals | runs; the certificate | after T3 and T5; Q10, Q11 |
| T13, T15, T16, T17 | catalog tags, tests | generation, runs | after T2's keys |
| T14 | the count over the E2E logs (reading only), then tags, dispatch and tests | generation, runs | **now** (the count) |
| T34 | generators and tests | fuzz runs | **now** |
| T30 | the tool, in its own folder | acceptance run | after T3, T4 |
| T18 | path search and `NavMeshValidator` as new files, tests | over the real meshes; wiring into `ai/` | after T9's loader |
| T19, T22c | the pure parts: `ViolationPolicy`, `Overrides::apply`, tests | wiring, after Phase 6 T19 and after T2 | after the rest of wave 0 |
| T28a | converters, tests | goldens | **now** |
| T1, T20 to T27, T29, T31 to T33, T35 | nothing yet: they start from what Phases 5 to 7 leave | – | wave 2 and 3 |

### What may run beside another phase

This is about building and merging, after Phase 4. Several wave 0 and 1 tasks change files those phases change too. The overlap below comes from the `Files` lines of the three plans (2026-12-22); the controller compares it again before each start.

| Class | Tasks | Rule |
|---|---|---|
| Free | T3, T8, T11, T34 | No source file in common. T8 adds a line to the workspace `Cargo.toml` and compiles against `InstanceInput::PlayerJoin` and the outbound queues, so it is rebuilt after a change there. T11 and T34 are free until they find a defect: the fix then follows the rule for shared files. T30 lies outside the repository and shares nothing |
| Light | T7, T9, T10, T13 to T17 | Small, separate places. Rebase before the merge; the catalog's generated files are rebuilt |
| Shared | T2, T4, T5, T6, T12 | Rebased and merged **between** two tasks of the running phase, never while a task that has the same file open is running. T2's dispatch change merges first among them, because every new TCP record or RPC of Phases 5 to 7 goes through it. T4, T5 and T6 do not touch the two dispatch files and need not wait for it |
| Waits | T1, T18 to T29, T31 to T33, T35 | After Phase 7 |

| Task | Needs | Blocks | Shares files with |
|---|---|---|---|
| T1 | Phase 7 closing scan; its count step also runs once when the Phase 4 branches have merged | wave 2 | this plan |
| T2 | Phase 4 T35 merged (the re-tagged matrix) | T13–T17, T20–T27 | **P5 to P7:** `zone/tcp_session.rs`, `zone/udp_join/sub_objects.rs` (every new record), the matrix model in `ro-codegen`. Here: `violation.rs` with T19, T20; the model with T10 |
| T3 | – | T4, T12, T30 | P5 to P7: configuration only (`ro-server/src/config.rs`, `config/*.toml`). Here: `ro-util/src/source_limit.rs` with T4, T12; `ro-login/src/{places,config}.rs` with T12 |
| T4 | T3's limiter | T31 | **P5 to P7:** `zone/mod.rs` (P5 T7, P6 T5 to T10, T14, T16, T17 add modules or dispatch), `world/admission.rs`, `ro-net-ue` (P5 T5c), `ro-social` listener set-up (P6 T5, T11, T17 split the services beside it; P7 T30 replaces the subevent stub). Here: `endpoint_udp.rs` with T24, T25 |
| T5 | Q9; the approval of P1 (without it, T5 takes the rights on `economy_log` only) | T7, T12, T19 | **P5 to P7:** `ro-server/src/boot.rs` (P7 T4, T5; P5 T12 if the script host is wired there); every later table falls under its rights. Here: migrations with T12, T20, T22c |
| T6 | Q8 for the central part only | T31 | **P5 to P7:** `ro-server/src/boot.rs` (P7 T4, T5), `instance/inbound.rs` (P5 T5c). Here: `boot.rs` with T5, T7, T25; `ro-admin/src/server.rs` with T7 |
| T7 | T5's roles; for the acceptance a Linux machine | T31 | P5 to P7, light: `ro-server/src/config.rs`, `config/production.toml`, `scripts/ci.sh`. Here: `config/production.toml` with T3, T4, T19; `boot.rs` with T5, T6 |
| T8 | – | T31 | the workspace `Cargo.toml` only (new tool) |
| T9 | – | T18 | light: `tools/ro-uexport` and its document (P7 T2), `ro-content/src/lib.rs` (P5, P7 T3) |
| T10 | – | – | light: `ro-codegen` model (T2), `ro-import` command list (P5 T5 changes its `seed.rs`) |
| T11 | – | T31 (repeats it) | `ro-server/tests`, `ro-game/tests` only, until a defect is found |
| T12 | Phase 4 T28, T36 merged; T3; T5 (creates P1); the approval of P4 and P6; Q10, Q11 | – | **P5 to P7:** `ro-game/src/world/` requests (P5 T7a, P6 T4, P7 T4, T5), `instance/item_service.rs`. Here: `ro-login/src/serve.rs` with T3; migrations with T5 |
| T13–T17 | T2 | T33 | catalog files: each task edits its own rows; the generated files are rebuilt at each merge. T13: `NPC_C` rows with P5 T1 and P7 T1 (re-tags merge first). T17: `zone/udp_join/calls.rs` with P5 T7a, T7b, T9, T14, T18 (merged between them) |
| T18 | T1, T9 | T31 | `movement/speed.rs`, `ai/` with T19 |
| T19 | T1, T2, T5 (P1), Phase 6 moderation, Q5 | T20 | `violation.rs`, `movement/` |
| T20 | T19, Q5, Q6, the approval of P2; no RE answer is missing; `RO_PRELOGIN_SALT` from the operator, else that check stays off | T32 | `tcp_session.rs`, `udp_join/calls.rs` |
| T21, T22a–c | T1, T2, T5 (P1); T22c: the approval of P3 and P5. Only `Server_GmGiveRewardEx` waits for a capture or a live read | T32 | `gm/rpc.rs`, `gm/command.rs`: T21 first; T22c creates the editor's files, T22a and T22b add their own |
| T23–T27 | T1, T2, their evidence | T33 | catalog rows only |
| T28 | T28b: the user's recording, before Phase 7 | T26, T27 where a result settles a row | `tools/ro-pcap` |
| T29 | T1 | T32 | content mappings |
| T30 | T3, T4 | T31 | none: outside the repository |
| T34 | – | T31 | tests only, until a defect is found |

Migration numbers come from the controller, for this plan as for Phases 5 to 7. The merge queue runs one merge at a time: `ro-codegen generate` is rerun on every merge that touches `catalog/`.

---

## Wave 0 — beside Phases 5 to 7

### Task 2: Refusals as data (K112, K121 U-1, K207 (1))
**Files:** `tools/ro-codegen/src/model/meta.rs` (`ImplState`), `matrix.rs`, `validate/`, `gen/`; new `crates/ro-protocol/src/refusal.rs` over `generated/refusals.rs`; `crates/ro-game/src/violation.rs`; `crates/ro-game/src/zone/udp_join/sub_objects.rs`; `crates/ro-game/src/zone/tcp_session.rs`; new `crates/ro-game/tests/refusals.rs`; `.config/nextest.toml`, `docs/tools/ci.md`.
**Interfaces:**
- Two optional catalog keys on a message record with `impl = "implemented"` (K218 (2), K219 (7): no new state): `decision = "K<number>"` and, for c2s only, `refusal = "expected" | "low" | "medium" | "high"`. `refusal` needs `decision`.
- `pub struct Refusal { pub record: &'static str, pub level: RefusalLevel, pub decision: &'static str }`
- `pub fn refused_rpc(class: &str, name: &str) -> Option<&'static Refusal>`; `pub fn refused_tcp(opcode: u8, sub: Option<u8>) -> Option<&'static Refusal>`; `pub fn refused_nmt(name: &str) -> Option<&'static Refusal>`
- `ViolationKind::RefusedCall`.

**Decisions:**
- **Two kinds of refusal; each task names the kind per row.**
  - *Silent:* the row has the `refusal` key and stands in the generated table. No answer, no change of state. `expected` means the unmodified client sends it by itself: counted at `debug`, never a violation. The other three are violations of that severity.
  - *Answered:* an ordinary handler with its own test (the NFT mint, a GM call answered with a text, a ticket, an unsold Battle Point amount). No `refusal` key, so the table test does not cover it.
- **An s2c row we never send** has a `decision` and no `refusal`. K218 (2) speaks of requests only, so such a row counts as implemented only once a decision names it: K207 (1) for the `NPC_C` copies, Q3's answer for the others. Until then it stays `none`.
- One log line per connection and record per 60 s (guessed); repeats are only counted.
- **Three places apply the table:** TCP in `zone/tcp_session.rs` and RPCs in `zone/udp_join/sub_objects.rs` (this task), control messages in T14, both before an instance exists (`zone/udp_login.rs`) and after. Before an instance exists "no change" means: the link's login state, World's sessions and the counters of open links are the same.
- [ ] Test red: `a_refusal_without_a_decision_is_invalid`, `a_server_record_has_no_refusal_level`, `a_refusal_on_an_unimplemented_record_is_invalid`.
- [ ] Extend the model, the validation and the matrix (the decision beside the state, as a remark); generate.
- [ ] Test red: `every_refused_call_is_counted_and_changes_nothing` walks the whole generated table. For each c2s record it sends a valid body and a truncated one through the real dispatch, compares the instance's state before and after, and expects no outbound message. Vacuum guard: the count equals the number of c2s rows with a `refusal`.
- [ ] Test red: `no_production_code_builds_a_refused_server_record` scans `crates/*/src` for the generated types and constants of the s2c rows with a decision.
- [ ] Test red: `a_repeated_refused_call_logs_once_per_interval`.
- [ ] Wire the two dispatch points; replace the texts "not served in Phase 1/2".
- [ ] Gate `affected,codegen`. Commit.

### Task 3: Per-source limits and the login API (G-P8-14, G-P4-98, G-P4-99)
**Files:** new `crates/ro-util/src/source_limit.rs`; `crates/ro-login/src/{state,serve,config,places}.rs`, `handlers/login.rs`; `crates/ro-db/src/password.rs`; `crates/ro-server/src/config.rs` (the section `[limits]`; `LoginConfig` reads no file itself); `config/*.toml`; tests `ro-util::source_limit`, `ro-login::api`.
**Interfaces:**
- `pub struct SourceKey`: `counted_address` of `ro-login/src/places.rs` moves here and stays the one definition (an IPv4 address, an IPv6 /64 network, `None` for loopback, which stays exempt everywhere); `places.rs` uses it.
- `SourceLimiter::new(LimitSpec { per_window: u32, window_ms: u64, max_sources: usize })`; `fn admit(&mut self, key: SourceKey, now_ms: u64) -> Admit` with `Admit::{Yes, No { retry_after_ms }}`.
- `PasswordHasher::verify` returns `PasswordError::Busy` when its wait queue is full.
- Config `[limits]` with the values below and `trusted_test_sources` (a list of networks; the config loader refuses it in production mode).

**Decisions (all values guessed, registered):**
- **One assumption carries every per-source value of T3 and T4: `players_per_address`, a setting, 100 (guessed).** Players of one mobile carrier or student home share an address. With N = that number:

  | Limit | Value | At 100 |
  |---|---|---:|
  | failed logins per source, 10 minutes | N | 100 |
  | new accounts per source and hour | N / 10 | 10 |
  | login connections per source, open | 4 N | 400 |
  | shop connections per source, open | 6 N (a browser opens six) | 600 |
  | new zone TCP connections per source, 10 s | N | 100 |
  | open zone TCP connections per source | 2 N | 200 |
  | RestartHandshakes per source, 300 s | 2 N | 200 |
  | pending UDP logins per source | N | 100 |
  | side-service connections per source and listener | 2 N | 200 |

- **Login and shop are counted apart (G-P4-99):** today one count of 256 covers both, so about 43 shop visitors behind one address leave their neighbours no login. The places of both become keys of `[limits]`; the login's rise from 1,024 to 2,048 (guessed), so one address never holds more than a fifth.
- A connection above a limit is answered where that is possible, by a few extra places that only say 503, so the shop's page can tell a refusal from a lost answer (G-P4-98). The log repeats the refusal of an address once per 60 s with the count since.
- The memory bound in `config.rs` (200 KiB a connection) is wrong for a slow reader of the shop's first page (about 0.5 MB): the page's styles become a file of their own, and the bound is measured.
- **The limits see the client's address only if nothing in between hides it.** Behind a TCP proxy all players are one address. T7 therefore demands protection that keeps the source address.
- `trusted_test_sources` exists for the load run from a second machine only; loopback needs no entry.
- Failed logins of one name from one source: 5 free, then a wait of 1 minute that doubles up to 15 minutes. A success clears it. A name alone is never locked, so nobody can lock out another player. More than 20 failures of one name from different sources within 10 minutes add a fixed 2 s to every answer for that name, right or wrong, and count in a metric (guessed).
- At most 256 logins wait for a hashing permit; the next one gets the client's existing server-error refusal at once. What the player sees then, and whether the client tries again by itself, is looked up (RE) and written down; T31 measures the return of 5,000 players.
- An unknown name runs one Argon2 verification against a fixed dummy hash, so the time tells nothing.
- The table holds 65,536 sources; the oldest is dropped, but an entry whose wait is running is dropped last. If all entries are waiting, a new source is admitted under the global hash queue limit only and is not recorded. So nobody can push out their own wait with many addresses.
- [ ] Tests red: `an_unknown_name_costs_the_same_work_as_a_wrong_password` (counts hash runs, not time), `failed_logins_of_one_name_wait_longer_each_time`, `another_source_can_still_log_in_to_the_same_name`, `a_full_hash_queue_refuses_at_once`, `the_source_table_never_grows_past_its_limit`, `a_waiting_source_is_not_pushed_out`, `automatic_accounts_per_source_are_limited`, `a_name_tried_from_many_sources_is_slowed_and_never_locked`, `shop_visitors_leave_the_logins_of_their_address`, `a_refused_shop_connection_gets_an_answer`, `the_assumed_players_of_one_address_log_in_and_return_after_a_restart` (N honest players: login, zone, side services, again after a restart, no refusal; its zone part comes with T4).
- [ ] Implement; the clock is injected. Metrics `ro_source_refused_total{limit}` (one value per row of the table), `ro_login_refused_total{reason}`, `ro_login_duration_seconds`.
- [ ] Gate `affected`. Commit.

### Task 4: Network and UDP limits (G-P8-10, G-P8-11 (a) to (c), G-P8-15; spec §10 flood rule)
**Files:** `crates/ro-net-ue/src/{conn,channel,reliable,handshake}.rs`; new `crates/ro-game/src/zone/udp_rate.rs`; `crates/ro-game/src/zone/{mod,endpoint_tcp,endpoint_udp,udp_login}.rs`; `crates/ro-social/src/{listener,config}.rs`; `crates/ro-game/src/world/admission.rs`; tests `ro-net-ue::channels`, `::handshake`, `ro-game::endpoint`, `ro-social::hardening`.
**Interfaces:** `UeConnection::receive_bytes(&self) -> usize`; `EndpointLimits` gains `udp_receive_bytes_per_connection`, `udp_inbound { packets_per_s, bytes_per_s, burst, flood_grace_ms }`, `new_connections_per_source`, `max_connections_per_source`.
**Decisions:**
- **Every attached UDP link has a token bucket** for datagrams and bytes, applied in the endpoint task before `try_submit`. Without it one logged-in client fills the instance's queue and everybody's input is dropped. Over the rate the datagram is dropped and counted; over it for longer than `flood_grace_ms` the link closes with `FloodRate`. The values: the peak of a real client from our own wire logs (join, crowd, combat), times three, registered as guessed. Until that is measured the key is set to 200 datagrams and 128 KiB a second, burst 400 (guessed).
- **Per source, all from T3's table:** pending UDP logins, new and open TCP connections, RestartHandshakes, and the connections of every side-service listener (chat, clan, `clan_http`, `subevent`, `game_events`). `udp_max_pending` rises from 1,024 to 4,096 (guessed), so no single address holds more than a small part.
- L5: over 4 MiB the connection closes with a `FloodRate` violation (guessed).
- RestartHandshake: the source's share by the table. The global budget stays as the second bound against spoofed sources, raised from 512 to 8,192 (guessed: every client of a full server after a restart).
- Before the handshake is verified, an answer is never larger than the request.
- `social.max_connections` counts per listener; chat and clan have two listeners each (`docs/tools/game-servers.md`). First count from an E2E wire log which sockets one client holds; then the value is 5,000 × sockets on that listener × 1.2 (the spare is guessed), at most 6,000 where a client holds one.
- (a) A UDP `MyUserId` that differs from the TCP login is refused. (b) A restart that changes the client id reaches the instance's connection. (c) A lost UDP link removes the player after `udp_idle_timeout_ms` even when its TCP connection stays open, with the normal final save.
- G-P8-15 (b): World checks the identity before any side effect.
- [ ] Measure the receive bytes of a real join from the committed fixtures; the test `a_real_join_stays_under_the_receive_budget` fixes the distance to L5.
- [ ] Tests red: `a_flooding_link_does_not_fill_the_instance_queue` (the other players' inputs arrive), `an_honest_fight_stays_under_the_udp_rate`, `a_lasting_flood_closes_only_its_link`, `one_source_cannot_fill_the_pending_logins`, `one_source_cannot_fill_the_chat_places`, `a_connection_over_its_receive_budget_is_closed`, `spoofed_restarts_of_one_source_do_not_stop_another`, `no_unverified_answer_is_larger_than_its_request`, `a_source_over_its_connection_limit_is_refused`, `another_user_id_on_udp_is_refused`, `a_restarted_link_keeps_its_new_client_id`, `a_lost_udp_link_ends_the_player_with_a_final_save`, `a_refused_identity_leaves_world_unchanged`.
  - Deviation: `a_lasting_flood_closes_only_its_link` became `a_lasting_flood_keeps_its_link_and_is_no_finding` (`ro-game::endpoint`, `tests/endpoint/limits.rs`): Phase 4's limiter drops the datagrams over the rate and never closes a link, because how often a client that draws several hundred frames a second sends is not proven (`UdpInboundLimit`); a flood costs its sender only what it sends too much, and no violation rule hears of it. The honest fight is `ro-util::rate` `the_default_limit_admits_three_times_the_measured_rate_for_long` (three times the measured peak of 21 frames a second, twenty seconds without a pause) instead of `an_honest_fight_stays_under_the_udp_rate`. *(round 22, Group 6, 2026-12-26)*
- [ ] Implement. (d) and (e) of G-P8-11 belong to Phase 7 T9; T1 only checks them.
- [ ] Gate `affected,golden`. Commit.

### Task 5: Database roles, backup, restore, upgrade (G-P3-26, G-P8-07)
**Files:** new `scripts/db/roles.sql`, `scripts/db/grants.sql`; one migration: P1 (`game.account_event`, once approved); `crates/ro-db/src/repo/account_event.rs` (`AccountEventKind`; a new kind is added there and in the table document, by the task that writes it); `crates/ro-db/src/content.rs`; new `scripts/db/{backup,restore,verify-backup}.sh`; `docs/tools/database-operations.md`; `crates/ro-server/src/boot.rs`; `scripts/lib/`; tests `ro-db::roles`.
**Decisions:**
- Three roles: `rizeonline_owner` (migrations, import), `rizeonline_server` (the game), `rizeonline_backup` (attribute `REPLICATION` for `pg_basebackup` and the WAL stream, and `SELECT` for `verify-backup`; no write anywhere). Roles belong to the whole cluster and creating them needs an administrator, so `scripts/db/roles.sql` creates them, run once per cluster, never a migration. Passwords are set outside the repository.
- **The rights are not a migration.** A migration that skips itself where the roles are missing would be recorded as done and never come back. `scripts/db/grants.sql` can be run any number of times; `ro-server migrate` runs it after every migration, and warns and goes on where the roles do not exist (development, tests).
- It first makes `rizeonline_owner` the owner of both schemas and of every table and sequence in them: the existing ones belong to whoever created the database, and default rights only cover what a role creates itself.
- Then the rights: in `game`, SELECT, INSERT, UPDATE, DELETE and the sequences for the server role; in `content`, SELECT; and the same as `ALTER DEFAULT PRIVILEGES FOR ROLE rizeonline_owner`. The two `_sqlx_migrations` tables stay read-only for the server role.
- Exceptions stand in the script as two short lists. **Append-only** (`game.economy_log`, P1, P5, P6 and later ones): no UPDATE, no DELETE. **Server-owned in `content`** (P3, the drop tables T22b writes, `cash_shop_product.stock`): the writes they need. A task that adds such a table adds its line.
- This task creates P1. If the user has not approved it, the P1 migration follows with the approval.
- A purchase of a limited product lowers `content.cash_shop_product.stock`, so the server role also gets UPDATE (`stock`) on that table: a line of the second list.
- The production boot refuses a database whose imported tables lack an import (`ro_db::stale_imports`, Phase 4 Task 20). `ro-server migrate` and the upgrade drill therefore run `ro-import import` after the migrations and before the start.
- **Data review N-2:** `stale_imports` compares the build's name only, so a corrected snapshot or mapping of the same build passes unnoticed. `ro-import` writes the hash of snapshot and mapping it used (`import_meta.source_sha256` exists and is not read), the binary carries the hash it was built with, and production refuses a difference. (N-5, the wording of the refusal, was done in Phase 4 Task 39.)
- Production start already refuses a schema that is behind (`boot.rs`, `schema_versions_match`) and never migrates; today only `ro-import` can migrate a production database. New: `ro-server migrate`, run as the owner role.
- Backup: a base backup every night plus continuous WAL archiving (`pg_basebackup`, `archive_command`), encrypted before it leaves the machine, retention as Q9. The key of the backup is never only on the machine that is backed up.
- **Outside the database** and backed up with it: the configuration, the TLS key, the shop's folder, `data/zones` with the navmesh files, and the secrets of T7's list. Without `RO_HARDWARE_KEY` every stored hardware hash is worthless.
- Restore order after a crash: files and secrets, database, `verify-backup`, start.
- [ ] Tests red (db): `roles_created_after_the_migration_still_get_their_grants`, `every_table_and_sequence_belongs_to_the_owner_role`, `the_server_role_cannot_write_the_migration_tables`, `a_corrected_snapshot_of_the_same_build_is_refused`, `every_game_table_has_a_decided_grant` (walks the database's own catalog; vacuum guard), `append_only_tables_refuse_update_and_delete`, `a_table_made_later_can_be_used_by_the_server_role`, `the_grants_do_nothing_without_the_roles`, `the_server_role_can_run_every_repository_call` (the whole repository suite runs under the role), `the_migrate_command_brings_an_older_schema_up_to_date`, `the_server_role_cannot_migrate`.
  - Deviation: `the_server_role_can_run_every_repository_call` (the whole repository suite under the role) was replaced by a walk over the rights table, `every_game_table_has_a_decided_grant` (the database's own catalog against `scripts/db/grants.sql`, vacuum guard), and one play round under the role, `the_server_role_can_play` (a character made, loaded and saved; `ro-db::roles`). Running every repository test twice under two roles would double the db scope for a check the rights walk already makes. *(round 22, Group 6, 2026-12-26)*
- [ ] A restore drill on a copy: `verify-backup` compares row counts, the sum of gold and Cash per account, and the number of item serials with the source at the same WAL position. Record the time it takes. *(moved to Phase 10, K369: waits for the rented machine; no longer blocks the Phase 8 close)*
- [ ] A restore from the copy at the second place, on another machine, with the key from its own keeping place. *(moved to Phase 10, K369: waits for the rented machine; no longer blocks the Phase 8 close)*
- [ ] A restore to a chosen moment that proves Q9's bound: a marked row written 6 minutes before the end is there. The drill is repeated once a month; its date is a metric with an alert (T6). *(moved to Phase 10, K369: waits for the rented machine; no longer blocks the Phase 8 close)*
- [ ] A drill of a schema upgrade on a restored production copy (G-P8-07). *(moved to Phase 10, K369: waits for the rented machine; no longer blocks the Phase 8 close)*
- [ ] `economy_log` retention as Q9; a purge exists only as an owner command.
- [ ] Gate `affected,db,heavy`. Commit.

### Task 6: Metrics, dashboards, central logs (K32)
**Files:** `crates/ro-server/src/boot.rs` (exporter), new `crates/ro-server/src/process_metrics.rs`; `crates/ro-game/src/instance/{metrics,inbound,outbound}.rs`; `crates/ro-db/src/pool.rs`; new `ops/monitoring/` (scrape config, dashboards as JSON, alert rules); `docs/tools/monitoring.md`.
**Interfaces (metric names):** `ro_server_latency_seconds{instance_id}` (arrival to send), `ro_net_bytes_total{direction,carrier}`, `ro_process_resident_bytes`, `ro_db_pool_connections{state}`, `ro_db_transactions_total{kind}`, `ro_ue_receive_bytes`, `ro_build_info`.
**Decisions:** no label holds a name, an address or an id of a person. Ids of instances are the only unbounded label, and a closed instance's series are dropped. Tick and latency histograms get fixed buckets at 1, 2, 4, 8, 12, 16.6, 20, 25, 33.3, 50, 66.6 and 100 ms (each limit of the table is a bucket edge; the login histogram has 2 s and 10 s), so quantiles can be summed over instances. The central system reads the files and the loopback `/metrics`; the server gains no new outbound connection.
- **The scraper must not hold the admin token:** `/metrics` lies behind the same token as every command today (`ro-admin/src/server.rs`). A second, read-only token reaches `/health` and `/metrics` only. The scrape config names the file it is in, never the value.
- [ ] Tests red: `the_metrics_token_runs_no_command`, `latency_is_measured_from_arrival_to_send`, `metric_labels_hold_no_personal_data` (scans the exposition after a scripted session), `a_closed_instance_leaves_no_series`, `every_dashboard_query_names_an_existing_metric`.
- [ ] Alert rules: a missed tick budget, queue depth over L10, latency over L9, an unsaved character, a dead instance, a backup older than 26 h, a WAL archive that fails or is 5 minutes behind, no restore drill for 35 days, no commit for 30 s, a restart of the process, a GM login, disk over 80 % (the times guessed).
- [ ] Central storage as Q8. Gate `affected`. Commit.
  - Written (round 22, Group 6, 2026-12-26; not built, not run): Q8 is decided by K275 (2) and (3). Prometheus, Loki, Alertmanager and Grafana run on the game machine beside the server; Alloy writes to them on 127.0.0.1 (the SSH tunnel and its unit are removed). Every monitoring program listens on 127.0.0.1 only and has a systemd drop-in (`ops/monitoring/systemd/`: `MemoryMax` about 3 GB in all, `CPUWeight` 20, `Nice` 10, `IOWeight` 20, `OOMScoreAdjust` 500; guessed). Prometheus keeps 90 days or 4 GB, Loki 14 days (guessed). Alarms go by Telegram only; an always-firing `Watchdog` sends one message a day, a dead machine sends no alarm and no outside check is set up (question P8-MON-1). `docs/tools/monitoring.md` is rewritten for one machine; the tunnel key row of `docs/tools/deployment.md` became the Telegram token row. The box stays open until the gate `affected` (`ro-server::monitoring`) is green.

### Task 7: Linux deployment and acceptance (K29, K30, K228 (6), G-P8-01, G-P8-02, G-P8-04, G-P8-05, G-K36-12 to -14)
**Moved to Phase 10 (K369, 2026-12-26):** the whole task waits for the rented machine and no longer blocks the Phase 8 close (replaces K366 (3)). Work already written for it stays in the tree, unticked.
**Files:** new `ops/systemd/ro-server.service`, `ops/nftables/`, `ops/sysctl/`; `scripts/deploy.sh`, `scripts/ci.sh`; `config/production.toml`; `crates/ro-server/src/{config,boot}.rs`; `ro-server/src/admin_commands.rs` (`open_listeners`); `docs/tools/deployment.md`, `docs/tools/runbooks.md`.
**Decisions:**
- **Where (K228 (6)):** a rented Linux machine with protection against floods. Nothing is rented now, so everything is written for it and tried on a local Linux VM first; the acceptance on the machine waits. What the offer must have: protection that passes on the client's own address (a proxy that hides it turns every per-source limit against all players), UDP included; the cores and memory T8 measures; a second machine or disk elsewhere for backups.
- The unit runs as its own user with `NoNewPrivileges`, `ProtectSystem=strict`, `ProtectHome`, `PrivateTmp`, `CapabilityBoundingSet=CAP_NET_BIND_SERVICE`, `LimitNOFILE=65536`, `Restart=on-failure`, `RestartSec=5`, `StartLimitBurst=5` in 10 minutes (guessed; then it stays down and alerts, because an endless crash loop hides its cause), `TimeoutStopSec=90` (the bounded shutdown takes at most 65 s, Task 36 G-Q-46).
- Secrets come through `LoadCredential` or an environment file readable by root only. Production refuses to start without `RO_DB_URL` and `RO_ADMIN_TOKEN` from the environment (today only the file format of the log is enforced).
- **`scripts/deploy.sh` never loses what players had saved.** Production boots only on exactly its own schema, and a database with newer migrations is refused (`SchemaStatus::Ahead`), so an old binary cannot start after `migrate`. The order:
  1. Build and checksum the release, start nothing. Tell the players.
  2. Stop the old server the normal way: no new logins, everybody out, final saves. The deployment goes on only if the process ended cleanly and its last line says `ro_persist_unsaved_at_shutdown_total` = 0. Else it stops here and the old server starts again.
  3. Backup, with the WAL position written down. No player is in, so it holds everything.
  4. `ro-server migrate` (migrations, rights), `ro-import import`.
  5. Switch the symlink, start with `maintenance = true`: the admin listener only, no public one.
  6. Health check: `/health`, content loaded, a character loaded and saved in a transaction that is rolled back.
  7. `open_listeners` over the admin API. **This is the point of no return.**
- **What "back" means:**

  | Failure | The way back | Lost |
  |---|---|---|
  | in steps 1 and 2 | the old server runs on or starts again | nothing |
  | in 3 to 6, release without a migration | the old symlink, start | nothing |
  | in 3 to 6, release with a migration | restore the backup of step 3, old symlink, start | nothing: nobody was let in |
  | after step 7 | **never** by restoring: that would throw away what was played since. A fault is fixed forward with a new release; if the server must go down, it goes down with its saves | nothing |
  | after step 7, the data itself is damaged | the user decides: a restore to a moment, with the loss named beforehand; items and money after it are read from the economy log | what they accept |

  For that reason a migration only adds (K213 (2)). A removal comes one release later, when nothing reads the old form any more.
- **Secrets, one list** in `docs/tools/deployment.md`: `RO_DB_URL` and the role passwords, `RO_ADMIN_TOKEN`, the metrics token, `RO_HARDWARE_KEY`, `RO_PRELOGIN_SALT`, the TLS keys, the backup key. Each with its keeper, its file mode, how it is changed and what a change breaks. Names only, never a value.
- Sockets: larger UDP receive buffers by `sysctl`; nftables limits new connections per source below the application's own limits, so a flood is dropped before it costs a task. The rule set is generated from the listener and endpoint rows and checked against them at every start of `deploy.sh`, because the ports live in the database and T25 opens channels from those rows. Inbound is closed by default; PostgreSQL and the admin port are never open; the maintenance access over SSH has its own line and takes keys only. Attacks larger than the line are the provider's part (K228 (6)).
- The admin API stays on loopback; remote access is an SSH tunnel. A non-loopback bind without TLS in front is refused in production (closes G-P8-02).
- [ ] Runbooks: a found dupe (find by the economy log, take away, who decides), a taken-over GM account, a flood, a restore, a failed deployment.
- [ ] Drills on Linux: `a_failed_deployment_with_a_migration_returns_to_the_old_state` (gold, items and serials of every character equal before and after), `a_failed_deployment_without_a_migration_returns_to_the_old_state`, `a_deployment_stops_when_a_save_is_missing`.
- [ ] Test red: `maintenance_opens_no_public_listener`, `the_firewall_opens_exactly_the_rows`, `production_requires_its_secrets_from_the_environment`, `production_refuses_an_admin_bind_outside_loopback`.
- [ ] `scripts/ci.sh --scope all` green on Linux; every path-case or tool difference is fixed, none skipped. The Windows-only .NET steps stay named in the output as not run there.
- [ ] G-K36-12: a changed `// covers:` marker in any crate selects `ro-codegen::implementation_matrix` in scope `affected`. G-K36-13: `scripts/phase0-acceptance.ps1` step 8 takes the free-port rewrite of `phase1-acceptance.ps1`, so it never meets a running server. G-K36-14: the wire log rolls at midnight (test with the injected clock: `the_wire_log_starts_a_new_file_each_day`).
- [ ] G-P8-05: the sqlx step covers every crate with queries; a `.sqlx` change selects `ro-import`.
- [ ] Run on Linux: boot, `/health`, a real client login, SIGTERM with a player in game, the save checked in the database.
- [ ] `systemd-analyze security` result recorded. Commit.

### Task 8: Load inside the process, tick profile (needs no client)
**Files:** new `tools/ro-bench/` (`src/main.rs`, `scenario.rs`, `player.rs`, `report.rs`); `docs/tools/ro-bench.md`; new test `ro-bench::scenarios` (`#[ignore]`, scope `full`).
**Interfaces:** `ro-bench run --scenario <name> --players <n> --ticks <n> [--json]`. The report holds tick p50, p99 and max, bytes out per player, heap blocks per tick and memory per player.
**Decisions:** it drives the real `Instance` through its input queue with injected clock and randomness. **Every player enters by `InstanceInput::PlayerJoin` with real TCP and UDP outbound queues** whose other end is the tool: `add_player` is test support, such a player has no connection, and visibility, replication and encoding, the cost that decides L1, would not run for it. The tool drains both queues and answers UDP packets with acknowledgements, so the reliable layer does not stall. It opens no socket and needs no login; `docs/tools/ro-bench.md` names what it leaves out: sockets, the cipher in the network tasks, TLS and the side services. Scenarios: `idle`, `spread` (500 players over the map, 2,000 spawned NPCs, `npc.max_per_instance`), `crowd` (500 players within 80 m, the enter radius; `max_visible` 128 applies), `combat` (`crowd`, everyone casting at the client's fastest rate), `join_storm` (500 joins in 10 s), `save_storm` (5,000 characters' final saves into a real test database).
- [ ] Test red: `a_scenario_reports_as_many_ticks_as_it_ran`, `the_same_seed_gives_the_same_bytes`, `every_simulated_player_receives_output` (vacuum guard: bytes above 0 for each), `the_reliable_window_never_stalls`.
- [ ] Record the first numbers on Linux in `docs/phase-8/performance.md`: they replace the guess behind L4 as an observation, and the user is told if L4 cannot hold. *(moved to Phase 10, K369: waits for the rented machine; no longer blocks the Phase 8 close)*
- [ ] `save_storm` measures the time per save transaction and how many run at once, over the writer's present pool of 2 and queue of 4,096, and so proves or disproves L8. More writers at once need an order per character; the pool's size is then checked against PostgreSQL's `max_connections`.
- [ ] Profile `crowd` and `combat` (Tracy, spec §16: `tracing-tracy` behind a feature that no release build turns on); list the five most expensive parts. Optimisation itself is T31. Commit.
  - Written (round 22, Group 6, 2026-12-26; not built): workspace dependency `tracing-tracy` 0.11; `ro-bench` feature `tracy` (installs `TracyLayer`, turns on `ro-game`'s new feature `tick-spans`); `Instance::tick` opens a span `tick` and one per phase (`input`, `compute`, `apply`, `after_apply`, `project`, `persist`, `replicate`) only with `tick-spans` (the `phase!` macro in `instance/tick.rs`); `docs/tools/ro-bench.md` says how to run it. No release build or script turns it on; `Cargo.lock` gains the Tracy crates at the batch's first build, and `cargo deny` checks them. Open: the profile itself and the five most expensive parts (a run with a Tracy viewer on Linux, with T8's first numbers).

### Task 9: Navmesh export (K18, K178; tools and data only)
**Files:** new `tools/ro-uexport/src/RoUexport/Navmesh/`; `data/zones/<build>/<level>/navmesh.bin` and the manifest; `docs/tools/ro-uexport.md` §navmesh; `crates/ro-content/src/navmesh.rs` (loader); tests in `RoUexport.FullTests`, `ro-content::navmesh`.
**Interfaces:** `ro-uexport navmesh --build <build>`; `ro_content::NavMesh { fn poly_at(&self, x: f64, y: f64, z: f64) -> Option<PolyRef>; fn neighbours(&self, p: PolyRef) -> &[PolyRef]; }`.
**Decisions:** it reuses the tile reader of the heightmap export (`docs/phase-4/ground-height.md` 2c: 988 cm tiles, agent radius 35 cm, height 144 cm, climb 35 cm). It keeps polygons, links and area ids; it drops detail triangles, which the height grids already hold. The output is the same byte for byte on a rerun. L_JailIsland has no navmesh and is listed as such.
- [ ] Tests red: `the_export_reproduces_the_committed_files`, `every_polygon_link_has_its_way_back`, `every_player_start_point_lies_on_a_polygon` (the exceptions are listed by name).
- [ ] The size is measured first (the height grids are 23 MB today); over 50 MB (guessed) it is compressed with the codec the workspace already has, and the user is told. Commit.

### Task 10: Build diff tool (K36, G-K36-07)
**Files:** new `tools/ro-codegen/src/diff.rs` (`ro-codegen diff --from <build> --to <build>`), `tools/ro-import/src/diff.rs` (`ro-import diff`); `docs/tools/build-diff.md`.
**Decisions:** the catalog part reports added, removed and changed fields, handles, checksums and enum values, and lists the matrix rows that lose `verified`. The content part reports rows and values per table. A build layer can remove a base record with `removed = true`, which G-K36-07 needs before the first patch.
- [ ] Tests red over two small made-up builds: `a_changed_handle_is_reported`, `a_removed_record_is_reported_with_its_matrix_row`, `equal_builds_give_an_empty_report`, `a_removed_record_is_not_generated`.
- [ ] Data review N-6: `ro-import report` shows the drop coverage (monsters and chests with and without rows), the open half of G-P4-05. Test: `the_report_counts_monsters_without_drops`.
- [ ] A patch-day checklist from the tool's output, with the G-K36 rows that are due on a patch. Commit.

### Task 11: Crash safety proven (spec §11.4, R-ARCH-10, G-P3-125, G-P4-16)
**Files:** new `crates/ro-server/tests/crash_safety.rs` (db), `crates/ro-game/tests/anti_dupe/crash.rs`; `docs/phase-8/crash-safety.md`.
**Decisions:** three failures are forced: the process is killed (no shutdown path), the database is stopped and started again, one instance panics. After each, the invariants of `docs/phase-3/anti-dupe.md` must hold: no serial twice, gold and Cash equal to the sum of the economy log since the snapshot, no order delivered twice.
- Experience and points that commit with items need Phase 5 Task 11 (owed columns) and Phase 6 Task 12 (`PointChange`, save rule). If this task runs earlier, that case is written when they merge; the others do not wait.
- **This run covers what exists now.** T31 repeats it after Phase 7 over every place that holds gold or items: bags, bank, clan balances, listings, boxes, stakes, pending rewards.
- **A long database outage is bounded.** Today players go on earning in memory, and a crash then loses all of it. After 60 s without a commit: no new login, a notice to everybody, no exchange (they are refused already). After 5 minutes: everybody is sent out by the normal leave; the final saves wait in the queue and are written when the database is back. The process does not stop by itself while a save waits, and the queue must hold one final save per player: `persistence.queue_capacity` rises from 4,096 to 12,000 (two per player of the target and a spare, guessed). Both times are settings (guessed); Q19 confirms the rule.
- The bound after a kill is one save interval **plus** the time the last save waited in the queue.
- **A character that breaks its instance is held back.** If an instance panics twice within 30 minutes while handling an input of the same character, that character's next entry is refused with a text and reported (alert, GM list). In memory, lifted by a GM or a restart. So one bad row cannot close a channel of 500 again and again.
- G-P3-125: the drop-cap counters live in World's memory. The table `item_drop_limit` has no rows, so no cap is lost today. What a restart and two instances do to a cap is written down and pinned by a test; a stored counter would need a table and is proposed only when the operator sets a cap.
- [ ] Tests red: `a_killed_server_loses_at_most_one_save_interval_and_its_queue_wait`, `a_long_outage_stops_logins_and_then_sends_players_out`, `the_saves_of_an_outage_are_written_when_the_database_returns`, `a_character_that_panics_its_instance_is_held_back`, `an_unknown_stored_item_does_not_shut_its_owner_out` (G-P4-16: the item is kept aside and reported), `a_kill_between_commit_and_reply_neither_loses_nor_doubles_an_item`, `an_unknown_outcome_followed_by_the_final_save_keeps_the_committed_state` (items, Cash, premium hours, experience), `a_database_outage_refuses_exchanges_and_saves_later`, `a_panicking_instance_leaves_the_others_running`, `a_drop_cap_after_a_restart_starts_at_zero`.
  - Written, unbuilt (round 22, Group 1, d174db7da): `an_unknown_outcome_followed_by_the_final_save_keeps_the_committed_state` (`ro-game` `save/crash.rs`: coupon item and premium hours, awakening items, gold, Action Points, awake level and experience; Cash is on the account and no save writes it; points through `PointChange` are `social::clan` `a_donation_of_battle_points_moves_them_once_however_it_ends`), `a_database_outage_refuses_exchanges_and_saves_later` (`save/crash.rs`); `a_kill_between_commit_and_reply_neither_loses_nor_doubles_an_item` is `anti_dupe::crash::a_kill_at_any_step_leaves_the_whole_action_or_nothing_of_it` (`Kill::Committed`).
- [ ] Mutation checks on the guards those tests protect. A found defect is fixed here, test first. Gate `affected,db`. Commit.

### Task 12: The account web panel and the shop's rest (K193 (2), K198, K203, K212, K223 (2); G-P4-97, G-P4-182)
**Files:** new `crates/ro-login/src/panel/{mod,handlers,session,page}.rs`; `crates/ro-login/src/serve.rs`; `crates/ro-db/src/repo/account.rs`; `crates/ro-game/src/world/` (one request), `crates/ro-game/src/instance/item_service.rs`; migrations P4 and P6 (P1 comes with T5); `crates/ro-login/src/places.rs`, `webshop/`; `tools/cash-shop/generate.py`; `docs/phase-8/web-panel.md`; tests `ro-login::panel`, `ro-game::item_services`.
**Interfaces:** routes `POST /panel/login`, `POST /panel/logout`, `GET /panel/overview`, `GET /panel/orders`, `POST /panel/seal-password`, `POST /panel/password`. `WorldHandle::change_seal_password(account, old: Option<SealPassword>, new: SealPassword) -> Result<SealChange, WorldError>` (`WorldRequest` is opaque and built only by the handle).
**Decisions:**
- Login with the game account, through T3's limits. The session is a random 256-bit cookie (`Secure`, `HttpOnly`, `SameSite=Strict`), in memory, 30 minutes idle (guessed). Every POST needs a token bound to the session. Pages send a strict content policy and forbid framing. Every value is escaped on output.
- **Address:** its own listener row (P4) with host and port, and its own certificate files (`[panel]` in the configuration), because browsers must accept it; the login's certificate is the game's own. Until a domain exists the panel runs on loopback only.
- **Places:** the panel has its own connection places, apart from login and shop, and its own row in T3's table. A crowd of browsers never takes a login place.
- **Overview:** Rise Cash; per character gold, Action Points, level, premiums and their end. **Orders:** `game.cash_shop_order`, newest first, 50 per page, own account only, a gift shown to both sides.
- **Protection password:** 4 to 9 digits (K194), stored as a hash, rule as Q10. **Every check of the old one runs through the one desk in the game's memory** (`item/service/attempts.rs`), whether the account is in game or not: a second counter in `ro-login` would allow a free search of a number of 4 to 9 digits. If the account is in game, the change goes through World to the instance, so memory and database never disagree. A change with the right old password clears the K198 wait.
- **Account password (`/panel/password`):** needs the present one. It ends every other panel session of the account, and World ends the running login session, whose token would live two hours more.
- The panel moves no item and no money. Paying real money for Cash is not part of this plan.
- [ ] Tests red: `an_order_of_another_account_is_never_shown`, `a_post_without_its_token_is_refused`, `the_new_seal_password_works_in_the_running_game`, `the_old_seal_password_stops_working`, `a_change_during_a_protection_request_keeps_one_password`, `no_password_reaches_a_log`, `an_ended_session_cannot_act`, `wrong_old_passwords_on_the_panel_count_toward_the_wait`, `a_password_change_ends_the_other_sessions`, `panel_visitors_take_no_login_place`.
  - Written, unbuilt (round 22, Group 4, 7ef81f708): `a_change_during_a_protection_request_keeps_one_password` (`ro-server` wiring, `account_panel.rs`), plus `two_changes_at_once_leave_the_game_the_password_of_the_database`. The defect it found is fixed: `PanelBridge::seal_writes` keeps the desk in DB commit order. `the_old_seal_password_stops_working` is covered by `the_new_seal_password_works_in_the_running_game`, which asserts that the old password is `Wrong`.
  - Written, unbuilt (K374 (3), branch `phase-8/k374-web2`): a change that judged the old password while another session's change was written first gets its own notice, "the password changed meanwhile, try again" (guessed), and the panel session stays (`PanelError::SealChangedMeanwhile` -> `PanelFailure::SealChangedMeanwhile`; before, it counted as `AccountGone` and logged the session out). Tests: `a_lost_seal_race_is_told_and_the_winner_stands` (`ro-server` wiring), `a_lost_seal_race_is_told_and_the_session_stays` (`ro-login` panel), `the_protection_password_changes_only_from_the_judged_one` (`ro-db`).
- [ ] The shop's gift window (K212): the official one needs a login and is not in our copy. When the user has saved that page, our form follows it; without the page ours stays, marked guessed, and the row is decided with Q3.
- [ ] G-P4-182: an order keeps what was bought (P6): the purchase writes its lines in its own transaction, the send reads them. Without the approval the rule of `docs/phase-4/web-shop.md` section 10 stays. Test: `a_changed_product_does_not_change_a_paid_order`.
  - **The free pieces of a premium are orders of their own (K256 (3)), so lines are written per order, not per product:** the premium's own order gets the premium lines only, a piece's order only the line of its `reward_item_id`, also the orders `insert_rewards` makes and the waiting ones the migration fills. Copying all lines of the product to each order would give everything once per piece. The lines also need `bound_hours`, `is_tradable`, `is_sellable` and `is_bankable`. *(K374 (2), P8-WEB-1: written, unbuilt (branch `phase-8/k374-web1`): migration game/0560 adds the four columns as the product's table has them and fills the waiting orders from the product rows as they stand; `write_lines` copies them at the purchase, `HASH` carries them and the delivery uses the order's own rules. Tests: `a_changed_product_does_not_change_a_paid_order` (the four rules), `the_migration_gives_waiting_orders_the_rules_of_their_product`, `a_changed_product_still_delivers_by_the_orders_own_rules`.)*
  - **This closes a gap of Phase 4 (review m-4):** a waiting free piece is looked up in the product as it is now, so removing its item from the premium makes the order undeliverable. Until then an operator removes no item row of a premium. Test: `a_waiting_free_piece_is_delivered_after_its_item_left_the_premium`. *(Written, unbuilt (round 22, Group 4): the test is in `ro-game::bank` (web_shop). The binding columns: K374 (2), written, unbuilt (branch `phase-8/k374-web1`, game/0560); the test now delivers the piece with the rules its order keeps.)*
- [ ] Data review N-7: `generate.py --later` only updates; it also writes a new product, since section 10 asks for a new product number when the content changes.
- [ ] G-P4-97 (K223 (2)): the recipient refuses a waiting gift, the Cash goes back to the giver in the same transaction; at most 20 waiting gifts from one giver to one recipient. This is a second limit beside the 10 gifts a minute that exist; both are checked before the payment. Refusing and sending the same gift at once: exactly one wins, by a condition on the order's state. Tests: `a_refused_gift_pays_the_giver_once`, `refuse_and_send_at_once_have_one_winner`, `the_twenty_first_waiting_gift_is_refused_and_free`.
- [ ] Implement; each change writes one `game.account_event` row. Gate `affected,db`. Commit.

### Task 30: The synthetic load client (K228 (5))
**Decided by the user:** it is written, kept outside the public repository, and connects only to our own server.
**Files:** none of it in this repository. The tool is a small Cargo workspace of its own in a private folder, with its documentation; it uses this repository's protocol crates by path. In this repository only the server's side: the switch `load_test` (`ro-server/src/config.rs`), the admin command for a permit, and a rule in the leak scan that refuses a tracked file with the tool's package name. No committed file, this plan included, names the folder. `tests/common/ue_client.rs` stays where it is and is not turned into a library; the tool has its own client half.
**What it can do:** login, zone TCP and UDP, movement, chat, attack; `--players`, `--ramp`, `--minutes`, `--behaviour walk|fight|town|mixed`. It is no copy of the game client.
**Decisions:**
- **It reaches only our server:** a list of allowed addresses is built into it. The program takes no other address, neither as an argument nor from a file; the list lies with the tool, never here.
- It first asks the admin API for a permit. Only a server started with `load_test = true` gives one, and the config loader refuses that key in production mode. The permit ends with the run.
- It creates its accounts itself, with the prefix `load_`, in a separate database, **and fills them to the size of a played character**: full bags and bank, quests, skills, a clan. The sizes stand in the run protocol; empty characters would make saves and memory look cheap.
- It runs on a second machine in a private network: on the server's own it would take the cores it measures. It reports its own CPU, and the time from an action to its effect as the client sees it, beside the server's own latency.
- [ ] In the tool's folder, tests red: `an_address_outside_the_list_is_refused`, `no_argument_changes_the_list`, `a_server_without_a_permit_is_refused`, `a_player_walks_and_is_seen_by_another`, `a_player_disconnects_with_a_saved_position`. *(Round 22, Group 2: the server's commands exist; the tool's side is open.)*
- [ ] Here, tests red: `production_refuses_the_load_switch`, `a_permit_needs_the_admin_token_and_ends_with_the_run`; the leak scan finds a planted file.
  - Written, unbuilt (round 22, Group 2, a9755d319): `production_refuses_the_load_switch` (`ro-server` `config`), `a_permit_needs_the_admin_token_and_ends_with_the_run` (`ro-server` `admin_commands`); `ro_server::load_permit` (`load_permit`, `load_permit_check`, `load_permit_end`). The leak-scan rule is given to the user (private scan); its planted-file check is open.
- [ ] 100 players for 10 minutes against a local server as its own acceptance. Commit here only the server's side.

### Task 34: Hostile input before the login (R-PROTO-7)
**Why:** the end of World, a login listener, the side services or one zone transport stops the whole server (`ro-server/src/tasks.rs`). A panic that a stranger can cause by one packet is therefore a stop for all players, repeated at will.
**Files:** property tests in `ro-net-tcp`, `ro-net-ue`, `ro-game::endpoint`, `ro-social::hardening`, `ro-login::api`, with the generators in each crate's `tests/`; `docs/phase-8/hostile-input.md` (the list of surfaces).
- [ ] The surfaces, each with malformed, cut, oversized and repeated input, thousands of cases by `proptest` with a fixed seed in CI: zone TCP framing and cipher; the UDP stateless handshake; packet, bunch and partial-bunch reassembly; NMT login; the Socket.IO upgrade and payloads of all five services; every HTTP route of login, shop and panel (headers, bodies, JSON depth).
  - Written, unbuilt (round 22, Group 4), the panel part: panel, registration/e-mail, transfer page: `ro-login::panel` `hostile` (4 tests incl. listener). Ticket web window: `ro-login::api` `support_tickets::the_ticket_window_survives_hostile_input`.
- [ ] For each: no panic, no growth without a bound, the listener still serves the next client. Tests `<surface>_survives_hostile_input`; a vacuum guard counts the cases and the surfaces.
- [ ] A found defect is fixed here, test first. Gate `affected`. Commit per crate.

---

## Wave 1 — decided refusals (written after T2's keys, built after T2)

Common shape of T13 to T17, T23 and parts of T24 to T27: for each row, look at the evidence once more (captures by `ro-pcap walk-zone` and `walk-tcp`, our own wire logs, the catalog `source`). Give the row its `decision` and, for c2s, its `refusal` level (a silent refusal, T2), or hand it to the task that builds it. Where a task says "answered", the row gets an ordinary handler and its own test instead. Then the generated-table test of T2 covers it, and the row's `// covers:` marker stands on the test of its group. **A capture or an RE read that shows a refused row in use takes it back** (`docs/phase-3/row-triage.md`, take-back rule).

### Task 13: `NPC_C` copies and multicasts (131 rows; K207 (1), K171 (5))
**Files:** `catalog/udp/rpcs/npc_c.toml`; test `ro-game::refusals`.
- 84 + 34 copies of owner-only calls, `NPC_C.ChangePlayerHelper`, and the two copies Phase 4 left without code (`ChangeCapeSkinBonusType`, `Client_CraftingProcessSpeedChange`, re-tagged to 8 by K207 (1)): an NPC has no owning connection. A c2s one is `high`: an unmodified client cannot send it. The s2c ones are never sent.
- 10 multicasts pending evidence (`AIFlyAtack`, `Multi_PlayMontage`, …): never sent; the monster's swing travels as s2c 0x26.
- [ ] Test red: `a_player_call_on_an_npc_channel_is_refused` for every c2s row, with the NPC's and the player's state compared.
- [ ] Tag the rows, generate, gate `affected,codegen`. Commit.

### Task 14: Engine control messages and stock `PlayerController` calls (63 rows; G-X-04)
**Files:** `catalog/udp/nmt.toml`, `catalog/udp/rpcs/mmo_player_controller_c.toml`; `crates/ro-net-ue/src/nmt.rs`; `crates/ro-game/src/zone/udp_login.rs` and the instance's control handling (this task wires `refused_nmt` in both); tests `ro-net-ue::nmt_fuzz`, `ro-game::refusals`.
- 14 NMT messages. This task wires the third dispatch point. `Failure`, `Abort` and `SecurityViolation` are handled, not refused: the server closes the link on them, with the final save if a player is in. `ActorChannelFailure` is counted by class and is an error of ours. The other ones are refused. `CloseReason` is only sent, when T19 kicks.
- 49 stock calls. The c2s ones an unmodified client sends by itself, found in our own wire logs, are `expected`; the rest are `low`. `ServerMutePlayer` and its relatives change nothing.
- [ ] Count every row in the wire logs of the E2E sessions; the table goes to `docs/phase-8/refusals.md`.
- [ ] Tests red: `a_client_failure_message_ends_the_link_with_a_save`, `an_unknown_control_message_is_refused_without_a_panic`, `an_actor_channel_failure_names_its_class`.
- [ ] Tag, generate, gate. Commit.

### Task 15: Engine movement and correction candidates (22 rows; K136, G-P1-28, G-P2-19, G-P2-27, G-P2-31)
**Files:** the pawn and controller catalog files, `catalog/tcp/opcodes/movement.toml`; test `ro-game::refusals`.
- The client moves by the TCP position record; no `ServerMove*` was ever seen. The c2s rows are `medium`; `ServerSetSpectatorLocation` is `expected` (the client sends it at the join). The s2c rows are never sent: the correction is s2c 0x05 selector 1.
- With the whole family refused, G-P1-28 (the packed movement bits) and G-P2-31 (the two net cache indices) need no value; they close as "not used". G-P2-19 waits for RE8-9 (needs a live client): the angular velocity form stays guessed until then.
- [ ] Test red: `an_engine_move_never_changes_the_position`. Tag, generate, gate. Commit.

### Task 16: Debug and test leftovers (22 rows)
**Files:** catalog files of the pawn, controller and social component; test `ro-game::refusals`.
- All refused. The c2s ones are `high`, except those our own wire logs show from the unmodified client. `Server_DropTestRequest` can clear an inventory, `NationChangeTest`, `RaceTest` and `TeleportTest` change a character: they are refused for GMs too (the K172/T16 drop rates are checked by tests, not by this call). `MPC.TestRandomizeQuestPool` is here too: the Phase 5 plan leaves it to this phase (its official body is for GMs only).
- The two rows without a name (`PC.B9C2B9E`, `PC.E106F975E`): the first stays refused as unresolved (R-PROTO-1); the second is named by the prototype's notes as the client's own GM consistency check, so it is `expected` if our wire logs show it.
- [ ] Test red: `a_test_call_from_a_gm_changes_nothing`. Tag, generate, gate. Commit.

### Task 17: NFT records (10 rows; K206 (4), Q4)
**Files:** `catalog/udp/rpcs/{mmo_player_controller_c,social_system_component_c}.toml`; `crates/ro-game/src/zone/udp_join/calls.rs`; new `crates/ro-game/tests/nft.rs`.
**Decision (recommended in Q4):** no chain, no wallet, no mint.
- An answered refusal: `CreateNftCharter` gets `Client_CharacterNFTMintResult(CNFTMintWalletNotRegistered)` (2, a verified code), so the window does not hang. Its `WalletAddress` and `ProtectionPassword` are never logged: both get the catalog's `secret` flag.
- **The Export Character Scroll** (810412000, products 263 and 500) opens the window that sends `CreateNftCharter` (P9-002: the own player id, a wallet address from the NFT data, a typed protection password). Its transfer is ours (K245 (1), K312): the code on the account page and `game.character_export`; the answer to the call also names that page (T19 bullet "Character transfer").
- `ClinetSendNft` sends the empty list at the entry, as today; that is the true state, so the row becomes `implemented`.
- The equip, unequip and bonus requests, `ClinetSendDeleteNft`, the bonus menu and its result are refused or never sent.
- [ ] Tests red: `a_mint_request_is_answered_and_changes_nothing`, `the_wallet_and_password_never_reach_a_log`, `an_nft_equip_request_is_refused`.
- [ ] RE8-15 is open and depends on Q4: only if the user wants the set bonus is it asked, then its own task and table proposal. Gate. Commit.

---

## Wave 2 — after Phase 7

### Task 1: What Phase 7 carries over (K215; runs first)
- [ ] Take the "carried" list of the Phase 7 gate report and the closing scan of Phase 7: matrix rows without implementation or test, open gap rows, deferred tests, guessed values that name a later check.
- [ ] First, already when the Phase 4 branches have merged (before wave 1), then again after Phase 7: rerun the coverage scan of `future-phase-row-coverage.md` by script on the catalog of that day; no total is copied from a document. Compare the phase 8 rows with the appendix here; every row that is new, gone or taken back is written into the owning task.
- [x] The five conditional rows of the appendix: strike each one that Phase 4 closed; the rest go to T24 and T27 as written there. *(checked 2026-12-26, round 22, Group 6, on `phase-8/round21` bd6aba6b6; "written" means on the branch, not built yet)*
  - ~~`PC.ServerChangeName`~~: Phase 4 ignores the engine's rename with a log line and changes nothing (`instance/character_service.rs`; `ro-game::item_services` `the_engines_rename_changes_no_name`). T24 drops `a_direct_name_change_is_refused`.
  - ~~`PC.ClinetSendWebShop`~~: sent since Phase 4 batch 4-B and verified against the recording of 2026-12-22 (`cash_shop/send.rs`, `instance/web_shop.rs`; `ro-game::bank` `a_delivery_is_told_by_its_pieces_and_the_answer_to_the_page`, `ro-game::item_records` `a_shop_answer_is_written_in_the_recorded_form`). T27's "never sent" for it no longer holds.
  - ~~`SSC.Server_BuyBattlePoints`, `SSC.Client_BuyBattlePointsStatus`~~: built by Phase 4 at the prices of K220 (1) (`ro-game::item_services` `each_package_moves_its_gold_and_points_together`, `a_purchase_is_refused_with_the_clients_codes`, `points_are_bought_for_oneself_only`).
  - `PC.ServerPremiumReloadShop`: Phase 4 did not close it; T27 refuses it `low` (K219, G-P4-94; catalog phase 8; `ro-game::refusals` `a_shop_reload_request_is_refused`, written). It stays T27's until the batch is green.
- [x] The Phase 2 and 3 rows of `docs/phase-0/gap-list.md` that no plan names: G-P2-03, -04, -06 and G-P3-01, -02, -05 to -10, -12, -13. Strike each one the code has closed and give the rest an owner here. *(checked 2026-12-26, round 22, Group 6, on `phase-8/round21` bd6aba6b6; "written" means on the branch, not built yet)* Each row's status stands in the gap list.
  - Struck: G-P2-03 and G-P2-04 (every zone has a live level and is open or closed by a named decision, `docs/phase-8/zones.md` section 3; residue G-P8-19, T29), G-P3-01 (closed by K238 (1), K244 (3), K219 (1); values stay `guessed`, measurement in T28), G-P3-07 (index row; the rest per skill in the K224 matrix, T26c; the cast-time unit a register row, T28), G-P3-08 (`GetHitRate` ported, level cap 85 verified; parity samples T28), G-P3-10 (K158), G-P3-12 ((c) built; (a), (b) per source in G-P3-14 to -18, of which G-P3-18 stays T26c's).
  - Owners: G-P2-06 (d) `IsResetPosition` and `IsAlwaysSpawnTown` → T29 (RE of the login and respawn paths, else a decision "unused"; question P8-T1-3); G-P3-02 rest → T28 (RE: `BT_GenericAI` trigger reading, AI speed and time units, `Enum_ScanType` order), Phase 7 T13 (the held agree turns, back through the Phase 7 carry list), T33 (`SSID`, `SITEM`, `nation_label`, families 9 and 252 marked unused, raw); G-P3-05 → T28 (spawn yaw); G-P3-06 → T28b (a field zone with many monsters and a UDP walk); G-P3-09 rest → T26 with RE by T28 (0x15 sub 1 and 3, `event_flag` above 0, `is_unlock_value`, whether the client writes c2s 0x03 sub 4); G-P3-13 rest → T28b (does an attack end the blink).
- [ ] Check only, no work here: G-P8-11 (d), (e) are built by Phase 7 T9 (the social sub-object is open already; `Client_UpdateSequentialDetails` comes with Phase 7 T27).
- [x] Known candidates, checked by name: the clan socket events `item-failed-pool`, `character-shortcuts` and `nation-change`, if Phase 6 T11 did not take them (then T23); the open drop chances and parity samples of Phase 4 (then T28); G-X-08 (struct members); G-X-01 to G-X-06 (G-X-04 is T14's); the deferred tests of Phase 4 (set and rune bonuses, bag to bag, the last chest of a stack) and K205; the Phase 6 reviews of clan chat, whispers and punishments.
  - *(checked 2026-12-26, round 22, Group 6, on `phase-8/round21` bd6aba6b6; "written" means on the branch, not built yet)* `item-failed-pool`: built in Phase 8 under K319 (`ro-social::item_recovery` `the_gift_of_reclamation_lists_the_own_unclaimed_losses`, written). `character-shortcuts` and `nation-change`: not taken by Phase 6 T11 (catalog phase 6, `none`) → T23 (refused and logged, catalog phase 8, a test each; building the clan's nation change would be a new task, question P8-T1-1). Open drop chances (110 quest-item slots by K239 (2)) and the Phase 3 parity samples (P-DMG, P-HIT, P-EXP kills, P-REG, P-DROP, P-GOLD) → T28, as written there. G-X-01, -02, -03, -05, -06, -08 → index rows: the members and parameters of phase 8 go to the task of their row (T14, T17, T23, T24, T27; FText to T27), the earlier ones come back through the Phase 7 carry list or become register rows in T33; `PazarPreview` and `ChannelSpesificRulesData.IsRowEnable` → T27 and T29; G-X-04 is T14's. Deferred Phase 4 tests (set and rune bonuses, bag to bag, the last chest of a stack): steps 18 to 20 of the Phase 5 T20 play list, not run (K317) → T32. K205 (`kaleb_monster_ignores_a_passer_by` exists nowhere) → Phase 7 T11b through its carry list, else T26 and T32. Phase 6 reviews: clan chat and whispers (`chat_clan_*`, `chat_private_*`, `Server_CreatePrivateMessage`, `Client_ReceivePMMessage`) → T23, the wire-log check T28c; punishments: `JailEscape` built, `Client_UpdatePunishment` and `Client_TeleportBlockStatusRep` are phase 6 and built, so T19 owns `JailEscape` only; address and hardware punishments stay T20's.
- [ ] The skill matrix (K224): every row still `none` or `stub` goes to T26c.
- [ ] Every item gets a task here: an existing one, or a new one with files, tests and its wave. This is the last phase: "carried to the next plan" is not an answer any more.
- [ ] Update the graph and the matrix; tell the user what was added.

### Task 18: Navmesh in the game (K18, G-P8-12)
**Files:** `crates/ro-game/src/nav.rs` (new `NavMeshValidator`), new `src/nav/path.rs`; `movement/speed.rs`; `ai/`, `npc/spawn`; `teleport/town.rs`; `ro-server/src/wiring.rs`; tests `ro-game::nav`, `::speed`, `::ai`, `::town_return`, a heavy test over the real files.
**Interfaces:** `NavValidator` keeps its two methods and gains `fn path(&self, from: Vec3, to: Vec3, max_nodes: u16) -> PathResult`. `PathResult::{Found(Vec<Vec3>), Partial(Vec<Vec3>), None}`.
**Decisions:**
- **Players:** first in observation only. `is_walkable` is counted, never enforced, until T32's hour of play shows 0 refusals; pulling an honest player back is worse than what the check gains. Then the user decides about enforcing. The margin around a polygon is the agent radius, 35 cm.
- **Height (G-P8-12):** a player's feet more than the client's jump height above every ground layer, for longer than its fall takes, is a `InvalidPosition` violation. Mounts, flight and GMs are exempt. Jump height and gravity come from the pawn's class defaults. **Waits for RE8-9 (live client); it blocks only this rule and its two tests (`standing_in_the_air_is_a_violation`, `a_jump_and_a_fall_are_not`).** The rest of the task does not wait; until the values are read the height is only counted.
- **Monsters** follow the path when the straight line is blocked; at most 256 nodes per search (guessed) and a budget of searches per tick; a search over budget waits for the next tick. A longer one goes to `spawn_blocking` and returns as a message (spec §10).
- Line of sight now answers for the 13 aggro triggers and 8 attack rows that ask for it. A town return and a spawn draw are projected onto the mesh.
- [x] Tests red: `a_monster_walks_around_a_wall`, `a_monster_does_not_see_through_a_wall`, `a_path_search_stays_in_its_budget`, `a_level_without_a_navmesh_accepts_every_position`, `a_town_return_lands_on_the_mesh`; besides them `a_way_leads_around_a_wall_step_by_step`, `the_searches_over_the_budget_wait_for_the_next_tick`, `a_long_search_comes_back_as_a_message` (`ro-game::nav`), `a_spawn_draw_lands_on_the_mesh` (`ro-game::ai`, with the first two), `a_move_off_the_navmesh_is_counted_and_never_refused` (`ro-game::speed`). Built: players observed only (`ro_moves_off_navmesh_total`, an `info` line a minute; `check_move` no longer asks the navigation), the monsters' ways (`nav/steer.rs`: the tick budget, a search over it waits, a search stopped at its limit goes on off the tick on `spawn_blocking` and comes back on the instance's channel), line of sight for the aggro triggers and attack rows that ask for it (`AiView::sees`), town returns, town revives, same-zone gates and spawn draws moved onto the mesh (`nav::onto_mesh`), the server reads `<navmesh_dir>/<client_build>/` (new key `navmesh_dir`) and gives each instance its level's mesh. Deviation: `NavValidator` gains `mesh()` and `project()` instead of `path()`; the search needs the tick's budget and reusable lists (R-RUST-7), which a `&self` method cannot hold. No heavy test over the real files: the game crate has no pattern for reading them. *(2026-12-26, branch `phase-8/navmesh-game`, written, not built)*
- [ ] Tests red, height (G-P8-12): `standing_in_the_air_is_a_violation`, `a_jump_and_a_fall_are_not`. Wait for RE8-9 (jump height and gravity of the pawn).
- [ ] T8's scenarios again: L1 must still hold. Gate `affected,heavy`. Commit.
- **K372, 2026-12-26:** (3) P8-NAV-1 keeps what is built: with no way a chasing monster stands at the end of its partial way, a wandering, fleeing or homing one walks on straight (`docs/phase-8/guessed-values.md`). (4) P8-NAV-2: snapping the arrival of a cross-zone gate (in the target zone, at the entry) and the wander points (at think time) onto the navmesh leave this task and become Phase 9 rows; Phase 9 numbers them in its own open list (no row is added here).

### Task 19: Violation policy and punishments (3 rows; G-P8-16, G-P4-113, G-P3-96)
**Files:** new `crates/ro-game/src/violation_policy.rs` (`movement/policy.rs` exists); `violation.rs`; new `crates/ro-game/tests/violation_policy.rs`; `crates/ro-social/src/violation.rs`; `ro-server/src/wiring/`, `logging/mod.rs`; `ro-server/src/config.rs`; `world/admission.rs`; `ro-login/src/handlers/`; `ro-db/src/repo/punishment.rs`; no migration (P1 exists since T5); tests `ro-game::violation_policy`, `ro-login::api`, `ro-social::hardening`.
**Interfaces:** `ViolationPolicy::decide(&mut self, v: &Violation, now_ms: u64) -> PolicyAction` with `PolicyAction::{Log, Correct, Kick(&'static str)}`; config `[[violation_rule]] kind, severity, count, window_s, action`.
**Decisions:**
- **One owner per player:** the counters lie with the player in its instance and move with it at a transfer; nothing is shared (R-ARCH-3). A violation seen elsewhere arrives as a message: from a zone endpoint as an `InstanceInput`, from a side service through `ro-server`'s wiring and `WorldHandle` (`ro-social` keeps its own kinds and knows no game crate, R-ARCH-5). Before a player exists, only T3's and T4's limits act.
- **A kick closes every link:** the instance ends the player as a normal leave, World ends the session, and with the session its Socket.IO connections; the zone's TCP and UDP links close last.
- **Every kind logs once per connection and 60 s, the rest is counted.** Today each violation writes a `warn` line, and a client may cause 50 a second. The log file also gets a size limit per day; above it only `error` lines are written, and one line says so.
- `[[violation_rule]]` replaces the keys `speed_exceeded` and `invalid_position` of `[movement]`; the loader refuses a file that has both.
- No rule bans by itself (Q5). A kick is the normal leave with its final save.
- Default rules, guessed, active only after the user's choice: 30 refused moves in 60 s; 3 `high` violations in 60 s; the existing flood rule. GMs are exempt from the movement rules (K131).
- A claim of the client (`ClientReport`: 0x82, `AntiCheatMessageToServer`, macro and captcha calls, the `/pre-login` secret) can be counted and shown to a GM, but no rule may act on it. The config loader refuses a rule of that kind with an action other than `log`, and it never counts toward another rule.
- `DuplicateItem` never kicks: it is a fault of the server and raises the alert of T6.
- Punishments: Phase 6 T19 owns the moderation commands, the store's reader and the login check (K114); this task extends that reader and writes no second one. Phase 6 applies 1 to 4, 6 to 8 and 21. Here the others are checked at their system (RE8-18, `EPunishmentTypes` verified): 5 attack and skill, 9 teleport, 10 gathering, 11 fishing, 12 drop, 13 crafting exchange, 14 upgrade, 15 and 16 NPC sale and purchase, 17 item exchange, 18 to 20 earning experience, battle points and event gifts, 22 dismantling, 23 spin, 25 to 29 solo and group dungeon, castle war, titan war, Sevenfold, 30 warehouse. 24 `All` means every one of them. `a_banned_account_is_refused_at_login` below only guards what Phase 6 built.
- `Client_UpdatePunishment` only shows a red line of text; the client blocks nothing by itself, and the types 0, 1 and 24 show no text (RE8-18). So the server's check is the only one, and for type 24 the player also gets a system message. `Client_TeleportBlockStatusRep(true)` sets the one gate the client has, for teleports; it goes out at the start and with `false` at the end of a type 9 or 24 punishment (guessed trigger, G-P3-96).
- **Jail (K245 (2), K312):** zone 5500, `L_JailIsland`, built completely here. Only a full GM sends a player there, for the official 10, 30 or 60 minutes, verified by the server at every call; the cheat detection never sends anyone by itself. `JailEscape(EscapeObje)` comes from a click on the escape object, and the client checks its distance; the server checks the zone, the object and the distance itself, and the click does not end an open punishment. The gate lets a player out once the time is over and only while the player carries a **Redemption Scroll** (389041000, shop product 321, 6,000 Rise Cash; its client text: "Needed to leave Exile Island."). A new login leads back to the island; of a bank only taking out is allowed. The zone has no navmesh and no spawns (T9, T29). Code: `ro-game/src/jail.rs`, `ro-game/src/instance/jail.rs`, `ro-db/src/repo/jail.rs`; `docs/phase-8/jail.md`.
- **Character transfer (K245 (1), K312):** the **Export Character Scroll** (810412000, shop products 263 and 500) is our own transfer between accounts, without a blockchain: a single-use code on the account page moves the character, table `game.character_export` (game 0453). In the game its window sends `CreateNftCharter`, which is answered as before (no wallet) with a line naming the account page. A jailed character cannot be transferred. Code: `ro-db/src/repo/character_export.rs`, `ro-login/src/panel/transfer.rs`; `docs/phase-8/character-transfer.md`.
- [ ] Tests red: `too_many_refused_moves_kick_with_a_save`, `a_spread_of_refused_moves_does_not_kick`, `a_gm_is_never_kicked_for_movement`, `no_rule_can_ban`, `counters_move_with_the_player`, `a_side_service_violation_reaches_the_player`, `a_kick_closes_tcp_udp_and_sockets`, `repeated_violations_write_one_line`, `a_banned_account_is_refused_at_login`, `each_punishment_type_stops_its_system` (table over the enum, vacuum guard), `an_ended_punishment_stops_nothing`, `the_all_punishment_stops_every_system`, `a_rule_that_acts_on_a_client_report_is_refused_at_boot`, `a_jail_escape_outside_the_jail_changes_nothing`.
  - Written, unbuilt (round 22, Group 3): `each_punishment_type_stops_its_system`, `an_ended_punishment_stops_nothing`, `the_all_punishment_stops_every_system` (`ro-game` binary `punishment_table`, phase-8/g3-gm 524a47338). Gates for kinds 10–19 and 22 are in place. Still open: kinds 19 and 23 are gated but untested; 27 and 29 have no instance entry; 28 has no Titan War. `a_kick_closes_tcp_udp_and_sockets`: written, unbuilt (round 24, phase-8/kick-links). The instance tells World of every `LeaveReason::Kicked` in the apply phase that removes the player (`LeaveReporter::kicked`, a `LeaveNote::Kicked` on the leave queue, before the leave report); World ends the session the stay was admitted with (never a newer login of the account) and announces it (`WorldHandle::subscribe_session_ends`, also for a changed password, a GM's key from elsewhere and a ban); the wiring hands it to `ro_social::SessionSockets::close`, which closes the verified clan sockets, the bound auction sockets and the chat socket of the character. The zone TCP and UDP links close in the replicate phase of the same tick, after the note was sent: last in the order of requests, not in wall time (the sockets close on the side services' own tasks). Tests: `ro-server::e2e_social` `a_kick_closes_tcp_udp_and_sockets`; `ro-game::gm` `a_kick_closes_the_tcp_and_udp_links_and_ends_the_session` (the UDP link); `ro-game::world` `a_kick_ends_the_session_of_its_stay_and_announces_it`, `an_honest_leave_ends_no_session`, `a_kick_leaves_a_newer_login_of_the_account_in_place`; `ro-social::session_end` (new quick binary) `the_end_of_a_session_closes_the_sockets_of_its_character_and_no_other`, `a_chat_socket_whose_player_left_first_still_closes`. Every `Kicked` leave ends the session, the server's own disconnects after a fault it cannot repair in memory included (question P8-KICK-1).
- [ ] Gate `affected,db`. Commit.

### Task 20: Client reports, hardware id, captcha (16 rows; G-P8-08, G-P4-62)
**Files:** `crates/ro-game/src/zone/tcp_session.rs`, `udp_join/calls.rs`; new `crates/ro-game/src/client_report.rs`, `captcha.rs`; `ro-db/src/repo/account_hardware.rs`; migration P2; tests `ro-game::client_report`, `::captcha`.
**Decisions:**
- **Client reports are signals, never proof.** Everything below is sent by the player's machine and can be forged, a clean report as well as a bad one. A report is counted and shown to a GM beside the server's own findings. It punishes nobody, and a clean one clears nothing. All of them are `ViolationKind::ClientReport` (`low`; T19 forbids any action on it).
- **0x82 (RE8-3, answered).** `clean_status_text` is `CLEAN` or a verdict. Any other text is counted, and logged by its length and a hash, nothing more: since no rule may act on it, sorting the known texts would gain nothing. The text is never a metric label.
  - `captured_state_byte`, `protected_wrapper_value` and the builder's constants are decoded with `preserve` and compared with nothing. This part of G-P8-08 closes as "not used".
  - One report comes about every 60 s; none for 5 minutes is noted (guessed). A missing report is a signal too, not a reason to end a session.
- **`AntiCheatMessageToServer` (RE8-5, answered)** carries bytes, not text. At most 1,024 are accepted (guessed); length and a hash are logged, never the content: it can name a player's programs. How often it comes is not known, so its absence means nothing.
- The hardware id is stored as HMAC-SHA256 under the server secret `RO_HARDWARE_KEY` (P2, Q6). A hardware punishment compares hashes. The id is a client's claim as well: it helps against an honest client on a banned machine, not against a changed one.
  - **Worthless ids ban nobody:** empty, all zeros, known defaults of boards without a serial (a list in the configuration, as hashes). An id seen on more than 5 accounts (guessed) is shown to a GM as doubtful and matches no punishment.
  - The id comes by an RPC after the join, so a banned machine is stopped there: the player leaves before the first tick that shows it to others where possible, else at once. The login cannot know it.
  - One write per session at most, 5 hashes per account at most; a further one replaces the oldest. A client that repeats the call writes nothing.
- `ServerReportingPlayer`: the reporter id must be the caller's own; one report per target per 10 minutes (guessed); one `account_event` row. Reports of chat lines (`ReportPMChat`) stay in Phase 6's `game.chat_report`.
- `ClientReceiveMacroReporting(ReporterId, IsGMReporter)` goes to the reported player only (RE8-2). It names the reporter, so we do not send it for a player's report (our own choice, to protect who reports; the official trigger is not known). With `IsGMReporter` it opens a captcha of kind 2; a GM's start uses `Client_ForceCaptchaReason` instead, so the row is never sent. *(K363, 2026-12-26: not never sent; carried to Phase 9, P9-450.)*
- `ServerExecRPC`, `ServerRMC` and `TestOTPLambdaMethod` are refused, `high`. `AntiCheatMessageToClient` is never sent: this client drops it unread (catalog note). *(K363, 2026-12-26: not never sent; carried to Phase 9, P9-451: the official recording of 2026-12-22 holds it 611 times.)*
- **Captcha (RE8-2, answered).** The client makes the four digits itself, checks them itself, and then sends `Server_ResponseCpt` with nothing but the kind. The server never sees question or answer, so a changed client can send the call at any time. What that is worth:
  - It is a **signal beside our own checks, never the only one**. Starting a captcha rests on what the server counts itself (upgrades, kills and pick-ups per time, evenness of their intervals). Passing it lifts only the pause of the action it stopped. It clears no violation, no counter and no flag, and gives nothing.
  - The answer counts only while a captcha of that kind (1 to 5) is open on this connection, once, not sooner than 2 s after its start (guessed: four digits are typed) and not after the deadline. Any other answer changes nothing and is counted.
  - A player who passes every captcha while the server's own numbers stay suspicious is put on the GM's list with both facts. Only a GM decides then (Q5).
  - **Start:** `Client_ForceCaptchaReason(kind, TerminationInterval)` for a chosen kind, `ClientForceUpgradeCaptcha` for kind 3 at the anvil, `OnClientRandomMacroCaptcha` for kind 5. `MPC.ClientRandomMacroCaptcha` is the client's own relay and is never sent. *(K363, 2026-12-26: not never sent; carried to Phase 9, P9-450.)* While kind 3 is open, the server answers an upgrade with code 11 `UpgradeMacro` and takes nothing.
  - **Deadline:** the server's own, 120 s (guessed). The client ignores `TerminationInterval` and uses 80 to 95 s of its own; we send 90 (guessed unit: seconds). Afterwards the session ends as a normal leave with its final save; no item or gold is taken. The client itself also marks the player as a macro user then; the server does not take that mark over.
  - A GM can start one. Automatic starts are a setting, off (Q5). None starts while the player's ROW Assistant runs (a published version note of the game says so, seen in a guide's copy: guessed). `ServerRandomMacroCaptcha` is the client asking for a check: `expected`, counted, no answer; the server's own clock decides. `ServerCaptchaSystemLog`: `expected`, counted.
- **The `/pre-login` secret (G-P8-08; RE8-4, answered)** is an MD5 over the user name and a fixed text built into every client. The text is a secret setting, `RO_PRELOGIN_SALT`, set by the operator like the other secrets (R-SEC-1); it stands in no code, document, fixture or log. Without the setting the check is off and the start says so once. A match proves only that the sender knows what every client contains, so a mismatch is counted as `ClientReport` and refuses nobody. Tests use a made-up text.
- [ ] Tests red: `a_clean_report_is_no_violation`, `another_verdict_is_counted_and_kicks_nobody`, `a_verdict_is_logged_by_length_and_hash_only`, `a_clean_report_clears_no_server_finding`, `a_missing_report_is_noticed`, `the_raw_hardware_id_is_never_stored_or_logged`, `a_banned_machine_is_sent_out_with_another_account`, `an_empty_hardware_id_bans_nobody`, `a_client_cannot_grow_the_hardware_table`, `a_report_under_another_name_is_refused`, `a_reported_player_never_learns_who_reported`.
  - Written, unbuilt (round 22, Group 3, phase-8/g3-gm 2acd74c85): `a_clean_report_clears_no_server_finding`, `a_report_under_another_name_is_refused` (both ids).
- [ ] Tests red, captcha: `an_open_captcha_stops_upgrades_and_charges_nothing`, `an_answer_of_another_type_does_not_solve_it`, `an_answer_without_a_captcha_changes_nothing`, `an_answer_faster_than_typing_does_not_solve_it`, `a_solved_captcha_clears_no_violation`, `an_unsolved_captcha_ends_the_session_with_a_save`, `no_captcha_starts_while_the_assistant_runs`.
- [ ] Tests red, secret: `a_wrong_prelogin_secret_is_counted_and_refuses_nobody`, `without_the_setting_the_check_is_off`, `the_prelogin_salt_never_reaches_a_log`.
  - Written, unbuilt (round 22, Group 3, phase-8/g3-gm 2acd74c85): `the_prelogin_salt_never_reaches_a_log`.
- [ ] Gate `affected,db`. Commit.

### Task 21: GM tools (27 rows; G-P8-21, G-P3-57, G-P3-59, G-P4-73)
**Files:** `crates/ro-game/src/gm/{rpc,command,execute,forward,audit}.rs`, new `gm/info.rs`; `ro-server/src/admin_commands.rs`; `ro-social/src/clan/` (tickets); tests `ro-game::gm`, new `ro-game::gm_phase8`.
**What is built (RE8-6, RE8-7):**
- `Server_GmGetUserInfo` → `Client_OutputUserInfoDetails` (name, class, race, nation). Never captured, so guessed. The peer's note, also as corrected, names the beacon reply `ClientGetUserInfo` instead and cites R-14 row 5; that row (`docs/phase-2/blockers.md`) says the opposite: the beacon call is server to portal and this record is the candidate for the GM's client.
- `Server_GmUpdatePlayerAuthority` → `Client_UpdatePlayerAuthority` and its `Bp` twin. `Server_GmGetActiveZoneList(ProcessIndex)` → `Client_Client_GetActiveZoneList` with the list and the same index; the members of its element are in the catalog (two of them guessed); `ZoneIP` stays empty, a GM's list needs no address.
- `Server_ExecuteServerCommand(Command, Message)`: the client knows 37 names. Each name is either mapped to a GM function we already have, with the same checks and audit, or refused by name; the table stands in the code with all 37. `Message` is data: its words are parsed and bounded, and it is logged by length only. A name outside the 37 is refused, `medium`.
- `Server_GmGetGameTime` and `Server_SocialCommand_GetMapCount`: no reply record is known, so the answer is a system message to the GM (guessed): the server time, and the players per map.
- `Server_GmKillNpc`: `ForceKill` and `AllSsid` get their meaning (all units of that monster in the GM's own instance; the reach is guessed). The row itself is of an earlier phase; only the two flags are new.
- `RobBagExpansionSlots(iBagIndex)` **gives** the calling GM the slots of that bag (RE8-26 (b)); only a full GM, anyone else is refused, `high`. A bag of ours opens by the expansion item worn in its slot, so the call puts that item there without taking one from the inventory, through the same `item::txn` step as `BagItemInit`, with the item's normal duration, an economy row and an audit line. Only the two Bag Expansions (index 0 and 1); that form and the index base are guessed. (Phase 4's code comment calls it a removal, after the name; it is corrected here. The answer rests on the client's side only, since the server's body is a stub.) An open bag stays as it is, another index is refused.
- `ClientCheatFly`, `Ghost`, `Walk`; `Client_CommandBan` and `Client_CommandUnBan` as the notice of a T19 punishment.

**What is refused or never sent:** the two beacon replies (our server opens no beacon); `ClientSpyMod` and `ClientZblock` (their use is known, spying and a zone block by a GM command, but we offer neither, and both command names are refused); `ClientGetTargetPlayer` (no use shown) *(K363, 2026-12-26: not never sent; carried to Phase 9, `ClientSpyMod` P9-452, the beacon replies, `ClientZblock` and `ClientGetTargetPlayer` P9-453.)*; `Client_/Server_GetSpecificCommandStatus` (K136); the three GM lines of TCP 0x27 (the notice is the clan-socket banner, K136).
**Still blocked:** `Server_GmGiveRewardEx`: `iRewardType` is a bare number without an enum (RE8-6), so under R-PROTO-1 it is refused with a text to the GM (an answered refusal). RE8-26 (a) confirms that the client's files do not name the values: a capture or a live read of the panel is needed, and until then the call stays refused.
**A GM account is the widest door.** It logs in like a player, and T3 never locks a name.
- Accounts with authority 0 or 250 enter only from networks of a server setting (`gm_networks`, Q20). Another address is refused like a wrong password. Every GM login writes an `account_event` row and raises an alert.
- Limits per GM, kind and hour for what is given: gold, Cash, items (settings, guessed: 1,000,000,000 gold, 10,000 Cash, 200 items). Above them only the loopback admin API gives.
- **One store for a ban:** `Banned`, `UnBanned` and the panel write punishment type 1 (Phase 6 T19). Authority 255 is still refused at the login, but nothing here writes it any more; lifting a ban also sets a 255 back to 1.

**Decisions:**
- Every call checks for a full GM on the server at that moment and writes one audit line; calls that change a player also write `game.account_event`.
- An authority change from the panel can never give full GM (0): that needs the loopback admin API. It applies at the next login, and the target is disconnected: the client quits when its two authority values differ.
- `Server_GmGiveRewardEx`, once its types are read, gives gold, points and experience: all in one `item::txn` with the `PointChange` rider of Phase 6 T12 and its economy row, so an unknown outcome follows the one save rule. Count 1 to the carry cap; an unknown reward type is refused. Until then a GM gives gold and items by the existing commands.
- An admin command `setting <key> <value>` changes `test_shop_open` in every instance without a restart (G-P3-57). G-P3-59 closes with it: test items come from `give_item` (K174, K175).
- A flying GM's cast stays refused while moving (G-P4-73), as the client does not serve it.
- [ ] Tests red: `a_player_and_a_limited_gm_get_no_gm_answer`, `the_panel_cannot_make_a_full_gm`, `an_authority_change_ends_the_targets_session`, `a_reward_of_an_unknown_type_is_refused_and_gives_nothing`, `every_client_command_name_is_served_or_refused_by_name` (37 names, vacuum guard), `an_unlisted_server_command_is_refused`, `a_kill_of_all_stays_in_its_instance`, `a_ticket_request_is_refused_with_a_text`, `a_gm_opens_a_bag_once_and_a_player_never`, `the_test_shop_closes_in_every_instance`, `every_gm_call_is_audited`, `a_gm_login_from_elsewhere_is_refused_and_reported`, `a_gm_gives_no_more_than_the_hourly_limit`, `a_ban_has_one_store_and_lifting_it_clears_both`.
  - Written, unbuilt (round 22, Group 3): the five commands of an event room are served in the GM's room instance (guessed; question P8-G3-2). `/zcpvp` stays refused by name (P8-G3-1). Commits 7f52ad2a7 and 3fc8bc78c.
- [ ] Only after the reward types are read, tests red: `a_gold_reward_is_one_exchange_with_a_log_row`, `a_reward_with_an_unknown_outcome_is_not_repeated`.
- [ ] **Support tickets (`clan-tickets` on the clan socket, from Phase 6 Task 2; RE 7-26):** the server message is routed by `self`: `open`, `detail`, `reply`, any other value shows its text. The payload rows need a capture (T28), and a table needs the user's yes (Q16); until both exist, a ticket request is refused with a text and logged by length only. With both, tickets are a task of their own after this one: own account only, length and rate limits, a GM's answer audited, and its table is proposed then. The event is no matrix row of the appendix; T1 counts it when Phase 6 T2 has entered it.
  - **Settled for the player's support (K301 (3), K308 (6), 2026-12-24):** the RE (`docs/phase-9/re-p9-static-batch10.md` P8-T1) shows that `clan-tickets` / `TicketSystemGame` is the clan's ticket feature, not player support. Player support is the web window `WebTicketSystem`, built beside the web shop with the approved tables `game.support_ticket` and `game.support_ticket_message` and answered by the GMs in the content editor, every answer and close audited: [`docs/phase-8/support-tickets.md`](../../phase-8/support-tickets.md). The `clan-tickets` refusal above is replaced (2026-12-26, `docs/phase-8/re-clan-tickets.md`, branch phase-8/tickets): the client's bytecode gives the keys of both directions, and `TicketSystemGame` is the game's own window of the same support tickets (list, read, reply; it opens none), served from the same store (`docs/phase-8/support-tickets.md` section 8). Open: the window's address (needs live) and whether `Client_UpdateClientTicketCount` is the support badge or the lucky draw's count (section 5 of that document).
- [ ] Gate `affected`. Commit.
- **K372 (1), 2026-12-26 (P8-GMT-6):** `Client_DropTestRequest` is `never_sent` (its request `Server_DropTestRequest` is not offered and its parameters are not resolved; RE reopens it): phase 8, `impl = "implemented"`, its `source` ends with "Owning phase 8 (K372: never_sent; …)". `Server_DropTestRequest` stays as built (a full GM reads why, anybody else is an `unauthorized_gm` violation). Tests: `ro-game` `refusals` `no_refused_request_draws_an_answer_that_is_never_sent` (a full GM's drop test, its line once, no K372 row reaches the client) and the source scan of `ro-protocol` `refusals`.
- **G-P8-56-a, RE 2026-12-26 (`docs/phase-9/re-g-p8-56a-commandban-chatwindow.md`, corrected the same day):** `Client_CommandBan(CharacterName)` and `Client_CommandUnBan(CharacterName)` carry the name of the character banned or freed; the client prints a chat log line, "NOTICE : /// <name> has been banned" (`ChatWindow_C.DisableBan`: `AddCommandLog`) or its unban mirror, and keeps nothing (no block list, no mute). The client chooses no recipients. **K377 (2) (P8-BAN-1 answered):** officially every player on the server sees it, so `/Banned` and `/UnBanned` of a full GM, once the ban is given or lifted, send it with the character's stored name to every joined player: `Moderation::typed` → `WorldHandle::announce_ban` → `InstanceInput::BanNotice` to every open instance → each joined player's UDP session (`ro-game` `instance/gm.rs` `ban_notice`). A refused command, and a second `/Banned` while the ban stands, send nothing. Both records are `implemented`. Tests: `ro-server` `content_editor` `a_ban_and_its_end_are_told_to_every_instance`, `ro-game` `gm_phase3` `a_ban_notice_reaches_every_joined_client_with_the_name`, `ro-db` `moderation_repo` (the stored name).

### Task 22: GM content editors and balance overrides (45 rows; K132 Q9, K52)
Three tasks, one after the other for T22c, then two that may run together:
- **T22c, first — targets and the override store:** `overrides.rs`, migration P3, the edit path (request, commit, replace, next tick), and the 8 target rows (`Get`/`SetTargetAttackRateDeffence`, `Get`/`SetTargetResistances` with their two answers, `Client_GMAddAttackDamageEvent`, `Server_UpdateForceAttackDamageGMEvent`).
- **T22a — skills (27 rows):** `UpdateSkillMain`, `UpdateSkillType1` to `9` and `18` and `UpdateMagicTrigger` in both directions, `Server_ChangeDamageOverrideByClassToClass` and the reload pair.
- **T22b — items and drops (10 rows):** the item, set item and drop rows and `Server_ScanRuneRates`. Editable with them: the values of a web shop product row, `content.cash_shop_product_item.bound_hours`, `is_tradable`, `is_sellable` and `is_bankable` included (K249, K252, K255; for later deliveries only; the table's checks refuse what no flag can say).

**Files:** new `crates/ro-game/src/gm/editor/{mod,skills,items,drops,targets}.rs`; `crates/ro-content/src/overrides.rs`, `snapshot.rs`; `ro-db/src/repo/overrides.rs`; migrations P3 and P5; tests `ro-content::overrides`, `ro-game::gm_editor`.
**Interfaces:** `Overrides::apply(&self, content: &mut Content) -> Result<ApplyReport, OverrideError>`; `EditRequest` → database commit → `ContentHandle::replace` → the instances take it at their next tick.
**Decisions:**
- Full GMs only. An edit of imported data (item, set item, skill, skill types 1 to 9 and 18, magic trigger, class damage) writes P3; the import never touches it (K52). Drops are the server's own tables (K51) and are written there.
- **Every edit can be undone.** Each one, drop edits included, writes P5 in the same transaction: who, when, table, key, column, old and new value. The admin command `revert_edit <id>` puts one back and is an edit itself.
- **An edited item reaches who wears it:** after `ContentHandle::replace` every instance recalculates the players whose worn items or sets changed.
- **Skill matrix (K224):** an edit changes a value, not what is built, so a skill keeps its state; the matrix always checks against the imported row, never against an override.
- An edited row passes the same validation as the import. An edit that fails changes nothing and is answered to the GM only, by a system message: the item, set item and drop writes have no reply record (RE8-8).
- **Skills and magic triggers** have an answer that live clients read: after an edit the new row goes to every client by `Client_UpdateMagicTrigger`, `Client_UpdateSkillMain` or its type's record. A client that enters later gets the edited rows once, after its join.
- **Items, set items and drops** have none (RE8-8). `Client_Get*` only fills the GM's form after "Load". So other clients keep showing their own data after an edit, while the server counts with the new row; the GM is told so with each item edit. A lasting change belongs into a client patch.
- `sPercent` is the chance per dropped item, one number per entry beside the item and rune type; its base is 10,000 = 100 %: RE8-8 leaves it open, but the official drop roll is read already (`docs/phase-3/formulas-progression-loot.md`, roll 1 to 10,000). What the form loads is what it writes.
- `Get/SetTargetAttackRateDeffence`, `Get/SetTargetResistances`, `Client_GMAddAttackDamageEvent` and `Server_UpdateForceAttackDamageGMEvent` change one unit in memory until it leaves; they are never saved.
- The saved-magic reload pair (`Server_SocialCommand_ReloadMagic`, `ReloadMagicClinet`) follows G-P3-110; `Server_ScanRuneRates` has no known answer record (RE8-20): it is refused with a text to the GM; Phase 5 owns the rune rates.
- An item's price or its bonus changes for items that exist; no item is created or removed by an edit.
- [ ] Tests red: `an_override_survives_a_reimport`, `a_disabled_override_gives_the_imported_value`, `a_bad_edit_changes_nothing`, `an_edit_reaches_every_instance_at_its_next_tick`, `a_client_that_enters_later_gets_the_edited_row` (skills and triggers), `an_item_edit_tells_the_gm_that_clients_keep_their_text`, `a_loaded_drop_table_written_back_changes_nothing`, `a_target_edit_is_not_saved`, `a_reverted_edit_gives_the_old_value_back`, `an_item_edit_reaches_a_player_who_wears_it`, `a_limited_gm_cannot_edit`, one round trip per record.
- [ ] Each of the three has its own tests from this list, its own gate `affected,db,heavy` and its own commit.

### Task 23: Chat paths never sent (24 rows; R-08)
**Files:** `catalog/tcp/opcodes/` (0x27), the social component's catalog file; `crates/ro-game/src/zone/tcp_session.rs`; test `ro-game::refusals`.
- Chat travels over Socket.IO, where the mute, the length and the rate limits are. A chat line on TCP 0x27 would go around them, so the c2s rows are refused; the s2c rows are never sent.
- **The level is `low`, not more, until the live client has shown what it sends.** The client's own code composes a text emote and sends it by `Server_CreateEmoteMessage`, and both calls have an official body; only the captures lack them. In the live sitting (T28c) an emote and a whisper are typed and our wire log is read. Seen: the call is built (it hands the line to the chat service with all its limits) or `expected`. Not seen: it stays `low`. The 7 clan and whisper rows are here unless Phase 6 took them (T1).
- Three clan socket events without a receiver (`item-failed-pool`, `character-shortcuts`, `nation-change`) end here if Phase 6 T11 did not take them: each is built if the client's use is proven, else recorded as refused.
- [ ] Test red: `a_chat_line_over_the_zone_connection_reaches_nobody`. Tag, generate, gate. Commit.

### Task 24: Session, server state, travel (18 rows, 1 more only if Phase 4 closes without it; G-P8-22, G-P1-31, G-P4-55)
**Files:** `crates/ro-game/src/zone/`, `world/`, `premium/`; catalog files; tests `ro-game::udp_join`, `::transfer`, `::premium`.
- **Built:** `Server_GetServerTimes` → `Client_GetServerTime` (the injected clock; UTC and Turkish time; a day boundary, 22:00 Turkish time by K219 (5), comes from `game_day` of Phase 5 T13) and `ServerPing` → `ClinetPing`. `ClientWasKicked` and `ClientReturnToMainMenuWithTextReason` go out before a kick of T19 once the sent bytes of a text are proven. RE8-1 found the way (the engine's own text writer) but not the bytes, so this stays blocked; until then neither is sent and the link closes.
- `ServerNotifyLoadedWorld` and `ServerSendPing` are `expected` if our wire logs show them.
- **The rest by RE8-16 (answered):** *(K363, 2026-12-26: not never sent; carried to Phase 9, the six records called never sent below, P9-454.)*
  - Never sent: `ClinetTravelZone` (no session holds one; a zone change is a new login), TCP 0x17 (a mode flag without a known meaning), TCP 0x36 (a loading screen by map name; the client shows its own), TCP 0x79 tunnel resume (it hands over the nonce of the connection's cipher; our login already does that by its own record).
  - Never sent: `ClinetOpenServerState` and `ClinetOpenServerRemovePlayer` are the waiting list of a full dungeon (place in the queue, map, players waiting). Our dungeons have no such list (Phase 7 T10). If one is ever wanted, these are its records.
  - `ServerOpenSystemRemovePlayer` is not in the answer; by its name the way out of that list. Refused, `low`.
  - `TownForce`: refused, `low`; the client leaves by TCP 0x05. `TeleportFinishServer`: `expected`, since the client's code has a path to it; it moves nobody, the server's own state decides.
  - `SetClientType(type, PlayerIP)`: `expected`, used for nothing. The address in it is personal data: `secret` flag in the catalog, never logged, and never used in place of the connection's own.
- **Only if Phase 4 closes without it:** `PC.ServerChangeName` is refused and logged (`low`): the name change goes through the character service. Test `a_direct_name_change_is_refused`. *(T1, 2026-12-26: Phase 4 closed it; this bullet is void.)*
- G-P1-31 closes as "no answer is needed": the client entered and played without one in every session.
- Data review N-4: the recipe list a server offers follows the server's own number (`server_id`), and the setting becomes an override for one server (K374 (4): the override is the nullable column `game.game_server.crafting_recipe_list`, and the setting is removed). Today all servers of one database share it, so a second server would refuse recipes its window offers, with a violation against honest players.
- G-P4-55: the premium's server number comes from `game.game_server` through the boot config, and the constant `GAME_SERVER_NUMBER` goes.
- [ ] Tests red: `the_server_time_answer_holds_the_injected_clock`, `two_servers_offer_their_own_recipe_lists`, `a_ping_is_answered_once`, `a_premium_of_another_server_is_inactive_here`, `the_address_a_client_reports_never_reaches_a_log`, `a_finished_teleport_report_moves_nobody`. Gate. Commit.
  - Written, unbuilt (round 22, Group 2, a9755d319): `two_servers_offer_their_own_recipe_lists` (`ro-game` `item_services`), `a_premium_of_another_server_is_inactive_here` (`ro-game` `premium`); `ro_game::server_number::ServerNumber` replaces `GAME_SERVER_NUMBER` and reaches every instance through `TcpSessionDeps::server`; the recipe list follows `server_id`, the per-server override waits for P8-N4-1. The other four tests of the line are not this group's.
  - Written, unbuilt (K374 (4), P8-N4-1, 2026-12-26): the nullable `game.game_server.crafting_recipe_list` (game 0561; NULL = `server_id`) is the per-server override, read with the server's row at boot (`Network::crafting_recipe_list`, `ServerNumber::with_recipe_list`); the setting `CraftingRecipeListServer` is removed (its key, its seed row by content 0554, the boot warning). Tests `a_server_offers_the_recipe_list_its_row_names` (`ro-game` `item_services`), `the_row_s_recipe_list_overrides_the_server_s_own` (`ro-game` unit), `the_crafting_recipe_list_comes_from_the_server_row` (`ro-server` `network`), `the_crafting_recipe_list_round_trips_with_the_server_row` (`ro-db`, db), `the_shared_recipe_list_setting_is_gone` (`ro-content` unit) and the seed check of `mechanic_setting_seeds_exactly_the_known_keys` (`ro-db`, db).

### Task 25: Channels opened and closed by load (G-P8-17, K113 Q3)
**Files:** `crates/ro-game/src/world/channels.rs`, `instance/supervisor.rs`; `ro-server/src/network.rs`; tests `ro-game::channels`.
**Decisions:** the endpoint rows of `game.game_server_zone_endpoint` stay the pool of allowed channels (K116); no port is invented. A zone starts with its first channel. The next one opens when every open channel is at 80 % of its seats; an empty one closes after 10 minutes, never the first (both guessed). A closing channel takes no new player and moves nobody. Event and dungeon instances are not touched.
- [x] Tests red: `a_new_channel_opens_before_the_old_ones_are_full`, `an_empty_channel_closes_after_its_wait`, `the_first_channel_never_closes`, `a_player_who_returns_to_a_closed_channel_is_placed_by_fill_first` (K121 U-4), `a_reopened_channel_has_its_monsters`, `two_joins_at_the_limit_open_one_channel`. Written, unbuilt (closed after a green run): the first five and `the_stop_hands_over_the_channels_opened_by_load` in `ro-game` `channels` (`load.rs`), `a_reopened_channel_has_its_monsters` and `the_boot_opens_only_the_first_channel_of_a_pooled_zone` in `ro-server` `zones_boot`; the server wiring is `ro_server::channel_starter` (G-P8-17).
- [x] Gate `affected`. Commit. Written, unbuilt (closed after a green run): committed `wip(unbuilt)`, the gate is the batch's.
- **K372 (2), 2026-12-26 (P8-CHLOAD-1):** channels open and close by load as built (the first always open; the next at 80 % of the seats of every open one; an empty one closes after 10 minutes; guessed), with no switch.

### Task 26: Combat, stat and progression records (34 rows; G-P3-47, -84, -85, -87, -100, -101, -105, -110, -112, -136, -86, -75, -130, -146, G-P4-19, -20, G-P2-12 (a); -18, -23, -104 if open)
**Files:** catalog files; `crates/ro-game/src/{magic,buff,progression,combat}/`; the tests of those systems.
Cut by evidence question; each part starts when its answer is there and is its own task with its own commit:

| Part | Evidence | Rows and gaps |
|---|---|---|
| T26a | RE8-11: answered | **Built:** `ClinetSendPlayerLevel(Id, level, awakening)`: `Id` is the user id of the party member whose frame changes, not the receiver's. It goes to the other members at a level-up or awakening (trigger guessed) with the id Phase 5 T7b puts in the party frame; closes G-P3-100. **Never sent:** `SendMyInfo`, `SendSkillPoint`: the fields are known, but nothing shows when the server sends them, and their content reaches the client in other records (G-P3-101) |
| T26b | RE8-12: answered but for values and moments, which need a capture (T28) | The 0x25 stun records: 0x02 is sent since Phase 4 Task 38c; 0x03 raises both flags of the same event, and when the official server uses it is not known. The three 0x81 records: `update_base` has no type byte; the values of the type bytes in `clear` and `execute` are open (R-PROTO-1, G-P3-85). `Client_UpdateSkillCooldownReduceOrAdd(skill group, amount)`: the unit is open. The other five are never sent until a capture shows them |
| T26c | RE8-13: answered in part; **RE8-24: waits for a live client** | No rows. **Without RE8-24:** the effect types (G-P3-84, -112), from the skills' own data and descriptions, see below. **Only with RE8-24:** G-P3-75 (refusal flags, absorb counter, one-shot mana burn), G-P3-130 (the skill of a low-HP set trigger, with direct type 51), G-P3-146 (which skills send an aimed point), G-P4-19 (the switch of the set's mount speed bonus), G-P4-20 (set speed debuff rates), G-P2-12 (a) (what the walk and run toggle sends) |
| T26d | RE8-22: answered but for moments | **Built:** `Server_RecastSavedMagic(name, buff type)`: applies the saved buffs of the named player again, 0 = all; ended ones are left out. It takes a player's name and stands on the GM panel, so only a full GM may call it (guessed); anyone else is refused, `high`. An entry's end time never moves (G-P3-110 with the pair in T22a). **Refused, `low`:** c2s 0x11 `actor_flag_update`: the client's twin of our "buff ended" record; a client does not end buffs here. **Never sent, by Phase 4 T33's reading:** `StartHelperClinet` (the captured answer to a start is s2c 0x83) and s2c 0x84/0x07 `actor_player_helper_flag_update` (its writer returns at once unless a server setting is on; observers get `ChangePlayerHelper`). T28's capture of a running assistant (G-P4-130) checks both |
| T26e | captures and our own logs | the other 21 rows and the remaining gap rows |

Only if Phase 4 T20 did not strike them, in T26c: G-P3-18 (type 6 transform speed: no Rise skill uses it, so it closes as "not used"), G-P3-23 (the Phase 3 checks at a channel change and a town return: compare with the code, close or build), G-P3-104 (the usable-flag test of the reset item).

- Each row goes one of two ways. **Evidence arrived** (the table above, RE8-24, or a capture of T28): built with a golden or an RE-backed test. **No evidence by the start of T31:** refused or never sent, by the user's batch decision (Q3).
- Records whose content already travels another way are not sent: the 0x84 rows of HP, MP, stance and stealth (UDP properties and s2c 0x09/0x10 carry them; G-P3-47, RE-16, RE-22). The never-captured s2c 0x07, 0x13 full init and 0x15 rows are candidates for the same answer, each with its evidence line. *(K363, 2026-12-26: not never sent; carried to Phase 9, the 0x84, 0x07, 0x13/0x01 and 0x15 rows P9-456; `SendMyInfo`, `SendSkillPoint` and `StartHelperClinet` P9-455; the five other rows that `docs/phase-8/pending-combat.md` sends to Q3 P9-457.)* `Server_SetAreaMaxHPBonus` is refused: a client never sets its own HP. `serverRunMontage` and `ServerPlayerAnFx` are refused (`low`) because no session ever showed one; the official body of the first hands the animation on to everybody, so a sighting takes it back and builds that.
- G-P3-84 and G-P3-112: every direct type and buff type without an effect is listed with the skills that use it. Phase 4 T38 builds the missing effects first (K224). T26c takes **every** row the skill matrix still shows as `none` or `stub` when Phase 7 ends, with a class or without: items use the 600 skills without a class and monsters cast them. Sources in this order: reverse engineering, online research, HDKO (guessed). Only a user decision by name leaves one refused at gate 0, with nothing charged.
  - Direct types (RE8-13 agrees with our data): 35 repairs equipment by a percent, 51 damages nearby enemies by a percent, both from `first_damage`; 201 is the explosion of `Explosive Bolt`, its area and amount from the row (guessed).
  - Buff types: 10 magic attack, 11 experience, 16 gold gain, 29 immune to debuffs, 30 reflects debuffs, by `docs/data/tables/magic_type_4.md` 4.2. RE8-13 as corrected agrees: `AddItemBonusByType` (`0x1457BD490`) takes a rune type (`ERuinType`), not a buff type, so its field map says nothing about buffs. There 10 is fire resistance, 16 attack power and 29 dagger defence (`docs/phase-3/formulas-attack-defence.md` 1.3). 55 (battle points) is Phase 6 T18's; 165 and up by their descriptions. That the client only shows icon and duration for a buff is taken over: the change itself is the server's.
- G-P3-86, G-P3-105 and G-P3-136 need an observation nobody can make now; the user decides them with Q3 as "kept as it is".
- [x] Table `docs/phase-8/pending-combat.md`: row, evidence, way, test. No row without an entry. *(33 rows; written, unbuilt.)*
- [ ] Tests red: `a_level_up_reaches_the_party_frame_with_the_members_id`, `a_recast_by_a_player_is_refused`, `a_recast_never_extends_a_buff`, `a_repair_skill_restores_its_percent`, `a_fire_rune_and_a_magic_attack_buff_are_not_mixed_up`; the others by T2's table test. Gate `affected,golden`. Commit per group.
  - Written, unbuilt (round 22, Group 5, 341a095f0): `a_fire_rune_and_a_magic_attack_buff_are_not_mixed_up` (`ro-game` `buffs`); the level-up test exists as `party_wire` `a_level_up_reaches_the_other_members`; the two recast tests: see the deviation below; `a_repair_skill_restores_its_percent` is open.
  - Deviation (T26d, T21, T22): `Server_RecastSavedMagic` is not built as the table above says but "not offered" (`ro-game/src/gm/not_offered.rs`, `NotOffered::RecastMagic`): here a saved buff is in force from the entry until its end, so there is nothing to apply again. A full GM gets the line that says why, anybody else is an `UnauthorizedGm` violation (`ro-game::gm` `a_gm_reads_why_and_nothing_changes`, `nobody_else_gets_an_answer`). So `a_recast_by_a_player_is_refused` is covered by `nobody_else_gets_an_answer`, and `a_recast_never_extends_a_buff` has nothing left to test. *(round 22, Group 6, 2026-12-26)*

### Task 27: Item, loot, shout and shop residues (16 rows, 4 more only if Phase 4 closes without them; G-P3-35, -37, -120, -122, -123, G-P4-62, -170, -173 and the Phase 4 residues below)
**Files:** `tools/ro-codegen` (the `ftext` type), `crates/ro-bitstream/`; `crates/ro-game/src/{loot,item}/`; tests `ro-bitstream`, `ro-game::loot`.
- **Blocked by RE8-1:** the way of a text is known (the engine's own writer: a flag, a kind, then the data of that kind), its exact bytes are not. They need a read of that engine function or a capture. Then the catalog gets a real `ftext` type and `LootError` answers a refused loot. Until then the row is never sent and the player hears nothing, as today (G-P3-120, G-X-01).
- **Built:** `Client_ExchangeItemRunResult(code, reward)` (RE8-14, G-P3-123): 0 done, with the item that was given; 1 busy or dead; 2 no room or too heavy; 3 materials do not match. 4 and 5 show the same text as 3 and are not used. It goes out after the commit, so 0 is never sent for an exchange that did not happen; after an unknown outcome nothing is sent (K145). The special-box calls are refused (`low`): no special box exists in any capture or drop list of ours. The bank and move twins are never sent: s2c 0x30 and the bank's own records carry the answer. s2c 0x34/0x01 is never sent. *(K363, 2026-12-26: not never sent; carried to Phase 9, P9-458.)*
- **By RE8-21:**
  - **Built:** `ClientUpdateAnimal(isfind, entry)`: `false` adds a pet or mount to the client's list, `true` changes the entry it has. It replaces resending the whole list after a registration or a renewal.
  - `Client_GetItemInfoShoutMsg(sender, message, item, kind)` shows an item card. Its kinds are drops (bad, good, perfect) and upgrade or dismantling results. There are two paths (RE8-26 (e)). A player's own link goes over TCP 0x27 and belongs to Phase 4 T35; this card may go with it.
  - **The server's own announcement (G-P4-62)** of a rare drop or upgrade goes over the clan socket as `shout-iteminfo`, with a `notice-message` banner, to every verified clan socket. The banner's sender exists (Phase 2); the payload of `shout-iteminfo` has known keys but was never captured with values (guessed). **Which item counts as rare is not in the client:** Q17. It goes out after the commit, names the character and the item and never a chance, and a failed send changes nothing. If Q17 is no, nothing is sent.
  - `Client_GetItemInfoShoutMsg` itself has no captured moment: never sent until T28 sees one.
  - `ServerPlayerRocoItem(slot, item)`: the accept button of a dialogue; the client stores a set of such items, what the server does with it is not known. What opens that dialogue (type 15) is read first (RE); only if our server never causes it is the call refused, `low`, with nothing taken. Else it gets an answered refusal, so the window does not hang.
- **Built:** `MPC.Client_CraftingProcessSpeedChange(value)` (RE8-25): the client only receives it. It carries the sum of the speed bonuses of the Craft premium, the runes and the clan (Phase 6 T12), at the entry and when the sum changes (moment and unit, percent, guessed). The time itself is the server's. Closes G-P4-111 but for the profession skill's own bonuses, whose source stays open.
- **Only if Phase 4 closes without them:** `PC.ClinetSendWebShop` and `PC.ServerPremiumReloadShop` (G-P4-94): by RE8-25 the first hands `Id`, a text and a `Code` to the open shop page; what the page does with them is not known and our page reads its orders again by itself, so it is never sent. The second is refused, `low`; `SSC.Server_BuyBattlePoints` and `SSC.Client_BuyBattlePointsStatus` (G-P4-150, K208 (2)) are built at the prices of K220 (1): 100 for 100,000, 250 for 400,000, 500 for 1,000,000 gold, only to a character with exactly 0 points (else code 3); one setting, guessed for the PC edition. Gold and points in one `item::txn` with the `PointChange` rider. Another amount gets code 1. *(T1, 2026-12-26: Phase 4 sends `ClinetSendWebShop` (verified by recording) and built both battle-point rows; only the refusal of `ServerPremiumReloadShop` is left here.)*
- **Residues of Phase 4 without rows.** Each is closed by its answer or decided with Q3; until then it stays as it is today:
  - G-P4-83, the pet's own actor: **waits for a live client (RE8-23).** Known: the pet comes by casting its type 18 skill, and the client makes the actor itself; `OnSpawnPetActor` is no net call. Open: which record of ours starts it. Without that nothing is sent on a guess.
  - G-P4-84: the client keeps `Level`, `Type` and `Flag` and reads them nowhere, so 0 stays (guessed); `isfind` as above. Closes.
  - G-P4-85, emote items of kind 223: the client registers them exactly like a mount or pet and the item is used up. Built the same way, in the same transaction and list; the entry's skill is the item's `Effect1` (guessed). The list's table is Phase 4's; a new kind needs no column.
  - G-P4-88, -89 (magic loot): nothing to build here. `CanCheckForLoot` only decides whether the client's own sweep runs and sends `TyLooatMagic` (RE8-26 (c)); the server never relies on it. Phase 4 T31 checks the worn item itself, and Phase 4 T35 took filter, range (below 3,300 cm) and one loot per box from the server's body. The 2,000 cm in RE8-25 and RE8-26 is the client's sweep and does not replace that. The refusal text waits for RE8-1; the answer's records wait for a capture.
  - G-P4-90 (the cape's bonus): Phase 4 T31 keeps the choice (`Display::cape_bonus`: 0 item, 1 skin, 2 king) and the stats do not follow it. What each source gives is not proven: the native reader was not pinned (RE8-26 (c)). So nothing is built on it; the worn cape keeps counting as today, until a live read shows the branch. Phase 6 T13 brings the clan capes' own bonus table.
  - G-P4-91 (the wings flag) is corrected in Phase 4 and no work here; T1 checks that it is struck.
  - G-P4-25: no record tells the client that a timed rune ended; it counts the bonus until the socket is written again. So at the end the server sends the item's ordinary update once (guessed), and the sums agree. A rune on a banked item is written with the next bank save.
  - G-P4-52, premium coupons: **our own data answers it, and the peer corrected the note.** The four items are Elite 810410100 and 810411600 and Royal 810412500 and 810412600, each 720 hours. `Server_ExchangePremiumCoupon` is built if Phase 4 has not done it: the coupon is taken and the premium granted or lengthened in one transaction. `ClientUpdatePremiumInfoNotice` goes out after it (moment guessed). `Server_ReloadPremiumFromDB`: full GM only.
  - G-P4-63 (two scrolls refused; the server number of a chance row comes with G-P4-55 in T24).
  - G-P4-23: persistent item-side data; compared with the tables that exist by then, closed or proposed as its own table.
  - G-P4-174: item 0 of `ServerHideArmor` means "hidden" and "nothing worn". It stays hidden (guessed) until T28 sees the option turned off with nothing worn, then armour put on in front of a new observer.
  - G-P3-55, only if Phase 4 T20 did not strike it: the two unnamed bytes of the client's shop checks. **Waits for a live client:** their readers are known, their writers are not (RE8-26 (d)). Both stay `false`, as today.
- `DropBox_C` relevancy (G-P3-35): **waits for RE8-10 (live client)**; the present values stay. G-P4-170 waits for a capture in T28, else it stays guessed by Q3.
- Special-box or loot code that is built goes through the existing `item::txn` pick-up, with an anti-dupe sim step.
- [ ] Only after RE8-1, tests red: `a_refused_loot_tells_the_player_why`, `an_ftext_round_trips_bit_for_bit`.
- [ ] Tests red: `an_exchange_reports_success_only_after_its_commit`, `each_refused_exchange_has_its_code`, `a_new_pet_is_added_and_a_renewed_one_updated`, `the_craft_speed_is_sent_only_when_it_changes`, `an_emote_item_becomes_a_list_entry_once`, `an_ended_rune_refreshes_its_item_once`, `a_coupon_gives_its_premium_once`, `a_roco_request_takes_nothing`, `an_announcement_names_the_item_and_never_a_chance`, `an_item_that_is_not_listed_is_not_announced`, `a_special_box_call_gives_nothing`, `battle_points_are_sold_at_the_three_prices_only`, `a_character_with_points_buys_none_and_pays_nothing`; one test per residue that is built. Gate. Commit per group.
  - Deviation (P9-253): the timed-rune refresh (`an_ended_rune_refreshes_its_item_once`, G-P4-25) and the craft speed as a sum of premium, runes and clan (`the_craft_speed_is_sent_only_when_it_changes`, the sum of `Client_CraftingProcessSpeedChange`) were dropped, because the client contradicts both proposals (`.superpowers/sdd/ahead/p8-main-report.md` section 9 "Two proposals of the plan were wrong"; Phase 9 row P9-253). *(round 22, Group 6, 2026-12-26)*

### Task 28: The evidence session and the missing goldens
**Files:** `tools/ro-pcap/src/` (converters), `tests/golden/2026-12-04/`; the golden test binaries; `docs/phase-8/evidence-session.md`.
**T28a: offline (no user; can be written now):**
- [ ] G-P3-33: windows for s2c 0x21, 0x25/0x01, c2s 0x22, 0x18/0x00 and 0x18/0x03 of the session of 2026-12-12; byte goldens.
- [ ] G-P3-48: a converter for `BP_NPC_Base_C` property updates and its golden in `ro-game::npc_wire_golden`.
- [ ] G-P8-06: the scan for numeric ids in every fixture, then placeholders by length; a test keeps it so.
  - Written (round 22, Group 6, 2026-12-26; not built): the scan took the ids the prototype decoded from the recordings (walked identity properties of every capture, merchants' owners and title owners included; TCP world actors; replicated states; seeds) and the ids of the login lines of its logs, kept outside the repository, and looked for each in every fixture under `tests/golden/` (decimal words, JSON numbers, 4-byte values at every byte and, for the bit streams, every bit offset; the compressed spawn lists inflated) and in every tracked text file. **No fixture holds one at an identity position:** every hit was a chance match (frame numbers in TOML tables; a session index next to a party flag in an inflated spawn list; a monster's stat in an NPC tape; bit windows of the UDP streams, about as often as random numbers of the same length match in a control). **The code did:** a test text of `ro-pcap` (`src/http.rs`, the login log of `bodies_are_read_sanitized_and_excluded_with_their_reason`: an account id and a character id), one of `ro-codegen` (`tests/legacy_tcp.rs`, `sanitizer_drops_capture_clauses_and_masks_numbers`: three character ids) and a comment of `ro-pcap` (`src/udp.rs`: a merchant owner's id). They became placeholders of the same length (`9`, zeros, a counter; none is a known id); no golden changed, so nothing is regenerated. The test: `ro-pcap::fixture_ids` (category golden): `a_planted_id_is_found_in_texts_numbers_and_payloads`, `decimal_words_skip_joined_and_negative_numbers`, `every_fixture_and_source_file_is_read` (vacuum guards), and in `full` `no_known_identity_number_stands_in_the_fixtures_or_the_code` (red on bd6aba6b6 by a Python run of the same rules: six places; green after). The ids of the prototype's logs are not in the test's sources (the logs are 9.7 GB): the private leak scan should carry them (question P8-ID-2). The removed ids remain in the published history (question P8-ID-1).

**Rule (the user's):** what travels over TCP, HTTP or Socket.IO is answered by reverse engineering, then online research, then HDKO as an idea (guessed). The user records only what travels over UDP: remote calls and replicated properties.

**T28b: the recording, one for Phases 7 and 8, before Phase 7 (K220 (2)).** **Moved to Phase 9 (K373 (4), 2026-12-26, P8-REC-1):** the recording list below leaves Phase 8 and becomes Phase 9 rows, which Phase 9 numbers in its own open list; its boxes no longer block the Phase 8 close. This list is added to Phase 7's; the user gets one short list, ordered by place, and may leave out any step. Network capture only, normal play, the game is not touched. The first step sorts each row by its carrier in the catalog; a row that turns out to be TCP moves to the next list.
- [ ] Shop: a purchase and a sale that are refused (G-P3-56). Boxes: an empty one of a level-4 monster (G-P3-127), one that cannot be looted (gives the bytes of a text, RE8-1), a chest opened. A drop sample is counted over the session's kills if Phase 4 left it open (G-P3-128, -143). *(moved to Phase 9 (K373 (4)))*
- [ ] Fighting: a monster put to sleep and one without players near (G-P3-45, -133), a resurrection offer (G-P3-134), a placed skill (G-P3-135), a kill's loyalty call (G-P3-106), experience with an active premium, an entry with a dead character (G-P3-95). *(moved to Phase 9 (K373 (4)))*
- [ ] Items: two enhancements of one costume (G-P4-170), the enchant preview (free), a rented item (`RemainingRentalTime`, G-P4-07), a bank and a bag move, a trade between two characters, a skill point spent and a reset. *(moved to Phase 9 (K373 (4)))*
- [ ] With a second client in sight: who gets `mana` and `MaxMana` (G-P2-18), armour hiding with nothing worn (G-P4-174), a changed name, job or gender (G-P4-154, its UDP half). *(moved to Phase 9 (K373 (4)))*
- [ ] The upgrade session of K188 (3), at most 45 attempts: Phase 4 left it open and the user records it (K304 (5); P4-C34, with the anvil's wire form of K297). *(moved to Phase 9 (K373 (4)))*
- [ ] **What is committed from it:** names, ids, addresses, session keys and chat become placeholders of the same length before anything enters the repository; the raw file never does. The scan of G-P8-06 is extended to the new fixtures and run before the first commit. *(moved to Phase 9 (K373 (4)))*

**To the RE peer, not recorded (TCP, HTTP, Socket.IO):**
- [ ] HTTP bodies of the login routes (G-P2-26, G-P3-142, G-K36-11): the fields from the client's own builders and readers, and what our live client sends to our own server. The frozen fixture is replaced by made-up bodies built from that; no account name, token, address or `secret` stands in one. Per route the document names the fields that are placeholders.
- [ ] Damage and buff order (G-P3-77, -111), the two thresholds of a town return (G-P3-90), the ranged montage (G-P3-145), the equip slots if still open (G-P3-66), the monster's regeneration interval (G-P3-131).
- [ ] A hit while mounted (G-P4-86), the ROW Assistant's records and texts (G-P4-130, -131), the reason of a Puppet's use (G-P4-132), the cape-slot push after an arrival (G-P2-29), the arrival rotation in Death Valley (G-P2-32), the TCP half of G-P4-154.
- [ ] The stun, cooldown and trigger records (T26b), the values of `shout-iteminfo` (T27), the ticket rows (T21, only with Q16 = yes), what the client does on the login's server error (T3).
- [ ] The units still guessed in `docs/data/tables/item.md` and the gold cap (G-P4-08, G-P4-10): client data and online sources.
- What the client cannot show (a rule or a number only the server has) stays guessed, with its source, and is decided with Q3.

**T28c: a live client on our own server (the peer; no official session):**
- [ ] RE8-9 (T15, T18), RE8-10 and RE8-23 (T27), RE8-24 (T26c), and what RE8-26 left: the GM panel's reward list (T21), the branch on the cape's bonus source and the two shop bytes of G-P3-55 (T27). One sitting; each answer unblocks its step at once, and none of them holds up the rest of wave 2.
- [ ] Type an emote and a whisper and read our wire log (T23). Count the sockets of one client (T4).
- [ ] G-P3-19: read the Enum pointer of `InitNpcClinet.BoxDropType` (expected null).
- [ ] Each result closes its row with a test or a register change. A step nobody can do goes into Q3's list.
- Rows that Phases 5 to 7 have closed are struck by T1. Gate `golden,all`. Commit per converter.

### Task 29: More zones, the world map, data residues (G-P8-19, -20, G-P4-54, -78, -81)
**Files:** `content` rows by migration (data only), `docs/phase-8/zones.md`; `ro-content` tests.
- [x] List every `content.zone_definition` with its level, zone number, start points, navmesh, height grid and spawns, and whether Phase 5 (all quests, K214 (2)) or Phase 7 opened it. **All zones are open (K219 (2)).** A number, a start point or a monster value that is not proven is guessed, marked in the register and shown to the user in one table. A zone stays closed only by a user decision that names it; the jail follows Q15. *(2026-12-25, branch `phase-8/zones-t29`, written, not built: `docs/phase-8/zones.md`)*
- [x] Test red: `every_zone_is_open_or_closed_by_a_named_decision`, `every_open_zone_has_a_start_point_on_its_navmesh`, `every_gate_leads_to_an_open_zone_or_is_refused`. *(2026-12-25, branch `phase-8/zones-t29`, written, not built: `docs/phase-8/zones.md`)*
- [x] World map tiles (G-P8-20): closed by RE8-17. `tilesX` and `tilesY` count the map's picture tiles, `NorthRotation` turns the map in degrees; the client reads all of it from its own files and the server sends nothing. The three meanings go into the table document; no code. *(2026-12-25, branch `phase-8/zones-t29`, written, not built: `docs/phase-8/zones.md`)*
- [ ] G-P4-81: closed as "no data uses it", with a boot warning when a later build does. G-P4-78: the server keeps the client's data; the shop text is corrected in our own shop page. G-P4-54: the premium cafe stays inactive (Q12). Gate. Commit. *(2026-12-25: written on `phase-8/zones-t29`; the gate is the controller's batch)*

### Task 35: Character information, `/playerinfo <name>` (new in client 17.0.0)
**Source:** `docs/research/web/2026-12-17-patch-17.0.0.md` rows 8 and section 2a (P80); the class export of the new client. **Needs:** the catalog layer and the snapshot of 2026-12-17 (Phase 4 T41), RE8-27 (the wire), Q22 and Q23, the approval of the column below.
**What it is:** a read-only look at the equipment of another player on the same map. It costs one scroll; a player can refuse it with Settings > Gameplay > "Hide My Equipment Information".
**Known from the client (17.0.0), names and types only:**
- `SocialSystemComponent_C.Command_PlayerInfo(Message: string)` reads the name from the chat line. It is a local function and no net call; no net function of the exported Blueprints carries the request. So the request is native: a remote call of a native class or a TCP record. **Its carrier and fields are not known (R-PROTO-1: nothing is coded before RE8-27).**
- Answer: `OnGetPlayerEquipmentInformation(TargetPlayerName: string, Information: PlayerEquipmentInfoData)`, a struct of 232 bytes in memory. Refusal: `OnGetPlayerEquipmentInformationError(Reason: EPlayerEquipmentInfoReason)`, one byte. Both are events of `PlayerControllerNative`, raised by native code. The members of the struct and the values of the enum are not in the export.
- The window shows: worn items with upgrade level (tabs Equipments, Cosmetics, Tools, Life Skills), gear score, name, level and awake level, class, attack and defence, maximum HP and MP, battle points and monthly points, the five stats (base and bonus), six resistances, six weapon defences, the points of the four skill trees, the buffs, and a grid of 32 slots whose content is open.

**Files:** `catalog/` (request, answer, refusal, enum, struct), generated code; `crates/ro-game/src/player/equipment_info.rs` (new: the player writes its own record, R-PROTO-6), `crates/ro-game/src/instance/equipment_info.rs` (new: the request); the switch beside the other display options; tests `ro-game::equipment_info` (new binary).
**Database (additive, asked apart):** one boolean on the character's stored options, `hides_equipment_info`, default false. Loaded with the character, saved with its next save; no write per change.
**Rules, in this order; the first that fails refuses and takes nothing:**
1. The asking player is alive, not stunned, not busy and not leaving, and its last request is at least one second old (guessed). A name is checked for length and characters first.
2. The target is a player in the same instance (same map; that another channel does not count is the user's choice, K373 (3), Q23; still guessed: the official reach is not known), found by name without regard to capitals as the whisper does. A player in stealth and a GM in GM mode are answered like a name that does not exist, so that the command finds nobody.
3. The target does not hide its information. A GM's own look is the GM panel's (T21) and is no exception here; if one is wanted, the server checks the account's authority at every call (K240 (5)).
4. The scroll is in the bag: its item id comes from the new snapshot, never a literal.
5. One scroll is spent like a potion's, as a write-behind Consume (K374 (1)): memory first, the window at once, the database behind. The answer is built and sent when the queue takes the transaction, from the target as it is then, not after the commit. A refusal at the start shows nothing and takes nothing. A later database refusal disconnects the player, as for every write-behind change (built in round 22, Group 5).
- The answer holds exactly the fields of the struct. Account, address, position, gold and bank are never in it. The bag grid stays empty until RE8-27 shows whose bag it is.
- Nothing tells the target (guessed). Each look is logged at `debug` with both character ids.
- [ ] Catalog from RE8-27, then `ro-codegen`; golden from the first capture, round trip and malformed input per record.
- [ ] Tests red: `a_look_takes_one_scroll_and_shows_the_worn_items`, `without_a_scroll_nothing_is_shown`, `a_player_on_another_map_is_not_found`, `a_hidden_player_is_refused_and_no_scroll_is_taken`, `a_stealthed_player_is_answered_like_an_unknown_name`, `a_refused_transaction_shows_nothing`, `two_requests_in_one_tick_take_one_scroll`, `the_answer_never_holds_account_gold_or_position`, `the_switch_survives_a_new_login`.
  - Written, unbuilt (round 22, Group 5, 341a095f0): `a_player_on_another_map_is_not_found` (Q23 (a) guessed, P8-PINFO-1), `a_refused_transaction_shows_nothing`, `a_stealthed_player_is_answered_like_an_unknown_name` (formerly `whoever_is_out_of_sight_…`), `the_answer_never_holds_account_gold_or_position`, `the_switch_survives_a_new_login` in `ro-game` `bank`; `ro-db` `repo_memory` `memory_equipment_setting_survives_a_new_login`; the other four existed.
- [ ] In the game (two clients): look at the other character, then hide its information and look again. Gate `affected`. Commit.

---

### Task 36: The code quality rows of the gap lists (carried from Phase 4, P4-C21)

No plan named them until the Phase 4 closing scan. All stand in `docs/phase-1/gap-list.md`, most in section 10, owner "controller", phase "next".

- [x] Go through G-Q-28, 29, 31, 33 to 47, 49 to 52, 54 to 61, 64 to 70 and 72 to 76 *(2026-12-24: done but G-Q-67, G-Q-75 and G-Q-70 M-6, which touch `effect.rs` or the tick and wait for the refactor round; G-Q-59 struck by K118. 2026-12-26, after the Phase 7 join: G-Q-67 and G-Q-70 M-6 struck, G-Q-75 and G-P8-30 written, unbuilt)*: each is fixed with a test where behaviour changes, or struck with one sentence why it no longer applies. A row about a file that has since been split or replaced is read again first.
- [x] G-Q-57 first: a guard that a secret-bearing type is never logged by another way than `Debug`. *(2026-12-24: `ro-server/tests/replay_guard.rs`.)*
- [ ] The refactors of Phase 4 Task 3 if they did not land there (one table of mechanic keys, `Effect::Magic` flattened, the tick's apply per system). They touch `effect.rs` and the tick, so they run only when no written-ahead branch is open; equal test counts before and after.
- [ ] Gate `all`. Commit per group.

## Carried by the Phase 4 closing scan (2026-12-23, K215)

Task 1 works through this list; where each line comes from: [`docs/phase-4/closing-scan.md`](../../phase-4/closing-scan.md).

| Id | What is carried | Task here |
|---|---|---|
| P4-C21 | The code quality rows G-Q | T36, above |
| P4-C22 | **Phase 3's acceptance was never run:** `docs/phase-3/acceptance-report.md` is a placeholder. Open with it: E2E-B and E2E-C (`docs/phase-3/e2e-b.md`, `e2e-c.md`), the parity samples P-DMG, P-HIT, P-EXP, P-REG, P-DROP, P-GOLD (`docs/phase-3/parity.md`), which the recordings of 2026-12-22 answer in part | T28 (samples), T32 (the two lists), T33 (the scripts of every phase run once on the final code) |
| P4-C23 | Placed actors (G-P3-135): 18 Mage and Priest rows, 4 of Warrior and Rogue, 12 inner skills and 7 item payloads wait for one capture of any placed skill. Since then (K290): 18 placed skills are built (SK-1 8c6b09d2c; the shapes of their blueprints, SK-1b 7f4067b70); 11 stay refused while no row holds their numbers; a trail's point every radius walked and at most 64 points stay `guessed` | T28, then T26c |
| P4-C24 | Rows of the skill matrix still open after Phase 4: ~~blind (what a blinded player cannot do)~~ built by K281 and K282 (fa59caa1f); Pyrestorm's weapon effect (play audit 2026-12-24); `animation_break_success_rate`, the critical damage of `Rampage`, `BuffType` 233 and 236, the triangle areas, the constant 100 in a player's magic damage (dropped for monsters after the Snowman recording) | T26c |
| P4-C25 | G-P4-195 (a stunned player may trade), and the row of `ServerPremiumReloadShop`, the only Phase 4 record without code: refused, `low` (T27 says so) | T27 |
| P4-C26 | G-P4-190 (whether a rider may strike and cast), G-P4-196 (which death ends a buff with s2c 0x11) and G-P4-197 (`TownForce`) | T28 |
| P4-C27 | Six "Otto" pet items (508149410 to 508149460) name no NPC; `ItemRepair` refuses items whose `SellPrice` is 2 (4 rows of kind 225, the column is not loaded); `Exalted Ruby Axe (+1)` stands in another table than its base; the live `EShoutItemInfoType` has 10 values, the catalog 7; the official server replicates the highlighted target (`SlectTargetIdle`), ours does not; a stealthed monster is not told to clients | T27 |
| P4-C28 | Not in the randomised anti-dupe run: coupons, the changes of nation, race and job, the registration of a mount, pet or emote *(round 22, Group 1, written, unbuilt: `anti_dupe::services::identities_coupons_and_registrations_never_duplicate_under_faults`; the row is struck once it is green)* | T11 |
| P4-C29 | The UDP limit of 300 packets a second may close a client that draws more than 300 frames a second: try an uncapped client before the release. The rates of bag and trade offers were never measured | T4, T32 |
| ~~P4-C30~~ | ~~Nine of the 11 chests that hold packs of uses have more than 31 candidates; with the 50 % placeholder each asks for a free slot, so they cannot be opened (G-P3-143)~~ **Closed** by K294 (batch 4-E, 3538e4b44): every chest gives exactly one reward; the independent 50 % placeholders on chest lots are dropped. The chances stay `guessed` (P9-262) | ~~T28 (chances), T27~~ |
| P4-C31 | A second recording of the official server: run the pipeline, then the generator of `data/official-values`; compare every new boss with the rule of K244 (3) | T28 |
| P4-C34 | **Upgrade parity** (Phase 4 Tasks 11 and 20; `docs/phase-4/upgrade-parity.md`): the official upgrade session at Dorion's anvil, which the user records (K304 (5), no longer "only if"); the same session checks the anvil's wire form of K297 (the cell path in `ShowAnvilFx` and the upgrade request, `guessed`) | T28b |
| P4-C35 | Every GM command of the client's `DT_ChatCommands` with type Server, each checking the GM authority at every call (K291); /Mute, /DisableAttack and /Banned take a player name and last until their Un… command (K293 (1)); written on `phase-8/gm-chat-commands` | T21, T19 |
| P4-C39 | The test-only Paladin coefficient copies differ from the `COEFFICIENT` table (no effect on the server; noted at the K268 fit) | T36: **done 2026-12-24**, the copies in `recalc.rs`, `support/profiles.rs` and `gear/main.rs` equal the client's class-112 row (`dump_ram_COEFFICIENT.jsonl`, 2026-12-04 and 2026-12-17) |

## Carried by the Phase 6 closing scan (2026-12-25, K215)

Phase 6 audit D-5 (P9-444 on `phase-4-item`) found that no plan had taken in the Phase 8 lines of [`docs/phase-6/closing-scan.md`](../../phase-6/closing-scan.md) section 8. Task 1 works through this list with the Phase 4 one above. The other P6-C lines belong to Phase 7 T1 or to Phase 9 (P6-C5 is P9-402).

| Id | What is carried | Task here | State |
|---|---|---|---|
| P6-C1 | The `none` rows never sent on purpose: the seven RPCs and the TCP party chat that the chat and clan sockets carry (K308 (4)) and the NPC's clan cape (K207) get the `never_sent` key, so that they count as implemented. `closed_phase` reaches 6 only when the other Phase 6 `none` rows (closing scan section 2) are settled too | T2 | keys set on `phase-8/p6c-lines`; the generate step and `the_phase_6_messages_the_sockets_carry_are_never_sent` run in the batch |
| P6-C6 | Phase 6 Task 20: `e2e_social.rs` (three clients through login, zone and sockets), the load test of 200 listings and 300 players, the live list for the user | T30 and T31 (load), T32 (the three clients and the live list) | open |
| P6-C7 | G-P6-07: the clan `handshake_login` `character` object as a generated struct, used where `ro-social` builds the handshake | T33 (catalog) | built on `phase-8/p6c-lines`: the socket catalog's key type `object` with its `fields`, the struct `HandshakeLoginCharacter`; needs the codegen run (`generate` and `schema`) |
| P6-C10 | G-P6-01: the client's Socket.IO stack (RE ba846fefe: socket.io-client-cpp on websocketpp 0.8.1, EIO=4); nothing to build, the gap row's mark only | T33 | mark set on `phase-8/p6c-lines` |
| P6-C11 | G-P6-06: whether the login's `PazarBackupDb` is filled from the market tables | T24 (login), checked in T33 | open: no catalogued record writes `PlayerControllerNative.PazarBackupDb` (+0xC50; the 0x31 sync writes `BagsListDb` +0xC40, the inventory and the bank), so the fields map to no market table yet; an RE question first (questions.md P6-C11) |
| P6-C13 | Closing marks and stale texts: G-P6-03 (and `clan.md` line 92), G-P6-05, G-P6-10, the clan half of G-P4-152, the Phase 6 part of G-P4-172, the echo of G-P2-30, the build of G-P3-103, the market part of G-P4-51; the texts of P9-141, P9-028, P9-159 and P9-152 | T33 | marks set on `phase-8/p6c-lines` |
| P9-411 | Phase 6 audit A-7, owner Phase 8: files over the ~500-line guide and the plan's splits not done (`ro-server/src/wiring.rs` into `wiring/{mod,world,chat,clan,market}.rs`, the audiences and the TCP side out of `ro-social/src/chat/mod.rs`, meter and depot out of `ro-game/src/instance/party.rs`), or a recorded decision that they are dropped | T36 | `instance/party.rs` split on `phase-8/p6c-lines` (meter, depot and target to `instance/party/`, 740 to 587 lines, no change of behaviour); `wiring.rs` (1,753 lines) and `chat/mod.rs` (1,362) open |

## Carried to Phase 9 (K363, 2026-12-26)

The plan's tasks called these server records "never sent", but no decision names them, so the matrix kept them `none` (P8-MGATE-1). The user's answer K363: they are not `never_sent`; the official server sends them. They leave this phase's gate, go to Phase 9 as rows, and are researched (RE first) and built as far as their wire and meaning allow; the macro captcha, `AntiCheatMessageToClient` and `ClientSpyMod` first. Each record's evidence and what is needed to build it: `.superpowers/sdd/notes/p8-mgate1-rows.md` (local).

**Moved in the catalog (K366 (5), 2026-12-26):** the matrix accepts phases 1 to 9 now (`MATRIX_PHASES` in `tools/ro-codegen/src/model/meta.rs`), so the blocker is gone. The 39 records are `phase = 9` and keep `impl = "none"`, without `never_sent`; each `source` ends with "Owning phase 9 (K363, K366: not never_sent; to be researched and built)". They leave this phase's gate: `closed_phase = 8` and T33's `every_record_is_implemented_or_refused_by_a_decision` (over phases 1 to 8) do not count them. The test `the_k363_records_are_phase_nine_rows_and_not_never_sent` (`ro-codegen::implementation_matrix`) holds the list; the row-triage documents of Phases 2 to 4 keep their phase 8 lines, and their tests read a phase 8 line of a record with that note as phase 9.

**K368 (4), 2026-12-26:** two of the 39 are closed, so 37 stay carried. `CharacterHelperComponent_C.StartHelperClinet` is `never_sent` (decision K368, `impl = "implemented"`, back in phase 8): the official recording of 2026-12-22 holds a running assistant (s2c 0x83 50 times, `ChangePlayerHelper` 56 times) and no `StartHelperClinet`; `ro-game` `item_services` `a_running_assistant_gets_no_start_call_on_its_component` and the `ro-protocol` source scan prove it. `MPC.multiCastRunMontage` is "not in this build" (removed from the client in build 2026-12-17): the build layers give it no index and `catalog/verified-on.toml` marks it `removed` on 17.0.0, so the matrix shows `not in 17.0.0`. The matrix closes a row only when it is implemented and tested, and being gone from the served build closes nothing, so it stays a phase 9 row (`impl = "none"`) whose `source` ends with "Owning phase 9 (K368: removed from the client in build 2026-12-17; not in this build)" instead of the K366 note. `the_two_k368_records_are_no_k363_rows` (`ro-codegen::implementation_matrix`) holds both.

| Task | Records (39; 37 carried after K368) | Phase 9 row |
|---|---|---|
| T20 | `PC.ClientReceiveMacroReporting`, `MPC.ClientRandomMacroCaptcha` | P9-450 |
| T20 | `PC.AntiCheatMessageToClient` | P9-451 |
| T21 | `MPC.ClientSpyMod` | P9-452 |
| T21 | `MMOOnlineBeaconClientServer.ClientGetUserInfo`, `MMOOnlineBeaconClientServer.ClientGetUserInfoFailed`, `MPC.ClientZblock`, `MPC.ClientGetTargetPlayer` | P9-453 |
| T24 | `PC.ClinetTravelZone`, `PC.ClinetOpenServerState`, `PC.ClinetOpenServerRemovePlayer`, `tcp:0x17:client_mode_flag_toggle`, `tcp:0x36:game_loading_screen`, `tcp:0x79:login_push_tunnel_resume` | P9-454 |
| T26 | `MPC.SendMyInfo`, `MPC.SendSkillPoint`; ~~`CharacterHelperComponent_C.StartHelperClinet`~~ (closed by K368: `never_sent`, phase 8) | P9-455 |
| T26 | `tcp:0x84:actor_hp_update`, `tcp:0x84:actor_hp_update_alt`, `tcp:0x84:actor_mp_update`, `tcp:0x84:actor_mp_update_alt`, `tcp:0x84:actor_res_hp_type_update`, `tcp:0x84:actor_invisibility_update`, `tcp:0x84:actor_player_helper_flag_update`, `tcp:0x07:hp_set`, `tcp:0x07:mp_set`, `tcp:0x13:char_state_full_init`, `tcp:0x15:name_message_hp_1`, `tcp:0x15:name_message_mp` | P9-456 |
| T26 | `MPC.Client_SetAreaMaxHPBonusResult`, `MPC.ClinetDeatNotice`, `MPC.Multi_PlayMontage`, `MPC.Multi_PlaySound` (the rows `docs/phase-8/pending-combat.md` sends to Q3 as never sent); ~~`MPC.multiCastRunMontage`~~ (closed by K368: not in this build; stays on phase 9 with its K368 note) | P9-457 |
| T27 | `MPC.BankaToBankaMoveClinet`, `MPC.ClientBankaToInventory`, `MPC.UpdateInventoryBanka`, `MPC.MoveInventoryStackClinet`, `tcp:0x34:item_durability_update_actor` | P9-458 |

Not in this list: the seven rows of T26b and T26e that wait for a capture of T28b (`docs/phase-8/pending-combat.md` rows 3, 5, 6, 23 to 26) stay here; without evidence they follow K363 too and are not marked `never_sent`.

**K371, 2026-12-26:** five phase 8 GM records move to phase 9 as well. They are `phase = 9`, keep their `impl`, carry no `never_sent`, and each `source` ends with "Owning phase 9 (K371: <reason>; Phase 9 rows P9-462..465)." after the legacy cut point, so `hand-edits.txt` needs no entry. P8-GMT-3: the type 6 skill table editor is not offered until Phase 9 resolves the table's column units. P8-GMT-4: the class-to-class damage override is not offered; Phase 9 finds the official rule by RE. P8-GMT-5: `/ReLoadMagic` is not `never_sent` (the user knows it from official play): Phase 9 builds it, a reload of the skill tables from the content database (prepared off the tick, swapped in at the apply phase), followed by `ReloadMagicClinet` to the clients; until then Task 21's not-offered answer stays, so `Server_SocialCommand_ReloadMagic` keeps `impl = "implemented"`. Test `the_k371_records_are_phase_nine_rows_and_not_never_sent` (`tools/ro-codegen/tests/implementation_matrix/carried.rs`) pins them. K370 (2) also carries the rest of Task 20's end-to-end tests (P6-C6-b) to Phase 9, written once the UDP test harness exists. Phase 9 numbers these rows P9-462..465.

| Decision | Records (5) | `impl` kept | Phase 9 row |
|---|---|---|---|
| K371 (2), P8-GMT-3 | `SSC.Server_UpdateSkillType6`, `SSC.Client_UpdateSkillType6` | `none` | P9-462..465 |
| K371 (3), P8-GMT-4 | `SSC.Server_ChangeDamageOverrideByClassToClass` (RE row) | `none` | P9-462..465 |
| K371 (4), P8-GMT-5 | `SSC.ReloadMagicClinet` | `none` | P9-462..465 |
| K371 (4), P8-GMT-5 | `SSC.Server_SocialCommand_ReloadMagic` | `implemented` (not offered until Phase 9) | P9-462..465 |

`SSC` is `SocialSystemComponent_C`.

## Wave 3 — proof

### Task 31: Load, soak, optimisation (G-P8-18; L1 to L13)
**Moved to Phase 10 (K369, 2026-12-26):** the whole task waits for the rented machine and no longer blocks the Phase 8 close (replaces K366 (3)). Work already written for it stays in the tree, unticked.
T31 only measures and decides. Each optimisation it asks for becomes a task of its own (T31a, T31b, …) with one change, its measurement before and after, and its own review; then the affected run is repeated.
- [ ] The run protocol is written before the first run: the load client's own machine and its CPU, the size of the characters, the database with its production settings (WAL archiving on, the same disk), the allocator (jemalloc, compared once with mimalloc, spec §6.4), machine, kernel, build, content, zones and channels, behaviour mix, ramp, measured window, the limits above. The user sees it (R-TEST-5).
- [ ] `ro-bench` again on the final code, all scenarios with ten instances of 500 in one process, plus one per system the phases added: Lua quest calls in the tick, an event room at its cap of 500 in sight of each other, the market under load.
- [ ] Over the network (T30): 500, 1,000, 3,000, 5,000 connections, 30 minutes each; the login burst and the return after a restart (L11); a shutdown at 5,000 (L8); a kill at 3,000; then the 24 h soak with coming and going (L12). Latency stands in the report twice: as the server measures it and as the client sees it.
- [ ] Floods beside 500 honest players, L1 holding for them: one address, many addresses, and **one logged-in client flooding its own link** (T4).
- [ ] If no second machine is there, the report says plainly that 5,000 network connections were **not** proven; the spec's criterion (§1) is then open, not passed.
- [ ] T11 again, now over every place that holds gold or items: bags, bank, clan balances, market listings and boxes, party and duel stakes, pending rewards. After the kill, the sum over all of them, waiting saves of an outage included, equals the snapshot plus the economy log, and no serial exists twice. Test `gold_and_items_in_every_store_add_up_after_a_kill` (vacuum guard: each store holds something at the kill).
  - Written, unbuilt in part (round 22, Group 1, d174db7da): `gold_and_items_in_every_store_add_up_after_a_kill` (`anti_dupe/crash.rs`) over bags, inventories, banks and their gold, and market listings and boxes, killed before and after the commits; clan balances, party and duel stakes and pending rewards wait until the sim holds them (G-P8-73).
- [ ] A missed limit: profile, then its own task as above. In this order if needed: visibility and replication cost, saves, a second runtime for the network (spec §10), the seats per channel. A lower tick rate or fewer seats is the user's decision.
- [ ] Set the measured values: pool, queue, `social.max_connections` (per listener), seats, buffers; the zone endpoints' `max_connections` by a change of their rows, not in the file. Strike their rows in the guessed registers.
- [ ] `docs/phase-8/performance.md`: every run, the failed ones included.

### Task 32: The real client
- [ ] The test list below with the user, plus the deferred tests T1 brought in.
- [ ] G-P8-23: the network drop and the server restart with two clients. G-P2-14 closes with it.
- [ ] One hour of play with the violation policy on: 0 kicks and 0 `medium` or `high` violations from honest play. Every one that appears is a defect of the rule.

### Task 33: Closing scan, final review, acceptance (K215)
- [ ] Final review of the whole branch by area reviewers, one of them for security only. That one covers **every surface a stranger or a player can reach, of all phases**: login API, web shop, panel, zone TCP and UDP, chat, clan, `clan_http`, `subevent`, `game_events` (without TLS), the Lua host's limits, the market, the GM paths; one fix wave, one scoped re-review.
- [ ] Update the graph and the matrix. Set `closed_phase = 8`.
- [ ] The closing scan over **all** phases: matrix rows, **skill matrix rows (K224)**, gap rows of every list (`phase-0` to `phase-8`), guessed registers, deferred tests, `TODO` texts in the code. This is the last phase, so nothing can be carried. Each finding is implemented and tested, or it has a user decision that names it.
- [ ] Test `every_record_is_implemented_or_refused_by_a_decision` over phases 1 to 8 of the matrix (phase 9 holds the K363 records, K366 (5)): 0 `none`, 0 `stub`, every row with a test, every refused row with a decision that exists in the log. The same test over the skill matrix: 0 `none`, 0 `stub`, or a user decision by name.
- [ ] Ask the user whether development has ended (K174). With a yes, set `test_shop_open` to false in `config/production.toml` and check it on the production build: the test shop's list is refused in every instance. With a no, it stays open and the gate report says so.
- [ ] `scripts/phase8-acceptance.sh` on Linux and `.ps1` on Windows; the privacy scan and `tools/guide-rows/check.py` before the push, extended to what this phase adds: `ops/` (addresses in firewall and scrape files), dashboards, `docs/phase-8/performance.md`, the new fixtures, the load client's name; the gate report; then stop for the user's approval.
- **K379, 2026-12-26:** Phase 8 closes without waiting for these boxes. The Phase 8 closing scan ([`docs/phase-8/closing-scan.md`](../../phase-8/closing-scan.md)) and the gate report ([`docs/phase-8/acceptance-report.md`](../../phase-8/acceptance-report.md)) are written. None of the boxes above is ticked, because none is done as written. Their rest is the Phase 9 row P9-517: the final review, `closed_phase = 8`, the scan over all phases, the matrix test, the K174 question and the acceptance scripts. Every other remaining row is entered as P9-503 to P9-532.

---

## In-game tests for the user

Only places the client reaches today; T1 adds those of Phases 5 to 7.
1. Log in five times with a wrong password, then with the right one. The sixth try has to wait; another account on another machine gets in at once.
2. Open the account panel, look at the balances and the orders, change the protection password. Without leaving the game, unlock a protected item with the new one; the old one fails.
3. Walk an hour in Dorion, Lunaskar and Protean: stairs, bridges, jumps, the mount, a town return. You are never pulled back.
4. Lure a monster around a house wall. It walks around and does not go through.
5. As a GM: open a player's info, change an authority (the player is thrown out and comes back with it), close the test shop while someone stands in it.
6. As a GM: change one skill's damage in the panel. A second client sees the new value; after a server restart it is still there. Change an item's defence: you are told that players keep seeing the old text.
7. As a GM: start a captcha for the second character. It must be solved before the next upgrade. Leave a second one unsolved: the character is logged out after two minutes and has lost nothing.
8. Ban the second character's account for five minutes. The login is refused, then works again.
9. Pull the network cable of one client: the other sees the character vanish after the timeout, and nothing is lost at the next login.
10. Stop and start the server with two clients in game: chat comes back, and items, gold and position are right.
11. Refuse a gift in the shop: the giver's Cash is back.
12. Play while the load client holds 500 characters in your channel: walking and fighting feel normal.

---

## RE questions for the peer

Answered on 2026-12-22 by static reading (`docs/phase-4/RE-live-queue-status.md`, `docs/phase-8/`). The answers are worked into the tasks; this table shows what is left.

| # | Subject | State | What is missing, and what it blocks |
|---|---|---|---|
| RE8-1 | The sent form of an `FText` (G-X-01) | part | the exact bytes; blocks `LootError` (T27) and the two texts before a kick (T24) |
| RE8-2 | Captcha | answered | the unit of `TerminationInterval` (the client ignores it); blocks nothing |
| RE8-3 | The 0x82 report | answered | the value written by the protected part; not used, blocks nothing |
| RE8-4 | The `/pre-login` secret | answered | nothing; the fixed text comes from the secret setting (T20) |
| RE8-5 | `AntiCheatMessageToServer` | answered | how often it comes; blocks nothing |
| RE8-6 | GM panel parameters | answered but one | the reward types: `Server_GmGiveRewardEx` (T21), see RE8-26 |
| RE8-7 | GM replies and command names | answered | the reply records of two calls; answered by a system message (T21) |
| RE8-8 | Editor pages | answered | nothing |
| RE8-9 | SmoothSync angular velocity; jump height, gravity, fall limits | **live client** | G-P2-19 (T15), the height rule (T18) |
| RE8-10 | `Default__DropBox_C`: distance, rate, priority | **live client** | G-P3-35 (T27) |
| RE8-11 | Level, info and skill point records | answered | when two of them are sent; they are never sent (T26a) |
| RE8-12 | Stun, cooldown and trigger records | part | type byte values, unit and moments, by capture; six rows never sent (T26b) |
| RE8-13 | Effects of buff and direct types | part | corrected by the peer: its field map is the runes'; the buffs' own effects are server code, so amounts come from our data (T26c) |
| RE8-14 | Codes of `Client_ExchangeItemRunResult` | answered | nothing (T27) |
| RE8-15 | `Server_SetNFTBonus` | **not asked** | depends on Q4 (T17) |
| RE8-16 | Travel, waiting list, tunnel | answered | `ServerOpenSystemRemovePlayer` is not in the answer; refused (T24) |
| RE8-17 | World map tiles | answered | nothing (T29) |
| RE8-18 | Jail and punishments | answered | who is jailed is the server's rule: Q15 (T19) |
| RE8-19 | Struct members (G-X-08) | answered | nothing (T21, T22) |
| RE8-20 | Bag slots, rune rates | part | `RobBagExpansionSlots` gives slots (RE8-26), built in T21; no answer record of the rune rates, refused (T22b) |
| RE8-21 | Roco item, pet update, item card | answered | what the server does with a Roco item; refused (T27) |
| RE8-22 | Actor flag, assistant, recast | answered | the moments, by capture (T26d) |
| RE8-23 | The pet's actor | **live client** | the record that starts it: G-P4-83 (T27) |
| RE8-24 | Combat inputs held at neutral: the writers of the pawn's `+0x14D4`, `+0x14D8`, `+0x14E4` (G-P3-75); `ExecuteSkill` with the caster as target (G-P3-130); where a skill's `MagicSendType` is kept (G-P3-146); the switch of the set's mount speed bonus (G-P4-19); whether the speed debuff rates scale the sent speed (G-P4-20); what the walk and run toggle sends (G-P2-12 (a)); the flag test of the reset item (G-P3-104, if open) | **live client** | those gap rows (T26c) |
| RE8-25 | Item and shop residues | answered but three | the reader of G-P4-90, and G-P3-55, see RE8-26 (T27) |
| RE8-26 | The rest of the above | part | **live client:** the GM reward types (a), `Server_GmGiveRewardEx` (T21); the reader of the cape's bonus (c), G-P4-90 (T27); the writers of the two shop bytes (d), G-P3-55 (T27). Answered: (b) bag slots, (c) the loot gate, (e) the two announcement paths |
| RE8-27 | `/playerinfo` of client 17.0.0 (T35) | **open** | the native body behind `Command_PlayerInfo`: carrier and fields of the request; the members and the sent form of `PlayerEquipmentInfoData`; the values of `EPlayerEquipmentInfoReason`; how "Hide My Equipment Information" reaches the server; whether the grid of 32 slots is the target's bag; the scroll's item id. Blocks all of T35 |

---

## Questions for the user

| # | Question | Options | Recommendation |
|---|---|---|---|
| Q3 | Records that no capture and no RE read has ever shown in use: refuse them for good, in one batch? You get the list first, and a later proof takes a row back. | (a) in one batch with the list; (b) group by group; (c) keep them open | **(a)** |
| Q4 | NFT (mint a character, wallet, set bonus): what do we offer? | (a) nothing: the mint answers "wallet not registered", the rest is refused; (b) only the set bonus, without a chain; (c) real minting | **(a)** |
| Q5 | How hard may the server act by itself? | (a) log, correct and kick by rules, bans only by a GM, captcha only started by a GM; (b) also automatic captchas (a passed one proves little: the client checks its own answer); (c) also automatic bans; (d) log only | **(a)**, then (b) after an hour without false alarms |
| Q6 | May we store a player's hardware id for machine bans? | (a) only as a keyed hash, deleted after 12 months without a login; (b) not at all, bans by account only; (c) in clear text | **(a)** |
| Q8 | Central logs and metrics (K32): which system? | (a) Prometheus, Grafana and Loki on a machine of ours, not the game's: there they would take its memory and end with it; (b) a paid service; (c) stay with files and `/metrics` | **(a)**: nothing leaves our machines |
| Q9 | Backups: how much may be lost, how long are they kept, and where? And how long do we keep the economy log? | (a) at most 5 minutes, 30 days, a copy at a second place; economy log for ever; (b) one per night, 7 days, same machine; log 1 year | **(a)** |
| Q10 | Changing the protection password in the panel: what must the player prove? | (a) account password and old protection password; forgotten: account password and a wait of 72 hours; (b) account password only; (c) only a GM resets it | old password known: **(a)**. Forgotten: **(c)**, a GM resets it, as for the item recovery (K198 (3)). With a wait of 72 hours a thief with the account password would only have to wait, and accounts have no e-mail to warn the owner |
| Q11 | Accounts at the public opening: today an unknown name creates an account at the login (K21). | (a) keep it for tests, turn it off at the opening and register in the panel; (b) keep it, with the limit per address | **(a)**; the registration page then joins T12 |
| Q12 | The "premium cafe" premium: is it wanted? | (a) no, stays inactive; (b) yes, for named addresses | **(a)** |
| Q13 | Only when development ends (T33): close the test shop on the production server? (K174) | (a) yes; (b) keep it open | **(a)** at the opening |
| Q14 | Only if Phase 4 leaves it open (T28): the official upgrade session, at most 45 attempts, about 5 to 9 million of your gold (K188 (3))? | (a) yes; (b) no, the start chances stay guessed | **(a)** |
| Q15 | A jail for punished players (T19)? The client has the map (Exile Island) and an exit to click; who is sent there and for how long is ours to decide. | (a) no jail, the other punishments are enough; (b) a GM can send a player there for a set time | **(b), decided by K245 (2)** (the recommendation (a) is void): a full GM sends a player there for 10, 30 or 60 minutes, the server verifies it at every call, and the gate lets the player out with a Redemption Scroll (product 321). K312: the Redemption Scroll and the Export Character Scroll (products 263 and 500, K245 (1)) are both built, not taken off sale |
| Q16 | Support tickets inside the game (T21)? The client has the window; the records need a capture and we would need a table. | (a) not now: the window answers with a text; (b) yes: capture first, then a table proposal | **(a)**; answered by K301 (3) and K308 (6): built as the web window `WebTicketSystem` with two tables, no capture needed (`docs/phase-8/support-tickets.md`) |
| Q17 | Should the server announce rare drops and upgrades to everyone (T27)? The client can show it; which items count as rare is ours to say. | (a) yes, from a list the operator keeps, which you see first; (b) no | **(a)** |
| Q19 | The database is away for longer (T11): what then? | (a) after 1 minute no new logins, after 5 minutes everybody is sent out; their last state is written when the database is back; (b) play goes on, and a crash in that time loses everything since; (c) stop at once | **(a)** |
| Q20 | GM accounts enter only from addresses you name (T21)? A stolen GM password alone is then worth nothing. | (a) yes, a list in the server's settings; from elsewhere by the tunnel; (b) no, only an alert at each GM login | **(a)** |
| Q21 | `docs/phase-8/re-anticheat.md` describes the client's own checks in detail. May it go to the public repository with the next push? | (a) no, it moves to the private folder before the push; (b) yes | **(a)** |
| Q22 | `/playerinfo` (T35): is the scroll lost when the look is refused? | (a) no: only a shown window costs one; (b) yes, every use costs one | **(a)**; the patch notes do not say |
| Q23 | `/playerinfo` (T35): does "same map" include the other channels of the map? | (a) only the own channel; (b) every channel of the map | **(a)**: simple, and close to the text. *Answered K373 (3): (a), guessed.* |

**Answered:** Q1 the load client is written, outside the public repository, only for our own server (K228 (5)). Q2 a refusal written on purpose, logged and tested counts as implemented (K219 (7)); the decision stands beside it as a remark. Q7 a rented Linux machine with protection, rented later (K228 (6)). Q18 a new account starts without a premium (K223 (1)), which closes G-P4-53. Refusing gifts: K223 (2). The Battle Point price: K220 (1).

**Needed for wave 0:** Q9 (T5), Q10 and Q11 (T12), Q8 (the central part of T6), Q19 (confirms T11), Q21 (before the next push). **Approvals, asked apart:** P1 (additive; before T5's part of it), P6 (additive; T12), P2 (additive; T20), P3 and P5 (additive; T22c), and by itself P4 (replaces a check; T12). The others can wait for their task.

**Can be written now without an answer, in this order:** T2; T3; T34, T8, T10, T11 side by side; T4 (after T3's `SourceKey`); T5 (without P1), T6, T7, T9; T28a and T14's count; T13, T15 to T17 (after T2's keys); T30. After Phase 4 they are built and merged one by one, T2 first.


---

## Acceptance of the phase

1. **The matrix (K112, K215).** Every row of every phase is implemented and tested, or refused by a decision in the log and tested as refused. 0 `none`, 0 `stub`. `closed_phase = 8`. The same for the skill matrix (K224).
2. **The gap lists.** No open row in any list: closed with a test, or decided by the user by name.
3. **Load.** L1 to L3 hold at 500 per instance and 5,000 connections on Linux; L4 to L12 hold, or the user has decided the difference. The 24 h soak has passed.
4. **Safety.** Hostile input on every surface before the login (T34); The crash tests of T11, a restore drill with equal sums, a failed deployment with a migration that lost nothing, a restore on another machine to a chosen moment, the security review without an open finding.
5. **CI:** `all,full,heavy,parity` on Windows and `all` on Linux, `cargo deny` clean, replay guard green.
6. **The live test:** the list above, passed by the user.
7. **The register** of guessed values, shown to the user row by row with what would prove each.
8. **The gate report:** done, refused, decided, measured. It has no "carried" list. Then stop for the user's approval, squash, privacy scan, push.

---

## Coverage of the open gap rows

| Task | Gap rows |
|---|---|
| T1 | G-X-01 to G-X-03, G-X-05, G-X-06, G-X-08 (index rows; members by task). Checked only: G-P8-11 (d), (e), owned by Phase 7 T9 |
| T3 | G-P8-14, G-P4-98, G-P4-99 |
| T4 | G-P8-10, G-P8-11 (a) to (c), G-P8-15 |
| T5 | G-P3-26, G-P8-07, data review N-2, the retention of `economy_log` (its table document, open question 3) |
| T7 | G-P8-01, G-P8-02, G-P8-04, G-P8-05; G-K36-12, -13, -14; the Linux acceptance carried from Phase 1 (K118) |
| T10 | G-K36-07, data review N-6 |
| T11 | G-P3-125, G-P4-16 (an unknown stored item) |
| T12 | G-P4-97, G-P4-182, data review N-7 |
| T14 | G-X-04 |
| T15 | G-P1-28, G-P2-19, G-P2-27, G-P2-31 |
| T18 | G-P8-12 |
| T19 | G-P8-16, G-P4-113, G-P3-96 |
| T20 | G-P8-08 (with G-P1-12, G-P1-19; the protected value closes as "not used"), G-P4-62 (captcha) |
| T21 | G-P8-21, G-P3-57, G-P3-59, G-P4-73 |
| T24 | G-P8-22, G-P1-31, G-P4-55, data review N-4 |
| T25 | G-P8-17 |
| T26 | G-P3-47, -75, -84, -85, -86, -87, -100, -101, -105, -110, -112, -130, -136, -146; G-P4-19, -20; G-P2-12 (a). Only if Phase 4 T20 does not strike them: G-P3-18, -23, -104 |
| T27 | G-P3-35, -37, -120, -122, -123; G-P4-62 (announcement), G-P4-170, G-P4-173; G-P4-23, -25, -52, -63, -83, -84, -85, -88, -89, -90, -94, -150; G-P4-111 (without its clan part). Only if Phase 4 T20 does not strike it: G-P3-55 |
| T28 | G-P2-26, G-P3-33, -48, -77, -142, G-P8-06; the K179 (b) rows G-P3-45, -56, -66, -90, -95, -106, -111, -127, -131, -133, -134, -135, -145; G-P4-07, -08, -10, -86, -130, -131, -132, -154, -174; G-P3-19; G-P2-18, -29, -32; G-K36-11. If Phase 4 T16 leaves them open: G-P3-128, -143 |
| T29 | G-P8-19, G-P8-20 (closed by RE8-17), G-P4-54, G-P4-78, G-P4-81 |
| T30, T31 | G-P8-18 |
| T32 | G-P8-23 (and G-P2-14 live) |

Closed in the code already, to be struck by T33: G-P8-03 (all Windows stop signals go through the one shutdown path, K94 P8). Corrected in Phase 4, checked by T1: G-P4-91 (the wings flag). Closed by decision: G-P4-53 (K223 (1)). Accepted as it is, no work: G-P8-09 (memory of the offline import). The coverage document does not list G-P8-01 to G-P8-07, G-P8-09 and the G-X rows; they come from `docs/phase-0/gap-list.md`. The G-K36 rows not in the table are due on a client patch, not in this phase. Rows that belong to Phases 5 to 7 are in those plans. Many of the Phase 2 to 4 rows above still carry an old phase number in their list; Phase 4 Task 20 updates it.

---

## Coverage of the matrix rows

**Today's count: 431 rows owned, each in exactly one task, plus 5 conditional rows** (436 if Phase 4 closes without them). Counted by script on 2026-12-22 after the Phase 4 rows were merged: the integration branch's matrix tags 431 rows with phase 8, and they are exactly the 431 below; the 5 conditional rows still carry phase 4 there. Task 1 counts again after Phase 7, and that count holds. Not here: the two armour-hiding rows (Phase 4) and `SSC.Server_PossesObject` (Phase 5 T15).

| Task | Rows | Group |
|---|---:|---|
| T13 | 131 | `NPC_C` copies and multicasts |
| T14 | 63 | engine control messages, stock controller calls |
| T15 | 22 | engine movement |
| T16 | 22 | debug and test leftovers |
| T17 | 10 | NFT |
| T19 | 3 | punishment, jail, teleport block |
| T20 | 16 | client reports, hardware id, captcha |
| T21 | 27 | GM tools |
| T22 | 45 | GM editors |
| T23 | 24 | chat paths never sent |
| T24 | 18 | session, server state, travel |
| T26 | 34 | combat, stat, progression |
| T27 | 16 | item, loot, shout, craft speed |
| **Total** | **431** | |
| T24 (conditional) | 1 | only if Phase 4 closes without it |
| T27 (conditional) | 4 | only if Phase 4 closes without them |

Record ids (`MPC.` = `rpc:ModularPlayerCharacter_C.`, `PC.` = `rpc:MMOPlayerController_C.`, `PS.` = `rpc:MMOPlayerState_C.`, `SSC.` = `rpc:SocialSystemComponent_C.`, `NPC_C.` = `rpc:NPC_C.`; other classes without `rpc:`):

- **T13** (131): `NPC_C.ChangeCapeSkinBonusType`, `NPC_C.Client_CraftingProcessSpeedChange`, `NPC_C.AIFlyAtack`, `NPC_C.AddDeleteItemLogCPP`, `NPC_C.AllPointChangeClinet`, `NPC_C.AllSkillPointChangeClinet`, `NPC_C.AllSkillPointPreset`, `NPC_C.AllStatPointPreset`, `NPC_C.AuctionHouse_Buy_Items`, `NPC_C.AuctionHouse_Give_Items`, `NPC_C.AuctionHouse_Remove_BuyPazar_Items`, `NPC_C.AuctionHouse_Remove_Items`, `NPC_C.BankaGoldIslemClinet`, `NPC_C.BankaGoldIslemServer`, `NPC_C.ChangeAbilty`, `NPC_C.ChangeExpClinet`, `NPC_C.ChangeGoldClinetSend`, `NPC_C.ChangePlayerClass`, `NPC_C.ChangePlayerHelper`, `NPC_C.ChangePlayerLevelMulticast`, `NPC_C.ChangePlayerLvlClinet`, `NPC_C.ChangePlayerLvlMultiCast`, `NPC_C.ClassChangeClinet`, `NPC_C.ClientAckGoodMove`, `NPC_C.ClientAdjustPosition`, `NPC_C.ClientAdjustRootMotionPosition`, `NPC_C.ClientAdjustRootMotionSourcePosition`, `NPC_C.ClientBankaToInventory`, `NPC_C.ClientCheatFly`, `NPC_C.ClientCheatGhost`, `NPC_C.ClientCheatWalk`, `NPC_C.ClientMoveResponsePacked`, `NPC_C.ClientNativeNewOfflineShopItem`, `NPC_C.ClientNativeOfflineShopInventorty`, `NPC_C.ClientReceiveAuctionMyOrders`, `NPC_C.ClientReceiveLoot`, `NPC_C.ClientRefreshAuctionHouse`, `NPC_C.ClientSpyMod`, `NPC_C.ClientVeryShortAdjustPosition`, `NPC_C.ClientZblock`, `NPC_C.Client_ClanGradeUpdate`, `NPC_C.Client_GateTeleportCostError`, `NPC_C.Client_GiveResultEventCompeteMatchReward`, `NPC_C.Client_JewelryUpgradeResult`, `NPC_C.Client_ResetPointCallback`, `NPC_C.Client_RewindableUpgradeResult`, `NPC_C.Client_SetAreaMaxHPBonusResult`, `NPC_C.Client_SkillPointPresetResult`, `NPC_C.Client_TeleportBlockStatusRep`, `NPC_C.Client_UpdateClanBonusses`, `NPC_C.Client_UpdatePunishment`, `NPC_C.Client_UpdateSkillCooldownReduceOrAdd`, `NPC_C.ClinetBagProcess`, `NPC_C.ClinetNativeDeatNotice`, `NPC_C.ClinetPazarSatinAlNativeFailed`, `NPC_C.ClinetPazarSatinAlNativeSuccesItem`, `NPC_C.ClinetPlayerClanDoneteNP`, `NPC_C.ClinetTradeItemSuccesOwner`, `NPC_C.ClinetTradeItemSuccesTarget`, `NPC_C.ClinetUpdateAngerGauge`, `NPC_C.DebugDrawCinet`, `NPC_C.ExchangeAgreeTradeClinetSend`, `NPC_C.ExchangeCancelClinetSend`, `NPC_C.ExchangeDecideClinetSend`, `NPC_C.MultiCastAlanEmiter`, `NPC_C.MultiCastAlanNiagra`, `NPC_C.Multi_PlayMontage`, `NPC_C.Multi_PlaySound`, `NPC_C.MulticatNewGmMode`, `NPC_C.PlayerMultiSetRotation`, `NPC_C.PlayerServerSetRotation`, `NPC_C.PointChangeClinet`, `NPC_C.PointChangeServer`, `NPC_C.PvpWaitingUI`, `NPC_C.ReadyActivateClinetSend`, `NPC_C.ReadyDecideClinetSend`, `NPC_C.RobBagExpansionSlots`, `NPC_C.RootMotionDebugClientPrintOnScreen`, `NPC_C.SendClientActionPointsChange`, `NPC_C.SendClinetBankaIslem`, `NPC_C.SendClinetCollectionRacePlusAcceptResult`, `NPC_C.SendClinetCollectionRacePlusCompleteResult`, `NPC_C.SendClinetCollectionRacePlusPartyCountChange`, `NPC_C.SendClinetLoyaltyChange`, `NPC_C.SendClinetUpdateCollectionRacePlusAll`, `NPC_C.SendClinetUpdateCollectionRacePlusFish`, `NPC_C.SendClinetUpdateCollectionRacePlusGather`, `NPC_C.SendClinetUpdateCollectionRacePlusTask`, `NPC_C.SendClinetUpdateQuestTask`, `NPC_C.SendMyInfo`, `NPC_C.SendSkillPoint`, `NPC_C.ServerBagProcess`, `NPC_C.ServerBankaIslem`, `NPC_C.ServerBuyPazarKurNative`, `NPC_C.ServerGetAuctionMyOrders`, `NPC_C.ServerGetOfflineInventorySlotItem`, `NPC_C.ServerGetofflineinventory`, `NPC_C.ServerMove`, `NPC_C.ServerMoveDual`, `NPC_C.ServerMoveDualHybridRootMotion`, `NPC_C.ServerMoveDualNoBase`, `NPC_C.ServerMoveNoBase`, `NPC_C.ServerMoveOld`, `NPC_C.ServerMovePacked`, `NPC_C.ServerPazarKurNative`, `NPC_C.ServerPazarKurNativeV2`, `NPC_C.ServerPazarSatinAlNative`, `NPC_C.ServerTradeGold`, `NPC_C.ServerTradeItem`, `NPC_C.ServerTradeItemFailedClinet`, `NPC_C.Server_ClientReviveReady`, `NPC_C.Server_Dungeon_Reset_Item`, `NPC_C.Server_GetPartyDPSMetrics`, `NPC_C.Server_JewelryUpgradeRequest`, `NPC_C.Server_ResetPartyDPSMetrics`, `NPC_C.Server_RewindableUpgradeRequest`, `NPC_C.Server_SetAreaMaxHPBonus`, `NPC_C.Server_SetDisableXPGain`, `NPC_C.Server_SetDisabledSkillUsage`, `NPC_C.SetFiveClanCrystalClass`, `NPC_C.SkillPointChangeClinet`, `NPC_C.SkillPointChangeServer`, `NPC_C.SkillRangeDebugClient`, `NPC_C.TradeRecvGoldChangeSuccesClinet`, `NPC_C.UpdateExpClinet`, `NPC_C.UpdateInventoryNativeGiveItem`, `NPC_C.UpdateInventoryNativeRobItemClinet`, `NPC_C.ahmedtest`, `NPC_C.bpf__MultiCast__pf`, `NPC_C.bpf__RunOnServer__pf`, `NPC_C.bpf__runOnOwnerClinet__pf`
- **T14** (63): `PC.BeginClientSetSpectatorCamera`, `PC.ClientAckTimeDilation`, `PC.ClientAddTextureStreamingLoc`, `PC.ClientCancelPendingMapChange`, `PC.ClientClearCameraLensEffects`, `PC.ClientCommitMapChange`, `PC.ClientEndOnlineSession`, `PC.ClientForceGarbageCollection`, `PC.ClientGotoState`, `PC.ClientIgnoreLookInput`, `PC.ClientIgnoreMoveInput`, `PC.ClientMutePlayer`, `PC.ClientPlayForceFeedback_Internal`, `PC.ClientPlaySound`, `PC.ClientPlaySoundAtLocation`, `PC.ClientPrepareMapChange`, `PC.ClientPrestreamTextures`, `PC.ClientRepObjRef`, `PC.ClientReset`, `PC.ClientSetBlockOnAsyncLoading`, `PC.ClientSetCameraFade`, `PC.ClientSetCinematicMode`, `PC.ClientSetForceMipLevelsToBeResident`, `PC.ClientSetSpectatorWaiting`, `PC.ClientSetupNetworkPhysicsTimestamp`, `PC.ClientSpawnCameraLensEffect`, `PC.ClientSpawnGenericCameraLensEffect`, `PC.ClientStartCameraShake`, `PC.ClientStartOnlineSession`, `PC.ClientStopCameraShake`, `PC.ClientStopForceFeedback`, `PC.ClientTravelInternal`, `PC.ClientUnmutePlayer`, `PC.ClientUnmutePlayers`, `PC.ServerBlockPlayer`, `PC.ServerCamera`, `PC.ServerCheckClientPossession`, `PC.ServerMutePlayer`, `PC.ServerPause`, `PC.ServerRestartPlayer`, `PC.ServerSendLatestAsyncPhysicsTimestamp`, `PC.ServerSetSpectatorWaiting`, `PC.ServerUnblockPlayer`, `PC.ServerUnmutePlayer`, `PC.ServerUpdateCamera`, `PC.ServerUpdateContainerVisibility`, `PC.ServerViewNextPlayer`, `PC.ServerViewPrevPlayer`, `PC.ServerViewSelf`, `nmt:Abort`, `nmt:ActorChannelFailure`, `nmt:CloseReason`, `nmt:DebugText`, `nmt:DestructionInfo`, `nmt:EncryptionAck`, `nmt:Failure`, `nmt:GameSpecific`, `nmt:JoinSplit`, `nmt:NetGUIDAssign`, `nmt:NetPing`, `nmt:PCSwap`, `nmt:SecurityViolation`, `nmt:Skip`
- **T15** (22): `MPC.ClientAckGoodMove`, `MPC.ClientAdjustPosition`, `MPC.ClientAdjustRootMotionPosition`, `MPC.ClientAdjustRootMotionSourcePosition`, `MPC.ClientMoveResponsePacked`, `MPC.ClientVeryShortAdjustPosition`, `MPC.MulticastResetLocation`, `MPC.PlayerMultiSetRotation`, `MPC.PlayerServerSetRotation`, `MPC.ServerMove`, `MPC.ServerMoveDual`, `MPC.ServerMoveDualHybridRootMotion`, `MPC.ServerMoveDualNoBase`, `MPC.ServerMoveNoBase`, `MPC.ServerMoveOld`, `MPC.ServerMovePacked`, `MPC.ServerSetRotation`, `MPC.multiCastSetMovementMode`, `MPC.serverSetMovementMode`, `PC.ClientSetLocation`, `PC.ServerSetSpectatorLocation`, `tcp:0x02:position_set_facing_yaw`
- **T16** (22): `MPC.AddInfoLogWindow`, `MPC.DebugDrawCinet`, `MPC.NationChangeTest`, `MPC.RaceTest`, `MPC.RootMotionDebugClientPrintOnScreen`, `MPC.SkillRangeDebugClient`, `MPC.TeleportTest`, `MPC.TestRandomizeQuestPool`, `MPC.ahmedtest`, `MPC.bpf__MultiCast__pf`, `MPC.bpf__RunOnServer__pf`, `MPC.bpf__runOnOwnerClinet__pf`, `PC.B9C2B9E`, `PC.E106F975E`, `PC.OnServerStartedVisualLogger`, `PC.ServerToggleAILogging`, `SSC.Client_DropTestRequest`, `SSC.DumpAIKillArr`, `SSC.DumpCheckExistsAIKillArr`, `SSC.Server_DropTestRequest`, `SSC.Server_RaceTestCallback`, `SSC.Server_TestCraftingBonusSkill`
- **T17** (10): `PC.ClinetSendDeleteNft`, `PC.ClinetSendNft`, `PC.CreateNftCharter`, `PC.NativeServerNftEquip`, `PC.NativeServerNftUnEquip`, `PC.NativeServerNftUnEquipBySlot`, `PC.Server_SetNFTBonus`, `SSC.Client_CharacterNFTMintResult`, `SSC.Client_GetNFTBonusChangeMenu`, `SSC.Client_NFTBonusSetResult`
- **T19** (3): `MPC.Client_TeleportBlockStatusRep`, `MPC.Client_UpdatePunishment`, `PC.JailEscape`
- **T20** (16): `MPC.ClientRandomMacroCaptcha`, `PC.AntiCheatMessageToClient`, `PC.AntiCheatMessageToServer`, `PC.ClientForceUpgradeCaptcha`, `PC.ClientReceiveMacroReporting`, `PC.Client_ForceCaptchaReason`, `PC.OnClientRandomMacroCaptcha`, `PC.ServerCaptchaSystemLog`, `PC.ServerExecRPC`, `PC.ServerRMC`, `PC.ServerRandomMacroCaptcha`, `PC.ServerReportingPlayer`, `PC.Server_ResponseCpt`, `PC.Server_SetMyMacAddressAndHardwareID`, `SSC.TestOTPLambdaMethod`, `tcp:0x82:client_clean_status_report`
- **T21** (27): `MMOOnlineBeaconClientServer.ClientGetUserInfo`, `MMOOnlineBeaconClientServer.ClientGetUserInfoFailed`, `MPC.ClientCheatFly`, `MPC.ClientCheatGhost`, `MPC.ClientCheatWalk`, `MPC.ClientGetTargetPlayer`, `MPC.ClientSpyMod`, `MPC.ClientZblock`, `MPC.RobBagExpansionSlots`, `SSC.ClientUpdatePlayerAuthorityBp`, `SSC.Client_Client_GetActiveZoneList`, `SSC.Client_CommandBan`, `SSC.Client_CommandUnBan`, `SSC.Client_GetSpecificCommandStatus`, `SSC.Client_OutputUserInfoDetails`, `SSC.Client_UpdatePlayerAuthority`, `SSC.Server_ExecuteServerCommand`, `SSC.Server_GetSpecificCommandStatus`, `SSC.Server_GmGetActiveZoneList`, `SSC.Server_GmGetGameTime`, `SSC.Server_GmGetUserInfo`, `SSC.Server_GmGiveRewardEx`, `SSC.Server_GmUpdatePlayerAuthority`, `SSC.Server_SocialCommand_GetMapCount`, `tcp:0x27:chat_gm_message_27`, `tcp:0x27:chat_gm_message_28`, `tcp:0x27:chat_gm_notice`
- **T22** (45): `SSC.Client_GMAddAttackDamageEvent`, `SSC.Client_GetItemDataOnServer`, `SSC.Client_GetItemDropInfoOnServer`, `SSC.Client_GetSetItemDataOnServer`, `SSC.Client_GetTargetAttackRateDeffence`, `SSC.Client_GetTargetResistances`, `SSC.Client_UpdateMagicTrigger`, `SSC.Client_UpdateSkillMain`, `SSC.Client_UpdateSkillType1`, `SSC.Client_UpdateSkillType18`, `SSC.Client_UpdateSkillType2`, `SSC.Client_UpdateSkillType3`, `SSC.Client_UpdateSkillType4`, `SSC.Client_UpdateSkillType5`, `SSC.Client_UpdateSkillType6`, `SSC.Client_UpdateSkillType7`, `SSC.Client_UpdateSkillType8`, `SSC.Client_UpdateSkillType9`, `SSC.GetTargetAttackRateDeffence`, `SSC.GetTargetResistances`, `SSC.ReloadMagicClinet`, `SSC.Server_ChangeDamageOverrideByClassToClass`, `SSC.Server_GetItemDataOnServer`, `SSC.Server_GetItemDropInfoOnServer`, `SSC.Server_GetSetItemDataOnServer`, `SSC.Server_ScanRuneRates`, `SSC.Server_SetItemDataOnServer`, `SSC.Server_SetItemDropInfoOnServer`, `SSC.Server_SetSetItemDataOnServer`, `SSC.Server_SocialCommand_ReloadMagic`, `SSC.Server_UpdateForceAttackDamageGMEvent`, `SSC.Server_UpdateMagicTrigger`, `SSC.Server_UpdateSkillMain`, `SSC.Server_UpdateSkillType1`, `SSC.Server_UpdateSkillType18`, `SSC.Server_UpdateSkillType2`, `SSC.Server_UpdateSkillType3`, `SSC.Server_UpdateSkillType4`, `SSC.Server_UpdateSkillType5`, `SSC.Server_UpdateSkillType6`, `SSC.Server_UpdateSkillType7`, `SSC.Server_UpdateSkillType8`, `SSC.Server_UpdateSkillType9`, `SSC.SetTargetAttackRateDeffence`, `SSC.SetTargetResistances`
- **T23** (24): `ChatAreaMaradon_C.ReloadZoneClinet`, `ChatArea_Base_C.ReloadZoneClinet`, `MPC.GlobalMessageClinet`, `PC.ClientMessage`, `PC.ClientReceiveLocalizedMessage`, `PC.ClientTeamMessage`, `PC.ClinetSendMessageType`, `SSC.Client_CommandPm`, `SSC.Client_CreateMessage`, `SSC.Client_ReceiveLocalMessage`, `SSC.Client_ReceiveNetworkMessage`, `SSC.Client_ReceivePMMessage`, `SSC.Server_CreateEmoteMessage`, `SSC.Server_CreatePrivateMessage`, `tcp:0x27:chat_clan_receive`, `tcp:0x27:chat_clan_send`, `tcp:0x27:chat_general_receive`, `tcp:0x27:chat_general_send`, `tcp:0x27:chat_private_receive`, `tcp:0x27:chat_private_send`, `tcp:0x27:chat_say_receive`, `tcp:0x27:chat_say_send`, `tcp:0x27:chat_yell_receive`, `tcp:0x27:chat_yell_send`
- **T24** (18): `CharacterHelperComponent_C.TownForce`, `MPC.TeleportFinishServer`, `PC.ClientReturnToMainMenuWithTextReason`, `PC.ClientWasKicked`, `PC.ClinetOpenServerRemovePlayer`, `PC.ClinetOpenServerState`, `PC.ClinetTravelZone`, `PC.ServerNotifyLoadedWorld`, `PC.ServerOpenSystemRemovePlayer`, `PC.ServerSendPing`, `PC.SetClientType`, `SSC.Client_GetServerTime`, `SSC.ClinetPing`, `SSC.ServerPing`, `SSC.Server_GetServerTimes`, `tcp:0x17:client_mode_flag_toggle`, `tcp:0x36:game_loading_screen`, `tcp:0x79:login_push_tunnel_resume`
- **T26** (33): `CharacterHelperComponent_C.StartHelperClinet`, `MPC.Client_SetAreaMaxHPBonusResult`, `MPC.Client_UpdateSkillCooldownReduceOrAdd`, `MPC.ClinetDeatNotice`, `MPC.ClinetMonsterLocation`, `MPC.MultiCastWeponDisable`, `MPC.Multi_PlayMontage`, `MPC.Multi_PlaySound`, `MPC.SendMyInfo`, `MPC.SendSkillPoint`, `MPC.Server_SetAreaMaxHPBonus`, `MPC.multiCastRunMontage`, `MPC.serverRunMontage`, `PC.ServerPlayerAnFx`, `PS.ClinetSendPlayerLevel`, `SSC.Server_RecastSavedMagic`, `tcp:0x07:hp_set`, `tcp:0x07:mp_set`, `tcp:0x11:actor_flag_update`, `tcp:0x13:char_state_full_init`, `tcp:0x15:name_message_hp_1`, `tcp:0x15:name_message_mp`, `tcp:0x25:magic_type3_stun_time_damage_actor`, `tcp:0x81:magic_trigger_clear`, `tcp:0x81:magic_trigger_execute`, `tcp:0x81:magic_trigger_update_base`, `tcp:0x84:actor_hp_update`, `tcp:0x84:actor_hp_update_alt`, `tcp:0x84:actor_invisibility_update`, `tcp:0x84:actor_mp_update`, `tcp:0x84:actor_mp_update_alt`, `tcp:0x84:actor_player_helper_flag_update`, `tcp:0x84:actor_res_hp_type_update`
- **T27** (16): `MPC.Client_CraftingProcessSpeedChange`, `MPC.BankaToBankaMoveClinet`, `MPC.ClientBankaToInventory`, `MPC.LootError`, `MPC.LootItemSpecial`, `MPC.MoveInventoryStackClinet`, `MPC.MoveItemFailed`, `MPC.ReceiveLoot`, `MPC.TryToLootBoxSpecialbox`, `MPC.UpdateInventoryBanka`, `PC.ClientUpdateAnimal`, `PC.ItemBoxRec`, `PC.ServerPlayerRocoItem`, `SSC.Client_ExchangeItemRunResult`, `SSC.Client_GetItemInfoShoutMsg`, `tcp:0x34:item_durability_update_actor`

**Conditional, only if Phase 4 closes without them (5; T1 checked 2026-12-26: Phase 4 closed four):**
- T24: ~~`PC.ServerChangeName`~~ (closed by Phase 4)
- T27: ~~`PC.ClinetSendWebShop`~~, `PC.ServerPremiumReloadShop` (refused by T27), ~~`SSC.Client_BuyBattlePointsStatus`~~, ~~`SSC.Server_BuyBattlePoints`~~ (closed by Phase 4)
