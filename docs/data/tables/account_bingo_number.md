# `game.account_bingo_number` — a number of a bingo card

Mapping: [`../mapping/account_bingo_number.toml`](../mapping/account_bingo_number.toml). The bingo: [`bingo_event`](bingo_event.md), [`bingo_reward`](bingo_reward.md), [`bingo_number_source`](bingo_number_source.md), [`account_bingo_ticket`](account_bingo_ticket.md), [`account_bingo_number`](account_bingo_number.md), [`account_bingo_row`](account_bingo_row.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7, Task 29 (K309 (1)) |
| Table status | guessed |
| Approval | approved 2026-12-24 (K309 (1); QUESTIONS-NOON item 18, rows P7a–P7c and P8a–P8b of the Phase 7 plan); migration `migrations/game/0543_account_bingo.sql` |
| Extractor | none |
| Rows | fifteen per card (three rows of five) |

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
| `bingo_ticket_id` | — | bigint | The card | no | guessed | |
| `row_number` | — | smallint | 1 to 3 | no | guessed | |
| `column_number` | — | smallint | 1 to 9: the column of the number's ten | no | observed | the official card |
| `number` | `Number` | smallint | 1 to 90 | no | verified | |
| `registered_at` | `RegisterTime` | timestamptz | When a chip marked it; NULL = not marked | yes | verified | B3: Unix seconds on the wire |

## 3. Keys, constraints, indexes

| Object | Name | Definition |
|---|---|---|
| Primary key | `account_bingo_number_pkey` | `(bingo_ticket_id, row_number, column_number)` |
| Unique | `account_bingo_number_bingo_ticket_id_number_key` | `(bingo_ticket_id, number)`: no number twice on a card |
| Foreign key | `account_bingo_number_bingo_ticket_id_fkey` | `→ game.account_bingo_ticket` `ON DELETE CASCADE` |
| Checks | `account_bingo_number_place_check`, `_number_check` | row 1..3 and column 1..9; number 1..90 |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | A chip marks the first number not marked, row by row, column by column (`guessed`) | the client does not say which number a chip registers, and the chip carries none (B7) |
