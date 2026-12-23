# `content.item_change` — recipes that turn items into another item

Mapping: `docs/data/mapping/item_change.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14b |
| Table status | guessed (column `status`) |
| Approval | approved 2026-12-07 (K57, K58, K59; `docs/data/tables/_approvals.md`) |
| Extractor | none: plain JSONL, written into the snapshot by the permanent RAM table extraction tool (Task 13b), which reads a full client process dump on every client patch |
| Rows | 2681 → 2681 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `CHANGE_ITEM` | column names and declared types | verified |
| RAM rows | `dump_ram_CHANGE_ITEM.jsonl` (2681 rows, 51 keys), `ram-table-extraction` (memory dump of the client) | all rows | verified |
| SDK struct | `ChangeItemData : TableRowBase` | member names, offsets | verified |
| Client code | loader with the text `SELECT * FROM CHANGE_ITEM`; container at 0x14BEE4820 | which memory block is this table | verified |

**`live_ram_CHANGE_ITEM.jsonl` is not this table.** Its 51 raw slots are `BONUS_CLAMPLIMIT`: the loader that names `BONUS_CLAMPLIMIT` fills exactly that container, and the rows decode to `Id, Description, MinClamp, MaxClamp, MinClampPercent, MaxClampPercent` ("AllStat", -20, 20, 0, 0). It is not used here.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Figures, basis |
|---|---|---|---|---|---|---|---|---|
| `item_change_id` | `ID` | integer | recipe id, 1..2681 without gaps | — | — | no | verified | 1..2681, 2681 distinct |
| `description` | `Description` | text | name of the item; not a key | — | — | no | verified | 0 empty, longest 35 |
| `required_item_id1` | `RequiredID1` | integer | item_id of input 1; 0 = none | — | — | no | verified | 310190101..610061621, 2681 distinct |
| `required_item_id2` | `RequiredID2` | integer | item_id of input 2; 0 = none | — | — | no | verified | 371007000..490611107, 39 distinct |
| `required_item_id3` | `RequiredID3` | integer | item_id of input 3; 0 = none | — | — | no | verified | 0..490611107, 38 distinct, 2644 zero |
| `required_item_id4` | `RequiredID4` | integer | item_id of input 4; 0 = none | — | — | no | verified | 0..490611107, 10 distinct, 2644 zero |
| `required_item_id5` | `RequiredID5` | integer | item_id of input 5; 0 = none | — | — | no | verified | 0..379067000, 2 distinct, 2673 zero |
| `required_item_id6` | `RequiredID6` | integer | item_id of input 6; 0 = none (all rows) | — | — | no | verified | always 0 |
| `required_item_id7` | `RequiredID7` | integer | item_id of input 7; 0 = none (all rows) | — | — | no | verified | always 0 |
| `required_item_id8` | `RequiredID8` | integer | item_id of input 8; 0 = none (all rows) | — | — | no | verified | always 0 |
| `required_item_id9` | `RequiredID9` | integer | item_id of input 9; 0 = none (all rows) | — | — | no | verified | always 0 |
| `required_item_id10` | `RequiredID10` | integer | item_id of input 10; 0 = none (all rows) | — | — | no | verified | always 0 |
| `required_item_count1` | `RequiredCount1` | integer | count of input 1 | — | — | no | verified | always 1 |
| `required_item_count2` | `RequiredCount2` | integer | count of input 2 | — | — | no | verified | always 1 |
| `required_item_count3` | `RequiredCount3` | integer | count of input 3 | — | — | no | verified | 0..1, 2 distinct, 2644 zero |
| `required_item_count4` | `RequiredCount4` | integer | count of input 4 | — | — | no | verified | 0..1, 2 distinct, 2644 zero |
| `required_item_count5` | `RequiredCount5` | integer | count of input 5 | — | — | no | verified | 0..1, 2 distinct, 2673 zero |
| `required_item_count6` | `RequiredCount6` | integer | count of input 6 | — | — | no | verified | always 0 |
| `required_item_count7` | `RequiredCount7` | integer | count of input 7 | — | — | no | verified | always 0 |
| `required_item_count8` | `RequiredCount8` | integer | count of input 8 | — | — | no | verified | always 0 |
| `required_item_count9` | `RequiredCount9` | integer | count of input 9 | — | — | no | verified | always 0 |
| `required_item_count10` | `RequiredCount10` | integer | count of input 10 | — | — | no | verified | always 0 |
| `zone_id` | `ZoneID` | integer | zone restriction; 0 = none (all rows) | — | — | no | verified | always 0 |
| `nation` | `Nation` | integer | nation restriction; 0 = all (all rows) | — | Nation | no | verified | always 0 |
| `minimum_level` | `LevelMin` | integer | minimum level; 0 = none (all rows) | — | — | no | verified | always 0 |
| `maximum_level` | `LevelMax` | integer | maximum level; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id1` | `GiveItem1` | integer | item_id of output 1; 0 = none | — | — | no | verified | 310311101..610011621, 681 distinct |
| `given_item_id2` | `GiveItem2` | integer | item_id of output 2; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id3` | `GiveItem3` | integer | item_id of output 3; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id4` | `GiveItem4` | integer | item_id of output 4; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id5` | `GiveItem5` | integer | item_id of output 5; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id6` | `GiveItem6` | integer | item_id of output 6; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id7` | `GiveItem7` | integer | item_id of output 7; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id8` | `GiveItem8` | integer | item_id of output 8; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id9` | `GiveItem9` | integer | item_id of output 9; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_id10` | `GiveItem10` | integer | item_id of output 10; 0 = none (all rows) | — | — | no | verified | always 0 |
| `given_item_count1` | `GiveItemCount1` | integer | count of output 1 | — | — | no | verified | always 1 |
| `given_item_count2` | `GiveItemCount2` | integer | count of output 2 | — | — | no | verified | always 0 |
| `given_item_count3` | `GiveItemCount3` | integer | count of output 3 | — | — | no | verified | always 0 |
| `given_item_count4` | `GiveItemCount4` | integer | count of output 4 | — | — | no | verified | always 0 |
| `given_item_count5` | `GiveItemCount5` | integer | count of output 5 | — | — | no | verified | always 0 |
| `given_item_count6` | `GiveItemCount6` | integer | count of output 6 | — | — | no | verified | always 0 |
| `given_item_count7` | `GiveItemCount7` | integer | count of output 7 | — | — | no | verified | always 0 |
| `given_item_count8` | `GiveItemCount8` | integer | count of output 8 | — | — | no | verified | always 0 |
| `given_item_count9` | `GiveItemCount9` | integer | count of output 9 | — | — | no | verified | always 0 |
| `given_item_count10` | `GiveItemCount10` | integer | count of output 10 | — | — | no | verified | always 0 |
| `rate` | `Rate` | integer | success chance; 10000 (2500 rows), 2500 (144), 1500 (37) | unresolved | — | no | verified | 1500..10000, 3 distinct |
| `bonus_rate` | `BonusRate` | integer | added to rate by a bonus; 0 in all rows | unresolved | — | no | verified | always 0 |
| `status` | `Status` | integer | 1 = normal recipe, 2 = recipe with Scroll of Supremacy | — | — | no | guessed | 1..2, 2 distinct. status 2 is exactly the 144 rows with required_item_id2 = 379265000 and a recover item; that 0 would mean switched off is not shown |
| `recover_item_id` | `RecoverItemNum` | integer | item given back when the change fails; 0 = none. In all 144 rows it is required_item_id1 | — | — | no | verified | 0..330690270, 145 distinct, 2537 zero |
| `recover_item_count` | `RecoverItemCount` | integer | count of recover_item_id | — | — | no | verified | 0..1, 2 distinct, 2537 zero |

