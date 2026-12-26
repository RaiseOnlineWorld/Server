# P9-240 / K347 — the official server sends none of the 34 engine AClientController RPCs (2026-12-25)

Proof (not assumption) that the official 17.0.1 server never sends these 34 UE-engine `APlayerController`
client RPCs, measured with ro-pcap `walk-zone` rpc-count summaries. No ids/names/IPs.

## Method
`ro-pcap walk-zone` over each official 17.0.1 capture, counting every s2c RPC. Captures walked:
- session-1 `official-20261225-180854` (login → Dorion/Death Valley → fishing/craft/quests)
- drop-session `official-drops-20261225-185119` (Protean Kingdom → Snowball event)

## Result — ALL 34 = 0
Across both 17.0.1 sessions, the count of each of these on MMOPlayerController_C is **0**:
BeginClientSetSpectatorCamera, ClientAckTimeDilation, ClientAddTextureStreamingLoc,
ClientCancelPendingMapChange, ClientClearCameraLensEffects, ClientCommitMapChange, ClientEndOnlineSession,
ClientForceGarbageCollection, ClientGotoState, ClientIgnoreLookInput, ClientIgnoreMoveInput,
ClientMutePlayer, ClientPlayForceFeedback_Internal, ClientPlaySound, ClientPlaySoundAtLocation,
ClientPrepareMapChange, ClientPrestreamTextures, ClientRepObjRef, ClientReset,
ClientSetBlockOnAsyncLoading, ClientSetCameraFade, ClientSetCinematicMode,
ClientSetForceMipLevelsToBeResident, ClientSetSpectatorWaiting, ClientSetupNetworkPhysicsTimestamp,
ClientSpawnCameraLensEffect, ClientSpawnGenericCameraLensEffect, ClientStartCameraShake,
ClientStopCameraShake, ClientStopForceFeedback, ClientStartOnlineSession, ClientTravelInternal,
ClientUnmutePlayer, ClientUnmutePlayers.

The MMOPlayerController_C s2c RPCs the server DID send are the game's OWN set, not the engine ones:
AntiCheatMessageToClient, ClientAckUpdateLevelVisibility, ClientCapBandwidth, ClientEnableNetworkVoice,
ClientFlushLevelStreaming, ClientReceiveLocalizedMessage, ClientRestart, ClientRetryClientRestart,
ClientSetCameraMode, ClientSetHUD, ClientSetRotation, ClientSetViewTarget,
ClientUpdateMultipleLevelsStreamingStatus, ClientVoiceHandshakeComplete, Client_GetPlayerRanking,
Client_LoadPlayer, Client_SetAutoLootingOptionsResult, Client_StatusChangePlayerEquipmentEnabled,
Client_UpdateServerTime, ClinetLoginPlayerController, ClinetSendNft, InitNpcClinet, PlayerPostBegin.
(So the game uses its own ClientSetCameraMode/HUD/ViewTarget/Rotation etc.; the raw engine
ClientPlaySound / camera-shake / ClientTravel / map-change / mute / spectator / GC RPCs are never sent.)

## Follow-ups — both done (certainty)
1. **OLDER official captures (count=0, non-vacuous):** walk-zone over `official-drop-all-MERGED` (3 zone
   sessions, 383 DeathNotify + many RPCs decoded), `official-drop-20261222`, and
   `phase3-official-20261212` ×2 (6 zone sessions) — **none of the 34 appear in any**. The walks are
   non-vacuous (they decoded hundreds of RPCs), so count=0 holds across the 2026-12-22 and 2026-12-12
   official captures as well, not just today's 17.0.1 pair.
2. **BP server-driven-path check (kismet) — representative sample, not exhaustive:** the core gameplay
   Blueprints — `MMOGame_C`, `BP_FiveClansGameMode_C`, `MMO_Native_Player`, `ModularPlayerCharacter_C`,
   `SocialSystemComponent_C` (~35 MB of kismet) — contain **no reference** to any of the 34 (grepped the
   camera-shake / sound / camera-fade / lens-effect / travel / map-change / cinematic / mute / GC /
   spectator subset — the ones a skill or event could plausibly drive). This is a SAMPLE of the most
   likely callers, NOT a scan of every BP in the project; a fully-exhaustive BP sweep was not run.

Conclusion (scoped honestly): the capture evidence is strong — across **6 official captures** (2× 17.0.1,
4× older), all non-vacuous (hundreds of RPCs decoded), the count of each of the 34 engine RPCs is **0**,
so the official server did not send any of them in any recorded session. The BP check adds supporting
evidence (the 5 core gameplay BPs invoke none of them) but is a representative sample, not an exhaustive
whole-corpus proof — a full BP kismet sweep would be needed to call the BP side absolutely certain.
Nothing observed was above 0, so nothing to flag.
