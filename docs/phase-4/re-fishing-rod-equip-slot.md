# P4-ROD — the equipment slot of a fishing rod and the gathering tools

Static RE for the peer's fishing blocker, **reconciled against the official captures**
(capture wins over static inference, K33). No live client. Sources: the cooked client's
native bodies (Ghidra, image base `0x140000000`, live == Ghidra addrs), the decoded
Blueprints (`kismet/bp.py`, ROOT `zendecoded/Content/MMO`), the verified enum dump
(`docs/protocol/enums.md`), the item table (`docs/data/tables/item.md`), the gathering-tool
ram dump (`data/builds/2026-12-04/dump_ram_GATHERING_TOOLS.jsonl`), and the decoded worn
items of 25 other players (`data/tcp-world-actors.json`, TCP `0x03` full bodies).

> **Correction history:** the first version of this doc claimed *all eight* gathering
> kinds equip to the hand and "drop the 150-157 → 24-30 rule." That was wrong — I over-
> trusted one native (`ItemEquipmentType`) and ignored the capture. The captures prove the
> **seven non-fishing tools do sit in slots 24-30**; only the **fishing rod** goes to the
> hand. This version is corrected and capture-backed.

## TL;DR (the fix)

- **Fishing rod (kind 153, item `Slot` code 3) → the WEAPON HAND**, slot **6 `WeaponRight`**,
  **two-handed** (reserves 8). *Not* positively seen worn in captures (no player had a rod
  equipped), but supported by: its item `Slot` code 3 (the two-handed-right weapon code, which
  the server puts in slot 6 — 4 observed), the fishing mechanic reading the hand, and its
  absence from the 71 worn tools in 24-30. **Keep "move the rod to the hand".**
- **The other 7 gathering tools → craft slots 24-30** (capture-proven, 71 worn items, 1:1
  below). **Your server is correct to keep these in 24-30.**
- **The client never chooses a craft slot.** Equipping from the bag sends
  `ServerUseItem(index, IsEquipmentSlot=false, EquipmentType=105 None)` — the **server**
  places the tool in 24-30 (or the rod in 6) by the item's kind / `Slot` code.

## 1. The capture-proven kind → craft-slot table (answers Q1; this is the G-P3-66 1:1)

From `data/tcp-world-actors.json` (25 players' `0x03` full bodies), every item worn in
`EquipmentArray` slots 24-30, kind resolved by `itemNum` against the 979-row gathering-tool
ram dump. **0 unmapped**, each slot holds exactly one kind:

| `EquipmentType` slot | enum name | gathering kind | profession | worn count |
|---|---|---|---|---|
| 24 | `CRAFTITEM_TYPE1` | **154** | Harvesting | 11 |
| 25 | `CRAFTITEM_TYPE2` | **157** | Herbalism | 10 |
| 26 | `CRAFTITEM_TYPE3` | **156** | Skinning | 10 |
| 27 | `CRAFTITEM_TYPE4` | **155** | Archaeology | 10 |
| 28 | `CRAFTITEM_TYPE5` | **150** | Mining | 10 |
| 29 | `CRAFTITEM_MINING` | **152** | Quarrying | 8 |
| 30 | `CRAFTITEM_WOOD` | **151** | Woodcutting | 12 |

**The slot enum names are NOT aligned with the tool's profession** (e.g. `CRAFTITEM_MINING`
(29) holds **Quarrying** 152, not mining; **Mining** 150 is in `CRAFTITEM_TYPE5` (28);
`CRAFTITEM_WOOD` (30) does hold Woodcutting 151). Use the empirical kind→slot column, not the
name. Total = 71 (matches `item.md` §4). **Fishing (kind 153): 0 of 71** — no rod was worn by
any observed player, so fishing is not in 24-30.

This correlates 1:1 with `IsCraftingEquipment`'s per-kind classification byte (§3):

