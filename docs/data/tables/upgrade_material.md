# `content.upgrade_material` — shards an anvil upgrade from +6 to +9 needs

Mapping: [`../mapping/upgrade_material.toml`](../mapping/upgrade_material.toml). Overview and the order of the decisions: [`docs/phase-4/upgrade-tables.md`](../../phase-4/upgrade-tables.md).

| Field | Value |
|---|---|
| Kind | server_owned (values compiled into the client, written by a migration) |
| Task group | Phase 4, Task 11a |
| Table status | verified |
| Approval | approved 2026-12-20 (K188; `_approvals.md`); migration content 0041 |
| Extractor | none |
| Rows | 40 |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client code | count: 0x14574C0A0; shard: 0x14574C790; both called by `getItemUpgradeRequiredItems` (0x14574DE80) (client build 2026-12-04, image base 0x140000000) | shard and count by class, item group and grade | verified |
| Client code | `getItemUpgradeGradeUpdateMaterials` (0x145589C60, helpers 0x145589B60 and 0x145589B90) | the same counts and shards, read independently | verified |

**Method.** Read from the decompilation, then executed in an emulator for every item kind 0..255, the classes 0..59 and the grades 0..11. For armor and weapons the result equals the rows below and nothing else.

HDKO (K40): not used.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `item_type` | item group as `upgrade_rate.item_type` | smallint | 1 armor, 2 weapon | — | — | no | verified |
| `item_class` | item row +0xDC | smallint | quality class of the item | — | EItemClassQuality | no | verified |
| `item_grade` | parsed from the name | smallint | grade before the upgrade, 6..9 | — | — | no | verified |
| `material_item_id` | return value | integer | the shard | — | — | no | verified |
| `material_count` | return value | smallint | pieces per attempt | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. All rows (40 = 2 types x 5 classes x 4 grades)

The count depends on the grade only: **+6: 2, +7: 4, +8: 8, +9: 16**.

| Item class | Armor shard | Weapon shard |
|---|---|---|
| 2 | 370014000 Rare Armor Shard | 370017000 Rare Weapon Shard |
| 3 | 370015000 Epic Armor Shard | 370018000 Epic Weapon Shard |
| 33 | 370016000 Unique Armor Shard | 370019000 Unique Weapon Shard |
| 36 | 370016000 Unique Armor Shard | 370019000 Unique Weapon Shard |
| 39 | 370016000 Unique Armor Shard | 370019000 Unique Weapon Shard |

- **No shard:** class 1 (common), every grade below +6, the refined classes (5, 35, 38, 41) and gathering tools (the function finds a count but no shard for them).
- The classes 36 and 39 have no armor or weapon in this build; the rows keep the function complete.
- The client's own bookkeeping after an attempt (0x14579C1D0) takes one piece of each scroll but leaves shards alone: the new shard count must come from the server.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `upgrade_material_pkey` | `(item_type, item_class, item_grade)` | one shard per upgrade |
| Checked reference (no key) | none on the item number | → `content.item(item_id)`, 0 expected violations | ruling P70: `content.item` is imported, so it is empty when the migration seeds these rows; the import report counts the reference |
| Check | `upgrade_material_material_count_check` | `material_count > 0` | no material is a missing row |

## 4. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | Jewelry shards are in `jewelry_upgrade` | another window, another function, other counts |

## 5. Open questions

| # | Question | Blocks | How to resolve |
|---|---|---|---|
| 1 | Are shards consumed when the upgrade fails? | nothing: built that way (11b) | official attempt at +6 of a rare item; until then: yes, guessed (the scrolls are, verified) |

## 6. Verification

`tools/ro-import/tests/group_upgrade.rs` (heavy, real snapshot): row count and parity, the sample rows, the documented values, the references, every column against its mapping, one refused insert per rule, and a second import that changes nothing.
