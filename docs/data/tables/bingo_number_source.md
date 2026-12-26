# `content.bingo_number_source` — which monsters drop the chips of a bingo

Mapping: [`../mapping/bingo_number_source.toml`](../mapping/bingo_number_source.toml). The bingo: [`bingo_event`](bingo_event.md), [`bingo_reward`](bingo_reward.md), [`bingo_number_source`](bingo_number_source.md), [`account_bingo_ticket`](account_bingo_ticket.md), [`account_bingo_number`](account_bingo_number.md), [`account_bingo_row`](account_bingo_row.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7, Task 29 (K309 (1)) |
| Table status | guessed |
| Approval | approved 2026-12-24 (K309 (1); QUESTIONS-NOON item 18, rows P7a–P7c and P8a–P8b of the Phase 7 plan); migration `migrations/content/0549_bingo.sql` |
| Extractor | none |
| Rows | none: the chips drop from the Snowman (recording of 2026-12-22), whose chance is not measured |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `BingoEventTicketGenerateResultInfo`, `BingoEventRowData`, `BingoEventRowNumberInfo` | the card the client shows | verified (`docs/phase-7/re-daily.md` 7-23) |
| RE | `docs/phase-9/re-p9-bingo-task29.md` B1–B7 | colour, draw tickets, times, row rewards, one card per account and season | verified |
| Recording | the official card of 2026-12-22 (`docs/phase-7/new-year-official-20261222.md` section 3) | the three rewards | observed |

No HDKO counterpart (K40).

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `bingo_event_id` | — | integer | The season | no | guessed |
| `npc_template_id` | — | integer | The monster | no | guessed |
| `chance_percent` | — | smallint | Percent of its kills that drop a chip | no | guessed |
| `farm_premium_chance_percent` | — | smallint | The same with a farm premium | no | guessed |

## 3. Keys, constraints, indexes

| Object | Name | Definition |
|---|---|---|
| Primary key | `bingo_number_source_pkey` | `(bingo_event_id, npc_template_id)` |
| Foreign key | `bingo_number_source_bingo_event_id_fkey` | `→ content.bingo_event(bingo_event_id)` `ON DELETE RESTRICT` |
| Check | `bingo_number_source_chance_check` | both chances `BETWEEN 0 AND 100` |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Not read yet: no drop uses it | the chips drop through the monsters' own drop lists until a chance is measured |
