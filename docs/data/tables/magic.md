# `content.magic` — one row per skill (player, item, monster, mount, pet and emote skills)

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14c |
| Table comment | `Rise: MAGIC; one row per magic` |
| Table status | guessed (weakest column) |
| Approval | 2026-12-07 (K53), recorded in `_approvals.md` |
| Extractor | none |
| Rows | 1891 → 1891 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `MAGIC` | declared columns and types | verified |
| RAM table extraction | `<snapshot>/dump_ram_MAGIC.jsonl` from `tools/ro-ramtables` (Task 13b; 1891 rows, 27 keys) | row data, authoritative (`live-ram-tables.md`) | verified |
| Client memory dump | `dumps/RiseOnline_*_20261203_*.dmp` | the extraction is byte-identical in both dumps; the older prototype file `live_ram_MAGIC_TABLE.jsonl` has the same 1891 rows and values | verified |
| SDK struct | `MAGIC_TABLE` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field order, widths | verified |
| Client code | same dump, module 0x140000000 | how the client reads `Skill`, `SkillLevel`, `UseItem`, `ReCastTime`, the XOR constant | verified |
| DataTables | `pak_mmo_datatables.jsonl`: `DT_SkillTreeInfoDB` (200 pages), `DT_SkillActorInfo` (30) | pages per class | verified |
| Skill quests | `data/quests/pak_skill_quests.jsonl` (140) | class and level of learnable skills | verified |
| Wire | `tests/pcap-golden/frames.jsonl`, `data/magic-effects.json` | skill number form, cast timing, 0x23 values | observed |
| Enums | `SkillMoral`, `EMagicEtcTypes`, `EPlayerClass`, `SkillPointCategory`, `ClassType` in the client dump | discrete values | verified |

### 1b. Inspiration (HDKO, K40)

Compared only, nothing imported. `magics` of HDKO uses the plain numbers of 4.1; 1259 of the 1891 Rise skills exist there too. HDKO stores the cooldown of plain skill 109535 as 43 and the cast time as 15; Rise stores 4.3 and 15.0. This supports "cast time in tenths of a second", but only as a guess.

## 2. Columns

