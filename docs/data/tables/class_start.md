# `content.class_start` — what a new character starts with

One row per choice the client offers on the creation screen (nation, race, class).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14a |
| Table status | guessed (weakest columns; `stat_status` and `vital_status` tell it per row) |
| Approval | 2026-12-07, K68 (`docs/data/tables/_approvals.md`) |
| Extractor | `class_start`, section 1d |
| Rows | 16 combinations → 16 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `/Game/MMO/DataTables/Character/DT_CharacterGenderDefineGroupDB` (16 rows) in `data/database/pak_mmo_datatables.jsonl` | which race belongs to which nation and class family | verified |
| Client map actors | `PlayerTown_C` in `L_Dorion` with `LevelNumber` 7000, one per nation, in `data/levels/level-actors.jsonl` | start zone and position | verified as map data, guessed as start point |
| Captured level-1 values | official captures; the 28 values stand in `tools/ro-import/tests/group_14a/extractor.rs` | known stats, HP, SP; a test compares them with the rows | observed |
| Live RAM rows | `dump_ram_COEFFICIENT.jsonl` | `Hp`, `Mp`, `Sp` factors | verified |
| Live RAM rows | `dump_ram_DMCharacterData.jsonl` (48 Deathmatch templates) | stat values that no build ever raises | verified |
| TCP captures | `tests/pcap-golden/frames.jsonl`, `logs/decoded/proxy-zone-*-s2c.jsonl` | 111 distinct player states (0x03/05: class, level, HP, MP, maximum weight), two characters' own stats (0x31, 0x13/02) | observed |

`LEVEL_UP` contributes nothing to level-1 values: it has only `Level` and `MaxExp`. It is not an input.

### 1b. Inspiration (HDKO, K40)

none. `create_new_character_values` holds zeros for the level-1 stats and 10000 gold; neither is taken.

### 1c. Level-1 values: derivation and test

Formulas, `L` = level, `STA`/`INT`/`STR` including item bonuses, `trunc` towards zero, `floor` on the integer division:

- max HP = trunc(`hp` (`health_factor`)·L²·STA + 0.1·L·STA + floor(STA/5) + 20) + item HP
- classes with `mp` (`intelligence_mana_factor`) ≠ 0: t = INT + 30; max MP = trunc(`mp`·L²·t + 0.2·L·t + floor(t/5) + 20) + item MP
- classes with `SP` (`stamina_mana_factor`) ≠ 0: max SP = trunc(`SP`·L²·STA + 0.1·L·STA + floor(STA/5)) + item MP
- maximum weight = (STR + L)·50 + weight bonus
- all stats + unspent points = 300 + 3·(min(L,60) − 1) + 5·max(0, L − 60)

**Test of the formulas on known characters: error 0 in all seven cases.**

| Captured character | HP | MP or SP | Weight |
|---|---|---|---|
| class 106 and 206, level 1 (3 actors) | 41 | 21 | 3550 |
| class 106, level 2 | 48 | 28 | 4250 |
| class 208, level 1 | 36 | 16 | 3050 |
| class 108, level 63 | 1065 | 1545 | 6150 |
| class 112, level 57, own stats known | 816 | 1964 | 15050 |
| class 112, level 82, own stats known | 4154 | 3336 | 19350 |
| class 112, level 85, no equipment | 1583 | 5402 | 17000 |

How strong this test is: for the level-57 and level-82 characters all inputs were sent by the server, so these are independent proofs. For the other five the stats are not sent; they were solved from these numbers, and the proof is that whole-number stats satisfy more equations than there are unknowns (HP and SP with one STA; for the level-85 character also the stat total 602).

The formulas need base stats. These were found as follows (points can only be added, so the smallest value seen is an upper bound of the base value):

| Class | STR | STA | DEX | INT | CHA | Free | HP | MP/SP | How sure |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Warrior | 70 | 70 | 60 | 50 | 40 | 10 | 41 | 21 | **observed.** Weight 3550 gives STR 70. At level 1 HP and SP allow STA 70–74; at level 2 weight gives STR 83, HP allows STA 70–71 and SP 28 then fixes 70, which leaves 150 of 303; the template minima 60 + 50 + 40 are exactly 150. 83 = 70 + 10 free points + 3 for the level |
| Rogue | 60 | 55 | 70 | 55 | 50 | 10 | 36 | 16 | HP and SP **observed**, stats **guessed.** Weight 3050 gives STR 60; HP and SP allow STA 55–58; STA + DEX = 125. 55 is the only multiple of 5 in the range, as all other known base values are |
| Priest | 50 | 60 | 55 | 75 | 50 | 10 | 38 | 62 | **guessed.** DEX and CHA are certain (the naked level-85 character leaves exactly 105). INT 75 in both own-stat captures and all attacker templates. STR + STA = 110 in all of them; the level-57 character has STA 60, so STR ≥ 50 |
| Mage | 50 | 40 | 50 | 75 | 75 | 10 | 32 | 62 | **guessed.** STR, STA, DEX are template minima; the remaining 150 is split equally between INT and CHA, which every template raises. A captured level-78 mage limits INT to 92 |

