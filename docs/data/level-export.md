# Level export: placed actors and settings from the client levels (shared by groups 14f and 14h)

Status: approved (K62, decision D2): the export is done now. Owner of this document: group 14f. Group 14i runs the same exporter and level extraction, and may extend the class list for gathering and fishing actors (K60); additions go into section 3 of this file. It defines the snapshot files that the `level_actor` and `ini_struct_list` extractors read: `map_start_point.md` section 7 and `map_level_setting.md` in this repo, and the spawn tables of group 14h. Both groups use this one specification and one export; 14h links here instead of writing its own.

## 1. Why

Start points, gates, regions, spawner slots, event room actors and the zone defaults of every level exist only in the client levels (`.umap` in the paks). The level settings exist only in `RiseOnline/Config/DefaultGame.ini`. None of these files is in the Task 13 snapshot list.

The level stores **only the properties that differ from the class**. A first export of the levels alone left many values empty:

| Gap | Rows |
|---|---|
| SafeTown_Base_C volumes without a size | 231 / 243 |
| Region_C volumes without a size | 18 / 50 |
| `PlayerTown_C` TownNation (MMOPlayerStart) absent; all these rows set Nation | 45 / 188 |
| `PlayerTown_C` Nation absent; these rows take `Default__PlayerTown_C` (KARUS) | 88 / 188 |
| Gate Nation absent | 49 / 56 |

The missing values sit in the Blueprint construction-script component templates (`<Component>_GEN_VARIABLE`), in the class default objects of the Blueprints and of their parents, and in native defaults. Example: `Default__PlayerTown_C` has Nation = KARUS, LvlMin 1, LvlMax 83, so a start point without those properties is a Karus town for levels 1 to 83, **not** "all nations".

## 2. Inputs (read-only)

| Input | Content |
|---|---|
| Levels | every package under `RiseOnline/Content/Maps/**.umap`, including the Narun Tower sublevels `NarunTower/Sublevel/L_NarunTowerKat*_P` and the REMAKE / New levels. The latest pak entry of a path wins (base and patch paks) |
| Blueprint classes | the package of every exported actor class and of every class in its parent chain up to the first native class. Examples: `/Game/MMO/AdvancedSocialSystem/Blueprints/PlayerTown` (PlayerTown_C -> native MMOPlayerStart), `SafeTown_Base`, `GateActor*`, `Region*`, `BP_SpawnerSlot` and the other spawners |
| Native defaults | native class defaults (`Default__MMOPlayerStart`, `Default__SpecialRegionArea` ...): from the client memory dump of the same build (read with the minidump reader) or, for engine classes (BoxComponent BoxExtent, SceneComponent transform), the engine default of UE 5.8 |
| Config | `RiseOnline/Config/DefaultGame.ini` (the `[/Script/RiseOnline.MMODeveloperSettings]` section) |

**Required export rule: pin patch paks over base paks.** CUE4Parse's package-id index has no pak priority. Without pinning, a package can be read with the base pak's export map and the patch pak's data, which gives garbage values. Example: NPC_C in L_KalebDungeon decodes with BaseTurnRate -8.6e9 and only 18 property names. The export must give the patch pak priority over the base pak for every package id (group 14i, `docs/data/profession-sources.md` §2a: every path and package id resolves to one copy, patch container over base, then container name; the copies of that tier must have the same size and SHA-256, else the export stops). With pinning, NPC_C decodes: SSid 8030, SpawnSsid, MapNpc, ReSpawn, Hostility, 26 property names, identical hashes over 3 runs.

The pak AES key and the usmap path come **only from configuration**: an environment variable or a local config file outside git. They are never stored in the repo, the snapshot or a log (R-SEC-1).

## 3. Output

Two snapshot files under `data/builds/<build>/data/levels/`:

| File | Content |
|---|---|
| `level-actors.jsonl` | one JSON line per level package: `{path, exports: [{index, class, name, outer, outerClass, properties}]}` for the mapped classes and their components, with properties **already resolved** (section 4), plus `{path, classDefaults: ...}` lines for the Blueprint and native defaults used, so a reviewer can trace every resolved value |
| `DefaultGame.ini` | copied byte for byte |

