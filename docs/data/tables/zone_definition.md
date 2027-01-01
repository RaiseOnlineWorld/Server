# `content.zone_definition` — zone definition = purpose of a zone server and its rules (spec section 8); one row per Rise main zone number; its levels are in zone_map

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14f |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (server_owned; seed file written in Step 4) |
| Rows | seed: 30 rows (section 7): 3 observed, 12 verified, 2 conflicting, 8 guessed with their Rise number, 5 provisional negative ids for real collisions |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK structs | `ZoneInfo : TableRowBase`, `ZoneNetWork`, `MMOEventRoom`, `NativeEVTRoomBase` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | columns | verified |
| pcap (TCP 0x35) | proxy captures Lunaskar (TCP 22000) and Death Valley (TCP 26000), Dorion capture | row values of 7000, 2000, 6000 | observed |
| Level actors | `ChatArea*_C."Zone Info"` and `.ZoneNetwork` of 34 levels | default rows | verified (as defaults) |
| Pak DataTables | DT_TeleportGateInfoDB.LevelNumber, DT_DungeonInfoDB.ZoneMainPort (14g) | zone numbers | verified |
| Enums | ZoneAbilityType, RoomType, EEVTRoomType, EDungeonType | values | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

`hdko_ref.zones` (zone number, type, level range, trade/talk/attack flags, war zone, init position): the same rule set as Rise ZoneInfo; confirms the column choice; no values taken.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | `m_nZoneNumber` | integer | Rise main zone number = UDP ZonePort of the zone server (zone-ids.md); channel n runs as main + n - 1 (7006 = "Dorion 7", 14h capture) and is not a row; negative = provisional id of a zone whose number is not proven | — | — | no | verified |  |
| `zone_name` | `ZoneName` | text | base zone name without channel suffix ("Dorion"); the server sends name + " " + channel number in 0x35 ("Dorion 1", "Dorion 7"); a room's server sends the name in one word + "-" + the zone number instead ("LandOfDespair-15000", "SnowWar-18501"; K409 (11), `world::room_name`) | — | — | no | guessed | suffix rule inferred from 3 captures (channel 1) and the 14h capture "Dorion 7" = 7006 |
| `zone_packet_name` | `ZoneNamePacket` | text | packet name of the zone (New_Dorion, Death_Valley); ChatArea.ZonePacketName | — | — | no | verified |  |
| `room_type` | `RoomType` | smallint | purpose: Event, PvP, PartyvsParty, ClanvsClan, Dungeon, None (MMOEventRoom.RoomType, PlayerInfoDb.PRoomType) | — | RoomType | no | verified |  |
| `event_room_type` | `EventRoomType` | smallint | event room type when the zone runs an event room (NativeEVTRoomBase.EventRoomType) | — | EEVTRoomType | yes | verified |  |
| `dungeon_type` | `DungeonType` | smallint | dungeon type (solo, group, clan, raid) when the zone is a dungeon | — | EDungeonType | yes | verified |  |
| `zone_type` | `m_zoneType` | smallint | ZoneInfo.m_zoneType | — | ZoneAbilityType | no | verified |  |
| `zone_flags` | `m_zoneFlags` | integer | ZoneInfo.m_zoneFlags: flag bit field (0 in every capture); bit meanings unresolved | — | — | no | verified |  |
| `tariff` | `m_byTariff` | smallint | ZoneInfo.m_byTariff: trade tax (10 in every capture) | unresolved | — | no | verified |  |
| `minimum_level` | `m_byMinLevel` | smallint | lowest character level allowed | — | — | no | verified |  |
| `maximum_level` | `m_byMaxLevel` | smallint | highest character level allowed | — | — | no | verified |  |
| `general_chat_id` | `m_GenaralChatID` | integer | general chat channel id (= zone_id in the captures) | — | — | no | verified |  |
| `trade_chat_id` | `m_TradeChatIDChatID` | integer | trade chat channel id | — | — | no | verified |  |
| `loyalty_source` | `m_LoyaltySource` | bigint | loyalty gained by the killer of a player (50 in Death Valley) | — | — | no | verified | int32 in Rise; bigint by N-16 (loyalty amount) |
| `loyalty_target` | `m_LoyaltyTarget` | bigint | loyalty change of the killed player (-50) | — | — | no | verified | int32 in Rise; bigint by N-16 |
| `is_pvp_coin_drop` | `m_PvpCoinDrop` | boolean | killed players drop coins | — | — | no | verified |  |
| `is_add_loyalty_monthly` | `bIsAddLoyaltyMonthly` | boolean | PvP loyalty also counts as monthly loyalty | — | — | no | verified |  |
| `is_trade_other_nation` | `ZF_TradeOtherNation` | boolean | trade with the other nation allowed | — | — | no | verified |  |
| `is_trade_same_nation` | `ZF_TradeSameNation` | boolean | trade with the own nation allowed | — | — | no | verified |  |
| `trade_player_merchant` | `ZF_TradePlayerMercant` | smallint | player merchant stall mode (byte, stored raw) | — | — | no | guessed | value 1 in every capture; other values not seen |
| `is_talk_other_nation` | `ZF_TalkOtherNation` | boolean | chat with the other nation allowed | — | — | no | verified |  |
| `is_talk_same_nation` | `ZF_TalkSameNation` | boolean | chat with the own nation allowed | — | — | no | verified |  |
| `is_attack_same_nation` | `ZF_AtackSameNation` | boolean | same-nation PvP allowed | — | — | no | verified |  |
| `is_attack_other_nation` | `ZF_AtackOtherNation` | boolean | cross-nation PvP allowed | — | — | no | verified |  |
| `is_war_zone` | `ZF_WarZone` | boolean | war zone | — | — | no | verified |  |
| `is_friendly_npc` | `ZF_FriendlyNpc` | boolean | NPCs friendly to both nations | — | — | no | verified |  |
| `is_clan_update` | `ZF_ClanUpdate` | boolean | clan management allowed | — | — | no | verified |  |
| `is_blink_enabled` | `ZF_BlinkEnabled` | boolean | spawn protection blink after entry/respawn | — | — | no | verified |  |
| `is_player_kill_zone` | `ZF_PkZone` | boolean | player kill zone | — | — | no | verified |  |
| `is_player_kill_event_zone` | `ZF_PkEventZone` | boolean | PK event zone | — | — | no | verified |  |
| `is_event_zone` | `ZF_EventZone` | boolean | event zone | — | — | no | verified |  |
| `is_block_pawn` | `ZF_BlockPawn` | boolean | players block each other | — | — | no | verified |  |
| `main_zone_id` | `MainZoneNumber` | integer | ZoneNetWork.MainZoneNumber (-1 in the levels) | — | — | yes | guessed | meaning (zone this one belongs to) inferred from the name; -1 is stored as in the source |
| `maximum_users` | `MaxUser` | integer | ZoneNetWork.MaxUser: players per zone server (1000 in all level defaults) | — | — | no | verified |  |
| `maximum_logins` | `MaxLogin` | integer | ZoneNetWork.MaxLogin | — | — | yes | guessed | meaning not traced |
| `premium_users_percent` | `PremUsersPercent` | integer | ZoneNetWork.PremUsersPercent (100) | percent_x1 | — | no | guessed | meaning (share reserved for premium users) inferred from the name |
| `zone_load` | `IsZoneLoad` | integer | ZoneNetWork.IsZoneLoad (1); int32 in Rise, so not a boolean (N-11) | — | — | no | guessed | meaning not traced |
| `row_status` | — | text | status of this row: observed (wire), verified (two client sources agree), guessed (level default only or provisional id) | — | — | no | verified | server: new |
| `row_basis` | — | text | evidence for the row (capture, sources) | — | — | no | verified | server: new |

