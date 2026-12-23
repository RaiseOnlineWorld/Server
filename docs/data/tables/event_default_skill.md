# `content.event_default_skill` — fixed skill bar inside an event zone

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/event_default_skill.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 9 elements -> 9 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Event/DT_EventDefaultSkills` (one record per path, P66) | rows | verified |
| SDK struct | `Event_SkillBarDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_name` | `_row` | text | event level (ZoneName) | — | — | no | verified | row key = ZoneName (key_field); it is a level name (L_MountRace), not a zone, so level_name (ruling P57 naming) |
| `position` | `_index` | integer | bar slot | — | — | no | verified | slot on the event skill bar |
| `magic_id` | `_value` | integer | skill | — | — | no | verified | content.magic.magic_id; 9 of 9 exist |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `event_default_skill_pkey` | `(level_name, position)` | 9 distinct |
| Checked reference | none (no database key) | `magic_id` -> `content.magic(magic_id)` (14c); `[[reference]]` with `expected_violations = 0` | 9 of 9 exist |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One table: the DataTable row has no field besides the zone name and the list. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key ('L_MountRace', 0): 29960744.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
