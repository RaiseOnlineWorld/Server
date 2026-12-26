# Client 17.0.0: what our server reads from the levels and packages, and how it is made again

Build id `2026-12-17`. The old build is `2026-12-04`. The steps around it are in [build-diff.md](build-diff.md), the exporter in [ro-uexport.md](ro-uexport.md).

## 1. What changed in the maps themselves

**The nation maps are other levels now.** The world map definitions of the client name the level a zone is played on:

| Zone | 2026-12-04 | 2026-12-17 |
|---|---|---|
| 1000 Protean Kingdom | `/Game/Maps/ProteanKingdom/L_ProteanKingdom` | `/Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew` |
| 2000 Lunaskar Kingdom | `/Game/Maps/LunaskarKingdom/L_LunaskarKingdom` | `/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew` |
| 4000 Hagard Castle (guessed, see below) | `/Game/Maps/HagardCastle/L_HagardCastle` | `/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew` |
| 3000 Haddar Lighlands (number observed, K190) | `/Game/Maps/HaddarLighlands/L_HaddarLighlands` | `/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew` |
| 7000 Dorion | `/Game/Maps/Dorion/L_Dorion` | the same level, new content |

For 1000 the recording of 2026-12-22 proves it: the official server loads `L_ProteanKingdomNew` in the zones 1000 and 1002, and `L_Dorion` in 7000. For Lunaskar, Hagard and Haddar the client data is the evidence; a recording has not shown them yet. 

**The two castles.** Each belongs to one nation (user, 2026-12-23): Haddar to Karus, Hagard to El Morad. The renewed levels were copied from each other, so their own numbers do not agree:

| Source | Haddar | Hagard |
|---|---|---|
| Official server (session of 2026-12-12) | 3000 | not recorded |
| Gate table `DT_TeleportGateInfoDB`, build 2026-12-17 | 3000 | 4000 |
| `zone_base_id` of the quests, build 2026-12-04 | 3000 | 4000 |
| Nation of the level's gate | Karus | El Morad |
| Town points, `LevelNumber` | **4000** (old level: 3000) | 4000 |
| ChatArea Zone Info | 3000 (old level: 4000) | **3000** |
| Gathering nodes, `ObjectDropZone` | 3000 for 351 of 353 | **3000** for 351 of 353 (old level: 4000 for all 351) |

So Hagard = 4000 stays guessed until an El Morad character is recorded at its gate: `ZoneNumber` in s2c 0x35, port 24000. No code may take the zone from a level's own numbers.

The old level packages are still in the client, so a wrong `content.zone_map` row loads without an error and puts everything in the wrong place. `L_DorionNewYear`, `L_LunaskarKingdomNew_NewYear` and `L_ProteanKingdomNew_NewYear` are decoration only, in a data layer that is always on: no actor our server reads.

**Six maps are World Partition levels:** Dorion (200 cells), Lunaskar New (301), Protean New (243), Hagard New (271), Haddar New (269), Isle of Conquest (223). Their NPCs, gathering points and fishing areas are partly in cell packages. An exporter that reads only the level's own package loses them without an error: `ro-uexport` now joins the cells to the level ([ro-uexport.md](ro-uexport.md) section 4d).

## 2. The list

All packages were read with the usmap the user exported from the running client on 2026-12-23, `RiseOnline-Win64-Shipping-Ingame_17.usmap` (sha256 `080e177a…`; not in git); section 3 says what that changed. Times are of the old build unless marked; peak memory was not measured.

