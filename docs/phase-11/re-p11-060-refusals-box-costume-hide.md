# P11-060 — refused NPC buy/sale, empty / unopenable box, costume upgrade, mana+armour hide from a 2nd client (static settle, 2026-12-31)

Covers the client-side shapes/codes of the P11-060 (K373 / P8-REC-1 / Task 28b) recording list, **minus** the
sleeping monster (answered, P11-046) and the anvil session wire-opcode (`docs/phase-11/re-p11-060-anvil-tcp-opcode.md`).
Source: catalog verified RPCs + `enums/rise/{shop_errors,item}.toml` + the hide-path RE. No PII.

## 1. Refused NPC-shop purchase and refused sale
Both ride zone-UDP on `ModularPlayerCharacter_C`; both display through one widget event
(`NpcSellingUIShopError` → `NpcSellTablo.ShopError(ErrorCode)`), which also receives the client's own
prediction codes (`IsBuyingSucces`/`IsSellinSucces`).

- **Buy** request: c2s `SendServerShopBuying(BuyingPacket: BuyingPacket[], ShopNpc: NPC_C*)`; `BuyingPacket =
  {ItemId:i32, Count:i32}`. Refusal: s2c **`BuyingError(ErrorLog: BuyingErrorCode(i32, 32 bits))`**.
  `BuyingErrorCode` (verified from `IsBuyingSucces` body `0x145798D70`): 1 ItemNotOffered "You can't carry more
  than 9999 of this item." (also unknown/unlisted/unpriced), 3 NotCountable "You can't buy multiple amount of
  this item", 4 Overweight "You can not exceed max weight", 5 TotalAboveCap "You can not exceed max gold", 6
  NotEnoughGold "You don't have enough gold", 7 NoFreeSlot "Your inventory is full", 111 OwnerControllerBlocked
  (no text "UnkNow"), 112 BuyerBusy (busy/dead; no text). No code 2; 0 = success, never sent.
- **Sell** request: c2s `SendServerShopSelling(SellingPacket: SellinPacket[], ShopNpc: NPC_C*)`; `SellinPacket =
  {ItemId:i32, slot:i32, Count:i32, ItemRuinSlot}`. Refusal: s2c **`SellingError(ErrorLog: SellingErrorCode
  (i32, 32 bits))`**. `SellingErrorCode` (verified from `IsSellinSucces` body `0x14579ADA0`): 1 BadCount "You
  can't carry more than 9999 of this item.", 2 NotEnoughPieces "You don't have enough amount", 3 NotCountable,
  4 GoldAboveCap "Max Gold", 5 NotSellable "You can't sell this item.", 11 SlotHoldsAnotherItem (no text), 111
  OwnerControllerBlocked (no text), 112 SellerBusy (busy/dead; no text).
- `NpcMesafeError` (s2c, no params) is the "NPC too far" notice for shop/bank interactions.
- **Status:** shapes + code tables verified from the client bodies; **that the official server sends the same
  numbers was never captured (no refusal in any official session)** → the code *values on the wire* are
  `guessed` until a refusal recording confirms them.

## 2. Empty box and a box that cannot be opened
- **Empty box:** s2c **`OpenLootContainer(Name: FText[empty, never sent], ItemsArray: InventorySlotInfo[],
  Location: vector, IsSpecial: bool)`** with **`ItemsArray` length 0** (196 bits) — proven from 39 captured
  calls (0/1/2 entries = 196/784/1356 bits). **Settled.**
- **A box that cannot be opened:**
  - *Not yours* — the `DropBox_C` client BP gates on ownership `IsHideLoot`; a box the player does not own does
    not open on the client and **no `TryToLootBox` is sent** (client-side suppression, no wire record).
  - *Refused by the server* (e.g. bag full) — s2c **`LootError(Failed: FText)`** with an `ELootErrorCodes`
    reason: 0 LootError, 1 LootSoloCoin, 2 LootPartyCoinDistribution, 3 LootPartyNotification, 4
    LootPartyItemGivenAway, 5 LootPartyItemGivenToUs, 6 LootNoRoom (inventory full), 7 LootPartyAll. The
    `Failed` FText net form is unresolved (G-X-01) and `LootError` was never captured (K404) — a refused-loot
    recording resolves both.

