# `game.account_bingo_ticket` — the bingo card of an account in one season

Mapping: [`../mapping/account_bingo_ticket.toml`](../mapping/account_bingo_ticket.toml). The bingo: [`bingo_event`](bingo_event.md), [`bingo_reward`](bingo_reward.md), [`bingo_number_source`](bingo_number_source.md), [`account_bingo_ticket`](account_bingo_ticket.md), [`account_bingo_number`](account_bingo_number.md), [`account_bingo_row`](account_bingo_row.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7, Task 29 (K309 (1)) |
| Table status | guessed |
| Approval | approved 2026-12-24 (K309 (1); QUESTIONS-NOON item 18, rows P7a–P7c and P8a–P8b of the Phase 7 plan); migration `migrations/game/0543_account_bingo.sql` |
| Extractor | none |
| Rows | none at install; one per account and season from its first chip on |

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
| `bingo_ticket_id` | — | bigint | Identity | no | guessed | server: new |
| `account_id` | — | bigint | Owner: the card is the account's | no | verified | B5 |
| `bingo_event_id` | — | integer | The season | no | guessed | |
| `status` | `Status` | smallint | 1 = the card is drawn | no | guessed | a row exists from then on |
| `draw_tickets` | `DrawTicket` | integer | Draw tickets bought, one per completed row | no | verified (count, B2); the rule is guessed | |
| `created_at` | — | timestamptz | When the first chip stored the card | no | guessed | |

## 3. Keys, constraints, indexes

| Object | Name | Definition |
|---|---|---|
| Primary key | `account_bingo_ticket_pkey` | `(bingo_ticket_id)` |
| Unique | `account_bingo_ticket_account_id_bingo_event_id_key` | `(account_id, bingo_event_id)`: one card per account and season; of two first chips at one moment the second waits here and is refused |
| Foreign keys | `account_bingo_ticket_account_id_fkey`, `_bingo_event_id_fkey` | `→ game.account`, `→ content.bingo_event`, `ON DELETE RESTRICT` |
| Checks | `account_bingo_ticket_status_check`, `_draw_tickets_check` | `status = 1`, `draw_tickets >= 0` |
| Index | `account_bingo_ticket_bingo_event_id_idx` | `(bingo_event_id)` (covers the foreign key, K109) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Written only by the item transaction that carries the step (`ro_db::BingoWrite`), with a condition on what the server read; the character save never touches it (K171) | a chip never without its mark, a reward never twice, a ticket never without its gold |
| 2 | The card is stored by its first chip, not by the window: until then the window shows the card drawn from a seed of the account and the season, the one the first chip stores (`guessed`) | a look writes nothing |
