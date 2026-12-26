# `content.deathmatch_character_data` — preset character (class loadout) used in Deathmatch / Snow War rooms

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (plain JSONL) |
| Rows | 48 -> 48 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `sqlite_master_game_db.sql`: DMCharacterData (25 columns) | columns and types | verified |
| Live RAM rows | `dump_ram_DMCharacterData.jsonl` (48 rows, 25 keys) | rows | verified |
| SDK struct | `DeathMatchCharacterData : TableRowBase` (size 0xA8) | shape | verified |
| pcap / client code | TCP 0x35 `deathMatchPresetEventId` selects rows by EventId (tcp-field-matrix) | use | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `deathmatch_preset_id` | `EventID` | integer | preset set (Rise calls it EventID): selected by TCP 0x35 deathMatchPresetEventId (1 in pcap); values 0..3. Not content.event_definition.event_id (14h) | — | — | no | verified |  |
| `job_id` | `JobID` | integer | preset id (1001..4007; the first digit groups Warrior 1, Rogue 2, Mage 3, Priest 4 by the Type text) | — | — | no | verified |  |
| `preset_name` | `Type` | text | preset name ("Warrior Attack", "Priest Support (Heal + Buff)") | — | — | no | verified | schema VARCHAR; renamed because "type" says nothing |
| `level` | `Level` | integer | character level of the preset (65 or 85) | — | — | no | verified |  |
| `awake_level` | `AwakeLevel` | integer | awakening level (10 in all rows) | — | — | no | verified |  |
| `skill_point_10` | `Skill_Point10` | integer | skill points in skill page 10 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_9` | `Skill_Point9` | integer | skill points in skill page 9 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_8` | `Skill_Point8` | integer | skill points in skill page 8 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_7` | `Skill_Point7` | integer | skill points in skill page 7 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_6` | `Skill_Point6` | integer | skill points in skill page 6 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_5` | `Skill_Point5` | integer | skill points in skill page 5 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_4` | `Skill_Point4` | integer | skill points in skill page 4 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_3` | `Skill_Point3` | integer | skill points in skill page 3 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_2` | `Skill_Point2` | integer | skill points in skill page 2 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_1` | `Skill_Point1` | integer | skill points in skill page 1 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `skill_point_0` | `Skill_Point0` | integer | skill points in skill page 0 | — | — | no | guessed | page meaning of the index inferred from the name; only 5..8 are non-zero |
| `charisma` | `Cha` | integer | charisma stat | — | — | no | verified |  |
| `intelligence` | `Intel` | integer | intelligence stat (N-10 keeps intel) | — | — | no | verified |  |
| `dexterity` | `Dex` | integer | dexterity stat | — | — | no | verified | JSONL key Dex, SDK dex |
| `stamina` | `Sta` | integer | stamina stat | — | — | no | verified |  |
| `strength` | `Strong` | integer | strength stat (source name Strong) | — | — | no | verified |  |
| `skill_bar_data` | `SkillBarData` | text | skill bar of the preset as stored: a 0x hex blob in 45 rows, JSON "eventSkillBar" in 3; the server reads both (`ro_content::deathmatch`): 8 bytes per place, little endian: bar u8, slot u8, two unused bytes, skill i32 (RE 7-13) | — | — | no | verified |  |
| `inventory_slots` | `InventorySlots` | text | inventory as a JSON document (InventorySlotInfo list); not decoded here | — | — | no | verified |  |
| `equipment_slots` | `EquipSlot` | text | equipment as a JSON document; not decoded here | — | — | no | verified |  |
| `bag_slots` | `BagSlot` | text | bag slots; empty string in all rows | — | — | no | verified |  |

### 2a. Guessed columns

- `skill_point_10`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_9`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_8`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_7`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_6`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_5`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_4`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_3`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_2`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_1`: page meaning of the index inferred from the name; only 5..8 are non-zero
- `skill_point_0`: page meaning of the index inferred from the name; only 5..8 are non-zero

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `deathmatch_character_data_pkey` | (deathmatch_preset_id, job_id, level) | 48 distinct; (deathmatch_preset_id, job_id) repeats 3 times (event 0, jobs 4005-4007 at levels 65 and 85) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | JSON and hex strings kept as text | the stored form is the Rise value; decoding into skill bar / inventory tables belongs to the event phase (Phase 7) | data / SDK |
| 2 | Type -> preset_name | renamed by meaning (N-2) | data / SDK |
| 3 | Strong -> strength, Cha -> charisma, Sta -> stamina, Dex -> dexterity | N-10; Rise spells these words in SET_ITEM | data / SDK |
| 4 | Set 0 (jobs 4005-4007, six rows) is offered nowhere | the client lists only the rows of the announced set, and no captured zone announces 0 | data / client code |
| 5 | Item serials of the documents are not used; a room draws new ones | 212 of 235 serials stand in more than one row | data |
| 6 | Skill bar places with a skill of another class stay empty | **28 of the 34 rows of sets 0, 1 and 2 hold no class skill their own class could cast in either nation** (rogues, mages and priests with the bar of class 112, 208 or 210); the other six fit one nation only. Snowball rows hold one common skill | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | closed by RE 7-13: records of `SKILLSHOTCUT` | – | – |
| 2 | Does the client use `SkillBarData` at all, and what bar does a player see officially? | nothing; the bar may start nearly empty | client code, recording |

## 6. Verification

- **Parity:** source rows = DB rows (48 -> 48); `ro-import report` diff 0.
- **Sample row:** (deathmatch_preset_id 1, job_id 1001, level 85): preset_name "Warrior Attack".
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
