# Phase 7 — Dungeons (full per-record pass)

Static kismet. No PII.

## Crystal dungeon
- Controller: `LocaiCrysitalDungeonDragDrop`, `LocalSetCrysitalDungeon_Color`, and the `CrysitalDungeon_Color_C` widget (`GetorCreateCachedWidget('/Game/MMO/.../DungeonCristal/CrysitalDungeon_Color.CrysitalDungeon_Color_C')`, seen in `MMOPlayerController`); `CrysitalDungeonColorSetItemID` (interface). So the crystal dungeon has a colour/crystal drag-drop setup UI driven from the controller.
- `LocalGetPartyTournamentMod` — party tournament/dungeon mode flag.

## Entry / reset / limits
- Dungeons run in an `MMOEventRoom` (shared with events) with `InitClientRoom` on entry and `ClientCheckEventOrPvp` gating. Reset and entry-limit logic is server-side; the client shows cooldown/limit via the dungeon widgets (`Dungeon/*`, `DungeonWaitListUpdateWaitInfo`, `DungeonConfirmationDlg`).

## Full per-record pass (2026-12-21)

### Entry / membership = the same room machinery as events (catalog)
A dungeon is an `MMOEventRoom`, so entry and "am I in it" use the **same records as events** (see `re-events`): the player's 0x31 room block carries `room_id:i32` (−1 = none), `event_id:i32`, and **`room_type:u8`** (`RoomType` enum) — **`room_type` is what distinguishes a dungeon room from a PvP/event room**. Joining is the TCP `event`/room path (`event_register(event_id, event_name, accept_unbalanced_party)`), and the wait-list/party-matching is the **TCP `squad_game` opcode** (`squad_game_find_match(squad_action=1, player_count 1..4, players[SquadGamePlayerInfo{player_id, player_name}])` / `squad_game_cancel_find_match(2)`) — the `Dungeon/DungeonWaitList*`/`DungeonPlayerWait` widgets render that queue.

### Crystal dungeon (UI → server)
`LocaiCrysitalDungeonDragDrop` / `LocalSetCrysitalDungeon_Color` + the `CrysitalDungeon_Color_C` widget set up the colour/crystal layout; `CrysitalDungeonColorSetItemID` carries the chosen item id. The drag-drop result is submitted through the controller (the exact submit record is a room/native op, not a named TCP opcode — flag).

### Reset / entry limits
Server-authoritative: the entry-limit counters and daily reset live server-side; the client shows cooldown/limit via the dungeon widgets. No client record sets them (the server pushes the room state + a limit via the echo).

### Live / capture needs
- The **crystal-dungeon drag-drop submit** record and the **entry-limit / reset** values (server-side; a capture of a dungeon entry, or a live read of the limit counter).
- Whether a dungeon uses a distinct `room_type` value vs events (the `RoomType` enum values) — read `RoomType` live or from the enum asset.

## #12 room/dungeon types (static, 2026-12-22) — `EEVTRoomType`
`EEVTRoomType` (catalog `enums/rise/event.toml`): None 0, CastleDefenseWar 1, MountRace 2, BloodValley 3, CrystalFortress 4, InfernoTemple 5, Deathmatch 6, SnowballWar 7, NavalBattle 8, **DungeonsBase 100, SoloDungeon 101, GroupDungeon 102, SvalandDungeon 103, KalebDungeon 104, ClanDungeon 105**, OthersBase 200, ClanBoss 201, RoomTypeMax 255. So dungeons are the `room_type` band **100-105** (base 100; Solo/Group/Svaland/Kaleb/Clan), distinct from events (1-8) and ClanBoss (201). This is the `RoomType` discriminator that the room machinery (events + dungeons share it) keys on — resolves the "distinct room_type for dungeons" gap.

## 7-06 — dungeon reset / register / keys (static, 2026-12-22)
All three verbs are **native** (MMO_Native_Player / MMOPlayerState_C C++ parent) — grep of all .uexp finds no "Server_Dungeon_Reset_Item" string, Ghidra client exe has no ResetGroupDungeon/RegisterIntoDungeon function (they run on the SERVER). So item-consumption / counter decrement / refusal logic are server-side, not client-recoverable.
- **`Server_Dungeon_Reset_Item`** [native c2s, defined on ModularPlayerCharacter_C + NPC_C in class-net-field-tables]: one parameter `ItemId` (the class dump and our catalog; an earlier version of this line said none), no BP body, no client callers. Consumed item-id + effect native → needs-capture.
- **`ServerResetGroupDungeon()`** [BP→native forward, E190]: bare forward to MMOPlayerState_C.ResetGroupDungeon(). Client caller = Dungeon/DungeonPlayerWait widget button. No item-id/args client-side; resets the group-dungeon run/pool; gating native (likely party-leader).
- **`Server_RegisterIntoDungeonMap(DungeonPort, DungeonType:EDungeonType, DungeonDifficulty:EDungeonDifficulty, PlayersCounter)`** [BP→native forward, E182]. Refusals (daily-limit, level range, party size vs mode max, already-registered) server-native → needs-capture. Companions: `ServerGroupDungeonPoolReg` (PlayerPartId<=0 → GroupDungeonMatching solo else GroupDungeonPartyMatching); `ServerGetDungoenRemainingEntrance(port)` → native GetDungoenRemainingEntrance → ClientGetDungoenRemainingEntrance(ok,count).
- **Counter that falls:** per-character per-dungeon DAILY-ENTRY counter = SDK `Dungeon_Characters_Info{ZonePort, counter}` (→ game.character_dungeon_entry.entry_count), bounded by DUNGEON_INFO{ZonePort, DailyLimit, reset_day}; remaining = DailyLimit − counter; a reset consumable resets/decrements it (SDK clientResetDungeonDailyLimit). Ports: 8000 ClanBoss, 9000 Kaleb, 15500 Dragon's Lair, 17000 DarkValleyWAR, 19000 NarunDungeons. Decrement amount native. EDungeonType: solo0/group1/clan2/raid3; EDungeonDifficulty normal0/hard1/hell2/death3/heroes4/grade5-9.
- **The two "dungeon keys"** [official patch note 11.0.0, item-ids needs-capture]: v11.0.0 ENTRY keys (not reset items) from the Supply Merchant, no daily limit — "Dungeon Key (Abandoner's Cave)" 10M Coin, "Dungeon Key (Arachne's Den)" 15M Coin. **Item-ids NOT in the 2026-12-04 ITEMBASE dump** (2832 rows searched); dump predates them → needs a current item-table export.

