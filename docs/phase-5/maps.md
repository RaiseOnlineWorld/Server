# Maps: what is open, and how the other 28 levels can be opened

K219 (2), 2026-12-22: all maps are opened. Stage 1 opened Haddar and Hagard and switched on Death Valley's monsters. This file is the preparation of stage 2: every other level of `content.zone_map`, what it has, what it lacks to be served as a plain zone, and an order. Checked on the snapshot of build 2026-12-04 and content migrations up to 0111. Dungeon and event rules stay in Phase 7; here a level only becomes servable.

**Client 17.0.0 (Phase 5 Task 1c, K248, K261).** Sections 1 to 5 describe build 2026-12-04. Since content 0171 the kingdoms and castles load the renewed levels of build 2026-12-17: 1000 `L_ProteanKingdomNew` (observed), 2000 `L_LunaskarKingdomNew` (verified), 3000 `L_HaddarLighlandsNew` (verified; landing 4000 by content 0331, section 7) and 4000 `L_HagardCastleNew` (guessed, K263 (2)), all under `/Game/Maps/REMAKE/`; the older levels stay `candidate` rows without a default. Six 17.0.0 maps are World Partition levels whose cells the client streams and reports (`docs/data/tables/map_sublevel.md`). The slot and body counts of section 1 and the costs of section 5 were not counted or measured again on 17.0.0 (gap G-P5-24).

## 1. Served now

| Zone | Level | Ports UDP / TCP | Monsters that spawn | Way in |
|---|---|---|---|---|
| 7000 Dorion (2 channels) | `L_Dorion` | 7000, 7001 / 27000, 27001 | 325 slots, 325 bodies | start |
| 2000 Lunaskar Kingdom | `L_LunaskarKingdom` | 2000 / 22000 | 192, 769 | gate |
| 1000 Protean Kingdom | `L_ProteanKingdom` | 1000 / 21000 | 192, 762 | gate |
| 6000 Death Valley | `L_IsleOfConquest_Revize` | 6000 / 26000 | 107, 415 (new) | gate, level 50–85 |
| 3000 Haddar Lighlands (new) | `L_HaddarLighlands` | 3000 / 23000 | 133, 432 | gate of Lunaskar and Dorion, Karus, 59–85, 12,000 gold |
| 4000 Hagard Castle (new; number verified, rules guessed) | `L_HagardCastle` | 4000 / 24000 | 133, 432 | gate of Protean and Dorion, Elmorad, 59–85, 12,000 gold |
| 5000 Narungard (T5b package 1) | `L_Narungard` | 5000 / 25000 | 0 (its one boss slot is the seasonal Santa Claus, without a row) | gate of Dorion, both nations, 1–85, 10,000 gold |
| 3500 Arden Valley (T5b package 2) | `L_ArdenValley` | 3500 / 23500 | 7, 33 | none: a GM only |

Build 2026-12-04 levels; on 17.0.0 the levels of 1000 to 4000 are the renewed ones (note at the top). Also served since this table was written: Narun Tower 19000 (`L_NarunTower`, UDP 19000 / TCP 39000, Task 5c), and closed, GM only: Exile Island 5500 and Sevenfold 7500 (endpoints 11 and 12, K271 (2) and K326) and the dungeons and arenas of section 8.

Not spawned there, Phase 7: towers, portals, monuments, time bosses, the dead-spawner slots.

## 2. What holds for every level

