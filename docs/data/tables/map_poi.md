# `content.map_poi` — point of interest drawn on a world map: NPC, monster, boss, gate or fishing spot with position and id

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `worldmap_pois`: input `data/worldmap/worldmap-pois.jsonl`; one row per line in file order, fields = the 11 JSON keys unchanged except `layer`, converted from the EWorldMapPoiLayer entry name to its value. Errors: key set differs from the 11 keys; unknown layer name. Location: line |
| Rows | 1764 source rows -> 1764 rows (key `$line` = output row number) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| World map export | `data/worldmap/worldmap-pois.jsonl` (1764 rows, 11 keys) | POI rows | verified |
| SDK struct | `WorldMapPoiGroup`, `WorldMapPoiEntry` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | fields and types | verified |
| Enum | `EWorldMapPoiLayer` (Npc 0, Mob 1, Boss 2, Player 3, Quest 4, Gate 5, Fishing 6) | layer names | verified |
| Level spawners | client levels (prototype export): 1339 of 1415 Mob/Boss POIs lie within 1 cm of a spawner slot with the same monster id | what a Mob POI is | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none: fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `source_row` | `$line` | integer | row number in the source file (key decided for this table; never referenced, not stable across builds) | — | — | no | verified | server: new; _format.md section 5 |
| `map_name` | `map` | text | world map the POI belongs to (content.map.map_name) | — | — | no | verified |  |
| `map_package` | `mapPackage` | text | level package; equals content.map.map_package of map_name in 1764/1764 rows | — | — | no | verified |  |
| `layer` | `layer` | smallint | WorldMapPoiGroup.Layer (Npc 0, Mob 1, Boss 2, Gate 5, Fishing 6) | — | EWorldMapPoiLayer | no | verified | the source holds the entry name; the extractor converts it with the catalog enum (EnumProperty, uint8) |
| `label` | `label` | text | WorldMapPoiEntry.Label (FText): source string, else the culture-invariant text (K73: 325 labels, Mob 204, Npc 94, Boss 24, Fishing 3, have only a culture-invariant text; the prototype export wrote them empty); empty in 0 rows | — | — | no | verified |  |
| `x` | `x` | double precision | WorldMapPoiEntry.WorldLocation.X (FVector of doubles; UE units = cm) | — | — | no | verified | declared double (N-18); all 5292 coordinates are f32 values written as shortest decimals |
| `y` | `y` | double precision | WorldLocation.Y | — | — | no | verified |  |
| `z` | `z` | double precision | WorldLocation.Z | — | — | no | verified |  |
| `subtype` | `subtype` | text | WorldMapPoiEntry.Subtype (FName): NPC role (Quest, Potion Merchant, Bank ...) or gate side (Lunaskar, Protean); the name None = no subtype | — | — | no | verified |  |
| `identifier` | `identifier` | integer | WorldMapPoiEntry.Identifier: NPC/monster id = content.npc_template.npc_id for Npc, Mob and Boss rows; 0 for Gate and Fishing | — | — | no | verified |  |
| `source_id` | `sourceId` | text | WorldMapPoiEntry.SourceId (FName): name of the level actor or spawner slot the POI was baked from; None in 1518 rows | — | — | no | guessed | values such as Slot26, 2ndBoss, FishArea7 match level actor names; not checked row by row |
| `source_count` | `sourceCount` | integer | WorldMapPoiEntry.SourceCount: number of monsters the POI stands for (1, 4 or 5) | — | — | no | guessed | name and values; 15 Mob rows have 4 or 5 |

### 2a. Guessed columns

- `source_id`: values such as Slot26, 2ndBoss, FishArea7 match level actor names; not checked row by row
- `source_count`: name and values; 15 Mob rows have 4 or 5

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_poi_pkey` | (source_row) | decided key `$line`; no natural key: 4 rows repeat map, layer, identifier and position |
| Foreign key | `map_poi_map_name_fkey` | -> content.map(map_name) ON DELETE RESTRICT | 44 maps used, all resolve |
| Foreign key | `none on identifier` | would be -> content.npc_template(npc_id) | Gate (39) and Fishing (3) rows hold 0. All 1722 Npc/Mob/Boss rows resolve (307 Npc, 1390 Mob, 25 Boss; 103, 247 and 22 distinct ids); the group test asserts it |
| Index | `map_poi_map_name_idx` | (map_name) | POIs of one map |
| Index | `map_poi_identifier_idx` | (identifier) | where a template is placed |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | POIs reference, never copy (K62) | identifier points at npc_id; a POI carries no NPC properties | data / SDK |
| 2 | layer as enum number | Layer is an EnumProperty (uint8); the extractor `worldmap_pois` converts the entry name with the catalog enum EWorldMapPoiLayer (N-19); unknown names are an error | data / SDK |
| 3 | x, y, z double precision | WorldLocation is an FVector of doubles (declared type, N-18); all 5292 values are f32 values written as shortest decimals | data / SDK |
| 4 | How a POI refers to an NPC/monster | identifier = npc_template.npc_id (row key) for Npc/Mob/Boss; subtype = NPC role or gate side; source_id = level actor or spawner slot name; source_count = monsters behind the POI | data / SDK |
| 5 | Mob POIs are spawner slots | they coincide with BP_SpawnerSlot_C actors (1339/1415 within 1 cm, same id); 14h owns spawns and can use them; map_poi stays the world map view | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Do the 76 Mob POIs that do not sit on a spawner come from other actor types (dungeon spawners, time spawners)? | none | 14h with the level export; 14h: 310 spawner slots carry BigMapHide and therefore have no POI |
| 2 | Meaning of source_count 4/5 (15 rows) | none | level export |

## 6. Verification

- **Parity:** source rows = DB rows (1764 source rows -> 1764 rows (key `$line` = output row number)); `ro-import report` diff 0.
- **Sample row:** source_row 3: map 65LVLMap, layer Mob, label Spider, identifier 50036, (-9920.858, -27189.426, 221.61967). Culture-invariant label (K73): source_row 63: map AbondenersCaveDungeon, layer Boss, label Scarvenom, identifier 94004, (1169.7051, -6168.8154, 417.41824). With the labels filled, 6 rows sort to another line than in the prototype export (rows are ordered by map, layer, identifier, label, x, y).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
