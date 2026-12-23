# `content.quest_map_former_path` — paths a quest had before a declared move

| Field | Value |
|---|---|
| Kind | registry |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | — (registry step, `quest_map.md` section 4) |
| Rows | written by the registry step; 0 after the first import |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Declaration file | `data/quest-map/<build>.toml` (committed), `[[move]]` | the moves | operator |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `quest_path` | — | text | path a quest had before a declared move | — | — | no | verified | may occur in several rows (a path can move away twice); may not appear as a new path again without a declaration |
| `quest_id` | — | integer | the quest that moved | — | — | no | verified | foreign key to content.quest_map |
| `replaced_in_build` | — | text | build in which the move was declared | — | — | no | verified | server: new; written by the registry step (quest_map.md section 4) |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `quest_map_former_path_pkey` | `(quest_path, replaced_in_build)` | a path can move away more than once (rule 1 allows former paths as targets) |
| Index | `quest_map_former_path_lower_quest_path_idx` | `(lower(quest_path))` | undeclared-return check of rule 3 |
| Foreign key | `quest_map_former_path_quest_id_fkey` | `quest_id → content.quest_map(quest_id)` `ON DELETE RESTRICT` | — |
| Index | `quest_map_former_path_quest_id_idx` | `(quest_id)` | N-28 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table instead of several paths per row in quest_map | the current path stays a plain unique column | — |

## 5. Open questions

none

## 6. Verification

- **Round trip:** declare a move; the old path appears here with the build, the id is unchanged.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
