# `content.upgrade_rate` — chance of success of an item upgrade

Mapping: [`../mapping/upgrade_rate.toml`](../mapping/upgrade_rate.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 as an empty operator table (K61); the start values and the two status columns 2026-12-20 (K188; `_approvals.md`), migration content 0045; the official values of the forum guides 2026-12-29 (K411), migration content 1000 |
| Extractor | none |
| Rows | 882: the 888 start values of content 0045 less six accessory degrades; 412 `observed` from the official guides and 470 `guessed` (section 7, 7f); an import never touches them |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `RATE_INFO_UPGRADE` | declared columns and types | verified |
| SDK struct | `RATE_INFO_UPGRADE`, enum `EItemClassQuality` | shape | verified |
| Client code | `getItemUpgradeRate`, `GetItemUpgradeItemType`, `getItemNameToGrade`, widget `AnvilUprageUI` (E-1) | key, scale, formula | verified |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `item_upgrade_settings` (416 rows: scroll, item type, grade, `success_rate` up to 10000) | none | Rise has its own structure | — |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `upgrade_rate_id` | `id` | integer | Row number | — | — | no | verified |
| `item_type` | `ItemType` | integer | Item group: 1 armor (kinds 210, 220, 230, 240), 2 weapon, 3 jewelry (kinds 91..94), 4 gathering tool (kinds 150..157) | — | — | no | verified |
| `item_class` | `ItemClass` | integer | Quality class of the item (ITEMEXT.ItemClass) | — | EItemClassQuality | no | verified |
| `item_grade` | `ItemGrade` | integer | Grade of the item in the window, before the upgrade: n of "(+n)" in its name | — | — | no | verified |
| `item_sub_grade` | `ItemSubGrade` | integer | m of "(+n.m)" for regenerated items (classes 5, 35, 38, 41), else 0 | — | — | no | verified |
| `required_item_id` | `ReqItem` | integer | Scroll used for the upgrade | — | — | no | verified |
| `rate_basis_points` | `Rate` | integer | Chance of success: 10000 = 100 % | basis_points | — | no | verified |
| `boosted_rate_basis_points` | `BoostedRate` | integer | ADDED to the chance when a booster item lies in the window; not the boosted total | basis_points | — | no | verified |
| `server_id` | `ServerID` | text | "0" = every server, one number = that server, "1,3" = listed servers (client parser, evidence E-3) | — | — | no | verified |
| `row_status` | — | text | status of the value: `guessed` in all start rows | — | — | no | verified |
| `row_basis` | — | text | source of the value | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

### 2c. Rule and formula (client, E-1)

1. A row matches when item type, class, grade, sub grade and scroll are all equal and the server matches. The first match is used; no match = 0 %, shown as "0.00%".
2. Result = `rate_basis_points`, plus `boosted_rate_basis_points` if a booster is present, limited to 0..10000.
3. The window shows as total: rate + booster + rate x external booster % + rate x the player's upgrade bonus %.

Every row is one independent chance (success or failure), so rows do not have to add up to anything.

### 2d. What the table must be able to address

Counted in the complete client item list: items whose name carries a grade.

| `item_type` | Classes with graded items | Grades |
|---|---|---|
| 1 armor | 1, 2, 3, 5, 33, 35 | 1..10 |
| 2 weapon | 1, 2, 3, 5, 33, 35, 42 | 1..10 |
| 3 jewelry | 2, 3, 34 | 1..5 |
| 4 gathering tool | 0, 1, 2, 3, 33, 36, 39 | 1..10 |

Items without a number in the name count as grade 0. 9,500 items of classes 5 and 35 have a sub grade 1..10. Scrolls: 33 items of kind 98 found by name (379016000 .. 379270000): upgrade, enchant (per stat), accessory, refinement, relic, arcstone and elite scrolls. Boosters known to the client: 810411200 Arcana Scroll, 810419000 Guaranteed item upgrade scroll; for refined items 379258000 Lucky Charm, 810420000 Guaranteed refinement upgrade scroll. Weapon kinds were counted by the `EItemClass` names.

**Workload.** The client item list has 272 combinations of item group, class, grade and sub grade (armor 83, weapon 93, jewelry 19, gathering tool 77); the top grade of each cannot be upgraded further. Each needs one row per scroll that may be used on it.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `upgrade_rate_pkey` | `(upgrade_rate_id)` | source key |
| Unique | `upgrade_rate_lookup_key` | `(item_type, item_class, item_grade, item_sub_grade, required_item_id, server_id)` | the client takes the FIRST matching row; a second one would never be used. Overlapping server lists ("1" and "1,2") are reported by the content loader |
| Checked reference (no key) | none on `required_item_id` | → `content.item(item_id)`, 0 expected violations | ruling P70: `content.item` is imported, so it is empty when content 0045 seeds the rows. The foreign key of the first design is dropped there; the import report counts the reference |
| Check | `upgrade_rate_row_status_check` | `row_status` verified, observed or guessed, and `row_basis` not empty | no value without a source (R-PROTO-10) |
| Check | `upgrade_rate_item_type_check` | `item_type BETWEEN 1 AND 4` | 0 means "not upgradeable" |
| Check | `upgrade_rate_item_grade_check` | `item_grade BETWEEN 0 AND 10` | grades in the item names go from +1 to +10; raise it when a client patch adds +11 |
| Check | `upgrade_rate_item_sub_grade_check` | `item_sub_grade BETWEEN 0 AND 10 AND (item_sub_grade = 0 OR item_class IN (5, 35, 38, 41))` | sub grades exist only for regenerated items |
| Check | `upgrade_rate_rate_basis_points_check` | `rate_basis_points BETWEEN 0 AND 10000` | scale verified |
| Check | `upgrade_rate_boosted_rate_basis_points_check` | `boosted_rate_basis_points BETWEEN 0 AND 10000` | scale verified |
| Check | `upgrade_rate_server_id_check` | `server_id ~ '^[0-9]+(,[0-9]+)*$'` | the format the client parses |
| Index | `upgrade_rate_required_item_id_idx` | `(required_item_id)` | lookup by scroll |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Kind `server_owned` | Approved as an empty operator table (K61); the operator fills it by hand (ruling P59: seeded or operator data is `server_owned`) | K61; P59 |
| 2 | Suffix `_basis_points` (N-15 unit, written out per K53) | Rise itself defines the scale: the function limits the sum to 10000 and the window divides by 100 and appends "%" (N-15 asks for a definition by Rise) | E-1 |
| 3 | The client cannot show our rates | It reads its own empty table, so players see 0.00% whatever the server uses | E-1; memory dumps |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | The rates | Phase 4 upgrade | observe the official server or operator values, with approval (K27) |
| 2 | All boosters add the same `boosted_rate_basis_points`, also the "guaranteed" ones. Does the server treat those separately? | Phase 4 upgrade | observation |
| 3 | ~~What happens on failure?~~ **Answered 2026-12-19 (Phase 4 Task 11a):** the item is destroyed. The client's own handler (0x14579C1D0) empties the item's slot on a failed result and takes one piece of every scroll; on a success it writes the new item number and that item's table duration | — | closed |

## 6. Verification

- **Start values:** 888 rows, all guessed, before and after an import; an import does not change them or rows added by hand (`group_14e.rs`, `group_upgrade.rs`).
- **Constraints:** one refused insert per check, and the unique rule.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.

## 7. Start values (Phase 4 Task 11a, K188)

**Every value of sections 7a to 7c was `guessed`; section 7f lists what the official guides replaced (content 1000).** The official chances are not in the client: `RATE_INFO_UPGRADE` is empty in both memory dumps, no DataTable or asset holds them, and the executor (`ItemUprageServer`, vtable slot +0x1028) is an empty stub in the client. `docs/phase-4/re-upgrade.md` Q11-2 and Q11-4 say the opposite ("already in the extracted client DB"); the extracted database has the table without rows.

The numbers come from HDKO (K40, inspiration only): its `item_upgrade_settings` uses the same scroll numbers. They only have to be good enough to play with until the official server has been observed (`docs/phase-4/upgrade-parity.md`).

### 7a. Anvil, refinement, restoration

Success in percent by the grade before the upgrade:

| Item class | +1 | +2 | +3 | +4 | +5 | +6 | +7 | +8 | +9 | Source |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 1 common | 100 | 100 | 100 | 100 | 100 | 75 | 5 | 2 | 1 | HDKO, scroll 379221000 |
| 2 rare | 100 | 100 | 95 | 95 | 80 | 60 | 35 | 10 | 1 | HDKO, scroll 379205000 |
| 3 epic | 100 | 79.2 | 52.8 | 39.6 | 39.6 | 30 | 5 | 2 | 1 | HDKO, scroll 379016000, for +1..+4; above that it has no row, so the lower of the +4 value and the class 33 value |
| 33 unique, 36, 39 | 100 | 100 | 70 | 70 | 60 | 30 | 5 | 2 | 1 | HDKO, scroll 379021000 |

| Operation | Success | Source |
|---|---:|---|
| Refinement Scroll 379256000 (+7..+10 to the refined ladder) | 100 | HDKO |
| Refined Item Upgrade Scroll 379257000, all 20 steps | 30 | HDKO |
| Restoration Scroll 379261000 | 100 | none; the fee alone is the cost |
| Enchant scrolls | 95 for Strength on the classes 1 and 2, else 100 | HDKO; the unique scrolls have no HDKO row |
| Accessory upgrade (379159000, 379165000, 379166000) | 46.2 | HDKO has one value for its one accessory scroll |
| Accessory degrade (379167000, 379168000, 379169000) | 100 | none |

A stronger scroll on a weaker item has the chance of the item's class: the fee function treats it the same way.

### 7b. `boosted_rate_basis_points` (added)

| Booster | Added | Source |
|---|---|---|
| Arcana Scroll 810411200 | +3, +4: 30; +5, +6, +7: 10; +8: 4; +9: 2 (percentage points) | HDKO, scroll 379021000 with its booster item |
| Lucky Charm 379258000 (refined items) | 30 | HDKO |
| Guaranteed scrolls 810419000 and 810420000 | the server sets the chance to 100 % itself | item text: "by 100% success rate" |

The client refuses the anvil boosters for the refined classes (`IsUpgradeBoosterUseable`).

### 7c. Rows

| Operation | Rows |
|---|---:|
| Anvil upgrade, 6 scrolls, item types 1, 2 and 4, +1..+9 | 513 |
| Refinement (armor and weapons) | 16 |
| Refined upgrade | 80 |
| Restoration | 12 |
| Accessory upgrade / degrade | 13 / 10 |
| Enchant | 244 |
| **Total** | **888** |

K188 approved 904 rows. 16 of them were the refinement of gathering tools; no gathering tool has a refined class, so they had no possible result and were removed (review I-1). Only combinations whose item exists are listed. Classes 36 and 39 exist as gathering tools only. The Elite Upgrade Scroll (379270000) gets no row until its fee and items are known.

### 7f. Official values (content 1000; WP-1.2, K411, 2026-12-29)

The forum guides (`docs/research/guide/forum-2026-12-29.md`, Part 1) settle these cells; the row carries the source in `row_basis`.

| Rule | Rows | Status | Source |
|---|---:|---|---|
| To +2 and +3 Certain (100 %) for every quality of weapons and armour (classes 1, 2, 3, 33; grade before 1 and 2), booster 0. Epic +2 to +3 was 79.2 % | 72 | observed | F 11848 / F 11847 chart, redone for patch 4.0.0 on 2022-12-28 |
| With the Arcana Scroll Certain to +2..+5 for every quality and to +6 for Common: `boosted_rate_basis_points` = 10000 − rate | 84 (grade 3, 4 and Common 5) | guessed (the rate), the total official | same chart |
| Refinement Scroll 379256000: 100 % (unchanged value, now with its source) | 16 | observed | F 20468 (2024-07 text, edited 2026-10-05) |
| Refined Item Upgrade Scroll 379257000: 25 % per step, 50 % with the Lucky Charm (+25 points) | 80 | observed | F 20468 / F 20484 (2024-07-19, edited 2026-10-05) |
| Every enchant scroll: 100 % (Strength on classes 1 and 2 was 95 %) | 244 | observed | F 11847 chart (2022-12-28): adding stat points to armour always works |
| Accessory degrade only for Epic (3) and Unique (34) at +4 and +5; the rows of Rare and of +2, +3 are deleted, so the server refuses those degrades (`NoUpgrade::Rate`) | −6 (4 stay) | the scope official, the 100 % guessed | F 21292 / F 21293 (2025-06-05) |

**The cells below Certain (K411 (4)).** The chart names a category per cell (Certain, Very High, High, Medium, Low, Very Low) and no number. The HDKO numbers stay where they fit the official order: a cell below Certain is never 100 %, and a lower category is never above a higher one of the same step. Three cells broke it and were moved: Common +4 (Very High) and +5 (High) take the HDKO value of Rare at the same step, 95 %; Common +6 (Medium) Rare's 80 %; Unique +6 (Low, 60 %) is held at the Epic +6 Medium value, 39.6 %. With the Arcana Scroll the HDKO additions give Rare +6 90 % (High), Epic and Unique +6 49.6 % (Medium), every +7 Medium, +8 Low for Common and Rare and Very Low for Epic and Unique, as the chart orders them. All of these stay `guessed`.

| Item class | +1 | +2 | +3 | +4 | +5 | +6 | +7 | +8 | +9 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 common | 100 | 100 | 95 | 95 | 80 | 75 | 5 | 2 | 1 |
| 2 rare | 100 | 100 | 95 | 95 | 80 | 60 | 35 | 10 | 1 |
| 3 epic | 100 | 100 | 52.8 | 39.6 | 39.6 | 30 | 5 | 2 | 1 |
| 33 unique | 100 | 100 | 70 | 70 | 39.6 | 30 | 5 | 2 | 1 |

(Success in percent by the grade before the upgrade, weapons and armour, content 0045 + 1000.) Gathering tools (item_type 4) are not in the chart and keep the values of section 7a.

Still `guessed`: every non-certain cell, the accessory upgrade (46.2 %) and degrade (100 %), the restoration chance (100 %; the forum names no chance), the tool rows.

### 7d. What a success gives

**No table is needed for an operation that changes the item number.** The client has no result table and no result column; the server sends the new number (RE peer, `docs/phase-4/RE-queue.md` Q-UP-6). What an item is stands in its name: `Sunshard (+7)`, `Sunshard (+7.1)`.

**The rule.** The result is the item with the same name before the grade and the same kind, at the new grade and sub grade, in the class of the operation. If several fit, take the one whose five stat bonuses are above 0 in the same places; if several still fit, the one that `effect1` links with the item.

The peer's rule (name, grade, class, kind) is the first half of it. Alone it leaves 636 of 1,920 refinements open, because the plain item and its stat variants (Strength, Health, Magic, ...) share name, grade, class and kind. Their number ranges differ, but by no common offset.

Measured on all items a row can take (`group_upgrade/results.rs`, heavy, on the real import):

| Operation | New grade, class | Items | Settled by name | by stats | by `effect1` | No result |
|---|---|---:|---:|---:|---:|---:|
| Refinement | +x.1 (+10 stays +10); 3 to 5, 33 to 35 | 1,920 | 1,248 | 620 | 16 | 36 |
| Restoration | +x; 5 to 3, 35 to 33 | 1,425 | 936 | 465 | 12 | 12 |

| Operation | Items | Shortcut that always agrees |
|---|---:|---|
| Anvil upgrade +1..+9 | 8,973 | `item_id + 1` |
| Accessory upgrade | 482 from +1 to +4, and 130 from grade 0 (no number in the name) | `item_id + 1` |
| Accessory degrade | 482 | `item_id - 1` |
| Refined upgrade, +7.1 to +10 | 9,500 | `item_id + 1` |

- **No item stays ambiguous.** The 1,884 refinements have 1,884 different results, and restoring each result that can be restored (1,413) gives the first item back.
- **The 48 items without a result** are test and leftover items: `E Axe`, `E Bow`, `E Dagger`, `E Long Spear`, `E Mace`, `E Shiled`, `E Spear`, `E Staff`, `E Sword` (refinement), `Test Dagger`, `Test Pole Arm`, `Test Shield`, `Enhanced Ruby Axe` (restoration). The server refuses the operation for an item without a result.
- **What tells the several apart:** the stat bonus in 620 and 465 cases. The 16 and 12 last ones are two Rogue Imperial Greaves families (Enhanced and Crafted), which exist twice with the same stats.
- `effect1` alone would be wrong: for 15 Mage Radiant pieces with Magic it names the Health variant. That is why the stats come first.
- For the shortcuts the rule by name is not used: the number is exact for all items, also where the name rule leaves several (a few staffs and rods exist three times under one name).
- **Never use `item_id + 1` for a refinement, a restoration or an enchant:** it is another grade of the same item.
- +7.4 goes on to +8.1, +8.6 to +9.1 and +9.10 to +10 on the official server (ladder image of F 20468, 2026-10-05; F 20484).

Task 11b builds the lookup when the content is loaded (`ro_content::upgrade`); `ro-content::phase3_items_real` pins its counts on the real import, the 130 accessories of grade 0 included, which `group_upgrade` does not count.

**Status.** That the name decides is verified for the client's reading of grade and sub grade. That the official server breaks ties by the stats is `guessed`; that the rule always gives one item, and the same way back, speaks for it.

### 7e. Enchant: open

Two readings exist, and they exclude each other:

| | A. The item number changes | B. A rune slot of the item is written |
|---|---|---|
| Source | the imported items and the client's scroll list (this task) | RE peer, Q-UP-6 |
| For it | For 22 of the 24 pairs of class and armor kind, the stats that exist as own items are **exactly** the stats the client offers a scroll for (`upgrade_enchant_scroll`). Those items have the same name and grade and their text says so: 201004011 "Warrior Leather Armbands with Strength Bonus" beside 201004001. In the classes 1 to 3 each of the 1,800 pairs of plain item and stat has exactly one such item | `EUpgradeType::RuinUpgrade` exists, `ItemRuinSlot` has a type and a value, and the replies carry `RuinSlot` beside `NewItemId` |
| Against it | priest armor of the classes 33 and 35: the client offers Strength, no such item exists | no read shows a scroll of kind 98 leading to a slot; slot, value and flag are unknown. `RuinUpgrade` may be the rune window alone |

Evidence for B names neither the slot nor the value, so it cannot be built. A is the likelier one, and stays `guessed`.

**What settles it:** one preview on the official server. Lay `Common Enchant Scroll (Strength)` (379222000, 10,000 gold) on `Warrior Leather Bracers (+1)` (201004001, 480 gold) and press Preview; nothing is consumed. `ClinetUprageItemPreview` then carries `NewItemId` and `RuinSlot`: 201004011 means A, 201004001 with a filled slot means B and shows its slot, type and value.

**Built in Task 11b with reading A (Q-UP-8), `guessed` until then.** A scroll is refused for an item that already carries a stat.
