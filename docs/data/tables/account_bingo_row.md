# `game.account_bingo_row` — a row of a bingo card and its reward

Mapping: [`../mapping/account_bingo_row.toml`](../mapping/account_bingo_row.toml). The bingo: [`bingo_event`](bingo_event.md), [`bingo_reward`](bingo_reward.md), [`bingo_number_source`](bingo_number_source.md), [`account_bingo_ticket`](account_bingo_ticket.md), [`account_bingo_number`](account_bingo_number.md), [`account_bingo_row`](account_bingo_row.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7, Task 29 (K309 (1)) |
| Table status | guessed |
| Approval | approved 2026-12-24 (K309 (1); QUESTIONS-NOON item 18, rows P7a–P7c and P8a–P8b of the Phase 7 plan); migration `migrations/game/0543_account_bingo.sql` |
| Extractor | none |
| Rows | three per card |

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
| `rewarded_at` | `RewardTime` | timestamptz | When the row's reward was given; NULL = not yet | yes | verified | B3 |

## 3. Keys, constraints, indexes

| Object | Name | Definition |
|---|---|---|
| Primary key | `account_bingo_row_pkey` | `(bingo_ticket_id, row_number)` |
| Foreign key | `account_bingo_row_bingo_ticket_id_fkey` | `→ game.account_bingo_ticket` `ON DELETE CASCADE` |
| Check | `account_bingo_row_row_number_check` | `row_number BETWEEN 1 AND 3` |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The reward is given by the chip that completes the row, in its transaction; the update asks for every number of the row marked and no reward yet | B4; a reward never twice |
