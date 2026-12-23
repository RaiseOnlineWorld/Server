# `content.dungeon_feature` — bonus texts per difficulty (XP and gold bonus shown in the dungeon window)

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/dungeon_feature.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 48 elements -> 48 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Dungeon/DT_DungeonInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `DungeonsInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | `^ZoneMainPort` | integer | dungeon | — | — | no | verified |  |
| `feature_list` | `_array` | text | difficulty list the text belongs to | — | — | no | verified | EasyDungeonFeatures, HardDungeonFeatures, HellDungeonFeatures or DeathDungeonFeatures |
| `position` | `_index` | integer | order | — | — | no | verified |  |
| `feature_text` | `_value` | text | bonus text | — | — | no | verified | window text such as '120% XP Bonus'; the only Rise statement of the bonus per difficulty |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `dungeon_feature_pkey` | `(zone_id, feature_list, position)` | 48 distinct |
| Foreign key | `dungeon_feature_zone_id_fkey` | -> `content.dungeon(zone_id)` | 0 violations |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Text kept verbatim (`120% XP Bonus`); it is the only Rise statement of the difficulty bonus, used as the source for the XP rule in Phase 7. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Whether the server applies exactly these bonuses (observation). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key (15000, 'HardDungeonFeatures', 0).
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