- **Ground:** each of the 34 levels has a grid in `data/zones/2026-12-04`, and the server already loads all of them, served or not.
- **Actors:** each level has its WorldSettings and chat area, so the boot accepts it. Every placed NPC has a seed (`npc_init_seed.md` §7).
- **The landing is what most levels lack.** `ZoneTable::town_points` takes only points whose `LevelNumber` is the zone's own number and whose nation is the player's. 21 of the 28 levels have none: their points carry a number of another zone (6000, 22000, 5000, 9000, 8000, 21) or 0, and those of the Castle Defence War, Deathmatch and Snowball levels have nation 0 (both). Such a zone boots, but the gate, the GM transfer without a position, the town return and the revive have no target. It needs one small rule, see package 0.
- **Zone numbers:** "gate table" is the client's DT_TeleportGateInfoDB, "dungeon table" its DT_DungeonInfoDB (RE peer, `docs/phase-4/re-events.md`; both are imported). The event arenas stand in no client table: their only number is the level's own Zone Info, which is wrong for Haddar and Hagard, so those rows are weak guesses.
- **Conflict, not decided:** 17000 is Darkness Cavern in the dungeon table and Dark Valley War (`DarkValleyWAR`) in the gate table. Dark Valley War has no level of its own in the snapshot (zone −3, no `zone_map` row).
- **Rules:** the zone flags come from the level's own Zone Info, which the wire refuted for Haddar (`zone_definition.md` question 5). For every row below that is not observed, "fight of the nations" is therefore doubtful.
- **Monsters:** only field slots and boss points spawn. `dungeonSpawner_C` is listed, not spawned; event-room and wave spawners belong to Phase 7. A dungeon served as a plain zone is therefore an empty map with its NPCs.
- **Stats missing** counts monsters without an `npc_stat` row after content 0111. The fill rule of `npc_stat.md` §7 covers them, but most have no kill quest, so their level needs another source: `dungeon_difficulty` has level ranges.

## 3. The 28 levels

"Plain" = field slots and boss points; "other" = spawners that need Phase 7. "Own points" = town points a player can land at today.

### 3a. Ordinary zones

| Level | Zone and proof | Plain / other spawners | NPCs, gates | Own points | Stats missing | Official way in | Missing to serve it |
|---|---|---|---|---|---|---|---|
| `L_Narungard` | 5000, verified (gate table, level) | 1 / 0 | 10, 5 | both nations | Santa Claus 62005 | gate of Dorion, level 1–85, 10,000 gold | the endpoint only. Santa is seasonal: without a row he does not spawn, which is right until the event. 2 quests need this zone |
| `L_NarunTower` | 19000, verified (gate table, level, quests) | 61 / 0 | 9, 0 | both nations | none (0111) | gate of Dorion and Narungard, 1–85, 10,000 gold | **served since T5c** (endpoint 10, content 0280, `docs/phase-5/narun-tower.md`): the client streams its 20 floors itself, the 20 floor gates are seeded, gate 1 leads out to Dorion, a landing is cut to the floor's ground. Left over: section 6, package 5 |
| `L_ArdenValley` | 3500, verified (gate table, level) | 7 / 27 | 6, 2 | none (21) | none of the plain ones; tower 100000, crystal 65001 | the gate table has "ArdenValley" (50–65, 7,000 gold), but no gate offers it: not at all | landing rule, endpoint; reachable by GM only |
| `L_SevenFold` | 7500, verified (47 slots, quests) | 47 / 37 | 11, 2 | none (21, 6000) | 84001–84008 | world event: the winner's clan, then the nations | landing rule (its points with 21; three of the four with 6000 have no ground), 8 stats, endpoint. 2 quests need this zone |
| `L_JailIsland` | 5500, guessed (level) | 0 / 0 | 2, 0 | none (21) | none | no gate, no event: a GM's jail | landing rule, endpoint; no way out by design |

### 3b. Dungeons (rules: Phase 7 Tasks 10 to 11c)

