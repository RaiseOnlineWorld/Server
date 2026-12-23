# `content.npc_template_variant` — the 6 MonsterInfoDb rows whose key has a suffix ("8325_0"); same columns as npc_template

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `monster_info` (specified in `npc_template.md` section 7), part `npc_template_variant` |
| Rows | 1104 source rows; 6 with suffix -> 6 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| MonsterInfoDb (DataTable) | `data/database/monster-info.jsonl` (1104 rows; flattened from `/Game/MMO/Database/MonsterInfoDb`, row struct `MonsterStructe`) | row data | verified |
| Live client | authoritative-source-map 9c: 1104 rows in the running client | row count | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `row_name` | `RowName` | text | DataTable row key with suffix, exactly as in the source | — | — | no | verified |  |
| `npc_id` | `RowNameNumber` | integer | number before the suffix; 5 of 6 have a base row in npc_template, 5605 has none | — | — | no | verified |  |
| `name` | `Name` | text | display name; NPCs carry the role in brackets ("[Potion Merchant] Althea") | — | — | no | verified |  |
| `nation_label` | `Nation` | text | Nation field of MonsterStructe (FText): a label such as "Other", "Protean Quest", "Lunaskar Banka"; null in 950 rows. Not the Nation enum | — | — | yes | guessed | values are free text; what the client does with it is not traced |
| `ssid` | `SSID` | integer | SSID field of the row; NOT the id: 909 of 1104 rows hold copied defaults (8916, 92001, 6000, 5010 ...) | — | — | no | guessed | field verified; its use is unknown (the wire and spawners use the row key) |
| `actor_class_path` | `Class` | text | Blueprint class of the actor (BP_NPC_Base_C 1091, RocoMoniment_Base_C 12, Kukla_C 1) | — | — | no | verified |  |
| `skeletal_mesh_path` | `SkeletonMesh` | text | skeletal mesh asset | — | — | no | verified |  |
| `mesh_material_path` | `MeshMateryal` | text | material override; null in all rows | — | — | yes | verified | source spelling MeshMateryal |
| `animation_instance_path` | `AnimInstance` | text | animation Blueprint class | — | — | no | verified |  |
| `capsule_height` | `CapsuleHeight` | real | collision capsule height (UE units) | — | — | no | verified |  |
| `capsule_radius` | `CapsuleRadius` | real | collision capsule radius (UE units) | — | — | no | verified |  |
| `pawn_capsule_height` | `PawnCapsuleHeight` | real | pawn capsule height (UE units) | — | — | no | verified |  |
| `pawn_capsule_radius` | `PawnCapsuleRadius` | real | pawn capsule radius (UE units) | — | — | no | verified |  |
| `decal_size_x` | `DecalSize.X` | real | selection decal size X | — | — | no | verified |  |
| `decal_size_y` | `DecalSize.Y` | real | selection decal size Y | — | — | no | verified |  |
| `decal_size_z` | `DecalSize.Z` | real | selection decal size Z | — | — | no | verified |  |
| `mesh_location_x` | `MeshLocation.X` | real | mesh offset X (UE units) | — | — | no | verified |  |
| `mesh_location_y` | `MeshLocation.Y` | real | mesh offset Y (UE units) | — | — | no | verified |  |
| `mesh_location_z` | `MeshLocation.Z` | real | mesh offset Z (UE units) | — | — | no | verified |  |
| `mesh_rotation_pitch` | `MeshRotation.Pitch` | real | mesh rotation Pitch (degrees) | — | — | no | verified |  |
| `mesh_rotation_yaw` | `MeshRotation.Yaw` | real | mesh rotation Yaw (degrees) | — | — | no | verified |  |
| `mesh_rotation_roll` | `MeshRotation.Roll` | real | mesh rotation Roll (degrees) | — | — | no | verified |  |
| `scale_x` | `Scale3D.X` | real | actor scale X | — | — | no | verified |  |
| `scale_y` | `Scale3D.Y` | real | actor scale Y | — | — | no | verified |  |
| `scale_z` | `Scale3D.Z` | real | actor scale Z | — | — | no | verified |  |
| `sitem` | `SITEM` | integer | SITEM field (0 in 1066 rows; 20, 21, 22, 31) | — | — | no | guessed | where non-zero it equals the NpcType the official server sent in InitNpcClinet (8003: 22, 8029: 31, 8047: 31); but merchants with SITEM 0 also get NpcType 22 on the wire |
| `box_life` | `BoxLife` | real | BoxLife (0, 120, 180): life time of the loot box | unresolved | — | no | guessed | name; AICharacter_C.BoxLifeTime |
| `family_type` | `FamilyType` | integer | monster family (MonstersFamilyGroup: 11 Arachnida ... 33 Reptile, 0 None); 9 (41 rows), 180 (1) and 252 (2) are not in the enum | — | — | no | verified | enum unresolved: MonstersFamilyGroup covers 1060 of 1104 rows; client code tests family 180 (ZONE_INFO npcFamily180Hostile) |
| `npc_rank` | `NpcRank` | integer | rank: 0 or 255 (EMonsterRankTypes: 0 Default, 255 BossMonster) | — | EMonsterRankTypes | no | guessed | values fit EMonsterRankTypes; the link field -> enum is by name only |
| `npc_title` | `NpcTitle` | integer | title id (0 or 3); sent as NpcTitle in InitNpcClinet | — | — | no | verified |  |
| `is_target_select_disabled` | `IsTargetSlectDisabled` | boolean | the actor cannot be targeted (true in 41 rows) | — | — | no | verified | source spelling IsTargetSlectDisabled |
| `melee_skill_wait_delay_minimum` | `MeleSkillWaitDelayMin` | real | minimum wait between melee skills | unresolved | — | no | verified |  |
| `melee_skill_wait_delay_maximum` | `MeleSkillWaitDelayMax` | real | maximum wait between melee skills | unresolved | — | no | verified |  |
| `range_skill_delay_minimum` | `RangeSkillDelayMin` | real | minimum delay between ranged skills | unresolved | — | no | verified |  |
| `range_skill_delay_maximum` | `RangeSkillDelayMax` | real | maximum delay between ranged skills | unresolved | — | no | verified |  |

