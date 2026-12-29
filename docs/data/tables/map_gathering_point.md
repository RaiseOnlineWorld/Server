# `content.map_gathering_point` — random spawn points of gatherable objects

Mapping: [`../mapping/map_gathering_point.toml`](../mapping/map_gathering_point.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | ObjetRandomPoint_C (level actor) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = gathering_point); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 4,593 -> 4,593 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | 4,593 `ObjetRandomPoint_C` in 13 levels | position, ObjeType, ObjeSpawnType, MaxObjeSpawn | verified |
| Blueprint | `/Game/MMO/MMOObje/ObjetRandomPoint` (properties defined in the Blueprint; class default sets none) | defaults 0 | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 13 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 2753 distinct, 0 NULL |
| `location_x` | `Location.X` | double precision | world position (UE units) | — | — | no | verified | -233890.67 .. 222713.06, 3277 distinct, 0 NULL |
| `location_y` | `Location.Y` | double precision | world position | — | — | no | verified | -120058.9 .. 174852.86, 3283 distinct, 0 NULL |
| `location_z` | `Location.Z` | double precision | world position | — | — | no | verified | -16410.256 .. 5000.379, 2868 distinct, 0 NULL |
| `object_type` | `ObjeType` | smallint | Mine, Tree, Farm, Archaeology; absent = 0 Mine (Blueprint default; the 1,314 absent rows are exactly the Mining and Quarrying points) | — | MMOObjeType | no | verified | 0 .. 3, 4 distinct, 0 NULL |
| `spawn_type` | `ObjeSpawnType` | smallint | spawn group, e.g. Herbalism10; absent = 0 Woodcutting (the 793 absent rows are exactly the Tree points) | — | MMOObjeSpawnType | no | verified | 0 .. 56, 15 distinct, 0 NULL |
| `maximum_object_spawn` | `MaxObjeSpawn` | integer | objects at the point at most (1..20) | — | — | no | verified | 1 .. 20, 10 distinct, 0 NULL |
| `package_path` | `Package` | text | the package the point is stored in: level_path itself, or one of its World Partition cells `<level_path>/_Generated_/<cell>` (level export v7, K297); an export before v7 names no package and is in the level | — | — | no | verified | build 2026-12-23: 3 names occur in two cells of L_LunaskarKingdomNew (P9-460) |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `ObjeList` | empty in all 4,593 |
| `Sphere, Billboard` | editor helpers (sphere radius never set) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_gathering_point_pkey` | (level_path, actor_name, package_path) | 4593 rows, 4593 distinct keys (validated); build 2026-12-23 repeats three actor names in two World Partition cells of L_LunaskarKingdomNew at different positions, so the package is part of the key (P9-460, migration 0903) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 2 | The key holds the package (`package_path`) | build 2026-12-23: `ObjetRandomPoint65_0`, `ObjetRandomPoint150_0` and `ObjetRandomPoint322_0` of L_LunaskarKingdomNew each occur in two cells, 500 to 3,000 units apart: different points, not copies | data (P9-460) |
| 1 | Absent enum = 0 | Blueprint default; the absent rows match the other column exactly (Tree points have no spawn type = Woodcutting 0; Mining/Quarrying points have no object type = Mine 0) | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which object spawns at which spawn type (ObjeList is empty everywhere) | spawn logic of Phase 4 | **answered 2026-12-22** (`docs/phase-5/re-gathering.md` section 3): every node whose `GameObjectSpawnType` equals the point's (confirmed by captures) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** ObjetRandomPoint2 of L_ClanDungeon: object_type 2 (Farm), spawn_type 10 (Herbalism1), maximum_object_spawn 1.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
