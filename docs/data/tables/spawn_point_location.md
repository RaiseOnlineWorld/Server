# `content.spawn_point_location` — candidate positions of a boss, portal or monument spawner; one is picked at random at every spawn

Mapping: [`../mapping/spawn_point_location.toml`](../mapping/spawn_point_location.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (level export; not overridden by the server database; random pick verified in boss_NPC_Base_Child (RandomIntegerInRange over BossPointLocationArray, then a random navigable point inside the radius)) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none; seed tool `level_spawner` (spawn_point.md section 7) |
| Rows | seed: 2368 locations for 97 spawners (64 boss, 12 hour-window, 12 monument, 9 portal spawners); they are the `pointList` entries of these spawners and refer to the 388 `bossPoint_C` actors of the export (a point may be named by several spawners). 1444 of the 2368 refer to one of the 183 points without an own `Radius` (class default 0) |
| Depends on | spawn_point |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level export | pointList of bossSpawner_C, bossTimeSpawner_C, PortalTimeSpawner_C, monomentSpawner_C → 388 bossPoint_C actors | positions and radius | verified |
| SDK struct | BossPointLocation {float Radius; Vector Location} in RiseOnline-Win64-Shipping_SDK-Ingame.h | shape | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| monster_boss_random_spawns (stage, posx, posz, range, reloadtime) | several random positions per boss | HDKO has a reload time per position; Rise one time per boss | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | — | text | Level package the point stands in, as 14f `content.zone_map.level_path` (`/Game/Maps/Dorion/L_Dorion`) | — | — | no | verified | level package of the actor |
| `slot_object_name` | — | text | Spawn point | — | — | no | verified |  |
| `location_number` | — | smallint | Position in pointList, 0-based | — | — | no | verified | server: new; list position |
| `position_x` | — | real | X, cm | — | — | no | verified | bossPoint root location; 2368/2368 f32-exact |
| `position_y` | — | real | Y, cm | — | — | no | verified |  |
| `position_z` | — | real | Z, cm | — | — | no | verified |  |
| `radius` | `Radius` | double precision | Random radius around the location, cm; 0 = exactly there | — | — | no | verified | bossPoint_C Radius (DoubleProperty), class default 0 for the 1444 locations whose point has no own `Radius` (183 of the 388 points) |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | spawn_point_location_pkey | (level_path, slot_object_name, location_number) |  |
| Foreign key | spawn_point_location_level_path_fkey | (level_path, slot_object_name) → content.spawn_point ON DELETE RESTRICT |  |
| Check | spawn_point_location_radius_check | radius >= 0 |  |
| Check | spawn_point_location_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table, not a jsonb list | up to 69 locations per boss, each with a radius; checked against the map bounds by the validation command | export |

## 5. Open questions

None.

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- `/Game/Maps/Narungard/L_Narungard`/`BossBloodspiller_0` (Santa Claus) has 3 locations, the first at (20, 101810, 20).
