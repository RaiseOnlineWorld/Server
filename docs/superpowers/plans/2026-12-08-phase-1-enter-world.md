# Phase 1 — Entering the Game: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** With the real client: new user name → automatic account → create character → select → spawn in Dorion → stay 10 minutes without a kick, side services connected, character state persisted across logout and server restart (spec §17 Phase 1, K8).

**Architecture:** The Phase 0 crates (`ro-bitstream`, `ro-zlib`, `ro-protocol` generated from `catalog/`, `ro-net-ue` NMT codec, `ro-db`, `ro-admin`, `ro-server` boot) get the transport layers (`ro-net-tcp` framing + cipher, `ro-net-ue` packet/bunch/channel/replication), the login HTTP API (`ro-login`), the Socket.IO stubs (`ro-social`), the content loader (`ro-content`) and the game core (`ro-game`: World, zone endpoints, one Dorion instance with a two-phase tick, the player entity that writes its own packets, the persistence queue). Only `ro-server` wires them together (R-ARCH-5). Everything the wire carries is first a catalog record (R-PROTO-4); every byte the server sends is produced from the model, never from a capture (R-PROTO-9).

**Tech Stack:** As Phase 0 (spec §6.4): Rust 1.100.1, tokio 1.53 LTS, axum 0.8, rustls 0.23 + aws-lc-rs + tokio-rustls, socketioxide `=0.19.1`, sqlx 0.9, argon2, jsonwebtoken 12 (or a hand-signed HS256, see Task 19), tokio-util codec, slotmap, arc-swap, glam, tracing, metrics; tests with cargo-nextest, insta, proptest. New workspace dependencies are named in the task that needs them, with the reason in the commit message (R-RUST-10).

