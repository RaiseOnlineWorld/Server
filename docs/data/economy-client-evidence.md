# Economy Tables: What the Client Code Proves

Evidence used by the table documents of group 14e (shop, premium, drop and exchange lists, upgrade rates, gathering, rank and title bonuses). Every entry is referenced there as E-n.

**Method.** Client build 2026-12-04. Native functions were read in the unpacked executable (image base 0x140000000; function addresses from `ufunction-native-map.json`). Blueprint widgets were read as bytecode from `zendecoded/`. Rows come from two full-memory dumps of the running client; both give the same rows. All of this shows what the **client** does. The official server may differ, which is why values stay subject to observation (K33).

## Summary

| Question | Answer |
|---|---|
| Do `RATE_INFO_MONSTER` and `RATE_INFO_EXCHANGE` contain chances? | No. They are display lists: what can drop, not how often (E-3, E-4) |
| May they drive the server? | Only as the list of possible items. The chances are missing |
| Scale of upgrade rates | 10000 = 100 % (E-1). The client table is empty |
| Scale of drop and exchange rates | monster drops: 10000 = 100 %, verified by the client's drop generator (E-13); exchange rates: not proven |
| Which price does an NPC shop use? | the client shows and checks the price of the item, not `SELLINGITEM.BuyPrice` (E-5, E-6); the official server deducted exactly that for two purchases and paid `BuyPrice` / 5 for three sales (official session 2026-12-12, `docs/phase-3/official-session-mining.md` §11) |
| Which table holds an item number? | `ITEMEXT_n`, not `ITEMBASE` (E-2) |

## E-1 Upgrade rate

Functions `getItemUpgradeRate` (0x14574D8B0), `GetItemUpgradeItemType` (0x145739FF0), `getItemNameToGrade` (0x14574C970); widget `AnvilUprageUI` (`Update Item Upgrade Infos`, `updateTotalChance`).

- Container of `RATE_INFO_UPGRADE`: 0x14BEEC0C0, **0 rows** in both dumps. The loader for it exists (0x145613028).
- A row matches if `ItemType`, `ItemGrade`, `ItemSubGrade`, `ItemClass` and `ReqItem` (the scroll) are equal and the server matches (E-3). The first match is used.
- Result = `Rate`; with a booster `Rate + BoostedRate`. The result is limited to 0..10000.
- The widget divides by 100 and formats `{rate}%`, or `{rate} + {boosterrate}` with a booster. Total shown = rate + booster + rate x external booster / 100 + rate x `m_IncreaseUpgradeRate` / 100.
- `ItemType` by item kind: 210, 220, 230, 240 → 1; weapons → 2; 91..94 → 3; 150..157 → 4; others → 0.
- Grade and sub grade are parsed from the item **name**: text between "+" and ")"; for item classes 5, 35, 38 and 41 it is split at "." into grade and sub grade.
- Boosters: items 810411200 and 810419000 (`IsItemUpgradeBooster`), 379258000 and 810420000 (`IsItemRebitUpgradeBooster`).

## E-2 Item number

Function 0x145739410 (behind `GetItemTable`). For item number n: the base row is `ITEMBASE[n / 1000 * 1000]`; its `Ext` (0..44) names the table; the item is `ITEMEXT_<Ext>[n]`. Without an `ITEMEXT` row there is no item.

Consequence for all groups: a foreign key from an item number to `ITEMBASE.Num` fails for every graded item. All item numbers of this group exist in `ITEMEXT` (27,682 rows, `Num` unique over all ext tables). One item, 136160041, lies in `ITEMEXT_4` while its base row names 8; the client cannot show it.

## E-3 Drop and exchange lists

Functions `getMonsterRateInfoList` (0x145589DC0), `getExchangeDropRateInfoList` (0x145588C80), server test (0x1454F4420).

- `ServerID` "0" = every server; with a comma = list of numbers; otherwise one number.
- Monster rows are used if `MonsterID` is equal, `ItemID` is not 0, `Amount` >= 1 and `Duration` >= 1.
- Exchange rows are used if `ExchangeID` equals the number of the **item** that is opened, `ItemID` is not 0 and, for direct items, `Amount` >= 1.
- `ItemID` above 100,000,000 = item. `ItemID` up to 100,000,000 = `PoolID` in the matching pool table: **all** members are added, with amount, duration and expiry of the member. Those of the referring row are ignored.
- An entry that equals an existing one in item, amount, duration and expiry is not added again. So repeated rows never show.

## E-4 Display versus server

- `getMonsterRateInfoList` is called by `WBP_DropList`, which fills the box `wbxObtainableItemList` and puts item 900000000 (Coin) first. No chance is shown.
- `getExchangeDropRateInfoList` is called by `WBP_DropList` and by `WBP_ExchangeItem`, which uses the list for the rolling animation. The result comes from the server: `Client_ExchangeItemRunResult(ResultCode, EXCHANGE_ITEM_GROUP)`.
- Neither the schema nor the SDK structs of the four tables have a rate member.
- The server structures that do have one are in the SDK but have no rows in the client: `KMONSTERITEMTABLE` (`sIndex`, `iItem[]`, `sPercent[]`, `RuinType[]`), sent to the GM window `WBP_RAP_MonsterDrop` by `Client_GetItemDropInfoOnServer`, and `EXCHANGE_ITEM_GROUP` (with `Droprate`). The per-item drop cap `DopLimit` (limits, reset periods and running counters) is in the SDK without rows as well.

