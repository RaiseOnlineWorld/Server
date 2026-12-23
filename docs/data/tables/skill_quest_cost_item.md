# `content.skill_quest_cost_item` — items a skill quest costs

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 280 list elements → 280 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | `RewardItem` and `SecondaryRewardItem` | verified |
| SDK struct | `SkillQuestItemsReward` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | `ItemId`, `Amount` | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `magic_id` | `SkillId` | integer | the skill quest (foreign key to `content.skill_quest`) | — | — | no | verified |  |
| `item_group` | — | smallint | way of paying, chosen by the player: 1 = RewardItem, 2 = SecondaryRewardItem (parameter ItemGroup of NativeServerPlayerSkillQuest) | — | — | no | verified | written by the extractor; client code 0x1455CF2F0 |
| `item_number` | — | smallint | position in the list | — | — | no | verified | server: new; list position written by the extractor, 0-based as in the source array |
| `item_id` | `ItemId` | integer | item taken from the player | — | — | no | verified |  |
| `amount` | `Amount` | integer | amount taken | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `skill_quest_cost_item_pkey` | `(magic_id, item_group, item_number)` | 280 distinct rows |
| Foreign key | `skill_quest_cost_item_magic_id_fkey` | `magic_id → content.skill_quest(magic_id)` `ON DELETE RESTRICT` | all rows resolve |
| Foreign key | `skill_quest_cost_item_item_id_fkey` | `item_id → content.item(item_id)` `ON DELETE RESTRICT` | 280 of 280 resolve: two items, 389044000 "Skill book" and 389045000 "Tome of ability"; measured against the 27682 items of all ITEMEXT tables (ro-ramtables output of both minidumps, identical); `content.item` holds full numbers (group 14b, K57) |
| Index | `skill_quest_cost_item_item_id_fk_idx` | `(item_id)` | covering index of the foreign key (K109; content 0015) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `item_group` 1 and 2 as in the request of the client | the player pays with one of the two groups | 0x1455CF2F0 |

## 5. Open questions

none

## 6. Verification

- **Parity:** 280 source rows = 280 DB rows; `ro-import report` diff 0.
- **Sample row:** `magic_id` = 30162744: group 1 item 389044000 x 20, group 2 item 389045000 x 1.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
