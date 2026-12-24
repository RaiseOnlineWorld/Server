# `content.cash_shop_product_category` — the pages of the cash shop that list a product

Mapping: [`../mapping/cash_shop_product_category.toml`](../mapping/cash_shop_product_category.toml). Parent: [`cash_shop_product`](cash_shop_product.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 4, Task 25 |
| Table status | observed |
| Approval | approved 2026-12-20 (K196; `_approvals.md`); migration content 0054 (0055 changes no row of it); content 0181 adds the column of popular products (user, 2026-12-23) |
| Extractor | none |
| Rows | 470 |

## 1. Sources

The product lists of the official web shop as served on 2026-12-20, one per page; see [`cash_shop_product.md`](cash_shop_product.md) section 1. HDKO: none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `cash_shop_product_id` | — | integer | the product | — | — | no | observed |
| `category` | — | smallint | the page | — | CashShopCategory | no | observed |
| `sort_order` | — | integer | place in the page's own list, from 0 | — | — | no | observed |

### 2a. Guessed columns

None. The numbers of `CashShopCategory` are ours.

### 2b. Rows

| `category` | Page | Products | On sale | Not on sale |
|---|---|---:|---:|---:|
| 1 | popular | 99 | 99 | 0 |
| 2 | costumes | 155 | 155 | 0 |
| 3 | pets | 7 | 7 | 0 |
| 4 | mounts | 15 | 15 | 0 |
| 5 | cosmetics | 80 | 80 | 0 |
| 6 | glory-shop | 55 | 53 | 2 |
| 7 | general | 49 | 49 | 0 |
| 8, 9, 10 | bundles, discounts, rewards | 0 | 0 | 0 |
| 11 | the column "Popüler Ürünler" beside every page (content/0181) | 10 | 10 | 0 |
| — | on no page | 2 | 1 | 1 |

- A product can be on several pages: 89 are on "popular" and one more.
- **On no page:** 331 Scroll of Valor (Rise Cash) and 548 Watcher. The shop's full list has them, its pages do not.
- The page "favourites" of the shop belongs to the visitor's account and has no products of its own.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `cash_shop_product_category_pkey` | `(cash_shop_product_id, category)` | N-6 |
| Foreign key | `cash_shop_product_category_cash_shop_product_id_fkey` | → `content.cash_shop_product` `ON DELETE RESTRICT` | |
| Check | `cash_shop_product_category_sort_order_check` | `sort_order >= 0` | |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Each page has its own order | six of the seven pages list their products in another order than the full list |
| 2 | Pages 8 to 10 are members of the enum although they are empty | the shop has them; an operator can fill them |
| 3 | The column of popular products is category 11, `sort_order` its place | the official column shows the same ten products (385, 329, 315, 307, 306, 305, 304, 287, 44, 14, in this order) on every saved page of 2026-12-19 and 2026-12-20; they are not the first ten of the page Popular |

## 5. Open questions

None.

## 6. Verification

As [`cash_shop_product.md`](cash_shop_product.md) section 6.
