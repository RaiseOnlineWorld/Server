# `content.magic_type_6` — transformation into a monster (effect type 6)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE6; transformation into a monster` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 1 → 1 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE6` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE6.jsonl` from `tools/ro-ramtables` (Task 13b; 1 rows, 26 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE6.jsonl` has the same 1 rows and values | verified |
| SDK struct | `MAGIC_TYPE6` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | always 30056957 |
| `name` | `Name` | text | Name of the form | — | — | no | verified | RAM | 1 distinct |
| `description` | `Description` | text | Text of the form | — | — | no | verified | RAM | 1 distinct |
| `size` | `Size` | integer | The transformed model's scale (100 = unchanged; 180 for the Harpy Queen) | unresolved | — | no | guessed | P9-464 RE (`docs/phase-9/re-p9-464-server-updateskilltype6-transform-table.md`) | always 180 |
| `transform_id` | `TransformID` | integer | Form to turn into, 2200 | — | — | no | guessed | not a key of MonsterInfoDb; target table unknown | always 2200 |
| `duration` | `Duration` | integer | How long the form lasts (3600 = one hour) | unresolved | — | no | guessed | P9-464 RE | always 3600 |
| `maximum_health` | `MaxHp` | integer | Maximum HP of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `maximum_mana` | `MaxMp` | integer | Maximum MP of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `movement_speed` | `Speed` | integer | Movement speed of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `attack_speed` | `AttackSpeed` | integer | Attack speed of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_hit` | `TotalHit` | integer | Attack power of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_defense` | `TotalAc` | integer | Defense of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_hit_rate` | `TotalHitRate` | integer | Hit rate of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_evasion_rate` | `TotalEvasionRate` | integer | Evasion rate of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_fire_resistance` | `TotalFireR` | integer | Fire resistance of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_cold_resistance` | `TotalColdR` | integer | Cold resistance of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_lightning_resistance` | `TotalLightningR` | integer | Lightning resistance of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_magic_resistance` | `TotalMagicR` | integer | Magic resistance of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_disease_resistance` | `TotalDiseaseR` | integer | Disease resistance of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `total_poison_resistance` | `TotalPoisonR` | integer | Poison resistance of the form | — | — | no | guessed | only one row exists and it holds 0 | always 0 |
| `allowed_classes` | `Class` | integer | Classes that may use it: 1111, probably one digit per class; not an `EPlayerClass` value | — | — | no | guessed | value only | always 1111 |
| `own_skill_use` | `UserSkillUse` | integer | By its name: own skills work while transformed; 1 | — | — | no | guessed | name only | always 1 |
| `required_item_code` | `NeedItem` | integer | Item requirement code, 2; not an item number | — | — | no | guessed | value only | always 2 |
| `skill_success_rate` | `SkillSuccessRate` | integer | The skill's success chance | unresolved | — | no | guessed | P9-464 RE | always 0 |
| `monster_friendly` | `MonsterFriendly` | integer | By its name: monsters do not attack the form; 1 | — | — | no | guessed | name only | always 1 |
| `allowed_nation` | `Nation` | integer | Nation that may use it: 0 = `ALL` | — | Nation | no | guessed | name; the value exists in SDK enum `Nation` | always 0 |

### 2a. Guessed columns

`size`, `transform_id`, `duration`, `maximum_health`, `maximum_mana`, `movement_speed`, `attack_speed`, `total_hit`, `total_defense`, `total_hit_rate`, `total_evasion_rate`, `total_fire_resistance`, `total_cold_resistance`, `total_lightning_resistance`, `total_magic_resistance`, `total_disease_resistance`, `total_poison_resistance`, `allowed_classes`, `own_skill_use`, `required_item_code`, `skill_success_rate`, `monster_friendly`, `allowed_nation`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33). Since P9-464 (migration content 0570) the units of `size`, `duration` and `skill_success_rate` come from the RE of the client's table, and the game's GM window edits these three (`EditTable::MagicType6`); no skill runs a transformation yet.

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_6_pkey` | `(magic_id)` | 1 rows, 1 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | 1 of 1 rows have no skill, so a constraint would reject official data; the import reports them (plain 471330 "Harpy Queen") |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

No skill names type 6. The only transformation item, "Transformation Skill" (plain 472001), has `first_effect_type = 0` and `second_effect_type = 1` without a row.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table kept although it has one unused row | no silent loss; a patch can fill it | contract |
| 2 | Table name `magic_type_6` (Rise: `MAGIC_TYPE6`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: transformation into a monster; it is also the table comment | user, naming standard 5 |
| 3 | All integer columns are `integer` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | How transformation works in this build: packet 0x23 or a server-side list? (`MagicOpcodeBluePrint` has `MAGIC_TRANSFORM_LIST`) | transformation scrolls | observation |
| 2 | `transform_id` 2200: which table? | same | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (1 rows).
- **Sample row:** key `30056957` (plain 471330) equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** every value of the enum columns exists in `Nation`.