**Spec:** `docs/superpowers/specs/2026-12-06-rust-server-design.md` (§7 services and ports, §8 routing, §9 instance model, §10 concurrency, §11.4 persistence, §13 anti-cheat, §17 Phase 1 and its acceptance criteria = the exit gate). Decisions: `docs/brainstorm/2026-12-06-decision-log.md` (K1–K95; for this phase especially K8, K19, K21, K22, K33, K35, K37, K45, K47, K72, K81, K85, K86, K87, **K91, the user's answers to this plan's questions**, **K93** (no official-server observation), **K94** (the plan source review P1–P13) and **K95** (logging and console print standard), **K96** (the speed check uses the effective speed with every modifier)). Sources: `docs/brainstorm/authoritative-source-map.md`, `docs/phase-0/gap-list.md` (section 4 is this phase's work list), `docs/phase-0/socketio-spike.md`, `docs/tools/ci.md`, `C:\rizeonline\.superpowers\test-queue\README.md`.

## Global Constraints

- **Timers (controller ruling, Task 16 review, 2026-12-09):** waits and deadlines inside async tasks (persistence backoff, drain deadline, the instance tick interval) use tokio's timer, tested with paused tokio time; the injected `Clock` (R-ARCH-8) is used for every value that enters game state, logs or metrics (timestamps, expiries, latency). A test needing a deadline drives paused time, never the wall clock.

- **Binding documents:** `docs/rules/code-and-architecture-rules.md` (compliance is mandatory), the decision log and the spec. Every subagent prompt contains their paths and the full text of its task (R-PROC-1), the graph rule (R-PROC-8: `graphify query/def/callers/outline` before grepping; implementers never run `graphify update`, the controller does) and the parallel contract `C:\rizeonline\.superpowers\sdd\2026-12-06-phase-0-foundation\parallel-contract.md`. Reviews use the R-PROC-4 checklist.
- **Unresolved field = stop (R-PROTO-1/2).** A field the task must fill whose meaning, type, unit or range is not in the catalog is not coded: check the authoritative sources, then the Node peer (`rizeonlinenodejs`), then pcap/dump/SDK; if still open, the implementer reports NEEDS_CONTEXT and the controller asks the user (K43). The K85 decisions are the only blanket exceptions: G-P1-03 struct arrays/members without meaning are sent **empty**, G-P1-05 `CharacterAnimals.ItemFlag` is sent as 0 (in practice the animal list is empty), G-P1-07 `Client_ReceiveSystemMessage` is **not sent**, G-P1-09 NMT_Login URL options other than the credentials are parsed, logged at `debug` and ignored.
- **Phase 1 decisions (K91), applied in the tasks named:** (1) ~~observation of Rogue, Mage, Priest + Warrior control~~ replaced by K93: level-1 values from client RE (Task 6); Kurian waits (K45); (2) instance tick **30 Hz**, `SocialGameState_C` at 10 Hz, both guessed (Tasks 13, 33, 34); (3) unknown c2s TCP opcode → `UnknownOpcode` violation at `warn`, frame dropped, connection kept (Task 32); (4) names ASCII letters, digits and underscore, 3–20 characters, the user's rule and final (K93, K97), not guessed (Task 20); (5) SessionKey and GuidHash single-use, 60 s lifetime, reserved slot freed after 60 s, guessed (Task 21); (6) speed check: the character's effective movement speed (K96: base from the pawn's movement defaults per K93, plus every active modifier; mount speed from `content.mount`, K94 P7), +25 % over a 1 s window, move rejected and violation logged, no correction packet (Task 36); (7) every Dorion seed actor opened at join, no relevancy filter (Task 35); (8) `/servers` id 1, name from config, guessed (Task 19); (9) save every 60 s plus on every leave (Task 29); (10) Node shut down **for good** at the first real-client test (Task 37); (11) TLS files in the git-ignored `certs/` folder (`server-cert.pem`, `server-key.pem`, `ca-cert.pem`, already placed by the controller), config holds the paths (Tasks 19, 27, 34); (12) `/pre-login` secret not verified, 0x82 client report kept and logged without a kick in Phase 1; both are reverse engineered and verified later (gap-list item for Phase 8 hardening, Task 39).
- **Decisions K93–K96, applied in the tasks named:** K93: no official-server observation in Phase 1; Task 6 becomes "level-1 values from client RE", Task 5 decides from the peer research without a recording, the speed limit comes from the pawn's movement defaults (live read), what cannot be derived is a question to the user. K94 (plan source review): P1 per-route HTTP golden samples deferred (Tasks 7, 39); P2 `/login` value sources (Tasks 7, 19); P3 TCP frame type per opcode (Tasks 4, 18, 23); P4 authority carried account → admission → player (Tasks 12, 21, 23); P5 player actor id (Task 23); P6 zone TCP identity check (Task 31); P7 speed-check anchor and mount speed (Task 36; extended by K96: effective speed from every modifier, Tasks 4 and 36); P8 one idempotent shutdown path (Task 34); P9 drain deadline (Tasks 16, 34, spec §11.4); P10 no stale retry, no final save of a partially loaded player (Tasks 16, 29); P11 clan 8084, game-events 3492 without TLS (Tasks 5, 15, 27); P12 keep-alive and history constants (Tasks 8, 25, 30); P13 staggered periodic saves (Task 29). K95: logging and console print standard (Task 13b). K96: the speed check uses the character's effective movement speed computed on `Unit` from the base and every active modifier; Phase 1 wires base, run/walk and mount and provides the extension point; unwired sources are gap-list items and the check does not reject a move it cannot judge (Tasks 4, 36, 39).
- **Catalog first (R-PROTO-4):** a new message, field, event, constant or fact goes into `catalog/` with `source` and `status`, then `cargo run -p ro-codegen -- generate`; generated code (`crates/ro-protocol/src/generated/`, `docs/protocol/`) is never edited by hand; `ro-codegen check` clean before every commit.
- **No replay (R-PROTO-9):** no pcap bytes, hex strings or blobs in production code. Values observed on the wire that the server must send verbatim (bandwidth cap, HUD class path, checksums) are records in `catalog/udp/constants.toml` or the build layer `catalog/builds/2026-12-04/` (R-PROTO-11) with `source`.
- **Guessed values (R-PROTO-10):** every value a task uses with `status = guessed` (catalog, content column, config default chosen by us) gets one line in `docs/phase-1/guessed-values.md` (value, where it is used, source, why guessed, how to observe). Task 40 presents this register for approval. A guess is never silent.
- **Tick rules (R-ARCH-1/2/3):** no `await`, DB, file or lock wait inside a tick; inbound with `try_recv`, outbound with `try_send`; systems produce `Effect`s, only `apply` mutates; instances talk to World and to each other only by messages.
- **Determinism (R-ARCH-8):** clock, RNG, nonce, cookie secret, credential generator and NetGUID allocation are injected (`ro_util::Clock`, a `Rng` provider); tests use `ManualClock` and seeded RNGs.
- **Ports and addresses only from config (R-ARCH-9).** Known initial values (spec §7.2): login 443 (TLS) and optional dev 9200; Dorion zone UDP 7000 / TCP 27000 (TCP = UDP + `tcp.port_offset`); chat+auction 8443 and 8444; clan 2096 and 2097; subevent 8435 and game-events 3492 per Task 5.
- **Secrets (R-SEC-1, K47):** passwords only as Argon2id hashes; JWT signing literal and the 0x78 nonce-frame key are client constants read from generated `facts`; the TLS private key path comes from config, the key file lives in the git-ignored `certs/` folder (K91: `certs/server-key.pem`); `captures/session-keys-*` is never opened, copied or cited by content; no credential, session key, GuidHash or password in any log line (log the credential's kind and a short hash prefix at most).
- **Errors:** library crates `thiserror`; `anyhow` only in `ro-server` and tools; no `unwrap`; money/exp/HP with `checked_*`/`saturating_*` (R-RUST-2/3); decode never panics (R-PROTO-7); violations are typed `ViolationKind` records (R-SEC-3).
- **Tests (R-TEST-1..6):** TDD, red for the right reason first; no soft skip (a DB test without `RO_TEST_DB_URL` fails); every golden/corpus test calls `ro_pcap::assert_non_vacuous`; no tolerance in byte-exact tests; R-PROTO-8 three tests (golden where a pcap counterpart exists, round trip, malformed input) for every message a task implements.
- **Test queue (P72):** implementers never run `cargo build/test/nextest/clippy` or `scripts/ci.ps1` themselves. "**Queue run** `<cmd>`" in a step means: `powershell -NoProfile -ExecutionPolicy Bypass -File C:\rizeonline\.superpowers\scripts\tq-submit.ps1 -Worktree <task worktree> -Name <task id> -Command "<cmd>"`, then `...\tq-wait.ps1 -Id <job id>`; the printed exit code and log path are the evidence quoted in the task report. "**Queue affected**" means the same submission with `-Scope affected` instead of `-Command` (never `-Scope all`; the controller runs `all` after each merge). Compile feedback while editing only as `cargo check -p <crate>` with `CARGO_TARGET_DIR=C:\rizeonline\.superpowers\target-queue`.
- **New test binary:** add its binary id to exactly one category list of `.config/nextest.toml` (quick / db / golden) and one row to the table in `docs/tools/ci.md`; the category guard is red otherwise.
- **Worktrees (K48):** each task in `C:\rizeonline\.superpowers\wt\p1-task-<n>` on branch `phase-1/task-<n>`, from the current integration branch `phase-1-enter-world`; up to 15 in parallel; merged one at a time by the controller with `all` after each merge.
- **Language (K42):** documents and comments in English; every new document gets one line in `docs/README.md` (index only).
- **Questions (K43, R-PROC-7):** implementers never ask the user; they report NEEDS_CONTEXT; the controller asks with AskUserQuestion. 🧑 marks a step that needs the user.
- **Target build:** `2026-12-04` (config, catalog and content must agree; boot refuses otherwise).
- **Commit message ending:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

### Reference sources

Each task lists its own **Sources**. The full inventory with one line per document and its verdict is `C:\rizeonline\.superpowers\sdd\2026-12-08-phase-1-enter-world\plan-sources-report.md`.

- **What decides a value.** Wire format and values come only from Rise sources, in the order of `docs/brainstorm/authoritative-source-map.md` and R-PROTO-2 (catalog, client RE, captures, live reads, the generated prototype matrices). The prototype `C:/riseonlinepoc` (K2) is a behaviour reference: its docs explain what was found and why. HDKO `C:/ko/hdko/Server` (K9) is **inspiration only**, for example the design of the game loop, persistence ordering or shutdown. It is never evidence for a value and never a reason to override a rule, a K-decision or the spec. An HDKO idea worth adopting becomes a plan change approved by the controller, never a silent deviation. Both trees are read-only.
- **Source inventory:** `docs/brainstorm/source-inventory.md` (§1 prototype doc groups, §3 data, §4 Node code, §5 HDKO areas, §8 snapshot authority per file).
- **Prototype docs for Phase 1** (paths under `C:/riseonlinepoc/`):
  - Login / HTTP: `docs/mmoinstance-and-playerstate-login-flow.md`, `docs/client-login-response-shape.md`, `docs/PROTOCOL-SPEC.md` §1–2, `docs/account-character-store.md`, `docs/successful-flow/*.md`, `docs/server-list-gate.md`, `docs/post-login-flow-live-findings.md`, `docs/pre-login-secret-algo.md`, `docs/token2-verification-analysis.md`, `docs/jwt-secret-hunt.md`, `docs/hmac-candidates.md`, `docs/full-proxy-capture-and-key-extraction.md`.
  - Zone TCP: `docs/tcp-field-matrix.md` (authoritative, with `data/tcp-field-matrix.json`), `docs/cipher-SOLVED.md`, `docs/cipher-reverse-engineering.md`, `docs/ghidra-zone-protocol.md`, `docs/pcap-c2s-parser-spec.md`, `docs/pcap-tcp-byte-truth.md`, `docs/opcode-examples.md`, `docs/spawn-position-fix.md`, `docs/gm-features.md`, `docs/loading-screen-exit-analysis.md`.
  - Zone UDP transport: `docs/udp-protocol-constants.md`, `docs/udp-nmt-bunch-format.md`, `docs/zone-udp-handshake.md`, `docs/pcap-udp-handshake-SOLVED.md`, `docs/zone-nmt-handshake.md`, `docs/nmt-wire-formats.md`, `docs/pcap-udp-byte-truth.md`, `docs/ue5-two-termination-bits-BREAKTHROUGH.md`, `docs/pc-rpc-sequence.md` "iter-61", `docs/live-kick-investigation.md`.
  - Replication and RPCs: `docs/pc-rpc-sequence.md`, `docs/bp-replication-inventory.md`, `docs/replication-inventory.md`, `docs/handle-matrix.md`, `docs/variant-b-migration.md`, `docs/session-netguid-allocation.md`, `docs/fnetguidcache-determinism.md`, `docs/network-checksum-resolve.md`, `docs/pcap-cross-verification.md`, `docs/iter-22-relayout-export.md`, `docs/spawn-info-wire-shapes.md`, `docs/l-dorion-contentblock-wire-format.md`, `docs/udp-channel-map.md`, `docs/rpc-value-matrix.md`, `docs/c2s-rpc-registry.md`, `docs/bp-zone-entry-requirements.md`.
  - Side services: `docs/auxiliary-sockets.md` (§6 is authoritative), `docs/network-architecture.md` §3.
  - Content and NPCs: `docs/monster-info.md`, `docs/worldmap-pois.md`, `data/character-creation-rules.json`, `data/character-initial-values.json`.
  - Test lessons: `docs/test-attacks.md`, `docs/test-coverage-gap.md`, `docs/test-harness-gaps-postmortem.md`, `docs/test-full-session-flow.md`, `docs/no-replay-audit.md`, `docs/field-taxonomy.md`.
  - **Not valid for values:** `docs/tcp-opcode-reference.md` and `docs/opcodes-group-*.md` (source map §3: invalid), the layouts of `docs/zone-tcp-protocol-v1.md`, `docs/opus-audit-2026-12-06.md` (historical), `docs/game-enums.txt` (partial; use the class dump), `docs/replayout-width-field-encoding.md` (failed hypotheses), the old event names of `docs/auxiliary-sockets.md` §3 (source map §8), status logs (`docs/status-progress.md`, `docs/session-status-2026-12-05.md`, `docs/consolidation-report-iter12.md`, `PLAN.md`).
  - **Secret-bearing files of the prototype (keys, tokens, account data):** never copied and never cited by value (R-SEC-1). Their list is kept outside the repository.
- **HDKO areas (inspiration only, paths under `C:/ko/hdko/Server/`):** login `login/core/`; repositories `core/db/I*Repository.h`, `core/db/AsyncDbExecutor.h`, `core/db/postgres/PgRepository.h`, `core/db/ConfigValue.h`; settings `docs/server/ServerConfig.md`; persistence `docs/server/PersistenceSystem.md`, `docs/DATA_INTEGRITY_AUDIT.md`; tick and world `docs/server/AiTick-threading.md`, `docs/server/Cadences.md`, `game/unit/TickContext.h`, `game/world/World.h`; sessions `docs/server/AccountSession.md`, `game/core/ReconnectRegistry.h`, `game/admin/SessionRegistry.h`; movement `docs/server/MovementValidation.md`; character creation `game/core/GameSession.cpp:1003-1050`, `core/protocol/WireCharCreate.h`; admin `docs/admin-api.md`, `game/admin/`; boot and shutdown `apps/game-server/main.cpp`, `game/core/ShutdownCoordinator.h`, `config/development.json`. HDKO speaks the KO wire and uses KO constants: nothing from it goes on the Rise wire.

## Review Focus

1. **Join burst larger than the packet-notify window, datagram size and the last byte.** Node lost the pawn possession because a 364-packet join burst overflowed the client's sequence history and nothing was resent (prototype `docs/pc-rpc-sequence.md` § iter-61). Expected: the connection never has more than the window of unacknowledged packets in flight, every NAK'd reliable bunch is resent in order, no datagram exceeds 1024 bytes, no datagram ends in a zero byte. Tests in Task 30.
2. **One client's ICMP reset on Windows (`WSAECONNRESET` 10054).** A client that disappears must not stop the shared zone UDP socket from serving the others (spec §6.4). Expected: the receive loop logs and continues. Test in Task 31.
3. **Second login of the same account while the first session is in game.** Expected: the old session is dropped, the new zone login waits until the old instance's final save is committed, and the character is never in memory twice (spec §8, §11.4). Test in Task 21 (World) and Task 29 (save barrier).
4. **TCP stream boundaries.** A frame split across reads, several frames in one read, garbage before STX, a wrong ETX or a length above the limit. Expected: split and coalesced frames decode exactly once; garbage and wrong markers close the connection with a violation record, never a panic or an allocation of the claimed length. Tests in Task 9.
5. **Database unreachable during a session.** Expected: periodic saves and the logout save are retried in per-character order without loss, the tick keeps running, new character creation is refused with the error envelope, and shutdown drains the queue until the configurable deadline, then logs every character not saved at `error` (spec §11.4, K94 P9). Tests in Tasks 16 and 34.

---

## Execution setup (controller, before Wave 0)

- Phase 0 is accepted (Task 22 of the Phase 0 plan) and squashed onto `main` (K87). Create the integration branch `phase-1-enter-world` from that `main` commit. Never push without the user's approval.
- Change the default `-Base`/`--base` of `scripts/ci.ps1` and `scripts/ci.sh` from `phase-0-foundation` to `phase-1-enter-world` in the main checkout (the queue runs the main checkout's `ci.ps1`); one commit `chore(ci): affected base for phase 1`.
- Create `docs/phase-1/guessed-values.md` (header + table columns: value, used in, source, why guessed, how to observe, task) and add it and this plan to `docs/README.md`.
- The plan's 12 open questions are answered (K91); the answers are written into the tasks below. New questions that arise during execution go through AskUserQuestion (batches of 4, K49) and become K-decisions.

## File structure (at the end of this phase)

```
catalog/http/endpoints.toml                     (Task 7)    login API request/response shapes
catalog/socketio/events.toml                    (Task 15)   side-service events
catalog/udp/packet.toml                         (Task 8)    stateless handshake, packet header, notify, bunch
catalog/udp/constants.toml, catalog/builds/2026-12-04/udp/*.toml   (Tasks 1, 3, 14, 33, 35)
crates/
  ro-net-tcp/   src/{lib.rs, frame.rs, cipher.rs, nonce.rs, compress.rs, rate.rs, conn.rs}
  ro-net-ue/    src/{lib.rs, nmt.rs, handshake.rs, notify.rs, packet.rs, bunch.rs, channel.rs,
                     reliable.rs, conn.rs, netguid.rs, export.rs, replication.rs, rpc.rs}
  ro-content/   src/{lib.rs, load.rs, snapshot.rs, character.rs, zone.rs, npc.rs,
                     creation/{mod.rs, name.rs, appearance.rs, initial_values.rs}}
  ro-db/        src/{password.rs, repo/{mod.rs, account.rs, character.rs, memory.rs}}
  ro-login/     src/{lib.rs, config.rs, router.rs, tls.rs, jwt.rs, error.rs, gateway.rs,
                     handlers/{check.rs, pre_login.rs, login.rs, servers.rs, characters.rs,
                               create_character.rs, select_character.rs, logout.rs}}
  ro-social/    src/{lib.rs, config.rs, tls.rs, clan.rs, chat.rs, auction.rs, subevent.rs}
  ro-game/      src/{lib.rs, unit.rs, effect.rs, violation.rs, nav.rs,
                     world/{mod.rs, session.rs, credential.rs, routing.rs, handle.rs},
                     instance/{mod.rs, tick.rs, input.rs, supervisor.rs, metrics.rs},
                     player/{mod.rs, tcp_out.rs, replicated.rs, rpc_out.rs},
                     zone/{endpoint_tcp.rs, endpoint_udp.rs, tcp_session.rs, udp_join.rs, level_actors.rs},
                     persist/{mod.rs, queue.rs, writer.rs},
                     movement/speed.rs}
  ro-server/    src/{config.rs, boot.rs, wiring.rs, logging.rs (Task 13b, K95), shutdown.rs (Task 34)}
tools/ro-pcap/  src/{udp.rs, http.rs}       (Tasks 17, 7)
tools/node-vectors/export.mjs               (Task 10: cipher vectors)
tests/golden/2026-12-04/{http.jsonl, udp-packets.jsonl, udp-bunches.jsonl, vectors/tcp-cipher.json}
migrations/content/0013_*.sql               (Task 22, Dorion seed tables after approval)
docs/phase-1/{guessed-values.md, blockers.md, character-values.md, side-services.md,
              acceptance-report.md}
scripts/{phase0-acceptance.sh, phase1-acceptance.ps1, phase1-acceptance.sh}
```

## Dependency graph and parallel waves

| Wave | Tasks (size) | Depends on |
|---|---|---|
| 0 | **1** G-P1-02 replication data (L), **2** G-P1-04 InitNpcClinet enums (S 🧑), **3** G-P1-06 class checksums (S), **4** G-P1-08 units and ranges (M), **5** G-P1-10 side-service ports (S, peer research, K93), **6** level-1 values from client RE (M, K93), 7 HTTP catalog (M), 8 UDP packet-layer catalog (M), 9 TCP framing (S), 10 TCP cipher (S), 11 `ro-content` (M), 12 repositories + password (M), 13 tick skeleton (M), 13b logging and console print standard (S, K95) | — |
| 1 | 14 class codecs (L), 15 Socket.IO catalog (S), 16 persistence queue (M), 17 UDP fixtures (M), 18 TCP connection (M), 19 login API core (L), 20 creation rules (M), 21 World (M), 22 Dorion seed tables (M 🧑), 23 player + TCP login burst (L) | 14: 1, 3 · 15: 5 · 16: 12 · 17: 8 · 18: 4, 9, 10 · 19: 7, 11, 12 · 20: 11, 12 · 21: 11, 12, 13 · 22: 1, 2, 11 · 23: 4, 11, 13 |
| 2 | 24 coverage gate (S), 25 packet layer (L), 26 NetGUID + replication writer (L), 27 `ro-social` (M), 28 create/select character (M), 29 character save/load (M) | 24: 1–4, 14 · 25: 8, 17 · 26: 8, 14, 17 · 27: 15 · 28: 19, 20, 21 · 29: 12, 16, 21, 23 |
| 3 | 30 bunches, channels, reliability (L), 31 zone endpoints + routing (M) | 30: 25 · 31: 18, 21, 25 |
| 4 | 32 zone TCP session (M), 33 UDP join + pawn replication (L), 34 server wiring (M) | 32: 18, 23, 31 · 33: 23, 24, 26, 30, 31 · 34: 13b, 19, 27, 28, 29, 31 |
| 5 | 35 Dorion level actors + InitNpcClinet (M), 36 speed check on the effective speed (M, K96) | 35: 22, 33 · 36: 4, 6, 32 |
| 6 | 37 🧑 first end-to-end entry (M) | 32–36 |
| 7 | 38 🧑 10 minutes, persistence, `auto_register = false`, side services (M) | 37 |
| 8 | 39 🧑 closing gap list (S) | 38 |
| 9 | 40 🧑 Phase 1 acceptance script + report (M) | 39 |

Critical path: 8 → 17 → 25 → 30 → 33 → 35 → 37 → 38 → 39 → 40. Tasks 1–6 are the open blockers and client-RE work of the gap list (K93: no observation session); they run first and in parallel with the infrastructure tasks that do not need them.

🧑 **User checkpoints:**
- Task 2: start the real client once for a live read (UE5CEDumper), no login needed.
- ~~Tasks 5 + 6: one proxied official-server session~~: dropped by K93. Task 6 may need one live UE5CEDumper read of the pawn's movement defaults, in the same short session as Task 2 (no login to the official server).
- Task 22: design approval of the Dorion seed tables (K46).
- Task 37: first end-to-end entry with the real client; the Node server is shut down **for good** before it (K38, K91).
- Task 38: 10 minutes in game, logout/login, server restart, `auto_register = false`, side services.
- Task 39: gap list review. Task 40: Phase 1 acceptance, including the guessed-value register (R-PROTO-10).

## Spec §17 Phase 1 acceptance → tasks

| Criterion | Built in | Proven in |
|---|---|---|
| New user name → automatic account → create → select → spawn in Dorion | 12, 19, 20, 28, 31–35 | 37, 40 |
| `auto_register = false` rejects an unknown user name | 19 | 19 (test), 38 |
| 10 minutes in game without kick/disconnect record; character moves; basic speed check rejects and logs | 25, 30, 33, 36 | 38, 40 |
| Side-service ports connect without errors | 5, 15, 27 | 38 |
| Golden tests green: login burst, NMT handshake, pawn and Dorion level actor opens | 17, 23, 25, 33, 35 | 40 |
| Zone, position and appearance come back after logout/login and after a server restart | 16, 29, 34 | 38 |
| Anti-goal: no pcap bytes in production code; constants only in the catalog | all | 40 (replay guard) |
| Phase 0 carry-over: Phase 1 catalog records verified or decided (G-P1-01) | 1–4, 14 | 24 |

---

## Wave 0 — open blockers and client RE (resolve first)

The open Phase 1 blockers after K85 are G-P1-01, -02, -04, -06, -08 and -10 (K86: resolved in Phase 1 by capture/RE; K93: no new official-server capture). G-P1-01 (the coverage gate) is the sum of the others and closes in Task 24. Tasks 1–5 are controller work (RE and research may run as its subagents; R-PROC-1 applies to them); their outputs are catalog records, a section in `docs/phase-1/blockers.md` and, where the user must decide, a question for the controller.

### Task 1: G-P1-02 — replication data of the 8 classes without codec (RE)

**Rules:** R-PROTO-1, R-PROTO-2, R-PROTO-3, R-PROTO-11, R-PROC-8 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/pc-rpc-sequence.md` "Grammar" (FClassNetCache order: root-first, properties then `FUNC_Net` functions sorted case-insensitively; MaxIndex per class); `docs/bp-replication-inventory.md` "Why this exists" (handles numbered parent-first over `PropertyLink`, an inserted field shifts every later handle); `docs/replication-inventory.md` §A–B (CPF_Net / RepNotify counts per class); `docs/handle-matrix.md` (per-class handle value categories, generated from `data/handle-value-matrix.json`); `docs/mmoplayercontroller-replayout.md` (PC hierarchy, possession-critical handles); `docs/iter-25-replayout-field-emission.md` §2 (fields written at open per class); `docs/l-dorion-contentblock-wire-format.md` (`ChatAreaMaradon_2` / `WorldSettings_1` tapes); `docs/zero-pad-audit.md` (per-handle evidence rule)
- prototype data: `data/bpgc-live-handles.json`, `data/live-replication-layouts.json`, `data/replayout-handles-expected.json` (live UE5CEDumper class reads); `docs/replayout-width-field-encoding.md` is an open, failed hypothesis set (iter-45): not evidence

**Files:**
- Modify: `catalog/udp/classes/{chat_area_maradon_c,mmo_player_controller_c,mmo_player_state_c,merchant_proxy_lite_c,modular_player_character_c,npc_c,social_game_state_c,world_settings}.toml`, `catalog/builds/2026-12-04/udp/classes.toml`
- Create: `catalog/udp/classes/actor.toml` (generic `Actor` RepLayout), section "G-P1-02" of `docs/phase-1/blockers.md`

**Interfaces:**
- Produces for Task 14: for each of the 8 classes and their replicated component sub-objects, every replicated field has a catalog type with a wire form (no `unresolved:*`), its RepLayout handle in the build layer, and a `cond` (replication condition) or the documented decision "no condition on the wire" (see Step 2).

- [ ] **Step 1: List the gaps per class.** From `docs/protocol/coverage.md` ("no codec") and `ro-codegen validate` output, write the table "class → field → missing (type / handle / cond / base layout)" into `docs/phase-1/blockers.md`. Sources in order: `data/class-net-field-tables.json`, `data/replayout-cmd-tables.json`, `data/handle-value-matrix.json`, the dump `docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`, the SDK header, the Node peer, the pcap walks (`tests/pcap-golden/lib/rpc_walker.js` semantics).
- [ ] **Step 2: Replication conditions.** `cond` is not in any source (T9 §4). Resolve per field from the UE5.8 engine source defaults (`GetLifetimeReplicatedProps` of `AActor`, `APawn`, `ACharacter`, `APlayerState`, `AGameStateBase`, `AWorldSettings`) for engine fields and from the class dump's `RepNotify`/`LifetimeCondition` flags where present; a Blueprint field with no evidence keeps "no condition" with `source` naming the 197 pcap RPC/field walks that decode with 0 bits left using no condition (Node wrote every field without a condition and was not kicked). The condition only affects which fields the server writes at open; the wire format is the same.
- [ ] **Step 3: Generic `Actor` base layout.** Import the `Actor` RepLayout (root of every class's FClassNetCache order) into `catalog/udp/classes/actor.toml` with handles in the build layer, so the codegen can flatten the super chain (root-first, as `docs/pc-rpc-sequence.md` "Grammar" states).
- [ ] **Step 4: Component classes.** Handles for the replicated component sub-objects the Phase 1 actors carry (`CharacterHelperComponent_C`, `SocialSystemComponent_C`, `ChatArea_Base_C`, the pawn's movement component if replicated) from the class net cache; missing ones from a live UE5CEDumper read (`read_class`) of the running client when Task 2's session is open.
- [ ] **Step 5: Unresolved property types (G-X-01 subset).** For every Phase 1 field of the 8 classes still `unresolved:*`: resolve the array element / enum from `data/rpc-param-types-live.json` or a live read; a field that stays unresolved and is not written by Phase 1 (not set at open, default equals CDO) is marked `phase = 2` with the reason; one that Phase 1 must write is a stop → question to the user.
- [ ] **Step 6: Verify.** Queue run `cargo run -p ro-codegen -- validate` and `cargo run -p ro-codegen -- generate` followed by `cargo run -p ro-codegen -- check`. Expected: validate clean; coverage shows no "type is unresolved" for the 8 classes (the "no codec" line may remain until Task 14 adds the wire forms).
- [ ] **Step 7: Commit** — `feat(catalog): replication data of the phase 1 classes (G-P1-02)`.

### Task 2: G-P1-04 — `InitNpcClinet.NpcType` / `BoxDropType` enums and bit widths (RE, 🧑 client running)

**Rules:** R-PROTO-1, R-PROTO-2 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/pc-rpc-sequence.md` "Sequence" (c2s 1911 `ServerGetNpcClinet` → 1917 `InitNpcClinet`); `data/rpc-param-types-live.json` (live enum/array parameter types); `data/c2s-rpc-registry.json`; `docs/ue5cedumper-ue58-port.md` (what UE5CEDumper can and cannot see on UE 5.8); `docs/brainstorm/authoritative-source-map.md` §9a last bullet (per NPC the client receives name, level, hp/maxHp, npcType, sellingGroup, boxDropType, nation, title)

**Files:**
- Modify: `catalog/udp/rpcs/mmo_player_controller_c.toml` (the two parameters), `catalog/builds/2026-12-04/udp/rpcs.toml` if a value is build specific
- Modify: `docs/phase-1/blockers.md` (section "G-P1-04")

**Interfaces:**
- Produces for Tasks 22 and 35: `NpcType` and `BoxDropType` typed `enum:<EnumName>` with `bits` (a `TEnumAsByte` serializes with the enum's bit count) or `u8` with `source` proving no enum, status `verified`.

- [ ] **Step 1: 🧑 Ask the controller to schedule a short session:** the user starts the client to the login screen with UE5CEDumper attached (no login needed). The read uses only `read_*` tools.
- [ ] **Step 2: Live read.** `read_find_object` for `/Script/RiseOnline.MMOPlayerController:InitNpcClinet` (or the BP override), `read_function_props` → for each `FByteProperty` parameter the `Enum` pointer → `read_object` of that UEnum → name and values; the bit width is `ceil(log2(max value + 1))` per `FByteProperty::NetSerializeItem` (enum present) or 8 (no enum). Cross-check `ClientTravelInternal.TravelType` = `ETravelType`, 2 bits (the proven case of G-X-02) with the same procedure.
- [ ] **Step 3: Catalog.** Set both parameters; the enum must exist in `catalog/enums/` (add it from the dump if missing). Queue run `cargo run -p ro-codegen -- validate` → clean; `... -- check` clean after `generate`.
- [ ] **Step 4: Commit** — `feat(catalog): InitNpcClinet NpcType and BoxDropType (G-P1-04)`.

### Task 3: G-P1-06 — class checksums of the pawn components (RE)

**Rules:** R-PROTO-1, R-PROTO-11 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/network-checksum-resolve.md` (UE5.8 checksum algorithm, `CoreNet.cpp` L76-125; override table verified for 5 classes); `docs/pcap-cross-verification.md` (method: a session without a checksum-mismatch log proves the value); `docs/udp-byte-truth-loop.md` iteration 1 (export flags 0x05 class/archetype, 0x07 level); `docs/pcap-0084-pc-exact-decode.md` ("bHasPackageMapExports = 1 across all opens"); `docs/pc-rpc-sequence.md` "ch=338 verdict" (`BehaviorComponent` whose outer is an NPC actor); `data/static-actor-classes.json`

**Files:**
- Modify: `catalog/builds/2026-12-04/udp/classes.toml` (checksums), `catalog/udp/constants.toml` (remove a build-specific checksum from the base layer if present), `docs/phase-1/blockers.md` ("G-P1-06")

**Interfaces:**
- Produces for Tasks 26, 33, 35: the export checksum (`bHasNetworkChecksum` u32) of every class and archetype the server exports by path in Phase 1 (`BehaviorComponent` vs `CharacterHelperComponent` resolved; `SocialSystemComponent_C`, `CharacterHelperComponent_C`, `ChatArea_Base_C`, `MMOHud_C` and the class objects of the 8 classes), all in the build layer.

- [ ] **Step 1: Resolve the ambiguity.** In the NetGUID export bunches of the capture `zone-20261204-141121-multi` (prototype `data/static-actor-classes.json` and the walker), match each exported path to its checksum; decide whether the checksum attributed to `BehaviorComponent` belongs to the sub-object `CharacterHelperComponent`. Record the evidence (frame numbers, paths) in `blockers.md`.
- [ ] **Step 2: Missing checksums.** From the export bunches of all 8 captured zone sessions; if a class is never exported in a capture, from the client's `UClass` net checksum (UE5CEDumper `read_class` of the running client, Task 2's session).
- [ ] **Step 3: Move to the build layer** (R-PROTO-11): every checksum is a build-specific value with `source` and `status`.
- [ ] **Step 4: Verify** — Queue run `cargo run -p ro-codegen -- validate`, then `generate` + `check`. Expected clean.
- [ ] **Step 5: Commit** — `feat(catalog): class export checksums in the build layer (G-P1-06)`.

### Task 4: G-P1-08 — units and ranges of the Phase 1 fields (RE / research)

**Rules:** R-PROTO-1 (unit and range are required), R-PROTO-2, R-PROTO-10 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/tcp-field-matrix.md` (authoritative TCP layouts with meaning, category and value source per field; generated from `data/tcp-field-matrix.json`); `docs/account-character-store.md` "Field mapping and fail-loud rule" (value source per field) and "Known open items" (0x12); `docs/opcode-examples.md` "0x12 STAT_U32_PAIR" (spam-sent); `docs/rpc-value-matrix.md` + `data/rpc-value-semantics.json` (RPC parameter semantics); `docs/spawn-info-wire-shapes.md` (quantized vectors: unit and precision); `docs/field-taxonomy.md`, `docs/field-taxonomy-matrix.md` (origin category per field; historical, the matrix wins)
- invalid for values (source map §3): `docs/tcp-opcode-reference.md`, `docs/opcodes-group-a..d-*.md`, the layouts of `docs/zone-tcp-protocol-v1.md`

**Files:**
- Modify: the Phase 1 records under `catalog/tcp/opcodes/*.toml`, `catalog/udp/rpcs/*.toml`, `catalog/udp/structs.toml`, `catalog/udp/classes/*.toml` (fields `unit`, `range`)
- Modify: `docs/phase-1/blockers.md` ("G-P1-08"), `docs/phase-1/guessed-values.md`

**Interfaces:**
- Produces: zero `Phase1NotVerified` warnings for unit/range in `ro-codegen validate`, except fields covered by K85 (not sent) and fields with `status = guessed` that are listed in `guessed-values.md`.

- [ ] **Step 1: List the 66 warnings** of `ro-codegen validate` into `blockers.md` grouped by message; mark which ones Phase 1 fills (Tasks 23, 33, 35) and which are K85 / not sent.
- [ ] **Step 2: Resolve per field** in the R-PROTO-2 order. Typical sources: coordinates `uu` (UE units = cm) and yaw in degrees from the SDK types (`FVector`, `FRotator`), HP/MP counts, time fields from `FDateTime` ticks (100 ns since 0001-01-01) or Unix seconds by the client handler that reads them, percentages from the DataTable columns they mirror. The range is the type's range unless the client clamps (cite the handler address).
- [ ] **Step 3: Login burst 0x12.** The prototype sends 0x12 ×10 with captured values (205, 0) whose meaning contradicts the matrix name `ITEM_WEIGHT_UPDATE` (prototype `docs/account-character-store.md` "Known open items"). Resolve what the fields mean; if they cannot be derived from character state, 0x12 is not sent in Phase 1 unless the client needs it (the capture order shows whether the client waits for it) → a question for the user with the evidence.
- [ ] **Step 3b: Frame type per s2c TCP message (K94 P3).** For every s2c opcode/sub Phase 1 sends, catalog the frame type (`cipher`, `plain`, `compressed`) as a build-layer fact with `source` (capture frames; `catalog/tcp/facts.toml` `tcp.frame.type_plain`: server broadcasts are plain; prototype `docs/opcode-examples.md`: 0x29, 0x08, 0x05, 0x02 travel as type 1). Consumed by Tasks 18 and 23.
- [ ] **Step 3c: Speed modifier data (K96).** Extract and catalog every client source of a movement-speed change with unit and range: the MAGIC speed effect types (`content.magic_type_*` columns that change speed, e.g. `MAGIC_TYPE4`; datatable notes `docs/datatable-findings/MAGIC_TYPE4.md`), item and set bonuses that change speed (`content.item`, `content.item_set*`, bonus tables), mount speed (`content.mount` / `MountInfoServerDT.Speed`), run/walk mode, and the peer's results (`.superpowers/sdd/phase-1/peer-re-results.md`, `peer-re-character-creation.md`); write one table "modifier source → content column → unit (absolute uu/s or percent) → stacking rule (if known) → phase that wires it" into `docs/phase-1/blockers.md` ("K96 speed modifiers"). A modifier whose unit or stacking is not derivable is `guessed` (register) or a question to the user. Task 36 consumes the table.
- [ ] **Step 4: Verify** — Queue run `cargo run -p ro-codegen -- validate`: no unit/range warning outside the listed exceptions; `generate` + `check` clean.
- [ ] **Step 5: Commit** — `feat(catalog): units and ranges of the phase 1 fields (G-P1-08)`.

### Task 5: G-P1-10 — side-service ports 8435 (subevent / lucky draw), 3492 (game events) and clan 8084 (peer research, no recording, K93)

**Rules:** R-PROTO-2, R-PROTO-10, R-PROC-6, R-ARCH-9 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/auxiliary-sockets.md` §1, §3.4 (LuckyDraw / SubEvent 8435), §5, §6; `docs/client-login-response-shape.md` "All URL Paths Found" (game-events is `http://…:3492`, subevent `https://…:8435`, clan also lists `:8084`); `docs/pcap-all-ports-inventory.md` §B.4–B.5 (side channels not seen on the wire in those pcaps; an unidentified WSS backend); `docs/network-architecture.md` §2–3 (domains, Engine.IO configuration and heartbeat); Node code `server/index.js:214-222` and `server/components/*-socket-server.js` (listeners and payloads); peer research `C:
izeonline.superpowerssddphase-1peer-re-results.md` "Item 5"

**Files:**
- Create: `docs/phase-1/side-services.md`; Modify: `catalog/socketio/facts.toml` (ports and connection facts), `docs/phase-1/guessed-values.md`, `docs/README.md`

**Interfaces:**
- Produces for Tasks 15 and 27: for 8435, 3492 and clan 8084: whether the client connects at login or in game, transport (Socket.IO version / plain WS / WSS), TLS or not (K94 P11: 3492 without TLS), host name, handshake query keys, the events in both directions and what the server must answer so the client logs no error. No recording is made (K93): every fact comes from the peer research and the Node prototype; a payload taken from the prototype is `status = guessed` with a register line (K94 P11).

- [ ] **Step 1: Peer research.** Read `C:
izeonline.superpowerssddphase-1peer-re-results.md` "Item 5" (5A port 8435, 5B port 3492) and the Node listeners (`server/index.js`, `*-socket-server.js`, read-only); ask the Node peer only what is still open (clan `:8084`: what listens there, whether the client connects). Record each answer with its evidence in `side-services.md`.
- [ ] **Step 2: Decide** (K93, K94 P11): 8435 and clan 8084 are bound with TLS like the other side services; 3492 is bound without TLS; the events and payloads follow the Node prototype, cataloged as `guessed` with a line each in `guessed-values.md` ("how to observe": a later capture). A port the client provably never opens in Phase 1 flows stays unbound with the evidence written down (K22 is satisfied: no error). What cannot be derived is a question to the user (controller, AskUserQuestion).
- [ ] **Step 3: Commit** — `docs(phase-1): side-service ports 8435, 3492 and 8084 (G-P1-10)`.

### Task 6: Level-1 values from client RE (K93; G-P1-13, G-P1-14 and the Phase 1 values of Tasks 20, 23, 36)

**Rules:** K33, K37, K45, K93, K96, R-PROTO-2, R-PROTO-10, R-SEC-1 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- peer research `C:
izeonline.superpowerssddphase-1peer-re-character-creation.md` (A0–A8)
- prototype `data/character-creation-rules.json`, `data/character-initial-values.json` (`formulas`, `perClass`, `unresolved`); `docs/account-character-store.md` "Creation" items 1–7; `docs/gm-features.md` §1 (a new account is authority 1); datatable notes `docs/datatable-findings/{CLASS_COEFFICIENT,LEVEL_UP,SelectRaceTemplateDT,CharacterBaseBody}.md`; `docs/ue5cedumper-ue58-port.md` (live-read limits); the class dump `docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` and the SDK header (movement component defaults)

**Files:**
- Create: `docs/phase-1/character-values.md` (replaces the dropped `observation-2026-12.md`); Modify: `docs/phase-1/guessed-values.md`, the affected `catalog/*/facts.toml`, content override proposals for `content.class_start` (K52; applied by Task 20; no import change here)

**Interfaces:**
- Produces for Tasks 20, 23, 36 and 40: per race/class/appearance choice the level-1 values (stats, HP/MP, gold, items, skill bar, start position) with their client source (DataTable row, Blueprint offset, dump record); the pawn's base movement speeds per mode (walk, run) for Task 36; every value `verified` from the client or `guessed` with a register line. No official-server session is run (K93).

- [ ] **Step 1: Consume the peer research.** Read `C:
izeonline.superpowerssddphase-1peer-re-character-creation.md` (A0–A8: identity space, the `/create-character` body, `classid` → stored class, level-1 stats and HP/MP per class, appearance → wire fields, DataTables read, "still needs live" list) together with `data/character-creation-rules.json` and `data/character-initial-values.json`. If the file is not there yet, the controller asks the peer for it before the task starts.
- [ ] **Step 2: Values per class.** For Warrior, Rogue, Mage and Priest (Kurian not creatable, K45) write the level-1 values and their derivation (the HP/MP formula of `docs/account-character-store.md` "Creation" item 4, the class coefficients, the DataTables the creation Blueprints read) into `character-values.md`; a value that depends on race or appearance is listed per choice. Every value that confirms or corrects a guessed `content.class_start` value becomes an override proposal (K52).
- [ ] **Step 3: Name rule.** The rule is the user's (K91 item 4, K93, amended by K97): ASCII letters, digits and underscore (`^[A-Za-z0-9_]{3,20}$`, the table CHECK), final, not guessed. Record that the client checks length only (peer research A2 "Name validation found?").
- [ ] **Step 4: Movement speed base (K93, K96).** The pawn's base speeds per movement mode (walk, run) from the movement component defaults of `ModularPlayerCharacter_C` (class dump / SDK first; a live UE5CEDumper `read_class`/`read_movement` in Task 2's client session if the dump has no default). Catalog them as facts with `source`; they are the base of the effective speed of Task 36. Mount speeds come from `content.mount`; the other speed modifiers are extracted in Task 4 (Step 3c, K96).
- [ ] **Step 5: Open items.** Everything the client cannot answer (the peer's A8 list) is a question to the user through the controller (K93), batched (K49); the answers go into `character-values.md` and the register.
- [ ] **Step 6: Commit** — `docs(phase-1): level-1 character values and movement base from client RE (K93)`.

---

## Wave 0 — infrastructure (parallel with the blockers)

### Task 7: Login HTTP API catalog, codegen and golden fixture

**Rules:** R-PROTO-1, R-PROTO-4, R-PROTO-8, R-SEC-1, R-TEST-3 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/mmoinstance-and-playerstate-login-flow.md` §1 (`/login` request body: `username`, `password`, `ticket`, `mac`, `motherboard`), §3 (`/servers` parser: `results` wrappers at both levels, required vs defaulted keys), §4 (`/login` parser: `status` compared to "Logged in!", `type` "Multi", keys read without a null guard), §6 (empty-token check), §7 checklist (`lastVersion` must match the client build tag); `docs/PROTOCOL-SPEC.md` §2.1–2.4 (the emulator's shapes and JWT claims: behaviour reference, it disagrees with §4 on `status`/`type`, the official body decides); `docs/client-login-response-shape.md`; `docs/successful-flow/02-step-login-to-server-select.md` … `04-step-zone-connect-tcp.md` (call order); `docs/server-list-gate.md`; `docs/post-login-flow-live-findings.md` (`Authorization` header = `sessionkey`); `docs/account-character-store.md` "Login API" (`/characters` fields, per-character JWT, refusal text); `docs/token2-verification-analysis.md` (token2/token3 not checked in native code)
- secret-bearing (cite by section, never copy a value): `docs/login-fake-state.md`, `docs/status-progress.md` (captured token values), `login-cache/*.json` (one official `/login` response, input of the sanitizer only)

**Files:**
- Create: `catalog/http/endpoints.toml`; Modify: `catalog/schema.json`
- Create: `tools/ro-codegen/src/model/http.rs`, `tools/ro-codegen/src/gen/http.rs`; Modify: `tools/ro-codegen/src/{model/mod.rs, gen/mod.rs, load.rs, validate/*}`
- Generated: `crates/ro-protocol/src/generated/http.rs`, `docs/protocol/http.md`
- Create: `tools/ro-pcap/src/http.rs` (subcommand `convert-http`); Generated fixture: `tests/golden/2026-12-04/http.jsonl` (+ `[http]` in `fixtures.toml`)
- Test: `tools/ro-codegen/tests/http.rs` (quick), `crates/ro-protocol/tests/http_golden.rs` (golden)

**Interfaces:**
- Produces (`ro_protocol::http`): one `serde` struct per request and per response body: `CheckResponse`, `PreLoginRequest`/`PreLoginResponse`, `LoginRequest`/`LoginResponse`, `ServersResponse` (wrapping `{ "servers": { "results": [...] } }` per prototype `docs/mmoinstance-and-playerstate-login-flow.md` §7; its §3 recommends a bare `{ "results": [...] }`, so the official body decides), `CharactersRequest`/`CharactersResponse`/`CharacterListEntry`, `CreateCharacterRequest`/`CreateCharacterResponse`, `SelectCharacterRequest`/`SelectCharacterResponse`, `LogoutRequest`/`LogoutResponse`, `ErrorEnvelope { error_code: String, error_message: String }` (wire keys `errorCode`, `errorMessage`), and `pub const ENDPOINTS: &[(Method, &str)]`. Field names keep the wire spelling through `#[serde(rename)]`; ids that arrive as string or number deserialize through a lenient generated type (`StringOrNumber`) because the client sends both (socketio-spike note).

- [ ] **Step 1: Catalog the shapes.** One `[[endpoint]]` per route with `method`, `path`, `request`/`response` field lists (name, wire name, type, meaning, unit/range, `source`, `status`). Sources: official responses in `C:/riseonlinepoc/login-cache/*.json` (read-only), `docs/pcap-all-ports-inventory.md` §B.3, `docs/mmoinstance-and-playerstate-login-flow.md`, `docs/client-login-response-shape.md`, `server/components/login-http-api.js` (behavior reference only), `catalog/http/facts.toml`. Routes: `GET /check`, `POST /pre-login`, `POST /login`, `GET|POST /servers`, `GET|POST /characters`, `POST /create-character`, `POST /select-character`, `POST /logout`. A response key whose meaning is unknown is R-PROTO-2: if the client needs it (it is in every official response) and the meaning cannot be found, stop → question.
- [ ] **Step 2: Write the codegen tests** (`tools/ro-codegen/tests/http.rs`):

```rust
#[test] fn endpoint_without_source_is_rejected() { /* fixture catalog → LoadError::Parse */ }
#[test] fn duplicate_route_is_a_validation_error() { /* POST /login twice → ValidationError::DuplicateRoute */ }
#[test] fn generated_http_types_snapshot() { insta::assert_snapshot!(generate_to_string(&mini_http()).rust["http.rs"]); }
```

- [ ] **Step 3: Queue run** `cargo nextest run -p ro-codegen --test http` → red (model missing). Implement model, loader, validation, generator. Queue run again → green; then queue run `cargo run -p ro-codegen -- generate` and `-- check` → clean.
- [ ] **Step 4: Golden fixture.** `ro-pcap convert-http --input C:/riseonlinepoc/login-cache --out tests/golden/2026-12-04` writes one record per official request/response body (the cache holds one official `/login` response, `login-cache/<account>_*.json`; see the plan-sources report for the other routes) with the Phase 0 sanitizer (JWTs, session keys, hashes, account names, ids replaced length- and class-preserving; never reads `captures/session-keys-*`). Test `crates/ro-protocol/tests/http_golden.rs`:

```rust
#[test] fn every_official_http_body_deserializes_and_reserializes_key_equal() {
    let fx = load_fixture("2026-12-04", "http"); let mut ok = 0;
    for r in &fx.records { let v: serde_json::Value = serde_json::from_str(&r["body"]).unwrap();
        let typed = decode_http_body(r["route"], r["dir"], &v).unwrap();          // generated dispatcher
        assert_eq!(serde_json::to_value(&typed).unwrap(), v, "{}", r["source_ref"]); ok += 1; }
    assert_non_vacuous(ok, &fx);
}
#[test] fn malformed_login_body_is_an_error_not_a_panic() { /* {"username": 5}, missing password, 1 MB string → Err */ }
```

- [ ] **Step 4b: `/login` value sources (K94 P2).** In `endpoints.toml` give every `/login` response key a meaning and a source: `lastVersion` = the client build tag from the build layer (`catalog/builds/2026-12-04/`; a mismatch shows "Your game files version is not correct."), `ip` = the accepted socket's peer address and port, `security`, `token2`, `token3` with their meaning (prototype `docs/token2-verification-analysis.md`, login-flow doc §4/§6). If a client check reads `token2`/`token3`, stop → question to the user (K94); if none does, they are sent empty or generated per K85 with a register line.
- Note (K94 P1, deferred): the golden fixture compares only the official `/login` body (the one in `login-cache/`); per-route official samples for the other routes are not added now. They are a gap-list item (Task 39) revisited in the final verification phase or when the user asks.
- [ ] **Step 5: Queue run** `cargo nextest run -p ro-protocol --test http_golden` → green; register the binaries (http: quick; http_golden: golden). **Queue affected** → green.
- [ ] **Step 6: Commit** — `feat(catalog): login HTTP API shapes, codegen and golden bodies`.

### Task 8: UDP packet-layer catalog — stateless handshake, packet header, notify, bunch

**Rules:** R-PROTO-1, R-PROTO-4, R-PROTO-5, R-PROTO-11 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/udp-protocol-constants.md` §1 (handshake header fields with UE5.8 file:line), `docs/udp-nmt-bunch-format.md` §1, `docs/zone-udp-handshake.md` (handshake v4 fields, secret rotation, random tail), `docs/pcap-udp-handshake-SOLVED.md`, `docs/pcap-udp-byte-truth.md` "Common packet header", `docs/pcap-0084-all-bunches.md` "Packet header (bits 0..97)", `docs/nmt-wire-formats.md`, `docs/ue5-two-termination-bits-BREAKTHROUGH.md` (UNetConnection and PacketHandler each write a termination bit; `ZeroLastByte`), `docs/pc-rpc-sequence.md` "iter-61" (history word count of a reset header is 8, ack-history bit k means AckedSeq − k, `KeepAliveTime` 0.2 s)

**Files:**
- Create: `catalog/udp/packet.toml`; Modify: `catalog/udp/facts.toml`, `catalog/schema.json`
- Create: `tools/ro-codegen/src/model/packet.rs`, `tools/ro-codegen/src/gen/packet.rs`; Modify: `tools/ro-codegen/src/{model/mod.rs, gen/mod.rs, load.rs}`
- Generated: `crates/ro-protocol/src/generated/packet.rs`, `docs/protocol/packet.md`
- Test: `tools/ro-codegen/tests/packet.rs` (quick), `crates/ro-protocol/tests/packet_codec.rs` (quick)

**Interfaces:**
- Produces (`ro_protocol::packet`): constants and bit-level codecs over `ro_bitstream`:
  - `HandshakePacket` (`StatelessConnectHandlerComponent`: `bHandshakePacket`, `bRestartHandshake`, packet type `EHandshakePacketType`, `HandshakeVersion` (min 3, current 4), `NetworkVersion`, `NetworkFeatures`, secret id, timestamp, cookie (20 bytes), origin cookie, random padding) with `encode`/`decode`;
  - `PacketHeader` (packed `FNetPacketNotify` header: seq, acked seq, history word count, history words; `bHasPacketInfoPayload`, jitter clock, `bHasServerFrameTime`, frame time);
  - `BunchHeader` (control, open, close, close reason, is-replication-paused, reliable, channel index (packed), has package map exports, has must-be-mapped GUIDs, partial / initial / final, channel name (`FName` for open), ch sequence, bunch data bits);
  - constants `MAX_PACKET_BYTES = 1024` (prototype finding, `docs/live-kick-investigation.md`), `SEQUENCE_BITS`, `HISTORY_WINDOW = 256`, `MAX_CHANNELS`, `NETWORK_VERSION` (build layer), each with `source`.
- Values come from `docs/udp-protocol-constants.md`, `docs/udp-nmt-bunch-format.md`, `docs/zone-udp-handshake.md`, the UE5.8 engine source and the NMT corpus; NetworkVersion `0xf30096dd` belongs to the build layer.

- [ ] **Step 1: Catalog** the four records with field order, bit widths, meaning, unit, range, `source`, `status`. Also the facts `udp.keepalive_ms` (200, `BaseEngine.ini` `KeepAliveTime` 0.2 s; pcap: 1,176 of 2,663 s2c datagrams carry no bunch, prototype `docs/pc-rpc-sequence.md` "iter-61") and the history-word count of a reset header (8, `FNetPacketNotify`; not 16) (K94 P12; consumed by Tasks 25 and 30).
- [ ] **Step 2: Write the tests** (`crates/ro-protocol/tests/packet_codec.rs`):

```rust
#[test] fn packet_header_roundtrips_for_all_history_sizes() { /* proptest: seq, ack, history 1..=8 words → encode/decode equal */ }
#[test] fn bunch_header_open_with_channel_name_roundtrips() { }
#[test] fn handshake_challenge_has_the_catalog_bit_size() { /* HANDSHAKE_PACKET_SIZE_BITS 307 incl. base 82 per the doc */ }
#[test] fn truncated_headers_are_errors_not_panics() { /* every prefix length → Err(DecodeError::..) */ }
```

- [ ] **Step 3: Queue run** `cargo nextest run -p ro-codegen --test packet` and `-p ro-protocol --test packet_codec` → red → implement model + generator → green; `generate` + `check` clean. Golden comparison against captured packets is added in Task 17/25.
- [ ] **Step 4: Register binaries (quick); Queue affected → green.**
- [ ] **Step 5: Commit** — `feat(catalog): UDP packet layer (stateless handshake, notify header, bunch header)`.

### Task 9: `ro-net-tcp` framing

**Rules:** R-PROTO-5, R-PROTO-7, R-RUST-7 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/ghidra-zone-protocol.md` §1 (native send path `FUN_1456CA3A0`: frame fields in write order), `docs/pcap-c2s-parser-spec.md` §A.1 (framing), `docs/pcap-tcp-byte-truth.md` header (high-byte "opcodes" seen in one capture are cipher-resync noise, not frames), `docs/successful-flow/00-overview.md` "Zone TCP binary protocol (STX/ETX framing)"; `docs/zone-tcp-protocol-v1.md` is superseded (historical only)

**Files:**
- Create: `crates/ro-net-tcp/{Cargo.toml, src/lib.rs, src/frame.rs}`; Delete: `crates/ro-net-tcp/.gitkeep`; Modify: root `Cargo.toml`
- Test: `crates/ro-net-tcp/tests/framing.rs` (quick), `crates/ro-net-tcp/tests/framing_golden.rs` (golden)

**Interfaces:**
- Produces:
  - `pub enum FrameType { Cipher, Plain }` (values from `facts::TCP_FRAME_TYPE_CIPHER/PLAIN`)
  - `pub struct Frame { pub frame_type: FrameType, pub payload: bytes::Bytes }` (payload = opcode + body)
  - `pub struct FrameCodec { max_payload_len: u16 }` implementing `tokio_util::codec::Decoder<Item = Frame, Error = FrameError>` and `Encoder<Frame>`
  - `pub enum FrameError { BadStx { found: [u8; 2] }, BadEtx { found: [u8; 2] }, UnknownType(u8), TooLong { len: u16, max: u16 }, Io(std::io::Error) }`
  - STX/ETX bytes, length type and scope come from the generated facts (`tcp.frame.*`), never literals.

- [ ] **Step 1: Write the tests** (`framing.rs`):

```rust
#[test] fn frame_split_at_every_byte_boundary_decodes_once() {                      // Review Focus 4
    let wire = encode_all(&[frame(Cipher, b"\x01abc"), frame(Plain, b"\x04xyz")]);
    for cut in 0..wire.len() { let frames = decode_in_two_reads(&wire, cut); assert_eq!(frames.len(), 2); } }
#[test] fn coalesced_frames_in_one_read_decode_in_order() { }
#[test] fn bytes_before_stx_are_a_framing_error() { assert!(matches!(decode(b"\x00\x74\x19..."), Err(FrameError::BadStx { .. }))); }
#[test] fn wrong_etx_is_an_error() { }
#[test] fn length_above_limit_is_refused_before_allocation() { /* len 0xFFFF with max 8192 → TooLong, buffer not reserved */ }
#[test] fn unknown_type_byte_is_an_error() { }
```

`framing_golden.rs`: every record of `tcp-frames.jsonl` wrapped with its direction's frame type and re-split from a byte stream yields the same payloads; `assert_non_vacuous`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-net-tcp --test framing` → red. Implement. Queue run `framing` and `framing_golden` → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(net-tcp): STX/len/type/ETX frame codec`.

### Task 10: `ro-net-tcp` cipher and the 0x78 nonce frame

**Rules:** R-PROTO-5, R-PROTO-9, R-SEC-1 (K47), R-ARCH-8, R-TEST-3 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/cipher-SOLVED.md` "TL;DR" (mixer; no inter-packet state, the boost resets per packet), "Ghidra reference", "Init state layout", "NONCE SOURCE — SOLVED" (0x78 body layout); `docs/cipher-reverse-engineering.md` (call chain); `docs/full-proxy-capture-and-key-extraction.md` §2.2–2.4 (cipher context, login sub-tunnel); `docs/opcode-examples.md` "0x78 LOGIN_SUB_TUNNEL"; `docs/brainstorm/authoritative-source-map.md` §3 cipher row
- secret-bearing: the "Verified plaintext" block of `docs/cipher-SOLVED.md` holds a captured session's login string (session key, hashes): never copy it into vectors, tests or docs

**Files:**
- Create: `crates/ro-net-tcp/src/{cipher.rs, nonce.rs}`
- Modify: `tools/node-vectors/export.mjs`, `tools/node-vectors/README.md`; Generated: `tests/golden/2026-12-04/vectors/tcp-cipher.json`
- Test: `crates/ro-net-tcp/tests/cipher.rs` (quick), `crates/ro-net-tcp/tests/cipher_vectors.rs` (golden)

**Interfaces:**
- Produces:
  - `pub struct CipherKey([u8; KEY_LEN])` built once by `CipherKey::from_facts()` (MD5 of `tcp.cipher.key_md5_input`, lower-case hex ASCII, `tcp.cipher.key_form`)
  - `pub struct Nonce([u8; NONCE_LEN])` with `Nonce::generate(rng: &mut impl rand::RngCore) -> Nonce` (charset `tcp.cipher.nonce_charset`)
  - `pub struct SessionCipher { table: [u8; TABLE_LEN] }` with `SessionCipher::new(key: &CipherKey, nonce: &Nonce)` and `pub fn apply(&self, payload: &mut [u8])` (same operation both ways; per-frame state, `tcp.cipher.state_scope = frame`)
  - `pub fn nonce_frame(nonce: &Nonce) -> Frame` and `pub fn read_nonce_frame(frame: &Frame) -> Result<Nonce, CipherError>` (fixed key/nonce of the nonce frame, layout `opcode-reserved-u16le-len-nonce`, `reserved_1` from facts)
- The formula is the one documented in `catalog/tcp/facts.toml` above `tcp.cipher.key_md5_input`.

- [ ] **Step 1: Oracle vectors.** Extend `export.mjs` to load the prototype cipher (top of `server/components/zone-tcp-server.js`, read-only) and write `vectors/tcp-cipher.json`: for synthetic nonces (seeded, upper-alphanumeric) and every plaintext payload of the sanitized `tcp-frames.jsonl` (no capture nonce is used: they are sanitized), the ciphertext; plus 20 nonce frames. Print the count.
- [ ] **Step 2: Write the tests:**

```rust
#[test] fn apply_twice_is_identity() { /* proptest over payload and nonce */ }
#[test] fn key_is_the_lowercase_hex_md5_of_the_fact() { assert_eq!(CipherKey::from_facts().as_bytes().len(), 32); }
#[test] fn nonce_frame_roundtrips_and_has_reserved_byte_from_facts() { }
#[test] fn nonce_frame_with_bad_length_is_an_error() { }
// cipher_vectors.rs (golden)
#[test] fn cipher_matches_every_node_vector() { /* count >= vector min, assert_non_vacuous */ }
```

- [ ] **Step 3: Queue run** `node tools/node-vectors/export.mjs` (writes the vector file) then `cargo nextest run -p ro-net-tcp --test cipher --test cipher_vectors` → red → implement → green.
- [ ] **Step 4: Register binaries; Queue affected → green.**
- [ ] **Step 5: Commit** — `feat(net-tcp): XOR keytab cipher and nonce frame, Node oracle vectors`.

### Task 11: `ro-content` — static content loaded at boot

**Rules:** R-ARCH-3 (arc-swap, read once per tick), R-DATA-3 (K81 `query_as!`), R-RUST-4 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- `docs/brainstorm/authoritative-source-map.md` §1 (zone list `server/core/zone-manager.js`: 28 zones with umap paths), §9a (world-map POIs), §9c (MonsterInfoDb: the id is the row key, `SSID` unused); prototype `docs/monster-info.md`, `docs/worldmap-pois.md`; `docs/account-character-store.md` "Creation" item 7 (start location per nation)

**Files:**
- Create: `crates/ro-content/{Cargo.toml, src/lib.rs, src/load.rs, src/snapshot.rs, src/character.rs, src/zone.rs, src/npc.rs}`; Delete `.gitkeep`; Modify root `Cargo.toml`, `.sqlx/` (regenerated through the queue: `scripts/sqlx-prepare.ps1`)
- Modify: `crates/ro-util/src/ids.rs`; Create: `crates/ro-util/src/credential.rs`
- Test: `crates/ro-content/tests/load.rs` (db)

**Interfaces:**
- Produces:
  - `pub struct Content { pub classes: ClassTable, pub levels: LevelTable, pub zones: ZoneTable, pub npcs: NpcTable, pub items: ItemTable, pub appearance: AppearanceTable, pub build: ClientBuild }`
  - `pub async fn load_content(pool: &PgPool) -> Result<Content, ContentError>` (one transaction, `REPEATABLE READ`)
  - `pub struct ContentHandle(arc_swap::ArcSwap<Content>)` with `pub fn snapshot(&self) -> Arc<Content>` and `pub fn replace(&self, new: Content)`
  - `ClassTable::start(race: Race, class: PlayerClass) -> Option<&ClassStart>` (from `content.class_start`), `ClassTable::coefficient(class) -> Option<&ClassCoefficient>`, `LevelTable::exp_for(level) -> Option<Exp>`
  - `ZoneTable::definition(zone_id: ZoneId) -> Option<&ZoneDefinition>`, `ZoneTable::default_level(zone_id) -> Option<&ZoneLevel>` (`zone_map` with `is_default`), `ZoneTable::start_point(level_path, nation) -> Option<&StartPoint>` (`map_start_point`)
  - `NpcTable::template(npc_id) -> Option<&NpcTemplate>`; `ItemTable::item(item_id) -> Option<&Item>` (only what create/select needs); `AppearanceTable` (`race_appearance_option`, `race_tattoo_option`, `morph_slider_limit`)
  - Newtypes in `ro-util::ids`: `ZoneId(i32)`, `NpcId(i32)`, `ItemId(i32)`, `Exp(i64)`, `Gold(i64)` (extend `crates/ro-util/src/ids.rs`), and the credential newtypes `SessionKey(String)` and `GuidHash(String)` in a new `crates/ro-util/src/credential.rs` (their `Debug`/`Display` print only the kind and a 4-character prefix, R-SEC-1). They are here, in the bottom crate, because `ro-login` and `ro-game` both use them and must not depend on each other (R-ARCH-5).
- Every loaded column keeps its `*_status` sibling where the table has one (`stat_status`, `vital_status`), so callers can list guessed values.

- [ ] **Step 1: Write the tests** (`load.rs`, against `TestDb::migrated` plus the import of the real snapshot groups 14a/14b/14f/14g; the test fails without `RO_TEST_DB_URL`):

```rust
#[tokio::test] async fn dorion_zone_has_a_default_level_and_start_points_for_both_nations() {
    let c = load_content(&imported().await).await.unwrap();
    assert_eq!(c.zones.default_level(ZoneId(7000)).unwrap().level_path, "/Game/Maps/Dorion/L_Dorion");
    for n in [Nation::Karus, Nation::Elmorad] { assert!(c.zones.start_point("/Game/Maps/Dorion/L_Dorion", n).is_some()); } }
#[tokio::test] async fn class_start_row_matches_the_document_sample() { /* race 8 → class 106, 70/70/60/50/40, HP 41, SP 21 (tables/class_start.md §6) */ }
#[tokio::test] async fn snapshot_after_replace_sees_the_new_content_and_old_arcs_stay_valid() { }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-content --test load` → red → implement → green. Queue run `powershell -File scripts/sqlx-prepare.ps1` to refresh `.sqlx/`.
- [ ] **Step 3: Register binary (db); Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(content): load class, level, zone, NPC, item and appearance content at boot`.

### Task 12: `ro-db` account and character repositories, password hashing

**Rules:** R-DATA-3 (K81), R-ARCH-7, R-RUST-3, R-RUST-6 (argon2 off the runtime), R-SEC-1 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/account-character-store.md` "Schema", "Login API" (the emulator's user-name rule `[A-Za-z0-9_.-]{3,32}` is its own, not official), "Creation" item 8 (ids); `docs/gm-features.md` §1–3 (authority is per account: 0 GM, 1 player, 250 limited GM; repo `docs/data/tables/account.md` decision 2)
- inspiration (HDKO, not evidence): `core/db/IAuthRepository.h`, `core/db/ICharacterRepository.h` (repository split, default bodies for fakes), `core/db/odbc/OdbcRepository_Auth.cpp:72-125` (auto-register writes the account in one transaction), `core/db/AsyncDbExecutor.h` (writes off the I/O threads)

**Files:**
- Create: `crates/ro-db/src/password.rs`, `crates/ro-db/src/repo/{mod.rs, account.rs, character.rs, memory.rs}`; Modify: `crates/ro-db/src/lib.rs`, `crates/ro-db/Cargo.toml`, `.sqlx/`
- Test: `crates/ro-db/tests/repo_account.rs`, `crates/ro-db/tests/repo_character.rs` (db), `crates/ro-db/tests/repo_memory.rs` (quick)

**Interfaces:**
- Produces:
  - `pub trait AccountRepo: Send + Sync { async fn find_by_login(&self, login: &str) -> Result<Option<AccountRow>, DbError>; async fn create(&self, login: &str, password_hash: &PasswordHash) -> Result<AccountRow, CreateAccountError>; async fn touch_login(&self, id: AccountId, at: jiff::Timestamp) -> Result<(), DbError>; }` (`CreateAccountError::NameTaken` on the case-insensitive unique index)
  - `pub trait CharacterRepo: Send + Sync { async fn list(&self, account: AccountId) -> Result<Vec<CharacterRow>, DbError>; async fn create(&self, new: &NewCharacter) -> Result<CharacterRow, CreateCharacterError>; async fn load(&self, id: CharacterId) -> Result<Option<CharacterRow>, DbError>; async fn save_snapshot(&self, s: &CharacterSnapshot) -> Result<(), DbError>; }` (`CreateCharacterError::{NameTaken, SlotTaken, NationMismatch}` from the constraints)
  - `pub struct PasswordHash(String)` (must start with `$argon2id$`, the table CHECK) and `pub async fn hash_password(pw: &str, limiter: &tokio::sync::Semaphore) -> Result<PasswordHash, PasswordError>` / `verify_password(pw: &str, hash: &PasswordHash, limiter: &Semaphore) -> Result<bool, PasswordError>` in `crates/ro-db/src/password.rs`, both through `spawn_blocking` behind the semaphore (spec §6.4). Parameters: Argon2id defaults of the `argon2` crate (RFC 9106 second recommendation) — our design choice, listed in `guessed-values.md` as "server design".
  - `CharacterSnapshot { id, zone_id, position: glam::Vec3 → stored as the integer columns, rotation_yaw, level, experience, health, mana, gold, appearance: Appearance, game_total_seconds, logged_out_at }`
  - `MemAccountRepo`, `MemCharacterRepo` (in-memory stubs, spec §11.4) with the same uniqueness rules.
  - `AccountRow` carries `authority` (`game.account.authority`, default 1; K94 P4, repo `docs/data/tables/account.md` decision 2); test `new_account_has_player_authority`.

- [ ] **Step 1: Write the tests:**

```rust
#[tokio::test] async fn login_names_are_unique_without_regard_to_case() { /* "Ali" then "ali" → NameTaken */ }
#[tokio::test] async fn readable_password_cannot_be_stored() { /* PasswordHash::new("plain") → Err */ }
#[tokio::test] async fn character_name_taken_is_reported_not_a_db_error() { }
#[tokio::test] async fn snapshot_roundtrips_zone_position_and_appearance() { }
#[tokio::test] async fn deleted_character_frees_its_name() { /* K68 */ }
#[test] fn memory_repos_follow_the_same_uniqueness_rules() { }
#[tokio::test] async fn hashing_runs_off_the_runtime_and_is_bounded() { /* 8 concurrent hashes with a 2-permit semaphore never run 3 at once */ }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-db --test repo_account --test repo_character --test repo_memory` → red → implement (`query!`/`query_as!` only) → green; sqlx prepare through the queue.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(db): account and character repositories, Argon2id hashing` (reason for the `argon2` dependency in the message).

### Task 13: `ro-game` instance tick skeleton

**Rules:** R-ARCH-1, R-ARCH-2, R-ARCH-3, R-ARCH-8, R-ARCH-10, R-RUST-8 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/iter-17-emission-scheduler.md` (Node's 50 ms emission scheduler: behaviour reference), `docs/timing-audit.md` (a reply to a client request leaves in the same cycle, never delayed)
- inspiration (HDKO, not evidence): `docs/server/AiTick-threading.md` (one cadence owner, one task per map, events merged in a fixed order after the join, zero-player fast path), `game/unit/TickContext.h` (the entity decides, the container fans the packets out afterwards), `docs/server/Cadences.md` (edge-triggered jobs; a stalled tick does not fire catch-up bursts), `game/world/World.h` header (World → Map per instance, player index)

**Files:**
- Create: `crates/ro-game/{Cargo.toml, src/lib.rs, src/effect.rs, src/unit.rs, src/violation.rs, src/nav.rs, src/instance/{mod.rs, tick.rs, input.rs, supervisor.rs, metrics.rs}}`; Delete `.gitkeep`; Modify root `Cargo.toml`
- Test: `crates/ro-game/tests/tick.rs` (quick)

**Interfaces:**
- Produces:
  - `pub struct InstanceId(pub u32)` (in `ro_game::instance`; nothing outside `ro-game` needs it)
  - `pub enum InstanceInput { PlayerLeave { character: CharacterId, reason: LeaveReason }, Tcp { character: CharacterId, msg: ro_protocol::TcpMessage }, Udp { character: CharacterId, datagram: bytes::Bytes }, Shutdown }` with `LeaveReason::{Logout, Disconnected, Replaced, InstanceShutdown}`; Task 31 adds `PlayerJoin(Box<PlayerJoin>)` (connection halves + admission) and the UDP connection handover
  - `pub enum Effect { MoveTo { unit: UnitRef, position: glam::Vec3, yaw_deg: f32 }, RejectMove { unit: UnitRef, violation: Violation }, Despawn { unit: UnitRef } }` — later tasks add variants (sends, saves); an `Effect` is applied only in `apply`
  - `pub struct Unit { pub position: glam::Vec3, pub yaw_deg: f32, pub health: i32, pub max_health: i32, pub mana: i32, pub max_mana: i32, ... }`, `pub enum UnitRef { Player(PlayerId) }`, `pub trait AsUnit`
  - `pub struct Instance` with `pub fn tick(&mut self, now: std::time::Instant)` running `input → compute → apply → persist → replicate`; no `async fn` in `instance/tick.rs`
  - `pub fn spawn_instance(id: InstanceId, def: InstanceDef, deps: InstanceDeps) -> InstanceHandle` (tokio task, `interval` with `MissedTickBehavior::Skip`, rate `tick_hz` from config: **30 Hz** per K91, guessed → register) and `InstanceHandle { pub id: InstanceId, pub tx: mpsc::Sender<InstanceInput> }`
  - `pub fn supervise(handle: JoinHandle<()>, id: InstanceId, world: WorldNotifier)`: a panic is logged at `error` with `instance_id`, the instance's players are disconnected through World (R-ARCH-10)
  - `pub enum ViolationKind { SpeedExceeded, MalformedPacket, UnknownOpcode, FloodRate, UnexpectedMessage }`, `pub struct Violation { kind, severity: Severity, context: ViolationContext }`; logging at `warn` and metric `ro_violations_total{kind}`
  - `pub trait NavValidator { fn is_walkable(&self, pos: glam::Vec3) -> bool; fn line_of_sight(&self, a: glam::Vec3, b: glam::Vec3) -> bool; }` + `AlwaysWalkable` (K18)
  - Metrics: `ro_tick_duration_seconds` (histogram), `ro_tick_budget_overruns_total`, `ro_instance_players`, `ro_inbound_dropped_total`

- [ ] **Step 1: Write the tests:**

```rust
#[test] fn systems_only_produce_effects_and_apply_changes_state() { /* a compute pass leaves Unit unchanged; apply moves it */ }
#[test] fn tick_drains_inbound_without_waiting() { /* 3 queued inputs processed in one tick; an empty queue does not block */ }
#[test] fn overrun_counter_increments_when_tick_exceeds_budget() { /* ManualClock; a system sleeping on the injected clock */ }
#[tokio::test] async fn panicking_instance_is_closed_and_reported() { /* panic inside tick → supervise reports InstanceClosed{id, panicked:true} */ }
#[test] fn outbound_full_queue_never_blocks_the_tick() { /* try_send to a full channel → dropped + metric */ }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test tick` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): instance task with two-phase tick, effects, supervision and tick metrics`.

### Task 13b: Logging and console print standard (K95)

Numbered 13b so the other task numbers stay; Wave 0, no dependency; Task 34 depends on it.

**Rules:** K95, R-RUST-8, R-RUST-7, R-RUST-6, R-SEC-1, R-ARCH-5 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- repo `crates/ro-server/src/logging.rs` (today: JSON to a daily rotating file and to stderr), `crates/ro-server/src/boot.rs` (`setup_logging`), `crates/ro-server/src/config.rs` (`LogConfig`), `crates/ro-admin/src/server.rs` (routes)
- inspiration (HDKO, not evidence), named as the model by K95: `core/util/Log.h`, `core/util/Log.cpp:80-135` (sinks: rotating file, coloured console, in-memory ring; console pattern `[%Y-%m-%d %H:%M:%S.%e] [%^%l%$] [t%t] %v`, one JSON object per line in production; `SetConsoleOutputCP(CP_UTF8)` and `SetConsoleCP` with the failure ignored; flush on `warn`; the async queue drops the oldest line instead of blocking), `docs/admin-api.md` (`GET /logs/tail?n=`, 1–5000 lines), `apps/game-server/main.cpp:267-268` (boot banner)

**Files:**
- Modify: `crates/ro-server/src/{logging.rs, config.rs, boot.rs}`, `config/development.toml`, `config/production.toml`, `crates/ro-admin/src/server.rs` (route `/logs/tail`), `crates/ro-admin/src/lib.rs` (trait `LogTail`), `docs/rules/code-and-architecture-rules.md` (R-RUST-8: new part "Console and log format (K95)"), `docs/tools/ci.md` (row for the new test binary); root `Cargo.toml` only if a dependency is added (for example `windows-sys` for the console code page; reason in the commit message, R-RUST-10)
- Test: `crates/ro-server/tests/logging.rs` (quick), extend the `ro-admin` route tests (quick)

**Interfaces:**
- `LogConfig { dir, level, console: bool, file_format: LogFileFormat (Json | Human), ring_lines: usize }`: `Json` in `production.toml`, `Human` allowed in `development.toml`; `ring_lines` default guessed → register
- `pub fn init_logging(cfg: &LogConfig) -> anyhow::Result<LoggingHandle>` with `LoggingHandle { guard: WorkerGuard, ring: Arc<LogRing> }`:
  - console layer: human pattern `[YYYY-MM-DD HH:MM:SS.mmm] [level, coloured] [thread] subsystem: message key=value …`; on Windows the console input and output code pages are set to UTF-8 at start (failure ignored: no console, service, redirected output)
  - file layer: rotating; JSON lines (`ts`, `level`, `thread`, `subsystem`, `message`, structured fields) or the human pattern per `file_format`; level from config
  - ring layer: the last `ring_lines` formatted lines in memory; `LogRing::tail(n) -> Vec<String>` (oldest first; std `Mutex` held only to push or copy, R-RUST-6)
- Subsystem prefix: every line starts with its subsystem (`boot`, `admin`, `login`, `zone`, `world`, `instance`, `persist`, `db`, `social`, `content`), derived from the event's tracing target through one mapping table, so call sites (and ticks) never format prefixes by hand (R-RUST-7: structured fields only)
- `ro_admin::LogTail` trait (`fn tail(&self, n: usize) -> Vec<String>`), implemented by `LogRing`, passed to the admin server; `GET /logs/tail?n=` with `n` clamped to 1..=`ring_lines` (R-ARCH-5: `ro-admin` does not import `ro-server`)
- `pub fn print_banner(cfg_path: &Path)` → `boot: ro-server running (config=<path>). Ctrl+C to stop.` and `pub fn print_shutdown_step(step: ShutdownStep)` (used by Task 34 for each shutdown step)
- Secrets: nothing of R-SEC-1 reaches any sink; credential newtypes print kind and prefix only (Task 11)

- [ ] **Step 1: Tests:** `console_line_matches_the_human_pattern`, `json_file_line_is_one_object_with_ts_level_thread_subsystem_message`, `subsystem_prefix_comes_from_the_target_mapping`, `ring_keeps_only_the_last_n_lines`, `admin_logs_tail_returns_the_ring_and_clamps_n`, `credentials_are_logged_as_kind_and_prefix_only`, `banner_names_the_config_path`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-server --test logging` and the admin route tests → red → implement → green.
- [ ] **Step 3: Rules doc.** Add "Console and log format (K95)" under R-RUST-8 in `docs/rules/code-and-architecture-rules.md` (patterns, subsystem prefixes, levels, ring, banner, shutdown steps, UTF-8 console, no secrets); one line in `docs/README.md` is not needed (no new document).
- [ ] **Step 4: Register binary (quick); Queue affected → green.**
- [ ] **Step 5: Commit** — `feat(server): logging and console print standard (K95)`.

---

## Wave 1

### Task 14: Wire forms and codecs of the 8 Phase 1 classes (codegen, G-P1-02 part 2)

**Rules:** R-PROTO-1, R-PROTO-4, R-ARCH-4, R-PROTO-8 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/pc-rpc-sequence.md` "Grammar"; `docs/variant-b-migration.md` (the tape format the pcap uses vs `SendProperties_BackwardsCompatible_r`); `data/replayout-cmd-tables.json` `_meta.tapeGrammar`; `docs/live-kick-investigation.md` "What fixed it" (flattened Cmd handles, 3-bit ENetRole, leading `bDoChecksum`); `docs/pazar-preview-schema.md`, `docs/pazar-preview-wire-format.md` (`MerchantProxyLite_C` struct wire form); `docs/l-dorion-contentblock-wire-format.md`; `docs/spawn-info-wire-shapes.md`

**Files:**
- Modify: `tools/ro-codegen/src/model/{rep_ty.rs, udp.rs, cond.rs}`, `tools/ro-codegen/src/gen/{rep_codec.rs, udp.rs}`
- Generated: `crates/ro-protocol/src/generated/udp.rs` (and split files if over the size rule), `docs/protocol/udp.md`, `docs/protocol/coverage.md`
- Create: `crates/ro-protocol/src/rep.rs` (hand-written runtime: `Replicated`, `RepContext`, `Rep<T>`; see Interfaces)
- Test: `tools/ro-codegen/tests/rep_codec.rs` (quick), `crates/ro-protocol/tests/rep_roundtrip.rs` (quick)

**Interfaces:**
- Consumes: Task 1 and Task 3 catalog records.
- Produces (`ro_protocol::udp`), per class `ChatAreaMaradon_C`, `MMOPlayerController_C`, `MMOPlayerState_C`, `MerchantProxyLite_C`, `ModularPlayerCharacter_C`, `NPC_C`, `SocialGameState_C`, `WorldSettings` and their replicated components:
  - `pub struct <Class>Rep { pub <field>: Rep<T>, ... }` (flattened super chain, root first) with `Rep<T>` the dirty-bit wrapper (`set` marks the bit; `value()` reads)
  - `impl Replicated for <Class>Rep { const CLASS: ClassInfo; fn write_props(&self, w: &mut BitWriter, mask: &FieldMask, ctx: &mut RepContext) -> Result<(), EncodeError>; fn read_props(r: &mut BitReader, ctx: &mut RepContext) -> Result<FieldUpdates, DecodeError>; }`
  - `pub trait Replicated` and the trait `RepContext` (NetGUID lookup and export requests for object fields; defined here, implemented by Task 26) live in `crates/ro-protocol/src/rep.rs` (hand-written runtime, not generated); a test double implements it for this task's tests
  - Tape rules from `docs/pc-rpc-sequence.md` "Grammar": flattened Cmd handle numbering, ENetRole 3 bits, leading `bDoChecksum` bit.

- [ ] **Step 1: Write the tests:**

```rust
#[test] fn every_phase1_class_has_a_codec() { /* coverage model: no "no codec" for the 8 classes */ }
#[test] fn pawn_open_props_roundtrip() { /* ModularPlayerCharacter_CRep with RemoteRole=2 (SimulatedProxy), Role=3, MaxHp 816 → write → read same values */ }
#[test] fn handle_order_is_root_first() { /* Actor fields before Pawn before Character before BP fields */ }
#[test] fn truncated_property_stream_is_an_error() { }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-codegen --test rep_codec` → red → implement → green; `generate`, then queue run `cargo nextest run -p ro-protocol --test rep_roundtrip` → green; `check` clean. Byte-exact comparison against captures happens in Task 33 (it needs the NetGUID context of Task 26).
- [ ] **Step 3: Register binaries; Queue affected → green.** Note the build time of `ro-protocol` in the report (G-Q-26).
- [ ] **Step 4: Commit** — `feat(codegen): RepLayout codecs of the phase 1 classes (G-P1-02)`.

### Task 15: Socket.IO event catalog and codegen

**Rules:** R-PROTO-1, R-PROTO-4, R-PROTO-7, R-SEC-4 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/auxiliary-sockets.md` §2 (Socket.IO v4 / EIO4 transport, first message), §3 (old event names: wrong per source map §8), §4.1 (shared-port routing), §6.1–6.3 (authoritative captured protocol); `docs/network-architecture.md` §3.1–3.3 (Engine.IO configuration, heartbeat)

**Files:**
- Create: `catalog/socketio/events.toml`; Create: `tools/ro-codegen/src/{model/socketio.rs, gen/socketio.rs}`; Modify loader/validation
- Generated: `crates/ro-protocol/src/generated/socketio.rs`, `docs/protocol/socketio.md`
- Test: `tools/ro-codegen/tests/socketio.rs` (quick)

**Interfaces:**
- Consumes: `docs/phase-0/socketio-spike.md`, prototype `docs/auxiliary-sockets.md` §6, Task 5 (`side-services.md`).
- Produces (`ro_protocol::socketio`): `enum Service { Clan, ChatAuction, Subevent, GameEvents }`; per event a `serde` payload type with direction: clan `handshake_login` (s2c), `get-server` (c2s `{}`) and its reply, `get-members`/`buffs` replies (empty forms); chat+auction `ClientRegistration { clan_id: StringOrNumber, zone_id: StringOrNumber }`, `chatMessage { irp: Vec<String>, message: String, message_type: i32 }`, `pazarItems { character_id, session_key, hash }`, `pazarMessage` (three shapes, `MessageType`) and the `MessageType = 1` reply; Task 5's events; handshake query keys per service as constants.
- A payload field whose meaning is unknown but which the stub never reads is declared `ignored = true` with the reason (the stub logs shapes only); one the stub must answer with a value is R-PROTO-2.

- [ ] **Step 1: Tests:** `unknown_event_name_is_a_validation_error`, `payload_without_source_is_rejected`, `generated_socketio_snapshot`, `client_ids_accept_string_or_number`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-codegen --test socketio` → red → implement → green; `generate` + `check` clean.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(catalog): side-service Socket.IO events and codegen`.

### Task 16: Persistence queue

> **Controller addition (Task 21 review, 2026-12-08):** `PersistJob::FinalSave.done` reports `ro_game::world::SaveCommitted` (`Saved` / `NotLoaded`). The repo parameter is generic `R: CharacterRepo` (no `dyn`; Task 12 traits return `impl Future`).

**Rules:** R-ARCH-1, R-ARCH-7, spec §11.4, R-RUST-6 (bounded channels) (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- inspiration (HDKO, not evidence): `core/db/AsyncDbExecutor.h` (FIFO per key with one job in flight per key, `PendingFor`, `Cancel`), `docs/DATA_INTEGRITY_AUDIT.md` "Landing 2" and "Landing 3" §3.2 (a failed save is not retried over a newer queued snapshot of the same key; the first failure is counted; alarm), `docs/server/PersistenceSystem.md` (by-value snapshot; a character that was not fully loaded is never saved), `game/core/ShutdownCoordinator.h` (drain)

**Files:**
- Create: `crates/ro-game/src/persist/{mod.rs, queue.rs, writer.rs}`
- Test: `crates/ro-game/tests/persist.rs` (quick, with `MemCharacterRepo` and a failure-injecting wrapper), `crates/ro-game/tests/persist_db.rs` (db)

**Interfaces:**
- Consumes: `CharacterRepo`, `CharacterSnapshot` (Task 12).
- Produces:
  - `pub enum PersistJob { Snapshot(CharacterSnapshot), FinalSave { snapshot: CharacterSnapshot, done: oneshot::Sender<SaveCommitted> } }`
  - `pub struct PersistHandle { tx: mpsc::Sender<PersistJob> }` with `pub fn try_enqueue(&self, job: PersistJob) -> Result<(), PersistFull>` (used from the tick; a full queue is an `error` log + metric, never a wait) and `pub async fn enqueue(&self, job)` (outside the tick)
  - `pub fn spawn_writer(repo: Arc<dyn CharacterRepo>, cfg: PersistConfig, clock: Arc<dyn Clock>) -> (PersistHandle, JoinHandle<()>)`: per-character FIFO; consecutive snapshots of one character coalesce (last wins); a `FinalSave` is never coalesced away; retries with capped backoff while the DB is unreachable; `pub async fn drain(self)` for shutdown
  - `pub struct PersistConfig { pub queue_capacity: usize, pub retry_initial_ms: u64, pub retry_max_ms: u64, pub drain_deadline_s: u64 }` (serde, defaults guessed → register)
  - `drain` stops at `drain_deadline_s` (K94 P9, spec §11.4): every character whose snapshot or final save was not committed is logged at `error` (character id, kind of job; never values) and counted in `ro_persist_unsaved_at_shutdown_total`; `drain` returns the residual count
  - A failed snapshot is never retried over a newer snapshot of the same character (queued or arriving during the backoff): the newer one wins and the old retry is dropped with a `warn` (K94 P10)
  - Metrics `ro_persist_queue_depth`, `ro_persist_db_latency_seconds`, `ro_persist_retries_total`.

- [ ] **Step 1: Tests:**

```rust
#[tokio::test] async fn writes_survive_db_outage_and_keep_per_character_order() {            // Review Focus 5
    /* repo fails for 3 s (ManualClock), jobs A1,A2,B1,A3-final enqueued → after recovery stored A3 is final, B1 stored, done fires once */ }
#[tokio::test] async fn snapshots_coalesce_but_final_save_is_never_skipped() { }
#[tokio::test] async fn drain_waits_for_every_queued_job() { }
#[test] fn try_enqueue_on_full_queue_returns_full_without_waiting() { }
#[tokio::test] async fn failed_snapshot_is_not_retried_over_a_newer_one() { }               // K94 P10
#[tokio::test] async fn drain_stops_at_the_deadline_and_logs_every_unsaved_character() { } // K94 P9
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test persist` → red → implement → green; queue run `--test persist_db` → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): persistence queue with per-character order, coalescing and retry`.

### Task 17: `ro-pcap` UDP fixtures — handshake packets, packet headers, actor-channel bunches

**Rules:** R-PROTO-9, R-SEC-1, R-TEST-3 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/pc-rpc-sequence.md` "Sequence"; `docs/udp-channel-map.md` (generated from `data/udp-channel-map.json`, all 443 channels); `docs/pcap-chindex-class-map.md`; `docs/chindex-inventory-report.md` §B, §E (class identity differs between pcaps); `docs/session-netguid-allocation.md`, `docs/fnetguidcache-determinism.md` (NetGUIDs are not reproducible across sessions, hence normalization); `docs/pcap-0084-pc-exact-decode.md`, `docs/pcap-udp-frame-0084-structure.md` (bit-level decode of the first join packet); data `data/pcap-rpc-sequence.jsonl`, `data/level-actor-opens.jsonl`, `data/pcap-netguid-allocation.jsonl`; `tests/pcap-golden/README.md`, `docs/test-suite-state.md`

**Files:**
- Create: `tools/ro-pcap/src/udp.rs`; Modify: `tools/ro-pcap/src/{convert.rs, main.rs, output.rs, sanitize/*}`
- Generated: `tests/golden/2026-12-04/udp-packets.jsonl`, `tests/golden/2026-12-04/udp-bunches.jsonl`, `[udp-packets]` and `[udp-bunches]` in `fixtures.toml`
- Test: `tools/ro-pcap/tests/udp_convert.rs` (golden)

**Interfaces:**
- Consumes: `ro_protocol::packet` (Task 8) to find header and bunch boundaries; the raw bits stored in the fixture are the capture's bits.
- Produces records:
  - `udp-packets.jsonl`: `{ dir, kind: "handshake"|"data", bits, hex, header: {...decoded fields}, source_ref }` for every packet of the 8 captured zone sessions' first 2 s (handshake and join).
  - `udp-bunches.jsonl`: `{ dir, channel, channel_name, open, close, reliable, partial, ch_seq, class (resolved from the export), bits, hex, guid_map: [[captured_guid, normalized_index], ...], source_ref }` for actor channel opens (PlayerController ch 3, pawn ch 43, PlayerState, `SocialGameState_C`, `WorldSettings`, the Dorion level actors) and the PC RPC bunches of `docs/pc-rpc-sequence.md` "Sequence".
  - NetGUID normalization: captured NetGUIDs are replaced by their order of first use per session (`udp.netguid.values_session_dependent`); the encoder side of the golden tests maps the same way.
- Sanitization: the NMT Login URL and Challenge strings as in Phase 0; character/account names and ids inside RPC parameters (`SetZoneName` keeps the zone name, player names replaced).

- [ ] **Step 1: Tests:** `converted_bunches_reassemble_to_the_captured_packets` (bits of the bunches + headers = the packet bits), `guid_normalization_is_consistent_within_a_session`, `captures_with_session_keys_are_refused`, vacuum guard (`min_samples` written to `fixtures.toml`).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-pcap --test udp_convert` → red → implement → run the real conversion (queue run `cargo run -p ro-pcap -- convert --udp ...`, stdout prints the counts) → green.
- [ ] **Step 3: Register binary (golden); Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(pcap): UDP packet and actor-channel bunch fixtures with NetGUID normalization`.

### Task 18: `ro-net-tcp` connection — compression envelope, rate limit, queues

**Rules:** R-PROTO-7, R-SEC-3, spec §10 backpressure, R-RUST-6, R-RUST-7 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/cipher-SOLVED.md` "Send-path codec branching" (from 101 bytes the payload is compressed and the frame type forced to 1; it says LZ4, source map §3 corrects this to zlib 1.3.1 byte-exact); `docs/opcode-examples.md` (frame type per s2c opcode: 0x29, 0x08, 0x05, 0x02 travel as type 1 plain); `catalog/tcp/facts.toml` `tcp.frame.type_plain` (server broadcasts are plain); `docs/pcap-c2s-parser-spec.md` §A.2, §A.4.4 (c2s opcodes; opcodes the UE5 client never sends)

**Files:**
- Create: `crates/ro-net-tcp/src/{compress.rs, rate.rs, conn.rs}`
- Test: `crates/ro-net-tcp/tests/conn.rs` (quick), `crates/ro-net-tcp/tests/compress_golden.rs` (golden)

**Interfaces:**
- Consumes: Tasks 9, 10; `ro_zlib`; generated facts `tcp.zlib.*`.
- Produces:
  - `pub fn wrap_compressed(payload: &[u8]) -> Result<Frame, CompressError>` (opcode `tcp.zlib.opcode`, u16le uncompressed length, stock zlib with the fact parameters, type Plain) and `should_compress(len) -> bool` (threshold `tcp.zlib.server_send_min_body`, observed range 91–121, 101 used: guessed → register; only for the two opcodes of `tcp.zlib.server_compressed_opcode_*`)
  - A compressed c2s frame is `ConnError::UnexpectedCompressed` (the client never compresses, `tcp.zlib.client_compresses = false`)
  - `pub struct RateLimit { packets_per_s: u32, bytes_per_s: u32, burst: u32 }` (token bucket on the injected clock)
  - `pub struct TcpConn` with `pub async fn accept(stream: TcpStream, cfg: TcpLimits, clock: Arc<dyn Clock>, rng) -> Result<(TcpReader, TcpWriter), ConnError>`: sends the nonce frame, starts the cipher after it (`tcp.cipher.start`), decrypts type-0 frames; `TcpReader::next(&mut self) -> Option<Result<ro_protocol::TcpMessage, ConnError>>` (decode with `decode_tcp(Dir::C2S, ...)`); `TcpWriter` owned by a writer task fed by a bounded `mpsc::Sender<OutboundTcp>` with `pub enum OutboundTcp { Message { msg: ro_protocol::TcpMessage, compress: bool }, Close }` (encode → optional compression envelope → cipher → frame happen in the writer task, R-PROTO-6); a full outbound queue = slow consumer → close (spec §10)
  - `pub struct TcpLimits { max_payload_len: u16, inbound: RateLimit, outbound_queue: usize }` (serde; defaults guessed → register)

- Framing (K94 P3): `OutboundTcp::Message { msg: ro_protocol::TcpMessage, framing: Framing }` with `pub enum Framing { Cipher, Plain, Compressed }` replaces the `compress: bool` flag; the writer supports all three (Plain = type 1 without cipher or compression); the framing of each s2c message comes from Task 4 Step 3b's catalog fact, never chosen by the caller ad hoc.
- [ ] **Step 1: Tests:** `plain_frame_is_type_1_without_cipher` (K94 P3), `nonce_frame_is_first_and_cipher_starts_after_it` (in-memory duplex), `compressed_c2s_frame_is_refused_with_a_violation`, `flooding_client_is_rate_limited_then_dropped`, `slow_consumer_is_dropped_when_outbound_is_full`, `malformed_payload_closes_with_violation_not_panic`; golden: `compress_golden.rs` re-wraps every 0x04 record of `tcp-frames.jsonl` byte-exact (`assert_non_vacuous`).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-net-tcp --test conn --test compress_golden` → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(net-tcp): connection with nonce handshake, compression envelope, rate limit and bounded queues`.

### Task 19: `ro-login` — login API core

> **Controller addition (Task 21 review, 2026-12-08):** `WorldGateway::open_session` passes the account (`SessionAccount` / `&AccountRow`: login name for K94 P6, authority for K94 P4), not an `AccountId`. `LoginConfig.session_ttl_s` is handed to World, which owns the session lifetime.

> **Controller additions (2026-12-08):** the password API is `ro_db::PasswordHasher::{new, hash, verify}` (owned permit moved into the blocking job; Task 12 review), not free functions. Limit the HTTP body size before `decode_http_json` (it parses the whole body first; Task 7 review). /servers `High` (`load_level`) = 3; /login `nation` = 0; token2/token3 random per session (peer RE, deliberate deviation).

**Rules:** R-ARCH-5 (`ro-login` does not import `ro-game`), R-SEC-1, R-SEC-4, K21, K31, K47, R-PROTO-7 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/mmoinstance-and-playerstate-login-flow.md` §1, §4, §6, §7; `docs/account-character-store.md` "Login API"; `docs/PROTOCOL-SPEC.md` §2.2 (`ip` = client public IPv4:port, `lastVersion`), §2.4 (JWT claims of the emulator); `docs/pre-login-secret-algo.md` (`secret` = `StringToMd5` of a Blueprint-built string: G-P1-19, not verified in Phase 1); `docs/jwt-secret-hunt.md`, `docs/hmac-candidates.md` (no native HS256 verifier found; context for K47); `docs/successful-flow/02-step-login-to-server-select.md` ("succes" key is dead)
- inspiration (HDKO, not evidence): `core/db/odbc/OdbcRepository_Auth.cpp:72-125` (auto-register in one transaction, refusal when off), `core/db/ConfigValue.h:40-67` and `docs/server/ServerConfig.md` "Failure is always the caller's default" (a missing or out-of-range setting falls back to its compiled default and is logged), `core/db/IAuthRepository.h:110-125` (auto-register lets the first caller claim any name without a password row), `login/core/ServerListEntry.h` (public vs LAN address of a listed server)

**Files:**
- Create: `crates/ro-login/{Cargo.toml, src/lib.rs, src/config.rs, src/router.rs, src/tls.rs, src/jwt.rs, src/error.rs, src/gateway.rs, src/handlers/{mod.rs, check.rs, pre_login.rs, login.rs, servers.rs, characters.rs, logout.rs}}`; Delete `.gitkeep`; Modify root `Cargo.toml`
- Test: `crates/ro-login/tests/api.rs` (quick: `MemAccountRepo`, `MemServerSettings`), `crates/ro-login/tests/api_db.rs` (db)

**Interfaces:**
- Consumes: `ro_protocol::http` (Task 7), `AccountRepo`, `CharacterRepo`, `hash_password`/`verify_password` (Task 12), `ServerSettingsRepo` (Phase 0), `facts::HTTP_JWT_SIGN_KEY`, `facts::HTTP_JWT_ALG`.
- Produces:
  - `pub struct LoginConfig { pub bind: SocketAddr, pub dev_bind: Option<SocketAddr>, pub tls: TlsConfig, pub server_id: i32, pub server_name: String, pub session_ttl_s: u64 }` (`server_id = 1`, name from config, K91, guessed → register) and `pub struct TlsConfig { pub cert_path: PathBuf, pub key_path: PathBuf, pub ca_path: Option<PathBuf> }` (development values `certs/server-cert.pem`, `certs/server-key.pem`, `certs/ca-cert.pem`, K91; the CA certificate, when set, is appended to the served chain; also used by `ro-social`; lives in `ro-login::tls`, re-exported)
  - `pub fn router(state: LoginState) -> axum::Router` and `pub async fn serve(cfg: LoginConfig, state: LoginState, shutdown: impl Future) -> Result<(), LoginError>` (rustls with aws-lc-rs; certificate reloadable by re-reading on SIGHUP/admin command is Phase 8, the path is read at start)
  - `pub trait WorldGateway: Send + Sync { async fn open_session(&self, account: AccountId) -> Result<SessionKey, GatewayError>; async fn select(&self, account: AccountId, session: &SessionKey, character: CharacterId) -> Result<ZoneTicket, GatewayError>; async fn logout(&self, session: &SessionKey); }` with `ZoneTicket { zone_ip: IpAddr, zone_port: u16, ... }` (implemented by Task 34 over World; Task 28 uses `select`)
  - `SessionKey` is `ro_util::credential::SessionKey` (Task 11); its format is the official value's (Task 7 catalog); World generates it
  - JWT: HS256 with the client literal (K47; `http.jwt.byte_exact_required = false`, so jsonwebtoken's header order is acceptable); claims per Task 7's catalog
  - Behaviour: `/login` with an unknown name and `auto_register = true` creates the account (`game.account`, Argon2id) and logs in; with `auto_register = false` it returns the official refusal envelope; a wrong password returns the official envelope; `/pre-login` returns the cataloged shape and does not verify `secret` (K91; G-P1-19; verification is a Phase 8 gap-list item, Task 39); every error is an `ErrorEnvelope` with the cataloged code; request bodies are limited (`DefaultBodyLimit`, 16 KiB, guessed → register). `/login` values per Task 7 Step 4b (K94 P2): `lastVersion` from the build layer, `ip` from the accepted socket, `token2`/`token3`/`security` as cataloged.

- [ ] **Step 1: Tests (`api.rs`):**

```rust
#[tokio::test] async fn unknown_name_with_auto_register_creates_account_and_logs_in() { }
#[tokio::test] async fn unknown_name_without_auto_register_is_refused() { }               // spec §17 criterion
#[tokio::test] async fn wrong_password_is_refused_with_the_official_envelope() { }
#[tokio::test] async fn characters_requires_a_valid_session() { }
#[tokio::test] async fn servers_lists_one_server_with_the_configured_id_and_name() { }
#[tokio::test] async fn malformed_and_oversized_bodies_return_4xx_envelope() { /* non-UTF-8, numbers as strings, 1 MB body */ }
#[tokio::test] async fn password_never_appears_in_logs() { /* capture tracing output */ }
#[test] fn jwt_is_hs256_signed_with_the_catalog_literal() { }
#[tokio::test] async fn login_reports_the_build_last_version_and_the_peer_address() { }   // K94 P2
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-login --test api` → red → implement → green; queue run `--test api_db` → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(login): login API (check, pre-login, login with auto_register, servers, characters, logout) over TLS`.

### Task 20: Character creation rules and level-1 values

> **Controller additions (K97, K98, 2026-12-08):** names allow underscore (K97). Level-1 stats from `content.class_start` with 10 unspent points (K98 O-1). A server-owned **start template** keyed by class and nation (items with slot and amount, gold, bank money, premium, action points, loyalty, clan and every other start value; default rows empty / zero) is read at creation — design it like HDKO's `create_new_char_set` / `create_new_char_value`, present the table design to the user for approval (K46) BEFORE writing its migration (K98 O-2). The first spawn lands at a random point within the start actor's `RandomRadius`, randomness injected (R-ARCH-8), fixed in tests (K98 O-3); the same placement helper is used later for respawn, return to town and every teleport. Values per class: `docs/phase-1/character-values.md`.

**Rules:** K33, K37, K45, K52, R-PROTO-10, R-RUST-3, R-SEC-4 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `data/character-creation-rules.json` (`nameRules`, `legalCombos`, `classIdMapping`, appearance ranges), `data/character-initial-values.json` (`formulas`, `perClass`, `unresolved`); `docs/account-character-store.md` "Creation" items 1–7 (weight = (STR + L)·50, defense = Ac·(L + itemAc), ~~no free stat points at level 1~~ superseded: every class starts with 10 unspent stat points (captures; K98), rogue STA 55, gold 0, empty equipment); repo `docs/data/tables/character.md` "Forbidden words" (`BlockedWordsDT` is not used by the creation screen); datatable notes `docs/datatable-findings/{CLASS_COEFFICIENT,LEVEL_UP,MorpshSliderGroup,MorpshSliderValueBaseDT,SelectRaceTemplateDT,CharacterBaseBody}.md`
- inspiration (HDKO, not evidence): `game/core/GameSession.cpp:1003-1050` (validation before the write; the write runs off the I/O thread and replies on completion), `core/protocol/WireCharCreate.h` (one distinct error code per refusal reason)

**Files:**
- Create: `crates/ro-content/src/creation/{mod.rs, name.rs, appearance.rs, initial_values.rs}`
- Test: `crates/ro-content/tests/creation.rs` (quick, content built in memory), `crates/ro-content/tests/creation_db.rs` (db, real content)

**Interfaces:**
- Consumes: `Content` (Task 11); Task 6 values from client RE (`docs/phase-1/character-values.md`, K93; otherwise the guessed values).
- Produces:
  - `pub struct CreateRequest { pub name: String, pub nation: Nation, pub race: Race, pub class: PlayerClass, pub appearance: Appearance }` (validated form of the HTTP request)
  - `pub fn validate(req: &CreateRequest, content: &Content) -> Result<(), CreateRejection>` with `CreateRejection::{NameInvalid, NameTooLong, ComboNotAllowed, AppearanceOutOfRange { field }, ClassNotCreatable}`; Kurian → `ClassNotCreatable` (K45)
  - Name rule (K91 item 4, K93, K97): ASCII letters, digits and underscore, length 3–20 (`^[A-Za-z0-9_]{3,20}$`); the user's rule, final, not guessed (the client checks length only, peer research A2)
  - `pub fn initial_character(req: &CreateRequest, content: &Content) -> Result<NewCharacter, CreateRejection>`: stats, HP/MP, zone 7000 and start point from `content.class_start` (+ override when present, K52); `stat_status`/`vital_status` carried into `NewCharacter::guessed_fields`
  - `pub fn derived_max_health(c: &ClassCoefficient, level: i32, stamina: i32) -> i32` and `derived_max_mana(...)` — the prototype formula verified on a test character and the level-1 Warrior/Rogue (`docs/account-character-store.md` "Creation" item 4): `maxHp = trunc(Hp·L²·STA + 0.1·L·STA + ⌊STA/5⌋ + 20)`, `maxMp = trunc(Sp·L²·STA + 0.1·L·STA + ⌊STA/5⌋)`; used for Mage/Priest only where `class_start.vital_status` says guessed (K37); results cross-checked against `class_start` for Warrior/Rogue in the test.

- [ ] **Step 1: Tests:**

```rust
#[test] fn warrior_level1_vitals_match_the_verified_capture() { /* 41 HP / 21 SP per tables/class_start.md §6 */ }
#[test] fn derived_formula_reproduces_class_start_for_verified_classes() { }
#[test] fn mage_and_priest_are_creatable_with_guessed_vitals_flagged() { /* NewCharacter::guessed_fields contains health, mana */ }
#[test] fn kurian_is_not_creatable() { }
#[test] fn race_not_of_nation_is_refused() { }
#[test] fn appearance_outside_race_limits_is_refused() { }
#[test] fn names_with_spaces_control_chars_or_too_long_are_refused() { }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-content --test creation --test creation_db` → red → implement → green. Add the Mage/Priest/Rogue lines and the name rule to `guessed-values.md`.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(content): character creation rules and level-1 values (K37, K45)`.

### Task 21: World — sessions, credentials, instance registry

**Rules:** spec §8 (routing, single active session), §11.4 (handover barrier), R-ARCH-3, R-ARCH-8, R-SEC-1 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/account-character-store.md` "Field mapping and fail-loud rule" (the zone login refuses a `MyCharacterId` not owned by `MyAccountName`/`MyUserId` or saved in a zone the server does not host), `docs/pc-rpc-sequence.md` "Identity"; `docs/client-login-response-shape.md` (login option strings of LoginType 1/2/3); `docs/brainstorm/authoritative-source-map.md` §6 (`TeleportHash` on zone transfer: Phase 2+)
- inspiration (HDKO, not evidence): `docs/server/AccountSession.md` §1–2 (the duplicate check runs at login and again at the zone; the old session is dropped before the new one is admitted), `game/core/ReconnectRegistry.h` (reconnect linger: not in Phase 1), `game/admin/SessionRegistry.h` (sessions publish immutable snapshots keyed by a monotonic connection id)

**Files:**
- Create: `crates/ro-game/src/world/{mod.rs, session.rs, credential.rs, routing.rs, handle.rs}`
- Test: `crates/ro-game/tests/world.rs` (quick)

**Interfaces:**
- Produces:
  - `pub struct WorldHandle { tx: mpsc::Sender<WorldRequest> }` with async methods (called outside ticks): `open_session(account) -> SessionKey`, `select(account, &SessionKey, character) -> Result<Selection, WorldError>` where `Selection { instance: InstanceId, zone_endpoint: EndpointId }` and a reserved slot; `resolve_tcp_login(session_key: &str, character: CharacterId) -> Result<TcpAdmission, WorldError>` (`TcpAdmission { account, authority, character, instance: InstanceHandle, guid_hash: GuidHash, row: CharacterRow }`, `authority` from `AccountRow` (K94 P4); World loads `row` with `CharacterRepo::load` after the handover barrier, outside any tick); `resolve_udp_login(guid_hash: &str) -> Result<UdpAdmission, WorldError>`; `player_left(character, final_save: SaveCommitted)`; `logout(&SessionKey)`
  - Credentials (`credential.rs`): issuing and checking `ro_util::credential::{SessionKey, GuidHash}` (format `udp.token.format` = FGuid unique-object form, `tcp.teleport_token.format`), generated from the injected RNG; bound to `(account, character, instance)`; single use; TTL `WorldConfig.credential_ttl_ms` = 60 000 (K91; the reserved slot is freed after the same 60 s; guessed → register); expired/used/unknown → `WorldError::CredentialRejected { kind }` (never logs the value)
  - Single active session: `select` or `resolve_tcp_login` for an account that is in game sends `InstanceInput::PlayerLeave { reason: Replaced }` to the old instance; the new admission completes only after the old instance's `player_left` with the committed final save (handover barrier; Task 29 delivers the save)
  - Instance registry: `register_instance(id, zone: ZoneId, handle)`; Phase 1 has one Dorion instance; channel selection is "fill first" with capacity from config (K34; one channel in Phase 1)
  - `pub struct WorldConfig { pub credential_ttl_ms: u64, pub instance_capacity: u32 }`

- [ ] **Step 1: Tests:**

```rust
#[tokio::test] async fn credential_is_single_use_and_expires() { /* ManualClock: use twice → second rejected; after TTL → rejected */ }
#[tokio::test] async fn second_login_drops_first_session_and_waits_for_final_save() { }   // Review Focus 3
#[tokio::test] async fn unknown_guid_hash_is_rejected() { }
#[tokio::test] async fn tcp_and_udp_of_one_session_land_on_the_same_instance() { }
#[tokio::test] async fn reserved_slot_is_freed_when_the_client_never_connects() { }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test world` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): World sessions, single-use credentials, handover barrier, instance registry`.

### Task 22: Dorion seed tables (K35) — 🧑 design approval, migration, import

**Rules:** K35, K46, K62, R-DATA-1..5, R-PROTO-9, R-PROTO-10 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- `docs/brainstorm/authoritative-source-map.md` §1 "NPC/monster", §9a (NPC_C opens are static level actors, positions not on the wire, names match the POIs), §9c, §10 (`MerchantProxyLite_C` opens are player stalls, not NPCs; Node had no relevancy); prototype `docs/worldmap-pois.md`, `docs/monster-info.md`, `docs/udp-channel-map.md`, `docs/l-dorion-contentblock-wire-format.md`, `docs/pc-rpc-sequence.md` "ch=338 verdict"; data `data/level-actor-opens.jsonl`, `data/l-dorion-channel-actors.jsonl`, `data/pcap-spawn-info-coords.jsonl`, `data/static-actor-classes.json`

**Files:**
- Create: `docs/data/tables/map_replicated_actor.md`, `docs/data/tables/npc_init_seed.md` (names proposed; final names after approval), `docs/data/mapping/map_replicated_actor.toml`, `migrations/content/0013_dorion_seed.sql`
- Modify: `tools/ro-import/src/extract/level_actor/*` (a part for the replicated level actors), `docs/data/tables/_approvals.md`, `docs/README.md`
- Test: `tools/ro-import/tests/group_14j.rs` (db, real snapshot; matched by the existing `group_14<x>` db pattern; "14j" = the Dorion seed group)

**Interfaces:**
- Consumes: the level export (snapshot file `data/builds/2026-12-04/data/levels/level-actors.jsonl`, origin `ro-uexport`, source-inventory §8 row 5; `L_Dorion`), `content.npc_template`, `content.map_poi`, Task 1 (classes), Task 2 (`NpcType` enum).
- Produces (proposal):
  - `content.map_replicated_actor (level_path, actor_name, class_path, position, rotation, npc_id NULL → npc_template, source, status)`: every replicated actor placed in `L_Dorion` that the client expects the server to open (classes `NPC_C`, `MerchantProxyLite_C`, `ChatAreaMaradon_C`, … as the capture's channel opens show), stably named by path (positions come from the level, not the wire, spec §17);
  - `content.npc_init_seed (npc_id, npc_type, box_drop_type, selling_group, level, …, source, status)`: the `InitNpcClinet` values of the 31 Dorion NPCs from captures (G-P1-21; `status` observed or guessed per value); every value has its capture reference in `source`.
  - Loader additions in `ro-content::npc` (`NpcTable::level_actors(level_path)`, `NpcTable::init_seed(npc_id)`).

- [ ] **Step 1: Inventory.** From `udp-bunches.jsonl` (Task 17, or the prototype channel map if Task 17 has not merged) list the level-actor channels the official server opens in Dorion with their class and path; join them to the level export by path; list the NPC init values per NPC from the `InitNpcClinet` captures.
- [ ] **Step 2: 🧑 Design approval.** Present both table designs (columns, sources, statuses, open questions) to the user through the controller (AskUserQuestion); record the approval in `_approvals.md` with the date.
- [ ] **Step 3: Tests** (`group_14j.rs`): migration applies; import reaches parity with the level export for `L_Dorion`; every seed row has a source; every opened class of the inventory has rows; re-import is idempotent.
- [ ] **Step 4: Queue run** `cargo nextest run -p ro-import --test group_14j` → red → implement migration, mapping and extractor part → green; extend `ro-content` loader and its test.
- [ ] **Step 5: Add the row to `docs/tools/ci.md`; Queue affected → green.**
- [ ] **Step 6: Commit** — `feat(data): Dorion seed tables for replicated level actors and NPC init values (K35)`.

### Task 23: Player entity and the TCP login burst

**Rules:** R-PROTO-6 (the entity writes its own packet), R-PROTO-1, R-PROTO-8, R-ARCH-4, R-TEST-3/4 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/tcp-field-matrix.md` (0x01, 0x35, 0x08, 0x12, 0x13, 0x03, 0x31, 0x05); `data/tcp-self-character-state.json` (0x03/01/01, frame 1522), `data/tcp-inventory-full-sync.json` (0x31), `data/tcp-reply-plan.json` (c2s → s2c replies); `docs/account-character-store.md` "Field mapping and fail-loud rule" and "Known open items"; `docs/gm-features.md` §2–3 (0x03/01/01 `m_bAuthority` and 0x31 `PlayerInfoDb.Authority` must carry the same value, else the client sets 255 and quits); `docs/loading-screen-exit-analysis.md` (0x41 FIRE_BP_PLAYERLOGIN gates the Blueprint `LoadingSucces`); `docs/spawn-position-fix.md` (0x05/03 ACTOR_INIT_TRANSFORM self spawn: a zero position drops the pawn); `docs/bp-zone-entry-requirements.md` §2–3; `docs/opcode-examples.md` (frame type per opcode)
- not to copy (source map §10): the iter-60 TCP "world events" and `data/tcp-world-actors.json` are replayed capture values

**Files:**
- Create: `crates/ro-game/src/player/{mod.rs, tcp_out.rs}`
- Test: `crates/ro-game/tests/login_burst.rs` (quick), `crates/ro-game/tests/login_burst_golden.rs` (golden)

**Interfaces:**
- Consumes: `CharacterRow`/`CharacterSnapshot` (Task 12), `Content` (Task 11), `ro_protocol::tcp::*`, Task 4 (units, 0x12 decision).
- Produces:
  - `pub struct Player { pub unit: Unit, pub character: CharacterId, pub account: AccountId, pub name: String, pub nation: Nation, pub race: Race, pub class: PlayerClass, pub level: i32, pub exp: Exp, pub gold: Gold, pub appearance: Appearance, pub zone: ZoneId, pub authority: Authority, pub actor_id: ActorId, ... }` with `Player::from_row(row: &CharacterRow, authority: Authority, actor_id: ActorId, content: &Content) -> Result<Player, PlayerError>` and `Player::snapshot(&self) -> CharacterSnapshot`
  - Entity writers, each returning the generated message (the transport encodes, frames and encrypts): `login_result_accepted(&self, guid_hash: &GuidHash) -> tcp::LoginResult`, `zone_info(&self, zone: &ZoneDefinition, social: &SocialPorts) -> tcp::ZoneInfo` (0x35; chat/clan ports from config, G-P1-20), `self_identity(&self) -> tcp::ActorSpawnSelfCompact` (0x03 sub 1/3 reply), `self_state(&self) -> tcp::...` (the 0x03/01/01 self state inside the 0x04 envelope: stats, appearance, 40 equipment records empty), `inventory_sync(&self) -> tcp::InventoryFullSync` (0x31; bags empty per K85/G-P1-11), `ability_values(&self) -> tcp::...` (0x13/02), and the rest of the burst the capture shows (0x08, 0x12 per Task 4's decision)
  - `pub fn login_burst(player: &Player, ctx: &BurstContext) -> Vec<ro_protocol::TcpMessage>` (Task 32 sends them; `BurstContext { zone: &ZoneDefinition, social: SocialPorts, guid_hash: GuidHash }`) — the order of the first-login burst of the capture `zone-20261204-141121-multi` (cited in a doc comment; the test pins it)
  - Every field comes from `Player`/`Unit`/`Content`/config; a field without a source is a stop (R-PROTO-2). K85: struct arrays without meaning are empty.
  - `authority` comes from `TcpAdmission.authority` (account level) and feeds both client carriers, 0x03/01/01 `m_bAuthority` and 0x31 `PlayerInfoDb.Authority`; the client quits when they differ (prototype `docs/gm-features.md` §3; K94 P4). Each message is framed as Task 4 Step 3b catalogs it (K94 P3).

- [ ] **Step 0: What is the player's actor id? (K94 P5)** Establish from the sources what the TCP `actor_id` of 0x03 (the pawn `IRep`, prototype `docs/pc-rpc-sequence.md` "Identity") is: a runtime/replication id, or an id the client or another system (party, clan, Socket.IO services, saved data) needs stable across entries (prototype `docs/account-character-store.md` "Creation" item 8: Node kept it per character; catalog `catalog/tcp/opcodes/actor.toml`; peer research). Write the finding with evidence into `docs/phase-1/blockers.md` ("K94 P5"). If it is a runtime id: the instance allocates it per entry (temporary, different on every entry; an `ActorIdAllocator` in the instance with an injectable order for tests). If the evidence shows it must be persistent: stop, report NEEDS_CONTEXT, the controller asks the user (K94).

- [ ] **Step 1: Tests:**

```rust
// login_burst_golden.rs
#[test] fn every_burst_message_reencodes_byte_exact_from_its_decoded_values() {
    /* for each s2c record of tcp-frames.jsonl whose opcode/sub is in the burst set: decode → player_from_fixture(decoded) →
       entity writer → encode → bytes equal; assert_non_vacuous */ }
