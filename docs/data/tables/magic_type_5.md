# `content.magic_type_5` — removing bad states and resurrection (effect type 5)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE5; removing bad states and resurrection` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 26 → 26 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE5` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE5.jsonl` from `tools/ro-ramtables` (Task 13b; 26 rows, 4 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE5.jsonl` has the same 26 rows and values | verified |
| SDK struct | `MAGIC_TYPE5` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 29951295..30326719, 26 distinct |
| `recover_type` | `Type` | integer | 3 = resurrect another player, 4 = resurrection scroll, 7 = remove negative effects; 5 only on a row without a skill | — | — | no | verified | descriptions of all 25 skills; enum unresolved | 3..7, 4 distinct |
| `experience_recovery_percent` | `ExpRecover` | integer | Percent of the lost experience that is given back | percent_x1 | — | no | verified | "50% experience loss" = 50, "25% experience loss" = 75, "no penalty" = 99 | 0..99, 4 distinct |
| `required_stone_count` | `NeedStone` | integer | Number of the item `required_item_id` (379006000 Resurrection Cube) that is used up | — | — | no | guessed | column name; 4 or 30 on the 8 resurrection skills, 1 on the row without a skill. The client's accept of a revive offer (`RegeneWaitAcceptSkill`) reads `NeedStone` and `UseItem` and robs the stones from the dead player's bag (peer RE `docs/phase-3/task-31-skill-revive.md`, follow-up 1); loaded and consumed at the accept since Task 31 fix round 2 | 0..30, 4 distinct |

### 2a. Guessed columns

`required_stone_count`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33).

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_5_pkey` | `(magic_id)` | 26 rows, 26 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | 1 of 26 rows have no skill, so a constraint would reject official data; the import reports them (plain 320133) |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_5` (Rise: `MAGIC_TYPE5`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: removing bad states and resurrection; it is also the table comment | user, naming standard 5 |
| 2 | `ExpRecover` → `experience_recovery_percent`, `unit = percent_x1` | proven percent; fully written words (user decision) | descriptions |
| 3 | All integer columns are `integer` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Exact experience rule: share of the loss or of the level | resurrection | observation |
| 2 | Which effects "negative effects" include | Dispel | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (26 rows).
- **Sample row:** key `29951295` (plain 300512, "Dispelling Aura") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
