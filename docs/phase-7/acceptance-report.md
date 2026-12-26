# Phase 7 acceptance report, draft

Written on 2026-12-26 by hand, completed with the closing run p7-close. It draws on the plan, the git history, the test queue's job records, `.superpowers/sdd/ahead/p7-status-2026-12-26.md` and the [closing scan](closing-scan.md). The numbers come from the test queue.

**Basis.**
- The commit: `phase-7-ahead` a0e7b6af5, batches 22 to 25 and the fix round p7-fix26 on the tree of p7-batch21. It holds:
  - Phase 6 (bacf09ea4, K348);
  - the 17.0.1 package `build/2026-12-23` (9239682f7 and e85539dc4, K360);
  - the RE merges of phase-4-item (T14, T22/T23a, T38, the K355 content 9009, the lucky draw, Collection Race Plus and death match records);
  - K362's measured values and content 9009 regenerated with the K357 (2) hold (2e0c406a9, 7d7992afd);
  - Phase 8's `Default` of the RPC parameters (71cb04c3e) and its `teleport_gate` mapping of 17.0.1 (cfa6c4e81).
- The criteria: Tasks 33 and 34 of [the plan](../superpowers/plans/2026-12-22-phase-7-event.md).
- The decisions: [the decision log](../brainstorm/2026-12-06-decision-log.md), K205 to K362.

**Result: closed (K317, K378).** Phase 7 with the 17.0.1 package is pushed to GitHub `main` as 9a6e12a65 (K360, K378). The closing run p7-close is green but for five `full` tests (below): two are real (the import reruns no longer reproduce the catalog, P9-534 and P9-535), three are build drift (captures of 2026-12-04 read with the layer of the served 17.0.1 build, P9-536 to P9-538); none is a fault of the server. The 46 `none` rows and 14 stubs are named with what they wait for (closing scan, section 2).

The close did not wait for the play test of Task 32, as Phase 5's and Phase 6's did not. This record reaches `main` with Phase 8's push.

## Runs

| Job | Tree | Scopes | Result |
|---|---|---|---|
| p7-test1 to p7-test18 (2026-12-23 to 2026-12-25) | the phase's rounds | affected, codegen, heavy | the rounds of the build-up; each red was fixed in the next round |
| p7-test19d, 20261225223147852 | before the Phase 6 join | affected | 6932 tests: 6427 passed, 505 red, nearly all of them the `NodeWithoutClass` cascade |
| p7-test20c, 20261226015851800 | the Phase 6 join (bacf09ea4) | affected (fix round) | 1299 tests: 1175 passed, 124 red, the `level_npc` cascade, fixed by ef3d3727c |
| p7-batch21, 20261226034335308 | batch 21 (K352 (2), K350, bosses, B-2, A-3/D-6, A-9, K349, K353, K354, K357 (4)) | affected, heavy (stopped at heavy 179 of 265) | affected 7045 tests: 7003 passed, 42 red: ro-pcap convert (fixed by the package), the K349 zone counts, the party version test, the party-warp guard, Mark the Weakling, gathering_shown; all folded into batch 22 (44bfdbcb7) |
| p7-batch22, 20261226065910049 | 7000af002 | codegen for 2026-12-23, sqlx-prepare, clippy, affected, heavy | 24 reds (the K349 zone of rooms, the social component's answers, zero parameters, K357 party tests, K355 values pinned by tests, Mark the Weakling's row); folded into batch 23 |
| p7-batch23, 20261226124515037 | 4fc4f396c | the same | affected 7093 of 7095, heavy 263 of 265: the codegen snapshot (`Default`), Sevenfold's attack and defence (K355), quest 489 once; folded into batch 24 |
| p7-batch24, 20261226152248756 | 54fffce5c | the same | stopped: every snapshot template refused `teleport_gate`'s drop text (a `;` inside a reason, Phase 8's b246ef8ae fixes it) |
| p7-batch25, 20261226160639798 | 652abb96a | the same | affected 7094 of 7095, heavy 265 of 265 (all_quests and the templates included); the one red, the basis of K362's decided values in `official_values` |
| p7-fix26, 20261226191735239 | a0e7b6af5 | the red by name, affected -NoDependents against 652abb96a | did not compile: the new basis pattern's `{2}` inside `format!` |
| p7-fix27, 20261226192330006 | 2d0994097 | the same | green |
| p7-close, 20261226193956284 | 2d0994097 | codegen, keep-going check, `all,full` (deny, uexport and the codegen checks included), the Python tools (quest-scripts, drop-list-chances, capture-content, monster-family) | **green but for five `full` tests.** Green: generate (current for 2026-12-23), check, fmt, sqlx offline data, clippy, the category guard (7221 tests each in one category), `all` 7095 of 7095 (heavy and the snapshot templates included), deny, `ro-codegen validate` (0 errors) and `check` (K112 matrix: phase 7 has 60 of 138 rows not implemented and tested, the 46 `none` and 14 stubs), `ro-import check-mappings` (246 valid), gathering-stats, capture-content, uexport (188 of 188), the CI script tests and the four Python tools. `full` 10 of 15: red are `ro-codegen::legacy_tcp` and `legacy_udp` (P9-534, P9-535), `ro-pcap::zone_walk_phase3` (two tests, P9-536, P9-537) and `ro-protocol::rep_roundtrip` (P9-538) |

