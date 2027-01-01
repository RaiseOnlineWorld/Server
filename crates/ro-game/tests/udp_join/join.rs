//! The join sequence: NMT_Welcome, the player and world channels in the official order, the possession
//! check, the view target, AuthorizeEnterGame and the requests answered empty.

use super::*;

// covers: nmt:Welcome
#[tokio::test]
async fn welcome_names_the_level_and_the_game_mode() {
    let h = Harness::new().await;
    let msgs = h.client.control_messages();
    let welcome = msgs
        .iter()
        .find_map(|m| match m {
            NmtMessage::Welcome(w) => Some(w.clone()),
            _ => None,
        })
        .expect("NMT_Welcome");
    assert_eq!(
        welcome.level_name.to_text().unwrap(),
        "/Game/Maps/Dorion/L_Dorion"
    );
    assert_eq!(
        welcome.game_name.to_text().unwrap(),
        "/Game/MMO/Blueprints/GameModes/MMOGame.MMOGame_C"
    );
    assert_eq!(welcome.redirect_url.to_text().unwrap(), "");
}

/// K403 (1), P9-509: three control messages have no server-side trigger (UE 5.8 sends `NMT_NetGUIDAssign` from no
/// server code, `NMT_GameSpecific` only for a game that defines one, `NMT_DestructionInfo` only for a destroyed
/// level-placed actor): a whole join and a second of ticks send none of them.
// covers: nmt:NetGUIDAssign nmt:GameSpecific nmt:DestructionInfo
#[tokio::test]
async fn a_join_sends_no_control_message_without_a_server_trigger() {
    let mut h = Harness::new().await;
    h.join();
    for _ in 0..30 {
        h.tick();
    }
    // Every control message the client got decodes: `NMT_DestructionInfo` has no codec (its payload is an opaque
    // stream), so reading them all also proves that none came.
    let msgs = h.client.control_messages();
    assert!(
        msgs.iter().any(|m| matches!(m, NmtMessage::Welcome(_))),
        "vacuum guard: the client read the join's control messages"
    );
    let unsent: Vec<_> = msgs
        .iter()
        .filter(|m| {
            matches!(
                m,
                NmtMessage::NetGuidAssign(_) | NmtMessage::GameSpecific(_)
            )
        })
        .collect();
    assert!(unsent.is_empty(), "{unsent:?}");
}

