# `content.map_replicated_actor` — placed level actor the server opens an actor channel for when a player joins the level (K35, K106, Phase 1 Task 22)

Approved 2026-12-09 (K106). The amendment of the same day seeded the table first from the capture and the world map POIs. Once the level re-export ran (`tools/ro-uexport` with `NPC_C` and `WorldSettings`), it became the source: `npc_id` is the placed actor's `SSid`, and position and rotation come from the level. The capture and the POIs are now cross-checks, and the 21 guessed positions of the POI seed are gone. Migration `migrations/content/0014_dorion_seed.sql` (Task 20 holds 0013) creates the table; the import fills it.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14j (Dorion seed, Phase 1 Task 22; consumed by Task 35) |
| Table status | verified |
| Approval | approved 2026-12-09 (K106), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `level_actor`, part `replicated_actor` (`tools/ro-import/src/extract/level_actor/replicated.rs`). It owns `NPC_C`, `ChatArea*_C`, `WorldSettings` and, from build 2026-12-17 on, `BP_JailEscape_C`: a chat area becomes a row only where `bReplicates` is true, and a non-replicating one is dropped with a reason. `SSid` is required for `NPC_C`. The transform is the RootComponent's world transform, composed with its attach parents (2c); `WorldSettings` has no root component. Every property the part does not map is dropped with one reason |
| Rows | 492 actors in 65 levels of build 2026-12-04: 394 `NPC_C`, 65 `WorldSettings`, 33 replicating chat areas (32 `ChatAreaMaradon_C`, 1 `ChatArea_Base_C`; 1 non-replicating `ChatAreaMaradon_C` dropped). L_Dorion: 49 = 47 `NPC_C` + `ChatAreaMaradon_2` + `WorldSettings_1` |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level export | `data/levels/level-actors.jsonl` (`ro-uexport` levels, build 2026-12-04, re-exported 2026-12-09 with `NPC_C` and `WorldSettings`; snapshot origin `uexport`) | every placed actor of the three class families: name, class, `SSid` (`AICharacter_C.SSid` on the placed `NPC_C`; present on all 394), root transform | verified |
| Reference capture | `zone-20261204-141121-multi_00001_20261204141122.pcap` as walked by the prototype (`data/udp-channel-map.json`, `data/pcap-actor-opens-walk.jsonl`, `data/pcap-rpc-sequence.jsonl`, `data/static-actor-classes.json`) | which classes the official server opens in L_Dorion (ch 45 `ChatAreaMaradon_2`, ch 46 `WorldSettings_1`, seven `NPC_C`); the 47 `InitNpcClinet` replies name every placed `NPC_C` and the NPC it stands for; `SpawnSSid` of the 7 opens. This is the cross-check of `npc_id` | observed |
| World map POIs | `content.map_poi` (WorldMapDefinition.BakedPois, live-verified 1764/1764), Dorion `Npc` layer | one POI per placed NPC with its id and location: the cross-check of the position | verified |

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package (`/Game/Maps/Dorion/L_Dorion`); = `content.zone_map.level_path` | — | — | no | verified | |
| `actor_name` | `ActorName` | text | actor name in the level, as the network path names it | — | — | no | verified | equal to the capture export paths for the 49 Dorion actors |
| `actor_class` | `ActorClass` | text | `NPC_C`, `ChatAreaMaradon_C`, `ChatArea_Base_C`, `WorldSettings`: selects the catalog class in Task 35 | — | — | no | verified | |
| `npc_id` | `SSid` | integer | NPC a placed `NPC_C` stands for (`content.npc_template.npc_id`; sent as `NPC_C.SpawnSSid`); NULL for the other classes | — | — | yes | verified | the capture agrees for all 47 Dorion actors (InitNpcClinet per actor; SpawnSSid of the 7 opens) |
| `location_x` | `Location.X` | double precision | world location X of the RootComponent (UE units = cm) | — | — | yes | verified | NULL only for `WorldSettings` |
| `location_y` | `Location.Y` | double precision | world location Y | — | — | yes | verified | |
| `location_z` | `Location.Z` | double precision | world location Z | — | — | yes | verified | |
| `rotation_pitch` | `Rotation.Pitch` | double precision | world rotation of the RootComponent (degrees), every axis normalised to (-180, 180] (UE `FRotator::NormalizeAxis`; the level stores e.g. yaw 517.0057 = 157.0057) | — | — | yes | verified | NULL only for `WorldSettings` |
| `rotation_yaw` | `Rotation.Yaw` | double precision | as `rotation_pitch` | — | — | yes | verified | |
| `rotation_roll` | `Rotation.Roll` | double precision | as `rotation_pitch` | — | — | yes | verified | |

### 2a. Guessed columns

