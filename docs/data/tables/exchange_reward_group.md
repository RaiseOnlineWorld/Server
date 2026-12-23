# `content.exchange_reward_group` — drop groups named by `exchange_reward` (operator table)

Mapping: [`../mapping/exchange_reward_group.toml`](../mapping/exchange_reward_group.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14e |
| Table status | guessed (see 2a) |
| Approval | approved 2026-12-07 as an empty operator table (K61; `_approvals.md`) |
| Extractor | none |
| Rows | 0 (no source rows) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `drop_group_id` | — | integer | Group number; the copy step uses the Rise pool number | — | — | no | guessed |
| `description` | — | text | Free text for the operator | — | — | yes | guessed |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `drop_group_id` | server table (no Rise counterpart; the members come from RATE_INFO_EXCHANGE_POOL); groups in the spirit of HDKO:make_item_groups |
| `description` | not in Rise; HDKO:make_item_groups has a description column |

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `exchange_reward_group_pkey` | `(drop_group_id)` | one row per group |
| Check | `exchange_reward_group_drop_group_id_check` | `drop_group_id >= 1` | group numbers are positive; since items and groups are held in separate columns (K56), no upper limit is needed |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A header table for groups | Foreign keys from slots and members need a target; orphan groups become visible | N-2 |
| 2 | Separate number space per owner | Rise keeps monster and chest pools apart and their numbers overlap (pool 1 differs) | data |

## 5. Open questions

None.

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Copy:** filled by `ro-import copy-drops` (`monster_drop_slot.md` 2f; copied columns and operator values listed there); asserted by `tools/ro-import/tests/drop_copy.rs`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
