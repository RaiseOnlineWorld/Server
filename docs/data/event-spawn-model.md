# Events, schedules and spawns (group 14h, K44)

Design of the tables that say **what happens where and when**: spawn points of monsters and bosses, events with their schedules, stages and rewards, and the runtime state that must survive a restart. Zones, levels and NPC templates belong to group 14f; win/loss/draw gifts to 14e (`content.event_gift`). Base is Rise (K40); HDKO only shaped the structure. Behaviour, formulas and scripts are not designed here (Phases 3–7).

Table documents: [spawn_group](tables/spawn_group.md), [spawn_point](tables/spawn_point.md), [spawn_point_entry](tables/spawn_point_entry.md), [spawn_point_location](tables/spawn_point_location.md), [zone_spawn_group](tables/zone_spawn_group.md), [event_definition](tables/event_definition.md), [event_schedule](tables/event_schedule.md), [event_stage](tables/event_stage.md), [event_spawn](tables/event_spawn.md), [event_completion_reward](tables/event_completion_reward.md), [game.event_run](tables/event_run.md), [game.event_room_run](tables/event_room_run.md), [game.character_event_room](tables/character_event_room.md), [game.event_state](tables/event_state.md), [game.character_event_ban](tables/character_event_ban.md), [game.character_dungeon_entry](tables/character_dungeon_entry.md).

## 1. What Rise has

### 1.1 Inventory

Sources: enum and class dump `RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`, SDK header, `pak_mmo_datatables.jsonl`, and two new exports made for this group from the client paks with CUE4Parse (read-only): the placed actors of all 93 `.umap` level packages, and the blueprint packages with their bytecode.