Rise columns are `NOT NULL`: no source row has a null or a missing key. "Data" = minimum..maximum and distinct values over all rows.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note | Data |
|---|---|---|---|---|---|---|---|---|---|
| `magic_id` | `iNum` | integer | Skill number in the obfuscated form Rise uses on the wire, in assets and in the other tables; plain number = `magic_id XOR 30249183`, see 4.1 | — | — | no | verified | schema, RAM; wire 0x19, 0x20, 0x23 carry exactly this number | 29923582..30326782, 1891 distinct |
| `icon_id` | `MagicIcon` | integer | Icon number (plain number space; 703 rows equal their own plain skill number) | — | — | no | verified | client UI only | 101001..521201, 867 distinct |
| `english_name` | `EnName` | text | Display name | — | — | no | verified | see 4.5 | 866 distinct |
| `korean_name` | `KrName` | text | Second name column; holds no Korean text, 1797 of 1891 rows equal `english_name` | — | — | no | verified | see 4.5 | 810 distinct |
| `description` | `Description` | text | Tooltip text, English | — | — | no | verified | see 4.5 | 748 distinct |
| `before_action` | `BeforeAction` | integer | 1 only on 11 Dispel and Teleport skills; by its name an action played before the cast | — | — | no | guessed | name only, no Rise reader found | 0..1, 2 distinct |
| `target_action` | `TargetAction` | integer | 1: the skill is closed until the character unlocks it by its skill quest | — | — | no | verified | client code 0x145799DB0 (`IsOpenSkill`): with 1 the skill must be in `MMO_Native_Player.SkillQuest`; all 140 skill quests have it, and 5 rows without a quest (`Onslaught 2` twice, `Red Dragon Breath`, `Red Dragon Pyrestorm`, `Mana Infusion`), which stay closed | 0..1, 2 distinct |
| `self_effect` | `SelfEffect` | integer | Visual effect number on the caster; 0 = none | — | — | no | verified | 26 of 26 non-zero rows are keys of the pak VFX DataTables | 0..300025, 3 distinct |
| `flying_effect` | `FlyingEffect` | integer | Visual effect number of the projectile; 0 = none | — | — | no | verified | 191 of 193 non-zero rows are keys of the pak VFX DataTables | 0..400104, 56 distinct |
| `target_effect` | `TargetEffect` | integer | Visual effect number on the target; 0 = none | — | — | no | verified | 1867 of 1872 non-zero rows are keys of the pak VFX DataTables | 0..1012100, 596 distinct |
| `target_type` | `Moral` | integer | Who may be targeted: self, friend, party, enemy, area, corpse and so on | — | SkillMoral | no | verified | all 13 values exist in SDK enum `SkillMoral` | 1..37, 13 distinct |
| `required_skill_points` | `SkillLevel` | integer | Skill points needed in the category `skill_page_id % 10` (category 0: no point check in the client) | — | — | no | verified | client code 0x1456B555F compares it with the points of the category; see 4.2 | 0..85, 60 distinct |
| `skill_page_id` | `Skill` | integer | Skill page: class number * 10 + skill point category; 0, 1 and 10 = not a class skill | — | — | no | verified | client code 0x1456B54F5 splits it this way; 1217 skill tree entries agree; see 4.2 | 0..2128, 83 distinct |
| `mana_cost` | `Msp` | integer | Mana points the cast costs | — | — | no | verified | "Sacrifices 185 mana points" = 185; client code negates it and applies it after the cast (0x1457859D0) | 0..3000, 71 distinct |
| `health_cost` | `HP` | integer | By its name the HP cost; always 0 | — | — | no | guessed | no row uses it | always 0 |
| `item_group` | `ItemGroup` | integer | Weapon needed: 1 = dagger, 7 = bow, 11 = staff; 0 and 9 = open question | — | — | no | guessed | equals `EItemClass` / 10 (11 dagger, 70 bow, 110 staff) and fits the owning classes; client check not found | 0..11, 5 distinct |
| `required_item_id` | `UseItem` | integer | Item that must be in the inventory and is used up; 0 = none; 1 = not an item (132 rows, monster and event skills) | — | — | no | verified | client code 0x1457C262E looks for it with count >= 1; references see 3 | 0..889020000, 230 distinct |
| `cast_time` | `CastTime` | real | Cast time; 0 = instant | unresolved | — | no | verified | unit open: 15.0 took 1.44 s on the wire, 20.0 took 1.36 s (tenths of a second would be 1.5 and 2.0); see 5 | 0..40, 12 distinct |
| `cooldown_seconds` | `ReCastTime` | real | Cooldown of the skill | sec | — | no | verified | client multiplies it by 10^7 ticks per second (0x145774CB7); 53 of 67 "CD:" texts agree | 0..3600, 53 distinct |
| `success_rate` | `SuccessRate` | integer | Chance that the skill takes effect; 0..100, so probably percent | unresolved | — | no | guessed | range only; what is rolled is server logic | 0..100, 20 distinct |
| `first_effect_type` | `Type1` | integer | Number n of the first effect table `MAGIC_TYPEn`; 0 = none (passive and placed skills) | — | — | no | verified | see 4.3; no SDK enum | 0..18, 10 distinct |
| `second_effect_type` | `Type2` | integer | Number n of the second effect table; 0 = none | — | — | no | verified | see 4.3; value 25 has no table | 0..25, 6 distinct |
| `cast_range` | `Range` | real | Maximum distance to the target; 0 = self or weapon range; 10000 and 300000 = "any distance" | unresolved | — | no | verified | length unit open (metres fit: 25 and 35 for normal spells) | 0..300000, 19 distinct |
| `special_type` | `Etc` | integer | Special skill group: 1 monster, 100 mount race, 101 triggered, 102 triangle area, 104 snow war, 106 awakening skill | — | EMagicEtcTypes | no | verified | all 7 values exist in SDK enum `EMagicEtcTypes`; all 24 trigger skills have 101 | 0..106, 7 distinct |
| `use_standing` | `UseStanding` | integer | By its name: castable only while standing; always 0 | — | — | no | guessed | no row uses it | always 0 |
| `stamina_cost` | `mStamina` | integer | By its name a stamina cost; always 0 | — | — | no | guessed | no row uses it | always 0 |
| `animation_break_success_rate` | `AnimBreakSuccessRate` | integer | Chance to interrupt the animation of the target; 0..8000, so probably 1/10000 | unresolved | — | no | guessed | name and range only | 0..8000, 7 distinct |

