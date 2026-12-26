# `content.event_definition` — one event kind: behaviour module, host zone, entry rules, durations, priority, rule overrides and validated configuration

Mapping: [`../mapping/event_definition.toml`](../mapping/event_definition.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (fields from Rise structs; values (event ids, most durations) are not in the client and stay guessed until observed) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | 0 by default; the seed command `level_spawner` (`ro-import level-spawner`, spawn_point.md section 7) adds 23 rows, all guessed, all with provisional negative ids (decision 7): 3 time-boss events −1 … −3 (one per level, all Thunderbreath 21001; decision 3; row_basis: level TimeBos values that the official server may replace, IsLoadDB class default true), 1 server-wide hour-window event −4 (settings not in the client), the 11 calendar and room events −5 … −15 of K77 (list approved as K82: names from the calendar EventName, room type, zone from 14f zone_map, levels from NeedLevel, running time (`EventEndTime`, for Mount Race `EventEndTime(DK)` = 30, class default, K88) and score from the placed room, `completion_reward_count` from MatchCompleteGiftRewardCount), and the 8 researched rooms −16 … −23 of K83 (from client tables and official texts, named in row_basis; no value of the player guide, K220 (4)). Castle Defence War's win rule (the defender holds the Hearth of the Castle Monument for 30 minutes, 2025 rework) has no column; it is recorded in its row_basis. The list is `EVENTS` in `tools/ro-import/src/level_spawner/room_events.rs`: a further event is one more entry there. Example rows for 8 cases in docs/data/event-spawn-model.md; content 0360 adds the five bonus events −31 … −35 (Phase 7 Task 24), which the seed does not know and keeps |
| Depends on | 14f content.zone_definition; 14g content.event_calendar, collection_race, dungeon, event_default_skill (referenced by key) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | NativeEVTRoomBase (EventRoomName, EventRoomState, EventRoomType, EventDurationMinute, EventPrepareMinute, EventPauseMinute, EventTimerTickRateSecond), MMOEventRoom, BeaconEventInfo (EventId, MainZoneId, IsDisabled, RegisterMinLevel, RegisterMaxLevel, EventName, ExtraCmdLine), ServerEventStatus in RiseOnline-Win64-Shipping_SDK-Ingame.h | fields | verified |
| Enums | EEVTRoomType, EEVTRoomStatement, RoomType, ELevelGlobalType, GMBonusEventTypes | discrete values | verified |
| Blueprint defaults | EventRoom_Bp, _CFW, _COM, _DM, _Dungeon, _Mount, _MageTournement placed in 16 levels | EventEndTime (minutes), WinningScore, gifts, MatchCompleteGiftRewardCount | verified |
| Other groups (referenced, not copied) | 14g content.event_calendar (DT_EventCalender, 21 rows), content.collection_race and collection_race_scenario (DT_CollectionRaceInfo), content.event_default_skill (DT_EventDefaultSkills, event skill bar by level), content.dungeon (DungeonsInfoDT: player counts per mode) | names, level ranges, calendar times, race scenario, skill bar, dungeon limits | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| event_schedule_mains (type, zone_id, name, status, min/max level, required loyalty/money), event_vroom_options (sign, play, attack_open, finish minutes) | one row per event with timings | HDKO hard-codes five start-time columns and adds one table family per event type (forgotten_temple_*, cindwar_*, draki_*, dungeon_defence_*) | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_id` | `EventId` | integer | Event number. A Rise number where known; otherwise a negative provisional number (-1, -2 …) that can never collide with a Rise number, replaced once observed (decision 7). It also keys the rewards (14e event_gift.event_id = Rise EVENTGIFT_MANAGER.EventID = EventRoom EventGiftManagerID) and is sent to the client (clinetPortalEventNotification, ClientEventsStatus) | — | — | no | verified | BeaconEventInfo.EventId int32; numbers of the official events unknown |
| `code` | — | text | Unique short name for the operator and the admin API (`blood_valley`) | — | — | no | guessed | server: new |
| `name` | `EventName` | text | Name sent to the client | — | — | no | verified | BeaconEventInfo / ServerEventStatus.EventName |
| `module` | — | text | Behaviour implementation (Rust module or Luau script) that owns the state machine; must exist in the server registry (validation command) | — | — | no | guessed | server: new |
| `room_type` | `EventRoomType` | smallint | Event room type; NULL for events without a room (bonus, collection race, lucky draw) | — | EEVTRoomType | yes | verified | NativeEVTRoomBase.EventRoomType (uint8 enum) |
| `zone_id` | `MainZoneId` | integer | Host zone definition (14f; may be a negative provisional zone id); NULL = not bound to a zone (server-wide bonus); a schedule may override it | — | — | yes | verified | BeaconEventInfo.MainZoneId int32 |
| `run_mode` | — | text | 'attach' = runs inside the live instances of the zone (bonus, collection race, seasonal boss); 'instance' = World creates instances of the zone for the run and teleports participants (K12) | — | — | no | guessed | server: new |
| `minimum_level` | `RegisterMinLevel` | integer | Lowest level allowed to register | — | — | yes | verified | int32; calendar NeedLevel "70-85" |
| `maximum_level` | `RegisterMaxLevel` | integer | Highest level allowed | — | — | yes | verified | int32 |
| `minimum_battle_point` | `MinBattlePoint` | integer | Battle points needed to register; NULL = none | — | — | yes | verified | CollectionRaceAsset.MinBattlePoint and ZoneRequirement.MinBattlePoint (int32); Blood Valley calendar text: 10,000 |
| `duration_minutes` | `EventDurationMinute` | integer | Running time, minutes (unit minutes, K60) | minutes | — | yes | verified | int32; EventRoom EventEndTime defaults 10..60 |
| `preparation_minutes` | `EventPrepareMinute` | integer | Preparation time between start and running, minutes | minutes | — | yes | verified | int32 |
| `pause_minutes` | `EventPauseMinute` | integer | Longest allowed pause, minutes (EventMaxPauseDT) | minutes | — | yes | verified | int32 |
| `winning_score` | `WinningScore` | integer | Score that ends the event with a winner | — | — | yes | verified | EventRoom BP: BloodValley 750, CrystalFortress 50, Inferno 50, DeathMatch 1000 |
| `priority` | — | smallint | Order in which rule overrides of events attached to the same instance apply; higher wins, ties by event_id | — | — | no | guessed | server: new (spec §8: the priority is specified in the event definition) |
| `exclusive_group` | — | text | Events with the same group never run at the same time (partial unique index on game.event_run) | — | — | yes | guessed | server: new |
| `rule_override` | — | jsonb | Zone rules this event replaces while it runs; keys are rule column names of `content.zone_definition` (14f), e.g. {"is_pk_zone": true} | — | — | no | guessed | server: new; validated against the zone_definition columns |
| `configuration` | — | jsonb | Module-specific settings (bonus type and rate, gift bracket meaning, completion_reward_count, the DUNGEON_INFO daily limit and reset day, team size …); values another group imports are referenced by key, never copied: collection race (`collection_race_key`, `scenario_id` → 14g), dungeon player counts (14g content.dungeon by zone), event skill bar (14g content.event_default_skill by level); validated against the module schema on load and on every admin write. Every key with its source: [`../event-configuration.md`](../event-configuration.md) | — | — | no | guessed | server: new |
| `configuration_version` | — | smallint | Version of the module schema the configuration was written for | — | — | no | guessed | server: new |
| `is_enabled` | `IsDisabled` | boolean | false = never scheduled or started; schedules and history stay | — | — | no | verified | BeaconEventInfo.IsDisabled, inverted; SetEventStartTime(EventId, StartTime, IsDisabled) |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `code` | server: new |
| `module` | server: new |
| `run_mode` | server: new |
| `priority` | server: new (spec §8: the priority is specified in the event definition) |
| `exclusive_group` | server: new |
| `rule_override` | server: new; validated against the zone_definition columns |
| `configuration` | server: new |
| `configuration_version` | server: new |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

| Source column | Where | Reason |
|---|---|---|
| EventTimerTickRateSecond | SDK | tick rate of the Rise room timer, an engine detail |
| EventImage, EventDescriptionTR/EN | DataTable | imported by 14g as content.event_calendar (K66); not copied here |
| ExtraCmdLine | SDK | command line of the Rise event process; meaning unresolved |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | event_definition_pkey | (event_id) |  |
| Unique | event_definition_code_key | (code) |  |
| Foreign key | event_definition_zone_id_fkey | zone_id → content.zone_definition ON DELETE RESTRICT | 14f; created by the cross-group migration content 0011 (ruling P64) |
| Check | event_definition_run_mode_check | run_mode IN ('attach','instance') |  |
| Check | event_definition_level_check | minimum_level IS NULL OR maximum_level IS NULL OR minimum_level <= maximum_level |  |
| Check | event_definition_minute_check | duration_minutes > 0, preparation_minutes >= 0, pause_minutes >= 0, minimum_battle_point >= 0 (each when not NULL) |  |
| Check | event_definition_json_check | jsonb_typeof(configuration) = 'object' AND jsonb_typeof(rule_override) = 'object' |  |
| Check | event_definition_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |
| Index | event_definition_zone_id_idx | (zone_id) | N-28; content 0011 (P64) |

Every column is NOT NULL unless the table in section 2 says otherwise. Booleans default to `false`, except `is_enabled` (`true`).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Typed columns end where the generic code needs the value | levels, durations, score, priority, zone and exclusivity are read by the scheduler and the shared state machine (EEVTRoomStatement); bonus rates, brackets, team sizes and limits are read by one module only → `configuration` | event-spawn-model.md 3 |
| 2 | One table for all event kinds | HDKO needs about 40 tables for 15 event kinds; Rise runs every room through one class family (MMOEventRoom → NativeEVTRoomBase) with the type as an enum | SDK; HDKO |
| 3 | jsonb with a schema instead of Luau for configuration | configuration is data the admin API edits and validates; Luau holds behaviour only (spec §12) | spec §12 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Official event ids | rewards (14e), client notices | observe clinetPortalEventNotification / ServerGetEventStatusMap |
| 2 | Meaning of DT_EventCalender.Status (false on 17 of 21 rows, true only for Lucky Draw) | calendar seed | client UI |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
- Module and configuration of every row pass the validation command; an unknown module is refused.
