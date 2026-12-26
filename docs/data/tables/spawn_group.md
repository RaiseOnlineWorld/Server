# `content.spawn_group` — named set of spawn points in one level; the unit that zones and events switch on and off

Mapping: [`../mapping/spawn_group.toml`](../mapping/spawn_group.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (no Rise counterpart; grouping proposed by this design (Rise attaches spawners to a level, HDKO to a zone and an event stage)) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none; seed tool `level_spawner` (spawn_point.md section 7) |
| Rows | seed: one group per level with spawners (`<level>/level`, 29 groups; no empty groups for levels without spawners); time-boss groups `<level>/time_boss_<hour>` (5); hour-window groups `<level>/hour_window` (3); `L_IsleOfConquest_Revize/skill_book`, the four skill book bosses of Death Valley on channels 1 and 2, each every 4 minutes (K302 (4), PN 9.0.4; seed `CHANNEL_GROUPS` and content 0547 for a database seeded before); further groups by the operator. 14f zone_map has 34 rows, one zone per level; the 29 levels with spawners are all among them, the other 5 (L_CastleDefenceWar, L_DeathMatch, L_SnowBall, L_JailIsland, L_MountRace) have no spawner |
| Depends on | 14f content.zone_map (level_path) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level export | spawner actors per level package (spawn_point.md section 7) | one default group per level | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| npc_positions.zone_id, forgotten_temple_summons.stage, chaos_stone_spawns.szoneid | spawns belong to a zone, an event and a stage | Rise ties them to a level only | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `spawn_group_code` | — | text | Key chosen by the operator or the seed tool, e.g. `L_Dorion/level`, `L_Narungard/santa` | — | — | no | guessed | server: new; natural key, no surrogate (naming standard section 3) |
| `level_path` | — | text | Level package the point stands in, as 14f `content.zone_map.level_path` (`/Game/Maps/Dorion/L_Dorion`) | — | — | no | verified | level package of the actor |
| `description` | — | text | Free text for the operator; empty string allowed | — | — | no | guessed | server: new |
| `channel_number` | — | smallint | Channel (1-based) on which the group spawns; NULL = every channel. Rise runs channel n of main zone M as zone number M + n − 1 ("Dorion 7" = 7006) | — | — | yes | guessed | server: new; capture shout-iteminfo zone_id 7006, base_zoneid 7000 |
| `maximum_channel_number` | — | smallint | Highest channel (1-based) on which the group spawns, so 2 = channels 1 and 2; NULL = no upper limit. With `channel_number` both must hold | — | — | yes | guessed | server: new; approved K244 (4) (Phase 7 Task 8, content 0340). Official patch note 9.0.4: the four skill book bosses of Death Valley appear on channels 1 and 2 only; set to 2 for their group by K302 (4) (content 0547) |
| `is_enabled` | — | boolean | false = the group spawns nowhere, without deleting it | — | — | no | guessed | server: new |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `spawn_group_code` | server: new; natural key, no surrogate (naming standard section 3) |
| `description` | server: new |
| `channel_number` | server: new; capture shout-iteminfo zone_id 7006, base_zoneid 7000 |
| `maximum_channel_number` | server: new; official patch note 9.0.4 |
| `is_enabled` | server: new |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | spawn_group_pkey | (spawn_group_code) | natural key |
| Unique | spawn_group_spawn_group_code_level_path_key | (spawn_group_code, level_path) | target of the composite foreign keys that keep zone, group and point in one level |
| Check | spawn_group_channel_number_check | channel_number IS NULL OR channel_number >= 1 |  |
| Check | spawn_group_maximum_channel_number_check | maximum_channel_number IS NULL OR maximum_channel_number >= 1 | K244 (4) (content 0340) |
| Check | spawn_group_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |
| Index | spawn_group_level_path_idx | (level_path) | load per level |

Every column is NOT NULL unless the table in section 2 says otherwise. Booleans default to `false`, except `is_enabled` (`true`).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Groups instead of a zone column on each point | one level serves several zone definitions (K7, K15; 14f zone_map); events switch whole sets on and off (event_spawn) | K7, K15, case 8 |
| 2 | No foreign key on level_path alone | 14f keys levels by (zone_id, level_path); level_path alone is not unique there. The validation command checks that the level appears in content.zone_map; zone_spawn_group carries the composite foreign key | 14f zone_map |
| 3 | A group limited to one channel stands once in its zone; without a limit it stands once on every channel. It never moves to another channel: while its channel is closed, the zone has none (Phase 7 Task 8) | each channel is an instance of its own that shares nothing with the others (R-ARCH-3); the enabled channels of a zone are 1..n without a gap, so channel 1 is always the one that is open | G-P3-40 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Rise rule for respawning bosses on channel 3 and higher (spawn with 11 of 101 = 10.9 % per expiry unless IsGolbalMainZone): kept as code; this column only restricts further | Phase 3 | observe official channels 3+ |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- Composite foreign keys refuse a point of level A in a group of level B (one refused insert).
