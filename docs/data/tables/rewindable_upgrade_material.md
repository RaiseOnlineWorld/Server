# `content.rewindable_upgrade_material` — scrolls, chances and fees of a rewindable recipe

Mapping: [`../mapping/rewindable_upgrade_material.toml`](../mapping/rewindable_upgrade_material.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0042 |
| Extractor | `pak_data_asset` (class = RewindableItemUpgradeExchangeAsset, array = ItemDataArray.MaterialData, parent = ItemNum); contract: [profession-sources.md](../profession-sources.md) §3 |
| Rows | 147 -> 147 (3 scrolls x 41 Nyra, 1 x 24 Relic) |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | array `MaterialData` of every recipe of the assets of [`rewindable_upgrade`](rewindable_upgrade.md) | rows | verified |
| SDK struct | `RewindableUpgradeMaterialData` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | member names, types, offsets | verified |
| Client code | the executor 0x1457BA9D0: 10000 = 100 % | scale | verified |

**Snapshot.** The assets are in the snapshot of build 2026-12-04 since the export of 2026-12-20 (16 more packages; the 1,937 earlier ones are byte-identical).

HDKO (K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `rewindable_upgrade_asset`, `item_id` | parent | text, integer | the recipe | — | — | no | verified |
| `scroll_item_id` | `ScrollItemNum` | integer | the scroll that selects this chance | — | — | no | verified |
| `success_rate_basis_points` | `SuccessRate` | integer | chance of success | basis_points | — | no | verified |
| `booster_rate_basis_points` | `BoosterRate` | integer | **added** with the booster item | basis_points | — | no | verified |
| `gold_cost` | `TaxPrice` | integer | gold per attempt before discounts | — | — | no | verified |

### 2a. Guessed columns

None. The chances are the client's own data; whether the official server runs the same numbers is checked only if the user ever upgrades a Nyra on record.

### 2b. All values

**Nyra**, the same for the levels 1..40:

| Scroll | Success | With Lucky Charm | Gold |
|---|---:|---:|---:|
| 379262000 Fairy Upgrade Enhancer (15%) | 15 % | 30 % | 15,000 |
| 379263000 Fairy Upgrade Enhancer (25%) | 25 % | 50 % | 25,000 |
| 379264000 Fairy Upgrade Enhancer (35%) | 35 % | 70 % | 35,000 |

Level 0 to 1: 100 % with any of the three, 100,000,000 gold. The item texts of the scrolls state the same chances.

**Relic** (scroll 379260000, no gold; the recipes are marked inactive in the data and accepted by the server, K188):

| From | To | On failure | Success | With Lucky Charm |
|---:|---:|---:|---:|---:|
| +1 | +2 | +1 | 99 % | 100 % |
| +2 | +3 | +1 | 99 % | 100 % |
| +3 | +4 | +1 | 99 % | 100 % |
| +4 | +5 | +1 | 60 % | 80 % |
| +5 | +6 | +5 | 60 % | 80 % |
| +6 | +7 | +5 | 50 % | 80 % |
| +7 | +8 | +5 | 40 % | 70 % |
| +8 | +9 | +5 | 40 % | 70 % |
| +9 | +10 | +5 | 40 % | 70 % |
| +10 | +11 | +10 | 40 % | 70 % |
| +11 | +12 | +10 | 40 % | 70 % |
| +12 | +13 | +10 | 30 % | 60 % |
| +13 | +14 | +10 | 30 % | 60 % |
| +14 | +15 | +10 | 30 % | 60 % |
| +15 | +16 | +15 | 30 % | 60 % |
| +16 | +17 | +15 | 30 % | 60 % |
| +17 | +18 | +15 | 30 % | 60 % |
| +18 | +19 | +15 | 30 % | 60 % |
| +19 | +20 | +15 | 30 % | 60 % |
| +20 | +21 | +15 | 30 % | 60 % |
| +21 | +22 | +15 | 30 % | 60 % |
| +22 | +23 | +15 | 30 % | 60 % |
| +23 | +24 | +15 | 30 % | 60 % |
| +24 | +25 | +15 | 30 % | 60 % |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `rewindable_upgrade_material_pkey` | `(rewindable_upgrade_asset, item_id, scroll_item_id)` | 147 distinct |
| Foreign key | `rewindable_upgrade_material_recipe_fkey` | `(rewindable_upgrade_asset, item_id)` → `content.rewindable_upgrade` | a chance without a recipe is refused |
| Foreign key | `rewindable_upgrade_material_scroll_item_id_fkey` | → `content.item(item_id)` `ON DELETE RESTRICT` | 0 violations |
| Check | one per rate column | `BETWEEN 0 AND 10000` | scale verified |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | `TaxPrice` → `gold_cost` | the executor takes it from the player's gold |

## 5. Open questions

None.

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
