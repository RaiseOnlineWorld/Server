# `content.cash_shop_product` — the products of the cash shop

Mapping: [`../mapping/cash_shop_product.toml`](../mapping/cash_shop_product.toml). Its children: [`cash_shop_product_category`](cash_shop_product_category.md) (pages), [`cash_shop_product_image`](cash_shop_product_image.md) (pictures), [`cash_shop_product_item`](cash_shop_product_item.md) and [`cash_shop_product_premium`](cash_shop_product_premium.md) (what a purchase gives). Overview: [`docs/phase-4/cash-shop.md`](../../phase-4/cash-shop.md).

| Field | Value |
|---|---|
| Kind | server_owned (an import never touches it; an operator changes prices and stock) |
| Task group | Phase 4, Task 25 |
| Table status | observed |
| Approval | approved 2026-12-20 (K196; `_approvals.md`); migrations content 0054, and 0055 for the products of K200; `is_giftable`: 2026-12-22, K212, migration content/0057; the official ban list: content/1015 (K411 (17)) |
| Extractor | none |
| Rows | 373: every product of the official shop on 2026-12-20; 371 on sale (548 Watcher since content 0292, G-P8-71), 2 not |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official web shop | its product lists as served without a login on 2026-12-20 (local copy `docs/research/shop/`, git-ignored): the full list, the list of every page, and the lists of the filters nation, class and gender | every column | observed |
| Our data file | [`data/cash-shop/products.json`](../../../data/cash-shop/products.json) | the same without pictures and without a piece of the site; **the source of truth of the rows** | — |

