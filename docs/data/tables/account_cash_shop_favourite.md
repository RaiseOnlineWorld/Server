# `game.account_cash_shop_favourite` — the web shop products an account marked with a heart

The favourites of our web shop (K256 (4)), as the hearts and the page "Favourites" of the official shop. Overview: [`docs/phase-4/shop-reference.md`](../../phase-4/shop-reference.md).

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 4, Task 28 |
| Table status | guessed (the official shop's own table is not visible to us) |
| Approval | 2026-12-23, K256 (4) (`_approvals.md`); migration game/0093 |
| Extractor | none |
| Rows | none at install; one row per heart |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official web shop | the page scripts of the local copy (`docs/research/shop/design/pages/*.html`, git-ignored): a click on a heart posts the product and gets `is_added` back; the page "favourites" belongs to the login | that the mark is kept per account and product | observed |

HDKO: none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `account_id` | — | bigint | the account | — | — | no | guessed |
| `cash_shop_product_id` | — | integer | the product | — | — | no | guessed |
| `added_at` | — | timestamptz | server time of the mark (injected clock) | — | — | no | guessed |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `account_cash_shop_favourite_pkey` | `(account_id, cash_shop_product_id)` | one heart per product |
| Foreign key | `account_cash_shop_favourite_account_id_fkey` | `→ game.account(account_id)` `ON DELETE RESTRICT` | |
| Foreign key | `account_cash_shop_favourite_cash_shop_product_id_fkey` | `→ content.cash_shop_product(cash_shop_product_id)` `ON DELETE RESTRICT` | R-DATA-2 |
| Index | `account_cash_shop_favourite_cash_shop_product_id_idx` | `(cash_shop_product_id)` | the foreign key |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The page names the state it wants, not "the other one" | a double click or a second tab changes nothing | ours |
| 2 | A product that left the sale keeps its heart and is not listed | it may come back | ours |

## 5. Verification

`crates/ro-db/tests/bank_repo/shop_box.rs`: marked once, taken away, per account, an unknown product refused.
