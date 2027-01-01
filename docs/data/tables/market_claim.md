# `game.market_claim` — the My Orders box

> **Approved by the user on 2026-12-22 (K231 (2)); the three columns of a sold entry the same day (K240 (1)).** Phase 6 Tasks 3 and 16b.

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 6, Task 3 |
| Approval | approved 2026-12-22 (K231 (2), K240 (1)) |
| Migration | `migrations/game/0233_market.sql`, `migrations/game/0520_market_claim_sold.sql` (Task 16b) |
| Rows | one per waiting entry |

## 1. Sources

| Source | What it gives |
|---|---|
| SDK struct `OfflineInventorySlot` | item, shop type, time, text |
| client bytecode of the widgets `OfflineStore`, `OflineStoreItemDetails` | a sold entry shows price, pieces, item name and buyer out of `Info` ([`re-market.md`](../../phase-6/re-market.md)) |
| client text `2110DF7F45D40877E3E184BD04C8FB2F` | "First, you need to get the products from the My Orders section." |

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Null | Status |
|---|---|---|---|---|---|
| `market_claim_id` | — | bigint identity | — | no | guessed |
| `character_id` | — | bigint | who may take it | no | guessed |
| `reason` | — | smallint | enum: MarketClaimReason (1 sold, 2 bought, 3 cancelled, 4 expired, 5 clan refund, 6 lucky draw prize, 7 lucky draw refund, 8 recovered, 9 kingdom gift, 10 castle tax); never sent. No check constraint: a new code is catalog and Rust only | no | guessed |
| `item_serial` | `OfflineInventorySlot.IvnItem.SerialNum` | bigint | NULL = gold | yes | verified |
| `gold` | — | bigint | the gold the player gets; 0 = an item | no | guessed |
| `tax` | — | bigint | the tax already taken from a sale, for the economy log | no | guessed |
| `market_listing_id` | — | bigint | the listing it came from; no foreign key, the listing may be gone | yes | guessed |
| `created_at` | — | timestamptz | — | no | guessed |
| `sold_item_id` | `OfflineInventorySlot.IvnItem.ItemNum` | integer | the item that was sold; NULL = not the gold of a sale. No foreign key: only shown | yes | verified |
| `sold_amount` | `OfflineInventorySlot.Info` `CNT` | integer | the pieces sold | yes | verified |
| `partner_name` | `OfflineInventorySlot.Info` `BUY` | text | the name of the other side when the entry was made; on an entry of a sale the buyer | yes | verified |

A guessed column is ours: the client defines nothing for it.

## 3. Keys, constraints, indexes

| Object | Definition |
|---|---|
| `market_claim_pkey` | PRIMARY KEY (market_claim_id) |
| `market_claim_item_serial_key` | UNIQUE (item_serial) |
| `market_claim_character_id_fkey` | FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT |
| `market_claim_item_serial_fkey` | FOREIGN KEY (item_serial) REFERENCES game.item_instance (item_serial) ON DELETE RESTRICT |
| `market_claim_payload_check` | CHECK ( (item_serial IS NOT NULL AND gold = 0 AND tax = 0) OR (item_serial IS NULL AND gold > 0 AND tax >= 0)) |
| `market_claim_sold_check` | `sold_item_id` and `sold_amount` are both NULL, or both set with `sold_amount` > 0, a `partner_name` and no item. `partner_name` alone may stand on every entry: the client's box has a form for an item with a name (`ShopType` 3, "Retrieved item") |
| `market_claim_character_id_idx` | index (character_id) |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | An entry holds one item or gold, and is taken whole or not at all | no part can be paid twice |
| 2 | The item lies in container 101 of its owner | the entry and the slot come and go together |
| 3 | `tax` is added to the columns of the plan | the economy log records what a character carries, so the tax of a sale is logged when the seller takes the money: price and tax as two rows |
| 4 | Goods given to a buy order may join an entry of the same item | 1,000 potions delivered one by one would otherwise need 1,000 of the 256 slots |
| 5 | The refund of a removed clan member waits here too | K227 (1); an entry without a listing, as the lucky draw's (decision 7) |
| 6 | An entry of a sale keeps what was sold and to whom | the listing is gone once it is sold out, and the window shows both; the name is kept as text because the buyer may be renamed or deleted. Task 16b, approved (K240 (1)) |
| 7 | The prizes and refunds of a lucky draw round wait here (reasons 6 and 7), each gold an entry, each item a new item in container 101 with an entry; written by the round's own transaction; an item that finds no free slot waits for the bag in `game.pending_reward` (`guessed`) | K409 (9): officially the Auction House inbox (F19479); Phase 11 WP-D, 2026-12-29; no column change |
| 8 | An item bought back from the item recovery waits here (reason 8 `Recovered`, no listing): the claim's item transaction writes the item into the lowest free slot of container 101 and the entry, with the gold and the recovery row's mark, in one database transaction; the market reads the box again when the instance tells it | official forum F 31073 (observed, 2026-10-29): a recovered item arrives through the Auction House inbox; `recoverable_item.md` decision 3 |
| 9 | Castle tax the leader of the owner clan takes in the castle tax window waits here (reason 10 `CastleTax`, gold, no listing), written in the transaction that takes it from `game.event_state.gold_balance` (`EventStateRepo::withdraw_tax_to_box`); collected it is `ServerEconomyReason::CastleTaxWithdrawn` | P11-104 (RE ed81c7d1b); where the official gold lands is not known: the box as a king's gift (K412 (5)) is `guessed`; no column change |

## 5. Open questions

- What the client's window does with each value of `bFlag` is question R7.

## 6. Verification

`crates/ro-db/tests/market_repo.rs`: `a_sale_moves_goods_and_gold_once`, `a_buy_order_is_filled_and_returned_once`, `timed_goods_end_with_their_listing`. A recovered item: `crates/ro-db/tests/recoverable_item/mod.rs` (Postgres and memory) and `crates/ro-game/tests/social/market.rs` `a_recovered_item_waits_in_the_box_and_is_collected`.
