# Narun Tower and level streaming (Phase 5 Task 5c)

What the client's own files and the engine's source say about zone 19000, and what the server does with it. Build 2026-12-04. Read from `L_NarunTower.umap` (SHA-256 `a19ba79dc978…`, equal to `sourceSha256` in `data/zones/2026-12-04/manifest.json`), the Blueprint `AbysActor`, `ModularPlayerCharacter`, `NPC_Default_Open`, the level export and the engine source 5.8.2. Nothing here was captured.

## 1. The tower

One level, one instance, 20 floors that lie 3.3 km and more apart on one plane. Monsters, NPCs, start points, gates and the navmesh of all floors are in the persistent level; the 20 sublevels hold only what is seen and stood on.

| Floor | Level from | Monster | Streamed package |
|---|---|---|---|
| 1 | 1 | Cave Worm 30001; NPC Nia | `Kat1_P` |
| 2 | 30 | Wild Shroom 30018 | `Kat2_P` |
| 3 | 35 | Cobra 30003 | `Kat14_P` |
| 4 | 35 | Red Tail 30005 | `Kat7_P` |
| 5 | 40 | Archfiend Skull 30019 | `Kat6_P` |
| 6 | 40 | Giant Spider 30011 | `Kat3_P` |
| 7 | 40 | none: ARi, bank, two merchants | `Kat8_P` |
| 8 | 45 | Void Golem 30016 | `Kat18_P` |
| 9 | 45 | Bladesman 30004 | `Kat10_P` |
| 10 | 45 | Elder Skeleton 30006 | `Kat9_P` |
| 11 | 50 | Frost Fist 30009 | `Kat4_P` |
| 12 | 50 | Fire Fist 30014 | `Kat5_P` |
| 13 | 55 | Chupabat 30017 | `Kat12_P` |
| 14 | 55 | none: Kai, bank, two merchants | `Kat19_P` |
| 15 | 55 | Cerberus 30008 | `Kat11_P` |
| 16 | 60 | Draha 30012 | `Kat13_P` |
| 17 | 60 | Gravebane 30015 | `Kat17_P` |
| 18 | 60 | Lava Golem 30021 | `Kat16_P` |
| 19 | 65 | Spiderwoman 30013 | `Kat15_P` |
| 20 | 65 | Devourer 30022 | `Kat20_P` |

**The number of a package is not the number of its floor.** Floor = the level's region name ("Floor 11") at the place where the package's transform puts it.

**Way in:** the gates of Dorion and of Narungard (`NarunDungeons`: level 1 to 85, 10,000 gold), not those of the kingdoms. A player lands on floor 1, at the town point of its nation.

## 2. Streaming

| Fact | Evidence |
|---|---|
| All 20 sublevels are `LevelStreamingAlwaysLoaded`; the level has no streaming volume, and its script loads or hides no level | the class hashes of the level's export map; the functions its import map names |
| The client has every floor loaded and visible before it sends NMT_Join | `UEngine::LoadMap` flushes the always loaded levels ("Make sure always loaded sub-levels are fully loaded"); `UPendingNetGame::LoadMapCompleted` sends the join after it |
| The official server orders no floor | the level's WorldSettings have `bUseClientSideLevelStreamingVolumes`; `AGameModeBase::ReplicateStreamingStatus` then returns at once |
| After the join the client reports its 20 sublevels as visible, without a request id | `UNetConnection::HandleClientPlayer` |
| Only a request with the client's transaction id is answered; the answer is "yes" | `APlayerController::ServerUpdateLevelVisibility_Implementation`; making-visible requests are off by default |

So no floor must be sent before a player is put on it, at the login as at a floor change: the client has all of them. No floor order (`ClientUpdateLevelStreamingStatus`) is sent: the catalog marks it `never_sent` (K320). `ClientUpdateMultipleLevelsStreamingStatus` (with an empty list) and `ClientFlushLevelStreaming` go out at every join, right after `ClientEnableNetworkVoice`, as the official server sends them in every recorded session (K385 section F corrects K320; P9-345). The server answers a request, writes one log line for a report and keeps neither: nothing on the server depends on what the client says it sees. An unknown package is a violation without an answer (the engine would close the connection).

**Client 17.0.0 (World Partition levels).** The table above holds for build 2026-12-04, where Narun Tower is the one level that streams anything. Client 17.0.0 cooks six other maps (Dorion, Lunaskar New, Protean New, Hagard New, Haddar New, Isle of Conquest) as World Partition levels; their clients stream the levels' cells and report them as `<level>/_Generated_/<cell>` (Dorion, trial server, 2026-12-23). A cell of the player's own level is acknowledged like a floor and changes nothing; only a package of another level is a violation (`zone::streaming`, `docs/data/tables/map_sublevel.md`). Whether the client waits for the acknowledgement of a cell is unproven (a 17.0.0 recording of an official World Partition map would show it). Narun Tower's 17.0.0 level file is another file (`9ce3ce48…`); its exported actors, its 20 sublevel packages and its ground are the same as in 2026-12-04, its floor gates are not checked yet (`docs/data/tables/map_floor_gate.md` section 1, G-P5-22).

## 3. Up and down

The floor gates are 20 actors `AbysActor_C`, one on each floor. A click opens a menu; the choice goes out as the same request as an ordinary gate's, c2s 0x05/0x03 with the menu index and the gate's GUID (`TeleportAbsInterface` → `ServerPlayerGateTeleport`). Each menu entry (`absStruct`) names a start point of the level and a zone number. `GetGateInfo` returns for an entry: the point's location and radius, its `LvlMin` and `LvlMax`, the zone number, cost 0.

- Gate 1: up to floor 2, or "Go Dorion" (zone 7000). Gates 2 to 19: up, down. Gate 20: down.
- `ClickDistance` 2000 cm (class default). `Nation` is not set: both nations.
- The points of the floors carry one nation; the gate names the point, so the nation does not matter.
- **Highest level (guessed):** the points say 70 and 71, the way in says 85. With the points' numbers a player above 71 could enter and never leave by the gate. The server takes the larger of the two.

## 4. Falling, landing, seeing

- A landing keeps to the ground: at 8 floor starts and both town points the ground ends inside the point's radius (floor 15 after 506 of 750 cm). The disk is cut there.
- A player whose client reports a height below all ground of the level (−960 cm) is put back at the start of the nearest floor, unhurt (guessed; the official answer is not known). A player who logs out in mid-air goes on falling after the login and is caught then.
- A floor change is one placement in one tick. The saved position is on the old floor or on the new one, never between.
- Players and monsters see 80 to 150 m, so floors never see each other.
- Teleport skills are off in this level (`isTeleportSkill` false). What the setting covers is guessed: the jump to a friend and the return to the resurrection point, not a blink or a swap.

## 5. Corrections to earlier notes

- `docs/phase-7/re-dungeons.md` 7-27: the floor links are not server values, they are in the level file (section 3); the kingdoms' gates do not lead here; the floors' lowest levels are client data, no guide is needed.
- `docs/phase-5/re-peer-answers.md`: Frost Fist and Fire Fist are called `Kat4` and `Kat5` after the packages; they stand on floors 11 and 12.