#[test] fn burst_order_matches_the_first_login_capture() { /* opcode/sub sequence after c2s 0x01 in the capture == login_burst() order */ }
// login_burst.rs
#[test] fn new_level1_character_produces_a_burst_without_guessed_bags() { }
#[test] fn guessed_fields_of_a_mage_are_reported_in_the_burst_context() { }
#[test] fn zone_info_announces_the_configured_social_ports() { }
#[test] fn authority_is_equal_in_self_state_and_inventory_sync() { }                       // K94 P4: 0x03/01/01 and 0x31
#[test] fn each_burst_message_uses_its_cataloged_framing() { /* 0x08 leaves as type 1 */ }   // K94 P3
#[test] fn actor_id_is_allocated_per_entry() { /* two entries of one character get different ids, if Step 0 finds a runtime id */ } // K94 P5
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test login_burst --test login_burst_golden` → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): player entity and the zone TCP login burst`.

---

## Wave 2

### Task 24: G-P1-01 — coverage gate closure

**Rules:** R-PROTO-1, R-PROTO-10, K85, K86 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/field-level-audit.md` (no `unknown_*` field may survive), `docs/c2s-rpc-registry.md` (359 c2s RPCs, 328 stubs: the Phase 1 subset must be explicit)

**Files:**
- Modify: `tools/ro-codegen/src/gen/coverage.rs`, `tools/ro-codegen/src/model/meta.rs` (a `decision` key on records/fields: `"K85"`), the Phase 1 catalog records covered by K85, `docs/phase-1/blockers.md`
- Test: `tools/ro-codegen/tests/phase.rs` (extend)

**Interfaces:**
- Produces: a coverage section "Phase 1 gate" with zero open items: every "required for phase 1" record is `verified`, or `guessed` with a line in `guessed-values.md`, or carries `decision = "K85"` (not sent / sent empty, the 18 structs of G-P1-03, `CharacterAnimals.ItemFlag`, `Client_ReceiveSystemMessage`, the NMT_Login options); and a test that fails when a new Phase 1 record breaks this.

- [ ] **Step 1: Test:** `phase1_gate_has_no_open_item` on the committed catalog; `k85_decision_requires_a_reason`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-codegen --test phase` → red → annotate the K85 records, implement the gate → green; `generate` + `check` clean.
- [ ] **Step 3: Queue affected → green. Step 4: Commit** — `feat(codegen): phase 1 coverage gate with K85 decisions (G-P1-01)`.