### 2a. Guessed columns

`before_action`, `health_cost`, `item_group`, `success_rate`, `use_standing`, `stamina_cost`, `animation_break_success_rate`. The values are exact; only their meaning is a guess. They are the observation list for the combat phase (K33).

### 2b. Source columns not imported

| Source column | In RAM file | In schema | Reason |
|---|---|---|---|
| `RegItem` | no | no | SDK struct member only (`MAGIC_TABLE.RegItem`), not a column of the SQLite table, so the client never fills it; `ro-ramtables` exports only schema columns. The older `live_ram` file had it with 0 in all 1891 rows; the client code at 0x1457C267C checks it as a second required item |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `magic_pkey` | `(magic_id)` | 1891 rows, 1891 distinct values, no duplicates |
| Foreign key to the type tables | none | `first_effect_type`/`second_effect_type` + `magic_id` → `magic_type_1` ... `magic_type_18` | polymorphic, and 59 references have no row (4.3) |
| Foreign key to the item table | none | planned `required_item_id` → `content.item(item_id)` (14b), checked by the import report | 376 rows hold a value above 1 (1 = not an item, 132 rows). Against the full item numbers of `ITEMBASE` and all `ITEMEXT_0..44` (ro-ramtables): 369 exist, 7 do not (381001000, 389082000, 389340000, 389350000, 389360000, 389400000, 399285000) |
| Foreign key to the skill tree | none | planned `skill_page_id` → `content.skill_tree_page(skill_page_id)` (14g; the DataTable row key, not `PageNo`), checked by the import report | 1756 of 1891 rows name an existing page; the value 1 (135 rows) is no page |
| Reference to the projectile effects | none | `flying_effect` → `content.magic_flying_effect(flying_effect_id)` (14g); 0 = none | 191 of 193 non-zero rows have a row; the value 193 (2 rows) has none. No database key (14g `magic_flying_effect.md` 3); checked at server start |
| Index | none | | the content is read completely at boot (spec 11.4); no query by another column |

## 4. Decisions

### 4.1 Skill numbers: obfuscated and plain

- Rise stores every skill number XORed with the constant `0x01CD90DF` (30249183). The obfuscated number is the one on the wire, in the skill tree, in the skill quests and in all `MAGIC*` keys. `magic_id` stores it unchanged.
- The plain number is readable: `class * 1000 + n` for class skills (109535 = Magician), 300xxx-320xxx monster and event skills, 490xxx-505xxx items, 4913xx mounts, 491001-491136 pets, 5211xx emotes.
- Proof: the client code contains the constant in three places. 0x14578B580 converts a number, 0x145534535 builds `(class * 1000 + 3) XOR constant`, 0x1457C261E compares the plain number with 400000. Data: for 703 skills the result equals `MagicIcon`, for 156 of 223 rows it equals `MAGIC_TYPE18.SkillId`.
- Consequence: the plain number is not stored. `ro-content` computes it where it is needed (logs, admin panel). The constant belongs into the protocol catalog (Task 9), per client build.
- `MAGIC_TYPE18.SkillId` is the only column of this group in plain numbers; therefore it is not called `magic_id`.

