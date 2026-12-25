# Phase 4 acceptance report

Written on 2026-12-24 by hand from the plan, the ledger, the play list and the [closing scan](closing-scan.md). There is no `phase4-acceptance` script; the numbers come from the test queue.

Commit: `phase-4-item` e06d2ac2b, pushed as `main` 5c7cacadc (same tree). The server serves client 17.0.0 (build 2026-12-17) on the development server; the repository's default build is still 2026-12-04 until Phase 5 T1c (K272 (2)). Criteria: [the plan](../superpowers/plans/2026-12-19-phase-4-item.md), Task 20; decisions in [the decision log](../brainstorm/2026-12-06-decision-log.md) (K177 to K312).

**Result: accepted by K308 (1) on 2026-12-24** (push 4, `5c7cacadc`), with the open items carried (P4-C1 to P4-C70 in the Phase 5 to 8 plans and the Phase 9 list). By K259 the phase went to `main` before the play test, and by K296 every later green `all,full` tree was pushed without asking. Two criteria of Task 20 are not met:
- **upgrade parity:** no official attempts exist (P4-C34);
- **the skill matrix (Task 38a):** it waits on an unmerged branch (P4-C32).

The play test has confirmed most of the phase. The fixes of its findings are green but were not played again (P4-C33).

| # | Step | Result | Key numbers |
|---|---|---|---|
| 1 | CI `all` and the `full` tests | ✅ | gate run of e06d2ac2b (batch 4-E round 3): quick 4,033, db 449, golden 225, codegen, deny, uexport, heavy 180, full 30 |
| 2 | `ro-codegen check`; protocol matrix with `closed_phase = 4` | ✅ | 122 phase 4 rows, all implemented and tested; `ServerPremiumReloadShop` moved to phase 8 (P4-C25). On 17.0.0: 39 verified, 81 to check again, 2 not in 17.0.0 |
| 3 | Anti-dupe: trade, upgrade, bags, bank, web shop | ✅ | the mixed run of two players: 384 runs under every fault; `anti_dupe` and `item_services` 184 of 184 after the fishing order fix (f8d2636d9); the 23 deferred mutants of batch 4-B's last job (2c) all killed. Not in the run: coupons, changes of nation, race and job, registrations (P4-C28) |
| 4 | Upgrade parity | **open** | protocol and test are written ([upgrade-parity.md](upgrade-parity.md)); the user records the official session (K304 (5)); the chances stay `guessed` until then (Phase 8 T28b, P4-C34) |
| 5 | Skill matrix | **partly** | 1,891 skills reviewed (38b). The generated matrix and its check (38a) are on the unmerged `phase-4/p4-skills` (P4-C32). The effects of batch 4-C, the skill gaps (K280 to K282), the placed skill actors (K290) and K295 are merged and green |
| 6 | Final review | ✅ | five areas, every fix re-reviewed and merged; batches 4-B, 4-C and 4-D reviewed before their merge (4-C's I-1 fixed first) |
| 7 | Boot, import, shutdown | ✅ | dev server switched to 7dd978a3e (the pushed tree's code) on 2026-12-24: backup, migrations, import of 124 tables, boot complete; the old build stopped and kept |
| 8 | Privacy scan and guide check before every push | ✅ | `privacy-scan --history` 0 hits and guide-rows 0 findings before each of the four pushes |
| 9 | Play test by the user | **in part** | see "Done" and P4-C33 |

## Pushes

| Push | `main` | Tree of `phase-4-item` | Tests of that tree |
|---|---|---|---|
| 1 (K259, K262: `main` rebuilt clean, force-push with lease) | 187100f39 Initial + 4659d5a80, 2026-12-23 | 117c1ff64 | p4-full-a 4,599 tests (quick, db, golden, codegen, deny, uexport) on 8c8741d4a and the joined-fix runs (heavy, full) |
| 2 | 4659d5a80..7d6437d07, 2026-12-23 | 937f654e2 | p4-post-push 4,794 of 4,795 + heavy 8 of 8; the red one fixed and run again (p4-fix-report 23 of 23) |
| 3 (K296) | 7d6437d07..2502b1e01, 2026-12-24 | 41655f58b | p4-full-a2 4,652 (quick 3,980, db 447, golden 225, codegen, deny, uexport) + p4-full-b3 199 (heavy, full) |
| 4 (K296) | 2502b1e01..5c7cacadc, 2026-12-24 | e06d2ac2b | quick 4,033, db 449, golden 225, codegen, deny, uexport, heavy 180, full 30 |

Pushes 2 to 4 were not forced. Each `main` commit has the same tree as its `phase-4-item` commit (checked).

## Done

- **Items:** bags, account bank, player trade, serial registry; upgrade at Dorion's anvil by its World Partition cell (K297); item services, protection with a password; sets, runes, gear score, awakening; every chest gives one item, the Fortune Teller always answers (K294).
- **Characters:** skill points by the official rule, premium, job, name, nation and race change, Battle Points, professions with crafting, fishing and dismantling; the new character's gift (K284); unlocked skills from the database (K295).
- **Mounts and pets:** the list and mounts; pets as server actors that follow, loot and come along, with the name in the first open; emotes registered by right-click; the Quiver of Eternity.
- **Web shop:** 373 products, the orders box, cart and gifts, the shop's own bag and favourites, four tabs, the home page paged like the official one.
- **World:** the ground heights of every map; every server-chosen position lands on the ground (K306 (1)); town NPCs of every map; aggression; Magical Looter; ROW Assistant.
- **Client 17.0.0:** login, the 2026-12-17 layer with all 857 call indexes proven, the snapshot, the client's game database as a source (K265), drop chances on the 17.0.0 lists (K266).
- **From the official recordings:** measured monster values by the statistics engine (K267, K268), drop chances and gold, one level per gain, experience by level difference, monsters that never miss.
- **Skills:** each of the 1,891 checked against text and data; the missing effects of batch 4-C built; blind (K281, K282); 43 monster swing skills (K280); 18 placed skill actors with their blueprint shapes (K290).
- **Protection:** limits on requests and connections, a watch over the tasks of the server, audit lines of the admin commands.
- **Confirmed in play on client 17.0.0** (2026-12-23):
  - a stat point spend, the premium end time, a level-up;
  - the bank between two characters, player trade;
  - fishing at Dorion;
  - the pet: register, call, loot, back to town, sent away;
  - the Quiver, an extra bag, Repair Hammer and Magic Hammer;
  - Magic Puppet and a five-minute assistant run;
  - the rogue's arrow skills, Frost Arrow's slow, Explosive Bolt, Camouflage, mount with Dash;
  - web shop rows 1 to 7.

  Earlier builds confirmed the ground, the bank, premium, sitting, upgrade, Vanish, mounts, the anvil rule, a GM-given item and observers.

## Missing

Every item here stands in a later plan or in the Phase 9 list; the ids are explained in the [closing scan](closing-scan.md), section 8.

| What | Where |
|---|---|
| The rest of the switch to client 17.0.0 (default build, 17.0.0 content, the old/new comparison) | Phase 5 T1c (P4-C1) |
| The skill matrix: merge `phase-4/p4-skills`, regenerate, its check | Phase 5 T1 (P4-C32) |
| The play rows not yet played (the fixes of 2026-12-23, Task 19 steps 1 to 7, the skill tree, rows 11 to 58) and the user's skill ticks (38d) | Phase 5 T20 (P4-C33) |
| Runes in sockets, quest skills, food for gathering, the skill book | Phase 5 T3, T8, T16, T15b (P4-C2 to C4) |
| Skills that need a party; clan points and the clan nation change | Phase 6 T7b, T10 (P4-C10 to C13, C36) |
| Procs of worn sets, held turns of monsters, marks on the ground | Phase 7 T38, T13 (P4-C15 to C18) |
| Placed skills still refused, the last effect kinds | Phase 8 T28, T26c (P4-C23, C24) |
| Upgrade parity and the anvil's wire form | Phase 8 T28b (P4-C34) |
| Every GM command of the client, the punishments | Phase 8 T21, T19 (P4-C35) |
| The three refactors of Task 3, the code quality rows | Phase 8 T36 (P4-C21, C39) |
| Phase 3's acceptance run, E2E-B, E2E-C, parity samples | Phase 8 T28, T32, T33 (P4-C22) |

## To find

- **By a recording** (Phase 9 list, "Recordings needed" and "Guessed values"):
  - upgrade chances, in the session of K304 (5);
  - chest chances and the Present's model;
  - most drop chances: every slot without a source stands at 0, quest items at 50 % (P9-122, P9-262);
  - boss fights (P9-121, P9-258);
  - a stun or pin on a player (P9-263);
  - a placed skill (P9-173);
  - a running assistant (P9-183);
  - a new character's gift (P9-297);
  - the 81 phase 4 rows "to check again" on 17.0.0 (P9-134).
- **By reverse engineering:** the peer's static loop ended on 2026-12-24.
  - **Live:** what is left needs one live sitting with the user on our own server: P9-090 to P9-105, of them P9-103 answered.
  - **Static:** the static phase 4 rows (P9-001 to P9-087) wait for Ghidra on a finished analysis of the 17.0.0 binary.
- **By the user:**
  - the play rows of P4-C33;
  - the skill ticks;
  - P9-232 (the gift date column of the shop, an economy log line, top-ups, six Otto items).

## Next: Phase 5 (quests)

Phase 5 is written ahead on `phase-5-ahead`, compiles, and is in its batch test rounds. The latest finished round: quick 4,557 green; db 482 of 483; heavy 228 of 234. Its owner was told to merge `phase-4-item` e06d2ac2b next. It brings:
- the quest log and the quest scripts (727 for the present build, 853 for 17.0.0);
- skill quests and skill books, runes in sockets;
- gathering with its foods and the recorded spawn points (K285, K288);
- the quest wheel, the party core, and every map (K219 (2)), Narun Tower among them.

Its Task 1 takes in this phase's carried lines first: the skill matrix branch and the 17.0.0 switch (T1c, its first green round of quick, db, golden and codegen done, heavy still red on 17 tests). The Phase 4 play rows open its in-game list.

## User acceptance

Status: **accepted by K308 (1)**. The open items are carried: the replay of the play fixes and the open play rows (P4-C33, with P4-C51 and P4-C69 of the closing audit), the skill matrix 38d (P4-C32, P4-C53), the official anvil recording (P4-C34). The read-only closing audit of the same day added P4-C40 to P4-C70 and P9-300 to P9-333 ([closing scan](closing-scan.md) section 12).

- Date: 2026-12-24
- Decision: accepted (K308 (1)); the three superseded branches deleted (K308 (10))
