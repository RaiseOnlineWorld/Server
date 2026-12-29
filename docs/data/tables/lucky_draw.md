# `content.lucky_draw` — a kind of lucky draw: limits, length and the schedule that opens it

Mapping: [`../mapping/lucky_draw.toml`](../mapping/lucky_draw.toml). Rules and tests: the pure parts of Phase 7 Task 30a.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7 Task 30a |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P9); migration content/0336_lucky_draw.sql |
| Extractor | none |
| Rows | 4: one for each hour of the event -7 (K247 (1)), migration content/0543; 10 tickets, 60 minutes and the prizes of 19:00 are guessed |

## 1. Sources

### 1a. Base sources (Rise)

SDK LuckyDrawSettings; clan socket record of December 2026.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `lucky_draw_id` | `lucky_id` | integer | key; the client sees it as `lucky_id` | — | — | no | observed | clan socket record |
| `title` | `title` | text | name the window shows | — | — | no | observed | clan socket record |
| `schedule_number` | — | smallint | schedule of the lucky draw event (-7) that opens it; NULL = an operator opens it | — | — | yes | guessed | server: new |
| `ticket_cooldown_seconds` | — | smallint | wait between two tickets of a player | sec | — | no | guessed | 10, official forum F14797 |
| `minimum_participants` | `min_joiner` | integer | below this number of players every ticket is paid back | — | — | no | observed | clan socket record: 1 |
| `maximum_participants` | `max_joiner` | integer | most players | — | — | no | observed | clan socket record: 10,000 |
| `maximum_tickets_per_player` | `max_unique_user` | smallint | most tickets of one player, free ones included | — | — | no | guessed | clan socket record: 10 to 40; tickets a player (guessed; the SDK has `PerPlayerMaxTicket` for it) |
| `duration_minutes` | — | smallint | how long tickets are sold | minutes | — | no | guessed | server: new |
| `is_enabled` | — | boolean | may be opened | — | — | no | guessed | server: new |
| `row_status` | — | text | status of the row's values: `verified`, `observed` or `guessed`; guessed in all four rows (10 tickets, 60 minutes, 10 s; the bounds of the other hours copied from 21:00) | — | — | no | verified | P9-490, content/0564 |
| `row_basis` | — | text | source of the row's values, and which of them are guessed | — | — | no | verified | P9-490, content/0564 |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `schedule_number` | server: new |
| `ticket_cooldown_seconds` | 10, official forum F14797 |
| `maximum_tickets_per_player` | clan socket record: 10 to 40; tickets a player (guessed; the SDK has `PerPlayerMaxTicket` for it) |
| `duration_minutes` | server: new |
| `is_enabled` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `lucky_draw_pkey` | `(lucky_draw_id)` | |
| Unique | `lucky_draw_schedule_number_key` | `(schedule_number)` | |
| Check | `lucky_draw_lucky_draw_id_check` | `lucky_draw_id > 0` | |
| Check | `lucky_draw_title_check` | `btrim(title) <> ''` | |
| Check | `lucky_draw_ticket_cooldown_seconds_check` | `ticket_cooldown_seconds >= 0` | |
| Check | `lucky_draw_minimum_participants_check` | `minimum_participants > 0` | |
| Check | `lucky_draw_maximum_participants_check` | `maximum_participants >= minimum_participants` | |
| Check | `lucky_draw_maximum_tickets_per_player_check` | `maximum_tickets_per_player > 0` | |
| Check | `lucky_draw_duration_minutes_check` | `duration_minutes > 0` | |
| Check | `lucky_draw_row_status_check` | `row_status` verified, observed or guessed, and `row_basis` not empty | no value without a source (R-PROTO-10, P9-490) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No column for the number of winners (the plan names `winner_count`) | every reward group is one prize for one winner, so the groups are the number; a second number could contradict it | design |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
