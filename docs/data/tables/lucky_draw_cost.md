# `content.lucky_draw_cost` — what one ticket costs: gold and items together

**How the lines pay** (K410 (5), RE E8, 2026-12-29): the lines are entry options, and a ticket is paid by exactly
**one** of them: the gold line, or one item line (the user from official play; F17418, 6 Apr 2023). The client's
`join` names the chosen option (`items: [{type, item_id, quantity}]`, RE E8); the server pays with it when the draw
lists it for one ticket, and refuses it otherwise (`TicketPrice::lists`, `TicketPrice::option`). A request that names
none pays only in a draw with a single option. The ticket keeps what was taken, so a refund gives back exactly that.

Mapping: [`../mapping/lucky_draw_cost.toml`](../mapping/lucky_draw_cost.toml). Rules and tests: the pure parts of Phase 7 Task 30a.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7 Task 30a |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P9); migration content/0336_lucky_draw.sql |
| Extractor | none |
| Rows | 5 (K247 (1)), migration content/0543 |
| Depends on | content.lucky_draw |

## 1. Sources

### 1a. Base sources (Rise)

clan socket record of December 2026 (`requirements`).

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `lucky_draw_id` | — | integer | the draw (foreign key) | — | — | no | guessed | server: new |
| `line_number` | — | smallint | number of the line, from 1 | — | — | no | guessed | server: new |
| `item_id` | `item_id` | integer | item; 900000000 (Coin) = gold | — | — | no | observed | clan socket record |
| `item_count` | `quantity` | bigint | pieces, or the gold | — | — | no | observed | clan socket record |
| `row_status` | — | text | status of the row's values: `verified`, `observed` or `guessed`; observed for the recorded 21:00 price, guessed for the other hours | — | — | no | verified | P9-490, content/0564 |
| `row_basis` | — | text | source of the row's values, and which of them are guessed | — | — | no | verified | P9-490, content/0564 |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `lucky_draw_id` | server: new |
| `line_number` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `lucky_draw_cost_pkey` | `(lucky_draw_id, line_number)` | |
| Unique | `lucky_draw_cost_lucky_draw_id_item_id_key` | `(lucky_draw_id, item_id)` | |
| Foreign key | `lucky_draw_cost_lucky_draw_id_fkey` | `(lucky_draw_id)` -> `content.lucky_draw(lucky_draw_id)` ON DELETE RESTRICT | |
| Check | `lucky_draw_cost_line_number_check` | `line_number > 0` | |
| Check | `lucky_draw_cost_item_count_check` | `item_count > 0` | |
| Check | `lucky_draw_cost_row_status_check` | `row_status` verified, observed or guessed, and `row_basis` not empty | no value without a source (R-PROTO-10, P9-490) |
| Checked reference | none (no database key) | `item_id` -> `content.item(item_id)`: checked by the loader (ruling P70) | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Every line is asked for | three recorded draws let the player choose one of 3 to 17 items for one line; that needs one more column and is left out until a draw of ours wants it | clan socket record |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
