# Zones, the world map and data residues (Phase 8 Task 29)

Gap rows G-P8-19, G-P8-20, G-P4-54, G-P4-78 and G-P4-81. Decisions: K219 (2) (all zones are open), K271 (1) (the closed zones, each naming the task that opens it), K270 (1) (the landing number of a zone), K245 (2) and K312 (the jail), K220 (2) (the zone numbers of the recording), K62 D5 (provisional negative numbers), K248 (the server serves client 17.0.0 only).

**Sources, no database read:** the 30 seed rows of `content.zone_definition` and the rows of `content.zone_map` (content migrations 0000, 0016, 0051, 0110, 0171 of the build switch, and Phase 5's 0300 to 0304, 0310 to 0319 and 0331: the landing numbers, the closed zones, the default level of 18000); the level export of the snapshots `data/builds/2026-12-17` and `2026-12-04` (`data/levels/level-actors.jsonl`: `PlayerTown_C` start points, `GateActor_*` gates, spawner actors); `DT_TeleportGateInfoDB` of the same snapshot; the navmeshes `data/navmesh/2026-12-17` (Task 9's export, `docs/tools/ro-uexport.md` section 11) and the height grids `data/zones/2026-12-17` and `2026-12-04`; the world map export `data/worldmap/worldmap-maps.json`.

**What is checked by test:** `ro-content::phase8_zones` (heavy): `every_zone_is_open_or_closed_by_a_named_decision`, `every_open_zone_has_a_start_point_on_its_navmesh`, `every_gate_leads_to_an_open_zone_or_is_refused`, on the import of build 2026-12-17 with every content migration run. Open and closed come from the data (`content.zone_entry_closed`, `ZoneTable::closed_zones`; each row's `opened_by` maps to the decisions above, and K271 (1)'s row of the decision log names its 20 rows), the start points from Phase 5's landing rule (`ZoneLevel::landing_number`, `ZoneTable::town_points`).

**Phase 5 is merged** (phase-5-ahead into phase-8-ahead): the closed-zone table (K271 (1), content 0310), the landing numbers (K270 (1), content 0302 to 0304, 0319, 0331) and the default level of 18000 (content 0312) stand in the table below; the exact lists of the tests follow them (section 2).

## 1. The zones

"Level" is the default level the zone loads with client build 2026-12-17 (after content 0171). "Start points" are the landing of the zone: the `PlayerTown_C` points of that level whose `LevelNumber` is the zone's landing number (its own number, or `content.zone_map.landing_level_number` where given, shown in brackets; a point of nation ALL lands both nations; `ZoneTable::town_points`), K = Karus, E = El Morad. "Navmesh" is the polygon count of the level's mesh, "ground" the cells with ground of its height grid (build 2026-12-17), "spawns" the spawner actors of the level by class. "Status" is the row status of the zone number (`zone_definition.row_status`).

