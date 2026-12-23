# `content.magic_type_2` — arrow and thrown weapon skills (effect type 2)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE2; arrow and thrown weapon skills` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 86 → 86 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE2` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE2.jsonl` from `tools/ro-ramtables` (Task 13b; 86 rows, 11 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE2.jsonl` has the same 86 rows and values | verified |
| SDK struct | `MAGIC_TYPE2` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 30154407..30326735, 86 distinct |
| `hit_type` | `HitType` | integer | Attack variant: 0 = normal, 2 = "accurate" or critical shots, 4 = Explosive Bolt | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.3, K141): 1 and 2 roll a fixed chance, 0 and 4 the relative one | 0..4, 3 distinct |
| `hit_rate` | `HitRate` | integer | Hit chance factor; 80, 99 or 100 | unresolved | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.3, K141) | 80..100, 3 distinct |
| `additional_damage` | `AddDamage` | integer | Damage factor of the shot; despite the name probably not a flat amount | unresolved | — | no | guessed | "deal 125%" = 125, but only 4 of 50 descriptions name the number; formula unknown | 110..1300, 29 distinct |
| `additional_range` | `AddRange` | integer | Range added to the weapon's in the client's range test, in metres there | unresolved | — | no | verified | `isInAttackRange` `0x1457cbca0` (`formulas-skill-damage.md` §9.2) | always 100 |
| `required_arrow_count` | `NeedArrow` | integer | Number of arrows: 1, 3 = Tripple Shot, 5 = Penta Shot, 0 = thrown weapon (Shuriken, Spectral Spear) | — | — | no | verified | skill names; the rows with 0 have another weapon in `required_item_id` | 0..5, 4 distinct |
| `additional_damage_against_warriors` | `sAddDamageWarriors` | integer | `additional_damage` against Warriors | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.3, K141) | 100..1300, 29 distinct |
| `additional_damage_against_rogues` | `sAddDamageRogues` | integer | `additional_damage` against Rogues | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.3, K141) | 100..1300, 28 distinct |
| `additional_damage_against_mages` | `sAddDamageMages` | integer | `additional_damage` against Mages | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.3, K141) | 100..1100, 29 distinct |
| `additional_damage_against_priests` | `sAddDamagePriests` | integer | `additional_damage` against Priests | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.3, K141) | 100..1100, 29 distinct |
| `additional_damage_against_kurians` | `sAddDamageKurians` | integer | `additional_damage` against Kurians | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.3, K141); also taken for every non-player target | 100..1300, 29 distinct |

### 2a. Guessed columns

`additional_damage`. The value is exact; only its meaning is a guess: the client's damage core never reads it (`formulas-skill-damage.md` §6.3), which verifies `hit_type`, `hit_rate` and the five `additional_damage_against_*` columns; `isInAttackRange` reads `additional_range` (§9.2). They are the observation list for the combat phase (K33).

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_2_pkey` | `(magic_id)` | 86 rows, 86 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | would hold today (0 violations of 86), left out because the sibling tables violate it and a client patch may too; the import reports violations |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

6 rows belong to skills that name only type 3 ("Arrow Shower", "Stunning Bolt"). Both "Thunderbolt" rows (plain 107566, 207566) are missing in the source.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_2` (Rise: `MAGIC_TYPE2`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: arrow and thrown weapon skills; it is also the table comment | user, naming standard 5 |
| 2 | All integer columns are `integer` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |
| 3 | Server settings in the companion table `magic_type_2_server_setting` (`player_damage_percent`, `monster_damage_percent`), not in this table | decision K52: values the operator sets live in separate tables that the import never touches; this table keeps exactly the Rise columns. Pattern: [magic.md](magic.md) 4.7 | K52, user |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Damage formula: `additional_damage` is 125 for "125%", but 275 for "320%" | combat phase | observation |
| 2 | In 4 rows the per-class values are far below `additional_damage` (500 against 100): which one is used? | combat phase | observe Penta Shot (107555) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (86 rows).
- **Sample row:** key `30154407` (plain 102008, "Rapid Arrow") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
