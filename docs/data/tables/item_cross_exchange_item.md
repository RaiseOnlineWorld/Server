# `content.item_cross_exchange_item` — items of a cross exchange group

Mapping: [`../mapping/item_cross_exchange_item.toml`](../mapping/item_cross_exchange_item.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0043 |
| Extractor | `pak_data_asset` (class = ItemChangerModule, array = ExchangeableItemArray) |
| Rows | 418 -> 418 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | array `ExchangeableItemArray` of the 13 assets of [`item_cross_exchange`](item_cross_exchange.md) | rows | verified |
| SDK struct | `ItemChangerModule` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | member names, types, offsets | verified |

**Snapshot.** The assets are in the snapshot of build 2026-12-04 since the export of 2026-12-20 (16 more packages; the 1,937 earlier ones are byte-identical).

HDKO (K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Values |
|---|---|---|---|---|---|---|---|---|
| `item_cross_exchange_asset` | object path | text | the group | — | — | no | verified | 13 |
| `position` | array position | smallint | 0-based position | — | — | no | verified | 0..63 |
| `item_id` | array element | integer | an item of the group | — | — | no | verified | 417 distinct, all exist in `content.item` |

### 2a. Guessed columns

None.

Sample: `CloakExchange`, positions 0..2 = 810438000, 810437000, 810431000. `WingExchangeNews` lists 810640040 twice, which is why the position is part of the key.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_cross_exchange_item_pkey` | `(item_cross_exchange_asset, position)` | one item repeats |
| Foreign key | `item_cross_exchange_item_item_cross_exchange_asset_fkey` | → `content.item_cross_exchange` | |
| Foreign key | `item_cross_exchange_item_item_id_fkey` | → `content.item(item_id)` `ON DELETE RESTRICT` | 0 violations |

## 4. Decisions

None beyond the key.

## 5. Open questions

None.

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