## E-5 Buying from an NPC

Function `IsBuyingSucces` (0x145798D70). For each line: the item exists; `SELLINGITEM` has a row with the NPC's group and the item; 1..9,999 pieces; item `BuyPrice` is not 0; more than one piece only if the item is countable; weight; sum of item `BuyPrice` x pieces <= 2,100,000,000; enough gold; a free slot. `SELLINGITEM.BuyPrice` and `SellPrice` are not read.

The product price x pieces is formed in 32-bit integers and only then added to a 64-bit sum. For large counts it wraps: 1,400,000 x 3,068 gives 232,704, which passes every check. A server must not copy this (R-RUST-3).

**Error codes (decompiled, Phase 3 Task 23).** The body (only caller: the exec thunk 0x1455425F0) writes its `ErrorCoce` in this order: 112 for a busy or dead buyer (merchant state, the byte `+0xF41`, `m_bResHpType` 3..=10, an open exchange, dead); 111 for the owner controller's byte `+0x13B2`; 7 when fewer inventory slots are empty than lines name an `ItemId` of at least 1 (a pre-check before any line); then per line with an item: 1 (no item row, no `SELLINGITEM` row of the NPC's group, a count outside 1..9,999, `BuyPrice` 0), 3 (several pieces of an item that does not stack), 4 (`max weight < weight + Σ weight x pieces`, 32-bit), 5 (the running sum above 2,100,000,000), 6 (the gold `+0x1248` below the sum), 7 (no slot: an empty slot for a single item, a stack or an empty slot for a countable one, `0x145785750`); 0 is success. The shop window shows the server's `BuyingError` code through the same widget event as its own prediction (`NpcSellingUIShopError` → `NpcSellTablo.ShopError(ErrorCode)` → `GameLogsLogShopError`, the names of the Blueprint dumps), so the server answers with these numbers (catalog enum `BuyingErrorCode`; that the official server does is not captured, register). **The texts (P9-148).** `ShopError` picks its text by a Select whose index is the raw code (`docs/phase-9/re-r3-p9-148-shop-error-text.md` (P9-148, peer commit `2a0f9580d`)): buy 1 "You can't carry more than 9999 of this item.", 3 "You can't buy multiple amount of this item", 4 "You can not exceed max weight", 5 "You can not exceed max gold", 6 "You don't have enough gold", 7 "Your inventory is full"; sell 1 the same 9999 text, 2 "You don't have enough amount", 3 the "multiple amount" text, 4 "Max Gold", 5 "You can't sell this item."; 11, 111 and 112 have no case and show the default "UnkNow". The server keeps the client's code for each of the client's causes; a cause only the server knows takes the code whose text names it, and a server fault of the item core answers 112 (`ro_game::shop::ShopRefusal`, tests `crates/ro-game/tests/shop/error_texts.rs`).

## E-6 Prices and the test shop

Function `GetShopGold` (0x145790220) with the prices of the **item**; widgets `NpcSellTablo`, `ShopItem`.

| Case | Formula |
|---|---|
| Buy | `BuyPrice` x pieces |
| Sell | (`BuyPrice` / 5, plus `ItemSellPercent` % of it with premium) x pieces; if item `SellPrice` = 1: `BuyPrice` x pieces |
| Repair | (`BuyPrice`^0.75 + (`BuyPrice` - 10) x 0.0001) x `ItemDuration` / `ItemTableDuration`; with premium x `RepairDiscountPercent` / 100; 0 if item `SellPrice` = 2 or the table duration is 1 |

No tax is applied in these formulas.

Selling group 1000 is read only by the widget `ShopItem`: `BuyPrice` is compared with the selected category, `SellPrice` is the number of pieces passed to `Server_TestShopGiveRewardItem(ItemId, iRewardCount)`. It is a test shop that gives items away. The RPC pair `Server_GetFreeShop` / `Client_GetFreeShop(isAvailable)` lets the server report it as unavailable. Our server keeps it open by default (user decision K55; setting `test_shop_open`) and checks every request against list 1000 (`tables/npc_shop_item.md` 2d).

## E-7 Premium

- `GetPremiumNonDatabaseProperties` (0x14573BD40) builds one tooltip line per column of `PREMIUM_ITEM`: fixed label, value and format. Format 3 prints "%", format 2 prints "+n", format 1 prints the number. The labels are quoted in `tables/premium_type.md`.
- `GetPremiumPropertyBP` (0x14578CD20) returns the columns by `PremiumPropertyOpCodes`; number 6 is the first `PREMIUM_ITEM_EXP` row with the same type and `MinLevel` <= level <= `MaxLevel`, else 0.
- `GetPremiumTag` (0x1454F70C0): 0 Premium None, 1 Elite, 2 Royal, 3 Farm, 4 XP, 5 Battle, 6 Craft, 200 Old Premium, 201 Old Elite Premium.

