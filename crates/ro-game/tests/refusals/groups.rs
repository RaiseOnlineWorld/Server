//! The groups of refused requests that need more than the walk over the table (Phase 8 Tasks 13, 15
//! and 16): the player's requests on an NPC, the engine's own movement and the developers' test
//! functions, each with real parameters.

use super::*;
use ro_game::player::Authority;
use ro_protocol::enums::CraftSytemType;
use ro_protocol::refusal::refused_rpc;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::npc_c as npc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::{VectorNetQuantize10, VectorNetQuantize100};

/// The client calls `rpc` on the object of its class ([`target`]), one tick.
pub(super) fn client_call<R: Rpc>(h: &mut Harness, rpc: &R) {
    let class = udp::CLASSES
        .iter()
        .find(|c| c.name == R::INFO.class)
        .unwrap();
    let (channel, object) = target(h, class);
    let bunch = h
        .client
        .object_calls(channel, &object, &[ue_client::call(rpc, class)]);
    h.send(&[bunch]);
}

/// A joined player next to [`NEAR_NPC`], whose channel is open, and the metrics of its instance.
pub(super) async fn beside_an_npc() -> (Harness, PrometheusHandle) {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut h =
        Harness::new_recorded(remote::seeded_level_setup(), &tuning(128, 0), &recorder).await;
    h.update();
    h.update();
    h.tcp.drain().await;
    (h, metrics)
}

pub(super) fn violations(metrics: &PrometheusHandle) -> f64 {
    sample(metrics, "ro_violations_total", "kind=\"refused_call\"")
}

/// Every request of the class `NPC_C` is a copy of a player's request, and the server serves none of
/// them (K207 (1)). A trade and a move with real values on an NPC's channel change neither the
/// player nor what any client sees of the NPC.
// covers: rpc:NPC_C.AddDeleteItemLogCPP rpc:NPC_C.AllSkillPointPreset rpc:NPC_C.AllStatPointPreset
// covers: rpc:NPC_C.AuctionHouse_Buy_Items rpc:NPC_C.AuctionHouse_Give_Items
// covers: rpc:NPC_C.AuctionHouse_Remove_BuyPazar_Items rpc:NPC_C.AuctionHouse_Remove_Items
// covers: rpc:NPC_C.BankaGoldIslemServer rpc:NPC_C.ChangeCapeSkinBonusType
// covers: rpc:NPC_C.PlayerServerSetRotation rpc:NPC_C.PointChangeServer
// covers: rpc:NPC_C.RobBagExpansionSlots rpc:NPC_C.ServerBagProcess rpc:NPC_C.ServerBankaIslem
// covers: rpc:NPC_C.ServerBuyPazarKurNative rpc:NPC_C.ServerGetAuctionMyOrders
// covers: rpc:NPC_C.ServerGetOfflineInventorySlotItem rpc:NPC_C.ServerGetofflineinventory
// covers: rpc:NPC_C.ServerMove rpc:NPC_C.ServerMoveDual rpc:NPC_C.ServerMoveDualHybridRootMotion
// covers: rpc:NPC_C.ServerMoveDualNoBase rpc:NPC_C.ServerMoveNoBase rpc:NPC_C.ServerMoveOld
// covers: rpc:NPC_C.ServerMovePacked rpc:NPC_C.ServerPazarKurNative
// covers: rpc:NPC_C.ServerPazarKurNativeV2 rpc:NPC_C.ServerPazarSatinAlNative
// covers: rpc:NPC_C.ServerTradeGold rpc:NPC_C.ServerTradeItem rpc:NPC_C.Server_ClientReviveReady
// covers: rpc:NPC_C.Server_Dungeon_Reset_Item rpc:NPC_C.Server_GetPartyDPSMetrics
// covers: rpc:NPC_C.Server_JewelryUpgradeRequest rpc:NPC_C.Server_ResetPartyDPSMetrics
// covers: rpc:NPC_C.Server_RewindableUpgradeRequest rpc:NPC_C.Server_SetAreaMaxHPBonus
// covers: rpc:NPC_C.Server_SetDisableXPGain rpc:NPC_C.Server_SetDisabledSkillUsage
// covers: rpc:NPC_C.SkillPointChangeServer rpc:NPC_C.bpf__RunOnServer__pf
#[tokio::test]
async fn a_player_call_on_an_npc_channel_is_refused() {
    let requests: Vec<_> = RPCS
        .iter()
        .filter(|r| r.class == "NPC_C" && r.direction == Dir::C2S)
        .collect();
    // Vacuum guard: the 41 rows of this task and the two of K218 (2).
    assert_eq!(requests.len(), 43);
    for request in requests {
        let refusal = refused_rpc(request.class, request.name)
            .unwrap_or_else(|| panic!("NPC_C.{} is not refused", request.name));
        assert!(refusal.is_silent(), "{}", refusal.record);
    }

    let (mut h, metrics) = beside_an_npc().await;
    let before = state(&h);
    let mark = h.client.delivered.len();
    client_call(
        &mut h,
        &npc::ServerTradeGoldParams {
            new_exchange_gold: Some(1),
        },
    );
    client_call(
        &mut h,
        &npc::ServerMoveNoBaseParams {
            timestamp: Some(1.0),
            in_accel: Some(VectorNetQuantize10::from_vector([0.0, 0.0, 0.0])),
            client_loc: Some(VectorNetQuantize100::from_vector([1.0, 2.0, 3.0])),
            compressed_move_flags: None,
            client_roll: None,
            view: None,
            client_movement_mode: Some(1),
        },
    );
    // A changed property of the NPC would reach the client with one of the next updates.
    h.update();
    assert_eq!(violations(&metrics), 2.0);
    assert_eq!(state(&h), before);
    assert_eq!(h.client.delivered.len(), mark);
    assert!(h.tcp.drain().await.is_empty());
}

