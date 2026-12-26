# `game.cash_shop_order` — the purchases of the web shop

The orders of our in-game web shop (K203, Phase 4 Task 28). Overview: [`docs/phase-4/web-shop.md`](../../phase-4/web-shop.md). The products: [`cash_shop_product`](cash_shop_product.md) and its children.

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 4, Task 28 |
| Table status | guessed (Rise has no server-side order struct; the official shop's own order list is not visible to us) |
| Approval | 2026-12-21, K203 (2) and K204 (2), (4) (`_approvals.md`); migration game/0051. The gift columns: 2026-12-22, K212; migration game/0052. `refused_at` (Phase 8 Task 12): 2026-12-22, K240 (2); migration game/0442 |
| Extractor | none |
| Rows | none at install; one row per committed purchase, waiting in the orders box until it is sent into the game |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official web shop | the page scripts of the local copy (`docs/research/shop/design/pages/*.html`, git-ignored): `create_order` posts `{id, quantity, type}` to `ajax.php?action=create_order` and shows `{message, type}`; `get_user_info` reads `{balance, total_item, cart_qty, premium}`; an "orders" box lists purchases | that a purchase is a row the shop keeps per account, and what the page needs back | observed |
| Decision | K203 (2), K204: account, character, product, price, currency, time; the payment and the order row are one transaction; the order waits in the orders box and is sent into the game from there (K204 (4)) | the columns | — |
| Client bridge | `docs/phase-4/re-premium.md` B9 deep pass: the page posts `OnInterfaceEvent(Name, Data)`; the client calls `ServerSendWebShop(ID, HASH, SECRET)` with the fields of `Data` | how an order is sent | verified |
| Enum | `catalog/enums/server/economy.toml`: `CashShopCurrency` | the currency numbers | guessed (ours) |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `cash_shop_order_id` | — | bigint | order number | — | — | no | guessed | `GENERATED ALWAYS AS IDENTITY` |
| `account_id` | — | bigint | the account that paid | — | — | no | guessed | FK `game.account`; Rise Cash is the account's (K203 (1)) |
| `character_id` | — | bigint | the character that bought and received the product | — | — | no | guessed | FK `game.character`; the session's character in the game (the shop's page is opened from the game) |
| `cash_shop_product_id` | — | integer | the product | — | — | no | guessed | FK `content.cash_shop_product` |
| `price` | — | bigint | what was paid, in `currency` | — | — | no | guessed | the product's price at the purchase; a later price change does not change the row |
| `currency` | — | smallint | what was paid with | — | CashShopCurrency | no | guessed | 1 Rise Cash (the account), 2 Action Point (the character), 3 Coin (the character's gold) |
| `ordered_at` | — | timestamptz | server time of the purchase | — | — | no | guessed | injected clock (R-ARCH-8) |
| `delivered_at` | — | timestamptz | server time the order was sent into the game; NULL = it waits in the orders box | — | — | yes | guessed | K204 (4); set by the delivery's item transaction with a conditional update (`WHERE delivered_at IS NULL`), so an order is delivered once |
| `delivered_character_id` | — | bigint | the character that received it | — | — | yes | guessed | FK `game.character`; any character of the box's account that sends it (decision 6) |
| `recipient_account_id` | — | bigint | a gift: the account whose orders box holds the order; NULL = the buyer's own order | — | — | yes | guessed | FK `game.account`; never the buyer's account (decision 7) |
| `recipient_character_id` | — | bigint | a gift: the character the buyer named | — | — | yes | guessed | FK `game.character`; stored by number, so a rename changes nothing |
| `gift_message` | — | text | a gift: the buyer's message; NULL = none | — | — | yes | guessed | 1 to 200 characters (K212) |
| `refused_at` | — | timestamptz | a gift: when its recipient refused it and the buyer got the Cash back; NULL = not refused | — | — | yes | guessed | **proposed**; K223 (2) (decision 9) |
| `gifted_at` | — | timestamptz | a gift: when it was given away; NULL = no gift | — | — | yes | guessed | the purchase's time for a product bought as a gift (K256) |
| `premium_order_id` | — | bigint | a free piece of a premium: the order of the premium it came with; NULL = a bought product | — | — | yes | guessed | K256 (3), decision 10 |
| `reward_item_id` | — | integer | a free piece of a premium: its item, a `content.cash_shop_product_item` row of the product | — | — | yes | guessed | FK `content.item`; with `premium_order_id` or not at all |

### 2a. Guessed columns

All of them: the table is ours.

### 2b. Source values not stored

| Source value | Reason |
|---|---|
| `quantity` of `create_order` and of a cart line | every piece is an order of its own (decision 2) |
| the cart (`action=cart`) | kept in server memory only (decision 8) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `cash_shop_order_pkey` | `(cash_shop_order_id)` | identity never repeats |
| Foreign key | `cash_shop_order_account_id_fkey` | `→ game.account(account_id)` `ON DELETE RESTRICT` | accounts are never deleted |
| Foreign key | `cash_shop_order_character_id_fkey` | `→ game.character(character_id)` `ON DELETE RESTRICT` | |
| Foreign key | `cash_shop_order_cash_shop_product_id_fkey` | `→ content.cash_shop_product(cash_shop_product_id)` `ON DELETE RESTRICT` | R-DATA-2: no cascade from content |
| Check | `cash_shop_order_price_check` | `price > 0`, or 0 for a free piece of a premium | `content.cash_shop_product.price > 0` |
| Check | `cash_shop_order_currency_check` | `currency IN (1, 2, 3)` | the three `CashShopCurrency` values (a closed set the server writes; unlike content enums, N-19) |
| Check | `cash_shop_order_delivered_check` | `(delivered_at IS NULL) = (delivered_character_id IS NULL)` | both or neither |
| Foreign key | `cash_shop_order_delivered_character_id_fkey` | `→ game.character(character_id)` `ON DELETE RESTRICT` | |
| Foreign key | `cash_shop_order_recipient_account_id_fkey` | `→ game.account(account_id)` `ON DELETE RESTRICT` | |
| Foreign key | `cash_shop_order_recipient_character_id_fkey` | `→ game.character(character_id)` `ON DELETE RESTRICT` | |
| Check | `cash_shop_order_recipient_check` | both recipient columns or neither; the recipient's account is not the buyer's | a gift to oneself is a purchase |
| Check | `cash_shop_order_gift_message_check` | only with a recipient; 1 to 200 characters | K212 |
| Check | `cash_shop_order_refused_check` | only a gift, and never one that was delivered | K223 (2) |
| Check | `cash_shop_order_reward_check` | `premium_order_id` and `reward_item_id` both or neither; then price 0 | K256 (3) |
| Check | `cash_shop_order_gifted_at_check` | only with a recipient | |
| Foreign key | `cash_shop_order_premium_order_id_fkey` | `→ game.cash_shop_order(cash_shop_order_id)` `ON DELETE RESTRICT` | |
| Foreign key | `cash_shop_order_reward_item_id_fkey` | `→ content.item(item_id)` `ON DELETE RESTRICT` | |
| Unique index | `cash_shop_order_premium_order_id_reward_item_id_key` | `(premium_order_id, reward_item_id)` | a premium brings each piece once |
| Index | `cash_shop_order_reward_item_id_idx` | `(reward_item_id)` | the foreign key |
| Index | `cash_shop_order_recipient_account_id_idx` | `(recipient_account_id, ordered_at)` | the gifts in an orders box |
| Index | `cash_shop_order_recipient_character_id_idx` | `(recipient_character_id)` | the foreign key |
| Index | `cash_shop_order_delivered_character_id_idx` | `(delivered_character_id)` | the foreign key |
| Index | `cash_shop_order_account_id_ordered_at_idx` | `(account_id, ordered_at)` | the shop's history of an account, newest first |
| Index | `cash_shop_order_character_id_idx` | `(character_id)` | the foreign key (`0011_fk_indexes`) |
| Index | `cash_shop_order_cash_shop_product_id_idx` | `(cash_shop_product_id)` | the foreign key |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The payment, the order row and the stock are written in **one database transaction**; the delivery is a second one: an Exchange of the item core (`item::txn`) that gives the items and premiums and marks the order delivered | K203 (2), K204 (4); spec 11.4 | K204 |
| 2 | One piece of one product per order. A cart is one database transaction (all or nothing) that writes one order per piece | the orders box sends orders one by one, so token, delivery and history stay the same for every order | K212, replacing "no cart, no gifts" of K204 (2) |
| 3 | The orders box is the site's, like the official shop's: the client has no mailbox; a waiting order is sent from the page through the client (`ServerSendWebShop(ID, HASH, SECRET)`, B9). No room in the bag: the send is refused and the order waits | K204 (4) |
| 4 | `stock` of the product is lowered in the same transaction (`UPDATE … SET stock = stock - 1 WHERE stock > 0`; NULL is unlimited) | `cash_shop_product.md` open question 1 | K196 |
| 5 | Every currency change also writes its economy log row (`economy_log` kinds 3 and 4, [`economy_log.md`](economy_log.md)) | K203 (1) | K203 |
| 6 | Any character of the account in the game may send a waiting order; the product's nation, class, gender and level are checked against the buyer at the purchase and against the receiver at the send | the box belongs to the account, like the balance | K204 |
| 7 | **A gift** is paid by the buyer (`account_id`, `character_id`) and belongs to the recipient's account: the orders box and the delivery use `COALESCE(recipient_account_id, account_id)`. The buyer names a living character of another account that is not closed; the product's nation, class, gender and level are checked against it before the payment, and it is checked again inside the transaction. Deleted later, the gift stays with the account | K212 | K212 |
| 8 | The cart is no table: it is lost at a server restart | K171, K212 | K212 |
| 9 | **A waiting order may be given away** (the official shop's way): one update sets the three gift columns `WHERE recipient_account_id IS NULL AND delivered_at IS NULL`, so it excludes a delivery and a second gift. Price, buyer and `ordered_at` stay | the date is `gifted_at` since game/0093 | K212 |
| 10 | **Each free piece of a premium is an order of its own** at price 0, written in the purchase's transaction and named on the page "Premium Rewards - …" as on the official shop. The premium's order delivers the premium only, a piece's order that item with the flags and the binding of its own row. So a full inventory holds back one piece and never the rest | the user's decision; the official list shows them so | K256 (3) |
| 11 | A premium is given away with its waiting pieces, in one transaction, and only while none of them was sent; a piece alone is not given (`guessed`) | half a premium in two accounts helps nobody | K256; the refusal ours |
| 12 | Premiums that waited before game/0093 got their pieces by migration game/0094; sent ones did not | nothing paid may be lost | — |
| 13 | A costume's two items stay one order | the official shop lists a costume as one entry | observed |
| 14 | **A waiting gift can be refused** by its recipient: the order is closed, the price goes back to the buyer and a Cash row (reason `CashShopGift`, a gain) names the order, in one transaction. `delivered_at IS NULL AND refused_at IS NULL` is the condition of the refusal and of the send, so one of them wins. The stock of a limited product does not come back (guessed). At most 20 gifts of one account wait for another | K223 (2) | K223 |
| 15 | What an order gives stands in [`cash_shop_order_item`](cash_shop_order_item.md), copied at the purchase: each order its own (a premium's order its premiums, a free piece its item, any other order every item of its product) | a changed product must not change a paid order (G-P4-182) | K234 (2) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Answered (`docs/phase-4/web-shop.md` section 8): `ClinetSendWebShop` carries `{ID}\|{text}\|{code}`; our page says it and also asks the server | – | – |

## 6. Verification

`crates/ro-db/tests/` (db): a purchase writes the row, the balance and the stock in one transaction; a refused purchase writes none of them; one refused insert per constraint; a cart and a gift all or nothing, two carts at once, the stock, a recipient deleted in between.
