# `content.quest_bring_task` — item the player has to hand over

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 646 list elements → 646 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | `BringTasks` of 279 quests | verified |
| SDK struct | `QuestTaskBring` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | 4 fields | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | `AssetPath` | integer | the quest (foreign key to `content.quest`) | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `task_number` | — | smallint | position in BringTasks | — | — | no | verified | server: new; list position written by the extractor, 0-based as in the source array |
| `item_id` | `ItemToBringItemID` | integer | item to hand over; full item number (base + extension part) | — | — | no | verified |  |
| `amount_to_bring` | `AmountToBring` | integer | amount; checked in the inventory and removed at turn-in, so no counter is stored | — | — | no | verified | client code 0x1455E79F0, 0x1455CDA00 |
| `npc_name` | `NpcName` | text | NPC name for display; empty in 623 rows, otherwise a merchant | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

| Source column | In the source rows | In schema / struct | Reason |
|---|---|---|---|
| `SlotName` | yes | yes | list; `content.quest_bring_task_slot` |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_bring_task_pkey` | `(quest_id, task_number)` | 646 distinct pairs; at most 11 tasks per quest |
| Foreign key | `quest_bring_task_quest_id_fkey` | `quest_id → content.quest(quest_id)` `ON DELETE RESTRICT` | all rows resolve |
| Foreign key | none on `item_id`; checked reference to `content.item(item_id)` | — | 645 of 646 rows exist in `content.item` (measured against the 27682 items of all ITEMEXT tables (ro-ramtables output of both minidumps, identical); `content.item` holds full numbers (group 14b, K57)). The one row that does not: 120110001 in `DorionQuest/Toplama/Buy_a_weapon`, an unregistered quest; its base 120110000 ("Training Sword") exists, but no ITEMEXT row of that base. A key would make the import fail on Rise data, so the group test asserts exactly this one unresolved item |
| Index | `quest_bring_task_item_id_idx` | `(item_id)` | which quests need an item |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No progress is stored for these tasks | the client checks the inventory; the items are removed at turn-in | 0x1455E79F0, 0x1455CDA00 |
| 2 | 0-based `task_number` | same as for kill tasks; not a progress counter | SDK |

## 5. Open questions

none

## 6. Verification

- **Parity:** 646 source rows = 646 DB rows; `ro-import report` diff 0.
- **Sample row:** `/Game/MMO/Quests/DeathValleyQuest/Lunaskar/ObtainBookofDorionSigil.ObtainBookofDorionSigil`, task 0: item_id 910253000, amount_to_bring 7.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
