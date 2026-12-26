# `content.trigger_skill_pool_skill` — skills and their rates in a trigger pool

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/trigger_skill_pool_skill.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 36 elements -> 36 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Skill/DT_TriggerSkillPoolWithItem` (one record per path, P66) | rows | verified |
| SDK struct | `TriggerSkillWithItem` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `trigger_pool_id` | `_row` | integer | pool | — | — | no | verified |  |
| `position` | `_index` | integer | order | — | — | no | verified |  |
| `magic_id` | `iSkillNum` | integer | skill that can trigger (content.magic) | — | — | no | verified | obfuscated skill number = content.magic.magic_id (14c, K53); 27 of 27 exist |
| `trigger_rate` | `TriggerRate` | integer | share of this skill in the pool's weighted draw: a firing pool casts ONE skill, picked by these shares (`docs/phase-9/re-p7-t38-followup2-trigger-pools.md`) | unresolved | — | no | verified | SDK int32; 3333/3333/3334 or 5000/5000: every pool sums to 10000; read by `ro_content::TriggerPoolTable` |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `trigger_skill_pool_skill_pkey` | `(trigger_pool_id, position)` | 36 distinct |
| Foreign key | `trigger_skill_pool_skill_trigger_pool_id_fkey` | -> `content.trigger_skill_pool` | 0 violations |
| Checked reference | none (no database key) | `magic_id` -> `content.magic(magic_id)` (14c); `[[reference]]` with `expected_violations = 0` | 0 violations; left out like the other skill references (14c) |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `trigger_rate` keeps its source name: the rates of every pool sum to 10000, but Rise does not define the unit (N-15). | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of `trigger_rate`. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (9, 0): skill 30028713, rate 3333.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