| kind | profession | `IsCraftingEquipment` class | worn slot |
|---|---|---|---|
| 153 | Fishing | 1 | hand (6) — see §2 |
| 151 | Woodcutting | 2 | 30 |
| 152 | Quarrying | 3 | 29 |
| 150 | Mining | 4 | 28 |
| 155 | Archaeology | 5 | 27 |
| 156 | Skinning | 7 | 26 |
| 154 | Harvesting | 13 (0xd) | 24 |
| 157 | Herbalism | 18 (0x12) | 25 |

(No simple arithmetic class→slot formula; treat the kind→slot column as the table of record.)

## 2. How tools reach those slots (answers Q2): the server places them, the client sends None

- **Equip from the bag** (right-click or drag onto the paperdoll) is sent by the inventory
  widgets as **`ServerUseItem(SlotIndex, IsEquipmentSlot, EquipmentSlotType)`**, NOT
  `ServerEquipItem`:
  - `Inventoryv2.ClickRightBoundButton` and `ExecuteUbergraph_Inventoryv2`:
    **`ServerUseItem(SlotItemInfo.Index, false, 105)`** — `105 = EquipmentType::None`.
  - `Equipmentv2` (dragging *from* an equip slot): `ServerUseItem(DraggedSlot.Index,
    SlotItemInfo.IsEquipmentSlot, SlotItemInfo.EquipmentType)`.
- So for a bag→equip the client sends the **bag index + `None` (105)** and does **not name a
  target slot**. **The server chooses the slot.** For a gathering tool the server places it in
  its craft slot 24-30 (table §1); for the rod (item `Slot` code 3) in the hand (6). The
  client then applies the server's `0x29/01 OnNativeEquipItemClinet` record, whose
  `slotNumber` is the authoritative 24-30 (or 6).
- **No client code names slots 24-30.** The literal `CRAFTITEM` is in zero Blueprints;
  `ServerEquipItem` / `GetWeaponSlot` / `ItemEquipmentType` exist only in `ModularPlayerCharacter`.
  The small `EquipmentSlotType` enum (0-14) cannot express 24-30 either. The 24-30 assignment
  is therefore **server-authoritative by kind** — exactly what the captured worn state shows.
- `MMOUtility.ItemEquipmentType` @`0x1455476D0` (body `FUN_145746060`) is only the client's
  **local weapon-slot helper** (via `GetWeaponSlot` E137): it switches on the item `Slot` byte
  (`row+0x35`) and returns code 3 → `103 WeaponRightTwo`, codes 113-119 → `6 WeaponRight`,
  default → `105 None`. Its result for codes 113-119 (6) is **not** the worn slot the server
  assigns (24-30) — so it does not govern tool placement. It matters only for the rod, whose
  code 3 → two-handed right (consistent with the hand).

## 3. `IsCraftingEquipment` — classifier/level-gate, not a slot producer

`MMOUtility.IsCraftingEquipment` @`0x145542AD0` (`FUN_145542ad0`) classifies by the row
craft-type byte (`0x96..0x9D` = 150..157) and writes a profession-level requirement
(sub-byte 1→1, 2→10, 3→20, 0x21→30, 0x24→40, 0x27→50) and a per-kind class byte (0x96→4,
0x97→2, 0x98→3, **0x99 fishing→1**, 0x9a→13, 0x9b→5, 0x9c→7, 0x9d→18); returns true for a
craft tool. Its only caller is the BP level-gate validator
`ModularPlayerCharacter_C."Equip Item Check Gathering Validator"` (E95), which feeds the
class into `getCraftingLevelByAllAssetDB(…, PlayerCraftArray, …)` and compares with the tool
row's `ReqLevel..ReqLevelMax`. It assigns **no slot**; but its per-kind class byte is the key
that correlates 1:1 with the observed slots (§1), so the server almost certainly uses the same
classification to pick 24-30. (The level gate also needs a non-empty `PlayerCraftArray` from
s2c `ClientReciveCraftInfo`; zero-filled → even a common tool fails, see E2E-A2.)

