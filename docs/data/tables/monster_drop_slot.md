# `content.monster_drop_slot` — drop slots with their chances (operator table, the client's native row KMONSTERITEMTABLE)

Mapping: [`../mapping/monster_drop_slot.toml`](../mapping/monster_drop_slot.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md). Port specification: `docs/phase-3/formulas-progression-loot.md` (`fpl`) §5.3, §5.4.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14e |
| Table status | verified (the meanings); the values come from recordings and decisions (K238, `data/official-values/`) |
| Approval | approved 2026-12-07 as an empty operator table (K61; `_approvals.md`); amendment approved 2026-12-12 (K143, K144), folded into sections 1–6 by Task 13b (migration content 0022); `verified_on` approved 2026-12-22 (K239; migration content 0160); `measured_kills`, `measured_boxes`, `measured_finds` approved 2026-12-23 (K266 (1); migration content 0174), written only by the generated migrations (`tools/drop-list-chances`), never read by the loader |
| Extractor | none |
| Rows | 0 after an import; `ro-import copy-drops` writes one slot per display row (3,706 for build 2026-12-04) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client code | drop generator `GiveNpcHaveItem` thunk 0x14553E2C0, body 0x1457921B0 (`fpl` §5.3) | the native row (`iItem[12]` i32, `sPercent[12]` u16, `RuinType[12]` i32), found by `m_sSid`; the slot loop (one draw per slot with an item and a chance); the roll `trunc(frac × 10000.0f) + 1 <= chance`; "a value up to 1,000,000 names a group"; the count of a direct item (1, or 15 for items 391,010,000..392,009,999); the bonuses as percentages of the slot chance | verified |
| Client code | rune slots 0x14579D730 (`fpl` §5.4) | the rune layout codes | verified |
| SDK struct | `KMONSTERITEMTABLE` (sIndex, iItem[], sPercent[], RuinType[]) | member names (the reflected struct of the GM panel's drop-info RPC holds three arrays of any length; the generator reads the native row of 12) | verified |
| Client code | GM window `WBP_RAP_MonsterDrop`, RPC `Client_GetItemDropInfoOnServer` (E-4) | the official server can answer with this struct | verified |

### 1b. Inspiration (HDKO, K40)

None any more: the scale, the per-slot roll and the group rule come from the body. (HDKO's `monster_drop_items`, 12 × item + percent on 0..10000, agrees with it.)

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `drop_table_id` | `sIndex` | integer | Drop table the slot belongs to; the client finds a monster's table by the monster number `m_sSid`, so the number is the monster's (`monster_drop_table.md`) | — | — | no | verified |
| `slot_number` | — | smallint | Position 1..12 in the native arrays (`iItem[slot_number − 1]` …). Gaps are allowed: a missing position behaves as the client's empty slot (item 0), which is skipped without a draw | — | — | no | verified |
| `item_id` | `iItem` | integer | Direct item: the client reads a slot value above 1,000,000 as an item and gives one piece (15 for items 391,010,000..392,009,999) | — | — | yes | verified |
| `drop_group_id` | `iItem` | integer | Group, one member of which drops: the client reads a slot value of at most 1,000,000 as a group (the 100,000,000 rule is the display lists' rule, E-3, and stays there) | — | — | yes | verified |
| `drop_rate` | `sPercent` | integer | Chance of 10,000 that the slot fires: a roll 1..10000 fires it when it is at most the chance; every bonus (event, premium, item, rune `+0xB9C`) is a percentage of this value, added. 0 = drops nothing (K238), NULL = nobody entered a chance; both are the client's 0: the slot is skipped without a draw. The name is kept (K144, a recorded exception to N-15); the unit is in the comment | basis points | — | yes | verified |
| `rune_type` | `RuinType` | integer | Rune layout code of a direct item of this slot (`fpl` §5.4): 1, 2, 3, 5–8, 10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 51, 52, 53; 0 = no rune slots | — | — | no | verified (meaning); the copy's 0 is the operator's start value |
| `verified_on` | — | date | The day of the recording the chance was measured in; a later measurement writes its own day. NULL = not measured by a recording: a placeholder, or a value from patch notes or research, whose source stands in `data/official-values/` (K239) | — | — | yes | verified |
| `measured_kills` | — | integer | Kills of this monster in the recordings the chance was measured from (K266 (1)) | — | — | yes | verified |
| `measured_boxes` | — | integer | Looted boxes the chance was measured on: the boxes that could show what the slot gives, pooled over the monsters that share one chance (K238). NULL = not measured from looted boxes (a placeholder, a decision, an official table) | — | — | yes | verified |
| `measured_finds` | — | integer | Boxes among `measured_boxes` that held what the slot gives | — | — | yes | verified |

Comments (N-24; migration content 0022): `drop_rate` `'Rise: sPercent; unit: basis points'`, `rune_type` `'Rise: RuinType; rune layout code (fpl 5.4)'`. Loaded as `ro_content::DropSlotDef` (`DropRate(u16)`, `RuneLayout`).

### 2a. Guessed columns

None for the meanings. `rune_type` 0 is a start value, not an observation. A chance is as good as its row in `data/official-values/drop-chances.csv` says.

### 2b. Source columns not imported

None.

### 2c. How a drop is computed (verified, `fpl` §5.3)

monster → its drop table (the one numbered as the monster) → its slots in `slot_number` order. Every slot with an item and a chance takes exactly one draw of the monster's stream B and is rolled on its own: a roll 1..10000 fires it when it is at most the chance (plus the bonuses, each a percentage of the slot chance). A slot that names a group gives one member drawn from the group's 10,000-cell lottery (`monster_drop_group_item.md` 2c); a direct item gives one piece (15 for items 391,010,000..392,009,999) with the rune slots of `rune_type`. The conditions (level, zone, nation, party, gear score, action points) exist, on the group members, not on the slots. A result list holds at most 12 entries, gold included. The generator itself is Task 30.

**Modifiers live elsewhere.** Premium: `premium_type.drop_percent`, a percentage of the slot chance, added (`fpl` §5.3). Player stat `m_IncreaseDropRateItem` and the rune bonus `+0xB9C` (`fpl` §5.3). Channel rules `ChannelSpesificRulesData.IsAllDropDisabled` / `IsItemDropDisabled` / `IsGoldDropDisabled` (SDK; zone and channel group). Events: the global drop event percent (`fpl` §5.3). Party distribution: `ELootErrorCodes` shows party loot rules; not part of these tables. Per-item caps: `item_drop_limit`. Gold drops (`NpcTable.m_iMoney`) belong to the NPC tables (14f/14h).

### 2d. Copy step and workload

The command `ro-import copy-drops` (task 14e-copy, K79; section 2f) copies the imported display lists: one drop table per monster with a list (number = monster number, the client's rule), one slot per row of `monster_drop_info` in `id` order, one group per Rise pool (group number = pool number) with its members. `rune_type` is 0 (none; the display list has no rune column). The 3 pools that slots name but the client pool table lacks (11008, 11011, 55006; 5 slots) are created as empty groups with a description saying so, so that no slot is dropped and no foreign key breaks; the report lists them as groups without members.

**Chances (K238, K239).** A slot the copy inserts gets `drop_rate` and `verified_on` from `data/official-values/drop-chances.csv` (`drops::official`), and **0** (`UNMEASURED_DROP_RATE`) when the file does not name it. The file is written by `tools/capture-content/generate.py`, which also writes the migration that gives a database copied earlier the same chances (block 9000 to 9999; `data/official-values/README.md`). The slots that alone give a quest item (109 of them) keep the 50 % of K172, `verified_on` NULL, until a recording measures them. The members of a monster group share the group's 10,000 lottery cells evenly (`placeholder_member_weight`: ⌊10,000 / n⌋ each over the n members the lottery reads, at most 251, the first 10,000 mod n of them one cell more; a member after the 251st keeps 1), so a slot that fires always gives a member (with weight 1 each, a group of n members gave one on only n of 10,000 fired slots). Build 2026-12-04: every one of the 188 groups with members sums to exactly 10,000 (largest group 160 members: 80 × 63 + 80 × 62). The placeholder is written only into a row the table lacks (new, or missing under `--overwrite`); a value the table already holds, rated or NULL, is never changed (section 2f). The weights are still the K172 placeholder (gap G-P3-143). What there is:

| Item | Count |
|---|---:|
| slot chances (`data/official-values/last-run.md` counts them) | 3,706 |
| group members (placeholder weights filling each group's 10,000 cells) | 2,949 in 188 groups |
| monsters without any list (MonsterInfoDb rows) | 350 of 1,104 (344 of 1,098 without variant suffix) |
| slots naming the missing pools 11008, 11011, 55006 | 5 |

**Official chances:** slot 1 of the drop tables 62010 to 62013 (the Skill Book of the four mini bosses of Death Valley) is **1,500** (K236 (1); patch notes 9.0.4). The copy writes it into new rows, migration content 0250 into rows that still hold the placeholder. The seven slots of the Snowman (62002) hold the official chances of patch notes 17.0.0 in the same way (migration content 0541; [New Year event](../new-year-event.md)). **Research chances (K411 (6)):** the rare-stone tier groups (pools 15001..15005, which no client list names) get a slot 12 on the drop tables of 15 bosses with the 2023 forum chances, and their tier shares as member weights (an S+A draw half S, half A, K412 (4)), `guessed`, `verified_on` NULL, by migration content 1002 in a database the copy filled ([rare-stone boss chances](../../phase-11/rare-stone-boss-chances.md); a new database does not get them yet).

### 2e. Loader report `drop_coverage`

Printed by `ro-import report` after an import (only for monsters and chests whose imported rows changed), so that a client patch never leaves the operator tables stale unnoticed. It is a report, not an error: the operator may differ on purpose. Built in Phase 0 as the read-only command `ro-import drop-coverage` (all monsters and chests, section 2f); `ro-import report` prints it once it knows which imported rows changed (open point of task 14e-copy); until then it prints the counts of monsters and chests with and without drop rows, and the ids without. The server's boot log prints the loader's own counts (`DropTables::coverage`: monsters with a table, those without any chance, slots, slots without a chance, slots whose chance is above 10,000) and the **group report** (`DropTables::group_report`, Task 13b): per monster group, the sum of the weights of the active members among the first 251, the cells left empty (the chance out of 10,000 that the group gives nothing), the members after the 251st and the members that the 10,000-cell limit cuts (both never drop), and the members flagged `ITEM_FLAG_WAITINGPROCESS`. These are report lines, not errors: the operator enters the weights (Task 36).

| Section | Content |
|---|---|
| shown, cannot drop | per monster: items in `monster_drop_info` (pools expanded) that no slot or group of its drop table can give |
| drops, not shown | per monster: items the operator tables can give that the client does not show |
| attribute differences | same item with another amount, duration or expiry |
| without chance | slots with NULL `drop_rate`, per monster (a K172 placeholder is a chance and is not listed; Task 36 finds the placeholder rows by their value) |
| no drop table | monsters with a display list but no `monster_drop_table` row |
| orphans | drop tables used by no monster; groups named by no slot; groups without members. First run after the copy: 49 monster groups named by no slot (188 pools, 139 of them named), 3 empty groups, and 18 chest groups named by no candidate |
| chests | the same five sections for `exchange_reward_info` against `exchange_reward` and its groups, plus the sum of the weights per chest |
| missing pools | pools a display list names but the client's pool table lacks, with the number of rows naming them (monsters: 11008 and 11011 twice each, 55006 once; chests: none) |

How the sections are computed (`tools/ro-import/src/drops/coverage.rs`): an item "can be given" when a slot of the monster's drop table, or an **active** candidate of the chest, names it directly or through a member of the named group; chances are judged only in "without chance". A direct monster slot has no attributes (decision 5), so it matches every shown amount, duration and expiry of its item; group members and chest item candidates are compared exactly (sets of (amount, duration, expiry) per item). For chests, "no drop table" means a display list without any candidate, "without chance" an active candidate with neither `weight` nor `chance_basis_points`, and the orphan "drop tables used by no monster" becomes "chests with candidates but no display list"; the weights section lists per chest the weighted active candidates and their sum, the active percent candidates and all candidates. Right after the first copy of build 2026-12-04 the report shows exactly: monsters 754 listed, none without chance (every slot holds the K172 placeholder), the missing pools above, 49 groups named by no slot, 3 groups without members (11008, 11011, 55006), every other section empty; chests 48 listed, none without chance, 18 groups named by no candidate, every one of the 1,695 candidates a percent candidate and none weighted (asserted by `tools/ro-import/tests/drop_copy.rs`).

### 2f. The copy command `ro-import copy-drops`

```text
ro-import copy-drops [--db <url>] [--overwrite]     # writes; exit 0 = tables hold every client row, 1 = rows differ or are blocked
ro-import drop-coverage [--db <url>]                # only reads
```

Both need the four display lists imported (`content.import_meta`; otherwise they refuse); the copy also needs all four imported from one client build that has a chance file built in, and refuses otherwise (Phase 5 Task 1c: a slot number means another row in another build's list) and take the import's advisory lock before they read (the copy exclusively for its transaction; the report shared for its session, before its read-only snapshot starts), so neither runs while an import rewrites the display lists and a report that waited reads the import's result. The copy runs in one transaction and also locks the seven tables it writes against other writers. `ro-import import` never calls it and never writes an operator table (R-DATA-4): it is a separate, explicit operator command. It lives in `ro-import` (module `drops`) because it reads the tables of the import, shares its lock, its database URL handling (`--db` or `RO_DB_URL`, never printed) and its real-snapshot test fixture.

**Copied columns and operator values.** The copy compares and writes only the columns that come from the client lists; the others get a start value once, when the copy inserts the row, and are never compared or changed (the chances and weights are the K172 placeholders, section 2d):

| Table | Key | Copied columns | Operator values (start value) |
|---|---|---|---|
| `monster_drop_table` | `npc_id` | — | `drop_table_id` (= `npc_id`, the only value the server accepts, K143) |
| `monster_drop_slot` | `drop_table_id`, `slot_number` | `item_id`, `drop_group_id` | `drop_rate` and `verified_on` (the chance file of the lists' client build: `data/official-values/drop-chances.csv` for 2026-12-04, `data/official-values/build-2026-12-17/drop-chances.csv` for 2026-12-17; else 0 and NULL), `rune_type` (0) |
| `monster_drop_group`, `exchange_reward_group` | `drop_group_id` | — | `description` (NULL; the missing-pool text for the empty groups) |
| `monster_drop_group_item` | `drop_group_id`, `member_number` | `item_id`, `amount`, `duration`, `expiration_time` | `weight` (K172 placeholder: the group's 10,000 cells split evenly, section 2d); the ten condition columns (content 0022) take their defaults, "no condition", because the copy names its columns |
| `exchange_reward_group_item` | `drop_group_id`, `member_number` | `item_id`, `amount`, `duration`, `expiration_time` | `weight` (1: a relative chance, so equal weights already give one member per draw) |
| `exchange_reward` | `exchange_reward_id` | `required_item_id`, `slot_number`, `item_id`, `drop_group_id`, `item_count`, `item_duration`, `item_expiration` | `group_description`, `zone_id`, `nation`, `level_minimum`, `level_maximum`, `rune_type`, `item_flag`, `weight` (NULL), `chance_basis_points` (5,000, K172 placeholder), `is_active` (`exchange_reward.md` 2c) |

**Re-running.** Every row the client lists translate to is, by its key: unchanged (copied columns equal), **different**, **new** (its owner has no row yet), or **missing** (its owner is known, so the operator may have removed the row on purpose). A monster is known when it has a `monster_drop_table` row (slots alone do not make it known), a chest when it has an `exchange_reward` row, a group when it has its group row. Table rows that are not in the client lists (operator additions, or rows a newer client dropped) are **kept** and listed, never deleted.

| Run | New rows | Different rows | Missing rows | Other rows |
|---|---|---|---|---|
| `copy-drops` | written | listed, left unchanged | listed, not written | listed, kept |
| `copy-drops --overwrite` | written | copied columns replaced, operator values kept (a NULL chance of an older copy stays NULL) | written (with the placeholders) | listed, kept |

**Removing something on purpose.** Deleting a row is not durable for a whole owner: an owner with no row at all is new again for the next plain run. To switch things off so that every run respects it:

| Goal | Do | Not |
|---|---|---|
| a monster drops nothing | keep its `monster_drop_table` row and set its slots' chances to 0 (the copy writes a chance only into rows the table lacks) | delete the row (the next run copies it again), or point it at another drop table number (the server refuses to start, K143) |
| a slot never fires | `drop_rate` 0 | delete the slot (plain runs list it as missing; `--overwrite` writes it back with the chance of the official file) |
| a chest candidate is never given | `is_active = false` | delete the candidate (missing, as above) |
| a group gives nothing | keep the group and its members; switch off the lots that name it (`drop_rate` NULL, `is_active = false`), or switch its members off (`monster_drop_group_item.is_active = false`) | delete the group row (copied again) or its members (listed as missing; `--overwrite` writes them back) |

**Operator links.** A monster of the client lists whose `monster_drop_table` row points to another drop table than its own number (shared or renumbered by the operator) is the operator's: neither its link nor its slots are compared or written, with or without `--overwrite`; the report lists `npc X uses drop table T (operator link); not compared`, which is not a difference (exit 0). Its former table X, if still there, is listed as kept rows. `drop_coverage` follows the same link. The server refuses to start with such a row, naming it (K143: the client finds a monster's table by the monster number alone), so the report line is a reminder to correct it. A monster that is new in the client lists but whose own number is a drop table the operator's link of another monster uses is **blocked** (its slots would land in the operator's table): link and slots listed, nothing written.

**Blocked rows.** A row is listed with the reason and not written, also with `--overwrite`, when:
- its write would break a foreign key to `content.item` or the unique slot of a chest (`exchange_reward_required_item_id_slot_number_key`, e.g. an operator lot on the slot of a removed candidate);
- its source row is limited to certain servers (`ServerID` other than `"0"`; none in build 2026-12-04): the operator tables have no server column, so copying it would give the item on every server;
- an item candidate or a group member would have amount 0 (`exchange_reward_item_count_check`, the members' amount check): it would give nothing;
- it lies outside the bounds of the client's drop generator (K143, `fpl` §5.3; the monster tables only, chests are not part of that generator): a slot position above 12, a group number above 1,000,000 (a display pool 1,000,001..100,000,000, which the generator would read as an item; its group header, its members and the slots naming it are all blocked), a direct item at or below 1,000,000, a group member above 9,999 pieces. Build 2026-12-04 has none (at most 10 rows per monster, pools 1..98,001, items from 110,020,048, pool amounts 1..50).

The operator resolves blocked rows by hand. A second run on unchanged tables writes nothing. A client patch that adds a monster, chest or pool is copied by the next plain run; a patch that changes a known one shows up as different or missing rows (and in `drop_coverage`).

**Report.** One line per table (rows from the client lists, unchanged, inserted, replaced, different and missing left unchanged, blocked, other rows kept), then one line per different, missing, blocked or kept row, for example `different: drop table 55001 slot 2: table item 650008010, client lists item 650008070`. First run on build 2026-12-04: 191 monster groups, 2,949 members, 754 drop tables, 3,706 slots, 49 chest groups, 936 members, 1,695 candidates inserted (240 groups with 3,885 members, K61).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `monster_drop_slot_pkey` | `(drop_table_id, slot_number)` | array position |
| Foreign key | `monster_drop_slot_item_id_fkey` | `item_id` → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | a wrong item number is refused |
| Foreign key | `monster_drop_slot_drop_group_id_fkey` | → `content.monster_drop_group(drop_group_id)` `ON DELETE RESTRICT` | a slot cannot name a missing group |
| Check | `monster_drop_slot_target_check` | `num_nonnulls(item_id, drop_group_id) = 1` | a slot names an item or a group, never both or none |
| Check | `monster_drop_slot_slot_number_check` | `slot_number BETWEEN 1 AND 12` | with the primary key: at most 12 slots per table, the native row's size (K143) |
| Check | `monster_drop_slot_item_id_check` | `item_id > 1000000` (NULL passes) | a direct item at or below 1,000,000 would be read as a group by the client. Build 2026-12-04: smallest item number 110,010,041, smallest direct slot item 110,020,048 |
| Check | `monster_drop_slot_drop_group_id_check` | `drop_group_id BETWEEN 1 AND 1000000` (NULL passes) | the generator's group rule (K143). Build 2026-12-04: largest group named by a slot 98,001 |
| Check | `monster_drop_slot_drop_rate_check` | `drop_rate BETWEEN 0 AND 10000` (NULL passes; content 0160) | 10,000 always fires (the roll is at most 10,000), so 10,001..65,535 add nothing; 0 is "drops nothing" (K238) |
| Check | `monster_drop_slot_rune_type_check` | `rune_type IN (0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 51, 52, 53)` | the codes of `fpl` §5.4; another code gives no rune slot in the client, so it is an operator error. Exception to N-19, the user's choice (K144) |
| Index | `monster_drop_slot_item_id_idx`, `monster_drop_slot_drop_group_id_idx` | one column each | foreign keys |

Every check of content 0022 carries a `COMMENT ON CONSTRAINT` naming its source. Adding the checks validated the existing rows: the copied 3,706 slots of build 2026-12-04 pass. The loader checks the same bounds again after reading (it does not depend on the checks being there) and stops the boot naming the row (`ContentError::DropRow`): a slot position outside 1..12, a group outside 1..1,000,000, a direct item at or below it, a chance that does not fit `u16`. A chance above 10,000 always fires and is a line of the boot report.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Item and group in two columns | The user's ruling (K56): `item_id` with a foreign key to the item and `drop_group_id` with a foreign key to the group, exactly one set; a pool number can never be read as an item number (K55). With the checks of content 0022 each stored slot maps to the one `iItem` value the client would hold, without loss. The imported display lists keep the mixed Rise column unchanged | K55, K56; `fpl` §5.3 |
| 2 | One row per slot, with `slot_number` | A chest or drop table has as many rows as lots. HDKO itself keeps both shapes: `item_exchanges` has five fixed slot columns, while its newer `item_box_drops` stores one row per outcome so that a 97-outcome box fits; one row per slot also allows foreign keys and checks per slot | HDKO schema; N-2 |
| 3 | Operator tables with drop groups, modelled on Rise structs, groups in the spirit of HDKO | User decision (round 1) | task-14e approval paper |
| 4 | One row per array element | Arrays cannot carry foreign keys or checks | N-2 |
| 5 | No amount column | The client sets the count of a direct item itself: 1, or 15 for items 391,010,000..392,009,999 (verified); group members carry their own amount | `fpl` §5.3 |
| 6 | 0 = drops nothing, NULL = nobody entered a chance (K238; until content 0160 NULL was the only "off"). The copy starts a slot nobody measured at 0; before K238 at the 50 % of K172 | The client skips `sPercent` 0 without a draw, and NULL is loaded the same way, so the random stream stays in step. The user chose testable drops over an empty start (K172: "everything at 50 % so that we can at least test"; corrected in one pass later) | R-PROTO-10; `fpl` §5.3; K172 |
| 7 | `drop_rate` keeps its name | The user's choice (K144): a recorded exception to N-15; the unit (1/10,000) is in the comment | K144 |
| 8 | `rune_type` gets a value-list check | The user's choice (K144), a recorded exception to N-19: an operator table, a closed list from the body, and a code outside it silently gives no rune slot; no import writes the column | K144; `fpl` §5.4 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | riserehberi lists 1,775 drop entries for 130 sources (zones Dorion, Lunaskar and Protean, Narun Tower, Death Valley; 11 bosses; 7 dungeons): item names only, no chances | none | possible cross-check of the client lists; never imported |
| 2 | `drop_coverage` is a command (`ro-import drop-coverage`, 2e/2f); printing it from `ro-import report` after an import (only for owners whose imported rows changed) is not built | change record of the import | `ro-import report` needs the changed keys of the last import |

Answered by the body (`fpl` §5.3) on 2026-12-12 and removed: the scale of `drop_rate` (1..10000), whether slots roll on their own (yes, one draw per live slot), how the premium bonus applies (a percentage of the slot chance, added), and the role of the SDK's `NpcItemDropList` (the generator's output record).

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Copy:** `tools/ro-import/tests/drop_copy.rs` (heavy): the counts of 2d, sample rows, every slot equal to its display row, each with the chance of the official file or 0, and every monster group's weights summing to 10,000 (K172), a second copy that writes nothing, operator values and additions kept (a rated slot keeps its chance), differing rows refused without `--overwrite`, replaced and blocked with it; `drop_coverage` before and after the copy. The blocked reasons of the generator's bounds: `rows_outside_the_generator_bounds_are_blocked` (`tools/ro-import/src/drops/diff_tests.rs`). The placeholders without a database: `a_slot_nobody_measured_never_fires_and_a_chest_reward_keeps_the_placeholder`, `monster_group_weights_fill_the_ten_thousand_cells_and_chest_group_weights_stay_equal`, `placeholder_member_weights_split_the_cells_over_the_members_the_lottery_reads` (`seed_tests.rs`), `the_placeholder_reaches_only_new_rows_and_never_replaces_an_operator_value` (`diff_tests.rs`).
- **Constraints (db):** one refused insert per check (slot 13 and 0, item 1,000,000, group 1,000,001 and 0, chance −1 and 10,001, rune code 4 and 54) and accepted rows at each bound (slot 12, item 1,000,001, group 1,000,000, chance 0, 1 and 10,000, rune codes 0, 12, 41, 53): `slot_bounds_are_checked_by_the_table` (`crates/ro-content/tests/phase3_drops.rs`); keys and the other refusals in the group 14e schema test.
- **Loader (db):** `thirteenth_slot_stops_the_boot`, `group_number_above_one_million_stops_the_boot`, `direct_item_at_or_below_one_million_stops_the_boot`, `drop_rate_is_a_chance_of_ten_thousand`, `drop_rate_beyond_u16_stops_the_boot`, `stored_rune_codes_load_as_the_client_layouts` (`crates/ro-content/tests/phase3_drops.rs`); `rune_layout_codes_follow_the_client_table` (unit test of every code).
- **Heavy (K109):** `real_drop_tables_fit_the_generator_bounds` (`crates/ro-content/tests/phase3_items_real.rs`): 754 tables, 1..10 slots, groups up to 98,001, items from 110,020,048.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.

## 7. Amendment of 2026-12-12 (K143, K144)

Folded into sections 1–6 by Task 13b (migration content 0022). What changed: the meanings and statuses of `drop_group_id` (up to 1,000,000, not 100,000,000), `drop_rate` (a chance of 10,000) and `rune_type` (the layout code), the five checks of section 3, decisions 1 and 5–8, section 2c (verified), and the four blocked reasons of `copy-drops` (2f). No column was added. The user's choices (K144): `drop_rate` keeps its name (N-15 exception), `rune_type` gets the value-list check (N-19 exception).
