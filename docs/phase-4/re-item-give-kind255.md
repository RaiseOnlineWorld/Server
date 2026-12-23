# Kind-255 item give/consume — where the "uses left" count lives (G-P4-180)

**Question (peer):** chests that give a kind-255 item (RATE_INFO_EXCHANGE: reward rows with `Amount` 25–1000, `Duration` 1). Does the give write the count into the item's `Duration` (uses left) for kind 255, and is the count `Amount`, `Duration`, or `Amount × Duration`?

## Answer (client binary, definitive for the slot storage)
`InventorySlotInfo` is a **104-byte (0x68)** slot: `ItemNum`@0, `Amount`@4, `SlotNumber`@8, **`Duration`@0xC**, …, `bFlag`@0x60. The client selects the "count" field by the item's **kind**, read from the item-info table by `ItemNum` (`FUN_145739ba0`):

- **kind == 255** (compared as signed char `== -1`): the count lives in **`Duration` (slot+0xC)**.
- **kind != 255**: the count lives in **`Amount` (slot+4)**.

Two mirror-image client bodies prove it:
- **Apply server inventory update** `FUN_1457c4900(player, slotIndex, value, clearFlag)` (the client side of `UpdateInventoryNativeRobItemClinet`): reads the slot's item kind; if `kind == -1` → `*(slot+0xC) = value` (Duration), else `*(slot+4) = value` (Amount). It writes a **single scalar** `value` — there is **no multiply**.
- **Consume** `FUN_1457af1b0(player, slot, req, count, …)`: if `kind == -1` → bounds-checks and decrements **`Duration` (slot+0xC) −= count**; else decrements **`Amount` (slot+4) −= count**; when the selected field drops below 1 it clears the slot and emits the update.

## So, for the chest reward rows
The stored "uses left" for a kind-255 item is the **single count placed in the slot's `Duration` field**. The meaningful per-row number is the row's **`Amount`** (25…1000); the row's `Duration` = **1** is a constant kind-255 marker/placeholder, not the use count. Because it is one scalar (never a product), the result is **`Amount`** (and since row `Duration` = 1, `Amount × Duration` would be numerically identical — but the mechanism is "store the count", not "multiply"). i.e. a "1000-use" potion row (Amount 1000, Duration 1) becomes a slot with `Duration = 1000`, decremented by the consume path per use.

**Scope caveat (per peer — register as GUESSED from the client bodies):** that the chest gives the row's **`Amount`** as the count is an **inference from the writeback + consume** (which prove only that the received scalar goes into `Duration` for kind 255). The server's own row→value step (does it read the row's `Amount`, `Duration`, or a product?) is **not in the client binary**, so "count = Amount" is guessed, not proven. The server's own GiveItem is server-side; the client proves only that the received `value` goes into `Duration` for kind 255 and that the per-use decrement runs there. The exchange exec-thunks in the client (`GiveItemCPPNewWithLog` 0x14553DA50, `GiveRewardItemWithType` 0x14553E690) are parameter unpackers that forward to a non-exported C++ core, so the row→value selection is not visible client-side beyond the above.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

---
## bFlag value 9 reader (peer Q2) — needs the live `ItemFlag` enum (deferred)
`InventorySlotInfo.bFlag` @+0x60 is `enum ItemFlag` (catalog: "item state flag: sealed/bound etc."). Which body reads value 9 and what it decides could **not** be pinned offline:
- The `ItemFlag` enum **body is not in the SDK header** (used as a type `ItemFlag MainItemFlag`/`RecoveredItemFlag`, but no enumerator list dumped) and not in any saved enum dump — so "what 9 means" needs the **live `ItemFlag` enum** (read it next sitting; game was closed).
- A byte-pattern search for the reader (`80 ?? 60 09` / `80 ?? 61 09` = `cmp byte [reg+0x60/0x61], 9`) returned only false positives (the one code hit, 0x1479ff9e8, is inside a ProceduralMesh render-proxy builder). The reader likely uses `movzx`+`cmp` or a SIB form; pinning it needs a writer→reader xref trace from the bFlag sites, not a flat byte scan.
- **Next step (cheap, next live sitting):** read the `ItemFlag` UEnum (gives value 9's name directly), and/or watch a slot whose bFlag=9 and xref its readers. Deferred.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
