# `content.map` — one world map definition (the in-game M map): bounds, tiles, the level it draws

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `worldmap_maps`: input `data/worldmap/worldmap-maps.json` (one JSON object keyed by MapId). Output one row per key in sorted key order: `MapId` (the object key), `asset`, `displayName`, `mapPackage`, `northRotation`, `tilePixelSize`, `tileWorldSize`, `tilesX`, `tilesY`, `worldBoundsMin.X/Y/Z`, `worldBoundsMax.X/Y/Z`. Dropped: `poiCounts` (counts of map_poi rows). Errors: unknown key in a map object; missing bounds; non-object document. Location = `$.<MapId>` |
| Rows | 49 maps -> 49 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| World map export | `data/worldmap/worldmap-maps.json` (49 maps) | map rows | verified |
| SDK struct | `WorldMapDefinition : PrimaryDataAsset` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | fields and types (bounds are FVector = doubles) | verified |
| Live verification | `data/worldmap/live-verification.json` (49/49 maps) | equality with the client | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none: fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `map_name` | `MapId` | text | WorldMapDefinition.MapId (FName): the map key used by map_poi; NarunTower_Kat1..20 are 20 maps of one level | — | — | no | verified |  |
| `asset_path` | `asset` | text | pak path of the DA_WorldMap_<MapId> asset | — | — | no | verified |  |
| `display_name` | `displayName` | text | WorldMapDefinition.DisplayName (FText): the culture-invariant text in all 49 rows (K73; the prototype export wrote them empty), e.g. 65LVLMap "Arden Valley"; empty in 0 rows | — | — | no | verified |  |
| `map_package` | `mapPackage` | text | WorldMapDefinition.MapPackageName: package path of the level the map is drawn for (30 distinct over 49 maps) | — | — | no | verified |  |
| `north_rotation` | `northRotation` | integer | WorldMapDefinition.NorthRotation (int32); 270 in most rows | unresolved | — | no | verified | degrees by name, not proven |
| `tile_pixel_size` | `tilePixelSize` | integer | WorldMapDefinition.TilePixelSize (int32); null in all 49 rows of the export | — | — | yes | verified |  |
| `tile_world_size` | `tileWorldSize` | double precision | WorldMapDefinition.TileWorldSize (double); null in all 49 rows of the export | — | — | yes | verified |  |
| `tiles_x` | `tilesX` | integer | tile count in X of one entry of WorldMapDefinition.Levels | — | — | no | guessed | Levels is an array of WorldMapTileLevel; the export flattens it to one pair and does not say which level |
| `tiles_y` | `tilesY` | integer | tile count in Y, same entry as tiles_x | — | — | no | guessed | as tiles_x |
| `world_bounds_minimum_x` | `worldBoundsMin.X` | double precision | WorldBoundsMin X (UE units = cm) | — | — | no | verified |  |
| `world_bounds_minimum_y` | `worldBoundsMin.Y` | double precision | WorldBoundsMin Y (UE units = cm) | — | — | no | verified |  |
| `world_bounds_minimum_z` | `worldBoundsMin.Z` | double precision | WorldBoundsMin Z (UE units = cm) | — | — | no | verified |  |
| `world_bounds_maximum_x` | `worldBoundsMax.X` | double precision | WorldBoundsMax X (UE units = cm) | — | — | no | verified |  |
| `world_bounds_maximum_y` | `worldBoundsMax.Y` | double precision | WorldBoundsMax Y (UE units = cm) | — | — | no | verified |  |
| `world_bounds_maximum_z` | `worldBoundsMax.Z` | double precision | WorldBoundsMax Z (UE units = cm) | — | — | no | verified |  |

### 2a. Guessed columns

- `tiles_x`: Levels is an array of WorldMapTileLevel; the export flattens it to one pair and does not say which level
- `tiles_y`: as tiles_x

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `poiCounts` | count of POIs per layer: derived from map_poi (the same export); recomputable, not Rise data of its own |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_pkey` | (map_name) | 49 distinct MapIds |
| Index | `map_map_package_idx` | (map_package) | zone_definition and the level tables look maps up by level; 30 packages over 49 maps (NarunTower_Kat1..20 share one level) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Key is the MapId, not the level package | one level can have several world maps (Narun Tower floors); map_poi refers to the MapId | data / SDK |
| 2 | Bounds are double precision | SDK FVector holds doubles (declared type decides, N-18); the 294 bound values happen to be f32 values written as shortest decimals | data / SDK |
| 3 | tilePixelSize / tileWorldSize kept although null | they exist in the struct; null in this export (N-17: NULL only where the source has null) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which `Levels[]` entry do `tilesX`/`tilesY` describe? | nothing in Phase 1 | re-export Levels in full (prototype tool cue4parse-worldmap) |
| 2 | Unit of NorthRotation | minimap rotation (client only) | client code |

## 6. Verification

- **Parity:** source rows = DB rows (49 maps -> 49 rows); `ro-import report` diff 0.
- **Sample row:** map_name = "Dorion": display_name "Dorion", map_package /Game/Maps/Dorion/L_Dorion, 4 gates, 323 mobs, 47 NPCs in map_poi.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
