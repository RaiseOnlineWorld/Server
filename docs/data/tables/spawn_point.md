# `content.spawn_point` — one spawner or placed monster in a level: position, radius and switches; what it spawns is in spawn_point_entry

Mapping: [`../mapping/spawn_point.toml`](../mapping/spawn_point.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (position, radius, boss points and switches are not changed by the official server (LoadSlotDb replaces only monster, count and times); row status per row) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none; seed tool `level_spawner` (spawn_point.md section 7) |
| Rows | seed: 2494 actors (2257 spawners + 237 placed towers) in 29 levels, including the remade levels: 14f `content.zone_map` decides which level an instance loads (`level_selection` only / event / rotation / candidate, `is_default`); the seed covers all 29 levels with spawners (all have a zone_map row), and an instance spawns only the groups of the level it loaded (no level is excluded by assumption) |
| Depends on | spawn_group; 14f content.zone_map (via the group) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level export | IoStore .umap packages, 29 levels with spawners (throwaway export: 2257 spawner actors, 237 AICharacter_ChildKule_C towers, 388 bossPoint_C) | class, name, properties, root location | verified |
| SDK struct | SpawnMosterSlotInfo, SlotAIInfo, BossPointLocation, AISpawnInfo in RiseOnline-Win64-Shipping_SDK-Ingame.h | shape of the official server spawn row (ZoneID, SlotName, MapName, Radius, MonsterId, Count, RegTime, DisappearTime, PosX/Y/Z, MaxRegTime) | verified |
| Blueprint bytecode | BP_SpawnerSlot, bossSpawner, bossTimeSpawner, dungeonSpawner, boss_NPC_Base_Child, BP_NPC_Base, EventRoom_Dungeon (pak export with script data) | meaning of every flag and time | verified |
| World map POIs | data/worldmap/worldmap-pois.jsonl: 1390 Mob + 25 Boss | cross-check: every Mob/Boss POI equals a spawner of the level the world map was drawn from at the same x, y with the same monster (1415/1415) | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| npc_positions (13556 rows), monster_boss_random_spawns | position, count, range, regtime, direction per spawn | HDKO stores KO units without z; Rise has float cm with z and a radius | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | — | text | Level package the point stands in, as 14f `content.zone_map.level_path` (`/Game/Maps/Dorion/L_Dorion`) | — | — | no | verified | level package of the actor |
| `slot_object_name` | `SlotObjeName` | text | Name of the actor in the level; unique per level (2494 of 2494); equals SlotObjeName in every spawner | — | — | no | verified |  |
| `spawn_group_code` | — | text | Group the point belongs to (foreign key) | — | — | no | guessed | server: new |
| `spawner_class` | — | text | Rise blueprint class, verbatim (`BP_SpawnerSlot_C`, `bossSpawner_C`, `bossTimeSpawner_C`, `dungeonSpawner_C`, `PortalTimeSpawner_C`, `monomentSpawner_C`, `BP_DeadSpawnerSlot_C`, `EgyptionEventSpawner_C`, `EvennRoomActorSpawner_C`, `AICharacter_ChildKule_C` for placed towers) or `server` for operator rows; selects the spawn behaviour | — | — | no | verified | level actor class; list checked by the validation command, no CHECK (a patch may add a class) |
| `slot_name` | `SlotName` | text | Slot name the official server keys its spawn rows by (with ZoneID); quest kill tasks name it (14d); differs from the actor name in 251 rows; NULL for event-room actors and towers | — | — | yes | verified | FText source string |
| `map_label` | `MapName` | text | ZoneInfo name of the zone the slot was saved in (the editor writes it from GetInZone): `Cz`, `Dorion`, `MonsterStone3`; label only | — | — | yes | verified | BP GetInZone → MapName |
| `slot_zone_id` | `ZoneID` | integer | Zone number saved on the slot (ZoneInfo.m_nZoneNumber at authoring) and the first half of the key of the official spawn rows. Not a foreign key: it disagrees with 14f zone numbers in several levels (report section 11) | — | — | yes | verified | kept verbatim (K33); mismatches reported by the validation command |
| `position_x` | `PosX` | real | X position, cm (UE units) | — | — | no | verified | SpawnMosterSlotInfo.PosX float; root component location; all f32-exact |
| `position_y` | `PosY` | real | Y position, cm | — | — | no | verified |  |
| `position_z` | `PosZ` | real | Z position, cm | — | — | no | verified |  |
| `yaw` | — | real | Facing of the actor, degrees; NULL when the level does not rotate it | — | — | yes | verified | root component RelativeRotation.Yaw; NULL when the root component has no RelativeRotation after the resolution of the export: 22 of 237 towers and every spawner below TargetPoint whose level sets none (the native `Default__TargetPoint:SceneComp` has no entry in `native-defaults.json`), 2,159 of 2,494 rows in build 2026-12-04 |
| `radius` | `Radius` | double precision | Spawn radius around the position, cm; NULL for event-room actors and towers (spawn on the point) | — | — | yes | verified | DoubleProperty (14 values are not f32-exact, e.g. 48.127431); absent property = class default 5000 |
| `is_enabled` | `EnableSlot` | boolean | false = the spawner never spawns (43 rows: 38 field slots, 5 dungeon slots; and, by the seed's rule, the 9 monuments and portals outside the Death Valley zone: K423 (4), content 1047) | — | — | no | verified | BP: POPIFNOT EnableSlot before every spawn; K423 (4): a `monomentSpawner_C` or `PortalTimeSpawner_C` point stands (K415 (10)) only in a level of zone 6000, elsewhere the seed writes it off with the reason in `row_basis` |
| `is_map_npc` | `Map Npc` | boolean | true = a monster of this point respawns after death (BP_NPC_Base: ReSpawn = MapNpc); false = spawned once | — | — | no | verified | BP_NPC_Base UserConstructionScript |
| `hide_on_world_map` | `BigMapHide` | boolean | true = not drawn on the world map (310 rows; Haddar: 135 slots, 44 hidden, 89 POIs) | — | — | no | verified | level property and POI count |
| `is_final_boss` | `IsFinalBoss` | boolean | true = never spawns by itself (dungeonSpawner BeginPlay requires EnableSlot AND NOT IsFinalBoss); the event room spawns it when its score reaches the sum of the counts (EventRoom_Dungeon ForceSpawn). 9 rows, one per dungeon | — | — | no | verified | dungeonSpawner and EventRoom_Dungeon bytecode |
| `is_dungeon` | `Is Dungeon` | boolean | true = boss without respawn (boss_NPC_Base_Child skips the respawn path) | — | — | no | verified | boss_NPC_Base_Child bytecode |
| `is_swamp_monster` | `IsSwampMonster` | boolean | true = counted in the separate swamp score of the dungeon room | — | — | no | verified | EventRoom_Dungeon TotalSwampMonsters |
| `parameters` | — | jsonb | Class-specific Rise properties, keys in section 2c; `{}` when the class has none; validated per class on load and on write | — | — | no | verified | level properties renamed to English words; originals in 2c |
| `source_reference` | — | text | Level actor the row was seeded from (`L_Dorion:PersistentLevel.Azurak`); NULL for operator rows; used to report changes after a client patch (K36) | — | — | yes | guessed | server: new |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `spawn_group_code` | server: new |
| `source_reference` | server: new |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

| Source column | Where | Reason |
|---|---|---|
| IsLoadDB | yes | Rise switch "replace monster, count and times from the server database"; it decides the row status of the entries (spawn_point_entry), our database is always the source |
| OldSlotname | editor | previous name, used by the editor save |
| SlotDebug, SlotRadius, SlotTest, NavigationInvoker, Billboard, Extent, m_unitType, m_bNation, SpawnCollisionHandlingMethod | editor/engine | components, debug switches and engine spawn settings |
| TimeBos, BeginTime, EndTime, TimeEnd | 5 rows | time bosses become event schedules (decision 3, recommendation B); RegTime/MaxRegTime of those rows move to event_schedule (level values; the 5 actors carry no IsLoadDB property, the class default is true, so the official server may replace them) |
| ActorRespawnTime, ActorDisappearTime | 30 rows | moved to respawn_time_seconds / disappear_time_seconds of the single spawn_point_entry |
| SIDSlotAIList*, SpawnSId, SSid, pointList | all | become rows of spawn_point_entry and spawn_point_location |

### 2c. Keys of `parameters`

| Key | Rise property | Classes | Meaning | Status |
|---|---|---|---|---|
| `monument_type` | `Moniment Type` (RiseMonomentType) | monomentSpawner_C | enum entry name without the enum prefix, e.g. `DeadtPlayerNationSpawn` | verified |
| `item_id` | `Item ID` | monomentSpawner_C | item handed out by the monument (508160104 or 0) | verified |
| `give_radius` | `Give Radius` | monomentSpawner_C | radius of the hand-out, cm (class default 7000) | verified |
| `maximum_give` | `Maxgive` | monomentSpawner_C | most hand-outs (class default 255) | guessed (from the name) |
| `portal_class` | `PortalClass` | PortalTimeSpawner_C | class name of the portal actor (`BP_PortalGate_Lava01_C`) | verified |
| `wave_interval_seconds` | `NewMonsterSpawnTime (SEC)` | EgyptionEventSpawner_C | interval of the spawn timer (class default 30) | verified (TimerMonsterSpawner) |
| `wave_break_every_seconds` | `MolaEvery(SEC)` | EgyptionEventSpawner_C | a break (Turkish `mola`) starts every N seconds | verified (MolaStart timer) |
| `wave_break_seconds` | `MolaSuresi(SEC)` | EgyptionEventSpawner_C | length of the break | verified (MolaEnd timer) |
| `door_open_after_seconds` | `DoorOpenAfter(sec)` | EgyptionEventSpawner_C | seconds after a player enters until the arena door opens (SetDefenceTimer) | verified |
| `kill_point` | `KillPoint` | EvennRoomActorSpawner_C | score for destroying the actor | verified |
| `nation` | `Nation` | EvennRoomActorSpawner_C | owner nation (Nation entry name without the prefix: `KARUS`, `ELMORAD`, `NONE`, `ALL`) | verified |
| `object_type` | `ObjeType` (user enum EventObjeType) | EvennRoomActorSpawner_C | the member name the level stores, verbatim (`NewEnumerator0` … `NewEnumerator6`). The user enum asset (`MMO/Blueprints/EventActor/EventObjeType.uasset`) has **7** entries plus `_MAX`; their display names, in asset order: BuyukKristal, Ball, TeamAKristal, TeamBKristal, TeamAKule, TeamBKule, Door (`docs/phase-3/enum-review.md` §4.2). The level export (data/levels/level-actors.jsonl) does not carry the DisplayNameMap and the catalog does not list the enum yet; the entry-to-name pairing is confirmed when it is added to `blueprint.toml` (Phase 7, D-10) | verified |
| `mage_npc_id` | `SpawnSId_Mage` | EvennRoomActorSpawner_C | second SSID used in the mage tournament (111, 222) | guessed |
| `is_team_mode`, `team_id` | `IsTeamMode`, `TeamId` | EvennRoomActorSpawner_C | team of the PvP actor | verified |
| `drop_premium_limit` | `DropPremiumLimit` | BP_SpawnerSlot_C | array of EPremiumType member names copied to the spawned monster (28 rows, all `["CraftPremium"]`); absent when the array is empty | guessed (meaning unresolved) |
| `navigation_filter_class` | `SpawnFilterClass`, `Filter Class` | dungeonSpawner_C, BP_SpawnerSlot_C, BP_DeadSpawnerSlot_C | class name of the navigation filter for the random point (`RecastFilter_UseDefaultArea`, `SpawnAreaFilter_C`) | verified |
| `tower_nation` | `KuleNation` | AICharacter_ChildKule_C | nation of the tower (Turkish `kule` = tower) | verified |
| `target_area_radius` | `TargetAlan` | AICharacter_ChildKule_C | attack area of the tower, cm (Turkish `alan` = area; 3287.275391), stored as the f32 the FloatProperty holds (the export writes some values with six decimals, e.g. `3287.275391` for 3287.275390625) | guessed (from the name) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | spawn_point_pkey | (level_path, slot_object_name) | unique in the export: 2494 of 2494 |
| Foreign key | spawn_point_spawn_group_code_level_path_fkey | (spawn_group_code, level_path) → content.spawn_group(spawn_group_code, level_path) ON DELETE RESTRICT | a point cannot sit in a group of another level |
| Unique | spawn_point_source_reference_key | (source_reference) | one row per level actor; NULLs allowed |
| Check | spawn_point_radius_check | radius IS NULL OR radius > 0 | 0 radii are <= 0 |
| Check | spawn_point_parameters_check | jsonb_typeof(parameters) = 'object' | keys and types per class: validation on load and on every admin write |
| Check | spawn_point_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |
| Index | spawn_point_spawn_group_code_idx | (spawn_group_code) | load per group |
| Index | spawn_point_spawn_group_code_level_path_fk_idx | (spawn_group_code, level_path) | covering index of the foreign key (K109; content 0015) |

Every column is NOT NULL unless the table in section 2 says otherwise. Booleans default to `false`, except `is_enabled` (`true`).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No NPC data on the point (K62) | a point holds placement only (position, radius, switches); `parameters` hold placement properties of the actor (tower_nation of a placed tower, kill_point and nation of an event-room actor, wave timing, portal class), never stats, AI or drops; NPCs are referenced by npc_id in spawn_point_entry (`mage_npc_id` is an id too) | K62 |
| 2 | Natural key (level, actor name) | unique and stable across exports; matches 14f map_start_point (level_path, actor_name) | export, 14f |
| 3 | Rise flags as columns, class-specific properties in `parameters` | the flags occur on hundreds of rows and drive behaviour; the 18 class-specific keys occur on 1 to 237 rows each | counts in 2c |
| 4 | `slot_zone_id` is not a foreign key | saved zone numbers disagree with the zone list; the serving zone comes from zone_spawn_group. Example (Phase 4 Task 30): 17 slots of `L_LunaskarKingdom` (and `L_LunaskarKingdomNew`) carry ZoneID 1000 and MapName "Elmorad" (Harpy 40056, Scavenging Harpy 40058, Ravenous Harpy 40060, Stag 55007), copies of the mirrored `L_ProteanKingdom` slots; they serve Lunaskar 2000: the Lunaskar quest Harpy Hunt (quest 255, zone 2000, [Quest] Grasha 81017, `LunaskarQuest/.../HarpyHunt`, "Edin Village is full of harpies") names `Harpy1_17`, `Harpy2` … as its kill slots, and no other Harpy is placed in that level | export counts; quest asset |
| 5 | Placed towers are spawn points | 237 AICharacter_ChildKule_C actors (SSID 100000, in MonsterInfoDb) are monsters placed without a spawner; one entry each | level export |
| 7 | An NPC the level file does not have is a row with `spawner_class` `server` (Phase 5 Task 15a, K219 (4)) | its one entry has no times, it stands from the start of the zone on and nothing can fight it; `is_enabled` is its only switch, read when the zone server starts. Rows: Dorion's event NPCs 8100 and 8325, off (content migration 0240); place `guessed` | server: new |
| 6 | Kind server_owned with a seed (decision 2) | the official server replaces monster, count and times on 1981 of 2227 spawners (IsLoadDB true), so operators will correct entries after observation (K33) | BP LoadSlotDb |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Do official monsters, counts and respawn times equal the level values? | Phase 3 parity | observe 3 field monsters and 1 boss |
| 2 | Which level Protean, Lunaskar, Hagard and zone 6000 load (14f level_selection candidate): the Protean world map names L_ProteanKingdom but its POIs match L_ProteanKingdomNew 141/141 (the old one 65/141) | Phase 2 | 14f zone_map; capture of NMT_Welcome LevelName |
| 3 | Respawn of placed towers (Phase 11 BATCH21-M: corpse `OnDeathDisappearTime`, no respawn while the instance runs, guessed; `docs/phase-11/guessed-values-batch21-towers.md`); meaning of `maximum_give`, `mage_npc_id`, `drop_premium_limit`, `target_area_radius` (read as the tower's attack radius since BATCH21-M, guessed) | Phase 3/7 | bytecode of tower, monument and crystal actors |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- Seed parity: live actors → rows; sample `/Game/Maps/Dorion/L_Dorion`/`Azurak`: position (-203618.72, -42829.4, -1305.8417), radius 200, entry 52021 × 1, 20 s, corpse 60 s.
- Every Mob/Boss POI has a point at the same x, y with the same monster (1415/1415, report).

## 7. Seed tool `level_spawner` (specification)

Not an `ro-import` extractor (the tables are not imported) but a re-runnable seed command with the same contract: deterministic, no silent loss, a dropped list (K36). It fills `spawn_group`, `spawn_point`, `spawn_point_entry`, `spawn_point_location`, `zone_spawn_group` and, for time bosses and hour-window bosses, `event_definition`, `event_schedule`, `event_spawn`. It runs only for tables the user approved (K46).

- **Input:** the snapshot file `data/builds/<build>/data/levels/level-actors.jsonl` (origin `uexport`, written by `tools/ro-uexport`, `docs/data/level-export.md`; checked against the manifest while it is read): one line per level package with its exports and their properties already resolved through the class defaults; the ten classes in `spawner_class` and `bossPoint_C` are mapped classes of the export (level-export.md section 3). The DisplayNameMap of user enums is not in the export (see `object_type`). Also read from the database: 14f `content.zone_map`, `content.npc_template` (must be imported from the same build) and `content.npc_server_template`.
- **Command:** `ro-import level-spawner [--build <build>] [--builds-dir data/builds] [--db <url>]` (task 14h-seed, K78). It runs in one transaction under the import's advisory lock and writes only rows the tables do not have yet. Exit code 0 when the tables hold every seed row, 1 when rows differ, are missing or blocked, or a seeded actor was removed, 2 on an error.
- **Class defaults:** applied by the export (level-export.md section 4): `Radius` 5000, `EnableSlot` true, `Map Npc` true, `IsLoadDB` true, bossPoint `Radius` 0, boss spawner `SIDSlotAIList` {RegTime 20, DisappearTime 60, MaxRegTime 0}. A property a class declares that is still absent after the resolution stops the seed with the level, actor and property; the seed applies no default of its own.
- **`SIDSlotAIList` shape:** an array of SlotAIInfo for BP_SpawnerSlot_C, BP_DeadSpawnerSlot_C, dungeonSpawner_C and EgyptionEventSpawner_C; a single SlotAIInfo struct for bossSpawner_C, bossTimeSpawner_C, PortalTimeSpawner_C and monomentSpawner_C (one entry). Field names carry blueprint suffixes (`RegTime_10_A64A…`), stripped by the tool.
- **Output per actor:** one `spawn_point`; one `spawn_point_entry` per SlotAIInfo (dungeonSpawner_C: array index = difficulty; EgyptionEventSpawner_C: arrays `SIDSlotAIList`, `_Hard`, `_Hell`, `_Death`, `_Hero` = difficulty 0..4, entry_number continues; EvennRoomActorSpawner_C: one entry from `SpawnSId`, `ActorRespawnTime`, `ActorDisappearTime`; AICharacter_ChildKule_C: one entry from `SSid`, count 1, respawn `RespawnTime` and corpse `OnDeathDisappearTime` since Phase 11 BATCH21-M, guessed); one `spawn_point_location` per `pointList` element, resolved to the referenced `bossPoint_C`.
- **Entry status:** `verified` for spawners with IsLoadDB false; `guessed` with the IsLoadDB basis otherwise.
- **Time bosses** (`TimeBos` true, 5 spawners): point, locations and entry with NULL times; one `event_definition` per level (module `boss_time`, provisional negative event_id −1 … −3, decision 7; row_status guessed with the IsLoadDB basis), one `event_schedule` per spawner (kind daily, row status guessed with the IsLoadDB basis because bossSpawner defaults IsLoadDB = true and the official server may replace RegTime/MaxRegTime, `channel_scope` main, `start_minute_of_day` = 60 × trunc(RegTime), `random_delay_maximum_minutes` = MaxRegTime or 0 when RegTime equals MaxRegTime, `missed_start` run_if_within with grace 59), one `event_spawn` (add).
- **Hour-window bosses** (bossTimeSpawner_C, 12 spawners in 3 levels): one `event_definition` for the whole server (module `boss_hour_window`), because `GetBosTime` is one global window; one disabled `event_schedule` of kind window with NULL times (the values are server settings, not in the client); one `event_spawn` per level group `<level>/hour_window`.
- **Groups:** every other actor of level P goes to `P/level`; for each level P that has a `P/level` group, one `zone_spawn_group` row per (zone_id, P) of 14f `zone_map`, whatever its `level_selection` (the instance spawns the groups of the level it loads). zone_map levels without spawners get no group and no zone_spawn_group row (5 today). A level with spawners but no zone_map row is a seed error: listed, its actors skipped (0 today). Time-boss and hour-window groups get no zone_spawn_group row; their events switch them on.
- **Dropped list:** every member of a seeded actor, of its root component and of its boss points is either read or dropped with a reason (`tools/ro-import/src/level_spawner/dropped.rs`, the reasons of section 2b and the engine, editor and runtime members of the Blueprints); the command prints the list (`dropped: <owner>: <members>: <reason> (<n> values)`). A member in neither stops the seed with the level, actor and member, so a member a client patch adds is never lost silently. Other component exports (billboards, arrows, meshes, collision) hold no spawn data and are not read. Other placed actors: event-spawn-model.md section 7.
- **Tower SSID:** `Kulessid` is a second copy of `SSid` (100000 on all 237 towers); a tower whose two values differ stops the seed.
- **Errors:** unknown spawner class; an SSID neither in `content.npc_template` nor in `content.npc_server_template` (14f: the 10 event-room actor ids); a pointList reference that does not resolve (0 today).
- **Events:** the command also writes the calendar and room events of K77/K82 and K83 (`room_events.rs` `EVENTS`), their calendar schedules (disabled) and the rewards of their placed rooms (`EventRoom*_C`: every member read or dropped with a reason, as for spawners); see event_definition.md, event_schedule.md, event_completion_reward.md "Rows". It needs `content.item` and 14g `content.event_calendar` imported from the same build.
- **Re-run after a client patch:** never overwrites or deletes. Each seed row is compared by its key with the table: unchanged, **different** (its copied columns differ: listed per column, left unchanged), **new** (written: a new actor, or a row of a new point, group or event), **missing** (its point, group or event exists but the row does not: the operator may have removed it; listed, not written). Table rows that are not in the seed are kept; a point whose `source_reference` the export no longer has is listed as **removed**. Copied columns are the client values; operator values are never compared: the group of a point, `description`, `is_enabled` of groups, events and schedules, `channel_number`, `announce_*`, `despawn_on_end`, missed-start rules and leads, `row_status` / `row_basis`. Events are known by `code`, so an operator may replace a provisional event number by the official one. To take a seeded spawner out durably, disable it or move it to a disabled group: a deleted point of an existing actor is written again by the next run.
