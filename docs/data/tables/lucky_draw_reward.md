# `content.lucky_draw_reward` — the prizes of a draw; a group is one prize for one winner

Mapping: [`../mapping/lucky_draw_reward.toml`](../mapping/lucky_draw_reward.toml). Rules and tests: the pure parts of Phase 7 Task 30a.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7 Task 30a |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P9); migration content/0336_lucky_draw.sql |
| Extractor | none |
| Rows | 120: 10, 30, 70 and 10 prizes of one Nyra Container (K247 (1)), migration content/0543 |
| Depends on | content.lucky_draw |

## 1. Sources

### 1a. Base sources (Rise)

clan socket record of December 2026 (`rewards`).

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `lucky_draw_id` | — | integer | the draw (foreign key) | — | — | no | guessed | server: new |
| `group_number` | — | smallint | the prize, 1 = drawn first, without a gap | — | — | no | guessed | server: new |
| `line_number` | — | smallint | number of the line within the prize, from 1 | — | — | no | guessed | server: new |
| `item_id` | `ITEM_ID` | integer | item; 900000000 (Coin) = gold | — | — | no | observed | clan socket record |
| `item_count` | `COUNT` | integer | pieces, or the gold | — | — | no | observed | clan socket record |
| `row_status` | — | text | status of the row's values: `verified`, `observed` or `guessed`; observed for the 70 recorded 21:00 prizes, guessed for the other hours (10 and 30 prizes) | — | — | no | verified | P9-490, content/0564 |
| `row_basis` | — | text | source of the row's values, and which of them are guessed | — | — | no | verified | P9-490, content/0564 |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `lucky_draw_id` | server: new |
| `group_number` | server: new |
| `line_number` | server: new |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `lucky_draw_reward_pkey` | `(lucky_draw_id, group_number, line_number)` | |
| Foreign key | `lucky_draw_reward_lucky_draw_id_fkey` | `(lucky_draw_id)` -> `content.lucky_draw(lucky_draw_id)` ON DELETE RESTRICT | |
| Check | `lucky_draw_reward_group_number_check` | `group_number > 0` | |
| Check | `lucky_draw_reward_line_number_check` | `line_number > 0` | |
| Check | `lucky_draw_reward_item_count_check` | `item_count > 0` | |
| Check | `lucky_draw_reward_row_status_check` | `row_status` verified, observed or guessed, and `row_basis` not empty | no value without a source (R-PROTO-10, P9-490) |
| Checked reference | none (no database key) | `item_id` -> `content.item(item_id)`: checked by the loader (ruling P70) | |

## 4. Decisions

none

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