## Acceptance lines of Task 33

| # | Line | Result | Key numbers |
|---|---|---|---|
| 1 | K112: every phase 7 row implemented and tested, or named with what it waits for | **partly** | 138 rows: 78 implemented, 14 stub, 46 `none`. With batch 22, every implemented row and every stub carries a marker. Each `none` row waits for RE, a recording, the asset export or a user answer (scan, section 2) |
| 2 | Every reward path single-use against the database | ✅ in part | the event run, the pending store, the entry, the sign-in, the spin, the bingo, the lucky draw, the rank period and the king's election have their tests. The stakes (14b), the collection race and the castle tax are not built |
| 3 | Restart test with open runs; 100 rooms without a leak | ✅ | the restart of the director and the desk (Tasks 4c and 5); `rooms/end.rs` `a_hundred_rooms_open_and_close_without_a_leak` (one open room allowed, each stopped once, gone from World, its record ended), green in p7-batch25 |
| 4 | Tick time with 50 rooms and with 500 players in the castle war | ✅ in part | `combat/load.rs`: 500 players in one instance and 50 rooms of 10 keep a tick's p99 below the 50 ms period (spec §1, measured in the test build), green in p7-batch25; the castle war itself is not built (Task 23a), so its crowd is 500 players hitting each other |
| 5 | `-Scope all,full` green on the joined tree | ✅ but for five `full` tests | p7-close: `all` 7095 of 7095; `full` 10 of 15 (two import reruns, P9-534 and P9-535; three build-drift reds, P9-536 to P9-538) |
| 6 | The in-game list | open | not played; K317 closes without it |
| 7 | The guessed register approved | ✅ | the 47 rows (scan, section 5) approved as a whole by K362 (P7-C14) |
| 8 | The close audit (K337) | ✅ | 23 findings (12 medium, 11 low, none high) of three graph-based auditors, all carried as P9-480 to P9-502; two security rows to fix before players: P9-499 (the subevent socket) and P9-500 (the lucky draw news on unverified clan sockets); the audit moved Tasks 7, 25 and 30b from done to part |

## Done