### 2a. Guessed and observed columns

| Column | Status | Why |
|---|---|---|
| `status` | guessed | status 2 is exactly the 144 rows with required_item_id2 = 379265000 and a recover item; that 0 would mean switched off is not shown |

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_change_pkey` | `(item_change_id)` | primary key in the schema; ids 1..2681 without a gap |
| Foreign key | none |  | unused inputs and outputs are 0, which is no item; the source value is kept (K33). The group test checks instead that every non-zero id exists in `content.item` (today all do) |

## 4. Decisions

The planned extractor `change_item_slot` is not needed: container, member names and offsets come from the client. Checks that could have refuted the layout and did not: the element count in the container equals the rows read, the map key equals `ID`, the ids have no gap, all item ids exist, and counts are 1 exactly where an id is set.

What the rows are: 2500 recipes turn a Celestial Anklet with four attributes into one with three, using an Orb of Purification (`rate` 10000). 37 recipes turn ancient jewelry and bars into normal jewelry (1500). 144 recipes raise jewelry to Supreme with a Scroll of Supremacy (2500) and name an item to recover.

**Repeated groups** (kept as columns): 10 x required id and count, 10 x given id and count. At most 5 inputs and 1 output are used.

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The 40 slot columns stay columns | wide tables stay faithful to the source | K33 |
| 2 | 0 stays 0, not NULL | the source has no NULL in RAM | K33 |
| 3 | `RecoverItemNum` → `recover_item_id` | id of an item | N-9 |

`COMMENT` on every column: `Rise: <original>`, plus unit and enum (N-24).

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of `rate` and `bonus_rate` (10000 looks like 100 %). Coded as ten-thousandths, `guessed` (Task 11c) | nothing: registered | observation; the rows with 10000 should never fail |
| 2 | Meaning of `status` 1 and 2; that the recover item is returned on failure follows from its name only | item change (Phase 4) | client code that reads it, observation |
| 3 | ~~The same input occurs up to three times (ancient jewelry): separate items or one stack?~~ **Closed** (Task 11c): the window sends one slot per piece; the server takes separate items, or one slot several times when its stack holds the pieces | nothing | — |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `item_change_id = 2538` (Warlord Earring + Scroll of Supremacy → Supreme Warlord Earring, rate 2500)
- **Mapping vs migration:** the mapping's columns and types equal `information_schema.columns`.
- **Enum values:** every value of `nation` exists in the enum.
- **Done in the design step (throwaway validator, all rows and columns):** coverage, types, ranges, key uniqueness and enum values pass.
