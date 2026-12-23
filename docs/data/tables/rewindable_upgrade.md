# `content.rewindable_upgrade` — recipes of the relic and Nyra upgrade

Mapping: [`../mapping/rewindable_upgrade.toml`](../mapping/rewindable_upgrade.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0042 |
| Extractor | `pak_data_asset` (class = RewindableItemUpgradeExchangeAsset, array = ItemDataArray); contract: [profession-sources.md](../profession-sources.md) §3 |
| Rows | 65 -> 65 (41 Nyra, 24 Relic) |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | `/Game/MMO/RewindableConversion/NyraUpgrade` and `RelicUpgrade`, the two assets `DT_RewindableUpgradeTypes` names | rows | verified |
| SDK struct | `RewindableItemUpgradeExchangeAsset`, `RewindableUpgradeData`, `RewindableRewardItemInfo` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | member names, types, offsets | verified |
| Client code | the executor 0x1457BA9D0 (client build 2026-12-04, image base 0x140000000) | how the server uses a recipe | verified |

**This corrects `docs/phase-3/blockers.md` ("Upgrade"),** which calls `DT_RewindableUpgradeTypes` empty and concludes that the rates are only on the official server. The table has one row that names two assets, and the assets hold the complete recipes, rates included.

**Snapshot.** The assets are in the snapshot of build 2026-12-04 since the export of 2026-12-20 (16 more packages; the 1,937 earlier ones are byte-identical).

HDKO (K40): none. The table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Values |
|---|---|---|---|---|---|---|---|---|
| `rewindable_upgrade_asset` | object path | text | the recipe list; the client names it in `Server_RewindableUpgradeRequest` | — | — | no | verified | 2 |
| `item_id` | `ItemNum` | integer | the item laid in the window | — | — | no | verified | 65 distinct |
| `is_active` | `IsActive` | boolean | flag of the recipe | — | — | no | verified | true in all 41 Nyra rows, **false in all 24 Relic rows** (decision 2) |
| `grade`, `next_grade` | `nGrade`, `nNextGrade` | smallint | level before and after a success | — | — | no | verified | 0..40, 1..41 |
| `booster_item_id` | `BoosterItemNum` | integer | the item that adds `booster_rate_basis_points` | — | — | no | verified | 379258000 Lucky Charm in every row |
| `success_item_id`, `fail_item_id` | `SuccessItemInfo.ItemNum`, `FailItemInfo.ItemNum` | integer | what the item becomes | — | — | no | verified | all exist in `content.item` |
| `success_item_amount`, `fail_item_amount` | `.Amount` | integer | pieces | — | — | no | verified | always 1 |
| `success_item_duration`, `fail_item_duration` | `.Duration` | integer | as `dismantle_rule_reward.duration` | unresolved | — | no | verified | always 1 |
| `success_item_drop_rate`, `fail_item_drop_rate` | `.Droprate` | integer | weight inside the random pool; unused, the pools are empty | unresolved | — | no | verified | always 10000 |

### 2a. Guessed columns

None.

### 2b. Source members not imported

| Member | Reason |
|---|---|
| `Description`, `SubDescription` | client texts |
| `Ruin`, `RemainingRentalTime`, `ExpirationTime`, `bFlag` of both results; the two random pools and their switches | the default in every recipe; the import **stops** if a patch changes one (`assert_default`) |
| `MaterialData` | `rewindable_upgrade_material` |
| `IsActive`, `IsAcceptPassCoupon` of the asset | true in both assets. Not imported; the import **stops** if one is not true any more (`expect`), because the executor refuses everything of an asset that is switched off |

### 2c. The rule (client executor)

1. `chance` = success rate of the scroll. If `m_IncreaseRewindableUpgradeRate` (+0x13E8) is above 0: `chance += chance x bonus / 100`. With the booster item: `chance += booster rate`. With the pass coupon 810421000: `chance = 10000`. At most 10000.
2. `roll` = a whole number 0..10000, both included. **Failure when `chance < roll`**, so a chance c succeeds with (c + 1) / 10001.
3. Success: the item becomes `SuccessItemInfo` (+0x30). Failure: it becomes `FailItemInfo` (+0xA4). The item is **never destroyed**. (`blockers.md` has the two offsets exchanged; the SDK struct and the code agree on this reading.)
4. Scroll, booster and coupon are consumed in both cases. The coupon is refused unless its `duration` equals `next_grade`.
5. Gold: `gold_cost` less the premium and clan discount. Ten free weight units are required.

### 2d. Sample rows

| Item | Success | Failure | Active |
|---|---|---|---|
| 620012006 Nyra (Lv6) | 620012007 | 620012005 | true |
| 620012000 Nyra (Lv0) | 620012001 | 620012001 | true |
| 620011012 Relic (+12) | 620011013 | 620011010 | false |

On a failure a Nyra falls to the last multiple of five (to level 1 below 5). A relic does the same up to +19; from +20 to +24 it falls to +15.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `rewindable_upgrade_pkey` | `(rewindable_upgrade_asset, item_id)` | 65 distinct; the executor takes the first recipe of an item |
| Foreign keys | one per item column | → `content.item(item_id)` `ON DELETE RESTRICT` | 0 violations |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Both outcomes stay columns of one row | each recipe has exactly one of each; the pools are empty |
| 2 | `is_active` is imported as stored, but **the server accepts an inactive recipe** | K188 (user, 2026-12-20): relics can be upgraded. It is also what the client's executor does: it tests only the flag of the asset. The flag stays in the data as the source has it; no server rule reads it |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | Can a relic still be upgraded on the official server? | nothing: ours accepts it (K188) | the optional look of the parity protocol |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
