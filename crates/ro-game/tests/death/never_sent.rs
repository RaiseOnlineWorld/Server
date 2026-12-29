//! The messages the server never sends (catalog key `never_sent`; K112, K219 (7)) in a fight: a monster
//! kills the viewer, another player kills the monster, the viewer revives in town. The monster's channel
//! carries none of the player's calls its class copies (K207 (1)), and the viewer is put back with
//! s2c 0x05 only, never with the engine's corrections, `ClientSetLocation` or s2c 0x02/0x01 (K136).
//! K398: the records the official sessions never held although a zone entry, hits, a death and a revive
//! happened there (s2c 0x07, 0x13/0x01, 0x15/0x01 and 0x15/0x03, 0x17, 0x36, 0x34/0x01, the zone reload,
//! the death notice, the engine messages, the monsters' multicasts, the beacon answers) do not come either.
//! Every RPC and TCP record the client reads is checked against the generated table
//! (`common/never_sent.rs`).

use std::time::Duration;

use glam::Vec3;
use ro_content::Nation;
use ro_game::unit::{Life, UnitRef};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;

use super::{apply, content, harness, hit, kill_viewer, later, other_player, transforms};
use crate::remote::VIEWER;
use crate::ue_client::call;
use crate::unsent::{Seen, rows};

/// A death, a kill and a revive, then three seconds of ticks: nothing of the table reaches the client.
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
// covers: rpc:NPC_C.sendPlayerDeathMatchInitPacket rpc:NPC_C.MulticatCommandModeStop
// covers: rpc:MMOPlayerController_C.ClientSetLocation
// covers: rpc:ModularPlayerCharacter_C.ClientAckGoodMove
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustPosition
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustRootMotionPosition
// covers: rpc:ModularPlayerCharacter_C.ClientAdjustRootMotionSourcePosition
// covers: rpc:ModularPlayerCharacter_C.ClientMoveResponsePacked
// covers: rpc:ModularPlayerCharacter_C.ClientVeryShortAdjustPosition
// covers: rpc:ModularPlayerCharacter_C.MulticastResetLocation tcp:0x02:position_set_facing_yaw
// covers: rpc:ModularPlayerCharacter_C.UpdateInventoryBanka rpc:SocialSystemComponent_C.ClinetGuiInviteUI
// covers: tcp:0x07:hp_set tcp:0x07:mp_set tcp:0x13:char_state_full_init tcp:0x15:name_message_hp_1
// covers: tcp:0x15:name_message_mp tcp:0x36:game_loading_screen tcp:0x17:client_mode_flag_toggle
// covers: tcp:0x34:item_durability_update_actor rpc:MMOPlayerController_C.ClinetTravelZone
// covers: rpc:MMOPlayerController_C.ClientMessage rpc:MMOPlayerController_C.ClientTeamMessage
// covers: rpc:ModularPlayerCharacter_C.ClinetDeatNotice
// covers: rpc:ChatAreaMaradon_C.ReloadZoneClinet rpc:ChatArea_Base_C.ReloadZoneClinet
// covers: rpc:NPC_C.MulticastAgreeReSpawmEmit rpc:NPC_C.MulticastAgreeReSpawmNiagara
// covers: rpc:NPC_C.Multi_PlayMontage rpc:NPC_C.Multi_PlaySound
// covers: rpc:MMOOnlineBeaconClientServer.ClientGetUserInfo
// covers: rpc:MMOOnlineBeaconClientServer.ClientGetUserInfoFailed
// covers: rpc:ModularPlayerCharacter_C.NationChangeTest rpc:ModularPlayerCharacter_C.RaceTest
// covers: rpc:ModularPlayerCharacter_C.LootNotificationMultiCast
// covers: rpc:ModularPlayerCharacter_C.MultiCastWeponDisable
// covers: rpc:ModularPlayerCharacter_C.Multi_PlayMontage rpc:ModularPlayerCharacter_C.Multi_PlaySound
#[tokio::test]
async fn a_fight_a_death_and_a_revive_send_no_never_sent_record() {
    // The groups this test proves, read from the generated table (vacuum guard: the rows of each
    // decision that `docs/phase-8/refusals.md` lists).
    let copies = rows("K207", "rpc:NPC_C.");
    assert_eq!(copies.len(), 88, "{copies:?}");
    let mut put_back = rows("K136", "rpc:ModularPlayerCharacter_C.");
    put_back.extend(rows("K136", "rpc:MMOPlayerController_C."));
    put_back.extend(rows("K136", "tcp:0x02:"));
    assert_eq!(put_back.len(), 9, "{put_back:?}");
    // K398: the records never seen in the official sessions although their triggers happened (a zone
    // entry, hits, a death, a revive in town), and the two test multicasts.
    let unseen = rows("K398", "");
    assert_eq!(unseen.len(), 23, "{unseen:?}");
    // K401 (4): four more of them on the player's pawn.
    let more = rows("K401", "rpc:ModularPlayerCharacter_C.");
    assert_eq!(more.len(), 4, "{more:?}");

    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer = h.viewer;
    let other = other_player(&mut h, VIEWER + Vec3::Y * 200.0, Nation::Karus);
    h.update();
    let mut tcp = h.tcp.drain().await;
    // The monster kills the viewer, the other player kills the monster.
    kill_viewer(&mut h, npc);
    h.ack();
    apply(
        &mut h,
        vec![hit(UnitRef::Player(other), UnitRef::Npc(npc), 1500)],
    );
    h.ack();
    assert!(!h.instance.npc(npc).unwrap().is_alive());
    tcp.extend(h.tcp.drain().await);
    // The dead dialog's town revive (`revive.rs`), then three seconds.
    later(&mut h, Duration::from_millis(11_280));
    let regene = call(
        &pawn::RegeneServerParams {},
        &udp::MODULAR_PLAYER_CHARACTER_C,
    );
    let channel = h.pawn_channel();
    let bunch = h.client.actor_calls(channel, true, &[regene]);
    h.send(&[bunch]);
    for _ in 0..30 {
        later(&mut h, Duration::from_millis(100));
    }
    tcp.extend(h.tcp.drain().await);

    let seen = Seen::read(&h, &tcp);
    // Vacuum guards: the monster's death on its channel, the viewer's revive on its pawn and its
    // transform in town over TCP.
    assert_eq!(
        h.instance.player(viewer).unwrap().player.unit.life,
        Life::Alive
    );
    assert!(seen.has("rpc:NPC_C.DeathNotify"), "{:?}", seen.records);
    assert!(
        seen.has("rpc:ModularPlayerCharacter_C.RespawnClient"),
        "{:?}",
        seen.records
    );
    assert!(!transforms(&tcp).is_empty(), "the revive's s2c 0x05");
    assert!(seen.bunches_of(&udp::NPC_C) > 0, "{:?}", seen.bunches);
    let checked = seen.assert_none_never_sent();
    assert!(
        checked >= copies.len() + put_back.len() + unseen.len() + more.len(),
        "{checked}"
    );
}
