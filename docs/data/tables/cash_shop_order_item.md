# `game.cash_shop_order_item` — what a web shop order gives, as it was sold

| Field | Value |
|---|---|
| Kind | dynamic (server-written, append-only) |
| Task group | Phase 8, Task 12 (P6 of the Phase 8 plan, G-P4-182) |
| Table status | guessed (ours, as [`cash_shop_order`](cash_shop_order.md)) |
| Approval | 2026-12-22, K234 (2); migration game/0441. `bound_hours`, `is_tradable`, `is_sellable`, `is_bankable` 2026-12-26 (K374 (2), P8-WEB-1); migration game/0560 |
| Extractor | none |
| Rows | one per item and premium of an order; orders that waited at the migration got what their product gave then; the item lines of the orders that waited at game/0560 got the rules of their product's row then (section 2c) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Product rows | [`cash_shop_product_item`](cash_shop_product_item.md), [`cash_shop_product_premium`](cash_shop_product_premium.md) | the values copied at the purchase: of an item its count, uses, hours, `bound_hours`, `is_tradable`, `is_sellable` and `is_bankable` | see there |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `cash_shop_order_id` | — | bigint | the order | — | — | no | guessed | |
| `line` | — | smallint | from 1: the items by number, then the premiums by kind | — | — | no | guessed | |
| `item_id` | — | integer | an item; NULL = a premium | — | — | yes | guessed | |
| `premium_type` | — | smallint | a premium; NULL = an item | — | EPremiumType | yes | guessed | |
| `item_count` | — | integer | how many of the item | — | — | yes | guessed | |
| `use_count` | — | integer | uses each item holds; NULL = the item's own number | — | — | yes | guessed | the plan's `uses`; named like the product's column |
| `duration_hours` | — | integer | the time limit of the item (NULL = none) or the length of the premium | hours | — | yes | guessed | the plan's `hours`; named like the product's column |
| `bound_hours` | — | integer | how long the delivered piece stays bound to its character, from the delivery on; 0 = not bound | hours | — | no (default 0) | guessed | the product's column (K249), copied at the purchase (K374 (2)) |
| `is_tradable` | — | boolean | whether the piece may be traded between players once it is not bound | — | — | no (default true) | guessed | the product's column (K252), copied at the purchase |
| `is_sellable` | — | boolean | whether the piece may ever be sold, by a stall or to an NPC | — | — | no (default true) | guessed | the product's column (K255), copied at the purchase |
| `is_bankable` | — | boolean | whether the piece may lie in the account's bank | — | — | no (default true) | guessed | the product's column (K255), copied at the purchase |

### 2a. Guessed columns

All of them.

### 2b. Not stored

Who may use the product (nation, class, gender, level): judged by the product as it is at the send.

### 2c. The rules of an item (K374 (2), game/0560)

`bound_hours`, `is_tradable`, `is_sellable` and `is_bankable` have the type, nullability, default and checks of the same columns of [`cash_shop_product_item`](cash_shop_product_item.md) (content 0103, 0104, 0105). The purchase copies them from the product's row of the item in its own transaction (`write_lines`); the delivery binds and limits the piece by them, never by the product's row as it is at the delivery. A premium's line has no item and carries the defaults (0, true, true, true).

The fill of game/0560: the item lines of an order that waited then (`delivered_at IS NULL`) got the values of the product's row of the same item as it stood. A line whose item had left the product, and every line of a delivered order, kept the defaults; the delivery never reads a delivered order's lines.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `cash_shop_order_item_pkey` | `(cash_shop_order_id, line)` | |
| Foreign key | `cash_shop_order_item_cash_shop_order_id_fkey` | `→ game.cash_shop_order` `ON DELETE RESTRICT` | |
| Check | `cash_shop_order_item_line_check` | `line > 0` | |
| Check | `cash_shop_order_item_kind_check` | an item with its count, or a premium with its hours | |
| Check | `cash_shop_order_item_bound_hours_check` | `bound_hours >= 0` | as the product's table |
| Check | `cash_shop_order_item_limits_check` | `(is_sellable OR (NOT is_tradable AND bound_hours = 0)) AND (is_bankable OR NOT is_sellable)` | as the product's table: only what a flag of the client can say |
| Check | `cash_shop_order_item_premium_rules_check` | `item_id IS NOT NULL OR (bound_hours = 0 AND is_tradable AND is_sellable AND is_bankable)` | a premium's line has no rules of its own |

No foreign key to `content.item` or `content.premium_type` (the plan named one): the product's own rows have none, and the shop's rows exist before the import.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Written by SQL from the product's rows inside the purchase's transaction | the order and its contents both exist or neither does | R-ARCH-7 |
| 2 | The send does not read the table: the page carries the lines in `HASH`, covered by `SECRET` | no database read in the tick (R-ARCH-1) | [`web-shop.md`](../../phase-4/web-shop.md) section 2 |
| 3 | An item line keeps the rules of the piece (`bound_hours` and the three limits); the delivery uses the order's, not the product's present ones. `HASH` carries them (`,<bound>,<limits>` behind the hours) | a changed product does not change a paid order, nor does a free piece whose item left its premium lose its binding | K374 (2) |

## 5. Open questions

none

## 6. Verification

`crates/ro-db/tests/bank_repo/refused_gift.rs` (`a_changed_product_does_not_change_a_paid_order`, the four rules included; `the_migration_gives_waiting_orders_the_rules_of_their_product`, the fill of game/0560), `panel.rs` (the checks); `ro-game::bank` (`an_order_gives_what_was_sold`, `a_changed_product_still_delivers_by_the_orders_own_rules`, `a_waiting_free_piece_is_delivered_after_its_item_left_the_premium`); `ro_game::cash_shop::contents` (the `HASH` text and its refusals).