### 4.2 Class, category and level

The class of a skill is in `skill_page_id`, not in its number:

- `skill_page_id / 10` = class number (`EPlayerClass`, 101..112 Lunaskar, 201..212 Protean); `/ 1000` = nation; `% 10` = category (`SkillPointCategory`: 0 free, 5, 6, 7 = the three trees, 8 = master; 9 exists on one skill per Warlord/Knight without an enum name).
- `required_skill_points` = skill points needed in that category. Categories 5 to 7 allow up to the character level, category 8 only `level - 60` and only for the master classes (106, 108, 110, 112 and 2xx); the first-job classes 101..104 cannot spend points (client code 0x1457C24B0). The 140 skill quests confirm it: the class always equals `skill_page_id / 10`; the quest level is `required_skill_points` in all 98 quests of categories 5 to 7 and `required_skill_points + 60` in all 18 quests of category 8 (24 quests give no level).
- For 8 skills the number prefix and the page disagree (for example plain 210674 "Icy Trail" has page 1106). The skill quests follow the page, so the page decides.

Class skills (plain prefix 101..212), the same for both nations unless noted:

| Class family | Numbers | First job | Second job | Master | Trees 5 / 6 / 7 |
|---|---|---:|---:|---:|---|
| Warrior | x01, x05, x06 | 5 | 30 | 71 | Attack / Defense / Knight (master only) |
| Rogue | x02, x07, x08 | 7 | 40 | 71 | Archer / Assassination / Scout |
| Mage | x03, x09, x10 | 7 | 64 Lunaskar, 65 Protean | 102 | Fire / Ice / Lightning |
| Priest | x04, x11, x12 | 9 | 90 Lunaskar, 91 Protean | 123 | Heal / Buffer / Debuffer |
| **Kurian** | x13, x14, x15 | **0** | **0** | **0** | 26 skill tree pages name 254 skills, none exists in `MAGIC` |

Holes:

- **Kurian (K37):** this client cannot create, select or show a Kurian. `CharacterClass` has only Warrior, Rogue, Mage, Priest; `DT_CharacterGenderDefineGroupDB` has 16 rows, all of these four; `ClassRace` (0..16) has no Kurian race; `DT_CharacterCreateWindowData` has 4 class descriptions; `EPlayerClass` has no Kurian value; none of the 140 skill quests is for a Kurian; no `ITEMBASE.Class` is 13..15; `EItemClass` has no claw class (although `ITEMEXT` has `JamadarAC` and a "Claw Defense Scroll" exists). What exists are leftovers: `ClassType` has `ClassPortu` 13/14/15 (Portu is the El Morad name of Kurian), the armor mesh struct has `KARUS_KURIAN` and `ELMORAD_PORTU` slots, `MAGIC_TYPE1`/`MAGIC_TYPE2` have Kurian columns, and 26 skill tree pages name 254 skills that are not in `MAGIC`. The `COEFFICIENT` rows 113..115 and 213..215 are copies of Warrior rows (113 = 213 = 101, 114 = 214 = 105, 115 = 215 = 106 except `health_cost`), so they are placeholders, not Kurian data.
- Lunaskar Magician "Hatred" (plain 109556) is stored under the plain number 1 (`magic_id` 30249182). Its `MAGIC_TYPE3` row still has the key of 109556. So the skill has no effect row and the effect row has no skill. This is an official data error and is kept (K33).
- The extra Protean Priest skill is "TestSkill" (211775). The second "Freezing Aura" (210679) exists only for Protean and has page 0.
- Class skills without their effect row: "Thunderbolt" (107566, 207566), "Dash" (102010, 202010), Protean "Thunder Shock" (209703, both types), "Hatred" (above). The server gives "Dash" (K318), the last two, and the 12 dragon skills without a stun row, the row of their twin ([`magic_effect_row_copy.md`](magic_effect_row_copy.md), `guessed`).
- The skill tree also names 174 skills of the other classes, items and unknown prefixes that are not in `MAGIC` (leftovers, mostly pages `xxx9`).

