# Task 11 — Item upgrade (Anvil: scroll + item, success / fail / destroy)

Static read from the POC UFunction map + `rpc-param-types-live.json` + prior UI work (`AnvilUprageUI`, `RelicUpgradeUI`). Ghidra MCP was down this session; the array-param *element layouts* (`Materials`, `RequiredItems`, `RequiredItemData` — all `inner_type "?"`) are flagged for a Ghidra/capture pass. No PII, no PAK key.

## Enums (from live param types)
- **`EUpgradeRequestType`** (max 3) — the request discriminator (equipment / jewelry / rewindable, +1). Carried by every upgrade request + result.
- **`EGameUpgradeErrorCodes`** (max 15) — the result code on the s2c reply; this single field encodes **success / fail / destroy / downgrade / insufficient-materials / locked …** (15 values). This is how the client knows which of "success, fail, destroy" happened.

## Three upgrade channels
1. **Equipment / accessory upgrade (anvil, scroll + item):**
   - c2s: `ItemUprageServer` @0x145547D80, `ItemUprageServerEquipment` @0x145548660, `ItemUprageServerAccessories` @0x145548110. The client removes the consumed items optimistically via `ItemUprageClinetRemoveItem` @0x145547BD0; upgrade slot test `IsUprageSlot` @0x145547280.
2. **Jewelry upgrade:**
   - c2s **`Server_JewelryUpgradeRequest(Type: EUpgradeRequestType, Materials: [], RequiredItems: [])`** @0x1455671E0.
   - s2c **`Client_JewelryUpgradeResult(ResultCode: EGameUpgradeErrorCodes, Type: EUpgradeRequestType)`** @0x1455135B0 (BP `OnJewelryUpgradeResult`).
3. **Rewindable upgrade:**
   - c2s **`Server_RewindableUpgradeRequest(Type: EUpgradeRequestType, RequiredItems: [])`** @0x145567B70.
   - s2c **`Client_RewindableUpgradeResult(ResultCode: EGameUpgradeErrorCodes, Type)`** @0x145514290 (BP `OnRewindableUpgradeResult`).
- **Protection item** (anti-destroy): s2c `Client_ProtectionItemResult` @0x1455137D0 (`OnProtectionItemResult`) — the result of using a protection scroll that prevents destroy on fail.
- **Awake-level upgrade**: c2s `Server_UpgradeAwakeLevel` @0x1455539C0.
- **Anti-bot**: `ClientForceUpgradeCaptcha` @0x145510C20 / `OnClientForceUpgradeCaptcha` — the server can force a captcha before an upgrade.

## Required-items query (what the client asks before upgrading)
- c2s `GetUpgradeRequiredDatas_Server` @0x1455DFD90 → s2c **`Client_ResultUpgradeRequiredDatas(RequiredItemData: [])`** @0x1455D6990 (BP `OnClient_ResultUpgradeRequiredDatas`). This lets the anvil UI list the materials/scrolls a given upgrade needs.

## Rates & costs: client shows them from CLIENT-SIDE tables (not per-attempt server values)
The client computes/displays the success rate and cost itself, from data tables loaded at startup — the server is **not** asked per attempt for the rate:
- **`getItemUpgradeRate`** @0x145581280 — success rate for a given item/level.
- **`getItemUpgradeCostPrice`** @0x145580F20 — gold cost.
- **`getItemUpgradeRequiredItems`** @0x145581540, **`getItemUpgradeGradeUpdateMaterials`** @0x145581060 — materials.
- **`getJewelryUpgradeCost`** @0x145581840, **`getJewelryUpgradeMaterialCount`** @0x145581A90, **`getUpgradeReqItemType`** @0x145584790.
- Tables: `ServerDataBase.LoadItemUpgradeTable`, `LoadItemUpgradeAccessoriesTable` @0x1455429B0. Booster rows: `SqlLiteBlueprintFunctionLibrary.GetItemUpgradeExBoosterInfo` @0x1455DB7F0 / `SetItemUpgradeExBoosterMap`; `GetItemUpgradeExBoosterTableID` @0x14552BB60.
- Item classifiers (which slot is a scroll vs item vs material vs booster): `IsItemUprageScroll` @0x145544380, `IsItemUprageItem` @0x145544270, `IsGradeUpgradeScroll` @0x1455435A0, `IsBonusUpgradeScroll` @0x1455422A0, `IsItemUpgradeMaterial` @0x1455441E0, `IsItemUpgradeBooster` @0x145544150, `IsUpgradeBoosterUseable` @0x1455471F0, `IsAccessoryUpgradeMaterial` @0x145541FE0, `IsItemRewindableBooster` @0x145543FB0, `IsItemRewindableUpgradeItem` @0x145544040, `isUpgradeableRuneStone` @0x145586D50.