**Test of the stat derivation.** The same rule (template minima, rest of 290 split equally over the two raised stats), applied without looking at the captures:

| Class | Result of the rule | Known | Error |
|---|---|---|---|
| Warrior | 70/70/60/50/40, HP 41, SP 21 | the same | 0 |
| Rogue | STA 62, DEX 63, HP 38, SP 18 | STA 55–58, HP 36, SP 16 | HP +2, SP +2 |

So expect an error of a few points for the mage. Its MP would be 58 to 68 for any INT from 65 to 91; HP 32 is the upper limit because STA cannot be above 40. For the priest the data bound STA only to 8–60 (STR + STA = 110, STR at most 102), so HP lies between 21 and 38; 38 is the value at the upper bound that the level-57 character shows.

### 1d. Extractor `class_start`

- **Inputs** (exactly these three files, all made by tools of this repository from a client build): `data/database/pak_mmo_datatables.jsonl`, `data/levels/level-actors.jsonl`, `dump_ram_COEFFICIENT.jsonl`. Until 2026-12-22 the first two were the prototype's `character-creation-rules.json` and `character-initial-values.json`; the rows are the same (`docs/data/live-ram-tables.md`, "The prototype's files").
- **Params:** `start_zone` (7000, guessed: section 2a), `stat_total` (300, the formula of 1c at level 1), `stat_points` and, for each of `warrior`, `rogue`, `mage`, `priest` (= request class 0–3): `<family>_strength`, `_stamina`, `_dexterity`, `_intelligence`, `_charisma` (integers), `_stat_status`, `_vital_status` (strings). All 31 are required.
- **Output:** one row per row of the race DataTable, ordered by `race`.

| Field | Type | Value |
|---|---|---|
| `race`, `nation`, `character_class` | integer | `Race`, `Nation`, `Class` of the DataTable row, by the catalog enums `ClassRace`, `Nation`, `CharacterClass` |
| `class` | integer | 100 · `nation` + 6 + 2 · `character_class` (decision 3) |
| `strength` … `charisma`, `stat_points`, `stat_status`, `vital_status` | integer, string | params of the family |
| `maximum_health`, `maximum_mana` | integer | formulas of 1c with L = 1, no items, in `f64`, with the factors of the COEFFICIENT row of `class` |
| `zone`, `x`, `y`, `z`, `yaw`, `randomRadius` | integer, float | the start actor of `L_Dorion` with the nation in `TownNation` and `start_zone` in `LevelNumber`: the place of its root component and `RandomRadius` |

- **Errors:** stats + `stat_points` ≠ `stat_total`; missing input; unknown or missing param; status not `verified`, `observed` or `guessed`; no or two records of the race DataTable, no rows, a race twice, a value that is not in its enum; a class without COEFFICIENT row or with two; a nation with no or two start actors; an attached root component; a COEFFICIENT row whose `Mp` and `Sp` are not exactly one non-zero (the formula would be ambiguous); an input path that is neither used nor dropped.
- **Captured values:** what the official server sent does not change with a client build, so it is no input of the import. The test `the_start_values_agree_with_everything_the_official_server_sent` compares it with the rows (56 comparisons).
- **Dropped:** every other DataTable and level, unparsed; `gender` (follows from `race`); the 16 start actors of `L_Dorion` for other zones and the unread values of the two (`content.map_start_point`); weapon factors, `Ac`, `Hitrate`, `Evasionrate` and the rows of the 22 classes nobody can create (`content.class_coefficient`).

## 2. Columns

