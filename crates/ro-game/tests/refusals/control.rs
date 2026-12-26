//! The engine's control messages the server refuses (Phase 8 Task 14): the third dispatch point, after the
//! login. What ends a login before it is in `zone/udp_login.rs`.

use super::*;
use ro_protocol::nmt::{DebugText, EncryptionAck, JoinSplit, NetPing, NmtMessage, PcSwap, Skip};
use ro_protocol::refusal::{control_messages, control_name, refused_control};
use ro_protocol::ue::{Guid, UniqueNetId};

/// One message for every refused row.
fn refused() -> Vec<NmtMessage> {
    vec![
        NmtMessage::JoinSplit(JoinSplit {
            split_url: FString::new("?Name=Second"),
            unique_id: UniqueNetId::empty(),
        }),
        NmtMessage::Skip(Skip {
            package_guid: Guid([1, 2, 3, 4]),
        }),
        NmtMessage::PcSwap(PcSwap { child_index: 1 }),
        NmtMessage::EncryptionAck(EncryptionAck {}),
        NmtMessage::DebugText(DebugText {
            text: FString::new("text"),
        }),
        NmtMessage::NetPing(NetPing {
            ping_type: 0,
            payload_str: FString::new(""),
        }),
    ]
}

// covers: nmt:JoinSplit nmt:Skip nmt:PCSwap nmt:EncryptionAck nmt:DebugText nmt:NetPing
#[tokio::test]
async fn a_refused_control_message_is_counted_and_changes_nothing() {
    let messages = refused();
    // Vacuum guard: a new row needs its message here.
    let mut names: Vec<&str> = messages.iter().map(control_name).collect();
    names.sort_unstable();
    let rows: Vec<&str> = control_messages().iter().map(|(name, _)| *name).collect();
    assert_eq!(names, rows);

    let (mut h, metrics) = groups::beside_an_npc().await;
    let before = state(&h);
    let mark = h.client.delivered.len();
    for (n, msg) in (1u32..).zip(&messages) {
        assert!(refused_control(msg).is_some_and(|r| r.is_silent()));
        let bunch = h.client.control(std::slice::from_ref(msg));
        h.send(&[bunch]);
        assert_eq!(groups::violations(&metrics), f64::from(n), "{msg:?}");
    }
    assert_eq!(state(&h), before);
    assert_eq!(h.client.delivered.len(), mark, "no answer");
    assert!(
        h.instance.udp_session(h.viewer).is_some(),
        "the connection goes on"
    );
}
