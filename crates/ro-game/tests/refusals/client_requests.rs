//! Requests of the client that have no system behind them (Phase 8 Tasks 20, 23, 24, 26 and 27): a chat
//! line outside the chat service, reports about the client itself, the special loot boxes, animations
//! for everybody, leftovers. All are refused without an answer.

use super::groups::{beside_an_npc, client_call, violations};
use super::nft::Captured;
use super::*;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;

/// `rpc` changes nothing and nobody hears of it; whether it counts as a violation.
async fn is_dropped<R: ro_protocol::rep::Rpc>(rpc: &R) -> bool {
    let (mut h, metrics) = beside_an_npc().await;
    let before = state(&h);
    let at = h.viewer_at();
    let mark = h.client.delivered.len();
    client_call(&mut h, rpc);
    h.update();
    let name = R::INFO.name;
    assert_eq!(state(&h), before, "{name}");
    assert_eq!(h.viewer_at(), at, "{name}");
    assert_eq!(h.client.delivered.len(), mark, "{name}");
    assert!(h.tcp.drain().await.is_empty(), "{name}");
    let refused: f64 = ["expected", "low", "medium", "high"]
        .iter()
        .map(|level| {
            let label = format!("level=\"{level}\"");
            sample(&metrics, "ro_refused_calls_total", &label)
        })
        .sum();
    assert_eq!(refused, 1.0, "vacuum guard: {name} arrived");
    violations(&metrics) > 0.0
}

/// A line that does not come over the chat service would go around the mute, the length and the rate
/// limits. The lines on TCP 0x27 end at the connection already (`endpoint/refusals.rs`). A whisper on the
/// zone connection is refused too (K384 (1)): its answer `Client_ReceivePMMessage` is never sent.
// covers: rpc:SocialSystemComponent_C.Server_CreateEmoteMessage
// covers: rpc:SocialSystemComponent_C.Server_CreatePrivateMessage
#[tokio::test]
async fn a_chat_line_over_the_zone_connection_reaches_nobody() {
    let line = social::ServerCreateEmoteMessageParams {
        message: Some(FString::new("waves")),
    };
    assert!(is_dropped(&line).await);
    let whisper = social::ServerCreatePrivateMessageParams {
        to_player_id: Some(1),
        message: Some(FString::new("hello")),
    };
    assert!(is_dropped(&whisper).await);
}

/// The client says by itself that a teleport is over, that its world is loaded or what it wants checked:
/// nothing follows from it, and an honest client is no offender.
// covers: rpc:ModularPlayerCharacter_C.TeleportFinishServer
// covers: rpc:MMOPlayerController_C.ServerNotifyLoadedWorld
// covers: rpc:MMOPlayerController_C.ServerRandomMacroCaptcha
// covers: rpc:MMOPlayerController_C.ServerCaptchaSystemLog
#[tokio::test]
async fn a_finished_teleport_report_moves_nobody() {
    assert!(!is_dropped(&pawn::TeleportFinishServerParams {}).await);
    let world = pc::ServerNotifyLoadedWorldParams {
        world_package_name: None,
    };
    assert!(!is_dropped(&world).await);
    assert!(!is_dropped(&pc::ServerRandomMacroCaptchaParams {}).await);
    assert!(!is_dropped(&pc::ServerCaptchaSystemLogParams {}).await);
}

const REPORTED_ADDRESS: &str = "192.0.2.77";

// covers: rpc:MMOPlayerController_C.SetClientType
#[tokio::test]
async fn the_address_a_client_reports_never_reaches_a_log() {
    let report = pc::SetClientTypeParams {
        client_type: Some(1),
        player_ip: Some(FString::new(REPORTED_ADDRESS)),
    };
    let (mut h, _metrics) = beside_an_npc().await;
    let log = Captured::default();
    {
        let _guard = log.install();
        client_call(&mut h, &report);
    }
    let text = log.text();
    assert!(text.contains("SetClientType"), "vacuum guard: {text}");
    assert!(!text.contains(REPORTED_ADDRESS), "in the log");
    assert!(!format!("{report:?}").contains(REPORTED_ADDRESS));
    assert!(!is_dropped(&report).await);
}

// covers: rpc:ModularPlayerCharacter_C.TryToLootBoxSpecialbox
// covers: rpc:ModularPlayerCharacter_C.LootItemSpecial rpc:MMOPlayerController_C.ItemBoxRec
#[tokio::test]
async fn a_special_box_call_gives_nothing() {
    let open = pawn::TryToLootBoxSpecialboxParams {
        target_box: Some(ObjectRef::new(42)),
    };
    assert!(is_dropped(&open).await);
    assert!(is_dropped(&pawn::LootItemSpecialParams { slot: Some(0) }).await);
    let trigger = pc::ItemBoxRecParams {
        trigger_player: None,
        trigger_actor: Some(ObjectRef::new(42)),
    };
    assert!(is_dropped(&trigger).await);
}

/// What a player could use against others or for itself: a console command, a maximum HP of its own
/// choice, an animation for everybody.
// covers: rpc:MMOPlayerController_C.ServerExecRPC rpc:MMOPlayerController_C.ServerRMC
// covers: rpc:SocialSystemComponent_C.TestOTPLambdaMethod
// covers: rpc:ModularPlayerCharacter_C.Server_SetAreaMaxHPBonus
// covers: rpc:ModularPlayerCharacter_C.serverRunMontage rpc:MMOPlayerController_C.ServerPlayerAnFx
// covers: rpc:MMOPlayerController_C.ServerSendPing
// covers: rpc:MMOPlayerController_C.ServerOpenSystemRemovePlayer
#[tokio::test]
async fn a_leftover_request_changes_nothing() {
    let command = pc::ServerExecRpcParams {
        msg: Some(FString::new("quit")),
    };
    assert!(is_dropped(&command).await);
    let bonus = pawn::ServerSetAreaMaxHpBonusParams {
        bonus_value: Some(100_000),
    };
    assert!(is_dropped(&bonus).await);
    assert!(is_dropped(&pc::ServerSendPingParams {}).await);
}