### Task 25: `ro-net-ue` packet layer — stateless handshake and FNetPacketNotify

**Rules:** R-PROTO-5, R-PROTO-7, R-ARCH-8, R-TEST-3/4 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `server/components/packet-notify.js` (port named by the plan); `docs/pc-rpc-sequence.md` "iter-61" (WaitForSequenceHistoryFlush, reset header with 8 history words, ack-history bit order, keep-alive 0.2 s, resend with the original ChSequence); `docs/udp-protocol-constants.md` §1; `docs/zone-udp-handshake.md` (secret rotation 15 s ± 5 s, `StatelessConnectHandlerComponent.cpp:221-222`); `docs/pcap-udp-handshake-SOLVED.md`; `docs/ue5-two-termination-bits-BREAKTHROUGH.md`; `docs/loading-screen-exit-analysis.md` §A

**Files:**
- Create: `crates/ro-net-ue/src/{handshake.rs, notify.rs, packet.rs}`; Modify `src/lib.rs`
- Test: `crates/ro-net-ue/tests/handshake.rs`, `crates/ro-net-ue/tests/notify.rs` (quick), `crates/ro-net-ue/tests/packet_golden.rs` (golden)

**Interfaces:**
- Consumes: `ro_protocol::packet` (Task 8), `udp-packets.jsonl` (Task 17).
- Produces:
  - `pub struct StatelessHandshake { secret: [[u8; 64]; 2], active_secret: u8 }` with `pub fn new(rng, clock) -> Self`, `pub fn rotate(&mut self)` (UE rotates every 15 s ± 5 s, `SECRET_UPDATE_TIME` and `SECRET_UPDATE_TIME_VARIANCE`, `StatelessConnectHandlerComponent.cpp:221-222` per prototype `docs/zone-udp-handshake.md`; values from the engine source → catalog facts), `pub fn on_packet(&mut self, from: SocketAddr, bits: &[u8]) -> HandshakeOutcome` where `HandshakeOutcome::{Reply(Vec<u8>), Accepted { client_seq: u16, server_seq: u16, cookie: [u8; 20] }, Ignore}` (cookie = HMAC-SHA1 over timestamp + address per `StatelessConnectHandlerComponent`; initial sequences from the cookie)
  - `pub struct PacketNotify` (port of the engine's `FNetPacketNotify`, behaviour reference prototype `server/components/packet-notify.js`): `out_seq()`, `on_received(header: &PacketHeader) -> Vec<DeliveryStatus>` (`Delivered(seq)`/`Lost(seq)`), `write_header(&mut self, w: &mut BitWriter) -> Result<(), EncodeError>`, `can_send(&self) -> bool` (window 256 not full); a reset header carries the history-word count of the Task 8 fact (8, not 16) and ack-history bit k means AckedSeq − k (K94 P12, prototype `docs/pc-rpc-sequence.md` "iter-61")
  - `pub fn finish_packet(w: BitWriter) -> Vec<u8>`: two termination bits (UNetConnection and PacketHandler each write one, prototype `docs/ue5-two-termination-bits-BREAKTHROUGH.md`), never ends in a zero byte, `len <= MAX_PACKET_BYTES`

- [ ] **Step 1: Tests:**

```rust
#[test] fn challenge_reply_and_accept_match_the_captured_handshake() { /* golden: our replies for the captured client packets have the catalog sizes and fields; cookie differs (secret), so compare everything but cookie/timestamp */ }
#[test] fn cookie_from_another_address_is_ignored() { }
#[test] fn restart_handshake_is_answered() { }
#[test] fn lost_packets_are_reported_from_the_history_bits() { }
#[test] fn window_full_blocks_sending_until_acked() { }
#[test] fn packet_headers_of_the_capture_roundtrip() { /* golden, assert_non_vacuous */ }
#[test] fn finished_packet_never_ends_in_zero() { /* proptest */ }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-net-ue --test handshake --test notify --test packet_golden` → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(net-ue): stateless connect handshake and packet notify`.

### Task 26: `ro-net-ue` NetGUID cache, exports and the replication/RPC writer

**Rules:** R-PROTO-6, R-PROTO-7, R-ARCH-4, R-ARCH-8, R-TEST-3/4 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/session-netguid-allocation.md` (static: a path registry assigns an index once; dynamic: per session), `docs/fnetguidcache-determinism.md`, `data/pcap-netguid-allocation.jsonl`; `docs/iter-22-relayout-export.md` (`bHasRepLayoutExport` must be 0 on a live connection, `PackageMapClient.cpp:1832`); `docs/network-checksum-resolve.md`; `docs/pcap-0084-pc-exact-decode.md` (partial initial carries the exports, final carries SerializeNewActor); `docs/spawn-info-wire-shapes.md` (`WriteQuantizedVector`; the uncompressed form is kicked with `ContentBlockHeaderFail`); `docs/pc-rpc-sequence.md` "Grammar" (structs always send=1), "ch=338 verdict"; `docs/test-coverage-gap.md`, `docs/test-harness-gaps-postmortem.md` (byte-exact tests green while the live client failed: compare whole bunches and body lengths)

**Files:**
- Create: `crates/ro-net-ue/src/{netguid.rs, export.rs, replication.rs, rpc.rs}`; Modify `crates/ro-protocol/src/rep.rs` (RepContext implementation hooks)
- Test: `crates/ro-net-ue/tests/netguid.rs`, `crates/ro-net-ue/tests/replication.rs` (quick), `crates/ro-net-ue/tests/replication_golden.rs` (golden)

**Interfaces:**
- Consumes: Task 14 codecs, Task 3 checksums, Task 17 bunch fixtures.
- Produces:
  - `pub struct NetGuidCache` (instance scope, `udp.netguid.scope = instance`): `assign_dynamic(&mut self) -> NetGuid`, `assign_static(&mut self, path: &ObjectPath) -> NetGuid` (engine CreateFromIndex rules: static/dynamic bit), `lookup`; allocation order injectable for tests
  - `pub struct ConnectionPackageMap` (per connection): which NetGUIDs this connection has seen exported; `fn write_exports(&mut self, guids: &[NetGuid], cache: &NetGuidCache, w: &mut BitWriter)` (path, outer chain, `bHasNetworkChecksum` with checksums from the build layer)
  - `pub fn write_content_block(obj: &dyn Replicated, mask: &FieldMask, ctx: &mut RepContext, w: &mut BitWriter) -> Result<(), EncodeError>` (`bHasRepLayout`, `bIsActor`, sub-object header, `NumPayloadBits`, tape)
  - `pub fn write_rpc<R: ro_protocol::rpcs::Rpc>(rpc: &R, ctx: &mut RepContext, w: &mut BitWriter)` (`WriteIntWrapped(FieldNetIndex, MaxIndex+1)`, `IntPacked NumBits`, params; structs always send=1)
  - Per-connection shadow state: `pub struct RepShadow` with per-field change versions (spec §9.4 invariants: open writes full state; NAK marks fields for resend)

- [ ] **Step 1: Tests:**

```rust
#[test] fn static_and_dynamic_guids_follow_the_engine_bit_rule() { }
#[test] fn exports_are_written_once_per_connection() { }
#[test] fn pc_rpc_bunches_reencode_byte_exact_after_guid_normalization() { /* golden: ClinetLoginPlayerController, ClientSetHUD (+MMOHud_C export), ClientRestart, ChangeAbilty, Client_LoadPlayer, SetZoneName …; assert_non_vacuous */ }
#[test] fn open_writes_full_state_and_later_updates_only_changes() { }
#[test] fn nak_marks_fields_for_resend_for_that_connection_only() { }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-net-ue --test netguid --test replication --test replication_golden` → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(net-ue): NetGUID cache, exports, property and RPC writer with per-connection shadow state`.

### Task 27: `ro-social` — side-service stubs (K22)

**Rules:** K22, K31, R-PROTO-7, R-SEC-1, R-SEC-4, R-ARCH-9 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/auxiliary-sockets.md` §4.1–4.3 (shared-port routing, certificates, minimum stub semantics), §6; `docs/brainstorm/authoritative-source-map.md` §8 (minimum for an error-free connection); Node code `server/components/social-model.js`, `pazar-market.js`, `clan-social-server.js`, `*-socket-server.js` (behaviour reference); `docs/network-architecture.md` §3.3 (heartbeat)

**Files:**
- Create: `crates/ro-social/{Cargo.toml, src/lib.rs, src/config.rs, src/tls.rs, src/clan.rs, src/chat.rs, src/auction.rs, src/subevent.rs}`; Delete `.gitkeep`; Modify root `Cargo.toml` (socketioxide `=0.19.1`)
- Test: `crates/ro-social/tests/stubs.rs` (quick; a Rust Socket.IO client or `tokio-tungstenite` speaking EIO4 over a test certificate)

**Interfaces:**
- Consumes: `ro_protocol::socketio` (Task 15), `ro_login::tls::TlsConfig`.
- Produces:
  - `pub struct SocialConfig { pub bind_ip: IpAddr, pub chat_auction_ports: Vec<u16>, pub clan_ports: Vec<u16>, pub subevent_ports: Vec<u16>, pub game_events_ports: Vec<u16> }` (the last two per Task 5); development default for clan: 2096, 2097 **and 8084** (K94 P11); the game-events listener (3492) runs **without TLS** (plain WS), every other listener with TLS; the subevent and game-events payloads follow the Node prototype (`server/components/*-socket-server.js`) and are `guessed` (register lines from Task 5)
  - `pub async fn serve(cfg: SocialConfig, tls: TlsConfig, shutdown) -> Result<(), SocialError>`: websocket transport only; chat and auction on the same listener told apart by `Host` (spike); clan sends `handshake_login` on connect and answers `get-server`, `get-members`, `buffs` with the cataloged empty forms; `pazarMessage` `MessageType 1` answered; `ClientRegistration`, `chatMessage`, `pazarItems` accepted and logged by shape (no echo, chat is Phase 2); every other event logged by name at `debug`
  - Handshake query values (`session_key`, `TKN`, `character_id`) are logged as present/absent only (R-SEC-1)

- [ ] **Step 1: Tests:** `clan_connect_receives_handshake_login`, `get_server_is_answered_with_the_catalog_shape`, `chat_and_auction_share_a_port_by_host`, `unknown_event_is_logged_not_fatal`, `malformed_payload_does_not_disconnect_the_service`, `session_key_is_not_logged`, `clan_also_listens_on_8084`, `game_events_listener_has_no_tls` (K94 P11).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-social --test stubs` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(social): Socket.IO side-service stubs (K22)`.

### Task 28: `/create-character` and `/select-character`

> **Controller addition (Task 19 review, 2026-12-09):** build on the merged ro-login (`LoginState`, `WorldGateway::session` checked on every request, tokens carry a `kind` claim — a character ticket is not a session token; `LoginState::admit_select` rate-limits selects per account). A character ticket's claims come from a token any client can sign (the K47 key is public): trust only `session_key` + `character_id`, and have World check that the session owns the character. `/create-character`: MorfArray is 123 bytes (246 hex, verified by Task 24), creation rules are Task 20's (K97/K98/K101/K105). `/characters` and `/select-character` `items`: read the character's equipped items (Task 20 start templates can grant equipment) or leave empty with a gap-list row. Refusal texts follow the user's choice (English, our text, guessed). DB tests use TestDb::tx()/pooled().

**Rules:** R-ARCH-5, R-PROTO-7, K37, K45, spec §8 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/PROTOCOL-SPEC.md` §2.3 (the emulator sprays many alias keys: take only the official shape); `docs/account-character-store.md` "Login API" (`/select-character` binds the ticket's character; per-character JWT in `/characters`) and "Creation"; `docs/successful-flow/03-step-server-select-to-character.md`, `04-step-zone-connect-tcp.md`; `docs/brainstorm/authoritative-source-map.md` §7
- inspiration (HDKO, not evidence): `core/db/GameLoginRules.h` (an account without a nation yet is "choose nation", not an error)

**Files:**
- Create: `crates/ro-login/src/handlers/{create_character.rs, select_character.rs}`; Modify `src/router.rs`
- Test: `crates/ro-login/tests/characters.rs` (quick), extend `api_db.rs` (db)

**Interfaces:**
- Consumes: `ro_content::creation` (Task 20), `CharacterRepo` (Task 12), `WorldGateway` (Task 19, implemented over World in Task 34; a fake in tests), `ro_protocol::http` (Task 7).
- Produces:
  - `/create-character`: request → `CreateRequest` (lenient ids, R-PROTO-7) → `validate` → `initial_character` → `CharacterRepo::create` → cataloged response; every `CreateRejection`/`CreateCharacterError` maps to the official error envelope (codes from Task 7's catalog or from the client RE of Task 6 (K93); guessed otherwise → register)
  - `/select-character`: the ticket's character must belong to the caller's account; `WorldGateway::select` → `ZoneTicket` → cataloged response (`ZoneIP`, `ZonePort` = the zone endpoint's UDP port, and the other keys of the official shape); a character whose zone has no running instance is refused with the envelope (Phase 1 runs only zone 7000; logged at `warn`)

- [ ] **Step 1: Tests:** `create_then_list_shows_the_new_character`, `create_mage_succeeds_with_guessed_vitals`, `create_kurian_is_refused`, `duplicate_name_is_refused_with_the_envelope`, `select_foreign_character_is_refused`, `select_returns_the_dorion_endpoint`, `second_nation_on_one_account_is_refused` (`account_account_id_nation_key`).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-login --test characters` → red → implement → green; `--test api_db` → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(login): create-character and select-character`.

### Task 29: Character save and load across logout and restart

> **Controller addition (Task 16 review, 2026-12-09):** a final save reports `SaveCommitted::{Saved, NotLoaded, Failed}`; World releases the barrier on `Failed` (error line + metric). A final save refused by `try_enqueue` (`PersistFull::Full`, job returned boxed) is re-offered on the next tick, never dropped and never reported Saved. Periodic save every 60 s (K91 9) staggered per player from join (K94 P13). Start-template items (K101) are loaded with the character; the derived stats (Task 23 player/stats.rs) need their item terms.

> **Controller addition (Task 21 review, 2026-12-08):** Every `TcpAdmission` ends in exactly ONE `player_left(character, admission, final_save)` — including a join that failed inside the instance and every leave reason; graceful instance shutdown reports each player's final save before World releases its barrier.

**Rules:** spec §11.4, R-ARCH-1, R-ARCH-7, R-RUST-3 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/account-character-store.md` "Known open items" (Node never wrote gameplay back: no prior art)
- inspiration (HDKO, not evidence): `docs/server/PersistenceSystem.md` (snapshot by value; never save a character that was not fully loaded), `docs/DATA_INTEGRITY_AUDIT.md` "Landing 2"–"Landing 3" and "Verification" (the logout save must be the one that lands), `docs/server/Cadences.md`

**Files:**
- Modify: `crates/ro-game/src/player/mod.rs`, `crates/ro-game/src/instance/{tick.rs, input.rs}`, `crates/ro-game/src/world/session.rs`
- Test: `crates/ro-game/tests/save.rs` (quick), `crates/ro-game/tests/save_db.rs` (db)

**Interfaces:**
- Consumes: Tasks 16, 21, 23.
- Produces:
  - Instance `persist` phase: every `save_interval_s` (config, 60 s per K91, guessed → register) a `PersistJob::Snapshot` per player via `try_enqueue`, each player's timer starting at its join so the saves are spread over the interval (K94 P13); on `PlayerLeave` (logout, disconnect, replaced, instance shutdown) a `FinalSave` whose `SaveCommitted` is forwarded to World (`player_left`) — the handover barrier of Task 21
  - Saved in Phase 1: zone, position, yaw, appearance, level, exp, health, mana, gold, `game_total_seconds`, `logged_out_at` (the spec criterion needs zone, position, appearance)
  - World's `resolve_tcp_login` (Task 21) loads the row after the barrier; the instance receives it inside `PlayerJoin` and never touches the DB

- [ ] **Step 1: Tests:** `moved_player_logs_out_and_comes_back_at_the_same_position`, `final_save_is_committed_before_the_next_admission`, `restart_loads_the_last_committed_snapshot` (db: write, drop everything, new World/instance, load), `persist_full_queue_does_not_block_the_tick`, `periodic_saves_are_spread_over_the_interval` (K94 P13), `failed_join_sends_no_final_save_but_still_releases_the_barrier` (K94 P10: a player that was never fully loaded is never saved; World still gets `player_left` so the barrier opens).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test save --test save_db` → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): periodic and final character saves with the handover barrier`.

---

## Wave 3

### Task 30: `ro-net-ue` bunches, channels and reliability

> **Controller addition (Task 25 review, 2026-12-09):** use the merged ro-net-ue API: `read_datagram(bytes, dir)` → `Datagram::{Handshake, Connection}`; `finish_packet` returns `Result` (an oversized packet is refused, never sent); `PacketNotify::write_header(w, jitter_clock_ms: Option<u32>) -> Result<u16, EncodeError>` returns the packet's sequence; receive in engine order `accepts` → `on_received` → `ack_received`/`nak_received`, checking `is_waiting_for_history_flush` before bunches; a header refused by `accepts` (AckSequenceMismatch) closes the connection; `HandshakeOutcome::Accepted { client_id, restarted, ack, sequences: Option<InitialSequences> }` (`None` after a restart: keep the connection's sequences). Secret rotation is 15 s + random 0..5 s (not ±5 s). **K107:** a non-handshake packet from an unknown address is passed to `StatelessHandshake::on_packet` (rate-limited RestartHandshake), not dropped; a RestartResponse moves the existing connection to the new address.

