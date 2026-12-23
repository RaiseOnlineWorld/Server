# `content.upgrade_cost` — gold fee of one anvil attempt

Mapping: [`../mapping/upgrade_cost.toml`](../mapping/upgrade_cost.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | server_owned (values compiled into the client, written by a migration) |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0041 |
| Extractor | none |
| Rows | 303 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client code | `getItemUpgradeCostPrice` (exec thunk 0x145580F20, body 0x14574CCB0; client build 2026-12-04, image base 0x140000000) | the fee by grade, sub grade, item class and scroll | verified |

**Method.** The body is a pure function of four numbers. Its machine code was executed in an emulator for every scroll of kind 98, the item classes 0..101, the grades 0..12 and the sub grades 0..10; the table below is that output, not a reading of the decompilation. A combination that is not listed gives 0, which the client treats as "this scroll does not fit".

**Not a table of the client database.** `docs/phase-4/re-upgrade.md` Q11-2 expected these values in the client's SQLite. The schema of that database (88 tables) has no upgrade cost table; the fees are constants in the function.

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `scroll_item_id` | parameter 4 | integer | the scroll laid in the anvil | — | — | no | verified |
| `item_class` | parameter 3 | smallint | quality class of the item | — | EItemClassQuality | no | verified |
| `item_grade` | parameter 1 | smallint | grade of the item before the upgrade | — | — | no | verified |
| `required_item_sub_grade` | parameter 2 | smallint | the only sub grade the fee holds for; NULL = any (1 in the 16 Restoration Scroll rows, NULL in the others) | — | — | yes | verified |
| `gold_cost` | return value | integer | gold taken per attempt, before the premium and clan discount (`premium_type.upgrade_cost_discount_percent`) | — | — | no | verified |

### 2a. Guessed columns

None. That the official **server** charges the same fee is checked by P-UPG-COST (`docs/phase-4/upgrade-parity.md`).

### 2b. All rows (303)

| Item class | Scrolls | +1 | +2 | +3 | +4 | +5 | +6 | +7 | +8 | +9 | +10 | Rows |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 379016000, 379021000, 379023000, 379024000, 379205000, 379221000 | 800 | 1,200 | 1,600 | 2,400 | 4,800 | 8,000 | 12,000 | 16,000 | 20,000 | — | 54 |
| 2 | 379016000, 379021000, 379023000, 379024000, 379205000 | 4,000 | 6,000 | 8,000 | 12,000 | 24,000 | 40,000 | 60,000 | 80,000 | 100,000 | — | 45 |
| 3 | 379016000, 379021000, 379023000, 379024000 | 8,000 | 12,000 | 16,000 | 24,000 | 48,000 | 80,000 | 120,000 | 160,000 | 200,000 | — | 36 |
| 3 | 379256000 | — | — | — | — | — | — | 120,000 | 160,000 | 200,000 | 240,000 | 4 |
| 5 | 379257000, 379261000 | — | — | — | — | — | — | 250,000 | 250,000 | 250,000 | 250,000 | 8 |
| 33 | 379021000, 379023000, 379024000 | 10,000 | 15,000 | 20,000 | 30,000 | 60,000 | 100,000 | 150,000 | 200,000 | 250,000 | — | 27 |
| 33 | 379256000 | — | — | — | — | — | — | 150,000 | 200,000 | 250,000 | 300,000 | 4 |
| 34 | 379021000, 379023000, 379024000 | 10,000 | 15,000 | 20,000 | 30,000 | 60,000 | 100,000 | 150,000 | 200,000 | 250,000 | — | 27 |
| 34 | 379256000 | — | — | — | — | — | — | 150,000 | 200,000 | 250,000 | 300,000 | 4 |
| 35 | 379257000 | — | — | — | — | — | — | 500,000 | 500,000 | 500,000 | 500,000 | 4 |
| 35 | 379261000 | — | — | — | — | — | — | 250,000 | 250,000 | 250,000 | 250,000 | 4 |
| 36 | 379023000, 379024000 | 10,000 | 15,000 | 20,000 | 30,000 | 60,000 | 100,000 | 150,000 | 200,000 | 250,000 | — | 18 |
| 36 | 379256000 | — | — | — | — | — | — | 150,000 | 200,000 | 250,000 | 300,000 | 4 |
| 37 | 379023000, 379024000 | 10,000 | 15,000 | 20,000 | 30,000 | 60,000 | 100,000 | 150,000 | 200,000 | 250,000 | — | 18 |
| 37 | 379256000 | — | — | — | — | — | — | 150,000 | 200,000 | 250,000 | 300,000 | 4 |
| 38 | 379257000 | — | — | — | — | — | — | 500,000 | 500,000 | 500,000 | 500,000 | 4 |
| 38 | 379261000 | — | — | — | — | — | — | 250,000 | 250,000 | 250,000 | 250,000 | 4 |
| 39 | 379024000 | 10,000 | 15,000 | 20,000 | 30,000 | 60,000 | 100,000 | 150,000 | 200,000 | 250,000 | — | 9 |
| 39 | 379256000 | — | — | — | — | — | — | 150,000 | 200,000 | 250,000 | 300,000 | 4 |
| 40 | 379024000 | 10,000 | 15,000 | 20,000 | 30,000 | 60,000 | 100,000 | 150,000 | 200,000 | 250,000 | — | 9 |
| 40 | 379256000 | — | — | — | — | — | — | 150,000 | 200,000 | 250,000 | 300,000 | 4 |
| 41 | 379257000 | — | — | — | — | — | — | 500,000 | 500,000 | 500,000 | 500,000 | 4 |
| 41 | 379261000 | — | — | — | — | — | — | 250,000 | 250,000 | 250,000 | 250,000 | 4 |

Scrolls: 379016000 Epic Upgrade Scroll; 379021000 Unique Upgrade Scroll; 379023000 Legendary upgrade scroll; 379024000 Mythic upgrade scroll; 379205000 Rare Upgrade Scroll; 379221000 Common Upgrade Scroll; 379256000 Refinement Scroll; 379257000 Refined Item Upgrade Scroll; 379261000 Restoration Scroll.

- The sub grade does not change a fee, with one exception: the Restoration Scroll (379261000) has a fee only at sub grade 1 (+7.1, +8.1, +9.1).
- The Refined Item Upgrade Scroll (379257000) has the same fee at every grade; the rows cover the refined ladder +7.1..+10.
- The table also answers **which scroll fits which class**: a scroll fits its own class and the classes below it.
- **Elite Upgrade Scroll (379270000):** no fee for any item, although `IsGradeUpgradeScroll` (0x1457449E0) lists it. Open question 1.
- Enchant scrolls cost a flat 250,000 and are in `upgrade_enchant_scroll`.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `upgrade_cost_pkey` | `(scroll_item_id, item_class, item_grade)` | the parameters of the function |
| Checked reference (no key) | none on the item number | → `content.item(item_id)`, 0 expected violations | ruling P70: `content.item` is imported, so it is empty when the migration seeds these rows; the import report counts the reference |
| Check | `upgrade_cost_item_grade_check` | `item_grade BETWEEN 0 AND 10` | as `upgrade_rate` |
| Check | `upgrade_cost_gold_cost_check` | `gold_cost > 0` | 0 means "does not fit", which is a missing row |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | A table, not Rust constants | R-PROTO-5; an operator can change a fee without a build |
| 2 | One row per scroll and class instead of a formula | it is exactly the client's function, so the fee our server takes equals the fee the window shows |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | What does the Elite Upgrade Scroll cost, and which items does it take? | that scroll only | lay it in the official anvil (parity protocol, optional step) |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