`legalCombos` and `startLocation` below are the names in the prototype's creation rules, which the column comments of the database keep. The same values now come from the sources of 1a.

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `race` | `legalCombos[].race` | integer | race, includes class family and sex | — | ClassRace | no | verified | 16 of 17 races; `Human_Warrior_Male` (1) is not offered |
| `nation` | `.nation` | integer | nation | — | Nation | no | verified | 1 or 2 |
| `character_class` | `.classid` | integer | class as the client sends it in `create-character` | — | CharacterClass | no | verified | 0–3 |
| `class` | `.class` | integer | class id stored for the character | — | EPlayerClass | no | guessed | decision 3 |
| `strength` | derived | integer | base stat at level 1 | — | — | no | guessed | per row: `stat_status` |
| `stamina` | derived | integer | same | — | — | no | guessed | same |
| `dexterity` | derived | integer | same | — | — | no | guessed | same |
| `intelligence` | derived | integer | same | — | — | no | guessed | same |
| `charisma` | derived | integer | same | — | — | no | guessed | same |
| `stat_points` | derived | integer | unspent stat points | — | — | no | guessed | 10; same |
| `stat_status` | — | text | status of the six values before it | — | — | no | verified | warrior observed, others guessed |
| `maximum_health` | derived | integer | maximum HP at level 1 without items | — | — | no | guessed | per row: `vital_status` |
| `maximum_mana` | derived | integer | maximum MP or SP at level 1 without items | — | — | no | guessed | same |
| `vital_status` | — | text | status of `maximum_health` and `maximum_mana` | — | — | no | verified | warrior and rogue observed, mage and priest guessed |
| `zone_id` | `startLocation[].zone` | integer | start zone | — | — | no | guessed | 7000 (Dorion) |
| `position_x`, `position_y`, `position_z` | `.x`, `.y`, `.z` | double precision | centre of the start area, cm | — | — | no | guessed | UE5 vectors are double |
| `rotation_yaw` | `.yaw` | real | facing, degrees | — | — | no | guessed | 0 |
| `random_radius` | `.randomRadius` | real | radius around the centre, cm | — | — | no | guessed | SDK `MMOPlayerStart.RandomRadius` |

### 2a. Guessed columns

`class` (for 108, 110, 112, 210, 212), all stats except the warrior's, `maximum_health`/`maximum_mana` of mage and priest, start zone and position.

### 2b. Source columns not imported

See the dropped paths in 1d.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `class_start_pkey` | `(race)` | 16 distinct races in 16 rows; a race belongs to one nation and one class |
| Unique | `class_start_race_nation_class_key` | `(race, nation, class)` | target of `game.character_race_nation_class_fkey`; unique because `race` alone is |
| Foreign key | `class_start_class_fkey` | `class → content.class_coefficient(class)` `ON DELETE RESTRICT` | 0 violations |
| Index | `class_start_class_idx` | `(class)` | N-28 |

`zone_id → content.zone_definition(zone_id)` (14f) is not a foreign key: an imported table must not depend on a server-owned one. The content loader checks it at start.

A request is legal if a row has its `race`, `nation` and `character_class`.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One row per race, although stats depend only on the class | the table then also answers "is this combination allowed" and needs no second table | 16 rows |
| 2 | **No row for Kurian.** This client cannot create one: `CharacterClass` (request field) and `EPlayerClass` have no Kurian, the gender/race DataTable has no Kurian row and `ClassRace` no Kurian race, the creation window offers none, and (14c review) there is no Kurian race model slot, skill quest or equipment. What remains is Knight Online residue: `ClassType` with Portu 13–15, skill columns `sHitForKurians` and similar, the mesh slot `KARUS_KURIAN`, and the COEFFICIENT rows 113–115/213–215, copies of warrior rows. With the formulas and warrior stats, class 115 would start with HP 41 and SP 21 | decided: K45, the four classes are open from the start, Kurian waits for a client patch. A Kurian race would only add rows, no column | enum dump, creation DataTable, 14c review |
| 3 | New characters get the class ids 106, 108, 110, 112 and 206, 208, 210, 212 (100·nation + 6 + 2·`character_class`), not 101–104 | captured level-1 actors are 106, 206 and 208; all 111 captured states have one of these even ids | captures |
| 4 | The base values stand as params in the mapping, not in a source file | no client file contains them; a correction is then a reviewed one-line change next to its status | K37 |
| 5 | HP and MP are stored although they can be computed | they are the values the guess is checked against when a level-1 mage or priest is observed | K33 |
| 6 | Re-import is an upsert by `race`, never delete-and-reload: `game.character` references the rows through its combination key. A combination missing in a new build stops the import if a character uses it (spec §11.1.1) | references from `game` | spec §11.1.1 |
| 7 | Column names are full English words (K53): `intelligence` instead of Rise `Intel` (N-10 is superseded), `maximum_health`, `position_x` | K53 | user |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Real level-1 stats of rogue, mage and priest | nothing; values are usable | create one character of each on the official server and record TCP 0x31 and 0x13/02 |
| 2 | Start gold, start items and start skill bar. Current assumption: none. Of the four captured level-1 characters one wears nothing; the others wear one or two items, three of the four items are event or costume items and one is unknown | nothing | same recording |
| 3 | Is the start point the centre or a random point within `random_radius`? | nothing | same recording |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `race = 8`: nation 1, `character_class` 0, class 106, 70/70/60/50/40, 10 points, HP 41, SP 21, zone 7000, x −103610.45.
- **Formulas:** a unit test of the extractor checks the seven characters of 1c.
- **Enum values:** every `race`, `nation`, `character_class`, `class` exists in its enum.
