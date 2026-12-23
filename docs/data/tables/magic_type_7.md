# `content.magic_type_7` — taunt and sleep on monsters (effect type 7)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE7; taunt and sleep on monsters` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 18 → 18 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE7` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE7.jsonl` from `tools/ro-ramtables` (Task 13b; 18 rows, 14 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE7.jsonl` has the same 18 rows and values | verified |
| SDK struct | `MAGIC_TYPE7` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `nIndex` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 30029282..30324729, 18 distinct |
| `name` | `strName` | text | Internal name, often with a wrong first letter in the source ("Tinding") | — | — | no | verified | RAM, kept as it is | 5 distinct |
| `note` | `strNote` | text | Internal note, same defect | — | — | no | verified | RAM, kept as it is | 6 distinct |
| `valid_group` | `byValidGroup` | integer | Unknown, always 0 | — | — | no | guessed | constant | always 0 |
| `nation_change` | `byNatoinChange` | integer | By its name a change of nation; always 0 | — | — | no | guessed | constant; source misspelled (N-23) | always 0 |
| `monster_id` | `shMonsterNum` | integer | By its name a monster number; always 0 | — | — | no | guessed | constant | always 0 |
| `target_change` | `byTargetChange` | integer | 1 = the monster attacks the caster (Taunt, Aggro), 2 = the monster sleeps (Sleep, Lullaby) | — | — | no | verified | all 18 descriptions; enum unresolved | 1..2, 2 distinct |
| `state_change` | `byStateChange` | integer | Unknown here, always 0 (compare `magic_type_9`) | — | — | no | guessed | constant | always 0 |
| `radius` | `byRadius` | integer | Effect radius: 0 for single-target skills, 1200..2400 for area skills | unresolved | — | no | verified | the non-zero rows are exactly those with `target_type` 10; length unit open | 0..2400, 4 distinct |
| `hit_rate` | `shHitrate` | integer | Success factor; always 100 | unresolved | — | no | guessed | constant | always 100 |
| `duration_seconds` | `shDuration` | integer | How long the monster is controlled | sec | — | no | verified | notes and descriptions of the sleep skills: "20 seconds" = 20, "60s" = 60 | 9..60, 6 distinct |
| `damage` | `shDamage` | integer | 10 on the taunt skills, 0 on the sleep skills | — | — | no | guessed | name only | 0..10, 2 distinct |
| `vision` | `byVisoin` | integer | By its name a sight range factor; always 100 | unresolved | — | no | guessed | constant; source misspelled (N-23) | always 100 |
| `required_item_id` | `nNeedItem` | integer | By its name an item requirement; always 0 | — | — | no | guessed | constant | always 0 |

### 2a. Guessed columns

`valid_group`, `nation_change`, `monster_id`, `state_change`, `hit_rate`, `damage`, `vision`, `required_item_id`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33).

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_7_pkey` | `(magic_id)` | 18 rows, 18 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | would hold today (0 violations of 18), left out because the sibling tables violate it and a client patch may too; the import reports violations |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_7` (Rise: `MAGIC_TYPE7`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: taunt and sleep on monsters; it is also the table comment | user, naming standard 5 |
| 2 | `nIndex` → `magic_id` | it is the skill number, 18 of 18 exist in `MAGIC` | data |
| 3 | `shMonsterNum` → `monster_id`, `byNatoinChange` → `nation_change`, `byVisoin` → `vision` | examples of N-8, N-9 and N-23 | naming standard |
| 4 | All integer columns are `integer` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | `damage` 10 on taunt skills: aggro amount or damage? | monster AI | observation |
| 2 | Texts and values differ for the second-job Taunt (10 s / 9) and Aggro (15 s / 12) | display only, the value is used | observation confirms |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (18 rows).
- **Sample row:** key `30029282` (plain 501053, "Sleeping Potion") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
