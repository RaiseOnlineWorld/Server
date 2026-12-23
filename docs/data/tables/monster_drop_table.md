# `content.monster_drop_table` — which monsters have a drop table (operator table)

Mapping: [`../mapping/monster_drop_table.toml`](../mapping/monster_drop_table.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md). Port specification: `docs/phase-3/formulas-progression-loot.md` (`fpl`) §5.1, §5.3.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14e |
| Table status | verified (the meaning; the rows are operator values) |
| Approval | approved 2026-12-07 as an empty operator table (K61; `_approvals.md`); amendment approved 2026-12-12 (K143, K144), folded into sections 1–6 by Task 13b (migration content 0022) |
| Extractor | none |
| Rows | 0 after an import; `ro-import copy-drops` writes one row per monster with a display list (754 for build 2026-12-04) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client code | drop generator `GiveNpcHaveItem` thunk 0x14553E2C0, body 0x1457921B0 (`fpl` §5.3) | `KMONSTERITEMTABLE` is found by `npc.i32[+0xF10]` = `NpcTable.m_sSid`: a monster's drop table is the one numbered as the monster (`sIndex`) | verified |
| Client code | monster death 0x1457A0400 (`fpl` §5.1) | `NpcTable.m_iItem` is the box mode (`content.npc_stat.item`), not a drop table key | verified |
| SDK struct | `NpcTable` | member `m_sSid` (the row's key) | verified |

### 1b. Inspiration (HDKO, K40)

None. (HDKO links `monsters.item` to `monster_drop_items.index_no`; Rise does not: the body above refutes that reading for `m_iItem`.)

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `npc_id` | `m_sSid` | integer | Monster that has a drop table (MonsterInfoDb row key) | — | — | no | verified |
| `drop_table_id` | `KMONSTERITEMTABLE.sIndex` | integer | Number of the monster's drop table (`monster_drop_slot.drop_table_id`). The client's table number is the monster number, so a valid row holds `drop_table_id = npc_id`; any other value is an operator link, which the loader refuses at boot, naming `npc_id` and `drop_table_id` (K143) | — | — | no | verified (`fpl` §5.3) |

Comments (migration content 0022): table `'Rise: drop table of a monster; the client finds KMONSTERITEMTABLE by NpcTable.m_sSid (fpl 5.3); operator table (K61), never written by the import'`; `drop_table_id` `'Rise: KMONSTERITEMTABLE.sIndex; equals npc_id (K143)'`.

### 2a. Guessed columns

None. (`drop_table_id` was guessed from `m_iItem` until 2026-12-12; the body settles it.)

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `monster_drop_table_pkey` | `(npc_id)` | one drop table per monster |
| Foreign key | `monster_drop_table_npc_id_fkey` | → `content.npc_template(npc_id)` (14f) `ON DELETE RESTRICT` | a row for an unknown monster is refused (key settled as `npc_id`, K62); created by the cross-group migration content 0011 (ruling P64); a client patch that removes a monster with an operator row stops the import (it names the row) |
| Index | `monster_drop_table_drop_table_id_idx` | `(drop_table_id)` | `copy-drops` looks rows up by table number |
| No check | `drop_table_id = npc_id` | refused by the loader at boot, naming the row (K143, decision 3) | the user's choice (K144): the boot rule stays testable |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Separate table instead of a column in `npc_template` | `npc_template` is imported and is rewritten by every import; this row comes from the operator | spec 11.1.1 |
| 2 | Drop table number = monster number | The client's own rule: the generator looks the table up by `m_sSid` alone; the copy writes it for every monster | `fpl` §5.3 |
| 3 | A link to another number is refused **at boot**, naming the row; the column stays (no check, not dropped) | K143 F-U1 (refused at boot); K144 (keep `drop_table_id`). A check would make the boot rule unreachable; dropping the column is F-U1's option (c), not chosen | K143, K144 |

## 5. Open questions

None. (The former question "the real `m_iItem` of each monster" is answered: `m_iItem` is the box mode, `content.npc_stat.item`.)

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Copy:** filled by `ro-import copy-drops` (`monster_drop_slot.md` 2f; copied columns and operator values listed there); asserted by `tools/ro-import/tests/drop_copy.rs`.
- **Constraints:** one refused insert per check, unique rule and foreign key (`tools/ro-import/tests/group_14e/schema.rs`).
- **Loader (db):** `drop_table_is_found_by_the_monster_number`, `link_to_another_table_number_stops_the_boot` (`crates/ro-content/tests/phase3_drops.rs`; the error names `npc_id` and `drop_table_id`).
- **Comments:** the table and column comments read back as above (`amended_comments_name_the_client_generator`, and the group 14e schema test).
- **Heavy (K109):** the 754 copied rows all hold `drop_table_id = npc_id` (`real_drop_tables_fit_the_generator_bounds`, `crates/ro-content/tests/phase3_items_real.rs`).
- **Mapping vs migration:** columns and types equal `information_schema.columns`.

## 7. Amendment of 2026-12-12 (K143, K144)

Folded into sections 1–6 by Task 13b (migration content 0022). What changed: the source of `drop_table_id` (`m_iItem`, refuted, became `KMONSTERITEMTABLE.sIndex`), its status (guessed → verified), the comments, and the boot rule of decision 3. The user's choices: keep the column and refuse a differing row at boot (K144; the alternatives, a database check or dropping the column, were not chosen). `ro-import copy-drops` is unchanged for this table: it keeps listing an operator link as `npc X uses drop table T (operator link); not compared` (the server then refuses to start until the row is corrected).