> **Controller addition (Task 26 review, 2026-12-09):** an export section (package-map exports) is never split across partial bunches — the client reads each raw bunch's exports before reassembly; `write_exports` returns sections already bounded to one bunch. Delivered/lost notifications are mapped from the 14-bit wire sequence to Task 26's `PacketId` (never pass the wire sequence through). `net_initial` comes from the channel (true only until the open bunch is sent; a reliable resend never makes it initial again).

**Rules:** R-PROTO-5, R-PROTO-7, R-TEST-3 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/pc-rpc-sequence.md` "iter-61" (the join burst overflow, NAK resend, keep-alive) and "Tests" (`tests/pcap-golden/lib/client_bunch_model.js`: an engine-derived client model, a template for the simulated client of Review Focus 1); `server/components/packet-notify.js`; `docs/udp-nmt-bunch-format.md`; `docs/pcap-0084-pc-exact-decode.md` (partial bunches of the first join packet); `docs/live-kick-investigation.md` (datagrams ≤ 1024 bytes, dangling PartialInitial bunches); `docs/actor-channel-failure-loop.md`, `docs/test-attacks.md`

**Files:**
- Create: `crates/ro-net-ue/src/{bunch.rs, channel.rs, reliable.rs, conn.rs}`
- Test: `crates/ro-net-ue/tests/channels.rs` (quick), `crates/ro-net-ue/tests/bunch_golden.rs` (golden)

**Interfaces:**
- Consumes: Task 25 (`PacketNotify`, `finish_packet`), Task 8 (`BunchHeader`), NMT codec (Phase 0).
- Produces:
  - `pub struct UeConnection` (`Send`, movable from the endpoint to an instance): `on_datagram(&mut self, bytes: &[u8], now) -> Result<Vec<Incoming>, ConnError>` with `Incoming::{Control(NmtMessage), ActorBunch { channel: ChannelIndex, bunch: BunchPayload }, ChannelClosed(ChannelIndex)}`; `send_control(&mut self, msg: &NmtMessage)`; `open_actor_channel(&mut self) -> ChannelIndex`; `send_bunch(&mut self, ch, payload, reliable: bool)`; `close_channel(&mut self, ch, reason)`; `poll_transmit(&mut self, now) -> Vec<Vec<u8>>` (pacing: at most the free window; keep-alive when idle every `udp.keepalive_ms` and reset-header history size from the Task 8 facts, K94 P12)
  - Partial bunches split at `MAX_PACKET_BYTES` and reassembled on receive; reliable bunches resent in order on `Lost`
  - Channel indices: control 0; actor channels allocated as the engine does (the capture's PC ch 3 and pawn ch 43 are values of one session; tests compare normalized indices)

- [ ] **Step 1: Tests:**

```rust
#[test] fn join_burst_larger_than_window_is_paced_and_nak_resent() {          // Review Focus 1
    /* 400 reliable bunches queued; simulated client acks with 10 % loss → all delivered in order, in-flight never > 256 */ }