## E-8 Expiry

Widget `ItemToolTipPopup`: an expiry below 10,000,000 is multiplied by 60 and shown as "Expires ... after claimed"; a larger one is shown as a Unix time, "Expires on ...". So small values are minutes (43200 = 30 days).

## E-9 Gathering

- `getTurnBonusPercentByClass` (0x14558B5B0): row with equal `gathering_type`; class 1 warrior, 2 rogue, 3 mage, 4 priest; anything else 0.
- Widget `KarakterMenuText` adds premium speed bonus, craft skill bonus, tool `SpeedBonus` and the class percentage into one number.

## E-10 Shield defense per class

`GetClassReduceValue` (0x145737E90) looks up `CLASS_REDUCE` with the class number as key; missing row = 100. `getCharacterJob` (0x1457C6940) supplies the key: `ClassType` 1, 5, 6 → 0; 2, 7, 8 → 1; 3, 9, 10 → 2; 4, 11, 12 → 3; anything else (Portu 13..15) → 4. The table is read only for `ReduceType` 1 (ShieldReduce); any other type returns 100. The item tooltip shows shield defense x `ShieldDefenseRate` / 100.

## E-11 Rank rewards

`GetRankingRewardInfo` (0x1454F7FB0) returns every row with equal `RankingIndex`, where `Nation` is not 1 or 2 or equals the player's, `PlayerJob` is 0 or equal, and `ZoneID` is 0 or equal.

## E-12 Which tables the client loads

Loaders with these filters exist: `RATE_INFO_*` (pools ordered by `PoolID`), `BONUS_CLAMPLIMIT`, `BONUS_MAXLIMIT`, `GATHERING_BONUS`, `GATHERING_TOOLS`, `CLASS_REDUCE`, `RANK_REWARDS` (`ItemID > 0`), `SPESIFIC_TITLE_BONUS` (`status = 1`, and per `rank_type` 1..4), `EVENTGIFT_MANAGER` (`Status = 1`). No loader was found for `ZONE_BONUS`, `GATHERING_TOOLBONUS` and `ItemList`.

This corrects the statement in `authoritative-source-map.md` section 1 that these tables are not in the client's memory.

## E-13 Scale of other Rise rates

In the pak DataTables of the rune system, `SuccessRate` is 10000 in every row. `Droprate` sums per row: exactly 10000 in the four `DT_ReforgableRune_Slot*` tables and in the filled rows of the weapon `_Expirated` tables; 6300..8200 in the permanent armor and weapon tables. `RANK_REWARDS.DropRate` is 10000 in all rows. This makes 10000 = 100 % likely for `KMONSTERITEMTABLE.sPercent` and `EXCHANGE_ITEM_GROUP.Droprate`; it does not prove it.

**Settled for the monster drops (2026-12-12, K141).** The client's drop generator (`GiveNpcHaveItem` body 0x1457921B0, `docs/phase-3/formulas-progression-loot.md` §5.3) rolls `trunc(frac × 10000.0f) + 1` against `KMONSTERITEMTABLE.sPercent` (u16) and fires the slot when the roll is at most the chance: 10000 = 100 % (`monster_drop_slot.md`, Task 13b). `EXCHANGE_ITEM_GROUP.Droprate` is not read by that generator and stays unproven.

## Operator changes and the import (decided)

Imported tables are rewritten by every import, so they are never edited.

1. **Chances** live in operator tables that the import never touches: `upgrade_rate`; for drops `monster_drop_table`, `monster_drop_slot`, `monster_drop_group(_item)`; for chests `exchange_reward`, `exchange_reward_group(_item)`; caps in `item_drop_limit`. An item and a group are held in two separate columns (K56). Their item lists are copied once from the imported display lists; the loader report `drop_coverage` shows where the two drift apart after a client patch.
2. **A changed client value** (for example a premium percentage) goes into an override table, as spec 11.1.1 defines (user decision): `content.<table>_override` with the same key and every other column nullable; NULL = use the imported value. Such a table is created when a phase first needs it, with checks that protect the economy (`premium_type.md` 2c). The client keeps showing its own value.
3. **A slot or candidate without a chance never takes part**, and a chest with no taking part candidate is refused without being consumed. Until the operator enters values (Task 36), `ro-import copy-drops` fills every slot, chest candidate and monster group it copies with the K172 placeholder chances (slots and candidates 5,000 of 10,000, group weights the even split of 10,000 cells; guessed, G-P3-143), so drops and chests can be tested; a database the copy has not filled still gives nothing.
4. The operator tables reference items with `ON DELETE RESTRICT`. An import that removes an item still named by them stops and names the rows; this is intended.
