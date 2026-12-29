# `content.map_fishing_area_rod` — rods allowed in a fishing area

Mapping: [`../mapping/map_fishing_area_rod.toml`](../mapping/map_fishing_area_rod.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | MMOFishingArea.EquipItem |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = fishing_area_rod); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 2,398 -> 2,398 (build 2026-12-23, 17.0.1: 6,744, `fishing_17_0_1`, P9-471) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | EquipItem of the 148 areas | allowed rods | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 9 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 66 distinct, 0 NULL |
| `position` | `array position` | smallint | 0-based position | — | — | no | verified | 0 .. 27, 28 distinct, 0 NULL |
| `fishing_rod_asset` | `EquipItem` | text | allowed rod (FK fishing_rod) | — | — | no | verified | 29 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_fishing_area_rod_pkey` | (level_path, actor_name, position) | 2398 rows, 2398 distinct keys (validated) |
| Foreign key | `map_fishing_area_rod_level_path_actor_name_fkey` | (level_path, actor_name) → content.map_fishing_area `ON DELETE RESTRICT` | 0 of 2398 rows violate it |
| Foreign key | `map_fishing_area_rod_fishing_rod_asset_fkey` | fishing_rod_asset → content.fishing_rod(fishing_rod_asset) `ON DELETE RESTRICT` | 0 of 2398 rows violate it |
| Index | `map_fishing_area_rod_fishing_rod_asset_idx` | (fishing_rod_asset) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| — | none beyond the column table | | |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** FishArea10 position 0: Elite_RodLevel5.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
