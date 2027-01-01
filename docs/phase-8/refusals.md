# Requests refused and messages never sent (Phase 8 Tasks 13 to 17, 20, 23, 24, 26 and 27; K320, K363)

The rows, their level, their decision and their reason are in the catalog (`refusal`, `never_sent`); the
matrix lists them under "Decided refusals". This page holds what the catalog cannot: how the rows were
checked, which rows were **not** refused although the plan listed them, and the count for Task 14.

## How a row was checked

1. **The client's own code:** the bytecode of the shipped Blueprints (player character, controller, social
   component, NFT windows, GM panel; the other widgets by their name tables) for a caller, and the source
   of Unreal Engine 5.8.2 for the engine's own calls. Limit: a caller in the native code of the game is
   seen only where the RE notes name it.
2. **Our wire logs:** six days, 29 joins, 2,567 lines. The log writes every message whose record is not
   `implemented`, so 0 lines means that our clients never sent it there. It does not cover what arrives
   before a player is in the zone (the login's control messages), and no session changed its race, nation
   or class.
3. **The RE and prototype notes** named in the `source` of each record.

A capture or an RE read that shows a refused row in use takes it back.

## Which test proves a message is never sent

`no_production_code_builds_a_message_that_is_never_sent` (`ro-protocol` `refusals`) proves the sources: no
hand-written code names the type of a `never_sent` row. The matrix counts a row as done only with a test of
another crate (K112), so each group also has a session test (P8-MGATE-3, 2026-12-26). It runs the activity
that could send the group's rows and reads every RPC and every TCP record that the client gets
(`ro-game` `tests/common/never_sent.rs`). It finds the class of each channel from its open, and checks
every row of the generated table, not only its own group. Each test checks the number of rows that its
group has in the table. It also checks that the activity did send messages.

| Rows | Decision | Activity | Test (`ro-game` binary) |
|---|---|---|---|
| 86 `NPC_C` copies, 8 engine corrections, 4 debug rows, 3 NFT rows, `SocialSystemComponent_C.Client_DropTestRequest`, the 2 UDP spin board results | K207, K136, K278, K206, K372, K397 (6) | requests on an NPC's channel, the engine's moves, test calls of a GM, NFT requests, a full GM's drop test (not offered: the GM reads why, once), the spin board's wheels asked over UDP (the spin is the clan socket's) | `no_refused_request_draws_an_answer_that_is_never_sent` (`refusals`) |
| 86 `NPC_C` copies, 9 ways of putting a player back | K207, K136 | a monster kills the viewer, another player kills the monster, a town revive | `a_fight_a_death_and_a_revive_send_no_never_sent_record` (`death`) |
| 6 friend, board and clan message RPCs | K308 | the party board, a leader's question, a whisper, the friend calls of the zone | `what_the_sockets_carry_is_never_sent_on_the_zone` (`companions_wire`) |
| `tcp:0x27:chat_party_message` | K308 | a party: a join, a member who joins and leaves | `a_party_gets_no_zone_chat_record` (`party_wire`) |
| `Client_GetItemInfoShoutMsg` | K210 | an upgrade to +9 with its banner | `a_success_to_nine_sends_no_item_line` (`upgrade`) |
| 34 calls of the engine's player controller | K276 | a join and three seconds | `the_engine_calls_rise_does_not_use_are_never_sent` (`udp_join`) |
| 3 streaming orders | K320 | a join | `the_server_never_orders_a_floor` (`udp_join`) |
| `Client_GetSpecificCommandStatus`, GM lines 0x27 and 0x28 | K136 | the channel rules request, the GM commands | `refusals` and `gm` |
| `CharacterHelperComponent_C.StartHelperClinet` | K368 | a status, an assistant started, running a minute and stopped; the helper component's calls are read by its own NetGUID (the session reader reads a sub-object's calls as the social component's) | `a_running_assistant_gets_no_start_call_on_its_component` (`item_services`) |

## Rows of the plan that are not refused

| Record | Who sends or needs it | What would be lost |
|---|---|---|
| `MMOPlayerController_C.E106F975E` | the client of a GM every 15 s (1,082 lines, always `true`) | the official server compares it with the account: a player who claims to be a GM is logged as a cheater and sent out. Compared since Task 19; the disconnect waits for the user |
| `MMOPlayerController_C.B9C2B9E` | the official server, right after that check fails | the message closes the client's game (`QuitGame`); its meaning was open until the bytecode was read. Sent by Task 19 with `gm_claim_disconnect` |
| `SocialSystemComponent_C.Server_RaceTestCallback` | every client after a successful change of race, nation or class | the official body, for GMs only, shows the new body to everybody through `RaceTest` |
| `ModularPlayerCharacter_C.RaceTest`, `NationChangeTest` | the server, to everybody in view | others could go on seeing the old body or nation until they meet the player again |
| `ModularPlayerCharacter_C.AddInfoLogWindow` | the server, when a quest cannot be handed in | five texts, for example "Quest could not be completed. (Your inventory was full)" |
| `NPC_C.MultiCastAlanEmiter`, `MultiCastAlanNiagra`, `AIFlyAtack`, `Multi_PlayMontage`, `Multi_PlaySound` | the server, for skills and turns of monsters and bosses | the marks on the ground, flying attacks, special animations and sounds |
| `ModularPlayerCharacter_C.TestRandomizeQuestPool`, `SocialSystemComponent_C.DumpAIKillArr`, `DumpCheckExistsAIKillArr`, `Server_DropTestRequest`, `Client_DropTestRequest` | buttons of the GM panel | a GM would click and see nothing, and the refusal would pass by the check of the GM's authority. Task 21: a GM gets a line with the reason, behind the check; the answer `Client_DropTestRequest` waits for Q3 |

## Rows that wait for the user's answer to Q3

Nothing shows them in use, but no decision allows a message of the server to be left out for good:
`ModularPlayerCharacter_C.PlayerMultiSetRotation`, `multiCastSetMovementMode`, `DebugDrawCinet`,
`RootMotionDebugClientPrintOnScreen`, `SkillRangeDebugClient`, `ahmedtest`, `bpf__MultiCast__pf`,
`bpf__runOnOwnerClinet__pf`, `MMOPlayerController_C.OnServerStartedVisualLogger`.

K276 (1) and K278 answered Q3 for these nine and for the 34 rows of the engine's player controller marked
"after Q3" below. The matrix gate (2026-12-26) gave those 34 their `never_sent` with K276; the test
`the_engine_calls_rise_does_not_use_are_never_sent` (`ro-game` `udp_join`) checks a join against the catalog's list.
K276 speaks of 35 engine calls; the 35th is not named anywhere, so Phase 9 reconciles the count (P9-240).

## Requests of Tasks 20, 23, 24, 26 and 27

Refused without an answer since 2026-12-22 (K219 (7)); none has a line in the wire logs:

- `low`: the five chat lines and the GM notice on TCP 0x27, `Server_CreateEmoteMessage`, c2s 0x11, `TownForce`,
  `ServerOpenSystemRemovePlayer`, `ServerSendPing`, the three calls of the special box, `serverRunMontage`,
  `ServerPlayerAnFx`, `Server_SetAreaMaxHPBonus`.
- `expected`: `ServerNotifyLoadedWorld`, `TeleportFinishServer`, `SetClientType`, `ServerRandomMacroCaptcha`,
  `ServerCaptchaSystemLog`.
- `high`: `ServerExecRPC`, `ServerRMC`, `TestOTPLambdaMethod`.

**To check in the live sitting:** the client's code writes a text emote with `Server_CreateEmoteMessage`. When an
emote typed in the chat arrives this way, the call must be served through the chat service.

**Not refused:**

- `ServerPlayerRocoItem`: our own wire log holds one (2026-12-19). The client sends it from a dialogue that a
  right-click on an item of kind 114 opens, so an honest player causes it. What the server does with the item is not known.

**Added by the Phase 9 matrix audit (M2, 2026-12-28):** `Server_CreatePrivateMessage` is refused, `low` (follows K384 (1), which does not name it; to be confirmed): its Blueprint
server body answers with `Client_ReceivePMMessage`, which K384 (1) makes never sent, since whispers run over the chat socket only.

**Added by K398 (2026-12-28):** `Server_RaceTestCallback` is refused, `high` (a developer test call no client flow sends); `NationChangeTest`, `RaceTest` and the records the official sessions never held although their triggers happened are never sent (K398 (1) and (2)); `compare_catalog.py --reopen` reopens one a recording shows.

**Added by the matrix gate (2026-12-26):** `ServerPremiumReloadShop` is refused, `low` (Task 27, G-P4-94: the shop
page of this server reads its orders again by itself). Never sent: the GM lines 0x27 and 0x28 of s2c TCP 0x27 and
`Client_GetSpecificCommandStatus` (K136, Task 21), `Client_GetItemInfoShoutMsg` (K210 (5), until a capture shows a call).
- `JailEscape`: served ([jail.md](jail.md)).

## K376: the engine's rename and the clan socket's nation change (2026-12-26)

- `MMOPlayerController_C.ServerChangeName` (K376 (4)): the engine's console rename (`setname`). No Blueprint of the
  client calls it, and a name changes only through the paid name service, so it is a `low` refusal without an answer.
  It ends at the dispatch point like the other silent RPC refusals (the former "ignored" handler of the character
  services is gone). Tests: `the_engines_rename_changes_no_name` (`ro-game` `item_services`, kept: no name, no
  scroll, no job, one `warn` refusal line) and the walk `every_refused_call_is_counted_and_changes_nothing`.
- *(K384 (5), 2026-12-27: no longer refused. The window is built by best guess, `ro-social` `clan/nation.rs`; the text below is the history.)*
- `socketio:clan.c2s.nation_change` (K376 (3)): the clan socket's `nation-change {action: "price"}`. The keys of the
  official answer are not known, so it is refused for now, `low`, without an answer; P9-470 researches the answer.
  It is the first Socket.IO row of the table: the catalog key `refusal` of a `socketio_event`, the generated table
  `SOCKETIO`, the lookup `ro_protocol::refusal::refused_socketio`, asked by the clan socket before every handler
  (`ro-social` `refused.rs`). A refused event is counted in `ro_refused_calls_total{level}` like a zone refusal,
  above `expected` also in `ro_social_violations_total{kind="refused_event"}` (counted only, never reported to the
  rules), logged once a minute per socket and record, and its payload is not read. Tests:
  `the_clan_nation_change_is_refused_without_an_answer` (`ro-social` `stubs`), the unit tests of `refused.rs` and
  `the_k376_requests_are_refused_low_without_an_answer` (`ro-protocol` `refusals`).

## Task 15: the spectator location of every join (K363, P8-MGATE-2)

`MMOPlayerController_C.ServerSetSpectatorLocation` is sent by the engine's client while its controller is
still in the spectating state, that is before it has its pawn (`APlayerController::SafeServerUpdateSpectatorState`,
`PlayerController.cpp` of Unreal Engine 5.8.2). Our wire logs hold it once at each of 29 joins. K363 (2):
it becomes an `expected` refusal if the official server answers nothing. It does not answer:

| Official recording | Joins | Calls | Server messages on the controller channel within 2 s after the call | A reply to the call? |
|---|---:|---:|---|---|
| 2026-12-04 zone capture (prototype `data/pcap-rpc-sequence.jsonl`, decoded) | 1 | 1 | +57 ms: `ClientRetryClientRestart`, `ClientSetViewTarget`, `Client_ReceiveSystemMessage`, `Client_LoadPlayer`, `Client_UpdateSequentialDetails`; +73 ms: `Client_UpdateServerTime`; +538 ms: a property update. No control message (the next one is the leave) | no |
| 2026-12-22 merged recording (capture tally of the 2026-12-17 build) | 3 | 0 | the same login answers: `ClientRetryClientRestart` 3, `ClientSetViewTarget` 6 | no call to answer |

- The client datagram that holds the call also holds `ServerCheckClientPossessionReliable`, `ServerVerifyViewTarget`,
  `AuthorizeEnterGame`, `Server_SetMyMacAddressAndHardwareID` and `ServerShortTimeout`. Each message of the server
  that follows answers one of these: `ClientRetryClientRestart` the possession check, `ClientSetViewTarget`
  `ServerVerifyViewTarget`, and the load, zone and time messages `AuthorizeEnterGame` (our server sends the same
  answers to the same calls). The 2026-12-22 recording has the same answers in the same numbers (one restart
  retry per join, two view targets per join: one with `ClientRestart`, one for `ServerVerifyViewTarget`) and no
  spectator call at all, so none of them depends on it.
- In the 2 s before the call the controller channel carried the login messages (`ClinetLoginPlayerController`,
  `ClientSetHUD` and the rest, 1.9 s before), `ClientRestart` with `ClientSetViewTarget`, `ClientSetCameraMode` and
  `ClientSetRotation` (1.6 s before), and `AntiCheatMessageToClient` (127 ms before). These come before the call,
  so none answers it.
- `ClientGotoState` and `ClientSetSpectatorWaiting`, the engine's own answers to a spectator update, are 0 in this
  recording and in the six official captures of `docs/phase-9/re-p9-240-k347-engine-rpc-absence.md`.
- The RE of the client's handler (P9-069, `docs/phase-9/re-p9-static-batch9.md`) finds no reply either; the RE
  peer confirmed on 2026-12-26 that the captures hold no s2c reply.
- **Reopened (2026-12-29, K398 (1)):** the official recordings of 2026-12-25 18:12:31, 19:04:32 and 2026-12-26
  02:17:36 hold the call once at a zone join each, still unanswered (`compare_catalog.py` section F). The refusal mark
  came off and the call is served: read, checked, taken without an answer and without a change, neither a refusal
  nor a violation (P11 follow-ups; test `ro-game::refusals`
  `the_spectator_location_of_every_login_is_taken_without_an_answer`).
- Limit: the 2026-12-04 capture is the only official one whose calls are decoded by name around the join; the
  later recordings are known by their tallies only.

So the record is an `expected` refusal without an answer (`refusal`, decision K363): it is counted in
`ro_refused_calls_total{level="expected"}`, it is no violation, whatever its body, and nothing is sent. The test is
`the_spectator_location_of_every_login_is_expected_and_counted` (`ro-game` `refusals`); the walk over every silent
refusal (`every_refused_call_is_counted_and_changes_nothing`) takes it too.

## K320: the streaming orders of Narun Tower

`MMOPlayerController_C.ClientFlushLevelStreaming`, `ClientUpdateLevelStreamingStatus` and
`ClientUpdateMultipleLevelsStreamingStatus` came from Phase 5 Task 5c (2026-12-25, K320). Our server leaves the
floors to the client: every sublevel of the tower is `LevelStreamingAlwaysLoaded` and the level sets
`bUseClientSideLevelStreamingVolumes` (`docs/phase-5/narun-tower.md` section 2). Unlike the other rows here, the
official server does send `ClientFlushLevelStreaming` (three times in the 2026-12-22 recording): `never_sent`
means that ours does not send it yet. The Phase 9 recording row P9-345 decides whether it is sent at the same
moment or stays out as `guessed`; the test `the_server_never_orders_a_floor` (`ro-game` `udp_join`) checks the
join, and `no_production_code_builds_a_message_that_is_never_sent` the sources.

## Task 14: control messages and calls of the engine's player controller

All 63 rows have **0 lines** in the wire logs. **Task 14 has put the treatment into the catalog and the code
(2026-12-22), except the rows marked "after Q3" and the server's half of `DebugText` and `NetPing`, `GameSpecific`,
`NetGUIDAssign` and `DestructionInfo`:** no decision allows a message of the server to be left out for good.

- **Served:** `ServerCheckClientPossession`, like its reliable twin. In the engine the twin calls it
  (`PlayerController.cpp`, 5.8.2); the client paces its own checks, the server answers each at once with
  `ClientRetryClientRestart` until the pawn is acknowledged.
- **Handled:** `Abort`, `Failure` and `SecurityViolation` from a client end its link; the player leaves by the ordinary
  leave with its final save when no new link comes within `udp_idle_timeout_ms`. (The engine's own server ignores
  `Abort`; nothing in Rise sends it.) `ActorChannelFailure` is counted once for each class and connection
  (`ro_actor_channel_failures_total{class}`) and logged as an error of ours; for the controller the link ends, as in
  the engine. `CloseReason` from a client is noted; the control channel's close, which follows, ends the link.
- `Failure` and `SecurityViolation` stay `stub`: the server does not send them. `CloseReason` is sent at a logout, a zone or
  channel change and a kick, just before the link closes, as the official server does at a session's end (P9-509,
  `zone/udp_join/close.rs`, `docs/phase-9/re-nmt-closereason.md`; its text `HostClosedConnection` is guessed).
- **Refused:** the rows with a level. Before the welcome a refused message also ends the login, because the engine
  takes only the message it waits for.

| Record | Direction | Lines | Proposal | Why |
|---|---|---:|---|---|
| `nmt:Abort` | c2s | 0 | handle (plan T14) | the client gave up a package; the plan closes the link with the final save |
| `nmt:ActorChannelFailure` | c2s | 0 | handle, count by class | the client could not build an actor we sent: our error. A player would miss that actor |
| `nmt:CloseReason` | both | 0 | handle | the client sends it when it leaves (5 in the captures); the server sends it only with a kick (T19) |
| `nmt:DebugText` | both | 0 | low / never sent | a debug text of the engine |
| `nmt:DestructionInfo` | s2c | 0 | open | needed as soon as a destroyed level actor must disappear, for example a castle gate (Phase 7) |
| `nmt:EncryptionAck` | c2s | 0 | low | only after an encryption the server never starts |
| `nmt:Failure` | s2c | 0 | handle (plan T14) | the server sends it before it closes a connection; a client that sends one is closed |
| `nmt:GameSpecific` | s2c | 0 | never sent | no use of it was found in Rise |
| `nmt:JoinSplit` | c2s | 0 | low | a second player on one screen |
| `nmt:NetGUIDAssign` | s2c | 0 | never sent | the server names its objects inside the bunches |
| `nmt:NetPing` | both | 0 | low / never sent | sent only when the engine's ping measurement is on |
| `nmt:PCSwap` | c2s | 0 | low | two players on one screen change places |
| `nmt:SecurityViolation` | s2c | 0 | handle (plan T14) | the engine writes it before it cuts a connection |
| `nmt:Skip` | c2s | 0 | low | an optional package is skipped |
| `rpc:MMOPlayerController_C.BeginClientSetSpectatorCamera` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientAckTimeDilation` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientAddTextureStreamingLoc` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientCancelPendingMapChange` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientClearCameraLensEffects` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientCommitMapChange` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientEndOnlineSession` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientForceGarbageCollection` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientGotoState` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientIgnoreLookInput` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientIgnoreMoveInput` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientMutePlayer` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientPlayForceFeedback_Internal` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientPlaySound` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientPlaySoundAtLocation` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientPrepareMapChange` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientPrestreamTextures` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientRepObjRef` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientReset` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientSetBlockOnAsyncLoading` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientSetCameraFade` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientSetCinematicMode` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientSetForceMipLevelsToBeResident` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientSetSpectatorWaiting` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientSetupNetworkPhysicsTimestamp` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientSpawnCameraLensEffect` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientSpawnGenericCameraLensEffect` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientStartCameraShake` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientStartOnlineSession` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientStopCameraShake` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientStopForceFeedback` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientTravelInternal` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientUnmutePlayer` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ClientUnmutePlayers` | s2c | 0 | never sent, after Q3 | a call of the engine's own player controller; no capture holds one |
| `rpc:MMOPlayerController_C.ServerBlockPlayer` | c2s | 0 | low | no caller found in the client's Blueprints; no Rise system uses it |
| `rpc:MMOPlayerController_C.ServerCamera` | c2s | 0 | low | the engine's `Camera` console command |
| `rpc:MMOPlayerController_C.ServerCheckClientPossession` | c2s | 0 | **serve, do not refuse** | the engine sends it by itself while the client has not taken over its pawn (`SafeServerCheckClientPossession`), for example on a slow connection; refused, the player could stay without control. Same answer as its reliable twin, which the server serves |
| `rpc:MMOPlayerController_C.ServerMutePlayer` | c2s | 0 | low | no caller found in the client's Blueprints; no Rise system uses it |
| `rpc:MMOPlayerController_C.ServerPause` | c2s | 0 | low | the engine's pause command; no caller found in the client's Blueprints |
| `rpc:MMOPlayerController_C.ServerRestartPlayer` | c2s | 0 | expected | the engine sends it at a click while the player has no pawn yet (`StartFire`) |
| `rpc:MMOPlayerController_C.ServerSendLatestAsyncPhysicsTimestamp` | c2s | 0 | low | only with the engine's asynchronous physics |
| `rpc:MMOPlayerController_C.ServerSetSpectatorWaiting` | c2s | 0 | low | no caller found in the client's Blueprints; no Rise system uses it |
| `rpc:MMOPlayerController_C.ServerUnblockPlayer` | c2s | 0 | low | no caller found in the client's Blueprints; no Rise system uses it |
| `rpc:MMOPlayerController_C.ServerUnmutePlayer` | c2s | 0 | low | no caller found in the client's Blueprints; no Rise system uses it |
| `rpc:MMOPlayerController_C.ServerUpdateCamera` | c2s | 0 | expected | the engine's camera manager can send it by itself (`PlayerCameraManager.cpp`) |
| `rpc:MMOPlayerController_C.ServerUpdateContainerVisibility` | c2s | 0 | low | no caller found in the client's Blueprints; no Rise system uses it |
| `rpc:MMOPlayerController_C.ServerViewNextPlayer` | c2s | 0 | expected | the engine sends it at a click while the player is a spectator (`StartFire`) |
| `rpc:MMOPlayerController_C.ServerViewPrevPlayer` | c2s | 0 | low | no caller found in the client's Blueprints; no Rise system uses it |
| `rpc:MMOPlayerController_C.ServerViewSelf` | c2s | 0 | low | no caller found in the client's Blueprints; no Rise system uses it |
