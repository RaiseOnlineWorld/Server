# Matrix-86 — four parent-class "wire" items closed statically

Build 3794 (= 17.0.1). Static / file-based RE only (no Ghidra, no live, no ue5cedumper). These four
matrix-86 rows were left **open** by the ModularPlayerCharacter_C passes
(`re-matrix86-modularplayer-46-59.md`) because the RPC is declared on a **parent** class whose Kismet
dump was not on disk at the time. This pass re-exported the parent uassets **with StatementIndex
offsets** via the project `bp-dump` path (CUE4Parse, `ReadScriptData=true`, usmap
`RiseOnline-Win64-Shipping-Ingame_1701.usmap`) and decompiled the handlers. All four are now resolved.

Sources
- **bp-dump** (offset-carrying BP JSON): `scratchpad/bp-dump/bin/Release/net10.0/bp-dump.exe`.
  - `MMOPlayerCharacter_C` → `scratchpad/bp-mmopchar31/…MMOPlayerCharacter.uasset.json` (#50, #57).
  - `MMOCharacter_C` → re-exported this pass: `scratchpad/bp-mmochar/…MMOCharacter.uasset.json`
    (filter `Blueprints/MMOCharacter.`; 107 objects) (#54, #55).
- Catalog UDP RPC registry `catalog/udp/rpcs/modular_player_character_c.toml` (build 2026-12-23) — wire
  flags + source/trigger notes.
- Build-17 SDK header `docs/RiseOnline-Win64-Shipping_SDK-Ingame_17.h` — struct/field cross-check.

**OBSERVED** = read from a bytecode token (function + StatementIndex cited, from
`ExecuteUbergraph_<Class>`). The ubergraph is compiler-flattened; each handler was anchored by its
**unique persistent-frame variable** `K2Node_CustomEvent_<param>` (the suffix disambiguates events that
share a param name) and the statements that **consume** it were read.

---

## #50 `PartyLootNotification.slot` — RESOLVED: it is a **loot-box slot**, not an inventory slot

Owning class **`MMOPlayerCharacter_C`** (s2c, NetReliable | NetClient Owning, flags **0xD0000C0**).
Params (OBSERVED, `MMOPlayerCharacter_C:PartyLootNotification` ChildProperties): `ItemID` i32, `Count`
i32, `Name` FString, `Slot` i32. Stub pushes them as `K2Node_CustomEvent_ItemID / _Count / _Name_1 /
_Slot_2` then `ExecuteUbergraph_MMOPlayerCharacter`.

**Finding — `slot` is the NPC loot-drop container ("kutu") slot.** In
`ExecuteUbergraph_MMOPlayerCharacter` the handler consumes the four params in two context chains:

- **`Slot` → `NpcInvDropItemDelete(Slot)`** called on the **DialogPopup** widget.
  *(OBSERVED: stmt **si69759** — `EX_Context` on `CallFunc_GetDialogPopupLayout_DialogPopup_3`
  (cast to `BI_UIEvents_Interface`) → `EX_LocalVirtualFunction Function="NpcInvDropItemDelete"` with the
  only argument `K2Node_CustomEvent_Slot_2`.)* `NpcInvDropItemDelete` = **delete the entry at this slot
  from the NPC inventory-drop popup** (the loot "kutu" box). The index therefore addresses the **open
  loot-drop container**, not the player's bag/inventory. Corroborating siblings in the same dispatch:
  a single-loot event sends its `slot_1` to the **same** `NpcInvDropItemDelete` (si70106), and the
  loot-box fill event calls `NpcInvUpdateKutuItem(ItemsArray, Name, Location, IsSpecial)` on the same
  popup (si70453) — the whole `NpcInv*` / `Kutu` family is the loot-drop container UI.
- **`ItemID` + `Count` + `Name` → `GameLogsLogLootPartyItem(ItemID, Count, Name)`** on the **ChatHUD**
  widget. *(OBSERVED: stmt **si71156** — `EX_Context` on `CallFunc_GetChatHUDLayout_ChatHud_41` →
  `EX_LocalVirtualFunction Function="GameLogsLogLootPartyItem"`, args `K2Node_CustomEvent_ItemID`,
  `_Count`, `_Name_1`.)* This writes the party-loot chat line "`<Name>` looted `<ItemID>` ×`<Count>`".

- **No switch** (two straight context calls). **Receiver:** the owning client (NetClient Owning).
- **Trigger:** a party member loots an item from a shared NPC drop; the server fans the notice to the
  party (ties to `ELootErrorCodes::LootPartyNotification = 3`). Catalog source: `MMOPlayerCharacter_C.
  PartyLootNotification, flags 0xD0000C0 … phase 9 (K383; P9-533)`. Not structurally never_sent —
  handler fully wired.
- **Implementer note:** `slot` must be the **index within the open loot-drop container** the party loot
  came from (so the correct row is removed from the drop popup), not a bag slot.

## #54 `SendMyInfo` — RESOLVED: fills the player's own stat fields (no widget switch)

Owning class **`MMOCharacter_C`** (s2c, NetReliable | NetClient Owning, flags **0xD0000C0**).
Params (OBSERVED, `MMOCharacter_C:SendMyInfo` ChildProperties): `StatSta` `StatStr` `StatCha` `StatDex`
`StatInt` = **u8** each (`ByteProperty`, `Enum: null`), `Exp` `MaxExp` = **FString**, `StatPoint` =
**i32**. Stub → `ExecuteUbergraph_MMOCharacter` entry **9354**.

**Handler (OBSERVED, `ExecuteUbergraph_MMOCharacter`):** a flat writer into the native player object —
each stat goes to an `MMO_Native_Player` instance field, exp/maxexp through native setters, then
`EX_PopExecutionFlow` (no branch, no BP widget call):

- **si9354** `m_bStaStats` ← `StatSta`  *(EX_Let EX_InstanceVariable, ResolvedOwner `MMO_Native_Player`)*
- **si9381** `m_bStrStats` ← `StatStr`
- **si9408** `m_bChaStats` ← `StatCha`
- **si9435** `m_bIntStats` ← `StatInt`
- **si9462** `m_bDexStats` ← `StatDex`
- **si9489** `MMO_Native_Player::SetExpValue(Exp)`  *(EX_FinalFunction)*
- **si9508** `MMO_Native_Player::SetMaxExpValue(MaxExp)`  *(EX_FinalFunction)*
- **si9527** `sPoints` ← `StatPoint`  *(EX_Let EX_InstanceVariable)*

SDK-header cross-check confirms the targets on `MMO_Native_Player`: `uint8_t m_bStaStats` @0x12DD (with
`m_bStr/Cha/Int/DexStats` siblings), `int32_t sPoints` @0x1294, and the `*StatsSkillBonus`/`*StatsItemBonus`
companions. **Which UI it fills:** the character **stat / info panel**, which binds to these
`MMO_Native_Player` fields (STA/STR/CHA/DEX/INT + current/max exp + free stat points) — the handler
itself calls **no** widget function; it only writes the backing fields, so the panel refreshes off them.
- **Receiver:** owning player. **Trigger:** stat-panel open / a stat change (catalog: no capture of the
  send in 11 zone sessions; not never_sent — handler wired). No switch.

## #55 `SendSkillPoint` — RESOLVED: sets PlayerClass + per-category SkillPoint loop

Owning class **`MMOCharacter_C`** (s2c, NetReliable | FUNC_HasOutParms | NetClient Owning, flags
**0xD4000C0**). Params (OBSERVED, ChildProperties): `SkillPoint` = **array&lt;u8&gt;**
(`ArrayProperty`, Inner `ByteProperty`, `Enum: null`), `Class` = **u8** (`ByteProperty`, `Enum: null` in
the cooked BP — the `EPlayerClass` enum is applied client-side). Stub → `ExecuteUbergraph_MMOCharacter`
entry **8930**.

**Handler (OBSERVED, `ExecuteUbergraph_MMOCharacter`):**
- **si8930** `tmp ← KismetNodeHelperLibrary::GetValidValue(Class)` then **si8976**
  `MMO_Native_Player::PlayerClass ← tmp` *(EX_Let EX_InstanceVariable)* — the `Class` byte is normalized
  and written into the native **`EPlayerClass PlayerClass`** field (SDK @0x12A6).
- **si9049…si9187** a ForEach over the `SkillPoint` array (`EX_LetBool` + `EX_JumpIfNot` +
  `EX_PushExecutionFlow` loop over the array length).
- **si9192** `Array_Get(SkillPoint, idx)` → value; **si9251**
  `MMO_Native_Player::SetSkillPoint(idx, value)` *(EX_FinalFunction, two args: the loop index and the
  array element)* — applies each category's points.

So `SendSkillPoint` applies the player's class, then pushes each category's skill-point count into the
native player via `SetSkillPoint(category_index, points)`. **Which UI it fills:** the **skill window**,
keyed by `PlayerClass`, which reads the per-category points `SetSkillPoint` stored. The handler drives
native field/function applications, not a BP widget function (no switch).
- `Class` values are `EPlayerClass` (`catalog/enums/rise/character.toml`: Lunaskar 101–104, base
  `Warrior=105 … Paladin=112`, Protean 201–208+); `GetValidValue` clamps to a valid member.
- **Receiver:** owning player. **Trigger:** skill-window open / skill-point change (catalog: not captured
  in the 11 zone sessions; not never_sent — handler wired).

## #57 `UpdateInventoryBanka.ItemsArray` — RESOLVED: element type is **`InventorySlotInfo`**

Owning class **`MMOPlayerCharacter_C`** (s2c, NetReliable | NetClient Owning, flags **0xD4000C0**).

**Finding — `ItemsArray` is `array&lt;InventorySlotInfo&gt;`.** The catalog had
`type = "unresolved:ArrayProperty"` ("the sources do not give the element type"); the offset BP export
resolves the Inner directly:

- *(OBSERVED: `MMOPlayerCharacter_C:UpdateInventoryBanka` ChildProperties →
  `ArrayProperty "ItemsArray"`, `Inner = { Type: "StructProperty", ElementSize: 104,
  Struct: Class'InventorySlotInfo' (/Script/RiseOnline) }`.)* Second param `BankaGold` **FString**.

SDK-header cross-check: `struct InventorySlotInfo` is **Size 0x68 = 104** (matches the Inner
`ElementSize: 104`), fields: `int32 ItemNum, Amount, SlotNumber, Duration, RemainingRentalTime,
ExpirationTime; struct ItemRuinSlot Ruin (0x40); int64 SerialNum; uint8 bFlag`. The bank itself stores
`TArray<InventorySlotInfo> BankaArray` / `ClanBankaArrayClient` (header lines 32772 / 33071), confirming
the bank uses `InventorySlotInfo` slots.

- **Handler:** INFERRED — writes the filled bank slots into the bank UI (no switch).
- **Receiver / trigger (OBSERVED from catalog + `docs/phase-4/re-bank.md`):** the **official server never
  sends it** — the **client calls it on itself at login** when it receives the `0x31` bank list, writing
  **filled slots only**. The real bank server replies are `SendClinetBankaIslem` /
  `BankaGoldIslemClinet` (`ServerBankaIslem_Impl` @0x1457B6A70, `BankaGoldIslemServer_Impl`
  @0x14577B930). A server emulator must **not** emit `UpdateInventoryBanka`.
- **Implementer note:** build the local bank fill as `array<InventorySlotInfo>` (104-byte element) +
  `BankaGold` FString; element layout per the struct above.

---

## Status summary

| # | Record | Owning class | Status | Finding |
|---|--------|--------------|--------|---------|
| 50 | `PartyLootNotification.slot` | `MMOPlayerCharacter_C` | **RESOLVED** | `slot` = **loot-box (NPC-drop container) slot**: `NpcInvDropItemDelete(Slot)` on the DialogPopup loot popup (si69759); ItemID/Count/Name → `GameLogsLogLootPartyItem` chat (si71156) |
| 54 | `SendMyInfo` | `MMOCharacter_C` | **RESOLVED** | flat writer: `m_b{Sta,Str,Cha,Int,Dex}Stats` (si9354–9462) + `SetExpValue`/`SetMaxExpValue` (si9489/9508) + `sPoints` (si9527) on `MMO_Native_Player`; fills the stat/info panel; no switch |
| 55 | `SendSkillPoint` | `MMOCharacter_C` | **RESOLVED** | `PlayerClass ← GetValidValue(Class)` (si8930/8976), then ForEach `SkillPoint[]` → `SetSkillPoint(idx,val)` (si9192/9251); fills the skill window; no switch |
| 57 | `UpdateInventoryBanka.ItemsArray` | `MMOPlayerCharacter_C` | **RESOLVED** | element type = **`InventorySlotInfo`** struct (104 B, `/Script/RiseOnline`), Inner from ChildProperties; `BankaGold` FString; client self-call at login (server never sends) |

Nothing here needs Ghidra/live: all four are decoded from the offset-carrying parent-class Kismet dumps
plus the SDK header. The only residual follow-ups are per-build **text/enum member** decodes (e.g. the
`EPlayerClass` member labels), not the wire shape — the shapes above are complete and byte-buildable.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
