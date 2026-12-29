# Phase 6 acceptance report

Written on 2026-12-25 by hand. It draws on the plan, the git history, the test queue's job records and the [closing scan](closing-scan.md). There is no `phase6-acceptance` script; the numbers come from the test queue. Every commit named here exists and is in `phase-6-ahead`.

**Basis.** The commit is `phase-6-ahead` ba5d70143: 01ee2d521 plus the closing round, green in p6-batch9. The criteria are those of [the plan](../superpowers/plans/2026-12-22-phase-6-social.md): section "Task 21" and Task 22. The decisions are in [the decision log](../brainstorm/2026-12-06-decision-log.md), K215 to K337.

**Result: closes by K317 once its closing run is green.** The close also needs:
- the closing round's side branches joined, so that party sharing (T6) is in;
- the close audit's findings in the Phase 9 list;
- the privacy scan and the guide-rows check both showing nothing.

The close does not wait for the play test of Task 20, as Phase 5's did not. After the close, the controller merges the phase into `main`, pushes without asking (K296), and merges it into every later `phase-N-ahead`. Environment reds caused by the installed client's move to 17.0.1 do not block (K337). Those are the full test of ro-gamedb's client database and ro-uexport's re-export of `L_AbondenersCaveDungeon`; Phase 8 owns their fix.

## Runs

