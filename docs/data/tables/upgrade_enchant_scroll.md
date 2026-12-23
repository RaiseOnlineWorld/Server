# `content.upgrade_enchant_scroll` — which stat scroll an armor piece takes at the anvil

Mapping: [`../mapping/upgrade_enchant_scroll.toml`](../mapping/upgrade_enchant_scroll.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | server_owned (values compiled into the client, written by a migration) |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0041 |
| Extractor | none |
| Rows | 54 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client code | body 0x14574B8C0, called by `getItemUpgradeRequiredItems` (0x14574DE80) (client build 2026-12-04, image base 0x140000000) | the scrolls the anvil offers per item class and kind | verified |
| Client code | `getItemUpgradeCostPrice` (0x14574CCB0): 250,000 for every scroll of the bonus list 0x145743BB0 | the fee | verified |

HDKO (K40): not used for the structure.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `item_class` | item row +0xDC | smallint | quality class of the item | — | EItemClassQuality | no | verified |
| `item_kind` | item row +0x34 | smallint | armor kind: 210 warrior, 220 rogue, 230 mage, 240 priest | — | — | no | verified |
| `scroll_item_id` | list element | integer | a scroll this item takes | — | — | no | verified |
| `gold_cost` | 0x14574CCB0 | integer | 250,000 in every row | — | — | no | verified |

### 2a. Guessed columns

None. The **chance** of an enchant is server-only and belongs to `upgrade_rate`.

### 2b. All rows (54 = 9 classes x 6 pairs)

Every class has the same six (kind, stat) pairs: 210 Strength; 220 Dexterity; 230 Health and Magic; 240 Strength and Health. The scroll of each class and stat:

| Item class | Strength | Dexterity | Health | Magic |
|---|---|---|---|---|
| 1 | 379222000 | 379224000 | 379223000 | 379226000 |
| 2 | 379206000 | 379209000 | 379208000 | 379211000 |
| 3 | 379022000 | 379031000 | 379030000 | 379033000 |
| 33 | 379041000 | 379043000 | 379042000 | 379045000 |
| 35 | 379041000 | 379043000 | 379042000 | 379045000 |
| 36 | 379041000 | 379043000 | 379042000 | 379045000 |
| 38 | 379041000 | 379043000 | 379042000 | 379045000 |
| 39 | 379041000 | 379043000 | 379042000 | 379045000 |
| 41 | 379041000 | 379043000 | 379042000 | 379045000 |

- Only armor can be enchanted. Weapons, jewelry and tools have no row.
- Class 5 (refined epic) is **not** in the function's list, while class 35 (refined unique) is.
- The four Intelligence scrolls (379032000, 379044000, 379210000, 379225000) exist as items and are sold, but the function offers them for no item, and the bonus list does not hold them.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `upgrade_enchant_scroll_pkey` | `(item_class, item_kind, scroll_item_id)` | one row per offer |
| Checked reference (no key) | none on the item number | → `content.item(item_id)`, 0 expected violations | ruling P70: `content.item` is imported, so it is empty when the migration seeds these rows; the import report counts the reference |
| Check | `upgrade_enchant_scroll_gold_cost_check` | `gold_cost >= 0` | |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Its own table, not rows of `upgrade_cost` | the key differs (kind instead of grade) |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | Does the official server refuse the Intelligence scrolls too? | nothing: we refuse what the window does not offer | one free preview on the official server |
| 2 | May an item that already carries a stat take another one? | nothing: refused until then (11b, guessed) | official preview |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
