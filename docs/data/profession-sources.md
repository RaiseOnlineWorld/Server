# Group 14i (professions): sources, exports and extractors

Status: design for approval (`.superpowers/sdd/2026-12-06-phase-0-foundation/task-14i-approval.md`). Decision K60: group 14i covers crafting, gathering, fishing and dismantling; it takes over 14g's crafting targets (`craft_exchange_list`, `dismantle_group`, `craft_career_asset`, `gathering_object`) and 14h's gathering and fishing level actors. Table names are proposals (user decision N1 of the approval paper).

Binding: `docs/rules/code-and-architecture-rules.md` (R-PROTO-1, R-PROTO-10, R-SEC-1), decisions K33, K40, K46, K51-K53, K55-K60, `docs/data/naming-standard.md`, `docs/data/mapping/_format.md`.

## 1. Tables

| # | Table | Rise name | Kind | Rows |
|---|---|---|---|---:|
| A1 | `content.profession` | MMOCraftInfoLevel | imported | 19 |
| A2 | `content.profession_level` | MMOCraftInfoLevel.ExpLevel (CareerLevelUP) | imported (RAM) | 900 |
| A3 | `game.character_profession` | PlayerCraftInfo | dynamic | — |
| B1 | `content.crafting_recipe` | CraftingExchangeAsset | imported | 1,485 |
| B2 | `content.crafting_recipe_input` | .NeedItemArray | imported | 3,929 |
| B3 | `content.crafting_recipe_profession` | .NeedCraftTypeAndXPInfo | imported | 951 |
| B4 | `content.crafting_recipe_reward` | .RewardItemArray / .RewardItemExArray | imported | 4,697 |
| B5 | `content.crafting_recipe_list` | DT_CraftExchange_*DB, DT_NonCareer_Craft_ExchangeDB | imported | 3,309 |
| B6 | `content.dismantle_rule` | DismantleExchangeAsset | imported | 9 |
| B7 | `content.dismantle_rule_reward` | .RewardItemArray | imported | 25 |
| C1 | `content.gathering_object` | DT_GatheringObjectInfo | imported | 101 |
| C2 | `content.map_gathering_node` | NativeObjeActor (placed node actors) | imported (level) | 3,387 |
| C3 | `content.map_gathering_node_tool` | NativeObjeActor.PlayerEquipItems (CareerRequiredItems) | imported (level) | 17,221 |
| C4 | `content.map_gathering_node_drop` | CareerRequiredItems.DropItem (CarftDropItem) | imported (level) | 98,101 |
| C5 | `content.gathering_equipment` | CareerRequiredItemsEquip | imported | 49 |
| C6 | `content.map_gathering_point` | ObjetRandomPoint_C | imported (level) | 4,593 |
| C7 | `content.map_gathering_spawner` | ObjectSpawner_C | imported (level) | 8 |
| C8 | `content.gathering_item` | GATHERING_ITEM (server database) | server_owned (operator, empty) | 0 |
| C9 | `content.gathering_item_group` | GATHERING_ITEM_GROUP (server database) | server_owned (operator, empty) | 0 |
| D1 | `content.fish` | MMOFishInfo | imported | 41 |
| D2 | `content.fishing_rod` | MMOFishEquip | imported | 29 |
| D3 | `content.map_fishing_area` | FishArea_C (MMOFishingArea) | imported (level) | 148 |
| D4 | `content.map_fishing_area_fish` | .Level1Drop .. Level4Drop | imported (level) | 2,361 |
| D5 | `content.map_fishing_area_rod` | .EquipItem | imported (level) | 2,398 |
| D6 | `content.map_fishing_area_spline_point` | SplineComponent points | imported (level) | 511 |

Server-side gathering drops: the SDK has the server database loaders `ServerDataBase.LoadGatheringItemTable`, `LoadGatheringItemGroupTable` and `LoadGatheringItemSubGroupTable`, and the drop the server assembles (`GATHERING_DROPDATA`) carries a group list with count and rate per item, a sub-group map and a secondary item, none of which the node lists (C4) have; `GATHERING_ITEM_GROUP` rows apply to a zone range that the node `ObjectDropZone` fits. The official server therefore probably draws (part of) each drop from these server-only tables. C8 and C9 are their Rise-shaped, operator-filled form (approval paper D7); the sub-group table is not designed because its row struct is not in the SDK.

