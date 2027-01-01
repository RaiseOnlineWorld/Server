# Our web shop (Phase 4 Task 28, K203, K204)

The in-game shop window (`WebShopWidget`) opens a page of this server. A purchase is paid with Rise Cash and lands in the site's **orders box**; the player sends an order from the box into the game, like on the official shop.

## 1. Evidence

| What | Evidence |
|---|---|
| The URL | `GetURLToBrowserByType(4)` returns the literal `https://shop.riseonlineworld.com/` of the client image (Ghidra: the string at `0x149eb3d88` sits between the event pages of types 1–3 and 5–6 in enum order; the RE peer's B9 deep pass names the switch `FUN_1454f8300`). The client appends `?session_key=…&user_id=…`. |
| Host and port | The test PC's hosts file sends `shop.riseonlineworld.com` to this server; the URL has no port, so 443: the login listener's port. The development certificate covers the name. The shop is therefore served **on the login listener, chosen by the `Host` header** (no new listener row, K116). |
| Page → game | The page posts `OnInterfaceEvent(Name, Data)` (`ue.interface.broadcast` of the embedded browser); for a `Name` other than `premiumReload` the widget reads the JSON fields `ID`, `HASH`, `SECRET` and calls `ServerSendWebShop(ID, HASH, SECRET)` (B9). |
| The official flow | The local copy's page scripts: a purchase (`create_order`) goes into the account's orders box; the box's "send" (`get_items`) works only inside the game and calls `ue4("gameinventory", {ID, HASH, SECRET})` per order; errors 12 (inventory full), 13 (weight), 11 (not in the game) are shown. |
| A mailbox in the client | None: the client's only gift windows are event rewards (`GiftWidget`, `ClientGiftsWidget`). The orders box is the site's. |

## 2. How it works

| Step | Where |
|---|---|
| The page: our template with the official class names, the official `<style>` blocks from the design folder as one file, `/shop.css`, pictures from the design folder, products from `content.cash_shop_*` | `crates/ro-login/src/webshop/` |
| Session: `session_key` must name a live login session whose account is `user_id` and whose character is in the game; a page token (memory only) carries it to the page's calls; every call checks again | `webshop/handlers.rs`, `ro-server/src/web_shop.rs` (`ShopBridge::open`) |
| A purchase: on sale, stock, every row deliverable (the items exist, a mount or pet row fits the P list, the premium kinds exist), nation, class, gender, level (the stored row), price; then `cash − price` (`WHERE cash >= price`), `stock − 1` (`WHERE stock > 0`), the order row and its Cash row in one transaction | `ro_game::cash_shop::{check_sale, check_buyer, check_price}`, `ro_db::PgCashShop::buy_with_cash` |
| The orders box: the account's orders; a waiting one carries its token | `ShopBridge::orders`, `ro_game::cash_shop::token` |
| The send: `ID` = order number, `HASH` = product number and what the order was sold with (`54;i<item>,<count>,<uses>,<hours>,<bound>,<limits>;p<premium>,<hours>`, `<bound>` the item's `bound_hours` and `<limits>` three digits `1`/`0` for traded, sold, banked (K374 (2)); `ro_game::cash_shop::OrderContents`; Phase 8 Task 12), `SECRET` = HMAC-SHA256(order, `HASH`, account, session key) under a key drawn at boot; the instance checks it, then plans one Exchange (items, `EGiveItemType::ShopingMall`, counterpart `CashShop`) that also marks the order delivered (`WHERE delivered_at IS NULL`, once) and writes the product's premiums | `crates/ro-game/src/instance/web_shop.rs`, `ro_game::cash_shop::plan_delivery`, `ro_db` `deliver_order` |
| Outcome: a chat line in the game (our text, `guessed`); the page reads the box again | `instance/web_shop.rs` |
| Admin: `POST /cmd/cash_give <character> <amount>` (negative takes; never below 0; the character need not be online) | `ro-server/src/web_shop.rs` |

## 3. Configuration

| Key | Default | Meaning |
|---|---|---|
| `web_shop_dir` | empty | the folder of the design and the pictures. **Empty: the shop is off**; the boot logs `the web shop is off` and the shop's host gets the login API's 404. A folder that does not exist: the page uses our own styles, pictures answer 404 |
| `web_shop_host` | `shop.riseonlineworld.com` | the `Host` the client's URL names |

Both stand in both config files. `config/development.toml` names the git-ignored local copy `docs/research/shop`; `config/production.toml` leaves the folder empty until the operator sets one outside the source tree.

**Reduced pictures.** The originals are up to 30 MB. Run once for a folder, and again when pictures are added (needs Python with Pillow):

`python -I tools/cash-shop/reduce_pictures.py <web_shop_dir>`

It writes `images/products/small/<name>.webp`, at most 400 pixels wide, animations included. The server sends the reduced copy when there is one, else the original; an original above 8 MiB without a copy answers 404, and the boot warns with their number. Neither folder is ever committed.

## 4. Currencies and products (fix round 1)

| Product | How it is paid | How it is delivered |
|---|---|---|
| Rise Cash | on the HTTP side, one database transaction (`cash >= price`) | the order waits in the box |
| Action Point, Coin (K203) | in the character's instance: an Exchange without items that pays (Action Points `>= price` in the database, gold through the item core) and writes the order, answered after its commit | the order waits in the box |
| a mount or pet (K204 (4)) | as its currency | the send registers T13's P list entry, without an item; one the character has is refused |
| premiums only (K199 (1)) | as its currency | the send writes the premiums with the delivered mark, without an item |

An empty `ServerSendWebShop` (`ID` 0, empty strings: any page event with a JSON object, B9) is dropped quietly. The page posts no `ready` event.

A purchase whose commit is unknown is not told as refused: the page points to the orders box (`ShopFailure::OutcomeUnknown`; the same for a lost answer). A delivery of premiums whose outcome is unknown, or that memory cannot follow, disconnects the player, and no save writes the premiums (`Player::doubt_premiums`). After an Action Point purchase the client gets its new points (`SendClientActionPointsChange`).

## 5. Cart and gifts (Task 36, K212)

| Point | Rule |
|---|---|
| Cart | products for Rise Cash only; in server memory per account (`ro_login::webshop::cart`), lost at a restart; 20 pieces of a product (the official script's cap), 50 in a cart (`guessed`) |
| Buying the chosen lines | the page sends the products and the total it showed; another total is refused. Every line is checked (sale, currency, the buyer's nation, class, gender, level), then one database transaction pays and writes **one order per piece**, all or nothing. A refusal names the product |
| Twice at once | the lines leave the cart before the payment and come back only after a refusal, so the same lines are never paid twice. After an unknown outcome or a timeout they stay out: the orders box tells |
| Gift | the buyer names a character (letters in any case) of another account; either nation. The product must be for Rise Cash and `is_giftable` (not 315, 486); nation, class, gender and level are checked against the **recipient's** stored row before the payment |
| Where it lands | in the orders box of the recipient's account, with the giver's character and the message (one paragraph of at most 200 characters, in an element of its own); any character of that account may send it into the game. The recipient sees no price; the giver sees "Given", no token, and not whether it was taken |
| Refusals | one text for an unknown, deleted or closed recipient, one for every limit; 10 gifts a minute per account (`guessed`). The Cash is checked first, so an account that cannot pay learns nothing about a character; one that can may still tell nation, class and gender apart |
| Refusing a gift (K223 (2), Phase 8 Task 12) | the recipient refuses a waiting gift in the orders box (`/ajax/gift/refuse`) or in the account web panel; the Cash goes back to the giver in the same transaction, and the giver sees it |
| Waiting gifts | at most 20 of one account for one other account, checked in the purchase's transaction |
| Orders box | what waits comes first, then the newest 100 others; the page shows them in three tabs (waiting, history, gifts sent) |
| A waiting order given away | the official shop's way: `/ajax/orders/gift`, the same checks of the recipient, nothing paid again. An order that is sent into the game and given away at the same moment goes one way only (`PgCashShop::give_waiting_order`) |
| A premium | the premium and each of its free pieces are orders of their own (K256 (3)); `HASH` of a piece is `product/item`, and its token fits that piece alone |

The calls: `/ajax/cart`, `/ajax/cart/{add,update,delete,buy}`, `/ajax/gift` (`webshop/cart_routes.rs`), `/ajax/orders`, `/ajax/orders/gift` (`webshop/order_routes.rs`). Several orders are sent into the game one after the other; the comparison with the official windows and the cases of a send: [`shop-reference.md`](shop-reference.md). The gift window is our own: the official pages we could read hold only its empty shell.

The economy log names the order each Cash row paid and gives a gift its own reason (`economy_log.md` section 8).

## 6. Not served yet

`ServerPremiumReloadShop` (G-P4-94).

## 7. What bounds the shop (area review of the process)

The shop shares the login's listener, so what a browser does there must never cost the game anything. Every number is ours (`guessed`, `docs/phase-3/guessed-values.md`).

| Bound | Value | Where |
|---|---|---|
| Connections of the shop, apart from the login's: a connection moves over when its TLS handshake or its first request names the shop's host; without a free place it gets 503 (a JSON refusal for `/ajax/`, so the page never calls an unasked purchase unconfirmed) and is closed. 200 players who open the shop within the 10 s an idle connection lives need 200 × 6 = 1200; a quarter to spare | 1536 | `[limits] shop_connections`, `ro_login::config::SHOP_MAX_CONNECTIONS`, `places.rs` |
| Connections of one client address, login and shop counted apart (Phase 8 Task 3, G-P4-99): 4 and 6 for each of the players that may share one address (`players_per_address`, 100); 50 of the login once three quarters of its 2048 places are taken. Loopback is exempt, an IPv6 address counts with its /64 network | 400 and 600 | `[limits]`, `ro_login::LoginLimits::for_players`, `places.rs` |
| Connections above a limit that still get an answer, 503 (G-P4-98); the next one is closed right after accept | 64, 8 of one address | `[limits] refusal_connections`, `REFUSAL_CONNECTIONS_PER_SOURCE` |
| A client that takes nothing of its answer is cut off (every connection of the login listener; measured below TLS, so a slow line is not a stalled one) | 10 s | `WRITE_TIMEOUT` |
| Memory of a connection: files are read in chunks as the client takes them | 64 KiB a chunk, 64 KiB a buffer | `assets::CHUNK_BYTES`, `CONNECTION_BUFFER_BYTES` |
| The largest file served | 8 MiB | `assets::MAX_FILE_BYTES` |
| Pictures and design files may be cached (they are public); pages and answers never | 1 day | `assets::CACHE_CONTROL` |
| Pages and calls of one account, all together | 120 a minute, 4 at once; beyond them 429 | `webshop/calls.rs` |
| Gifts of one account | 10 a minute | `ro-server/src/web_shop/gift_tries.rs` |

At a stop of the server the open connections finish their request within 3 s and are then closed; none answers after that.

A page token ends with its session: World's refusal removes it, and a new session of the account replaces it. The session and its token answer only at the address of the login (K407 (3); a GM's at every door, K309 (6)): a request from another address is refused, and that refusal keeps the token for the page at home; a new login from the new address makes a new session. A character that is only away for a moment (a zone change) keeps its page: the call answers "Your character is not in the game right now".

## 8. Database connections

The persistence writer has a pool of its own (2 connections); World, the login API, the shop and the admin API share the other (10). So no number of shop calls makes a character save wait. Together the process opens at most **12** connections; a PostgreSQL server accepts 100 by default (`max_connections`), three of them for superusers.

## 9. `cash_give` without a confirmed outcome

The answers `not confirmed: …` (the commit was sent, its answer lost) and `command timed out; …` (30 s) are no refusals: the Cash may have been given. Check the balance of the character's account before the command is repeated, else it is given twice. Such a call leaves the audit line `GM command not confirmed, it may have been carried out` or `GM command cut off, its outcome not known`, with the character and the amount; `GM command refused` means that nothing was given.

## 10. Rules for a migration that changes products

1. **A paid order is never changed.** Since Phase 8 Task 12 an order keeps what it was sold with (`game.cash_shop_order_item`), so a changed product no longer changes it. A different content is still a new product number, so that the history tells what was sold; the old product goes off sale (`is_on_sale = false`) and keeps its rows. `tools/cash-shop/generate.py --new` prints the rows of a new product. Each order has its own lines: the order of a premium its premiums, the order of a free piece its item alone.
2. A correction in the buyer's favour is allowed when no order of the product waits, or when every waiting buyer gains by it. The migration says which.
3. **`price`, `old_price`, `stock` and `is_on_sale` belong to the running shop.** A purchase lowers the stock, and the operator changes the others. A migration changes them only if that is its purpose. `tools/cash-shop/generate.py --later` leaves them out.

## 8. The answer to "Send to game" (official recording of 2026-12-22)

One order was recorded: `ServerSendWebShop(ID, WebShop, CrcWebShop)`; 0.21 s later `ClientReceiveLoot(piece, Picket false)` per piece, then `ClinetSendWebShop(ID, WebShop, code)` with the request's number and first text unchanged and the code 0 (not sent), then s2c 0x12. No chat line. Ours answers the same way (`ro_game::cash_shop::ShopSend`).

The client hands the answer to the page as `"{ID}|{WebShop}|{code}"`. The official page (our local copy) defines the function that takes it, `ue.interface.withdrawStatus(val)`:

| Code | The official page | Ours sends it for |
|---|---|---|
| 0 | sent; the page reads its orders again | a delivery |
| 1 | the item cannot be sent to the server you are on | never (one server) |
| 11 | make sure that you are in the game and your character is alive, else log out and in | a dead or busy character |
| 12 | the inventory is full | no room |
| 13 | the inventory's weight is at its maximum | too heavy |
| other | "error {code}" | never: a refusal of our own rules (nation, class, gender, level, an owned mount, a bad token) sends no answer |

Every refusal also keeps its chat line, and a delivery refused later (at its start or by the database) has only that line. Our page has the function (`webshop/answer.rs`): a text per code; the orders box is read again by the send itself, 1.5 s later. That the client calls exactly this function (its widget method is `UIShopMessage`) is inferred from the matching form of the text.

## 11. The showroom's calls (Phase 11 BATCH17, BATCH18-D; RE-1.1, RE 1444b32a6, RE 704dec615, RE 9be702e4f, RE 58bec2b50)

The showroom (H > Trade > View, F 31203; the client's `WBP_WingPreview`) calls the shop without our page:
`GET /<n>/api.php?session_key=<the login's session key>&user_id=<the account>&do=<action>` on the shop's host, no
body and no own header (`webshop/showroom.rs`). The client's base is `GetURLToBrowserByType(4 = URLWebShop)` plus
`ShopBaseOverride`, and `<n>` is the game instance's `ServerId` (1 on ours; RE 58bec2b50). The session is checked as the page's (`ShopState::open_for`: the
account, the character in the game, the request's address, K309 (6), K407 (3)). Three actions:

- **The list** `do=products&limit=200&page=<n>&category_id=<id>` (`ShopFetchPage`): `{type, success, results[],
  page_count}`, each result `{item_id, item_id_1, id, formatted_price, price_type, category_id, stock}`. `id` is the
  product number, `item_id` and `item_id_1` the first and the second item it gives (0 for none), `formatted_price`
  the price as a text in plain digits, `price_type` our currency number, `stock` the pieces left or -1 for
  unlimited; every field but `formatted_price` is an integer. The client walks the pages up to `page_count`.
  `category_id` -1 lists every product on sale in the shop's list order, 17 the page "cosmetics"; the client's other
  values (0 to 5, 100, 105, 110, 112, 221, 222, 252) list nothing, since nothing says which of our pages they name.
- **The balance** `do=info` (`ShopFetchInfo`): `{type, success, balance}`, the Rise Cash as a text.
- **The order** `do=order&id=<product id>&quantity=1` (`BuyConfirm`): `id` is the product (listing) id, not an item
  id; the HP-or-defence choice of a wing or a costume is which product is ordered, and our products already have the
  two variants apart (`docs/data/tables/cash_shop_product_item.md`). The order is the page's purchase (`buy`): it
  waits in the orders box. The answer is `{type, message, success, balance}`: `success` the text `"true"` or
  `"false"`, `balance` the Rise Cash after the call as a text (absent without a live session).

The client's VaRest parse reads `type`, `message`, `success` and `balance` of every answer as JSON strings, and
`type == "success"` alone decides (RE 58bec2b50); so these keys are sent as strings, and the list's pages count from 1.

What is guessed (the base host, the words of `success`, the category values, `price_type`'s set,
the form of `formatted_price`) is in `docs/phase-8/guessed-values.md`, section "Web shop showroom"; a recording of
the official showroom confirms it.