| Zone | Name | Levels (min–max) | Level (default) | Status | Start points | Navmesh | Ground | Spawns | State | Opened by |
|---|---|---|---|---|---|---|---|---|---|---|
| 7000 | Dorion | 1–85 | `Dorion/L_Dorion` | observed | K `LunaskarCastleTown1_0`, E `ProteanCastleTown1_1` | 210,445 | 1,025,235 | 353 field slots, 2 boss | open | Phase 2 |
| 2000 | Lunaskar Kingdom | 1–85 | `REMAKE/LunaskarKingdom/L_LunaskarKingdomNew` | observed (level: verified) | K `LunaskarTown`, E `LunarValleyHumanTown` | 422,458 | 1,719,200 | 176 field slots, 2 boss | open | Phase 2 |
| 1000 | Protean Kingdom | 1–83 | `REMAKE/ProteanKingdom/L_ProteanKingdomNew` | verified (level: observed) | K `LunarValleyKarusTown`, E `HumanTown` | 309,740 | 1,044,440 | 189 field slots, 2 boss | open | Phase 2 |
| 6000 | Death Valley | 1–85 | `DeathValley/L_IsleOfConquest_Revize` | observed | K `CzKarusTown`, `CzKarusTown2`; E `CzHumanGate`, `CzHumanGate2` | 120,722 | 1,032,294 | 92 field slots, 18 boss, 4 time boss, 3 portal, 2 dead slots, 1 monument | open | Phase 2 |
| 3000 | Haddar Lighlands | 59–85 | `REMAKE/HaddarHagard/L_HaddarLighlandsNew` | guessed (level: verified) | (4000, content 0331) K `PlayerTown2`, E `PlayerTown_2` | 551,050 | 8,177,403 | 131 field slots, 2 portal | open | Phase 5 Task 5 |
| 4000 | Hagard Castle | 59–85 | `REMAKE/HaddarHagard/L_HagardCastleNew` | guessed (level: guessed) | K `PlayerTown2`, E `PlayerTown_2` | 554,734 | 8,177,403 | 131 field slots, 2 portal | open | Phase 5 Task 5 |
| 5000 | Narungard | 1–85 | `Narungard/L_Narungard` | verified | K `PlayerTown2`, E `PlayerTown_2` | 19,143 | 354,838 | 1 boss (seasonal) | open | Phase 5 Task 5b, package 1 |
| 3500 | Arden Valley | 50–65 | `ArdenValley/L_ArdenValley` | verified | (21, K270 (1)) K `PlayerTown6_1`, E `PlayerTown5` | 86,474 | 483,917 | 7 field slots, 1 monument | open (no gate leads in) | Phase 5 Task 5b, package 2 |
| 19000 | Narun Tower | 1–83 (gate 1–85) | `NarunTower/L_NarunTower` | verified | K `KarusTown`, E `HumanTown` | 19,723 | 90,291 | 61 field slots | open | Phase 5 Task 5c |
| 7500 | Sevenfold | 1–85 | `SevenFold/L_SevenFold` | verified | (21, K270 (1)) K `PlayerTown6_1`, E `PlayerTown5_0` | 23,689 | 163,849 | 47 field slots | closed, K271 (1) | Phase 7 Task 22 |
| 5500 | Exile Island | 1–86 | `JailIsland/L_JailIsland` | guessed | (21, K270 (1)) K `PlayerTown6`, E `PlayerTown5` | **no navmesh** | 1,032,287 | none | closed, K271 (1), K245 (2), K312: the jail, a GM sends players | Phase 8 Q15 (jail, K245 (2)) |
| 2500 | Titan's Arena | 1–83 | `ClanBoss5v5/L_ClanBoss_5v5` | verified | (0) K `PlayerTown_C_1`, `_3`, `_5`, `_7`, `_9`; **E none** (a team arena, Phase 7) | 23,915 | 225,390 | 1 boss | closed, K271 (1) | Phase 7 Task 11c |
| 8000 | Clan Boss | 1–85 | `ClanBoss/L_ClanBoss` | verified | (6000) K `Spawn_Lunaskar`, E `Spawn_Protean` | 2,848 | 30,980 | 1 dungeon | closed, K271 (1) | Phase 7 Task 11c |
| 8500 | Svaland | 1–85 | `Svaland/L_Svaland` | verified | (6000) K `Spawn_Lunaskar`, E `Spawn_Protean` | 1,042 | 4,214 | 39 dungeon | closed, K271 (1) | Phase 7 Task 11b |
| 9000 | Kaleb's Dungeon | 1–85 | `KalebDungeon/L_KalebDungeon` | verified | (6000) K `Spawn_Lunaskar`, E `Spawn_Protean` | 35,927 | 310,735 | 36 dungeon, 1 event room, 1 wave | closed, K271 (1) | Phase 7 Task 11b |
| 16000 | MonsterStone3 (Solo Dungeon) | 1–83 | `L_SoloDungeon` | guessed | (22000) K `KarusTown`, E `HumanTown` | 31,233 | 88,859 | 33 dungeon | closed, K271 (1) | Phase 7 Task 11a |
| 16500 | Arachne's Den | 1–83 | `LavaDungeon/L_LavaDungeon` | verified | (22000) K `KarusTown_0`, E `HumanTown_1` | 1,782 | 2,663 | 4 dungeon | closed, K271 (1) | Phase 7 Task 11a |
| 17000 | Darkness Cavern | 1–83 | `SwampDungeon/L_SwampDungeon` | verified | (6000) K `Spawn_Lunaskar`, E `Spawn_Protean` | 8,874 | 60,801 | 83 dungeon | closed, K271 (1) | Phase 7 Task 11a |
| 17500 | Abandoners Cave | 1–83 | `AbondenersCave/MAP/L_AbondenersCaveDungeon` | verified | (22000) K `KarusTown_0`, E `HumanTown_1` | 891 | 4,261 | 4 dungeon | closed, K271 (1) | Phase 7 Task 11a |
| 10000 | Crystal Fortress | 1–70 | `CrystalFortress/L_CrystalFortress` | guessed | (8000) K `PlayerTown_2`, E `PlayerTown2_5` | 30,498 | 29,928 | 15 event room | closed, K271 (1) | Phase 7 Task 15 |
| 11000 | Mount Race | 1–70 | `MountRace/L_MountRace` | guessed | (6000) K `CzKarusTown`, E `CzHumanGate` | 16,014 | 100,564 | none | closed, K271 (1) | Phase 7 Task 18 |
| 12000 | Chateau Of Malignant (Inferno Temple) | 1–85 | `Inferno/L_InfernoTemple` | guessed | (6000) K `Spawn_Lunaskar`, E `Spawn_Protean` | 3,297 | 22,492 | 7 dungeon, 2 event room | closed, K271 (1) | Phase 7 Task 15 |
| 13000 | PartyArena (8v8) | 1–70 | `8v8/L_8v8Arena` | guessed | (0) K `PlayerTown_TeamA`, `PlayerTown_TeamA_Secondary`; E `PlayerTown_TeamB`, `PlayerTown_TeamB_Secondary` | 1,834 | 11,971 | 1 event room | closed, K271 (1) | Phase 7 Task 15 |
| 18000 | DeathMatch | 1–85 | `Deathmatch/MAP/L_DeathMatch` (content 0312; `L_SnowBall` stays an event level) | guessed | (5000) 17 points of nation ALL (`PlayerTown2` to `PlayerTown18`) for both | 10,088 | 137,246 | none | closed, K271 (1) | Phase 7 Task 17 |
| 15000 | Land of Despair | 1–83 | **no level in the client** | guessed | – | – | – | – | **neither**: no decision names it (asked, section 3) | – |
| −1 | Blood Valley | 1–83 | `BloodValley/L_BloodValley` | guessed, provisional | (8000) K `CzKarusTown`, E `CzHumanGate` | 145,405 | 1,032,243 | 3 event room | closed, K271 (1), K220 (2) | the recording; Phase 7 Task 15 |
| −2 | Mage Tournament | 1–85 | `Deathmatch/MAP/L_MageTournement` | guessed, provisional | (6000) K `Spawn_Lunaskar`, E `Spawn_Protean` | 10,988 | 137,246 | 8 event room | closed, K271 (1), K220 (2) | the recording; Phase 7 Task 15 |
| −3 | Dark Valley War | 50–85 | no level in the client | guessed, provisional | – | – | – | – | closed, K271 (1), K220 (2) | the recording |
| −4 | Castle Defence War | 1–83 | `CastleDefenceWar/L_CastleDefenceWar` | guessed, provisional | (5000) 11 points of nation ALL for both | 10,993 | 354,838 | none | closed, K271 (1), K220 (2) | the recording; Phase 7 Task 23a |
| −5 | Dragon's Lair | 1–83 | `ClanDungeon/L_ClanDungeon` | guessed, provisional | (9000) K `KarusTwon`, E `HumanTwon` | 65,429 | 73,410 | 29 dungeon, 10 boss, 8 object | closed, K271 (1), K62 D5 | Phase 7 Task 4a (renumbered to 15500) |

