# The dungeon monsters without combat values (P11, user report 2026-12-30)

## Report

The user entered Land of Despair (zone 15000, level `/Game/Maps/L_SoloDungeon`) on the development server: the room
opened and ran, but held no monster. The server log of the room start (2026-12-30 02:09:55) lists every point of the
level with `dungeon monster without combat values: left out` (Slot1 91001, Slot10 to 12 91021, Slot13 to 16 91017,
Slot17 to 19 91013, ..., SlotBoss 91033, final boss).

## Cause

- A room spawns a dungeon point only when its monster has a combat-ready `content.npc_stat` row: level, maximum HP,
  `damage` and `defense` (`NpcStat::is_combat_ready`, `crates/ro-game/src/instance/dungeon.rs` `start_dungeon`).
- No monster of a `dungeonSpawner_C` list had an `npc_stat` row. Content 0311 left them out on purpose: "their level
  is the dungeon difficulty's, which one npc_stat row cannot hold; they come with the difficulty rule of Phase 7 Task
  11a" (gap G-P5-20). That rule was never written. Yet each difficulty names its **own** monster numbers (Land of
  Despair: 91001 EASY, 91002 HARD, 91003 HELL, 91004 DEATH, 91204 the fifth list), so one row per monster holds one
  level after all.
- The generators could not help: `tools/capture-content` and the K400 calibration only change rows that exist
  (`UPDATE content.npc_stat`); a measurement of a monster without a row waits (`no row`). The EASY run of 2026-12-26
  had measured all nine EASY monsters (K357, `docs/phase-9/k357-data/k357-monster-values.csv`), but they never
  reached `measured-values.csv`.

## The fix (content 0927, 9018, 9019)

1. `tools/monster-calibration/dungeon_rows.py` writes content **0927**: 230 hand rows by `npc_stat.md` section 7 with
   the level rule r1d (section 11), for every monster a selectable difficulty of the nine dungeons of
   `DT_DungeonInfoDB` spawns. Levels: 9 observed, 27 stepped from the EASY slot, 144 regular (base − 3), 50 bosses
   (base + 9).
