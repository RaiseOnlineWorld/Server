# `content.exchange_reward_info` — what the client shows as possible content of a chest (no chances)

Mapping: [`../mapping/exchange_reward_info.toml`](../mapping/exchange_reward_info.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 1,695 → 1,695 (repeated rows are kept) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `RATE_INFO_EXCHANGE` | declared columns and types | verified |
| Client memory | `dump_ram_RATE_INFO_EXCHANGE.jsonl` (1,695 rows) | row data | verified |
| SDK struct | `RATE_INFO_EXCHANGE` (no TableRowBase) | shape: no rate member | verified |
| Client code | `getExchangeDropRateInfoList`, widgets `WBP_DropList`, `WBP_ExchangeItem` (E-3, E-4) | lookup, pools, display | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `exchange_reward_info_id` | `id` | integer | Row number of the client table | — | — | no | verified |
| `exchange_item_id` | `ExchangeID` | integer | Item that is opened or exchanged (chest, crystal, dust) | — | — | no | verified |
| `item_or_pool_id` | `ItemID` | integer | Above 100,000,000: an item number. Up to 100,000,000: a pool, `exchange_pool_item.exchange_pool_id` | — | — | no | verified |
| `amount` | `Amount` | integer | Direct item: number of pieces; 0 would hide it. Pool: not used (0 in 64 rows, all pools) | — | — | no | verified |
| `duration` | `Duration` | integer | Direct item: written to the Duration member of the created item (durability or charges, defined by the item); for equipment the client shows the item default instead | unresolved | — | no | verified |
| `expiration_time` | `ExpirationTime` | integer | Direct item: 0 = never expires; below 10,000,000 = MINUTES after the item is received; from 10,000,000 on = Unix time in seconds (client tooltip, evidence E-8); it has no unit because the value is either minutes or a Unix time | — | — | no | verified |
| `server_id` | `ServerID` | text | "0" = every server, one number = that server, "1,3" = listed servers (client parser, evidence E-3). "0" in all rows | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

### 2c. Repeated rows: readings for chests

One opening gives exactly one result, so a repeated row cannot mean a second, separately rolled slot (reading R1 of `monster_drop_info` does not apply).

| Reading | What a repeated row would mean | How the operator expresses it |
|---|---|---|
| R2 weight | the item is more likely to be chosen | a higher `exchange_reward.weight` of one candidate, or two candidates |
| R3 hidden columns | the rows differ in a column the client does not keep (flag, rune type, chance) | separate candidates, each with its own values |

Within a group, the member's `weight` plays the same role.

**Counts.** 61 (chest, item) pairs repeat with 133 extra rows. 21 of them are equal in everything but `id`; the others differ in amount, duration or expiry, for example chest 385151000 lists Mega health potion and Mega mana potion at 10 amounts each (100, 150, 175, 200, 250, 275, 300, 325, 400, 500).

**Most likely here:** R2 or R3. One opening gives exactly one result: the server answers with one `EXCHANGE_ITEM_GROUP` row, which carries its own `Droprate`. Rows with different amounts are separate candidates; identical rows are either a weight or candidates that differ in a hidden column (flag, rune type, chance). Each row becomes one candidate in `exchange_reward`; identical candidates can be merged by giving one of them the sum of the weights.

**Figures.** 48 chests and materials, 2 to 221 rows each.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `exchange_reward_info_pkey` | `(exchange_reward_info_id)` | 1,695 rows, 1,695 distinct ids. (exchange item, item) repeats in 61 pairs (133 extra rows), mostly with another amount or expiry; 21 extra rows are equal in everything but `id` |
| Foreign key | `exchange_reward_info_exchange_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | 0 of 1,695 rows violate it (48 distinct items) |
| Index | `exchange_reward_info_exchange_item_id_idx` | `(exchange_item_id)` | content of one chest |
| Index | `exchange_reward_info_item_or_pool_id_idx` | `(item_or_pool_id)` | "which chest contains this item" |

No checks on values: an import must not fail because a newer client adds a value (N-19).

`item_or_pool_id`: no foreign key (two meanings). Group test instead: 1,582 of 1,582 direct items exist in ITEMEXT, 113 of 113 pool references resolve.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | This table does not drive chest results | No chance column. The server sends the won row as `EXCHANGE_ITEM_GROUP`; the client uses this table only for the preview and the rolling animation. Results are driven by `exchange_reward` and `exchange_reward_group(_item)`, which take their item lists from here | E-4; user answer round 1 |
| 2 | Repeated rows are kept, primary key = `id` | The repetition may carry meaning (2c) | data; E-4 |
| 3 | `ExchangeID` → `exchange_item_id` | The client looks the rows up with the item number of the chest; all 48 values are items | E-3; data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Chances (weights) of the candidates | Phase 4 exchange | entered by the operator in `exchange_reward` |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** exchange_reward_info_id 2 equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
