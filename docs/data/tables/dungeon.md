# `content.dungeon` — dungeons: zone port, title and maximum players per mode

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/dungeon.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K66) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 9 -> 9 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Dungeon/DT_DungeonInfoDB` (one record per path, P66) | rows | verified |
| SDK struct | `DungeonsInfoDT` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| RPC | `Server_RegisterIntoDungeonMap(dungeonPort, DungeonType, DungeonDifficulty, PlayersCounter)`, `ServerGroupDungeonPoolReg`, `ServerGetDungoenRemainingEntrance` (`c2s-rpc-registry.json`) | `dungeonPort` = `ZoneMainPort` | verified |
| Enum | `EDungeonType` (solo, group, clan, raid), `EDungeonDifficulty` (normal, hard, hell, death, heroes, ...) | | verified |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | `ZoneMainPort` | integer | port the client sends as dungeonPort | — | — | no | verified | ZoneMainPort = the RPC dungeonPort = the zone number (ZonePort); unique (9 of 9); 17000 is also the LevelNumber of teleport gate DarkValleyWAR; checked reference to content.zone_definition (14f, server-owned): reported by the import, no database key (R-DATA-4) |
| `dungeon_key` | `_row` | text | row key | — | — | no | verified | row key 1..6, 1_0, 1_1, 4_0 |
| `level_name` | `DungeonMapEditorName` | text | level name (DungeonMapEditorName) | — | — | no | verified | DungeonMapEditorName: level name (Bdv_MapV001, L_LavaDungeon, ...); 3 of 9 equal a world map package (14f) |
| `title` | `DungeonTitle` | text | dungeon name | — | — | no | verified |  |
| `solo_maximum_players` | `DungeonSoloMaxPlayers` | integer | players in solo mode | — | — | no | verified |  |
| `group_maximum_players` | `DungeonGroupMaxPlayers` | integer | players in group mode | — | — | no | verified |  |
| `clan_maximum_players` | `DungeonClanMaxPlayers` | integer | players in clan mode | — | — | no | verified |  |
| `raid_maximum_players` | `DungeonRaidMaxPlayers` | integer | players in raid mode | — | — | no | verified | 0 in every row |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `dungeon_pkey` | `(zone_id)` | 9 distinct; the wire identifies a dungeon by it (dungeonPort) |
| Checked reference | none (no database key) | `zone_id` -> server-owned `content.zone_definition(zone_id)` (14f) | checked by the loader and the import report (R-DATA-4); `[[reference]]` with `expected_violations = 0`: 15500 (Dragon's Lair) has its zone row since K316 (content 0550; it was provisional zone -5 before) |
| Unique | `dungeon_dungeon_key_key` | `(dungeon_key)` | 9 distinct |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Rise name `DT_DungeonInfoDB` / `DungeonsInfoDT`; proposed `dungeon`. | data | DataTable, SDK |
| 2 | Key = `ZoneMainPort`, named `zone_id` (cross-group ruling, §1b #9): the same Rise value as ZonePort and the zone number; the RPCs call it `dungeonPort`; 17000 is also the zone number of a teleport gate. 14h `character_dungeon_entry` references this table. | data | DataTable, SDK |
| 3 | `DungeonMapEditorName` -> `level_name` (it names a level, not a zone). | data | DataTable, SDK |
| 4 | `DungeonInfoText` is asserted empty; images, colours and `BottomEffect` dropped as UI. | data | DataTable, SDK |
| 5 | Designed now although the behaviour comes in Phase 7 (K44); 14h needs the maximum players and level ranges. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | A max players value of 0 means "mode not offered" (4 dungeons have only one non-zero mode); confirm by observation. | nothing in Phase 0 | observation (K33) |
| 2 | **Answered (K316, content 0550):** dungeon 15500 (Dragon's Lair) has its row in `content.zone_definition`, copied from the provisional zone -5, so the checked reference `zone_id -> content.zone_definition` has no violation (`expected_violations = 0`). Before K316, 14f seeded it as provisional zone -5 only. | nothing in Phase 0 (no database key; the import report lists it) | 14f zone seed / observation of the dungeon entry (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 15000: Bdv_MapV001, Land of Despair, solo 1.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).