## 3. Costume upgrade (the anvil applied to a costume)
- c2s **`ServerUprageItemBp(Type:u8 [1 commit, 2 preview], itemslot:u8, SlotScrollArray:u8[], AnvilActor:
  Bp_Anvil_C*, PriceType: SpinBoardPriceType(3 bits), PriceValue:i32, ExBoosterPercentage:…)`** from
  `AnvilUprageUI_C` (Confirm → Type 1, Preview → Type 2). `itemslot` = the costume's inventory slot;
  `SlotScrollArray` = the scroll + shards + booster slots. Reply: s2c `ClinetUprageItemSonuc` (commit) /
  `ClinetUprageItemPreview` (every other Type). **Shape settled statically.** Transport: zone-TCP, not UDP
  (#306 declared but 0× on UDP). On-wire TCP opcode is still unpinned (NOT 0x82/0xf6 — that is the EAC_CLEAN
  heartbeat); the commit result bytes + Preview (Type 2) need the recorded upgrade session (K304).

## 4. Mana + armour hiding seen from a second client
Observer-visible hide is the `MultiCast*` mirror family on `ModularPlayerCharacter_C` (`NetMulticast`,
unreliable), echoed from the owner's `Server*` c2s:
- **Armour:** c2s `ServerHideArmor(ItemId:i32, SlotItem: EquipmentType(8))` → s2c **`MultiCastHideArmor(ItemId,
  SlotItem)`**; `ItemId=0` hides (sets observer `IsArmorHiddden`, clears slot-18/4), non-zero shows via
  `ChangeLookItem`; the pawn's own client ignores it. (Full item-0 disambiguation in
  `docs/phase-11/re-p11-073-serverhidearmor-item0.md`.)
- **Helmet:** `ServerHideHelmet(hide:int, slot=1)` → `MultiCastHideHelmet(ItemID, SlotItem)`; costume helmet
  `HelmetHidingEquip_Server(hide, slot=15)`.
- **Wing:** `ServerhideWing(hide:int)` → `MultiCastHideWing(ItemID)`.
At spawn/relevancy the real flags also travel in the 0x03 full-char entry (4-byte block:
`IsHelmetHiddden`@0xCC2, `IsArmorHiddden`@0xCC3, `IsWingsHiddden`@0xCC4, `IsHelmetHiddden_Equip`@0xCC5; 1 =
hidden). **These mirrors are what a second client renders — settled.**
- **"Mana" hiding:** there is **no distinct "mana" hide RPC** in the client — the observer-visible hide family
  is helmet / wing / armour (+ costume helmet) only. If the row's "mana" denotes a local HP/MP-bar privacy
  toggle, that is a client-only UI option with **no wire record and nothing an observer sees** (so nothing to
  settle on the second-client side); if it denotes an event name-hide, that is a separate feature
  (`docs/phase-11/re-p11-e6-castlewar-hidden-names.md`). Flagged for the main session to reconcile the label.

## Verdict — **partly**
Empty box, the hide-family observer mirrors, the costume-upgrade request shape, and both NPC-shop refusal code
tables are **settled statically**. What a recording must still give: (a) the official server's actual refusal
**code values** for buy/sale (never a refusal in any capture → `guessed`) and for `LootError` (+ its FText
form); (b) the anvil/costume-upgrade **zone-TCP opcode and result bytes** (and Preview Type 2); (c)
clarification of the "mana" hide label (no such wire record exists). The sleeping monster is answered (P11-046)
and the 45-try anvil session is in `re-p11-060-anvil-tcp-opcode.md`.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>
