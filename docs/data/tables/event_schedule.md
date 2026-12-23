# `content.event_schedule` — when an event starts: weekly, daily, once, at intervals or in a random window; registration and notices before it; enabled without deleting

Mapping: [`../mapping/event_schedule.toml`](../mapping/event_schedule.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (structure covers every Rise timing seen; the calendar times come from 14g content.event_calendar (DT_EventCalender, shown as GMT+3); whether the official server follows them is not in the client) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | 0 by default; the seed command `level_spawner` adds 28: 5 time-boss rows (decision 3), 1 disabled hour-window row with empty times, the 21 rows of DT_EventCalender (14g content.event_calendar; **disabled**, decision 6; daily for EventDay 0, else weekly with bit EventDay − 1; start = 60 × EventHour + EventMinute; channel_scope all, missed_start skip; `calendar_event_key` set; numbered per event in row-key order), and 1 disabled `once` row for Castle Defence War (2026-01-03 21:30 UTC+3, the first war of the new form, official patch notes 12.0.1; it recurs every two weeks by the official calendar) |
| Depends on | event_definition; 14f content.zone_definition; 14g content.event_calendar (checked reference) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | DT_EventCalender, 21 rows: CrystalFortressWar 02:00, 14:00, 20:00 daily; BloodValley 22:00 days 3, 5, 7; LuckyEvent 01:00, 14:30, 19:00, 21:00; MountRun 06, 10, 15, 18:00; InfernoTemple 08:00, 20:30; Deathmatch 03, 11, 17:00; Sevenfold day 2 22:00, day 6 00:00 | calendar times; the widget appends "(GMT+3)" | verified |
| Blueprint bytecode | Calendar widget: EventDay 0 = every day, 1..7 = weekday; boss_NPC_Base_Child WaitHours: hour = trunc(RegTime), random delay 1 s..MaxRegTime × 60 s; bossTimeSpawner TimeSpawn: hour window and random gap in minutes from GetBosTime | semantics of daily, weekly and window timings | verified |
| SDK struct | BeaconEventInfo RegisterStartTime/RegisterEndTime (FString), FinisDate; ZoneJobs (JobName, JobType, Hour, Minute, Parameters) | registration window; daily server jobs | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| event_schedule_mains (hour1..5, minute1..5), event_schedule_days (seven 0/1 columns), automatic_commands (hour, minute, day), world_boss_calendar (interval_ms, chain_next_proto) | weekday mask, several times per day, interval cadence | five fixed time columns; no date range, no time zone, no missed-start rule | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_id` | — | integer | Event (foreign key) | — | — | no | guessed | server: new |
| `schedule_number` | — | smallint | Number of the schedule within the event; several times per day = several rows | — | — | no | guessed | server: new |
| `kind` | — | text | 'weekly' (weekday_mask + start_minute_of_day), 'daily' (start_minute_of_day), 'once' (start_at), 'interval' (every interval_minutes, up to interval_maximum_minutes, anchored at valid_from), 'window' (between start_minute_of_day and end_minute_of_day; each spawner of the linked groups waits its own cooldown interval_minutes..interval_maximum_minutes) | — | — | no | guessed | server: new |
| `weekday_mask` | `EventDay` | smallint | Bit 0 = Monday … bit 6 = Sunday; NULL unless weekly. Rise EventDay 1..7 (one day per calendar row) maps to one bit | — | — | yes | guessed | calendar EventDay; numbering 1 = Monday is an assumption from the day list order, not proven |
| `start_minute_of_day` | `EventHour, EventMinute` | smallint | Start as minutes after local midnight in `event_time_zone` (0..1439) | — | — | yes | guessed | converted by the seed from the calendar strings EventHour/EventMinute (60 × hour + minute) or from a time-boss hour; derived, so guessed |
| `end_minute_of_day` | — | smallint | End of a 'window' (BosHourTimeMax); smaller than start_minute_of_day = the window runs over midnight | — | — | yes | guessed | GetBosTime BosHourTimeMaxCur; the value is a server setting not in the client |
| `start_at` | — | timestamptz | Start of a 'once' schedule | — | — | yes | guessed | server: new |
| `interval_minutes` | — | integer | Gap of 'interval'; lower random bound of the cooldown of 'window' (BosRandomTimeMin) | minutes | — | yes | guessed | GetBosTime BosRandomTimeMinCur; value not in the client |
| `interval_maximum_minutes` | — | integer | Upper random bound of the gap (BosRandomTimeMax); NULL = fixed gap | minutes | — | yes | guessed | GetBosTime BosRandomTimeMaxCur; value not in the client |
| `random_delay_maximum_minutes` | — | integer | Start delayed by a random 1 s..N minutes; 0 = at once (time bosses: MaxRegTime; Rise spawns at once when RegTime equals MaxRegTime) | minutes | — | yes | guessed | meaning verified (boss_NPC_Base_Child RandomFloatInRange(1, BossMaxRegTime × 60)); seeded values are level values that the official server may replace (bossSpawner IsLoadDB default true), so guessed |
| `duration_minutes` | — | integer | Overrides event_definition.duration_minutes for this schedule (weekend bonus 2880) | minutes | — | yes | guessed | server: new |
| `valid_from` | — | timestamptz | First instant the schedule may fire; NULL = always | — | — | yes | guessed | server: new |
| `valid_until` | — | timestamptz | Last instant; NULL = open | — | — | yes | guessed | server: new |
| `registration_lead_minutes` | `RegisterStartTime` | integer | Registration opens this many minutes before the start; NULL = no registration | minutes | — | yes | guessed | BeaconEventInfo RegisterStartTime/RegisterEndTime; the client counts down EventRegEndSeconds |
| `announcement_minutes_before_start` | — | jsonb | Minutes before the start at which a notice goes out, e.g. [30, 10, 5]; NULL = none | — | — | yes | guessed | server: new; Rise sends clinetPortalEventNotification(EventId, FinisMinutes, …), its timing is not in the client |
| `zone_id` | — | integer | Overrides the host zone (same event in several zones) | — | — | yes | guessed | server: new |
| `channel_scope` | — | text | 'all' = every channel (attach) or World picks (instance); 'main' = Rise's main-zone rule: channel 1 (zone number % 100 = 0) or a zone marked IsGolbalMainZone (time and hour-window bosses); 'one' = channel_number | — | — | no | guessed | server: new; main rule from boss_NPC_Base_Child and bossTimeSpawner bytecode |
| `channel_number` | — | smallint | Channel for scope 'one'; NULL otherwise | — | — | yes | guessed | server: new |
| `missed_start` | — | text | After downtime or a late boot: 'skip', 'run_late' (start at boot with the remaining duration; skipped if nothing remains) or 'run_if_within' (start if boot is not later than start + missed_grace_minutes; time bosses use 59, as Rise spawns at any minute of hour H) | — | — | no | guessed | server: new; time-boss grace from the 10 s hour check in boss_NPC_Base_Child |
| `missed_grace_minutes` | — | integer | Grace for 'run_if_within' | minutes | — | yes | guessed | server: new |
| `is_enabled` | — | boolean | false = never fires; the row stays for history | — | — | no | guessed | server: new |
| `calendar_event_key` | — | text | Row of 14g `content.event_calendar` the times were seeded from (`BloodValley_0`); checked reference to `event_calendar(event_key)` by the validation command (no foreign key, so a client patch that removes a calendar row does not block the import) | — | — | yes | verified | DT_EventCalender row key |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_id` | server: new |
| `schedule_number` | server: new |
| `kind` | server: new |
| `weekday_mask` | calendar EventDay; numbering 1 = Monday is an assumption from the day list order, not proven |
| `start_minute_of_day` | converted by the seed from the calendar strings EventHour/EventMinute (60 × hour + minute) or from a time-boss hour; derived, so guessed |
| `end_minute_of_day` | GetBosTime BosHourTimeMaxCur; the value is a server setting not in the client |
| `start_at` | server: new |
| `interval_minutes` | GetBosTime BosRandomTimeMinCur; value not in the client |
| `interval_maximum_minutes` | GetBosTime BosRandomTimeMaxCur; value not in the client |
| `random_delay_maximum_minutes` | meaning verified (boss_NPC_Base_Child RandomFloatInRange(1, BossMaxRegTime × 60)); seeded values are level values that the official server may replace (bossSpawner IsLoadDB default true), so guessed |
| `duration_minutes` | server: new |
| `valid_from` | server: new |
| `valid_until` | server: new |
| `registration_lead_minutes` | BeaconEventInfo RegisterStartTime/RegisterEndTime; the client counts down EventRegEndSeconds |
| `announcement_minutes_before_start` | server: new; Rise sends clinetPortalEventNotification(EventId, FinisMinutes, …), its timing is not in the client |
| `zone_id` | server: new |
| `channel_scope` | server: new; main rule from boss_NPC_Base_Child and bossTimeSpawner bytecode |
| `channel_number` | server: new |
| `missed_start` | server: new; time-boss grace from the 10 s hour check in boss_NPC_Base_Child |
| `missed_grace_minutes` | server: new |
| `is_enabled` | server: new |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

| Source column | Where | Reason |
|---|---|---|
| EventName, NeedLevel, HoursAll, RewardWinner/Lose/Draw | DataTable | imported by 14g as content.event_calendar and event_calendar_reward (K66, K69); level range is in event_definition |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | event_schedule_pkey | (event_id, schedule_number) |  |
| Foreign key | event_schedule_event_id_fkey | event_id → content.event_definition ON DELETE RESTRICT |  |
| Foreign key | event_schedule_zone_id_fkey | zone_id → content.zone_definition ON DELETE RESTRICT | 14f; created by the cross-group migration content 0011 (ruling P64) |
| Check | event_schedule_kind_check | kind IN ('weekly','daily','once','interval','window') and the columns each kind needs are NOT NULL, the columns of other kinds NULL: weekly = weekday_mask + start_minute_of_day; daily = start_minute_of_day; once = start_at; interval = interval_minutes + valid_from (its anchor); window = start_minute_of_day + end_minute_of_day + interval_minutes, which a disabled window may leave NULL (the seeded hour-window row, decision 3 and model case 3). end_minute_of_day belongs to window only; start_at to once only; interval_minutes and interval_maximum_minutes to interval and window only; weekday_mask to weekly only | impossible combinations refused |
| Check | event_schedule_minute_check | start_minute_of_day and end_minute_of_day BETWEEN 0 AND 1439; end < start allowed for windows over midnight |  |
| Check | event_schedule_weekday_mask_check | weekday_mask BETWEEN 1 AND 127 |  |
| Check | event_schedule_validity_check | valid_until IS NULL OR valid_from IS NULL OR valid_until > valid_from | end before start refused |
| Check | event_schedule_interval_check | interval_minutes > 0 AND (interval_maximum_minutes IS NULL OR interval_maximum_minutes >= interval_minutes) | each when not NULL; interval_maximum_minutes needs interval_minutes |
| Check | event_schedule_missed_check | missed_start IN ('skip','run_late','run_if_within') AND (missed_start <> 'run_if_within' OR missed_grace_minutes > 0) | the grace must be present for 'run_if_within' (a NULL grace is refused, not passed as SQL would) |
| Check | event_schedule_channel_check | channel_scope IN ('all','main','one') AND (channel_scope = 'one') = (channel_number IS NOT NULL) |  |
| Check | event_schedule_announce_check | announcement_minutes_before_start IS NULL OR jsonb_typeof(announcement_minutes_before_start) = 'array' | element types: validation command |
| Check | event_schedule_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |
| Index | event_schedule_zone_id_idx | (zone_id) | N-28 |

Every column is NOT NULL unless the table in section 2 says otherwise. Booleans default to `false`, except `is_enabled` (`true`).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Local wall-clock minutes plus one server-wide time zone | Rise shows every calendar time as "(GMT+3)" and the boss blueprints compare Now() hours; a setting `event_time_zone` in game.server_settings decides daylight saving (decision 5) | Calendar bytecode |
| 2 | No `time`, `date` or array columns | the mapping format allows only the listed types; minutes of day, a weekday bit mask and jsonb arrays say the same | _format.md 5 |
| 3 | Missed starts per schedule | a weekly war is skipped, a bonus weekend still starts late | cases 4 and 6 |
| 4 | Manual start and stop need no schedule row | the admin API inserts game.event_run with trigger admin | event_run |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Do official schedules follow the calendar DataTable? | Phase 7 | observation; Status false on 17 rows |
| 2 | Weekday numbering of EventDay (1 = Monday assumed) | seed | compare with the official calendar UI |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- A weekly row without weekday_mask, a window without end and valid_until before valid_from are refused.
