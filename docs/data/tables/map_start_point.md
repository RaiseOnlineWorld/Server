# `content.map_start_point` — player start / respawn / gate arrival point placed in a level (PlayerTown_C : MMOPlayerStart)

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor` (specified in `map_start_point.md` section 7), part `start_point` |
| Rows | 188 PlayerTown_C actors in 34 levels -> 188 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client levels | 35 `.umap` levels in the client paks, exported read-only with CUE4Parse; proposed snapshot file `data/levels/level-actors.jsonl` | placed actors and their components | verified |
| SDK | actor classes in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field names and types | verified |
| Enums | dump `RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`: Nation, SpecialRegionInfo, SpecialAreaInfo, EQuestAreaType, EInterpCurveMode | discrete values | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

`zone_start_positions`, `zone_start_position_randoms`: the idea of per-nation start points and a random radius exists there too; nothing taken.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level (/Game/Maps/Dorion/L_Dorion); = content.map.map_package where a world map exists | — | — | no | verified |  |
| `actor_name` | `ActorName` | text | actor name in the level (unique per level) | — | — | no | verified |  |
| `location_x` | `Location.X` | double precision | level location X (UE units = cm) | — | — | no | verified |  |
| `location_y` | `Location.Y` | double precision | level location Y (UE units = cm) | — | — | no | verified |  |
| `location_z` | `Location.Z` | double precision | level location Z (UE units = cm) | — | — | no | verified |  |
| `rotation_pitch` | `Rotation.Pitch` | double precision | rotation Pitch (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `rotation_yaw` | `Rotation.Yaw` | double precision | rotation Yaw (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `rotation_roll` | `Rotation.Roll` | double precision | rotation Roll (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_x` | `Scale3D.X` | double precision | scale X | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_y` | `Scale3D.Y` | double precision | scale Y | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_z` | `Scale3D.Z` | double precision | scale Z | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `town_nation` | `TownNation` | smallint | MMOPlayerStart.TownNation: nation whose players use the point | — | Nation | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `random_radius` | `RandomRadius` | real | MMOPlayerStart.RandomRadius: players are placed randomly within this radius (UE units) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `player_level_cap` | `PlayerLevelCap` | integer | MMOPlayerStart.PlayerLevelCap (25 or 85 where set) | — | — | no | guessed | name; NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `is_zone_owner_area` | `IsZoneOwnerArea` | boolean | MMOPlayerStart.IsZoneOwnerArea (true in 2 rows) | — | — | no | guessed | name; NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `nation` | `Nation` | smallint | PlayerTown_C.Nation | — | Nation | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `minimum_level` | `LvlMin` | integer | PlayerTown_C.LvlMin: lowest level allowed | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `maximum_level` | `LvlMax` | integer | PlayerTown_C.LvlMax: highest level allowed | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `level_number` | `LevelNumber` | integer | PlayerTown_C.LevelNumber: zone number the point belongs to (1000 ... 19000; also 21 and 22000) | — | — | no | guessed | values equal zone numbers (zone-ids.md) except 21 and 22000; GateTeleportInfoDT.LevelNumber has the same name; NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `gate_name` | `GateName` | text | PlayerTown_C.GateName: gate destination name (Siena Village, OrcCamp ...) that arrives here | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `sphere_radius` | `Sphere.SphereRadius` | real | radius of the Sphere component (UE units) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |

### 2a. Guessed columns

