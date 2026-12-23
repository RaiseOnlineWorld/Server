# The bank: the official handlers and the client's part (Phase 4 Task 8)

Read on 2026-12-20 from the client binary (`RiseOnline-Win64-Shipping`, image base 0x140000000, Ghidra) and the cooked Blueprints. Addresses are this build's. The pawn's vtable starts at 0x149E99BE0. This file supersedes the bank part of `RE.md` (P4-RE-6, P4-RE-7, P4-RE-8); the corrections are listed at the end. The server's port is `crates/ro-game/src/item/bank/`.

| Record | Function | Where |
|---|---|---|
| c2s `ServerBankaIslem` | `ServerBankaIslem_Impl` | 0x1457B6A70, vtable +0xA38 |
| s2c `SendClinetBankaIslem` | sender 0x145504010, `SendClinetBankaIslem_Implementation` | 0x1457B1760, vtable +0xA30 |
| c2s `BankaGoldIslemServer` | `BankaGoldIslemServer_Impl` | 0x14577B930, vtable +0xC60 |
| s2c `BankaGoldIslemClinet` | sender 0x1454EFF20, `BankaGoldIslemClinet_Implementation` | 0x14577B4B0, vtable +0xC68 |

## `ServerBankaIslem_Impl`, in order

**Before any operation**
- Ignored without an answer: a merchant stall (`m_bMerchantState`, +0x1D20), `+0xF41`, `m_bResHpType` 3 (mining), HP below 1 (vtable +0x1060), gold or bank gold above 2,100,000,000. This server ignores every gathering posture (3 to 10), its one busy rule.
- The pawn's warehouse switch (+0x2D8C): `Your storage feature is currently disabled. You cannot use this feature.` The punishment `EPunishmentTypes::PunishmentWarehouseBlock` (30) answers with its own notice. The global switch `_DAT_14C48DF38` bit 1: `This service is not active now.` (Log01). Two area switches refuse a deposit: `You can't put items in storage in this area.` (Log02). This server has none of the four.
- No NPC, or one whose `NpcType` (+0xF04) is not 31: ignored.
- The squared distance of the two actors above 1,000,000 (1000 cm, 3D): `Far NPC` (Log03).
- `SocialSystemNativeComponet` (+0x760 of the controller) with a value above 0 at +0xE8: `You are busy right now!` (Log04). This server sends that text while an exchange of the player waits for its commit.
- There is no check for a stun. This server ignores the request of a stunned player (controller ruling).

**0 `BankaToInventory`**: `BankSlotIndex` is the source in `BankaArray`, `TargetSlot` the wished `InventoryArray` slot.
1. `Amount` below 1: nothing.
2. The bank index outside: Log05 `Your bank item's index is not correct`. The inventory index outside: Log06 `Your bag item's index is not correct`.
3. `Amount` above the source: Log07 `Your inventory item count is not correct` (an empty slot holds 0). No item or no row: Log08, Log09 `Item number not found!`.
4. `weight * Amount + carried` above the maximum, or `FUN_145785750(item, Amount, flag 0, 1)` finds no inventory slot: Log10 `Item weight is too much!`.
5. **A single item** goes to `TargetSlot` when that is empty, else to the first empty slot (0x1457872D0); none: Log13 `Your Inventory is full`.
6. **A stack:** the pieces in `TargetSlot` (whatever item) and `Amount` at 10,000 or more: Log11 `Item Max Limit!`. Then 0x145787380 picks the slot and ignores `TargetSlot`: the first stack of the item and flag without a time limit, if the sum stays within 9999 (else none: Log12 `Your Inventory is full`), or else the first empty slot. The pieces are added there and leave the source, which is cleared at 0.

**1 `BankaToBanka`**: both indices lie in `BankaArray` (Log14, Log15, the text of Log05). The same index twice: nothing. The two entries change places whatever they hold; stacks never merge.

**2 `InventoryToBanka`**: `BankSlotIndex` is the wished bank slot, `TargetSlot` the source in `InventoryArray`.
1. `Amount` below 1: nothing. The bank index outside: Log16; the inventory index outside: Log17 (both the text of Log05).
2. No row (an empty slot included): Log18 `Item number not found!`.
3. Log19 `Item Bad slot!` for:
   - `bFlag` 11 (`NOT_BANK`), 111 (its sealed form), 21 (`NOT_TRADEMERCHANTBANK`), 121 (its sealed form), 2 (`DUPLICATE`), 14 (`NFT`), 18 (`WAITINGPROCESS`), 17 (`LOCKALL`);
   - `bFlag` 1 (`RENTED`) and an `ExpirationTime` above 0, unless the item row's `Kind` (+0x34) is 252: the costumes and capes (204 rows of `ITEMBASE`).
   - **Not** refused: 100, 112 and 113, the password-protected items (`RE-queue.md` Q-UP-5).
4. `Amount` above the stack: Log20 (the text of Log07).
5. **A single item** goes to the wished slot when that is empty, else to the first empty slot of the 32 from there on, else to the first empty one of the bank; none: Log23 `Your Bank is full`.
6. **A stack** goes to the wished slot when that is empty, or holds the same item and flag without a time limit and the sum stays below 9999. Otherwise 0x145787140 searches: the page of 32 that holds the wished slot first (the first stack with room up to 9999, else the first empty slot), then the whole bank the same way. In the second pass an empty slot also needs a flag equal to the item's, so a flagged stack finds no empty slot on another page. None: Log22 `Your Bank is full`.

**The answer** is `SendClinetBankaIslem(Type, BankSlotIndex, TargetSlot, BankItem, TargetItem)` with the slots the operation really used and both entries after it, then the weight sum 0x1457BE220. A refusal sends its text, with the argument list of the bag texts (`re-bags.md`), or nothing; never the record.

## `BankaGoldIslemServer_Impl`

Every request is answered with `BankaGoldIslemClinet(Type, NewBankaGold, NewInvGold)`. A refusal carries `Type` 0 and both balances as they are. The state and NPC checks are those of the items, all with that answer.

- `bType` 1 takes gold out of the bank: the amount at most the bank's gold, the carried gold at most 2,100,000,000 afterwards.
- Every other `bType` puts gold in: the amount at most the carried gold, the bank at most 2,100,000,000 afterwards.
- An amount of 0 is refused.
- The bank window sends 1 and 2 only (`BankaUI_C.GoldType`). The texts of `OnBankaGoldIslemClinet` name the values: 0 `You can't carry more gold`, 1 `… received coins from warehouse`, 2 `… coins were deposited`.
- The `Type` bytes are 8 bits on the wire: their registered `ByteProperty` (0x149DE2850, 0x149DDE170) has no enum.