| What the server reads | Command (`--build 2026-12-17`) | Input | Usmap | Memory dump | Time | Disk |
|---|---|---|---|---|---|---|
| `data/levels/level-actors.jsonl`: NPCs, gates and their targets, start points, regions, spawn slots, boss points, gathering nodes and points, fishing areas, quest areas, anvils, floors, `WorldSettings` | `ro-uexport levels` | level packages and cells | real one | native defaults of classes: from a dump, the old file is used | all of `ro-uexport all`: 16 min | 351 MB |
| `data/levels/DefaultGame.ini` | `ro-uexport levels` | paks | no | no | seconds | small |
| `data/zones/2026-12-17/*.rozh`: ground heights | `ro-uexport heightmap` | landscape and navmesh of each level | real one | no | 31 min while builds ran (6 alone, old build) | 30 MB, committed |
| `data/navmesh/2026-12-17/*.ronm`: navigation meshes | `ro-uexport navmesh` | `RecastNavMesh` tiles of each level | real one | no | 14 min | 60 MB, committed |
| `data/worldmap/*`: maps and points of interest | `ro-uexport worldmap` | 49 definitions | real one | no | 1 min | 1 MB |
| `data/database/monster-info.jsonl` | `ro-uexport database` | the monster table | real one | no | 1 min | 22 MB raw |
| `data/database/pak_mmo_datatables.jsonl` (33 tables of ours) | `ro-uexport datatables` | 149 tables | real one | no | 2 min | 50 MB |
| `data/quests/pak_quest_assets.jsonl` | `ro-uexport quests` | 1,033 packages | real one | no | 1 min | 14 MB |
| `data/assets/pak_data_assets.jsonl`: exchange, crafting, gathering, fishing, dismantling | `ro-uexport assets` | 1,954 packages | real one | no | 1 min | 4 MB |
| `dump_ram_*.jsonl`: items, skills, drops, shops, set bonuses, experience, premium, quest registration | `ro-ramtables extract` | two memory dumps | no | **yes** | minutes; finding the addresses is hours of hand work | 20 GB for the dumps |
| `schema/client_schema.sql` | `ro-ramtables schema` | the same dumps | no | **yes** | minutes | small |

Reading the six large maps whole took 3 minutes each on a free machine and up to 10 while three builds ran.

The navigation meshes are the client's own: the level packages carry the finished mesh the game studio baked. "Calculating again" is therefore reading them again from the new levels; nothing is baked on our side.

### Per map

Actors of the level that was played before against the level played now. "Moved" is more than 1 cm. Points and nodes got new names on the renewed maps, so only their number is compared.

| Map | Packages | Spawn slots | Monsters | NPCs | Gates | Gathering nodes / points | Fishing areas | Other |
|---|---|---|---|---|---|---|---|---|
| Dorion | 201 | 323 → 353, none moved | new: 62002 Snowman 15, 62006 Chestmunch 15 | 47 → 48: new 62019 `AgathaQuest_0`, none moved | 4, unchanged | 381 → 401 (20 `Lv_1_XmasTree`) / 384 → 414 | 9, unchanged | |
| Lunaskar | 302 | 190 → 176, 142 moved (median 14 m) | gone: 55006 Chicken (14 slots, 42) | 38 → 37: 81024 Nugbu gone, most moved (median 23 m) | 6, all but one moved, 3 new ids | 409 / 471 → 585 | 19 → 38 | all 7 towns moved; the 9 `Region_C` gone |
| Protean | 244 | 190 → 189, 102 moved (median 13 m) | 40036 Treant 12 → 6 | 40, same ids, most moved (median 20 m) | 6, all moved, 6 new ids | 409 / 444 → 607 | 39 → 21 | all 7 towns moved; the 9 `Region_C` gone |
| Hagard | 272 | 133 → 131, 53 moved (median 14 m) | new: 70037 Hexcaller 10; 70003 Cunning Harpie 30 → 20, 70007 Overseer 12 → 6 | 8, same ids, 7 moved | 1, moved, new id, now also to Dorion and Death Valley | 351 → 353 / 561 → 573 | 6 → 2 | both towns and 12 of 39 boss points moved |
| Haddar | 270 | 133 → 131, 72 moved (median 14 m) | the same as Hagard | 8, same ids, 7 moved | 1, moved, new id, now also to Dorion and Death Valley | 351 → 353 / 560 → 561 | 6 → 2 | both towns, the safe town and 15 of 39 boss points moved |
| Isle of Conquest | 224 | 92, unchanged | unchanged | 8, unchanged | 2, unchanged | unchanged | 3, unchanged | nothing moved |

On the Lunaskar and Protean gates the way to Dark Valley (`DarkValley`, `DarkValley2`) is gone. A client sends the gate's id, so a server with the old ids refuses the changed gates.

Landscape and navmesh of all six maps are in the level's own package, none in a cell. The other 59 levels have no cells and are read as before; none of them changed (section 3).

## 3. The usmap, and how the result was checked

A usmap that does not fit gives wrong values, not an error. The first export of 2026-12-22 had only the one of 2026-12-04. It read two native classes wrong, `MMO_Native_Player` (every `NPC_C` lost its place) and `MMOFishingArea`; a usmap corrected from the data alone ([ro-uexport.md](ro-uexport.md) section 5a) took its place. The real one then showed:

