# `content.magic_type_3` — direct and over-time damage, healing, mana change, repair (effect type 3)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE3; direct and over-time damage, healing, mana change, repair` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 665 → 665 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE3` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE3.jsonl` from `tools/ro-ramtables` (Task 13b; 665 rows, 9 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TYPE3.jsonl` has the same 665 rows and values | verified |
| SDK struct | `MAGIC_TYPE3` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 29950995..30326741, 665 distinct |
| `direct_type` | `DirectType` | integer | What is changed and how, see 4.2 | — | — | no | verified | derived per value from skill descriptions in the same data; enum unresolved | 0..201, 15 distinct |
| `angle` | `Angle` | integer | 0 or 1; 1 on 18 monster skills and the 8 repair items | — | — | no | guessed | no Rise evidence for the meaning | 0..1, 2 distinct |
| `first_damage` | `FirstDamage` | integer | Amount applied at once: negative = damage, positive = restore; a percentage with `direct_type` 9, 35, 51, 115 | — | — | no | verified | "Restores 400 HP instantly" = 400; "Drain 10% HP" = 10 | -24770..10000, 195 distinct |
| `end_damage` | `EndDamage` | integer | 255 on the repair items, 50 on Blood Sacrifice (half is healed), -3000 and -5000 on monster skills, else 0 | — | — | no | guessed | no common meaning found. Read only by Phase 3 Task 25b's `Blood Sacrifice` (direct type 115) as the percent of the sacrificed HP healed (its description; registered in `docs/phase-3/guessed-values.md`) | -5000..255, 5 distinct |
| `damage_over_time` | `TimeDamage` | integer | Total amount over the whole duration, not per step | — | — | no | verified | "Restore 1500 HP in total for 20 seconds" = 1500; "500 HP every 2 seconds for 20 seconds" = 5000 | -20000..5000, 47 distinct |
| `radius` | `Radius` | integer | Effect radius; 0 = single target. Centimetres where a text proves it; the 19 monster rows with 20 do not fit that | unresolved | — | no | verified | "10 meter radius" = 1000 (plain skill 500506) | 0..3000, 16 distinct |
| `duration_seconds` | `Duration` | integer | Duration of the over-time part; 0 = instant only | sec | — | no | verified | 77 descriptions name this number of seconds; some texts differ (section 5) | 0..200, 11 distinct |
| `element` | `Attribute` | integer | Element: 0 none, 1 fire, 2 ice, 3 lightning, 4 magic, 5 disease (guess), 6 poison | — | — | no | guessed | values 0..4 and 6 from the skill names; 5 occurs on 5 rows and is placed by the order as the six resistances of `MAGIC_TYPE4`; 5 by that order only; enum unresolved | 0..6, 7 distinct |

### 2a. Guessed columns

`angle`, `end_damage`, `element`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33).

### 2b. Source columns not imported

none. RAM keys, SDK fields and schema columns are all mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_3_pkey` | `(magic_id)` | 665 rows, 665 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | 4 of 665 rows have no skill, so a constraint would reject official data; the import reports them (plain 106701, 206701, 300236, 109556) |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

## 4. Decisions

### 4.1 Decision list

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_3` (Rise: `MAGIC_TYPE3`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: direct and over-time damage, healing, mana change, repair; it is also the table comment | user, naming standard 5 |
| 2 | `Duration` → `duration_seconds` | unit proven by the texts | descriptions |
| 3 | `Attribute`, `DirectType` are plain integers | no SDK enum exists | enum dump |
| 4 | All integer columns are `integer` | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |
| 5 | Server settings in the companion table `magic_type_3_server_setting` (`player_damage_percent`, `monster_damage_percent`), not in this table | decision K52: values the operator sets live in separate tables that the import never touches; this table keeps exactly the Rise columns. Pattern: [magic.md](magic.md) 4.7 | K52, user |

### 4.2 Values of `direct_type`

Derived from the descriptions; the number of rows is in brackets.

| Value | Effect |
|---|---|
| 0 (5) | monster curses: only damage over time |
| 1 (545) | HP of the target: damage, healing, both also over time |
| 2 (26) | MP of the target |
| 5 (6) | damage plus a small part over time ("Holy Shock III", "Hellraiser"); difference to 1 open |
| 8 (10) | damage that returns HP to the caster ("drain HP") |
| 9 (4) | percent of the HP of the target ("Drain 10% HP") |
| 26 (7) | damage of a placed or falling effect ("Arrow Shower", "Poisonous Mushroom") |
| 35 (8) | repairs equipment, percent |
| 51 (3) | percent damage to nearby enemies (item effects) |
| 111 (16) | restores HP at once (potions) |
| 112 (22) | restores MP at once (potions) |
| 113 (4) | "Minor Sacrifice": MP to HP |
| 114 (5) | restores HP and MP at once |
| 115 (2) | "Blood Sacrifice": own HP to a party member |
| 201 (2) | explosion of "Explosive Bolt" |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Step of the over-time part. Most texts say every 2 seconds, some "per second" | DoT and HoT ticks | observe 0x25 packets |
| 2 | Texts that contradict `duration_seconds` (plain 109003: text 10 s, value 20; 104009: text 15 s, value 30) | display only, the value is used | observation confirms |
| 3 | `angle`, `end_damage` | monster skills | observation; `Etc` 1 only |
| 4 | Radius 20 on 19 monster rows: metres or centimetres? | monster area skills | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (665 rows).
- **Sample row:** key `29950995` (plain 300236) equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
