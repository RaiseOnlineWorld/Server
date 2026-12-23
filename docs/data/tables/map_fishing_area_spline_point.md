# `content.map_fishing_area_spline_point` — outline of a fishing area (spline points, local to the area)

Mapping: [`../mapping/map_fishing_area_spline_point.toml`](../mapping/map_fishing_area_spline_point.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | FishArea_C SplineComponent.SplineCurves.Position |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = fishing_area_spline_point); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 511 -> 511 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | SplineComponent of each FishArea_C | spline points | verified |
| Enum | engine `EInterpCurveMode` | values | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 9 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 66 distinct, 0 NULL |
| `point_index` | `array position` | smallint | 0-based point index | — | — | no | verified | 0 .. 16, 17 distinct, 0 NULL |
| `input_key` | `InVal` | real | spline input key | — | — | no | verified | 0.0 .. 16.0, 17 distinct, 0 NULL |
| `position_x` | `OutVal.X` | double precision | point, local to the area root | — | — | no | verified | -11955.27 .. 16052.766, 240 distinct, 0 NULL |
| `position_y` | `OutVal.Y` | double precision | point | — | — | no | verified | -407.25836 .. 945.76904, 264 distinct, 0 NULL |
| `position_z` | `OutVal.Z` | double precision | point | — | — | no | verified | -44.309483 .. 20.14453, 251 distinct, 0 NULL |
| `arrive_tangent_x` | `ArriveTangent.X` | double precision | tangent | — | — | no | verified | -404.11255 .. 10674.767, 259 distinct, 0 NULL |
| `arrive_tangent_y` | `ArriveTangent.Y` | double precision | tangent | — | — | no | verified | -224.81577 .. 395.777, 276 distinct, 0 NULL |
| `arrive_tangent_z` | `ArriveTangent.Z` | double precision | tangent | — | — | no | verified | -11.280521 .. 0.24848938, 294 distinct, 0 NULL |
| `leave_tangent_x` | `LeaveTangent.X` | double precision | tangent | — | — | no | verified | -404.11255 .. 10674.767, 259 distinct, 0 NULL |
| `leave_tangent_y` | `LeaveTangent.Y` | double precision | tangent | — | — | no | verified | -224.81577 .. 395.777, 276 distinct, 0 NULL |
| `leave_tangent_z` | `LeaveTangent.Z` | double precision | tangent | — | — | no | verified | -11.280521 .. 0.24848938, 294 distinct, 0 NULL |
| `interpolation_mode` | `InterpMode` | smallint | 1 CurveAuto (440), 3 CurveUser (71) | — | EInterpCurveMode | no | verified | 1 .. 3, 2 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `ReparamTable` | computed by the engine from the points |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_fishing_area_spline_point_pkey` | (level_path, actor_name, point_index) | 511 rows, 511 distinct keys (validated) |
| Foreign key | `map_fishing_area_spline_point_level_path_actor_name_fkey` | (level_path, actor_name) → content.map_fishing_area `ON DELETE RESTRICT` | 0 of 511 rows violate it |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Point and tangent columns are `double precision`; `input_key` stays `real` (changed in Task 14i implementation, reported) | type: in UE5 `FInterpCurvePoint<FVector>` has `OutVal`, `ArriveTangent` and `LeaveTangent` of type FVector (three doubles) and `InVal` of type float; the same types as 14f map_region_point | SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none (EInterpCurveMode is in the catalog, `catalog/enums/engine/CoreUObject.toml`; the import checks the values) | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** FishArea10 point 1: position (938.9941, 0.006836, 0).
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