| Class | Correction | Real |
|---|---|---|
| `MMOFishingArea` | 1 slot at 0, a number; 6 slots after `Level4Shuffle` | the same: `AreaTypeIdentity`; `Level5Drop`, `Level5_Fish`, `Level5Shuffle`, `Level6Drop`, `Level6_Fish`, `Level6Shuffle` |
| `MMO_Native_Player` | 5 slots somewhere in 55 to 368 | at 361: `ClanBankaArrayClient`, `ClanBankaGoldClient`, `bClanBankaCanWithdrawClient`, `bClanBankaPremiumClient`, `ClanBankaSessionEndTimeClient` |

**Every file was exported again with the real usmap and compared.** Tables, monster table, data assets, world map and `DefaultGame.ini` are byte for byte the same. `level-actors.jsonl` differs only in `FishArea_C`: the added properties have names now; the lists of the levels 5 and 6 are empty in all 197 areas. `pak_quest_assets.jsonl` differs only in three widgets of the quest window (`GuideTargetHost`), which no table of ours reads.

- **Recording of 2026-12-22:** 555 monsters seen on the official server in Dorion and Protean: every one has a slot of its id and stands on the new ground grid (median 88 to 92 cm above it, half a capsule). In the old data 69 have no slot (62002, 62006), and on the old Protean map they stand 173 cm above the ground. NPCs open at most 5 cm from their place in the file, gathering nodes at most 9.8 m from a gathering point.
- **Unchanged maps:** 57 of the 65 levels are as before (three changed, five are new); all their actors are at the same place, except one gate each in Narungard and Castle Defence War, which moved in height.

**Fishing has tables of its own now.** The new client has the structs `FISH_AREA` (`TypeIdentity`, six drop pools, rods), `FISH_DROP_POOL`, `FISH_INFO`, `FISH_EQUIP` and `FISH_EQUIP_POOL`. `AreaTypeIdentity` is 1 in the nine areas of Dorion and 0 in all others. By the names it points to `FISH_AREA.TypeIdentity`, so in Dorion the catch may come from the tables and no longer from the level (guessed). The tables need the memory dump.

## 4. The session with the new client on our own server

One session gives everything that is still missing for the snapshot. No program touches a running client before the user says so, and **never a client that plays on the official server**. Nobody has tried any of this with the program of 17 December; times marked "guess" were never measured.

### What our server must be able to do

| For | Needed | State on 2026-12-23 |
|---|---|---|
| Dump 1, character select | the client starts, the login web accepts its version, the TCP login record with its longer tail is read, the character list | the login record is in the catalog layer of `phase-4/build-17-login`; the login web and the start itself are untested |
| Dump 2, standing in Dorion for some minutes | the catalog layer of 2026-12-17 (call numbers, three longer TCP records), town NPCs opened as spawned actors, the ground of Dorion | on the same branch, not run with a client |
| Not needed | monsters, combat, shops, quests, correct item data: standing still is enough. With the content of 2026-12-04 the NPCs of Dorion stand right too (none moved) | |

### Before

1. Free disk: 30 GB (two memory dumps of about 7 and 12 GB). 137 GB were free on 2026-12-23.
2. The client is started against our server only: the redirect of its host names is on, and the official game is closed.
3. Close everything else that is large; a dump of 12 GB is written while the machine still needs memory.

### Order

The usmap and the type list are there (exported by the user on 2026-12-23). What is left is what only the memory of the process holds: **items, set bonuses, skills (`MAGIC*`), shops, experience levels, `QUEST_MANAGER`, drop pools, premium, the new `FISH_*` tables and the client's table definitions.** That is one memory dump at each of two places; the second proves the first, table by table.

| # | Where | What | How | Client must stay there | Result |
|---|---|---|---|---|---|
| 1 | character select | memory dump | Task Manager, Details, the process, "Create memory dump file" | minutes (guess); the client stands still while it is written | about 7 GB |
| 2 | in a zone, standing; bag, skills and one shop opened once | memory dump | the same | minutes (guess) | about 12 GB |

Together about 15 minutes (guess). The connection may break while a dump is written; that does no harm, the dump is complete anyway. If the client only gets to character select, dump 1 alone is worth it: on 2026-12-04 both dumps held the same 90 tables with the same rows.

The dumps hold the login data and the key of that session: they stay on this machine, never go into git or to anybody, and an account made for this test is used.

