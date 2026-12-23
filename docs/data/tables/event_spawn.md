# `content.event_spawn` — which spawn groups an event adds or suppresses, in which stages, and what is removed at the end

Mapping: [`../mapping/event_spawn.toml`](../mapping/event_spawn.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (server-side generalisation of Rise event levels and HDKO stage summons) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | 0; the seed tool adds 5 time-boss links (decision 3) and 3 hour-window links |
| Depends on | event_definition, event_stage, spawn_group |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level export | event levels carry their own spawners (CrystalFortress 15 actors, Kaleb 38, Inferno 9) |  | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| forgotten_temple_summons (stage, sid, count, pos), chaos_stone_summons | monsters per event stage | positions repeated per event | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_id` | — | integer | Event | — | — | no | guessed | server: new |
| `spawn_group_code` | — | text | Group | — | — | no | guessed | server: new |
| `action` | — | text | 'add' = the group spawns while active; 'suppress' = a group that is normally on (zone_spawn_group) is removed while active; together they replace a normal monster by a boss | — | — | no | guessed | server: new |
| `stage_from` | — | smallint | First stage in which the link is active; NULL = from the start | — | — | yes | guessed | server: new |
| `stage_to` | — | smallint | Last stage; NULL = to the end | — | — | yes | guessed | server: new |
| `despawn_on_end` | — | boolean | true = living monsters of an added group, and the helpers they summoned (AgreeHpTurns), are removed when the event ends; false = they stay until killed | — | — | no | guessed | server: new |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_id` | server: new |
| `spawn_group_code` | server: new |
| `action` | server: new |
| `stage_from` | server: new |
| `stage_to` | server: new |
| `despawn_on_end` | server: new |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | event_spawn_pkey | (event_id, spawn_group_code) |  |
| Foreign key | event_spawn_event_id_fkey | → content.event_definition ON DELETE RESTRICT |  |
| Foreign key | event_spawn_spawn_group_code_fkey | → content.spawn_group ON DELETE RESTRICT |  |
| Foreign key | event_spawn_stage_from_fkey | (event_id, stage_from) → content.event_stage ON DELETE RESTRICT | MATCH SIMPLE: NULL passes |
| Foreign key | event_spawn_stage_to_fkey | (event_id, stage_to) → content.event_stage ON DELETE RESTRICT |  |
| Check | event_spawn_action_check | action IN ('add','suppress') |  |
| Check | event_spawn_stage_check | stage_to IS NULL OR stage_from IS NULL OR stage_to >= stage_from |  |
| Check | event_spawn_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |
| Index | event_spawn_spawn_group_code_idx | (spawn_group_code) | N-28 |
| Index | event_spawn_event_id_stage_from_fk_idx | (event_id, stage_from) | covering index of the foreign key (K109; content 0015) |
| Index | event_spawn_event_id_stage_to_fk_idx | (event_id, stage_to) | covering index of the foreign key (K109; content 0015) |

Every column is NOT NULL unless the table in section 2 says otherwise. Booleans default to `false`, except `is_enabled` (`true`).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Event monsters by reference (K62) | an event adds or removes spawn groups; their entries reference NPC definitions by npc_id, so an event-only monster is defined once in 14f and its drops once in 14e | K62 |
| 2 | Groups, not single points | Rise events switch whole sets (a level, the arena, the boss room) | export |

## 5. Open questions

None.

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- A suppress and an add of two groups of one map in one event (case 8 rows) load without error.
