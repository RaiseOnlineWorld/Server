# `content.sign_in_reward` — the gifts of a daily sign-in event

Mapping: [`../mapping/sign_in_reward.toml`](../mapping/sign_in_reward.toml). Parent: [`sign_in_event`](sign_in_event.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7, Task 27 (K217) |
| Table status | observed |
| Approval | approved 2026-12-22 (K244 (4)) (P4 of the Phase 7 plan); migration `migrations/content/0320_sign_in.sql` |
| Extractor | none |
| Rows | 28, the list of the official session of 2026-12-04 (K217 (2)) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Capture | `tests/golden/2026-12-04/udp-bunches.jsonl` rows 44 to 47, listed in [`sign-in-rewards.csv`](../../phase-7/sign-in-rewards.csv) | the 28 gifts in order, with item, `Amount`, `Duration`, `ExpirationTime` | observed |
| Client code | `docs/phase-7/re-daily.md` 7-30 with its addendum | `RewardID` is the index from 0; `ExpirationTime` below 10,000,000 is minutes after the receipt | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `sign_in_event_id` | — | integer | The event | — | — | no | guessed | server: new |
| `reward_index` | — | smallint | Place in the list, from 0; the client sends it as `RewardID` | — | — | no | observed | day = index + 1 |
| `item_id` | `ItemNum` | integer | The item | — | — | no | observed | |
| `item_count` | `Amount` | integer | Pieces of a stack; 1 for an item that does not stack | — | — | no | observed | 1 in every row |
| `duration` | `Duration` | integer | What the created item holds: uses of a scroll or potion, hours of a pet, mount or dance | — | — | no | observed | Magic Puppet: 1 is one piece, whose hours come from `content.item` when it is used (K217 (5)) |
| `unused_expiry_minutes` | `ExpirationTime` | integer | The item disappears this long after it was received; NULL = never | min | — | yes | observed | 1440 to 43200 |

### 2a. Guessed columns

`sign_in_event_id`.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `bFlag` | 0 in all 28 rows. A gift is not tradable all the same, as the official text says: the server refuses every item with an expiry in a trade and in a sale |
| `SlotNumber`, `SerialNum`, `RemainingRentalTime`, the runes | -1, 0, 0 and empty in all 28 rows |
| `ObtainTime`, `ObtainableTime` | 0 in all 28 rows; the client does not read them |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `sign_in_reward_pkey` | `(sign_in_event_id, reward_index)` | one gift per place |
| Foreign key | `sign_in_reward_sign_in_event_id_fkey` | `→ content.sign_in_event(sign_in_event_id)` `ON DELETE RESTRICT` | |
| Check | `sign_in_reward_reward_index_check` | `reward_index >= 0` | |
| Check | `sign_in_reward_item_count_check` | `item_count > 0` | |
| Check | `sign_in_reward_duration_check` | `duration >= 0` | |
| Check | `sign_in_reward_unused_expiry_minutes_check` | `unused_expiry_minutes > 0` | |

`item_id` has no foreign key: `content.item` is imported and empty when the migration seeds the rows (ruling P70). The mapping lists it as a checked reference.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The list is the same for every class, though gift 11 is a Rogue costume | no proof of a list per class; the client shows what it gets | G-P7-15 |
| 2 | The places must count 0, 1, 2 ... without a gap; the server does not start otherwise | the gifts after a gap would never come | server: new |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Does the official list depend on the class? | nothing | a capture of a character of another class (G-P7-15) |

## 6. Verification

`ro-import::sign_in_tables`, `ro-content::phase7_events_real` (the rows equal the CSV, every item can be given), `ro-game::sign_in_golden` (the record built from them equals the captured one bit for bit).
