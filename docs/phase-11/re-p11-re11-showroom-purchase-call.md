# RE-1.1 — Showroom purchase (H > Trade > View): the call and the HP-or-defence choice

**Build:** 2026-12-23 (live client 3794). **Method:** offline BP kismet of `WBP_WingPreview`
(cue4parse-export, usmap Ingame_1701). No client.

## Question

Which client call buys from the showroom (H > Trade > View, F 31203) and carries the HP-or-defence
choice of wing/costume — and is it in build 2026-12-23?

## Finding

The showroom window is **`WBP_WingPreview`** (`MMO/Blueprints/UserInterface/WingPreview/`), present
in the 2026-12-23 paks (categories: Wings/Cloaks/Costumes/Mattas/Mounts/Pets; preview + store).

### The purchase call is an HTTP web-shop "order", not a game RPC

- `BuyConfirm` builds an **HTTP request** concatenating `order&id=<product_id>` + `&quantity=1`
  (string literals `"order&id="`, `"&quantity=1"`; shows "Processing…/İşleniyor…"). It is a web
  store call (via the shop URL / `LoadURL`), **not** a socket.io `Emit` or a UDP/TCP game RPC —
  there is no `Emit`/`Server*` in the whole buy path.
- `OnShopOrder` parses the HTTP reply: reads `type`/`message`, `success`, `balance` → updates the
  "Rise Cash: " text; outcomes "Purchase complete" / "Purchase failed" /
  "The store did not answer (HTTP …)". So the store is paid in **Rise Cash** over HTTP.
- `OnShopProducts` fills the catalogue from HTTP `results[]`: each product carries
  **`item_id`, `item_id_1`**, `id`, `formatted_price`, `price_type`, `category_id`, `stock`
  (stored in `ShopItemIds` / `ShopItemIds2` / `ShopPriceTypes`). `ShopFetch` pulls the pages.

### The HP-or-defence choice = which of two product ids is ordered

Each showroom product exposes **two item ids** — `item_id` and `item_id_1` — held in
`ShopItemIds` and `ShopItemIds2`. These are the two stat variants (HP bonus vs Defence bonus;
UI labels "HP Bonus"/"HP Bonusu" and "Defense Bonus"/"Defans Bonusu"). The buy buttons
**`BuyVarHp` / `BuyVarDef`** (and `BuyVar2Hp`/`BuyVar2Def` for the second/bulk slot) call
`BuyPickVar` → set `BuyVar` (`VarBase` selects `ShopItemIds` vs `ShopItemIds2`). `BuyConfirm` then
orders `id=<the chosen variant's product id>`.

So the HP-vs-defence choice is **encoded as which product id is ordered**, not as a separate
"bonus type" parameter on the request.

## Answer

- **The purchase call** is an **HTTP web-shop order** from `WBP_WingPreview.BuyConfirm`:
  `…order&id=<product_id>&quantity=1`, reply handled by `OnShopOrder` (Rise Cash, `success`/
  `balance`). Not a game socket/RPC. Products come from an HTTP list (`OnShopProducts`,
  `results[]` with `item_id`/`item_id_1`/`id`/`formatted_price`/`price_type`/`category_id`/`stock`).
- **The HP-or-defence choice** is carried by selecting between the product's **two ids**
  (`item_id` = one variant, `item_id_1` = the other; `ShopItemIds`/`ShopItemIds2`), chosen with
  `BuyVarHp`/`BuyVarDef`; the order then sends that variant's `id`.
- **In build 2026-12-23: yes** — `WBP_WingPreview` and this buy path are in the current paks.

**Open:** the exact shop base URL/endpoint (`ShopUrl`/`ShopFetch`) and auth — a capture of the
HTTP call would give the full request; not needed to answer which call buys and how the variant is
carried.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
