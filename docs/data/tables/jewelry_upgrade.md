# `content.jewelry_upgrade` — cost of raising or lowering the grade of an accessory

Mapping: [`../mapping/jewelry_upgrade.toml`](../mapping/jewelry_upgrade.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | server_owned (values compiled into the client, written by a migration) |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0041 |
| Extractor | none |
| Rows | 41 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client code | `getJewelryUpgradeCost` (thunk 0x145581840, body 0x14574E420) (client build 2026-12-04, image base 0x140000000) | gold by class, grade and direction | verified |
| Client code | `getJewelryUpgradeMaterialCount` (thunk 0x145581A90, body 0x14574E700) | scroll, shard and shard count | verified |

**Method.** Both bodies were read from their decompilation, then their machine code was executed in an emulator for the classes 0..101, the grades 0..7 and both directions. Every result with a fee is a row below, and the 41 rows are equal.

HDKO (K40): not used for the costs.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `item_class` | item row +0xDC | smallint | 2 rare, 3 epic, 34 unique, 37 legendary, 40 mythic | — | EItemClassQuality | no | verified |
| `item_grade` | parsed from the name | smallint | grade before the change; 0 = no number in the name | — | — | no | verified |
| `is_degrade` | parameter 3 (bool) | boolean | false: one grade up with an upgrade scroll; true: one grade down with a degrade scroll | — | — | no | verified |
| `scroll_item_id` | out parameter | integer | the scroll | — | — | no | verified |
| `gold_cost` | out parameter | integer | gold per attempt | — | — | no | verified |
| `material_item_id` | out parameter | integer | accessory shard | — | — | no | verified |
| `material_count` | out parameter | smallint | pieces; 0 = none | — | — | no | verified |

### 2a. Guessed columns

None. The **chance** is server-only: `upgrade_rate` with `item_type` 3.

### 2b. All rows (41)

| `item_class` | `item_grade` | `is_degrade` | `scroll_item_id` | `gold_cost` | `material_item_id` | `material_count` |
|---:|---:|---|---:|---:|---:|---:|
| 2 | 0 | false | 379159000 | 2,000,000 | 370020000 | 1 |
| 2 | 1 | false | 379159000 | 8,000,000 | 370020000 | 2 |
| 2 | 2 | false | 379159000 | 32,000,000 | 370020000 | 4 |
| 2 | 2 | true | 379167000 | 100,000 | 370020000 | 0 |
| 2 | 3 | true | 379167000 | 200,000 | 370020000 | 0 |
| 3 | 0 | false | 379165000 | 10,000,000 | 370021000 | 1 |
| 3 | 1 | false | 379165000 | 40,000,000 | 370021000 | 2 |
| 3 | 2 | false | 379165000 | 100,000,000 | 370021000 | 4 |
| 3 | 2 | true | 379168000 | 100,000 | 370021000 | 0 |
| 3 | 3 | false | 379165000 | 200,000,000 | 370021000 | 8 |
| 3 | 3 | true | 379168000 | 200,000 | 370021000 | 0 |
| 3 | 4 | false | 379165000 | 200,000,000 | 370021000 | 8 |
| 3 | 4 | true | 379168000 | 200,000 | 370021000 | 2 |
| 3 | 5 | true | 379168000 | 400,000 | 370021000 | 4 |
| 34 | 0 | false | 379166000 | 40,000,000 | 370022000 | 1 |
| 34 | 1 | false | 379166000 | 160,000,000 | 370022000 | 2 |
| 34 | 2 | false | 379166000 | 300,000,000 | 370022000 | 4 |
| 34 | 2 | true | 379169000 | 100,000 | 370022000 | 0 |
| 34 | 3 | false | 379166000 | 500,000,000 | 370022000 | 8 |
| 34 | 3 | true | 379169000 | 200,000 | 370022000 | 0 |
| 34 | 4 | false | 379166000 | 500,000,000 | 370022000 | 8 |
| 34 | 4 | true | 379169000 | 200,000 | 370022000 | 2 |
| 34 | 5 | true | 379169000 | 400,000 | 370022000 | 4 |
| 37 | 0 | false | 379166000 | 40,000,000 | 370022000 | 1 |
| 37 | 1 | false | 379166000 | 160,000,000 | 370022000 | 2 |
| 37 | 2 | false | 379166000 | 300,000,000 | 370022000 | 4 |
| 37 | 2 | true | 379169000 | 100,000 | 370022000 | 0 |
| 37 | 3 | false | 379166000 | 500,000,000 | 370022000 | 8 |
| 37 | 3 | true | 379169000 | 200,000 | 370022000 | 0 |
| 37 | 4 | false | 379166000 | 500,000,000 | 370022000 | 8 |
| 37 | 4 | true | 379169000 | 200,000 | 370022000 | 2 |
| 37 | 5 | true | 379169000 | 400,000 | 370022000 | 4 |
| 40 | 0 | false | 379166000 | 40,000,000 | 370022000 | 1 |
| 40 | 1 | false | 379166000 | 160,000,000 | 370022000 | 2 |
| 40 | 2 | false | 379166000 | 300,000,000 | 370022000 | 4 |
| 40 | 2 | true | 379169000 | 100,000 | 370022000 | 0 |
| 40 | 3 | false | 379166000 | 500,000,000 | 370022000 | 8 |
| 40 | 3 | true | 379169000 | 200,000 | 370022000 | 0 |
| 40 | 4 | false | 379166000 | 500,000,000 | 370022000 | 8 |
| 40 | 4 | true | 379169000 | 200,000 | 370022000 | 2 |
| 40 | 5 | true | 379169000 | 400,000 | 370022000 | 4 |

- It applies to item kinds 91..94 only.
- A degrade from +1 gives fee 0 and 0 shards in the code. Those rows are left out: 0 may also mean "not possible" (open question 2).
- The classes 37 and 40 have no accessory in this build.
- **Arcstones** (508150113..508150118) are priced by the same function: `(level % 100 + 1) x 100,000` gold. That is the Arcstone Upgrade Scroll: two Arcstones of the same kind and level and the scroll make the next level, 50 %, 100 % with a Lucky Charm (official guide F 30863, 2026-06-18; `ro_content::rune::arcstone`, `ro_game::upgrade::arcstone`, Phase 11 WP-5.4).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `jewelry_upgrade_pkey` | `(item_class, item_grade, is_degrade)` | the parameters of the functions |
| Checked reference (no key) | none on the scroll and the shard | → `content.item(item_id)`, 0 expected violations | ruling P70: `content.item` is imported, so it is empty when the migration seeds these rows; the import report counts the reference |
| Check | `jewelry_upgrade_item_grade_check` | `item_grade BETWEEN 0 AND 5` | accessories end at +5 |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Up and down in one table | one window, one request (`Server_JewelryUpgradeRequest`), one pair of functions |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | Is an accessory lost when the upgrade fails? The window warns "You may lose your item while upgrading" | nothing: built that way (11b) | official capture; guessed until then: lost, as at the anvil |
| 2 | Can +1 be degraded to +0? | one rare case | official preview |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
