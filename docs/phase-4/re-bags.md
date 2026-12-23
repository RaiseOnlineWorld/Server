# Task 7 / G-P3-41, G-P3-42 — Bags: index mapping, `ServerBagProcess`, item-use carrier

Consolidated from prior RE (`docs/phase-3/blockers.md` "Bag process" + "Bag tab → inventory index", `enum-review.md`, `gap-list.md`, the official 2026-12-12 session) + the POC UFunction map. Ghidra MCP was down this session, so the still-open `GetTabBagIndex` kismet cross-check is flagged, not re-read. No PII, no PAK key.

## The bag-process records (verified live)
- **c2s `ServerBagProcess(Opr: MMOBagInvOpr, SourceBagTab:i32, SourceSlotIndex:i32, TargetSlotIndex:i32, Amount:i32)`** @0x145560120.
- **s2c `ClinetBagProcess(Opr, SourceBagTab, SourceSlotIndex, TargetSlotIndex, SourceSlotInfo: InventorySlotInfo, TargetSlotInfo: InventorySlotInfo)`** (BP event `OnClinetBagProcess`; helpers `ClineBagProcessGetSlot` @0x145516130, `ClineBagProcessKontrol` @0x145516330, `ClinetBagProcess` @0x145516510). The reply echoes the four addressing ints and returns the **two full 104-byte `InventorySlotInfo`** for the source and target slots after the op (same struct used by the 0x29/0x30 inventory wire).

### `MMOBagInvOpr` operation codes (3-bit enum, verified from the dump)
| Opr | name | meaning |
|---|---|---|
| 0 | `BagToBag` | move/swap between two bag slots |
| 1 | `BagtoToInv` | move a bag slot's item into the main inventory |
| 2 | `InvToBag` | move a main-inventory item into a bag slot |
| 3 | `BagItemInit` | initialise/populate a bag slot (e.g. on bag equip) |
| 4 | `BagItemRemove` | clear a bag slot (e.g. on bag unequip) |
| 5 | `None` | no-op / sentinel |

`Amount` is the quantity (for a partial move of a stack; whole-stack when it equals the stack size). `RobBagExpansionSlots` @0x14555A9E0 is the separate c2s for buying/expanding bag-slot capacity.

## Bag index mapping (G-P3-41, static Ghidra 2026-12-13)
- **4 bags, tabs 0–3; 25 slots per bag.** The wire address is the **(`SourceBagTab`, `SourceSlotIndex`) pair** — the tab picks the bag, `SlotIndex` is **0-based within that bag**. There is **no flattened 0..99 index on the wire**; the client maps a UI slot to (tab, index).
- Absolute (flattened) form, if the server keeps one: `absoluteSlot = (tab + 1) * 25 + localSlot`. The **leading 25-entry block (absolute 0..24) is reserved** (equipment/base), so tab 0 starts at absolute 25.
- UI side matches: `InventoryBags_C` has `activeTab`, `Bag1_slot … Bag4_slot` (4 bags) and `BaseIndex` = the per-tab base `(tab+1)*25`. The inventory widget containers are resolved via `UIBase.FindContainerForWidgetClass` @0x1455D9030.
- **Per-bag slot layout ("container 4"):** each of the 4 bag tabs is a flat 25-slot grid (`Bag{1..4}_slot`), slot index 0..24, addressed as above. A worn bag item populates its tab via `BagItemInit` and clears it via `BagItemRemove`.

## Item-use carrier from the bag (G-P3-42)
There is **no dedicated bag-use opcode.** In the official 2026-12-12 session every potion/consumable use from the bag was sent as a **c2s `0x19` cast of the item's magic** (the `CastItemMagic` path — the item carries a magic id; the 0x19 skill-cast wire is documented in phase-3's m-2 note), answered by **s2c `0x20`** plus **`UpdateInventoryNativeRobItemClinet`** (the inventory writeback decrementing the stack by one). So: bag/consumable use rides the same 0x19 skill-cast path as skills; the cast's landing judges and consumes the item (one piece per accepted cast; a refused cast keeps it).

## Open points (need the `GetTabBagIndex` kismet or a two-worn-bag observation — Ghidra was down)
From the prior gap list, still unresolved and best confirmed by reading `Inventoryv2_C.GetTabBagIndex` bytecode or observing a client with two bags worn:
1. The exact **tab-0 base** (0 vs 25) — whether the UI counts the reserved 25-block (possible off-by-one in the absolute formula).
2. **Which worn bag opens which tab** (bag item → tab assignment order).
3. Where **`InvToBag` / `BagtoToInv`** take their target slot when `TargetSlotIndex` is a hint vs an exact slot.
4. **`Amount` below the whole stack** — split-into-bag behaviour (bag moves *can* carry a partial `Amount`, unlike the main-inventory 0x30 which has no count; confirm whether a partial bag move splits the stack).
5. Precise **`BagItemInit` / `BagItemRemove`** payloads on bag equip/unequip, and the **`RobBagExpansionSlots`** request/response.

(Per-bag count **25** and bag cap **4** are decompile-solid; the above are the residual off-by-one / target-resolution questions.)

