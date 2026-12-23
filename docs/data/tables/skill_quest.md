# `content.skill_quest` — unlocking of a skill against items and gold

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 140 assets → 140 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | all 140 skill quests | verified |
| SDK struct | `SkillQuest : DataAsset` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | 6 scalar fields and 2 lists | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |
| DataTable | `DT_SkillQuestInfoDB` (140 rows) | same 140 assets; only a list of references | verified |
| Enum | `Nation`, `EPlayerClass` in the SDK dump | discrete values | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `magic_id` | `SkillId` | integer | skill that is unlocked; unique, and the value stored per character | — | — | no | verified | foreign key to content.magic (group 14c, K53) |
| `asset_path` | `AssetPath` | text | object path of the SkillQuest asset; the client sends this object in NativeServerPlayerSkillQuest | — | — | no | verified | built by the extractor: <Package>.<Name> |
| `quest_nation` | `QuestNation` | smallint | nation of the skill | — | Nation | no | verified | enum name converted by the extractor |
| `quest_class_player` | `QuestClassPlayer` | smallint | class that may unlock it, exact match | — | EPlayerClass | no | verified | client code 0x1455E19A0; enum name converted by the extractor |
| `quest_player_level` | `QuestPlayerLvl` | integer | lowest player level, inclusive | — | — | no | verified | client code 0x1455E18C0; class default 80 (constructor 0x1455A74F0), used by 24 assets |
| `gold_cost` | `GoldReward` | bigint | gold **taken** from the player who pays with item group 1 | — | — | no | verified | N-16; the source name says reward, but client code 0x1455CF2F0 (SkillQuest.QuestRobItem) takes it |
| `secondary_gold_cost` | `SecondaryGoldReward` | bigint | gold taken when paying with item group 2; 0 in all rows | — | — | no | verified | N-16; as gold_cost |

### 2a. Guessed columns

none

### 2b. Source columns not imported

| Source column | In the source rows | In schema / struct | Reason |
|---|---|---|---|
| `RewardItem`, `SecondaryRewardItem` | yes | yes | lists; `content.skill_quest_cost_item` |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `skill_quest_pkey` | `(magic_id)` | 140 distinct values |
| Unique | `skill_quest_asset_path_key` | `(asset_path)` | lookup of the object the client sends |
| Foreign key | `skill_quest_magic_id_fkey` (planned) | `magic_id → content.magic(magic_id)` `ON DELETE RESTRICT` | 140 of 140 exist in MAGIC; table and key names of group 14c (K53) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | In this group although not in the plan row | same source file, and the login reply needs the unlocked skills; no other group covers them. A user decision | SDK, `ClinetRecvSkillOpen` |
| 2 | `GoldReward` → `gold_cost`, `RewardItem` → `skill_quest_cost_item` | the client takes them from the player | 0x1455CF2F0 |
| 3 | Separate from `content.quest` | no common field: no tasks, no NPC, no progress | SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | No skill quest exists for the Kurian class | nothing in this build | — |

## 6. Verification

- **Parity:** 140 source rows = 140 DB rows; `ro-import report` diff 0.
- **Sample row:** `magic_id` = 30162744: asset `/Game/MMO/Quests/PlayerSkillQuest/LunaskarMage/BatonofFire.BatonofFire`, quest_nation 1, quest_class_player 110, quest_player_level 82, gold_cost 20000000.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value exists in `EPlayerClass`, `Nation` (checked against the SDK dump; the enums must be in the catalog before the import test).