/// The engine's own movement never moves a player: a move to a place far away and two turns leave the
/// position, the direction and everything else as they were, and no correction is sent. The change to
/// flying (`serverSetMovementMode`) is not in client build 2026-12-23: it has no field index, so the
/// client cannot send it (K248 keeps the record and its refusal).
// covers: rpc:ModularPlayerCharacter_C.PlayerServerSetRotation
// covers: rpc:ModularPlayerCharacter_C.ServerMove rpc:ModularPlayerCharacter_C.ServerMoveDual
// covers: rpc:ModularPlayerCharacter_C.ServerMoveDualHybridRootMotion
// covers: rpc:ModularPlayerCharacter_C.ServerMoveDualNoBase
// covers: rpc:ModularPlayerCharacter_C.ServerMoveNoBase rpc:ModularPlayerCharacter_C.ServerMoveOld
// covers: rpc:ModularPlayerCharacter_C.ServerMovePacked
// covers: rpc:ModularPlayerCharacter_C.ServerSetRotation
// covers: rpc:ModularPlayerCharacter_C.serverSetMovementMode
#[tokio::test]
async fn an_engine_move_never_changes_the_position() {
    let (mut h, metrics) = beside_an_npc().await;
    let before = state(&h);
    let at = h.viewer_at();
    let far = [f64::from(at.x) + 5_000.0, f64::from(at.y), f64::from(at.z)];
    let mark = h.client.delivered.len();
    client_call(
        &mut h,
        &pawn::ServerMoveNoBaseParams {
            timestamp: Some(1.0),
            in_accel: Some(VectorNetQuantize10::from_vector([100.0, 0.0, 0.0])),
            client_loc: Some(VectorNetQuantize100::from_vector(far)),
            compressed_move_flags: Some(1),
            client_roll: None,
            view: Some(1),
            client_movement_mode: Some(1),
        },
    );
    client_call(
        &mut h,
        &pawn::PlayerServerSetRotationParams {
            value: Some(200),
            yaw: Some(100.0),
        },
    );
    client_call(&mut h, &pawn::ServerSetRotationParams { value: Some(200) });
    assert_eq!(pawn::ServerSetMovementModeParams::INFO.index, None);
    assert!(
        refused_rpc(
            pawn::ServerSetMovementModeParams::INFO.class,
            pawn::ServerSetMovementModeParams::INFO.name
        )
        .is_some_and(|r| r.is_silent()),
        "the record stays refused"
    );
    assert_eq!(violations(&metrics), 3.0);
    assert_eq!(h.viewer_at(), at);
    assert_eq!(state(&h), before);
    assert_eq!(h.client.delivered.len(), mark);
    assert!(h.tcp.drain().await.is_empty(), "no correction");
}