| Area | What exists in Rise | Evidence |
|---|---|---|
| Event room types | `EEVTRoomType`: CastleDefenseWar 1, MountRace 2, BloodValley 3, CrystalFortress 4, InfernoTemple 5, Deathmatch 6, SnowballWar 7, NavalBattle 8, SoloDungeon 101, GroupDungeon 102, SvalandDungeon 103, KalebDungeon 104, ClanDungeon 105, ClanBoss 201 | enum |
| Room state machine | `EEVTRoomStatement`: WaitingEvent, WaitingTeleport, WaitingStart, Started, WaitingPrepare, Running, Paused, WaitingUnpause, Finished, WatitingKickOut, Completed; `EVTRoomInterface` Start/PrepareCompleted/Run/Pause/Unpause/Finish/KickoutPlayers/Complete | enum, SDK |
| Room classes | `MMOEventRoom` → `NativeEVTRoomBase` (EventDurationMinute, EventPrepareMinute, EventPauseMinute, Start/PrepareComplete/Pause/MaxPause/End times, TeamA/B score, RegisteredPlayers, surrender settings) | SDK |
| Placed event rooms | 16 levels: EventRoom_Bp (8v8 Arena, Blood Valley: 20 min, score 750), _CFW (Crystal Fortress: score 50, 3 gift groups, completion pool), _COM (Inferno: 40 min, score 50, difficulty and gear-score gifts), _DM (DeathMatch, SnowBall: 15 min, score 1000, port 18000, 10 rank gifts), _Mount, _MageTournement, _Dungeon (Abandoners Cave, Clan Boss, Clan Dungeon 60 min, Kaleb 60 min, Solo, Lava, Svaland, Swamp 60 min) | level export |
| Other room / level types | `RoomType` (Event, PvP, PartyvsParty, ClanvsClan, Dungeon, None); `ELevelGlobalType`; `EGameLevelNameGroup` lists 67 levels incl. Dorion_NewYear, VersusMap_3v3/8v8, Mage/MeleeTournament, NavalBattle | enum |
| Calendar | `DT_EventCalender`, 21 rows for 7 events: Crystal Fortress War (02, 14, 20:00), Blood Valley (22:00, days 3, 5, 7), Lucky Draw (01:00, 14:30, 19:00, 21:00), Mount Race (06, 10, 15, 18:00), Inferno Temple (08:00, 20:30), Deathmatch (03, 11, 17:00), Sevenfold (day 2 22:00, day 6 00:00); level ranges and rewards. The widget prints times as "(GMT+3)" | DataTable, Calendar bytecode |
| Registration | `BeaconEventInfo` (EventId, MainZoneId, IsRegister, IsDisabled, FinisDate, RegisterStartTime, RegisterEndTime, Register Min/MaxLevel, EventName); `BeaconRegisterEventUser`; `EventTeamGroup`; RPCs ClientRegisterIntoEvent, ServerPortalUserEventRegister, clinetPortalEventNotification(EventId, FinisMinutes, EventName, MinLevel, MaxLevel), clinetPortalTeleportEventJoining(UserId, RoomID, ZoneID, TeamNumber, PvPGold), ClientRecvEventStatusMap | SDK, class dump |
| Character in a room | `PlayerInfoDb` OldZone, RoomID, EventId, PRoomType, TeamNumber, PvPGold; the zone hand-over record TCPServerLoginTeleportSession carries the same | SDK |
| Admin control | `EGMCommandType` Type_EventStatusChange, Type_BonusEventChange, Type_MonsterSpawn; SetEventStartTime(EventId, StartTime, IsDisabled), StopGameEvent; GM_ModifyEventTime/Score, GM_ForceCloseEvent; Server_GmSpawnMonster(ProtoID, Count, Radius, IsMapMonster, BoxDeathTime, RespawnTime, RespawnTimeMax, SlotRadius) | enum, class dump |
| Bonus events | `GMBonusEventTypes` (experience, coin, battle point, gathering XP, crafting XP); `ServerBonusEventStatus` (BonusType, EventRate, EventEndTime); Server_GmActiveGameBonusEvent (one zone), Server_GmGlobalActiveGameBonusEvent (all zones); UpdateZoneBonusByZoneID | enum, SDK, class dump |
| Persistent world events | Castle Defense War: `ECastleDefenseWarStatement`, `CDWOptions` (owner clan/alliance, tax percents, tax gold balance); Sevenfold: `ESevenFoldState`, `SevenFoldOptions` (owner nation/clan, state, next state change, cancel) | SDK |
| Collection race | `DT_CollectionRaceInfo` (Dorion Basic CR, asset type group 7000), `CollectionRaceAsset` (MinBattlePoint …), CollectionRacePlus scenario, state, rules, rewards, RPCs | DataTable, SDK |
| Lucky draw | `LuckyDrawSettings`; calendar 4 times a day; Socket.IO `lucky-message` | SDK, capture |
| Dungeons | `EDungeonType`, `EDungeonDifficulty`, `DT_DungeonInfoDB` (9 rows), `DUNGEON_INFO` (DailyLimit, daily_limit_reset_day), group pool matching, per character `Dungeon_Characters_Info` | enum, DataTable, SDK |
| Clan boss | FiveClanGameMode OnBossRespawn/Death/Damage; GetFiveClanBossRegTime; Balrog 21005 in ClanBoss_5v5 (129600–172800 s) | class dump, level export |
| Shouts | `EShoutEventInfoType`, `EShoutTargetInfoType`; ClanSend_SendMonsterSpawnShoutMsg; captured `shout-iteminfo` (zone_id 7006, base_zoneid 7000, zone_name "Dorion 7") | enum, class dump, social capture |
| Spawners and placed monsters | 29 levels carry 2257 spawner actors: BP_SpawnerSlot_C 1891, dungeonSpawner_C 236, bossSpawner_C 64, EvennRoomActorSpawner_C 30, bossTimeSpawner_C 12, monomentSpawner_C 12, PortalTimeSpawner_C 9, BP_DeadSpawnerSlot_C 2, EgyptionEventSpawner_C 1; 237 placed towers AICharacter_ChildKule_C (SSID 100000) in 6 levels; 388 bossPoint_C candidate positions. The official spawn row is `SpawnMosterSlotInfo`, loaded by `LoadSlotSpawn(ZoneID, SlotName)` | level export, SDK |
| Bosses | 11 field bosses on 3 Death Valley levels (3600–14400 s, 25 or 69 random points); Ent/Wraith in Dorion and Undead Champion/Skeleton in both kingdoms (18000–21600 s); Santa Claus 62005 in Narungard (28800–28900 s); time boss Thunderbreath 21001 at 09, 17, 23 h on IsleOfConquest_Revize and at 23 h on DeathValleyClassic and 65LVLMap (editor label "Diabolic Dragon"); 12 hour-window spawners (4 bosses in 3 levels) sharing one global window; portals whose death spawns a boss | level export, MonsterInfoDb |
| Summons and chains | MonsterInfoDb `AgreeHpTurns`: 132 SpawnMonster, 7 DeadSpawnMonster (84101 → 84102 → 84103 → 84104 → 84101; portal 65014 → 24413) | monster-info.jsonl |
| World map POIs | 1390 Mob + 25 Boss points; all 1415 equal a spawner of the level the world map was drawn from, at the same x, y with the same monster | worldmap-pois.jsonl, level export |
| Event data per character | `Events_Ban`, `Dungeon_Characters_Info`, `PLAYER_EVENT_TIMING` | SDK |
| Damage ranking | no boss damage ranking reward: bosses keep `LootRights`; `PartyMemberDamageState` is the party DPS meter | SDK |

### 1.2 Spawn mechanics read from the blueprint bytecode

The client package contains the server-side blueprint code (guarded by IsDedicatedServer), so these rules are Rise's own:

