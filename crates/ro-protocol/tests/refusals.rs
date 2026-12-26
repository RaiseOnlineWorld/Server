//! The lookups over the generated table of decided refusals (Phase 8 Task 2, `ro_protocol::refusal`).

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code"
)]

#[path = "refusals/never_sent.rs"]
mod never_sent_rows;

use ro_protocol::TcpMessage;
use ro_protocol::matrix::record;
use ro_protocol::refusal::{
    Answer, RefusalLevel, control_messages, never_sent, refused_message, refused_nmt, refused_rpc,
    refused_socketio, refused_tcp, rpcs, socketio_events, tcp_messages,
};
use ro_protocol::socketio::Service;
use ro_protocol::tcp::{PingKeepalive, PlayerChangeMountRequest};

/// Every row is found by its key, is `implemented` in the matrix (K219 (7)) and names a decision, a
/// reason and, when it has an answer, a record of the matrix.
#[test]
fn every_refusal_is_found_by_its_key_and_is_implemented() {
    let mut rows = Vec::new();
    for (class, name, refusal) in rpcs() {
        assert_eq!(refused_rpc(class, name), Some(refusal));
        rows.push(refusal);
    }
    for (name, refusal) in control_messages() {
        assert_eq!(refused_nmt(name), Some(refusal));
        rows.push(refusal);
    }
    rows.extend(tcp_messages());
    for (service, event, refusal) in socketio_events() {
        let service = Service::ALL
            .into_iter()
            .find(|s| s.name() == *service)
            .unwrap();
        assert!(
            service.client_events().contains(event),
            "{}",
            refusal.record
        );
        assert_eq!(refused_socketio(service, event), Some(refusal));
        rows.push(refusal);
    }
    // Vacuum guard: the first rows of K218 (2), four RPCs and one TCP message.
    assert!(rpcs().len() >= 4 && !tcp_messages().is_empty());
    for refusal in rows {
        let id = refusal.record;
        assert!(record(id).unwrap().is_implemented(), "{id}");
        assert!(refusal.decision.starts_with('K'), "{id}");
        assert!(!refusal.reason.is_empty(), "{id}");
        if let Answer::Record(answer) = refusal.answer {
            assert!(record(answer).is_some(), "{id}: {answer}");
        }
    }
    for row in never_sent() {
        assert!(record(row.record).unwrap().is_implemented());
    }
}

#[test]
fn a_known_refusal_has_its_level_decision_and_no_answer() {
    let rpc = refused_rpc("NPC_C", "ServerChangeItem_v2").unwrap();
    assert_eq!(rpc.record, "rpc:NPC_C.ServerChangeItem_v2");
    assert_eq!(
        (rpc.level, rpc.answer, rpc.decision),
        (RefusalLevel::Low, Answer::None, "K218")
    );
    assert!(rpc.is_silent());
    let mount = TcpMessage::PlayerChangeMountRequest(PlayerChangeMountRequest {
        mount_change_type: 0,
    });
    let refusal = refused_message(&mount).unwrap();
    assert_eq!(refusal.record, "tcp:0x33:player_change_mount_request");
    assert_eq!(refused_tcp(0x33, None), Some(refusal));
}

/// K376: the clan socket's `nation-change` and the engine's rename `ServerChangeName` are refused at level
/// `low` without an answer.
#[test]
fn the_k376_requests_are_refused_low_without_an_answer() {
    let nation = refused_socketio(Service::Clan, "nation-change").unwrap();
    assert_eq!(nation.record, "socketio:clan.c2s.nation_change");
    let rename = refused_rpc("MMOPlayerController_C", "ServerChangeName").unwrap();
    assert_eq!(rename.record, "rpc:MMOPlayerController_C.ServerChangeName");
    for refusal in [nation, rename] {
        assert_eq!(
            (refusal.level, refusal.answer, refusal.decision),
            (RefusalLevel::Low, Answer::None, "K376"),
            "{}",
            refusal.record
        );
        assert!(refusal.is_silent());
    }
    // The same event of another service and a served clan event are not refused.
    assert_eq!(refused_socketio(Service::Subevent, "nation-change"), None);
    assert_eq!(refused_socketio(Service::Clan, "get-server"), None);
    assert_eq!(refused_socketio(Service::Clan, ""), None);
}

/// The same function on another class, a served message and unknown keys are not refused.
#[test]
fn a_served_or_unknown_request_is_not_refused() {
    assert_eq!(
        refused_rpc("ModularPlayerCharacter_C", "ServerChangeItem_v2"),
        None
    );
    assert_eq!(refused_rpc("NPC_C", ""), None);
    assert_eq!(refused_rpc("", "ServerChangeItem_v2"), None);
    let ping = TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 1 });
    assert_eq!(refused_message(&ping), None);
    assert_eq!(refused_tcp(0x80, Some(1)), None);
    assert_eq!(refused_nmt("Hello"), None);
}
