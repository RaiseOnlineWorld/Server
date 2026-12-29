# `content.map_fishing_area` — fishing areas placed in the world

Mapping: [`../mapping/map_fishing_area.toml`](../mapping/map_fishing_area.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | FishArea_C (MMOFishingArea, level actor) |
| Table status | guessed |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = fishing_area); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 148 -> 148 (build 2026-12-04, `group_14i`); 197 -> 197 in 12 levels (build 2026-12-23, 17.0.1, `fishing_17_0_1`, P9-471) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | 148 `FishArea_C` in 9 levels | transform, UseItem, FishPoint, drop and rod arrays | verified |
| Blueprint default | `Default__FishArea_C`: CraftLevelInfo FishCrafting, EquipItem 4 rods, FishRegion text | defaults | verified |
| SDK struct | `MMOFishingArea : Actor` | member names | verified |
| Memory dump | `RiseOnline_InZone_20261203_173509.dmp`: native class default object `Default__<class>` read with `tools/ro-ramtables` (throwaway reader, profession-sources.md section 3a) | values of members the assets do not store | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 9 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 66 distinct, 0 NULL |
| `location_x` | `Location.X` | double precision | world position (UE units) | — | — | no | verified | -162263.05 .. 193260.52, 111 distinct, 0 NULL |
| `location_y` | `Location.Y` | double precision | world position | — | — | no | verified | -73154.11 .. 167428.55, 111 distinct, 0 NULL |
| `location_z` | `Location.Z` | double precision | world position | — | — | no | verified | -16644.0 .. 2594.291, 54 distinct, 0 NULL |
| `rotation_pitch` | `Rotation.Pitch` | double precision | degrees | — | — | no | verified | 0.0 .. 0.0, 1 distinct, 0 NULL |
| `rotation_yaw` | `Rotation.Yaw` | double precision | degrees | — | — | no | verified | -148.12921 .. 266.4753, 72 distinct, 0 NULL |
| `rotation_roll` | `Rotation.Roll` | double precision | degrees | — | — | no | verified | 0.0 .. 180.0, 2 distinct, 0 NULL |
| `scale_x` | `Scale.X` | double precision | root scale (engine default 1) | — | — | no | verified | 0.18228097 .. 10.0, 18 distinct, 0 NULL |
| `scale_y` | `Scale.Y` | double precision | root scale | — | — | no | verified | 1.125 .. 21.877241, 31 distinct, 0 NULL |
| `scale_z` | `Scale.Z` | double precision | root scale | — | — | no | verified | 3.15625 .. 20.71875, 16 distinct, 0 NULL |
| `segment_length` | `SegmentLength` | real | length of one spline mesh segment (200 .. 1500) | — | — | no | verified | 200.0 .. 1500.0, 7 distinct, 0 NULL |
| `use_item_id` | `UseItem` | integer | bait needed to fish here: 650007010 Worm (81 areas), 650004160 Shrimp (55), 650004050 Horse Mackerel (12) | — | — | no | guessed | 650004050 .. 650007010, 3 distinct, 0 NULL |
| `fish_point_actor_name` | `FishPoint` | text | FishPoint_C actor of the same level the area points to (133 of 148) | — | — | yes | verified | 42 distinct, 15 NULL |
| `maximum_player_count` | `MaxPlayerPosses` | smallint | players fishing in the area at once (Rise byte); absent in all 148 = native default 100 (memory dump) | — | — | no | verified | 100 .. 100, 1 distinct, 0 NULL |
| `area_type` | `AreaTypeIdentity` | integer | FISH_AREA.TypeIdentity of the official layout (K264), since build 2026-12-17: 1 in the nine areas of Dorion, -1 (native default, memory dump of 2026-12-23) in the other 188; NULL for a build without the field. What type 1 changes is not known | — | — | yes | verified | 2026-12-04: all NULL |
| `area_status` | — | integer | FISH_AREA.Status of the official layout (K264): by its name and by QUEST_MANAGER.Status an on/off flag | — | — | yes | guessed | no value in the client: NULL (`null_reason`) |
| `server_id` | — | text | FISH_AREA.ServerId of the official layout (K264); the other tables of that layout hold "0" | — | — | yes | guessed | no value in the client: NULL (`null_reason`) |

### 2a. Guessed columns

- `use_item_id`: strong: ITEMBASE 650007000/650007010 Worm reads "A little creature with soft body. Needed to catch fish."; the other two are small catches used as bait; error RequiredUseItemNotFound; whether one is consumed per cast is not observed

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `Level1Shuffle .. Level4Shuffle` | absent in all 148 = native default 1 (an int 0 .. 10: how many times a tier's own fish are repeated in the draw; `docs/phase-4/re-professions-server.md`), so nothing to store |
| `Level1_Fish .. Level4_Fish` | runtime lists: the actor's `BeginPlay` empties and refills them from LevelNDrop, so the 14 stored ones have no effect |
| `CraftLevelInfo` | never set; Blueprint default FishCrafting |
| `FishRegion, mesh, Material, ShowMesh, HideMesh, Scale (Vector2D)` | client display |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_fishing_area_pkey` | (level_path, actor_name) | 148 rows, 148 distinct keys (validated) |
| Foreign key | `map_fishing_area_use_item_id_fkey` | use_item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 148 rows violate it |
| Index | `map_fishing_area_use_item_id_idx` | (use_item_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Area shape as root transform + spline points (map_fishing_area_spline_point) | the server needs it to check that a player stands in the area | design |
| 2 | The area is the mesh `FishAreaSplineBox` (a box of half extent 50) swept along the spline and placed by the root transform (`ro_content::swept_area::SweptArea`); a player takes a slot when its middle is inside or at most 50 cm out (`BODY_MARGIN_CM`, guessed: the body overlaps first). No migration: every placed area comes from the level export through this import (`docs/phase-9/p9-area-placements.csv` is the same data) | P9-087, G-P4-110 | `docs/phase-9/re-p9-078-087-fish-area-bounds.md`, `docs/phase-9/re-p9-078-087-008-area-placements.md` |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Meaning of Level1_Fish .. Level4_Fish~~ resolved 2026-12-22 (`0x1456734D0`) | runtime lists | - |
| 2 | ~~What LevelNShuffle does~~ resolved 2026-12-22: a repeat count, 1 everywhere | no column | - |
| 3 | What FishPoint_C is for (119 actors) | not imported | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** FishArea10 of L_65LVLMap: location (-32517.154, -8058.792, -92.0), yaw 101.36932, use_item_id 650004160.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).

## K264: the official fishing tables (client build 2026-12-17)

The official server keeps fishing in five tables (`FISH_AREA`, `FISH_DROP_POOL`, `FISH_INFO`, `FISH_EQUIP`, `FISH_EQUIP_POOL`). The client knows only their structs: it has no rows of them and no loader (`docs/data/live-ram-tables.md`, build 2026-12-17). Their content is the client's level and asset data that our tables already hold. The user chose (K264) to keep our tables and add what the official layout has beside them: `area_type`, `area_status`, `server_id` here (migration content 0172) and the catch tiers 5 and 6 in `map_fishing_area_fish`. `Level5Shuffle` and `Level6Shuffle` are checked like the first four (native default 1). The server serves four tiers: a row of tier 5 or 6 is refused by the loader until the client's rule for choosing them is read from the 17.0.0 program (both builds have none).

