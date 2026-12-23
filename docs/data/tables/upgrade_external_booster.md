# `content.upgrade_external_booster` — extra chance bought with gold, experience or battle points

Mapping: [`../mapping/upgrade_external_booster.toml`](../mapping/upgrade_external_booster.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0043 |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md) |
| Rows | 28 -> 28 (7 item groups x 4 currencies) |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/UpgradeExternalBooster/DT_ItemUpgradeExternalBoosterInfoDB` | rows | verified |
| SDK struct | `ItemUpgradeExternalBooster`, `ItemUpgradeExternalBoosterData` | types | verified |
| Client code | `GetItemUpgradeExBoosterTableID` (body 0x145739E60, client build 2026-12-04, image base 0x140000000) | which row an item and a currency use | verified |

HDKO (K40): none. This is the only upgrade table of the client that is a DataTable; it is in the snapshot already.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Values |
|---|---|---|---|---|---|---|---|---|
| `row_name` | row key | text | name of the row | — | — | no | verified | 28 |
| `upgrade_external_booster_id` | `TypeID` | integer | number the client looks up | — | — | no | verified | 1..604 |
| `description` | `Description` | text | "Not useable" in the RiseCash rows | — | — | no | verified | |
| `item_group_type` | `BoosterData.ItemGroupType` | smallint | item group | — | EItemUpgradeExternalBoosterItemClass | no | verified | 0..7 |
| `price_type` | `BoosterData.PriceType` | smallint | currency | — | SpinBoardPriceType | no | verified | 1..4 |
| `maximum_price` | `BoosterData.MaxValue` | integer | the most a player can pay | — | — | no | verified | 0..1,000,000,000 |
| `maximum_bonus` | `BoosterData.MaxPercentage` | real | the bonus at the most, in percent of the chance | — | — | no | verified | 0..10 |

### 2a. Guessed columns

None.

### 2b. Values

| Item classes | Id + 1 gold (max 100,000,000) | Id + 2 experience (max 1,000,000,000) | Id + 3 battle points (max 75,000) |
|---|---|---|---|
| 1 common (ids 1..3) | 10 % | 5 % | 10 % |
| 2 rare (101..103) | 10 % | 5 % | 10 % |
| 3, 5 epic (201..203) | 9 % | 4 % | 9 % |
| 33, 34, 35 unique (301..303) | 8 % | 4 % | 8 % |
| 36, 37, 38 legendary (501..503) | 8 % | 4 % | 8 % |
| 39, 40, 41 mythic (601..603) | 8 % | 4 % | 8 % |

The jewelry group (401..404) and every RiseCash row are 0. The lookup never returns a jewelry id: it takes the class row for accessories of class 34, 37 and 40.

The percentage is **relative**: the window adds `rate x percent / 100` (E-1). 10 % on a 75 % chance gives 82.5 %.

Two quirks of the data are kept: `MythicItemGold` (601) has item group 0, and the inner `TypeID` of 504 and 604 is 0.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `upgrade_external_booster_pkey` | `(upgrade_external_booster_id)` | 28 distinct |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The server computes the bonus itself from `PriceValue` and never uses the client's `ExBoosterPercentage` | R-PROTO-7: the client may send any number |
| 2 | `MaxPercentage` → `maximum_bonus`, type `real` | it is a float in Rise; N-22 keeps `percent` out of the name of a real column |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | ~~How much does a partial payment give?~~ **Answered 2026-12-20 (Task 11b):** linear. The window (`AnvilUprageUI_C`) computes the percent as slider x `maximum_bonus` and the price as slider x `maximum_price`, truncated. Open: whether the official server rounds the added chance as ours does (truncated) | — | parity protocol, step 3 |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
