# `content.map_gate` — teleport gate placed in a level (GateActor_*): position, side, trigger size

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor` (specified in `map_start_point.md` section 7), part `gate` |
| Rows | 56 gate actors in 16 levels -> 56 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client levels | 35 `.umap` levels in the client paks, exported read-only with CUE4Parse; proposed snapshot file `data/levels/level-actors.jsonl` | placed actors and their components | verified |
| SDK | actor classes in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field names and types | verified |
| Enums | dump `RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`: Nation, SpecialRegionInfo, SpecialAreaInfo, EQuestAreaType, EInterpCurveMode | discrete values | verified |
| Pak DataTable | `DT_TeleportGateInfoDB` (GateTeleportInfoDT, 25 rows; group 14g) | destination rows | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

`warps` (warp id, zone, pay, position, nation): same idea; Rise splits it into gate actor (here) + destination row (14g).

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level (/Game/Maps/Dorion/L_Dorion); = content.map.map_package where a world map exists | — | — | no | verified |  |
| `actor_name` | `ActorName` | text | actor name in the level (unique per level) | — | — | no | verified |  |
| `actor_class` | `ActorClass` | text | gate Blueprint (GateActor_Child_C ... Child5_C; differ in look and side) | — | — | no | verified |  |
| `location_x` | `Location.X` | double precision | level location X (UE units = cm) | — | — | no | verified |  |
| `location_y` | `Location.Y` | double precision | level location Y (UE units = cm) | — | — | no | verified |  |
| `location_z` | `Location.Z` | double precision | level location Z (UE units = cm) | — | — | no | verified |  |
| `rotation_pitch` | `Rotation.Pitch` | double precision | rotation Pitch (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `rotation_yaw` | `Rotation.Yaw` | double precision | rotation Yaw (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `rotation_roll` | `Rotation.Roll` | double precision | rotation Roll (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_x` | `Scale3D.X` | double precision | scale X | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_y` | `Scale3D.Y` | double precision | scale Y | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_z` | `Scale3D.Z` | double precision | scale Z | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `gate_guid` | `GateGUID` | text | GateGUID: id of the gate (11 values occur twice: the same level in old and new versions) | — | — | no | verified |  |
| `gate_location_name` | `GateLocationName` | text | name shown for the gate (Lunaskar Gate ...) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `portal_name` | `PortalName` | text | PortalName (FText) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `nation` | `Nation` | smallint | nation allowed to use the gate (7 rows set) | — | Nation | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `capsule_radius` | `Capsule.CapsuleRadius` | real | radius of the use capsule (UE units) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `capsule_half_height` | `Capsule.CapsuleHalfHeight` | real | half height of the use capsule (UE units) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `click_distance` | `ClickDistance` | real | distance at which the client lets a player use the gate (UE units = cm); 2500 on every gate | — | — | no | guessed | user decision K75; whether the server enforces it as the gate-use range is verified with captures in Phase 1/2 |

### 2a. Guessed columns

- `click_distance`: user decision K75; whether the server enforces it as the gate-use range is verified with captures in Phase 1/2

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `GateList` | embedded copies of DT_TeleportGateInfoDB rows (pak DataTable, group 14g); the destination names are kept in map_gate_destination |
| `meshes, particles, widgets, decals, textures` | client presentation: Sphere, ParticleSystem, ParticleSystem1/2, TextWidgetTriger, Widget, HelpMenuOverlap, Decal, GateMesh, PortalGateTexture, DecalMateryal, DecalSize, DecalLocation, StaticMesh, NS_ProteanGatePortal, Niagara, SkeletalMesh |
| `GateListName` | destinations of the gate: content.map_gate_destination |
| `DefaultSceneRoot, Capsule` | references to the root and the use capsule; the transform is read through RootComponent, the capsule values from the Capsule component |
| `CapsuleHeight, CapsuleRadius, CapsuleLocation` | construction-script inputs of the Capsule component; the resolved component values are mapped (capsule_radius, capsule_half_height) |
| `GateTypeWidget` | type of the gate widget shown by the client (presentation) |
| `IsShow, IsSlected` | client state of the gate widget (run-time flags, false in every level) |
| `RebuilGate` | editor switch of the construction script (false in every level) |
| `GateTimeCheck` | run-time flag of the gate Blueprint (false in every level) |
| `Tags` | actor tags (GateActorObje), engine lookup |
| `bRelevantForLevelBounds, BlueprintCreatedComponents, UberGraphFrame, PrimaryActorTick` | engine flags, Blueprint wiring and tick settings |
| `component settings` | properties of the components that no column maps (collision, navigation, attachment, rendering) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_gate_pkey` | (level_path, actor_name) | actor names are unique per level (checked) |
| Unique | `map_gate_level_path_gate_guid_key` | (level_path, gate_guid) | 56 distinct pairs |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Gate teleport chain (K63: the gate-destination table is imported) | map_gate (actor) -> map_gate_destination.destination_name (140 rows, all resolve ignoring case) -> content.teleport_gate (14g, DT_TeleportGateInfoDB, 25 rows: level range, cost, zone number LevelNumber; imported by group 14g) -> map_start_point.gate_name (arrival point; 46/46 PlayerTown GateName values resolve ignoring case and spaces). 11 of the 25 DataTable rows have no arrival point by name (ProteanKingdom, LunaskarKingdom, Haddar, Hagard, Narungard, DeathValley, ArdenValley, DarkValleyWAR, NarunDungeons, Greenmore, DorionSwamp): they lead to another zone, whose own start points apply. 4 rows are offered by no gate (ArdenValley, DarkValleyWAR, Greenmore, DorionSwamp) | data / SDK |
| 2 | Gate = level actor, destination = DataTable row | GateTeleportInfoDT (MinLevel, MaxLevel, LevelNumber, TeleportCost, PlayerTown) belongs to the pak DataTables of 14g; the gate only lists destination names | data / SDK |
| 3 | GateGUID | unique within a level; 15 GUID values occur twice, in two versions of one map (e.g. L_LunaskarKingdom / L_LunaskarKingdomNew share 5, L_DeathValleyClassic / ArdenValley/L_65LVLMap share 2). The client sends the GUID of the gate it clicked in the level it is in (c2s 0x05/0x03; the two captured requests carry gates of L_LunaskarKingdom and L_IsleOfConquest_Revize), so the server looks a gate up by (level_path, gate_guid) (2026-12-10, K122) | data / SDK; capture |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | GateGUID repeated in old/new level versions: which level is live? Answered for the Phase 2 zones (zone_map.md decision 5): the lookup key is (level, GUID) and the live level is the zone's default level | teleport (Phase 2) | answered 2026-12-10 (K122) |

## 6. Verification

- **Parity:** source rows = DB rows (56 gate actors in 16 levels -> 56 rows); `ro-import report` diff 0.
- **Sample row:** (/Game/Maps/ArdenValley/L_65LVLMap, GateActor_Child1_2): gate_location_name "Lunaskar Gate", click_distance 2500 (K75; 2500 on all 56 gates).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