### 2a. Guessed columns

- `zone_name`: suffix rule inferred from 3 captures (channel 1) and the 14h capture "Dorion 7" = 7006
- `trade_player_merchant`: value 1 in every capture; other values not seen
- `main_zone_id`: meaning (zone this one belongs to) inferred from the name; -1 is stored as in the source
- `maximum_logins`: meaning not traced
- `premium_users_percent`: meaning (share reserved for premium users) inferred from the name
- `zone_load`: meaning not traced

### 2b. Source columns not imported

| Source column / path | Reason |
|---|---|
| `ZoneNetWork.ZoneIP, ZoneNetWork.ZonePort` | deployment values: config (R-ARCH-9); ZonePort equals zone_id in Rise |
| `ZoneNetWork.KanalID, ZoneNetworkChannel` | channel = run-time instance (main + n - 1); channel rules in zone_channel_rule |
| `ZoneNetWorkOnlineServer.TotalUser` | run-time counter |
| `ZonePlayerCounter, ZonePlayerCounterData` | run-time counters per nation and class |
| `ChatArea.AreaName, ChatArea level bounds, MinimapSize/Location, CullDistanceValue, ZoneExtent` | level presentation / client view; AreaName equals the level ZoneName default |
| `MMOEventRoom run-time fields (scores, teams, gifts)` | event state, group 14h |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `zone_definition_pkey` | (zone_id) | Rise zone number; unique by definition |
| Referenced by | `game.character.zone_id (14a), quest_required_zone (14d), zone_bonus (14e), rank_reward (14e), 14h events, zone_channel_rule, zone_requirement` | zone_id |  |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No NPC data per zone (K62) | zones hold rules only; NPC placements are spawns (14h) referencing npc_id | data / SDK |
| 2 | One row = one Rise main zone number = one purpose | the number is the zone server port and identifies a purpose, not a map (zone-ids.md); the levels are in content.zone_map (6000 has three candidates); channels are main + n - 1 and are run-time instances (spec section 8) | data / SDK |
| 3 | No port column | ports come from config (R-ARCH-9). Observed fact for the config: Rise uses ZonePort = zone number (TCP = +20000) | data / SDK |
| 4 | Death rules | Rise has no death-rule field in ZoneInfo: respawn uses start points (map_start_point), the level settings (IsAlwaysSpawnTown, IsResetPosition) and PlayerInfoDb.OldZone; no invented column | data / SDK |
| 5 | Default events | owned by 14h: their event table references zone_definition.zone_id | data / SDK |
| 6 | Nation limits | Rise expresses them as the ZF_* trade/talk/attack flags, start point nations and safe areas; no separate column | data / SDK |
| 7 | Seed values | wire values for 7000/2000/6000; level defaults for the others with row_status guessed; MaxUser 1000 is the Rise value, our channel split (K34, 300-500) is config | data / SDK |
| 8 | Provisional ids only for real collisions | unique level numbers stay as they are (guessed); a negative id is used only where Rise gives one number to two zones or two numbers to one zone. A negative zone is not servable: 0x35 zoneNumber and the channel rule main + n - 1 need the real number, so the server refuses to open it. Replacing a provisional id is a migration (insert the real row, move every referencing row of the other groups, delete the provisional row, one transaction): foreign keys are ON DELETE RESTRICT without ON UPDATE CASCADE, so a plain update is blocked | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Haddar is 3000 (observed, K190), Hagard 4000 (verified: client gate table and PlayerTown points). Are Hagard's rules Haddar's? Served so, guessed (K219) | – | observe 0x35 in Hagard |
| 5 | The ChatArea Zone Info of a level is not what the server sends: for Haddar it says player kill zone, attack the other nation, loyalty 50 / −50 and levels 1–83, the wire says none of them and 59–85. Protean (1000) has the same Zone Info values and no capture: its fight of the nations may be wrong too | PvP in Protean | observe 0x35 in Protean |
| 2 | Zone numbers of the second channel (7000 again or another number)? | channels (Phase 2) | capture in channel 2 |
| 3 | 7500 (quest NeedZones, 14d) and QUEST ZoneBaseNum 0 | quest zone binding | observation; 14d |
| 4 | m_zoneFlags bits, tariff unit | trade (Phase 4) | client code |

