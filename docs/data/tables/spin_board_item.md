# `content.spin_board_item` — what lies on a wheel, with the weight of each field

Mapping: [`../mapping/spin_board_item.toml`](../mapping/spin_board_item.toml). Rules and tests: the pure parts of Phase 7 Task 28.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7 Task 28 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K244 (4)) (P6); migration content/0335_spin_board.sql |
| Extractor | none |
| Rows | 47: the three client wheels of 11 fields and the 14 fields of wheel 5 (K247 (2)), migration content/0543. The publisher names twelve rewards; the enhancer is one of them in three strengths. Its chances are guessed |
| Depends on | content.spin_board_group |

## 1. Sources

### 1a. Base sources (Rise)

SDK SpinBoardEvent item list.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `group_type` | — | smallint | the wheel (foreign key) | — | — | no | guessed | server: new |
| `item_number` | — | smallint | place on the wheel, from 1 | — | — | no | guessed | server: new |
| `item_id` | `ItemNum` | integer | item, or the pseudo item of an amount (gold, experience, points) | — | — | no | verified | SDK SpinBoardEvent, asset SpinGroupInfo |
| `item_count` | `Amount` | integer | pieces, or the amount of a pseudo item | — | — | no | verified | SDK SpinBoardEvent, asset SpinGroupInfo |
| `duration` | `Duration` | integer | `Duration` of the created item; NULL = as its item row says | — | — | yes | guessed | the asset holds 1 in every field; what 1 means for armour is not known, so the seed leaves it NULL |
| `drop_weight` | `Droprate` | integer | weight of the draw; the chance is weight / sum of the wheel | — | — | no | guessed | value verified (1000 in every field); that it is a weight is guessed |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `group_type` | server: new |
| `item_number` | server: new |
| `duration` | the asset holds 1 in every field; what 1 means for armour is not known, so the seed leaves it NULL |
| `drop_weight` | value verified (1000 in every field); that it is a weight is guessed |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `spin_board_item_pkey` | `(group_type, item_number)` | |
| Foreign key | `spin_board_item_group_type_fkey` | `(group_type)` -> `content.spin_board_group(group_type)` ON DELETE RESTRICT | |
| Check | `spin_board_item_item_number_check` | `item_number > 0` | |
| Check | `spin_board_item_item_count_check` | `item_count > 0` | |
| Check | `spin_board_item_duration_check` | `duration >= 0` | |
| Check | `spin_board_item_drop_weight_check` | `drop_weight > 0` | |
| Checked reference | none (no database key) | `item_id` -> `content.item(item_id)`: no foreign key, because `content.item` is imported and empty when the migration seeds the rows (ruling P70); the loader checks every item | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Relative weights | the weights need not add up to 10,000; nothing is lost and no field "gives nothing" | design |

## 5. Open questions

none

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
