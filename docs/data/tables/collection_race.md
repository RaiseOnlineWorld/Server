# `content.collection_race` — collection race events (asset reference, active flag)

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/collection_race.toml`.

| Field | Value |
|---|---|
| Kind | schema_only since client 17.0.0 (imported before) |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 0 in a new database; the one row of 2026-12-04 stays where it was imported |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Event/DT_CollectionRaceInfo` (one record per path, P66) | rows | verified |
| SDK struct | `RiseDataAssetList` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| SDK struct | `CollectionRaceAsset` | the rules inside the asset (not exported yet) | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `collection_race_key` | `_row` | text | row key | — | — | no | verified |  |
| `asset_path` | `AssetData` | text | CollectionRaceAsset | — | — | no | verified | CollectionRaceAsset the client sends and shows (Dorion_Kill_Basic) |
| `description` | `Description` | text | label | — | — | no | verified |  |
| `is_active_asset` | `IsActiveAsset` | boolean | asset is active | — | — | no | verified |  |
| `asset_type_group` | `AssetTypeGroup` | integer | AssetTypeGroup field | — | — | no | guessed | SDK int32; 7000 in the one row, the Dorion zone number; in the other RiseDataAssetList tables it groups assets (0/1 craft menu, 1..5 item changer) |

### 2a. Guessed columns

- `asset_type_group`: SDK int32; 7000 in the one row, the Dorion zone number; in the other RiseDataAssetList tables it groups assets (0/1 craft menu, 1..5 item changer)

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `collection_race_pkey` | `(collection_race_key)` | 1 row |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 2 | Client 17.0.0 (2026-12-17) has neither `DT_CollectionRaceInfo` nor `Dorion_Kill_Basic`; only the window `WBP_CollectionRaceMain` is left. The import would stop on the missing table, so the mapping became `schema_only`. No server code reads the table; whether it is dropped is for the user. | the client no longer has it | package list of 17.0.0 |
| 1 | The asset content (grade, duration, levels, kill targets per class, rewards) needs the asset export (approval paper, item 26). | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `asset_type_group` (7000). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
