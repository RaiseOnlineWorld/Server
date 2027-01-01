# E9 + RE-1.4 — Kill Coin expiry and item-recovery `type`: both server-owned (client-side confirmations)

**Build:** 2026-12-23 (live client 3794). **Method:** offline item datatable (`ITEMEXT_22`) + BP
kismet of the `Item-recovery` window. No client.

## E9 — Kill Coin expiry

**Question:** where does the official server set the Kill Coin expiry (PN 11.0.0; ITEMEXT_22 shows
Duration 1 and no expiry)?

**Finding:** in `ITEMEXT_22`, **Kill coin = item `508210007`, `Duration = 1`**, and the ITEMEXT_22
schema has **no expiry / expiration column at all** (68 columns: Num..ItemSetExtraID; the only
time-like field is `Duration`). `Duration = 1` is shared by the whole coin family (Dismantle/
Dungeon/Upgrade/Craft/Event/Monster/**Kill** coins, plus Kill Count 900006000/900007000) — it is an
item-duration marker, not an expiry timestamp.

**Answer:** the Kill Coin expiry is **not** in client item data — the client carries only
`Duration=1` and no expiry field. So the PN 11.0.0 expiry is **set server-side** (in the server's
item-grant / coin logic), not read from `ITEMEXT_22`. This is a server-implementation detail, not a
client value; nothing in the client binary/data drives it. (Confirms the forum note.)

## RE-1.4 — item-recovery `type` key (deleted vs sold?)

**Question:** does the item-recovery reply's `type` key tell a deleted item from a sold one?

**Finding:** the `item-recovery` reply entry is `{buy_index, buy_id, buy_price, amount, type,
itemId, is_claimed}` (K319). In `ExecuteUbergraph_Item-recovery`, the client reads `results[]` →
`type` and passes it straight to **`SetTextPropertyByName`** (shown as the row's category text).
There is **no `EqualEqual`/`Switch` branch on `type`** — the client does not interpret it as
deleted-vs-sold, pick different icons, or gate the buy on it. (The row's price line is the literal
"You can get this product back for {1} price."; `is_claimed` flips the claimed state.)

**Answer (client side):** the client treats `type` as an **opaque, server-defined category string
displayed verbatim** (`SetTextPropertyByName`); it does **not** itself distinguish a deleted item
from a sold one by `type`. Whether the server uses `type` to encode deleted vs sold is therefore a
**server-side** decision not observable from the client — the client would simply show whatever text
the server puts there. Updates the K319 note ("the key `type` … its meaning is not known"): its
meaning is not *client-interpreted*; it is a displayed server category.

**Open:** the server's own `type` value set (whether it encodes deleted/sold/expired) needs a live
item-recovery capture or the server record — not knowable from the client.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
