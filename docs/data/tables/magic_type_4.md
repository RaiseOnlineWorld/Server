# `content.magic_type_4` — buffs and debuffs (effect type 4)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE4; buffs and debuffs` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 740 → 740 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE4` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE4.jsonl` from `tools/ro-ramtables` (Task 13b; 740 rows, 34 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE4.jsonl` has the same 740 rows and values | verified |
| SDK struct | `MAGIC_TYPE4` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |
| Wire | `data/magic-effects.json` (30 skills from packet 0x23) | `buff_type`, `movement_speed_percent`, duration in ms | observed |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 29923582..30326782, 740 distinct |
| `buff_type` | `BuffType` | integer | Kind of buff, see 4.2; also the byte sent in packet 0x23 | — | — | no | verified | 30 of 30 observed skills: wire `magicType4Kind` = this value; enum unresolved (SDK `Type4SpeedType` names only 6, 22, 40, 47, 210) | 1..253, 92 distinct |
| `radius` | `Radius` | integer | Effect radius; 0 = single target. Centimetres where a text proves it | unresolved | — | no | verified | "10 meter radius" = 1000 (plain skill 500506); 1..100 on 16 rows do not fit that | 0..3000, 16 distinct |
| `duration_seconds` | `Duration` | integer | Duration of the buff | sec | — | no | verified | wire 0x23 duration in ms = this value * 1000 in all 11 fresh casts; 270 descriptions agree | 0..28800, 36 distinct |
| `attack_speed_percent` | `AttackSpeed` | integer | Attack speed, or gathering/crafting speed for those buff types; 100 = unchanged | percent_x1 | — | no | verified | 25 of 25 descriptions: 120 = "+20%" | 100..400, 9 distinct |
| `movement_speed_percent` | `Speed` | integer | Movement speed; 100 = unchanged | percent_x1 | — | no | verified | 30 of 30 wire frames carry this value; 150 = "+50%" | 1..200, 20 distinct |
| `defense` | `AC` | integer | Physical defense added (flat) | — | — | no | verified | 76 of 99 descriptions name this number | -400..720, 22 distinct |
| `defense_percent` | `ACPct` | integer | Physical defense; 100 = unchanged, 70 = "-30%"; 0 in 79 rows, probably not used there | percent_x1 | — | no | verified | 21 descriptions; passive shield skills store the doubled bonus | 0..160, 14 distinct |
| `attack` | `Attack` | integer | Physical attack power in percent, 100 = unchanged, for most buff types; a flat amount with `buff_type` 13 (5) and an open value 10 on 12 defense and meditation rows | unresolved | — | no | guessed | 32 of 33 descriptions: 120 = "+20%"; the 13 other rows do not fit, so the unit depends on `buff_type` | 5..155, 17 distinct |
| `magic_attack` | `MagicAttack` | integer | Magic attack power in percent, 100 = unchanged; a flat weapon defense amount with `buff_type` 233 and 234 (2, 5) | unresolved | — | no | guessed | 14 of 17 descriptions; the unit depends on `buff_type` | 2..130, 9 distinct |
| `maximum_health` | `MaxHP` | integer | Maximum HP added (flat) | — | — | no | verified | 51 of 55 descriptions | -500..4000, 17 distinct |
| `maximum_health_percent` | `MaxHPPct` | integer | Maximum HP; 100 = unchanged; 0 in 20 rows, probably not used there | percent_x1 | — | no | verified | 16 descriptions | 0..150, 11 distinct |
| `maximum_mana` | `MaxMP` | integer | Maximum MP added (flat); with `buff_type` 172 the mana regeneration percent | — | — | no | verified | 13 of 19 descriptions | 0..250, 5 distinct |
| `maximum_mana_percent` | `MaxMPPct` | integer | Maximum MP percent; 0 in 672 rows, 100 in 66, 90 in 2 | percent_x1 | — | no | guessed | whether 0 and 100 both mean unchanged is open | 0..100, 3 distinct |
| `hit_rate` | `HitRate` | integer | Hit chance, 100 = unchanged; critical chance or fishing success for buff types 177, 178, 196 | unresolved | — | no | guessed | 10 rows differ from 100, one description agrees | 100..200, 3 distinct |
| `avoid_rate` | `AvoidRate` | integer | Evasion, 100 = unchanged; other meanings by `buff_type` (critical chance with 178) | unresolved | — | no | guessed | 17 rows are neither 0 nor 100 | 0..5000, 9 distinct |
| `strength` | `Str` | integer | Strength points added | — | — | no | verified | 20 of 20 descriptions | 0..30, 5 distinct |
| `stamina` | `Sta` | integer | Stamina points added | — | — | no | verified | 3 of 3 descriptions | 0..10, 4 distinct |
| `dexterity` | `Dex` | integer | Dexterity points added | — | — | no | verified | 2 of 2 descriptions | 0..10, 3 distinct |
| `intelligence` | `Intel` | integer | Intelligence points added | — | — | no | verified | 2 of 2 descriptions | 0..10, 3 distinct |
| `charisma` | `Cha` | integer | Charisma points added | — | — | no | verified | 2 of 2 descriptions | 0..10, 3 distinct |
| `fire_resistance` | `FireR` | integer | Fire resistance added (flat) | — | — | no | verified | descriptions name this number; passive shield skills store the doubled value | 0..110, 12 distinct |
| `cold_resistance` | `ColdR` | integer | Cold resistance added (flat) | — | — | no | verified | descriptions name this number; passive shield skills store the doubled value | 0..110, 12 distinct |
| `lightning_resistance` | `LightningR` | integer | Lightning resistance added (flat) | — | — | no | verified | descriptions name this number; passive shield skills store the doubled value | 0..110, 12 distinct |
| `magic_resistance` | `MagicR` | integer | Magic resistance added (flat) | — | — | no | verified | descriptions name this number; passive shield skills store the doubled value | 0..125, 11 distinct |
| `disease_resistance` | `DiseaseR` | integer | Disease resistance added (flat) | — | — | no | verified | descriptions name this number; passive shield skills store the doubled value | 0..125, 12 distinct |
| `poison_resistance` | `PoisonR` | integer | Poison resistance added (flat) | — | — | no | verified | descriptions name this number; passive shield skills store the doubled value | 0..125, 11 distinct |
| `experience_percent` | `ExpPct` | integer | Gain bonus in percent by `buff_type`: experience, gold or gathering experience. Two forms occur: the bonus itself (20 = +20%) and 100 + bonus (115 = +15%); which form a buff type uses is not proven | percent_x1 | — | no | guessed | 33 of 34 descriptions name the bonus; the form per buff type is open | 0..200, 15 distinct |
| `special_amount` | `SpecialAmount` | integer | Extra number whose meaning depends on `buff_type` (weapon defense, battle points, cap, threshold) | unresolved | — | no | guessed | 38 of 63 descriptions name it; no common unit | 0..5000, 17 distinct |
| `special_warrior_amount` | `SpecialWarriorAmount` | integer | By its name `special_amount` for Warrior targets | unresolved | — | no | guessed | column name; 0, 95, 100 or 105, always the same value in all five columns | 0..105, 4 distinct |
| `special_rogue_amount` | `SpecialRogueAmount` | integer | By its name `special_amount` for Rogue targets | unresolved | — | no | guessed | column name; 0, 95, 100 or 105, always the same value in all five columns | 0..105, 4 distinct |
| `special_mage_amount` | `SpecialMageAmount` | integer | By its name `special_amount` for Mage targets | unresolved | — | no | guessed | column name; 0, 95, 100 or 105, always the same value in all five columns | 0..105, 4 distinct |
| `special_priest_amount` | `SpecialPriestAmount` | integer | By its name `special_amount` for Priest targets | unresolved | — | no | guessed | column name; 0, 95, 100 or 105, always the same value in all five columns | 0..105, 4 distinct |
| `special_priest_attacker_amount` | `SpecialPriestAttackerAmount` | integer | By its name `special_amount` for attacker-type Priest targets | unresolved | — | no | guessed | column name; 0, 95, 100 or 105, always the same value in all five columns | 0..105, 4 distinct |

