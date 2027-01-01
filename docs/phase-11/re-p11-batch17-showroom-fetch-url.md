# BATCH17 follow-up — showroom ShopFetch list query + ShopUrl() base

**Build:** 2026-12-23. **Method:** per-call BP-kismet arg parse of `WBP_WingPreview`
(`ShopUrl`, `ShopFetchPage`, `ShopFetchInfo`, `ShopCatOf`, `OnShopProducts`). No debugger.

## ShopUrl() — the base is config-driven, not a constant
`ShopUrl()` assembles the URL at runtime; the host is **not a literal in the widget**:

`GetURLToBrowserByType(<urlType>)` + `"/"` + `Conv_IntToString(<int>)` + `"/api.php?session_key="` +
`<session_key>` + `"&user_id="` + `<user_id>` + `"&do="` + `<action>`

- **Base/host:** returned by **`GetURLToBrowserByType(<urlType>)`** — a config/URL-type lookup (the
  web-shop host), so the actual domain is **not baked into WBP_WingPreview**; it comes from the
  client's browser-URL config table at runtime (a live read or that config gives the exact host).
- A numeric path segment (`Conv_IntToString(<int>)`, e.g. a server/shop id) sits between host and
  `api.php`.
- Fixed query spine: `api.php?session_key=<MySessionKey>&user_id=<user_id>&do=<action>`. `session_key`
  is the auth/session proof; `do` selects the action.

## ShopFetch — the product-list query
`ShopFetchPage` builds the list query:

`…&do=products&limit=200&page=<page>&category_id=<category>`

- **`do=products`** — the list action (`do=info` via `ShopFetchInfo` for the catalog meta).
- **`limit=200`** — page size requested (200 products per page).
- **`page=<page>`** — the page index.
- **`category_id=<category>`** — the category filter; `-1` = all. `ShopCatOf` maps the UI tabs to the
  category ids (constants seen: 252, 222, 221, 17, 100, 105, 112, 110, 0..5, −1 = all).

## List reply — `OnShopProducts`
`{ type, success, results: [ { item_id, item_id_1, id, formatted_price, price_type, category_id,
stock } ], page_count }`.
- The client checks HTTP **200** and the `success` flag, then iterates `results` by length (storing
  `id`→`ShopProdIds`, `item_id`→`ShopItemIds`, `item_id_1`→`ShopItemIds2`, price→`ShopPrices`,
  `price_type`→`ShopPriceTypes`, `category_id`→`ShopCats`, `stock`→`ShopStocks`).
- **Paging key = `page_count`** (total pages); the client walks `page` from the first page up to
  `page_count`. (`limit=200` is the per-page request size; the grid shows a page of that set.)

## Answer
- **ShopFetch list query:** GET `…/api.php?session_key=<sk>&user_id=<uid>&do=products&limit=200&
  page=<n>&category_id=<cat>` (`-1` = all categories); reply `{type, success, results[], page_count}`,
  paged by `page_count`, page size `limit=200`.
- **ShopUrl() base:** sourced from `GetURLToBrowserByType(<urlType>)` (config URL-type lookup) + a
  numeric path segment + `/api.php?...` — i.e. a **config value, not a hardcoded constant**; the exact
  host needs the browser-URL config or a live read.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
