# Phase-9 bingo — Server_RegisterBingoNumberCoupon (R-PROTO-1), 2026-12-24

Peer bingo row (Phase 7 Task 29). Native decompile (live code addrs from pid 2216, build 3794 — the
peer's dev-build addresses did not map to the 2026-11-24 static image, so the correct addrs were taken
live) + the dialog BP kismet. No player data.

## Q1 — which dialog function sends it, and the values
**`UseBingoCoupon`** (the dialog BP's EDialogType-18 handler) sends it. Its bytecode reads two instance
fields of the dialog — **`Item ID` (int)** and **`Index` (int)** — gets the `MMOPlayerController`, and calls
**`Server_RegisterBingoNumberCoupon(ItemId, itemslot)`**. So:
- **`ItemId` = the dialog's `Item ID`** = the clicked chip's item id,
- **`itemslot` = the dialog's `Index`** = the inventory slot the chip was clicked from.
The native thunk `Server_RegisterBingoNumberCoupon` (code **0x14564BAC0**, on `PlayerControllerNative`)
deserializes **two int32** (ItemId, itemslot) and calls **`vtable+0x10d8(self, ItemId, itemslot)`** — a 2-int
RPC, confirming the peer's assumed signature (and matching the sibling `UsePremium`/EDialogType-17
`Server_ExchangePremiumCoupon(ItemId, itemslot)` shape).

## Q2 — is `itemslot` an inventory index, or can it point into a bag/bank?
It is the **inventory slot index** of the clicked chip — the dialog's `Index`, the slot the right-click/use
came from (the main inventory index space, 0..N). It is **not** a bank pointer (the clan/personal bank uses
its own `ClanBanka*`/banka path with its own ops, not this dialog). It is the same clicked-slot `Index` the
sibling `UsePremium` uses. (Bag slots, where present, live in the same inventory index space as the main
inventory array in this client, so a chip in a bag would be passed by its inventory index too; there is no
separate bag/bank selector argument — just the one `itemslot` int.)

## Q3 — what `IsActiveYearBingoCoupon` / `IsOldYearBingoCoupon` test
Both are BlueprintCallable validators that take **one int (the item id)** and return a bool by an **exact
item-id comparison** — not a Kind, not a year field:
- **`IsActiveYearBingoCoupon`** (code 0x145591A20): returns `itemId == 0x2FB90698` = **800655000**.
- **`IsOldYearBingoCoupon`** (code 0x145594790): returns `itemId ∈ {0x2FB8F6F8, 0x2FB8FAE0, 0x2FB8FEC8,
  0x2FB902B0}` = **{800651000, 800652000, 800653000, 800654000}**.
⇒ the active (2027) bingo chip is **item 800655000** exactly; the four older ids 800651000–800654000 are the
**old-year** chips. So **on the 2027 card only item 800655000 registers**; the validators gate by hard-coded
item id, so a new year's card ships by bumping the active id (today 800655000) and demoting the prior one to
the old-year set. (These ids are the `Kind 225` "Bingo Chips (2027)" family from `re-p9-bingo-task29.md`;
the validator keys on the id, not the Kind 225.)

## Q4 — does the client name WHICH number the chip marks?
**No.** `Server_RegisterBingoNumberCoupon` carries **only `(ItemId, itemslot)`** — there is no number
argument anywhere in the thunk or the `UseBingoCoupon` sender. ⇒ the client does not tell the server which
bingo number to mark; the **server decides** (marks the first open number, as guessed). Confirmed from the
wire: a chip registration is just "use this chip from this slot", and the server assigns the number.

---
Rows ticked: bingo coupon Q1–Q4 (all answered). Evidence: live `read_function_code` on pid 2216 (build
3794) + Ghidra decompile of 0x14564BAC0 / 0x145591A20 / 0x145594790 + `UseBingoCoupon` kismet. Item ids and
field names are game data; no player/character data, no network addresses, no keys.