Count: 30 zones; 9 open, 20 closed by a named decision (the 20 rows of `content.zone_entry_closed`, K271 (1)), 1 without a level. Every default level but `L_JailIsland` has a navmesh; every default level has a height grid in build 2026-12-17 (the renewed Haddar level has none in 2026-12-04, which the server no longer serves, K248).

The other levels of the zones stay candidates without a default: `L_LunaskarKingdom` (2000), `L_ProteanKingdom` (1000), `L_HaddarLighlands` and `L_HagardCastle` (3000), `L_DeathValleyClassic` and `L_65LVLMap` (6000), `L_SnowBall` (18000, an event level). One zone number is one port and serves one level.

## 2. What the tests found

| Finding | Where | What it means | Next |
|---|---|---|---|
| **Zones without a navmesh:** 5500 Exile Island (`L_JailIsland`, manifest reason "no navmesh") | `WITHOUT_NAVMESH` | the jail has a height grid but no mesh; a monster or a path query there has nothing to walk on. It is closed (K245 (2)), so the start point test does not meet it | a navmesh of the jail level if the jail ever needs paths (no NPC moves there) |
| **Open zones that land on another zone's number:** 3000 on 4000 (the renewed Haddar level's two points, copied from the Hagard level; content 0331) and 3500 on 21 (K270 (1), content 0302) | `OTHER_LANDING` | Phase 5's landing rule gives both a landing for each nation; before it neither had one. Both numbers are guessed (no recording of a landing there) | a recording of the official Haddar landing confirms or replaces 4000 |
| **A start point off its navmesh:** `CzKarusTown` of Death Valley, the first Karus point by name and so the one `ZoneTable::start_point` names, stands over a hole of the mesh (the nearest vertex 92 cm away and 463 cm lower). `CzKarusTown2` is on it | `OFF_THE_MESH` | the landing draws among both points within their 1,405 cm radius on the ground grid (K122 G2, K306), so a character lands; only the one fixed point is off the mesh | none now; noted for the navmesh pathing of Phase 9 |
| **No gate destination is refused** (since Phase 5): the two Haddar entries (Dorion's `GateActor_Child5_1`, Lunaskar's `GateActor_Child5_8`) that had no landing now land on Haddar's points of 4000, and no gate of a loaded level leads into a closed zone (none offers `DarkValleyWAR`, 17000) | `REFUSED` (empty) | a closed zone would refuse everybody but a full GM, a destination without a landing everybody (s2c 0x38 Err-11, `ro-game::teleport::gate`) | – |
| All 187 (destination, nation) pairs (59 gates in the default levels of 12 zones: 39 `GateActor_*` gates with 109, Narun Tower's 20 floor gates with 78) lead to an open zone with an arrival point: 68 to another zone's landing, 43 to a point of the gate's level, 76 to a floor | `GATED_ZONES` | the gates of the closed zones −4, 2500 and 7500 lead out to open zones | – |
| **Land of Despair 15000** has no level, and no decision names it; the world map of `L_SoloDungeon` (zone 16000 here) is called "Land Of Despair" | `WITHOUT_A_LEVEL` | 16000 may be the wrong number for that level, or 15000 a name without a map | question to the user; the recording of K220 (2) |

## 3. G-P8-19: what stays open

The live level of every zone with a default level is set (content 0016, 0051, 0171). G-P8-19 stays open **only for the zone numbers that need an observation** (s2c 0x35 `ZoneNumber` and the port in each zone, K220 (2)):

- 4000 Hagard (the renewed level's own numbers say 3000; content 0171 marks it guessed);
- 16000 Solo Dungeon / 15000 Land of Despair (section 2);
- 10000, 11000, 12000, 13000, 18000: the event arenas, numbered by their level's own Zone Info only;
- 5500 Exile Island: by its level only;
- −1 to −5: the provisional numbers (−5 is 15500 by the client's dungeon table: a renumbering, not an observation);
- the 0x35 values (flags, chat ids, loyalty) of every zone besides 7000, 2000, 6000 and 3000.

## 4. The world map (G-P8-20, closed)

Settled by the RE peer (RE8-17, `docs/phase-9/re-p9-static-dec24-batch2.md` P9-076, `docs/phase-9/re-p9-answered-map.md`), from the SDK struct `WorldMapTileLevel` (`int32 Level`, `int32 TilesX`, `int32 TilesY`, `TArray<Texture2D> Tiles`):

| Field | Meaning |
|---|---|
| `TilesX` | how many picture tiles the map image has across, at one zoom `Level` |
| `TilesY` | how many picture tiles it has down; `Tiles` holds `TilesX` × `TilesY` textures, one `WorldMapTileLevel` per zoom level |
| `NorthRotation` | an `int32` in degrees: the turn applied to the map picture so that map north matches world north |

The client reads all three from its own files (`DA_WorldMap_*` data assets); the server sends none of them and has no code for them. In build 2026-12-17 every one of the 49 world maps has `NorthRotation` 270; the tile grids range from 2 × 2 (the Narun Tower floors) to 30 × 30 (`L_LunaskarKingdomNew`).

## 5. Data residues

- **G-P4-81 (closed: no data uses it).** No row of builds 2026-12-04 and 2026-12-17 has `idle_group_type` `AisID` or `OtherFamily` (1094 `NOGroup` and 10 / 11 `Family`; `idle_group_family` 0 in all rows). The server keeps its rule (an `AisID` monster is alone, `OtherFamily` takes every other family, `ro-game::ai::group`), and the boot now warns when a later build brings such a row: `AiProfileTable::unproven_group_scopes` feeds `Content::gaps`, which `ro-server`'s boot logs as "content rows without use" (tests `ro-content` `ai::tests::the_group_scopes_no_build_uses_are_named`, `a_group_scope_no_build_uses_is_a_content_gap_the_boot_warns_of`). The nation step of `isHostileTo` stays unapplied: `npc_template.nation_label` is free text ("None", "Other", "Protean Quest", ...), no typed monster nation exists to warn about, and the captures show nation 3 (NONE) for every monster (`tcp.actor.monster_nation`).
- **G-P4-78 (closed).** The server keeps the client's data. Our shop's text (`data/cash-shop/products.json`, the descriptions the shop page shows) now says what the client gives: the 32 costumes for 1600 Rise Cash "XP Bonus 3%" (the official shop says 2 %), the 19 Defense wings without "Increases battle points gained by 2." (no set row in the client), Regalia of Spirit (products 299 and 496) "Max Weight Bonus : 200" (the official shop says 150). The item links keep their status `observed` and name the difference.
- **G-P4-54 (closed).** The premium cafe (`PREMIUM_INFOEX`) stays inactive (Phase 8 plan Q12 (a), K301 (4)); `IPAddress` and `Type` against `PremiumType` stay unresolved and are not coded (R-PROTO-1).

## 6. Guessed values

Registered in [`guessed-values.md`](guessed-values.md), section "Zones (Task 29)": the zone numbers whose status is guessed (3000, 4000 by their level; 5500, 10000, 11000, 12000, 13000, 16000, 18000, 15000, −1 to −5), the default level of 4000, the start point rule (the first town point by name), and the 0x35 rule values of every zone not observed.
