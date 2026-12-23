# `content.npc_template` — NPC and monster template from the client (MonsterInfoDb): name, class, visuals, family, rank; one row per id

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | `monster_info` (specified in `npc_template.md` section 7) |
| Rows | 1104 source rows; 1098 without suffix -> 1098 rows |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| MonsterInfoDb (DataTable) | `data/database/monster-info.jsonl` (1104 rows; flattened from `/Game/MMO/Database/MonsterInfoDb`, row struct `MonsterStructe`) | row data | verified |
| Live client | authoritative-source-map 9c: 1104 rows in the running client | row count | verified |
| pcap (UDP) | Dorion capture: `NPC_C.SpawnSSid` = 7111, 7112, 7114, 8029 (handle 70, `docs/handle-matrix.md`) | the id on the wire = row key | observed |
| Level spawners | `BP_SpawnerSlot_C.SIDSlotAIList[].SSid` in the client levels (e.g. Azurak slot: 52021) | spawn id = row key | verified |
| SDK struct | `NpcTable : TableRowBase` (server table, not in the client) in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | what is NOT here | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

`hdko_ref.monsters`, `npcs` (KO K_NPC layout): only to confirm that the combat columns belong to the server table (npc_stat). Nothing taken.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `npc_id` | `RowName` | integer | DataTable row key = NPC/monster id. The same number is sent on the wire (NPC_C.SpawnSSid), used by spawners (SIDSlotAIList.SSid), POIs, quests and drop tables | — | — | no | verified |  |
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
| `box_life` | `BoxLife` | real | BoxLife (0 in 1085 rows, 180 in 18, 120 in 1): by its name the life of the loot box (`AICharacter_C.BoxLifeTime`); 0 = the template sets none | unresolved | — | no | guessed | name; the copy `BoxLife` → `BoxLifeTime` and the box-life rule are not read (`formulas-progression-loot.md` §5.5, O6); loaded raw (`ro_content::RawBoxLife`, Task 14), read by Task 30 under its registered guess |
| `family_type` | `FamilyType` | integer | monster family (MonstersFamilyGroup: 11 Arachnida ... 33 Reptile, 0 None); 9 (41 rows), 180 (1) and 252 (2) are not in the enum | — | — | no | verified | enum unresolved: MonstersFamilyGroup covers 1060 of 1104 rows; client code tests family 180 (ZONE_INFO npcFamily180Hostile) |
| `npc_rank` | `NpcRank` | integer | rank: 0 or 255 (EMonsterRankTypes: 0 Default, 255 BossMonster) | — | EMonsterRankTypes | no | guessed | values fit EMonsterRankTypes; the link field -> enum is by name only |
| `npc_title` | `NpcTitle` | integer | title id (0 or 3); sent as NpcTitle in InitNpcClinet | — | — | no | verified |  |
| `is_target_select_disabled` | `IsTargetSlectDisabled` | boolean | the actor cannot be targeted (true in 41 rows) | — | — | no | verified | source spelling IsTargetSlectDisabled |
| `melee_skill_wait_delay_minimum` | `MeleSkillWaitDelayMin` | real | minimum wait between melee skills | unresolved | — | no | verified | our reading until the behaviour tree is decoded (G-P3-02): the minimum of the random wait between skills of the template (`hdko-npc-ai.md` §4.2: a random wait per template, not a per-swing roll); loaded raw into the AI profile (`ro_content::SkillWait`, Task 14) |
| `melee_skill_wait_delay_maximum` | `MeleSkillWaitDelayMax` | real | maximum wait between melee skills | unresolved | — | no | verified | our reading until the behaviour tree is decoded (G-P3-02): the maximum of the random wait between skills of the template (`hdko-npc-ai.md` §4.2: a random wait per template, not a per-swing roll); loaded raw into the AI profile (`ro_content::SkillWait`, Task 14) |
| `range_skill_delay_minimum` | `RangeSkillDelayMin` | real | minimum delay between ranged skills | unresolved | — | no | verified | our reading until the behaviour tree is decoded (G-P3-02): the minimum of the random wait between skills of the template (`hdko-npc-ai.md` §4.2: a random wait per template, not a per-swing roll); loaded raw into the AI profile (`ro_content::SkillWait`, Task 14) |
| `range_skill_delay_maximum` | `RangeSkillDelayMax` | real | maximum delay between ranged skills | unresolved | — | no | verified | our reading until the behaviour tree is decoded (G-P3-02): the maximum of the random wait between skills of the template (`hdko-npc-ai.md` §4.2: a random wait per template, not a per-swing roll); loaded raw into the AI profile (`ro_content::SkillWait`, Task 14) |