// covers: nmt:Netspeed nmt:Join rpc:MMOPlayerController_C.ClinetLoginPlayerController
// covers: rpc:MMOPlayerController_C.ClientSetHUD
// covers: rpc:MMOPlayerController_C.ClientVoiceHandshakeComplete
// covers: rpc:MMOPlayerController_C.ClientEnableNetworkVoice
// covers: rpc:MMOPlayerController_C.ClientUpdateMultipleLevelsStreamingStatus
// covers: rpc:MMOPlayerController_C.ClientFlushLevelStreaming
// covers: rpc:MMOPlayerController_C.ClientCapBandwidth rpc:MMOPlayerController_C.ClinetSendNft
// covers: rpc:MMOPlayerController_C.ClientRestart rpc:MMOPlayerController_C.ClientSetViewTarget
// covers: rpc:MMOPlayerController_C.ClientSetCameraMode rpc:MMOPlayerController_C.ClientSetRotation
// covers: rpc:MMOPlayerController_C.PlayerPostBegin
// covers: rpc:MMOPlayerController_C.Client_SetAutoLootingOptionsResult
// covers: rpc:ModularPlayerCharacter_C.ChangeAbilty
#[tokio::test]
async fn join_opens_the_player_and_world_channels_in_the_official_order() {
    let mut h = Harness::new().await;
    h.join();
    assert_eq!(
        h.opens.len(),
        5,
        "PC, PlayerState, pawn, SocialGameState_C, WorldSettings"
    );
    let mut sequence = Vec::new();
    for d in h.client.actor_bunches() {
        let class = h.class_of(d.channel);
        for item in items(d, class) {
            sequence.push(match item {
                Item::Open => format!("open {}", class.name),
                Item::Props => format!("props {}", class.name),
                Item::Rpc(name, _) => name.to_owned(),
                Item::SubObject(guid) => format!("sub-object {guid}"),
                Item::SubRpc(guid, name, _) => format!("sub-object {guid} {name}"),
            });
        }
    }
    let expected = [
        "open MMOPlayerController_C",
        "props MMOPlayerController_C",
        "ClinetLoginPlayerController",
        "ClientSetHUD",
        "ClientVoiceHandshakeComplete",
        "ClientEnableNetworkVoice",
        "ClientUpdateMultipleLevelsStreamingStatus",
        "ClientFlushLevelStreaming",
        "ClientCapBandwidth",
        "ClinetSendNft",
        "open MMOPlayerState_C",
        "props MMOPlayerState_C",
        "ClientRestart",
        "ClientSetViewTarget",
        "ClientSetCameraMode",
        "ClientSetRotation",
        "open ModularPlayerCharacter_C",
        "props ModularPlayerCharacter_C",
        "ChangeAbilty",
        "PlayerPostBegin",
        "Client_SetAutoLootingOptionsResult",
        "props MMOPlayerController_C",
        "open SocialGameState_C",
        "props SocialGameState_C",
        "open WorldSettings",
        "props WorldSettings",
    ];
    assert_eq!(sequence, expected);
    // Values from the player and the catalog.
    let rpcs = h.rpcs_since(0);
    let get = |name: &str| rpcs.iter().find(|(_, n, ..)| *n == name).unwrap().2.clone();
    let cap = decode::<pc::ClientCapBandwidthParams>(&get("ClientCapBandwidth"));
    // K385 section F: the official status carries 1 bit, the list at its default (empty).
    let streaming = decode::<pc::ClientUpdateMultipleLevelsStreamingStatusParams>(&get(
        "ClientUpdateMultipleLevelsStreamingStatus",
    ));
    assert_eq!(streaming.level_statuses, None);
    let _flush = decode::<pc::ClientFlushLevelStreamingParams>(&get("ClientFlushLevelStreaming"));
    assert_eq!(cap.cap, Some(100_000));
    let login =
        decode::<pc::ClinetLoginPlayerControllerParams>(&get("ClinetLoginPlayerController"));
    assert_eq!(login.zone_number, Some(common::DORION));
    let id = h.instance.player_id(h.character).unwrap();
    let player = h.instance.player(id).unwrap().player.clone();
    let camera = login.camera_location.unwrap();
    assert_eq!(
        (camera.x, camera.y, camera.z),
        (
            f64::from(player.spawn_location.x),
            f64::from(player.spawn_location.y),
            f64::from(player.spawn_location.z)
        )
    );
    let ability = decode::<pawn::ChangeAbiltyParams>(&get("ChangeAbilty"));
    assert_eq!(ability.hp, Some(player.unit.health));
    assert_eq!(ability.max_hp, Some(player.unit.max_health));
    let voice = decode::<pc::ClientEnableNetworkVoiceParams>(&get("ClientEnableNetworkVoice"));
    assert_eq!(voice.b_enable, facts::UDP_JOIN_NETWORK_VOICE_ENABLED);
    assert_eq!(h.client.flush_dropped, 0);
}

