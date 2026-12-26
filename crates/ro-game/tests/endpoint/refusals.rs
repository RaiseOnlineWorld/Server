//! The TCP messages the server refuses on purpose (Phase 8 Task 2, `ro_protocol::refusal`): the
//! connection counts each one and, for a refusal without an answer, drops it before the instance.

use super::*;
use ro_protocol::refusal::{refused_message, tcp_messages};
use ro_protocol::tcp::{
    ActorFlagUpdate, ChatClanSend, ChatGeneralSend, ChatGmNotice, ChatPrivateSend, ChatSaySend,
    ChatYellSend, PlayerChangeMountRequest,
};

/// A valid message of the refused record `record`. A new row of the table needs one here.
fn message(record: &str) -> TcpMessage {
    match record {
        "tcp:0x33:player_change_mount_request" => {
            TcpMessage::PlayerChangeMountRequest(PlayerChangeMountRequest {
                mount_change_type: 1,
            })
        }
        "tcp:0x11:actor_flag_update" => TcpMessage::ActorFlagUpdate(ActorFlagUpdate {
            slot_flag: 1,
            item_instance_id: 2,
            kind_flag: 3,
        }),
        "tcp:0x27:chat_say_send" => TcpMessage::ChatSaySend(ChatSaySend {
            message: "say".into(),
        }),
        "tcp:0x27:chat_yell_send" => TcpMessage::ChatYellSend(ChatYellSend {
            message: "yell".into(),
        }),
        "tcp:0x27:chat_general_send" => TcpMessage::ChatGeneralSend(ChatGeneralSend {
            message: "general".into(),
        }),
        "tcp:0x27:chat_clan_send" => TcpMessage::ChatClanSend(ChatClanSend {
            message: "clan".into(),
        }),
        "tcp:0x27:chat_private_send" => TcpMessage::ChatPrivateSend(ChatPrivateSend {
            message: "private".into(),
            target_player_id: 2,
        }),
        "tcp:0x27:chat_gm_notice" => TcpMessage::ChatGmNotice(ChatGmNotice {
            message: "notice".into(),
        }),
        other => panic!("give this test a message of the refused record {other}"),
    }
}

/// Every refused TCP message, sent twice: both are counted, neither reaches the instance and the
/// client gets no answer; the connection lives on. A message with an answer does reach the instance,
/// which answers it (its own test).
// covers: tcp:0x33:player_change_mount_request tcp:0x11:actor_flag_update
// covers: tcp:0x27:chat_say_send tcp:0x27:chat_yell_send tcp:0x27:chat_general_send
// covers: tcp:0x27:chat_clan_send tcp:0x27:chat_private_send tcp:0x27:chat_gm_notice
#[tokio::test]
async fn every_refused_tcp_message_is_counted_and_reaches_no_instance() {
    let mut f = fixture().await;
    let (account, character, key) = f.selected("Ali").await;
    let (addr, metrics) = start_tcp(&f);
    let mut client = TcpClient::connect(addr).await;
    client
        .send(&login(
            account.id.0,
            character,
            &account.login_name,
            key.as_str(),
        ))
        .await;
    let _join = expect_join(f.next_input().await);
    // Vacuum guard: the mount request, the ended buff and six ways to chat.
    assert_eq!(tcp_messages().len(), 8);
    let counted = |metrics: &PrometheusHandle, level: &str| {
        sample_opt(
            metrics,
            "ro_refused_calls_total",
            &[&format!("level=\"{level}\"")],
        )
        .unwrap_or(0.0)
    };
    for (round, refusal) in (1u64..).zip(tcp_messages()) {
        let msg = message(refusal.record);
        assert_eq!(refused_message(&msg), Some(refusal), "the lookup finds it");
        let level = refusal.level.as_str();
        let before = counted(&metrics, level);
        for _ in 0..2 {
            client.send(&msg).await;
        }
        // The next message the instance gets: the refused ones were read before it.
        let ping = TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: round });
        client.send(&ping).await;
        if !refusal.is_silent() {
            for _ in 0..2 {
                assert!(matches!(
                    f.next_input().await,
                    InstanceInput::Tcp { msg: got, .. } if got == msg
                ));
            }
        }
        match f.next_input().await {
            InstanceInput::Tcp { msg, .. } => assert_eq!(msg, ping, "{}", refusal.record),
            other => panic!("expected the ping after {}, got {other:?}", refusal.record),
        }
        assert_eq!(
            counted(&metrics, level) - before,
            2.0,
            "both {} are counted",
            refusal.record
        );
    }
    let violations: usize = tcp_messages()
        .iter()
        .filter(|r| r.level != ro_protocol::refusal::RefusalLevel::Expected)
        .count();
    assert_eq!(
        sample(&metrics, "ro_violations_total", &["kind=\"refused_call\""]),
        2.0 * f64::from(u32::try_from(violations).unwrap())
    );
    // No answer: the fake instance sends nothing and the connection wrote nothing.
    let mut byte = [0u8; 1];
    assert!(
        tokio::time::timeout(Duration::from_millis(200), client.io.read(&mut byte))
            .await
            .is_err(),
        "the client got something or was disconnected"
    );
}
