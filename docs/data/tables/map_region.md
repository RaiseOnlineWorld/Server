# `content.map_region` — area placed in a level: named region, safe town volume, PvP/BP rule area, special area, quest area

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor` (specified in `map_start_point.md` section 7), part `region` |
| Rows | 349 region actors in 20 levels -> 349 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client levels | 35 `.umap` levels in the client paks, exported read-only with CUE4Parse; proposed snapshot file `data/levels/level-actors.jsonl` | placed actors and their components | verified |
| SDK | actor classes in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field names and types | verified |
| Enums | dump `RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`: Nation, SpecialRegionInfo, SpecialAreaInfo, EQuestAreaType, EInterpCurveMode | discrete values | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none (KO uses map files).

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | package of the level (/Game/Maps/Dorion/L_Dorion); = content.map.map_package where a world map exists | — | — | no | verified |  |
| `actor_name` | `ActorName` | text | actor name in the level (unique per level) | — | — | no | verified |  |
| `actor_class` | `ActorClass` | text | region Blueprint; decides the shape (box volume or spline outline) and which columns are used | — | — | no | verified |  |
| `location_x` | `Location.X` | double precision | level location X (UE units = cm) | — | — | no | verified |  |
| `location_y` | `Location.Y` | double precision | level location Y (UE units = cm) | — | — | no | verified |  |
| `location_z` | `Location.Z` | double precision | level location Z (UE units = cm) | — | — | no | verified |  |
| `rotation_pitch` | `Rotation.Pitch` | double precision | rotation Pitch (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `rotation_yaw` | `Rotation.Yaw` | double precision | rotation Yaw (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `rotation_roll` | `Rotation.Roll` | double precision | rotation Roll (degrees) | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_x` | `Scale3D.X` | double precision | scale X | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_y` | `Scale3D.Y` | double precision | scale Y | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `scale_z` | `Scale3D.Z` | double precision | scale Z | — | — | no | verified | NOT NULL after resolution (mapping nullable = false): a value absent in the level instance comes from the Blueprint component template / parent Blueprint / native default (docs/data/level-export.md); the prototype does not resolve, so it shows NULL |
| `box_extent_x` | `BoxExtent.X` | double precision | half size of the box volume X (box regions) | — | — | yes | verified | class-specific: NULL for the other region classes (mapping nullable = true); for its own class the value is resolved like every other (docs/data/level-export.md), and the extractor fails if it stays absent |
| `box_extent_y` | `BoxExtent.Y` | double precision | half size Y (box regions) | — | — | yes | verified | class-specific: NULL for the other region classes (mapping nullable = true); for its own class the value is resolved like every other (docs/data/level-export.md), and the extractor fails if it stays absent |
| `box_extent_z` | `BoxExtent.Z` | double precision | half size Z (box regions) | — | — | yes | verified | class-specific: NULL for the other region classes (mapping nullable = true); for its own class the value is resolved like every other (docs/data/level-export.md), and the extractor fails if it stays absent |
| `region_name` | `RegionName` | text | Region_C.RegionName (Frost Mountain ...) or AreaName of other areas | — | — | yes | verified |  |
| `is_fast_region` | `isFastRegion` | boolean | Region_C.isFastRegion | — | — | yes | guessed | meaning not traced |
| `region_info` | `RegionInfo` | smallint | RegionAreaEvent_C.RegionInfo: rule of the area (attack disabled, no BP for a nation ...) | — | SpecialRegionInfo | yes | verified | the server loads the `RegionTeleportDisbaled` rows (33 in build 2026-12-23) as teleport-closed areas (`ro_content::teleport_block`, RE A5/E5, Phase 11 BATCH17-A) |
| `area_info_flag` | `AreaInfoFlag` | smallint | BP_SpecialRegionArea_C.RegionInfo[0].AreaInfoFlag (Arena ...) | — | SpecialAreaInfo | yes | verified |  |
| `area_nation` | `AreaNation` | smallint | BP_SpecialRegionArea_C.RegionInfo[0].AreaNation | — | Nation | yes | verified |  |
| `safe_nation` | `SafeNation` | smallint | SafeTown_Base_C.SafeNation: nation that is safe inside | — | Nation | yes | verified |  |
| `is_team_safe` | `TeamSafe` | boolean | SafeTown_Base_C.TeamSafe | — | — | yes | verified |  |
| `team_id` | `TeamId` | integer | SafeTown_Base_C.TeamId (1 or 2) | — | — | yes | verified |  |
| `safe_team` | `SafeTeam` | integer | SafetyAreaRegion_C.SafeTeam | — | — | yes | verified |  |
| `is_attack_disabled` | `AttackDisabled` | boolean | SafetyAreaRegion_C.AttackDisabled | — | — | yes | verified |  |
| `is_teleport_base` | `TeleportBase` | boolean | SafetyAreaRegion_C.TeleportBase | — | — | yes | guessed | name |
| `quest_area_type` | `QuestAreaType` | smallint | QuestAreaRegion_C.QuestAreaType | — | EQuestAreaType | yes | verified |  |
| `area_in_message` | `AreaInMessage` | text | message on entering | — | — | yes | verified |  |
| `area_out_message` | `AreaOutMessage` | text | message on leaving | — | — | yes | verified |  |
| `protean_base_point_name` | `ProteanBasePoint` | text | SpecialRegionArea.ProteanBasePoint: LocationPoint actor in the same level (Protean base of the area) | — | — | yes | verified |  |
| `lunaskar_base_point_name` | `LunaskarBasePoint` | text | SpecialRegionArea.LunaskarBasePoint: LocationPoint actor in the same level | — | — | yes | verified |  |
| `protean_base_radius` | `ProteanBaseRadius` | real | SpecialRegionArea.ProteanBaseRadius (UE units) | — | — | yes | verified | class-specific: NULL for the other region classes (mapping nullable = true); for its own class the value is resolved like every other (docs/data/level-export.md), and the extractor fails if it stays absent |
| `lunaskar_base_radius` | `LunaskarBaseRadius` | real | SpecialRegionArea.LunaskarBaseRadius (UE units) | — | — | yes | verified | class-specific: NULL for the other region classes (mapping nullable = true); for its own class the value is resolved like every other (docs/data/level-export.md), and the extractor fails if it stays absent |
| `room_number` | `RoomNumber` | integer | SpecialRegionArea.RoomNumber | — | — | yes | guessed | event room the area belongs to, by name; class-specific: NULL for the other region classes (mapping nullable = true); for its own class the value is resolved like every other (docs/data/level-export.md), and the extractor fails if it stays absent |

### 2a. Guessed columns

- `is_fast_region`: meaning not traced
- `is_teleport_base`: name
- `room_number`: event room the area belongs to, by name

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `Components, SplineComponent, meshes, OnActorBeginOverlap/EndOverlap` | engine wiring and presentation; the outline points are in map_region_point |
| `BlockedSkillList, EnabledSkillList (BP_SpecialSkillArea_C)` | in content.map_region_skill_rule |
| `OverrideSkillInfoList` | not set in any level: must be present after resolution and empty, otherwise the import stops (no table maps it) |
| `BlockVolumeRef` | references to blocking volumes (collision), presentation of the safe town edge |
| `Volume` | reference to the box volume; box_extent is read from the Volume component |
| `Sphere (SafeTown_Base_C)` | sphere component of the safe town Blueprint; the safe area is the Volume box |
| `SegmentLength` | length of the mesh segments drawn along the spline (client presentation) |
| `CheckRegion` | Blueprint switch of Region_C (true in every level); the region name is mapped |
| `Billboard, Material` | client presentation |
| `bGenerateOverlapEventsDuringLevelStreaming, BlueprintCreatedComponents, UberGraphFrame, PrimaryActorTick` | engine flags, Blueprint wiring and tick settings |
| `component settings` | properties of the root, volume and spline components that no column maps |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_region_pkey` | (level_path, actor_name) | actor names are unique per level (checked) |
| Index | `map_region_level_path_idx` | (level_path) | regions of a level |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One table for all area classes | they share a transform and a shape; class-specific columns are NULL elsewhere | data / SDK |
| 2 | Base points held | SpecialRegionArea Protean/LunaskarBasePoint name LocationPoint actors (the base each nation is sent to); their names are kept, their locations come with the level export (LocationPoint actors, level-export.md) | data / SDK |
| 3 | Skill rules | BlockedSkillList / EnabledSkillList go to map_region_skill_rule (8 blocked skills in Castle Defence War) | data / SDK |
| 4 | Shape | box: location + rotation + scale + box_extent; spline: location + rotation + scale + map_region_point (outline relative to the actor). Not enough for `BP_SpecialSkillArea_C`, whose area is a spline mesh (`FishAreaSplineBox`) along the outline: its cross-section is not in these tables (gap G-P3-34) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~BoxExtent: 231 of 243 safe-town volumes and 18 of 50 regions have no size until the export resolves component templates~~ resolved: the export resolves the component templates and every box region has its BoxExtent (the extractor stops otherwise; imported since task 14f-regions) | — | level export (level-export.md) |
| 2 | Exact semantics of each SpecialRegionInfo / SpecialAreaInfo value | PvP and BP rules (Phase 3/6) | observation |

## 6. Verification

- **Parity:** source rows = DB rows (349 region actors in 20 levels -> 349 rows); `ro-import report` diff 0.
- **Sample row:** (/Game/Maps/Dorion/L_Dorion, BP_SpecialRegionArea_C_1): region_name "Dorion Arena I", area_info_flag 8 (Arena), area_nation 0 (ALL); protean_base_radius 200, lunaskar_base_radius 200, room_number 0 from the native default `Default__SpecialRegionArea` (verified from the dump, task 14E-2; the level instances store none of them).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
