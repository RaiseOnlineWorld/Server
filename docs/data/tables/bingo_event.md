# `content.bingo_event` — one bingo season

Mapping: [`../mapping/bingo_event.toml`](../mapping/bingo_event.toml). The bingo: [`bingo_event`](bingo_event.md), [`bingo_reward`](bingo_reward.md), [`bingo_number_source`](bingo_number_source.md), [`account_bingo_ticket`](account_bingo_ticket.md), [`account_bingo_number`](account_bingo_number.md), [`account_bingo_row`](account_bingo_row.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7, Task 29 (K309 (1)) |
| Table status | guessed |
| Approval | approved 2026-12-24 (K309 (1); QUESTIONS-NOON item 18, rows P7a–P7c and P8a–P8b of the Phase 7 plan); migration `migrations/content/0549_bingo.sql` |
| Extractor | none |
| Rows | one at install: the New Year bingo of 2027 (event `christmas`) |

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
| `bingo_event_id` | — | integer | The season; an account's card is kept under it | no | guessed | server: new |
| `event_id` | — | integer | The event while which the bingo runs | yes | guessed | NULL = it waits for none |
| `starts_at`, `ends_at` | — | timestamptz | The bingo's window | yes | guessed | NULL = open on that side |
| `number_max` | — | smallint | The highest number of a card | no | observed | 90: nine columns of ten (the official card) |
| `draw_ticket_price` | — | bigint | Gold of a draw ticket | no | guessed | 1,000,000 at install; not observed |
| `chip_item_id` | — | integer | The chip that registers on this card; the chips of older years do not | no | verified | `docs/phase-9/re-p9-bingo-coupon-register.md` Q3: `IsActiveYearBingoCoupon` is `itemId == 800655000`; a new year changes this row only; approved K311 |
| `background_r`, `_g`, `_b` | `TicketBGColor` | real | The card's colour, one per theme | no | guessed | B1; white at install, the recording does not show it |
| `is_enabled` | — | boolean | A bingo that is off never runs | no | guessed | |

## 3. Keys, constraints, indexes

| Object | Name | Definition |
|---|---|---|
| Primary key | `bingo_event_pkey` | `(bingo_event_id)` |
| Foreign key | `bingo_event_event_id_fkey` | `→ content.event_definition(event_id)` `ON DELETE RESTRICT` |
| Check | `bingo_event_number_max_check` | `number_max BETWEEN 1 AND 90` |
| Check | `bingo_event_draw_ticket_price_check` | `draw_ticket_price > 0` |
| Check | `bingo_event_ends_at_check` | `ends_at > starts_at` |
| Index | `bingo_event_event_id_idx` | `(event_id)` (covers the foreign key, K109) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The loader refuses a wrong row and the server does not start; a bingo whose reward cannot be given does not run | as the daily sign-in (`sign_in_event.md`) |
| 2 | Server-owned; no import touches it | the client ships the window, not the content |
