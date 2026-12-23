# `content.cash_shop_product_image` — the pictures of a cash shop product

Mapping: [`../mapping/cash_shop_product_image.toml`](../mapping/cash_shop_product_image.toml). Parent: [`cash_shop_product`](cash_shop_product.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 4, Task 25 |
| Table status | observed |
| Approval | approved 2026-12-20 (K196; `_approvals.md`); migration content 0054 (0055 changes no row of it) |
| Extractor | none |
| Rows | 774: 449 different files |

**File names only.** The pictures belong to the publisher and never enter the repository (K196 (3)).

## 1. Sources

The official web shop as served on 2026-12-20; see [`cash_shop_product.md`](cash_shop_product.md) section 1. HDKO: none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `cash_shop_product_id` | — | integer | the product | — | — | no | observed |
| `sort_order` | — | integer | place of the picture; 0 = the main picture | — | — | no | observed |
| `file_name` | — | text | last part of the picture's address | — | — | no | observed |

### 2a. Guessed columns

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `cash_shop_product_image_pkey` | `(cash_shop_product_id, sort_order)` | |
| Unique | `cash_shop_product_image_cash_shop_product_id_file_name_key` | `(cash_shop_product_id, file_name)` | a picture once per product; several products may share one |
| Foreign key | `cash_shop_product_image_cash_shop_product_id_fkey` | → `content.cash_shop_product` `ON DELETE RESTRICT` | |
| Check | `cash_shop_product_image_sort_order_check` | `sort_order >= 0` | |
| Check | `cash_shop_product_image_file_name_check` | letters, digits, `.`, `_`, `-`; no dot at the start | a name is never a path |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The file name without its folder | all 449 names are different, so the folder adds nothing |

## 5. Open questions

| # | Question | Blocks |
|---|---|---|
| 1 | Where the web shop keeps the files, and whether they may be shown | the web shop |

## 6. Verification

As [`cash_shop_product.md`](cash_shop_product.md) section 6.
