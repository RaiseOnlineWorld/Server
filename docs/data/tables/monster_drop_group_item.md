# `content.monster_drop_group_item` — members of the groups in `monster_drop_group`, with their weights and conditions (operator table)

Mapping: [`../mapping/monster_drop_group_item.toml`](../mapping/monster_drop_group_item.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md). Port specification: `docs/phase-3/formulas-progression-loot.md` (`fpl`) §5.3 (`group_pick`), §5.4.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14e |
| Table status | guessed (see 2a) |
| Approval | approved 2026-12-07 as an empty operator table (K61; `_approvals.md`); amendment approved 2026-12-12 (K143, K144: ten condition columns, two changed checks), folded into sections 1–6 by Task 13b (migration content 0022); `verified_on` approved 2026-12-23 (K239 (1), K266 (1); migration content 0174) |
| Extractor | none |
| Rows | 0 after an import; `ro-import copy-drops` writes the members of the Rise pools (2,949 for build 2026-12-04) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Pool table | `content.monster_drop_pool_item` (`RATE_INFO_MONSTER_POOL`) | members, amount, duration, expiry; no condition column (only `id`, `PoolID`, `ItemID`, `Amount`, `Duration`, `ExpirationTime`, `ServerID`) | verified |
| Client code | drop generator body 0x1457921B0, `group_pick` (`fpl` §5.3) | the member fields the client reads (80-byte native element of the group table at 0x14BEE5630), their widths, "0 = no condition", the skip rules, the 10,000-cell lottery and the bounds | verified |
| Client code | rune slots 0x14579D730 (`fpl` §5.4) | the rune layout codes | verified |
| SDK struct | `EXCHANGE_ITEM_GROUP` (64 B, reflected) | names by likeness: `ZoneID`, `Nation`, `LevelMin`, `LevelMax` sit at the same offsets 0x18–0x1E as in the native member; `ItemId`, `ItemDuration`, `ItemCount`, `RuinType`, `ItemFlag`, `ItemExpiration`, `Droprate` follow shifted by 4 and `Status` by 8. A likeness, not a proof (`fpl` O8 is open) | guessed (names only) |

