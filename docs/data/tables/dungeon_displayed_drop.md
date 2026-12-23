# `content.dungeon_displayed_drop` — items the dungeon window shows per grade (display list, K51)

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/dungeon_displayed_drop.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 1,101 elements -> 1,101 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Dungeon/DT_DungeonInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `DungeonsInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| Dump RAM | `RATE_INFO_MONSTER(_POOL)` (14e) | 235 of the 239 items also appear in monster drop tables | observed |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | `^ZoneMainPort` | integer | dungeon | — | — | no | verified |  |
| `grade_list` | `_array` | text | grade list | — | — | no | verified | DungeonDropItems_Grade1 .. DungeonDropItems_Grade6 |
| `position` | `_index` | integer | order | — | — | no | verified | the same item may appear twice in one list (181510501 in row 1); kept |
| `item_id` | `_value` | integer | item shown | — | — | no | verified | content.item(item_id) (full item number, 14b); 239 distinct, all exist in the dump item tables |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `dungeon_displayed_drop_pkey` | `(zone_id, grade_list, position)` | 1,101 distinct |
| Foreign key | `dungeon_displayed_drop_zone_id_fkey` | -> `content.dungeon(zone_id)` | 0 violations |
| Checked reference | none (no database key) | `item_id` -> `content.item(item_id)` (14b); `[[reference]]` with `expected_violations = 0` | 0 violations against the dump item tables |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Imported unchanged as the list of which items belong to which dungeon (K51); chances are operator data in separate tables. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Grade 1..6 vs difficulty (6 grades, 4 or 5 difficulties). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (15000, 'DungeonDropItems_Grade1', 0): 389044000.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