#[test] fn no_datagram_exceeds_1024_bytes_or_ends_in_zero() { }               // Review Focus 1
#[test] fn partial_bunches_reassemble() { }
#[test] fn captured_bunch_headers_roundtrip() { /* golden udp-bunches.jsonl, assert_non_vacuous */ }
#[test] fn bunch_on_unopened_channel_is_an_error_not_a_panic() { }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-net-ue --test channels --test bunch_golden` → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(net-ue): bunches, channels, partial bunches and reliable resend`.

### Task 31: Zone endpoints and routing (token → instance)

> **Controller addition (Task 25 review, 2026-12-09):** use the merged ro-net-ue API: `read_datagram(bytes, dir)` → `Datagram::{Handshake, Connection}`; `finish_packet` returns `Result` (an oversized packet is refused, never sent); `PacketNotify::write_header(w, jitter_clock_ms: Option<u32>) -> Result<u16, EncodeError>` returns the packet's sequence; receive in engine order `accepts` → `on_received` → `ack_received`/`nak_received`, checking `is_waiting_for_history_flush` before bunches; a header refused by `accepts` (AckSequenceMismatch) closes the connection; `HandshakeOutcome::Accepted { client_id, restarted, ack, sequences: Option<InitialSequences> }` (`None` after a restart: keep the connection's sequences). Secret rotation is 15 s + random 0..5 s (not ±5 s). **K107:** a non-handshake packet from an unknown address is passed to `StatelessHandshake::on_packet` (rate-limited RestartHandshake), not dropped; a RestartResponse moves the existing connection to the new address.

