# `content.item_cross_exchange` — groups of costume items that can be swapped for one another

Mapping: [`../mapping/item_cross_exchange.toml`](../mapping/item_cross_exchange.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0043 |
| Extractor | `pak_data_asset` (class = ItemChangerModule) |
| Rows | 13 -> 13 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | the 13 assets `DT_ItemCrossExchangeGroups` lists (all 13 active) | rows | verified |
| SDK struct | `ItemChangerModule` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | member names, types, offsets | verified |

**Snapshot.** The assets are in the snapshot of build 2026-12-04 since the export of 2026-12-20 (16 more packages; the 1,937 earlier ones are byte-identical).

HDKO (K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Values |
|---|---|---|---|---|---|---|---|---|
| `item_cross_exchange_asset` | object path | text | the group | — | — | no | verified | 13 |
| `group_name` | `GroupName` | text | name of the group | — | — | no | verified | 4 |
| `main_item_slot` | `MainItemSlot` | integer | slot number the group belongs to | — | — | no | verified | 100, 105, 107, 110, 112 |
| `price_type` | `ExchangePriceType` | smallint | currency | — | SpinBoardPriceType | no | verified | always 1 (gold) |
| `price` | `ExchangePrice` | integer | price of one swap | — | — | no | verified | always 100,000 |

### 2a. Guessed columns

None.

### 2b. Rows

| Asset | Group name | Main item slot | Items |
|---|---|---:|---:|
| CloakExchange | Cloak Exchange | 112 | 8 |
| CloakExchangeNew | Cloak Exchange | 112 | 21 |
| 1000Helmet | Beast Armor | 107 | 64 |
| 1000Pauldron | Beast Armor | 105 | 64 |
| 1300Helmet | Beast Armor | 107 | 32 |
| 1300Pauldron | Beast Armor | 105 | 32 |
| 1600Helmet | Beast Armor | 107 | 32 |
| 1600Pauldron | Beast Armor | 105 | 32 |
| 2000Helmet | Beast Armor | 107 | 32 |
| 2000Pauldron | Beast Armor | 105 | 32 |
| MattaExchange | Matta Exchange | 100 | 14 |
| WingExchange | Wing Exchange | 110 | 38 |
| WingExchangeNews | Wing Exchange | 110 | 17 |

### 2c. Source members not imported

`NeedEmptyWeight`, `NeedPremiumForExchange` and `OnlyEquipableItems` are stored by none of the 13 assets, so the native class defaults hold: 0, false and false (constructor of `ItemChangerModule`, `docs/phase-4/RE-queue.md` Q-UP-2). No group asks for free weight or premium. They are left out; an asset that stores one after a patch stops the import.

`DT_ItemCrossExchangeGroups` switches each group on (`IsActiveAsset`, true for all 13). The flag is not imported. The import **stops** if one is switched off, or if the list and the assets are not the same 13 (`listed_active`).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_cross_exchange_pkey` | `(item_cross_exchange_asset)` | 13 distinct |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | The item list is a child table | 418 items in 13 lists |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | ~~Does the player choose the new item or is it drawn?~~ **Closed** (Task 11c): the player chooses it, `Server_CrossExchange.ExchangeItemID` ([`re-item-services.md`](../../phase-4/re-item-services.md)) | nothing | — |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