No client data carries any condition: no SQLite table, RAM dump or pak DataTable of build 2026-12-04 holds a monster drop group beyond the pool table above. So every condition column is **server-owned**, its default means **"no condition"** (the client's own encoding: each condition is tested only when its value is non-zero) and its values are **guessed**; only its meaning is verified from the body.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

"+0x…" is the offset in the native member that the body reads.

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `drop_group_id` | — | integer | Group the member belongs to | — | — | no | guessed |
| `member_number` | — | smallint | Position within the group, from 1; the lottery fills its cells in `member_number` order; keeps repeated members apart; gaps are allowed | — | — | no | guessed |
| `item_id` | `ItemID` (+0x24) | integer | Full item number | — | — | no | verified |
| `amount` | `Amount` (+0x2C) | integer | Number of pieces given; the body skips a member outside 1..9999 | — | — | no | verified |
| `duration` | `Duration` (+0x28) | integer | Written to the Duration member of the created item (durability or charges, defined by the item); for equipment the client shows the item default instead. The body overrides it for item 800,654,000 | unresolved | — | no | verified |
| `expiration_time` | `ExpirationTime` (+0x38) | integer | 0 = never expires; below 10,000,000 = MINUTES after the item is received; from 10,000,000 on = Unix time in seconds (client tooltip, evidence E-8); it has no unit because the value is either minutes or a Unix time. The body overrides it for item 800,654,000 | — | — | no | verified |
| `weight` | +0x3C (`Droprate` by likeness) | integer | Number of cells the member fills in the group's 10,000-cell lottery, in `member_number` order: a sum below 10,000 leaves a chance of nothing; members after the 251st, or after the 10,000th cell, never drop | — | — | no | guessed (values: the operator's, Task 36; meaning verified, `fpl` §5.3) |
| `zone_id` | +0x18 (i32; `ZoneID` by likeness) | integer | Zone condition: 0 = any zone; otherwise the member takes part only when the looter's zone number (`m_bZone.m_nZoneNumber`) equals it | — | — | no | guessed |
| `nation` | +0x1C (u8; `Nation` by likeness) | integer | Nation condition: 0 (`ALL`) = any nation; otherwise the looter's `m_bNation` must equal it | — | Nation | no | guessed |
| `level_minimum` | +0x1D (u8; `LevelMin` by likeness) | smallint | Lowest looter level: 0 = no lower bound; otherwise a looter below it is skipped | — | — | no | guessed |
| `level_maximum` | +0x1E (u8; `LevelMax` by likeness) | smallint | Highest looter level: 0 = no upper bound; otherwise a looter above it is skipped. Unlike `exchange_reward`, 0 (not 255) is the neutral upper bound | — | — | no | guessed |
| `minimum_party_size` | +0x1F and +0x20 (two u8) | smallint | Party condition: 0 = none; N ≥ 1 = the looter must be in a party whose member list holds at least N entries | — | — | no | guessed |
| `minimum_gear_score` | +0x48 (u32) | integer | 0 = none; otherwise the looter's `m_TotalGearScore` must be at least it (compared unsigned, decision 6) | — | — | no | guessed |
| `minimum_action_points` | +0x4C (u32) | integer | 0 = none; otherwise the looter's `m_iActionPoints` must be at least it (compared unsigned) | — | — | no | guessed |
| `item_flag` | +0x34 (u8; `ItemFlag` by likeness) | smallint | Flag written to the dropped item (`NpcItemDropList.ItemFlage`); not a condition. A later direct slot of the same kill inherits it (`fpl` §5.3, consequences) | — | ItemFlag | no | guessed |
| `rune_type` | +0x30 (i32; `RuinType` by likeness) | integer | Rune layout code of the dropped item (`fpl` §5.4): 1, 2, 3, 5–8, 10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 51, 52, 53; 0 = no rune slots. Applied unless the rune cap of `item_drop_limit` is reached. Same name and codes as `monster_drop_slot.rune_type` | — | — | no | guessed |
| `is_active` | +0x44 (u8; `Status` by likeness) | boolean | false = the member never takes part | — | — | no | guessed |
| `verified_on` | — | date | The day of the recording the weight was measured in (`tools/drop-list-chances`: a group whose every member was measured; its members take the group's weakest status, K266 (2)). NULL = not measured by a recording: the copy's placeholder or an operator's value | — | — | yes | verified |

The ten condition columns (from `zone_id` on) were added by content 0022; each is `NOT NULL` with a permanent `DEFAULT` = "no condition" (0, `true` for `is_active`), so the copy, which names its columns in its `INSERT`, fills them with the defaults and never compares or changes them (operator values, `monster_drop_slot.md` 2f). Comments (N-24), for example `'Rise: unnamed group member field +0x18 (generator 0x1457921B0, fpl 5.3); 0 = no condition'`, with `; enum: Nation` / `; enum: ItemFlag` where they apply. Loaded as `ro_content::MonsterGroupMember` (`DropMember`, `MemberConditions`, `ItemFlag`, `RuneLayout`, `is_active`).

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `drop_group_id` | server table (members copied from content.monster_drop_pool_item); item attributes as in the Rise pool tables |
| `member_number` | server table (members copied from content.monster_drop_pool_item); item attributes as in the Rise pool tables |
| `weight` | meaning verified (cells of 10,000, `fpl` §5.3); no weight in Rise data: the values are the operator's; the copy writes the K172 placeholder, the group's 10,000 cells split evenly over the members the lottery reads (`monster_drop_slot.md` 2d), so a slot that fires always gives a member |
| `zone_id`, `nation`, `level_minimum`, `level_maximum`, `minimum_party_size`, `minimum_gear_score`, `minimum_action_points`, `item_flag`, `rune_type`, `is_active` | meaning verified (`fpl` §5.3); no client data holds a value, so the default "no condition" is a guess until the operator (Task 36) or an observation sets it |

### 2b. Source columns not imported

None. Native member fields the generator does not take:

| Field | Read by the generator | Reason |
|---|---|---|
| +0x00..+0x17 (by likeness `ID`, `RequiredID`, `GroupDescription`) | no | not used by the drop; `drop_group_id` and `member_number` are the key |
| +0x40 (i32) | no | meaning unresolved: not coded (R-PROTO-1) |

### 2c. How a member is chosen (verified, `fpl` §5.3, `group_pick`)

A slot that names a group runs a lottery over 10,000 cells. The members are walked in `member_number` order, at most the first 251; a member is skipped (gets no cells) when it is inactive, its amount lies outside 1..9999, or a condition fails for the looter (level range, zone, nation, gear score, action points, party); every other member fills `min(weight, free cells)` cells until the 10,000 are full. The cells are shuffled and one is drawn; an empty cell gives nothing. The loader's group report (`monster_drop_slot.md` 2e) shows, per group, what a looter who meets every condition sees: the sum of the weights, the empty cells, and the members the 251 or 10,000 limits cut.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `monster_drop_group_item_pkey` | `(drop_group_id, member_number)` | repeated items stay possible |
| Foreign key | `monster_drop_group_item_drop_group_id_fkey` | → `content.monster_drop_group(drop_group_id)` `ON DELETE RESTRICT` | a member of a missing group is refused |
| Foreign key | `monster_drop_group_item_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | a wrong item number is refused |
| Check | `monster_drop_group_item_member_number_check` | `member_number >= 1` | positions count from 1 |
| Check | `monster_drop_group_item_amount_check` | `amount BETWEEN 1 AND 9999` | the body skips a member outside 1..9999 (K143 bound) |
| Check | `monster_drop_group_item_weight_check` | `weight BETWEEN 1 AND 10000` | 0 is skipped by the body (switch a member off with `is_active`); above 10,000 the body clamps to the free cells, so 10,000 already means "every free cell" |
| Check | `monster_drop_group_item_zone_id_check` | `zone_id >= 0` | 0 = any zone |
| Check | `monster_drop_group_item_level_minimum_check` | `level_minimum BETWEEN 0 AND 255` | the client's byte |
| Check | `monster_drop_group_item_level_maximum_check` | `level_maximum BETWEEN 0 AND 255 AND (level_maximum = 0 OR level_maximum >= level_minimum)` | an inverted range would never match; 0 = no upper bound |
| Check | `monster_drop_group_item_minimum_party_size_check` | `minimum_party_size BETWEEN 0 AND 255` | the client's byte |
| Check | `monster_drop_group_item_minimum_gear_score_check` | `minimum_gear_score >= 0` | decision 6 |
| Check | `monster_drop_group_item_minimum_action_points_check` | `minimum_action_points >= 0` | decision 6 |
| Check | `monster_drop_group_item_rune_type_check` | `rune_type IN (0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 51, 52, 53)` | the codes of `fpl` §5.4; any other code gives no rune slot in the client, so it is an operator error (user choice, K144) |
| No foreign key | `zone_id` | checked by the loader, which stops the boot naming the member | 0 is not a zone (decision 3) |
| No check | `nation`, `item_flag` | N-19 (enum columns); the loader stops the boot on a value outside `Nation` / `ItemFlag`, naming the member, and lists a member with `ITEM_FLAG_WAITINGPROCESS` (18), which character load clears (K59), in the group report | N-19 |
| Not a constraint | at most 251 members per group; at most 10,000 cells per group | the group report (`DropTables::group_report`, printed at boot with `drop_coverage`) | cross-row rules; the body cuts the rest silently. Build 2026-12-04: largest pool 160 members |
| Index | `monster_drop_group_item_item_id_idx` | `(item_id)` | foreign key |

Each check replaced by content 0022 (`amount`, `weight`) was dropped and added again under the same name (N-29); every check carries a `COMMENT ON CONSTRAINT` naming its source. Adding the checks validated the existing rows: the copied data of build 2026-12-04 passed every one (amounts 1..50, weights 1 as the copy wrote them before K172, defaults for the rest); since K172 the copy writes the placeholder weights of 2c instead (each group's 10,000 cells split evenly, G-P3-143), which pass the weight check as well. The loader checks the amount bound again after reading and stops the boot naming the member (`ContentError::DropRow`).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Weight per member; the copy's start value is the K172 placeholder (until K172: 1) | The user enters chances by hand (Task 36). Weight 1 was one cell of 10,000 (a 0.01 % share), so a fired slot almost never gave a member; since K172 the copy splits each group's 10,000 cells evenly (⌊10,000 / n⌋, the first 10,000 mod n members one more; a member after the 251st keeps 1), guessed, so drops can be tested until Task 36 | user answer round 1; `fpl` §5.3; K172 |
| 2 | Members name items only, no `drop_group_id` | Rise pools contain no pools (0 nested references in the client data), so a member column for groups would never be used | data |
| 3 | "No condition" is 0 (or `true`), `NOT NULL` with a permanent `DEFAULT`, not NULL | the client's own encoding (each condition is tested only when non-zero), the same as `exchange_reward`; the copy needs no code change for the new columns. The price is no foreign key on `zone_id` (NULL = any zone would allow one); the loader checks it, as for `class_start.zone_id` | `fpl` §5.3; `exchange_reward.md` |
| 4 | One column `minimum_party_size` for the client's two party bytes | the two bytes give exactly three outcomes: no condition (+0x1F = 0), "in a party" (+0x1F ≠ 0, +0x20 ∈ {0, 1}: a non-empty list always holds at least one entry), "in a party of at least N" (N ≥ 2). 0, 1 and N express the same three, and a size without the flag (ignored by the client) cannot be stored | `fpl` §5.3 |
| 5 | Names | `level_minimum`, `level_maximum`, `rune_type`, `item_flag`, `is_active` as in `exchange_reward` (the same Rise fields `LevelMin`, `LevelMax`, `RuinType`, `ItemFlag`, `Status` by likeness); `minimum_gear_score`, `minimum_action_points` as the existing columns from the SDK's `MinGearScore`, `MinActionPoints`; `zone_id` and `nation` are `integer`, the shared type of the design contract (as `exchange_reward`, `zone_bonus`) | N-9, N-10; design contract |
| 6 | `minimum_gear_score`, `minimum_action_points` are `integer`, not `bigint` | the body reads them as u32 (2.2 would give `bigint`), but the field has no declaration and the looter's values it is compared with are `int32` (`m_TotalGearScore`, `m_iActionPoints`): a requirement above 2,147,483,647 could never be met. The generator (Task 30) compares unsigned, as the body | SDK; `fpl` §5.3 |
| 7 | `is_active` is `boolean` although the native byte is undeclared | the body tests it only against 0, so a flag holds every distinction the client makes; the sibling `exchange_reward.is_active` (SDK `bool Status`) is the same field by likeness | `fpl` §5.3; N-11 |
| 8 | `rune_type` gets a value-list check (exception to N-19, **user choice**, K144) | an operator table, a closed list from the body, and a code outside it silently gives no rune slot. N-19's reason (an import must not fail on a value a newer client adds) does not apply: no import writes this column | `fpl` §5.4; N-19 |
| 9 | The conditions live on the members, not on the slots | the native slot row (`KMONSTERITEMTABLE`: `iItem`, `sPercent`, `RuinType`) has none; the generator tests them in `group_pick` only | `fpl` §5.3 |
| 10 | Checks stricter than the client (`amount`, `weight`, `rune_type`, the level range, the party size without a party) | each refused value is one the client skips or that can never match, so refusing it at write time loses no behaviour | `fpl` §5.3 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Real weights (the copied ones are the K172 placeholder, gap G-P3-143) | Task 36 | operator (the 10,000-cell meaning is verified) |
| 2 | Does the party list the generator counts include the looter? It decides whether `minimum_party_size` 2 means "one other member" | Task 30 (the meaning of N, not the column) | read the builder of the party member list, or observe a party-only member |
| 3 | Official values of the conditions, the flag and the rune codes | Task 36 | operator; no client data holds them |
| 4 | Reflected name of the native member (`fpl` O8) | none (names only) | the loader that fills 0x14BEE5630 |

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Copy:** filled by `ro-import copy-drops` (`monster_drop_slot.md` 2f; copied columns and operator values listed there); asserted by `tools/ro-import/tests/drop_copy.rs`. A member above 9,999 pieces, or of a group above 1,000,000, is listed as blocked, not written (`rows_outside_the_generator_bounds_are_blocked`).
- **Constraints (db):** one refused insert per new or replaced check and accepted rows at each bound (amount 1 and 9999, weight 1 and 10000, `level_minimum` 50 with `level_maximum` 0, levels and party size 255, rune code 0 and 53): `member_bounds_are_checked_by_the_table` (`crates/ro-content/tests/phase3_drops.rs`).
- **Defaults:** a member inserted without the new columns reads back with zone 0, nation 0, levels 0, party size 0, gear score 0, action points 0, flag 0, rune code 0, active (`new_member_columns_default_to_no_condition`).
- **Loader (db):** the conditions as loaded (`group_member_conditions_are_loaded`); a member naming no zone, or a nation or flag outside its enum, stops the boot naming the member (`member_condition_outside_its_column_stops_the_boot`); an amount outside 1..9999 stops it (`member_amount_outside_1_to_9999_stops_the_boot`); the group report names sums below 10,000 and cut members (`group_report_names_weights_below_ten_thousand_and_cut_members`).
- **Heavy (K109):** `real_drop_tables_fit_the_generator_bounds`: 2,949 members, amounts 1..50, the largest group 160 members, every member with the defaults, each group's placeholder weights summing to 10,000 (K172), so the group report leaves cells empty only in the 3 empty groups.
- **Mapping vs migration:** the mapping's columns and types equal `information_schema.columns` (group 14e schema test).

## 7. Amendment of 2026-12-12 (K143, K144)

Folded into sections 1–6 by Task 13b (migration content 0022). What changed: the ten condition columns (`zone_id` … `is_active`), the meaning of `weight` (cells of 10,000, not a relative chance), the checks of `amount` (1..9999) and `weight` (1..10000), the seven new checks, section 2c, decisions 1 and 3–10, and the open questions. The user's choices (K144): the condition columns are server-owned with "no condition" defaults (status guessed), and `rune_type` gets the value-list check (N-19 exception).
