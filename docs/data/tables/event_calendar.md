# `content.event_calendar` — events of the in-game calendar: start time, level range, rewards in gold/XP/BP

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/event_calendar.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | guessed |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 21 -> 21 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Event/DT_EventCalender` (one record per path, P66) | rows | verified |
| SDK struct | `Event_CalendarDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| 14h | `pak-event-tables.md` | the schedule tables of 14h reference these rows | — |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_key` | `_row` | text | row key (event and start time) | — | — | no | verified | one row per event and start time (CrystalFortressWar, CrystalFortressWar1, ...) |
| `event_name` | `EventName` | text | event name | — | — | no | verified |  |
| `event_day` | `EventDay` | integer | EventDay field | — | — | no | guessed | SDK int32; 0 in 16 rows, else 2, 3, 5, 6, 7; guessed 0 = every day, else weekday (first day of the week unproven) |
| `event_hour` | `EventHour` | text | start hour | — | — | no | verified | FString as in the source ('14', '2'); time zone not in the data |
| `event_minute` | `EventMinute` | text | start minute | — | — | no | verified | FString ('00', '30') |
| `need_level` | `NeedLevel` | text | level range | — | — | no | verified | verbatim 'min-max' (e.g. 60-85); consumers parse it, any other form is a load error (event_calendar.md) |
| `is_flagged` | `Status` | boolean | Status flag | — | — | no | guessed | SDK bool; true only for the 4 Lucky Draw rows; meaning not traced (not 'enabled', or all other events would be off) |
| `hours_all` | `HoursAll` | text | hour and minute together | — | — | no | verified | hour and minute together ('1400'); contradicts event_hour in row Sevenfold (22 vs 1400) |
| `description_turkish` | `EventDescriptionTR` | text | Turkish text | — | — | no | verified |  |
| `description_english` | `EventDescriptionEN` | text | English text with rules | — | — | no | verified | holds the rules the client shows (e.g. 'First team to reach 50 points wins') |
| `winner_experience` | `RewardWinner.experience` | bigint | XP for winners | — | — | no | verified | int32 in the SDK, bigint by N-16 (experience); 0 in every row |
| `winner_gold` | `RewardWinner.Gold` | bigint | gold for winners | — | — | no | verified | N-16 (money); 0 in every row |
| `winner_battle_point` | `RewardWinner.BattlePoint` | integer | BP for winners | — | — | no | verified | 0 in every row |
| `loser_experience` | `RewardLose.experience` | bigint | XP for losers | — | — | no | verified |  |
| `loser_gold` | `RewardLose.Gold` | bigint | gold for losers | — | — | no | verified |  |
| `loser_battle_point` | `RewardLose.BattlePoint` | integer | BP for losers | — | — | no | verified |  |
| `draw_experience` | `RewardDraw.experience` | bigint | XP on a draw | — | — | no | verified |  |
| `draw_gold` | `RewardDraw.Gold` | bigint | gold on a draw | — | — | no | verified |  |
| `draw_battle_point` | `RewardDraw.BattlePoint` | integer | BP on a draw | — | — | no | verified |  |

### 2a. Guessed columns

- `event_day`: SDK int32; 0 in 16 rows, else 2, 3, 5, 6, 7; guessed 0 = every day, else weekday (first day of the week unproven)
- `is_flagged`: SDK bool; true only for the 4 Lucky Draw rows; meaning not traced (not 'enabled', or all other events would be off)

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `event_calendar_pkey` | `(event_key)` | 21 distinct |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Rise name `DT_EventCalender` (misspelled) / `Event_CalendarDT`; proposed `event_calendar` (N-23). | data | DataTable, SDK |
| 2 | `Status` -> `is_flagged` (N-11 needs `is_<state>`; the meaning is unknown, so a neutral state word, like `is_active` of the slider table). | data | DataTable, SDK |
| 3 | `NeedLevel` stays verbatim text; consumers parse `^(\d+)-(\d+)$` as minimum and maximum level; any other text is a load error naming the row (all 21 values match today). | data | DataTable, SDK |
| 4 | Hour, minute and level stay text as in the source; the server schedule of 14h is separate and operator-owned. | data | DataTable, SDK |
| 5 | `RewardLose` -> `loser_*`. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `EventDay` 0, of `Status` (`is_flagged`); time zone; `HoursAll` vs `EventHour` in row Sevenfold. | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 'CrystalFortressWar': day 0, 14:00, 60-85.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