| Task | What | Evidence |
|---|---|---|
| 3 | the event content: official hours (U1), K349's zone 18501 on channel 6 | content 0540 to 0553; `check_lone_channels` (44bfdbcb7) |
| 4a to 4c | rooms at runtime; membership, entry and return; release, relogin, boot and panic | `tests/rooms/*`; 6ce6e4af0, 999b1e1d3 |
| 5 | director and scheduler; server-wide state over a restart (K289) | 1790d396a |
| 6 | module, Lua scripts, notices | `tests/events/main.rs`; d54ed6e01 |
| 7 (part) | rewards, claims, the pending store; the reward bracket at join (P9-270). The price in experience or battle points is not built (P9-481) | `event/run.rs` |
| 8 | spawns by zone and channel: Death Valley's book bosses (K302 (4)), Narungard's Ayaz Ata (K331) | content 0552 |
| 10 | dungeon entry, limits and pool; K316; the window RPCs | `tests/rooms/dungeons.rs`, `item_services/dungeon_key.rs` |
| 14 | registration, squads, matching; `autoParty` counted | `tests/events/main.rs` (registration requests and answers) |
| 16 | surrender and AFK votes | `instance/event/votes.rs`; 1d8f5872d |
| 19, 20 | command-mode duel (K304 (2)/(3)), anger gauge | `tests/duel/*` |
| 21 | world bosses, towers, portals; K325 | content 0551 |
| 24, 25 (part) | bonus events (K289); ranking and point resets; the rank rewards of a season are not paid (P9-480) | |
| 26 | titles; K299 (4) title loss; the king's note (K331) | game 0545 |
| 27 to 29 | daily sign-in (K303 (2)), spin board (K313), bingo (K311, K335) | 2660d9fb1, 70c17d114 |
| 30a, 30b (part) | lucky draw and its clan socket; the subevent socket is still the Node stub (P9-499) | `ro-social/clan/lucky.rs`; `item_services/lucky_request.rs` |
| 31 | hunting race | `hunt_credit` |
| 36 | king's election (K258 (1)) | `world/ranking/clans.rs` |

**Besides the tasks:**
- K344: Mark the Weakling (a673a38e6).
- K350: Friend Teleport refused only in event zones.
- K352: death and the mount.
- K354: no experience lost in a dungeon run.
- K357 (4): one zone and channel per party (88d8b8ce6, e393b7496).
- K355: the monster values (content 9009, 410 values).
- Batch 22's wire tests of the dungeon room and the events, and the T38 damage and pool procs (af71704e4, ac98b48d0).
- K362: the seven later measurements win over their older sourced values, and content 9009 holds no HP of an
  unmeasured monster above level 72 (K357 (2)); both regenerated by the tools (`tools/monster-family`,
  `tools/capture-content`), never by hand.
- Task 33's acceptance tests: the 100-room leak test and the tick timings (15c606896).

## Missing, carried

The [closing scan](closing-scan.md) gives each line with its owner in section 7 (P7-C1 to P7-C16). In short:
- **Need RE or a recording:**
  - Collection Race Plus;
  - the Sevenfold and castle war objects;
  - the lucky draw's 17.0.1 details answer;
  - the death match reset;
  - the gift widgets;
  - matching;
  - the king title's width;
  - the team record 0x84;
  - boss turns;
  - `playerAt`;
  - the low-HP and charge procs;
  - the ROW Assistant.
- **Need the asset export:** the mount race, the caves' objects and the special skill area.
- **Need the user:** U11, U14 and U15 (stakes). U17 (tax) was answered by K229 (3); the tax share waits for Task 23a (P9-491).
- **Never sent on purpose:** the spin board's UDP calls (Phase 8 Task 2, `never_sent`).

## Decisions of the phase

K205 to K360. The ones that changed code in the last rounds:
- K316: the dungeon levels;
- K325: Death Valley;
- K331: Narungard and the king's note;
- K343: levels capped at 25;
- K344: Mark the Weakling;
- K349: the Snowball War's zone;
- K350: Friend Teleport;
- K352: death and the mount;
- K353: the party target and the castle-war alliance;
- K354: deaths in a dungeon;
- K355: the monster values;
- K357: the party zone rule and the answers of 2026-12-26;
- K360: the 17.0.1 package joins Phases 7, 8 and 9 and goes to `main` with this close.

## Next phase

Phase 8 starts only on the user's word, with the carried lines it owns: Task 2's `never_sent` key (P7-C4) and the closing marks of the gap rows (T33).
