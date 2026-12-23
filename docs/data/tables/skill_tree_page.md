# `content.skill_tree_page` — skill pages of the skill window

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/skill_tree_page.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 200 -> 200 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Skill/DT_SkillTreeInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `SkillTreeInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `skill_page_id` | `_row` | integer | page id (class * 10 + category) | — | — | no | verified | row key: class number * 10 + skill point category (14c skill.md 4.2); content.magic.skill_page_id refers to it (11 skills use 2120) |
| `page_number` | `PageNo` | integer | PageNo field | — | — | no | verified | equals the row key in 199 of 200 rows; row 2120 has PageNo 212 (kept as in the source) |
| `page_name` | `PageName` | text | page title | — | — | no | verified | Trainer, Attack, Fire, ... or the page number itself for 119 rows; shown in the skill window |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `skill_tree_page_pkey` | `(skill_page_id)` | 200 distinct |
| Unique | none | | `page_number` is unique today but nothing refers to it |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Key = row key, not `PageNo`: row 2120 has PageNo 212 and 11 skills of `content.magic` use page 2120. With the row key, `magic.skill_page_id` resolves for 1756 of 1891 skills; the other 135 have 1 (no page, as 14c says). | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Row 2120 / PageNo 212: data error in the client or intended. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 2105: page_number 2105, Fire.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
