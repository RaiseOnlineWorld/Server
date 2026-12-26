# `game.lucky_draw_round` — a round of the lucky draw: when its sale ended, how it ended and the random source of its draw

Mapping: [`../mapping/lucky_draw_round.toml`](../mapping/lucky_draw_round.toml). Rules and tests: the pure parts of Phase 7 Task 30a.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 30a |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (new, beside P10); migration game/0351_lucky_draw.sql |
| Extractor | none |
| Rows | one per round |
| Depends on | game.event_run, content.lucky_draw |

## 1. Sources

### 1a. Base sources (Rise)

None: the table is our own.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_run_id` | — | bigint | key; the occurrence (foreign key); the client sees it as `id` | — | — | no | guessed | server: new |
| `lucky_draw_id` | — | integer | the kind of draw (foreign key) | — | — | no | guessed | server: new |
| `sales_closed_at` | — | timestamptz | end of the sale; from here on no ticket is written | — | — | yes | guessed | server: new |
| `finished_at` | — | timestamptz | drawn or paid back | — | — | yes | guessed | server: new |
| `result` | — | text | 'drawn', 'too_few_players' or 'stopped'; set together with finished_at | — | — | yes | guessed | server: new |
| `draw_method` | — | smallint | number of the calculation (`ro_game::fair_draw::DRAW_METHOD`); only for a draw | — | — | yes | guessed | server: new |
| `draw_seed` | — | bytea | the 32 random bytes of the draw; only for a draw | — | — | yes | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_run_id` | server: new |
| `lucky_draw_id` | server: new |
| `sales_closed_at` | server: new |
| `finished_at` | server: new |
| `result` | server: new |
| `draw_method` | server: new |
| `draw_seed` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `lucky_draw_round_pkey` | `(event_run_id)` | |
| Foreign key | `lucky_draw_round_event_run_id_fkey` | `(event_run_id)` -> `game.event_run(event_run_id)` ON DELETE RESTRICT | |
| Foreign key | `lucky_draw_round_lucky_draw_id_fkey` | `(lucky_draw_id)` -> `content.lucky_draw(lucky_draw_id)` ON DELETE RESTRICT | |
| Check | `lucky_draw_round_result_check` | `result IN ('drawn', 'too_few_players', 'stopped')` | |
| Check | `lucky_draw_round_finish_check` | `(finished_at IS NULL) = (result IS NULL) AND (finished_at IS NULL OR sales_closed_at IS NOT NULL)` | |
| Check | `lucky_draw_round_draw_check` | `(result IS NOT DISTINCT FROM 'drawn') = (draw_seed IS NOT NULL) AND (draw_seed IS NULL) = (draw_method IS NULL)` | |
| Check | `lucky_draw_round_draw_seed_check` | `octet_length(draw_seed) = 32` | |
| Index | `lucky_draw_round_lucky_draw_id_idx` | `(lucky_draw_id)` | covers the foreign key (K109) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A table of its own | without it nothing says which draw a round is after its schedule changed, nothing separates "sale over" from "drawn", and a past draw cannot be checked | design |
| 2 | The seed is drawn and stored with the result, not before | a seed that lies in the database during the sale tells its reader who will win | design |
| 3 | How a ticket is safe | (1) The payment reads the round `FOR SHARE` and writes the ticket only while `sales_closed_at` is NULL; else the whole payment is refused. (2) The end of the sale sets `sales_closed_at`, which waits for payments under way. (3) The tickets are read after that. (4) Winners and prizes, or refunds, are stored in one transaction with `finished_at`, on the condition `finished_at IS NULL`. A stop between any two steps is taken up at the boot | Phase 7 plan, anti-dupe rules |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
