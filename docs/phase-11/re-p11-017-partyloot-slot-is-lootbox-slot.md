# P11-017 — `PartyLootNotification.Slot` is the LOOT-BOX slot, not an inventory slot (static, 2026-12-29)

**Answer: `PartyLootNotification(ItemID, Count, Name, Slot)` — its `Slot` is the slot index inside the looted
drop-box/container, passed straight through from the loot request. It is NOT the receiving member's inventory
slot.** This corrects the inference in `[[re-party]]` (its record table read `Slot = inventory slot`).

Resolves the last open piece of P11-017 (the roll result `OnClient_ResultPartyRoll` and `autoParty()` were
already settled). Fully static — offline CUE4Parse kismet of `MMOPlayerCharacter_C`, no debugger, no live client.

## Evidence (kismet bytecode of `MMOPlayerCharacter_C.ServerLootItemGet`)
- The party-all branch makes exactly one call:
  `PartyLootNotification(ItemID = LocalItemNum, Count = ItemAmount, Name = LocalRecvPlayerName, Slot = LocalLooSlot)`
  (declared params of `PartyLootNotification`: `ItemID:int, Count:int, Name:str, Slot:int`).
- `LocalLooSlot` has **exactly one assignment** in the function: `LocalLooSlot = SlotIndex`, where `SlotIndex`
  is `ServerLootItemGet`'s own input **Parm** (`BlueprintVisible | BlueprintReadOnly | Parm`).
- `SlotIndex` is the slot the client clicked in the open loot box: `ServerLootItemGet(SlotIndex, DropBox)` →
  `LocalOpenLot.BoxLootFindItem(SlotIndex)` locates the item **in the box** at that slot (see `[[re-party]]`
  §"Loot sharing", ~4.4 KB body). So the value forwarded to `PartyLootNotification.Slot` is the **box/container
  slot**, unchanged.
- The recipient's inventory slot is never computed here: grants go through `pReceiver.GiveItemCPPNewWithLog(...)`
  (native), which picks a free inventory slot internally and does not return it into `LocalLooSlot`.

## So the party loot feed carries
`(ItemID, Count, receiving-member Name, box-slot)` — i.e. "member X received item Y ×N from box slot S". A
client showing a destination inventory slot would have to derive it locally; the wire value is the source box
slot. Any catalog field for `PartyLootNotification.slot` should be typed/annotated as the **loot-box slot**
(source container slot), and `[[re-party]]`'s "Slot = inventory slot" line should be corrected to match.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