## 4. Two-handed rule (Q3)

Rod = `WeaponRightTwo` (103), two-handed. `ModularPlayerCharacter_C.IsTwoSlotDolu` (E182)
returns true when the target is slot 6 or 8 **and** `SilahCompenetLeft.IsTwoSlot ||
SilahCompenetRight.IsTwoSlot`. Displacement is **server-driven** (E2E-A Q3): the client does
not pre-empty the hand; when a two-handed item is equipped over an occupied hand the **server
must emit the unequip/move-to-bag record** (`0x29/01` with `ItemNum=0` on the freed hand) for
the displaced item(s); the client then clears them. No manual "unequip first" is required.

## 5. Captures show no rod equipped (Q4)

No fishing rod (ids `191381000..191389010`, 29 `MMOFishEquip`, `fishing_rod.md`) appears in
any decoded worn slot (0 of 71 craft-slot items; none in hand slots 6/8 either). The
observed players were not fishers. The item `Slot`-code-3 class (two-handed right — rods,
staves, 2H swords) was observed 4× in slot 6, consistent with where a rod would land, but a
rod was not positively identified worn. So **the rod→slot-6 placement rests on the item
`Slot` code 3 + the fishing mechanic + its absence from 24-30, not on a captured worn rod** —
a live equip-a-rod read (or an official capture with a fisher) would close it outright.

## 6. Mounted attack / cast (Q5, lower priority)

No client gate blocks attacking/casting while mounted, and no client attack→dismount:
`IsMount` (replicated int @+0xCB8/3256, = mount item id, `re-mount-pet.md` §12a) is read only
in the animation path (`GetNativeAnimStateInstance`, `UpdateAnimData` → montage blend). The
native attack gate `MMONativePlayer_RAttackReadyGate` (via `TryRAttackFire` @`0x145576430`)
checks a busy-virtual (`vtable+0x1060`), `DAT_14c48f1e3`, and the attack-interval cooldown
(`player[0x39a]`) — **not** mount state. `CanAttack` @`0x14550CB30` is a thunk into a virtual
at `vtable+0xFA0` (body not decompiled). A "mounted can't attack / attack dismounts" rule, if
any, is server/native-virtual — **needs a capture or the server body** (consistent with
`re-mount-pet.md` §5: damage/attack dismount is a native/server rule, not in the client BP).

## Addresses / assets

- `MMOUtility.ItemEquipmentType` @`0x1455476D0` (body `FUN_145746060`); `IsCraftingEquipment` @`0x145542AD0` (`FUN_145542ad0`)
- `ServerUseItem(SlotIndex, IsEquipmentSlot, EquipmentSlotType)` — inventory equip send (`Inventoryv2`, `Equipmentv2`); client sends `None (105)` for a bag→equip, server picks the slot
- `ServerEquipItem(ItemId, Type)` @`0x145561840` — the typed equip thunk (server-folded impl)
- BP `ModularPlayerCharacter`: `GetWeaponSlot` E137, `IsTwoSlotDolu` E182, `Equip Item Check Gathering Validator` E95
- `SocialSystemNativeComponet.Server_PossesFishSlot` @`0x1455EC270` (c2s fishing-start), `Client_WacthFish` @`0x1455D84C0`
- `MMONativePlayer_RAttackReadyGate`, `TryRAttackFire` @`0x145576430`, `CanAttack` @`0x14550CB30`
- Data: `data/tcp-world-actors.json` (worn bodies), `data/builds/2026-12-04/dump_ram_GATHERING_TOOLS.jsonl` (id→kind), `item.md` §4 (slot-code→EquipmentType), `fishing_rod.md`
- Enums (`docs/protocol/enums.md`): `EquipmentType` (WeaponRight=6, WeaponLeft=8, WeaponRightTwo=103, CRAFTITEM_TYPE1..5=24..28, CRAFTITEM_MINING=29, CRAFTITEM_WOOD=30), `EItemClass` (gathering tools 150..157)