**So for the server:** the actual success-roll + destroy decision must be done server-side (the client only *displays* the rate from its table and sends the request); the reply's `EGameUpgradeErrorCodes` tells the client success/fail/destroy. Our server must roll against the same rate table (export `ItemUpgradeTable`/`...AccessoriesTable`) and answer with the right code.

## Needs Ghidra / a capture (flag)
- Element layout of `Materials` / `RequiredItems` / `RequiredItemData` arrays (slot + id + count per element).
- The exact `EGameUpgradeErrorCodes` value→meaning map (which code is success vs fail vs destroy vs downgrade) — read the enum, or capture one of each outcome.
- The equipment-path `ItemUprageServerEquipment`/`...Accessories` wire (which slots carry item vs scroll vs booster).

## Ghidra close (2026-12-19) — enums + request wire
**`EUpgradeRequestType`** (reflection strings): `0 None`, `1 PreviewNextItem`, `2 UpgradeItem`. So the "Type" on every upgrade request/result is: preview (show next-level result, no commit) vs the real upgrade.

**`EGameUpgradeErrorCodes`** (reflection strings, 16 names — exact int values are declaration order; confirm byte values via a live enum dump if byte-precision is needed):
`UpgradeSucceeded`, `UpgradeFailed`, `UpgradeScrollFailed`, `UpgradeNeedCoins`, `UpgradeNoMatch`, `UpgradeTrading`, `UpgradeRental`, `UpgradeSteady`, `UpgradeBoosterNotUseable`, `UpgradeWrongMaterial`, `UpgradeCoolDown`, `UpgradeMacro`, `UpgradeWeightProblem`, `UpgradeEmptySlotNeeded`, `UpgradeBanned`, `UpgradeNotEnoughMaterialEx`.
- **success** = `UpgradeSucceeded`; **fail** = `UpgradeFailed` (plain roll fail) / `UpgradeScrollFailed` (scroll-specific); `UpgradeSteady` = grade held / no change.
- **There is NO separate "destroyed" code.** Destroy-on-fail is `UpgradeFailed` **plus the server removing the item**; a protection item (reply `Client_ProtectionItemResult` @0x1455137D0) prevents the removal. So the server decides destroy; the client learns it from the inventory writeback, not a distinct code.
- The rest are pre-checks the server can also answer: NeedCoins, NoMatch (wrong item for scroll), Trading (busy), Rental (rented item), WrongMaterial, BoosterNotUseable, CoolDown, Macro (captcha), WeightProblem, EmptySlotNeeded, Banned, NotEnoughMaterialEx.