### 4.3 How a skill finds its effect rows

Key of every type table = `magic_id`. `first_effect_type` and `second_effect_type` say which tables apply. Counted with the complete `MAGIC_TYPE18` (223 rows):

| Type n | Table | Rows | Skills via `first_effect_type` (without row) | Skills via `second_effect_type` (without row) | Rows without a skill | Rows whose skill does not name n |
|---|---|---:|---:|---:|---:|---:|
| 1 | [`magic_type_1`](magic_type_1.md) | 276 | 274 (0) | 1 (1) | 0 | 2 |
| 2 | [`magic_type_2`](magic_type_2.md) | 86 | 82 (2) | 0 | 0 | 6 |
| 3 | [`magic_type_3`](magic_type_3.md) | 665 | 610 (2) | 46 (0) | 4 | 7 |
| 4 | [`magic_type_4`](magic_type_4.md) | 740 | 511 (14) | 106 (14) | 5 | 146 |
| 5 | [`magic_type_5`](magic_type_5.md) | 26 | 24 (0) | 0 | 1 | 1 |
| 6 | [`magic_type_6`](magic_type_6.md) | 1 | 0 | 0 | 1 | 0 |
| 7 | [`magic_type_7`](magic_type_7.md) | 18 | 18 (0) | 0 | 0 | 0 |
| 8 | [`magic_type_8`](magic_type_8.md) | 33 | 33 (0) | 0 | 0 | 0 |
| 9 | [`magic_type_9`](magic_type_9.md) | 17 | 15 (0) | 2 (0) | 0 | 0 |
| 18 | [`magic_type_18`](magic_type_18.md) | 223 | 245 (26) | 0 | 0 | 4 |
| 25 | no such table | — | 0 | 2 (2) | — | — |

- 156 skills have two types, 78 have none, 79 have `first_effect_type = 0`.
- Without a row: 44 via `first_effect_type`, 15 via `second_effect_type`, plus the 2 skills with type 25 ("Blood Sacrifice"; its numbers are in `MAGIC_TYPE3`). By kind: 26 pets named "Otto", 10 mount race "Skil1", 13 monster skills, 1 transformation scroll, 2 internal "Actor Shocking Footsteps", the class skills listed in 4.2.
- The 146 unnamed `MAGIC_TYPE4` rows matter: 55 belong to passive skills (`first_effect_type = 0`), 80 to damage spells (74 of them hold a stun, mostly lightning spells). So the server must look a row up by `magic_id` and not only by type; whether it is applied is question 2.
- Charge counters are separate: [`magic_trigger`](magic_trigger.md), found by `base_id = magic_id`.
- Because of these counts there is no foreign key. The import report lists every violation (gap list, Task 21).

### 4.4 Completeness of the rows

All 12 tables are read from the output of `tools/ro-ramtables` (Task 13b), which is authoritative (`live-ram-tables.md`): every table is byte-identical in both client dumps of 2026-12-03 and complete. Compared with the older prototype files `live_ram_MAGIC*.jsonl`: equal in all rows and values, except `MAGIC_TYPE18` (wrong slot size there, see [magic_type_18.md](magic_type_18.md) 4.3) and the SDK-only member `RegItem` of `MAGIC` (not exported, see 2b). The RAM column names now follow the schema spelling (`HP`, `HitRate`, `AC`, `skillID` ...); the mappings use them.

### 4.5 Texts