- **Field slot** (BP_SpawnerSlot_C): 15 s after the level begins the slot spawns `Count` monsters of each entry at random navigable points inside `Radius`. With `IsLoadDB` (true on all 1891 field slots and on most bosses, portals and monuments: 1981 of 2227 spawners) the official server first replaces **monster, count and times** of the slot with its own rows (LoadSlotDb, key ZoneID + SlotName). Position, radius and boss points always come from the level. A monster respawns only if `Map Npc` is true, after `RegTime` seconds, or random(RegTime, MaxRegTime) when MaxRegTime is larger; its body stays `DisappearTime` seconds.
- **Boss** (bossSpawner_C + boss_NPC_Base_Child): `RespawnTime` = random(RegTime, MaxRegTime), drawn once. At BeginPlay on the server a boss that is not `IsSoloBos` and not `Is Dungeon` is killed at once (HP = −1, OnDeathServer), so it **does not appear at boot** but after a fresh delay random(RespawnTime, BossMaxRegTime) (double random, not uniform). It spawns at a random one of its locations with a random yaw. On channel 3 and up (zone number > main + 1) it spawns only if `IsGolbalMainZone` or when RandomIntegerInRange(0, 100) ≤ 10 (11 of 101 values = 10.9 %), otherwise it waits another full delay. `Is Dungeon` bosses never respawn.
- **Time boss** (`TimeBos`, 5 spawners): every 10 s it checks the server's local hour; at hour H = trunc(RegTime) it spawns, at once if RegTime equals MaxRegTime, else after a random 1 s..MaxRegTime minutes; afterwards a 4000 s lockout prevents a second spawn in the same hour. Because the check runs during the whole hour, a server that starts at 17:40 still spawns the 17:00 boss. Only on the main zone (zone number % 100 = 0, or IsGolbalMainZone); elsewhere the actor is destroyed.
- **Hour-window boss** (bossTimeSpawner_C): every 60 s, if the hour lies between BosHourTimeMin and BosHourTimeMax and the spawner's cooldown has passed, it spawns and sets the cooldown to random BosRandomTimeMin..Max minutes. The four values come from `MMOServerGlobalSetting.GetBosTime`: one global setting for all 12 spawners, not in the client. Main zone only.
- **Portal** (PortalTimeSpawner_C): spawns a portal at a random point; when the portal dies, a new one comes after random(RegTime, MaxRegTime) s.
- **Dungeon slot** (dungeonSpawner_C): never loads from the database; the list index is the difficulty; `IsFinalBoss` slots never spawn by themselves (BeginPlay requires EnableSlot and not IsFinalBoss) and are spawned by the room when its score reaches the sum of the counts (`EventRoom_Dungeon` ForceSpawn). The switched-off `2ndBoss` and `2ndBoss2` slots (`L_KalebDungeon`; `2ndBoss` also in `L_Svaland` and `L_ClanDungeon`) are held: the room brings each once with `ForceSpawn` when the boss before it is dead (RE P9-015, `docs/phase-9/re-p9-015-dungeon-2ndboss-slots.md`); our run brings the next held slot when every point before it is gone, counts its bodies, and calls the final boss after the last one (`ro_game::event::dungeon::run`; the stage and the order are guessed). Every other switched-off slot is not loaded.
- **Wave spawner** (EgyptionEventSpawner_C, Kaleb arena): one list per difficulty; when a player enters, a timer spawns every `NewMonsterSpawnTime` s, pauses `MolaSuresi` s every `MolaEvery` s, and opens the door after `DoorOpenAfter` s.

### 1.3 Zones and channels as Rise numbers them

A channel is a separate zone number: channel n of main zone M runs as M + n − 1 ("Dorion 7" = 7006). The zone number equals the ZonePort. Spawner slots carry the zone number they were saved in, and several disagree with 14f's zone list: Sevenfold 7500 (14f now takes 7500), Abandoners Cave 16500 (list: 17500), Svaland 16000 ×38 and 9000 ×1 (list: 8500), Inferno 16000 (list: 12000), Clan Dungeon 9000 (14f: provisional −5; DungeonsInfoDT says 15500), Kaleb 9000 ×21 and 16000 ×15, 17 Lunaskar slots 1000. Zone membership of spawns therefore comes from `zone_spawn_group`, never from the slot.

## 2. How HDKO does it (SELECT only on hdko_ref)

