# `game.pending_reward` — rewards a character was promised and does not hold yet

Mapping: [`../mapping/pending_reward.toml`](../mapping/pending_reward.toml). The claim beside it: [character_event_reward.md](character_event_reward.md).

> P1 of the Phase 7 plan; approved with `held_until` (K240 (1)). Phase 7 Task 7; migration `migrations/game/0360_pending_reward.sql`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 7 Task 7 |
| Table status | guessed (our design) |
| Approval | approved 2026-12-22 (K240 (1)) |
| Extractor | none |
| Rows | written by the server: one per line of a reward that did not go straight into the bag; marked delivered, not deleted; only a held reward whose player did not come back is taken away with its claim |
| Depends on | game.character |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client | `docs/phase-4/web-shop.md` | the client has no mailbox; its gift windows only show event rewards | verified |
| SDK | `InventorySlotInfo` | duration, rental time, expiration time and flag of an item | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `pending_reward_id` | — | bigint | Surrogate key (identity) | — | — | no | guessed | server: new |
| `character_id` | — | bigint | Who gets it (foreign key to game.character) | — | — | no | guessed | server: new |
| `source_kind` | — | text | What it is for: 'event_room' (the end of a room), 'event_run' (an occurrence without rooms), 'lucky_draw', 'lucky_draw_refund', 'ranking', 'bingo', 'collection_race' or 'entry_key' (the key of an entry that was not used) | — | — | no | guessed | server: new |
| `source_id` | — | bigint | The number of that thing: event_room_run_id for 'event_room' and 'entry_key', event_run_id for 'event_run' and the lucky draw, ranking_period_id for 'ranking' | — | — | no | guessed | server: new |
| `line_number` | — | smallint | The line of the reward, from 1 | — | — | no | guessed | server: new |
| `item_id` | — | integer | Item of the line (content.item, checked when it is delivered, no database key); NULL for an amount | — | — | yes | guessed | server: new |
| `item_count` | — | integer | Pieces; never more than one slot holds | — | — | yes | guessed | server: new |
| `item_duration` | `Duration` | integer | Duration the created item gets | — | — | yes | guessed | Rise field, our use |
| `remaining_rental_time` | `RemainingRentalTime` | integer | Rental time the created item gets, as the reward row holds it | — | — | yes | guessed | Rise field, our use |
| `expiration_time` | `ExpirationTime` | integer | 0 = never, below 10,000,000 = minutes after the delivery, else Unix seconds | — | — | yes | guessed | Rise field, our use |
| `item_flag` | `bFlag` | smallint | Binding and trade restriction the created item gets | — | ItemFlag | yes | guessed | Rise field, our use |
| `gold` | — | bigint | Gold of the line | — | — | yes | guessed | server: new |
| `experience` | — | bigint | Experience of the line | — | — | yes | guessed | server: new |
| `loyalty` | — | bigint | Battle points of the line; they raise the total and the season's points | — | — | yes | guessed | server: new |
| `action_points` | — | bigint | Action points of the line | — | — | yes | guessed | server: new |
| `created_at` | — | timestamptz | When the reward was written, together with its claim | — | — | no | guessed | server: new |
| `delivered_at` | — | timestamptz | When the character got it; NULL = waits | — | — | yes | guessed | server: new |
| `held_until` | — | timestamptz | The player lost its connection at the end of the room and has until then to come back; NULL = free. A held line is not delivered | — | — | yes | guessed | server: new |

### 2a. Guessed columns

All: the table is ours.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `pending_reward_pkey` | `(pending_reward_id)` | |
| Unique | `pending_reward_source_line_key` | `(character_id, source_kind, source_id, line_number)` | one reward is written once; `character_id` first covers the foreign key (K109) |
| Foreign key | `pending_reward_character_id_fkey` | -> `game.character(character_id)` ON DELETE RESTRICT | |
| Check | `pending_reward_source_kind_check` | one of the eight texts | |
| Check | `pending_reward_line_number_check` | `line_number >= 1` | |
| Check | `pending_reward_content_check` | exactly one of `item_id`, `gold`, `experience`, `loyalty`, `action_points` is set | one line gives one thing |
| Check | `pending_reward_item_shape_check` | the six item columns are set together or not at all | |
| Check | `pending_reward_item_check` | pieces above 0, no negative duration or time, a flag of one byte | |
| Check | `pending_reward_amount_check` | every amount above 0, action points within `integer` | |
| Check | `pending_reward_delivered_at_check` | `delivered_at >= created_at` | |
| Check | `pending_reward_held_until_check` | later than `created_at`, and never on a delivered line | |
| Index | `pending_reward_character_id_waiting_idx` | `(character_id) WHERE delivered_at IS NULL` | the question at every entry |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A reward has one key, whichever way it is paid. For events that is the row of `character_event_reward`, for the other sources the first line here together with the owner's own table | the server's own write and the player's item transaction could otherwise both pay | Phase 7 plan, rule 1 |
| 2 | An item, gold and action points are marked delivered in the item transaction that gives them; the update asks for `delivered_at IS NULL` and the whole transaction is refused when one row is missing | a second delivery finds nothing | rule 6 |
| 3 | Experience and battle points are given in memory, and the next save that holds them marks the row in its own transaction. The save names only rows whose value it writes: battle points not while a purchase of them waits, experience not where the stored awake level is another one | the save writes both as absolute numbers, so nothing else may write them | rule 5 |
| 4 | An awakening marks the experience rows given before it | it writes the experience counter as a number that holds them; a crash before the next save would give them twice | Task 7 |
| 5 | Every line fits one slot: 20,000 pieces are three lines, two swords are two | a reward larger than the free slots can be delivered bit by bit | Task 7 |
| 6 | The item, its binding and its times are copied, not looked up again. A time in minutes starts with the delivery | a later import, or a change of level, class or nation, changes nothing that was promised | Task 7 |
| 7 | No database key to `content.item` | the end of a room must not fail for everybody because one item left the content. The delivery refuses such a line and logs it; it stays here for the operator | Task 7 |
| 8 | Rows are marked, never deleted | the unique key must refuse the same reward later too | rule 1 |
| 9 | What a late player would get is written with the end of the room, held for 60 seconds. Back in time: the hold goes with the room record. Too late, or the place given up: lines and claim go with the record. The boot frees everything that is held, because then the server was the reason | a crash within the minute must not cost the reward, which is chosen at the end and could not be worked out again | K226 (3), K240 (1) |

**Logout, crash, misuse:** a line waits as long as it takes. A client cannot ask for it or name it.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Whether the official server lets a reward wait at a full bag | nothing | the recording of the official game (K220 (2)) |

## 6. Verification

- **Constraints:** `ro-db::event_rooms` (`rewards.rs`), one refused insert per check.
- **Paid once, delivered once:** the same module, in both orders and by several sessions at once; `ro-game::item_services` (`rewards.rs`) for the player's side.