/// The test functions of the developers do nothing, for a game master neither: the authority opens
/// no way around the table.
// covers: rpc:ModularPlayerCharacter_C.TeleportTest
// covers: rpc:ModularPlayerCharacter_C.bpf__RunOnServer__pf
// covers: rpc:MMOPlayerController_C.ServerToggleAILogging
// covers: rpc:SocialSystemComponent_C.Server_TestCraftingBonusSkill
// covers: rpc:SocialSystemComponent_C.Server_GetSpecificCommandStatus
#[tokio::test]
async fn a_test_call_from_a_gm_changes_nothing() {
    let (mut h, metrics) = beside_an_npc().await;
    let viewer = h.viewer;
    h.instance.player_mut(viewer).unwrap().authority = Authority::AuthorityGameMaster;
    let before = state(&h);
    assert_eq!(
        before.authority,
        Authority::AuthorityGameMaster,
        "vacuum guard"
    );
    let mark = h.client.delivered.len();
    client_call(
        &mut h,
        &pawn::TeleportTestParams {
            zone_number: Some(2),
            is_gm_join_pvp: false,
        },
    );
    client_call(&mut h, &pawn::BpfRunOnServerPfParams {});
    client_call(&mut h, &pc::ServerToggleAiLoggingParams {});
    client_call(
        &mut h,
        &social::ServerTestCraftingBonusSkillParams {
            f_rate_bonus: Some(100.0),
            craft_type: Some(CraftSytemType::FishCraft),
            bonus_type: Some(1),
        },
    );
    assert_eq!(violations(&metrics), 4.0);
    assert!(h.instance.player(viewer).is_some(), "no teleport");
    assert_eq!(state(&h), before);
    assert_eq!(h.client.delivered.len(), mark);
    assert!(h.tcp.drain().await.is_empty());
}

/// K136: the request for a channel's rules is refused, and its answer `Client_GetSpecificCommandStatus`
/// is never sent: nothing at all reaches the client, and nothing changes.
// covers: rpc:SocialSystemComponent_C.Client_GetSpecificCommandStatus
#[tokio::test]
async fn the_channel_rules_request_gets_no_answer() {
    let (mut h, metrics) = beside_an_npc().await;
    let before = state(&h);
    let mark = h.client.delivered.len();
    client_call(&mut h, &social::ServerGetSpecificCommandStatusParams {});
    h.update();
    // Vacuum guard: the request arrived and was counted as a refused one (`low`).
    assert_eq!(violations(&metrics), 1.0);
    assert_eq!(state(&h), before);
    assert_eq!(h.client.delivered.len(), mark, "no answer");
    assert!(h.tcp.drain().await.is_empty());
}

/// P9-561, K398 (1): `playerAt` has no caller in the client, so only a changed client sends it. It is refused
/// as `high`, answered by nothing, and changes nothing.
// covers: rpc:ModularPlayerCharacter_C.playerAt
#[tokio::test]
async fn a_player_at_call_is_refused_and_changes_nothing() {
    let (mut h, metrics) = beside_an_npc().await;
    let before = state(&h);
    let mark = h.client.delivered.len();
    assert_eq!(
        violations(&metrics),
        0.0,
        "vacuum guard: nothing refused yet"
    );
    client_call(&mut h, &pawn::PlayerAtParams {});
    h.update();
    assert_eq!(violations(&metrics), 1.0);
    assert!(
        refused_rpc(
            pawn::PlayerAtParams::INFO.class,
            pawn::PlayerAtParams::INFO.name
        )
        .is_some_and(|r| r.is_silent()),
        "a refused record that nothing answers"
    );
    assert_eq!(state(&h), before);
    assert_eq!(h.client.delivered.len(), mark, "no answer");
    assert!(h.tcp.drain().await.is_empty());
}
