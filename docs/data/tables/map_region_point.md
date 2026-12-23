# `content.map_region_point` — point of a spline curve of a region (position outline, rotation or scale curve)

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | verified |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor` (specified in `map_start_point.md` section 7), part `region_point` |
| Rows | 588 points: 196 per curve (Position, Rotation and Scale) of 56 region splines -> 588 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client levels | 35 `.umap` levels in the client paks, exported read-only with CUE4Parse; proposed snapshot file `data/levels/level-actors.jsonl` | placed actors and their components | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level (/Game/Maps/Dorion/L_Dorion); = content.map.map_package where a world map exists | — | — | no | verified |  |
| `actor_name` | `ActorName` | text | actor name in the level (unique per level) | — | — | no | verified |  |
| `curve` | `Curve` | text | Position, Rotation or Scale (FSplineCurves member) | — | — | no | verified |  |
| `point_index` | `PointIndex` | smallint | 0-based point number within the curve | — | — | no | verified |  |
| `input_key` | `InVal` | real | spline input key of the point | — | — | no | verified |  |
| `interpolation_mode` | `InterpMode` | smallint | interpolation mode of the point | — | EInterpCurveMode | no | verified |  |
| `value_x` | `OutVal.X` | double precision | point value X: location relative to the actor (Position, UE units), quaternion (Rotation) or scale factor (Scale) | — | — | no | verified |  |
| `value_y` | `OutVal.Y` | double precision | point value Y: location relative to the actor (Position, UE units), quaternion (Rotation) or scale factor (Scale) | — | — | no | verified |  |
| `value_z` | `OutVal.Z` | double precision | point value Z: location relative to the actor (Position, UE units), quaternion (Rotation) or scale factor (Scale) | — | — | no | verified |  |
| `value_w` | `OutVal.W` | double precision | quaternion W (Rotation points only) | — | — | yes | verified |  |
| `arrive_tangent_x` | `ArriveTangent.X` | double precision | arrive tangent X of the curve at the point | — | — | no | verified |  |
| `arrive_tangent_y` | `ArriveTangent.Y` | double precision | arrive tangent Y of the curve at the point | — | — | no | verified |  |
| `arrive_tangent_z` | `ArriveTangent.Z` | double precision | arrive tangent Z of the curve at the point | — | — | no | verified |  |
| `leave_tangent_x` | `LeaveTangent.X` | double precision | leave tangent X of the curve at the point | — | — | no | verified |  |
| `leave_tangent_y` | `LeaveTangent.Y` | double precision | leave tangent Y of the curve at the point | — | — | no | verified |  |
| `leave_tangent_z` | `LeaveTangent.Z` | double precision | leave tangent Z of the curve at the point | — | — | no | verified |  |
| `arrive_tangent_w` | `ArriveTangent.W` | double precision | arrive tangent W (Rotation points only) | — | — | yes | verified |  |
| `leave_tangent_w` | `LeaveTangent.W` | double precision | leave tangent W (Rotation points only) | — | — | yes | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `ReparamTable` | reparameterisation table computed by the engine from the position points (recomputable cache) |
| `quaternion helper fields IsNormalized, Size, SizeSquared` | derived by the exporter from X, Y, Z, W |
| `region actor values` | the other properties of the region actor and its components: content.map_region (part region) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_region_point_pkey` | (level_path, actor_name, curve, point_index) | 588 distinct |
| Foreign key | `map_region_point_level_path_actor_name_fkey` | -> content.map_region(level_path, actor_name) ON DELETE RESTRICT | all resolve |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | All three curves kept (K33) | Position outline, Rotation and Scale curves with tangents: 45 of 56 splines have non-default scale points (e.g. a QuestAreaRegion in L_65LVLMap, scale Y 528.8, Z 174.5) and 6 have non-identity rotation points (RegionAreaEvent splines in L_8v8Arena, Z 0.2076); the area may be tested against the curve, so nothing is dropped | data / SDK |
| 2 | A curve the spline does not store is the engine default curve | 36 of the 56 splines store no Rotation curve (33, all with two position points; 4 of them store no Scale curve either) or no SplineCurves at all (3: two QuestAreaRegion_C and the BP_SpecialSkillArea_C of L_CastleDefenceWar). UE serializes only values that differ from the archetype, and the archetype of every region spline is the USplineComponent constructor default: two points per curve (position (0,0,0) at key 0 and (100,0,0) at key 1, identity quaternions, scale (1,1,1), CIM_CurveAuto). These native defaults were read from the in-zone dump and are `verified` (task 14E-2, `tools/ro-uexport/native-defaults.json`); the export resolves them, so those splines have two-point curves. Every spline has three curves of equal length (group test). The earlier count of 496 counted only the stored curves; 588 is the resolved count, not a design change | data / dump (14E-2) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is the area test polygon or curve in Rise? | area tests | client code |

## 6. Verification

- **Parity:** source rows = DB rows (588 points: 196 per curve -> 588); `ro-import report` diff 0.
- **Curve lengths:** every one of the 56 splines has its Position, Rotation and Scale curves with the same number of points (38 splines of 2 points, 2 of 4, 2 of 5, 8 of 6, 2 of 7, 4 of 10).
- **Sample row:** (/Game/Maps/8v8/L_8v8Arena, RegionAreaEvent2, Position, 0): value (-4021.0, -176.60664, 0.0).
- **Default curve:** (/Game/Maps/CastleDefenceWar/L_CastleDefenceWar, BP_SpecialSkillArea_C_1, Rotation): points 0 and 1 at input keys 0 and 1, identity quaternion (0, 0, 0, 1).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