| Level | Zone and proof | Plain / other spawners | NPCs, gates | Own points | Stats missing | Official way in | Missing to serve it |
|---|---|---|---|---|---|---|---|
| `L_AbondenersCaveDungeon` | 17500, verified (dungeon table, level) | 0 / 4 | 3, 0 | none (22000) | 94003, 94004 | dungeon window, solo, key | landing rule, endpoint; dungeon spawns |
| `L_LavaDungeon` | 16500, verified | 0 / 4 | 3, 0 | none (22000) | 94001, 94002 | dungeon window, solo, key | as above |
| `L_SwampDungeon` | 17000, verified (dungeon table; the gate table gives the same number to Dark Valley War) | 0 / 83 | 3, 0 | none (6000) | 79 | dungeon window, solo | as above |
| `L_Svaland` | 8500, verified | 0 / 39 | 6, 0 | none (6000) | 57 | dungeon window, solo | as above |
| `L_KalebDungeon` | 9000, verified | 0 / 38 | 12, 0 | none (6000) | 112, and 4311 (no template) | dungeon window, group of 8 | as above, waves |
| `L_ClanBoss` | 8000, verified | 0 / 1 | 3, 0 | none (6000) | 96001–96006 | dungeon window, clan | as above |
| `L_ClanBoss_5v5` | 2500, verified | 1 / 0 | 15, 5 | none (0, Karus only) | Balrog 21005 | dungeon window, closed officially | landing rule for both nations, endpoint, 1 stat |
| `L_SoloDungeon` | 16000, guessed (level) | 0 / 33 | 3, 0 | none (22000) | 45 | not in the dungeon table: not known | landing rule, endpoint; dungeon spawns |
| `L_ClanDungeon` | **−5**, provisional; 15500 in the client's dungeon table, 9000 in the level | 10 / 29 | 6, 0 | none (9000) | 63 | dungeon window (Dragon's Lair), group of 8 | a real number: a negative zone has no port and cannot be served |

### 3c. Event arenas (rules: Phase 7 Tasks 14 to 18, 23a)

| Level | Zone and proof | Plain / other spawners | NPCs, gates | Own points | Stats missing | Official way in | Missing to serve it |
|---|---|---|---|---|---|---|---|
| `L_CrystalFortress` | 10000, guessed (level) | 0 / 15 | 6, 0 | none (8000) | 7 objects without a template | event registration, 60–85 | landing rule, endpoint; objects |
| `L_InfernoTemple` | 12000, guessed (level) | 0 / 9 | 24, 0 | none (6000) | 98001–98004, 2 objects | event registration, 79–85 | as above |
| `L_MountRace` | 11000, guessed (level) | 0 / 0 | 0, 0 | none (6000) | none | event registration, 60–85 | landing rule, endpoint |
| `L_8v8Arena` | 13000, guessed (level) | 0 / 1 | 0, 0 | none (0) | object 4311 | event, not in the calendar | as above |
| `L_DeathMatch` | 18000, guessed: level Zone Info only, in no client table; shared with the next | 0 / 0 | 0, 0 | none (5000, nation 0) | none | event registration, 70–85 | landing rule (nation 0), endpoint, a default level: 18000 has two |
| `L_SnowBall` | 18000, as above | 0 / 0 | 0, 0 | none (5000, nation 0) | none | event | cannot be served beside `L_DeathMatch`: one zone serves one level |
| `L_BloodValley` | **−1**, provisional (level says 8000 = Clan Boss) | 0 / 45 | 6, 0 | none (8000, 0) | tower 100000, 3 objects | event registration, 70–85 | a real number |
| `L_MageTournement` | **−2**, provisional (level says 8500 = Svaland) | 0 / 8 | 0, 0 | none (6000) | 3 objects | event, not in the calendar | a real number |
| `L_CastleDefenceWar` | **−4**, provisional (copy of Narungard 5000) | 0 / 0 | 11, 5 | none (5000, nation 0) | none | event every second Saturday | a real number |

### 3d. Other versions of a zone that has a live level

| Level | Zone | Plain / other spawners | NPCs, gates | Own points | Stats missing | Note |
|---|---|---|---|---|---|---|
| `L_LunaskarKingdomNew` | 2000 | 178 / 0 | 37, 6 | both nations | none | two NPCs stand over 70 m above the ground data |
| `L_ProteanKingdomNew` | 1000 | 191 / 0 | 40, 6 | both nations; the Karus point lies partly up to 3 m in the terrain | none | its six gates have no destination: nobody gets out |
| `L_HagardCastleNew` | 4000 | 133 / 2 | 8, 1 | both nations | portals only | which Hagard level is live is not proven; largest grid (6.3 MB, 8.9 million layers) |
| `L_DeathValleyClassic` | 6000 | 159 / 53 | 12, 2 | both nations; the Karus point lies partly up to 1.6 m in the terrain | 50036, 50050, 50051, 60001, 60002, 60019, 61002, 70035, 21001 | |
| `L_65LVLMap` | 6000 | 82 / 53 | 9, 2 | both nations; as Classic | 50036, 50050, 50051, 61002, 21001 | |

