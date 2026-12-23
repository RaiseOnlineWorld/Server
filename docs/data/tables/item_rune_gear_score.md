# `content.item_rune_gear_score` — gear score that runes add, per rune type, item quality and class

Mapping: `docs/data/mapping/item_rune_gear_score.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14b |
| Table status | verified |
| Approval | approved 2026-12-07 (K57, K58, K59; `docs/data/tables/_approvals.md`) |
| Extractor | none: plain JSONL, written into the snapshot by the permanent RAM table extraction tool (Task 13b), which reads a full client process dump on every client patch |
| Rows | 273 → 273 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `ITEM_RUNEGEARSCORE` | column names and declared types | verified |
| RAM rows | `dump_ram_ITEM_RUNEGEARSCORE.jsonl` (273 rows, 8 keys), `ram-table-extraction` (memory dump of the client) | all rows the client keeps | verified |
| SDK struct | `RuneGearScoreDB` | member names, offsets | verified |
| Client code | loader with `SELECT * FROM ITEM_RUNEGEARSCORE ORDER BY ItemClass ASC`; 11 arrays from 0x14C485DF0 for the accepted quality classes 1, 2, 3, 5, 33, 34/37/40, 35, 36, 38, 39, 41; 7 of them filled | which memory is this table | verified |
| Enum | `ERuinType`, `EItemClassQuality` | discrete values | verified |

**`live_ram_ITEM_RUNEGEARSCORE.jsonl` is not this table.** Its 10 raw slots are `RANK_REWARDS`, read with a wrong element size. It is not used here.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Figures, basis |
|---|---|---|---|---|---|---|---|---|
| `item_rune_gear_score_id` | `Id` | integer | row id, 0..272 without gaps | — | — | no | verified | 0..272, 273 distinct, 1 zero |
| `description` | `Description` | text | rune type and quality as text, e.g. ACBONUS_COMMON | — | — | no | verified | 0 empty, longest 37 |
| `rune_type` | `RuneType` | integer | rune bonus type | — | ERuinType | no | verified | 0..38, 39 distinct, 7 zero |
| `item_class` | `ItemClass` | integer | quality class of the item that holds the rune; the client loads only 1, 2, 3, 5 and 33..41 | — | EItemClassQuality | no | verified | 1..35, 7 distinct |
| `warrior_gear_score_multiplier` | `WarriorGearScoreMultiplier` | real | gear score per point of rune value for a warrior | — | — | no | verified | 0..5, 13 distinct, 80 zero |
| `rogue_gear_score_multiplier` | `RogueGearScoreMultiplier` | real | gear score per point of rune value for a rogue | — | — | no | verified | 0..5, 13 distinct, 81 zero |
| `mage_gear_score_multiplier` | `MageGearScoreMultiplier` | real | gear score per point of rune value for a mage | — | — | no | verified | 0..5, 12 distinct, 81 zero |
| `priest_gear_score_multiplier` | `PriestGearScoreMultiplier` | real | gear score per point of rune value for a priest | — | — | no | verified | 0..5, 12 distinct, 81 zero |

### 2a. Guessed and observed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_rune_gear_score_pkey` | `(item_rune_gear_score_id)` | primary key in the schema; ids 0..272 without a gap |
| Unique | `item_rune_gear_score_rune_type_item_class_key` | `(rune_type, item_class)` | the lookup key; 273 distinct pairs = 39 rune types x 7 quality classes |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Multipliers are `real` | declared `REAL`; the client keeps 32-bit floats, written as the shortest decimal (0.037) | `_format.md` 6 |
| 2 | No column for a fifth class | the source has four | K33 |
| 3 | The planned extractor `rune_gear_score_slot` is not needed | the rows come decoded from the extraction tool | section 1 |

Check against a wrong layout: the text in `description` names the same rune type and quality as the two numbers (`ACBONUS_COMMON` = 2, 1).

`COMMENT` on every column: `Rise: <original>`, plus unit and enum (N-24).

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Completeness: the loader keeps only rows whose `item_class` is 1, 2, 3, 5 or 33..41 (34, 37 and 40 share one array) and logs "Invalid Item Class Id" for others. All 11 arrays were read, 7 hold rows (classes 1, 2, 3, 5, 33, 34, 35; the shared array holds only 34). Rows of other classes in the client database, and rows of 36..41, cannot be ruled out or in; legendary, mythic and ancient items have no row here | gear score (Phase 4) | observation of the gear score of such an item; decrypted client database |
| 2 | ~~The exact formula (rounding, which class a Kurian uses)~~ **`trunc((f32) value × multiplier)` per rune**, the multiplier of the class category 1 … 4; no other category scores (client `0x14574E8F0`, Phase 4 Task 12) | – | closed |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `item_rune_gear_score_id = 2` (ACBONUS_COMMON, 0.5 for all classes)
- **Mapping vs migration:** the mapping's columns and types equal `information_schema.columns`.
- **Enum values:** every value of `rune_type` and `item_class` exists in the enum.
- **Done in the design step (throwaway validator, all rows and columns):** coverage, types, ranges, key uniqueness and enum values pass.
