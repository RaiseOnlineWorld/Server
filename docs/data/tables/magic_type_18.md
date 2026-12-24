# `content.magic_type_18` — skills that place an actor or start a mount, pet, emote or dash (effect type 18)

Shared facts (skill numbers, how `content.magic` refers to this table, classes, texts, KO as behavior reference) are in [magic.md](magic.md) section 4.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC_TYPE18; placed actors, mounts, pets, emotes and dashes` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 223 → 223 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC_TYPE18` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC_TYPE18.jsonl` from `tools/ro-ramtables` (Task 13b; 223 rows, 5 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; both dumps give the same 223 rows; the older `live_ram_MAGIC_TYPE18.jsonl` was wrong (4.3) | verified |
| SDK struct | `MAGIC_TYPE18` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |
| DataTable | `pak_mmo_datatables.jsonl`: `DT_SkillActorInfo` (30 rows) | actor class per `action_id` | verified |

### 1b. Inspiration (HDKO, K40)

none for the Rise columns.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill this row belongs to (obfuscated number, see `magic.md` 4.1) | — | — | no | verified | schema, RAM | 29951237..30326780, 223 distinct |
| `action_id` | `skillID` | integer | What is started, in **plain** numbers (not a `magic_id`); read together with `action_type`, see 4.2 | — | — | no | verified | `action_type` 1: 29 of 33 are keys of `DT_SkillActorInfo`, the other 4 are plain numbers of the skills "Actor Shocking Footsteps" | 1..521200, 223 distinct |
| `action_type` | `skillType` | integer | 1 = placed actor, 2 = mount, 3 = pet, 4 = emote, 5 = dash, 10 = monster summon, 255 = open | — | — | no | verified | names and descriptions of the skills; enum unresolved | 1..255, 7 distinct |
| `lifetime` | `lifreTime` | real | Life time of the placed actor; 5.0 also on mounts and pets | unresolved | — | no | verified | source misspelled; 7 of 19 texts name the number of seconds, the others differ | 0..60, 7 distinct |
| `radius` | `radious` | real | 0, 1.0 or 2.0: radius or scale of the actor | unresolved | — | no | guessed | source misspelled; unit open | 0..2, 3 distinct |

### 2a. Guessed columns

`radius`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33). Since SK-1 the server reads it, for an actor without a blueprint only (the four `Shocking Footsteps`; SK-1b gives every other actor its blueprint's collision), as a number of 3 m units around each point of a placed actor (`magic::type18::SKILL_ACTOR_RADIUS_UNIT_CM`, guessed, `docs/phase-3/guessed-values.md`).

### 2b. Source columns not imported

none.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_type_18_pkey` | `(magic_id)` | 223 rows, 223 distinct values, no duplicates |
| Foreign key to `content.magic` | none | planned reference `magic_id` → `content.magic(magic_id)` | would hold today (0 violations of 223), left out because the sibling tables violate it and a client patch may too; the import reports violations |
| Reference to the actor table | none | for `action_type` 1: `action_id` → `content.skill_actor(action_id)` (14g), checked by the import report | 29 of 33 have an actor row; the 4 others are plain skill numbers (4.2) |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

Figures in this document are for the complete 223 rows. 26 pet skills named "Otto" (plain 491040..491065) have no row even then.

## 4. Decisions

### 4.1 Decision list

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `magic_type_18` (Rise: `MAGIC_TYPE18`) | user decision 2026-12-07: skill tables keep the Rise table names, lower case, with `_` before the number. Meaning: placed actors, mounts, pets, emotes and dashes; it is also the table comment | user, naming standard 5 |
| 2 | `skillID` (SDK `SkillId`) → `action_id` | it is in plain numbers, so the name `magic_id` would be wrong, and `iNum` already is `magic_id` | `magic.md` 4.1 |
| 3 | `lifreTime` → `lifetime`, `radious` → `radius` | typos (N-23) | schema |

### 4.2 `action_type` and `action_id`

| `action_type` | Rows | Skills | `action_id` |
|---|---:|---|---|
| 1 | 33 | placed traps, shields, auras, portals (the 3005xx "Aura", "Shield", "HealShield", "GateSkill" are on the Paladin pages 1125 and 2125, "Curse X" on 2097) | actor number, a row of `content.skill_actor` (14g; 29), or the plain number of the skill the actor casts (4) |
| 2 | 44 | mounts | mount number 491301..491344 |
| 3 | 39 | pets | pet number 491001..491136, differs from the own number in 36 rows |
| 4 | 100 | emotes "Anim1".."Anim100" | own plain number |
| 5 | 4 | "Slide", "Fast as Lightning" | own plain number |
| 10 | 1 | "Sigil of Monster Summon" | 1 |
| 255 | 2 | "Mark the Weakling" | own plain number |

### 4.3 Decode and the older file

The rows are decoded by `tools/ro-ramtables` (Task 13b) with the struct of the SDK (`iNum` i32, `SkillId` i32, `skillType` i32, `lifreTime` f32, `radious` f32; the RAM column names follow the schema, `skillID`). No extractor is needed. Confidence: certain; the first field repeats the key in every row and both dumps agree.

The older prototype file `live_ram_MAGIC_TYPE18.jsonl` read the map with a slot size of 128 bytes instead of 48, so it held 196 rows as raw bytes, 13 garbage slots and missed 27 rows (21 of them on class skill pages). It is superseded and not used.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Link from mounts and pets to their data (`DT_MountInfoDB` is keyed by item number) | mounts, pets | 14g; observation |
| 2 | `action_type` 255 and 10 | two skills, one item | observation |
| 3 | Unit of `lifetime` and `radius`. Texts: "for 4 seconds" with 5.0, "lasts for 5 seconds" with 5.0 | placed skills | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (223 rows).
- **Sample row:** key `29951237` (plain 300506, "Aura") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** no enum column.
