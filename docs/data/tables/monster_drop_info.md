# `content.monster_drop_info` — what the client shows as obtainable from a monster (no chances)

Mapping: [`../mapping/monster_drop_info.toml`](../mapping/monster_drop_info.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 3,706 → 3,706 (repeated rows are kept) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `RATE_INFO_MONSTER` | declared columns and types | verified |
| Client memory | `dump_ram_RATE_INFO_MONSTER.jsonl` (3,706 rows) | row data | verified |
| SDK struct | `RATE_INFO_MONSTER` (no TableRowBase) | shape: no rate member | verified |
| Client code | `getMonsterRateInfoList`, widget `WBP_DropList` (E-3, E-4) | lookup, pools, display | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `monster_drop_info_id` | `id` | integer | Row number of the client table | — | — | no | verified |
| `npc_id` | `MonsterID` | integer | Monster that can drop the item (MonsterInfoDb row key) | — | — | no | verified |
| `item_or_pool_id` | `ItemID` | integer | Above 100,000,000: an item number. Up to 100,000,000: a pool, `monster_drop_pool_item.monster_drop_pool_id`; every member of the pool can drop | — | — | no | verified |
| `amount` | `Amount` | integer | Direct item: number of pieces (1 in all 488 rows). Pool: not used by the client except that 0 hides the row; 141 rows hold 50..5000 (open question 2) | — | — | no | verified |
| `duration` | `Duration` | integer | Direct item: written to the Duration member of the created item (durability or charges, defined by the item); for equipment the client shows the item default instead. 1 in all rows; 0 would hide the row | unresolved | — | no | verified |
| `expiration_time` | `ExpirationTime` | integer | Direct item: 0 = never expires; below 10,000,000 = MINUTES after the item is received; from 10,000,000 on = Unix time in seconds (client tooltip, evidence E-8); it has no unit because the value is either minutes or a Unix time. 0 in all direct rows; 1 in exactly the 141 pool rows of question 2 | — | — | no | verified |
| `server_id` | `ServerID` | text | "0" = every server, one number = that server, "1,3" = listed servers (client parser, evidence E-3). "0" in all rows | — | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

None.

### 2c. Repeated rows: three readings

| Reading | What a repeated row would mean | How the operator expresses it |
|---|---|---|
| R1 separate slots | each row is a slot rolled on its own; a repeated item can drop twice | several `monster_drop_slot` rows naming the same item or group |
| R2 weight | one of N candidates is chosen; a repeated item is more likely | a higher `weight` of one group member, or two members |
| R3 hidden columns | the rows differ in a column the client does not keep (chance, rune type, flag) | separate slots or members, each with its own values |

**Counts.** 18 (monster, item) pairs repeat with 25 extra rows, equal in everything but `id`, always consecutive (monster 55001: Wolf Hide 3 times, Meat twice). The client removes duplicates before display, so they do not serve the display.

**Most likely here:** R1 or R3. The Rise drop struct `KMONSTERITEMTABLE` is a list of slots with their own `sPercent` and `RuinType`; both are missing from this table, so two slots with the same item but different chances would look exactly like this (guessed). The rows are kept, and the copy into `monster_drop_slot` makes one slot per row; the operator can merge them.

**Figures.** 754 monsters, 1..10 rows each (most have 5). 3,218 pool rows use 142 pools.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `monster_drop_info_pkey` | `(monster_drop_info_id)` | 3,706 rows, 3,706 distinct ids. (npc, item) is NOT unique: 18 pairs repeat with 25 extra rows, equal in everything but `id` |
| Foreign key | `monster_drop_info_npc_id_fkey` | → `content.npc_template(npc_id)` (14f) `ON DELETE RESTRICT` | 0 of 3,706 rows violate it: all 754 monsters are MonsterInfoDb row keys (key settled as `npc_id`, K62); created by the cross-group migration content 0011 (ruling P64); ro-import writes npc_template first (one linked group) |
| Index | `monster_drop_info_npc_id_idx` | `(npc_id)` | all drops of one monster |
| Index | `monster_drop_info_item_or_pool_id_idx` | `(item_or_pool_id)` | "who drops this item" |

No checks on values: an import must not fail because a newer client adds a value (N-19).

`item_or_pool_id` has two meanings, so no foreign key. Group test instead: 488 of 488 direct items exist in ITEMEXT; 3,213 of 3,218 pool references resolve; 5 rows name the missing pools 11008, 11011, 55006 (the client shows nothing for them).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | This table does not drive drops | It has no chance column in the schema or the SDK; the client uses it only for the "obtainable items" window. Drops are driven by the operator tables `monster_drop_table`, `monster_drop_slot`, `monster_drop_group(_item)`, which take their item lists from here | E-4; user answer round 1 |
| 2 | Repeated rows are kept, primary key = `id` | The repetition may carry meaning (2c); collapsing it would lose a slot | data; E-4 |
| 3 | `item_or_pool_id` instead of `item_id` | The shared name `item_id` promises a foreign key to an item; 3,218 of 3,706 rows hold a pool | data; E-3 |
| 4 | `server_id` is `text`, not `bigint` (N-16 d) | The client accepts lists such as "1,3" | E-3 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Chance of every slot | Phase 4 drops | not in the client; entered by the operator in `monster_drop_slot` (user answer round 1) |
| 2 | 141 pool rows (ids 3539..3679) hold `Amount` 50, 200, 500, 700, 2000 or 5000 together with `ExpirationTime` 1; every other row holds 1 and 0. The client ignores both for pools. They look like real chances per 10,000 that slipped into the wrong column (the same pools carry 50..700 on ordinary monsters and up to 5000 on Spine Blight and the portals). Not proven, not used | first values for `monster_drop_slot` | observe pool 9292 (upgrade scrolls: 500, 700, 5000) on the official server |
| 3 | Is the list complete? The server may drop items the client does not show | Phase 4 | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** monster_drop_info_id 2276 equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