**How the rows are made.** `tools/cash-shop/link.py` builds the data file from the local copy and the client's items; `tools/cash-shop/generate.py` writes the rows of the migration from the data file (`--check` compares). The test compares every row with the data file again.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `cash_shop_product_id` | — | integer | product number | — | — | no | observed | the shop's own number, 10 to 548 with gaps |
| `name` | — | text | name as the shop shows it | — | — | no | observed | not unique: the same product can be sold for two currencies |
| `description` | — | text | the shop's details, one line per line feed | — | — | no | observed | 4 products have Turkish text; kept as it is |
| `price` | — | bigint | price in `currency` | — | — | no | observed | N-16 |
| `currency` | — | smallint | what the price is paid in | — | CashShopCurrency | no | observed | section 4, decision 1 |
| `old_price` | — | bigint | the struck-through price of a discount | — | — | yes | observed | NULL in all rows: no product had a discount |
| `stock` | — | integer | pieces left; 0 = sold out, NULL = unlimited | — | — | yes | observed | "Stok: 100 Adet" is 100, "Stok: Tükendi" is 0; 26 products |
| `duration_days` | — | integer | how long the product lasts; NULL = the shop names no limit | days | — | yes | observed | "Lasts 30 days.", "[30 Days]", "for 1 month"; 305 products, all 30. A scroll's effect ("for 1 hour") and a buying limit ("every 7 days") are not durations |
| `nation` | — | integer | nation that can use it; NULL = any | — | Nation | yes | observed | "LUNASKAR [MAGE]"; section 4, decision 2 |
| `class` | — | integer | class that can use it; NULL = any | — | ClassType | yes | observed | the same line; section 4, decision 2 |
| `gender` | — | smallint | gender that can use it; NULL = any | — | ECharacterGender | yes | observed | "(Male)" or "(Female)" in the name |
| `required_level` | — | integer | "Required level"; NULL = not named | — | — | yes | observed | 1, 50, 55, 60 and 70 |
| `is_on_sale` | — | boolean | the shop offers it | — | — | no | verified | K196 (2): false while a row of the product is not certain; default false |
| `sort_order` | — | integer | place in the shop's full list, from 0 | — | — | no | observed | the 55 Glory Shop products are not in the shop's full list; they follow it |
| `is_giftable` | — | boolean | it can be given as a gift | — | — | no | observed | false for 315 and 486, whose text says "Eşya hediye edilemez." (this item cannot be given); since content/1015 also for the premiums 285, 304-307, 329, Magic Puppet 265, Power Up 334 and Redemption Scroll 321, the official Turkish list of 2023-01 (forum F 16524, K411 (17)). Every other product can be given (K212's rule); only products sold for Cash are offered as gifts (section 4, decision 7) |

### 2a. Guessed columns

None. The numbers of `CashShopCurrency` are ours.

### 2b. Source values not stored

| Source value | Reason |
|---|---|
| the shop's product type (`goldbar`, `acp`, `new_premium`, `spin`) | it repeats the currency and the kind of the product |
| picture addresses | only the file names are kept (`cash_shop_product_image`) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `cash_shop_product_pkey` | `(cash_shop_product_id)` | 373 rows, 373 numbers |
| Check | `cash_shop_product_cash_shop_product_id_check` | `> 0` | |
| Check | `cash_shop_product_name_check` | not blank | |
| Check | `cash_shop_product_price_check` | `price > 0` | a free product is no purchase |
| Check | `cash_shop_product_old_price_check` | `old_price > price` | else it is no discount |
| Check | `cash_shop_product_stock_check` | `stock >= 0` | |
| Check | `cash_shop_product_duration_days_check` | `duration_days > 0` | no limit is NULL |
| Check | `cash_shop_product_required_level_check` | `required_level > 0` | none is NULL |
| Check | `cash_shop_product_sort_order_check` | `sort_order >= 0` | |

The enum columns have no check (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Currency 1 Rise Cash (318 products), 2 Action Point (26), 3 Coin (29) | the shop's own three words. **That Coin is the gold of the game is an inference:** the shop's internal word is `goldbar`, the prices (5 to 300 million) have the size of gold prices, and the client calls its gold "Coin" in item names; no purchase was observed | K196 |
| 2 | **Nation and class hold the game's numbers, not the shop's.** The shop's filters say nation 1 Protean, 2 Lunaskar and class 3 Priest, 4 Mage; the game says `Nation` 1 KARUS (Lunaskar), 2 ELMORAD (Protean) and `ClassType` 3 mage, 4 priest. Gender is the same in both | the server compares these columns with a character. A web shop that copies the official page addresses must translate | client enums |
| 3 | The restriction line and the name were compared with the shop's filter lists of nation, class and gender for all 373 products: **no disagreement** | — | `link.py` stops on one |
| 4 | Sold out and not on sale are different: four sold-out products have stock 0 | K196 (2) | K196 |
| 5 | An applied migration is never changed (R-DATA-3): a new price goes into the running database, a correction of a link into a new migration. content/0055 is the first: it rewrites the 21 products of K200 (`tools/cash-shop/generate.py` writes it; 0054 is frozen) | — | R-DATA-3 |
| 6 | **The text of 427 Rhino Armor (Male) (Defense) is ours:** the shop gave it "Hp Bonus : 300"; it is the text of 428 Rhino Armor (Female) (Defense) now | K200 (3) | K200 |
| 7 | A gift needs `is_giftable` **and** the currency Rise Cash; the server checks both | the shop's cart and the user's answer know Cash products only | K212 |

## 5. Open questions

All of them are for the web shop, which has its own approval (K196 (3)).

| # | Question | Blocks |
|---|---|---|
| 1 | **Balance and orders** do not exist: Rise Cash and Action Points per account, the order with its state, and that `stock` is lowered in the same transaction as the payment | every purchase |
| 2 | **Buying limits** stand only in the text: the two Plus potions "Can be bought for once" and "You can buy every 7 days" (which contradict each other); a column would be needed | the 4 Plus potion products |
| 3 | **Binding** stands only in the text: "cannot be traded", "Trade available after 48h", "Merchant available after 168h". Which item flag and which waiting time a bought item gets is open | every delivery |
| 4 | Is Coin the gold of one character, and of which one? | the 29 Coin products |
| 5 | How Action Points are earned and where they are kept | the 26 Action Point products |
| 6 | A reward that is no item: Elite Premium also gives 350 Rise Cash | that reward; it needs the balance |

## 6. Verification

`tools/ro-import/tests/group_cash_shop.rs` (heavy, real snapshot): every row against the data file, the counts, the pages, every item number and premium kind, race, class and gender of the costumes against the items, nothing guessed on sale, every column against its mapping, one refused insert per constraint, and a second import that changes nothing (an operator's change stays).