### 2a. Guessed columns

`attack`, `magic_attack`, `maximum_mana_percent`, `hit_rate`, `avoid_rate`, `experience_percent`, `special_amount`, `special_warrior_amount`, `special_rogue_amount`, `special_mage_amount`, `special_priest_amount`, `special_priest_attacker_amount`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33).

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_4_pkey` | `(magic_id)` | 740 rows, 740 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | 5 of 740 rows have no skill, so a constraint would reject official data; the import reports them (plain 310761, 339761, 510802, 510803, 110705) |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

## 4. Decisions

### 4.1 Decision list

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_4` (Rise: `MAGIC_TYPE4`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: buffs and debuffs; it is also the table comment | user, naming standard 5 |
| 2 | `Duration` → `duration_seconds` | the naming standard used this column as an example of an unknown unit; the wire now proves seconds | 0x23 |
| 3 | `AttackSpeed`, `Speed` → `attack_speed_percent`, `movement_speed_percent` with `unit = percent_x1` (120 = +20 %, verified); `attack`, `magic_attack` keep `unit = unresolved` because their unit depends on `buff_type` | `_format.md` 5: a `percent_x1` column carries the word `percent` in its name (K53) | format |
| 4 | `FireR` ... → `fire_resistance` ... ; `Sta`, `dex`, `Cha`, `str`, `Intel` → `stamina`, `dexterity`, `charisma`, `strength`, `intelligence`; `Ac`, `ACPct` → `defense`, `defense_percent` | user decision 2026-12-07: fully written English words (overrides N-10 for this group); `SET_ITEM` uses the same words (`LightningResistance`, `StaminaBonus`), so 14b should too | user, naming standard 5 |
| 5 | One wide table as in the source, no split by buff type | the same column is used by many buff types | data |
| 6 | All integer columns are `integer` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |
| 7 | Server settings in the companion table `magic_type_4_server_setting` (`is_passive_ability`), not in this table | decision K52: values the operator sets live in separate tables that the import never touches; this table keeps exactly the Rise columns. Pattern: [magic.md](magic.md) 4.7 | K52, user |

### 4.2 Values of `buff_type`

92 values, derived from names and descriptions. A column can change its meaning with the buff type (for example `attack_speed_percent` = gathering speed, `avoid_rate` = critical chance).

| Value | Rows | Effect |
|---|---|---|
| 1 | 70 | maximum HP |
| 2 | 99 | physical defense |
| 4 | 17 | attack power |
| 5 | 5 | curses of monsters, open |
| 6 | 45 | movement speed up |
| 7 | 30 | stat points and HP percent |
| 8 | 70 | resistances |
| 10 | 16 | magic attack power |
| 11 | 7 | experience scroll: `experience_percent` is the bonus itself, 20 = +20 % (7 of 7 texts) |
| 13 / 14 | 1 / 1 | basic attack / basic defense scroll |
| 16 | 3 | gold gain |
| 18 | 4 | attack up, defense down ("Frenzy") |
| 20 | 9 | blind |
| 23 | 2 | a skill can be used twice ("Fresh Mind") |
| 25 | 6 | reflects physical damage |
| 29 / 30 | 2 / 2 | immune to debuffs / reflects debuffs |
| 32 | 2 | no melee skills ("Silence") |
| 33 | 6 | attack and defense potions |
| 40 | 89 | movement speed down (SDK `BUFF_TYPE_SPEED2`) |
| 45 | 4 | dagger defense down |
| 47 | 76 | stun (SDK `BUFF_TYPE_STUN`) |
| 55 | 4 | battle point gain: `special_amount` points per kill (4 of 4 texts) |
| 165 / 214 | 1 / 1 | maximum HP / MP from food |
| 172 | 12 | mana regeneration |
| 173 | 4 | damage taken from MP |
| 175 - 180 | 2, 6, 6, 2, 4, 3 | passive skills: attack after a kill, defense at low HP, critical chance (177, 178), less damage, immortal after a kill |
| 181 | 11 | resistances down |
| 182 - 206, 209, 225 | 48 | experience (`experience_percent`), speed (`attack_speed_percent`) or fishing success (`hit_rate`, 196) of gathering, fishing and crafting, each 100 + the bonus; per profession: 182/183 woodcutting, 185/186 quarrying, 188/189 mining, 191/192 archaeology, 194/195/196 fishing, 197/198 harvesting, 200/201 skinning, 203/204 herbalism; 206 every gathering profession's speed, 209/225 crafting experience/speed (`ro_game::buff::profession`). The three `Gathering Speed Scroll`s hold the bonus itself (100, 200, 400) and follow their texts (K269 (1)) |
| 210 | 2 | "Meditate" (SDK `BUFF_TYPE_PROTECTIONMODE`) |
| 213 | 4 | experience from monsters |
| 215 | 2 | shuffles the skill bar |
| 217 / 218 | 2 / 3 | less healing / no teleport |
| 219 | 1 | magic barrier |
| 220 - 222 | 2 each | Warrior surges and Rampage |
| 223 / 224 | 4 / 4 | attack / defense against monsters |
| 226 - 234 | 10 | weapon defense scrolls, one per weapon |
| 236 - 247, 249 - 251 | 25 | item and accessory effects ("Chance to ...") |
| 248, 252, 253 | 3, 2, 2 | awakening skills: first hit absorbed, weapon defense down, mana removed |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Do 0 and 100 both mean "unchanged" in `defense_percent`, `maximum_health_percent`, `maximum_mana_percent`, `avoid_rate`? | stat calculation | observation |
| 2 | Which buffs replace each other (same `buff_type`?) | buff stacking | observation |
| 3 | `attack` = 10 on 10 defense buffs and on "Meditate" | stat calculation | observe "Avoid" (107710) |
| 4 | Use of the five `special_*_amount` columns | debuff strength per class | observation |
| 5 | Passive skills store doubled defense and resistance ("buff doubles with a shield") | passive skills | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (740 rows).
- **Sample row:** key `29923582` (plain 329761, "Actor Shocking Footsteps") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