### 2a. Guessed columns

- `nation_label`: values are free text; what the client does with it is not traced
- `ssid`: field verified; its use is unknown (the wire and spawners use the row key)
- `sitem`: where non-zero it equals the NpcType the official server sent in InitNpcClinet (8003: 22, 8029: 31, 8047: 31); but merchants with SITEM 0 also get NpcType 22 on the wire
- `box_life`: name; AICharacter_C.BoxLifeTime
- `npc_rank`: values fit EMonsterRankTypes; the link field -> enum is by name only

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `id, rowKey, duplicateRow` | derived by the Node generator from the row key; the row key itself is output (RowName) |
| `worldMapPlacements, worldMaps` | joined in by the Node generator from worldmap-pois.jsonl (= content.map_poi) |
| `aiSummary` | summary of ai computed by the Node generator; ai is extracted in full |
| `monsterFx` | MonsterFx: particle systems per socket, client presentation only |
| `agreeHpTurns` | AgreeHpTurns: extracted by parts npc_agree_mode and npc_agree_spawn |
| `ai` | AISetting: extracted by parts npc_ai_setting, npc_ai_behavior, npc_ai_trigger |
| `rows without suffix` | part npc_template |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_template_variant_pkey` | (row_name) | 6 distinct keys: 5605_0, 8325_0, 20005_0, 20104_0, 60011_0, 90026_0 |
| Foreign key | `none on npc_id` | would be -> content.npc_template(npc_id) | 5605 has no base row |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | What the variant rows are and are not (K62) | they are 6 extra rows of the Rise DataTable, not per-zone variants. What varies: 8325_0 and 20104_0 nothing; 60011_0 AISetting only; 20005_0 name, family_type, npc_rank, npc_title, AISetting, AgreeHpTurns; 90026_0 name only; 5605_0 has no base row. They carry no stats and no drops: npc_stat and the 14e drop tables are keyed by npc_id, so drops stay on the NPC. Spawns reference npc_id, which resolves to the base row | data / SDK |
| 2 | One NPC definition (K62, user rule) | the same NPC used in different zones, maps or events never duplicates its drops or properties: spawns (14h), events, zones, POIs, quests (14d) and drops (14e) reference the one definition by npc_id (npc_template or npc_server_template); no table of this design holds per-zone copies of stats, AI or drops | data / SDK |
| 3 | Separate table | see npc_template decision 2 and approval D1 | data / SDK |
| 4 | What the rows are | 8325_0 and 20104_0 equal their base row; 60011_0 differs only in AI; 20005_0 (Cobrak) differs from 20005 (Bloodspiller) in name, family_type, npc_rank, npc_title, AISetting and AgreeHpTurns; 90026_0 (chicken) differs from 90026 (Scared Rae) in name only; 5605_0 (Harpy) has no base. A lookup by the FName of the id finds only the base row (inferred, see open question) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Are the suffixed rows reachable at all (spawned by another key)? | nothing | client code (FindRow callers) or observation |

## 6. Verification

- **Parity:** source rows = DB rows (1104 source rows; 6 with suffix -> 6 rows); `ro-import report` diff 0.
- **Sample row:** row_name = "20005_0": npc_id 20005, name "Cobrak".
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.
