# `content.magic_type_1` — weapon attack skills (effect type 1)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE1; weapon attack skills` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 276 → 276 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE1` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE1.jsonl` from `tools/ro-ramtables` (Task 13b; 276 rows, 22 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE1.jsonl` has the same 276 rows and values | verified |
| SDK struct | `MAGIC_TYPE1` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 30147261..30326782, 276 distinct |
| `attack_type` | `Type` | smallint | Attack variant: 0, 1, 2 = plain attacks; 10 and 12 = attacker gains HP; 11 = stronger against a target with low HP | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141): 0 = the relative hit roll, else a fixed roll; 2 = the alternate base value; the meaning of 10, 11, 12 is in the stripped apply | 0..12, 6 distinct |
| `hit_rate` | `HitRate` | integer | Hit chance factor; 100 in 266 rows | unresolved | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141) | 90..150, 3 distinct |
| `hit` | `Hit` | integer | Percent of the base value against a non-player target | unresolved | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141) | 18..600, 33 distinct |
| `delay` | `Delay` | real | By its name a delay factor; always 100.0 | unresolved | — | no | guessed | constant | always 100 |
| `additional_damage` | `AddDamage` | integer | Flat damage added | — | — | no | guessed | "200% + 50 additional damage" = 50; formula unknown | 0..600, 10 distinct |
| `combo_count` | `ComboCount` | integer | By its name the number of hits; always 1 | — | — | no | guessed | constant | always 1 |
| `combo_damage` | `ComboDamage` | integer | With type 10 and 12: percent of the damage returned as HP; with type 11: HP threshold of 20 | unresolved | — | no | guessed | "Gains HP as 25 / 40 / 50 / 70 % of damage dealt" = same number in the master classes; the second-job rows hold 5 | 0..70, 7 distinct |
| `combo_type` | `ComboType` | integer | 150 with the low-HP bonus skills, 5 with the area strikes, else 0 | — | — | no | guessed | grouping only | 0..150, 3 distinct |
| `area_range` | `Range` | integer | Area around the target: 500 in the 8 "around the target" strikes, else 0 | unresolved | — | no | guessed | descriptions; length unit open. Read by Phase 3 Task 25b's type-1 area as centimetres (500 = 5 m, the radius rule of the type-3 and type-4 rows; registered in `docs/phase-3/guessed-values.md`); the client's damage core does not read it | 0..500, 2 distinct |
| `hit_against_warriors` | `sHitForWarriors` | integer | `hit` against Warriors | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141) | 18..600, 29 distinct |
| `hit_against_rogues` | `sHitForRogues` | integer | `hit` against Rogues | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141) | 18..600, 35 distinct |
| `hit_against_mages` | `sHitForMages` | integer | `hit` against Mages | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141) | 18..600, 34 distinct |
| `hit_against_priests` | `sHitForPriests` | integer | `hit` against Priests | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141) | 18..600, 32 distinct |
| `hit_against_kurians` | `sHitForKurians` | integer | `hit` against Kurians | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141) | 18..600, 32 distinct |
| `hit_against_attacker_priests` | `sHitForPriestAttacker` | integer | `hit` against attacker-type Priests | — | — | no | verified | read by the client's damage core `0x1457a79e0` (`formulas-skill-damage.md` §6.2, K141) | 18..600, 32 distinct |
| `additional_damage_against_warriors` | `sAddForWarriors` | integer | `additional_damage` against Warriors | — | — | no | guessed | column name; a skill belongs to one class, so the class can only be the target (inference) | 0..600, 10 distinct |
| `additional_damage_against_rogues` | `sAddForRogues` | integer | `additional_damage` against Rogues | — | — | no | guessed | column name; a skill belongs to one class, so the class can only be the target (inference) | 0..600, 10 distinct |
| `additional_damage_against_mages` | `sAddForMages` | integer | `additional_damage` against Mages | — | — | no | guessed | column name; a skill belongs to one class, so the class can only be the target (inference) | 0..600, 10 distinct |
| `additional_damage_against_priests` | `sAddForPriests` | integer | `additional_damage` against Priests | — | — | no | guessed | column name; a skill belongs to one class, so the class can only be the target (inference) | 0..600, 10 distinct |
| `additional_damage_against_kurians` | `sAddForKurians` | integer | `additional_damage` against Kurians | — | — | no | guessed | column name; a skill belongs to one class, so the class can only be the target (inference) | 0..600, 10 distinct |
| `additional_damage_against_attacker_priests` | `sAddForPriestAttacker` | integer | `additional_damage` against attacker-type Priests | — | — | no | guessed | column name; a skill belongs to one class, so the class can only be the target (inference) | 0..600, 10 distinct |

### 2a. Guessed columns

`delay`, `additional_damage`, `combo_count`, `combo_damage`, `combo_type`, `area_range`, `additional_damage_against_warriors`, `additional_damage_against_rogues`, `additional_damage_against_mages`, `additional_damage_against_priests`, `additional_damage_against_kurians`, `additional_damage_against_attacker_priests`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33). The client's damage core reads none of them (`formulas-skill-damage.md` §6.2); `attack_type`, `hit_rate`, `hit` and the six `hit_against_*` columns are verified by it.

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_1_pkey` | `(magic_id)` | 276 rows, 276 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | would hold today (0 violations of 276), left out because the sibling tables violate it and a client patch may too; the import reports violations |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

2 rows ("Sacred Armor", plain 106810 and 206810) belong to passive skills with `first_effect_type = 0`.

The six `hit_for_*` values differ from each other in 8 rows only (Warlord and Knight strikes); the six `add_for_*` values differ in 4 rows.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_1` (Rise: `MAGIC_TYPE1`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: weapon attack skills; it is also the table comment | user, naming standard 5 |
| 2 | `attack_type` is `smallint` | SQLite TINYINT and SDK uint8 agree | schema, SDK |
| 3 | All integer columns are `integer` except `attack_type` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |
| 4 | The per-class columns stay columns | fixed set, same as the source; "PriestAttacker" is a second value for priests that fight with weapons (`ECollectionRacePlusClassType` has `STRPriest`) | schema |
| 5 | JSONL keys `Hitrate`, `hit` are the mapping sources | the schema spells `HitRate`, `Hit` (N-21) | RAM file |
| 6 | Server settings in the companion table `magic_type_1_server_setting` (`player_damage_percent`, `monster_damage_percent`), not in this table | decision K52: values the operator sets live in separate tables that the import never touches; this table keeps exactly the Rise columns. Pattern: [magic.md](magic.md) 4.7 | K52, user |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Damage formula: role of `hit`, `additional_damage` and the per-class values | combat phase | observe one skill against each class |
| 2 | Meaning of `attack_type` 0 / 1 / 2. "True Damage" appears with 0 and 2 | combat phase | observation |
| 3 | Second-job rows of Ripper and Marauder have `combo_damage` 5, the texts say 40 and 25 | HP return | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (276 rows).
- **Sample row:** key `30147261` (plain 103010, "Staff Strike") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