2. `tools/capture-content/generate.py --monsters` with the nine EASY monsters of the K357 file (basis tagged "Land of
   Despair EASY (K357 (9))") writes content **9018**: 53 values.
3. `tools/monster-calibration/calibrate.py` writes content **9019**: 1434 values nobody measured, from the unchanged
   K400 fit (the EASY monsters stay out of the fit, K357 (9)); no drop chance changes.
4. **K414 (6)** (user, 2026-12-30): 0927 gives the 27 HARD, HELL and DEATH monsters of Land of Despair their EASY
   twin's measured HP, MP, attack and defence times the ratio of the K400 curve between the two levels, and the twin's
   swing interval (132 cells, `guessed`, basis "K414 (6)", no target of the calibration: `base.DERIVED`).

Migration numbers: 0927 was free on every branch (0926 is the last 09xx below 0940); 9017 is taken by
`phase-11/forum-world` (its calibration run), so the generators took 9018 and 9019. When both branches join, run
`calibrate.py` once more on the joined tree (both runs touch `data/official-values/` and the chance files).

## Land of Despair (zone 15000)

Difficulties of the window: EASY 55-85, HARD 60-85, HELL 65-85, DEATH 70-85 (the fifth list, 912xx, has no range and
spawns nothing). 33 points per difficulty; per difficulty 8 regular monsters and the final boss Lizard Dragon.

| EASY monster | Level | HP | MP | Attack (`damage`) | Defence | Swing ms |
|---|---|---|---|---|---|---|
| 91001 Ogre | 44 o | 7011 o | 5492 o | 682 fit (seen 279, only seen) | 244 r | 3068 r |
| 91005 Barbarian Human | 48 o | 8999 o | 5492 o | 359 r | 274 r | 2137 r |
| 91009 Zombie Axeman | 49 o | 9304 o | 5492 o | 407 o | 304 r | 1550 r |
| 91013 Sting | 50 o | 10416 o | 5492 o | 429 r | 324 r | 2244 r |
| 91017 Lizardman | 52 o | 10732 o | 5492 o | 1050 r | 335 r | 1995 r |
| 91021 Guardfish | 54 o | 10990 o | 5492 o | 464 r | 353 r | 2272 r |
| 91025 Spider Queen | 58 o | 14084 o | 5492 o | 535 o | 390 r | 2123 r |
| 91029 Wumbat | 60 o | 18718 o | 5492 o | 676 o | 394 r | 1936 r |
| 91033 Lizard Dragon (boss) | 64 o | 46085 o | 5492 o | 724 r | 506 r | 2020 r |

o = observed (K238 good), r = measured rough (stored `guessed` with its interval), fit = K400 calibration (`guessed`).
Poison resistance as measured; experience and gold by the K400 fit (no proven bonus state in the recording). All
recorded 2026-12-26 (K239), client build 2026-12-17.

HARD, HELL and DEATH (91002 … 91036, 27 monsters): the EASY level of the slot + 5, + 10, + 15 (r1d); HP, MP, attack,
defence = the EASY twin's measured value x the K400 curve ratio between the two levels, swing = the twin's (K414 (6));
experience and gold by the K400 fit; all `guessed`. HP / attack / defence:

| Slot's EASY twin | EASY | HARD | HELL | DEATH |
|---|---|---|---|---|
| Ogre 91001 | 7011 / 682 fit / 244 | 10286 / 909 fit / 276 | 14714 / 1185 fit / 308 | 20594 / 1516 fit / 341 |
| Barbarian Human 91005 | 8999 / 359 / 274 | 12934 / 469 / 307 | 18177 / 603 / 340 | 25049 / 761 / 374 |
| Zombie Axeman 91009 | 9304 / 407 / 304 | 13309 / 530 / 339 | 18626 / 678 / 376 | 25576 / 854 / 413 |
| Sting 91013 | 10416 / 429 / 324 | 14831 / 557 / 361 | 20673 / 710 / 399 | 28287 / 891 / 438 |
| Lizardman 91017 | 10732 / 1050 / 335 | 15146 / 1352 / 372 | 20950 / 1713 / 410 | 28471 / 2137 / 448 |
| Guardfish 91021 | 10990 / 464 / 353 | 15381 / 593 / 390 | 21119 / 747 / 429 | 28516 / 927 / 467 |
| Spider Queen 91025 | 14084 / 535 / 390 | 19408 / 675 / 428 | 26290 / 840 / 468 | 35071 / 1032 / 508 |
| Wumbat 91029 | 18718 / 676 / 394 | 25611 / 848 / 431 | 34473 / 1049 / 470 | 45729 / 1284 / 509 |
| Lizard Dragon 91033 (boss) | 46085 / 724 / 506 | 62225 / 898 / 551 | 82773 / 1101 / 597 | 108645 / 1335 / 644 |

Ogre 91001's attack was only seen (279), so its twins' attack stays with the rule and the K400 fit.

## The other dungeons

Every dungeon of the window had the same gap; all are filled the same way (no recording: level by r1d, values by the
K400 fit, all `guessed`):

| Zone | Level | Monsters | Selectable difficulties (base level) | Levels | HP | Attack |
|---|---|---|---|---|---|---|
| 8000 Clan Boss | L_ClanBoss | 5 | 5 × `1-85` (85) | 94 | 123904 | 5962 |
| 8500 Svaland | L_Svaland | 23 | 80, 85 (HELL, DEATH not active) | 77-94 | 38861-216155 | 3316-7155 |
| 9000 Kaleb's Dungeon | L_KalebDungeon | 49 | 80, 85 | 77-94 | 48072-240356 | 3036-7155 |
| 15500 Dragon's Lair | L_ClanDungeon | 49 | 63, 65, 68, 70 | 60-79 | 5323-77334 | 1202-4318 |
| 16500 Arachne's Den | L_LavaDungeon | 2 | 4 × 80 | 77-89 | 77245-146627 | 4027-5708 |
| 17000 Darkness Cavern | L_SwampDungeon | 64 | 74, 75, 80, 85 | 71-94 | 28506-149583 | 2615-5585 |
| 17500 Abandoners Cave | L_AbondenersCaveDungeon | 2 | 4 × 80 | 77 | 48072-77245 | 3316-4027 |
| 2500 Titan's Arena | L_ClanBoss_5v5 | 0 | no dungeon spawner (Balrog 21005 has its row since content 0311) | | | |

Not filled: the Inferno Temple monsters 98001 … 98004 (`L_InfernoTemple`, an event room, not in `DT_DungeonInfoDB`:
no entry level to start a rule from; `temple monster without combat values`), the event-room actors and room objects
(G-P5-20's rest), and the Scared Rae boss points 90027/90028 of `L_ClanDungeon` (boss spawners placed for zone 9000,
up to 11 m above the ground: `npc_spawn_real/ground.rs`; a row would let the boot spawn them).

## Guessed values (R-PROTO-10)

| Value | Guess | Source / basis | Replaced by |
|---|---|---|---|
| Level of a non-EASY Land of Despair monster | EASY level of its slot + (base − 55) | r1d, `npc_stat.md` section 11 | a HARD/HELL/DEATH recording |
| HP, MP, attack, defence of a non-EASY Land of Despair monster | EASY twin's measured value x the K400 curve ratio (HP exp(−1.0407 ln L + 0.5996 ln² L), MP L^1.265, attack exp(0.5662 ln L + 0.2745 ln² L), defence L^1.150) between the two levels | K414 (6), content 0927 | a HARD/HELL/DEATH recording |
| Swing interval of a non-EASY Land of Despair monster | the EASY twin's measured interval | K414 (6), content 0927 | a HARD/HELL/DEATH recording |
| Level of a monster of the other dungeons | base − 3 (regular), base + 9 (boss) | r1d: the offsets of Land of Despair EASY | a recording of that dungeon |
| Base level where anyone enters (`1-85`) | 85 | r1d | a recording |
| HP, MP, attack, defence, swing, experience, gold of every other unmeasured dungeon monster | the K400 fit at its level | content 9019, `calibration/last-run.md` | a recording (the next calibration run) |
| Resistances, hit and evade rates, box mode | section 7 rules r6, r6w, r7, r8, r11 | content 0927 | a recording |
| Experience and gold of the EASY monsters | the K400 fit | content 9019 | a recording with a proven bonus state |

## Findings for the controller

- **K245 (4), a measured boss:** Lizard Dragon 91033 (EASY, level 64) has 46085 HP observed; the fit's base at level
  64 is about 22650 (without family and band factors), so measured / base is 2.03, close to 70027 (2.09, the only measured boss so far in
  `calibration/last-run.md`). Its attack 724 and defence 506 (rough) lie under the K244 (3) rule (1409, 470 at 64:
  attack far below, defence near). The calibration keeps the EASY monsters out of the fit (K357 (9)), so its report
  does not list this boss: reported here for the user.
- **Harder was not always stronger** under the plain fit (HARD Barbarian Human 8522 HP against EASY 8999, HARD Lizard
  Dragon 38161 against 46085): resolved by K414 (6), the harder twins now derive from EASY (table above; the heavy test
  `a_harder_land_of_despair_monster_is_never_weaker_than_its_easy_twin`).
- **Kaleb's final boss (RE A1, answered 2026-12-30):** its slot `1Goblinler` (95301 … 95305, `IsFinalBoss`) is
  switched off in the level; the room's begin play skips every final boss slot and `EventRoom_Dungeon_C` force-spawns
  it once the `2ndBoss2` stage is cleared (`docs/phase-11/re-p11-a1-kaleb-final-boss-forcespawn.md`, phase-4-item).
  Our loader already keeps a switched-off final boss slot (`load/event.rs`: enabled, final boss or held) and the run
  calls the final boss after the last held slot (`event/dungeon/run.rs`), so the room was right but for the missing
  rows: 0927 gives 95301 and 95302 theirs. Tests: `run.rs` `kalebs_final_boss_comes_after_the_second_held_boss`,
  heavy `phase7_events_real::dungeon_monsters::kalebs_switched_off_final_boss_loads_and_can_fight`. (The first
  version of this note said the slot was dropped by the loader: wrong.) Kaleb's Dungeon itself stays closed.
- Seven dungeon monsters have no client drop list (12034, 12037, 12038, 12039 of Kaleb's waves, 90041 Poisonous
  Plant, 95011, 95025): they drop nothing; no list is made up (`calibration/last-run.md`).

## Tests

- `python -m unittest discover -s tools/monster-calibration` (`test_dungeon_rows.py`: the level rule, the fill rule,
  the committed 0927 equals a fresh run, every Land of Despair monster of the four difficulties has a row, the EASY
  levels, the K414 (6) curve ratio and twins, each harder twin at least its EASY twin); `dungeon_rows.py --check`, `capture-content/generate.py --check`, `calibrate.py --check`.
- Heavy: `ro-content` `phase7_events_real::dungeon_monsters` (every point of Land of Despair in every selectable difficulty
  can fight, vacuum 33 × 4; the EASY values; every monster of every dungeon can fight; each HARD, HELL and DEATH
  monster's HP, attack and defence at least its EASY twin's, vacuum 33 × 3 × 3).
- DB: `ro-content` `phase3_npc_magic` counts (+230 rows), `official_values`.