## Live close (2026-12-19) — bag index mapping SETTLED, prior off-by-one corrected
Live read of the in-world pawn (dumper injected pid 44240, local-only, read-only). There are **three separate `InventorySlotInfo` arrays on the pawn**, not one flattened index:
| Array | pawn offset | count | `SlotNumber` meaning |
|---|---|---|---|
| `EquipmentArray` | `0x10F0` (4336) | 40 | = `EquipmentType` (the equip slot), base 0 |
| `InventoryArray` (main bag) | `0x1E10` (7696) | **32** | = the array index directly, **base 0** (verified: occupied slots show SlotNumber 0,6,8,9,10,11,12,13,14,15 == their index) |
| `BagsArray` (the 4 worn bags) | `0x11D8` (4568) | **100** (4 × 25) | = `tab*25 + slot`, **base 0** |

**Corrections to the G-P3-41 static pass:**
- There is **no reserved leading 25-slot block** and the base is **not** `(tab+1)*25`. The bags live in their **own dedicated 100-slot `BagsArray`**; bag absolute index = **`SourceBagTab*25 + SourceSlotIndex`** with **tab 0 starting at 0** (tab0→0..24, tab1→25..49, tab2→50..74, tab3→75..99). The earlier `(tab+1)*25 + localSlot` + reserved-block formula conflated three distinct arrays into one flat index and is **wrong**; the per-bag count 25 and bag cap 4 were right.
- The **main inventory is 32 slots** (not 25), its own array at `+0x1E10`; `SlotNumber` is the plain 0-based index. (This `+0x1E10` is the same array the skill/stat-reset payment `MMONativePlayer_ConsumeRedistributionItem` scans — cross-confirms the offset.)
- `ServerBagProcess`/`ClinetBagProcess` address the bag as `(SourceBagTab 0..3, SourceSlotIndex 0..24)`; the native side resolves it into `BagsArray[tab*25+slot]`. `BagtoToInv`/`InvToBag` move between `BagsArray` and the 32-slot `InventoryArray`.

