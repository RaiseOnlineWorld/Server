# `game.character_dungeon_entry` — per character and dungeon: entries used against the daily limit

Mapping: [`../mapping/character_dungeon_entry.toml`](../mapping/character_dungeon_entry.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

**Unused since K229 (1):** entries count per account, in [`account_dungeon_entry`](account_dungeon_entry.md). The table stays empty.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14h |
| Table status | guessed (fields verified (SDK); that counter counts daily entries is inferred from DUNGEON_INFO.DailyLimit and clientResetDungeonDailyLimit) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | written by the server |
| Depends on | game.character (14a); 14g content.dungeon |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | Dungeon_Characters_Info {ZonePort, counter}; DUNGEON_INFO {ZonePort, DailyLimit, daily_limit_reset_day}; clientResetDungeonDailyLimit in RiseOnline-Win64-Shipping_SDK-Ingame.h | fields | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| user_draki_towers (draki_enterance_limit) | entry limit per character |  | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | Character (foreign key, 14a) | — | — | no | verified | owner of the array |
| `zone_id` | `ZonePort` | integer | Dungeon (14g content.dungeon, whose key is the same ZoneMainPort = ZonePort = zone number: 8000, 9000 …) | — | — | no | verified | int32 |
| `entry_count` | `counter` | integer | Entries since the last reset | — | — | no | guessed | meaning inferred |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `entry_count` | meaning inferred |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | character_dungeon_entry_pkey | (character_id, zone_id) |  |
| Foreign key | character_dungeon_entry_character_id_fkey | → game.character ON DELETE RESTRICT | 14a |
| Foreign key | character_dungeon_entry_zone_id_fkey | zone_id → content.dungeon(zone_id) ON DELETE RESTRICT | 14g `content.dungeon` (its key ZoneMainPort, named zone_id); created by the cross-group migration game 0010 (ruling P64) |
| Check | character_dungeon_entry_entry_count_check | entry_count >= 0 |  |
| Index | character_dungeon_entry_zone_id_idx | (zone_id) | N-28; game 0010 (P64) |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The limit itself (DailyLimit, reset day) goes to event_definition.configuration of the dungeon event | DUNGEON_INFO is server data that no table imports; the player counts per mode are read from 14g content.dungeon, not copied | DUNGEON_INFO, K69 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Reset time of the daily limit (daily_limit_reset_day) | Phase 7 | observation |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- A negative count is refused.
