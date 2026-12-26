# `content.zone_spawn_group` — which spawn groups a zone definition has by default (always on, independent of events)

Mapping: [`../mapping/zone_spawn_group.toml`](../mapping/zone_spawn_group.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (no Rise counterpart; Rise has one level per zone server and spawns everything placed in it) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none; seed tool `level_spawner` (spawn_point.md section 7) |
| Rows | seed: one row per (zone_id, level_path) of 14f zone_map whose level has a `<level>/level` group: 29 rows today (34 zone_map rows, 5 levels without spawners), for every level_selection value (an instance spawns only the groups of the level it loads) |
| Bindings moved | content 0051: L_HaddarLighlands 4000 → 3000; content 0110: both Hagard levels 3000 → 4000 (K190, K219) |
| Depends on | spawn_group; 14f content.zone_map |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level export | one default group per level package |  | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| npc_positions.zone_id | spawns of a zone |  | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | — | integer | Zone definition (with level_path: foreign key to 14f zone_map) | — | — | no | guessed | server: new |
| `spawn_group_code` | — | text | Group (foreign key) | — | — | no | guessed | server: new |
| `level_path` | — | text | Level package the point stands in, as 14f `content.zone_map.level_path` (`/Game/Maps/Dorion/L_Dorion`) | — | — | no | verified | level package of the actor |
| `channel_number` | — | smallint | Restrict this default to one channel; NULL = as the group says. The loader refuses a number below 1 | — | — | yes | guessed | server: new |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `zone_id` | server: new |
| `spawn_group_code` | server: new |
| `channel_number` | server: new |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | zone_spawn_group_pkey | (zone_id, spawn_group_code) |  |
| Foreign key | zone_spawn_group_zone_id_level_path_fkey | (zone_id, level_path) → content.zone_map(zone_id, level_path) ON DELETE RESTRICT | 14f zone_map primary key; created by the cross-group migration content 0011 (ruling P64) |
| Foreign key | zone_spawn_group_spawn_group_code_level_path_fkey | (spawn_group_code, level_path) → content.spawn_group(spawn_group_code, level_path) ON DELETE RESTRICT | zone level = group level |
| Check | zone_spawn_group_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |
| Index | zone_spawn_group_spawn_group_code_idx | (spawn_group_code) | N-28 |
| Index | zone_spawn_group_spawn_group_code_level_path_fk_idx | (spawn_group_code, level_path) | covering index of the foreign key (K109; content 0015) |
| Index | zone_spawn_group_zone_id_level_path_fk_idx | (zone_id, level_path) | covering index of the foreign key (K109; content 0015) |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Join table instead of a zone column on the group | K7: the same level in several zone definitions (6000 has three levels; DeathMatch and SnowBall share 18000) may share or not share groups | K7, 14f zone_map |

## 5. Open questions

None.

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- Pairing zone 7000 with a group of L_Narungard is refused (no zone_map row (7000, L_Narungard)).
