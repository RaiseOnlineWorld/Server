# `content.monster_drop_pool_item` — members of the drop pools of monsters

Mapping: [`../mapping/monster_drop_pool_item.toml`](../mapping/monster_drop_pool_item.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 2,949 → 2,949 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `RATE_INFO_MONSTER_POOL` | declared columns and types | verified |
| Client memory | `dump_ram_RATE_INFO_MONSTER_POOL.jsonl` (2,949 rows) | row data | verified |
| SDK struct | `RATE_INFO_MONSTER_POOL` (no TableRowBase) | shape: no rate member | verified |
| Client code | `getMonsterRateInfoList` (E-3) | lookup, pools, display | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `monster_drop_pool_item_id` | `id` | integer | Row number of the client table | — | — | no | verified |
| `monster_drop_pool_id` | `PoolID` | integer | Pool number, referenced by `monster_drop_info.item_or_pool_id` and `monster_drop_slot.monster_drop_pool_id` | — | — | no | verified |
| `item_id` | `ItemID` | integer | Full item number of the member | — | — | no | verified |
| `amount` | `Amount` | integer | Number of pieces | — | — | no | verified |
| `duration` | `Duration` | integer | Written to the Duration member of the created item (durability or charges, defined by the item); for equipment the client shows the item default instead | unresolved | — | no | verified |
| `expiration_time` | `ExpirationTime` | integer | 0 = never expires; below 10,000,000 = MINUTES after the item is received; from 10,000,000 on = Unix time in seconds (client tooltip, evidence E-8); it has no unit because the value is either minutes or a Unix time. 0 in all rows | — | — | no | verified |
| `server_id` | `ServerID` | text | "0" = every server, one number = that server, "1,3" = listed servers (client parser, evidence E-3). "0" in all rows | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

**Figures.** 188 pools with 1 to many members; 49 pools are used by no monster row. No pool contains another pool.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `monster_drop_pool_item_pkey` | `(monster_drop_pool_item_id)` | 2,949 rows, 2,949 distinct ids. (pool, item) repeats: pools 33001 and 33002 list one Arcstone item 23 and 33 times with different `Duration` |
| Foreign key | `monster_drop_pool_item_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | 0 of 2,949 rows violate it. Item 136160041 (pool 7008) lies in ITEMEXT_4 while its ITEMBASE row names ext 8, so the client cannot show it |
| Index | `monster_drop_pool_item_monster_drop_pool_id_idx` | `(monster_drop_pool_id)` | all members of a pool |
| Index | `monster_drop_pool_item_item_id_idx` | `(item_id)` | foreign key |

No checks on values: an import must not fail because a newer client adds a value (N-19).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No weight column is added | Neither schema nor SDK has one. The weights live in the operator table `monster_drop_group_item`, whose groups take their members from here | schema; SDK; user answer round 1 |
| 2 | No parent table for pools | Rise has none and a pool has no properties of its own | schema |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is one member chosen per pool slot, and are all equally likely? | Phase 4 | observation; the operator table starts with equal weights (guessed) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** monster_drop_pool_item_id 1 equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
