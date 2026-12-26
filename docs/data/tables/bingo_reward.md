# `content.bingo_reward` — the rewards of the rows of a bingo card

Mapping: [`../mapping/bingo_reward.toml`](../mapping/bingo_reward.toml). The bingo: [`bingo_event`](bingo_event.md), [`bingo_reward`](bingo_reward.md), [`bingo_number_source`](bingo_number_source.md), [`account_bingo_ticket`](account_bingo_ticket.md), [`account_bingo_number`](account_bingo_number.md), [`account_bingo_row`](account_bingo_row.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7, Task 29 (K309 (1)) |
| Table status | guessed |
| Approval | approved 2026-12-24 (K309 (1); QUESTIONS-NOON item 18, rows P7a–P7c and P8a–P8b of the Phase 7 plan); migration `migrations/content/0549_bingo.sql` |
| Extractor | none |
| Rows | three at install: rows 1 to 3 of the 2027 bingo |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `BingoEventTicketGenerateResultInfo`, `BingoEventRowData`, `BingoEventRowNumberInfo` | the card the client shows | verified (`docs/phase-7/re-daily.md` 7-23) |
| RE | `docs/phase-9/re-p9-bingo-task29.md` B1–B7 | colour, draw tickets, times, row rewards, one card per account and season | verified |
| Recording | the official card of 2026-12-22 (`docs/phase-7/new-year-official-20261222.md` section 3) | the three rewards | observed |

No HDKO counterpart (K40).

## 2. Columns

| New name | Original | Type | Meaning | Null | Status | Basis / note |
|---|---|---|---|---|---|---|
| `bingo_event_id` | — | integer | The season | no | guessed | server: new |
| `row_number` | — | smallint | 1 to 3: the row that gives it (B4); 0 = what a draw ticket gives (not given yet) | no | guessed | server: new |
| `line_number` | — | smallint | The reward's place within its row | no | guessed | server: new |
| `item_id` | `ItemNum` | integer | The item | no | observed | |
| `item_count` | `Amount` | integer | Its pieces | no | observed | |
| `duration` | `Duration` | integer | `Duration` of the created item | no | observed | |
| `flag` | `bFlag` | smallint | `ItemFlag` of the created item | no | observed | 10 on the official card |
| `drop_rate` | `Droprate` | integer | What the client shows | no | observed | 10,000 on the official card |

## 3. Keys, constraints, indexes

| Object | Name | Definition |
|---|---|---|
| Primary key | `bingo_reward_pkey` | `(bingo_event_id, row_number, line_number)` |
| Foreign key | `bingo_reward_bingo_event_id_fkey` | `→ content.bingo_event(bingo_event_id)` `ON DELETE RESTRICT` |
| Checks | `bingo_reward_row_number_check`, `_line_number_check`, `_item_count_check`, `_duration_check`, `_flag_check` | `row_number BETWEEN 0 AND 3`, `line_number >= 1`, `item_count > 0`, `duration >= 0`, `flag BETWEEN 0 AND 255` |

No foreign key to `content.item`: it is imported, so it is empty when the migration seeds the rows; the loader checks every item.