**Request wire (from the exec thunks):**
- `Server_JewelryUpgradeRequest(Type: u8 EUpgradeRequestType, <u8>, <i32 slot/id>, Materials: TArray, RequiredItems: TArray)` @0x1455671E0 — two TArray params (element struct not resolved from the thunk; likely `{i32 itemId, i32 count}` or an `InventorySlotInfo` ref — confirm with a live `read_function_props` for the inner_struct).
- `ItemUprageServerEquipment(<u8>, <u8>, item: InventorySlotInfo, scroll/second: InventorySlotInfo, materials: TArray, type: u8 enum, i32 slot, <4B>, obj, obj)` @0x145548660 → impl `FUN_14579C7D0`. So the equipment upgrade sends the **full `InventorySlotInfo` for both the item and the scroll** (not just ids), plus a materials array and a type byte.

## P4-RE-10 — `ServerUprageItemBp` enums resolved (Ghidra, 2026-12-19)
- `Type` = **`EUpgradeType`**: `0 EquipmentUpgrade, 1 AccessoryUpgrade, 2 RuinUpgrade, 3 RewindibleUpgrade, 4 UpgradeTypeMax`.
- `PriceType` = **`SpinBoardPriceType`**: `0 PriceNone, 1 PriceGold, 2 PriceExperience, 3 PriceBattlePoint, 4 PriceRiseCash` (the anvil pays in gold normally; the other price types exist for event/cash upgrades).
- Still live-pending: `SlotScrollArray` inner, and what `PriceValue` / `ExBoosterPercentage` carry.

## Q11-5 + P4-RE-15 — recovery / cross-exchange / item-change / protect (static thunks, 2026-12-19)
Record shapes from the c2s exec thunks (impl is vtable-dispatched):
- **`ServerChangeItem_v2`** @0x145560B90 → impl vtable+0xF18: `(ItemSlotList: TArray<u8>, i32, i32, bool)` — the item-change (ItemChangerModule) request; `ItemSlotList` = slot-index byte array (like the upgrade arrays). `ServerChangeItem` @0x145560AC0 is the v1. Helpers: `SqlLiteBlueprintFunctionLibrary.ChangeItemFinder/ChangeItemIsBonus/ChangeItemSuccess/GetChangeItemData` + `isInventoryChangeItem` (the change recipe/success lives in a SQLite-backed table).
- **`Server_RecoverItem`** @0x145567510 → impl vtable+0x11D8: `(i32 slot, i32, u64 serial)` — recover a consumed/destroyed item by its serial (`RecoverItemSystemModule`). Backs `EGoldLossType` 24.
- **`Server_ProtectItem`** @0x1455673C0 → impl vtable+0x11E0: `(i32 slot, i32, FString password)` — **P4-RE-15 answered: it is a PASSWORD lock** (the FString is the password). Reply `Client_ProtectionItemResult` carries `OldItemFlag`/`NewItemFlag` (`ItemFlag` values — the lock toggles the binding flag). Backs `EGoldLossType` 23.
- **Cross exchange:** c2s `Server_CrossExchange` @0x1455E98B0 / `Server_ExchangeItemRun` @0x1455E9B50 → s2c `Client_CrossExchangeResult` @0x1455D3BF0 (`ResultCode`) / `Client_ExchangeItemRunResult` @0x1455D4020. (`LoadExchangeItemTable`/`LoadMakeExchangeItemGrupTable` = the exchange recipe tables; `getMainIDToCrossExchangeItemModuleAsset`.)

## Q11-1 / Q11-2 (live, 2026-12-19)
- **Q11-1:** `ServerUprageItemBp.Type` is a **raw `ByteProperty`** (no `Enum` pointer on the param — confirmed by `read_class`), so the "1 = upgrade / 2 = preview" is a **client-side convention** (EUpgradeRequestType-style: 1 commit, 2 preview), applied after decode — not the `EUpgradeType` labels. Encode `Type` as a plain `u8`.
- **Q11-2:** the upgrade **rate/cost tables are SQLite-backed**, not UDataTables — the client reads them via `SqlLiteBlueprintFunctionLibrary` (`GetItemUpgradeExBoosterInfo`, `getItemUpgradeRate`/`CostPrice` query the SQLite DB). Only `DT_ItemUpgradeExternalBoosterInfoDB` is a UDataTable (the external-booster info). **The server must roll against the same SQLite `ItemUpgrade` rows** (already in the extracted client DB) — point the importer at the SQLite upgrade table, not a .uasset DataTable.

