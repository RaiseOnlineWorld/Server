# Phase 4 enum and struct review (Task 6, K124)

This review covers the client enums, structs, classes and data tables of six Phase 4 systems:
- player trade;
- item upgrade (the anvil, scrolls, rates, success, fail and destroy, with the adjacent awake, protection, recovery and item-change requests);
- bags (container 4, `ServerBagProcess`);
- the bank (container 5);
- mounts and pets (the `MAGIC_TYPE18` actions, the transform);
- premium.

It runs at the start of the phase (K124) and feeds plan Tasks 7, 8, 10, 11, 13 and 14. This document does not change any field of the catalog. Task 6 changes only the owning phase of 41 rows (`docs/phase-4/row-triage.md`). The "Action" column tells the owning code task what to do with each field; every open point is an RE request in `docs/phase-4/RE.md` (ids `P4-RE-n`).

Scope: every catalog record of the six systems, after the row triage of this task:
- the 21 trade RPCs that Task 6 moved from phase 6 to phase 4;
- the phase 4 rows of the other five systems;
- the Phase 1 records that Phase 4 fills with real values: the 0x03 actor `mount_item_num`, and the 0x31 inventory sync `bags_list`, `bank_inventory_list`, `bank_money` and the premium fields.

The `NPC_C` copies are left out. They inherit the shape of the player's copy, and Task 6 moved them to phase 8 (rule 3 of `docs/phase-3/row-triage.md`).

**Sources**, in the order of `docs/brainstorm/authoritative-source-map.md`:
1. **The SDK field tables:**
   - the prototype's `data/class-net-field-tables.json` (the field index, flags and parameter types of each RPC);
   - `data/rpc-param-types-live.json` (the enum or array element of a parameter, read live);
   - the client dump `docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` (each `funcs[].params[]` gives the type, size, `struct_type` and `obj_class`; G-X-02: it never gives the enum of a parameter or the element of an array);
   - the SDK header `docs/RiseOnline-Win64-Shipping_SDK-Ingame.h` (struct layouts and the members a parameter mirrors).
2. **The catalog:** `catalog/udp/rpcs/*.toml`, `catalog/udp/structs.toml`, `catalog/tcp/opcodes/{character,inventory,actor}.toml` and `catalog/enums/rise/{item,trade_economy,character,system}.toml`.
3. **The Node prototype `C:\riseonlinepoc`:**
   - `server/components/rpc-interaction-handlers.js` (trade handlers);
   - `server/core/enums.js`;
   - `docs/c2s-rpc-registry.md` (the requests the real client sent to the prototype);
   - `docs/rpc-value-matrix.md`.
   `server/components/game-server.js` is a mock with invented Socket.IO names (source map §8) and is not used.
4. **The RE documents:**
   - `docs/phase-3/blockers.md`: the bag process and the bag tab mapping (R3-01, G-P3-41), "Upgrade (Phase 4, early research)", its RequiredData follow-up and the PAK re-export, and the array element reads of Task 17 C-1;
   - `docs/data/tables/{mount,magic_type_18,premium_type,upgrade_rate}.md`;
   - `docs/data/economy-client-evidence.md`;
   - the gap rows G-P3-41, G-P3-42, G-P3-61, G-P3-144, G-P4-02, G-P4-21 and G-P4-23.

HDKO is not used for values (K40). The prototype's trade handler gives one value reading (the `TradeRecvGoldChangeSuccesClinet` type), and this review marks it `guessed`.

**Status words:**
- `verified`: a client function body, a live read of our own client, or a byte-exact capture gives it.
- `observed`: a capture or a real client request shows the value, but its meaning is not proven.
- `guessed`: read from a name, a namesake member or the prototype only.
- `open`: unknown.

**Actions:**
- `keep`: already linked in the catalog; this review confirms the link.
- `link`: the code task adds the enum to the field, with the meaning and status given here.
- `candidate`: do not link yet; the named `P4-RE` request decides.
- `none`: no client enum fits; the values stay in the field's `meaning`.
- `open`: the meaning is unknown, so the field is not coded (R-PROTO-1) until its `P4-RE` request answers.

**Width rule** (as in the Phase 3 review):
- A UDP `enum:` parameter takes the bit width of its enum.
- A parameter that the field tables list as `EnumProperty` without naming its enum (`unresolved:EnumProperty` in the catalog) has no codec until the enum is named. A live read gives the name.
- A `ByteProperty` parameter keeps 8 bits unless a live read finds an `Enum` pointer on it (G-X-02, the G-P1-04 procedure).
- An `ArrayProperty` whose element is not named (`unresolved:ArrayProperty`) has no codec until the element is named. A live `read_class` on the UFunction names it, as Task 17 C-1 did for the inventory arrays.

## 1. Player trade

All trade RPCs travel on the player's pawn channel, `ModularPlayerCharacter_C`. Two kinds of declaration exist:
- **The native ones:** the declaring class is `MMO_Native_Player`, and the parameter types of `rpc-param-types-live.json` apply.
- **The Blueprint ones:** the declaring class is `MMOPlayerCharacter_C`; their parameters were never read live.

The client keeps the trade state in these `MMO_Native_Player` members (SDK):
- `m_sExchangeUser` (+0x1CE0), the partner;
- `m_TradeStatus: TradeStatus` (+0x1CF8);
- `TradeItemler: TArray<InventorySlotInfo>` (+0x1D00);
- `strTradeSerial` (+0x1D10);
- `PlayerTradeRequestHasBlocked` (+0x03B1 on another class).