// covers: rpc:MMOPlayerController_C.ServerCheckClientPossession
// covers: rpc:MMOPlayerController_C.ServerCheckClientPossessionReliable
// covers: rpc:MMOPlayerController_C.ClientRetryClientRestart
// covers: rpc:MMOPlayerController_C.ServerAcknowledgePossession
#[tokio::test]
async fn possession_check_is_answered_until_acknowledged() {
    let mut h = Harness::new().await;
    h.join();
    let pawn_guid = h.pawn_guid();
    let check = || {
        call(
            &pc::ServerCheckClientPossessionReliableParams {},
            pc_class(),
        )
    };

    let mark = h.mark();
    h.pc_call(&[check()]);
    let replies = h.rpcs_since(mark);
    assert_eq!(replies.len(), 1, "{replies:?}");
    assert_eq!(replies[0].1, "ClientRetryClientRestart");
    let retry = decode::<pc::ClientRetryClientRestartParams>(&replies[0].2);
    assert_eq!(retry.new_pawn.unwrap().net_guid, pawn_guid);

    // The engine's own check, unreliable and paced by the client, gets the same answer: a slow join
    // recovers by it. Both in one tick get one.
    let own = || call(&pc::ServerCheckClientPossessionParams {}, pc_class());
    for checks in [vec![own()], vec![own(), check(), own()]] {
        let mark = h.mark();
        h.pc_call(&checks);
        let replies = h.rpcs_since(mark);
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(replies[0].1, "ClientRetryClientRestart");
    }

    // A second check before the acknowledgement is answered again.
    let mark = h.mark();
    h.pc_call(&[check()]);
    assert_eq!(h.rpcs_since(mark).len(), 1);

    let ack = call(
        &pc::ServerAcknowledgePossessionParams {
            p: Some(ObjectRef::new(pawn_guid)),
        },
        pc_class(),
    );
    let mark = h.mark();
    h.pc_call(&[ack, check(), own()]);
    assert!(
        h.rpcs_since(mark).is_empty(),
        "no retry after the acknowledgement"
    );
}

// covers: rpc:MMOPlayerController_C.ServerVerifyViewTarget
#[tokio::test]
async fn verify_view_target_gets_the_pawn_as_view_target() {
    let mut h = Harness::new().await;
    h.join();
    let pawn_guid = h.pawn_guid();
    let mark = h.mark();
    h.pc_call(&[call(&pc::ServerVerifyViewTargetParams {}, pc_class())]);
    let replies = h.rpcs_since(mark);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].1, "ClientSetViewTarget");
    let view = decode::<pc::ClientSetViewTargetParams>(&replies[0].2);
    assert_eq!(view.a.unwrap().net_guid, pawn_guid);
}

// covers: rpc:MMOPlayerController_C.ServerSetSpectatorLocation
#[tokio::test]
async fn spectator_location_gets_no_answer_and_the_link_stays() {
    // The official server answers nothing (Phase 8 Task 15, K363; the recordings of 2026-12-25 and
    // 2026-12-26): since the row reopened (K398 (1)) the call is served and taken without an answer, so
    // nothing is sent, the link stays open and the next call is answered as usual. No refusal and no
    // violation: `ro-game::refusals` `the_spectator_location_of_every_login_is_taken_without_an_answer`.
    let mut h = Harness::new().await;
    h.join();
    let mark = h.mark();
    h.pc_call(&[call(
        &pc::ServerSetSpectatorLocationParams {
            new_loc: Some(ro_protocol::ue::Vector {
                x: 100.0,
                y: -200.0,
                z: 300.0,
            }),
            new_rot: Some(ro_protocol::ue::Rotator::from_degrees(0.0, 90.0, 0.0)),
        },
        pc_class(),
    )]);
    assert!(h.rpcs_since(mark).is_empty());
    assert!(h.closed.is_empty());
    h.pc_call(&[call(&pc::ServerVerifyViewTargetParams {}, pc_class())]);
    let replies = h.rpcs_since(mark);
    assert_eq!(replies.len(), 1, "vacuum guard: the link still answers");
    assert_eq!(replies[0].1, "ClientSetViewTarget");
}

