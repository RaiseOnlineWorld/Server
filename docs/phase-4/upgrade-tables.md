# Upgrade tables: inventory and decisions (Phase 4, Task 11a)

Status: **approved 2026-12-20 (K188)**, created by the migrations content 0041 to 0046 and imported. The parity test is in [`upgrade-parity.md`](upgrade-parity.md).

## 1. Result in short

- **The client holds everything except the chances of the classic anvil and of accessories.** Gold fees, shards, scroll rules and accessory costs are compiled into its code. The relic and Nyra recipes, chances included, are in two data assets.
- **The official chances of the classic anvil are not in the client's SQLite.** `RATE_INFO_UPGRADE` is there with 0 rows, in both memory dumps. `re-upgrade.md` (Q11-2, Q11-4) says the rows were already extracted; that is wrong, and it also names jewelry and awake tables that the database does not have.
- **A failed anvil upgrade destroys the item.** The client's own handler empties the slot (0x14579C1D0). A failed relic or Nyra upgrade never destroys: the item falls back to the recipe's fail item.
- **The result of an upgrade needs no table.** `item_id + 1` for anvil, refined and accessory upgrades, `item_id - 1` for a degrade; refinement and restoration follow the item's name, class, kind and stats, which gives exactly one item for every item but 48 test and leftover ones (`upgrade_rate.md` 7d). Enchant is open (7e).

## 2. The tables and the decisions (K188)

| # | Table | What it is | Rows | Values | Decision (K188) |
|---|---|---|---:|---|---|
| 1 | `content.upgrade_rate` ([doc](../data/tables/upgrade_rate.md) §7) | chance of success per item type, class, grade and scroll; the table itself was approved empty (K61) | 888 | **guessed**, from HDKO's values for the same scrolls | start with these values, all marked guessed, until the parity test has run |
| 2 | `content.upgrade_cost` ([doc](../data/tables/upgrade_cost.md)) | gold fee per scroll, class and grade; also says which scroll fits which class | 303 | verified (client code, executed) | approved |
| 3 | `content.upgrade_enchant_scroll` ([doc](../data/tables/upgrade_enchant_scroll.md)) | which stat scroll an armor piece takes | 54 | verified (client code) | approved |
| 4 | `content.upgrade_material` ([doc](../data/tables/upgrade_material.md)) | shards from +6 to +9 | 40 | verified (client code) | approved |
| 5 | `content.jewelry_upgrade` ([doc](../data/tables/jewelry_upgrade.md)) | gold, scroll and shards to raise or lower an accessory | 41 | verified (client code) | approved |
| 6 | `content.rewindable_upgrade` ([doc](../data/tables/rewindable_upgrade.md)) | relic and Nyra recipes: success item, fail item | 65 | verified (data asset) | approved. The server **accepts** the 24 relic recipes the data marks inactive; the flag stays in the data |
| 7 | `content.rewindable_upgrade_material` ([doc](../data/tables/rewindable_upgrade_material.md)) | their scrolls, chances and fees | 147 | verified (data asset) | approved |
| 8 | `content.upgrade_external_booster` ([doc](../data/tables/upgrade_external_booster.md)) | extra chance bought with gold, experience or battle points | 28 | verified (DataTable) | approved |
| 9 | `content.item_cross_exchange` ([doc](../data/tables/item_cross_exchange.md)) | costume groups that can be swapped, with the price | 13 | verified (data asset) | approved |
| 10 | `content.item_cross_exchange_item` ([doc](../data/tables/item_cross_exchange_item.md)) | the items of each group | 418 | verified (data asset) | approved |
| 11 | `content.item_recovery` ([doc](../data/tables/item_recovery.md)) | soulbound item back to its free version | 1 | verified (data asset) | approved |
| 12 | `content.rune_stone` ([doc](../data/tables/rune_stone.md)) | rune stones per slot table | 21,581 | verified (DataTables) | approved; created here, read by Task 12 |
| 13 | `content.rune_stone_type` ([doc](../data/tables/rune_stone_type.md)) | bonuses a stone can roll, with weights | 2,695 | verified (DataTables) | as 12 |

**Settings** (`content.mechanic_setting`), approved with them:

| Key | Value | Source | Status |
|---|---:|---|---|
| `RewindableUpgradeRateBonusOn` | 1 | client switch 0x14BEEB696: the equipment bonus counts for relic and Nyra | guessed (compiled value, as K151) |
| `RewindablePassCouponOn` | 1 | client switch 0x14BEEB7BE: the guaranteed relic scroll 810421000 works | guessed (compiled value) |

The compiled value of a switch is the client's; the official server may run another one. That is why both are `guessed`, as K151 ruled for the other tunables.

## 3. Inventory

