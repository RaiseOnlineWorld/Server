# `content.skill_tree_page_skill` — skills listed on each skill page

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/skill_tree_page_skill.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 1716 elements of 198 non-empty pages -> 1716 rows |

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
| `skill_page_id` | `_row` | integer | page | — | — | no | verified |  |
| `position` | `_index` | integer | order on the page | — | — | no | verified | 0-based order on the page |
| `magic_id` | `_value` | integer | skill (content.magic) | — | — | no | verified | obfuscated skill number = content.magic.magic_id (14c, K53); 428 of 1661 distinct values have no MAGIC row |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `skill_tree_page_skill_pkey` | `(skill_page_id, position)` | 1716 distinct |
| Foreign key | `skill_tree_page_skill_skill_page_id_fkey` | -> `content.skill_tree_page` | 0 violations |
| Checked reference | none (no database key) | `magic_id` -> `content.magic(magic_id)` (14c); `[[reference]]` with `expected_violations = 430` | 430 rows / 428 skills missing: pages 113x-115x, 213x-215x (Kurian, see 14c decision 1), the x9 pages and 0/10/1000/190x/290x/4xxx-9xxx; not enforced, reported |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | 54 skills appear on two pages (e.g. 30320205 on 2095 and 2105); kept. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (2105, 0) = first skill of Fire.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
