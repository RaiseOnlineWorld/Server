# `content.level_exp` — experience needed to finish each level

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14a |
| Table status | verified |
| Approval | 2026-12-07, K68 (`docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | 100 → 100 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `LEVEL_UP (Level INT, MaxExp CHAR (128))` | columns, no declared key | verified |
| Live RAM rows | `dump_ram_LEVEL_UP.jsonl` (100 rows, 2 keys) | row data | verified |
| SDK struct | `LEVEL_UP : TableRowBase` (`int32 Level`, `FString MaxExp`) | types | verified |

The sources agree.

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level` | `Level` | integer | character level | — | — | no | verified | 1..100 without gaps |
| `maximum_experience` | `MaxExp` | bigint | experience at which this level is complete; the experience counter restarts at each level | — | — | no | verified | decimal string, 30 .. 8787513576; 26 values exceed int32 |

That the counter restarts is supported by the captures: a level-57 character has 16994247 of 53177947, a level-82 character has 4133225673 of 5532899200. A running total over all levels would exceed both values.

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `level_exp_pkey` | `(level)` | 100 distinct values in 100 rows, no duplicates |
| Check | `level_exp_maximum_experience_check` | `maximum_experience > 0` | a level that needs no experience would make the level-up loop endless; smallest value is 30 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `maximum_experience` is `bigint`; the name is written out (K53) instead of `max_exp` | digits in a string column, above int32 | N-16, data |
| 2 | Level 86 needs less than level 85 (3543624531 < 7987211031). All 100 rows are imported exactly as Rise has them; no constraint demands growth | K33; user approval 2026-12-07 ("all 100"). It is the only drop in the table | RAM rows |
| 3 | The level cap is not read from this table | rows go to 100, but 85 is the highest level in 111 captured player states and the `maxLevel` of the two captured zones | captures |
| 4 | Re-import is an upsert by `level`, never delete-and-reload: `game.character.level` references the rows. A level missing in a new build stops the import if a character has it (spec §11.1.1) | references from `game` | spec §11.1.1 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Where is the current level cap (85) defined? | level-up above 85 (Phase 3) | server setting in Phase 3; verify with the zone settings of 14f |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `level = 50` → `maximum_experience = 8991124`.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