| HDKO tables | Content | Good | Awkward | Taken |
|---|---|---|---|---|
| `event_schedule_mains` (22 rows) + `event_schedule_days` | type, zone, name, status, hour1..5/minute1..5, level and loyalty gates; seven 0/1 day columns | one row per event, day mask, enable flag | five fixed time columns, no dates, no time zone, no missed-start rule | weekday mask, enable flag, several times per event as rows |
| `event_vroom_options`, `event_beef_play_timers`, `cindwar_settings`, `forgotten_temple_settings`, `castle_siege_settings` | phase durations per event type | durations as data | one table per event type | generic minutes + `configuration` |
| `forgotten_temple_stages` + `_summons`, `dungeon_defence_*`, `zindan_war_*`, `draki_*`, `chaos_stone_*`, `monster_under_the_castles` | stage durations and monsters per stage | stage → spawn list | the same pattern in six table families | `event_stage` + `event_spawn` once |
| `npc_positions` (13556) | zone, npc, act type, leftx/topz, number_npc, range, regtime, direction | one row per spawn | KO units, no z, no random spread | point + entries with count and random spread |
| `monster_boss_random_stages` (33) + `_spawns` (132) | random position sets per boss | several positions per boss | reload per position | `spawn_point_location` |
| `world_boss_calendar` (10) | interval_ms cadence, chain_next_proto | chains and cadence | positions guessed | interval kind; chains from Rise AI data |
| `monster_respawnloops` (21), `monster_summons` (28) | death spawns next; summon list | | | not needed: Rise AgreeHpTurns (14f) |
| `event_rewards`, `event_chaos_rewards`, `cindwar_rewards` | item_id_1..n per result or rank | | fixed item columns | rows in `event_completion_reward` (K69) |
| `automatic_commands` (66), `timed_notices` (12) | cron commands and notices | admin cron | free-text commands | not taken |
| `events` (144), `event_triggers` | KO map triggers | | KO-specific | not taken |
| `EventScheduler` (C++) | only one competitive event at a time | exclusivity | global, hard-coded | `exclusive_group` + partial unique index |

## 3. The model

```
14f zone_map (zone_id, level_path) ── zone_spawn_group ── spawn_group (level_path)
                                                              └─ spawn_point ─┬─ spawn_point_entry ── npc_template / npc_server_template (14f, checked)
                                                                              └─ spawn_point_location
event_definition ──┬─ event_schedule      (when)
                   ├─ event_stage         (phases, waves)
                   ├─ event_spawn ── spawn_group (add / suppress per stage)
                   ├─ event_completion_reward ── item (14b)   (result, placement, pool: every non-calendar reward, K69)
                   └─ 14g by key: event_calendar (schedule seed), collection_race(_scenario), dungeon, event_default_skill
game: event_run ── event_room_run ── character_event_room · event_state ·
      character_event_ban · account_dungeon_entry
```