This server refuses a `bType` other than 1 and 2 (a client violation).

## The client

- **Opening the window** needs no server step (`BankaUI_C.ShowNpcBanka`, the banker's `NpcType`). The content is the pawn's `BankaArray` and `BankaGoldText`.
- **Filling it:** s2c 0x31 `bank_inventory_list` and `bank_money`. `MMOPlayerController_C.LoadPlayerDataClient` passes them to `MMOMakeBankaInverntoryPlayer`, which writes every element with an item into `BankaArray[SlotNumber]`, and to `SetBankaGoldText`. So the list holds the filled slots only, each with its index.
- **The same Blueprint fills the bags and the inventory.** `MMOMakeBagsInverntoryPlayer(BagsListDb)` writes `BagsArray[SlotNumber]`, so the 0x31 `bags_list` is read by `SlotNumber` as the server fills it. `UpdateInventory` runs `MMOMakeInverntoryPlayer`, which also writes filled elements only: it does not take an item out of a slot the server emptied.
- **What empties an inventory slot:** `UpdateInventoryNativeRobItemClinet(slot, Amount, IsRemove)`, body `0x1457C4900`. With `IsRemove` it writes an empty record with that `SlotNumber` into `InventoryArray[slot]` and redraws; `Amount` is not read then. Without it, it writes `Amount` into `Duration` (+0xC) of an item whose row has `Kind` 255 and into `Amount` (+0x4) of every other one (read again 2026-12-22); the official consume `0x1457AF1B0` fills it the same way, so a pack of uses is told its uses left. A slot outside the array writes nothing. `TxnNotice::Changed` sends it for every inventory slot the change emptied, before its `UpdateInventory`.
- **`SendClinetBankaIslem_Implementation`:** `Type` 0 writes `BankItem` into `BankaArray[BankSlotIndex]` and `TargetItem` into `InventoryArray[TargetItem.SlotNumber]`; 1 writes both into `BankaArray`; 2 writes `BankItem` into `BankaArray[BankSlotIndex]` and `TargetItem` into `InventoryArray[TargetSlot]`. An index outside its array writes nothing. Then the widgets redraw.
- **Sending:** `BankaUI_C.SendBankaIslem` sends a drag inside the bank as 1 (the target slot, the dragged slot), a drag into the bank as 2 with the slot that its own `getOriginBankSlotWithItemID` finds, and a drag out of it as 0. The window checks no item flag.
- **One real request** is known, against the Node prototype: `Type` 2, `BankSlotIndex` absent (0), `TargetSlot` 11, `Amount` 1: a deposit out of inventory slot 11 into bank slot 0. No bank record was captured on the official server, so there is no byte golden.

## Records this server does not send

Their catalog rows are in phase 8 (`docs/phase-4/row-triage.md` rule 5): no official sender is known.

| Record | What is known | Why not |
|---|---|---|
| `UpdateInventoryBanka(ItemsArray: InventorySlotInfo[], BankaGold)` | The client calls it on itself at login. It writes filled elements only and never clears a slot. | Nothing needs it: 0x31 fills the window, and the answers update it. It cannot take an item out of the window. |
| `ClientBankaToInventory(BankItem, BankSlotIndex, InventoryItem, InventorySlotIndex)` | The Blueprint writes `BankaArray[BankSlotIndex]` and `InventoryArray[InventorySlotIndex]`. | The official handler answers with `SendClinetBankaIslem`; no sender was read. |
| `BankaToBankaMoveClinet(DropBankaSlot, slot, DropSlotInfo, SlotInfo)` | The Blueprint writes both bank slots. | The same. |

A bank slot that empties without a request (a timed item, K191) is deleted by the sweep of every container (`ro_game::item::expiry`) and told with `SendClinetBankaIslem(1, slot, slot, empty, empty)` (`TxnNotice::Expired`): the one record that writes an empty entry into the client's bank. `guessed`: what the official server sends there was not read.

## Corrections of `RE.md`

- The captured `Type 2, target 11, amount 1` is a deposit **from inventory slot 11** (into bank slot 0), not into bank slot 11.
- Gold: a deposit is `bType` 2 on the wire, not 0; 0 is the refusal of the answer.
- `stunned` is not a check of the body; the call read as one is the HP check.
- A stack's withdrawal never follows `TargetSlot`.
- Rented and expiring items are refused, costumes excepted.

## Open

- Whether the bank belongs to the account or to the character on the official server (Q8-3). This server: the account (K57, K132 Q2), `guessed`.
- The carrier of the refusal texts (s2c 0x27/0x15), `guessed` like the bags'.