- `player_level_cap`: name; read since K343 as the lowest level that lands on the point (guessed): below the castle town's 25 a player of L_Dorion lands at its nation's camp (`ZoneTable::town_points_at`)
- `is_zone_owner_area`: name
- `level_number`: values equal zone numbers (zone-ids.md) except 21 and 22000; GateTeleportInfoDT.LevelNumber has the same name

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `GoodSprite, BadSprite, CapsuleComponent, SpawnCollisionHandlingMethod, Role` | editor sprites and engine spawn flags |
| `FiveClanCrystal` | reference to a level actor (five clan crystal), resolved at run time |
| `ClanID` | MMOPlayerStart.ClanID: 0 (native default) on every start point; dropped only when 0, otherwise the import stops (no column in this design) |
| `BlueprintCreatedComponents, UberGraphFrame, PrimaryActorTick` | Blueprint wiring and engine tick settings |
| `component settings` | properties of the capsule and sphere components that no column maps (collision, navigation, attachment) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_start_point_pkey` | (level_path, actor_name) | actor names are unique per level (checked) |
| Index | `map_start_point_level_path_idx` | (level_path) | start points of a level |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Gate teleport chain (K63: the gate-destination table is imported) | map_gate (actor) -> map_gate_destination.destination_name (140 rows, all resolve ignoring case) -> content.teleport_gate (14g, DT_TeleportGateInfoDB, 25 rows: level range, cost, zone number LevelNumber; imported by group 14g) -> map_start_point.gate_name (arrival point; 46/46 PlayerTown GateName values resolve ignoring case and spaces). 11 of the 25 DataTable rows have no arrival point by name (ProteanKingdom, LunaskarKingdom, Haddar, Hagard, Narungard, DeathValley, ArdenValley, DarkValleyWAR, NarunDungeons, Greenmore, DorionSwamp): they lead to another zone, whose own start points apply. 4 rows are offered by no gate (ArdenValley, DarkValleyWAR, Greenmore, DorionSwamp) | data / SDK |
| 2 | Start, respawn and gate arrival are one table | Rise uses one actor class (MMOPlayerStart / PlayerTown_C) for all three: towns per nation, gate arrival by GateName, team points in event maps | data / SDK |
| 3 | Absent properties resolved by the export | the level stores only changed properties; the values come from the Blueprint component templates (*_GEN_VARIABLE), parent Blueprints and native defaults (level-export.md). Until then two gaps remain: TownNation (MMOPlayerStart) is absent in 45 of 188 rows, all of which set Nation; Nation (PlayerTown_C) is absent in 88 of 188 rows, which take Default__PlayerTown_C (KARUS) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | LevelNumber: the zone number the town belongs to, the same field as GateTeleportInfoDT.LevelNumber (HaddarLighlands 3000, HagardCastle 4000 as in the gate table). What do 21 and 22000 (6 rows each) mean? | teleport destinations | level export + observation |
| 2 | Which start point the server picks on death / login (nation, level range, random radius) | respawn (Phase 2/3) | observation |

## 6. Verification

- **Parity:** source rows = DB rows (188 PlayerTown_C actors in 34 levels -> 188 rows); `ro-import report` diff 0.
- **Sample row:** (/Game/Maps/8v8/L_8v8Arena, PlayerTown_TeamA): location (2265.3967, 7834.399, 321.86554), town_nation 1.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.

## 7. Extractor `level_actor`

Input: `data/levels/level-actors.jsonl` (proposed snapshot file, approval D2), produced by the export specified in `docs/data/level-export.md` (shared with group 14h). Parameter `part`: `start_point` (PlayerTown_C), `gate` (GateActor_*), `gate_destination` (GateActor_*.GateListName elements), `region` (Region_C, RegionAreaEvent_C, SafeTown_Base_C, SafetyAreaRegion_C, BP_SpecialRegionArea_C, BP_SpecialSkillArea_C, QuestAreaRegion_C, BP_AntiAllianceArea_C), `region_point` (SplineCurves Position, Rotation and Scale points with tangents), `region_skill_rule` (BlockedSkillList / EnabledSkillList elements).

Rules: `LevelPath` = `/Game/` + package path without extension. Transform = RelativeLocation / RelativeRotation / RelativeScale3D of the RootComponent (object reference; the suffix is the 0-based export index; an inherited root is the single unattached component with a location). Box regions use the Volume component. Every property is taken after the resolution order of level-export.md (instance -> component template, child to parent Blueprint -> native default); mapped columns are NOT NULL after resolution unless the table document says nullable for another reason (class-specific columns). Enum entry names are converted with the catalog enum; FText gives CultureInvariantString or SourceString; references give the actor name (base points).

Dropped list: meshes, particles, widgets, decals, textures, billboards, overlap delegates, `GateList` (embedded copies of DT_TeleportGateInfoDB rows, 14g), BlockVolumeRef, FiveClanCrystal.

Errors: a property of a mapped class neither mapped nor dropped; no or two roots; RegionInfo list longer than 1; unknown enum entry; a value still absent after resolution in a NOT NULL column. Location: `<level>:<actor>[.<path>]`.

Prototype (`tmp/x14f.py`, without the resolution step): 188 start points, 56 gates, 140 destinations, 349 regions, 496 curve points, 8 skill rules. Unusable until the export resolves templates: 231/243 safe-town volumes and 18/50 Region_C volumes without size; start points: TownNation absent in 45/188 (those rows set Nation), Nation absent in 88/188 (Default__PlayerTown_C gives KARUS); gate nation absent in 49/56; rotation/scale absent where the template sets them.

Null rule for the migration author: the mapping is the authority. A column with `nullable = false` is NOT NULL in the migration, including every column whose note starts with "NOT NULL after resolution" (the extractor resolves it or fails). A column with `nullable = true` is nullable; in the level tables these are only class-specific columns (note "class-specific") and fields a class does not have.
