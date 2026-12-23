# `content.monster_drop_group` — drop groups named by `monster_drop_slot` (operator table)

Mapping: [`../mapping/monster_drop_group.toml`](../mapping/monster_drop_group.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md). Port specification: `docs/phase-3/formulas-progression-loot.md` (`fpl`) §5.3.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14e |
| Table status | guessed (see 2a) |
| Approval | approved 2026-12-07 as an empty operator table (K61; `_approvals.md`); amendment approved 2026-12-12 (K143, K144), folded into sections 1–6 by Task 13b (migration content 0022) |
| Extractor | none |
| Rows | 0 after an import; `ro-import copy-drops` writes one group per Rise pool (191 for build 2026-12-04: 188 pools numbered 1..98,001 plus the 3 missing pools 11008, 11011, 55006) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client code | drop generator body 0x1457921B0 (`fpl` §5.3) | the group number space: a slot value of at most 1,000,000 names a group | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `drop_group_id` | — | integer | Group number, 1..1,000,000 (the range the client reads as a group); the copy step uses the Rise pool number | — | — | no | guessed (the numbering is a server choice; the range is verified, `fpl` §5.3) |
| `description` | — | text | Free text for the operator | — | — | yes | guessed |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `drop_group_id` | server table (no Rise counterpart; the members come from RATE_INFO_MONSTER_POOL); groups in the spirit of HDKO:make_item_groups. Its range is the generator's (verified) |
| `description` | not in Rise; HDKO:make_item_groups has a description column |

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `monster_drop_group_pkey` | `(drop_group_id)` | one row per group |
| Check | `monster_drop_group_drop_group_id_check` | `drop_group_id BETWEEN 1 AND 1000000` | a group above 1,000,000 could never be named by a slot (`monster_drop_slot_drop_group_id_check`; the client reads such a value as an item). Replaced by content 0022 (was `>= 1`); the copied 191 groups pass |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A header table for groups | Foreign keys from slots and members need a target; orphan groups become visible | N-2 |
| 2 | Separate number space per owner | Rise keeps monster and chest pools apart and their numbers overlap (pool 1 differs) | data |
| 3 | The bound also sits on the header, not only on the slot | an unusable group is refused when it is created, not only when a slot names it; the members inherit the bound through their foreign key | K143 |
| 4 | Chest groups (`exchange_reward_group`) are not bounded | chests are not part of this generator | Task 13b brief |

## 5. Open questions

None.

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Copy:** filled by `ro-import copy-drops` (`monster_drop_slot.md` 2f; copied columns and operator values listed there); asserted by `tools/ro-import/tests/drop_copy.rs`. A pool numbered above 1,000,000 is listed as blocked, not written (`monster_drop_slot.md` 2f); build 2026-12-04 has none.
- **Constraints (db):** group 1,000,001 and 0 refused, 999,999 and 1,000,000 accepted (`group_bounds_are_checked_by_the_table`, `crates/ro-content/tests/phase3_drops.rs`); the group 14e schema test.
- **Loader (db):** a group above 1,000,000 stops the boot, naming it (`group_number_above_one_million_stops_the_boot`).
- **Mapping vs migration:** columns and types equal `information_schema.columns`.

## 7. Amendment of 2026-12-12 (K143, K144)

Folded into sections 1–6 by Task 13b (migration content 0022): the check of `drop_group_id` became 1..1,000,000 (the old reason "no upper limit is needed" is refuted by the generator), decisions 3 and 4 were added. No column was added.
