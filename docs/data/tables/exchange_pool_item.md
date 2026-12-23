# `content.exchange_pool_item` — members of the reward pools of chests

Mapping: [`../mapping/exchange_pool_item.toml`](../mapping/exchange_pool_item.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 936 → 936 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `RATE_INFO_EXCHANGE_POOL` | declared columns and types | verified |
| Client memory | `dump_ram_RATE_INFO_EXCHANGE_POOL.jsonl` (936 rows) | row data | verified |
| SDK struct | `RATE_INFO_EXCHANGE_POOL` (no TableRowBase) | shape: no rate member | verified |
| Client code | `getExchangeDropRateInfoList` (E-3) | lookup, pools, display | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `exchange_pool_item_id` | `id` | integer | Row number of the client table | — | — | no | verified |
| `exchange_pool_id` | `PoolID` | integer | Pool number, referenced by `exchange_reward_info.item_or_pool_id` and `exchange_reward.exchange_pool_id` | — | — | no | verified |
| `item_id` | `ItemID` | integer | Full item number of the member | — | — | no | verified |
| `amount` | `Amount` | integer | Number of pieces | — | — | no | verified |
| `duration` | `Duration` | integer | Written to the Duration member of the created item (durability or charges, defined by the item); for equipment the client shows the item default instead | unresolved | — | no | verified |
| `expiration_time` | `ExpirationTime` | integer | 0 = never expires; below 10,000,000 = MINUTES after the item is received; from 10,000,000 on = Unix time in seconds (client tooltip, evidence E-8); it has no unit because the value is either minutes or a Unix time. 0 in all rows | — | — | no | verified |
| `server_id` | `ServerID` | text | "0" = every server, one number = that server, "1,3" = listed servers (client parser, evidence E-3). "0" in all rows | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

**Figures.** 49 pools; 18 are used by no exchange row. `Amount` is 1 in all rows.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `exchange_pool_item_pkey` | `(exchange_pool_item_id)` | 936 rows, 936 distinct ids. 6 (pool, item) pairs repeat with equal content; kept, because the repetition may be a weight |
| Foreign key | `exchange_pool_item_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | 0 of 936 rows violate it |
| Index | `exchange_pool_item_exchange_pool_id_idx` | `(exchange_pool_id)` | all members of a pool |
| Index | `exchange_pool_item_item_id_idx` | `(item_id)` | foreign key |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No weight column is added | Neither schema nor SDK has one. The weights live in the operator table `exchange_reward_group_item`, whose groups take their members from here | schema; SDK; user answer round 1 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is one member chosen per pool slot, and are all equally likely? | Phase 4 | observation; the operator table starts with equal weights (guessed) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** exchange_pool_item_id 1 equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