## 6. Verification

- **No import:** server-owned; the import never touches the table.
- **Seed check:** zone_id 6000: zone_name "Death Valley" (sent as "Death Valley 1"), is_attack_other_nation true, is_player_kill_zone true, is_blink_enabled false, loyalty_source 50, loyalty_target -50 (wire).
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.

## 7. Seed list

| zone_id | zone_name (base) | zone_packet_name | Levels (content.zone_map, level_selection) | row_status | Evidence |
|---|---|---|---|---|---|
| 7000 | Dorion | New_Dorion | L_Dorion (only) | observed | wire 0x35, NMT_Welcome; gate table; level |
| 2000 | Lunaskar Kingdom | Map_Luferson | L_LunaskarKingdom (default, observed: gate request), L_LunaskarKingdomNew (candidate) | observed | wire at TCP 22000; gate table; level |
| 6000 | Death Valley | Death_Valley | L_IsleOfConquest_Revize (default, observed: gate request), L_DeathValleyClassic, ArdenValley/L_65LVLMap (candidate; rotation possible) | observed | wire at TCP 26000; gate table; levels; RANK_REWARDS |
| 1000 | Protean Kingdom | Map_Elmorad | REMAKE/L_ProteanKingdomNew (default since content 0171, observed: NMT_Welcome 2026-12-22 and 2026-12-25), L_ProteanKingdom (candidate) | observed | wire 0x35 of channel 3 (zone 1002, TCP 21002, official recording 2026-12-25, client 17.0.1): levels 1 to 85, no attack on the other nation, no PK zone (content 0940; the old level's Zone Info had 83, attack and PK on); gate table; level; QUEST |
| 5000 | Narungard | Narungard_Map | L_Narungard (only) | verified | gate table; level; maximum level 85 from the gate table (guessed), migration 0301 |
| 19000 | Narun Tower | AbysAna | L_NarunTower (+ Kat1..20 sublevels) (only) | verified | gate table; level; QUEST |
| 3500 | Arden Valley | L_ArdenValley | L_ArdenValley (only) | verified | gate table; level ZoneInfo; levels 50 to 65 from the gate table (guessed), migration 0302 |
| 7500 | Sevenfold | L_SevenFold | L_SevenFold (only) | verified | all 47 spawner slots ZoneID 7500; quest NeedZones (14d); its ZoneNetwork says port 4500 (stale); prepared and closed (Phase 5 T5b, migration 0304) |
| 8000 | Clan Boss | clan_boss | L_ClanBoss (only) | verified | DungeonsInfoDT; level |
| 9000 | Kaleb's Dungeon | Kaleb_Dungeon | L_KalebDungeon (only) | verified | DungeonsInfoDT; level |
| 8500 | Svaland | Svaland | L_Svaland (only) | verified | DungeonsInfoDT; level |
| 2500 | Titan's Arena | L_ClanBoss_5v5 | L_ClanBoss_5v5 (only) | verified | DungeonsInfoDT; level |
| 16500 | Arachne's Den | L_LavaDungeon | L_LavaDungeon (only) | verified | DungeonsInfoDT; level ZoneInfo |
| 17500 | Abandoners Cave | L_AbondenersCaveDungeon | L_AbondenersCaveDungeon (only) | verified | DungeonsInfoDT; level ZoneInfo |
| 17000 | Darkness Cavern | Swamp Dungeon | L_SwampDungeon (only) | verified | DungeonsInfoDT; level ZoneInfo |
| 3000 | Haddar Lighlands | Eslant_Karuss | L_HaddarLighlands (only) | observed | wire 0x35 at TCP 23000 (official session 2026-12-12, frame 29623); gate table; town points; migration 0110 |
| 4000 | Hagard Castle | Eslant_Human | L_HagardCastle (default), L_HagardCastleNew (candidate) | guessed (its number is verified) | number: client gate table and PlayerTown LevelNumber; the level's ZoneInfo says 3000; name and rules guessed, the rules as observed in Haddar; migration 0110 |
| 10000 | Crystal Fortress | Crystal_Fortress | L_CrystalFortress (only) | guessed | level ZoneInfo (its ZoneNetwork says 8000) |
| 11000 | Mount Race | Mount_Run | L_MountRace (only) | guessed | level ZoneInfo |
| 12000 | Chateau Of Malignant | Chateau_Of_Malignant | L_InfernoTemple (only) | guessed | level |
| 13000 | PartyArena | Pvp_BigArena_Party | L_8v8Arena (only) | guessed | level |
| 5500 | Exile Island | Jail_Island | L_JailIsland (only) | guessed | level ZoneInfo; prepared and closed (Phase 5 T5b, migration 0303) |
| 16000 | MonsterStone3 | Bdv_Zone3 | none since K316 (its L_SoloDungeon went to 15000, content 0550) | guessed | level |
| 18000 | DeathMatch | DeathMatch | L_DeathMatch (only; L_SnowBall moved to 18501, content 0553) | guessed | levels; DeathMatch MapPort 18000 (14h) |
| 18501 | SnowWar | SnowWar | L_SnowBall (only; observed: NMT_Welcome 2026-12-25, content 0940) | guessed (its number is observed) | K349, content 0553: the official Snowball War room is zone 18501 "SnowWar" on channel 6 (wire 2026-12-25: `TeleportUserSucces` and `SetZoneName` "SnowWar-18501", `docs/phase-9/re-p9-snowball-event.md`); the other values are zone 18000's copy |
| 15000 | Land of Despair | Bdv_MapV001 | L_SoloDungeon (only), observed (NMT_Welcome of the official recording 2026-12-26; K316's guess of content 0550 holds; content 0940) | observed | DungeonsInfoDT; wire 0x35 at TCP 35000 (official recording 2026-12-26, "LandOfDespair-15000"): levels 1 to 85, chat ids 0, war zone, PK zone, talk with the own nation, no trade with it, no player merchant (content 0940); the room and network values are not on the wire |
| 15500 | Dragon's Lair | Dungeon_Final | L_ClanDungeon (only), guessed and flagged (K316, content 0550) | guessed | DungeonsInfoDT 15500; the values of the provisional zone -5; the level until the RE peer names the shared group host (P9-340) |
| -1 | Blood Valley | blood_Valley_Rain_2 | L_BloodValley (only) | guessed | level says 8000 = Clan Boss |
| -2 | Mage Tournament | Mage_tournement_map | L_MageTournement (only) | guessed | level says 8500 = Svaland |
| -3 | Dark Valley War | — | none found | guessed | gate table says 17000 = Darkness Cavern |
| -4 | Castle Defence War | Narungard_Map | L_CastleDefenceWar (only) | guessed | level is a copy of Narungard (5000) |
| -5 | Dragon's Lair | Dungeon_Final | none since K316 (its L_ClanDungeon went to 15500, content 0550) | guessed | DungeonsInfoDT 15500, level says 9000 = Kaleb |

Rule values per row (flags, levels, loyalty) come from the wire for 7000/2000/6000 and from the level `Zone Info` defaults otherwise.