### 2a. Guessed columns

- `nation_label`: values are free text; what the client does with it is not traced
- `ssid`: field verified; its use is unknown (the wire and spawners use the row key)
- `sitem`: where non-zero it equals the NpcType the official server sent in InitNpcClinet (8003: 22, 8029: 31, 8047: 31); but merchants with SITEM 0 also get NpcType 22 on the wire
- `box_life`: name; the copy to `AICharacter_C.BoxLifeTime` and the box-life rule are open (`formulas-progression-loot.md` §5.5)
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
| `rows with a suffixed key ("8325_0")` | part npc_template_variant |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_template_pkey` | (npc_id) | 1098 distinct row keys without suffix |
| Referenced by | `14e monster_drop_info (real foreign key monster_drop_info_npc_id_fkey: imported -> imported); 14h spawns; 14d quest targets and map_poi.identifier (checked references, no key: 0 and player codes occur)` | npc_id | one-column key on purpose (D1). Server-only NPCs (npc_server_template) cannot have drops through the 14e key; drops for them need a server-owned drop link (K62: drops hang on the NPC) |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Overrides only (K52/K62) | NPC drops and properties stay exactly as imported / observed for every zone, map and event; a change is made only through an override table that the import never touches, never by editing or copying the NPC row | data / SDK |
| 2 | One NPC definition (K62, user rule) | the same NPC used in different zones, maps or events never duplicates its drops or properties: spawns (14h), events, zones, POIs, quests (14d) and drops (14e) reference the one definition by npc_id (npc_template or npc_server_template); no table of this design holds per-zone copies of stats, AI or drops | data / SDK |
| 3 | Key = DataTable row key, not SSID | the wire sends the row key (NPC_C.SpawnSSid 7111/7112/7114/8029 in the Dorion capture; these rows hold SSID 6000), spawners, POIs, quests (14d) and drop tables (14e, 754/754) use it; SSID holds copied defaults in 909 rows | data / SDK |
| 4 | Suffixed rows go to npc_template_variant | 6 rows ("8325_0" ...). Keeping them in npc_template would need a composite key and break the foreign keys of 14d, 14e and 14h on npc_id alone (they asked for npc_id alone). Decision D1 in the approval paper | data / SDK |
| 5 | Combat values are not columns here (consequence of K46/K52) | HP, level, attack, experience, money and drops are in the server NpcTable, not in the client. Observed and operator values may only live in tables the import never touches (K46, K52), so they go to the server-owned content.npc_stat with per-value status (npc_stat_value_status) | data / SDK |
| 6 | Visual columns kept | scalar and cheap; capsule and scale matter for range checks; dropping them would need a reason per column | data / SDK |
| 7 | No classification column | the client data does not say what a template is. Available evidence: name prefix "[Role]" (NPCs with a function), actor class (12 RocoMoniment_Base_C = monument objects, 1 Kukla_C), npc_rank 255 = boss (132), SITEM 20/21/22/31, POI layer and subtype. The real kind is server data: unit type (UnitNPC 1, UnitMonster 2 on the wire) and m_tNpcType (npc_stat) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | What is SSID used for? | nothing | client code; kept as `ssid` |
| 2 | Meaning of SITEM (= NpcType where non-zero, 3/3) | nothing | compare with more InitNpcClinet observations |
| 3 | Family values 9, 180, 252 outside MonstersFamilyGroup | nothing | client code (180 is tested in a hostility check) |
| 4 | Unit of BoxLife and the skill delays | combat (Phase 3) | observation |

## 6. Verification

- **Parity:** source rows = DB rows (1104 source rows; 1098 without suffix -> 1098 rows); `ro-import report` diff 0.
- **Sample row:** npc_id = 7111: name "[Potion Merchant] Althea", nation_label "Other" (the uexport snapshot; the prototype export showed "Protean Potion"), ssid 6000, sitem 0, family_type 0.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.

## 7. Extractor `monster_info`

Input: `data/database/monster-info.jsonl` (snapshot file; 1104 lines, each the flattened MonsterInfoDb row of the Node generator `scripts/build_monster_info.py`). Parameter `part` selects the output; rows keep the file order (sorted by id, row key).

| part | one output row per | output fields |
|---|---|---|
| `npc_template` | line whose `rowKey` matches `^\d+$` | `RowName` (int of the key) + the template fields below |
| `npc_template_variant` | line whose `rowKey` matches `^\d+_\d+$` | `RowName` (the key text), `RowNameNumber` (int before `_`) + template fields |
| `npc_ai_setting` | line | `RowName` (key text), `NpcId` + 42 scalar paths of `ai` (list in npc_ai_setting.md) |
| `npc_ai_behavior` | line x 10 behaviour configs | `RowName`, `NpcId`, `Config` (path), `BehaviorType`, `AscendingOrderAnim`, `DelayTrigger.BehaviorTo/Delay/RandomDeviation`, `MovementSpeed`, `PrioritizeList`, `RandomAnim`, `ScanType`, `TargetTags.0`, `TargetTags.1`, `Animations.Num` (the length of the config's `Animations` list; since content migration 0038, G-P3-70) |
| `npc_ai_trigger` | element of `WithinDistanceTriggers`, `BeyondDistanceTriggers`, `MessageTriggers`, `HealthTriggers`, `LoseSightTriggers`, `OnSightTriggers` of each config | `RowName`, `NpcId`, `Config`, `TriggerList`, `TriggerIndex`, `ActorTag`, `BehaviorTo`, `Distance`, `LineOfSight`, `ScanType`, `MessageTag` (NULL where the trigger kind has no such field) |
| `npc_agree_mode` | element of `agreeHpTurns[t].AgreeModeList[m]` | `RowName`, `NpcId`, `TurnIndex`, `ModeIndex` + 23 mode scalars |
| `npc_agree_spawn` | element of `...AgreeModeList[m].SpawnAIList[s]` | `RowName`, `NpcId`, `TurnIndex`, `ModeIndex`, `SpawnIndex` + 6 spawn scalars |

Template fields (output name = Rise property of MonsterStructe, input key of monster-info.jsonl): `Name`<-name, `Nation`<-nation, `SSID`<-ssidColumn, `Class`<-class, `SkeletonMesh`<-skeletalMesh, `MeshMateryal`<-meshMaterial, `AnimInstance`<-animInstance, `CapsuleHeight`, `CapsuleRadius`, `PawnCapsuleHeight`, `PawnCapsuleRadius`, `DecalSize.X/Y/Z`<-decalSize, `MeshLocation.X/Y/Z`, `MeshRotation.Pitch/Yaw/Roll`, `Scale3D.X/Y/Z`, `SITEM`<-sItem, `BoxLife`, `FamilyType`, `NpcRank`, `NpcTitle`, `IsTargetSlectDisabled`<-isTargetSelectDisabled, `MeleSkillWaitDelayMin/Max`<-meleeSkillWaitDelay[0]/[1], `RangeSkillDelayMin/Max`<-rangeSkillDelay[0]/[1].

Enum literals (`Enum_BehaviorType::NewEnumerator4`, `AIAgreeModeAtack::SpawnMonster`, `TagTrigerGroup::NOGroup` ...) are converted to the integer value of the named catalog enum (`catalog/enums`, from the dump). Mapping used by the prototype: Enum_BehaviorType NewEnumerator0..14 -> 0, 1, 2, 3, 5->4, 4->5, 9->6, 6->7, 10->8, 11->9, 12->10, 13->11, 14->12.

Dropped list (printed by `ro-import report`): `id`, `rowKey` (used as RowName), `duplicateRow`, `worldMapPlacements`, `worldMaps`, `aiSummary` (derived by the Node generator), `monsterFx` (client particle systems), `ai.AgrryAnim`, `ai.AttackSetting.Ranged.ReloadAnimation`, `ai.BehaviorTree.SubPathString`, every `*.Audio`, every `*.Animations` list outside part `npc_ai_behavior` and the AnimMontage references of its lists (that part imports their length), `AgreeModeList[].TringerAnim/TringerNotityfFx/TringerNotityfNiagra`, `SpawnAIList[].TringerNotityfFx/TringerNotityfNiagra` (client presentation).

Errors: a line whose key set differs from the 32 known keys; a row key not matching `^\d+(_\d+)?$`; an AI scalar path that is neither mapped, dropped nor inside a config; a config whose key set differs from the 16 known keys; a config whose `Animations` is not a list (part `npc_ai_behavior`); more than 2 target tags; a trigger whose keys do not fit its list (Health/LoseSight/OnSight lists are empty in this build, any element is an error until its fields are mapped); an enum literal whose enum or entry is not in the catalog; a delay pair that is not 2 long. Location: `<line>` or `<line>:<path>`.

Prototype (throwaway, `tmp/x14f.py` in the worktree) output: 1098 / 6 / 1104 / 11040 / 3875 / 589 / 144 rows; all enum literals resolve.