> **Controller addition (Task 18 review):** the TCP handshake order is verified: the client sends c2s 0x79 first and the server answers with the 0x78 nonce frame (captures #1074/#1075; any text below saying "the server frame is first" is superseded). Use the merged API: `TcpConn::new(CipherKey, TcpLimits, Arc<dyn Clock>)` once per server, then `conn.accept(stream, &mut rng)`; `PlayerJoin.tcp_out` carries `TcpSender` (not `mpsc::Sender<OutboundTcp>`; `writer.sender()` then spawn `writer.run()`). Wrap `accept` in a handshake timeout well under the client's 5 s 0x79 retry. Record `PeerViolation`s from `accept` and `next()` with ViolationCounters. Compressed c2s 0x04 envelopes are accepted (K104). Add queue-depth and dropped-frame metrics (spec §10); rate-limit the FloodRate warn logs.

> **Controller addition (Task 21 re-review):** `InstanceInput::PlayerLeave` and the instance's player record carry the `AdmissionId`; the instance ignores a leave whose admission does not match its player. The instance calls `hand_over` only after `add_player` succeeds; otherwise it reports `NotLoaded` itself. Rate-limit the login API selects per account (each select can send a `PlayerLeave` into the instance queue while the old record stands).

> **Controller addition (Task 21 review, 2026-12-08):** Use `EndpointId` and the `AdmissionId` of `TcpAdmission`. A K94 P6 identity mismatch, a lost connection before `PlayerJoin` or a failed send must end the admission with `player_left(NotLoaded)` (the TcpAdmission drop guard does this; never leak an admission).

**Rules:** spec §8 "Network routing", R-ARCH-9, R-ARCH-1, R-SEC-3, R-RUST-6 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/client-login-response-shape.md` (TCP 0x01 option strings; `docs/breakthrough-2026-12-03.md` adds `EosPuid`/`EosToken`), `docs/pcap-udp-handshake-SOLVED.md` (NMT_Login URL), `docs/zone-nmt-handshake.md`, `docs/account-character-store.md` "Field mapping and fail-loud rule" (zone login refusal rules); `docs/PROTOCOL-SPEC.md` §1.3 (TCP port = UDP port + 20000; its "c2s 0x79 first" order is outdated, `catalog/tcp/facts.toml` `tcp.cipher.nonce_opcode`: the server frame is first)
- inspiration (HDKO, not evidence): `docs/server/AccountSession.md` gate 2 (the zone repeats the duplicate check because a client can skip the login server)

**Files:**
- Create: `crates/ro-game/src/zone/{endpoint_tcp.rs, endpoint_udp.rs}`, `crates/ro-game/src/world/routing.rs` (extend)
- Test: `crates/ro-game/tests/endpoint.rs` (quick, loopback sockets)

**Interfaces:**
- Consumes: Tasks 18, 21, 25, 30.
- Produces:
  - `pub struct ZoneEndpointConfig { pub public_ip: IpAddr, pub udp_port: u16, pub zone_ids: Vec<ZoneId> }` (TCP port = `udp_port + facts::TCP_PORT_OFFSET`)
  - `pub async fn run_tcp_endpoint(cfg, world: WorldHandle, deps) -> Result<(), EndpointError>`: accept → `TcpConn::accept` → first message must be c2s 0x01 `LoginType=1` (`tcp.login.first_login_type`): parse the option string (`SessionKey`, `MyCharacterId`, `MyUserId`, `MyAccountName`; other options logged at debug and ignored, K85/G-P1-09) → `world.resolve_tcp_login` → compare `MyUserId` and `MyAccountName` with the admission's account (K94 P6; a mismatch is refused with s2c 0x01 `result_refused` and an `UnexpectedMessage` violation, values never logged) → `InstanceInput::PlayerJoin(Box<PlayerJoin>)` with `PlayerJoin { admission: TcpAdmission, tcp_out: mpsc::Sender<OutboundTcp> }` (this task adds the variant); the endpoint keeps a reader task that decodes c2s messages into `InstanceInput::Tcp` (spec §10: I/O tasks decode, the tick only drains); a refused credential answers s2c 0x01 `result_refused` with a reason and closes
  - `pub async fn run_udp_endpoint(cfg, world, deps) -> Result<(), EndpointError>`: one socket; `StatelessHandshake` for unknown addresses; after `Accepted`, a `UeConnection` per address runs NMT Hello → Challenge → Login at the endpoint; NMT_Login URL option `GuidHash` (`udp.token.login_option`) → `world.resolve_udp_login` → the `UeConnection` is moved to the instance as `InstanceInput::UdpAttach { character: CharacterId, addr: SocketAddr, conn: Box<UeConnection>, out: mpsc::Sender<OutboundDatagram> }` (this task adds the variant); datagrams from that address then go to the instance inbound queue; non-handshake datagrams from unknown addresses are dropped (metric); outbound datagrams come back through a bounded queue to the socket task
  - Windows: `WSAECONNRESET` on `recv_from` is logged and ignored (also `SIO_UDP_CONNRESET` off via `socket2` where available)

- [ ] **Step 1: Tests:**

```rust
#[tokio::test] async fn connection_reset_from_one_client_keeps_the_port_serving_others() { }   // Review Focus 2
#[tokio::test] async fn tcp_login_with_unknown_session_key_is_refused_and_closed() { }
#[tokio::test] async fn udp_datagrams_of_an_admitted_address_reach_the_instance() { }
#[tokio::test] async fn datagram_from_unknown_address_without_handshake_is_dropped() { }
#[tokio::test] async fn first_tcp_message_other_than_login_is_a_violation() { }
#[tokio::test] async fn tcp_login_with_a_foreign_user_id_or_account_name_is_refused() { }   // K94 P6
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test endpoint` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): zone TCP and UDP endpoints with credential routing to the instance`.

---

## Wave 4

### Task 32: Zone TCP session in the instance

> **Controller addition (Task 31 review, 2026-12-09):** consume the merged endpoint inputs: `InstanceInput::PlayerJoin(Box<PlayerJoin { admission, tcp_out: TcpSender }>)`, `Tcp`, `PlayerLeave { admission, reason }` and `UdpDetached { character, link }`; apply `PlayerJoin`/`PlayerLeave` in queue order within one tick; ignore a leave or detach that is not the player's current admission/link. Build the player with Task 23's `Player::from_row(row, PlayerEntry, &Content)`: load the account's bank money with the character (not from /login), allocate the session slot, take the start time from the injected clock, allocate the actor id from the configured range (must not overlap level NPC actor ids). Send Task 23's `login_burst` on c2s 0x01, the 0x03/01 compact/full writers on c2s 0x03/03 and 0x03/01. Task 29 owns the save/load and the periodic save; Task 33 owns UdpAttach. No await in the tick (R-ARCH-1); state changes in apply (R-ARCH-2).

**Rules:** R-PROTO-6, R-PROTO-7, R-ARCH-1/2, R-SEC-3 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/tcp-field-matrix.md` (c2s 0x02 SmoothSync, 0x03 subs, 0x80, 0x82, 0x05/01, 0x18/01); `data/tcp-reply-plan.json`; `docs/pc-rpc-sequence.md` "Zone TCP self state"; `docs/live-kick-investigation.md`; `docs/timing-audit.md` (reply immediately); `docs/pcap-c2s-parser-spec.md` §A.2–A.4 (§A.4.5 anti-cheat token on 0x19: Phase 2); `docs/opcode-implementation-complete.md` (Node handler status: behaviour reference)

**Files:**
- Create: `crates/ro-game/src/zone/tcp_session.rs`; Modify `crates/ro-game/src/instance/input.rs`
- Test: `crates/ro-game/tests/tcp_session.rs` (quick)

**Interfaces:**
- Consumes: Tasks 23, 31.
- Produces:
  - On `PlayerJoin`: `Player::from_row`, the login burst (Task 23) through the player's TCP sender (`try_send`)
  - c2s handling (catalog messages with codecs): 0x03 sub 3 → self identity, sub 1 → self state in the 0x04 envelope (prototype finding: the client sets `ClinetReplication` only after it, `docs/live-kick-investigation.md` item 5), 0x03 sub 5 / sub 0x0a per Task 4's resolution, 0x02 SmoothSync → `MoveTo` effect candidate (speed check in Task 36), 0x80 ping → 0x80 reply, 0x82 client report → kept and logged, no kick, no verification (K91, G-P1-12; verification is a Phase 8 gap-list item), 0x05/01 per catalog, 0x18/01 per catalog
  - Unknown or layout-less c2s opcode (G-P1-27) → `UnknownOpcode` violation at `warn`, frame dropped, connection kept (K91)
  - TCP disconnect → `PlayerLeave { reason: Disconnected }`

- [ ] **Step 1: Tests:** `join_sends_the_burst_before_any_other_message`, `self_state_request_is_answered_in_the_envelope`, `ping_is_answered`, `unknown_opcode_follows_the_policy`, `tcp_close_leaves_the_instance_with_a_final_save`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test tcp_session` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): zone TCP session handling in the instance`.

### Task 33: UDP join — Welcome, actor channels and pawn replication

> **Controller addition (Tasks 30/31 reviews, 2026-12-09):** the connection is ro-net-ue's `UeConnection` (Task 30): make `UdpAttach.conn` a `Box<UeConnection>` (or give `UdpConnector` an associated `Conn` type) — never downcast a trait object. Drive it per tick: `on_datagram` → `Incoming::{Delivered, Lost}(PacketId)` → `ConnectionPackageMap::on_delivered/on_lost` and `RepShadow` (via `BunchSent { bunch, packets }`), `ExportCommit { bunch, section, packet }` → `commit`; check `is_net_ready(ch)` / `is_replication_paused(ch)` before replicating; `bunches_dropped()` after `poll_transmit`. Handle `InstanceInput::UdpDetached { character, link }` (ignore a link that is not the player's current one). An NMT decode failure closes the connection (engine ControlChannelMessageUnknown). Known difference to record: `RepShadow::on_lost` skips fields superseded by a later bunch, while the engine resends the whole lost changelist (same end state, different bytes). Credentials: the GuidHash from World (single use, 60 s, K91); the UDP NMT_Login MyUserId is not compared (hardening, documented).

> **Controller addition (Task 25 review, 2026-12-09):** use the merged ro-net-ue API: `read_datagram(bytes, dir)` → `Datagram::{Handshake, Connection}`; `finish_packet` returns `Result` (an oversized packet is refused, never sent); `PacketNotify::write_header(w, jitter_clock_ms: Option<u32>) -> Result<u16, EncodeError>` returns the packet's sequence; receive in engine order `accepts` → `on_received` → `ack_received`/`nak_received`, checking `is_waiting_for_history_flush` before bunches; a header refused by `accepts` (AckSequenceMismatch) closes the connection; `HandshakeOutcome::Accepted { client_id, restarted, ack, sequences: Option<InitialSequences> }` (`None` after a restart: keep the connection's sequences). Secret rotation is 15 s + random 0..5 s (not ±5 s). **K107:** a non-handshake packet from an unknown address is passed to `StatelessHandshake::on_packet` (rate-limited RestartHandshake), not dropped; a RestartResponse moves the existing connection to the new address.

> **Controller addition (Task 26 review, 2026-12-09):** an export section (package-map exports) is never split across partial bunches — the client reads each raw bunch's exports before reassembly; `write_exports` returns sections already bounded to one bunch. Delivered/lost notifications are mapped from the 14-bit wire sequence to Task 26's `PacketId` (never pass the wire sequence through). `net_initial` comes from the channel (true only until the open bunch is sent; a reliable resend never makes it initial again).

> **Controller addition (Task 23 review, 2026-12-09):** `Player::from_row(row, PlayerEntry, &Content)`; writers return `Result`; the 0x31 writer follows the UDP AuthorizeEnterGame. The player actor id (ActorIdAllocator range from config) must not overlap the level NPC actor ids (Task 35); it equals the pawn's IRep.

**Rules:** R-PROTO-6, R-PROTO-9, R-ARCH-4, R-PROTO-8, R-TEST-3/4, K85 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/pc-rpc-sequence.md` "Sequence", "iter-61" (`Client_UpdateServerTime` in its own datagram; replies to one c2s datagram leave together), "Tests"; data `data/pcap-rpc-sequence.jsonl`, `data/pcap-packet-ordering.jsonl`, `data/rpc-value-matrix.json` + `docs/rpc-value-matrix.md`, `data/rpc-value-semantics.json`, `data/ch44-socialgamestate-tick-decoded.jsonl` (`SocialGameState_C` updates); `docs/bp-zone-entry-requirements.md` §2–3; `docs/loading-screen-exit-analysis.md` §A; `docs/iter-25-replayout-field-emission.md` §3; `docs/handle-matrix.md`; `docs/test-full-session-flow.md`, `data/flow-missing-inventory.md` (whole-flow comparison)

**Files:**
- Create: `crates/ro-game/src/zone/udp_join.rs`, `crates/ro-game/src/player/{replicated.rs, rpc_out.rs}`
- Modify: `catalog/udp/constants.toml` / build layer (observed values the server must send, e.g. `ClientCapBandwidth` 100000, HUD class path; each with `source`)
- Test: `crates/ro-game/tests/udp_join.rs` (quick), `crates/ro-game/tests/udp_join_golden.rs` (golden)

**Interfaces:**
- Consumes: Tasks 14, 23, 24, 26, 30, 31; `Content` (zone 7000 level path).
- Produces, in this order (prototype `docs/pc-rpc-sequence.md` "Sequence" and the capture, pinned by the golden test):
  1. NMT Welcome (`LevelName` = `ZoneTable::default_level(7000).level_path`, `GameName`, empty `RedirectURL`), handle Netspeed and Join;
  2. open PlayerController (`MMOPlayerController_C`) with `ClinetLoginPlayerController` (zone number, camera from the start point), `ClientSetHUD` (+ HUD class export), `ClientVoiceHandshakeComplete`, `ClientEnableNetworkVoice(false)`, `ClientCapBandwidth(constant)`, `ClinetSendNft([])`;
  3. `ClientRestart`, `ClientSetViewTarget`, `ClientSetCameraMode`, `ClientSetRotation`, open the pawn (`ModularPlayerCharacter_C`: RemoteRole/Role, MaxHp, MaxMana, gear score from `Player`), `ChangeAbilty`, `PlayerPostBegin`, `Client_SetAutoLootingOptionsResult` (K85: struct members without meaning empty), PC `Pawn` property;
  4. open PlayerState (`MMOPlayerState_C`), `SocialGameState_C`, `WorldSettings`;
  5. replies: `ServerCheckClientPossessionReliable` → `ClientRetryClientRestart` while not acknowledged; `ServerVerifyViewTarget` → `ClientSetViewTarget`; `AuthorizeEnterGame` → `Client_LoadPlayer`, `SetZoneName` (name from content, number, flag), `Client_UpdateServerTime` (server clock, unit per Task 4); `ServerAcknowledgePossession` → recorded; `ServerGetEventStatusMap` → `ClientRecvEventStatusMap([])`; `GetServerQuest` → `UpdateAcceptedCompletedQuests([])`, `ClientReciveAnimalsInfo([])`, `ClientReciveCraftInfo` (K85 empty), `ClinetRecvSkillOpen`, `ClientExternalBonusInfo` (K85 empty); `Server_SetMyMacAddressAndHardwareID` → logged as a signal (spec §13, values never logged); `ServerSetSpectatorLocation` → ignored; `ServerShortTimeout` → acknowledged per catalog;
  6. not sent: `Client_ReceiveSystemMessage` (K85), `AntiCheatMessageToClient` (G-P1-29), `Client_UpdateSequentialDetails` only if its struct is K85-empty-capable (else not sent, noted);
  7. `SocialGameState_C` property updates at `udp.net_update_hz` (observed 10 Hz, K91) on the replicate phase of the 30 Hz tick (every third tick).
  - `Player::replicated()` projects `Unit` into the generated `*Rep` structs in `apply` only (R-ARCH-4).

- [ ] **Step 1: Tests:**

```rust
// udp_join_golden.rs
#[test] fn join_channel_opens_reencode_byte_exact_with_capture_values() {
    /* PC, pawn, PlayerState, SocialGameState_C, WorldSettings opens: Player built from the fixture's decoded values,
       NetGUIDs normalized → bits equal; assert_non_vacuous */ }
#[test] fn join_message_order_matches_the_capture() { }
// udp_join.rs
#[test] fn possession_check_is_answered_until_acknowledged() { }
#[test] fn authorize_enter_game_gets_load_player_zone_name_and_time() { }
#[test] fn system_message_and_anticheat_are_never_sent() { }
#[test] fn hardware_id_values_are_not_logged() { }
```

- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test udp_join --test udp_join_golden` → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): UDP join, actor channels, pawn replication and the PlayerController RPC sequence`.

### Task 34: `ro-server` wiring, configuration and shutdown

> **Controller addition (Tasks 16/19/23/27 reviews, 2026-12-09):** (1) logging: `init_logging` caps the targets in `ro_social::PACKET_LOGGING_TARGETS` (socketioxide, engineioxide, tungstenite …) at `info` whatever the configured level (they log raw packets with session keys at debug/trace), with a trace-level leak test. (2) `WorldGateway::session` is `session_account(key).map(|a| a.id)`; the login API checks the live session on every request after /login (the K47 signing key is public). (3) ro-social's character directory resolves the character from the session key and compares it with the client's claimed character_id (never trust the claim). (4) persistence: `spawn_writer(Arc<R>, PersistConfig, clock)`; `drain()` → `Result<usize, WriterGone>` at shutdown within its deadline; timers use tokio time (the injected clock measures latency only). (5) Task 23: the player actor-id range is configuration and must not overlap level NPC actor ids; the account's bank money is loaded with the character, not taken from /login. (6) Task 19: login dev_bind (plain HTTP) only on loopback.

> **Controller addition (Tasks 28/31 reviews, 2026-12-09):** World's `Selection` gains `zone: ZoneId` and a 1-based `channel: u32` (the instance's position among its zone's instances in registration order, the order `fill_first` uses); `wiring.rs` copies both into ro-login's `ZoneTicket { zone, channel }`; test: the second instance of one zone gives channel 2 ("Dorion 2"). Wire the zone endpoints (`ZoneEndpointConfig` incl. `endpoint`, `bind_ip`, `tcp_max_connections`), the net-driver timeout facts (`udp.net_driver.*`), and stop endpoints by cancelling their tasks.