- All texts are valid Unicode (UTF-16 in RAM, UTF-8 in the file, no replacement characters). The language is English; 40 names, 1 `korean_name` and 1 description contain Turkish letters (developer notes of monster skills, up to 280 characters).
- `korean_name` contains no Korean. There is no second language: no row has a translation.
- No known packet carries a skill name; the client shows its own table. The server needs the texts only for logs and the admin panel. They are imported because they cost nothing and the parity check stays complete.

### 4.6 Behavior reference for the combat phase (KO)

User decision 2026-12-07: "all similar skills exist in KO; take the inspiration from there". For the implementation of the combat phase this means:

- **Data stays Rise (K40):** every value comes from these tables. Nothing from KO or HDKO replaces or fills a Rise value.
- **Behavior reference is KO:** how a skill of each type is processed (order of checks, cast and cooldown flow, how `MAGIC_TYPE1..9` rows are applied, durations, stacking, what a `buff_type` does) is taken from the KO handling of the same type, as implemented in HDKO (`C:/ko/hdko/Server/game/magic/MagicEngine.*`, `game/common/constants/Magic.h`). The skill names of Rise and KO match in large parts (1259 of the 1891 plain numbers exist in HDKO `magics`).
- **Rise-specific parts have no KO model:** `magic_type_18` (actors, mounts, pets, emotes), `magic_trigger` (charges), the obfuscated numbers (4.1) and the skill page system (4.2). They are designed from Rise data and observation.
- **Observation decides (K33):** where KO behavior and an official Rise session differ, Rise wins. Every behavior taken from KO is `guessed` until it is observed; the open questions of each table are the list to check first.

### 4.7 HDKO comparison and added columns

User decision 2026-12-07: add the columns that HDKO has and the server will plausibly need. Every HDKO table of this group was compared column by column (`magics`, `magic_type1` .. `magic_type9`; SELECT only).

**Pattern (K52):** the imported tables keep exactly the Rise columns. A value the operator sets lives in a companion table `<parent>_server_setting` with the primary key `magic_id` and one nullable column per setting. A row exists only when the operator sets something. The server reads the setting when it is present and not NULL, otherwise it uses the Rise behavior. The import never touches these tables (R-DATA-4). Their column comment is `HDKO: <table.column>` (N-24).

| Table | Column | HDKO source | Why |
|---|---|---|---|
| `magic_server_setting` | `ice_lightning_status_rate` | magics.ice_light_rate | inspired by HDKO magics.ice_light_rate (124 of 4558 HDKO rows set it; HDKO MagicEngine CheckIceLightSpeed). Rise puts slow and stun into MAGIC_TYPE4 rows that 80 damage spells do not name (open question 2), so the server may need such a chance |
| `magic_server_setting` | `is_operator_skill` | magics.isopskill | inspired by HDKO magics.isopskill (383 HDKO rows). Rise has GM authorities (AuthorityTypes 0, 250) and GM skills such as "Sigil of Monster Summon", but no flag in MAGIC |
| `magic_type_1_server_setting` | `player_damage_percent` | magic_type1.adddmgperctouser | inspired by HDKO magic_type1.adddmgperctouser (PvP multiplier, 38 HDKO rows not 100). A server balance setting for PvP |
| `magic_type_1_server_setting` | `monster_damage_percent` | magic_type1.adddmgperctonpc | inspired by HDKO magic_type1.adddmgperctonpc (PvE multiplier) |
| `magic_type_2_server_setting` | `player_damage_percent` | magic_type2.adddmgperctouser | inspired by HDKO magic_type2.adddmgperctouser (PvP multiplier) |
| `magic_type_2_server_setting` | `monster_damage_percent` | magic_type2.adddmgperctonpc | inspired by HDKO magic_type2.adddmgperctonpc (PvE multiplier) |
| `magic_type_3_server_setting` | `player_damage_percent` | magic_type3.adddmgperctouser | inspired by HDKO magic_type3.adddmgperctouser (PvP multiplier, 111 HDKO rows not 100) |
| `magic_type_3_server_setting` | `monster_damage_percent` | magic_type3.adddmgperctonpc | inspired by HDKO magic_type3.adddmgperctonpc (PvE multiplier) |
| `magic_type_4_server_setting` | `is_passive_ability` | magic_type4.isabilty | inspired by HDKO magic_type4.isabilty (HDKO GameData loads passives by it). Rise marks passives only by first_effect_type 0 and "(Passive)" in the text (55 rows, magic.md 4.3) |

