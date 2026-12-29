# `content.map_level_setting` — global settings of a level (MMODeveloperSettings.WorldGlobalSettings): town spawn, teleport skill, mount, level type

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `ini_struct_list` (params section, key): input `data/levels/DefaultGame.ini`. Reads the lines `+<key>=(...)` of `[<section>]`, parses the UE struct text `Name=Value,...` (quoted strings, True/False, integers, enum entry names), converts enum names with the catalog enum of the SDK field type (LevelGlobalType -> ELevelGlobalType). One row per line in file order. Errors: unknown field name (not in SDK WorldGlobalSettings), unparsable value, unknown enum entry. Location: line number |
| Rows | 13 -> 13 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client config | `RiseOnline/Config/DefaultGame.ini` in the paks, section `[/Script/RiseOnline.MMODeveloperSettings]` (13 lines) | rows | verified |
| Memory dump | MMODeveloperSettings CDO in `RiseOnline_InZone_20261203_173509.dmp`: the same 13 rows | confirms the ini is what the client uses | verified |
| SDK struct | `WorldGlobalSettings : TableRowBase` | fields | verified |
| Enum | `ELevelGlobalType` | values | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_name` | `WordName` | text | level asset name (L_Dorion ...); source spelling WordName | — | — | no | verified |  |
| `is_town_player` | `isTownPlayer` | boolean | isTownPlayer (true in all rows) | — | — | no | guessed | meaning not traced |
| `is_teleport_skill` | `isTeleportSkill` | boolean | teleport skills allowed (false only in L_NarunTower) | — | — | no | guessed | name |
| `is_weather_setting` | `IsWeatherSetting` | boolean | weather settings active (client) | — | — | no | verified |  |
| `weather_season` | `WeatherSezon` | smallint | weather season (Turkish sezon = season) | — | — | no | verified |  |
| `is_random_weather_season` | `RandomWeatherSezon` | boolean | random season | — | — | no | verified |  |
| `is_start_random_weather_a` | `StartRandomWeatherA` | boolean | StartRandomWeatherA | — | — | no | guessed | meaning unresolved |
| `is_sky_setting` | `IsSkySetting` | boolean | sky settings active (client) | — | — | no | verified |  |
| `is_reset_position` | `IsResetPosition` | boolean | position is reset on login (false in L_ClanDungeon and L_Dorion) | — | — | no | guessed | name; behaviour not observed; not the login place (K406: a player continues where it left); loaded, unused, meaning open |
| `is_mount_skill` | `IsMountSkill` | boolean | mount skill level (true only in L_MountRace) | — | — | no | guessed | name |
| `is_castle_defense_war_map` | `IsCDWMap` | boolean | castle defense war map | — | — | no | verified |  |
| `is_skill_level_check` | `IsSkillLevelCheck` | boolean | IsSkillLevelCheck (false in all rows) | — | — | no | guessed | meaning not traced |
| `is_always_spawn_town` | `IsAlwaysSpawnTown` | boolean | players always (re)spawn in town (true only in L_RiseOfChampions) | — | — | no | guessed | name; used by its name (K404 (3)): no skill revive offer there |
| `is_snow_war_skill` | `IsSnowWarSkill` | boolean | snow war skill set | — | — | no | verified |  |
| `is_roba_skill` | `IsRobaSkill` | boolean | Roba skill set | — | — | no | verified |  |
| `level_global_type` | `LevelGlobalType` | smallint | level type (DefaultLevel, MountRaceLevel, DeathMatchLevel, ExileIslandLevel, CastleDefenseWarLevel, ...) | — | ELevelGlobalType | no | verified |  |

### 2a. Guessed columns

- `is_town_player`: meaning not traced
- `is_teleport_skill`: name
- `is_start_random_weather_a`: meaning unresolved
- `is_reset_position`: name; behaviour not observed
- `is_mount_skill`: name
- `is_skill_level_check`: meaning not traced
- `is_always_spawn_town`: name

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_level_setting_pkey` | (level_name) | 13 distinct |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Keyed by level asset name | the source keys by WordName = level asset name (L_Dorion). Asset names are unique among the 93 umaps, so map_start_point etc. join on the last segment of level_path; L_RiseOfChampions has a row but no level in the paks, so a derived level_path is not possible for every row | data / SDK |
| 2 | Snapshot extension needed | the ini is not in the Task 13 file list (approval D2) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Behaviour of IsResetPosition / IsAlwaysSpawnTown | respawn rules (Phase 2/3) | observation |

## 6. Verification

- **Parity:** source rows = DB rows (13 -> 13); `ro-import report` diff 0.
- **Sample row:** level_name "L_CastleDefenceWar": is_castle_defense_war_map true, level_global_type 4.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