One zone number is one port and serves one level, so none of these can run beside the live level. They stay candidates until the user decides. Technically each works as soon as `is_default` names it, except the gates of `L_ProteanKingdomNew`.

## 4. Proposed order

| Package | Content | Needs | Result |
|---|---|---|---|
| **0. Landing rule** | which `LevelNumber` a zone's points carry, per `zone_map` row (one new column, NULL = the zone's own number), and nation 0 = both nations. Guessed values from section 3 | approval of the column; nobody waits for the peer | every level with a real number can be entered and left by town return, revive and GM |
| **1. Narungard** | endpoint, boot, gate and landing tests as for Haddar | nothing; does not need package 0 | the first new map by a normal gate |
| **2. Arden Valley, Jail Island, Sevenfold** | endpoints, 8 stats for Sevenfold | package 0 | three maps for a GM; Sevenfold without its event |
| **3. Dungeons with a proven number** | 17500, 16500, 17000, 8500, 9000, 8000, 2500 and the guessed 16000: endpoints, stats from the level ranges of `dungeon_difficulty` | package 0 | a GM can walk through; monsters come with Phase 7 T11a |
| **4. Arenas** | 10000, 12000, 11000, 13000, 18000 (`L_DeathMatch` as its default) | package 0 | a GM can walk through |
| **5. Narun Tower** | level streaming, floor gates, a way out, landing on the floor's edge | Phase 7 T12 (can be brought forward) | the 34 Narun quests |
| **6. Provisional numbers** | −5 (15500, proven by the client's dungeon table: only the renumbering is left), −1, −2, −4 (no number in any client table) | the user's decision for −5, a capture for the others | the last four |

Every opened zone costs one instance and one port pair; the numbers measured for Haddar and Hagard are in section 5. Packages 2 to 4 give an official server nothing a player can reach, so their endpoints could stay disabled in production and enabled in development (a recommendation). **Decided (K271): the closed zones of packages 3 and 4 are served in production too.**

## 5. Cost of a zone

Measured on the development boot of this branch (job p5maps-green-mutants, build 2026-12-04), server start until the admin `/health` answers:

| Zones served | Endpoints | Working set | Private bytes | Boot to /health |
|---|---|---|---|---|
| Dorion ×2, Lunaskar, Protean, Death Valley | 5 | 171 MB | 150 MB | 24.5 s and 41.7 s |
| the same + Haddar + Hagard | 7 | 175 MB | 158 MB | 33.1 s and 41.5 s |

Two more zones add about **4 MB working set and 8 MB private memory** and schedule 432 + 432 monster bodies. The boot time is dominated by the content import (its own variance, 24 to 42 s between runs, is larger than the delta the two zones add), so opening these zones does not lengthen the boot in a measurable way. The figures come from `GetProcess` 20 s after the field slots spawned; the CPU was 16 to 31 % of one core at idle, the same with and without the two zones. Every opened zone also costs one TCP and one UDP port pair (section 1).

These numbers are of the 2026-12-04 build; the 17.0.0 maps are larger (the renewed castles' grids grow, section "what to regenerate" of the report), so re-measure after the move. Not re-measured yet: carried as gap G-P5-24.

## 6. Packages 0 to 2 (Task 5b, branch `phase-5/maps-stage2a`, 2026-12-23)

Written, not built or run. Migrations content 0300 to 0304; endpoints in `tools/ro-import/src/seed.rs` and `docs/tools/game-servers.md`.

**Package 0, the landing rule.** New column `content.zone_map.landing_level_number` (integer, NULL = the zone's own number; content 0300, `zone_map.md` decision 8; the column approved with K270 (1)). `ZoneTable::town_points` and the start point take the points whose `LevelNumber` is the landing number of a zone that loads the level, and whose nation is the player's **or 0**. Every served zone keeps NULL and lands as before. The values are set by the package of each zone; the dungeons and arenas (packages 3 and 4) are branch `phase-5/maps-stage2b`'s. The named gate arrivals (`gate_arrival_points`) keep the exact nation.

| Level | Open | Default level, zone row | Landing | Ground under the landing | Gates | Spawns and monster rows | Endpoint | Guessed | Opened for players by |
|---|---|---|---|---|---|---|---|---|---|
| `L_Narungard` 5000 | **yes** | baseline, verified; levels 1–85 by the gate table (0301) | own number 5000, one point per nation | every spot; `PlayerTown_2` (El Morad) is lifted, terrain up to 57 cm above it | in: both Dorion gates (1–85, 10,000 gold); out: 5 gates, to Dorion (4), the own kingdom (2) and Narun Tower (3) | none spawn: the seasonal Santa Claus 62005 keeps no row until his event | 8, UDP 5000 / TCP 25000 | port; levels 1–85; the level's rules (fight of the nations, player kill zone) | open now |
| `L_ArdenValley` 3500 | **yes**, GM only | baseline, verified; levels 50–65 by the gate table (0302) | 21 (0302) | every spot; the points lie 4 to 7 m above the ground | none in; out: 2 gates, to Dorion and the own kingdom | 7 field slots, 33 bodies, rows of content 0037; 26 towers and the monument (Nation Crystal 65001) stay off | 9, UDP 3500 / TCP 23500 | port; levels; landing; the level's rules | a gate somewhere: none in the client (the official way in is unknown) |
| `L_JailIsland` 5500 Exile Island | no (closed) | baseline, guessed number | 21 (0303) | every spot | none in or out | none | none; 11 (K271 (2), K326), UDP 5500 / TCP 25500 | number; landing; port | Phase 8 Q15 (the GM's jail) |
| `L_SevenFold` 7500 | no (closed) | baseline, verified | 21 (0304); its four Death Valley copies (6000) are not used | every spot | none in; out: 2 gates, to Dorion and the own kingdom | 47 field slots, 47 bodies once served; 8 new rows 84001–84008 (0304, `npc_stat.md` §9, level 88 by rule r1z); 37 towers stay off | none; 12 (K271 (2), K326), UDP 7500 / TCP 27500 | all monster values; landing; port | Phase 7 (the world event) |

**Tests** (written, never run): `ro-content::phase5_zones` module `maps` (default levels, the levels of the gate table, `narungard_and_arden_valley_are_open`, the landing numbers, `every_package_level_boots_with_ground_and_its_spawns`, ground under every landing spot, the gates in and out, Sevenfold's rows recomputed); `ro-content` unit tests of the landing rule (`zone.rs`); `ro-game::zone_setup_db` (Narungard and Arden Valley among the served zones, `the_closed_zones_build_their_world`); `ro-server::zones_boot` (ten endpoints); `ro-import::game_server_seed` (seed rows 8 and 9, the documented rows of both sections); `ro-import::group_14f` (the new column). The plan's `a_closed_zone_refuses_a_gate_and_a_teleport` (written as `a_closed_zone_refuses_a_gate`: the gate is the only player-made cross-zone move so far), `a_gm_reaches_a_closed_zone` and `a_provisional_zone_number_never_reaches_the_wire` belong to stage 2b, which owns the closed-zone switch.

## 7. Client 17.0.0 (build 2026-12-17) for these four levels

The four levels keep their paths, so no `zone_map` row changes with the build (`migrations/content/0171_zone_levels.sql` names none of them). What differs, read from both level exports:

| Level | Difference | What it needs |
|---|---|---|
| all four | every `NPC_C` has `bNetLoadOnClient` false: the NPCs are opened as spawned actors | Phase 4's `npcs_spawned` path, as in every level of 17.0.0; nothing level-specific |
| `L_Narungard` | the gate `GateActor_Child2_5` stands 87 cm lower (Z 197 → 110.1); the ground grid differs (`data/zones/2026-12-17/Narungard/L_Narungard.rozh`), the landing check gives the same result | comes with the import of the build; the grid of the build is loaded by its build id |
| `L_JailIsland` | one new actor `BP_JailEscape_2` (class `BP_JailEscape_C`, a portal by its components: capsule, decal, Niagara and particle effects) | not read by the export's class list; a way out of the jail for Phase 8 Q15, its meaning is not resolved (R-PROTO-1) |
| `L_ArdenValley`, `L_SevenFold` | nothing else | none |

The ground grids of `L_ArdenValley`, `L_JailIsland` and `L_SevenFold` are byte for byte the same in both builds.

**Haddar's landing number (content 0331, Z2, RE 4290f1cee).** Haddar is zone 3000 and Hagard 4000, two maps
(`DT_TeleportGateInfoDB`: `Haddar` `LevelNumber` 3000, `Hagard` 4000, `HaddarGates` 0). The official 17.0.0 data gives
the town points of the renewed Haddar level `L_HaddarLighlandsNew` `LevelNumber` 4000, copied from Hagard: a quirk
of the client's own data, which the import keeps as it is (imported rows are never overridden). Content 0331 sets the
landing number of zone 3000's level to 4000, so zone 3000 lands on those points, in Haddar's level, never in
Hagard's. The test `haddar_lands_in_zone_3000_although_its_imported_points_say_4000`
(`crates/ro-content/tests/phase5_zones.rs`) pins it.

## 8. Stage 2, packages 3 to 6 (branch `phase-5/maps-stage2b`, 2026-12-23)

Written, not built (K225). Packages 0 to 2 are on `phase-5/maps-stage2a`; the split and the shared names: `.superpowers/sdd/notes/p5-maps-stage2.md`.

**Closed zones.** New table `content.zone_entry_closed` (content 0310, `docs/data/tables/zone_entry_closed.md`): a zone with a row is prepared but only a GM goes in. A gate into it refuses every other player with s2c 0x38 Err-11 (guessed); a GM's order moves anyone in; the quest wheel leaves its monsters out. The row names the task that opens it, which deletes the row.

**What every package has:** the zone row and default level (content 0000; 18000 by content 0312), the level's ground (`data/zones/2026-12-04`), a landing by the `LevelNumber` the level's own town points carry (content 0319, package 0's column), every spawner loaded and, but for Balrog, off (the classes Phase 7 owns), NPC init seeds (all levels, K187), and an endpoint (ids 20 to 32, in development by the seed and in production by the template of `docs/tools/game-servers.md`, K271). The boot of each level: `ro-game::zone_setup_db` builds its world as the server does; `ro-content::phase5_zones::closed_zones` checks level, ground, landing and spawns.

| Zone | Level | Package | Number | Landing (LevelNumber of its points) | Spawns at boot | Guessed here | Opened by |
|---|---|---|---|---|---|---|---|
| 2500 Titan's Arena | `L_ClanBoss_5v5` | 3 | verified | 0, **Karus only** (G-P5-21) | Balrog 21005, one boss point | Balrog's stats (content 0311, level 90) | Phase 7 Task 11c (officially closed since 13.0.0) |
| 8000 Clan Boss | `L_ClanBoss` | 3 | verified | 6000 | none (1 dungeon spawner) | landing | Phase 7 Task 11c |
| 8500 Svaland | `L_Svaland` | 3 | verified | 6000 | none (39) | landing | Phase 7 Task 11b |
| 9000 Kaleb's Dungeon | `L_KalebDungeon` | 3 | verified | 6000 | none (38, waves) | landing | Phase 7 Task 11b |
| 16000 Solo Dungeon | `L_SoloDungeon` | 3 | **guessed** (level only) | 22000 | none (33) | number, landing | Phase 7 Task 11a |
| 16500 Arachne's Den | `L_LavaDungeon` | 3 | verified | 22000 | none (4) | landing | Phase 7 Task 11a |
| 17000 Darkness Cavern | `L_SwampDungeon` | 3 | verified (the gate table gives 17000 to Dark Valley War; no placed gate names it) | 6000 | none (83) | landing | Phase 7 Task 11a |
| 17500 Abandoners Cave | `L_AbondenersCaveDungeon` | 3 | verified | 22000 | none (4) | landing | Phase 7 Task 11a |
| 10000 Crystal Fortress | `L_CrystalFortress` | 4 | guessed (level) | 8000 | none (15) | number, landing | Phase 7 Task 15 |
| 11000 Mount Race | `L_MountRace` | 4 | guessed (level) | 6000 | none (0) | number, landing | Phase 7 Task 18 |
| 12000 Inferno Temple | `L_InfernoTemple` | 4 | guessed (level) | 6000 | none (9) | number, landing | Phase 7 Task 15 |
| 13000 8v8 Arena | `L_8v8Arena` | 4 | guessed (level) | 0 (team A Karus, team B El Morad) | none (1) | number, landing | Phase 7 Task 15 |
| 18000 Death Match | `L_DeathMatch` (default, content 0312); `L_SnowBall` stays an event level | 4 | guessed (level) | 5000, nation ALL | none (0) | number, default level, landing | Phase 7 Task 17 |
| −1 Blood Valley | `L_BloodValley` | 6 | provisional | 8000 | never served | everything | the recording (K220 (2)); Phase 7 Task 15 |
| −2 Mage Tournament | `L_MageTournement` | 6 | provisional | 6000 | never served | everything | the recording; Phase 7 Task 15 |
| −3 Dark Valley War | no level | 6 | provisional | – | never served | everything | the recording |
| −4 Castle Defence War | `L_CastleDefenceWar` | 6 | provisional | 5000, nation ALL | never served | everything | the recording; Phase 7 Task 23a |
| −5 Dragon's Lair | `L_ClanDungeon` | 6 | provisional; **15500** by the client's dungeon table | 9000 | never served | everything | Phase 7 Task 4a (the renumbering, asked separately) |

Sevenfold 7500 and Exile Island 5500 are package 2's, but their rows of `zone_entry_closed` are in content 0310 (Phase 7 Task 22 and Phase 8 Q15).

**Exile Island and Sevenfold are served (K326, 2026-12-25).** The applied migrations 0303 and 0304 say the two zones "get no endpoint in the development rows"; that comment is superseded: the seed serves them, closed, on the development endpoints 11 and 12, and K271 (2), which names "the 13 closed zones", is read as covering them too. The migrations stay as they are (R-DATA-3).

**Provisional numbers (package 6).** `ZoneId::is_provisional` (negative); `wire_zone_number` returns `None` for one, so no 0x35, channel list or transfer can carry it; `ZoneSetup::from_content` refuses one (`ZoneSetupError::Provisional`); the boot refuses an endpoint row naming a zone below 1 (the database did already). The landing values are written so that the zone works as soon as it is renumbered.

**Monster stats.** Only Balrog spawns, so only Balrog gets a row (content 0311, the rule of `npc_stat.md` §7 with K244's attack and defence). The monsters of the dungeon and event-room spawners get theirs with the difficulty rule of Phase 7 Task 11a: their level is the difficulty's, which one row cannot hold (G-P5-20). Drops need no migration: `ro-import copy-drops` gives every monster its client list with the K172 placeholder chances.

**Package 5, Narun Tower after T5c (level streaming leftovers).** The catalog rows of the three visibility messages are `impl = "implemented"` (T5c's `zone/streaming.rs`); the three streaming orders stay `impl = "none"` with the reason in their source until the `never_sent` key of `phase-8/t3-login-limits` exists. Still open (G-P5-22): the floor gates are a seed, not an import, and were not checked against the 17.0.0 level file; the tower's off-ground rows (b931a778d) were computed by a script and never confirmed by a run; no capture of the tower. Nothing of T5c is duplicated here.

