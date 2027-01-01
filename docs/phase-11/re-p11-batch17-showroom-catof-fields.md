# BATCH17 showroom follow-up — ShopCatOf, product-field parsing, do=info, path segment

**Build:** 2026-12-23. **Method:** per-call BP-kismet parse of `WBP_WingPreview` (ShopCatOf,
OnShopProducts, OnShopInfo, ShopUrl). No debugger. Confidence noted per item.

## 1. ShopCatOf — the value is sent verbatim as `category_id`
`ShopCatOf(tab)` is a compiled boolean/if chain (not a clean int→int table) returning one of the
constants **{ -1, 0, 1, 2, 3, 4, 5, 17, 100, 105, 110, 112, 221, 222, 252 }**, and `ShopFetchPage`
puts that value **verbatim** into the query as **`&category_id=<value>`**. `-1` = all (no filter).

**So from the client it is literally the `category_id` query parameter — the client does not translate
it.** The mix is telling: the small values (0-5, 17) look like category indices, while 252/222/221 (and
100/105/110/112) coincide with web product/group ids, not the web's 16-29 category range. The client
just forwards whatever ShopCatOf returns under `category_id`; **how `api.php` interprets each value
(true category vs a product/group filter) is server-side and cannot be confirmed from the client.**
The exact tab→value pairing is buried in the boolean chain (not cheaply recoverable); the value set
above is authoritative. *(Confidence: value set + "sent as category_id" high; server interpretation
unknown.)*

## 2. OnShopProducts field parsing
Each `results[]` entry is parsed and stored into parallel arrays. OnShopProducts runs **6
`Conv_StringToInt`** conversions, so six fields arrive as **numeric strings parsed to int**;
`formatted_price` is the one kept as a string:
- **`formatted_price`** — **string**, stored verbatim into `ShopPrices` and shown as-is in the price
  label ("… will be taken from your Rise Cash balance."). The client does **not** parse the number; it
  displays the server's pre-formatted text. *(high)*
- **`price_type`** — parsed to **int** (`Conv_StringToInt`), stored in `ShopPriceTypes`: a small numeric
  currency/kind code used to choose the currency path. The UI distinguishes **Rise Cash** vs **Glory**
  (strings "Rise Cash: " and " (Glory)"), so price_type selects cash-vs-glory; the exact integer set
  needs the data/a capture. *(type=int high; value set medium.)*
- **`stock`** — parsed to **int**, stored in `ShopStocks` (remaining count). The **unlimited** sentinel
  is **-1** (the `-1` int const present in OnShopProducts; standard "infinite" marker). *(type high;
  -1=unlimited medium-high.)*
- **`item_id_1`** — the **second game item** the listing grants, parsed to int, stored in
  `ShopItemIds2` (alongside `item_id`→`ShopItemIds`). For a one-item product it is **0** (no second
  item). It is NOT the order id — the order uses the product `id` (`ShopProdIds`); item_id/item_id_1
  are the granted game items shown for preview. *(high)*

## 3. `do=info` reply keys
`OnShopInfo` reads **`type`, `success`, `balance`** (and displays "Rise Cash: " + balance). So
`do=info` is the **account/balance fetch** — reply `{ type, success, balance }` (balance = the player's
Rise Cash), the same `balance` that `OnShopOrder` updates after a purchase. *(high)*

## 4. The numeric path segment `/<n>/`
In `ShopUrl()` the `Conv_IntToString(<int>)` that forms the `/<n>/` path segment is fed from
**`K2Node_DynamicCast_AsMMOInstance`** — i.e. an int read off the **MMOInstance (the game
GameInstance)**. So `<n>` is a server/shop id held on `MMOInstance`, resolved at runtime (a live read
of the MMOInstance field gives the concrete number). Full base:
`GetURLToBrowserByType(<urlType>)` + `/<MMOInstance int>/` + `api.php?session_key=<MySessionKey>&
user_id=<MyUserId>&do=<action>`. *(source=MMOInstance high; the literal number is runtime/live.)*

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
