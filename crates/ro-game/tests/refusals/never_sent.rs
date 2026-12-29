//! The answers the server never sends (catalog key `never_sent`; K112, K219 (7)) after the requests they
//! would answer: a player beside an NPC calls the player's requests on the NPC's channel (K207 (1): the
//! `NPC_C` copies), the engine's own movement on its pawn (K136: the server puts a player back with
//! s2c 0x05, not with the engine's corrections), the developers' test calls (K278: the debug draws and
//! the visual logger), the NFT requests (K206: NFT is not offered), a GM's drop test (K372 (1): its
//! request is not offered, so `Client_DropTestRequest` never answers it) and the spin board's wheels asked over UDP
//! (K397 (6): the spin itself is the clan socket's, so the two UDP spin results never come). Every RPC and TCP record the
//! client reads is checked against the generated table (`common/never_sent.rs`).

use super::groups::{beside_an_npc, client_call, violations};
use super::nft::mint;
use super::*;
use crate::unsent::{Seen, rows};
use ro_game::gm::NotOffered;
use ro_game::player::Authority;
use ro_protocol::enums::{EquipmentType, NftCostumeBonusTypes};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::npc_c as npc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::{VectorNetQuantize10, VectorNetQuantize100};
use std::time::Duration;

/// The refused requests of this test that count as violations: two on the NPC's channel, two moves
/// of the engine, three test calls and three NFT requests (the mint request is `expected`). The
/// engine's change to flying (`serverSetMovementMode`) is not in client build 2026-12-23: without a
/// field index the client cannot send it (`groups.rs`). The GM's drop test is no violation: a full GM
/// reads why it is not offered (Phase 8 Task 21).
const VIOLATIONS: f64 = 10.0;

