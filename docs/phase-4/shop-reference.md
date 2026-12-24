# The web shop beside the official one

The user added seven screenshots of the official shop as a reference (2026-12-22). They show an account's data, so they stay out of the repository; this page holds layout, labels and behaviour only. What the screenshots do not show comes from the saved public pages (`docs/research/shop/`, local too). How our shop works: [`web-shop.md`](web-shop.md).

## 1. Comparison

"Before" is the state of c89407da. Paths are below `crates/ro-login/src/` unless a crate is named.

| Official | Ours before | Ours now | State | Where |
|---|---|---|---|---|
| **Header** | | | | |
| Page links with an icon each: Home, Popular, Costumes, Pets, Mounts, Cosmetics, Glory, General, Bundles, Discounts, Favourites; English names in the Turkish page too | links without icons, no Bundles, no Discounts | **same now**. Bundles and Discounts list what their category holds: nothing today | done | `webshop/page.rs:25`, `webshop/icons.rs:7` |
| Favourites, and a heart on every card and in the popular column | missing | **same now** (K256 (4)) | done | `webshop/page.rs`, `webshop/handlers.rs` |
| "Sipariş" and "Sepet" with a count each; the orders' count is hidden at 0 | words only, a plain number for the cart | **same now** | done | `webshop/page.rs:180` |
| Balance, below it the days the premium still runs | balance only | **same now**: the active premium, a begun day counts as one (`guessed`) | done | `webshop/page.rs:208`, `ro-server/web_shop.rs:116` |
| "+ Yükle" (top-up) | missing | **left out**: there is no payment system | section 4 | - |
| Language switch TR / EN | English only | **same now**: Turkish first, as the official pages; the links keep the choice | done | `webshop/texts.rs:11` |
| **Product pages** | | | | |
| Search field | missing | **same now** (2026-12-23): a form; the server keeps the products of the open page whose name holds the text, then pages them; the page links keep it | done | `webshop/page.rs`, `webshop/handlers.rs` |
| Twelve cards a page, then First, Previous, the pages from the open one - 3 to + 3, Next, Last; none for a list of one page (Pets) | every product of the page at once (Home: 370 cards) | **same now** (user 2026-12-23: the home page was far too full) | done | `webshop/page.rs` |
| "Ödüllerini Al" (rewards) | missing | **left out**: no reward system | section 4 | - |
| Choice of nation, class, gender and order (in the older saved pages; the screenshots do not show it) | missing | **missing**, not in the reference | - | - |
| Card: picture, name, cart button, price; the old price struck out | the same, with a gift button; no old price | **same now**; the gift button of a card stays ours (K212) | done | `webshop/page.rs:114` |
| Stock on a card (older saved pages) | missing | **missing**: the page knows only the stock at the server's start and would show a wrong number | - | - |
| "Popüler Ürünler" on the right: ten products with cart button and price, the same ten on every page (385, 329, 315, 307, 306, 305, 304, 287, 44, 14); a long name cut to 26 characters and ".." | missing | **same now** (2026-12-23): the category `PopularColumn` (content/0181), no longer the first ten of the page Popular. Item shape, the cut (26 characters) and the page links checked against the official markup the user gave on 2026-12-24 | done | `webshop/page.rs`, `migrations/content/0181_cash_shop_popular_column.sql` |
| A question in the page before a purchase | the browser's own box | **same now** | done | `webshop/windows.rs:104` |
| **"Satın Alımlarım"** | | | | |
| One window, four tabs: Bekleyenler (n), İşlem Geçmişi, Yüklemelerim, Hediye Gönderimlerim; the balance on the right | one list of everything, no balance | **same now**, without Yüklemelerim (top-ups) | done; section 4 | `webshop/windows.rs:37` |
| Columns: product with picture, price, date of the send, gift, date; tick boxes and select-all while waiting | order number, name, price, state | **same now** | done | `webshop/script.rs:186` |
| Gifts sent: picture, title, recipient, note, date | mixed into the list | **same now** | done | `webshop/script.rs:188` |
| "Henüz Sipariş Yok" with a line below | an empty table | **same now** | done | `webshop/script.rs:137` |
| "Toplam bekleyen: n adet"; "Seçilenleri Oyuna Gönder (n)", not usable at 0 | one link per order | **same now** | done | `webshop/windows.rs:52` |
| Several orders sent at once: one after the other, the next after the answer to the one before; it stops at the first error | one at a time by hand | **same now**. Official: the client tells the page the result (`withdrawStatus`). Ours: the page takes the same answer (`webshop/answer.rs`) and reads the box again, which decides | done | `webshop/script.rs:245` |
| The gift button stands on a **waiting** order: buy first, give later | only while buying | **both** | done | `ro-server/web_shop/gifts.rs:72`, `ro-db/repo/shop_box.rs:87`, `webshop/order_routes.rs:101` |
| A premium purchase brings its free pieces as orders of their own at 0 Cash ("Premium Rewards - …"), sent one by one | one order gave the premium and all its pieces in one send | **same now** (K256 (3)); the picture is that of the product that sells the item, else the premium's | done | `ro-content/cash_shop.rs`, `ro-game/cash_shop/plan.rs`, `ro-db/repo/shop_box.rs` |
| **"Alışveriş Sepetim"** | | | | |
| Steps - 1 +, unit price, total, a bin on each line | a number field, no bin, no pictures | **same now** (1 to 20) | done | `webshop/script.rs:148` |
| Select-all; "Seçili Olanları Sil" and "Satın Al", not usable without a tick | every line ticked, buttons always usable | **same now**: no line ticked at first | done | `webshop/windows.rs:65` |
| Total of the whole cart with its count | total of the ticked lines | **same now**; the question before the payment names the total of the ticked lines | done | `webshop/cart_routes.rs:61` |