> **Controller addition (Tasks 29/32/33/35/36 reviews, 2026-12-09):** production wiring of everything the instance now needs: `spawn_writer(Arc<R>, PersistConfig, clock)` and `InstanceDeps { persist: PersistHandle, save_interval: PersistConfig::save_interval_s, session: TcpSessionDeps, … }`; drain the writer at shutdown within its deadline (`drain() -> Result<usize, WriterGone>`); `InstanceConfig.player_actor_ids` and the NPC range `npc_actor_ids` (suggest NPC ids from 257, ending below the players' first id; `set_zone` refuses an overlap), `ZoneSetup::from_content(…, npc_actor_ids)` with the WorldSettings actor name taken from the level's map_replicated_actor WorldSettings row (not hard-coded); `InstanceDef { zone, channel }`; `ZoneNet::new` with the players' range; `TcpSessionDeps { content, social ports, events, speed_check: SpeedCheckConfig (K91 25 %/1 s, K108) }` once Task 36 merges; `ro_social::packet_log_directives()` in `init_logging`; the zone endpoints (Task 31) with `tcp_max_connections`; the panic profile must stay unwinding (Task 29 relies on it — never set panic = "abort").

> **Controller addition (Task 18 review):** call `TcpLimits::validate()` at boot (it must also reject `flood_grace_ms = 0` and a byte bucket smaller than the largest frame).

> **Controller addition (Task 21 review, 2026-12-08):** The production World RNG is a CSPRNG: enable `rand`'s `sys_rng` (or `std_rng` seeded from the OS) in ro-server. Config carries World `queue_capacity`, `credential_ttl_ms = 60000` (K91), `session_ttl_s`, channel capacity; bound `tick_hz` (Task 13 review) and pick `inbound_capacity` (guessed row).

**Rules:** R-ARCH-5, R-ARCH-9, R-ARCH-10, spec §11.4 shutdown, R-SEC-2 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/server-emulator-setup.md` (hosts redirection, ports); `docs/brainstorm/authoritative-source-map.md` §8 (ports)
- inspiration (HDKO, not evidence): `game/core/ShutdownCoordinator.{h,cpp}` (idempotent latch, completion gate, bounded drain), `apps/game-server/main.cpp:56-80, 204-268` (SIGINT/SIGTERM/SIGBREAK, the Windows console-close handler, one shutdown path; the admin command hops to the main thread), `docs/admin-api.md` (own runtime, loopback/token/CIDR, bounded event ring with a drop counter), `game/admin/SessionRegistry.h`, `core/db/PersistedLayoutVersion.h` (HDKO only warns on a newer database; our boot refuses a build mismatch: no change)

**Files:**
- Create: `crates/ro-server/src/{wiring.rs, shutdown.rs}`; Modify: `crates/ro-server/src/{config.rs, boot.rs, main.rs}`, `config/development.toml` (`tick_hz = 30`, K91; TLS paths into `certs/`), `config/production.toml`
- Modify: `crates/ro-admin` command registry (`/sessions`, `/world/instances` from World)
- Test: `crates/ro-server/tests/wiring.rs` (db), extend `crates/ro-server/tests/config.rs` (quick)

**Interfaces:**
- Consumes: `LoginConfig`, `SocialConfig`, `WorldConfig`, `PersistConfig`, `TcpLimits`, `ZoneEndpointConfig`, speed-check config (Task 36 adds its section), `ContentHandle`.
- Produces:
  - `Config` gains `login`, `social`, `world`, `persistence`, `net`, `zone_endpoints: Vec<ZoneEndpointConfig>`, `speed_check` (each section is the crate's own serde struct)
  - Boot order after Phase 0's: content load → persistence writer → World → Dorion instance (zone 7000) → zone endpoints → social → login (last, so no login is accepted before the world runs)
  - `WorldGateway` implemented over `WorldHandle` in `wiring.rs` (the only place both crates meet)
  - Shutdown (`crates/ro-server/src/shutdown.rs`): **one idempotent path** for Ctrl+C, the Windows console close and system shutdown (`tokio::signal::windows::ctrl_close`/`ctrl_shutdown`), SIGTERM and the admin `shutdown` command; a second signal while shutting down does not re-run it (K94 P8). Order: stop login and endpoints from accepting → instances push final saves → `PersistHandle::drain` until `persistence.drain_deadline_s`, every character not saved logged at `error` (K94 P9, spec §11.4) → admin last; each step printed per the K95 standard (Task 13b)
  - Port-taken error message names the port and the service (`EADDRINUSE`), so a running Node server is reported (K38)

- [ ] **Step 1: Tests:** `development_config_has_every_phase1_section`, `boot_starts_login_after_world_and_endpoints`, `shutdown_drains_persistence_before_exit`, `port_in_use_names_the_service`, `admin_sessions_lists_the_joined_player`, `second_signal_does_not_rerun_shutdown`, `admin_shutdown_uses_the_same_path` (K94 P8), `shutdown_with_the_database_down_ends_at_the_deadline_and_logs_unsaved_characters` (K94 P9).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-server --test wiring --test config` → red → implement → green.
- [ ] **Step 3: Verify by hand (controller):** queue run `scripts/build.bat`; start `scripts\start.bat development` with a local config override on free ports (Node keeps running until Task 37, K91); `curl -k https://127.0.0.1/check` answers; Ctrl+C → `shutdown complete` after `persistence drained`.
- [ ] **Step 4: Queue affected → green. Step 5: Commit** — `feat(server): phase 1 wiring, configuration and ordered shutdown`.

---

## Wave 5

### Task 35: Dorion level actors and `InitNpcClinet`

> **Controller addition (Tasks 22/33 reviews, 2026-12-09):** content API (Task 22): `NpcTable::level_actors(level_path) -> &[LevelActor { actor_name, actor_class, npc_id: Option<NpcId>, placement: Option<Placement { location_cm, rotation }> }]` (placement None only for WorldSettings) and `NpcTable::init_seed(npc_id) -> Option<&NpcInitSeed { name, npc_type, selling_group, level, title, box_drop_type, maximum_health, status }>` — 27 of the 31 HP values are guessed (10000, K106); migration 0014 (map_replicated_actor, npc_stat seed, box_drop_type). Instance side (Task 33): `zone::world_actors` (`ZoneSetup` / `ZoneNet`: NetGUID cache, level, SocialGameState_C, WorldSettings — Task 34 passes the WorldSettings actor name, `WorldSettings_1` for L_Dorion), actor channels via `UeConnection::open_actor_channel`, `replicate_into` in apply only, package-map/RepShadow booking, `is_net_ready`/`is_replication_paused`. Open all 47 Dorion NPC_C actors + the replicating chat area + WorldSettings for each player (K106; relevancy is a later phase); answer the client's `ServerGetNpcClinet` with `InitNpcClinet` from `init_seed` (never trust the requested actor; unknown → no answer + violation). NPC actor ids must not overlap the player actor-id range (Task 23/34). WorldGravityZ (-980) is an engine/class default, not a table column. R-PROTO-9: values from content/catalog only.

**Rules:** K35, R-PROTO-9, R-PROTO-6, R-TEST-3/4 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- `docs/brainstorm/authoritative-source-map.md` §9a, §10; prototype `docs/pc-rpc-sequence.md` "ch=338 verdict" and "Sequence" (1911 → 1917); `docs/l-dorion-contentblock-wire-format.md`; data `data/level-actor-opens.jsonl`, `data/l-dorion-channel-actors.jsonl`, `data/static-actor-classes.json`; `docs/monster-info.md`, `docs/worldmap-pois.md`

**Files:**
- Create: `crates/ro-game/src/zone/level_actors.rs`
- Test: `crates/ro-game/tests/level_actors.rs` (quick), `crates/ro-game/tests/level_actors_golden.rs` (golden)

**Interfaces:**
- Consumes: Tasks 2, 22, 33; `NpcTable::level_actors("/Game/Maps/Dorion/L_Dorion")`, `NpcTable::init_seed`.
- Produces:
  - At join (after step 4 of Task 33), open a channel for every `map_replicated_actor` row of the level (stably named: exported by path, static NetGUID), with the class's open properties from content and CDO defaults; no relevancy filter in Phase 1 (K91; AOI is Phase 2)
  - `ServerGetNpcClinet(path)` → `InitNpcClinet` with the NPC's export and `npc_init_seed` values; an NPC without a seed row is answered with nothing and logged once (not an error)
  - The outer NPC actor NetGUID is exported before any reference to it (prototype finding ch 338/341)

- [ ] **Step 1: Tests:** golden `level_actor_opens_reencode_byte_exact_with_capture_values` (NetGUID-normalized, `assert_non_vacuous`), `init_npc_reply_matches_the_capture_for_seeded_npcs`, `every_seeded_actor_is_opened_once_per_connection`, `unseeded_npc_request_is_ignored_and_logged_once`, `no_reference_to_an_unexported_guid`.
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test level_actors --test level_actors_golden` → red → implement → green.
- [ ] **Step 3: Register binaries; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): Dorion level actor channels and InitNpcClinet from the seed (K35)`.

### Task 36: Speed check on the effective movement speed (K96)

> **Controller addition (Task 32 review, 2026-12-09):** the merged zone TCP session (crates/ro-game/src/zone/tcp_session.rs) turns c2s 0x02 SmoothSync into a `MoveTo` proposal and refuses only non-finite positions; Task 36 adds the speed check there, in the apply phase, using the K96 effective speed (overwrite model from Task 4; walk 150 / run 450 live reads; K91 speed anchor + 25 %/1 s tolerance; per-mode limit K94 P7). A violation is recorded via ViolationCounters (R-SEC-3), never a panic; the K99/K91 decisions on what to push back to the client apply.

> **Controller addition (peer BP bytecode, 2026-12-08):** the client keeps ONE speed slot, `SpeedPercend`, overwritten by the latest MagicType4 speed effect (`Speed/100`; types 22/47 freeze/root → 0; no stacking, no sum/product/max); the mount swaps the base (`MaxWalkSpeed`) independently. Model the effective speed as base(walk/run/mount) × the latest speed slot — not additive or multiplicative stacking. Still open: native base×pct vs base×(1+pct) and any clamp (live read). Evidence: `.superpowers/sdd/phase-1/peer-re-followups.md`, summarised in `docs/phase-1/character-values.md` §5.

**Rules:** K18, K93, K94 (P7), K96, R-ARCH-4, R-ARCH-6, R-ARCH-2, R-SEC-3, R-PROTO-10, spec §13, spec §17 Phase 1 criterion (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/tcp-field-matrix.md` (c2s 0x02 SmoothSync position fields); datatable notes `docs/datatable-findings/MountInfoServerDT.md` (`Speed`), `MAGIC_TYPE4.md` (speed buffs); repo content table `mount`
- inspiration (HDKO, not evidence): `docs/server/MovementValidation.md` (distance since the last checkpoint against an allowance; the anchor is re-seeded at spawn and on every server-side warp; coordinate bounds check), `game/common/GameConstants.h` (KO constants: never Rise values)

**Files:**
- Create: `crates/ro-game/src/movement/{speed.rs, effective.rs}`; Modify `crates/ro-game/src/unit.rs` (`effective_speed`, K96), `crates/ro-game/src/zone/tcp_session.rs`
- Test: `crates/ro-game/tests/speed.rs` (quick)

**Interfaces:**
- Produces:
  - **Effective speed (K96):** `Unit::effective_speed(&self) -> EffectiveSpeed` computed on the canonical `Unit` from the base (the pawn's movement defaults per mode, walk/run, from Task 6 Step 4) and every active modifier; `pub trait SpeedModifierSource` is the extension point every later system feeds (skills/buffs incl. the MAGIC speed types in Phase 3, debuffs/slows, items and set bonuses in Phase 4); Phase 1 wires base, run/walk and mount (`content.mount` speed, K94 P7). The modifier data comes from Task 4 Step 3c. `EffectiveSpeed` says whether every active modifier source is wired; when one is not (an unwired source is active), the check **does not reject**: it logs a `SpeedExceeded` violation candidate at `warn` and accepts the move (K96). Every unwired modifier source is a Task 39 gap-list item.
  - `pub struct SpeedCheckConfig { pub tolerance_pct: u32, pub window_ms: u64 }`; `tolerance_pct = 25`, `window_ms = 1000` (K91, guessed → register); no fixed maximum speed in config (K96)
  - **Anchor (K94 P7):** the last accepted move is seeded at join/spawn from the start point and re-seeded on every server-side position set (spawn, later teleports), so the first move after spawn and a teleport never count as travel
  - `pub fn check_move(last: &AcceptedMove, next: glam::Vec3, now: Instant, speed: &EffectiveSpeed, cfg: &SpeedCheckConfig, nav: &dyn NavValidator) -> MoveVerdict` with `MoveVerdict::{Accept, AcceptUnjudged(ViolationCandidate), Reject(Violation)}`: distance over the server-clock interval (the client timestamp is never used, R-ARCH-6) against `effective × (1 + tolerance)` over a sliding window; `nav.is_walkable` (always true, K18)
  - The compute phase produces `MoveTo` or `RejectMove` (state unchanged; `SpeedExceeded` violation logged with distance, interval, limit — no correction packet in Phase 1; position correction is Phase 2)

- [ ] **Step 1: Tests:** `walking_at_max_speed_is_accepted`, `running_uses_the_run_base`, `mounted_speed_comes_from_content_mount` (K94 P7), `teleport_jump_is_rejected_and_logged`, `client_timestamps_are_ignored`, `rejected_move_does_not_change_the_saved_position`, `jitter_within_the_window_is_accepted`, `first_move_after_join_is_measured_from_the_spawn_point` (K94 P7), `unwired_active_modifier_logs_a_candidate_and_does_not_reject` (K96), `effective_speed_takes_every_registered_modifier_source` (K96).
- [ ] **Step 2: Queue run** `cargo nextest run -p ro-game --test speed` → red → implement → green.
- [ ] **Step 3: Register binary; Queue affected → green.**
- [ ] **Step 4: Commit** — `feat(game): server-side speed check on the effective movement speed (K18, K96)`.

---

## Waves 6–9 — real client, gap list, acceptance

### Task 37: 🧑 First end-to-end entry with the real client

**Rules:** R-PROC-6 (K38), R-PROC-7, spec §18.2 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/live-kick-investigation.md` (root causes that must not come back; `read_pose` check), `docs/loading-screen-exit-analysis.md`, `docs/actor-channel-failure-loop.md`, `docs/pc-rpc-sequence.md` "iter-61" (decode a live session datagram by datagram), `docs/server-emulator-setup.md`, `docs/full-proxy-capture-and-key-extraction.md` "2026-12-06 UPDATE" (hosts and certificate setup)

**Files:**
- Create: `docs/phase-1/e2e-1.md`

- [ ] **Step 1: Prepare.** Controller: integration branch at the merge of Tasks 1–36, `all` green; release build through the queue (`scripts\build.bat`); dev DB migrated and content imported (`ro-import` for 2026-12-04); `certs/` holds `server-cert.pem`, `server-key.pem`, `ca-cert.pem` (K91); **the Node server is shut down for good** (K38, K91: it is not restarted after this test; its files stay as a read-only reference, K2), and boot refuses with the port and service named if one is still taken (Task 34); server started with `scripts\start.bat development`; tracing at `debug` for `ro_net_*`, `ro_game::zone`.
- [ ] **Step 2: 🧑 Checkpoint.** Ask the user (AskUserQuestion) to: start the client, log in with a **new** user name, create a Warrior, select it, enter Dorion, walk a few steps, stand still 1 minute, log out.
- [ ] **Step 3: Read the logs.** Record in `e2e-1.md`: HTTP calls and their results, zone TCP burst, UDP handshake, channel opens, every NMT_Failure / close reason / violation, the client's state (with the user's report and, if needed, a UE5CEDumper `read_pose`/`read_instance` of the pawn). No credential values in the document.
- [ ] **Step 4: Fix rounds.** Every failure becomes a failing test first (R-TEST-1) in the owning crate, fixed in a fix task through the normal worktree/review/merge cycle, then the checkpoint repeats until the user is in Dorion with a visible, controllable pawn.
- [ ] **Step 5: Commit** — `docs(phase-1): first end-to-end entry`.

### Task 38: 🧑 Ten minutes in game, persistence, `auto_register = false`, side services

**Rules:** spec §17 Phase 1 criteria (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/auxiliary-sockets.md` §6
- inspiration (HDKO, not evidence): `docs/DATA_INTEGRITY_AUDIT.md` "Verification" (log out right after a change: the logout save must land; stop the database mid-session)

**Files:**
- Create: `docs/phase-1/e2e-2.md`

- [ ] **Step 1: 🧑 Session A (10 minutes):** create a Mage and a Priest on the same new account (check the guessed vitals shown in the client against `guessed-values.md`), enter with one, walk around Dorion, open the chat, auction and lucky-draw windows once, talk to two NPCs, stay ≥ 10 minutes. Pass: no kick, no disconnect, no `NMT_Failure`/close reason for this session in the server log; side-service connections without error in both logs.
- [ ] **Step 2: 🧑 Session B (persistence):** note the position, log out, log in → same zone, position, appearance; stop the server with Ctrl+C (persistence drained), start it, log in → same again. Compare with the DB row (`game.character`).
- [ ] **Step 3: 🧑 Session C (`auto_register = false`):** set the setting through the admin command, try an unknown user name → the official refusal; set it back.
- [ ] **Step 4: Speed check:** the sessions of Steps 1–2 must produce zero `SpeedExceeded` records for normal walking, running and riding a mount if one is available (no false positives; K94 P7, K96); the rejection path is proven by Task 36's tests (no real speed hack is used).
- [ ] **Step 5: Record** results with log excerpts (no credentials) in `e2e-2.md`; failures → fix rounds as in Task 37. **Commit** — `docs(phase-1): ten-minute session, persistence and auto_register checks`.

### Task 39: 🧑 Closing the Phase 1 gap list

> **Controller addition (user decision K112, 2026-12-09):** besides closing the gap list, build the **protocol implementation matrix**: catalog keys per opcode/sub-opcode/RPC/NMT/HTTP route/Socket.IO event for the owning phase and the implementation state (stub / implemented), the catalog status (verified/observed/guessed) and a `tested` column derived from the test registry; ro-codegen generates `docs/protocol/implementation-matrix.md`; every record gets a phase (0x83 player helper → Phase 4); a codegen test fails if a record has no phase or if a record owned by a closed phase is not implemented + tested. Fill Phase 1's rows from what is merged.

**Rules:** R-PROTO-2, R-PROTO-10, R-PROC-5, R-PROC-7 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/pre-login-secret-algo.md`, `docs/mmoinstance-and-playerstate-login-flow.md` §2 (ticket pepper), `docs/hmac-candidates.md`, `docs/token2-verification-analysis.md`, `docs/local-token-formula.md`, `docs/pcap-c2s-parser-spec.md` §A.4.5, `docs/brainstorm/authoritative-source-map.md` §3 (0x82 protected value unresolved), `docs/gm-features.md` §3, `docs/c2s-rpc-registry.md` (stub RPCs carried to later phases)

**Files:**
- Modify: `docs/phase-0/gap-list.md` (section 4 statuses, appendix C), create `docs/phase-1/gap-list.md` (open items carried to Phase 2+), `docs/README.md`

- [ ] **Step 1: Close what Phase 1 resolved** (G-P1-01 … -29 with the task/commit that closed each; blockers -01, -02, -04, -06, -08, -10 must all be closed or carry a user decision).
- [ ] **Step 2: Carry the rest** into `docs/phase-1/gap-list.md` with phase, resolution path and owner (same columns as Phase 0); add every new unknown found in Tasks 1–38 (NEEDS_CONTEXT reports, review minors left open as G-Q items).
  Mandatory new item (K94 P1), phase: final verification (or earlier when the user asks), owner controller: per-route official HTTP golden samples for `/check`, `/pre-login`, `/servers`, `/characters`, `/create-character`, `/select-character`, `/logout` (Phase 1 compares only the one official `/login` body).
  Mandatory new items (K96): one item per speed-modifier source that Task 36 does not wire (skills/buffs incl. the MAGIC speed types, debuffs/slows, items and set bonuses, any other source of Task 4 Step 3c), with the phase that must feed `SpeedModifierSource` (3 for skills/buffs, 4 for items); until wired the check logs candidates instead of rejecting.
  Mandatory new item (K91 (12)), phase **8 (hardening)**, resolution RE + later task, owner controller: reverse engineer and verify the `/pre-login` `secret` (the MD5 input, G-P1-19) and the c2s 0x82 client clean-status report (`protected_wrapper_value`, builder constants, G-P1-12); Phase 1 only keeps and logs them.
- [ ] **Step 3: 🧑 Review with the user** (AskUserQuestion); record the approval with the date as a K-decision.
- [ ] **Step 4: Commit** — `docs(phase-1): gap list closed for phase 1`.

### Task 40: 🧑 Phase 1 acceptance scripts and report (+ the Linux equivalent of the Phase 0 script)

**Rules:** R-PROC-4, R-PROC-7, R-TEST-2, R-PROTO-9, R-PROTO-10 (plus Global Constraints).

**Sources** (read before coding; HDKO entries are inspiration only, see Global Constraints “Reference sources”):
- prototype `docs/no-replay-audit.md`, `docs/field-taxonomy.md` (classifying every emitted byte by origin to prove no capture copy), `docs/test-attacks.md` (adversarial catalog), `docs/test-harness-gaps-postmortem.md`, `docs/golden-test-fix-loop.md`

**Files:**
- Create: `scripts/phase1-acceptance.ps1`, `scripts/phase1-acceptance.sh`, `scripts/phase0-acceptance.sh` (the Linux equivalent promised in the Phase 0 plan, Task 22 step 1), `docs/phase-1/acceptance-report.md`
- Modify: the `full` tests that hard-code `C:/riseonlinepoc` (`tools/ro-codegen/tests/legacy_tcp.rs`, `tools/ro-codegen/tests/legacy_udp/full.rs`, `tools/ro-import/...` snapshot paths) to read `RO_LEGACY_ROOT` with the Windows default (part of G-P8-04); `docs/tools/ci.md`
- Test: `crates/ro-server/tests/replay_guard.rs` (quick)

**Interfaces:**
- Produces: one report line per step, ✅ or ❌, with the evidence (counts, compared samples, exit codes).

- [ ] **Step 1: Write the replay guard test:** scans `crates/*/src/**/*.rs` (excluding `generated/`) for byte-array or hex-string literals longer than 16 bytes and for paths into `tests/golden`/`captures`; fails listing file:line (spec §17 anti-goal). Queue run `cargo nextest run -p ro-server --test replay_guard` → green (register binary, quick).
- [ ] **Step 2: Write `phase1-acceptance.ps1` and `.sh`** (same steps, same report format):
  1. `ci all` (`scripts/ci.ps1` / `scripts/ci.sh`) and `full`
  2. `ro-codegen check`; coverage "Phase 1 gate" has 0 open items (Task 24)
  3. Golden: login burst, NMT handshake, packet headers, pawn and Dorion level-actor opens, cipher and HTTP bodies — compared sample counts in the report
  4. Replay guard green; `catalog/udp/constants.toml` records all have `source`
  5. Boot + `/check` over TLS + admin `/health`; shutdown drains persistence
  6. Guessed-value register: every line of `docs/phase-1/guessed-values.md` printed into the report for approval; the count of `status = guessed` records used by Phase 1 code equals the register (cross-check from the coverage gate)
  7. Links: `e2e-1.md`, `e2e-2.md`, gap list approval, Task 22 table approval
  `phase0-acceptance.sh` mirrors `scripts/phase0-acceptance.ps1` step for step (Linux; `full` uses `RO_LEGACY_ROOT`; the .NET `uexport` steps are reported as "Windows only", not as passed).
- [ ] **Step 3: Run** both PowerShell scripts through the queue (`-Command "powershell -File scripts/phase1-acceptance.ps1"`); the `.sh` scripts are run in Git Bash through the queue and on a Linux machine when the user provides one (a Linux run is an acceptance item, not a skip).
- [ ] **Step 4: 🧑 Present to the user** (AskUserQuestion): the report, the guessed-value register (R-PROTO-10 approval) and the end-to-end documents. On acceptance add the date and the approval note, mark spec §17 Phase 1 as done, record a K-decision.
- [ ] **Step 5: Commit** — `docs(phase-1): acceptance scripts and report`.
