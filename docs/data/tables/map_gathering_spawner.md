# `content.map_gathering_spawner` — spawners of the pearl objects in the Clan Dungeon

Mapping: [`../mapping/map_gathering_spawner.toml`](../mapping/map_gathering_spawner.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | ObjectSpawner_C (level actor) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = gathering_spawner); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 8 -> 8 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | 8 `ObjectSpawner_C` in L_ClanDungeon | pearl spawners | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 1 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 8 distinct, 0 NULL |
| `location_x` | `Location.X` | double precision | world position (UE units) | — | — | no | verified | -71070.336 .. -32636.46, 8 distinct, 0 NULL |
| `location_y` | `Location.Y` | double precision | world position | — | — | no | verified | 29615.69 .. 63033.438, 8 distinct, 0 NULL |
| `location_z` | `Location.Z` | double precision | world position | — | — | no | verified | -19409.305 .. -18532.441, 3 distinct, 0 NULL |
| `object_class` | `ObjectType` | text | Blueprint class spawned, e.g. /Game/MMO/MMOObje/GameObject/incirednormal.incirednormal_C (pearls; ids 8000-8007 by name, guessed) | — | — | no | verified | 8 distinct, 0 NULL |
| `spawn_count` | `SpawnCount` | integer | objects spawned (2 or 4) | — | — | no | verified | 2 .. 4, 2 distinct, 0 NULL |
| `spawn_add_z` | `SpawnAddZ` | real | height added to the spawn position | — | — | no | verified | 250.0 .. 250.0, 1 distinct, 0 NULL |
| `is_force_spawn` | `ForceSpawn` | boolean | true in the 4 normal-pearl spawners, absent (false, Blueprint default) in the 4 fake ones | — | — | no | verified | true 4, false 4 |
| `object_zone_id` | `ObjectZoneID` | integer | zone number 15500 (14f: Dragon's Lair, provisional -5) | — | — | no | verified | 15500 .. 15500, 1 distinct, 0 NULL |
| `spawn_radius` | `SphereRadius` | real | radius of the spawn sphere (5000) | — | — | no | verified | 5000.0 .. 5000.0, 1 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_gathering_spawner_pkey` | (level_path, actor_name) | 8 rows, 8 distinct keys (validated) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table, not in map_gathering_point | different properties (class spawned, count, zone) | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Map the 8 pearl classes to gathering_object 8000-8007 (by name: BluePearlNormal ...) | status of object_class | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** ObjectSpawner2_5: object_class .../GameObject/İnciBluenormal..., spawn_count 2, object_zone_id 15500.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