## Q11-4 (live, 2026-12-19)
Jewelry/rewindable/awake upgrades: same as Q11-2 — the **data rows (costs, limits, success rates) are SQLite-backed** (`SqlLiteBlueprintFunctionLibrary`: `GetItemUpgradeExBoosterInfo`, the jewelry/rewindable rate rows). `getJewelryUpgradeCost` @0x145581840 / `getJewelryUpgradeMaterialCount` @0x145581A90 and the awake path (`Server_CanAwakeLevelChange`→`Client_CanAwakeLevelcHange(MaxAwakeLevel)`→`Server_UpgradeAwakeLevel`) read those rows. **Importer: use the extracted client SQLite upgrade/jewelry/awake tables** (not .uasset DataTables). Only `DT_ItemUpgradeExternalBoosterInfoDB` is a UDataTable.

## Correction (Task 11a, 2026-12-19)
Checked against the data and the client code; details in [`upgrade-tables.md`](upgrade-tables.md).
- **Q11-2 and Q11-4 are wrong about the SQLite.** The client database has one upgrade table, `RATE_INFO_UPGRADE`, with **0 rows** in both memory dumps. It has no cost, jewelry or awake table. The fees and materials are compiled into `getItemUpgradeCostPrice`, `getItemUpgradeRequiredItems`, `getJewelryUpgradeCost` and `getJewelryUpgradeMaterialCount`; awake levels are the DataTable `DT_PlayerAwakening`, already imported; relic and Nyra recipes are the data assets `RelicUpgrade` and `NyraUpgrade`. Set rows are in the SQLite, as written. **There is nothing to roll against for the classic anvil:** its chances are only on the official server.
- **Protection** (`Server_ProtectItem`) is a lock with the account's one-time password ("OTP Password" in `WBP_ItemProtection`), not an insurance against a failed upgrade.
- **`Server_RecoverItem`** turns a soulbound item into its free version (`SoulBoundRecoverySystem`, one entry); it does not bring back a destroyed item.
- **A failed anvil upgrade destroys the item:** `ItemUprageClinetRemoveItem` (body 0x14579C1D0) empties the slot when the result is a failure. It takes one piece of every scroll and leaves the shards to the server's own update.
- **`ServerChangeItem_v2.ItemSlotList` is an array of `i32`**, not of bytes (Task 11c, the registered property parameters), and the request is the Item Combine window's, not the cross exchange's: [`re-item-services.md`](re-item-services.md).
- **`Server_RecoverItem`'s third parameter is the data asset** (an object reference), not a serial (Task 11c).
- **The classic and the jewelry executor are the shared empty stub** 0x1412B41B0 in the player's vtable (+0x1028, +0xAF0).

## Task 11b (2026-12-20): what the shipped code decides

Read from the cooked Blueprints (kismet) and the executable (Ghidra, image base 0x140000000). This section replaces the open points above where it names them.

**The server half of the anvil is in the shipped Blueprint** (`ModularPlayerCharacter_C`, ubergraph from 0x24DB4). After the native executor it sends, in this order:

| Outcome | Records |
|---|---|
| always | `Client_UpgradeResultCallback(NewItemNum, ResultCode, RuinDetails)` |
| failure (code 0) | `ClinetUprageItemSonuc(false, slot, 0, laid in, no runes, 0)`, `ShowAnvilFx(anvil, 0)` |
| success (1), `Type` 1 | `ClinetUprageItemSonuc(true, slot, new item, laid in, runes, Type)`, `ShowAnvilFx(anvil, 1)` |
| success (1), another `Type` | `ClinetUprageItemPreview(new item, runes)` |
| codes 2 to 6 and 10 to 13 | `ClinetUprageError(code)` |
| codes 7, 8, 9, 14 | nothing more |