/// The requests, then three seconds of acknowledged ticks: no answer of the table reaches the client.
// covers: rpc:NPC_C.AllPointChangeClinet rpc:NPC_C.AllSkillPointChangeClinet
// covers: rpc:NPC_C.BankaGoldIslemClinet rpc:NPC_C.ChangeAbilty rpc:NPC_C.ChangeExpClinet
// covers: rpc:NPC_C.ChangeGoldClinetSend rpc:NPC_C.ChangePlayerClass rpc:NPC_C.ChangePlayerHelper
// covers: rpc:NPC_C.ChangePlayerLevelMulticast rpc:NPC_C.ChangePlayerLvlClinet
// covers: rpc:NPC_C.ChangePlayerLvlMultiCast rpc:NPC_C.ClassChangeClinet
// covers: rpc:NPC_C.ClientAckGoodMove rpc:NPC_C.ClientAdjustPosition
// covers: rpc:NPC_C.ClientAdjustRootMotionPosition rpc:NPC_C.ClientAdjustRootMotionSourcePosition
// covers: rpc:NPC_C.ClientBankaToInventory rpc:NPC_C.ClientCheatFly rpc:NPC_C.ClientCheatGhost
// covers: rpc:NPC_C.ClientCheatWalk rpc:NPC_C.ClientMoveResponsePacked
// covers: rpc:NPC_C.ClientNativeNewOfflineShopItem rpc:NPC_C.ClientNativeOfflineShopInventorty
// covers: rpc:NPC_C.ClientReceiveAuctionMyOrders rpc:NPC_C.ClientReceiveLoot
// covers: rpc:NPC_C.ClientRefreshAuctionHouse rpc:NPC_C.ClientSpyMod
// covers: rpc:NPC_C.ClientVeryShortAdjustPosition rpc:NPC_C.ClientZblock
// covers: rpc:NPC_C.Client_ClanCapeSkinUpdate rpc:NPC_C.Client_ClanGradeUpdate
// covers: rpc:NPC_C.Client_CraftingProcessSpeedChange rpc:NPC_C.Client_GateTeleportCostError
// covers: rpc:NPC_C.Client_GiveResultEventCompeteMatchReward rpc:NPC_C.Client_JewelryUpgradeResult
// covers: rpc:NPC_C.Client_ResetPointCallback rpc:NPC_C.Client_RewindableUpgradeResult
// covers: rpc:NPC_C.Client_SetAreaMaxHPBonusResult rpc:NPC_C.Client_SkillPointPresetResult
// covers: rpc:NPC_C.Client_TeleportBlockStatusRep rpc:NPC_C.Client_UpdateClanBonusses
// covers: rpc:NPC_C.Client_UpdatePunishment rpc:NPC_C.Client_UpdateSkillCooldownReduceOrAdd
// covers: rpc:NPC_C.ClinetBagProcess rpc:NPC_C.ClinetNativeDeatNotice
// covers: rpc:NPC_C.ClinetPazarSatinAlNativeFailed rpc:NPC_C.ClinetPazarSatinAlNativeSuccesItem
// covers: rpc:NPC_C.ClinetPlayerClanDoneteNP rpc:NPC_C.ClinetTradeItemSuccesOwner
// covers: rpc:NPC_C.ClinetTradeItemSuccesTarget rpc:NPC_C.ClinetUpdateAngerGauge
// covers: rpc:NPC_C.DebugDrawCinet rpc:NPC_C.ExchangeAgreeTradeClinetSend
// covers: rpc:NPC_C.ExchangeCancelClinetSend rpc:NPC_C.ExchangeDecideClinetSend
// covers: rpc:NPC_C.MulticatCommandModeStop
// covers: rpc:NPC_C.MulticatNewGmMode rpc:NPC_C.PlayerMultiSetRotation rpc:NPC_C.PointChangeClinet
// covers: rpc:NPC_C.PvpWaitingUI rpc:NPC_C.ReadyActivateClinetSend rpc:NPC_C.ReadyDecideClinetSend
// covers: rpc:NPC_C.RootMotionDebugClientPrintOnScreen rpc:NPC_C.SendClientActionPointsChange
// covers: rpc:NPC_C.SendClinetBankaIslem rpc:NPC_C.SendClinetCollectionRacePlusAcceptResult
// covers: rpc:NPC_C.SendClinetCollectionRacePlusCompleteResult
// covers: rpc:NPC_C.SendClinetCollectionRacePlusPartyCountChange rpc:NPC_C.SendClinetLoyaltyChange
// covers: rpc:NPC_C.SendClinetUpdateCollectionRacePlusAll
// covers: rpc:NPC_C.SendClinetUpdateCollectionRacePlusFish
// covers: rpc:NPC_C.SendClinetUpdateCollectionRacePlusGather
// covers: rpc:NPC_C.SendClinetUpdateCollectionRacePlusTask rpc:NPC_C.SendClinetUpdateQuestTask
// covers: rpc:NPC_C.SendMyInfo rpc:NPC_C.SendSkillPoint rpc:NPC_C.ServerTradeItemFailedClinet
// covers: rpc:NPC_C.SetFiveClanCrystalClass rpc:NPC_C.SkillPointChangeClinet
// covers: rpc:NPC_C.SkillRangeDebugClient rpc:NPC_C.TradeRecvGoldChangeSuccesClinet
// covers: rpc:NPC_C.UpdateExpClinet rpc:NPC_C.UpdateInventoryNativeGiveItem
// covers: rpc:NPC_C.UpdateInventoryNativeRobItemClinet rpc:NPC_C.ahmedtest
// covers: rpc:NPC_C.bpf__MultiCast__pf rpc:NPC_C.bpf__runOnOwnerClinet__pf
// covers: rpc:NPC_C.sendPlayerDeathMatchInitPacket
// covers: rpc:MMOPlayerController_C.ClientSetLocation
// covers: rpc:ModularPlayerCharacter_C.ClientAckGoodMove
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustPosition
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustRootMotionPosition
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustRootMotionSourcePosition
// covers: rpc:ModularPlayerCharacter_C.ClientMoveResponsePacked
// covers: rpc:ModularPlayerCharacter_C.ClientVeryShortAdjustPosition
// covers: rpc:ModularPlayerCharacter_C.MulticastResetLocation
// covers: rpc:MMOPlayerController_C.OnServerStartedVisualLogger
// covers: rpc:ModularPlayerCharacter_C.DebugDrawCinet
// covers: rpc:ModularPlayerCharacter_C.RootMotionDebugClientPrintOnScreen
// covers: rpc:ModularPlayerCharacter_C.multiCastSetMovementMode
// covers: rpc:MMOPlayerController_C.ClinetSendDeleteNft
// covers: rpc:SocialSystemComponent_C.Client_GetNFTBonusChangeMenu
// covers: rpc:SocialSystemComponent_C.Client_NFTBonusSetResult
// covers: rpc:SocialSystemComponent_C.Client_DropTestRequest
// covers: rpc:SocialSystemComponent_C.Client_SpinBoardFailResult
// covers: rpc:SocialSystemComponent_C.Client_SpinBoardSuccessResult
#[tokio::test]
async fn no_refused_request_draws_an_answer_that_is_never_sent() {
    // The groups this test proves, read from the generated table (vacuum guard: the rows of each
    // decision that `docs/phase-8/refusals.md` lists).
    let copies = rows("K207", "rpc:NPC_C.");
    assert_eq!(copies.len(), 88, "{copies:?}");
    let mut engine = rows("K136", "rpc:ModularPlayerCharacter_C.");
    engine.extend(rows("K136", "rpc:MMOPlayerController_C."));
    assert_eq!(engine.len(), 8, "{engine:?}");
    let debug = rows("K278", "rpc:");
    assert_eq!(debug.len(), 4, "{debug:?}");
    let nft = rows("K206", "rpc:");
    assert_eq!(nft.len(), 3, "{nft:?}");
    let drop_test = rows("K372", "rpc:");
    assert_eq!(
        drop_test,
        ["rpc:SocialSystemComponent_C.Client_DropTestRequest"]
    );
    let spin = rows("K397", "rpc:");
    assert_eq!(
        spin,
        [
            "rpc:SocialSystemComponent_C.Client_SpinBoardFailResult",
            "rpc:SocialSystemComponent_C.Client_SpinBoardSuccessResult"
        ]
    );

    let (mut h, metrics) = beside_an_npc().await;
    let viewer = h.viewer;
    // The answers to the social component need the authorised entry; a game master's authority opens
    // no way around the table (`groups.rs`), so the test calls come from one. The drop test needs
    // one too: anybody else's call is an `unauthorized_gm` violation and reads nothing.
    h.authorize_entry();
    h.instance.player_mut(viewer).unwrap().authority = Authority::AuthorityGameMaster;
    let mut tcp = h.tcp.drain().await;

    // A player's requests on the NPC's channel (K207).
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
    // The engine's own movement on the pawn: a move 50 m away and a turn (K136, K278).
    let at = h.viewer_at();
    let far = [f64::from(at.x) + 5_000.0, f64::from(at.y), f64::from(at.z)];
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
    // The developers' test calls (K278).
    client_call(
        &mut h,
        &pawn::TeleportTestParams {
            zone_number: Some(2),
            is_gm_join_pvp: false,
        },
    );
    client_call(&mut h, &pawn::BpfRunOnServerPfParams {});
    client_call(&mut h, &pc::ServerToggleAiLoggingParams {});
    // The NFT requests (K206): the mint is answered, the rest refused without an answer.
    client_call(&mut h, &mint());
    client_call(
        &mut h,
        &pc::NativeServerNftEquipParams {
            nft_token_id: Some(1),
            type_value: Some(1),
        },
    );
    client_call(
        &mut h,
        &pc::NativeServerNftUnEquipParams {
            nft_token_id: Some(1),
        },
    );
    client_call(
        &mut h,
        &pc::ServerSetNftBonusParams {
            item_id: Some(1),
            slot: Some(EquipmentType::Head),
            bonus_type: Some(NftCostumeBonusTypes::BonusHp),
        },
    );
    // A GM's drop test (K372 (1)): a thousand tries after an emptied inventory, answered with a line.
    client_call(
        &mut h,
        &social::ServerDropTestRequestParams {
            p_target: Some(ObjectRef::new(0)),
            damege_higger: Some(ObjectRef::new(0)),
            test_count: Some(1_000),
            b_clear_inventory_before: true,
        },
    );
    // The spin board's wheels over UDP (K397 (6)): answered with the wheels, never with a spin result.
    client_call(&mut h, &social::ServerGetSpinboardGroupsParams {});
    let tick = Duration::from_millis(1000 / u64::from(crate::zone_join::TICK_HZ));
    for _ in 0..90 {
        h.clock.advance(tick);
        h.ack();
    }
    tcp.extend(h.tcp.drain().await);

    let seen = Seen::read(&h, &tcp);
    // Vacuum guards: every request arrived; the client read the NPC's and the pawn's channels, the
    // controller's calls (the entry's empty NFT list) and the component's (the mint's answer), and the
    // entry's TCP records.
    assert_eq!(violations(&metrics), VIOLATIONS);
    assert!(seen.bunches_of(&udp::NPC_C) > 0, "{:?}", seen.bunches);
    assert!(
        seen.bunches_of(&udp::MODULAR_PLAYER_CHARACTER_C) > 0,
        "{:?}",
        seen.bunches
    );
    assert!(
        seen.has("rpc:MMOPlayerController_C.ClinetSendNft"),
        "{:?}",
        seen.records
    );
    assert!(
        seen.has("rpc:SocialSystemComponent_C.Client_CharacterNFTMintResult"),
        "{:?}",
        seen.records
    );
    assert!(
        seen.has("rpc:SocialSystemComponent_C.Client_GetSpinboardGroups"),
        "{:?}",
        seen.records
    );
    assert!(seen.tcp_messages > 0);
    // The drop test arrived: the GM read why it is not offered, once.
    let drop_lines = tcp
        .iter()
        .filter(|m| {
            matches!(m, TcpMessage::WriteLogFromServer(line)
                if line.log_text.to_str().unwrap() == NotOffered::DropTest.text())
        })
        .count();
    assert_eq!(drop_lines, 1);
    let checked = seen.assert_none_never_sent();
    assert!(
        checked
            >= copies.len() + engine.len() + debug.len() + nft.len() + drop_test.len() + spin.len(),
        "{checked}"
    );
}
