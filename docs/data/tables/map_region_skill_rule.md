# `content.map_region_skill_rule` — skill blocked or enabled inside a special skill area, per class (SpecialSkillArea.BlockedSkillList / EnabledSkillList)

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | verified |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor` (specified in `map_start_point.md` section 7), part `region_skill_rule` |
| Rows | 8 -> 8 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client levels | 35 `.umap` levels in the client paks, exported read-only with CUE4Parse; proposed snapshot file `data/levels/level-actors.jsonl` | placed actors and their components | verified |
| SDK | actor classes in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field names and types | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level (/Game/Maps/Dorion/L_Dorion); = content.map.map_package where a world map exists | — | — | no | verified |  |
| `actor_name` | `ActorName` | text | actor name in the level (unique per level) | — | — | no | verified |  |
| `rule_list` | `RuleList` | text | BlockedSkillList or EnabledSkillList | — | — | no | verified |  |
| `class_list` | `ClassList` | text | WarriorSkillList, RogueSkillList, MageSkillList or PriestSkillList | — | — | no | verified |  |
| `list_index` | `ListIndex` | smallint | 0-based position in the list | — | — | no | verified |  |
| `magic_id` | `MagicId` | integer | skill (content.magic, group 14c) | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `other area values` | every other property of the skill area and its components: content.map_region (part region) |

Every member of SkillDataWithClasses (WarriorSkillList, RogueSkillList, MageSkillList, PriestSkillList) of both lists must be present after resolution; a missing class list stops the import (it is unresolved, not empty).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_region_skill_rule_pkey` | (level_path, actor_name, rule_list, class_list, list_index) | 8 distinct |
| Foreign key | `map_region_skill_rule_level_path_actor_name_fkey` | -> content.map_region(level_path, actor_name) ON DELETE RESTRICT |  |
| Foreign key | `map_region_skill_rule_magic_id_fkey` | -> content.magic(magic_id) ON DELETE RESTRICT (14c) | to be checked against content.magic |
| Index | `map_region_skill_rule_magic_id_fk_idx` | (magic_id) | covering index of the foreign key (K109; content 0015) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Rule table, not dropped (K33) | blocked skills are a server rule (Castle Defence War) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Behaviour of EnabledSkillList and OverrideSkillInfoList (empty here: the only skill area stores neither, and the native default `Default__SpecialSkillArea` holds four empty class lists and an empty override list, verified from the dump in task 14E-2) | skill rules | client code / observation |

## 6. Verification

- **Parity:** source rows = DB rows (8 -> 8); `ro-import report` diff 0.
- **Sample row:** (L_CastleDefenceWar, BP_SpecialSkillArea_C_1, BlockedSkillList, RogueSkillList, 0): magic_id 30326358.
- **All rows:** BlockedSkillList RogueSkillList 30326358, 30325374, 30160094, 30160694 and MageSkillList 30320522, 30154858, 30320529, 30154865; the Warrior and Priest lists and the whole EnabledSkillList are empty (native default).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