## 2. Sending several orders

The page sends the ticked orders one after the other, since the game carries out one exchange of a character at a time and refuses the next while one waits for its commit. After each it reads the box (every 0.7 s, four times at most) until the order is gone from the waiting ones, then sends the next. At the first that still waits it stops and says how many went and how many wait; the reason (a full bag, another class) stands in the game's chat. When the game answers a send with a refusal (`ClinetSendWebShop`, read by `webshop/answer.rs`), the page stops at once and names the reason itself; a success still waits for the box to show it.

The page is not what keeps this safe. Every order is delivered by one item transaction that also marks it (`WHERE delivered_at IS NULL` and the box's account), so:

| Case | What happens |
|---|---|
| Full bag | that entry is refused with an error (code 12, a window on the page) and waits; the ones before it are in the bag, the ones after it were not sent |
| Double click, two tabs | the same order twice: the second is refused (busy, or not waiting any more) |
| Relog in between | the page's session is over: the reading fails and the page stops; a token of the old session is refused; what was not sent waits |
| A commit slower than the four readings | the page calls the order waiting; the next look at the box shows it as sent |
| Sent in one tab, given away in the other | both change the same row under the same condition: exactly one happens |

## 3. Giving a waiting order away

`/ajax/orders/gift {order, name, message}`. The order must wait in the account's own box, be bought for itself and paid with Rise Cash, and its product must be giftable (not 315, 486). The recipient is checked as for a gift bought at once: a living character of another account, either nation, whose nation, class, gender and level fit the product. A message has at most 200 characters. Nothing is paid again; a product that left the sale since can still be given, it is paid.

- An order that does not wait is refused before the name is looked at, so the form tells nothing about a character to an account without one. Both ways to give share the ten tries a minute.
- A gift is final: neither the giver again nor the recipient onward can give it.
- A premium takes its waiting free pieces along. Once one of them was sent into the game it cannot be given any more, and a piece alone never (`guessed`).
- The Cash row in the economy log keeps the reason of the purchase (1006); each order that moved gets a row of its own (kind 5), and `gifted_at` keeps the date.
- **Buying as a gift** (the button on a card) works as before. It does not contradict the official way, and saves a step.
- The limit of 20 waiting gifts and refusing a gift are Phase 8 (K223).

## 4. Left out

"+ Yükle", "Yüklemelerim" and "Ödüllerini Al": there is no payment and no reward system; nothing is shown in their place.