Stays in other groups (referenced): `content.item(item_id)` (14b); `gathering_tool`, `gathering_class_bonus`, `gathering_tool_bonus`, premium and title bonuses (14e); `zone_channel_rule` switches and `zone_map.level_path` (14f); tool runes `rune_stone` (14g).

## 2. Snapshot files and the export

| File | Producer | Content |
|---|---|---|
| `data/assets/pak_data_assets.jsonl` | read-only CUE4Parse exporter with the pinned provider (2a), `assets` mode, paths `^RiseOnline/Content/MMO/(MMOObje/(Exchanging\|CareerDatabase\|NonCareerDatabase\|FishSystem\|MineObjects)/\|MMOObje/[^/]+\.uasset$\|Dismantle/\|DataTables/(Crafting\|DismantleSystem\|Gathering)/\|RewindableConversion/\|Blueprints/UserInterface/Emre/(ItemChangerModule/ItemChangeGroups\|ItemRecoverModule\|SpinBoard/SpinGroupInfo\|CollectionRace/CRAssets)/)` (the last two since Phase 4 Task 11a, +16 packages since the export of 2026-12-20: `docs/phase-4/upgrade-tables.md`) | one line per package `{path, exports}`: 1,485 CraftingExchangeAsset, 19 MMOCraftInfoLevel, 9 DismantleExchangeAsset, 41 MMOFishInfo, 29 MMOFishEquip, 49 CareerRequiredItemsEquip, the class defaults of the 97 node Blueprints and of NativeObjectBaseActor_C (1,937 packages) |
| `data/levels/level-actors.jsonl` | the level export of `docs/data/level-export.md` (14f) with the pinned provider and the classes of section 4 | placed actors with their properties |
| `dump_ram_MMOCraftInfoLevel_ExpLevel.jsonl` | Task 13b RAM table tool (`ro-ramtables`) | 900 career level rows |

`data/database/pak_mmo_datatables.jsonl` (existing) holds the seven DataTables used here. The pak AES key and the usmap come only from configuration (environment or a local file outside git); they never enter the repo, the snapshot or a log (R-SEC-1).

### 2a. Deterministic provider (required for every pak export)

