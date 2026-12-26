# `content.map_gathering_node` — gatherable objects placed in the world, with their respawn and access values

Mapping: [`../mapping/map_gathering_node.toml`](../mapping/map_gathering_node.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | NativeObjeActor (placed node actors) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = gathering_node); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 3,387 -> 3,387 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | `data/levels/level-actors.jsonl`: 3,387 actors of the 94 placed NativeObjectBaseActor_C subclasses in 14 levels, exported with the pinned provider (5 runs, identical hash) | instance values (PlayerEquipItems in 3,111 nodes, SpawnTime 2,983, ObjectDropZone 2,603, TurnItemMaxCount 1,666) and position (StaticMeshComponent0) | verified |
| Blueprint class defaults | `/Game/MMO/MMOObje/MineObjects/*` (97 classes) and `/Game/MMO/MMOObje/NativeObjectBaseActor` (patch copy, 55,480 bytes) | ObjectDropID, CraftingType, GameObjectType, CraftLevelInfo, class tool lists | verified |
| Memory dump | `RiseOnline_InZone_20261203_173509.dmp`: native class default object `Default__<class>` read with `tools/ro-ramtables` (throwaway reader, profession-sources.md section 3a) | values of members the assets do not store | verified |
| SDK struct | `NativeObjeActor : StaticMeshActor` | member names and types | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 14 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 1885 distinct, 0 NULL |
| `node_class` | `ActorClass` | text | Blueprint class, e.g. Herbalism_Lv2_Dill_C (94 classes) | — | — | no | verified | 94 distinct, 0 NULL |
| `location_x` | `Location.X` | double precision | world position (UE units) | — | — | no | verified | -113530.09 .. 170503.97, 1890 distinct, 0 NULL |
| `location_y` | `Location.Y` | double precision | world position | — | — | no | verified | -189895.0 .. 101270.0, 1519 distinct, 0 NULL |
| `location_z` | `Location.Z` | double precision | world position | — | — | no | verified | -2545.0 .. 6956.659, 175 distinct, 0 NULL |
| `rotation_pitch` | `Rotation.Pitch` | double precision | degrees | — | — | no | verified | 0.0 .. 0.0, 1 distinct, 0 NULL |
| `rotation_yaw` | `Rotation.Yaw` | double precision | degrees | — | — | no | verified | -26.443054 .. 155.05257, 33 distinct, 0 NULL |
| `rotation_roll` | `Rotation.Roll` | double precision | degrees | — | — | no | verified | 0.0 .. 0.0, 1 distinct, 0 NULL |
| `gathering_object_id` | `ObjectDropID` | integer | gathering object (class default in all 3,387; one object per class; the class crafting type equals the object crafting type in all 3,347 resolvable nodes) | — | — | no | verified | 1001 .. 7006, 94 distinct, 0 NULL |
| `object_drop_zone_id` | `ObjectDropZone` | integer | zone number of the node's drops; equals the zone of its level (L_Dorion 7000, L_KalebDungeon 9000, L_ClanDungeon 15500, ...); 0 (native default) in L_65LVLMap and L_DeathValleyClassic | — | — | no | verified | 0 .. 17000, 11 distinct, 0 NULL |
| `crafting_type` | `CraftingType` | smallint | gathering profession | — | CraftSytemType | no | verified | 2 .. 18, 7 distinct, 0 NULL |
| `profession_asset` | `CraftLevelInfo` | text | career asset of the profession (FK profession) | — | — | no | verified | 7 distinct, 0 NULL |
| `object_level` | `ObjectLevel` | integer | object level 1..5 (Rise int32; instance override in 27 nodes) | — | — | no | verified | 1 .. 5, 5 distinct, 0 NULL |
| `game_object_type` | `GameObjectType` | smallint | Mine, Tree, Farm, Archaeology | — | MMOObjeType | no | verified | 0 .. 3, 4 distinct, 0 NULL |
| `game_object_spawn_type` | `GameObjectSpawnType` | smallint | spawn group, e.g. Herbalism10 | — | MMOObjeSpawnType | no | verified | 0 .. 49, 9 distinct, 0 NULL |
| `animation_type` | `AnimType` | smallint | player state while gathering, one value per node class: IS_MINING 3 (stone and sand), IS_WOOD 4 (trees), IS_FARM_1 6 (crops), IS_FARM_2 7 (herbs), IS_FARM_3 8 (skins), IS_FARM_4 9 (excavation), IS_FARM_5 10 (ore mines); the FName numbers come from export v3 (task 14E-3). The design prototype's "IS_FARM 10" was a lookup artifact (export v1/v2 dropped the FName number; Task 14i concern C1) | — | PlayerResHpType | no | verified | 3: 313, 4: 457, 6: 686, 7: 755, 8: 515, 9: 243, 10: 418 |
| `is_respawn` | `IsReSpawn` | boolean | the node respawns after depletion (native default true in all) | — | — | no | verified | true 3387, false 0 |
| `spawn_time` | `SpawnTime` | real | respawn time: 10 (Blueprint default, 82 small herb nodes) .. 43200 (Agac_BOSS); mostly 300 .. 1350; native default 60; seconds (`guessed`, [`re-gathering.md` section 1d](../../phase-5/re-gathering.md); the measured median of a class wins, K288) | s | — | no | verified | 10.0 .. 43200.0, 25 distinct, 0 NULL |
| `turn_item_maximum_count` | `TurnItemMaxCount` | smallint | gathering turns until depleted (Rise byte; 1 .. 20 for normal nodes, 50 .. 92 for the 10 BOSS nodes) | — | — | no | verified | 1 .. 92, 14 distinct, 0 NULL |
| `maximum_player_count` | `MaxPlayerPosses` | smallint | players gathering at once (Rise byte; 1 .. 40, 4 in 3,277 nodes) | — | — | no | verified | 1 .. 40, 5 distinct, 0 NULL |
| `minimum_gear_score` | `MinGearScoreForPosses` | integer | lowest gear score to gather (0 = none in all) | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `maximum_gear_score` | `MaxGearScoreForPosses` | integer | highest gear score (0 = none in all) | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `minimum_action_points` | `MinActionPointsForPosses` | integer | lowest action points (0 in all) | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `maximum_action_points` | `MaxActionPointsForPosses` | integer | highest action points (0 in all) | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `minimum_grand_master_level` | `MinGrandMasterLevelForPosses` | integer | lowest grand master level (3 in 7 nodes, else 0) | — | — | no | verified | 0 .. 3, 2 distinct, 0 NULL |
| `maximum_grand_master_level` | `MaxGrandMasterLevelForPosses` | integer | highest grand master level (0 in all) | — | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `IsEquipItem` | meaning unresolved (true in all, native default); R-PROTO-1 |
| `ActorDropData` | empty in all 3,387 (asserted by the extractor) |
| `Arrow, Arrow1, Arrow2, Billboard, Billboard1, Billboard2, CrystalDynMatNoDissolve` | null in every placed node (editor helper components of 22 / 33 node classes; the run-time dynamic material of 658 ore and excavation nodes): asserted null by the extractor, a value stops the import |
| `IsServer, runtime members (ObjeStatus, TurnItemCurrentCount, CurrentMeshState, CurrentReSpawnTime, PossesPlayerArrary, ...)` | runtime state, not content |
| `Name, Description, MeshStatements, SmartScaleAfterDrop, DefaultScaleObject, FirstSpawnLocation, SurfaceTolarence, WidgetLodInfo, components` | client display |
| `PlayerEquipItems` | exploded into map_gathering_node_tool |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_gathering_node_pkey` | (level_path, actor_name) | 3387 rows, 3387 distinct keys (validated) |
| Foreign key (planned, not declared) | — | gathering_object_id → content.gathering_object(gathering_object_id) | 40 of 3387 rows violate it (3007: 20, 3005: 20); the import reports them; declared once resolved |
| Index | `map_gathering_node_gathering_object_id_idx` | (gathering_object_id) | foreign key column |
| Foreign key | `map_gathering_node_profession_asset_fkey` | profession_asset → content.profession(profession_asset) `ON DELETE RESTRICT` | 0 of 3387 rows violate it |
| Index | `map_gathering_node_profession_asset_idx` | (profession_asset) | foreign key column |
| Import check | node_object_profession | crafting_type = gathering_object.crafting_type of gathering_object_id; and ObjectDropID and CraftingType must come from the instance or the class chain, never from the native default 0 | review I1: catches a wrong object id (the faulty export gave Copper Mine 6000 with crafting type None for harvesting, skinning and herbalism nodes); 0 mismatches today |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Rise shape: one row per placed node with resolved values | Rise stores the values per actor instance (2,983 of 3,387 nodes override SpawnTime); resolving the default chain in the extractor gives the server the effective value | data |
| 2 | Import check: node crafting_type = gathering_object.crafting_type | catches a wrong object id (review I1: the unpinned decode gave Copper Mine 6000 for 145 harvesting/skinning/herbalism nodes); 0 mismatches today | review |
| 3 | FK to gathering_object reported, not declared, while 3005/3007 are missing | Toplama_Patates_Lv1_2_C / Toplama_Domates_Lv1_2_C (40 nodes) carry 3005 / 3007, absent from DT_GatheringObjectInfo (K33: kept) | data |
| 4 | Evidence for 14f | object_drop_zone_id gives L_HaddarLighlands 3000 and L_HagardCastle 4000 (zone-ids conflict line 3000/4000); L_ClanDungeon 15500 | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | How placed nodes and random points work together (GameObjectSpawnType vs ObjeSpawnType; FirstSpawnLocation, SpawmRadius 50000) | spawn logic of Phase 4 | **answered 2026-12-22** (`docs/phase-5/re-gathering.md` section 3): a node moves to a random point of its spawn type at the start and at every respawn (confirmed by captures) |
| 2 | Unit of spawn_time (seconds?) | **answered as guessed 2026-12-22**: seconds ([`re-gathering.md` section 1d](../../phase-5/re-gathering.md), register "P5 T15b"); a respawn timed in a recording settles it ([`gathering-recorded.md`](../../phase-5/gathering-recorded.md) section 3) | observation |
| 3 | Objects 3005 / 3007 | FK | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** Silver_C_1 of L_KalebDungeon: gathering_object_id 6006, object_drop_zone_id 9000, spawn_time 3600, crafting_type 4.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).
