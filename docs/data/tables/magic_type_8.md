# `content.magic_type_8` — teleport, recall, swap and blink (effect type 8)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE8; teleport, recall, swap and blink` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 33 → 33 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE8` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE8.jsonl` from `tools/ro-ramtables` (Task 13b; 33 rows, 8 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE8.jsonl` has the same 33 rows and values | verified |
| SDK struct | `MAGIC_TYPE8` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 29960744..30326358, 33 distinct |
| `name` | `Name` | text | Internal name, often with a wrong first letter in the source ("Tate") | — | — | no | verified | RAM, kept as it is | 9 distinct |
| `description` | `Description` | text | Internal text, same defect | — | — | no | verified | RAM, kept as it is | 8 distinct |
| `target` | `Target` | integer | Unknown, always 1 | — | — | no | guessed | constant | always 1 |
| `radius` | `Radius` | integer | Distance of the warp: 20 = "20m forward"; 10000 and 50008 on the "any distance" skills | unresolved | — | no | verified | description of Blink (plain 310007), so metres there | 20..50008, 5 distinct |
| `warp_type` | `WarpType` | integer | Kind of warp, see 4.2 | — | — | no | verified | derived per value from skill descriptions in the same data; enum unresolved | 1..59, 9 distinct |
| `experience_recovery` | `ExpRecover` | integer | Always 0 | unresolved | — | no | guessed | constant | always 0 |
| `knockback_distance` | `KickDistance` | integer | By its name a knock-back distance; always 0 | unresolved | — | no | guessed | constant | always 0 |

### 2a. Guessed columns

`target`, `experience_recovery`, `knockback_distance`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33).

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_8_pkey` | `(magic_id)` | 33 rows, 33 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | would hold today (0 violations of 33), left out because the sibling tables violate it and a client patch may too; the import reports violations |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

## 4. Decisions

### 4.1 Decision list

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_8` (Rise: `MAGIC_TYPE8`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: teleport, recall, swap and blink; it is also the table comment | user, naming standard 5 |
| 2 | All integer columns are `integer` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2). Here it is necessary: `Radius` is SMALLINT in SQLite and holds 50008 | schema, SDK |

### 4.2 Values of `warp_type`

| Value | Rows | Effect |
|---|---:|---|
| 1 | 12 | to the chosen resurrection point, alone (Escape) or with the party (Recall) |
| 12 | 6 | brings a party member to the caster (Teleport) |
| 15 | 2 | caster jumps to a nearby party member (master Warrior Blink) |
| 20 | 1 | 20 m forward (mount race Blink) |
| 25 | 3 | caster jumps to a party member or friend (second-job Warrior Blink, Friend Teleport Scroll) |
| 26 | 3 | swaps places with the target |
| 30 | 4 | jumps back (Stepback) |
| 35 | 1 | brings the whole party to the caster (Summoning Scroll) |
| 59 | 1 | jump ("Zıplama", event skill) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Difference between `warp_type` 15 and 25 | Blink | observation |
| 2 | `radius` 50008 and 10000: real limit or "no limit"? | teleport check | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (33 rows).
- **Sample row:** key `29960744` (plain 310007, "Blink") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