| System | Data it needs | Source | In the client? | In our schema |
|---|---|---|---|---|
| Normal upgrade | chance | `RATE_INFO_UPGRADE` | **no**, the table is empty: official server only | `upgrade_rate`, 888 guessed start values |
| | fee, scroll rules | `getItemUpgradeCostPrice` | yes | `upgrade_cost`, `upgrade_enchant_scroll` |
| | shards | `getItemUpgradeRequiredItems` | yes | `upgrade_material` |
| | result | item numbers | yes | `item` |
| | paid extra chance | `DT_ItemUpgradeExternalBoosterInfoDB` | yes | `upgrade_external_booster` |
| | fee discount | `PREMIUM_ITEM.UpgradeCostDiscountPercent` | yes | `premium_type` |
| | equipment bonus | `SET_ITEM.IncUpgradeRate`, 1 on 11 Nyra rows | yes | `item_set` |
| Accessory | fee, scroll, shards | `getJewelryUpgradeCost`, `getJewelryUpgradeMaterialCount` | yes | `jewelry_upgrade` |
| | chance | `RATE_INFO_UPGRADE`, item type 3 | **no** | `upgrade_rate`, 888 guessed start values |
| | Scroll of Supremacy and ancient jewelry | `CHANGE_ITEM` | yes, chances included | `item_change` (2,681) |
| Relic and Nyra ("rewindable") | recipes, chances, fees | `RelicUpgrade`, `NyraUpgrade` | yes | `rewindable_upgrade`, `rewindable_upgrade_material` |
| Rune | stones and rolls | 33 `RuinStoneInfo` DataTables | yes | `rune_stone`, `rune_stone_type` |
| | fee | `EGoldLossType` 16 | **no** | — |
| | shoulder runes (reforge) | 5 of the 33 DataTables | yes | in the two rune tables |
| Awake level | levels, items, bonuses | `DT_PlayerAwakening` | yes | `awake_level` (30), `awake_level_required_item` (160), `awake_level_bonus` |
| Item change | recipes, chances | `CHANGE_ITEM` | yes | `item_change` (2,681) |
| Cross exchange | groups, price | 13 `ItemChangerModule` assets | yes | `item_cross_exchange`, `item_cross_exchange_item` |
| Recovery | one entry | `SoulBoundRecoverySystem` | yes | `item_recovery` |
| Protection | fee, effect | `WBP_ItemProtection`, `Server_ProtectItem` | fee **not found** | none needed, see below |
| Consolation reward | 2 rows, inactive and without items | `DT_SolaceInfoDB` | yes | no table: nothing to import |

**Protection is not a scroll against destruction.** It locks an item with the account's one-time password (the window's field reads "OTP Password"). No password is stored per item, so it needs no table; the account's password is the column `game.account.seal_password_hash` (Task 11c, K193 (2)). The lock is a value of the item's flag: 100 and above, 112 and 113 for the bound forms, as the client's own windows test it ([Q-UP-5](RE-queue.md)). The anvil and the relic window refuse an item with flag 100; every other refusal is the server's task.

**"Guaranteed" scrolls** are the only insurance: 810419000 (anvil), 810420000 (refined) and 810421000 (relic) set the chance to 100 %.

## 4. Import

- `ro-uexport assets` now also selects the 2 recipe assets, the 13 cross exchange groups and the recovery list (16 packages).
- The extractor `pak_data_asset` can read an array inside an array element (`Outer.Inner` with `parent`), an array of plain values (`_value`) can assert that members keep their default (`assert_default`) or a given value (`expect`), and can compare the assets with the DataTable that lists them as active (`listed_active`).
- `pak_datatable` compares DataTables that must be copies of one another (`identical`, `identical_to`): the ten repeated rune tables.
- **Tables 6 to 13** are filled by `ro-import import` from the snapshot of 2026-12-20. **Tables 1 to 5 and the settings** are seeded by migration and never touched by the import. They carry no foreign key to `content.item`, which is empty when the migrations run (ruling P70); the import report counts the references instead.
- Tests: `tools/ro-import/tests/upgrade_mappings.rs` (records, no database) and `group_upgrade.rs` (the real snapshot).

## 5. Open points

| # | Question | Blocks | Who |
|---|---|---|---|
| 1 | The official chances of the anvil and of accessories | parity | user, `upgrade-parity.md` |
| 2 | Arcstone Upgrade Scroll 379266000: the fee formula is known (`jewelry_upgrade.md` 2b), recipe and chance are not | arcstones only | **Closed** (Phase 11 WP-5.4): official guide F 30863 (2026-06-18): two Arcstones of the same kind and level and the scroll, 50 %, 100 % with a Lucky Charm; built in `ro_game::upgrade::arcstone` (the failure destroying the stone guessed) |
| 3 | Elite Upgrade Scroll 379270000: no fee in the client function | that scroll | optional step of the parity protocol |
| 4 | Fee and required item of the protection. [Q-UP-1](RE-queue.md) answers "no fee, no item", but two facts speak against it: the client names the second parameter of `Server_ProtectItem` `RequiredItemID`, and the window has a line "Protection Cost:" (design-time text 1.000.000). [Q-UP-4](RE-queue.md): the password check is not in the client | `Server_ProtectItem` | **Closed** (Q-UP-7, Q-UP-9; Task 11c): no fee and no item, the second parameter is the item itself, the cost line is fixed text |
| 5 | ~~Native defaults of `ItemChangerModule` and `RecoverItemSystemModule`~~ **Closed** by [Q-UP-2](RE-queue.md): every member an asset does not store is 0 or false, so no premium, no free weight and no equipable-only rule for the 13 groups and the recovery. What the server checks and where the result goes is not in the client ([Q-UP-3](RE-queue.md)) | the rules of cross exchange and recovery | designed in Task 11c ([`re-item-services.md`](re-item-services.md)), registered as `guessed` |
| 6 | May +7.4 be upgraded to +8.1? | refined items | official preview |
| 7 | **What an enchant scroll does:** another item number (our reading of the items, built in Task 11b, guessed) or a rune slot of the item ([Q-UP-6](RE-queue.md)). `upgrade_rate.md` 7e has the evidence for both | the parity of enchant | one free preview on the official server: scroll 379222000 on item 201004001, read `NewItemId` and `RuinSlot` |
| 8 | The asset flags `IsActive` and `IsAcceptPassCoupon` (recipes) and `IsActiveAsset` (13 exchange groups) are all true today. They are not imported; the import **stops** when one changes, so that somebody decides | nothing today | controller, when it happens |
