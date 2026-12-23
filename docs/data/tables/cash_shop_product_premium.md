# `content.cash_shop_product_premium` — the premiums a purchase gives

Mapping: [`../mapping/cash_shop_product_premium.toml`](../mapping/cash_shop_product_premium.toml). Parent: [`cash_shop_product`](cash_shop_product.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 4, Task 25 |
| Table status | guessed (Craft's 720 hours; the other rows are better, `row_status`) |
| Approval | approved 2026-12-20 (K199; `_approvals.md`); migration content 0054 (0055 rewrites the two Craft rows unchanged) |
| Extractor | none |
| Rows | 15, of 11 products |

A premium product gives the premium itself (K199 (1)), an entry of [`game.account_premium`](account_premium.md), not an item.

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official web shop | the 11 premium products of 2026-12-20 | kind and rewards; **no duration** | observed |
| Client items | `content.item` 810410100 Elite, 810416100 Farm, 810416200 Battle, 810416300 XP, 810416400 Complete: `duration` 720 | 720 hours | verified |
| User | K199 | 720 hours for every premium; Complete gives Farm, XP and Battle | — |

HDKO: none. More on the kinds: [`docs/phase-4/premium-research.md`](../../phase-4/premium-research.md).

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `cash_shop_product_id` | — | integer | the product | — | — | no | observed |
| `premium_type` | — | smallint | the kind of premium, a `content.premium_type` row | — | EPremiumType | no | `row_status` |
| `duration_hours` | — | integer | how long it lasts, added to what the account has left of it | hours | — | no | `row_status` |
| `row_status` | — | text | `verified`, `observed` or `guessed` | — | — | no | — |
| `row_basis` | — | text | where the row comes from | — | — | no | — |

### 2a. Rows

| Products (Rise Cash, Action Point) | `premium_type` | Hours | `row_status` | Why |
|---|---|---:|---|---|
| 285 Elite | 1 | 720 | verified | name and client item |
| 304, 504 Farm | 3 | 720 | verified | name and client item |
| 306, 506 XP | 4 | 720 | verified | name and client item |
| 305, 505 Battle | 5 | 720 | verified | name and client item |
| 307, 508 Complete | 3, 4 and 5 | 720 each | observed | "You can switch between Farm, Battle and XP Premium"; what an official purchase writes was not seen |
| 329, 507 Craft | 6 | 720 | guessed | approved by K199, but no source names it: the client has no Craft item |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `cash_shop_product_premium_pkey` | `(cash_shop_product_id, premium_type)` | K199 |
| Foreign key | `cash_shop_product_premium_cash_shop_product_id_fkey` | → `content.cash_shop_product` `ON DELETE RESTRICT` | |
| Checked reference (no key) | none on the kind | → `content.premium_type(premium_type)`, 0 expected violations | ruling P70: `content.premium_type` is imported, so it is empty when the migration seeds these rows |
| Check | `cash_shop_product_premium_premium_type_check` | `BETWEEN 1 AND 255` | as `account_premium`; 0 is "no premium" |
| Check | `cash_shop_product_premium_duration_hours_check` | `duration_hours > 0` | |
| Check | `cash_shop_product_premium_row_status_check`, `..._row_basis_check` | the three words; not blank | no value without a source (R-PROTO-10) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The extra rewards of a premium are rows of [`cash_shop_product_item`](cash_shop_product_item.md) | they are items | K196 |
| 2 | Both Craft products give the mount Tekir for 30 days as an item, and are on sale; the 720 hours of the premium stay `guessed` | the user's decision | K200 (2) |

## 5. Open questions

| # | Question | Blocks |
|---|---|---|
| 1 | ~~Which mount does Craft Premium give?~~ **Decided (K200 (2)):** Tekir | — |
| 2 | Elite also gives 350 Rise Cash; there is no balance yet (`cash_shop_product.md` section 5) | that reward |
| 3 | Complete has its own auction house limit (15), which no premium kind has | nothing; `premium-research.md` section 4 |
| 4 | A purchase while the owner is in the game must go through the game, not into the table (`account_premium.md` section 5, question 1) | the web shop |

## 6. Verification

As [`cash_shop_product.md`](cash_shop_product.md) section 6; the test pins the kinds and hours of all 11 products.
