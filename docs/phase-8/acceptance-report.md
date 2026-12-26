# Phase 8 acceptance report

Written on 2026-12-26 by hand; the p8-batch27 table was filled when that run ended (exit 0, 12,299 s).

**Sources:**
- the plan;
- the git history;
- the test queue's job records;
- the controller's ledger of rounds 19 to 28;
- the [closing scan](closing-scan.md).

There is no `phase8-acceptance` script yet (P9-517); the numbers come from the test queue.

**Basis.**
- **The commit:** `phase-8-ahead` e2eb57235, the tree of p8-batch27. It holds:
  - Phase 4 (`phase-4-item`), Phase 5 (75b1642a7) and Phase 6 (ba5d70143, K348);
  - the 17.0.1 package `build/2026-12-23` (9239682f7, merged in 8702b1b02, K360);
  - rounds 19 to 28 of Phase 8: the matrix gate, the never-sent runtime tests, the kick that closes every link, K363 to K377, LoginType=3, and K374's migrations game 0560, game 0561 and content 0554.
- **Phase 7:** its push (`phase-7/push`, K378) is merged into `phase-8-ahead` after p8-batch27 by the controller. The close takes that merged tree to `main`.
- **The criteria:** "Acceptance of the phase" and Task 33 of [the plan](../superpowers/plans/2026-12-22-phase-8-hardening.md).
- **The decisions:** [the decision log](../brainstorm/2026-12-06-decision-log.md), K1 to K379. K363 to K379 were made in the last day.

**Result: Phase 8 closes by K379.** The user decided that it closes the way Phase 7 did:
- the privacy scan and the guide-rows check, both showing nothing;
- its squash goes to `main` on top of the Phase 7 commit;
- then `phase-8-ahead` is merged into `phase-9-ahead`.

The close does not wait for a green run, for the Linux steps (Phase 10, K369) or for the open RE and recording rows. Every remaining red, gap and carried row is a Phase 9 row: P9-503 to P9-532 (closing scan, section 7). The plan wants a gate report without a "carried" list (acceptance line 8); K379 replaces that line for this phase.

## Runs

