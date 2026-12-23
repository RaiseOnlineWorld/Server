# `content.quest_required_premium` — premium types that allow a quest

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 224 list elements → 224 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | `NeedPremiums` of 56 quests | verified |
| SDK struct | `Quest.NeedPremiums` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | `TArray<uint8>`; enum names in the pak | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |
| Enum | `EPremiumType` in the SDK dump | None, Elite, Royal, Farm, XP, Battle, Craft | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | `AssetPath` | integer | the quest (foreign key to `content.quest`) | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `premium_type` | `NeedPremiums` | smallint | accepted premium; the player needs any one of the listed ones | — | EPremiumType | no | verified | client code 0x145799720; enum name converted by the extractor |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_required_premium_pkey` | `(quest_id, premium_type)` | 224 distinct pairs, 4 per quest |
| Foreign key | `quest_required_premium_quest_id_fkey` | `quest_id → content.quest(quest_id)` `ON DELETE RESTRICT` | all rows resolve |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No position column | any one of the types is enough, so order has no meaning | 0x145799720 |
| 2 | No foreign key to the premium table | the link between `EPremiumType` (1..6) and `PREMIUM_ITEM.Type` belongs to group 14e | — |

## 5. Open questions

none

## 6. Verification

- **Parity:** 224 source rows = 224 DB rows; `ro-import report` diff 0.
- **Sample row:** `/Game/MMO/Quests/DynamicWheel/Party/Lunaskar/WheelQuest10Protean.WheelQuest10Protean`: four rows, premium_type 3 among them.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value exists in `EPremiumType` (checked against the SDK dump; the enums must be in the catalog before the import test).