| Job | Tree | Scopes | Result |
|---|---|---|---|
| p6-batch (0b3917cde) | Phase 6 with Phase 5's green batch | affected and heavy | all green; this is the base of the later `affected` rounds |
| p6-batch6, 20261225103555874 | 1e54e577b | `affected -NoDependents -Base 0b3917cde`, heavy (the matrix write) | 6144 tests and 246 heavy; the only red is `ro-skill-matrix` `matrix.rs:186` (the Repair Hammer reads `Implemented` since K222; fixed in 01ee2d521 as Phase 5's 7c21e2115) |
| p6-batch7, 20261225134105558 | 01ee2d521 (K324/K327 action points, P9-152; K316 to K337; the matrix line) | affected and heavy | 3 reds: the Phase 2 triage and the moved-RPC round trip of `Client_TeleportBlockStatusRep` (fixed in 264381e98), the matrix item rows (Phase 5's 75b1642a7) |
| p6-batch8, 20261225164631586 | a6f1a9e5e: the closing round (`phase-6-markers`, `-share`, `-k298`, `-k306`, `-small`, `-guess`, `phase-5-ahead` 75b1642a7, the closing docs, K338) | affected, heavy, db | db green; 6 reds: four K298 (3) tests dropped the companion's admission (its `LeaveReporter` reported the leave), the unsent filter call lacked its struct, the matrix item rows may be tested; fixed in ba5d70143 |
| p6-batch9, 20261225202514539 | ba5d70143 | affected and heavy | **all green** |
| p6-close, 20261225221118899 | ba5d70143 | `all,full` (deny, uexport and the codegen checks included), then the Python tests | **green but for one environment red (K337, K341).** Green: fmt, the sqlx offline data, clippy, the category guard (6194 tests), `all` 6185 of 6185, deny, `ro-codegen validate` and `check`, `ro-import check-mappings`, the uexport restore, build and test, the CI script tests, the Python tools (quest-scripts 39, drop-list-chances 30, capture-content 34). `full` 30 of 31: the red is `ro-gamedb::export` `the_client_database_deciphers_as_the_peers_tool_does`, because the installed client is 17.0.1 and the test compares it with 17.0.0 copies (Phase 8 owns the fix); `ro-uexport`'s full test passed |

## Acceptance lines of Task 21

| # | Line | Result | Key numbers |
|---|---|---|---|
| 1 | Every row of the coverage table is implemented and tested in the matrix (K112), or carried by a user decision | **partly** | 207 rows: 167 implemented (166 with a server-side marker; `Client_ResetPointCallback` codec only, P6-C13), 3 stub, 37 `none`. Section 2 of the scan gives each `none` row its reason: never sent on purpose (K308 (4), the NPC cape), fields not resolved (R-PROTO-1), the roll and loot notices (RE), the auction house's `IsClose`, the server list, five clan socket events. `closed_phase` stays 5 (P6-C1) |
| 2 | CI `all` and `full` green | ✅ but for one environment red (K337) | `all` 6185 of 6185; `full` 30 of 31 (`ro-gamedb` client database, installed client 17.0.1) |
| 3 | The live list passed by the user | **open** | not played; K317 closes without it (P6-C6) |
| 4 | The simulation ran with zero findings | ✅ | `all` runs the anti-dupe simulation (`anti_dupe`, the market and the stall included): green in p6-close; the clan case `anti_dupe/clan.rs` (P9-416) came after, on Phase 9 |
| 5 | The guessed register of the phase approved | ✅ | the 53 rows of "Social systems (Phase 6)" approved as a whole by K338 (1) |
| 6 | G-P6-08 closed by the token, or the user decided the remaining case | ✅ | K305 (4): the address binding stays and an ambiguous address leaves the socket unbound (a24dded77, a59b5ad03); RE ba846fefe: the handshake carries no token but `session_key` and `character_id` (P6-C8, Phase 7 T1) |
| 7 | No row of the skill matrix waits for a party or a clan | **partly** | every phase 6 kind is built except `action-255` (`Mark the Weakling`, 2 skills): K338 (2) builds it for the caster in Phase 7 T1 (P6-C4) |
| 8 | An independent review of the whole phase diff | ✅ by K337 | the graph-based close audit stands for the reviewers; its findings become Phase 9 rows |

## Done

| Task | What | Evidence |
|---|---|---|
| T2, T3 | enums, structs, socket vocabulary; tables, migrations, repositories | `phase-6/t2-t3-tables`; migrations game 0230 to 0236, 0510 to 0512, 0520, 0521 and content 0210, 0211, 0260 |
| T4 | social actors, projections, wiring | `phase-6/t4-social-actors`; K298 (3) placement c4c473a08 (`tests/world/placement.rs`) |
| T5 | chat: binding, party, clan, alliance, whisper | `phase-6/t5-chat`; audiences 849219c96; binding fixes a24dded77, a59b5ad03; tests in `ro-social/tests/chat_groups.rs` |
| T6 | experience, gold and loot sharing | the pure part 2d38263b3; the wiring 3cc2e329f, 228a8338c (`tests/progression/party.rs`, `tests/loot/party.rs`); the rest P6-C16 |
| T7 | party target, member state, casts | party target 56349f543; 0x08/0x04 at a buff's end; autoParty counted (f306394b1); the skill depot and the damage meter wire (`phase-6-re-rows`, 2136db690) |
| T7b | skills that need a party or a clan (K224, K281 (2), K290 (3)) | 158475eba, 763d49f7d, a59eed31c; matrix f425ae235, 16fdc2477 |
| T8 | party finder | `phase-6/t14-friends` (with the board, 9466127a4); `tests/party_finder.rs` |
| T9 | damage meter | be7f3636d; `tests/damage_meter.rs`, `npc_wire/meter.rs` |
| T10 to T12c | clan membership, service, points, buildings, Warehouse, Premium, Clan Bank | the clan rounds of `p6-main-report.md`; `ro-social/tests/clan_service.rs`, `ro-game/tests/social/clan.rs`, `ro-db/tests/clan_repo.rs`; member window a175ec770; bonuses 93b9f3a17; building tables 9a01e3309; clan discount a1e3e1bb6 |
| T13 | cape and alliance | capes imported c72880095; cape and grade to the owner 0de4adf39 |
| T14 | friends and status | `phase-6/t14-friends`; `tests/friends.rs`, `ro-db/tests/friend_repo.rs` |
| T15, T16 | market core, player stall | `phase-6/t15-market` (264f280df); `tests/social/market.rs`, `tests/trade/stall.rs`, `anti_dupe/market.rs`, `anti_dupe/stall.rs` |
| T17 | marketplace (auction house) | `phase-6/t17-marketplace` (c5c811853); `tests/trade/marketplace.rs` |
| T18 | action points, travel window | month d7bf6ee3f; kills K324/K327 7783b97e2; awakening log row efd9ff311; travel window 1fb31cbc8 |
| T19 | moderation | 4029c00ca, 9974372a8; `tests/moderation.rs`, `ro-db/tests/moderation_repo.rs` |

**Besides the tasks:**
- P9-152, the teleport block push: 0091448d4 and c6a84f4a6.
- K318 merged (c85fdd571).
- The skill matrix seams (1e54e577b).
- The coverage markers of the 33 rows: `phase-6-markers` (c070983ef).
- K306 (4), a GM's nation change of a clan member: ebbd05717.
- G-P4-96, the awakening's action points told: 80db5163b; the buff 55 test: 8c056ba37.
- The Phase 6 guessed register: a2c96f9f2 (approved as a whole by K338 (1)).
- Phase 5's pushed head 75b1642a7 (main 548af199c), merged in the closing round (K317).

## Missing, carried

The [closing scan](closing-scan.md) gives each line with its owner, in section 8 (P6-C1 to P6-C14) and section 6 (P4-C12 to C14; `phase-6-small` and the other five closing-round branches are joined, 869bacab5). In short:
- **Never sent on purpose:** these rows wait for the `never_sent` key (Phase 8 Task 2).
- **Need RE or a recording:**
  - `Mark the Weakling`;
  - the leader's target and the party durations;
  - the roll and the loot notices;
  - the token field of the chat handshake;
  - the sioclient-cpp version.
- **Task 20:** the end-to-end test, the load test and the live list.
- **The closing marks of the gap rows:** Phase 8 T33.

## Next phase

Phase 7 (events) starts only on the user's word. It owns:
- Phase 5's leftovers (K334): K272 (2), the three Narun streaming records, the four audit-fix branches, K330 (2) and the matrix page rewrite;
- the lucky draw;
- the clan dungeons (guild-boss, already built on `phase-7/u5-u6`);
- the Death Valley action points once a recording settles them (K327);
- the daily and season battle point resets (G-P6-04).
