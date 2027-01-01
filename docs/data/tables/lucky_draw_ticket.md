# `game.lucky_draw_ticket` — the tickets of a player in a round, what was paid, and what became of them

Mapping: [`../mapping/lucky_draw_ticket.toml`](../mapping/lucky_draw_ticket.toml). Rules and tests: the pure parts of Phase 7 Task 30a.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 30a |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P10); migration game/0351_lucky_draw.sql; `winning_group` replaced by `winning_groups` in game/0975 (Phase 11 WP-D, 2026-12-29: several prizes per player, official): approved 2026-12-29 (K410 (3)) |
| Extractor | none |
| Rows | one per player and round |
| Depends on | game.lucky_draw_round, game.character |

## 1. Sources

### 1a. Base sources (Rise)

None: the table is our own.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_run_id` | — | bigint | the round (foreign key) | — | — | no | guessed | server: new |
| `character_id` | — | bigint | the player (foreign key) | — | — | no | guessed | server: new |
| `ticket_count` | — | smallint | tickets in the draw, free ones included; it only grows | — | — | no | guessed | server: new |
| `paid_gold` | — | bigint | gold paid for all of them | — | — | no | guessed | server: new |
| `paid_items` | — | jsonb | items paid for all of them: `{"<item id>": pieces}` | — | — | no | guessed | server: new |
| `winning_groups` | — | jsonb | the prizes that were won: `[<group_number>, ...]`, 1 = drawn first, at most one per ticket; `[]` = none (game 0975) | — | — | no | guessed | server: new |
| `refunded_at` | — | timestamptz | when the price was paid back | — | — | yes | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_run_id` | server: new |
| `character_id` | server: new |
| `ticket_count` | server: new |
| `paid_gold` | server: new |
| `paid_items` | server: new |
| `winning_groups` | server: new |
| `refunded_at` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `lucky_draw_ticket_pkey` | `(event_run_id, character_id)` | |
| Foreign key | `lucky_draw_ticket_event_run_id_fkey` | `(event_run_id)` -> `game.lucky_draw_round(event_run_id)` ON DELETE RESTRICT | |
| Foreign key | `lucky_draw_ticket_character_id_fkey` | `(character_id)` -> `game.character(character_id)` ON DELETE RESTRICT | |
| Check | `lucky_draw_ticket_ticket_count_check` | `ticket_count > 0` | |
| Check | `lucky_draw_ticket_paid_gold_check` | `paid_gold >= 0` | |
| Check | `lucky_draw_ticket_paid_items_check` | `jsonb_typeof(paid_items) = 'object'` | |
| Check | `lucky_draw_ticket_winning_groups_check` | `jsonb_typeof(winning_groups) = 'array' AND jsonb_array_length(winning_groups) <= ticket_count AND NOT jsonb_path_exists(winning_groups, '$[*] ? (@.type() != "number" \|\| @ < 1)')` | one prize per ticket at most (game 0975) |
| Check | `lucky_draw_ticket_outcome_check` | `jsonb_array_length(winning_groups) = 0 OR refunded_at IS NULL` | (game 0975) |
| Index | `lucky_draw_ticket_character_id_idx` | `(character_id)` | covers the foreign key (K109) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One prize, one winner | the unique rule on round and prize refuses a second winner, the primary key a second prize of one player | design |
| 2 | What was paid is kept | a refund gives back exactly this, also after the price changed; a free ticket adds nothing here | Phase 7 plan P10 |
| 3 | A ticket takes only plain pieces | a refund creates new pieces by number and count; pieces that are bound, sealed, rented or have an expiry are refused as payment, or a called-off draw would turn them into free ones | design |
| 4 | The limit holds in the write | the ticket row is raised on the condition that the sum stays within the draw's limit | design |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