// covers: rpc:MMOPlayerController_C.AuthorizeEnterGame rpc:MMOPlayerController_C.Client_LoadPlayer
// covers: rpc:MMOPlayerState_C.SetZoneName rpc:MMOPlayerController_C.Client_UpdateServerTime
#[tokio::test]
async fn authorize_enter_game_gets_load_player_zone_name_and_time() {
    let mut h = Harness::new().await;
    h.join();
    let mark = h.mark();
    h.pc_call(&[call(&pc::AuthorizeEnterGameParams {}, pc_class())]);
    let replies = h.rpcs_since(mark);
    let names: Vec<&str> = replies.iter().map(|r| r.1).collect();
    assert_eq!(
        names,
        [
            "Client_LoadPlayer",
            "SetZoneName",
            "Client_UpdateServerTime"
        ]
    );
    assert_eq!(replies[0].0, h.pc());
    assert_eq!(replies[1].0, h.ps());
    assert_eq!(replies[2].0, h.pc());
    let zone = decode::<ps::SetZoneNameParams>(&replies[1].2);
    assert_eq!(zone.zone_name.unwrap().to_text().unwrap(), "Dorion 1");
    assert_eq!(zone.zone_number, Some(common::DORION));
    assert!(!zone.is_event_zone);
    let time = decode::<pc::ClientUpdateServerTimeParams>(&replies[2].2);
    assert_eq!(
        time.dt_server_time.unwrap().ticks,
        facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS + START_MS * facts::UDP_DATE_TIME_TICKS_PER_MS
    );
    // Client_UpdateServerTime leaves in a datagram of its own, after the other replies.
    assert!(
        replies[2].3 > replies[1].3,
        "server time in a later datagram"
    );
    let alone = h
        .client
        .delivered
        .iter()
        .filter(|d| d.datagram == replies[2].3)
        .count();
    assert_eq!(alone, 1, "no other bunch shares the server time's datagram");
}

// covers: tcp:0x31:inventory_full_sync
#[tokio::test]
async fn authorize_enter_game_sends_0x31_once() {
    let mut h = Harness::new().await;
    h.join();
    assert!(
        h.tcp.drain().await.is_empty(),
        "nothing on TCP before the authorisation"
    );
    let mark = h.mark();
    h.pc_call(&[call(&pc::AuthorizeEnterGameParams {}, pc_class())]);
    assert_eq!(h.rpcs_since(mark).len(), 3);
    // The 0x31 travels in the zlib envelope (0x04) when large (Task 18/32 framing). Every message
    // up to it within the long wait (a compressed frame is written off the async worker, which can
    // take longer than the drain's short wait under load), then whatever follows.
    let is_sync = |m: &TcpMessage| format!("{m:?}").contains("InventoryFullSync(");
    let mut tcp = Vec::new();
    while !tcp.iter().any(is_sync) {
        tcp.push(h.tcp.recv().await);
    }
    tcp.extend(h.tcp.drain().await);
    let syncs = tcp.iter().filter(|m| is_sync(m)).count();
    assert_eq!(syncs, 1, "one 0x31 after AuthorizeEnterGame: {tcp:?}");

    // A repeat is not answered again, on either connection, and is a Low violation (G-Q-45). It is the
    // player's first unexpected message, so its line is its own and not folded into a "violations
    // repeated" count (one line a period for each player and kind, G-P8-34).
    h.clock.advance(Duration::from_secs(1));
    let (logs, _logs) = capture_logs();
    let mark = h.mark();
    h.pc_call(&[call(&pc::AuthorizeEnterGameParams {}, pc_class())]);
    assert!(h.rpcs_since(mark).is_empty(), "no second UDP answer");
    assert!(h.tcp.drain().await.is_empty(), "no second 0x31");
    let text = logs.text();
    let repeated: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("AuthorizeEnterGame repeated"))
        .collect();
    assert_eq!(repeated.len(), 1, "{text}");
    assert!(
        repeated[0].contains("kind=\"unexpected_message\"")
            && repeated[0].contains("severity=\"low\""),
        "{text}"
    );
}

/// A thread-local subscriber that captures every line; the harness ticks the instance on the test's
/// thread.
fn capture_logs() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (captured, tracing::subscriber::set_default(subscriber))
}

/// U5 (`docs/phase-9/re-u4-u7-rpc-answer-sides.md`, corrected by RE b7c09dcca): `ClinetGameEventEnter` is answered with
/// the zone's event status map; asked twice in one packet, once.
// covers: rpc:MMOPlayerController_C.ClinetGameEventEnter
#[tokio::test]
async fn the_game_event_enter_is_answered_with_the_event_status_map() {
    let mut h = Harness::new().await;
    h.join();
    let mark = h.mark();
    let enter = || call(&pc::ClinetGameEventEnterParams {}, pc_class());
    h.pc_call(&[enter(), enter()]);
    let replies = h.rpcs_since(mark);
    let names: Vec<&str> = replies.iter().map(|r| r.1).collect();
    assert_eq!(names, ["ClientRecvEventStatusMap"]);
    let events = decode::<ps::ClientRecvEventStatusMapParams>(&replies[0].2);
    assert!(events.client_events_status.unwrap_or_default().is_empty());
}