**Earlier batches, 18 to 24 (2026-12-26).** These rounds built the joined tree, and most of their reds were build or script faults, not test failures:
- p8-batch18 (several tries; 18d on 3329665db): heavy 258 of 258, affected 7,130 of 7,131. The one red, the ride test, was fixed in round 19.
- p8-batch19 and 19b (the K360 join of the 17.0.1 package): red at the all-targets check and at clippy. The template no longer commits the `.sqlx` deletions of a failed prepare.
- p8-batch20 (9b7f068ac): build-2026-12-04 green. affected and heavy stopped at the snapshot templates: `phase8_zones` imported `item` without `item_base`.
- p8-batch21 (6c10bbb96): nine compile errors of the round 22 join.
- p8-batch22 and 22b: one clippy lint; then the category guard, `teleport_gate`'s key field on 17.0.1, and a doubled `--no-fail-fast`.
- p8-batch23 (d2e833c42): build-2026-12-04 120 of 120. The templates stopped on a `;` in a drop reason.
- p8-batch24 (b246ef8ae): the first full test run after K360. affected 8,047 of 8,113 and heavy 268 of 274. The reds were fixed by four agents in round 26 (the content editor's lucky draw item, wire logs, never-sent rows, navigation, GM target values, kicks, the anti-dupe guards, hostile login input, the imports, the skill matrix).

| Job | Tree | Scopes | Result |
|---|---|---|---|
| p8-batch25, 20261226162052549 | 276e74336 (round 26: the b24 fixes, K366 to K368, the `is_done` ruling for a record gone from the served build) | affected, heavy (skill matrix written), build-2026-12-04 | affected **8,114 of 8,118**. The 4 reds are all test errors, fixed in 6953f094f: covers markers placed above a const instead of a test; the matrix totals for a removed record; the anti-dupe total that did not sum `service_while_pending`; `hp_set` now on phase 9. heavy **274 of 274 green**; build-2026-12-04 **120 of 120 green** |
| p8-batch26, 20261226200605588 | 5c2fd8b23 (rounds 27 and 28: LoginType=3, the follow-ups, K369 to K377, game 0560 and 0561, content 0554) | generate, schema, check, sqlx-prepare, clippy, then affected, heavy, build-2026-12-04 | generate, check and sqlx-prepare green (44301ec9a, d116f6dee); **clippy red** on one unused `mut` (`ro-login` panel `hostile.rs`), fixed in e2eb57235; no test ran |
| p8-batch27, 20261226203058630 | e2eb57235 | the same as p8-batch26 | **all green** (exit 0, 12,299 s): affected 8,145/8,145, heavy 274/274, build-2026-12-04 120/120; see below |

**p8-batch27: all green** (the first fully green run of Phase 8 since the 17.0.1 join):

| Scope | Result |
|---|---|
| generate, schema, check, sqlx-prepare | green (the keep-going check with the database: exit 0; offline data unchanged) |
| clippy | green (exit 0) |
| affected | **8,145 of 8,145** passed, 24 skipped; snapshot templates 16/16 |
| heavy | **274 of 274** passed, 1 skipped (with game 0560, 0561 and content 0554; skill matrix written); templates 16/16 |
| build-2026-12-04 | **120 of 120** passed, 16 skipped |

No red to carry. Not run on Phase 8's tree (P9-519): `-Scope all,full`, deny and uexport did not run on Phase 8's tree. The two `full` tests that compare the installed client (K337, K341) were left out. Both are part of P9-519.

## Acceptance lines of the phase

| # | Line | Result | Key numbers |
|---|---|---|---|
| 1 | The matrix (K112): every row implemented and tested or refused by a decision; 0 `none`, 0 `stub`; `closed_phase = 8`; the same for the skill matrix | **partly** | Phase 8: 399 rows, 355 implemented and tested, 41 `none`, 3 `stub`. The 44 open rows are named by group in the scan, section 2 (P9-503 to P9-510). `closed_phase` is still 5. Skill matrix: 167 `none`, 22 `stub` of 1,891 (P9-517) |
| 2 | The gap lists: no open row | **partly** | `G-P8-*`: 45 of 72 closed, 19 carried to Phase 9, 8 moved to Phase 10 (scan, section 4) |
| 3 | Load: L1 to L3 at 500 per instance and 5,000 connections on Linux; the 24 h soak | **moved** | Phase 10 (K369): no machine is rented (K228 (6)) |
| 4 | Safety: hostile input (T34), the crash tests (T11), the drills, the security review | **partly** | T34 on every surface of `hostile-input.md`; T11's tests green in p8-batch25, mutation checks open (P9-526); the drills are Phase 10's; the security review is P9-517 |
| 5 | CI `all,full,heavy,parity` on Windows, `all` on Linux, `cargo deny`, replay guard | **partly** | heavy and build-2026-12-04 green in p8-batch25; `all,full` and deny not run on this tree (P9-519); Linux: Phase 10 |
| 6 | The live test passed by the user | **open** | not played (P9-512) |
| 7 | The guessed register shown row by row | **done** | 241 rows, approved as a whole (K380; P9-518 answered) |
| 8 | The gate report, without a carried list | **replaced by K379** | this report; the carried rows are P9-503 to P9-532 |

## Done

The scan's section 3 gives every task with its evidence. In short:

| Task | What | Evidence |
|---|---|---|
| T2 | refusals as data: the catalog keys, the generated table, three dispatch points, one log line a minute | `ro-codegen` `implementation_matrix/refusals.rs`, `ro-game::refusals`, `refusal_log.rs` |
| T3, T4 | per-source limits for login, shop, zone TCP and UDP and the side services; the UDP rate per link; the receive budget | `ro-util::source_limit`, `ro-login::api`, `ro-game::endpoint`, `ro-net-ue` |
| T5 (part), T6 | roles and grants, `ro-server migrate`, backup scripts, P1, the economy log purge (K276 (3)); metrics, the read-only token, dashboards, alerts on the same machine (K275) | `ro-db::roles`, `ro-server::monitoring`, `ops/monitoring/` |
| T9, T18 (part) | the navmesh export of builds 2026-12-17 and 2026-12-23; monsters' ways, line of sight, landings on the mesh; players observed only | `data/navmesh/`, `ro-content::navmesh`, `ro-game::nav` |
| T11 (part) | crash and outage tests, the held-back character, the anti-dupe steps of P4-C28 | `save/crash.rs`, `anti_dupe/crash.rs`, `anti_dupe/services.rs` |
| T12 | the account panel, the protection password through the game's desk, order lines with their own rules (K374 (2), game 0560), refused gifts, registration and e-mail (K308 (7), (8)), the transfer page | `ro-login::panel`, `ro-server` `account_panel`, `ro-db` |
| T13 to T17 (part) | the decided refusals of the `NPC_C` copies, engine calls, engine movement, debug leftovers and NFT records | `ro-game::refusals`, `docs/phase-8/refusals.md` |
| T19, T20 (part) | violation policy (correct first, K302 (2)), punishment gates, jail, character transfer, the kick that closes every link (K366 (1)), client reports, hardware hashes, captcha, the `/pre-login` secret | `ro-game::violation_policy`, `punishment_table`, `ro-server::e2e_social`, `ro-social::session_end` |
| T21, T22 (part) | GM calls checked at each call and audited, the 37 typed commands, the ban notice to everyone (K377 (2)), the content editor in the browser and the game's window, overrides and reverts | `ro-game::gm`, `ro-content::overrides`, `docs/phase-8/content-editor.md` |
| T23 to T27 (part) | chat over TCP refused; server time and ping; `ServerNumber` and the recipe list per server (K374 (4), game 0561); channels by load (K372 (2)); the party level frame; the exchange result, emote items, rare-drop announcements (K310, K324, K328) | `ro-game::channels`, `item_services`, `party_wire`, `loot` |
| T29, T34, T35 (part) | zones open or closed by a named decision; hostile input on every surface; `/playerinfo` (K373 (3), K374 (1)) | `docs/phase-8/zones.md`, `docs/phase-8/hostile-input.md`, `ro-game` `bank` |
| T36 (part) | the G-Q rows; the secret-type guard (G-Q-57) | `ro-server/tests/replay_guard.rs` |

**Besides the tasks:**
- support tickets (K301 (3), K308 (6));
- item recovery and the Gift of Reclamation (K319, K329);
- runes (K324, K329);
- mount and death rules (K323, K352);
- the 17.0.1 package joined (K360);
- the one-character rule with LoginType=3 (K365 (5), K367);
- the matrix gate rows decided (K276, K136, K363, K368, K372 (1), K376 (4)).

## Guessed values

- `docs/phase-8/guessed-values.md` holds 241 rows in 23 sections and an opening table. Single rows carry a decision and stay guessed:
  - channels by load (K372 (2));
  - the `/playerinfo` reach (K373 (3));
  - the seal race notice (K374 (3));
  - the crash brake and the room commands (K375).
- Like Phase 6's register (K338 (1)) and Phase 7's (K362), it is **approved as a whole** by the user (K380); P9-518 is answered. The rows keep their `guessed` mark until a measurement or a decision settles each.

## Missing, carried

The [closing scan](closing-scan.md) gives every line with its Phase 9 row (section 7) or its Phase 10 move (section 8). In short:
- **The matrix rows** (P9-503 to P9-510):
  - 16 chat paths;
  - 3 records with an `FText`;
  - 7 combat records;
  - 4 `NPC_C` multicasts;
  - 3 loot and item records;
  - 3 test calls;
  - 6 engine control messages;
  - the 17.0.1 river fishing pair.
- **The K363 and K371 records**, phase 9 in the matrix already: P9-450 to P9-458, P9-462 to P9-465.
- **Need RE or a live client:**
  - the rest of LoginType=3 (P9-514);
  - the height rule (P9-521);
  - the GM reward types (P9-522);
  - the live sitting (P9-524);
  - the RE-peer list (P9-525);
  - `PazarBackupDb` (P9-531);
  - P8-T1-3 and P8-N4-2 (P9-532).
- **Need the user:**
  - P8-MGATE-3 (P9-511);
  - the guessed register (P9-518);
  - G-P8-45 (P9-530);
  - P8-BAN-2 (P9-515);
  - the real client and the live list (P9-512).
- **Work:**
  - Group 7, the T36 refactor and the splits (P9-513, P9-411);
  - the shutdown worst case (P9-516);
  - T33's review and scan over all phases (P9-517);
  - the green run (P9-519);
  - T1's intake of Phase 7 (P9-520);
  - the rests of T19 and T20 (P9-523), T11 (P9-526), T10 and the web shop reload (P9-527), T30's tool (P9-528).
- **Moved to Phase 10 (K369):** T7, T31, the drills of T5, T8's numbers.

## Decisions of the phase

K363 to K379 were made in the close (closing scan, section 9). K378 and K379 decide the close itself:
- Phase 7 goes to `main` with 17.0.1 and the K361 clean history, then into Phases 8 and 9.
- Phase 8 follows the same way.
- The remaining errors are fixed in Phase 9.

## Next

After the privacy scans, the controller squashes the merged `phase-8-ahead` onto the Phase 7 commit of `main` and pushes it (a normal push, K379 (1)). Then it merges `phase-8-ahead` into `phase-9-ahead`. Two join notes for that merge:
- Phase 9 renamed the 0x84 byte `replication_type` to `is_npc` (590b838d7). Phase 8 changed only `phase = 9` and the source notes of seven of those records (K366). The join keeps Phase 9's field and Phase 8's notes.
- The open list's rows P9-503 to P9-532 come in with this branch. The rows of `phase-9-ahead` (up to P9-472) and of `phase-7/push` (P9-480 to P9-502) keep their ids.

Phase 9, the review phase (K277), starts with P9-519 (the reds and the first `all,full` of the joined tree) and P9-520 (the Phase 7 intake).