- **Instances and events (K15):** an instance of zone Z loading level L (chosen by 14f zone_map level_selection / is_default) spawns the groups of `zone_spawn_group` for (Z, L). Every running event attached to it (`event_run` with zone Z or NULL, channel NULL or the instance's channel) adds or suppresses groups per `event_spawn` and stage, and overrides zone rules per `rule_override`; overrides apply in ascending `priority`, so the highest wins. Each run has its own state, so two events in one instance run independently. Monsters summoned by monsters of an added group belong to that group (removed with it when `despawn_on_end`).
- **Zone, channel and event groups in the code (Phase 7 Task 8, G-P3-40):** a level group stands on a channel when its zone link and the group itself both allow it (`zone_spawn_group.channel_number`, `spawn_group.channel_number`, and `spawn_group.maximum_channel_number`, proposed). Without a limit every channel has its own bodies and clocks; with one channel named, the group stands once in the zone and nowhere while that channel is closed. A channel that opens later starts like a server start: field slots after 15 s, bosses after a fresh delay. A channel that closes takes its monsters and clocks with it. An event's group obeys the group's own limits and the actor id range (K148), is refused as a whole, and comes once: a monster that stayed after the last run keeps its place, so a boss never stands twice.
- **Typed versus validated configuration:** a value is a typed column when the scheduler, the shared state machine, the admin API or a constraint needs it for every event (zone, levels, battle points, durations, score, priority, exclusivity, schedule times, spawn groups, stages). A value read by one module only (bonus type and rate, gift brackets, team size, daily dungeon limit, collection race scenario, completion reward count) lives in `event_definition.configuration` (jsonb), checked against a JSON schema the module registers, **on load and on every admin write**; unknown keys and wrong types are refused. Luau holds behaviour, never configuration (spec §12).
- **Event ids:** Rise event numbers are not in the client. Events whose number is unknown get a negative provisional `event_id` (−1, −2 …), as 14f does for zones; it never collides with a Rise number and is replaced once observed (decision 7).
- **Time zone:** schedule times are local wall-clock minutes in one setting, `game.server_settings.event_time_zone` (K64, decision 5 A: fixed UTC+3, which the client prints; value `Etc/GMT-3`). With a zone that has daylight saving, a local time that does not exist fires at the first valid minute after it; a repeated local time fires once. A window whose end is before its start runs over midnight.
- **Rooms (K226 (4)):** `event_run` is one start of an event (the occurrence); every room opened for it has its own row in `event_room_run`. A dungeon a party opens is a room without an occurrence. `character_event_room` names the room and keeps the moment of arrival.
- **Rooms while the server runs (Phase 7 Task 4a):** World keeps the members in memory; `RoomKeeper` (`crates/ro-game/src/world/event/`) writes the records. The record and what the entry costs are committed before the player is moved; the arrival is written before the room's instance gets the player; the end of the room is written before anybody is sent home. A record is taken away by exactly one statement, and a charge comes back in the same transaction. Closing a room twice, a panic while it closes, or a boot after a boot therefore change nothing. What was paid stands in the record itself (`entry_charge`, K237 (1), migration game 0320). A counted dungeon entry is taken from [`account_dungeon_entry`](tables/account_dungeon_entry.md) in the same transaction; a key leaves the bag in the player's own item transaction, which writes the record too (Phase 7 Task 10).
- **Boot after downtime or a crash:** in this order (Phase 7 plan, D7): (1) the `character_event_room` records of rooms that did not end are released: at login the character is placed in its old zone, at the position game.character kept (14a); entry and key come back only where `arrived_at` is NULL. (2) Every `event_room_run` with `ended_at` NULL is closed (`server_stop`); rooms are not resumed, as Rise rooms live only in memory. (3) Tickets of stopped rounds are refunded. (4) An `event_run` whose event is attached to a zone or the server and whose end lies in the future stays open and goes on; every other open one is closed (`server_stop`, state Completed). (5) Per enabled schedule the scheduler computes the last occurrence before now; if no run row exists for it, `missed_start` decides (skip; run late with the remaining duration, skipped if none remains; run if within grace). The unique key (event, schedule, planned start) prevents a second start.
- **Overlap:** a schedule never starts a run while a run of the same event and scope is active (scheduler rule); events with the same `exclusive_group` cannot run together (database).
- **Manual start and stop:** the admin API inserts `event_run` with trigger `admin` and `requested_by`; stop sets `ended_at` and end_reason `stopped`. Enable and disable without deleting: `is_enabled` on definition, schedule and spawn group.
- **Who runs the events (Phase 7 Task 5):** one task, the event service (`crates/ro-game/src/world/event/service.rs`), owns the calendar and the rows of `event_run`. Boot order: the rooms of the last run are ended and their players released; the instances start; every open occurrence is closed (`server_stop`) or goes on by the rule of its module (`restart.rs`); starts that were missed are looked at; only then do the endpoints and the login serve. While the server runs it compares once a second which events each channel should run with what the channel was told, so a channel that opens later gets a running event with the time that is left. The row is written before anything starts, and a lost answer is looked up, never written twice. An occurrence with rooms is over when its last room is; its planned time closes no room.
- **The end of a room (Phase 7 Tasks 5 and 10):** the instance says who won, World says who is there; the end and the payments are one transaction; the players see the result after it; the room and the occurrence stay open for the 60 seconds in which a player without a connection may come back and is paid.
- **Restart of spawns:** decided like Rise (K64, decision 4 A; no stored timer, `game.spawn_state` is not created): field slots spawn 15 s after start; a field boss is killed at start and, if its ReSpawn flag (= Map Npc) is set, waits a fresh full delay (each restart can push a 1–4 h boss back by up to 4 h; a boss with ReSpawn false is removed and does not come back); portals and solo bosses appear at once; nothing is stored.

## 4. Cases

Values marked † are guessed (not in the client); all others are Rise data. Event ids are provisional negatives (decision 7): the seed uses −1 … −4 (three time-boss events, one hour-window event); cases 4–8 use example numbers −101 … −105 that are not seeded. Level paths are shortened to the package name where the path is obvious (`L_Dorion` = `/Game/Maps/Dorion/L_Dorion`).

### Case 1: normal monster field from real POIs (Dorion)

| spawn_group | level_path | channel_number | is_enabled |
|---|---|---|---|
| `L_Dorion/level` | /Game/Maps/Dorion/L_Dorion | NULL | true |

| spawn_point | spawner_class | slot_name | slot_zone_id | position (cm) | radius | is_enabled | is_map_npc | source_reference |
|---|---|---|---|---|---|---|---|---|
| (L_Dorion, `Azurak`) | BP_SpawnerSlot_C | Azurak | 7000 | -203618.72, -42829.4, -1305.8417 | 200 | true | true | `L_Dorion:PersistentLevel.Azurak` |
| (L_Dorion, `Azurak2`) | BP_SpawnerSlot_C | Azurak2 | 7000 | -177143.27, 45026.125, -1487.7635 | 200 | true | true | `L_Dorion:PersistentLevel.Azurak2` |

| spawn_point_entry | npc_id | count | respawn_time_seconds | maximum_respawn_time_seconds | disappear_time_seconds | row_status |
|---|---|---|---|---|---|---|
| (L_Dorion, Azurak, 0) | 52021 (Azurak) | 1 | 20 | 0 | 60 | guessed (IsLoadDB: the official server may replace monster, count and times) |

`zone_spawn_group`: (7000, `L_Dorion/level`, /Game/Maps/Dorion/L_Dorion, NULL). Dorion has 325 spawners (323 POIs, all matched).

### Case 2: boss at fixed times (Thunderbreath, Death Valley)

Seeded with decision 3 option B from the three `TimeBos` spawners of L_IsleOfConquest_Revize (4 locations each).

| event_definition | code | module | zone_id | run_mode | priority |
|---|---|---|---|---|---|
| −1 | `thunderbreath_time_boss_isle` | boss_time | 6000 | attach | 0 |

| event_schedule | kind | start_minute_of_day | random_delay_maximum_minutes | channel_scope | missed_start / grace | row_basis |
|---|---|---|---|---|---|---|
| (−1, 1) | daily | 540 (09:00) | 10 | main | run_if_within / 59 | TimeBoss_1 RegTime 9, MaxRegTime 10 (row_status guessed: IsLoadDB default true); **switched off** (K411 (21)) |
| (−1, 2) | daily | 1020 (17:00) | 12 | main | run_if_within / 59 | TimeBoss_0 RegTime 17, MaxRegTime 12 (guessed, as above); **switched off** (K411 (21)) |
| (−1, 3) | daily | 1380 (23:00) | 60 | main | run_if_within / 59 | TimeBoss_11 RegTime 23; K411 (21): any minute of 23:00-00:00, official guide F 16931 (2023-02-21), verified; content 1021 |

Groups `L_IsleOfConquest_Revize/time_boss_09`, `…_17`, `…_23` (one point each, entry 21001 × 1 with NULL times); `event_spawn` (−1, group, add, despawn_on_end false). `run_if_within` with 59 minutes reproduces "spawns at any minute of hour H"; the unique run per occurrence replaces the 4000 s lockout; `main` reproduces the main-zone rule.

### Case 3: boss with a random window

Respawn window (Bloodspiller, Death Valley): point (L_IsleOfConquest_Revize, `BossBloodspiller_0`), entry 20105 × 1, respawn 3600, maximum 14400, corpse 10, 69 locations (radius 0). Rise: RespawnTime = random(3600, 14400) drawn once, then each death waits random(RespawnTime, 14400); at boot the boss waits a fresh delay. Nothing is stored (K64, decision 4 A).

Hour window (Undead Champion 20214 and the other 3 bosses, 12 bossTimeSpawners in 3 levels): one server-wide event −4 `boss_hour_window`, module boss_hour_window, zone NULL; one schedule (−4, 1) kind window, channel_scope main, `start_minute_of_day`, `end_minute_of_day`, `interval_minutes`, `interval_maximum_minutes` = the GetBosTime values, which are not in the client: the seed writes the row disabled with NULL times (guessed) until observed; `event_spawn` (−4, `<level>/hour_window`, add) for the 3 levels. Each spawner waits its own cooldown (TimeColdown is a member of the spawner); the window is shared.

### Case 4: scheduled PvP war with registration (Blood Valley)

| event_definition | code | name | module | room_type | zone_id | run_mode | levels | minimum_battle_point | duration_minutes | winning_score | exclusive_group |
|---|---|---|---|---|---|---|---|---|---|---|---|
| −101 | `blood_valley` | Blood Valley | team_war | 3 (BloodValley) | `<14f: Blood Valley zone, provisional>` | instance | 70–85 | 10000 (calendar text) | 20 | 750 | `pvp_event`† |

| event_schedule | kind | weekday_mask | start_minute_of_day | registration_lead_minutes | announcement_minutes_before_start | channel_scope | missed_start | calendar_row |
|---|---|---|---|---|---|---|---|---|
| (−101, 1) | weekly | 4 (Wed†) | 1320 | 10† | [30, 10, 5]† | all | skip | BloodValley |
| (−101, 2) | weekly | 16 (Fri†) | 1320 | 10† | [30, 10, 5]† | all | skip | BloodValley_0 |
| (−101, 3) | weekly | 64 (Sun†) | 1320 | 10† | [30, 10, 5]† | all | skip | BloodValley_1 |

Spawns: group `L_BloodValley/level` (crystal 4321: respawn 600 s, kill point 100; team towers 4322/4323: 300 s, 50 points; 42 placed towers 100000; templates in 14f npc_server_template / npc_template) via `zone_spawn_group` of the event zone. Rewards: `event_completion_reward` result rows with event_id −101 (win: 385054000 × 2 and 900004000 × 100; lose and draw: 385055000 × 1 and 900004000 × 25, from the placed room, K69); the calendar's own list (385054000 × 1) stays in 14g `event_calendar_reward` as Rise data. Entering the room creates `character_event_room` (old zone, room 1, event −101, room type, team, PvP gold).

### Case 5: wave-based dungeon (Kaleb)

| event_definition | code | module | room_type | zone_id | run_mode | duration_minutes | configuration |
|---|---|---|---|---|---|---|---|
| −102 | `kaleb_dungeon` | dungeon | 104 (KalebDungeon) | 9000 | instance | 60 | `{"daily_limit": …, "daily_limit_reset_day": …}` (DUNGEON_INFO, not imported anywhere; values by observation); player counts per mode are read from 14g `content.dungeon` (zone 9000), not copied |

| event_stage | name | advance_rule | advance_value | duration_seconds |
|---|---|---|---|---|
| (−102, 1) | clear | score | 35 (35 non-final dungeon slots × count 1 per difficulty, as EventRoom_Dungeon sums them) | NULL |
| (−102, 2) | arena | script | NULL | NULL |
| (−102, 3) | final boss | kill_all | NULL | NULL |

| event_spawn | action | stage_from | stage_to | despawn_on_end |
|---|---|---|---|---|
| (−102, `L_KalebDungeon/level`) 35 dungeon slots × 5 difficulties | add | NULL | NULL | true |
| (−102, `L_KalebDungeon/arena`) EgyptionSpawner_Kaleb | add | 2 | 2 | true |
| (−102, `L_KalebDungeon/final`) `1Goblinler`: Kaleb 95301..95305 by difficulty, is_final_boss | add | 3 | 3 | true |

Arena parameters: `{"wave_break_every_seconds": 60, "wave_break_seconds": 10, "door_open_after_seconds": 230}` (wave interval: class default 30); entries per difficulty 0..4: 95011 × 20, 95025 × 20, 12037 × 10, 12038 × 10, 12034 × 10, 12039 × 5. All Kaleb entries are verified (IsLoadDB false).

### Case 6: experience doubled in one zone on weekends

| event_definition | code | name | module | zone_id | run_mode | priority | configuration |
|---|---|---|---|---|---|---|---|
| −103 | `dorion_experience_weekend` | EXP Weekend† | bonus | 7000 | attach | 10† | `{"bonus_type": 1, "bonus_rate": 100}` (GMBONUSEVENT_EXPERIENCE; percent on top, guessed; the zone of the event is its scope; Phase 7 Task 24) |

| event_schedule | kind | weekday_mask | start_minute_of_day | duration_minutes | channel_scope | missed_start |
|---|---|---|---|---|---|---|
| (−103, 1) | weekly | 32 (Sat) | 0 | 2880 | all | run_late |

`run_late` starts it after a downtime over Saturday 00:00 with the remaining time, and skips it if the weekend is over.

### Case 7: two events at the same time in one instance (Dorion channel 1)

| event_definition | code | module | zone_id | run_mode | priority | configuration |
|---|---|---|---|---|---|---|
| −104 | `dorion_collection_race` | collection_race | 7000 | attach | 5† | `{"collection_race_key": "1", "scenario_id": …}`: references to 14g `content.collection_race` (row 1, Dorion_Kill_Basic) and `collection_race_scenario`; no values copied. Every race run is a `game.event_run`; 14g `game.collection_race_run` references it by `event_run_id` and keeps only race state (K69) |

| event_run | event | zone / channel | state | started_at |
|---|---|---|---|---|
| 11 | −103 | 7000 / NULL | Running (5) | Sat 00:00 |
| 12 | −104 | 7000 / 1 | WaitingStart (2) | Sat 14:00 |

Each run has its own state; if both overrode the same zone rule, −103 (priority 10) would win. Neither has an exclusive group.

### Case 8: an event brings its own monsters and removes them at the end

Christmas Santa in Narungard: the seed puts the bossSpawner (L_Narungard, `BossBloodspiller_0`, Santa Claus 62005, 28800–28900 s, 3 locations) into `L_Narungard/level`; the operator moves it to `L_Narungard/santa` so it exists only during the event.

| event_definition | code | module | zone_id | run_mode |
|---|---|---|---|---|
| −105 | `christmas_santa` | seasonal | 5000 | attach |

| event_schedule | kind | start_at | duration_minutes | channel_scope | missed_start |
|---|---|---|---|---|---|
| (−105, 1) | once | 2026-12-20 00:00+03† | 25920† | all | run_late |

`event_spawn` (−105, `L_Narungard/santa`, add, NULL, NULL, despawn_on_end true): Santa enters the 28800 s boss cycle when the run starts (like Rise at boot, the first spawn follows the boss delay rule) and is removed when the run ends, also if alive.

Replacing a normal monster by a boss: (event, `L_Dorion/azurak_field`, suppress) + (event, `L_Dorion/azurak_boss`, add).

## 5. Integrity

**Enforced by the database:** primary and unique keys; foreign keys to zone definition, 14f zone_map, item template, character, event run (all ON DELETE RESTRICT); composite foreign keys that keep zone, group and point in one level; CHECKs on kinds and the columns each kind needs, channel scope, minute ranges, weekday mask, end after start (validity, run times), levels minimum ≤ maximum, counts ≥ 1, non-negative times, battle points and money, JSON object/array types, row status words; one run per scheduled occurrence; no two active runs in one exclusive group; one event room per character.

**By the validation command and on every write through the admin API:** module exists and `configuration` passes its schema; `rule_override` keys are rule columns of 14f zone_definition (`is_pk_zone`, `is_attack_same_nation` …); `npc_id` exists in 14f `npc_template` or `npc_server_template`; spawner class is known and `parameters` keys fit the class; `level_path` exists in 14f zone_map; points and locations lie inside the map bounds (14f) and later on the navmesh; `slot_zone_id` differs from the serving zone (warning); template kind fits the spawner (boss spawners spawn bosses, warning); `event_spawn` groups are in a level of the host zone; schedules of one exclusive group never overlap in the next 8 weeks; `announcement_minutes_before_start` are positive integers; the time zone name is valid; quest kill-task slot names resolve to a spawn point (14d).

## 6. Initial data (only for tables the user approves, K46)

| Data | Source | Rows | Status |
|---|---|---|---|
| Spawn groups, points, entries, locations | level export via seed tool `level_spawner` | 29 level groups (one per level with spawners) + 5 time-boss + 3 hour-window groups, 2494 points (incl. 237 towers), 3461 entries, 2368 locations; 29 zone_spawn_group rows. 14f zone_map has 34 levels: all 29 spawner levels plus 5 without spawners (L_CastleDefenceWar, L_DeathMatch, L_SnowBall, L_JailIsland, L_MountRace), which get no group. A spawner level without a zone_map row would be a seed error (listed, skipped; 0 today). Which level an instance loads is 14f's level_selection / is_default; Protean, Lunaskar, Hagard and zone 6000 are still candidates there | positions, radii, flags, boss points verified; entries of IsLoadDB spawners guessed, of the others verified |
| Time-boss events and schedules | TimeBos spawners | 3 events −1 … −3 (one per level, all Thunderbreath 21001), 5 schedules, 5 event_spawn rows | event, schedule and spawn rows guessed: hours and delays are level values the official server may replace (IsLoadDB default true); event ids provisional |
| Hour-window event | bossTimeSpawners | event −4, 1 disabled schedule, 3 event_spawn rows | times empty |
| Calendar and room events (K77, K82, K83) | calendar, placed rooms, client tables, official texts | 19 events −5 … −23 | guessed; event ids provisional |
| Event and room rewards (K69) | placed event rooms | 121 approved rows: 66 result rows (Blood Valley, Crystal Fortress, Inferno, 3 dungeon rooms' class default), 30 placement rows (DeathMatch, SnowBall, Mount Race, ranks 1..10), 25 pool rows; all 121 written (K88/K90: the class-default runes of three dungeon rooms are former item numbers, read through icon = number / 10); none for the K83 rooms (G-P7-10) | values as placed; class-default rows guessed; event ids provisional |
| Calendar schedules | 14g `content.event_calendar` (DT_EventCalender, K66) | 21 rows for 7 events, seeded disabled (K64, decision 6 A), each with `calendar_event_key`; 1 disabled `once` row (Castle Defence War) | as imported by 14g |
| Empty for the operator | — | event numbers, durations not in rooms, registration and announcement leads, hour-window settings, bonus rates, exclusive groups, priorities, shouts | — |

## 7. Placed level actors not seeded here

| Class | Count | Owner / reason |
|---|---|---|
| ObjetRandomPoint_C | 4593 in 13 levels | gathering object points: group 14i (professions, K60) |
| ObjectSpawner_C | 8 (Clan Dungeon) | spawns pearl gathering objects (`İnciBluenormal_C` …): group 14i (K60) |
| NPC_C | 394 | static NPCs: 14f (POIs, K35) |
| GateActor_Child*_C, TeleportObject_C | 56, 6 | gates and teleporters: 14f map_gate |
| MonsterArea_C | 13 (4 dungeons) | area volumes: 14f map_region |
| BP_CastleDefenseWarCrystal_C, BP_CastleDefenseWarInteractableDoor(Lever)_C, BP_SevenFoldGate_C, BP_SevenfoldMonument_C | 1, 8, 1, 1 | static level actors driven by the event module; nothing to configure (dropped) |
| BPP_PLA_* crystals and walls | decoration | dropped |

## 8. One NPC definition per NPC (K62)

Checked for every table and every seeded row: no 14h table stores NPC stats, AI, drops, names or visuals.

- `spawn_point_entry.npc_id` is the only link to an NPC: it points to the single definition in 14f (`npc_template` ∪ `npc_server_template`, checked by the validation command); drops hang on that npc_id in 14e. The same NPC in another zone, level or event is another entry with the same npc_id, never a copy.
- `spawn_point` holds placement only (position, radius, switches); `parameters` hold placement properties of the actor (tower nation, kill points and nation of event-room actors, wave timing, portal class) and ids (`mage_npc_id`), no NPC properties.
- `event_spawn` switches spawn groups; event-only monsters (crystals, towers, Santa, Kaleb) are NPC definitions referenced by id, like any other.
- IsLoadDB overrides of the official server replace only which npc_id, count and times a slot uses (SpawnMosterSlotInfo: MonsterId, Count, RegTime, DisappearTime, MaxRegTime), never NPC properties.
- Seeded rows: the 3461 entries carry only npc_id, count, difficulty and times; `SlotAIInfo.Name` (a copied editor label) is dropped for this reason.
