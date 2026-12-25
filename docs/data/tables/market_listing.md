# `game.market_listing` — goods on sale and buy orders

> **Approved by the user on 2026-12-22 (K231 (2)).** Phase 6 Task 3 (plan `docs/superpowers/plans/2026-12-22-phase-6-social.md`, "Tables proposed").

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2)) |
| Migration | `migrations/game/0233_market.sql` |
| Rows | one per line or order |

## 1. Sources

| Source | What it gives |
|---|---|
| SDK struct `PazarSlotInfo` | price and item |
| enum `EPazarOpType` | 2 sale, 3 purchase |
| client window `BuyingPazar` | 20 lines; an order may ask for runes |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `market_listing_id` | — | bigint | drawn by the server, never given twice | no | guessed |
| `character_id` | — | bigint | the seller or the buyer that waits | no | guessed |
| `kind` | `PazarType` | smallint | enum: EPazarOpType; 2 a sale, 3 a buy order | no | verified |
| `stall_character_id` | — | bigint | the hired stall the line lies in; NULL = an order of the marketplace | yes | guessed |
| `item_id` | `PazarSlotInfo.Items.ItemNum` | integer | — | no | verified |
| `unit_price` | `PazarSlotInfo.Price` | bigint | gold for one piece | no | verified |
| `amount_left` | `PazarSlotInfo.Items.Amount` | integer | pieces still open | no | verified |
| `item_serial` | `PazarSlotInfo.Items.SerialNum` | bigint | the item on sale; NULL = a buy order | yes | verified |
| `escrow_gold` | — | bigint | the gold a buy order holds | no | guessed |
| `listed_at` | — | timestamptz | — | no | guessed |
| `expires_at` | — | timestamptz | NULL = no end of its own | yes | guessed |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `market_listing_pkey` | PRIMARY KEY (market_listing_id) |
| `market_listing_item_serial_key` | UNIQUE (item_serial) |
| `market_listing_character_id_fkey` | FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `market_listing_stall_character_id_fkey` | FOREIGN KEY (stall_character_id) REFERENCES game.market_stall (character_id) ON DELETE RESTRICT |
| `market_listing_item_id_fkey` | FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT |
| `market_listing_item_serial_fkey` | FOREIGN KEY (item_serial) REFERENCES game.item_instance (item_serial) ON DELETE RESTRICT |
| `market_listing_market_listing_id_check` | CHECK (market_listing_id > 0) |
| `market_listing_stall_check` | CHECK (stall_character_id = character_id) |
| `market_listing_amount_check` | CHECK (amount_left > 0 AND unit_price > 0) |
| `market_listing_payload_check` | CHECK ( (kind = 2 AND item_serial IS NOT NULL AND escrow_gold = 0) OR (kind = 3 AND item_serial IS NULL AND escrow_gold = unit_price * amount_left)) |
| `market_listing_kind_item_id_idx` | index (kind, item_id) |
| `market_listing_character_id_idx` | index (character_id) |
| `market_listing_stall_character_id_idx` | index (stall_character_id) |
| `market_listing_item_id_idx` | index (item_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The goods lie in container 100 of their seller (`inventory_slot.md` section 7) | an item has one place, always; the serial registry and the deferred key keep holding |
| 2 | A buy order holds its gold in `escrow_gold` = price × open pieces | the gold leaves the buyer when the order is made; the check ties it to the row |
| 3 | `market_listing_id` is drawn by the server like an item serial, no identity | a buy order has no item that would refuse a second write; its number does |
| 4 | A listing is deleted with its last piece | what is stored is what is open; the history is in `game.economy_log` |
| 5 | `rune_filter` of the plan is left out | the client lets a buyer ask for runes, but how an order matches is not known (R-PROTO-1) |
| 6 | `stall_character_id` tells a line of a merchant from an order of the marketplace | `EPazarOpType` has one value for both |

## 5. Open questions

- Runes a buy order asks for: which goods match (question for the RE session).

## 6. Verification

`crates/ro-db/tests/market_repo.rs`: the sum of all gold and pieces is constant minus the tax after every step; `two_buyers_race_for_the_last_piece`, `buyer_and_cancel_race`.
