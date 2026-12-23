# `content.quest_bring_task_slot` — spawn slots where a bring task can be done

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 522 list elements → the same number of rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | `SlotName` of the `BringTasks` elements | verified |
| SDK struct | `QuestTaskBring` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | `TArray<FText> SlotName` | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | `AssetPath` | integer | the quest (foreign key to `content.quest`) | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `task_number` | — | smallint | the task (foreign key to `content.quest_bring_task`) | — | — | no | verified | server: new; list position written by the extractor, 0-based as in the source array |
| `slot_number` | — | smallint | position in SlotName | — | — | no | verified | server: new; list position written by the extractor, 0-based as in the source array |
| `slot_name` | `SlotName` | text | name of a spawn slot in the level (`ProteanBael_29`) | — | — | no | guessed | field and values verified; that it names spawner actors is inferred from the names and from Server_TeleportQuestSlot |

### 2a. Guessed columns

- `slot_name`: field and values verified; that it names spawner actors is inferred from the names and from Server_TeleportQuestSlot.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_bring_task_slot_pkey` | `(quest_id, task_number, slot_number)` | distinct by construction; the name is not unique within a task |
| Foreign key | `quest_bring_task_slot_quest_id_fkey` | `(quest_id, task_number) → content.quest_bring_task` `ON DELETE RESTRICT` | all rows resolve |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Position is part of the key | some tasks list the same slot twice (5 tasks in both lists together); two lists end with an empty name, which is kept | data |
| 2 | Imported although display is done by the client | Server_TeleportQuestSlot(QuestData, QuestIndex, MonsterId) makes the server choose a slot | SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Positions of the slots are not in this data; the names have to be found in the level files | teleport to a slot | group 14f / level export |

## 6. Verification

- **Parity:** 522 source rows = 522 DB rows; `ro-import report` diff 0.
- **Sample row:** `/Game/MMO/Quests/DorionQuest/NewDorionToplama/BearRug.BearRug`, task 0, slot 0 = `HornedBear_7`.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
