# The cash shop's products

The official web shop was read completely on 2026-12-20, without a login: **373 products**, all pages, all three currencies. They are in the database (K196, K199, K200), not in this file.

| What | Where |
|---|---|
| The products | [`cash_shop_product`](../data/tables/cash_shop_product.md) |
| The pages that list them | [`cash_shop_product_category`](../data/tables/cash_shop_product_category.md) |
| Their pictures (file names) | [`cash_shop_product_image`](../data/tables/cash_shop_product_image.md) |
| The items a purchase gives, how they were found, **and the 3 products that are not on sale** | [`cash_shop_product_item`](../data/tables/cash_shop_product_item.md) |
| The premiums a purchase gives | [`cash_shop_product_premium`](../data/tables/cash_shop_product_premium.md) |
| The rows as a readable file, their source of truth | [`data/cash-shop/products.json`](../../data/cash-shop/products.json) |
| How the rows are made | `tools/cash-shop/link.py`, then `tools/cash-shop/generate.py` |
| Values of the premiums | [premium-research.md](premium-research.md) |

The list of 2026-12-19 that stood here (162 entries from search results, a fan site and 23 official products; with `cash-shop.json`) is replaced: it was incomplete, and several of its prices were old. It is in the git history.

## The shop

- **Pages:** popular, costumes, pets, mounts, cosmetics, glory-shop, general; bundles, discounts and rewards were empty; favourites belongs to the visitor.
- **Filters:** nation 1 Protean, 2 Lunaskar; class 1 Warrior, 2 Rogue, 3 Priest, 4 Mage; gender 1 male, 2 female. **Nation and class are numbered differently in the game** (`cash_shop_product.md` section 4).
- **Currencies:** Rise Cash (318 products), Action Point (26), Coin (29). The Glory Shop sells for the last two.
- **Not products of the shop:** the packages that sell Rise Cash for money. They are sold by resellers and are not entered.

## Reading the site again

- The site refuses nobody. An earlier note here said that it answers WebFetch with 404. That was our own server: the hosts file of the PC sends the shop's name to 127.0.0.1. Ask the real address (`curl --resolve`).
- The local copy is `docs/research/shop/` (git-ignored; its README says how it was made). Pictures, page texts and design are the publisher's and never enter the repository (K196 (3)).
- After a new copy, `link.py` builds the data file again and stops at every product whose item it does not find. The migration is applied by then: new products need a new one (R-DATA-3).

## What the web shop still needs

Balance, orders and the purchase have their own approval (K196 (3)). What these tables leave open for them: [`cash_shop_product.md` section 5](../data/tables/cash_shop_product.md#5-open-questions).
