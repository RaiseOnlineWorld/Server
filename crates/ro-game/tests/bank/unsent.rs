//! Requests that no shipped client sends (Phase 4 Task 35; K218 (2)): the first
//! item-change request `ServerChangeItem` (no Blueprint calls it, `docs/phase-4/re-item-services.md`)
//! and the `NPC_C` copies of both item-change requests (an NPC has no owning connection, so the engine
//! never sends a server RPC on it), and the flight state `UcusDurum` (the cooked pawn names it, but
//! nothing calls it; its server body would set the movement mode to flying). The server refuses each
//! one as a violation and changes nothing.
//! The banker of this harness gives the test an open `NPC_C` channel.

use super::*;
use crate::log_lines::LogLines;
use ro_net_ue::NetGuid;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::npc_c as npc;
use ro_protocol::tcp::ActorFlagUpdate;
use ro_protocol::wire_dump::{Flow, Outcome};

/// The client calls `rpc` on the `NPC_C` actor of `channel` (one tick).
fn npc_rpc<R: Rpc>(b: &mut Bank, channel: u32, rpc: &R) {
    let bunch =
        b.h.client
            .actor_calls(channel, true, &[call(rpc, &udp::NPC_C)]);
    b.h.send(&[bunch]);
}

/// Each request is a violation (`refused_call`, the table of decided refusals), and nothing changes or is answered: no
/// inventory list, no item transaction, no TCP record.
// covers: rpc:ModularPlayerCharacter_C.UcusDurum
// covers: rpc:ModularPlayerCharacter_C.ServerChangeItem rpc:NPC_C.ServerChangeItem rpc:NPC_C.ServerChangeItem_v2
#[tokio::test]
async fn requests_no_client_sends_are_refused() {
    let mut b = at_the_bank().await;
    b.set_items(&[(inv(0), sword(1)), (inv(1), potions(2, 5))]);
    b.h.tcp.drain().await;
    // The interest pass opens the level's NPCs after the join.
    b.h.update();
    let before = b.state();
    let banker = b.npc(BANKER);
    let channel = b.h.channel_of(NetGuid(banker.net_guid));
    // Vacuum guard: the items are there, the banker's channel is open and is not the pawn's, and no
    // violation was counted yet.
    assert_eq!(before.len(), 2);
    assert_ne!(channel, b.pawn);
    assert_eq!(b.violations("refused_call"), 0.0);
    let mark = b.mark();

    b.pawn_rpc(&pawn::ServerChangeItemParams {
        index: Some(1),
        is_bonus: true,
    });
    assert_eq!(b.violations("refused_call"), 1.0);
    npc_rpc(
        &mut b,
        channel,
        &npc::ServerChangeItemParams {
            index: Some(1),
            is_bonus: false,
        },
    );
    assert_eq!(b.violations("refused_call"), 2.0);
    npc_rpc(
        &mut b,
        channel,
        &npc::ServerChangeItemV2Params {
            item_slot_list: Some(vec![0, 1]),
            changer_index: Some(1),
            bonus_item_slot: Some(-1),
            is_bonus: false,
        },
    );
    assert_eq!(b.violations("refused_call"), 3.0);
    b.pawn_rpc(&pawn::UcusDurumParams { durum: true });
    assert_eq!(b.violations("refused_call"), 4.0);

    assert_eq!(b.state(), before);
    b.no_job();
    assert!(b.calls::<pawn::UpdateInventoryParams>(mark).is_empty());
    assert!(b.h.tcp.drain().await.is_empty());
}

/// A hundred of them in one packet: each is counted, one line tells the first, and the number of the rest
/// comes with the next line once its interval is over (Phase 4 Task 20, I-5; a decided refusal since Phase 8
/// Task 14, whose lines `refusal_log.rs` bounds).
#[tokio::test]
async fn a_flood_of_violations_writes_two_lines() {
    let mut b = at_the_bank().await;
    let lines = LogLines::default();
    let guard = lines.install();
    let flight = || {
        call(
            &pawn::UcusDurumParams { durum: true },
            &udp::MODULAR_PLAYER_CHARACTER_C,
        )
    };
    let bunch = b.h.client.actor_calls(b.pawn, true, &vec![flight(); 100]);
    b.h.send(&[bunch]);
    assert_eq!(b.violations("refused_call"), 100.0);
    let refused = ["WARN", "client request refused", "refused_call"];
    assert_eq!(lines.count(&refused), 1);
    b.h.clock.advance(std::time::Duration::from_secs(1));
    b.h.tick();
    assert_eq!(lines.count(&refused), 1, "not before its interval");
    b.h.clock
        .advance(ro_game::refusal_log::REFUSAL_LOG_INTERVAL);
    let bunch = b.h.client.actor_calls(b.pawn, true, &[flight()]);
    b.h.send(&[bunch]);
    drop(guard);
    assert_eq!(b.violations("refused_call"), 101.0);
    assert_eq!(lines.count(&refused), 2);
    assert_eq!(lines.count(&["client request refused", "repeats=99"]), 1);
}

/// The requests a client can send whose effect is not proven (K210 (5)): each arrives and is logged as
/// not served, nothing changes and nothing is answered. A client that sends one breaks no rule, so it
/// is no violation.
// covers: rpc:MMOPlayerController_C.ServerPlayerRocoItem tcp:0x11:actor_flag_update
#[tokio::test]
async fn unproven_requests_change_nothing() {
    let (wire, log) = WireDump::channel(4096);
    let mut b = at_the_bank_logged(wire).await;
    b.set_items(&[(inv(0), sword(1)), (inv(1), potions(2, 5))]);
    b.h.tcp.drain().await;
    let before = b.state();
    assert_eq!(before.len(), 2, "vacuum guard");
    let mark = b.mark();
    while log.try_recv().is_some() {}
    let traced = LogLines::default();
    let guard = traced.install();
    let controller = b.h.pc_channel();
    let bunch = b.h.client.actor_calls(
        controller,
        true,
        &[call(
            &pc::ServerPlayerRocoItemParams {
                itemslot: Some(1),
                item_num: Some(POTION.0),
            },
            &udp::MMO_PLAYER_CONTROLLER_C,
        )],
    );
    b.h.send(&[bunch]);
    b.h.send_tcp(TcpMessage::ActorFlagUpdate(ActorFlagUpdate {
        slot_flag: 1,
        item_instance_id: 1,
        kind_flag: 1,
    }));
    b.h.update();
    drop(guard);
    // Vacuum guard: each request arrived, was read and was not served. The instance gets a TCP message
    // decoded, so its line is the instance's own (opcode 0x11).
    let arrived: Vec<(&str, Outcome)> = std::iter::from_fn(|| log.try_recv())
        .filter(|event| event.flow == Flow::In)
        .map(|event| (event.record_id(), event.outcome))
        .collect();
    assert_eq!(
        arrived,
        [(
            "rpc:MMOPlayerController_C.ServerPlayerRocoItem",
            Outcome::NotServed
        )]
    );
    assert_eq!(traced.count(&["not served", "opcode=17"]), 1);
    assert_eq!(b.state(), before);
    b.no_job();
    assert!(b.calls::<pawn::UpdateInventoryParams>(mark).is_empty());
    assert!(b.h.tcp.drain().await.is_empty());
    for kind in ["unexpected_message", "malformed_packet"] {
        assert_eq!(b.violations(kind), 0.0, "{kind}");
    }
}
