# `ro-uexport`: the pak and level exporter

Status: task 14E, decision K71. Owner of the files listed in section 4 and of their format; the extractors that read them are specified in `docs/data/mapping/_format.md` section 4 and the table documents named there.

`tools/ro-uexport` is a .NET console tool over [CUE4Parse](https://github.com/FabianFG/CUE4Parse). It reads the installed Rise Online client (pak and IoStore containers, read-only) and writes the snapshot files that `ro-import snapshot` takes through its `uexport` origin (task 14S). It replaces the read-only prototype tools in `riseonlinepoc/tools` (`cue4parse-export`, `cue4parse-quests`, `cue4parse-worldmap`), the prototype generators `scripts/build_worldmap_pois.py` and `scripts/build_monster_info.py`, and the throwaway level exporters of groups 14f/14h/14i. It is re-run on every client patch (K36).

## 1. Requirements and build

- .NET SDK 11.0.100 or a later feature band (`tools/ro-uexport/global.json`); the tool targets `net10.0`.
- Packages are pinned centrally in `tools/ro-uexport/Directory.Packages.props` (CUE4Parse `1.2.2.202612`, Newtonsoft.Json `13.0.4`, xunit.v3 `4.0.3`) and locked by `packages.lock.json`. Changing the CUE4Parse version needs a new self-test run (section 6).
- Build and test (also run by `scripts/ci.ps1`; restore is the only step that may use the network):

```
cd tools/ro-uexport
dotnet restore --locked-mode
dotnet build --no-restore -c Release
dotnet test --no-build -c Release
```

The unit tests never read the client. `scripts/ci.sh` (Linux) has no .NET step: the exporter needs the Windows client install and is run on the development machine only.

## 2. Configuration (R-SEC-1)

Three variables, read from the process environment first, then from the first `.env` file found from the working directory upwards (`.env.example` lists the names):

| Variable | Meaning |
|---|---|
| `RO_CLIENT_PAKS_DIR` | the client pak directory, e.g. `C:\Program Files\RiseOnlineUE5\Game\RiseOnline\Content\Paks` |
| `RO_PAK_AES_KEY` | the pak AES key, `0x` + 64 hex digits. **Secret** |
| `RO_USMAP_PATH` | the usmap (property mappings) of the client build |

The key and the usmap path are never accepted on the command line, never printed (the configuration's string form shows neither), never written to an output or the report; configuration errors name the variable, never its value. Every error message is scrubbed of the key before it is printed (CUE4Parse quotes a failing key in its own messages). A key that mounts no container stops the run ("does not decrypt any container ... (value not shown)").

### 2a. The client of one build: the full tests (K337)

The installed client follows the official patches; on 2026-12-23 it moved to 17.0.1 (build `2026-12-23`: the launcher rewrote every `*_0_P` patch container, `docs/tools/build-diff.md`). The full tests (section 10e, 11d) re-export the committed files of build 2026-12-23 (K341: they moved from 2026-12-17 with the client), so they read a client of that build (`ExportConfig.LoadForBuild`, `ClientPaths`):

| Variable | Meaning |
|---|---|
| `RO_CLIENT_PAKS_DIR_2026_12_23` | the pak directory of a kept copy of client 17.0.1. Taken as it is when set |
| `RO_USMAP_PATH_2026_12_23` | the usmap of 17.0.1; without it `RO_USMAP_PATH`. The tests compare its SHA-256 with the one in the committed manifest |

The per-build name is the general one with `_` and the build name upper-cased, every character other than a letter or digit as `_`. Without `RO_CLIENT_PAKS_DIR_2026_12_23`, `RO_CLIENT_PAKS_DIR` is taken only when its client is verified to be build 2026-12-23: the program `../../Binaries/Win64/RiseOnline-Win64-Shipping.exe` from the pak directory must have the size of that build's official program. Otherwise the tests fail with a message that names the variable to set (R-TEST-2: never skipped). `RO_PAK_AES_KEY` is the same for both builds (17.0.1 mounts with it, `docs/tools/build-diff.md`).

| Build | Client | Size of `RiseOnline-Win64-Shipping.exe` (bytes) |
|---|---|---:|
| `2026-12-04` | before 17.0.0 | 96,514,976 |
| `2026-12-17` | 17.0.0 | 99,312,032 |
| `2026-12-23` | 17.0.1 | 96,463,264 |

The sizes are those of the official programs the launcher installed; the three differ, so the size names the build. A changed or unpacked program has another size and is refused; a kept copy without `Binaries` is fine under the per-build name. Error messages name variables and sizes, never a path. The commands of section 3 still read the three variables of section 2 as they are. The same rule is in `ro-gamedb` ([ro-gamedb.md](ro-gamedb.md) section 6). Unit tests: `tests/RoUexport.Tests/ClientPathsTests.cs` (scope `uexport`).

A kept copy is the whole `Paks` directory of the build (about 23 GB) and, for `ro-gamedb`, `Content/Database/pakchunk0-game.pak` beside it (`Paks/../Database`). Make it a real copy, not hard links of the installed files: whether the launcher rewrites a container in place is not known, and a rewrite in place would change the copy too.

## 3. Commands

```
ro-uexport <command> --build <name> [--out <dir>] [--native-defaults <file>] [--enum-names <file>]
```

| Command | Files written |
|---|---|
| `datatables` | `data/database/pak_mmo_datatables.jsonl` |
| `worldmap` | `data/worldmap/pak_worldmap_assets.jsonl`, `data/worldmap/worldmap-pois.jsonl`, `data/worldmap/worldmap-maps.json` |
| `database` | `data/database/pak_mmo_database.jsonl`, `data/database/monster-info.jsonl` (runs `worldmap` too: the rows join the world map placements) |
| `quests` | `data/quests/pak_quest_assets.jsonl` |
| `assets` | `data/assets/pak_data_assets.jsonl` |
| `levels` | `data/levels/level-actors.jsonl`, `data/levels/DefaultGame.ini` |
| `all` | every file above |
| `heightmap` | `<repo>/data/zones/<build>/<level>.rozh` and `manifest.json` (section 10); not part of `all` or `selftest` |
| `navmesh` | `<repo>/data/navmesh/<build>/<level>.ronm` and `manifest.json` (section 11); not part of `all` or `selftest` |
| `kismet` | `<out>/kismet.jsonl` and `kismet-report.json`: the Blueprint bytecode of the packages `--match` selects (section 12); not part of `all` or `selftest` |
| `list` | `<out>/filelist.txt`: every path `--match` selects (section 12) |
| `export` | `<out>/export.jsonl`: `{path, exports}` of the packages `--match` selects (section 12) |
| `selftest` | two complete exports (`<out>/run-1`, `<out>/run-2`, each with its own mount); both must hold exactly the 11 files of `all` (section 4) with equal SHA-256; exit code 1 otherwise |

Every command also writes `ro-uexport-report.json` (section 5). `--build` is the client build name (`2026-12-04`), `--out` defaults to `<repo>/tmp/uexport/<build>/` (`<build>-selftest/` for `selftest`; `tmp/` is git-ignored), `--native-defaults` to `tools/ro-uexport/native-defaults.json`, `--enum-names` to `tools/ro-uexport/enum-names.json` (section 9). Run from inside the repository (the default paths are found from the working directory). A complete export writes about 270 MB (`level-actors.jsonl` alone about 160 MB) and takes about 18 minutes on the development machine (pinning about 1 minute, the 65 levels most of the rest); `selftest` needs twice the space and time. Exit code 0 = success; 1 = export error (the message names the path, export or property), I/O error (for example a full disk) or any other failure; 2 = usage (unknown command or option, missing option value, missing or invalid `--build`), checked before the configuration is read. The report is deleted when a run starts and written last (to a temporary file, then renamed), so a report exists only for a run that finished; a failed run leaves no report. Packages are restored from nuget.org only (`tools/ro-uexport/NuGet.config`).

Example (PowerShell, variables in `.env`):

```
dotnet run --project tools/ro-uexport/src/RoUexport -c Release -- all --build 2026-12-04
```

## 4. Output files

Paths are relative to the output directory and equal the snapshot paths under `data/builds/<build>/` (`_format.md` section 3). All text is UTF-8 without BOM, LF line ends, invariant culture. A lone UTF-16 surrogate in a client string (invalid UTF-8) is written as U+FFFD and counted in the report (`replacedCharacters`). JSON numbers are written by Newtonsoft.Json in shortest round-trip form.

| File | Selection | Format | Reader |
|---|---|---|---|
| `data/database/pak_mmo_datatables.jsonl` | `.uasset` paths matching `Content/MMO/DataTables/` (the match ignores case, as the prototype's) | `{path, exports}` per package | `pak_datatable` (`docs/data/pak-datatable-extractor.md`) |
| `data/database/pak_mmo_database.jsonl` | `Content/MMO/Database/` | `{path, exports}` | input of `monster-info.jsonl` |
| `data/database/monster-info.jsonl` | the MonsterInfoDb DataTable | one row per DataTable row, 32 keys, sorted keys (section 4c) | `monster_info` (`docs/data/tables/npc_template.md` section 7) |
| `data/quests/pak_quest_assets.jsonl` | `.uasset` paths containing `/mmo/quests/`, `/mmo/datatables/quest/` or `skillquest` (lower case) | `{path, exports}` | `quest_asset` (`docs/data/tables/quest.md` section 7) |
| `data/worldmap/pak_worldmap_assets.jsonl` | `WorldMapSystem/.../Generated/DA_WorldMap_*` | `{path, exports}` | input of the two files below |
| `data/worldmap/worldmap-pois.jsonl` | `WorldMapDefinition.BakedPois` | one row per POI, 11 sorted keys (section 4b) | `worldmap_pois` (`map_poi.md`) |
| `data/worldmap/worldmap-maps.json` | `WorldMapDefinition` | one JSON document keyed by MapId, indent 1 (section 4b) | `worldmap_maps` (`map.md`) |
| `data/assets/pak_data_assets.jsonl` | the regex of `docs/data/profession-sources.md` section 2 | `{path, exports}` | `pak_data_asset` (`profession-sources.md` section 3) |
| `data/levels/level-actors.jsonl` | every `RiseOnline/Content/Maps/**.umap` | section 4d | `level_actor` (`level-export.md`, `map_start_point.md` section 7, `profession-sources.md` section 4) |
| `data/levels/DefaultGame.ini` | `RiseOnline/Config/DefaultGame.ini` | copied byte for byte | `ini_struct_list` |
| `ro-uexport-report.json` | | section 5 | the operator, task 14S |

### 4a. `{path, exports}` records

One line per selected package, paths in ordinal order, **one record per path spelling** (the pinned copy, section 6): `{"path": "RiseOnline/Content/<p>.uasset", "exports": [...]}`, the exports serialized by CUE4Parse's JSON converters exactly as the prototype exporters did (`Type`, `Name`, `Flags`, `Class`, `Outer`, `Template`, `Package`, `Properties`, `Rows` ...). The prototype wrote the base and the patch record of a path; readers that keep the last record per path read the same data. Two DataTables exist under two spellings of one path (`GamePlay`/`Gameplay/DT_PlayerAwakening`, `PET`/`Pet/DT_PetInfoDB`); both spellings are written, with the same content, as before. A package that fails to load stops the export (no `{path, error}` records).

### 4b. World map files

Re-implementation of `build_worldmap_pois.py`. Row keys: `identifier, label, layer, map, mapPackage, sourceCount, sourceId, subtype, x, y, z`; `layer` = the `EWorldMapPoiLayer` member name without the enum prefix; rows sorted by (map, layer, identifier or 0, label, x or 0, y or 0), stable. Map document keys: `asset, displayName, mapPackage, northRotation, poiCounts, tilePixelSize, tileWorldSize, tilesX, tilesY, worldBoundsMax, worldBoundsMin` (`tilesX`/`tilesY` from `Levels[0]`). Texts: `LocalizedString`, else `SourceString`, else `CultureInvariantString` (K73), else `""` (see section 8).

### 4c. `monster-info.jsonl`

Re-implementation of `build_monster_info.py`: keys `ai, agreeHpTurns, aiSummary, animInstance, boxLife, capsuleHeight, capsuleRadius, class, decalSize, duplicateRow, familyType, id, isTargetSelectDisabled, meleeSkillWaitDelay, meshLocation, meshMaterial, meshRotation, monsterFx, name, nation, npcRank, npcTitle, pawnCapsuleHeight, pawnCapsuleRadius, rangeSkillDelay, rowKey, scale3D, sItem, skeletalMesh, ssidColumn, worldMapPlacements, worldMaps`, sorted at every depth; Blueprint struct GUID suffixes (`_2_<32 hex>`) removed from every key; rows sorted by id, then row key; `worldMapPlacements`/`worldMaps` joined from the `Npc`, `Mob` and `Boss` rows of `worldmap-pois.jsonl` (0 / empty for `<id>_<n>` rows).

### 4d. `level-actors.jsonl`

Two kinds of lines.

**Level lines**, one per level package that has at least one mapped actor, in ordinal path order:

```
{"path": "RiseOnline/Content/Maps/Dorion/L_Dorion.umap",
 "exports": [{"index", "class", "classChain", "name", "package", "outer", "outerIndex", "outerClass", "template", "properties", "origins"}, ...]}
```

- Selected exports: every actor whose class is mapped (`level-export.md` section 3: the 14f, 14h and 14i lists; the gathering nodes are the Blueprint subclasses of `NativeObjectBaseActor_C`, found through `classChain`), and every export whose outer chain reaches such an actor (its components and their subobjects). Export order of the package is kept.
- `index`: the export index in the package (the number after the last `.` of an object reference's `ObjectPath`). `class`: the class name (`PlayerTown_C`, `BoxComponent`). `classChain`: the class, its parent Blueprint classes, then the first native class as a `/Script/` path (`["CopperMine1_C", "NativeObjectBaseActor_C", "/Script/RiseOnline.NativeObjeActor"]`, `["GateActor_Child2_C", "GateActor_C", "/Script/Engine.Actor"]`). `package` (export v7): the object path of the package the export is stored in, the level's own (`/Game/Maps/Dorion/L_Dorion`) or a World Partition cell (`/Game/Maps/Dorion/L_Dorion/_Generated_/<cell>`); the client names an actor of a cell under that package on the network. `outer`/`outerIndex`/`outerClass`: the outer export (`PersistentLevel`, or the actor of a component).
- **World Partition levels** (client 17.0.0 and later: Dorion, the renewed Lunaskar, Protean, Hagard and Haddar maps, Isle of Conquest). The cook puts part of the actors (NPCs, gathering points, fishing areas) into cell packages `<level>/_Generated_/<cell>.umap`. The server streaming of these maps is disabled, so the server has all cells loaded. The level line holds the level's own exports first, then those of each cell in ordinal order of the cell's path; `index` and `outerIndex` of a cell's export are its package index plus the number of exports of the packages before it, and every `ObjectPath` into a cell is rewritten to `<level>.<index>`. So a level stays one line with unique indices, and a level without cells gives the same line as before. The `WorldSettings` of a cell are left out: the level's own are the valid ones. A cell is never a level of its own; the report lists the cells per level under `counts.levelCellPackages`.
- `template`: the export's archetype (`/Game/.../PlayerTown.Default__PlayerTown_C`, `/Game/.../SafeTown_Base.SafeTown_Base_C:Volume_GEN_VARIABLE`, or a `/Script/` object).
- `properties`: the **resolved** properties (section 7), CUE4Parse's JSON form (enum `E::Member`, object reference `{ObjectName, ObjectPath}`, FText objects, structs as objects, arrays).
- `origins`: for every property, the layers that gave its value, highest priority first: `instance`, a Blueprint template object path, `type-default:<Blueprint class path>` (step 3 of section 7), `native:<object>` or `type-default:<native object>`. A struct completed from several layers lists all of them.

**Class default lines** after all level lines: one per Blueprint package whose template objects were used, `{"path": "<package name>", "classDefaults": [{"objectPath", "index", "class", "template", "properties"}]}` (the stored, unresolved properties of each template object; `template` = its own archetype), ordered by package name and index; then one line `{"path": "/Script", "classDefaults": [{"objectPath", "source", "properties", "typeDefaults"}]}` with the native defaults used. A reviewer can trace every resolved value through `origins` to one of these lines.

## 5. Report `ro-uexport-report.json`

Deterministic (no time or machine data), compared by the self-test like every other file: `tool`, `build`, `cue4parse` (package version), `usmapSha256` (the type list the packages were read with: a wrong one can decode garbage without an error), `steps`, `enumNames` (sha256 of the enum names file, numbered names applied, enums still holding one name for several values, aliased values kept), `pinning` (paths, paths with several copies, paths hashed, copies hashed, distinct package ids pinned, containers mounted and not mounted with the key), `files` (`path`, `rows`, `bytes`, `sha256`, `replacedCharacters` of every file written) and `counts`: packages per file, world map rows per layer, monster rows, data asset exports per type, and for the levels: actors per class and per level, exports written, resolved properties per step (`instance`, `blueprint`, `native`, `type-default`), `missingNativeDefaults` (native template objects reached without an entry in the native defaults file, with the number of exports), `nativeDefaultValuesByStatus` (resolved values taken from native default entries, per entry status `verified` / `guessed`), `blueprintMembersWithoutDefault` and `nativeMembersWithoutDefault` (members that got no zero value: structs, texts, maps ...), and `suspiciousDecodes` (level:export of every selected export whose stored properties hold a float beyond 1e15, the signature of a decode against the wrong class layout, `level-export.md` section 5; an empty list is a lower bound, not a proof: a wrong layout can also give plausible numbers). The level step stops if a mapped class pattern of `level-export.md` section 3 (or the gathering nodes) matches no placed actor.

### 5a. A usmap that does not fit, and what to do until there is a new one

Cooked packages store native properties by their position in the class. After a client patch the old usmap still opens every package, but where a native class got new properties it reads the later ones as something else, or stops inside the object. CUE4Parse then returns the half read object without an error. Three signs are checked, none with a tolerance (build 2026-12-04 has zero of each in its mapped actors):

- **The export stops** when a placed actor of a mapped class has no root component. For client 17.0.0 with the usmap of 2026-12-04 these are all `NPC_C` and `FishArea_C`.
- `suspiciousDecodes` also lists exports with a float below the smallest normal one (an object reference read as a float).
- `readerMessages` in the report: the warnings and errors of CUE4Parse itself, per form with count and first examples.

The stopgap is a corrected usmap: `python tools/ro-uexport/usmap_gaps.py <old.usmap> tools/ro-uexport/usmap-gaps-<build>.toml <new.usmap>`, then `RO_USMAP_PATH` set to the new file for the run. The gap file names class, position and number of the added slots with the evidence; the slots stay without a name, because the cooked data does not tell what they are. A slot that packages do store gets a type and the name `slot N added by the patch, meaning not known`: it may not be mapped. The report names the sha256 of the usmap that was used. The usmap dumped from the new client replaces it, and everything is exported again. Tests: `python -m unittest test_usmap_gaps` in `tools/ro-uexport`.

## 6. Pinning (required, `profession-sources.md` section 2a)

CUE4Parse fills its package-id index from parallel container mounts without priority, so an import can resolve to the base copy while the path resolves to the patch copy. After mounting, `ro-uexport`:

1. resolves every path (as CUE4Parse 1.2.2 compares paths: ordinal, case-sensitive; two spellings of one asset are two paths) to one copy: the highest patch tier first (`*_N_P` containers over base containers), then the container file name in ordinal order;
2. stops if the copies of the chosen tier differ in size, or, for every path with several copies in that tier, in SHA-256 of their bytes (26,504 paths, 82,820 copies for build 2026-12-04, about 50 s);
3. stops if CUE4Parse's own path index resolves a path outside the chosen tier (payload files are found through it);
4. re-points every package id to the copy chosen for its path (84,199 distinct ids, the size of CUE4Parse's id index; the number re-pointed differs per mount and is only logged).

The 14i prototype reported 26,981 hashed paths and 84,199 ids. The id count is the same. Its hashed-path count cannot be reproduced (its code is gone); for build 2026-12-04, paths with several copies in the chosen tier are 26,504 (the rule above), grouped case-insensitively 26,424, with several copies in any tier 27,360.

Every package is then loaded through the pinned copy. Because two copies of one tier are byte-identical, the output does not depend on which mount won.

## 7. Level property resolution (`level-export.md` section 4)

For each selected export the layers are, from highest to lowest priority:

1. the properties stored on the instance in the level;
2. its archetype chain (`TemplateIndex` of the IoStore export map): the component template `<Name>_GEN_VARIABLE` or the class default object subobject of its Blueprint class, then of each parent Blueprint, or the class default object `Default__<Class>_C`, then those of the parent Blueprints;
3. for an export whose class is a Blueprint class: every member that a Blueprint class of its `classChain` declares itself (the `ChildProperties` of its BlueprintGeneratedClass export, the layout CUE4Parse decodes with) and that no layer above stores, with the zero value of its type. Nothing but the class default objects can give such a member a value, and they do not store it, so it is the zero value (example: `PlayerTown_C.GateName` is set on 46 of 188 start points; the other 142 get `""`). Members without a safe zero value (structs, texts, maps, sets, soft references, an enum without a value-0 member) get none and are listed in the report (`blueprintMembersWithoutDefault`);
4. the native object at the end of the chain (`/Script/...`), from `tools/ro-uexport/native-defaults.json`: explicit values with their source and a `status` (`verified`: read from the memory dump of the build; `guessed`: an assumption, R-PROTO-10, counted in the report). For build 2026-12-04 every entry is `verified`: the engine component class defaults (SceneComponent transform, BoxExtent 32, SphereRadius 32, capsule 44/22), `Default__MMOPlayerStart` (TownNation `Nation::ALL`, RandomRadius 1000, PlayerLevelCap 0, ClanID 0, IsZoneOwnerArea false) and its `CollisionCapsule` (92/40), `Default__MMOSpecialReginon` (RegionInfo 0, SegmentLength 100), `Default__SpecialRegionArea` (ProteanBaseRadius 200, LunaskarBaseRadius 200, RoomNumber 0), `Default__SpecialSkillArea` (BlockedSkillList and EnabledSkillList: four empty class lists each; OverrideSkillInfoList empty), the root and spline subobjects of `NativeObjeActor`, `MMOFishingArea` and the region classes (identity transform; the splines and the engine `Default__SplineComponent` also carry the USplineComponent constructor curves, two points each for `position`, `Rotation` and `Scale`, confirmed in the dump; only `Points` are written, as CUE4Parse writes curves, and no `ReparamTable`), all read from `RiseOnline_InZone_20261203_173509.dmp` with `tools/ro-ramtables` at the member offsets of the SDK dump, and the section 3a values for `MMOFishingArea` and `NativeObjeActor`. Where the entry says `typeDefaults`, every other member **the class itself declares** (usmap) gets the zero value of its type; parent classes are not included (an engine parent such as `Actor` has non-zero constructor defaults: `bCanBeDamaged` true, `NetUpdateFrequency` 100 ...) (bool false, numbers 0, enum member with value 0, name `None`, string empty, array empty, object null; structs, texts, maps and sets get none).

A property already present is kept. A struct present in a higher layer is completed member by member from lower layers (UE stores a struct property as a delta against the archetype's value). Arrays and leaf objects (references, texts, soft paths, gameplay tags) are never merged. Native objects without an entry give no values and are listed in the report (`missingNativeDefaults`); the `level_actor` extractor then stops on any mapped NOT NULL column that is still absent (`level-export.md` section 4 step 5), so the gap is visible instead of guessed.

## 8. Known differences from the prototype outputs

Checked on build 2026-12-04 against the prototype files in `riseonlinepoc/data` (values compared as JSON):

- `pak_mmo_datatables.jsonl` (154 paths), `pak_worldmap_assets.jsonl` (49), the 867 Quest/SkillQuest exports of `pak_quest_assets.jsonl`: equal; `worldmap-pois.jsonl` / `worldmap-maps.json`: equal except the K73 texts (below). The prototype files hold a second (base) record for many paths; the readers keep the last record, which is the record written now.
- 8 UI widget packages of the quest selection and 5 MonsterInfoDb rows (65012..65016, `TringerNotityfNiagra.ObjectPath`, dropped by the extractor) differ only in the export index of a reference into a package whose base and patch copies differ: the prototype resolved those imports to the base copy (the unpinned mount), `ro-uexport` to the patch copy.
- Byte format: compact JSON (`{"a":1}`) instead of Python's `{"a": 1}`; same values.
- Texts that only have a `CultureInvariantString` (325 POI labels, all 49 map display names) are exported (decision K73); the prototype wrote them as `""`. Because rows sort by label, 6 POI rows sit on another line than in the prototype file; everything else in `worldmap-pois.jsonl` and `worldmap-maps.json` is equal.

## 9. Names and FName numbers (task 14E-3)

UE shows an FName with number N > 0 as `Base_{N-1}` (FName::ToString). The names `ro-uexport` writes come from two places:

- **Names stored in the packages** (NameProperty values, object and export names, map keys, Blueprint enum values, and the member names of Blueprint structs) are written with their number: CUE4Parse writes `FName.Text` (unit test: number 2 gives `_1`, also through the JSON serializer).
- **Names from the usmap** are plain strings without the number: native enum members and the property names of native classes and structs. Native enum values are corrected (below). Native property names are **unchecked**: a native member name with an FName number would lose it, and `enum-names.json` does not cover them (no mapped value is known to depend on one).
- **Native enum values.** The usmap gives `PlayerResHpType` values 6 .. 10 all as `Player_USER_IS_FARM`. `tools/ro-uexport/enum-names.json` holds every native enum member whose FName number is not 0, as UE displays it, and is applied to the usmap enums before anything is decoded, so EnumProperty and enum ByteProperty values and the zero values of section 7 carry the number (`Player_USER_IS_FARM_1` .. `_5` = 6 .. 10). No numeric values are written; the importer's catalog check stays the authority. The values were read from the memory dump of the build (`RiseOnline_InZone_20261203_173509.dmp`) with a reader over `tools/ro-ramtables` (object table and FName pool of `tools/ro-ramtables/builds/<build>.toml`): every object of class `Enum` under `/Script/` — 2,639 objects; 2,638 enums read (17,630 members), the one skipped is the class default object `/Script/CoreUObject.Default__Enum`, which has no names; 136 members with a number in 25 enums. **UEnum layout of this build:** +0x40 pointer to the FName array (8 bytes per member: uint32 name index, uint32 number); the pointer is **low-bit tagged**, clear bit 0 before reading; +0x48 pointer to the int64 value array (also tagged); +0x50 int32 member count. Validation enums: `PlayerResHpType` (12 members; values 6 .. 10 have numbers 2 .. 6) and `Nation` (5 members, all number 0).
- **Rules when applied.** Each entry must be `Base_<digits>` whose base is the usmap name of that value. Two members can share a value and the usmap keeps one of them: such values are listed in the file under `aliases` with the usmap name expected (only `EWaveTableResolution` 12: `Res_Max` kept, `Res_4096` reported as `aliasedValuesKept`). Any other base mismatch stops the export ("enum-names.json is stale for this build"), and so does an enum that still gives one name to several values after the file is applied (the C1 failure of `task-14i-impl-report.md`). An unknown enum or value stops it too.

**On a client patch (K36).** Re-read both files that come from the memory dump, from a dump of the new build: `tools/ro-uexport/enum-names.json` (re-check the UEnum layout above on the two validation enums first; a changed layout shows as absurd counts or names) and `tools/ro-uexport/native-defaults.json` (the member offsets come from the SDK dump of the new build). Then check the report of the first export: `enumNames.enumsStillAmbiguous` must be empty (the export stops otherwise), `enumNames.aliasedValuesKept` must list only `EWaveTableResolution 12` (any other alias means the file is stale), `counts.missingNativeDefaults` and `counts.nativeDefaultValuesByStatus.guessed` must not grow, and the self-test must pass.

For build 2026-12-04 the numbers change only `AnimType` of the gathering nodes and their class defaults (`level-actors.jsonl`: 2,617 node instances and their Blueprint defaults; `pak_data_assets.jsonl`: 75 node class defaults); no other value of any file changed (the other differences between the v2 and v3 exports are the exports added for `bossPoint_C` and `AICharacter_ChildKule_C`, level-export.md section 3). Every node class has exactly one AnimType: crops `_1`, herbs `_2`, skins `_3`, excavation `_4`, ore mines (copper, iron, gold, silver, titanium, mythril) `_5`; stone, sand and wood nodes keep `IS_MINING` / `IS_WOOD`.

**Export v4 (2026-12-09, K106).** The levels export also maps `NPC_C` and `/Script/Engine.WorldSettings` (`level-export.md` section 3, 14j). Only `data/levels/level-actors.jsonl` changes: 178 to 212 level lines, now with 394 placed `NPC_C` (every one with `SSid`) and 65 `WorldSettings` exports and their components; the other files are byte-identical to v3. The snapshot took it from the export root `2026-12-04-v4` (`manifest.toml` `source_root.uexport`).

**Export v6 (2026-12-21, K197).** The levels export also maps `Bp_Anvil_C` and every Blueprint subclass of it (`level-export.md` section 3, Phase 4 Task 26), matched through the class chain like the gathering nodes (pattern `<Bp_Anvil_C or a subclass>`). Only `data/levels/level-actors.jsonl` changes: the one placed anvil of build 2026-12-04 (`DorionAnvil_2` of L_Dorion, class `DorionAnvil_C`) with its components, and two class-default lines (`Bp_Anvil`, `DorionAnvil`); every other export of every level is unchanged, and the other files are byte-identical to v5. The snapshot took it from the export root `2026-12-04-v6` (`manifest.toml` `source_root.uexport`).

**Export v7 (2026-12-24, K297).** Every export of a level line carries `package` (section 4d): the level's own package or the World Partition cell it is stored in. Before v7 nothing in the output named a cell: `ObjectPath`s into a cell are rewritten into the level, `ObjectName` starts at the cell's world (`L_Dorion:PersistentLevel...`), and the report counts the cells without their names, so the cell of an actor could not be derived from an export of v6. Only `data/levels/level-actors.jsonl` changes, by that one field; every other file is byte-identical to v6. The import reads it for `content.map_anvil.cell` (client 17.0.0 puts `DorionAnvil_2` into a cell of L_Dorion). The snapshot of build 2026-12-17 takes it from the export root `2026-12-17-v7`; build 2026-12-04 stays on v6 (no level of that build has cells, so its anvil has no cell).

**Export v8 (written 2026-12-22 as v7, not run; Phase 7 Task 2; renumbered after K297's v7).** Two selections grow: the assets export also takes `SpinBoard/SpinGroupInfo/` (3 packages) and `CollectionRace/CRAssets/` (1 package), and the levels export maps `MountRace_StartPoint_C` and `MountRace_EndPoint_C`. Expected: `pak_data_assets.jsonl` 1953 → 1957 packages; in `level-actors.jsonl` two more actors in L_MountRace with their components, and their class-default lines. Every other file stays byte-identical to v7. Anything else is a finding. Until it runs, the values stand in `docs/phase-7/client-event-assets.md`.

**Export v9 (2026-12-27, K390 (3), RE G5E-Q1).** The levels export also maps `BP_CastleDefenseWarCrystal_C`, `BP_CastleDefenseWarInteractableDoor_C` and `BP_SevenfoldMonument_C`, the attackable placed pawns of the castle war and of Sevenfold. Only `data/levels/level-actors.jsonl` of build 2026-12-23 changes (219 to 222 lines, sha256 `1dad0b69…`): three class-default lines, and the crystal and four doors of L_CastleDefenceWar and the monument of L_IsleOfConquest_Revize with their components; nothing was removed or changed, and no level has an actor without its root or a missing native default. `ro-import level-spawner` reads the three classes into `spawn_point` (one entry each). The snapshot of build 2026-12-23 takes it from the export root `2026-12-23-v9` (`manifest.toml` `source_root.uexport`); its manifest entry is the file's plain sha256 and line count. A worktree whose snapshot files are not hard links of the main checkout copies the v9 file itself.

**Export v10 (2026-12-28, K390 (3)).** The levels export also maps `ATeam_Kristal_C`: the five crystals of Titan's Arena (L_ClanBoss_5v5) that the bases' `PlayerTown_C.FiveClanCrystal` name (`ATeam_Kristal_C_1`, `_2`, `_3`, `_5`, `_7`; placed hidden, `SSid` = `SpawnSSid` = 4317, `ActorRespawnTime` 30 s, `KillPoint` 25). Only `data/levels/level-actors.jsonl` of build 2026-12-23 changes (222 to 223 lines, sha256 `1a87bab3…`): one class-default line and 45 exports of L_ClanBoss_5v5 (the five crystals and their components); no export of v9 was removed or changed, and `DefaultGame.ini` is byte-identical. `ro-import level-spawner` reads the crystals into `spawn_point`; their NPC has a server template (content 0915). The snapshot takes it from the export root `2026-12-23-v10` (`manifest.toml` `source_root.uexport`; the entry is the file's plain sha256 and line count), and a copy stands in `.superpowers/release/trial-17/snapshot-v10`.

**Export v11 (2026-12-28, K390 (3)).** The levels export also maps `GiftBox_C` (the 12 check points of L_MountRace: a 247.09 cm sphere and the class default `GiveItems`, eight race skill items) and `FiveClansTownArena_C` (the five base areas of L_ClanBoss_5v5, placed, each with its box (`Volume`) extent and rotation and its `PlayerTown` base; RE-TA-6 read it as spawned at run time), and writes the class defaults and component templates of `FiveClansTownArena` and `BP_FiveClansGameMode` (`LevelClasses.RuntimeClassAssets`). The report gains `placedClassesPerLevel`: every placed actor class of each level with its cells, mapped or not. Only `data/levels/level-actors.jsonl` of build 2026-12-23 changes (223 to 226 lines, sha256 `3dd46f26…`): three class-default lines and the new exports of L_MountRace (36) and L_ClanBoss_5v5 (15); nothing of v10 was removed or changed, and `DefaultGame.ini` is byte-identical. The snapshot takes it from the export root `2026-12-23-v11`; a copy stands in `.superpowers/release/trial-17/snapshot-v11`.

**Selection change (2026-12-25, Z1, RE 4290f1cee; not exported yet).** The levels export also selects `Bdv_MapV001.umap` wherever the pak stores it (`PackageExport.Levels`): the level of zone 15000 "Land of Despair" (`DT_DungeonInfoDB`), which no package under `Maps/` holds, so no export up to v7 has it. The next export of build 2026-12-17 brings its actors; until then zone 15000 keeps its definition row with no spawns or ground (open list, Phase 9). The ground grids (`heightmap`, section 10) still take the levels under `Maps/` only: once the package's path is known from that export, extend `HeightmapExporter.LevelRoot` handling to it, or the zone stays without ground.

## 10. Ground heights (`heightmap`, Phase 4 Task 4a, K178, K182)

```
ro-uexport heightmap --build <name> [--out <dir>] [--cell <cm>] [--only <package text>] [--enum-names <file>]
```

Writes the ground height of every level package under `RiseOnline/Content/Maps/` into `--out`, by default
`<repo>/data/zones/<build>/` (committed, unlike the snapshot files): one `.rozh` file per level with a
landscape or a navmesh, and `manifest.json` listing every level (a level without ground data gets
`"file": null` and a reason). `--cell` is the cell size in cm (default 200, `HeightmapExporter.DefaultCellSize`, section 10c). `--only` keeps the level packages whose path contains the text, for development runs; the
manifest then lists only those, so a committed export is always a run without `--only`. The pinning of
section 6 applies. The research behind it is `docs/phase-4/ground-height.md`.

The landscape and the navmesh are read from the level's own package. `heightmap` and `navmesh` stop with an error if a
World Partition cell of the level (section 4d) holds a landscape or navigation data. The manifests carry `usmapSha256`.

### 10a. Sources and sampling

Per level, at every cell centre:

- **Landscape** (`ALandscape` actors): the heights of every `LandscapeComponent`, decoded from mip 0 of its
  heightmap texture (`ULandscapeComponent.GetHeightmap()`, filled by CUE4Parse from the
  `LandscapeTextureStorageProviderFactory`): texel `h = R << 8 | G`, local `(h - 32768) / 128`, world
  `loc.Z + local * scale.Z`; vertex (x, y) of a component at `loc.XY + scale.XY * (SectionBase + (x, y))`; two
  subsections are 2 x 2 texel blocks of `SubsectionSizeQuads + 1` with the shared edge duplicated. A point
  between vertices is interpolated on UE's quad triangulation (diagonal (0, 0)-(1, 1): triangles (00, 11, 10)
  and (00, 01, 11)); the landscape's root rotation (UE `FRotationMatrix` of pitch, yaw, roll) is applied, and every
  triangle is rasterised in world space (one sample per landscape and cell). The export stops on an attached landscape, a heightmap that is not
  `PF_B8G8R8A8`, a missing mip 0, a texel offset that is not whole or a component layout that does not add up.
  `landscapeEdgeMismatches` counts border vertices two neighbouring components disagree on (a decode check).
- **Navmesh** (`ARecastNavMesh`, version `NAVMESHVER_TILEVERT_ENCODING` only): every valid Detour tile; each
  ground polygon (type 0) whose area is not `NavArea_Null` (looked up in the actor's `SupportedAreas`)
  contributes its detail triangles. Vertices and detail vertices are offsets from the tile's `BMin`; Recast to
  UE is `(X, Y, Z) = (-r.x, -r.z, r.y)`. A cell centre inside a triangle's XY projection (edges included)
  gets the triangle's height there; a triangle without XY area gives nothing.
- **Layers:** the samples of a cell, sorted, form one layer while each is at most `mergeDistance` above the
  previous one (the navmesh `WalkableClimb`, the agent step height, 35 cm; 0 when the level has no navmesh). A layer's height is
  its landscape sample if it has one, else its highest navmesh sample; heights are rounded to whole cm
  (midpoint away from zero). Reasons: `docs/phase-4/ground-height.md` sections 4 and 6.
- **Grid:** the bounds are the union of the landscape rectangles and the navmesh vertices; the origin is
  rounded down to a multiple of the cell size.

### 10b. File format

`docs/phase-4/ground-height.md` section 7 is the specification of the `.rozh` file (52-byte header, raw
DEFLATE payload of per-cell layer counts and delta-coded u16 heights above `base_z`) and of `manifest.json`.
`ZoneHeightFile.Decode` is the reference reader with every check of section 7b, and `LayeredGrid.CellOf` / `TryPick` hold the
lookup and the ground rule of section 7c (the highest layer at or below `Z + mergeDistance`, else the nearest,
ties to the lower); unit tests pin the header and payload bytes, the refusals and the rule. The manifest also carries
`navmeshCellHeight` (read from the tiles) and `spanCm`.

### 10c. Size and cell size

The default cell is 200 cm (K185): 23.6 MB for build 2026-12-04, committed in plain git; 100 cm would be 79.2 MB.
The sizes per level are in `docs/phase-4/ground-height.md` section 6d.

### 10d. Reproducibility

The output depends only on the client build, CUE4Parse and the .NET runtime's DEFLATE (zlib-ng, level
`SmallestSize`): levels in ordinal package order, cells row-major, layers ascending, the manifest with sorted
keys. A compressor change shows as a changed `sha256` with an unchanged `payloadSha256`.

### 10e. Tests

- Unit tests (`tests/RoUexport.Tests/HeightmapTests.cs`, scope `uexport`): texel decode and the subsection
  layout, the quad triangulation, the actor transform, edge mismatches, the Detour vertex rules and the Recast
  to UE conversion, the grid origin, the layer merge on synthetic landscapes and navmesh triangles, the file
  header and payload bytes, the reader's refusals, byte reproducibility.
- Full tests (`tests/RoUexport.FullTests`, scope `full`, `scripts/ci.ps1` only; not in the solution): a
  re-export compared byte for byte with `data/zones/<build>/`, every `content.zone_map` level has a grid, and
  the Dorion spawn points lie on a ground layer (tolerance derived in `docs/phase-4/ground-height.md`
  section 6). They need the client configuration of sections 2 and 2a (a client of build 2026-12-23) and the
  build snapshot and fail without them.

## 11. Navmesh (`navmesh`, Phase 8 Task 9, K18, K178)

```
ro-uexport navmesh --build <name> [--out <dir>] [--only <package text>] [--enum-names <file>]
```

Writes the navmesh of every level package with cooked Recast tiles into `--out`, by default
`<repo>/data/navmesh/<build>/`: one `.ronm` file per level and `manifest.json` listing every level (a level
without a navmesh gets `"file": null` and a reason). The folder is not the ground heights' (`data/zones`):
their full test compares that folder file by file. `--only` as in section 10.

### 11a. What is taken

The source is the tile data section 10a samples: `ARecastNavMesh`, version `NAVMESHVER_TILEVERT_ENCODING`
only. More than one navmesh with tiles in a level stops the export.

- **Polygons:** every ground polygon (type 0) whose area is not `NavArea_Null`. Vertices become UE cm,
  `(X, Y, Z) = (-r.x, -r.z, r.y)`, rounded to whole cm (`maxRoundingCm` is the largest move); corners are put
  counter-clockwise (X right, Y up). A polygon without area after rounding is left out and counted
  (`polygonsWithoutArea`); one that leaves its cell stops the export. One that is not convex is cut into convex
  parts, which cover it exactly and are open to each other (`polygonsMadeConvex`); one that crosses itself stops the export.
- **Left out:** the detail triangles (the ground heights hold them), the BV tree, clusters, and jump links
  (off-mesh connections and segments; counted as `offMeshConnections`, `offMeshSegments`, `offMeshPolygons`).
- **Cells:** the tile grid. Tile X covers `[X, X + 1)` tile sizes along Recast X, so it is column `-(X + 1)`
  from the origin `-Orig`; rows alike. The layers of one tile place are one cell.
- **Links inside a tile:** the polygon's `Neis`; the whole edge is open.
- **Links across a border:** the cooked tiles hold none; Detour makes them when it loads a tile. The export
  does the same (`dtNavMesh::connectExtLinks`, `findConnectingPolys`, `overlapSlabs`, UE 5.8): two edges on one
  border line whose spans overlap by at least 0.01 cm, and whose heights at the ends of the overlap are at most
  two climbs apart; when that holds at one end only, the detail heights there must be at most one climb
  apart. The open part is the overlap. A link whose target has none back is left out and counted (`oneWayLinks`).

### 11b. `.ronm` file (version 1), little-endian

| Offset | Type | Field |
|---:|---|---|
| 0 | 4 bytes | magic `RONM` |
| 4 | u16 | version 1 |
| 6 | u16 | flags: 1 (the payload is raw DEFLATE) |
| 8 | u32 | CRC-32 (ISO-HDLC) of all bytes from offset 12 to the end |
| 12 | f32 | cell size (the tile size), cm |
| 16, 24 | f64, f64 | X and Y of the corner of cell (0, 0) |
| 32, 36, 40 | f32 x 3 | agent radius, height and climb, cm |
| 44, 48, 52, 56, 60 | u32 x 5 | number of cells, vertices, polygons, corners, links |
| 64 | u32 | payload length: 12 cells + 12 vertices + 3 polygons + 4 corners + 9 links |
| 68 | u32 | compressed length: the rest of the file |

The payload, one list after the other; "delta" is the wrapping 32-bit difference to the entry before (the first to 0):

1. Cells: column i32, row i32, polygons u32; ascending by row, then column. The polygons follow this order.
2. Vertices: X, Y, Z as i32 deltas, whole cm.
3. Per polygon a u8 each: all corner counts (3 to 6), all area ids, all link counts.
4. Corners: vertex numbers as u32 deltas.
5. Links, by polygon, then edge: all targets (u32, wrapping difference to the link's own polygon), all edges (u8:
   from that corner to the next), all starts and all ends of the open part (u16: 0 is the edge's first corner,
   65,535 its second).

The server's reader (`ro_content::navmesh::file::decode`) checks the magic, version, checksum, flags and lengths
before it allocates, then the mesh (`NavMesh::from_parts`): the cell order, corners inside their cell (1 cm of
rounding), convex counter-clockwise polygons, every link and its way back. A file that fails is refused with its
name and the reason, and the level runs without a navmesh.

### 11c. `manifest.json`

`format` `ronm`, `version`, `tool`, `build`, `cue4parse`, `totalBytes`, and `levels`: `level`, `file`, `reason`
(without a file), the counts named above, `maxPolygonsPerCell`, `maxLinksPerPolygon`, `areas` (id, class, polygons),
`bytes`, `payloadBytes`, `sha256`, `payloadSha256`, `sourceSha256`. The loader reads `format`, `version`, `build` and
each level's `level`, `file` and `reason`.

### 11d. Tests

`tests/RoUexport.Tests/NavExportTests.cs` (scope `uexport`) on hand-made tiles; the payload of its two squares is
the one the server's reader is tested with. `tests/RoUexport.FullTests/NavMeshFullTests.cs` (scope `full`): a
re-export compared byte for byte, and the levels against those of the ground heights.

### 11e. First run (client 2026-12-17, 2026-12-23)

34 of 65 levels have a navmesh; 14 minutes; **59,651,982 bytes** of files, 288,562,680 bytes unpacked. 4,005,954 polygons,
8,544,218 links, none one-way. At most 232 polygons in a cell (L_HagardCastleNew) and 12 links at a polygon. Largest
rounding 0.50 cm (L_ClanBoss); it is not 0, as was expected before the run. 359 polygons had no area, 3 were not convex and
were cut (one each in L_Dorion and both Lunaskar maps). Jump links: 0 connections, 0 segments. Areas:
NavArea_Obstacle (1), PlayerArea_C (2), PlayerAreaKaldirim_C (3), PlayerAreaOtoban_C (4), SpawnArea_C (5), NavArea_Default (63).

Checked with a second reader written for it: checksums, every polygon convex, every link with a way back; and all 555 monsters of
the official recording of 2026-12-22 stand on a polygon (481 in Dorion, 74 in Protean Kingdom New).

All 34 files are in git (user, 2026-12-23), the largest 8.4 MB. The four nation maps that are no longer played make up 14.3 MB of them.

## 12. Research exports: `kismet`, `list`, `export` (Phase 8, the end-to-end pipeline port)

Ports of the prototype's `cue4parse-export` modes (`riseonlinepoc/docs/END-TO-END-PIPELINE-HANDOFF.md` stages 1 and 4), for reverse engineering. They read through the pinned provider (section 6), so every path gives one record, read from the copy of its highest patch tier: no "keep the last record per path" step for the reader, unlike the prototype's output. Nothing of these files enters a snapshot.

```
ro-uexport kismet --build <name> --match <regex> [--out <dir>] [--enum-names <file>] [--on-error stop|record]
ro-uexport list   --build <name> --match <regex> [--out <dir>] [--enum-names <file>]
ro-uexport export --build <name> --match <regex> [--out <dir>] [--enum-names <file>]
```

- `--match` is a .NET regular expression over the virtual path (`RiseOnline/Content/MMO/...`), case-insensitive as the prototype's; an invalid or empty one is a usage error (exit code 2). `kismet` and `export` take the `.uasset` and `.umap` paths it matches, `list` every path.
- `--out` defaults to `<repo>/tmp/match/<build>/` (git-ignored). The configuration is that of section 2.

### 12a. `kismet`: Blueprint bytecode

CUE4Parse reads a function's Kismet bytecode only when the provider's `ReadScriptData` is on (off by default); the command switches it on. For every export of a selected package that is a `UStruct` with a non-empty `ScriptBytecode` (a Blueprint function, the event graph `ExecuteUbergraph_<Class>` included), one line:

```
{"path": "RiseOnline/Content/.../ClanSubSystem.uasset", "func": "NewFunction", "outer": "ClanSubSystem_C",
 "offsets": [0, 13, ...], "bytecode": [{"Token": "EX_Let", ...}, ...]}
```

- `bytecode`: the top-level statements as CUE4Parse's own `KismetExpressionConverter` writes them: `Token` is the `EX_*` name, then the members of the expression (`Function` and `Parameters` of a call, `ObjectExpression` and `ContextExpression` of an `EX_Context`, `Variable`, `Value` of a constant, `CodeOffset` of a jump ...).
- `offsets`: the `StatementIndex` of each top-level statement (its byte offset in the script), parallel to `bytecode`. A jump's `CodeOffset` is such an offset, so a `JumpIfNot` or a switch case maps to the statement it reaches. (The prototype looked `StatementIndex` up as a property; it is a field, so its `offsets` were all `null`.)
- `outer` is left out when the function has none. Unlike the prototype, no `$type` names are written: `Token` names the expression, and the `$type` strings carry assembly versions.
- A package that fails to load stops the run (exit code 1), as everywhere in this tool. With `--on-error record` it is listed in the report under `failures` (`path`, `func` when a single function failed, the message with the key removed) and the run goes on; the exit code is then 1 when anything failed, so a script cannot take an incomplete file for a complete one.
- `kismet-report.json` (written last, deterministic): `tool`, `command`, `build`, `cue4parse`, `usmapSha256`, `match`, `packagesMatched`, `packagesWithBytecode`, `functions`, `file` (rows, bytes, sha256) and `failures`.

What the bytecode answers and what it does not: Blueprint logic (UMG widgets, event graphs, the Socket.IO emits of the clan and party sockets, switch tables of result codes) is there; the native C++ (`MMO_Native_Player`, the combat formulas) is not. Read a `SwitchValue` or `JumpIfNot` case through its offset, not its position in the list. The Socket.IO events are read out of this file by `tools/ro-uexport/socketio_emits.py` (`docs/tools/socketio-emits.md`).

Example: `ro-uexport kismet --build 2026-12-17 --match "Blueprints/(Clan|UserInterface/Emre/ItemRecoverModule)/"`.

### 12b. `list` and `export`

`list` writes the matched paths, one per line (LF, ordinal order): the full pak index, where a local unpacked copy is partial. `tools/ro-uexport/zendecode.py` takes it to name the packages retoc did not give (`docs/tools/zendecode.md`). `export` writes `{path, exports}` per matched package as in section 4a; a failing package stops the run.

### 12c. Tests

`tests/RoUexport.Tests/KismetTests.cs` (scope `uexport`, no client): the selection and its order, invalid patterns and `--on-error` values, the key order of a bytecode line, the report keys, the file list text. The bytecode itself is CUE4Parse's: it is checked by running the command on the client (the clan socket events of `docs/phase-9/re-u8-u12-u14-clan-party-socketio.md` must come out of `ClanSubSystem`).

## 13. The client's game text: `locres` (P9-459)

`ro-uexport locres --build <name> [--out <dir>] [--only <path text>]` writes every `.locres` file of the client into
`<repo>/tmp/locres/<build>/locres.json` (not tracked): `{file: {namespace: {key: text}}}`, sorted at every level, so two
runs give the same bytes. `--only` keeps the files whose path holds the text, for example `GamePlayLocalization` (the
game's own lines, English and Turkish). The provider, the pak key and the usmap come from the configuration of
sections 2 and 2a, as for every command; the key is never on the command line or in the repository. A file that does
not read stops the run.

The game text carries no player data. The server cites its lines (the macro captcha, the exchange errors) in the RE
documents; this command lets our own tools read them again for a new build.

### 13a. Tests

`tests/RoUexport.FullTests/LocresFullTests.cs` (run with the other ro-uexport full tests by `ci.ps1 -Scope full`): the `GamePlayLocalization` files of a client of
build 2026-12-23 hold the lines of the macro captcha, more than 14,000 strings, and two runs write the same file. It needs
the client configuration and fails without it.