**Server rule:** keep bags as a flat 100-slot store indexed `tab*25+slot` (tab-0 base 0); main inventory as a 32-slot store, index 0-based; equipment as the 40-slot `EquipmentType`-indexed store. No off-by-one, no reserved block. (Bags were empty at read time, so the live `SlotNumber` of an occupied bag slot wasn't captured, but the dedicated 100-slot array + the main-inventory SlotNumber==index evidence make `tab*25+slot` base-0 unambiguous.)

## Q7-1 / Q7-2 — ServerBagProcess server impl (static, 2026-12-19)
`ServerBagProcess_Impl` @**0x1457B52A0** (pawn vtable `+0xF08`): `(player, Opr:u8, SourceBagTab:u32, SourceSlotIndex:i32, TargetSlotIndex:i32, Amount:i32)`. Arrays (pointer-indexed on the pawn): **bag = `player[0x23b]` data (= pawn+0x11D8 `BagsArray`, size `player[0x23c]`)**, **inventory = `player[0x3c2]` (= pawn+0x1E10 `InventoryArray`, size `player[0x3c3]`)**. Guards: refuse while `player+0x1de ∈ 3..10` (trading/busy) and when `_DAT_14c48df38` bit 0x1a is set → **"Disabled!"** (`ServerBagProcess_Log01`). `SourceBagTab > 3` → ignored (**4 tabs**).

Per `Opr` (`MMOBagInvOpr`):
- **0 BagToBag:** swap `BagsArray[SourceSlotIndex] ↔ BagsArray[TargetSlotIndex]` (both validated `< player[0x23c]`).
- **1 BagtoToInv:** move `BagsArray[SourceSlotIndex]` → inventory (target `TargetSlotIndex`), `Amount` units; weight check (`player+0x254 + itemWeight*Amount ≤ player+0x129c`), stack-merge to **9999**, empties the source when `Amount` == stack.
- **2 InvToBag:** move inventory[SourceSlotIndex] → `BagsArray` within the tab's 25-slot window — **`SourceBagTab*0x19 ≤ TargetSlotIndex < SourceBagTab*0x19 + 0x19`**, i.e. **`tab*25 .. tab*25+25`, tab-0 base 0** (settles the G-P3-41 off-by-one again, server-side). Tab 2 (`SourceBagTab==2`) is a **stackable-only** material bag (`"You can put only stackable items in this bag."`). Each tab is gated by its expansion counter (`player[0x21e] + 0x7b8/0x834/0x96c/0xeb4`).
- **3 BagItemInit = use a Bag-Expansion item:** switch on the item id — **`0x29B951F9` Bag Expansion, `0x29B955E1` Material Bag Expansion, `0x29B959C9` Crafted Bag Expansion** — unlocks a bag slot block (counters at `player[0x21e]+0x7b8/0x958/0xea0`), sets an expiry (`+0xE10` secs). "Slot's are full" when maxed.
- **4 BagItemRemove:** the inverse (clears a bag slot block); shares the index guards.

**Reply (Q7-1):** every op calls **`FUN_1454f0ca0(player, Opr, SourceBagTab, Source, Target, &newSourceSlot, &newTargetSlot)`** = the s2c `ClinetBagProcess` emit carrying the two updated `InventorySlotInfo`. **Error texts** (`ServerBagProcess_Log01..24`, each sent as a client toast): *Disabled!, Item number not found!, Amount not equal!, Item weight is too much!, Item number not equal!, Max Amount!, Item only empty slot!, Slot Error!, index not correct, You can put only stackable items in this bag., Couldn't use Bag Expansion! Slot's are full., Bad Item, Unknown Bag Expansion init error!, Invalid Item Slot!*.

**Q7-2** (bag equip = expansion): a "bag" is equipped by **using its expansion item via Opr 3** (the three ids above); its 25-slot tab then unlocks. Removing/expiry clears the block (Opr 4). (The exact handling of items left in a removed bag's slots is BP/kismet — queued.)

## Q7-2 tail — a removed or expired bag with items inside (cooked BP bytecode + native, 2026-12-19)
Source: `C:\riseonlinepoc\zendecoded\Content\MMO`, read with the fixed scratch disassembler (worktree `tmp/scripts/`, git-ignored; method in `re-player-trade.md` "T10-Q10-1"). Offsets: `disk 0x…` = absolute `.uexp` offset, `mem 0x…` = in-memory script offset. Plus one Ghidra re-read of `ServerBagProcess_Impl` @0x1457B52A0.

**`GetTabBagIndex` (base 0 confirmed).** `Inventoryv2_C.GetTabBagIndex(DragTargetSlot, DragSourceSlot)` (disk 0x1087a, 429 bytes in memory) does no arithmetic. It sets `DragTabIndex = -1`, then, if the target slot (else the source slot) `isBagsSlot`, copies the owning `Inventoryv2_C`'s `bagInvTabIndex` into `DragTabIndex`. The tab-to-array base is applied in `Inventoryv2_C.loadBagsItems(BagsArray, tabIndex)` (disk 0x15f5c): `SlotBegin = tabIndex * SlotCount`, slot `i` shows `BagsArray[SlotBegin + i]` for `i = 0 .. SlotCount-1`. That is `tab*25 + slot` with tab 0 at 0, as the live read found.

**Which equipment slot holds each bag.** `InventoryBags_C` labels tab 0..3 with the rental time of the equipment slots **19, 20, 23, 36** (`BagRentalTime(19)` disk 0x13d03 / mem 0x857, `(20)` disk 0x13f7a / mem 0xa42, `(23)` disk 0x14180 / mem 0xc04, `(36)` disk 0x1426b / mem 0xcab). `BagRentalTime(Slot)` reads `GetItemTableSlotInfo(Slot)`: `ItemNum == 0` → text "0d", else the `ExpirationTime` as a date (disk 0x1884). The native agrees. `ServerBagProcess_Impl` Opr 3 equips a Bag Expansion (`0x29B951F9`) into equipment slot 0x13 (19), or 0x14 (20) when 19 is taken; a Material Bag Expansion (`0x29B955E1`) into 0x17 (23); a Crafted Bag Expansion (`0x29B959C9`) into 0x24 (36). The "counters" `player[0x21e] + 0x7b8 / 0x820 / 0x958 / 0xea0` of the static pass above are `EquipmentArray[19 / 20 / 23 / 36].ItemNum` (`player[0x21e]` = pawn+0x10F0, `0x68` bytes per slot). The expiry `+0x7cc / 0x834 / 0x96c / 0xeb4` is that slot's `ExpirationTime` (+0x14), set to `item.Duration(+0xc) * 3600 + now`.

**What the client sends and receives.**
- The client sends Opr 0, 1, 2 from `Inventoryv2_C` drag and drop (`ServerBagProcess(0|1|2, …)` at disk 0xd168, 0x98e3 / 0xdb0f, 0x5b2b / 0xc8ba) and Opr 3 from `dialog_C.SetMagicBagVoucher` (`ServerBagProcess(3, 0, inventorySlot, 0, 0)`, `dialog.uexp` disk 0x34314). **No Blueprint sends Opr 4 `BagItemRemove`.**
- `ModularPlayerCharacter_C.OnClinetBagProcess(Opr, SourceBagTab, …)` (entry 189500, disk 0x88e4f / mem 0x2e43c): Opr 0 and 4 reload the bag tab `SourceBagTab` from `BagsArray`; Opr 1 and 2 call `InventoryYenile()` and reload the tab; Opr 3 calls `InventoryYenile()` only. The handler moves no item and shows no text. It redraws what the record put into the arrays.
- Tab switching in `InventoryBags_C` is not gated on a worn bag: each tab button sets `activeTab` and calls `loadBagsItems(BagsArray, activeTab)` whatever is in the bag slot (disk 0x13d0f .. 0x13e82).

**Correction to the static pass above ("4 BagItemRemove: the inverse").** `ServerBagProcess_Impl` has **no Opr 4 branch**. It handles `param_2` 0, 1, 2 and 3; any other value jumps to the cleanup label and sends nothing. So nothing in this build clears a bag's 25-slot block on removal through `ServerBagProcess`.

**Answer: what happens to items in a bag that is gone (expired or unequipped).**
- They stay in `BagsArray[tab*25 .. tab*25+24]`. No client or `ServerBagProcess` path moves them to the inventory or deletes them.
- **They can still be taken out:** Opr 1 `BagtoToInv` checks only the index ranges, the item, the weight and the stack. It does not check that the tab's bag exists or is unexpired.
- **Nothing new can be put in:** Opr 2 `InvToBag` requires `EquipmentArray[19|20|23|36].ItemNum ≥ 1` and `ExpirationTime > now` for the target tab (tab 2: slot 23). When the check fails it returns silently, with no text and no reply.
- **The removal itself is not blocked by the client BP.** No Blueprint path checks a bag's contents before unequipping or on expiry.

**Server rule:** keep a removed or expired bag's items in place. Serve Opr 1 out of that tab as usual. Refuse Opr 2 into it without a reply. Treat Opr 4 as a no-op, since the official impl has no branch for it.

**Not settled here:** whether the equipment unequip of slots 19/20/23/36 is refused while the tab holds items. That is the native equip/unequip handler (c2s 0x29/0x00), not `ServerBagProcess` and not BP. What the server does to an expired expansion item (removed from `EquipmentArray` or only left expired) is also open. A Ghidra read of the 0x29/0x00 server impl for slots 19/20/23/36 and of the expiry sweep would settle both, or a capture of a bag expiring with items inside.

## Task 7 reads (Ghidra, 2026-12-19): the full handler, the reply, the weight and item use
Read for the implementation (`crates/ro-game/src/item/bag/`). Addresses are this build's.

**`ServerBagProcess_Impl` (0x1457B52A0), in order.**
- Silent returns before any operation: the pawn's dead flag (`player[0x3a4]`), `+0xf41`, `m_bResHpType` (`player[0x1de]`) 3..=10 (gathering), a few engine state checks; then the global switch `_DAT_14c48df38` bit 0x1a sends `Disabled!` (Log01; this server has no such switch). `SourceBagTab > 3` (unsigned) ends the request. `Opr` other than 0..3 ends it.
- **0 `BagToBag`:** both indices must lie in `BagsArray` (else nothing); the two entries change places, each gets its new index as `SlotNumber`; reply. No tab, bag or item check.
- **1 `BagtoToInv`:** `Amount < 1` nothing; `SourceSlotIndex` outside `BagsArray` or `TargetSlotIndex` outside `InventoryArray`: Log09 `Your  item's index is not correct #1`; an empty source nothing; no item row: Log02; `Amount` above the stack: Log03; the item row's field at +8 is 0, or `carried + weight * Amount > max`: Log04; `FUN_145785750(item, Amount, flag 0, 1)` < 0 (no inventory slot takes it: a single item needs a free slot; a stack takes the first stack of its kind with room, or a free slot, and fails when a stack of its kind would pass 9999 first): Log04. An empty target: a single item with `Amount > 1` nothing; a stack when `0x14577C8B0(item, 1)` finds a stack of the kind (not flag 2) in the inventory: Log08 `Slot Error!`; else the target gets the item with `Amount` pieces. A filled target: another item Log05; a single item Log07; past 9999 Log06; else merged. The source loses `Amount` pieces and is cleared at 0. Reply, then `0x1457BE220(player, 1)`.
- **2 `InvToBag`:** the tab's bag first (silent): tab 0..3 need `EquipmentArray[19 | 20 | 23 | 36].ItemNum >= 1` and `ExpirationTime > now`; tab 2 marks the material bag. Then `Amount < 1` nothing; an index outside: Log17 (the same text as Log09); the target outside `tab*25 .. tab*25+24` nothing; an empty source or one with `bFlag` 18 (`ITEM_FLAG_WAITINGPROCESS`) nothing; no item row Log10; the material tab and a single item Log11; `Amount` above the stack Log12. An empty target: a single item with `Amount > 1` nothing; a stack when the tab's 25 slots hold the item already: Log16 `Slot Error!`; else moved with `Amount` pieces. A filled target: another item, `bFlag` or `ExpirationTime`: Log13; a single item Log15; past 9999 Log14; else merged. Reply, then `0x1457BE220(player, 1)`.
- **3 `BagItemInit`:** `SourceSlotIndex` outside `InventoryArray`: Log24 `Invalid Item Slot! #3`. Then the item number (an empty slot is 0): 700011001 → slot 19, or 20 when 19 holds an item, Log18 when both do; 700012001 → 23 or Log19; 700013001 → 36 or Log20; anything else Log21. The slot outside `EquipmentArray`: Log23. `FUN_1457BD7F0` equips the inventory entry in the slot; the slot not holding it then: Log22 `Bad Item #1`. `ExpirationTime = Duration * 3600 + now`; the inventory slot is cleared (the whole entry). Reply with `TargetSlotIndex` = the equipment slot and `TargetSlotInfo` = the equipment entry; no weight call.

**The refusal texts' carrier.** Each text goes to a call `(controller, 16, FText, 2, false, 2)` whose body is stripped from the client build (the label Ghidra gives it is wrong, `formulas-progression-loot.md` §0.2). Those are the fields of s2c 0x27/0x15 `write_log_from_server` in their order: `EPlayerStateMessageType::ErrorMsg` (16), the text, `ENativeSystemMessageType::Error` (2), no PvP reset, `ELogWindowTypeGroup::Item` (2). The server sends them there (`guessed`: the carrier is inferred from the argument list, no capture shows one). **No refusal sends `ClinetBagProcess`**: R3-01's "a refusal is the unchanged slots" is corrected.

**The client's reply handler, `ClinetBagProcess_Implementation` (0x145780110, pawn vtable +0xF00).** Operation 0 writes `SourceSlotInfo` into `BagsArray[SourceSlotIndex]` and `TargetSlotInfo` into `BagsArray[TargetSlotIndex]`; 1 into `BagsArray[Source]` and `InventoryArray[Target]`; 2 into `InventoryArray[Source]` and `BagsArray[Target]`; 3 into `InventoryArray[Source]` and equips `TargetSlotInfo` in the slot its `SlotNumber` names (`FUN_1457BD7F0`); 4 clears `BagsArray[Source]` when `Target == -1` (the server never sends it). Each index is range-checked against its array first. So both indices are the array indices (a bag side 0..99), not tab-relative.

**The carried weight, `0x1457BE220`.** It sums `InventoryArray` and `EquipmentArray` (a countable item as weight × amount), skips the equipment slots of mask `0x1000980000` (19, 20, 23, 36, the worn bags) and never reads `BagsArray`, then sends s2c 0x12 with the carried and maximum weight. The bags' contents and the worn bags carry no weight.

**Item use and the bags (G-P3-42).** `FlySkillConsume` (0x145785920) takes a cast's item with `RobItemItemID` (0x1457AECF0), which scans `InventoryArray` (+0x1E10) alone. A potion in a bag is not used by a cast; the client must move it to the inventory first. That the "use from the bag" of the 2026-12-12 session was a use from the main inventory is an inference from this body: the session's casts name no slot, and the observed character wore no bag. Whether another path uses an item out of `BagsArray` was not searched.

**The 0x31 bag list.** `BagsListDb` (`PlayerControllerNative` +0xC40) is read raw from s2c 0x31/0x01 like `InventoryListDb`; `MMOMakeBagsInverntoryPlayer` then writes every element with an item into the pawn's `BagsArray[SlotNumber]` (Blueprint bytecode, `docs/phase-4/re-bank.md`). The server fills it with every filled bag slot, `SlotNumber` the `BagsArray` index, as it fills the inventory list.

## Peer review follow-up (static Ghidra, 2026-12-19)
Three questions from the Task-7 official-behaviour review. All answered from the client binary (`RiseOnline-Win64-Shipping`, image base 0x140000000). `player` = the server pawn struct. No PII.

### QB-1 — using an item that lies in a worn bag
**`RobItemItemID` @0x1457AECF0 scans the 32-slot main inventory only.** Signature `(player, itemId:i32, count:i32, …)`. It loops `i = 0 .. player+0x1E18`, item at `*(player+0x1E10) + i*0x68`, and compares each slot's `ItemNum` (first i32) to `itemId`; on a match it calls the inner consume `FUN_1457af1b0`. It **never reads `BagsArray` (+0x11D8)**, and takes **no array pointer** — so no caller can redirect it to the bags.
- **Callers** (`FUN_14555aa70`, `1455cda00`, `1455cf2f0`, `14567d5b0`, `14567ee70`, `145688e50`, `14577ade0`, `MMONativePlayer_FlySkillConsume_body`): none passes `BagsArray`; all consume from the main inventory.
- **Inner consume `FUN_1457af1b0`** indexes `player[0x3c2]`/`player[0x3c3]` — the **same** `+0x1E10`/`+0x1E18` main-inventory array/count — so the decrement is main-inventory-only too.
- **Cast-landing `FUN_14577ade0`** (the 0x19 skill/item-magic cast judge) pays the item cost at `param_3+0x6c` via `RobItemItemID(player, itemId, …)` plus one **inline scan of `+0x1E10`** for a specific item — again main inventory only.

**Answer:** the server's item-use/consume path (including the 0x19 cast landing) resolves the item **by id in the 32-slot main inventory**. A potion that lies **only in a worn bag cannot be consumed** by it — the scan does not reach `BagsArray`. For a bag item to be usable the client must first move it to the main inventory (`ServerBagProcess` Opr 1 `BagtoToInv`). The earlier note that "bag use rides c2s 0x19 with no own opcode" therefore describes **main-inventory** use; a true worn-bag item has no server consume path without a prior `BagtoToInv`.
- *Client affordance (whether `Inventoryv2`/`InventoryBags` even offers "use" on a bag-tab slot, or auto-moves first) is a Blueprint read — not done this pass; the native side above is decisive for the server.*
- **Server rule:** on a 0x19 item-magic cast, resolve the paid item in the main 32-slot inventory only. Do not consume from `BagsArray`. If building a "use from bag" convenience, do a `BagtoToInv` first, then the normal main-inventory consume.

### QB-2 — bag rental on unequip and on re-wear
A "bag" is the **Bag-Expansion voucher consumed into an equipment slot** (QB-2/Q7-2): `ServerBagProcess_Impl` @0x1457B52A0 Opr 3 (`BagItemInit`) puts `0x29B951F9` Bag → equip slot **19** (or 20 if 19 taken), `0x29B955E1` Material → **23**, `0x29B959C9` Crafted → **36**.
- **Expiry set on wear (confirmed):** `EquipmentArray[slot] + 0x14 (ExpirationTime) = item.Duration(instanceSlot+0xc) * 0xE10 (3600) + now(_DAT_14c48cd88)`. So every successful voucher use writes a **fresh** `Duration×3600 + now` — a 720 h voucher → `720×3600 + now`, regardless of any prior value. **Re-wearing does give fresh full time.**
- **But re-wear is refused while the slot is occupied.** Opr 3 checks the target slot's `ItemNum`: Material (`+0x958`) and Crafted (`+0xEA0`) → `>0` yields **"Couldn't use … Bag Expansion! Slot's are full."**; basic Bag tries slot 19 (`+0x7B8`), and if occupied falls back to slot 20 (`+0x820`), else "full". The occupancy test is on `ItemNum`, **not** on expiry — so to renew you must first get `ItemNum` back to 0 (expiry sweep or unequip), then use a new voucher for the fresh 720 h. You cannot "top up" an already-worn bag.
- **Input to an expired bag is live-gated.** Opr 2 (`InvToBag`) requires, for the target tab's slot, `ItemNum ≥ 1` **and** `ExpirationTime > now` (read live against `_DAT_14c48cd88`); tab 2 (slot 23) additionally sets the stackable-only flag. On failure it returns **silently** (no reply, no text). So an expired/empty bag **silently refuses new items**.
- **Taking items out is never gated.** Opr 1 (`BagtoToInv`) checks only index ranges, item-found, amount and weight — **no bag-exists/expiry check**. Items in an expired or cleared bag are always removable.
- **Is unequip with items inside refused?** Not resolvable from `ServerBagProcess` — it has no unequip/remove branch (no Opr 4). The generic equipment writer is `FUN_1457bd7f0(player, slot, itemId, &slotInfo)` (clears the slot when `itemId==0`/mismatch, then re-sums stats); `FUN_14579f860` clears equipment slots matching a handle (`+0x60==0x0e`). Neither checks the bag's `BagsArray` contents before clearing. The **generic c2s 0x29/0x00 unequip handler** for slots 19/20/23/36 and the **item-rental expiry sweep** that zeroes an expired slot's `ItemNum` were **not located** this pass (the rental-delete enum `EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut` has no code xref — it is in the per-tick item-time scan, not in the bag code).

**Server rules (confirmed):** wear/renew sets `ExpirationTime = Duration×3600 + now` fresh; refuse a new voucher into an occupied slot ("Slot's are full"); keep `BagsArray` contents across expiry/removal; serve Opr 1 out of any tab unconditionally; silently refuse Opr 2 into an expired/empty bag. **Still to settle (route):** whether 0x29/0x00 unequip of a bag slot is refused when the tab holds items, and exactly what the rental sweep does on expiry (it must zero the slot `ItemNum` for renewal to be possible — implement a sweep that, when `ExpirationTime ≤ now`, clears the equipment-slot `ItemNum`/`ExpirationTime` and leaves `BagsArray[tab*25..+24]` untouched).

### QB-3 — the "weight bonus" of a worn bag (RE-CORRECTED 2026-12-20; peer T12 was right)
**My 2026-12-19 "correction" was wrong. The original `+0x48 → +0x130C` reading is correct.** I had traced only `FUN_1457bf640` and the `AddItemBonusByType` callers, and **missed two things**: (a) `FUN_1457bf640` *skips bag slots* in its rune loop, and (b) a second function `FUN_1457be220` (called at the end of `FUN_1457bf640`) reads item template `+0x48` straight into `+0x130C` for the bag slots. The peer's T12 reading holds on all three points, verified below in the binary, and matches their measurement (level-82 Priest's worn items → her official max weight **19350** exactly).

`player+0x130C = m_sMaxWeightBonus` (i32, tcp.md:837) is zeroed once per recompute (at the top of `FUN_1457bf640`) and then fed by **three** accumulating paths:

**(1) Worn bag → template `+0x48` (the real bag contribution).** `FUN_1457be220` @0x1457BE220 (tail call of `FUN_1457bf640`) walks the 40 equipment slots. For slot index in the bitmask `RSI = 0x1000980000` — bits **{19, 20, 23, 36}**, exactly the bag equip slots — it does, at **0x1457BE4AA / …4AD**:
```
BT RSI,R9 ; JNC → non-bag path
MOV EAX,[RDX+0x48]        ; RDX = ITEMTABLE row (player+0x2dd8 + slot*0xF8)
ADD [RBX+0x130c],EAX      ; m_sMaxWeightBonus += template Duration column
```
For the three bag vouchers that column (= `Duration`, formulas-skill-damage.md:124) is **720**, so **each worn bag adds 720** to max-weight bonus. (For every non-bag slot the same loop instead adds template `+0x44` to the carry-weight accumulator `+0x12a0`; bag slots are diverted to `+0x130C` by the mask.) So the bag's `+0x48` column does double duty: Opr 3 reads it as rental hours (`×3600`, QB-2) **and** this loop reads it as the max-weight bonus.

**(2) Non-bag gear → type-27 rune, via `AddItemBonusByType`.** `FUN_1457bf640`'s per-slot body applies that item instance's four rolled-bonus entries (type `+0x1a/+0x2a/+0x3a/+0x4a`, amount `+0x1c/…/+0x4c`) via `AddItemBonusByType` @0x1457BD490, whose **case 0x1B (type 27)** does `+0x130C += amount`. **BUT** this body is gated by a switch on the slot index that **`break`s (applies nothing) for slots 0x13,0x14,0x17–0x1E,0x24 = 19,20,23–30,36** — i.e. the bag/expansion slots. **So a type-27 rune on a worn bag is skipped; type-27 only reaches `+0x130C` from ordinary (non-bag) equipment.**

**(3) Set bonuses → `MMONativePlayer_ApplyItemSetBonusToRecalc` @0x14577A550** adds its set-row field `param_2[0x1b]` to `+0x130C` (`*(player+0x130c) += param_2[0x1b]`). Active set rows contribute too.

**Answer:**
- **Unit:** weight points (i32). Raises max carry weight (checked against `player+0x129c` in the Opr 1 weight gate; `+0x12a0` holds the separate carried-weight sum).
- **Per bag / by how much:** **720 per worn bag**, from template `+0x48`, for slots 19/20/23/36 — *not* from a rune. A bag's own type-27 rune (if any) is **ignored** (slot skipped in path 2).
- **Do several add up?** Yes — all three paths are `+=` over a from-zero re-sum, so 4 bags = 4×720 toward the bonus, plus any type-27 on non-bag gear, plus set rows.
- **Does it go away on remove/expire?** Yes — full re-sum from zero on every equip change; an emptied/expired bag slot is no longer counted.

**Doc status:** the earlier "`+0x48` is only Duration, never weight" line is **struck**. Correct model: `+0x130C` = Σ(worn-bag template `+0x48`, slots 19/20/23/36, via `FUN_1457be220`) + Σ(type-27 runes on **non-bag** gear via `AddItemBonusByType`) + Σ(active set rows' word `+0x1b`). Peer's Rust server already follows this; nothing blocked.

**Not settled.** Whether an unequip of slots 19/20/23/36 (c2s 0x29/0x00) is refused while the tab holds items, and what it does with the rental time left; the body of the official expiry sweep. This server allows the unequip (the items stay, operation 1 takes them out). `docs/phase-3/guessed-values.md` (rows P4 T7) registers what follows. `RobBagExpansionSlots(iBagIndex)` stays unread (not served).

**The rental on this server (QB-2).** Operation 3 gives a bag without an expiry `now + Duration * 3600`. A bag that was worn before keeps its expiry and an expired one is refused (`Bad Item #1`): the official body would start a full rental on every wear, and whether the official unequip prevents that is unread. When a rental ends, the bag is deleted as every expired item is (next paragraph); the contents of its tab stay in `BagsArray`.

**Expired items on this server (K191, `ro_game::item::expiry`).** Once per second every item whose `ExpirationTime` has come is deleted wherever the character holds it: worn, in the inventory, in a bag. All of them go in one logged transaction per player (`DeleteOperationExpirationItemTimeOut`, 14, one log row per item). No flag protects an item. A slot that a pending exchange holds waits for its end. What ended while the owner was offline goes after the next entry, once the UDP join is written. The client hears a worn item as s2c 0x29/0x01 with the emptied slot (and 0x29/0x02, the owner and the observers), an inventory slot as `UpdateInventoryNativeRobItemClinet` with `IsRemove`, and a bag slot as `ClinetBagProcess` with operation 4 and target -1: `ClinetBagProcess_Implementation` `0x145780110` clears `BagsArray[SourceSlotIndex]` for operation 4 only when the target is -1. That the official server uses these records at an expiry is guessed. Items inside an expired bag stay, can be taken out (operation 1), and end by their own times.

**This server's rules over the official body (K186, amended by K192).** Operation 0 swaps two bag slots and never merges, as the official body does. Operations 1 and 2 (bag and main inventory, both directions) merge a whole stack into a stack of its kind; a sum past 9999 is refused with `Max Amount!` (official). Nothing is split. Stacks that differ in anything but their pieces do not merge (the official operation 1 compares only the item number).

## The give-item receive notice `UpdateInventoryNativeGiveItem` — RE + live bug (2026-12-21)

Raised by the peer: a GM `give_item` placed 11 items into inventory slots 3, 4 and 23–31 **server-side** (the server's own inventory view confirms), but the client showed nothing. What the client handler does and what it needs:

**The call chain (Ghidra, native `MMO_Native_Player`):**
- UFunction `UpdateInventoryNativeGiveItem` @`0x1455771D0` is the **exec-thunk**: it parses the three params off the FFrame — `ChangeInventtiryList` (array), `ItemNum` (i32), `Amount` (i32) — then tail-calls the object virtual at **pawn-vtable+0xB08** = `0x1457C48F0` (a 5-byte jmp thunk) → the real body **`FUN_145506af0`**.
- `FUN_145506af0(pawn, listPtr, ItemNum, Amount)`: reads the array header (`Data@+0`, `Count@+8`); when the gate bit is **clear** — `((*(u8*)(FUN_1415c8980()+0xD8)) & 0x80) == 0` — it **mallocs a copy of the list at 104-byte stride** (`memcpy(dst, src, Count*0x68)`; 0x68 = 104 = `InventorySlotInfo` size), appends `ItemNum`/`Amount`, and calls the **apply virtual at pawn-vtable+0x250** = `0x1427DFDE0` — the routine that writes the slots into the inventory and refreshes the UI. If the gate bit is **set**, it instead calls pawn-vtable+0xB00 = `0x1412B41B0`, which is the **same stripped no-op stub as `Server_SwitchPremiumType`** (does nothing). On a real game client the apply path runs.

**So the handler WRITES slots — it is not a toast-only notice.** The slot write comes from the `ChangeInventtiryList` entries, each an `InventorySlotInfo` (same 104-byte struct as `InventoryArray`): `{ItemNum@0 i32, Amount@4 i32, SlotNumber@8 i32, Duration@12 i32, RemainingRentalTime@16 i32, ExpirationTime@20 i32, Ruin@24 ItemRuinSlot[64B], SerialNum@88 i64, bFlag@96 u8}`. **Each entry carries its own `SlotNumber`** = the target slot; the list holds the changed/filled slots only (empty slots absent — matches `inventory_slot.md` decision 3). `ItemNum`/`Amount` are the extra scalars for the "received N×item" message.

**What the client needs to show a new item in an empty slot:** `UpdateInventoryNativeGiveItem` **with a populated `ChangeInventtiryList`** — one `InventorySlotInfo` per changed slot, `SlotNumber` set to the real slot (3, 4, 23…31), `ItemNum`/`Amount`/`Duration`/etc filled. It is the correct record for a GM give / test-shop give. Alternatives the client also honours: `ClientReceiveLoot(slot,…)` (a *purchase* uses this per `guessed-values.md` L144, not the give notice), a full `UpdateInventory(ItemsArray)` snapshot, or the 0x31 inventory block. If the give is announced with an **empty list or entries without a correct `SlotNumber`**, the apply virtual writes nothing and the slot stays empty.

**Live confirm (read-only, game 34732, local server):** the client `InventoryArray` (`ModularPlayerCharacter_C` @+0x1E10, count 32 / max 39) showed **slot 3 and slot 4 = `ItemNum=0, Amount=0` (empty)** — the server's give had not reached the client array. In the same session, local equip/unequip of gear did **not** move the client's `MaxHp`/`m_TotalPhysicalDefenseAll`/`m_TotalGearScore` either (they stayed 3239 / 44 / 30 across an armor-off and an HP-accessory-on) — i.e. the client does not recompute these locally; they are server-pushed. Both point to the same gap: **the 2f2f7fd7 build's server isn't delivering the inventory/stat state to the client** (either not emitting `UpdateInventoryNativeGiveItem` for the admin give, or emitting it with a list that lacks correct per-slot `SlotNumber` entries). Fix is server-side: emit the give notice with a fully-populated `ChangeInventtiryList`.

**Correction (Phase 4 Task 29, 2026-12-21): the give record alone writes no slot.** The two branches of `FUN_145506af0` have the shape of UHT's call of a BlueprintNativeEvent (`if (!Func->GetOwnerClass()->HasAnyClassFlags(CLASS_Native)) ProcessEvent(Func, &Parms); else Func_Implementation(...)`): the event is `MMO_Native_Player.UpdateInventoryBluePrintGiveItem` (`0x145576F30` in `ufunction-native-map.json`), and the tested bit 0x80 is the value of `CLASS_Native` (an inference from the shape; the offset `+0xD8` was not matched against the build's `UClass` layout). A Blueprint override makes the owner class a Blueprint class (bit clear): the list is copied into the parameters and `ProcessEvent` (vtable+0x250) runs the override. Without one the bit is set and the empty native body (vtable+0xB00, the stripped stub) runs. No cooked Blueprint of the client names `UpdateInventoryBluePrintGiveItem` or `UpdateInventoryNativeGiveItem` (byte search of every `.uasset`/`.uexp` under `C:\riseonlinepoc\zendecoded\Content`; the same search finds `UpdateSortInventory`, `ClientReceiveLoot` and `MMOMakeInverntoryPlayer` in `MMOPlayerCharacter.uasset`), so nothing overrides the event and the record changes nothing on a real client. Our server's frame was right (Task 29's wire test decodes the list with the filled slot). The fix sends, per inventory slot a give filled, `ClientReceiveLoot(NewItem, false)` (the purchase's record, which the client writes into `InventoryArray`), then the give record as before (`docs/phase-3/guessed-values.md`, the receive notice).
