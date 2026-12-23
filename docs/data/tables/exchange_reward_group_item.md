# `content.exchange_reward_group_item` — members of the groups in `exchange_reward_group` with their weights (operator table)

Mapping: [`../mapping/exchange_reward_group_item.toml`](../mapping/exchange_reward_group_item.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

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
| Pool table | `content.exchange_pool_item` | members, amount, duration, expiry | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `drop_group_id` | — | integer | Group the member belongs to | — | — | no | guessed |
| `member_number` | — | smallint | Position within the group, from 1; keeps repeated members apart | — | — | no | guessed |
| `item_id` | `ItemID` | integer | Full item number | — | — | no | verified |
| `amount` | `Amount` | integer | Number of pieces | — | — | no | verified |
| `duration` | `Duration` | integer | Written to the Duration member of the created item (durability or charges, defined by the item); for equipment the client shows the item default instead | unresolved | — | no | verified |
| `expiration_time` | `ExpirationTime` | integer | 0 = never expires; below 10,000,000 = MINUTES after the item is received; from 10,000,000 on = Unix time in seconds (client tooltip, evidence E-8); it has no unit because the value is either minutes or a Unix time | — | — | no | verified |
| `weight` | — | integer | Relative chance of the member within its group; the copy step writes 1 (equal chance) | — | — | no | guessed |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `drop_group_id` | server table (members copied from content.exchange_pool_item); item attributes as in the Rise pool tables |
| `member_number` | server table (members copied from content.exchange_pool_item); item attributes as in the Rise pool tables |
| `weight` | no weight in Rise; equal chance is how HDKO:make_item_groups picks a member |

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `exchange_reward_group_item_pkey` | `(drop_group_id, member_number)` | repeated items stay possible (reading R2) |
| Foreign key | `exchange_reward_group_item_drop_group_id_fkey` | → `content.exchange_reward_group(drop_group_id)` `ON DELETE RESTRICT` | a member of a missing group is refused |
| Foreign key | `exchange_reward_group_item_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | a wrong item number is refused |
| Check | `exchange_reward_group_item_weight_check` | `weight > 0` | a member with weight 0 is removed instead |
| Check | `exchange_reward_group_item_amount_check` | `amount >= 1` | 0 would give nothing |
| Check | `exchange_reward_group_item_member_number_check` | `member_number >= 1` | positions count from 1 |
| Index | `exchange_reward_group_item_item_id_idx` | `(item_id)` | foreign key |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Weight per member, starting at 1 | The user enters chances by hand; equal weights are a neutral, visible start that the loader report flags as unreviewed | user answer round 1 |
| 2 | Members name items only, no `drop_group_id` | Rise pools contain no pools (0 nested references in the client data), so a member column for groups would never be used | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Real weights | Phase 4 | operator |

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Copy:** filled by `ro-import copy-drops` (`monster_drop_slot.md` 2f; copied columns and operator values listed there); asserted by `tools/ro-import/tests/drop_copy.rs`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