none. The POI seed's guessed positions (21 actors) and its NULL rotations are resolved by the level export.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| sub-objects (`BehaviorComponent` of each `NPC_C`, other components) | the class decides them: Task 35 exports `BehaviorComponent` (`BP_BehaviorComponent_C`) with every `NPC_C` open |
| other instance properties | class open properties (Role/RemoteRole, `WorldGravityZ`, hp/MaxHp, `SpawnSSid`) come from the catalog, the class defaults and `content.npc_stat` (Task 35; `npc_init_seed.md`) |

### 2c. World transform of an attached root

A root component whose `AttachParent` is another component is placed relative to it, so the stored values are the world transform. The location is `parent location + parent rotation (parent scale × relative location)`, applied up the attach chain; the rotation matrix is UE's `FRotationMatrix`. The rotation is composed only when the parent and the child rotate about yaw alone: yaw is summed and normalised to (-180, 180], as UE's quaternion-to-rotator conversion gives it. Any other attached rotation stops the import, so it is never approximated, and so do an uneven parent X/Y scale, an `AttachSocketName`, a `bAbsoluteLocation` / `bAbsoluteRotation` / `bAbsoluteScale` on an attached chain member, and a chain deeper than 16 (a cycle). The other `level_actor` parts store relative transforms and refuse an attached root (`Actor::transform`). Build 2026-12-04 has one attached root: L_Dorion `GildedStorageKeeper4`, attached to `GildedStorageKeeper5` (yaw 266.43674, scale 1.15). Its world location equals its world map POI at f32 precision.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_replicated_actor_pkey` | `(level_path, actor_name)` | actor names are unique per level (492/492) |
| Foreign key | none | `npc_id` → `content.npc_template` is a checked reference (mapping `[[reference]]`, 0 violations), no key (K52/K69) | |
| Index | `map_replicated_actor_level_path_idx` | `(level_path)` | `NpcTable::level_actors(level_path)` |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Inventory = the classes the official server opened in L_Dorion: `NPC_C` (every placed one, K91 item 7 and K106), the replicating chat area, `WorldSettings` | the 7 opened NPCs are those within about 5.3 k units of the player; the client asked for all 47 with `ServerGetNpcClinet` | capture; POIs |
| 2 | Not included: `MerchantProxyLite_C` (592 opens) | players' market stalls, dynamic NetGUIDs (source map §9a, §10) | source map |
| 3 | Not included: gates, `PlayerTown_C`, `SafeTown_Base_C` | placed 2,062–3,322 units from the captured player and never opened, so not replicated | capture; level export |
| 4 | Not included yet: gathering nodes, spawner slots, fishing areas | the capture cannot show whether they replicate (nearest node 268 k units away) | capture |
| 4a | `BP_JailEscape_C`, the way out of the jail island, is included | K245 (2): the jail is built. It replicates by its class default (`bReplicates`); no capture shows the open. The distance the client checks is not in the class (guessed: the general interaction distance) | level export of 2026-12-17 |
| 5 | Every level, the same class families | no Dorion special case; the server reads the rows of the zone's level | K106 |
| 6 | World transform for attached roots (2c) | relative values of an attached root are not a position in the level | level export |
| 7 | One row per actor, no per-class columns | NPC values live in `content.npc_stat` (K62) | K62 |

## 5. Answered questions (K106, 2026-12-09)

| # | Question | Answer |
|---|---|---|
| Q1 | Where do placements come from? | the level export, `tools/ro-uexport` extended with `NPC_C` and `WorldSettings`; `npc_id` and position verified from the level. A POI-based seed bridged the time until the re-export and was replaced by it the same day |
| Q2 | Rows for every level or only L_Dorion? | every level |
| Q3 | Name | `map_replicated_actor` |

## 6. Verification (`tools/ro-import/tests/group_14j.rs`, `tools/ro-import/tests/replicated_actor.rs`, `crates/ro-content/tests/load.rs`)

- **Parity:** the import of the real snapshot gives 492 rows with diff 0; a second import changes nothing.
- **Inventory of L_Dorion:** 49 rows (47 / 1 / 1 per class); the 47 actor → npc_id pairs of the capture (hard-coded with their `InitNpcClinet` frames) equal the placed `SSid`; `ChatAreaMaradon_2`, `WorldSettings_1`.
- **POIs:** at f32 precision, each Dorion `NPC_C` stands at the x and y of exactly one Dorion `Npc` POI of its id, and the per-id counts are equal. z is not compared: the POI's z lies 97–138 units under the root (the capsule's half height), depending on the NPC.
- **References and transforms:** every `npc_id` is a template and only `NPC_C` rows have one; only `WorldSettings` has no transform.
- **Part on hand-written lines (quick, `replicated_actor.rs`):** composition of an attached root, the normalisation boundaries, the class rules, and every refusal of 2c and of the part.
- **Mapping vs migration:** columns, types, nullability, `Rise:` comments, primary key and index equal the mapping and section 3 (`group_14j`).
