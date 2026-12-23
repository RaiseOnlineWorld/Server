# `content.magic_type_9` — invisibility and detection of invisible players (effect type 9)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE9; invisibility and detection of invisible players` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 17 → 17 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE9` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE9.jsonl` from `tools/ro-ramtables` (Task 13b; 17 rows, 14 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE9.jsonl` has the same 17 rows and values | verified |
| SDK struct | `MAGIC_TYPE9` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 30075636..30326773, 17 distinct |
| `name` | `Name` | text | Internal name, mostly "x" | — | — | no | verified | RAM | 3 distinct |
| `description` | `Description` | text | Internal text, mostly "x" | — | — | no | verified | RAM | 2 distinct |
| `valid_group` | `ValidGroup` | integer | Unknown, always 0 | — | — | no | guessed | constant | always 0 |
| `nation_change` | `NationChange` | integer | By its name a change of nation; always 0 | — | — | no | guessed | constant | always 0 |
| `monster_id` | `MonsterNum` | integer | By its name a monster number; always 0 | — | — | no | guessed | constant | always 0 |
| `target_change` | `TargetChange` | integer | 1 on the invisibility skills, 2 on the detection skills | — | — | no | guessed | grouping only | 1..2, 2 distinct |
| `state_change` | `StateChange` | integer | 1 = invisible until moving (Vanish), 2 = invisible until attacking (Camouflage), 4 = the party sees invisible enemies (Sharp Eye), 5 = party invisible (Invisible Curtain) | — | — | no | verified | descriptions of the 17 skills; enum unresolved | 1..5, 4 distinct |
| `radius` | `Radius` | integer | 25 on Sharp Eye, 2500 on Invisible Curtain, else 0 | unresolved | — | no | guessed | the two skills use different units or meanings | 0..2500, 3 distinct |
| `hit_rate` | `Hitrate` | integer | Success factor; always 100 | unresolved | — | no | guessed | constant | always 100 |
| `duration_seconds` | `Duration` | integer | How long the state lasts | sec | — | no | verified | 10 of 11 descriptions name this number of seconds | 5..80, 5 distinct |
| `additional_damage` | `AddDamage` | integer | Always 0 | — | — | no | guessed | constant | always 0 |
| `vision` | `Vision` | integer | By its name a sight range factor; 125 on Camouflage, else 100 | unresolved | — | no | guessed | value only | 100..125, 2 distinct |
| `required_item_id` | `NeedItem` | integer | By its name an item requirement; always 0 | — | — | no | guessed | constant | always 0 |

### 2a. Guessed columns

`valid_group`, `nation_change`, `monster_id`, `target_change`, `radius`, `hit_rate`, `additional_damage`, `vision`, `required_item_id`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33).

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_9_pkey` | `(magic_id)` | 17 rows, 17 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | would hold today (0 violations of 17), left out because the sibling tables violate it and a client patch may too; the import reports violations |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_9` (Rise: `MAGIC_TYPE9`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: invisibility and detection of invisible players; it is also the table comment | user, naming standard 5 |
| 2 | `MonsterNum` → `monster_id` | N-9 | naming standard |
| 3 | All integer columns are `integer` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Stealth Potion: text 15 s, value 30 | display only, the value is used | observation confirms |
| 2 | `vision` 125 on Camouflage | detection range | observation |
| 3 | Detection `radius` 25: metres? | Sharp Eye | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (17 rows).
- **Sample row:** key `30075636` (plain 490027, "Stealth Potion") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