**State on 2026-12-23:** dump 2 exists (taken in Dorion, 8.7 GB, kept outside the repository). Every table was read from it, see [live-ram-tables.md](../data/live-ram-tables.md#build-2026-12-17-1700). Dump 1 is still missing: it would prove the tables a second time; on 2026-12-04 both dumps held the same rows, so the snapshot does not wait for it.

### After it, without the client

| # | Command | Time |
|---|---|---|
| 1 | Copy `tools/ro-ramtables/builds/2026-12-04.toml` to `2026-12-17.toml`: module identity from `extract`, engine globals from the first line of the type list of 2026-12-23, addresses from `ro-ramtables locate --dump <dump 2> --build tools/ro-ramtables/builds/2026-12-17.toml` ([procedure](../data/ram-tables.md#procedure-for-a-new-client-build)) | hours, by hand |
| 2 | `ro-ramtables extract` and `schema` for both dumps, then `compare`: both must be equal | minutes |
| 3 | `enum-names.json` and `native-defaults.json` again from dump 2. Done: the 25 enums with numbered members are unchanged; of the 28 native default objects only `MMOFishingArea` changed (`tools/ro-uexport/native-defaults-2026-12-17.json`: AreaTypeIdentity -1, Level5Shuffle and Level6Shuffle 1) | an hour |
| 4 | `ro-uexport all`, only if step 3 changed a file | 16 to 25 minutes |
| 5 | `ro-import snapshot --build 2026-12-17 --from ramtables=<dir of dump 2> --from uexport=C:/rizeonline/tmp/uexport/2026-12-17` | minutes |

## 5. What our server must change to use the new maps

**Placed NPCs and gathering nodes are no longer level actors for the client.** In 2026-12-17 every `NPC_C` (403) and every gathering node (4,519) has `bNetLoadOnClient` = false; in 2026-12-04 NPCs had true and nodes the engine's default, true. The recording of 2026-12-22 shows the effect: 63 opens of `NPC_C` and 436 of nodes, all **dynamic** (class and spawn position in the open), none by the actor's name in the level. NPCs open at most 5 cm from the place in the level file, nodes at most 9.8 m from an `ObjetRandomPoint_C`. A server that opens them as level actors sends names the new client does not know. Placed towers (`AICharacter_ChildKule_C`) keep true.

By name the official server opens three actors of a World Partition level: `ChatAreaMaradon`, `WorldSettings` and, new, `WorldDataLayers`. The last one is not in our class list yet.

1. `content.zone_map`: `migrations/content/0171_zone_levels.sql` moves the default of 1000 and 2000 to the new levels, and that of 3000 (Haddar) and 4000 (Hagard) too. Content 0110 of Phase 5 opens both zones with the older levels and holds their rules; it runs **before** 0171 (the numbers give the order). It moved to `migrations/content` with the switch of the build (Phase 5 Task 1c, branch `phase-5/switch-17`; [switch-build.md](switch-build.md)).
2. Import: `Region_C` is gone from Lunaskar and Protean, and actor names changed (`Atah` → `Atah_0`): whatever finds an NPC or slot by name must be checked, NPC ids stay.
3. `AreaTypeIdentity` of the fishing areas has no column; the new `FISH_*` tables need a design and the approval of the user once a dump shows them.
4. Tests with the old level paths: `ro-content` (`gate.rs`, `phase2_zones.rs`, `phase3_npc_magic_real.rs`, `phase5_zones.rs`), `ro-game` (`tests/common/mod.rs`, `zone_setup_db.rs`), `ro-server` (`zones_boot.rs`): changed with the move of 0171 (Phase 5 Task 1c).
5. Gathering nodes open as spawned actors under 17.0.0 (fact `udp.gathering_node.placed_is_spawned`, archetype `Default__<X>_C` of the node's class in `/Game/MMO/MMOObje/MineObjects`), built in Phase 5 Task 1c (`docs/phase-5/re-gathering.md` section 1a).

## Dungeon levels (2026-12-25)

The dungeon window reads `DT_DungeonInfoDB`; the port is the zone number and the difficulty does not change it. The levels each port loads, read live from the 17.0.0 client, are in `docs/phase-9/re-p9-dungeon-window-zone-level.md`: 17000 `L_SwampDungeon`, 8500 `L_Svaland`, 16500 `L_LavaDungeon`, 17500 `L_AbondenersCaveDungeon`, 9000 `L_KalebDungeon`, 8000 `L_ClanBoss`, 2500 `L_ClanBoss_5v5`. 15000 Land of Despair and 15500 Dragon's Lair have no cooked level in the client paks (P9-340).