Not added:

- `magics.t_1` (cast type flag of the KO cast bar): KO mechanic; Rise decides by `cast_time`
- `magics.ssp` (stamina cost): Rise already has `mStamina` (`stamina_cost`)
- `magics.skillcheck`: 0 in all 4558 HDKO rows, no purpose
- `magic_type4.name`: the name is in `magic`
- `magic_type4.magic_attack_stat`: HDKO name for the charisma column, which Rise has
- `magic_type5..9`: every HDKO column has a Rise column
- `magic_type18`, `magic_trigger`: HDKO has no counterpart

### 4.8 Decision list

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `Skill` → `skill_page_id` | the bare word says nothing; Rise calls the same number `PageNo` in `SkillTreeInfoDT` | SDK, 4.2 |
| 2 | `ReCastTime` → `cooldown_seconds` | "recast time" is the cooldown; unit proven | SDK, client code |
| 3 | `mStamina` → `stamina_cost`; `UseItem` → `required_item_id` | N-8, N-9 | naming standard |
| 4 | No columns for class, nation, category or plain number | they follow from two stored numbers; a copy could only become wrong | 4.1, 4.2 |
| 5 | All integer columns are `integer` (`ItemGroup` too: SQLite INT, SDK uint8) | SQLite declares some as TINYINT/SMALLINT, the SDK struct as int32. A column must not be narrower than any declaration (2.2) | schema, SDK |
| 6 | Constant columns (`health_cost`, `use_standing`, `stamina_cost`) are kept | no silent loss; a patch may use them | contract |
| 7 | Table name `magic` (Rise: `MAGIC`) | user decision 2026-12-07: skill tables keep the Rise table names; primary key `magic_id` by N-9 (it replaces the shared identifier `magic_id` of the design contract) | user, naming standard 5 |
| 8 | Server settings in the companion table `magic_server_setting` (`ice_lightning_status_rate`, `is_operator_skill`), not in this table | decision K52: values the operator sets live in separate tables that the import never touches; this table keeps exactly the Rise columns. Pattern: [magic.md](magic.md) 4.7 | K52, user |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of `cast_time`. Two wire samples: 15.0 → 1.44 s, 20.0 → 1.36 s | cast validation (combat phase) | official session: cast skills with 10.0, 15.0, 20.0 and 40.0 with and without cast speed bonus |
| 2 | Are effect rows applied whose type is not named by the skill (146 in `magic_type_4`, 20 in the others)? | combat phase | observe plain 109009 "Lightning Shock" (type 3 only, but a 3 s stun row) |
| 3 | Meaning of `item_group` 0 and 9. Class data suggests 0 = melee weapon, 9 = no weapon needed | weapon check | observe a warrior skill without a weapon |
| 4 | Length unit of `cast_range`; rule for 0 | range check | observe the maximum distance of a 25.0 spell |
| 5 | Unit of `success_rate` and `animation_break_success_rate` | combat phase | observation |
| 6 | Type 25 (2 skills) has no client table | Blood Sacrifice | observation; server-side type |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0 (1891 rows).
- **Sample row:** key `29923582` (plain 329761, "Actor Shocking Footsteps") equals the source row column by column.
- **Mapping vs migration:** the columns and types of the mapping equal `information_schema.columns`; the table comment equals the one above.
- **Enum values:** every value of the enum columns exists in `EMagicEtcTypes`, `SkillMoral`.
- **Reference report:** the violation counts of 4.3 are printed by the import and equal this document.
