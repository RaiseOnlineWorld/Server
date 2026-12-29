# P9-028 — AuctionHouse_Remove_Items_Client native body (2026-12-26)

Resolved forward via the live→12-23 bridge (live client build 3794; `read_function_code` →
Ghidra `decompile_function`, no xrefs needed). `AuctionHouse_Remove_Items_Client` and its sibling
`AuctionHouse_Remove_Items` are UFunctions on `MMO_Native_Player`.

## Signature + body
`AuctionHouse_Remove_Items_Client(ItemInfo, u8 mode)` — the s2c handler. Exec @0x14555F6E0 reads an item/slot
struct (an `InventorySlotInfo`-sized record, ~0x60+ bytes, assembled from packed byte/short/int fields) plus
a single byte, then calls the `_Implementation` **FUN_14581b310(this, &ItemInfo, mode)**.

`_Implementation` (FUN_14581b310):
```
if (ItemInfo.firstInt > 0) {          // only act on a valid item
    if (mode == 2) { copy ItemInfo; FUN_145546670(itemId, &ItemInfo); return; }
    if (mode == 3) { copy ItemInfo; FUN_1455465f0(itemId, &ItemInfo); }
}
```
- `mode` is a selector with exactly two live values, **2 and 3**, each dispatching the same copied item
  record (with `itemId` = `ItemInfo[0x18]`) to one of two handlers: **FUN_145546670** (mode 2) vs
  **FUN_1455465f0** (mode 3). Any other mode (and an item with first field ≤ 0) is a no-op.
- So the client reaction to a server "remove auction item" is: validate the item, then route it by the mode
  byte into one of two removal paths (the two sub-handlers update the auction-house listing / return the
  item — the two modes are the two removal contexts, e.g. sold vs. withdrawn/cancelled).

## Residual
The exact UI/state effect of FUN_145546670 vs FUN_1455465f0 (which is "sold" vs "withdrawn") is one more
forward decompile each; the dispatch structure + the (ItemInfo, mode∈{2,3}) wire shape is settled. No
backward xref needed — this row did not require the disassembly.

## Correction (2026-12-29, wave W1): a local client function, not a wire record

`AuctionHouse_Remove_Items_Client` is in none of the class net field tables the catalog is generated from (only
`AuctionHouse_Remove_Items` and `AuctionHouse_Remove_BuyPazar_Items`, both c2s, are), so it is not a net RPC: the
"exec thunk" above is the Blueprint call path of a native function, which reads its parameters from the script
frame, not from the wire. The marketplace window calls it when the player takes an own order back
(`docs/phase-6/re-market.md`, "Own orders"), and its `mode` is the order's `EPazarOpType`: 2 a sell order, 3 a buy
order. So the two sub-handlers are most likely the senders of `AuctionHouse_Remove_Items` (2) and
`AuctionHouse_Remove_BuyPazar_Items` (3). The server takes both calls for any own order
(`trade::marketplace::own_orders_are_taken_back_one_by_one`), so nothing is left to build; which sub-handler sends
which call is an optional static read of the two functions named above.

The 17.0.1 object dump confirms it: `MMO_Native_Player.AuctionHouse_Remove_Items_Client` has the function flags
`0x4020401` (Final, Native, Public, BlueprintCallable) and no `FUNC_Net` bit, while `AuctionHouse_Remove_Items`
has `0x220CC0` (Net, NetReliable, NetServer).