/// Phase 8 Task 27 (G-P4-94): the shop page of this server reads its orders again by itself, so a
/// request to reload the shop is refused (`low`) and answered with nothing.
// covers: rpc:MMOPlayerController_C.ServerPremiumReloadShop
#[tokio::test]
async fn a_shop_reload_request_is_refused() {
    let reload = pc::ServerPremiumReloadShopParams {
        id: Some(1),
        web_shop: Some(FString::new("shop")),
        crc_web_shop: None,
        gift_id: Some(0),
    };
    assert!(is_dropped(&reload).await);
}

/// Phase 9 (K383, group G11): the deal notice of the marketplace is the server's own half of a deal
/// (the own orders, the line, the refresh, `docs/phase-6/re-market.md`); no shipped client sends it, so
/// a client that does gets nothing of it and is counted (`low`).
// covers: rpc:ModularPlayerCharacter_C.NotifyAuctionHouseUser
#[tokio::test]
async fn a_deal_notice_from_a_client_is_refused() {
    assert!(is_dropped(&pawn::NotifyAuctionHouseUserParams {}).await);
}

/// Every ro_violations_total sample, whatever its kind.
fn every_violation(metrics: &PrometheusHandle) -> f64 {
    metrics
        .render()
        .lines()
        .filter(|l| l.starts_with("ro_violations_total"))
        .filter_map(|l| l.rsplit(' ').next())
        .filter_map(|v| v.parse::<f64>().ok())
        .sum()
}

/// Phase 8 Task 15 (K363, P8-MGATE-2): every client sends `ServerSetSpectatorLocation` once at its login,
/// while its controller has no pawn yet, and the official server answers nothing
/// (`docs/phase-8/refusals.md`). It is an `expected` refusal: counted once per call, no violation of any
/// kind, no answer, nothing changes, whatever its body is, and the log gets one `debug` line, no warning
/// (K385 section F: the recordings hold it once per session at load). Two logins: one with the body the
/// client sends, one with a body that does not decode.
// covers: rpc:MMOPlayerController_C.ServerSetSpectatorLocation
#[tokio::test]
async fn the_spectator_location_of_every_login_is_expected_and_counted() {
    let class = udp::CLASSES
        .iter()
        .find(|c| c.name == pc::ServerSetSpectatorLocationParams::CLASS)
        .unwrap();
    let index = RPCS
        .iter()
        .find(|r| {
            r.class == pc::ServerSetSpectatorLocationParams::CLASS
                && r.name == pc::ServerSetSpectatorLocationParams::NAME
        })
        .and_then(|r| r.index)
        .unwrap();
    let at_login = pc::ServerSetSpectatorLocationParams {
        new_loc: Some(ro_protocol::ue::Vector {
            x: 100.0,
            y: -200.0,
            z: 300.0,
        }),
        new_rot: Some(ro_protocol::ue::Rotator::from_degrees(0.0, 90.0, 0.0)),
    };
    let bodies = [
        ("the client's body", ue_client::call(&at_login, class)),
        ("one bit, no vector", field(class, index, 1)),
    ];
    let mut logins = 0u32;
    for (what, body) in bodies {
        let (mut h, metrics) = beside_an_npc().await;
        let before = state(&h);
        let at = h.viewer_at();
        let violations_before = every_violation(&metrics);
        let mark = h.client.delivered.len();
        let (channel, object) = target(&h, class);
        let bunch = h.client.object_calls(channel, &object, &[body]);
        // K385 section F: every client sends it at load, so it makes no noise in the log either.
        let log = crate::nft::Captured::default();
        let guard = log.install();
        h.send(&[bunch]);
        h.update();
        drop(guard);
        let text = log.text();
        assert!(
            !text.lines().any(|line| {
                (line.contains("WARN") || line.contains("ERROR"))
                    && (line.contains("refused") || line.contains("Spectator"))
            }),
            "{what}: no warning at load: {text}"
        );
        assert_eq!(
            text.lines()
                .filter(|line| line.contains("DEBUG") && line.contains("client request refused"))
                .count(),
            1,
            "{what}: one debug line, the vacuum guard of the capture: {text}"
        );
        assert_eq!(
            sample(&metrics, "ro_refused_calls_total", "level=\"expected\""),
            1.0,
            "{what}: counted once as expected"
        );
        for level in ["low", "medium", "high"] {
            let label = format!("level=\"{level}\"");
            assert_eq!(
                sample(&metrics, "ro_refused_calls_total", &label),
                0.0,
                "{what}: {level}"
            );
        }
        assert_eq!(violations(&metrics), 0.0, "{what}: no refused_call");
        assert_eq!(
            every_violation(&metrics),
            violations_before,
            "{what}: no violation of any kind"
        );
        assert_eq!(h.client.delivered.len(), mark, "{what}: no answer");
        assert!(h.tcp.drain().await.is_empty(), "{what}: no TCP answer");
        assert_eq!(state(&h), before, "{what}");
        assert_eq!(h.viewer_at(), at, "{what}");
        assert!(
            h.instance.udp_session(h.viewer).is_some(),
            "{what}: the link stays"
        );
        logins += 1;
    }
    // Vacuum guard: both logins ran their call.
    assert_eq!(logins, 2);
}