// covers: rpc:MMOPlayerState_C.ServerGetEventStatusMap
// covers: rpc:MMOPlayerState_C.ClientRecvEventStatusMap rpc:ModularPlayerCharacter_C.GetServerQuest
// covers: rpc:ModularPlayerCharacter_C.UpdateAcceptedCompletedQuests
// covers: rpc:ModularPlayerCharacter_C.ClientReciveAnimalsInfo
// covers: rpc:ModularPlayerCharacter_C.ClientReciveCraftInfo
// covers: rpc:ModularPlayerCharacter_C.ClinetRecvSkillOpen
// covers: rpc:ModularPlayerCharacter_C.ClientExternalBonusInfo
#[tokio::test]
async fn event_status_and_quest_requests_are_answered_empty() {
    let mut h = Harness::new().await;
    h.join();
    let mark = h.mark();
    let ps_channel = h.ps();
    let pawn_channel = h.pawn();
    let a = h.client.actor_calls(
        ps_channel,
        true,
        &[call(
            &ps::ServerGetEventStatusMapParams {},
            &udp::MMO_PLAYER_STATE_C,
        )],
    );
    let b = h.client.actor_calls(
        pawn_channel,
        true,
        &[call(
            &pawn::GetServerQuestParams {},
            &udp::MODULAR_PLAYER_CHARACTER_C,
        )],
    );
    h.send(&[a, b]);
    let replies = h.rpcs_since(mark);
    let names: Vec<&str> = replies.iter().map(|r| r.1).collect();
    assert_eq!(
        names,
        [
            "ClientRecvEventStatusMap",
            "UpdateAcceptedCompletedQuests",
            "ClientReciveAnimalsInfo",
            "ClientReciveCraftInfo",
            "ClinetRecvSkillOpen",
            "ClientExternalBonusInfo",
        ]
    );
    let events = decode::<ps::ClientRecvEventStatusMapParams>(&replies[0].2);
    assert!(events.client_events_status.unwrap_or_default().is_empty());
    let craft = decode::<pawn::ClientReciveCraftInfoParams>(&replies[3].2);
    let rows = craft.new_craft_info.unwrap_or_default();
    // E2E-A m-3: the official initial list, one row per CraftSytemType 0..18, zero experience and
    // duration; the client derives level 1 from it and the crafting-tool equip gate passes.
    assert_eq!(rows.len(), 19, "one craft row per CraftSytemType 0..18");
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(
            u8::from(row.c_type),
            u8::try_from(index).expect("index below 19"),
            "cType {index}"
        );
        assert_eq!(row.c_xp, 0, "cXP of cType {index}");
        assert_eq!(row.time_duration, 0, "TimeDuration of cType {index}");
    }
}

#[tokio::test]
async fn anticheat_and_sequential_details_are_never_sent() {
    let mut h = Harness::new().await;
    h.join();
    let pawn_guid = h.pawn_guid();
    h.pc_call(&[
        call(
            &pc::ServerCheckClientPossessionReliableParams {},
            pc_class(),
        ),
        call(&pc::ServerVerifyViewTargetParams {}, pc_class()),
        call(&pc::AuthorizeEnterGameParams {}, pc_class()),
        call(&pc::ServerShortTimeoutParams {}, pc_class()),
    ]);
    h.pc_call(&[call(
        &pc::ServerAcknowledgePossessionParams {
            p: Some(ObjectRef::new(pawn_guid)),
        },
        pc_class(),
    )]);
    for _ in 0..90 {
        h.clock
            .advance(Duration::from_millis(1000 / u64::from(TICK_HZ)));
        h.tick();
    }
    let names: Vec<&str> = h.rpcs_since(0).iter().map(|r| r.1).collect();
    // Vacuum guard: the join (13 calls) and the replies (5) were seen.
    assert!(names.len() >= 18, "{names:?}");
    assert!(names.contains(&"Client_UpdateServerTime"), "{names:?}");
    for never in ["AntiCheatMessageToClient", "Client_UpdateSequentialDetails"] {
        assert!(!names.contains(&never), "{never} was sent");
    }
}

