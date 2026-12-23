# Phase 3 E2E-B: monsters, combat, skills, death, experience, regeneration (Task 39)

The method is the one of `docs/phase-2/e2e-a.md`: the user runs the client on our local development
server and reports what each screen shows; the evidence comes from the server log and the
development wire log, given as counts, record names, record ids and times only (K120).

**Status: not run yet.** This file carries the checkpoint list of plan Task 39 so the session can be
recorded in it; no result below is filled in.

## Setup

- Release build from the integration tip of `phase-3-combat` (rebuild after the E2E-A2 merge
  `827af403`; the last build was 2026-12-16 23:06).
- Development database: `ro-import import` (content through `0038`), monsters of Q5 (Task 35) and
  `npc_stat.attack_delay` (Task 36/0036); `copy-drops` placeholder chances (K172) are in place.
- Dev server started with `config/development.toml`; wire log `logs/wire.log.<date>`.
- Test characters: the test Rogue (character 3), the test Warrior (character 4), level 80.
- A GM-spawned strong monster (`POST /cmd/spawn <character> <npc> [count] [x y z]`, e.g. npc 70033
  level 79) when the low-level Dorion monsters die in one hit.

## Checkpoint list (plan Task 39; spec §17 Phase 3 criteria 3–6)

| # | Check | Result |
|---|---|---|
| 1 | Monsters appear and disappear while walking | |
| 2 | Aggro, chase, and give up at the leash | |
| 3 | A passive monster with a flee reaction (a Chicken) runs when it is hit | |
| 4 | A boss of a served zone is absent at start and appears after its delay (or is spawned with the admin command) | |
| 5 | Basic attacks and skills of the class (melee, arrow or magic, heal); Quick Shot does not disconnect (E2E-A2 m-2) | |
| 6 | A speed buff and a monster's slow with no false movement refusal | |
| 7 | Unequip the weapon and see the damage fall | |
| 8 | The character window's attack, defence, maximum HP and MP equal the official values of the same character and gear (the recalc port, K141) | |
| 9 | The swing rhythm of a club matches the official one (1.49 s) | |
| 10 | Die to a monster and revive in town | |
| 11 | Town return within 3 s after a hit (refused with its reason) and after the window (allowed) | |
| 12 | A channel change in combat (refused) | |
| 13 | A level-up (by kills or with the admin level command close to the next level) | |
| 14 | Sit and watch HP/MP rise faster | |
| 15 | A GM account runs fast while slowed (never pulled back, K131) | |
| 16 | Craft tools equip (E2E-A2 m-3) | |
| 17 | Monsters attack the player (E2E-A re-run gap (c)); a monster hit takes HP, with the montage and damage records | |
| 18 | The character save on logout keeps the values (items, HP, EXP) | |

## Evidence

Fill in after the session: the server log counts (entry, kills, hits, refusals, deaths, level-ups),
the wire-log record counts, and any defect with its fix commit.
