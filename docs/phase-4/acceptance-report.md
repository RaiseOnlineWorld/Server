# Phase 4 acceptance report

> **DRAFT of 2026-12-23.** Written by hand from the plan, the ledger and the closing scan. `TBD` = filled in after the last job. There is no `phase4-acceptance` script; the numbers come from the test queue.

Commit: `TBD` (branch `phase-4-item`), client build `2026-12-04`. Criteria: [the plan](../superpowers/plans/2026-12-19-phase-4-item.md), Task 20; decisions in [the decision log](../brainstorm/2026-12-06-decision-log.md) (K177 to K259).

**Result: TBD.** By K259 the phase goes to `main` when its tests pass, before the play test; what the play test finds is fixed afterwards.

| # | Step | Result | Key numbers |
|---|---|---|---|
| 1 | CI `all` and the `full` tests | TBD | last complete `all,full` run: TBD; last merge CI before the batches: 4,225 tests at d3a053a95 |
| 2 | `ro-codegen check`; protocol matrix with `closed_phase = 4` | TBD | on e20a6f876: 117 rows, 115 implemented and tested; needs batch 4-B and the phase change of `ServerPremiumReloadShop` ([closing scan](closing-scan.md), section 2) |
| 3 | Anti-dupe: trade, upgrade, bags, bank, web shop | TBD | the mixed run of two players: 384 runs under every fault. Not in it: coupons, changes of nation, race and job, registrations (P4-C28) |
| 4 | Upgrade parity | **open** | protocol and test are written ([upgrade-parity.md](upgrade-parity.md)); the official attempts were never made, so the chances stay `guessed` (Phase 8 T28) |
| 5 | Skill matrix | TBD | 1,891 skills reviewed; states after batch 4-C: TBD |
| 6 | Final review | ✅ | five areas, every fix re-reviewed and merged. The batches: TBD |
| 7 | Boot, import, shutdown | TBD | |
| 8 | Privacy scan and guide check before the push | TBD | |
| 9 | Play test by the user | open | after the merge (K259) |

## Done

- **Items:** bags, account bank, player trade, serial registry; upgrade at Dorion's anvil, item services, protection with a password; sets, runes, gear score, awakening.
- **Characters:** skill points by the official rule, premium, job, name, nation and race change, Battle Points, professions with crafting, fishing and dismantling.
- **Mounts and pets:** the list, mounts; pets as actors of the server (batch 4-B: TBD); emotes and the Quiver of Eternity.
- **Web shop:** 373 products, orders box, cart, gifts; the shop's own bag and favourites (batch 4-B: TBD).
- **World:** ground heights of every map, town NPCs of every map, aggression, Magical Looter, ROW Assistant.
- **From the official recordings:** measured monster values, drop chances and gold, one level per gain, experience by level difference, monsters that never miss (batches 4-A and 4-C: TBD).
- **Skills:** each of the 1,891 checked against text and data; missing effects built (batch 4-C: TBD).
- **Protection:** limits on requests and connections, a watch over the tasks of the server, audit lines of the admin commands.

## Missing

Everything here stands in a later plan; the ids are explained in the [closing scan](closing-scan.md).

| What | Where |
|---|---|
| The switch to client 17.0.0 (the layer is written) | Phase 5 T1c |
| Runes in sockets, quest skills, food for gathering | Phase 5 T3, T16, T15b |
| Skills that need a party | Phase 6 T7b |
| Procs of worn sets, held turns of monsters, marks on the ground | Phase 7 T38, T13 |
| Placed skills, blind, the last effect kinds | Phase 8 T26c |
| The three refactors of Task 3 | Phase 8 T36, unless merged before |
| Phase 3's acceptance run, E2E-B, E2E-C, parity samples | Phase 8 T28, T32, T33 |

## To find

- **By a recording:** upgrade chances, chest chances and the Present's model, most drop chances (every slot without a source stands at 0, quest items at 50 %), boss fights, a stun on a player, a placed skill, a running assistant.
- **By reverse engineering:** the peer's queue; the native questions wait for its analysis.
- **By the user:** the play test; the open questions in section 6 of the closing scan.

## Next: Phase 5 (quests)

The code of all its tasks is written on `phase-5-ahead`, not compiled. Order: merge Phase 4 into it, build and review it as one batch, then the maps. It brings the quest log, the quest scripts (727 for the present build, 853 for 17.0.0), skill quests, runes, gathering, the quest wheel, parties, and every map (K219 (2)). Its new Task 1c is the switch to client 17.0.0 and needs one session with the user.

## User acceptance

Status: **pending** (K259: merge first, play in the morning).

- Date: TBD
- Decision: TBD