### 1a. Wire fields

| Record | Field | Enum | Evidence | Status | Action |
|---|---|---|---|---|---|
| `ExchangeAgreeTradeClinetSend`, `ExchangeDecideClinetSend`, `ReadyActivateClinetSend`, `ReadyDecideClinetSend` (native) | `TradeType` | `ETradeType` (0 Normal, 1 PvP, 2 Clan, 3 Party, 4 Dungeon) | `rpc-param-types-live.json` (enumMax 5, 3 bits) | verified | keep |
| `SendServerTradeTarget`, `ServerTradeAgree`, `ServerTradeDecide`, `ServerTradeReady` (c2s), `TradeKabulPencere` (s2c), all Blueprint | `TradeType` | `ETradeType` by the native twins; the field tables name no enum | dump: `EnumProperty`, size 1, no enum name. The native `TradeReady(TradeType)` of `MMO_Native_Player` carries the same name | open | candidate (P4-RE-1): no codec until the enum is named |
| the same five | the meaning of values 1 to 4 | `ETradeType` | the enum names PvP, Clan, Party and Dungeon trades; `TradeStatus::PVPREADY` exists; the PvP command-mode trade has RPCs of its own (`ServerCommandModePvpTradeOkey`, phase 7) | open | Phase 4 serves `Normal` and refuses the other values until P4-RE-5 shows what they start |
| `ExchangeCancelClinetSend`, `ExchangeDecideClinetSend`, `ReadyDecideClinetSend` | `TypeValue` (client `Type`) | ? | `ByteProperty` parameter; no enum pointer known (G-X-02) | open | open (P4-RE-3) |
| `TradeRecvGoldChangeSuccesClinet` | `TypeValue` (client `Type`) | ? | the catalog meaning "0 = own offer confirmed, 1 = partner offer" comes from the prototype's `onServerTradeGold` only, never checked against the client | guessed | open (P4-RE-3) |
| `ExchangeAgreeTradeClinetSend` | `SelfVerifyRank`, `TargetVerifyRank` | ? | `ByteProperty`. Namesake member `MMO_Native_Player.VerifyRank` (+0x1004, `ByteProperty`, no enum); the same member exists on the player info structs (+0x114 and others). What "verify rank" means is not read | open | open (P4-RE-4) |
| `ExchangeAgreeTradeClinetSend` | `TargetEmptyInventorySlot`, `TargetWeight`, `TargetMaxWeight` | — | `IntProperty`; the names say the partner's free slots and weight, so the client can check whether an offer fits | guessed | none (meaning from the name; Task 10 confirms with P4-RE-5) |
| `ServerTradeDecide` | `PlayersCount` | — | `IntProperty`; the meaning is not read (a party or dungeon trade candidate) | open | open (P4-RE-5) |
| `ServerTradeItem` | `slot`, `Count` | — | `IntProperty` ×2; the inventory slot and the amount offered. Its Blueprint twin is `ServerTradeItemBluePrint(slot, Count)` | guessed | none (Task 10; the meaning is read from the names, and P4-RE-5 confirms it) |
| `ServerTradeGold`, `TradeRecvGoldChangeSuccesClinet` | `newExchangeGold` | — | `UInt64Property`; the Blueprint twin `ServerTradeGoldBluePrint(newExchangeGoldText: FString)` sends the gold as text | guessed | none (unit gold; `checked` arithmetic, R-RUST-3) |
| `SendServerTradeBLock` | `isTradeBlock` | — | `BoolProperty`; observed `{"isTradeBlock":0}` from the real client (prototype `c2s-rpc-registry.md`) | observed | none (the player's "block trade requests" option) |
| `SendServerTradeTarget`, `TradeKabulPencere`, `ExchangeAgreeTradeClinetSend` | `TradeTargetPlayer`, `TradeAtanPlayer`, `TargetTrader` | — | object references (`MMOPlayerCharacter_C`, `MMO_Native_Player`) | verified | none |
| `ClinetTradeItemSuccesOwner`, `ClinetTradeItemSuccesTarget` | `invItem`, `TradeItem` | — | `struct:InventorySlotInfo` (104 B, dump) | verified | none (struct, 2a of the Phase 3 review) |
| `ClinetTradeItemlerVerildi` | `NewInv` | — | `ArrayProperty`, element not named. Candidate `InventorySlotInfo`: the trade list member `TradeItemler` is `TArray<InventorySlotInfo>`, and every inventory array read live so far is too (Task 17 C-1) | open | candidate (P4-RE-2) |
| `ClinetTradeItemlerVerildi` | `IsBack` | — | `BoolProperty`; read from the name, the items go back (a cancelled trade) | guessed | none (P4-RE-5) |
| `ClinetTradeBaslatilmadi`, `ServerTradeItemFailedClinet`, `ServerTradeCancel`, `ServerTradeCancelWait` | — | — | no parameters ("trade not started", "trade item failed") | verified | none |

### 1b. Structs, classes, tables

- `InventorySlotInfo` (104 B in memory). Its members are resolved in the catalog (`catalog/udp/structs.toml`) and by the Phase 3 item core. `bFlag` is an `ItemFlag` (Phase 3 review 1a). A trade refuses these flags:
  - `ITEM_FLAG_NOT_TRADE` (6) and `ITEM_FLAG_NOT_TRADEMERCHANT` (10);
  - `ITEM_FLAG_NOT_TRADEMERCHANTBANK` (21) and `ITEM_FLAG_SOULBOUND` (12);
  - `ITEM_FLAG_BOUND` (5) and the sealed forms (`+100`);
  - the K59 test-shop items, which carry flag 10.
  Which flags the official server refuses in a trade is Task 10's to read (P4-RE-5); the enum itself is `verified`.
- `TradeStatus` (0 NONE, 1 WAIT, 2 AGREEWAIT, 3 TRADE, 4 OKEY, 5 PVPREADY): the client's own state. No wire field carries it. Its order is a lead for Task 10's state machine, `guessed` until P4-RE-5 maps each RPC to a transition.
- No trade data table exists.

## 2. Item upgrade

### 2a. Wire fields

| Record | Field | Enum | Evidence | Status | Action |
|---|---|---|---|---|---|
| `Server_JewelryUpgradeRequest`, `Server_RewindableUpgradeRequest`, `Client_JewelryUpgradeResult`, `Client_RewindableUpgradeResult` | `UpgradeRequestType` (client `Type`) | `EUpgradeRequestType` (0 None, 1 PreviewNextItem, 2 UpgradeItem) | `rpc-param-types-live.json` | verified | keep |
| `Client_JewelryUpgradeResult`, `Client_RewindableUpgradeResult` | `ResultCode` | `EGameUpgradeErrorCodes` (0 UpgradeFailed, 1 UpgradeSucceeded, 2 UpgradeTrading … 13 UpgradeEmptySlotNeeded, 14 UpgradeBanned and UpgradeNotEnoughMaterialEx; enumMax 15) | `rpc-param-types-live.json`. Value 14 carries two names in the dump; the enum is verified as dumped | verified | keep |
| the same four | `MainItemSlot` | — | `ByteProperty`; the inventory slot of the item | guessed | none (meaning from the name; P4-RE-12 settles the width) |
| `Client_UpgradeResultCallback` | `ResultCode` | candidate `EGameUpgradeErrorCodes` | `EnumProperty`, enum not named (Blueprint `ModularPlayerCharacter_C`) | `EGameUpgradeErrorCodes` | resolved (Task 11b, `re-upgrade.md`) |
| `ClinetUprageError` | `ErrorCode` | candidate `EGameUpgradeErrorCodes` | `ByteProperty` parameter (Blueprint); no enum pointer known | `EGameUpgradeErrorCodes` | resolved (Task 11b, `re-upgrade.md`) |
| `ServerUprageItemBp` | `TypeValue` (client `Type`) | candidate `EUpgradeType` (0 EquipmentUpgrade, 1 AccessoryUpgrade, 2 RuinUpgrade, 3 RewindibleUpgrade) | `ByteProperty`; the anvil BP's `SendItemUprage(Type, …)` passes it through | open | candidate (P4-RE-10) |
| `ServerUprageItemBp` | `PriceType` | candidate `SpinBoardPriceType` (0 PriceNone, 1 PriceGold, 2 PriceExperience, 3 PriceBattlePoint, 4 PriceRiseCash) | `EnumProperty`, enum not named. The anvil widget's `Price_Type` member and `ItemUpgradeExternalBoosterData.PriceType` are both `SpinBoardPriceType` (SDK) | open | candidate (P4-RE-10) |
| `ServerUprageItemBp` | `itemslot`, `PriceValue`, `ExBoosterPercentage` | — | `ByteProperty`, `IntProperty`, `DoubleProperty`. The item's slot, the booster price, and the booster's added chance (the anvil widget's `Value_Upgrade`, `ValueUpgrade` double) | guessed | none (P4-RE-10 confirms) |
| `ServerUprageItemBp` | `SlotScrollArray` | — | `ArrayProperty`, element not named; the slots of the scrolls laid in the anvil | open | open (P4-RE-10) |
| `ServerUprageItemBp`, `ShowAnvilFx` | `AnvilActor`, `Anvil` | — | object `Bp_Anvil_C` (SDK: success and fail particle systems) | verified | none |
| `ShowAnvilFx` | `succes` | ? | `ByteProperty`; `Bp_Anvil_C` has only success and failure effects | 0 failure, 1 success | resolved (P4-RE-11, captured) |
| `ClinetUprageItemSonuc` | `succes`, `itemslot`, `NewItemId`, `RuinSlot` | — | `BoolProperty`, `ByteProperty`, `IntProperty`, `struct:ItemRuinSlot` | guessed | none (the names; Task 11a confirms with a capture) |
| `ClinetUprageItemSonuc` | `ScrollSlotArray` | — | `ArrayProperty`, element not named | byte array (slots) | resolved (Task 11b) |
| `ClinetUprageItemSonuc` | `ReTypeUpgrade` | ? | `ByteProperty`; not read | the request's `Type` on a success, 0 on a failure | resolved (Task 11b) |
| `ClinetUprageItemPreview` | `NewItemId`, `RuinSlot` | — | `IntProperty`, `struct:ItemRuinSlot` | guessed | none |
| `GetUpgradeRequiredDatas_Server` | `ItemId`, `ScrollID`, `IsOnlyGradeUpdate` | — | sent when an item is placed and a scroll is chosen in the anvil (blockers "RequiredData" Q3) | verified (static) | none |
| `Client_ResultUpgradeRequiredDatas` | `isSuccess`, `bIsAccessory` | — | `BoolProperty` ×2 | verified (static) | none |
| `Client_ResultUpgradeRequiredDatas` | `RequiredItemData` | — | `ArrayProperty`, element not named. Candidates: `UpgradeRequiredItemData {ItemNum, ItemAmount}` (8 B, the namesake struct), `UpgradeRequiredItemInfo {ScrollID, MaterialID1, MaterialCount1, MaterialID2, MaterialCount2, UpgradeCost, OutputItemID}` (28 B; the anvil widget's `Requider_Array` is a `TArray<UpgradeRequiredItemInfo>`), or `RewindableUpgradeData` (blockers Q1) | open | candidate (P4-RE-12) |
| `Server_JewelryUpgradeRequest` | `RequiredItems`, `Materials` | — | `ArrayProperty` ×2, elements not named | open | open (P4-RE-12) |
| `Server_RewindableUpgradeRequest` | `RequiredItems` | — | `ArrayProperty`, element not named | open | open (P4-RE-12) |
| `Server_RewindableUpgradeRequest` | `RewindableUpgradeAsset` | — | object `RewindableItemUpgradeExchangeAsset` (data asset not exported, G-P4-11) | verified | none |
| `Server_JewelryUpgradeRequest`, `Server_RewindableUpgradeRequest` | `MainItemID` | — | `IntProperty`, the item number | guessed | none |
| `Client_JewelryUpgradeResult` | `resultItemID`, `resultItemDuration` | — | `IntProperty` ×2 | guessed | none |
| `Client_RewindableUpgradeResult` | `resultItemID`, `secondaryItemID` | — | `IntProperty` ×2; the success item and the fail item of the recipe (the executor `FUN_1457BA9D0` replaces the item by one of them) | guessed | none (P4-RE-13) |
| `ServerChangeItem` | `Index`, `isBonus` | — | the item-change recipe index (`content.item_change`, 2681 rows of CHANGE_ITEM) and the bonus flag (controller ruling 2026-12-12 (3)) | guessed | none |
| `ServerChangeItem_v2` | `ItemSlotList` | — | `ArrayProperty` of `IntProperty`, from the registered property parameters (Task 11c, [`re-item-services.md`](re-item-services.md)) | verified | done |
| `ServerChangeItem_v2` | `ChangerIndex`, `BonusItemSlot`, `isBonus` | — | `IntProperty` ×2, `BoolProperty` | guessed | none |
| `Server_CrossExchange`, `Client_CrossExchangeResult` | `ResultCode` | ? | `ByteProperty`; the change uses `ItemChangerModule` (asset not exported, G-P4-11); `EGiveItemType::CrossExchange` = 19 and `EGoldLossType::CrossExchange` = 22 name the system. The codes are read from the Blueprint (Task 11c, [`re-item-services.md`](re-item-services.md)) | verified | done: facts `udp.cross_exchange.result.*` |
| `Client_CanAwakeLevelcHange` | `MaxAwakeLevel` | — | `ByteProperty`; the 0x03 actor `awake_level` (u8, `m_bAwakeLevel` +0x1052) and the 0x31 `awake_level` (i32, `PlayerInfoDb.AwakeLevel`) carry the character's level | guessed | none (P4-RE-14) |
| `Server_CanAwakeLevelChange`, `Server_UpgradeAwakeLevel` | — | — | no parameters | verified | none |
| `Server_ProtectItem` | `itemslot`, `RequiredItemID`, `ProtectionPassword` | — | `IntProperty` ×2, `StrProperty`; the password is `secret` (R-SEC-1, K120) | guessed | none (P4-RE-15) |
| `Client_ProtectionItemResult` | `OldItemFlag`, `NewItemFlag` | candidate `ItemFlag` | `IntProperty` ×2 (32 bits), not the byte `bFlag` | open | none for the width (it stays i32); the meaning `ItemFlag` is a candidate (P4-RE-15) |
| `Server_RecoverItem` | `itemslot`, `ItemId`, `RecoverItemAsset` | — | `IntProperty` ×2, object `RecoverItemSystemModule` | guessed | none (P4-RE-15) |
| `ClientForceUpgradeCaptcha` (phase 8) | — | `ECaptchaType::UpgradeCount` (3) | no parameters; the captcha the client is forced into after many upgrades (anti-macro, phase 8) | verified (enum) | none |

### 2b. Structs, classes, tables

| Struct or table | Members | Status | Use |
|---|---|---|---|
| `ItemRuinSlot` (`Slot1..4: RuinSlotDetails`, 64 B) | in the catalog; `SlotType: ERuinType` (6 bits), `LimitedSlot: ERuinLimitedSlotType` (3), `RuinFlag: ERuinFlagType` (2) are linked | verified | keep |
| `UpgradeRequiredItemInfo` (28 B) | `ScrollID, MaterialID1, MaterialCount1, MaterialID2, MaterialCount2, UpgradeCost, OutputItemID` | verified (SDK) | the element candidate above (P4-RE-12) |
| `UpgradeRequiredItemData` (8 B) | `ItemNum, ItemAmount` | verified (SDK) | the element candidate above |
| `RewindableUpgradeData` (0x118 B) | `SubDescription` (FText), `IsActive`, `ItemNum`, `MaterialData: TArray<RewindableUpgradeMaterialData>`, `BoosterItemNum`, `UseSuccessRewardRandomPool`, `SuccessItemInfo`, `SuccessItemInfoPool`, `UseFailRewardRandomPool`, `FailItemInfo`, `FailItemInfoPool`, `nGrade`, `nNextGrade` | verified (SDK); `DT_RewindableUpgradeTypes` is empty in the PAK (blockers) | the recipe the rewindable executor reads |
| `RewindableUpgradeMaterialData` (16 B) | `SuccessRate, BoosterRate, TaxPrice, ScrollItemNum` (rates on the 10000 scale) | verified (SDK + executor) | the per-scroll chance and cost |
| `RewindableRewardItemInfo` (92 B) | `ItemNum, Amount, Duration, RemainingRentalTime, ExpirationTime, Ruin, bFlag, Droprate` | verified (SDK) | success and fail outcomes |
| `ItemUpgradeExternalBoosterData` | `TypeID, Description, ItemGroupType: EItemUpgradeExternalBoosterItemClass, PriceType: SpinBoardPriceType, MaxValue, MaxPercentage` | verified (SDK; `DT_ItemUpgradeExternalBoosterInfoDB`, 28 rows) | the booster catalog |
| `content.upgrade_rate` (Rise `RATE_INFO_UPGRADE`, 0 rows) | `ItemType, ItemClass, ItemGrade, ItemSubGrade, ReqItem, Rate, BoostedRate, ServerID` | verified schema, no rows | the display rates (`docs/data/tables/upgrade_rate.md`); the executor takes the rate from the recipe (blockers), so the K27 proposal of Task 11a decides the server table |
| `content.item_change` (CHANGE_ITEM, 2681 rows) | recipes with a `bonus_rate` | verified | `ServerChangeItem` |

## 3. Bags (container 4)

| Record | Field | Enum | Evidence | Status | Action |
|---|---|---|---|---|---|
| `ServerBagProcess`, `ClinetBagProcess` | `Opr` | `MMOBagInvOpr` (0 BagToBag, 1 BagtoToInv, 2 InvToBag, 3 BagItemInit, 4 BagItemRemove, 5 None) | `rpc-param-types-live.json`; live read R3-01 | verified | keep (3 bits) |
| the same | `SourceBagTab`, `SourceSlotIndex`, `TargetSlotIndex` | — | live read R3-01: the bag address is the tab and the 0-based slot within it | verified | keep |
| the same | the tab mapping | — | static (`MMOUtility::getOriginBagSlotWithItemID` 0x1455826C0): `bag = absoluteSlot / 25 - 1`, `localSlot = absoluteSlot % 25`, 4 bags. The tab-0 base (0 or 25) and the target of `InvToBag` and `BagtoToInv` are open | open | open: RE-7 of `docs/phase-3/RE.md`, carried as P4-RE-9 |
| `ServerBagProcess` | `Amount` | — | live read; 1..=9999 | verified | keep; an amount below the stack is open (P4-RE-9) |
| `ClinetBagProcess` | `SourceSlotInfo`, `TargetSlotInfo` | — | the slots after the operation, unchanged on a refusal (R3-01) | verified | keep |
| `RobBagExpansionSlots` | `iBagIndex` | — | read from the name only | guessed | open (P4-RE-9) |
| 0x31 s2c (Phase 1 row) | `bags_list` (`TArray<InventorySlotInfo>` → `PlayerControllerNative.BagsListDb` +0xC40) | — | the handler 0x14563AAD0; never on the wire (empty in every capture) | verified (layout) | Task 7 fills it with the worn bags |
| item use from a bag | — | — | no carrier found (G-P3-42) | open | P4-RE-9 (RE-8 of the Phase 3 queue) |

Structs: `InventorySlotInfo` (bags use the same record); `MMO_Native_Player.BagsArray: TArray<InventorySlotInfo>` (+0x11D8). Enums: `EItemDeleteType::Bag` (2) shares the value 2 with `Equip`. The dump gives two names for one value, so that enum is no carrier for a bag/equip choice (`none`). `ELogTimingProcessSourceType::Bag` (4) is a log reason.

## 4. The bank (container 5)

| Record | Field | Enum | Evidence | Status | Action |
|---|---|---|---|---|---|
| `ServerBankaIslem`, `SendClinetBankaIslem` | `BankaServer` (client `Type`) | `EBankaServer` (0 BankaToInventory, 1 BankaToBanka, 2 InventoryToBanka) | `rpc-param-types-live.json` (2 bits) | verified | keep |
| `ServerBankaIslem` | `BankSlotIndex`, `TargetSlot`, `Amount` | — | observed from the real client against the prototype (`c2s-rpc-registry.md`): `Type 2` (InventoryToBanka), `BankSlotIndex` not sent (0), `TargetSlot 11`, `Amount 1`. Which slot is the source for each type is open | observed | open (P4-RE-8): Task 8 codes the fields once the per-type slot roles are read |
| `ServerBankaIslem` | `NPC` | — | object (`MMO_Native_Player`): the banker NPC the request names; the NPC interaction gate applies (study S16, as for the chest request) | verified | none |
| `SendClinetBankaIslem` | `BankSlotIndex`, `TargetSlot`, `BankItem`, `TargetItem` | — | the two slots and their `InventorySlotInfo` after the move | guessed | none (P4-RE-8 confirms) |
| `ClientBankaToInventory` | `BankItem`, `BankSlotIndex`, `InventoryItem`, `InventorySlotIndex` | — | the same, with named sides | guessed | none (P4-RE-8 confirms) |
| `BankaToBankaMoveClinet` (Blueprint) | `DropBankaSlot`, `slot`, `DropSlotInfo`, `SlotInfo` | — | a move inside the bank | guessed | none (P4-RE-8) |
| `BankaGoldIslemServer` | `bType` | ? | `ByteProperty`; deposit or withdraw, not read | open | open (P4-RE-7) |
| `BankaGoldIslemServer` | `newGold`, `pTargetNpc` | — | `UInt64Property` (the amount), object | guessed | none |
| `BankaGoldIslemClinet` | `TypeValue` (client `Type`) | ? | `ByteProperty` | open | open (P4-RE-7) |
| `BankaGoldIslemClinet` | `NewBankaGold`, `NewInvGold` | — | `UInt64Property` ×2: the balances after the move | guessed | none |
| `UpdateInventoryBanka` (Blueprint) | `ItemsArray` | — | `ArrayProperty`, element not named. Candidate `InventorySlotInfo`: the member `MMO_Native_Player.BankaArray` (+0x11C0) is `TArray<InventorySlotInfo>`, as is the 0x31 `bank_inventory_list` | open | candidate (P4-RE-6) |
| `UpdateInventoryBanka` | `BankaGold` | — | `StrProperty`; the bank gold as a decimal string, like the 0x31 `bank_money` (`BankaMoneyDb`) and the member `BankaGoldText` | guessed | none (P4-RE-6 confirms) |
| 0x31 s2c (Phase 1 row) | `bank_inventory_list`, `bank_money` | — | `PlayerControllerNative.BankaInventoryListDb` (+0xB00), `BankaMoneyDb` (+0xB10, ANSI decimal string) | verified (layout) | Task 8 fills them from the account bank |

Structs and enums: `InventorySlotInfo`. The bank is account-scoped (K132 Q2, K57; `inventory_slot` owner check). These enums are reasons only, with no wire field:
- `EItemDeleteType::Bank` (1);
- `ItemFlag::ITEM_FLAG_NOT_BANK` (11), `ITEM_FLAG_NOT_TRADEMERCHANTBANK` (21) and their sealed forms. Task 8 refuses a deposit of these: `link` in the code, `verified` as enum values;
- `EGoldLossType::Banka` (3), an economy log reason;
- `ELogTimingProcessSourceType::Bank` (5).

## 5. Mounts and pets

| Record | Field | Enum | Evidence | Status | Action |
|---|---|---|---|---|---|
| `tcp:0x33:player_change_mount_request` | `mount_change_type` | ? | the sender `FUN_145668120` writes `[0x33][Type]`; its only caller, `SendPlayerChangeMount(Type)`, passes the Blueprint value through; never captured (G-P2-08, carried as G-P4-21) | open | open (P4-RE-16) |
| `tcp:0x33:player_change_mount` | `mount_id`, `actor_id` | — | handler 0x14563FF50 writes `IsMount` (+0xCB8), looks up the mount speed table, and refuses a mount on `MOUNTRACE` maps. `mount_id` ≤ 0 dismounts | verified (static) | keep |
| `tcp:0x03` actor entry (Phase 1 row) | `mount_item_num` | — | `IsMount` (+0xCB8): 0 on foot, else the mount item number | verified (static) | Task 13 fills it |
| `ServerChangeLocamatif`, `MultiChangeLocamatif` | `TypeValue` (client `Type`) | candidate `NativeLocomatifState` (0 idle, 1 sit, 2 mount) | `ByteProperty` (Blueprint); the namesake member `LocomatifState: NativeLocomatifState` (+0x4C0, SDK) | open | candidate (P4-RE-17) |
| `UcusDurum` | `Durum` | — | `BoolProperty`. "Flight state" (Turkish); the caller is not read; absent from the captures (Phase 2 triage) | guessed | none (P4-RE-17) |
| `ClientUpdateAnimal` | `isfind`, `Info` | — | `BoolProperty`, `struct:CharacterAnimals` | guessed | none (P4-RE-18) |
| `ServerPlayerAnimalExchange` | `itemslot`, `ItemNum` | — | `ByteProperty`, `IntProperty`; `EItemDeleteOperationType::DeleteOperationShopAnimal` names an animal shop | guessed | none (P4-RE-18) |
| `ClientReciveAnimalsInfo` | `NewPlayerAnimals` | — | `array:struct:CharacterAnimals`; Phase 1 sends it empty (K115 stub). The member `PlayerAnimals: TArray<CharacterAnimals>` (+0x2990) and `PlayerAnimalsDb` (+0xB40) match | verified (type) | keep |

The mount and pet summon goes through the skill bar, not through these records. The use of a `MAGIC_TYPE18` skill with `action_type` 2 (mount, 44 rows) or 3 (pet, 39 rows) arrives as c2s 0x19 and is answered by s2c 0x05 and 0x23 (G-P4-21). Phase 3 refuses those actions before any charge (`mount_or_pet_until_phase_4`, `ro-game` `magic::unbuilt`). Two links are open (P4-RE-16):
- from the mount skill (`action_id` 491301..491344) to the `MountInfoDT` key (item number 8004xxxxx);
- from the pet number (491001..491136) to a pet record.

The type-6 transform stays unwired (G-P3-18). It has no wire field of its own beyond the 0x19 cast and the 0x23 buff.

**Structs and tables:**
- **`CharacterAnimals`** (24 B):
  - `ItemId`, `SkillId` and `Level` are i32 (`guessed`);
  - `Type` (catalog `TypeValue`, u8) is `open`. Candidate: the `MAGIC_TYPE18` `action_type` (2 mount, 3 pet); `none` until P4-RE-18;
  - `UnixExprationTime` is i32, unix seconds (`guessed`, from the name);
  - `Flag` (catalog `ItemFlag`, u8) is `guessed`.
  G-X-08 gives these meanings to phase 4.
- **`content.mount`** (48 rows, `speed` cm/s, guessed by K98) and **`content.magic_type_18`** (223 rows): verified.
- **`MMO_Native_Player`:** `IsPet` (+0xCBC, i32) has no known wire carrier. 0x03 reads `IsMount` only (P4-RE-18). `IsMountPlayer` (+0x474 on the movement class) is client state.

## 6. Premium

| Record | Field | Enum | Evidence | Status | Action |
|---|---|---|---|---|---|
| `Client_SwitchPremiumResult` | `ResultCode` | `ESwitchPremiumResultCode` (0 Success, 1 InvalidPremiumType, 2 InvalidServer, 3 PremiumHasExpired, 4 CooldownNotCompleted, 5 AlreadySameSelected, 6 CharacterIsBusy) | `rpc-param-types-live.json` (3 bits) | verified | keep |
| `Client_SwitchPremiumResult`, `Client_PremiumStateChange` | `PremiumType`, `bPremiumType` | `EPremiumType` plus the old types 200 and 201 (the key of `content.premium_type`) | `ByteProperty`, 8 bits; `0x1457C55D0` passes `m_bPremiumType`, the key of every `PREMIUM_ITEM` lookup | verified | resolved by Task 14 ([re-premium.md](re-premium.md)) |
| `Client_SwitchPremiumResult`, `Client_PremiumStateChange` | `PremiumTime`, `iPremiumTime` | — | Unix seconds (UTC) of the active premium's end | verified | resolved by Task 14 ([re-premium.md](re-premium.md)) |
| `Client_SwitchPremiumResult`, `Client_PremiumStateChange` | `PremiumInfoAll` | — | `TArray<PREMIUM_MAININFO>` `{Type: u8, ActiveServer: u8, ExpirationDate: DateTime}` | verified | resolved by Task 14 ([re-premium.md](re-premium.md)) |
| `Client_PremiumStateChange` | `PremiumInfoEx` | — | `struct:PREMIUM_INFOEX` (catalog): the extra "PREMIUM CAFE" premium; `bIsActive`, `Type`, `PremiumTag` and `ExpirationDate` are read by `WBP_PremiumInfo` | verified (layout); `IPAddress` and `PremiumType` open | sent inactive and empty (G-P4-54) |
| `Server_SwitchPremiumType` | `PremiumIndex` | — | the position in `PremiumInfoAll`, from 0 (`WBP_PremiumInfo`, `WBP_PremiumButton`) | verified | resolved by Task 14 ([re-premium.md](re-premium.md)) |
| `Server_ExchangePremiumCoupon` | `ItemId`, `itemslot` | — | `IntProperty` ×2; the coupon item and its slot | guessed | none |
| `ClientUpdatePremiumInfoNotice` | — | — | no parameters | verified | none |
| `Server_ReloadPremiumFromDB` | `pUser` | — | object `MMO_Native_Player`; a reload for a named user, likely a GM or web-shop path | open | open (P4-RE-21) |
| `ServerSendWebShop`, `ServerPremiumReloadShop`, `ClinetSendWebShop` | `ID`, `WebShop`, `CrcWebShop`, `GiftID`, `code` | — | `IntProperty` and `StrProperty`; the cash shop. Not read | open | open (P4-RE-21) |
| 0x31 s2c (Phase 1 row) | `premium_type`, `premium_time`, `premium_infos` (`PREMIUM_MAININFO` ×n) | — | the handler 0x14563AAD0; Phase 1 sends 0 and an empty list (facts `tcp.player.premium_type_none`, `premium_time_none`) | verified (layout) | Task 14 fills them (G-P4-23) |

**Structs and tables:**
- **`PREMIUM_MAININFO`** (16 B): verified in the TCP catalog (0x31). In UDP it is only a candidate element.
- **`PREMIUM_INFOEX`** (56 B): verified as a layout.
- **`content.premium_type`** (9 rows, Rise `PREMIUM_ITEM`) and **`content.premium_exp`** (31 rows): verified. These are the modifiers Task 14 applies:
  - `drop_percent` and `noah_percent`;
  - `item_sell_percent` and `repair_discount_percent` (G-P3-61);
  - `upgrade_cost_discount_percent` (the rewindable executor applies it with the clan discount);
  - `teleport_cost_discount_percent`, `experience_restore_percent` and `bonus_loyalty`.
- **`PremiumPropertyOpCodes`** (0 PremiumExpRestorePercent … 31 CraftingDoubleXPRateBonus): the `Type` of the client's own `GetPremiumPropertyBP(Type)`, a lookup into the `PREMIUM_ITEM` columns. No wire field uses it (`none`). Task 14 can use it as the named column order.

## 7. Enums of these systems that no wire field uses yet

| Enum | Values | Use in Phase 4 | Status |
|---|---|---|---|
| `TradeStatus` | 0 NONE, 1 WAIT, 2 AGREEWAIT, 3 TRADE, 4 OKEY, 5 PVPREADY | Task 10's state machine (client state only) | verified (values) |
| `EGoldLossType` | 1 TradeGold, 2 TradeGoldRestore, 3 Banka, 8 ItemUpgrade, 16 RuneCost, 22 CrossExchange, 23 ItemProtectionModule, 24 ItemRecoveryModule, 30 AwakeningLevelChange, … | the economy log's reasons for these systems (the server's `economy_log`, not a wire field) | verified (values) |
| `EGiveItemType` | 3 Trade, 19 CrossExchange, 24 ItemRecoveryModule, 25 ChangeItemModule, 27 AwakeningLevelChange, 29 ItemRecoveryModuleRecover | the same, the gain side | verified (values) |
| `EItemDeleteOperationType` | 5 DeleteOperationShopAnimal, 9 DeleteOperationUpgrade, 15 DeleteOperationAwakeningLevelChange (catalog values; `DeleteOperationQuest` and `DeleteOperationGM` share 2, and the prototype's `server/core/enums.js` numbers every later name one higher) | the delete side; use the names, not the numbers, until a live read settles the duplicate | verified (names) |
| `EExpChangeProcessTye`, `EBPChangeProcessTye` | 8 Trade; `EBPChangeProcessTye` 19 AwakeningLevel | experience and battle-point reasons | verified (values) |
| `ItemFlag` | 6 NOT_TRADE, 10 NOT_TRADEMERCHANT, 11 NOT_BANK, 15 NOT_UPGRADE, 16 NOT_UPGRADETRADEMERCHANT, 17 LOCKALL, 18 WAITINGPROCESS, 21 NOT_TRADEMERCHANTBANK, 22 NOT_TRADEMERCHANT_BUT_UPGRADEABLE, and the sealed forms | the refusal rules of trade, bank and upgrade; `WAITINGPROCESS` is the locked-item candidate of G-P3-29 | verified (values); the rule per flag is P4-RE-5 and P4-RE-13 |
| `EUpgradeType` | 0 EquipmentUpgrade, 1 AccessoryUpgrade, 2 RuinUpgrade, 3 RewindibleUpgrade | candidate of `ServerUprageItemBp.Type` | verified (values) |
| `EGameUpgradeScrollType` | 1 LowClass … 6 MythicClass, 8 Accessories, 15 HighToRebirth, 100 Rewindable, 101 Elite, 102 RegenRecovery | the scroll classes of the upgrade rules | verified (values) |
| `EGameUpgradeMaterialType` | 1 RareShard, 2 EpicShard, 3 UniqueShard | jewelry materials | verified (values) |
| `EItemUpgradeExternalBoosterItemClass` | 0 BoosterNone … 7 MythicBooster | the booster table | verified (values) |
| `SpinBoardPriceType` | 0 PriceNone, 1 Gold, 2 Experience, 3 BattlePoint, 4 RiseCash | candidate of `ServerUprageItemBp.PriceType` | verified (values) |
| `NativeLocomatifState` | 0 idle, 1 sit, 2 mount | candidate of `ServerChangeLocamatif.Type` | verified (values) |
| `EPremiumType`, `PremiumType` | see section 6 | the premium kind; `PremiumType` is a legacy enum with duplicate values | verified (values) |
| `PremiumPropertyOpCodes` | 0 … 31 | the premium modifier columns | verified (values) |
| `ECaptchaType` | 3 UpgradeCount | the forced upgrade captcha (phase 8) | verified (values) |
| `ELogTimingProcessSourceType` | 1 Animals, 4 Bag, 5 Bank | log reasons of timed items | verified (values) |
| `ERiseCospreWingsTable` | 0 Wings, 1 Fairies | the wing and fairy costumes (`UcusDurum` flight candidate) | verified (values) |

## 8. Summary

- **Already linked and confirmed** (`keep`):
  - `ETradeType` on 4 native trade RPCs;
  - `EUpgradeRequestType` and `EGameUpgradeErrorCodes` on the 4 jewelry and rewindable records;
  - `MMOBagInvOpr` on the 2 bag records;
  - `EBankaServer` on the 2 bank item records;
  - `ESwitchPremiumResultCode`;
  - `CharacterAnimals` as the animals array element;
  - the 0x33 s2c fields.
- **Candidates** that a live read settles: the 5 Blueprint `TradeType` parameters, `Client_UpgradeResultCallback.ResultCode`, `ClinetUprageError.ErrorCode`, `ServerUprageItemBp.Type` and `.PriceType`, `ServerChangeLocamatif.Type` and `MultiChangeLocamatif.Type`, and the element types of `NewInv`, `ItemsArray` (bank), `PremiumInfoAll` (×2) and `RequiredItemData`.
- **Open:** the trade `Type` bytes and the verify ranks; the bank gold `Type` and the bank slot roles; the upgrade arrays, `ReTypeUpgrade` and `ShowAnvilFx.succes`; the bag tab base; the 0x33 c2s `mount_change_type`; the `CharacterAnimals` members; the premium time unit, `PremiumIndex`, the `PREMIUM_INFOEX` members and the web shop.
- Every open point is a request in `docs/phase-4/RE.md` (P4-RE-1 to P4-RE-21). None of these fields is coded before its request answers (R-PROTO-1, R-PROTO-2).