Mapped classes (union of 14f and 14h):
- **14f:** ChatArea*_C, PlayerTown_C, GateActor_*, Region_C, RegionAreaEvent_C, SafeTown_Base_C, SafetyAreaRegion_C, BP_SpecialRegionArea_C, BP_SpecialSkillArea_C, QuestAreaRegion_C, BP_AntiAllianceArea_C, LocationPoint_C (targets of the base points).
- **14i:** the 97 gathering node classes (Blueprint subclasses of NativeObjectBaseActor_C, 94 placed), ObjetRandomPoint_C, ObjectSpawner_C, FishArea_C (with its SplineComponent). Rule: a node's position comes from its StaticMeshComponent0. Parts and tables: `profession-sources.md` §4 (`map_gathering_node`, `map_gathering_node_tool`, `map_gathering_node_drop`, `map_gathering_point`, `map_gathering_spawner`, `map_fishing_area`, `map_fishing_area_fish`, `map_fishing_area_rod`, `map_fishing_area_spline_point`).
- **14h:** BP_SpawnerSlot_C, BP_DeadSpawnerSlot_C, bossSpawner_C, bossTimeSpawner_C, dungeonSpawner_C, monomentSpawner_C, PortalTimeSpawner_C, ObjectSpawner_C, EvennRoomActorSpawner_C, EgyptionEventSpawner_C, EventRoom*_C, RoomSpamer_C, MonsterArea_C, GroupDungeon_DynamicTownLocation_C.
- **14h seeds (K78):** bossPoint_C (the boss spawn points the `pointList` of the boss, time-boss, portal and monument spawners reference: root location and `Radius`; `spawn_point_location`) and AICharacter_ChildKule_C (towers placed without a spawner: `SSid`, `KuleNation`, `TargetAlan`, root location; `spawn_point` / `spawn_point_entry`).
- **14j Dorion seed (K106, Phase 1 Task 22):** NPC_C (placed NPCs: instance `SSid`, root transform; `map_replicated_actor`) and the level's WorldSettings (native class `/Script/Engine.WorldSettings`, matched by its class path; `map_replicated_actor`). ChatArea*_C is already in the 14f list.
- **Mount race (Phase 7 Task 2, exporter written, not run):** `MountRace_StartPoint_C`, `MountRace_EndPoint_C`, one of each in L_MountRace; the box `Volume` is the line.
- **Jail exit (K245 (2)):** BP_JailEscape_C (root transform; `map_replicated_actor`). In the list since build 2026-12-17: one actor, `BP_JailEscape_2` of L_JailIsland. The snapshot of 2026-12-04 was exported without this class, so it says nothing about whether the old level had it; its packages are no longer on the development machine.
- **Upgrade anvils (Phase 4 Task 26, K197):** `Bp_Anvil_C` and every Blueprint subclass of it (`DorionAnvil_C`), matched through the class chain; root location (`map_anvil`). Export v6 (2026-12-21): one anvil in the 65 levels, `DorionAnvil_2` of L_Dorion (`docs/tools/ro-uexport.md` section 9, "Export v6").

The tool is `tools/ro-uexport` (`docs/tools/ro-uexport.md`, K71). It is deterministic: sorted package paths, export order kept (two runs give the same SHA-256 for every file). It is re-runnable on every client patch (K36). It writes its own report `ro-uexport-report.json` (path, sha256 and rows of every file, counts); the snapshot `manifest.toml` lines are written by `ro-import snapshot` when it takes the files (origin `uexport`).

## 4. Resolution order of a property value

For a property P of export E (actor or component) of class C:

1. P set on the instance in the level: take it.
2. If E is a component created by the construction script: the component template `<ComponentName>_GEN_VARIABLE` of C, then of each parent Blueprint, child to parent.
3. The class default object `Default__C`, then the defaults of each parent Blueprint. A member that a Blueprint class of the chain declares itself and that none of these class default objects stores has the zero value of its type (decision P67: UE stores a class default object as a delta against its archetype, so a member stored nowhere was never changed from its zero initialisation; example `PlayerTown_C.GateName` = `""` on 142 of 188 start points). Members without a safe zero value (structs, texts, maps, sets) get none.
4. The native default of the first native class (memory dump `Default__<NativeClass>`, or the engine default for engine classes), from `tools/ro-uexport/native-defaults.json`; each entry carries a status (`verified` = read from the dump, `guessed`), and an entry may declare that every other member of that class (not of its parents) is zero.
5. Still not found: the export leaves the property absent and lists the native objects without an entry in its report (`missingNativeDefaults`); the `level_actor` extractor stops on a mapped NOT NULL column that is still absent, unless the mapping says the column is nullable for a reason other than resolution (a column that belongs to another region class).

After resolution, every mapped column that is not class-specific is **NOT NULL**. A value that cannot be resolved stops the import (the extractor, step 5) with the level, actor and property name.

**Rule for the migration author:** the mapping file decides.
- `nullable = false` (including every column whose note starts with "NOT NULL after resolution") becomes NOT NULL in the migration.
- `nullable = true` stays nullable. In the level tables that is only class-specific columns (note "class-specific": NULL for the other classes of a shared table) and fields absent from a class.
- The prototype validation counts the NULLs it leaves in "NOT NULL after resolution" columns separately (14f report); they are not errors of the design.

## 5. Checks the export reports

- Count per class and level. The prototype counts are the minimum: 188 PlayerTown_C, 56 gates, 349 region actors, 1891 BP_SpawnerSlot_C; 3,387 gathering nodes, 4,593 ObjetRandomPoint_C, 8 ObjectSpawner_C, 148 FishArea_C (14i); 388 bossPoint_C and 237 AICharacter_ChildKule_C (14h, K78).
- Number of values resolved at each step of section 4.
- Number of instances whose decode looks broken. The garbage NPC_C values of the 14f prototype (BaseTurnRate 1e284) came from the missing pak pinning (section 2), not from the usmap. With pinning NPC_C decodes, so placed NPCs (`SpawnSsid`, `MapNpc`, `ReSpawn`, position) can be exported. The 14f tables of this round still take NPC positions from `content.map_poi`; mapping NPC_C is a possible later addition.

## 6. Prototype

`tmp/umapx` in the 14f worktree (C#, CUE4Parse 1.2.2, the prototype's usmap) exports levels and Blueprint packages without resolution. `tmp/x14f.py` turns that export into extractor rows. Neither is part of the repo; the real tool is a new task (Task 13b or a 14f/14h follow-up).