/// K276 (1): the calls of the engine's own player controller that Rise does not use (camera, map
/// change, textures, sound, voice mute, session) stay out. A join and three seconds of ticks send none
/// of them. The list is the catalog's own (`never_sent` with K276), so a row added there is checked here.
// covers: rpc:MMOPlayerController_C.BeginClientSetSpectatorCamera
// covers: rpc:MMOPlayerController_C.ClientAckTimeDilation
// covers: rpc:MMOPlayerController_C.ClientAddTextureStreamingLoc
// covers: rpc:MMOPlayerController_C.ClientCancelPendingMapChange
// covers: rpc:MMOPlayerController_C.ClientClearCameraLensEffects
// covers: rpc:MMOPlayerController_C.ClientCommitMapChange
// covers: rpc:MMOPlayerController_C.ClientEndOnlineSession
// covers: rpc:MMOPlayerController_C.ClientForceGarbageCollection
// covers: rpc:MMOPlayerController_C.ClientGotoState rpc:MMOPlayerController_C.ClientIgnoreLookInput
// covers: rpc:MMOPlayerController_C.ClientIgnoreMoveInput rpc:MMOPlayerController_C.ClientMutePlayer
// covers: rpc:MMOPlayerController_C.ClientPlayForceFeedback_Internal
// covers: rpc:MMOPlayerController_C.ClientPlaySound rpc:MMOPlayerController_C.ClientPlaySoundAtLocation
// covers: rpc:MMOPlayerController_C.ClientPrepareMapChange
// covers: rpc:MMOPlayerController_C.ClientPrestreamTextures rpc:MMOPlayerController_C.ClientRepObjRef
// covers: rpc:MMOPlayerController_C.ClientReset rpc:MMOPlayerController_C.ClientSetBlockOnAsyncLoading
// covers: rpc:MMOPlayerController_C.ClientSetCameraFade
// covers: rpc:MMOPlayerController_C.ClientSetCinematicMode
// covers: rpc:MMOPlayerController_C.ClientSetForceMipLevelsToBeResident
// covers: rpc:MMOPlayerController_C.ClientSetSpectatorWaiting
// covers: rpc:MMOPlayerController_C.ClientSetupNetworkPhysicsTimestamp
// covers: rpc:MMOPlayerController_C.ClientSpawnCameraLensEffect
// covers: rpc:MMOPlayerController_C.ClientSpawnGenericCameraLensEffect
// covers: rpc:MMOPlayerController_C.ClientStartCameraShake
// covers: rpc:MMOPlayerController_C.ClientStartOnlineSession
// covers: rpc:MMOPlayerController_C.ClientStopCameraShake
// covers: rpc:MMOPlayerController_C.ClientStopForceFeedback
// covers: rpc:MMOPlayerController_C.ClientTravelInternal rpc:MMOPlayerController_C.ClientUnmutePlayer
// covers: rpc:MMOPlayerController_C.ClientUnmutePlayers
#[tokio::test]
async fn the_engine_calls_rise_does_not_use_are_never_sent() {
    let unused: Vec<&str> = ro_protocol::refusal::never_sent()
        .iter()
        .filter(|row| row.decision == "K276")
        .filter_map(|row| row.record.strip_prefix("rpc:MMOPlayerController_C."))
        .collect();
    // Vacuum guard: the 34 rows that `docs/phase-8/refusals.md` (Task 14) marks "after Q3".
    assert_eq!(unused.len(), 34, "{unused:?}");
    let mut h = Harness::new().await;
    h.join();
    for _ in 0..90 {
        h.clock
            .advance(Duration::from_millis(1000 / u64::from(TICK_HZ)));
        h.tick();
    }
    let names: Vec<&str> = h.rpcs_since(0).iter().map(|r| r.1).collect();
    // Vacuum guard: the controller's own calls of the join were seen.
    assert!(names.contains(&"ClientRestart"), "{names:?}");
    for name in unused {
        assert!(!names.contains(&name), "{name} was sent");
    }
}