CUE4Parse resolves a path through a priority-ordered index (patch `_0_P` containers win), but it fills its **package-id index** (`FileProviderDictionary._byId`, used to resolve IoStore imports such as a Blueprint's parent class) from parallel container mounts with no priority: the last writer wins. An import can therefore resolve to the unpatched base container while the same path resolves to the patch. The base and patch copies of `/Game/MMO/MMOObje/NativeObjectBaseActor` differ (53,289 vs 55,480 bytes), so the properties of every gathering node instance and node class default decoded against the wrong parent layout in some runs and cleanly in others (review 14i C1: 7, 0, 0, 0 decoded nodes in four identical runs). Probe: the id index pointed to `pakchunk61-WindowsClient.utoc` (base) in three runs and to `pakchunk62-WindowsClient_0_P.utoc` in one, while the path index always chose a patch container.

Rule for the real exporter: after mounting, resolve every path to one entry by a fixed order (patch container over base, then container file name ordinal), stop if the copies of the chosen tier differ (size or SHA-256), and re-point every package id to the entry chosen for its path. "The same" means the same size and the same SHA-256 of the bytes: the prototype hashes every path that has several copies in the chosen tier (26,981 paths, about 50 s) and stops on any difference (none today). With this rule five full exports of all 3,387 nodes gave the same SHA-256 (`ba246bd0…`) although the mount re-pointed between 12,385 and 19,480 of 84,199 ids per run; five data-asset exports were identical too (`bca2b33c…`). The data assets of the first export were unaffected (every export of its 1,602 packages compared equal): their classes are native and their properties are read from their own package.

**Same cause in 14f:** `NPC_C` instances (level-export.md: "decode as garbage, BaseTurnRate 1e284") decode cleanly with the pinned provider (L_KalebDungeon, 3 runs each: unpinned BaseTurnRate -8.6e9 / -2.4e+N, 18 property names; pinned SSid 8030, SpawnSsid, MapNpc, ReSpawn, Hostility, 26 property names, identical hashes). The usmap was not at fault.

## 3. Extractor `pak_data_asset` (new, group 14i)

Reads `data/assets/pak_data_assets.jsonl`; same value decoding as `pak_datatable` (`pak-datatable-extractor.md` §4: enums only through `enum_fields`, FText = source string, object reference = `<package>.<object name>`, soft path = asset path, structs flattened with `.`). The `uexport` origin writes one record per pak path (ruling P66), so a path that occurs twice is an error (as in `quest_asset`), not "last record wins". Unlike `pak_datatable`, a `drop` path need not occur in the data (fish `FishMesh` is listed for a member no asset stores today).

| Param | Required | Meaning |
|---|---|---|
| `class` | yes | export `Type` to select (e.g. `CraftingExchangeAsset`); every export of that type is one asset; assets are output sorted by object path |
| `fields` | without `array` | `Name=default|...`: every scalar member the mapping reads, with the **native class default** (3a) used when the asset does not store the member |
| `array` | no | explode these arrays (`A|B`): one row per element; element members come from `element_fields`; field `_array` = array name when more than one is given. `Outer.Inner` explodes the array `Inner` inside every element of `Outer` (an element without it is an error); field `_parent_index` = position in `Outer` |
| `parent` | with `Outer.Inner` | members of the `Outer` element every row repeats, output as `^Name`; the element's other members belong to the mapping of `Outer` |
| `element_fields` | with `array` | `Name=default|...` for element members; `RuneDetails.*=default` stands for all members of the `ItemRuinSlot` struct with their type defaults. For an array of plain values the only member is `_value` |
| `assert_default` | no | paths whose value must be zero in every asset (0, false, an empty text or array, the enum member of value 0, a struct of these); anything else is an error. Not output; on the dropped list. **Use it for element members (`[].`) only:** they are always stored. A member of the asset itself is stored only when it differs from the native class default (3a), so a stored `false` there means that the default is `true`; use `expect` for those |
| `expect` | no | `Name=value|...`: members of the asset that must be stored with this value in every asset of the class; another value, or a member that is not stored, stops the import. Not output; on the dropped list |
| `listed_active` | no | object path of a DataTable of row struct `RiseDataAssetList`. It must list exactly the assets of the class, each once and with `IsActiveAsset` true; anything else stops the import. The block then names `data/database/pak_mmo_datatables.jsonl` as its second file |
| `enum_fields` | no | member paths holding an enum (`[].` prefix for element members, `Slot*` = Slot1..Slot4) |
| `zero_is_null` | no | item-number fields where 0 means "no item": written as NULL so the item foreign key holds |
| `drop` | no | `paths=reason;...`: members not output (client texts, icons, members whose meaning is unresolved under R-PROTO-1); printed on the dropped list |
| `child` | no | arrays exploded by another mapping (`[].Inner` for an array inside an element); not output |

Output fields: `_asset` (object path `<package>.<name>`), `_index` (array mode), `_array`, and the listed members. A stored member that is neither in `fields`/`element_fields`, `drop` nor `child` is an error (a new client member never disappears silently). Unknown enum member, unknown reference shape or a differing FText localized string are errors, as in `pak_datatable`.

### 3a. Native class defaults (read from the memory dump)

UE stores only values that differ from the class default object; native defaults are not in the pak. They were read from `Default__<class>` in the memory dump `RiseOnline_InZone_20261203_173509.dmp` with a throwaway reader over `tools/ro-ramtables` (object table and FName pool of `builds/2026-12-04.toml`), which reads the first 1,600 bytes of each default object; member offsets and types from the SDK dump `C:\riseonlinepoc\docs\RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`. Only members the mappings read are listed; every other member is 0 / false / none.

| Class | Non-zero defaults |
|---|---|
| CraftingExchangeAsset | bIsActive true, MinCraftLevel 1, SuccesTime 1.0, Level 1 |
| DismantleExchangeAsset | bIsActive true, SuccesTime 1.0 |
| MMOFishInfo | bIsCountable true, WatchMin 5.0, WatchRate 100.0, FishExp 100.0 |
| MMOFishEquip | MinWatchFishTime 10.0, MaxWatchFishTime 15.0 |
| MMOCraftInfoLevel | none (CraftGrup 0, Status false) |
| MMOFishingArea | MaxPlayerPosses 100, Level1..4Shuffle true, SegmentLength 100.0, ShowMesh/HideMesh true |
| CareerRequiredItemsEquip | ItemLevel 1 |
| NativeObjeActor | IsReSpawn true, IsEquipItem true, AnimType 3, ObjectLevel 1, TurnItemMaxCount 1, SpawnTime 60.0, MaxPlayerPosses 10, SmartScaleAfterDrop true |

The defaults are the `fields` and `element_fields` parameters of the mappings; a client build that changes a native default needs a new memory-dump read and a mapping change. The import does not report which rows took a default; the group test (`tools/ro-import/tests/group_14i.rs`) checks the documented defaulted values (for example 1,441 active recipes, 41 countable fish, rod windows).

## 4. Extractor `level_actor`: parts added by 14i

The 14f extractor and export (`docs/data/level-export.md`) gain these mapped classes and parts. Output field names follow 14f (`LevelPath`, `ActorName`, `Location.X` ...). A value absent in the instance is taken from the Blueprint class default chain (level-export §4), then from the native default (3a).

| Part | Classes | Fields | Notes |
|---|---|---|---|
| `gathering_node` | the Blueprint subclasses of `NativeObjectBaseActor_C` (`/Game/MMO/MMOObje/MineObjects/*`, 97 classes, 94 placed) | `ActorClass`, `Location.*`/`Rotation.*` of the native root `StaticMeshComponent0`, `ObjectDropID`, `ObjectDropZone`, `CraftingType`, `CraftLevelInfo`, `ObjectLevel`, `GameObjectType`, `GameObjectSpawnType`, `AnimType`, `IsReSpawn`, `SpawnTime`, `TurnItemMaxCount`, `MaxPlayerPosses`, the six Min/Max…ForPosses limits | `ActorDropData` must be empty (asserted). Check: the node's `CraftingType` equals its object's crafting type (catches a wrong object id) |
| `gathering_node_tool` | same | one row per `PlayerEquipItems` element: `_index`, `EquipItemID` (asset path), `UseItemID` (0 -> NULL), `GainXP`, `DropTime` | the element list comes from the instance (3,111 nodes) or the class default (276) |
| `gathering_node_drop` | same | one row per `DropItem` element: `_tool_index`, `_index`, `ItemId` (0 -> NULL), `FlagItem` (ItemFlag value), `Duration`, `ExpirationTime`, `RentalTime` | |
| `gathering_point` | `ObjetRandomPoint_C` | `ObjeType`, `ObjeSpawnType`, `MaxObjeSpawn`, location | absent enum = 0 (Blueprint default) |
| `gathering_spawner` | `ObjectSpawner_C` | `ObjectType`, `SpawnCount`, `SpawnAddZ`, `ForceSpawn` (default false), `ObjectZoneID`, `SphereRadius` of the `Sphere` component, location | |
| `fishing_area` | `FishArea_C` | root transform (`Scale.*` default 1), `SegmentLength`, `UseItem`, `FishPoint` (actor name), `MaxPlayerPosses` (native default 100) | |
| `fishing_area_fish` | `FishArea_C` | one row per element of `Level1Drop` .. `Level4Drop`: `_level_number` 1..4, `_index`, `FishInfo`, `DropCount` | elements with FishInfo null and DropCount 0 are empty slots: dropped and counted |
| `fishing_area_rod` | `FishArea_C` | one row per `EquipItem` element: `_index`, `EquipItem` | when the instance has no EquipItem, the Blueprint default list (4 rods) applies; every area sets it today |
| `fishing_area_spline_point` | `FishArea_C` | one row per point of `SplineComponent.SplineCurves.Position`: `_index`, `InVal`, `OutVal.*`, `ArriveTangent.*`, `LeaveTangent.*`, `InterpMode` (EInterpCurveMode value) | `ReparamTable` dropped (engine-computed) |

Prototype counts (pinned export): 3,387 nodes of 94 classes in 14 levels with 17,221 tool entries and 98,101 drop entries; 4,593 random points in 13 levels; 8 object spawners (L_ClanDungeon); 148 fishing areas and 119 FishPoint_C (not mapped) in 9 levels.

## 5. Findings that change the gap analysis

- `MMOFishInfo` (41), `MMOFishEquip` (29), the 9 `DismantleExchangeAsset` and the 49 `CareerRequiredItemsEquip` **are** in the pak index: fish, rods, dismantling and tools are imported, not operator tables.
- Most gathering data **is** client data: every placed node carries its tool list, experience, turn time, drop list, respawn time, turn count, player limit and drop zone. The drop rates, counts, runes, secondary and sub-group drops are not in the client: they live in the server database tables (C8, C9, operator-filled).
- Node decoding failures came from the provider, not the usmap (2a). The earlier "one byte off" reading of `ObjectDropID` (value = id x 256 + 1 byte) was an artefact of the wrong parent layout and is withdrawn: with the pinned provider every class gives its object id directly.
