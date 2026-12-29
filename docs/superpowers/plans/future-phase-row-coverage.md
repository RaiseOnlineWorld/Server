# Future phase row coverage (phases 5 to 8): coverage scan 2026-12-21

Phase 4 found that 91 of its 151 matrix rows had no task in its plan. Whole systems (crafting, the player helper, character services) were tagged phase 4 in the catalog but never planned (K206). This scan checks phases 5 to 8 the same way. The goal is that every future phase plan starts with a task for every row it owns (K112: every catalog record has an owning phase and is implemented and tested by that phase's gate).

The catalog is not changed here. The phase proposals below are for the user to decide.

## Method

- **Rows.** Every message record of `catalog/` (TCP sub-opcodes, UDP RPCs, NMT, HTTP, Socket.IO) whose `phase` is 5, 6, 7 or 8. They were read from the catalog at commit `4eb25e06`. The counts equal the totals of `docs/protocol/implementation-matrix.md` (5: 39, 6: 171, 7: 123, 8: 376), so the matrix is not stale. The 10 NFT rows still tagged phase 4 are counted under phase 8 because K206 (4) moves them there; Phase 4 Task 35 re-tags them. No HTTP or NMT record belongs to phases 5 to 7.
- **Systems.** Each row belongs to exactly one system. The system is decided from the record name, the catalog `source` note and the RE notes `docs/phase-5/re-quests.md`, `docs/phase-6/re-*.md`, `docs/phase-7/re-*.md` and `docs/phase-8/re-gm.md`. Where only the record name gives the meaning, the Notes column says so.
- **Covered.** A system counts as covered only if the roadmap section of that phase (`docs/superpowers/plans/2026-12-06-roadmap.md`) names it as work of the phase. The roadmap line is quoted. A sub-feature of a named system that the roadmap does not name (the party finder, the random quest pool) is counted as **NOT IN THE ROADMAP**, so that the phase plan gives it a task of its own.
- **Gap rows.** These are the open rows that name phases 5 to 8 in `docs/phase-1/gap-list.md` (the authoritative rows), `docs/phase-3/gap-list.md` and `docs/phase-4/residual-triage.md`. A gap row that names a system without catalog rows is listed under "Systems named only by gap rows".
- **`none / stub`** is the `impl` state of the rows on the scan date. No row of phases 5 to 8 is `implemented`.

## Summary

| Phase | Rows | Systems | Covered by the roadmap (systems / rows) | NOT IN THE ROADMAP (systems / rows) |
| --- | ---: | ---: | --- | --- |
| 5 | 39 | 5 | 1 / 13 | 4 / 26 |
| 6 | 171 | 11 | 5 / 144 | 6 / 27 |
| 7 | 123 | 15 | 3 / 44 | 12 / 79 |
| 8 | 386 (376 tagged 8 + 10 NFT rows tagged 4, K206 (4)) | 15 | 0 / 0 | 15 / 386 |
| **All** | **719** | **46** | **9 / 201** | **37 / 518** |

## Phase 5 — Quest (39 rows)

**Since this scan (Phase 5 Task 1, 2026-12-22): 46 rows.** Out: Collection Race Plus, 10 rows to phase 7 (K214 (4)), its `NPC_C` copies and that of `SendClinetUpdateQuestTask` to phase 8 (K207). In: the party core, 13 rows from phase 6 (K214 (3)); the level streaming of Narun Tower, 6 rows from phase 7 (K219 (2)); the rune socket, 3 rows (K210 (2)); the skill transfer, 2 rows (K209); `Server_PossesObject` (K218). The sections of phases 5 to 7 below show the older state.

Roadmap: "Purpose: Luau quests and NPC dialogs (event-id model), hot reload." Only the core quest records are named. Three quest-like tracks and the GM quest call are not.

| System | Rows | none / stub | Roadmap line | Notes |
| --- | ---: | --- | --- | --- |
| Quests: give, accept, task progress, turn-in, completed list, quest-slot teleport | 13 | 11 / 2 | Covered: "Purpose: Luau quests and NPC dialogs (event-id model), hot reload." | `docs/phase-5/re-quests.md`; G-P1-25 (server time zone, daily quest resets). |
| Collection Race Plus (collection tasks: fish, gather, task; party count) | 17 | 17 / 0 | **NOT IN THE ROADMAP** | A separate quest-like track with its own accept, complete and progress records; the roadmap names only quests and NPC dialogs. |
| Random dynamic quests (the quest spin) | 5 | 5 / 0 | **NOT IN THE ROADMAP (quests are named, the random quest pool is not)** | The test RPC `TestRandomizeQuestPool` is parked in phase 8 (see the phase-8 review list). |
| Skill quests (skill-unlock quests, opened skill list) | 3 | 2 / 1 | **NOT IN THE ROADMAP (quests are named, the skill-unlock quest is not)** | `ClinetRecvSkillOpen` is a Phase 1 stub (K115) sent empty. |
| GM quest operation | 1 | 1 / 0 | **NOT IN THE ROADMAP** | GM panel request; see also the phase-8 GM groups. |
| **Total** | **39** | | | |

**Record ids per system** (`MPC.` = `rpc:ModularPlayerCharacter_C.`, `PC.` = `rpc:MMOPlayerController_C.`, `PS.` = `rpc:MMOPlayerState_C.`, `SSC.` = `rpc:SocialSystemComponent_C.`, `NPC_C.` = `rpc:NPC_C.`; other UDP classes keep `rpc:` off):

- **Quests** (13): `MPC.AcceptQuest`, `MPC.ClinetCoplateAcceptQuest`, `MPC.ClinetGiveQuest`, `MPC.ClinetNewAcceptQuest`, `MPC.ClinetUpdateAcceptedQuest`, `MPC.GetServerQuest`, `MPC.SendClinetUpdateQuestTask`, `MPC.ServerGiveQuest`, `MPC.Server_TeleportQuestSlot`, `MPC.TurnInQuest`, `MPC.UpdateAcceptedCompletedQuests`, `MPC.UpdateCompletedQuestInfo`, `NPC_C.SendClinetUpdateQuestTask`
- **Collection Race Plus** (17): `MPC.SendClinetCollectionRacePlusAcceptResult`, `MPC.SendClinetCollectionRacePlusCompleteResult`, `MPC.SendClinetCollectionRacePlusPartyCountChange`, `MPC.SendClinetUpdateCollectionRacePlusAll`, `MPC.SendClinetUpdateCollectionRacePlusFish`, `MPC.SendClinetUpdateCollectionRacePlusGather`, `MPC.SendClinetUpdateCollectionRacePlusTask`, `NPC_C.SendClinetCollectionRacePlusAcceptResult`, `NPC_C.SendClinetCollectionRacePlusCompleteResult`, `NPC_C.SendClinetCollectionRacePlusPartyCountChange`, `NPC_C.SendClinetUpdateCollectionRacePlusAll`, `NPC_C.SendClinetUpdateCollectionRacePlusFish`, `NPC_C.SendClinetUpdateCollectionRacePlusGather`, `NPC_C.SendClinetUpdateCollectionRacePlusTask`, `PC.Server_CollectionRacePlusAcceptRequest`, `PC.Server_CollectionRacePlusComplete`, `PC.Server_CollectionRacePlusGetStatusAll`
- **Random dynamic quests** (5): `MPC.RandomizeQuestAccept_Client`, `PC.Client_CanSpinRandomDynamicQuestStatus`, `PC.Client_GetRandomDynamicQuestRequest`, `PC.Server_CanSpinRandomDynamicQuest`, `PC.Server_GetRandomDynamicQuest`
- **Skill quests** (3): `MPC.ClinetRecvSkillOpen`, `PC.NativeServerPlayerSkillQuest`, `PC.OpenClinetPlayerSkillQuest`
- **GM quest operation** (1): `SSC.Server_GmQuestOperation`

### Systems named only by gap rows

| System | Gap rows | Roadmap line |
| --- | --- | --- |
| Server time zone and daily resets (quests, calendars, event hours) | G-P1-25 (phase 5 by K114) | **NOT IN THE ROADMAP** |

## Phase 6 — Social (171 rows)

Roadmap: "Purpose: Party, clan, friends, mail, auction/market." "Scope: the real functions of the clan, auction and luckydraw Socket.IO services." The five named systems hold 144 of the 171 rows. Mail is named but has no catalog record (see below).

| System | Rows | none / stub | Roadmap line | Notes |
| --- | ---: | --- | --- | --- |
| Party: invite, accept, leave, kick, leader, target, party frame, member updates, party chat, party skill depot, loot notices, GM party summon | 32 | 32 / 0 | Covered: "Purpose: Party, clan, friends, mail, auction/market." | `docs/phase-6/re-party.md`; G-P6-09, G-P3-32, G-P3-121, G-P3-126. The meanings of `ClinetroomTargetMaster`, `ClinetSendGameMasterParty` and `Client_UpdateAcceptedListTarget` come from their names only. |
| Party finder (seeking-party list and requests) | 7 | 7 / 0 | **NOT IN THE ROADMAP (party is named, the party finder is not)** | `re-party.md`. |
| Party DPS meter | 6 | 6 / 0 | **NOT IN THE ROADMAP** |  |
| Clan: create, invite, leave, kick, leader and assistant, grade, notice, name change, donation, bonuses, crystal class, member info, clan Socket.IO service | 43 | 36 / 7 | Covered: "Purpose: Party, clan, ..." and "Scope: the real functions of the clan, auction and luckydraw Socket.IO services." | `docs/phase-6/re-clan.md`; G-P6-05, G-P6-06, G-P6-07, G-P6-09 (clan and alliance chat). |
| Friends and online status | 11 | 11 / 0 | Covered: "Purpose: Party, clan, friends, ..." | `docs/phase-6/re-friends.md` finds no friends window in the client, while these 11 records exist on `SocialSystemComponent_C` and `MMOPlayerState_C`: the Phase 6 plan must resolve this first. G-P6-06 (friend list storage). |
| Player stall (Pazar), offline stall and merchant state | 39 | 39 / 0 | Covered: "Purpose: ... auction/market." | `docs/phase-6/re-market.md`; G-P6-06 (`PazarBackupDb`). |
| Auction house (zone RPCs and the `chat_auction` Socket.IO pazar events) | 19 | 16 / 3 | Covered: "Purpose: ... auction/market." and the Scope line | `re-market.md`. |
| Player ranking, race rank, king title, rank reset | 7 | 7 / 0 | **NOT IN THE ROADMAP** | K132 Q1 keeps rankings in Phase 7 (see the phase proposals). G-P4-27 (titles) and G-P7-10 (king titles) are phase-7 gap rows. |
| Action points and the scheduled battle and action point resets | 2 | 2 / 0 | **NOT IN THE ROADMAP** | G-P3-102, G-P3-103. |
| In-game travel window (server list) | 2 | 2 / 0 | **NOT IN THE ROADMAP (decided by K121 U-6, not in the roadmap text)** | G-P6-10. |
| Chat extras: chat-channel join (General/Trade), `who` answer, PM report | 3 | 3 / 0 | **NOT IN THE ROADMAP** | Chat itself was Phase 2; these three rows were parked in phase 6 by the Phase 2 triage (K121 U-1). |
| **Total** | **171** | | | |

**Record ids per system** (`MPC.` = `rpc:ModularPlayerCharacter_C.`, `PC.` = `rpc:MMOPlayerController_C.`, `PS.` = `rpc:MMOPlayerState_C.`, `SSC.` = `rpc:SocialSystemComponent_C.`, `NPC_C.` = `rpc:NPC_C.`; other UDP classes keep `rpc:` off):

- **Party** (32): `MPC.ClientPartyListTarget`, `MPC.Client_UpdateAcceptedListTarget`, `MPC.LootNotificationMultiCast`, `MPC.PartyLootNotification`, `MPC.ServerPartyListTarget`, `PC.autoParty`, `PS.Client_SyncAllPartySkillDepot`, `PS.Client_SyncPartySkillDepot`, `PS.ClinetRemovePartFrame`, `PS.ClinetSendGameMasterParty`, `PS.ClinetSendInsertPartFrame`, `PS.ClinetSendPartFrame`, `PS.ClinetStatePartyInvite`, `PS.ClinetroomTargetMaster`, `SSC.ClinetPartyInviteUI`, `SSC.Server_ExecutePartyCommand`, `SSC.Server_GmSummonParty`, `SSC.Server_PartyLeaderGetRoll`, `tcp:0x08:party_member_equip_duration`, `tcp:0x08:party_member_remove_skill`, `tcp:0x08:party_member_weapon_durations`, `tcp:0x27:chat_party_message`, `tcp:0x27:party_change_leader`, `tcp:0x27:party_disband`, `tcp:0x27:party_invite`, `tcp:0x27:party_invite_accept`, `tcp:0x27:party_invite_decline`, `tcp:0x27:party_kick_member`, `tcp:0x27:party_leave`, `tcp:0x27:party_membership_set`, `tcp:0x27:party_set_target`, `tcp:0x27:party_target_set`
- **Party finder** (7): `PS.ClinetSendSeekingPartyStatusUpdate`, `PS.ServerChangeSeekParty`, `SSC.Client_SeekPartyCanYouAddMeRequest`, `SSC.Server_RefreshSeekingPartyByFilter`, `SSC.Server_RemoveSeekingParty`, `SSC.Server_SeekPartyCanYouAddMeRequest`, `tcp:0x27:party_seeking_set`
- **Party DPS meter** (6): `MPC.Server_GetPartyDPSMetrics`, `MPC.Server_ResetPartyDPSMetrics`, `NPC_C.Server_GetPartyDPSMetrics`, `NPC_C.Server_ResetPartyDPSMetrics`, `PC.Server_UpdateDPSMeterRequest`, `PS.Client_SyncDPSMeter`
- **Clan** (43): `MPC.Client_ClanGradeUpdate`, `MPC.Client_ClanInvite`, `MPC.Client_UpdateClanBonusses`, `MPC.ClinetPlayerClanDoneteNP`, `MPC.Server_ClanInviteAccepted`, `MPC.Server_ClanInviteRejected`, `MPC.Server_ClanMemberRemoved`, `MPC.Server_InviteClanMember`, `MPC.SetFiveClanCrystalClass`, `NPC_C.Client_ClanGradeUpdate`, `NPC_C.Client_UpdateClanBonusses`, `NPC_C.ClinetPlayerClanDoneteNP`, `NPC_C.SetFiveClanCrystalClass`, `PS.ClinetClanInvite`, `PS.ClinetClanMessagePM`, `PS.ServerStatePartyInviteClan`, `SSC.Client_ClanNameChangeInfo`, `SSC.Client_ClanNameChangeResult`, `SSC.Client_UpdateClanNotice`, `SSC.Client_UpdateClanNoticeError`, `SSC.ClinetGetGuildMemberInfo`, `SSC.ClinetGuiInviteUI`, `SSC.ServerGetGuildMemberInfo`, `SSC.Server_ClanNameChangeRequest`, `SSC.Server_UpdateClanNotice`, `socketio:clan.c2s.buffs`, `socketio:clan.c2s.get_members`, `socketio:clan.c2s.get_server`, `socketio:clan.s2c.buffs_reply`, `socketio:clan.s2c.handshake_login`, `socketio:clan.s2c.members_reply`, `socketio:clan.s2c.server_info`, `tcp:0x27:clan_change_leader`, `tcp:0x27:clan_create`, `tcp:0x27:clan_disband`, `tcp:0x27:clan_donate_np`, `tcp:0x27:clan_invite`, `tcp:0x27:clan_invite_accept`, `tcp:0x27:clan_invite_decline`, `tcp:0x27:clan_kick_member`, `tcp:0x27:clan_leave`, `tcp:0x27:clan_membership_set`, `tcp:0x27:clan_set_assistant`
- **Friends and online status** (11): `PS.ClinetSendUserStatusUpdate`, `SSC.Client_FriendAddRequest`, `SSC.Client_FriendAddRequestCall`, `SSC.Client_FriendRequestSendStatus`, `SSC.Client_UpdateFriendList`, `SSC.Server_FriendAddRequest`, `SSC.Server_InsertFriendVerification`, `SSC.Server_RefreshFriendListRequest`, `SSC.Server_RemoveFriend`, `SSC.Server_SetStatus`, `SSC.Server_isOnline`
- **Player stall** (39): `MPC.AskServerIfPazarCreationAllowed`, `MPC.ClientNativeNewOfflineShopItem`, `MPC.ClientNativeOfflineShopInventorty`, `MPC.ClientPazarCreationNotAllowed`, `MPC.ClinetPazarItemRecv`, `MPC.ClinetPazarSatinAlNativeFailed`, `MPC.ClinetPazarSatinAlNativeSuccesItem`, `MPC.CloseMerhantBakan`, `MPC.CloseMerhantKuran`, `MPC.GetPazarOflineServer`, `MPC.GetPazarPlayerServer`, `MPC.MultiCastPazarPreview`, `MPC.PazarItemCekilldi`, `MPC.PazarItemlerBitti`, `MPC.PazarItemlerBittiSatinAlan`, `MPC.PazarKurmaFailed`, `MPC.PazaraBakiyor`, `MPC.PazatKurmaInvYenileme`, `MPC.ServerBuyPazarKurNative`, `MPC.ServerGetOfflineInventorySlotItem`, `MPC.ServerGetPazarItem`, `MPC.ServerGetofflineinventory`, `MPC.ServerPazarKurNative`, `MPC.ServerPazarKurNativeV2`, `MPC.ServerPazarSatinAlNative`, `MPC.SetPazarPlayerClinet`, `MerchantProxyLite_C.UpdatePazarPreview`, `NPC_C.ClientNativeNewOfflineShopItem`, `NPC_C.ClientNativeOfflineShopInventorty`, `NPC_C.ClinetPazarSatinAlNativeFailed`, `NPC_C.ClinetPazarSatinAlNativeSuccesItem`, `NPC_C.ServerBuyPazarKurNative`, `NPC_C.ServerGetOfflineInventorySlotItem`, `NPC_C.ServerGetofflineinventory`, `NPC_C.ServerPazarKurNative`, `NPC_C.ServerPazarKurNativeV2`, `NPC_C.ServerPazarSatinAlNative`, `SSC.ServerOflinePazarClose`, `tcp:0x84:actor_merchant_state_update`
- **Auction house** (19): `MPC.AuctionHouse_Buy_Items`, `MPC.AuctionHouse_Give_Items`, `MPC.AuctionHouse_Remove_BuyPazar_Items`, `MPC.AuctionHouse_Remove_Items`, `MPC.ClientReceiveAuctionMyOrders`, `MPC.ClientRefreshAuctionHouse`, `MPC.MultiCastAHPazar`, `MPC.NotifyAuctionHouseUser`, `MPC.ServerGetAuctionMyOrders`, `NPC_C.AuctionHouse_Buy_Items`, `NPC_C.AuctionHouse_Give_Items`, `NPC_C.AuctionHouse_Remove_BuyPazar_Items`, `NPC_C.AuctionHouse_Remove_Items`, `NPC_C.ClientReceiveAuctionMyOrders`, `NPC_C.ClientRefreshAuctionHouse`, `NPC_C.ServerGetAuctionMyOrders`, `socketio:chat_auction.c2s.pazar_items`, `socketio:chat_auction.c2s.pazar_message`, `socketio:chat_auction.s2c.pazar_message_reply`
- **Player ranking, race rank, king title, rank reset** (7): `PC.Client_GetPlayerRanking`, `PC.Server_GetPlayerRanking`, `PS.ClientUpdateRaceRank`, `PS.Client_KingTitleChange`, `SSC.ClinetGetPlayerRank`, `SSC.ServerGetPlayerRank`, `SSC.Server_RankReset`
- **Action points and the scheduled battle and action point resets** (2): `MPC.Client_ResetPointCallback`, `MPC.SendClientActionPointsChange`
- **In-game travel window** (2): `SSC.Client_GetServerList`, `SSC.Server_GetServerList`
- **Chat extras** (3): `MPC.ChatWhoResponse`, `SSC.ReportPMChat`, `SSC.Server_JoinChannelID`

### Systems named only by gap rows

| System | Gap rows | Roadmap line |
| --- | --- | --- |
| Mail | none; **no catalog record** (no mail RPC, TCP sub-opcode or Socket.IO event) | Covered: "Purpose: ... mail ..." The Phase 6 plan must first establish, by RE, whether the client has a mail system and how it travels. |
| Moderation: GM punishments beyond kick, notice and teleport; `VerifyRank` and the punishment values of the login burst | G-P1-24 (phase 6 by K114) | **NOT IN THE ROADMAP** (the punishment records are phase 8, see the review list) |
| Whispers (the s2c whisper shape) | G-P2-30 | **NOT IN THE ROADMAP** |
| Party, clan and alliance chat delivery and same-channel placement | G-P6-09 | Party and clan are covered; **alliance is NOT IN THE ROADMAP** and has no catalog record |
| Chat socket binding by session (the K128 interim rule by address) | G-P6-08 (production blocker) | **NOT IN THE ROADMAP** |
| Persistent social data (friend list, clan, offline stall backup, title bonuses) | G-P6-06 | Covered through friends, clan and market |
| Clan `handshake_login` struct and the `create-clan` event | G-P6-05, G-P6-07 | Covered: clan |

## Phase 7 — Event (123 rows)

Roadmap: "EventModules ...", "Scheduler", "Dungeon and PvP instances", "Teleport to the event ZonePort (K12)". The exit says that the selected events are set in the phase plan. Every concrete event and reward system below is therefore unnamed: duel, castle war, death match, daily rewards, bingo, spin board, lucky draw and bonus events.

| System | Rows | none / stub | Roadmap line | Notes |
| --- | ---: | --- | --- | --- |
| Event framework: event rooms, register and unregister (TCP 0x37), start notify, status map, pause and resume, score, team notifier, rewards and gift widgets, world-object triggers | 26 | 24 / 2 | Covered: "EventModules: more than one event at the same time in the same instance (K15)", "Scheduler", "Teleport to the event ZonePort (K12)" | `docs/phase-7/re-events.md`; G-P3-40. `FireTheLight`, `ClientZehirNotify`, `UpdateSwampBigMap` and `reducePlayerHak` are event-specific notices named only by the dump. |
| PvP instances: squad matchmaking (TCP 0x41), arena team id, PvP waiting and escape, PvP refund, party tournament | 10 | 10 / 0 | Covered: "Dungeon and PvP instances" | `re-events.md`. |
| Dungeons: remaining entries, group dungeon pool, reset, reset item, dungeon map registration | 8 | 8 / 0 | Covered: "Dungeon and PvP instances" | `docs/phase-7/re-dungeons.md`. |
| Level streaming (the Narun Tower sublevels) | 6 | 6 / 0 | **NOT IN THE ROADMAP (dungeons are named, level streaming is not)** | Six stock `PlayerController` RPCs; only `L_NarunTower` has streaming sublevels. |
| Command-mode duel (1v1 PvP with the PvP trade handshake) | 14 | 14 / 0 | **NOT IN THE ROADMAP** | `docs/phase-7/re-pvp.md`; G-P4-79 (trade refused for a duel partner). |
| Castle Defence War | 3 | 3 / 0 | **NOT IN THE ROADMAP** | `re-pvp.md`; G-P3-34 (special skill area). |
| Death match (init, reset, leaderboard, player notices) | 6 | 6 / 0 | **NOT IN THE ROADMAP** | `Client_AtanPlayerNotify` and `playerAt` are grouped here by their names only. |
| Team votes: surrender and AFK | 7 | 7 / 0 | **NOT IN THE ROADMAP** |  |
| Scripted boss turns (`npc_agree_mode`) | 5 | 5 / 0 | **NOT IN THE ROADMAP** | K140 U-1; G-P3-50. |
| Anger gauge | 1 | 1 / 0 | **NOT IN THE ROADMAP** | K132 Q1 (with the rankings and wars in Phase 7). |
| Daily rewards: daily sign-in, sequential rewards, seven-fold | 5 | 5 / 0 | **NOT IN THE ROADMAP** | `docs/phase-7/re-daily.md`; G-P7-10. |
| Bingo | 4 | 4 / 0 | **NOT IN THE ROADMAP** | `re-daily.md`. |
| Spin board | 4 | 4 / 0 | **NOT IN THE ROADMAP** | `re-daily.md`. |
| Lucky draw (zone RPCs and the `subevent` Socket.IO service) | 21 | 10 / 11 | **NOT IN THE ROADMAP in the Phase 7 section; the Phase 6 "Scope" line names the luckydraw Socket.IO service** | `re-daily.md`. See the phase proposals. |
| Game bonus events (GM-started bonus windows, zone bonus) | 3 | 3 / 0 | **NOT IN THE ROADMAP** |  |
| **Total** | **123** | | | |

**Record ids per system** (`MPC.` = `rpc:ModularPlayerCharacter_C.`, `PC.` = `rpc:MMOPlayerController_C.`, `PS.` = `rpc:MMOPlayerState_C.`, `SSC.` = `rpc:SocialSystemComponent_C.`, `NPC_C.` = `rpc:NPC_C.`; other UDP classes keep `rpc:` off):

- **Event framework** (26): `MPC.Client_GiveResultEventCompeteMatchReward`, `NPC_C.Client_GiveResultEventCompeteMatchReward`, `PC.ClientGameEnded`, `PC.ClinetGameEventEnter`, `PC.ServerRecvObjeTrigger`, `PC.reducePlayerHak`, `PS.ClientEventStartNotify`, `PS.ClientEventStartNotifyMount`, `PS.ClientGiftsWidget`, `PS.ClientRecvEventStatusMap`, `PS.ClientZehirNotify`, `PS.ClinetEventPause`, `PS.ClinetEventResumeWaitStatus`, `PS.EventJoinButtonCallback`, `PS.FireTheLight`, `PS.GiftWidget`, `PS.OnClientScoreUpdate`, `PS.Player_PauseScore`, `PS.ServerGetEventStatusMap`, `PS.TeamNotifierWithWidget`, `PS.UpdateSwampBigMap`, `SSC.Client_ObjectEventLogMessage`, `tcp:0x37:event_notify`, `tcp:0x37:event_register`, `tcp:0x37:event_score_update`, `tcp:0x37:event_unregister`
- **PvP instances** (10): `MPC.PvpWaitingUI`, `MPC.Server_PvpEscape`, `NPC_C.PvpWaitingUI`, `PS.ClientShowMatchMakingWidget`, `PS.ServerForceResetAndRefundPVP`, `PS.removeAllPartyTournement`, `tcp:0x41:squad_game_cancel_find_match`, `tcp:0x41:squad_game_find_match`, `tcp:0x41:squad_game_signal`, `tcp:0x84:actor_team_id_update`
- **Dungeons** (8): `MPC.ClientGetDungoenRemainingEntrance`, `MPC.ServerGetDungoenRemainingEntrance`, `MPC.ServerGroupDungeonPoolReg`, `MPC.ServerResetGroupDungeon`, `MPC.Server_Dungeon_Reset_Item`, `MPC.Server_RegisterIntoDungeonMap`, `NPC_C.Server_Dungeon_Reset_Item`, `PS.ClientGroupDungeonPoolNotify`
- **Level streaming** (6): `PC.ClientAckUpdateLevelVisibility`, `PC.ClientFlushLevelStreaming`, `PC.ClientUpdateLevelStreamingStatus`, `PC.ClientUpdateMultipleLevelsStreamingStatus`, `PC.ServerUpdateLevelVisibility`, `PC.ServerUpdateMultipleLevelsVisibility`
- **Command-mode duel** (14): `MPC.MulticatCommandModeStop`, `NPC_C.MulticatCommandModeStop`, `PC.ClinetCommandModeCancel`, `PC.ClinetCommandModeIsAgree`, `PC.ClinetCommandModePvpTradeOkey`, `PC.ClinetCommandModeStart`, `PC.ClinetCommandStop`, `PC.ClinetPvPCommandModeStartBeginUI`, `PC.ClinetPvPCommandModeStartUI`, `PC.ServerCommandModeAccept`, `PC.ServerCommandModeCancel`, `PC.ServerCommandModeIsAgree`, `PC.ServerCommandModePvpTradeOkey`, `PC.ServerCommandModePvpTradeReady`
- **Castle Defence War** (3): `PC.Client_CastleDefenseWarStatusUpdate`, `PS.kalebWidget`, `PS.kalebWidgetRemove`
- **Death match** (6): `MPC.Client_AtanPlayerNotify`, `MPC.playerAt`, `MPC.sendPlayerDeathMatchInitPacket`, `NPC_C.sendPlayerDeathMatchInitPacket`, `PC.sendDeathMatchReset`, `PS.Update_DM_LeaderBoard`
- **Team votes** (7): `PC.Client_ChangeStateSurrenderVoteEnable`, `PC.Client_StartSurrenderVote`, `PC.Client_SurrenderVoteComplete`, `PC.Server_ApplySurrenderVote`, `PC.Server_StartSurrenderVote`, `PS.Receive_Team_AFK_Vote`, `PS.Team_AFK_Vote`
- **Scripted boss turns** (5): `NPC_C.MultiCastAgreModePlayAnim`, `NPC_C.MultiCastAgreeAlanSkill`, `NPC_C.MulticastAgreeReSpawmEmit`, `NPC_C.MulticastAgreeReSpawmNiagara`, `tcp:0x84:actor_ai_hp_turn_update`
- **Anger gauge** (1): `MPC.ClinetUpdateAngerGauge`
- **Daily rewards** (5): `PC.Client_SevenFoldStatusUpdate`, `SSC.Client_GetDailySignInRewardItemResult`, `SSC.Client_UpdateSequentialDetails`, `SSC.Server_GetDailySignInRewardData`, `SSC.Server_GetDailySignInRewardItem`
- **Bingo** (4): `PC.Server_BuyDrawTicketAfterBingo`, `PC.Server_GetBingoTicketInformation`, `PC.Server_RegisterBingoNumberCoupon`, `SSC.Client_GetBingoTicketData`
- **Spin board** (4): `SSC.Client_GetSpinboardGroups`, `SSC.Client_SpinBoardFailResult`, `SSC.Client_SpinBoardSuccessResult`, `SSC.Server_GetSpinboardGroups`
- **Lucky draw** (21): `SSC.Client_LuckyDrawInterplayResult`, `SSC.Client_LuckyDrawResult`, `SSC.Client_LuckyDrawRollingResult`, `SSC.Client_SetLuckyDrawDetails`, `SSC.GetLuckyDrawDetails`, `SSC.Server_LuckyDrawCleanSession`, `SSC.Server_LuckyDrawClose`, `SSC.Server_LuckyDrawOpen`, `SSC.Server_LuckyDrawSession`, `SSC.Server_RegisterLuckyDrawEvent`, `socketio:subevent.c2s.lucky_draw_clean_session`, `socketio:subevent.c2s.lucky_draw_close`, `socketio:subevent.c2s.lucky_draw_open`, `socketio:subevent.c2s.lucky_draw_session`, `socketio:subevent.c2s.sub_event_auth`, `socketio:subevent.s2c.lucky_draw_clean_reply`, `socketio:subevent.s2c.lucky_draw_close_reply`, `socketio:subevent.s2c.lucky_draw_open_reply`, `socketio:subevent.s2c.lucky_draw_session_reply`, `socketio:subevent.s2c.sub_event_auth_result`, `socketio:subevent.s2c.sub_event_list`
- **Game bonus events** (3): `SSC.Server_GmActiveGameBonusEvent`, `SSC.Server_GmGlobalActiveGameBonusEvent`, `SSC.UpdateZoneBonusByZoneID`

### Systems named only by gap rows

| System | Gap rows | Roadmap line |
| --- | --- | --- |
| Titles: ranking, king and achievement titles that feed the stat recalc | G-P4-27, G-P7-10 | **NOT IN THE ROADMAP** |
| Monster skills (`npc_stat.magic_1..3`, the NPC cast) | G-P3-51 | **NOT IN THE ROADMAP** |
| Spawns per level, zone and channel; the Death Valley monster population | G-P3-40, G-P3-140 | **NOT IN THE ROADMAP** (event spawns are part of EventModules; the Death Valley field spawns are not) |
| Special skill area of the castle war | G-P3-34 | Goes with the castle war (not in the roadmap) |
| Trade refused for a duel partner or an event registration | G-P4-79 | Goes with the duel and the event framework |

## Phase 8 — Hardening (386 rows)

Roadmap: "Navmesh generation and validation", "Load testing with a bot client", "Profiling and optimization", "Central logging and metrics (K32)", "Build diff tool (K36)". None of these names a protocol system. Phase 8 holds the rows that the earlier triages parked (K121 U-1, K136, K171 (5)) because no captured flow sends them, plus the GM tools (K132 Q9) and the NFT rows (K206 (4)). Each row still needs its K112 treatment. For most of them that is a decided refuse-and-log rule with a test, not a feature.

| System | Rows | none / stub | Roadmap line | Notes |
| --- | ---: | --- | --- | --- |
| NFT character, NFT equip, NFT bonus | 10 | 9 / 1 | **NOT IN THE ROADMAP** | K206 (4) moves these rows from phase 4 to phase 8; the catalog still says phase 4 until Phase 4 Task 35 re-tags them. K114: `GameNftInfo` is phase 8. |
| Engine control messages (NMT) not used by the login flow | 14 | 13 / 1 | **NOT IN THE ROADMAP** | G-P8-11 (UDP join hardening). |
| Stock engine `PlayerController` RPCs (camera, sound, spectator, map change, texture streaming, input, voice mute and block, pause, view) | 49 | 49 / 0 | **NOT IN THE ROADMAP** | Parked by the Phase 2 triage (K121 U-1): no Rise system sends them. |
| Engine movement RPCs and the position correction candidates (`ServerMove*`, `ClientAdjust*`, rotation, movement mode, `ClientSetLocation`, `MulticastResetLocation`, s2c 0x02 facing yaw) | 22 | 21 / 1 | **NOT IN THE ROADMAP (the roadmap names "Navmesh generation and validation", not these records)** | K136; G-P1-28, G-P2-19, G-P2-27, G-P2-31, G-P8-12, G-P8-16. |
| GM tools: authority, server commands, ban, GM chat and notices (TCP 0x27), user info, active zones, game time, rewards, fly/ghost/walk, spy mode | 26 | 26 / 0 | **NOT IN THE ROADMAP** | `docs/phase-8/re-gm.md`; G-P8-21. |
| GM content editors and balance overrides (skill types, magic triggers, item, set item and drop data, attack rate and resistances, damage overrides) | 44 | 44 / 0 | **NOT IN THE ROADMAP** | K132 Q9 (the GM content editors are Phase 8, with the K52 override tables). |
| Anti-cheat, captcha and macro detection, client report (TCP 0x82), hardware id, player report | 16 | 14 / 2 | **NOT IN THE ROADMAP** | G-P8-08, G-P4-62. |
| Punishment, jail and teleport block | 3 | 3 / 0 | **NOT IN THE ROADMAP** | G-P1-24 (K114 puts the punishment values in Phase 6), G-P3-96. |
| Chat paths never sent (TCP 0x27 say, yell, general, clan and private; RPC chat, PM and message paths; chat area reload) | 24 | 24 / 0 | **NOT IN THE ROADMAP** | R-08: Rise chat travels over Socket.IO. See the phase-8 review list for the clan and private rows. |
| Session, server state and travel (server open and remove, travel zone, loading screen, tunnel resume, ping, server time, client type, kick, town force) | 18 | 18 / 0 | **NOT IN THE ROADMAP** | G-P8-22, G-P1-31. |
| Combat, stat and progression records pending evidence (s2c 0x07, 0x13, 0x15, 0x25, 0x81, 0x84 rows; saved magic; montages; level and skill point pushes) | 31 | 31 / 0 | **NOT IN THE ROADMAP** | K171 (5) and the Phase 3 triage; G-P3-47, G-P3-84, G-P3-85, G-P3-87, G-P3-100, G-P3-101, G-P3-110, G-P3-112. |
| Item, loot and bank records pending evidence (loot error, special box, magic loot, stack move, bank moves, chest result, durability) | 13 | 9 / 4 | **NOT IN THE ROADMAP** | G-P3-35, G-P3-120, G-P3-122, G-P3-123. Phase 4 Task 31 plans `MPC.TyLooatMagic` (magic loot), so it leaves this list when that task takes it back. |
| Debug and test leftovers (`*Test`, debug draws, `bpf__*`, AI dumps, visual logger, drop test, two unnamed hashes) | 22 | 22 / 0 | **NOT IN THE ROADMAP** | K112 still needs each one handled: most only need a refuse-and-log rule. |
| `NPC_C` copies of owner-only player RPCs (never sent: an NPC has no owning connection) | 84 | 84 / 0 | **NOT IN THE ROADMAP** | Phase 3 triage rule 3 (`docs/phase-3/row-triage.md`): the server only has to refuse them. |
| `NPC_C` multicasts pending evidence (montage, sound, area emitters, GM mode, level-up, rotation) | 10 | 10 / 0 | **NOT IN THE ROADMAP** | Phase 3 final review, K171 (5). |
| **Total** | **386** | | | |

**Record ids per system** (`MPC.` = `rpc:ModularPlayerCharacter_C.`, `PC.` = `rpc:MMOPlayerController_C.`, `PS.` = `rpc:MMOPlayerState_C.`, `SSC.` = `rpc:SocialSystemComponent_C.`, `NPC_C.` = `rpc:NPC_C.`; other UDP classes keep `rpc:` off):

- **NFT character, NFT equip, NFT bonus** (10): `PC.ClinetSendDeleteNft`, `PC.ClinetSendNft`, `PC.CreateNftCharter`, `PC.NativeServerNftEquip`, `PC.NativeServerNftUnEquip`, `PC.NativeServerNftUnEquipBySlot`, `PC.Server_SetNFTBonus`, `SSC.Client_CharacterNFTMintResult`, `SSC.Client_GetNFTBonusChangeMenu`, `SSC.Client_NFTBonusSetResult`
- **Engine control messages** (14): `nmt:Abort`, `nmt:ActorChannelFailure`, `nmt:CloseReason`, `nmt:DebugText`, `nmt:DestructionInfo`, `nmt:EncryptionAck`, `nmt:Failure`, `nmt:GameSpecific`, `nmt:JoinSplit`, `nmt:NetGUIDAssign`, `nmt:NetPing`, `nmt:PCSwap`, `nmt:SecurityViolation`, `nmt:Skip`
- **Stock engine `PlayerController` RPCs** (49): `PC.BeginClientSetSpectatorCamera`, `PC.ClientAckTimeDilation`, `PC.ClientAddTextureStreamingLoc`, `PC.ClientCancelPendingMapChange`, `PC.ClientClearCameraLensEffects`, `PC.ClientCommitMapChange`, `PC.ClientEndOnlineSession`, `PC.ClientForceGarbageCollection`, `PC.ClientGotoState`, `PC.ClientIgnoreLookInput`, `PC.ClientIgnoreMoveInput`, `PC.ClientMutePlayer`, `PC.ClientPlayForceFeedback_Internal`, `PC.ClientPlaySound`, `PC.ClientPlaySoundAtLocation`, `PC.ClientPrepareMapChange`, `PC.ClientPrestreamTextures`, `PC.ClientRepObjRef`, `PC.ClientReset`, `PC.ClientSetBlockOnAsyncLoading`, `PC.ClientSetCameraFade`, `PC.ClientSetCinematicMode`, `PC.ClientSetForceMipLevelsToBeResident`, `PC.ClientSetSpectatorWaiting`, `PC.ClientSetupNetworkPhysicsTimestamp`, `PC.ClientSpawnCameraLensEffect`, `PC.ClientSpawnGenericCameraLensEffect`, `PC.ClientStartCameraShake`, `PC.ClientStartOnlineSession`, `PC.ClientStopCameraShake`, `PC.ClientStopForceFeedback`, `PC.ClientTravelInternal`, `PC.ClientUnmutePlayer`, `PC.ClientUnmutePlayers`, `PC.ServerBlockPlayer`, `PC.ServerCamera`, `PC.ServerCheckClientPossession`, `PC.ServerMutePlayer`, `PC.ServerPause`, `PC.ServerRestartPlayer`, `PC.ServerSendLatestAsyncPhysicsTimestamp`, `PC.ServerSetSpectatorWaiting`, `PC.ServerUnblockPlayer`, `PC.ServerUnmutePlayer`, `PC.ServerUpdateCamera`, `PC.ServerUpdateContainerVisibility`, `PC.ServerViewNextPlayer`, `PC.ServerViewPrevPlayer`, `PC.ServerViewSelf`
- **Engine movement RPCs and the position correction candidates** (22): `MPC.ClientAckGoodMove`, `MPC.ClientAdjustPosition`, `MPC.ClientAdjustRootMotionPosition`, `MPC.ClientAdjustRootMotionSourcePosition`, `MPC.ClientMoveResponsePacked`, `MPC.ClientVeryShortAdjustPosition`, `MPC.MulticastResetLocation`, `MPC.PlayerMultiSetRotation`, `MPC.PlayerServerSetRotation`, `MPC.ServerMove`, `MPC.ServerMoveDual`, `MPC.ServerMoveDualHybridRootMotion`, `MPC.ServerMoveDualNoBase`, `MPC.ServerMoveNoBase`, `MPC.ServerMoveOld`, `MPC.ServerMovePacked`, `MPC.ServerSetRotation`, `MPC.multiCastSetMovementMode`, `MPC.serverSetMovementMode`, `PC.ClientSetLocation`, `PC.ServerSetSpectatorLocation`, `tcp:0x02:position_set_facing_yaw`
- **GM tools** (26): `MMOOnlineBeaconClientServer.ClientGetUserInfo`, `MMOOnlineBeaconClientServer.ClientGetUserInfoFailed`, `MPC.ClientCheatFly`, `MPC.ClientCheatGhost`, `MPC.ClientCheatWalk`, `MPC.ClientGetTargetPlayer`, `MPC.ClientSpyMod`, `MPC.ClientZblock`, `SSC.ClientUpdatePlayerAuthorityBp`, `SSC.Client_Client_GetActiveZoneList`, `SSC.Client_CommandBan`, `SSC.Client_CommandUnBan`, `SSC.Client_GetSpecificCommandStatus`, `SSC.Client_OutputUserInfoDetails`, `SSC.Client_UpdatePlayerAuthority`, `SSC.Server_ExecuteServerCommand`, `SSC.Server_GetSpecificCommandStatus`, `SSC.Server_GmGetActiveZoneList`, `SSC.Server_GmGetGameTime`, `SSC.Server_GmGetUserInfo`, `SSC.Server_GmGiveRewardEx`, `SSC.Server_GmUpdatePlayerAuthority`, `SSC.Server_SocialCommand_GetMapCount`, `tcp:0x27:chat_gm_message_27`, `tcp:0x27:chat_gm_message_28`, `tcp:0x27:chat_gm_notice`
- **GM content editors and balance overrides** (44): `SSC.Client_GMAddAttackDamageEvent`, `SSC.Client_GetItemDataOnServer`, `SSC.Client_GetItemDropInfoOnServer`, `SSC.Client_GetSetItemDataOnServer`, `SSC.Client_GetTargetAttackRateDeffence`, `SSC.Client_GetTargetResistances`, `SSC.Client_UpdateMagicTrigger`, `SSC.Client_UpdateSkillMain`, `SSC.Client_UpdateSkillType1`, `SSC.Client_UpdateSkillType18`, `SSC.Client_UpdateSkillType2`, `SSC.Client_UpdateSkillType3`, `SSC.Client_UpdateSkillType4`, `SSC.Client_UpdateSkillType5`, `SSC.Client_UpdateSkillType6`, `SSC.Client_UpdateSkillType7`, `SSC.Client_UpdateSkillType8`, `SSC.Client_UpdateSkillType9`, `SSC.GetTargetAttackRateDeffence`, `SSC.GetTargetResistances`, `SSC.ReloadMagicClinet`, `SSC.Server_ChangeDamageOverrideByClassToClass`, `SSC.Server_GetItemDataOnServer`, `SSC.Server_GetItemDropInfoOnServer`, `SSC.Server_GetSetItemDataOnServer`, `SSC.Server_SetItemDataOnServer`, `SSC.Server_SetItemDropInfoOnServer`, `SSC.Server_SetSetItemDataOnServer`, `SSC.Server_SocialCommand_ReloadMagic`, `SSC.Server_UpdateForceAttackDamageGMEvent`, `SSC.Server_UpdateMagicTrigger`, `SSC.Server_UpdateSkillMain`, `SSC.Server_UpdateSkillType1`, `SSC.Server_UpdateSkillType18`, `SSC.Server_UpdateSkillType2`, `SSC.Server_UpdateSkillType3`, `SSC.Server_UpdateSkillType4`, `SSC.Server_UpdateSkillType5`, `SSC.Server_UpdateSkillType6`, `SSC.Server_UpdateSkillType7`, `SSC.Server_UpdateSkillType8`, `SSC.Server_UpdateSkillType9`, `SSC.SetTargetAttackRateDeffence`, `SSC.SetTargetResistances`
- **Anti-cheat, captcha and macro detection, client report** (16): `MPC.ClientRandomMacroCaptcha`, `PC.AntiCheatMessageToClient`, `PC.AntiCheatMessageToServer`, `PC.ClientForceUpgradeCaptcha`, `PC.ClientReceiveMacroReporting`, `PC.Client_ForceCaptchaReason`, `PC.OnClientRandomMacroCaptcha`, `PC.ServerCaptchaSystemLog`, `PC.ServerExecRPC`, `PC.ServerRMC`, `PC.ServerRandomMacroCaptcha`, `PC.ServerReportingPlayer`, `PC.Server_ResponseCpt`, `PC.Server_SetMyMacAddressAndHardwareID`, `SSC.TestOTPLambdaMethod`, `tcp:0x82:client_clean_status_report`
- **Punishment, jail and teleport block** (3): `MPC.Client_TeleportBlockStatusRep`, `MPC.Client_UpdatePunishment`, `PC.JailEscape`
- **Chat paths never sent** (24): `ChatAreaMaradon_C.ReloadZoneClinet`, `ChatArea_Base_C.ReloadZoneClinet`, `MPC.GlobalMessageClinet`, `PC.ClientMessage`, `PC.ClientReceiveLocalizedMessage`, `PC.ClientTeamMessage`, `PC.ClinetSendMessageType`, `SSC.Client_CommandPm`, `SSC.Client_CreateMessage`, `SSC.Client_ReceiveLocalMessage`, `SSC.Client_ReceiveNetworkMessage`, `SSC.Client_ReceivePMMessage`, `SSC.Server_CreateEmoteMessage`, `SSC.Server_CreatePrivateMessage`, `tcp:0x27:chat_clan_receive`, `tcp:0x27:chat_clan_send`, `tcp:0x27:chat_general_receive`, `tcp:0x27:chat_general_send`, `tcp:0x27:chat_private_receive`, `tcp:0x27:chat_private_send`, `tcp:0x27:chat_say_receive`, `tcp:0x27:chat_say_send`, `tcp:0x27:chat_yell_receive`, `tcp:0x27:chat_yell_send`
- **Session, server state and travel** (18): `CharacterHelperComponent_C.TownForce`, `MPC.TeleportFinishServer`, `PC.ClientReturnToMainMenuWithTextReason`, `PC.ClientWasKicked`, `PC.ClinetOpenServerRemovePlayer`, `PC.ClinetOpenServerState`, `PC.ClinetTravelZone`, `PC.ServerNotifyLoadedWorld`, `PC.ServerOpenSystemRemovePlayer`, `PC.ServerSendPing`, `PC.SetClientType`, `SSC.Client_GetServerTime`, `SSC.ClinetPing`, `SSC.ServerPing`, `SSC.Server_GetServerTimes`, `tcp:0x17:client_mode_flag_toggle`, `tcp:0x36:game_loading_screen`, `tcp:0x79:login_push_tunnel_resume`
- **Combat, stat and progression records pending evidence** (30): `MPC.Client_SetAreaMaxHPBonusResult`, `MPC.Client_UpdateSkillCooldownReduceOrAdd`, `MPC.ClinetDeatNotice`, `MPC.ClinetMonsterLocation`, `MPC.MultiCastWeponDisable`, `MPC.Multi_PlayMontage`, `MPC.Multi_PlaySound`, `MPC.SendMyInfo`, `MPC.SendSkillPoint`, `MPC.Server_SetAreaMaxHPBonus`, `MPC.multiCastRunMontage`, `MPC.serverRunMontage`, `PC.ServerPlayerAnFx`, `PS.ClinetSendPlayerLevel`, `SSC.Server_RecastSavedMagic`, `tcp:0x07:hp_set`, `tcp:0x07:mp_set`, `tcp:0x13:char_state_full_init`, `tcp:0x15:name_message_hp_1`, `tcp:0x15:name_message_mp`, `tcp:0x25:magic_type3_stun_time_damage_actor`, `tcp:0x81:magic_trigger_clear`, `tcp:0x81:magic_trigger_execute`, `tcp:0x81:magic_trigger_update_base`, `tcp:0x84:actor_hp_update`, `tcp:0x84:actor_hp_update_alt`, `tcp:0x84:actor_invisibility_update`, `tcp:0x84:actor_mp_update`, `tcp:0x84:actor_mp_update_alt`, `tcp:0x84:actor_res_hp_type_update`
- **Item, loot and bank records pending evidence** (13): `MPC.BankaToBankaMoveClinet`, `MPC.ClientBankaToInventory`, `MPC.LootError`, `MPC.LootItemSpecial`, `MPC.MoveInventoryStackClinet`, `MPC.MoveItemFailed`, `MPC.ReceiveLoot`, `MPC.TryToLootBoxSpecialbox`, `MPC.TyLooatMagic`, `MPC.UpdateInventoryBanka`, `PC.ItemBoxRec`, `SSC.Client_ExchangeItemRunResult`, `tcp:0x34:item_durability_update_actor`
- **Debug and test leftovers** (22): `MPC.AddInfoLogWindow`, `MPC.DebugDrawCinet`, `MPC.NationChangeTest`, `MPC.RaceTest`, `MPC.RootMotionDebugClientPrintOnScreen`, `MPC.SkillRangeDebugClient`, `MPC.TeleportTest`, `MPC.TestRandomizeQuestPool`, `MPC.ahmedtest`, `MPC.bpf__MultiCast__pf`, `MPC.bpf__RunOnServer__pf`, `MPC.bpf__runOnOwnerClinet__pf`, `PC.B9C2B9E`, `PC.E106F975E`, `PC.OnServerStartedVisualLogger`, `PC.ServerToggleAILogging`, `SSC.Client_DropTestRequest`, `SSC.DumpAIKillArr`, `SSC.DumpCheckExistsAIKillArr`, `SSC.Server_DropTestRequest`, `SSC.Server_RaceTestCallback`, `SSC.Server_TestCraftingBonusSkill`
- **`NPC_C` copies of owner-only player RPCs** (84): `NPC_C.AddDeleteItemLogCPP`, `NPC_C.AllPointChangeClinet`, `NPC_C.AllSkillPointChangeClinet`, `NPC_C.AllSkillPointPreset`, `NPC_C.AllStatPointPreset`, `NPC_C.BankaGoldIslemClinet`, `NPC_C.BankaGoldIslemServer`, `NPC_C.ChangeAbilty`, `NPC_C.ChangeExpClinet`, `NPC_C.ChangeGoldClinetSend`, `NPC_C.ChangePlayerClass`, `NPC_C.ChangePlayerLvlClinet`, `NPC_C.ClassChangeClinet`, `NPC_C.ClientAckGoodMove`, `NPC_C.ClientAdjustPosition`, `NPC_C.ClientAdjustRootMotionPosition`, `NPC_C.ClientAdjustRootMotionSourcePosition`, `NPC_C.ClientBankaToInventory`, `NPC_C.ClientCheatFly`, `NPC_C.ClientCheatGhost`, `NPC_C.ClientCheatWalk`, `NPC_C.ClientMoveResponsePacked`, `NPC_C.ClientReceiveLoot`, `NPC_C.ClientSpyMod`, `NPC_C.ClientVeryShortAdjustPosition`, `NPC_C.ClientZblock`, `NPC_C.Client_GateTeleportCostError`, `NPC_C.Client_JewelryUpgradeResult`, `NPC_C.Client_ResetPointCallback`, `NPC_C.Client_RewindableUpgradeResult`, `NPC_C.Client_SetAreaMaxHPBonusResult`, `NPC_C.Client_SkillPointPresetResult`, `NPC_C.Client_TeleportBlockStatusRep`, `NPC_C.Client_UpdatePunishment`, `NPC_C.Client_UpdateSkillCooldownReduceOrAdd`, `NPC_C.ClinetBagProcess`, `NPC_C.ClinetNativeDeatNotice`, `NPC_C.ClinetTradeItemSuccesOwner`, `NPC_C.ClinetTradeItemSuccesTarget`, `NPC_C.ClinetUpdateAngerGauge`, `NPC_C.DebugDrawCinet`, `NPC_C.ExchangeAgreeTradeClinetSend`, `NPC_C.ExchangeCancelClinetSend`, `NPC_C.ExchangeDecideClinetSend`, `NPC_C.PlayerServerSetRotation`, `NPC_C.PointChangeClinet`, `NPC_C.PointChangeServer`, `NPC_C.ReadyActivateClinetSend`, `NPC_C.ReadyDecideClinetSend`, `NPC_C.RobBagExpansionSlots`, `NPC_C.RootMotionDebugClientPrintOnScreen`, `NPC_C.SendClientActionPointsChange`, `NPC_C.SendClinetBankaIslem`, `NPC_C.SendClinetLoyaltyChange`, `NPC_C.SendMyInfo`, `NPC_C.SendSkillPoint`, `NPC_C.ServerBagProcess`, `NPC_C.ServerBankaIslem`, `NPC_C.ServerMove`, `NPC_C.ServerMoveDual`, `NPC_C.ServerMoveDualHybridRootMotion`, `NPC_C.ServerMoveDualNoBase`, `NPC_C.ServerMoveNoBase`, `NPC_C.ServerMoveOld`, `NPC_C.ServerMovePacked`, `NPC_C.ServerTradeGold`, `NPC_C.ServerTradeItem`, `NPC_C.ServerTradeItemFailedClinet`, `NPC_C.Server_ClientReviveReady`, `NPC_C.Server_JewelryUpgradeRequest`, `NPC_C.Server_RewindableUpgradeRequest`, `NPC_C.Server_SetAreaMaxHPBonus`, `NPC_C.Server_SetDisableXPGain`, `NPC_C.Server_SetDisabledSkillUsage`, `NPC_C.SkillPointChangeClinet`, `NPC_C.SkillPointChangeServer`, `NPC_C.SkillRangeDebugClient`, `NPC_C.TradeRecvGoldChangeSuccesClinet`, `NPC_C.UpdateExpClinet`, `NPC_C.UpdateInventoryNativeGiveItem`, `NPC_C.UpdateInventoryNativeRobItemClinet`, `NPC_C.ahmedtest`, `NPC_C.bpf__RunOnServer__pf`, `NPC_C.bpf__runOnOwnerClinet__pf`
- **`NPC_C` multicasts pending evidence** (10): `NPC_C.AIFlyAtack`, `NPC_C.ChangePlayerLevelMulticast`, `NPC_C.ChangePlayerLvlMultiCast`, `NPC_C.MultiCastAlanEmiter`, `NPC_C.MultiCastAlanNiagra`, `NPC_C.Multi_PlayMontage`, `NPC_C.Multi_PlaySound`, `NPC_C.MulticatNewGmMode`, `NPC_C.PlayerMultiSetRotation`, `NPC_C.bpf__MultiCast__pf`

### Systems named only by gap rows

| System | Gap rows | Roadmap line |
| --- | --- | --- |
| Load test and bot client | G-P8-18 | Covered: "Load testing with a bot client" |
| Vertical movement check | G-P8-12 | Covered: "Navmesh generation and validation" |
| Login API hardening (enumeration, throttling) | G-P8-14 | **NOT IN THE ROADMAP** |
| Network and UDP hardening (restart budget, receive memory cap, join hardening) | G-P8-10, G-P8-11, G-P8-15 | **NOT IN THE ROADMAP** |
| The `/pre-login` secret and the client clean-status report (K91 (12), mandatory) | G-P8-08 | **NOT IN THE ROADMAP** (rows: anti-cheat group) |
| Movement kick policy | G-P8-16 | **NOT IN THE ROADMAP** |
| Channels opened and closed by load | G-P8-17 | **NOT IN THE ROADMAP** |
| Zones beyond the four served ones; world map tiles | G-P8-19, G-P8-20 | **NOT IN THE ROADMAP** |
| Database roles and grants (append-only `economy_log`) | G-P3-26 | **NOT IN THE ROADMAP** |
| Golden and capture tooling (official-session goldens, monster-channel goldens, session-A damage test, frozen HTTP fixture, per-route HTTP samples) | G-P2-26, G-P3-33, G-P3-48, G-P3-77, G-P3-142 | **NOT IN THE ROADMAP** |
| Connection tests deferred by the user (network drop, server restart) | G-P8-23 | **NOT IN THE ROADMAP** |
| Premium extras and a second game server number | G-P4-54, G-P4-55 | **NOT IN THE ROADMAP** |
| Data residues (shop text against client data, monster group scopes, a flying GM's cast, `DropBox_C` relevancy) | G-P4-78, G-P4-81, G-P4-73, G-P3-37 | **NOT IN THE ROADMAP** |
| Rows moved by the Phase 4 residual triage, disposition (c) | G-P3-59, G-P3-86, G-P3-105, G-P3-136 | **NOT IN THE ROADMAP**. By K179, every (b) row of that triage still open at Phase 4 Task 20 joins them. |

The other open phase-8 gap rows (G-P1-28, G-P1-31, G-P2-19, G-P2-27, G-P2-31, G-P8-21, G-P8-22, G-P3-35, G-P3-47, G-P3-84, G-P3-85, G-P3-87, G-P3-96, G-P3-100, G-P3-101, G-P3-110, G-P3-112, G-P3-120, G-P3-122, G-P3-123, G-P4-62) belong to the row groups above. Their Notes cells name them.

## Rows whose phase looks wrong

These are proposals for the user. The catalog is not changed by this scan.

| Rows | Now | Proposed | Reason |
| ---: | --- | --- | --- |
| 34 | 5 (8), 6 (23), 7 (3) | 8 | `NPC_C` copies of owner-only RPCs (kind `client` or `server`). An NPC has no owning connection, so they can never travel. Rule 3 of the Phase 3 triage (`docs/phase-3/row-triage.md`) sent every such copy to phase 8, where the server only refuses them. These 34 were never triaged by that rule. Alternative: keep them, and let the owning system's task add the refusal and its test. |
| 7 | 6 | 7 | Player ranking, race rank, king title, rank reset. K132 Q1: "the anger gauge, rankings and wars stay in Phase 7". The title gap rows G-P4-27 and G-P7-10 are phase 7. |
| 21 | 7 | 7 (keep), or 6 | Lucky draw (10 zone RPCs, 11 `subevent` Socket.IO events). The rows and `re-daily.md` place it with the events (phase 7). The roadmap Phase 6 "Scope" line names "the luckydraw Socket.IO service". One of the two must change. |
| 2 | 4 | 6, or keep in 4 | `MPC.Client_ClanCapeSkinUpdate`, `NPC_C.Client_ClanCapeSkinUpdate`: a clan cape skin. Phase 4 Task 31 lists "the cape skin". Keep the rows there if that task serves the clan cape; otherwise they go with the clan (6). |

The 34 `NPC_C` rows: `NPC_C.SendClinetCollectionRacePlusAcceptResult`, `NPC_C.SendClinetCollectionRacePlusCompleteResult`, `NPC_C.SendClinetCollectionRacePlusPartyCountChange`, `NPC_C.SendClinetUpdateCollectionRacePlusAll`, `NPC_C.SendClinetUpdateCollectionRacePlusFish`, `NPC_C.SendClinetUpdateCollectionRacePlusGather`, `NPC_C.SendClinetUpdateCollectionRacePlusTask`, `NPC_C.SendClinetUpdateQuestTask` (phase 5); `NPC_C.AuctionHouse_Buy_Items`, `NPC_C.AuctionHouse_Give_Items`, `NPC_C.AuctionHouse_Remove_BuyPazar_Items`, `NPC_C.AuctionHouse_Remove_Items`, `NPC_C.ClientNativeNewOfflineShopItem`, `NPC_C.ClientNativeOfflineShopInventorty`, `NPC_C.ClientReceiveAuctionMyOrders`, `NPC_C.ClientRefreshAuctionHouse`, `NPC_C.Client_ClanGradeUpdate`, `NPC_C.Client_UpdateClanBonusses`, `NPC_C.ClinetPazarSatinAlNativeFailed`, `NPC_C.ClinetPazarSatinAlNativeSuccesItem`, `NPC_C.ClinetPlayerClanDoneteNP`, `NPC_C.ServerBuyPazarKurNative`, `NPC_C.ServerGetAuctionMyOrders`, `NPC_C.ServerGetOfflineInventorySlotItem`, `NPC_C.ServerGetofflineinventory`, `NPC_C.ServerPazarKurNative`, `NPC_C.ServerPazarKurNativeV2`, `NPC_C.ServerPazarSatinAlNative`, `NPC_C.Server_GetPartyDPSMetrics`, `NPC_C.Server_ResetPartyDPSMetrics`, `NPC_C.SetFiveClanCrystalClass` (phase 6); `NPC_C.Client_GiveResultEventCompeteMatchReward`, `NPC_C.PvpWaitingUI`, `NPC_C.Server_Dungeon_Reset_Item` (phase 7). The NPC multicasts of phase 7 (the four boss-turn multicasts, `NPC_C.MulticatCommandModeStop`, `NPC_C.sendPlayerDeathMatchInitPacket`) can travel and stay where they are.

### Phase 8 rows that an earlier phase must review

The triages parked these rows in phase 8 because no captured flow sent them. Their system belongs to an earlier future phase, so that phase's plan should check them when its system is built, and take them back if its evidence shows them (the take-back rule of `docs/phase-3/row-triage.md`).

| Rows | Review in | Records | Why |
| ---: | --- | --- | --- |
| 2 | 6 (clan chat) | `tcp:0x27:chat_clan_send`, `tcp:0x27:chat_clan_receive` | Clan chat delivery is G-P6-09. R-08 says Rise chat travels over Socket.IO, but `docs/phase-6/re-friends.md` reads these TCP 0x27 paths as the in-zone carrier. |
| 5 | 6 (whispers) | `tcp:0x27:chat_private_send`, `tcp:0x27:chat_private_receive`, `SSC.Server_CreatePrivateMessage`, `SSC.Client_ReceivePMMessage`, `SSC.Client_CommandPm` | The whisper shape is G-P2-30 (phase 6). `re-friends.md` names `chat_private_send` as the whisper. |
| 3 | 6 (moderation) | `MPC.Client_UpdatePunishment`, `PC.JailEscape`, `MPC.Client_TeleportBlockStatusRep` | K114 puts GM punishments in Phase 6 (G-P1-24). |
| 1 | 5 (random quests) | `MPC.TestRandomizeQuestPool` | A test RPC of the random quest pool. |

## Rerun of the phase 8 rows on the joined catalog (P9-520, 2026-12-28)

Phase 8 Task 1 asks for this scan again after the merge of `phase-7/push` into `phase-8-ahead`, every new, gone or
taken-back phase 8 row given an owner. Run on `phase-9-ahead` (532deca14), where Phases 7 and 8 are joined and closed (K378,
K379) and K383 (P9-533) moved every row of Phases 6 to 8 that was not implemented and tested at their close to phase 9. A
script read the 385 record ids of the phase 8 lists above (the NFT list included; the table above says 386, its combat line
31 where its list holds 30) and the phase and `impl` of every row of `docs/protocol/implementation-matrix.md`.

| What became of the scan's phase 8 rows | Rows | Owner |
| --- | ---: | --- |
| phase 8, implemented and tested | 313 | done (Phase 8 closed) |
| taken back by an earlier phase, implemented (`MPC.TyLooatMagic`, `NPC_C.AIFlyAtack`, `SSC.Client_ExchangeItemRunResult` to 4; `MPC.AddInfoLogWindow` to 5; `MPC.Client_TeleportBlockStatusRep`, `MPC.Client_UpdatePunishment`, `SSC.Client_CommandPm` to 6) | 7 | done |
| moved to phase 9 (K363, K383) and implemented since | 13 | done |
| moved to phase 9, still `none` (50) or `stub` (2: `nmt:Failure`, `nmt:SecurityViolation`) | 52 | Phase 9: each row's catalog note names its move; the phase 9 totals of the matrix count them |
| gone from the catalog | 0 | – |
| **All** | **385** | |

Phase 8 rows the scan did not have (tagged 8 since, by triage or a take-over): **59, all implemented and tested**. Phase 8 now
holds 372 rows, every one implemented and tested; no phase 8 row is left without an owner. Phase 9 holds 177 rows: 83
`none`, 4 `stub`, 90 implemented.

## Keeping this list current

This list is a snapshot. When the catalog changes (a take-back, a K206 re-tag, a new record), rerun the scan before a phase plan is written. Read `phase` from every message record of `catalog/` (for example with Python `tomllib`), check the per-phase totals against `docs/protocol/implementation-matrix.md`, and give each new row a system in the tables above.