## 7-27 — Narun Tower (static, 2026-12-22)
**Identity** [data, verified]: zone_id **19000** "Narun Tower", world-map package AbysAna, level **L_NarunTower** + **20 streaming sublevels** L_NarunTowerKat1_P … Kat20_P (the ONLY client level with streaming sublevels). Level/char range 1–85; 20 floors ("Kat"=floor). Gate destination name "NarunDungeons", gate LevelNumber 19000, quest zone_base_id 19000 "Narun Dungeons".
**Get in:** teleport-gate actors in Dorion + the Kingdoms (L_Dorion GateActor_Child5_1 Lunaskar / GateActor_Child4 Protean list NarunDungeons 19000). content.teleport_gate row {gate_name, MinLevel, MaxLevel, LevelNumber, TeleportCost}; "NarunDungeons" is one of 11 rows with NO named arrival point → the zone's own start point applies.
**Change floors:** between-floor travel = teleport-gate actors (teleport SKILLS are DISABLED in L_NarunTower — map_level_setting.is_teleport_skill=false ONLY here). Mechanically each floor is a UE streaming sublevel loaded via the phase-7 level-streaming RPCs: c2s `ServerUpdateLevelVisibility`/`ServerUpdateMultipleLevelsVisibility`; s2c `ClientUpdateLevelStreamingStatus`/`ClientUpdateMultipleLevelsStreamingStatus`/`ClientFlushLevelStreaming`/`ClientAckUpdateLevelVisibility` (MMOPlayerController_C). Per-gate floor-link values native → needs-capture.
**Start point:** floor 1 (Kat1), map_start_point LevelNumber 19000; Kat1 hosts [Quest] Nia (repeatable Narun Dust L50 / Stone L60 / Crystal L70 / Cube L80). **Per-floor conditions**: only the fan guide has them (monster theme, a minimum level on some floors, two special floors): local file `docs/research/local/guide-tables/_original/re-dungeons.md`, line 42; enforcement server-native → needs-capture. Narun materials [ITEMBASE]: Dust 379101000, Stone 379102000, Crystal 379103000, Cube 379104000 (all Kind 97).

## The clan boss and the loading window: what the windows read (static, 2026-12-23)

`UserInterface/Dungeon/Dungeon` on the clan socket:

| Sent | Read from the answer |
|---|---|
| `get-clan` with `self` `dungeon` and no clan, when the window opens | `clan.guild_status`, `clan.guild_boss` |
| `guild-boss` with `action` `open` (the leader) or `join` | the push `guild-boss`: `guild_status` **at the top level**, not in `clan` (this corrects 7-26) |
| `store` with `action` `buy`, `type` `guild_boss`, `only_price` `1`: sent by the leader's window when `guild_status` and `guild_boss` are both 0 | `price` (number), `currency` (text), `guild_boss` |

`guild_status` below 0 shows "Please wait", above 0 "Join", 0 "START (Grade n)" for the leader and "CLOSED (Grade n)" for others; n is the grade of the clan. `L_ClanBoss` holds one slot, a final boss with six monsters 96001 to 96006.

`kalebWidget(RegisteredUsers: array of BeaconRegisterEventUser, Difficality: EDungeonDifficulty, ZoneNamePacket: text)` opens `WD_DungeonLoading`: a card for each user with name, clan, level, class picture by race, rank icon (none at 0), and `Ready` when **`ZoneID` is 1**, `Loading...` when it is 0; it counts 60 seconds down. The text comes from `DT_DungeonLoadingInfoDB` by `ZoneNamePacket`; its only row is `L_KalebDungeon`, whose text names the steps of the dungeon: the Macebearer, the traps, the Hordemaster, the Ogre Siegebreaker, Kaleb's Servant, the Drooling Ogre, "Protect the Crystal of Balance at all cost", the monsters that open the gate to Kaleb's room, Kaleb.

## The Sevenfold gate: how a player asks to enter (static, 2026-12-23)

`UserInterface/Gate/WBP_SevenFoldGate` sends on the clan socket `event-action` with `event_name` `sevenfold` and `action` `travel_request`, at most once a second. It opens at the selected actor with the tag `BP_SevenFoldGateObje`. No other asset holds that event name besides the controller, which listens to it. Not known: where the gate and the monument stand (our level export holds only listed classes, and these are not among them), and how a hit on the monument reaches the server. Asked in `re-questions-blueprint.md`.
