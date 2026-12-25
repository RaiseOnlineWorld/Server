# `content.quest_kill_task` — kill task of a quest

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 626 list elements → 626 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | `KillTasks` of 448 quests | verified |
| SDK struct | `QuestTaskKill` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | 17 fields | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | `AssetPath` | integer | the quest (foreign key to `content.quest`) | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `task_number` | — | smallint | position in KillTasks; task n is counted in column `task<n+1>` of game.quest_progress | — | — | no | verified | server: new; list position written by the extractor, 0-based as in the source array |
| `character_to_kill_id` | `CharacterToKillID` | integer | target: NPC/monster id, or 1 = a Lunaskar player, 2 = a Protean player | — | — | no | verified |  |
| `secondary_alternative_character_to_kill_id` | `SecondaryAlternativeCharacterToKillID` | integer | second target of the same task; 0 = none | — | — | no | verified |  |
| `tertiary_alternative_character_to_kill_id` | `TertiaryAlternativeCharacterToKillID` | integer | third target; 0 = none | — | — | no | verified |  |
| `quaternary_alternative_character_to_kill_id` | `QuaternaryAlternativeCharacterToKillID` | integer | fourth target; 0 = none | — | — | no | verified |  |
| `fifth_alternate_character_to_kill_id` | `FifthAlternateCharacterToKillID` | integer | fifth target; 0 = none | — | — | no | verified |  |
| `sixth_alternate_character_to_kill_id` | `SixthAlternateCharacterToKillID` | integer | sixth target; 0 in all rows | — | — | no | verified |  |
| `kill_name` | `KillName` | text | target name for display | — | — | no | verified |  |
| `number_of_kills` | `NumberOfKills` | integer | kills needed | — | — | no | verified | client code 0x14573D370 (GetQuestNumberOfKills) returns this value for every class and weapon |
| `number_of_kills_mage_class_shield` | `NumberOfKillsMageClassShield` | integer | count for shield mages; not used by GetQuestNumberOfKills in this build | — | — | no | verified |  |
| `number_of_kills_mage_class_staff` | `NumberOfKillsMageClassStaff` | integer | count for staff mages; not used (as above) | — | — | no | verified |  |
| `number_of_kills_rogue_class_archer` | `NumberOfKillsRogueClassArcher` | integer | count for archer rogues; not used (as above) | — | — | no | verified |  |
| `number_of_kills_rogue_class_assassin` | `NumberOfKillsRogueClassAssassin` | integer | count for assassin rogues; not used (as above); differs from number_of_kills in one row (SweepingUndeads: 16, not 20) | — | — | no | verified |  |
| `npc_name` | `NpcName` | text | NPC name for display; empty in all rows | — | — | no | verified |  |
| `is_hour_limited` | `HourLimitlyTask` | boolean | kills count only between the two hours below; true in 2 rows | — | — | no | guessed | field and values verified; effect inferred from the names; source typo Limitly |
| `minimum_hour_limit` | `MinHourLimit` | integer | first hour of the day | unresolved | — | no | guessed | field and values verified; hour of the day inferred (1 and 6 in the two Ramadan quests); clock and inclusiveness unknown |
| `maximum_hour_limit` | `MaxHourLimit` | integer | last hour of the day | unresolved | — | no | guessed | field and values verified; hour of the day inferred (1 and 6 in the two Ramadan quests); clock and inclusiveness unknown |

### 2a. Guessed columns

- `is_hour_limited`: field and values verified; effect inferred from the names.
- `minimum_hour_limit`: field and values verified; hour of the day inferred (1 and 6 in the two Ramadan quests); clock and inclusiveness unknown.
- `maximum_hour_limit`: field and values verified; hour of the day inferred (1 and 6 in the two Ramadan quests); clock and inclusiveness unknown.

### 2b. Source columns not imported

| Source column | In the source rows | In schema / struct | Reason |
|---|---|---|---|
| `SlotName` | yes | yes | list; `content.quest_kill_task_slot` |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_kill_task_pkey` | `(quest_id, task_number)` | 626 distinct pairs; at most 4 tasks per quest |
| Foreign key | `quest_kill_task_quest_id_fkey` | `quest_id → content.quest(quest_id)` `ON DELETE RESTRICT` | all rows resolve |
| Foreign key | none on the six target columns | would be `→ content.npc_template` | 0 = none, 1 and 2 = players. Of the 626 NPC targets one is missing: 900554 ("Medusa", `Haggard/85Quest/Kesme/SweepingMythicalCreatures`), probably a typing error in Rise; kept as is |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Several monsters for one task stay in six columns, as in the struct | The struct has six fixed fields. 592 of 626 tasks use one, 10 two, 4 four, 20 five, none six; no gaps, no repetition. A kill of any of them counts for the task. A separate target table would lose the original names and add a join for 5 % of the rows | SDK, data |
| 2 | Player kills use the same column | Targets 1 and 2 are the nation of the victim: 102 tasks, always the nation opposite to `quest_nation`, names "Lunaskar" and "Protean" | data |
| 3 | Class-specific counts are imported but the server uses `number_of_kills` | The client function ignores class and weapon | 0x14573D370 |
| 4 | 0-based `task_number` | the client counts tasks by this index | 0x145747800 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Clock and limits of the hour window (2 Ramadan quests, both disabled) | those quests; the server reads whole hours of the zone UTC+3, the last one included (`guessed`, Phase 5 Task 10) | observation during the event |
| 2 | Who gets the kill (last hit, damage share, party)? The SDK has `EQuestTaskUpValueTypes` (DefaultTaskUp, EveryDamagedUser) per NPC in the server table | kill counting | observation |

## 6. Verification

- **Parity:** 626 source rows = 626 DB rows; `ro-import report` diff 0.
- **Sample row:** (`/Game/MMO/Quests/Haddar/85Quest/Kesme/SweepingUndeads.SweepingUndeads`, the task with number_of_kills 20 and number_of_kills_rogue_class_assassin 16).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
