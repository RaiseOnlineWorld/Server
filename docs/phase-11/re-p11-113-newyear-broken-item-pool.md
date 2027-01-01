# P11-113 — New-Year broken-item pool (Christmas present box) — client side settled; pool is server-side

**Build:** 2026-12-23 / 17.0.0. **Method:** offline decrypted DB-pak game tables + ITEMBASE/ITEMEXT. No client.
Context: K412 (3), forum work-package group 1, game 1004.

## The two items (confirmed in the item tables)
- **385163000** — `ITEMBASE` "Elite Chest" / `ITEMEXT_22` **"Christmas present box"**, **Kind 95** (chest),
  Ext 22, Countable, Duration 1, ReqLevelMax 100.
- **650005260** — `ITEMEXT_22` **"Christmas stocking"**, **Kind 95**, Ext 22, Countable, BuyPrice 2,
  Duration 0, ReqLevelMax 100.

Both are ordinary Kind-95 chest/consumable items. The box is opened by the normal Kind-95 item-use path
(`ServerUseItem` on the box → the server grants a reward item and writes the bag back); the client holds no
draw logic of its own.

## Is the "pool of broken items" a client concept? No.
There is **no client-side broken-item table or flag**: no `event_broken_item` (or similar) table exists in
the decrypted game DB (88 tables; only `EVENTGIFT_MANAGER` is event-ish, and the box is not in it — see
`re-p11-a10-fortune-teller-box.md`), and the box is **absent** from `RATE_INFO_EXCHANGE` / `_POOL` (a10).
So the box's reward is **not** a static client/data-table draw — the "pool of broken items" is a **runtime
server-side event pool** (the items players broke, per the forum text). The client only receives whatever
item the server grants.

## Verdict — **partly (client side settled; the pool + its rules are server-side / forum-confirmed)**
- **Settled (static):** the box id (385163000) and the fallback stocking id (650005260) are confirmed real
  Kind-95 items; the open path is the generic Kind-95 chest `ServerUseItem` → granted-item reply; the client
  has no pool/draw logic and no broken-item table.
- **Server-side / needs forum or recording confirmation (not statically settleable from the client):**
  - the **10 % draw** rate (a 17.0.0 patch-note value, the server's RNG);
  - the **pool contents** (a runtime pool of items players broke — not stored in any client table);
  - the guessed behaviours from the forum text: a drawn item leaves the pool, it arrives fresh (one piece,
    no runes, no flag), the oldest is drawn first, an empty pool or a box used outside the event window gives
    the stocking instead. None of these is in the client; they are server design choices to confirm against
    the official forum/patch text, not reverse-engineerable from the client binary/paks.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
