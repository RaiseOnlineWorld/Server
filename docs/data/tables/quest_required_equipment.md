# `content.quest_required_equipment` — equipment that must be worn for a quest

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 8 list elements → 52 rows (1 slot with 2 to 9 items each) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | `NeedEquipments` of 8 quests | verified |
| SDK struct | `QuestNeedEquipments` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | two lists: `EquipmentSlots`, `ItemIDs` | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | `AssetPath` | integer | the quest (foreign key to `content.quest`) | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `requirement_number` | — | smallint | position in NeedEquipments. Every requirement must be met; one is met when any of its rows matches | — | — | no | verified | server: new; list position written by the extractor, 0-based as in the source array |
| `equipment_slot` | `EquipmentSlots` | smallint | index into the player's EquipmentArray (21 in all rows) | — | — | no | verified | uint8; client code 0x1455E1D90 (Quest.IsQuestLevel); enum unresolved: 21 is not in EEquipmentSlotDef |
| `item_id` | `ItemIDs` | integer | item that meets the requirement in this slot; full item number | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_required_equipment_pkey` | `(quest_id, requirement_number, equipment_slot, item_id)` | 52 distinct rows |
| Foreign key | `quest_required_equipment_quest_id_fkey` | `quest_id → content.quest(quest_id)` `ON DELETE RESTRICT` | all rows resolve |
| Foreign key | `quest_required_equipment_item_id_fkey` | `item_id → content.item(item_id)` `ON DELETE RESTRICT` | 52 of 52 rows resolve; measured against the 27682 items of all ITEMEXT tables (ro-ramtables output of both minidumps, identical); `content.item` holds full numbers (group 14b, K57) |
| Index | `quest_required_equipment_item_id_fk_idx` | `(item_id)` | covering index of the foreign key (K109; content 0015) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Both lists are written as slot-item combinations | the client accepts any listed item in any listed slot, so the combinations say the same; today each list has one slot | 0x1455E1D90 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Name of slot 21 (the items 620012032 to 620012040 are the fairies "Nyra (Lv32)" … "Nyra (Lv40)", matching the quest names "(Fairy Required)") | display only; the check compares numbers | group 14b |

## 6. Verification

- **Parity:** 52 source rows = 52 DB rows; `ro-import report` diff 0.
- **Sample row:** `/Game/MMO/Quests/DeathValleyQuest/Lunaskar/FairyChest.FairyChest`, requirement 0, slot 21, first item 620012034.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
