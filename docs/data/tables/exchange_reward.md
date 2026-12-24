# `content.exchange_reward` — chest results with their weights (operator table, modelled on the Rise struct EXCHANGE_ITEM_GROUP)

Mapping: [`../mapping/exchange_reward.toml`](../mapping/exchange_reward.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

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
| SDK struct | `EXCHANGE_ITEM_GROUP` | member meanings | verified |
| Client code | RPC `Client_ExchangeItemRunResult(ResultCode, EXCHANGE_ITEM_GROUP)`, widget `WBP_ExchangeItem` (E-4) | one row is sent per opening; how the server stores its rows is not known | verified |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `item_box_drops` (box, item, rate, count) | the analogue of this table: one row per outcome, weights per 10,000, normalised by their actual sum | Rise adds zone, nation, level, flag, rune, expiry | guessed |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `exchange_reward_id` | `ID` | integer | Row number | — | — | no | verified |
| `required_item_id` | `RequiredID` | integer | Item that is opened or exchanged | — | — | no | guessed |
| `slot_number` | — | smallint | Position of the candidate within its opened item, from 1 | — | — | no | verified |
| `group_description` | `GroupDescription` | text | Free text | — | — | no | verified |
| `zone_id` | `ZoneID` | integer | Zone in which the row applies; 0 presumably = everywhere | — | — | no | guessed |
| `nation` | `Nation` | integer | Nation for which the row applies; 0 = ALL | — | Nation | no | verified |
| `level_minimum` | `LevelMin` | smallint | Lowest character level | — | — | no | verified |
| `level_maximum` | `LevelMax` | smallint | Highest character level | — | — | no | verified |
| `item_id` | `ItemId` | integer | Reward, if the row names an item | — | — | yes | verified |
| `drop_group_id` | `ItemId` | integer | Group from which one member is given, if the row names a group | — | — | yes | guessed |
| `item_duration` | `ItemDuration` | integer | Written to the Duration member of the created item; 0 = item default (client result window). NULL on a group candidate (member value applies) | unresolved | — | yes | verified |
| `item_count` | `ItemCount` | integer | Number of pieces of an item candidate. NULL on a group candidate: the member's own amount is given, as the client does (E-3) | — | — | yes | verified |
| `rune_type` | `RuinType` | integer | Presumably the rune roll of the item; 0 = none | — | — | no | guessed |
| `item_flag` | `ItemFlag` | smallint | Trade restriction of the created item | — | ItemFlag | no | verified |
| `item_expiration` | `ItemExpiration` | integer | 0 = never expires; below 10,000,000 = MINUTES after the item is received; from 10,000,000 on = Unix time in seconds (client tooltip, evidence E-8); it has no unit because the value is either minutes or a Unix time. NULL on a group candidate (member value applies) | — | — | yes | verified |
| `weight` | `Droprate` | integer | Weight of a weighted candidate: exactly one weighted candidate is given per opening, chosen in proportion to the weights. NULL = not a weighted candidate | unresolved | — | yes | guessed |
| `chance_basis_points` | — | integer | Independent chance of a percent candidate: 10000 = 100 %, 5000 = 50 %. NULL = not a percent candidate | basis_points | — | yes | guessed |
| `is_active` | `Status` | boolean | Whether the row is in use | — | — | no | guessed |
| `verified_on` | — | date | The day of the recording the chance was measured in. NULL = not measured by a recording: today every row (K239 (3)). A chance from research keeps NULL; its source stands in its data file | — | — | yes | verified |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `required_item_id` | RATE_INFO_EXCHANGE.ExchangeID is an item number; that RequiredID is the same is inferred from the name |
| `zone_id` | member name; 0 = every zone is the rule of RANK_REWARDS |
| `drop_group_id` | the pool rule is proven for RATE_INFO_EXCHANGE; that ItemId follows it is inferred |
| `rune_type` | member name only |
| `weight` | one result per opening is proven (E-4); that Droprate acts as a weight and its scale are inferred |
| `chance_basis_points` | server column (K55); HDKO:item_box_drops uses per-10000 rates; how it combines with weights is our design |
| `is_active` | SDK bool; meaning from the filter Status = 1 of EVENTGIFT_MANAGER |

### 2b. Source columns not imported

None.

### 2c. Copy step and workload

The command `ro-import copy-drops` (`monster_drop_slot.md` 2f: re-running, `--overwrite`, report) copies `exchange_reward_info`, in `id` order, one candidate per row (1,695):

| Column | Item row (`ItemID` > 100,000,000; 1,582 rows) | Group row (`ItemID` up to 100,000,000; 113 rows) |
|---|---|---|
| `exchange_reward_id` | source `id` | source `id` |
| `slot_number` | 1, 2, ... within the opened item, in `id` order | same |
| `required_item_id` | `ExchangeID` | `ExchangeID` |
| `group_description` | empty text | empty text |
| `zone_id`, `nation`, `level_minimum`, `level_maximum` | 0, 0 (ALL), 0, 255 | same |
| `item_id` / `drop_group_id` | `ItemID` / NULL | NULL / `ItemID` |
| `item_count` | `Amount` (1..1,000; never 0 in item rows) | NULL |
| `item_duration` | `Duration` | NULL |
| `item_expiration` | `ExpirationTime` | NULL |
| `rune_type`, `item_flag` | 0, 0 | 0, 0 |
| `weight`, `chance_basis_points` | 1, NULL (K294; before it NULL, 5,000, the K172 placeholder) | 1, NULL (K294; before it NULL, 5,000, the K172 placeholder) |
| `is_active` | true | true |

**The Christmas wing box (385159000, K243 (4)).** Its five candidates are weighted 35, 30, 20, 10 and 5 (1, 3, 7, 15 and 30 days), the publisher's chances; one is given per opening (`drops::official::chest_weight`; content 0161). Every other chest:

**Placeholder chance (K172, guessed).** Until Task 36 every candidate the copy inserts is a **percent candidate** with `chance_basis_points` 5,000 (`PLACEHOLDER_CHANCE_BASIS_POINTS`) and no weight. The chest roll (2d; `ro_game::loot::chest::roll_lots`) rolls each percent candidate on its own, 1..10,000 against its chance, so **every reward of a chest is given on half the openings**, independently of the others: the user's "everything at 50 %" (K172). A weighted placeholder could not express it: the weighted candidates give exactly one of them per opening, always, so each reward would get 1/n of the openings and a chest would never give nothing. The two columns are exclusive (`exchange_reward_chance_or_weight_check`), so the weight stays NULL. As for the monster slots, the placeholder reaches only rows the table lacks and never changes a value the table holds (`monster_drop_slot.md` 2f); Task 36 replaces it (gap G-P3-143).

**K294 (2026-12-23, user: "a chest always gives exactly one item").** The independent 50 % reading is dropped: every opening gives exactly one lot. A lot with a weight is drawn by its weight, a lot with a chance in basis points above 0 (the placeholder) as one equal-weight outcome (`ChestLot::opening_weight`), so each copied `RATE_INFO_EXCHANGE` row is one outcome of the client's wheel, as the RE live read of the Fortune Teller showed (`docs/phase-4/re-fortune-teller-exchange.md`). The copy now writes `weight` 1 and no chance for a new candidate (`ro_import::drops::seed`), and content 0183 turns every row that still holds the placeholder (no weight, 5,000, never measured) into the same; an operator's own value stays. An opening needs one free slot. The paragraph below describes the rule before K294.

**Consequence for large chests (before K294).** An opening first checks the room of the chest's largest reward set, one free inventory slot per percent candidate (`ro_game::loot::chest::largest_rewards`; Task 30 fix m-9), and the inventory has 32 slots. With every candidate a percent candidate, a chest with more candidates than the player's free slots is refused with no room and not consumed: build 2026-12-04 has 16 of its 48 chests above 31 candidates (the largest 221 and 211); the 32 others (at most 28 candidates) open and give about half their rewards. Task 36 decides the real mix of weighted and percent candidates.

**Why NULL on group rows (K33).** The client ignores `Amount`, `Duration` and `ExpirationTime` of a row that names a pool and adds every member with the member's own values (E-3; the exchange loader 0x145588C80 expands a pool row even when its `Amount` is below 1). 64 of the 113 group rows have `Amount` 0, in 10 chests (385053000, 385054000, 385055000, 385056000, 385058000, 385061000, 385062000, 385063000, 385064000, 385162000); the other 49 have 1, and all 113 have duration and expiry 0. Writing NULL keeps the client's meaning; the imported row in `exchange_reward_info` keeps the source value unchanged.

Groups: one per Rise pool (49 groups, group number = pool number), members in `id` order with amount, duration and expiry copied, weight 1. Identical candidates (reading R2 of `exchange_reward_info` 2c) may be merged by the operator.

### 2d. Opening a chest (design; guessed until observed, R-PROTO-10)

The operator (the user) enters the values (Task 36); until then every copied candidate holds the K294 equal weight 1 (before K294 the K172 placeholder chance, 2c), and a candidate the operator leaves without a chance is never given.

1. Candidates take part if they are active, match zone, nation and level, have a `chance_basis_points` or a `weight`, and, if they name a group, the group has at least one member. A lot that names an empty group never counts as filled.
2. If no candidate takes part, the opening is refused and the chest is not consumed; the result code is still to be observed (Phase 4).
3. Otherwise the chest is consumed, and:
   - every **percent candidate** rolls on its own and is given with probability `chance_basis_points` / 10000 (10000 = always, so "give everything" is possible);
   - if there are **weighted candidates**, exactly one of them is given, chosen in proportion to `weight` among the weighted candidates that take part (normalised by their sum, as HDKO:item_box_drops does);
   - a group candidate gives one member of `exchange_reward_group_item`, chosen by the member `weight`.
4. If only percent candidates exist and every roll fails, the player gets nothing and the chest is still consumed.
5. Whether the client can show more than one result per opening (`Client_ExchangeItemRunResult` carries one `EXCHANGE_ITEM_GROUP`) is open; until it is observed, a chest that mixes percent and weighted candidates may need one result message per given item.

The loader report `drop_coverage` (see `monster_drop_slot` 2e; `ro-import drop-coverage`) covers chests too, and lists per chest the sum of the weights of the active weighted candidates, the active percent candidates and all candidates.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `exchange_reward_pkey` | `(exchange_reward_id)` | source key |
| Unique | `exchange_reward_required_item_id_slot_number_key` | `(required_item_id, slot_number)` | one row per lot of an opened item |
| Foreign key | `exchange_reward_required_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | a wrong item number is refused |
| Foreign key | `exchange_reward_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | a wrong item number is refused |
| Foreign key | `exchange_reward_drop_group_id_fkey` | → `content.exchange_reward_group(drop_group_id)` `ON DELETE RESTRICT` | a candidate cannot name a missing group |
| Check | `exchange_reward_target_check` | `num_nonnulls(item_id, drop_group_id) = 1` | an item or a group |
| Check | `exchange_reward_level_minimum_check` | `level_minimum <= level_maximum` | an inverted range would never match |
| Check | `exchange_reward_item_attributes_check` | `(item_id IS NULL AND num_nonnulls(item_count, item_duration, item_expiration) = 0) OR (item_id IS NOT NULL AND num_nulls(item_count, item_duration, item_expiration) = 0)` | an item candidate carries all three of its own attributes, a group candidate none (its members do); strengthened by user decision K76 (2026-12-08): one missing attribute is refused |
| Check | `exchange_reward_item_count_check` | `item_count >= 1` (NULL passes) | an item candidate of 0 pieces would give nothing; the client hides such rows |
| Check | `exchange_reward_chance_or_weight_check` | `NOT (weight IS NOT NULL AND chance_basis_points IS NOT NULL)` | a candidate is either a percent or a weighted candidate |
| Check | `exchange_reward_weight_check` | `weight > 0` (NULL passes) | weight 0 is expressed by NULL |
| Check | `exchange_reward_chance_basis_points_check` | `chance_basis_points BETWEEN 1 AND 10000` (NULL passes) | 10000 = always given |
| Index | `exchange_reward_item_id_idx`, `exchange_reward_drop_group_id_idx` | one column each | foreign keys |
| Not a constraint | sum of `weight` per opened item | loader report `drop_coverage` | a sum over rows cannot be a CHECK, and the target sum is not proven |
| No foreign key | `zone_id` | 0 is not a zone | checked by the loader |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Item and group in two columns | The user's ruling (K56): `item_id` with a foreign key to the item and `drop_group_id` with a foreign key to the group, exactly one set; a pool number can never be read as an item number (K55). The imported display lists keep the mixed Rise column unchanged | K55, K56 |
| 2 | One row per slot, with `slot_number` | A chest or drop table has as many rows as lots. HDKO itself keeps both shapes: `item_exchanges` has five fixed slot columns, while its newer `item_box_drops` stores one row per outcome so that a 97-outcome box fits; one row per slot also allows foreign keys and checks per slot | HDKO schema; N-2 |
| 3 | Weight and percent in separate columns | The user wants percent chances on chests (K55: "100 % or 50 %"); Rise sends one weighted result per opening. Both readings stay expressible | K55; E-4 |
| 4 | Operator table modelled on the Rise struct, groups in the spirit of HDKO | User decision (round 1) | task-14e approval paper |
| 5 | `nation` is `integer` | Shared type of the contract (SDK uint8) | design contract |
| 6 | Copy values zone 0 and level 0..255 are neutral, not observed | They make the candidate apply everywhere; zone 0 = everywhere is guessed | guessed |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Scale of a weight, and must the weights of one chest add up to 10000? HDKO normalises by the actual sum (guessed). Some Rise rune tables add up to exactly 10000, others to 6300..8200 (E-13) | Phase 4 exchange | observation; until then the loader reports the sum |
| 2 | Which row wins when zone, nation and level leave several | Phase 4 exchange | observation |
| 3 | Can the client show several results per opening? | Phase 4 exchange | observation |

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Copy:** filled by `ro-import copy-drops` (`monster_drop_slot.md` 2f; copied columns and operator values listed there); asserted by `tools/ro-import/tests/drop_copy.rs`, every candidate with the K294 equal weight (`weight` 1, `chance_basis_points` NULL; before K294 the K172 placeholder).
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.