**`Type`.** Anvil window: Confirm sets 1 (0x139E), Preview 2 (0x1132), and an item in the preview slot sends a literal 2. Accessory window: Confirm 2 (0x15E5), Preview 1 (0x1669). Relic window: Preview 1 (0x105D), Confirm 2 (0x12EC). So the anvil's byte is not `EUpgradeRequestType`, which the other two use. [Q-UP-10](RE-queue.md) read the anvil window again: two call sites and no other value; Confirm sends 1 only after the OK of its dialog, Preview sends 2 at once.

**What the client changes by itself** decides which inventory records the server has to send:

- `ItemUprageClinetRemoveItem` 0x14579C1D0 (anvil): a failure empties the slot; a success writes the new number and that item's table duration. It takes one piece of every slot of `ScrollSlotArray` except the shards 370014000 to 370022000 and the relic coupon 810421000.
- `Client_JewelryUpgradeResult` 0x14577E5D0: only for request type 2 and the codes 0 and 1; writes `resultItemID` and `resultItemDuration`; does nothing for item 0.
- `Client_RewindableUpgradeResult` 0x14577E860: for request type 2 it writes `resultItemID` whatever the code is. A refusal must carry the unchanged item.

**`IsUprageSlot`** 0x14579BC80 refuses the flags 1, 2, 3 and 5, every flag from 100 on, and an expiration time above 0.

**A bound scroll, shard or booster** (K197 (2), Task 11c): the executor 0x1457BA9D0 reads the flag of each laid item only to pass over 3 and everything from 100 on, uses up a bound one like any other and writes the item number of the main item alone, so a relic or a Nyra stays as it was. The anvil's and the accessories' executors are not in the client; their result handlers (0x14579C1D0, 0x14577E5D0) write the number and the duration, no flag, which says nothing about the server. There the strictest binding of what is used up passes to the result (`ro_game::item::binding`).

**The relic and Nyra executor** 0x1457BA9D0 is complete and is ported (`ro_game::upgrade::rewindable`): chance = base + base x bonus / 100, plus the booster, or 10000 with the coupon, at most 10000; the roll is 0 to 10000, both included, and fails when the chance is below it; only the item number changes; ten free weight units; the cooldown stamp is the current whole second + 1 and an attempt is refused while now is not above it.

**The anvil's window** adds: rate + booster + rate x slider percent / 100 + rate x `m_IncreaseUpgradeRate` / 100. Slider: percent = position x `MaxPercentage`, price = trunc(position x `MaxValue`); `ExBoosterPercentage` is the position 0 to 1.

**Texts per code** (anvil and relic window): 2 "Preview Upgrade Result", 3 not enough gold, 4 items do not match, 5 rental, 6 wrong scroll, 7 "Blacksmith is not ready", 8 booster, 9 wrong material, 10 "every 3 seconds", 11 captcha, 12 weight, 13 empty slot, 14 not enough material. The accessory window knows 2 (busy), 3 (gold) and 4 to 9 ("do not match").

**`GetUpgradeRequiredDatas_Server`:** no converted Blueprint calls it. The element of the answer is `UpgradeRequiredItemInfo {ScrollID, MaterialID1, MaterialCount1, MaterialID2, MaterialCount2, UpgradeCost, OutputItemID}`.

**`ShowAnvilFx`** is captured (`phase3-anvil-20261212-203244`, frames 13865, 14080, 14233, 14428): 26 bits `17 2d 06 00`, the anvil as a static NetGUID, `succes` 1. The export names the level's actor `DorionAnvil_2` under the persistent level with the checksum 0x295E1466, which a class that replicates only the members of `AActor` has.

**Not in the client:** the classic and the accessory executor (shared empty stub), what a failed accessory upgrade does, the order of the server's checks, and where the anvils stand for the server.
