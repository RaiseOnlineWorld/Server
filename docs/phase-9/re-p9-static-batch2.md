# P9 static loop — batch 2 (2026-12-24)

## P9-082 — G-P3-59: `ShopItem.Server_TestShopGiveRewardItem` — the count it passes
Kismet-decompiled `ShopItem_C.ExecuteUbergraph_ShopItem` (build-17 PAK). The GM test-shop give is:
```
Server_TestShopGiveRewardItem(ItemID, count)
  ItemID = ShopItem_C.ItemID (the row's item)
  count  = Select(Temp_bool_Variable):
             False -> ItemCount        (the shop row's quantity instance var)
             True  -> Temp_int_Variable (a computed per-condition int)
```
So **the count handed out for a single shop row is the row's `ItemCount`** (the "pieces" of G-P3-59,
= `npc_shop_item.sell_price` in our data), passed whole in the normal (False) branch; a condition
swaps it to a computed `Temp_int_Variable` for the special case. The client does **not** split a
non-stacking item into N single gives — it passes `ItemCount` as one count. **So a row with
`ItemCount > 1` of a non-stacking item fails server-side** (one inventory slot can't hold >1 of a
non-stacking item), not because the client caps the count. For our server: honor `ItemCount` as the
give amount; reject (or clamp to 1) when the item is non-stacking, as the official server does.
**ANSWERED (client count path); the non-stacking rejection is the server's rule.**

## Finding that re-scopes the remaining "open" static native rows
The Ghidra program (`RiseOnline-Win64-Shipping-...-unpacked`) is **symbol-stripped** — a search for
e.g. `ChangeDamageOverride` returns no function; all bodies are `FUN_xxxx`. The RPC/native bodies
are reachable only through the **exec-thunk from the RPC registry**, whose thunk→impl address comes
from **live reflection** (`read_function_code` on the running client). With the game closed, the
following "open" static rows cannot be resolved by name in Ghidra and are **blocked until the next
in-world sitting resolves their address** (or a previously-harvested address exists):

P9-004, P9-007, P9-018, P9-022, P9-024, P9-028, P9-031, P9-048, P9-069, P9-083, P9-084 — all are
"native body" rows. *What settles them:* one live sitting to resolve each thunk→impl code_addr
(then Ghidra decompiles it, as was done for CanAttack / the combat formulas), or the peer's already
harvested addresses. They are **re-tagged B (blocked-until-live-addr)** in the ledger, not O.

Likewise the **P7 `.umap` placed-actor rows** (P9-012–016, P9-052, P9-060) need a cooked-level
actor export (a capability not yet built here); re-tagged as a dedicated level-read sub-pass.

So the **remaining truly-tractable-without-the-game static rows** are the kismet-widget ones where
the widget asset is locatable (P9-002 needs the NFT/export widget, which is not under an obvious
asset name and may be native; P9-019 GM widgets; P9-040/044/046/049 clan widgets) — worked next as
widgets are located.

Evidence: kismet decompile of `ShopItem_C` (build-17 PAK); Ghidra symbol check. Ids are game data;
no network addresses / player data / keys.
