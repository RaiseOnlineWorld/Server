# `game.event_room_run` — one opened room of an event or a dungeon: which event, which room, how it ended

Mapping: [`../mapping/event_room_run.toml`](../mapping/event_room_run.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14h, Phase 7 Task 3 |
| Table status | guessed (the room fields mirror Rise; that a room has a record of its own is our design) |
| Approval | approved 2026-12-22 (K226 (4)); recorded in `_approvals.md`; migration game 0300 |
| Extractor | none |
| Rows | written by the server: one row per opened room; never imported |
| Depends on | content.event_definition, game.event_run, content.zone_definition |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | MMOEventRoom, NativeEVTRoomBase (RoomID, EventRoomState, EventStartDT, EventEndDT, TeamAScore, TeamBScore) in RiseOnline-Win64-Shipping_SDK-Ingame.h | fields | verified |
| RPC | clinetPortalTeleportEventJoining(UserId, RoomID, ZoneID, TeamNumber, PvPGold) | one zone number holds many rooms, told apart by RoomID | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_room_run_id` | — | bigint | Surrogate key (identity); one row per opened room | — | — | no | guessed | server: new |
| `event_run_id` | — | bigint | Occurrence the room belongs to (foreign key with event_id to game.event_run); NULL for a dungeon a player opened | — | — | yes | guessed | server: new |
| `event_id` | — | integer | Event (foreign key to content.event_definition) | — | — | no | guessed | server: new |
| `zone_id` | — | integer | Zone definition the room is an instance of (foreign key) | — | — | no | guessed | server: new |
| `room_id` | `RoomID` | integer | Room number inside the zone; two open rooms of a zone never share one | — | — | no | verified | SDK MMOEventRoom |
| `difficulty` | — | smallint | Difficulty the room was opened with; NULL for rooms without one | — | EDungeonDifficulty | yes | guessed | server: new |
| `opened_by` | — | text | 'match' (the event director filled it), 'player' (a player opened it) or 'admin' | — | — | no | guessed | server: new |
| `state` | `EventRoomState` | smallint | State of the room | — | EEVTRoomStatement | no | verified | SDK MMOEventRoom |
| `started_at` | `EventStartDT` | timestamptz | Start of the room | — | — | yes | verified | SDK MMOEventRoom |
| `ends_at` | `EventEndDT` | timestamptz | Planned end | — | — | yes | verified | SDK MMOEventRoom |
| `ended_at` | — | timestamptz | Real end; NULL = open | — | — | yes | guessed | server: new |
| `end_reason` | — | text | 'completed', 'stopped' (admin), 'cancelled' (too few players), 'empty' (nobody inside), 'server_stop' (at the next boot) 'instance_failed' (the room broke down) or 'unpaid' (the database refused its paid end for good, P9-484); set together with ended_at | — | — | yes | guessed | server: new |
| `winner` | — | smallint | Winner; NULL while open and for rooms without teams | — | EEventRoomWinnerType | yes | guessed | server: new |
| `team_a_score` | `TeamAScore` | integer | Score of team A at the end | — | — | yes | verified | SDK MMOEventRoom |
| `team_b_score` | `TeamBScore` | integer | Score of team B at the end | — | — | yes | verified | SDK MMOEventRoom |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_room_run_id` | server: new (K226 (4)) |
| `event_run_id` | server: new (K226 (4)) |
| `event_id` | server: new (K226 (4)) |
| `zone_id` | server: new (K226 (4)) |
| `difficulty` | server: new (K226 (4)) |
| `opened_by` | server: new (K226 (4)) |
| `ended_at` | server: new (K226 (4)) |
| `end_reason` | server: new (K226 (4)) |
| `winner` | server: new (K226 (4)) |

### 2b. Source columns not imported

| Source column | Where | Reason |
|---|---|---|
| EventRoomUniqueTag, EventPauseDT, EventMaxPauseDT, EventPrepareCompleteDT | SDK | state of the running room; it lives in memory (K171) and is not needed after a restart, because rooms are not resumed |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | event_room_run_pkey | (event_room_run_id) | |
| Unique | event_room_run_event_room_run_id_event_id_key | (event_room_run_id, event_id) | target of the composite foreign key of character_event_room |
| Unique index | event_room_run_open_room_key | (zone_id, room_id) WHERE ended_at IS NULL | two open rooms never share a number |
| Foreign key | event_room_run_event_id_fkey | event_id → content.event_definition ON DELETE RESTRICT | |
| Foreign key | event_room_run_event_run_id_event_id_fkey | (event_run_id, event_id) → game.event_run(event_run_id, event_id) ON DELETE RESTRICT | a room belongs to an occurrence of its own event; not checked when event_run_id is NULL |
| Foreign key | event_room_run_zone_id_fkey | zone_id → content.zone_definition ON DELETE RESTRICT | |
| Check | event_room_run_opened_by_check | opened_by IN ('match', 'player', 'admin') | |
| Check | event_room_run_difficulty_check | difficulty IS NULL OR difficulty >= 0 | |
| Check | event_room_run_end_check | ended_at and end_reason are set together; ended_at >= started_at | as event_run |
| Index | event_room_run_event_id_event_run_id_fk_idx | (event_id, event_run_id) | covers both foreign keys (K109) |
| Index | event_room_run_zone_id_idx | (zone_id) | covers the foreign key (K109) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A table of its own instead of a parent column in `event_run` | the unique occurrence and the exclusive group of `event_run` would refuse a second room of one start; a dungeon a player opens has no start at all and would break the trigger check | K226 (4), review of the Phase 7 plan C2 |
| 2 | Rooms are not resumed after a server stop | their state lives in memory; the boot closes them with `server_stop` and releases the players | K64, Phase 7 plan D7 |
| 3 | No score is written while the room runs | the database is written when a room opens and when it ends | K171 |

## 5. Open questions

None.

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- Two open rooms of one occurrence are accepted; two rooms opened by players without an occurrence are accepted.
