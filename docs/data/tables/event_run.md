# `game.event_run` — one run of an event (scheduled, admin or script): state, times, scope, result; prevents double starts and is closed cleanly after a crash

Mapping: [`../mapping/event_run.toml`](../mapping/event_run.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14h |
| Table status | guessed (columns mirror the Rise room fields; trigger, requested_by and end_reason are server: new) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | written by the server: one row per start of an event (occurrence); its rooms have rows of their own in [`event_room_run`](event_room_run.md) (K226 (4)); never imported |
| Depends on | content.event_definition, content.event_schedule; 14f content.zone_definition |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | NativeEVTRoomBase {EventRoomState, EventRoomUniqueTag, EventStartDT, EventPrepareCompleteDT, EventPauseDT, EventMaxPauseDT, EventEndDT}, MMOEventRoom {RoomID, RoomUniqueID, TeamAScore, TeamBScore}, MMOEventRoom.GetRoomWinner, MMOUtility.GenerateUniqueRoomEventID(RoomType, RoomID) in RiseOnline-Win64-Shipping_SDK-Ingame.h | fields | verified |
| Enums | EEVTRoomStatement (WaitingEvent … Completed), EEventRoomWinnerType | state and winner | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| EventScheduler (in memory), event_vroom_options | one active competitive event at a time | HDKO keeps runs in memory only | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_run_id` | — | bigint | Surrogate key (identity); every run of every event, also each collection race run (14g game.collection_race_run references it, K69) | — | — | no | guessed | server: new |
| `event_id` | — | integer | Event (foreign key to content.event_definition) | — | — | no | guessed | server: new |
| `schedule_number` | — | smallint | Schedule that fired it; NULL for admin and script runs | — | — | yes | guessed | server: new |
| `planned_start_at` | — | timestamptz | Start time the schedule computed; with event and schedule unique, so a restart never starts the same occurrence twice | — | — | yes | guessed | server: new |
| `trigger` | — | text | 'schedule', 'admin' or 'script' | — | — | no | guessed | server: new |
| `requested_by` | — | text | Admin user or script that started it; NULL for schedules | — | — | yes | guessed | server: new |
| `zone_id` | — | integer | Zone definition the run happens in; NULL = server-wide (global bonus event) | — | — | yes | guessed | server: new |
| `channel_number` | — | smallint | Channel; NULL = all channels of the zone | — | — | yes | guessed | server: new |
| `room_id` | `RoomID` | integer | Room number inside the zone | — | — | yes | verified | MMOEventRoom.RoomID int32 |
| `room_unique_tag` | `EventRoomUniqueTag` | text | Unique room tag (GenerateUniqueRoomEventID(RoomType, RoomID)); also RoomUniqueID | — | — | yes | verified | FString |
| `exclusive_group` | — | text | Copy of event_definition.exclusive_group, so a partial unique index can forbid two running members | — | — | yes | guessed | server: new |
| `state` | `EventRoomState` | smallint | Room state | — | EEVTRoomStatement | no | verified | NativeEVTRoomBase.EventRoomState (uint8 enum) |
| `stage_number` | — | smallint | Current stage (content.event_stage); NULL = no stages | — | — | yes | guessed | server: new |
| `registration_opened_at` | — | timestamptz | When registration opened | — | — | yes | guessed | server: new |
| `started_at` | `EventStartDT` | timestamptz | Start of the event | — | — | yes | verified | DateTime → timestamptz (N-12) |
| `prepare_completed_at` | `EventPrepareCompleteDT` | timestamptz | End of preparation | — | — | yes | verified |  |
| `paused_at` | `EventPauseDT` | timestamptz | Start of the current pause | — | — | yes | verified |  |
| `pause_until_at` | `EventMaxPauseDT` | timestamptz | Latest end of the current pause | — | — | yes | verified |  |
| `ends_at` | `EventEndDT` | timestamptz | Planned end | — | — | yes | verified |  |
| `ended_at` | — | timestamptz | Actual end; NULL = still active | — | — | yes | guessed | server: new |
| `end_reason` | — | text | 'completed', 'stopped' (admin), 'cancelled' (too few players), 'server_stop' (shutdown or crash, set at the next boot) | — | — | yes | guessed | server: new |
| `winner` | — | smallint | Result | — | EEventRoomWinnerType | yes | verified | MMOEventRoom.GetRoomWinner |
| `team_a_score` | `TeamAScore` | integer | Score of team A | — | — | yes | verified |  |
| `team_b_score` | `TeamBScore` | integer | Score of team B | — | — | yes | verified |  |
| `updated_at` | — | timestamptz | Last write | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_run_id` | server: new |
| `event_id` | server: new |
| `schedule_number` | server: new |
| `planned_start_at` | server: new |
| `trigger` | server: new |
| `requested_by` | server: new |
| `zone_id` | server: new |
| `channel_number` | server: new |
| `exclusive_group` | server: new |
| `stage_number` | server: new |
| `registration_opened_at` | server: new |
| `ended_at` | server: new |
| `end_reason` | server: new |
| `updated_at` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

| Source column | Where | Reason |
|---|---|---|
| TeamA_COM_KilledMonsters, TeamAKilledCrystals, PlayersRankTablo, RegisteredPlayers | SDK | live room data used during the run; results go to rewards and logs (LogEventRoomDetails), not persisted (report section 7) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | event_run_pkey | (event_run_id) | identity |
| Foreign key | event_run_event_id_fkey | event_id → content.event_definition ON DELETE RESTRICT |  |
| Foreign key | event_run_event_id_schedule_number_fkey | (event_id, schedule_number) → content.event_schedule ON DELETE RESTRICT |  |
| Foreign key | event_run_zone_id_fkey | zone_id → content.zone_definition ON DELETE RESTRICT | 14f (negative provisional ids allowed there); created by the cross-group migration game 0010 (ruling P64) |
| Unique | event_run_event_id_schedule_number_planned_start_at_key | (event_id, schedule_number, planned_start_at) WHERE schedule_number IS NOT NULL | one run per occurrence, also after a crash |
| Unique | event_run_event_run_id_event_id_key | (event_run_id, event_id) | target of the composite foreign key of event_room_run |
| Unique | event_run_exclusive_group_key | (exclusive_group) WHERE ended_at IS NULL AND exclusive_group IS NOT NULL | two exclusive events never run together |
| Check | event_run_trigger_check | trigger IN ('schedule','admin','script') AND (trigger = 'schedule') = (schedule_number IS NOT NULL) |  |
| Check | event_run_end_check | (ended_at IS NULL) = (end_reason IS NULL) AND (ended_at IS NULL OR started_at IS NULL OR ended_at >= started_at) |  |
| Index | event_run_active_idx | (event_id) WHERE ended_at IS NULL | boot: find active runs |
| Index | event_run_zone_id_idx | (zone_id) | N-28; game 0010 (P64) |
| Index | event_run_event_id_schedule_number_fk_idx | (event_id, schedule_number) | covering index of the foreign keys on (event_id) and (event_id, schedule_number) (K109; game 0011) |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Persist runs, not participants | a run must not start twice after a crash and its state must be visible to the admin API; registrations and live scores are lost with the instance, as in Rise (BeaconEventList lives in memory) | SDK |
| 2 | The boot closes or resumes open runs, by module | a run whose event is attached to a zone or the server and whose end lies ahead keeps its open row and goes on (Sevenfold, hour-window bosses, lucky draw; a time boss without an end only while its start would still be made up for). Every other one gets `ended_at` = boot time, `end_reason` server_stop and state Completed (10); a lucky draw whose time has come is drawn first. Table: `crates/ro-game/src/world/event/restart.rs`. Then the schedules are evaluated (missed_start) | Phase 7 plan, D7 |
| 3 | No rows for rooms (replaces "rows for dungeon rooms too") | a second room of one start would break the unique occurrence and the exclusive group. `room_id`, `room_unique_tag`, scores and winner stay empty for events with rooms | K226 (4) |

## 5. Open questions

None.

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
- A second insert for the same (event, schedule, planned start) is refused; a second active run in one exclusive group is refused.
