# `content.quest_reward_item` — item reward of a quest

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 1275 list elements → 1275 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | `RewardsItemList` of 361 quests | verified |
| SDK struct | `QuestRewardsItem` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | 7 fields | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | `AssetPath` | integer | the quest (foreign key to `content.quest`) | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `reward_number` | — | smallint | position in RewardsItemList; the `RewardIndex` of TurnInQuest when is_all_item_give is false | — | — | no | verified | server: new; list position written by the extractor, 0-based as in the source array |
| `item_id` | `ItemId` | integer | item given; full item number (base + extension part) | — | — | no | verified |  |
| `amount` | `Amount` | integer | amount given | — | — | no | verified |  |
| `duration` | `Duration` | integer | Duration value of the new item; 0 = take ITEMTABLE.Duration of the item | unresolved | — | no | verified | client code 0x1455CDA00; same meaning as ITEMTABLE.Duration (group 14b) |
| `player_class_type` | `PlayerClassType` | integer | class that gets the item: 0 all, 1 warrior, 2 rogue, 3 mage, 4 priest; above 100 an exact EPlayerClass value (none in the data) | — | — | no | verified | enum unresolved: class group without SDK enum; client code 0x1455CDA00 |
| `give_flag` | `GiveFlag` | smallint | item flag of the new item (0, 10, 21 in the data) | — | ItemFlag | no | guessed | field and values verified; enum inferred: the value is passed on when the item is created, and 10 and 21 are no-trade members of ItemFlag; ByteProperty |
| `give_hours` | `GiveHours` | integer | not used by the turn-in code; 0 in all rows | hours | — | no | guessed | field and values verified; unit taken from the source name, effect unknown |
| `expiration_time` | `ExpirationTime` | integer | lifetime of the new item; 0 = unlimited (1440, 4320, 10080, 43200 in the data: 1, 3, 7, 30 days if minutes) | unresolved | — | no | guessed | field and values verified; meaning and unit inferred from name and round values |

### 2a. Guessed columns

- `give_flag`: field and values verified; enum inferred: the value is passed on when the item is created, and 10 and 21 are no-trade members of ItemFlag.
- `give_hours`: field and values verified; unit taken from the source name, effect unknown.
- `expiration_time`: field and values verified; meaning and unit inferred from name and round values.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_reward_item_pkey` | `(quest_id, reward_number)` | 1275 distinct pairs; up to 54 rewards per quest |
| Foreign key | `quest_reward_item_quest_id_fkey` | `quest_id → content.quest(quest_id)` `ON DELETE RESTRICT` | all rows resolve |
| Foreign key | `quest_reward_item_item_id_fkey` | `item_id → content.item(item_id)` `ON DELETE RESTRICT` | 1275 of 1275 rows resolve; measured against the 27682 items of all ITEMEXT tables (ro-ramtables output of both minidumps, identical); `content.item` holds full numbers (group 14b, K57) |
| Index | `quest_reward_item_item_id_idx` | `(item_id)` | where an item comes from |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Order matters: `reward_number` is part of the key | the client sends the position of the selected reward | TurnInQuest, 0x1455CDA00 |
| 2 | Experience, gold and battle points are columns of `content.quest` | single values in the struct | SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of `expiration_time` | item lifetime | observation of a timed reward |
| 2 | Is `give_flag` the `ItemFlag` of the new item? | trade lock of quest items | group 14b / observation |
| 3 | `player_class_type` has no value for the Kurian class | rewards for Kurian | observation; 114 quests have only class-specific rewards |

## 6. Verification

- **Parity:** 1275 source rows = 1275 DB rows; `ro-import report` diff 0.
- **Sample row:** `/Game/MMO/Quests/DeathValleyQuest/Lunaskar/50KillDevelop.50KillDevelop`, reward 0: item_id 385070000, amount 1, give_flag 10.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value exists in `ItemFlag` (checked against the SDK dump; the enums must be in the catalog before the import test).
