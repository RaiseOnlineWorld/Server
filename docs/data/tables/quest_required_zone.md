# `content.quest_required_zone` — zone a quest is bound to

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14d |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | `quest_asset` (specified in `docs/data/tables/quest.md` section 7) |
| Rows | 4 list elements → 4 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pak assets | `data/quests/pak_quest_assets.jsonl` (895 records, one per pak path, origin `uexport` (ruling P66); 727 Quest and 140 SkillQuest exports, one asset each) | `NeedZones` of 4 quests | verified |
| SDK struct | `Quest.NeedZones` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | `TArray<int32>` | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_id` | `AssetPath` | integer | the quest (foreign key to `content.quest`) | — | — | no | verified | resolved from the asset path through content.quest_map (id_map) |
| `zone_id` | `NeedZones` | integer | zone the quest is bound to (5000, 7500) | — | — | no | guessed | field and values verified; whether acceptance, counting or both are limited is not shown (server setting quest.CheckQuestNeedZone, default true) |

### 2a. Guessed columns

- `zone_id`: field and values verified; whether acceptance, counting or both are limited is not shown (server setting quest.CheckQuestNeedZone, default true).

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_required_zone_pkey` | `(quest_id, zone_id)` | 4 distinct pairs |
| Foreign key | `quest_required_zone_quest_id_fkey` | `quest_id → content.quest(quest_id)` `ON DELETE RESTRICT` | all rows resolve |
| Foreign key | none on `zone_id`; checked reference to `content.zone_definition(zone_id)` | — | both values (5000, 7500) exist in group 14f. `zone_definition` is server-owned; a key from an imported table would make the import depend on operator data (R-DATA-4), so the import only reports unknown zones |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table although it has 4 rows | it is a list in the source and the importer has no array type | `_format.md` |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Does the zone limit acceptance, counting or both? The server limits the counting (`guessed`, Phase 5 Task 10) | 4 quests (Narungard, Christmas) | observation |

## 6. Verification

- **Parity:** 4 source rows = 4 DB rows; `ro-import report` diff 0.
- **Sample row:** `/Game/MMO/Quests/Narungard/100KillNarungardLunaskar.100KillNarungardLunaskar`, zone_id 5000.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
