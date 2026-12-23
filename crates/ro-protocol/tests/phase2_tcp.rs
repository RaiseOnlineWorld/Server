//! Phase 2 TCP and Socket.IO catalog records (plan Phase 2 Task 15): round trip and malformed input
//! (R-PROTO-8) of the c2s 0x05/0x03 gate request, the chat events in the real client's shape (the
//! JSON float `MessageType` of G-P2-13), the s2c `chatMessage` in the official key order, `pmBlock`,
//! the `integral_number` type, and the authority facts against the client's enum.
//!
//! Values are constructed; the shapes follow the official capture (R-08) and our development wire
//! log (logs/wire.log.2026-12-10 lines 149-160), never their content (R-PROTO-9).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_protocol::enums::{AuthorityTypes, EMessageType};
use ro_protocol::sio::IntegralNumber;
use ro_protocol::socketio::{ChatMessage, ChatMessageOut, ClientRegistration, PmBlock};
use ro_protocol::tcp::{ChannelChangeRequest, GateTeleportRequest};
use ro_protocol::text::AnsiString;
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};

/// A gate GUID of the captured form (35 ASCII characters), constructed.
const GATE_GUID: &str = "0123ABCD-4567EF01-89ABCDEF-01234567";

fn gate_request() -> TcpMessage {
    TcpMessage::GateTeleportRequest(GateTeleportRequest {
        destination_index: 2,
        gate_guid: AnsiString::from_ascii(GATE_GUID).unwrap(),
    })
}

#[test]
fn gate_request_roundtrips_in_the_captured_layout() {
    let msg = gate_request();
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    // [0x05][0x03][string kind][u16 LE length 35][35 ASCII bytes] (R-05).
    assert_eq!(&bytes[..5], &[0x05, 0x03, 0x02, 35, 0]);
    assert_eq!(&bytes[5..], GATE_GUID.as_bytes());
    assert_eq!(bytes.len(), 5 + 35);
    assert_eq!(decode_tcp(Dir::C2S, &bytes).unwrap(), msg);
}

#[test]
fn malformed_gate_requests_are_errors() {
    let mut bytes = Vec::new();
    gate_request().encode(&mut bytes).unwrap();
    // Every truncation is an error, never a panic.
    for cut in 2..bytes.len() {
        assert!(decode_tcp(Dir::C2S, &bytes[..cut]).is_err(), "cut at {cut}");
    }
    // A length beyond the frame.
    let mut long = bytes.clone();
    long[3] = 200;
    assert!(decode_tcp(Dir::C2S, &long).is_err());
    // Trailing bytes after the string.
    let mut trailing = bytes;
    trailing.push(0);
    assert!(decode_tcp(Dir::C2S, &trailing).is_err());
}

#[test]
fn channel_change_request_roundtrips_in_the_captured_layout() {
    // Official session 2: [0x05][0x04][u32 LE destination zone number], 7001 = Dorion channel 2.
    let msg = TcpMessage::ChannelChangeRequest(ChannelChangeRequest {
        destination_zone: 7001,
    });
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    assert_eq!(bytes, [0x05, 0x04, 0x59, 0x1b, 0x00, 0x00]);
    assert_eq!(decode_tcp(Dir::C2S, &bytes).unwrap(), msg);
    for cut in 2..bytes.len() {
        assert!(decode_tcp(Dir::C2S, &bytes[..cut]).is_err(), "cut at {cut}");
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert!(decode_tcp(Dir::C2S, &trailing).is_err());
}

#[test]
fn chat_message_accepts_the_real_client_shape() {
    // G-P2-13: MessageType is a JSON float; IRP only for Say (1) and Yell (2).
    let say: ChatMessage =
        serde_json::from_str(r#"{"IRP":["3"],"Message":"hello","MessageType":1.0}"#).unwrap();
    assert_eq!(say.irp, vec!["3".to_owned()]);
    assert_eq!(say.message, "hello");
    assert_eq!(say.message_type, IntegralNumber(1));
    assert_eq!(say.message_type.get(), ChatMessage::MESSAGE_TYPE_SAY);

    let yell: ChatMessage =
        serde_json::from_str(r#"{"IRP":["3"],"Message":"hello","MessageType":2.0}"#).unwrap();
    assert_eq!(yell.message_type.get(), ChatMessage::MESSAGE_TYPE_YELL);
    for (raw, expected) in [
        ("4.0", ChatMessage::MESSAGE_TYPE_PARTY),
        ("5.0", ChatMessage::MESSAGE_TYPE_GUILD),
        ("8.0", ChatMessage::MESSAGE_TYPE_GLOBAL),
        ("12.0", ChatMessage::MESSAGE_TYPE_ALLIANCE),
    ] {
        let line: ChatMessage =
            serde_json::from_str(&format!(r#"{{"Message":"hello","MessageType":{raw}}}"#)).unwrap();
        assert!(line.irp.is_empty(), "{raw}");
        assert_eq!(line.message_type.get(), expected, "{raw}");
    }
    // An integer is accepted as well (the official capture, written by a JavaScript proxy).
    let int: ChatMessage = serde_json::from_str(r#"{"Message":"x","MessageType":5}"#).unwrap();
    assert_eq!(int.message_type.get(), ChatMessage::MESSAGE_TYPE_GUILD);

    // Every constant is the client enum's value (`enum = "EMessageType"` in the catalog, checked
    // by `ro-codegen validate`); whisper 6 has the guessed shape.
    let client = |e: EMessageType| i32::from(u8::from(e));
    assert_eq!(
        [
            ChatMessage::MESSAGE_TYPE_SAY,
            ChatMessage::MESSAGE_TYPE_YELL,
            ChatMessage::MESSAGE_TYPE_EMOTE,
            ChatMessage::MESSAGE_TYPE_PARTY,
            ChatMessage::MESSAGE_TYPE_GUILD,
            ChatMessage::MESSAGE_TYPE_WHISPER,
            ChatMessage::MESSAGE_TYPE_REPLY,
            ChatMessage::MESSAGE_TYPE_GLOBAL,
            ChatMessage::MESSAGE_TYPE_ALLIANCE,
        ],
        [
            client(EMessageType::Say),
            client(EMessageType::Yell),
            client(EMessageType::Emote),
            client(EMessageType::Party),
            client(EMessageType::Guild),
            client(EMessageType::Whisper),
            client(EMessageType::Reply),
            client(EMessageType::Global),
            client(EMessageType::Alliance),
        ]
    );
}

#[test]
fn malformed_chat_messages_are_refused() {
    for bad in [
        r#"{"Message":"x","MessageType":1.5}"#,
        r#"{"Message":"x","MessageType":"1"}"#,
        r#"{"Message":"x","MessageType":1e10}"#,
        r#"{"Message":"x","MessageType":-2147483649}"#,
        r#"{"Message":"x"}"#,
        r#"{"MessageType":1.0}"#,
        r#"{"IRP":[3],"Message":"x","MessageType":1.0}"#,
        r#"{"IRP":"3","Message":"x","MessageType":1.0}"#,
        r#"{"Message":7,"MessageType":1.0}"#,
    ] {
        assert!(serde_json::from_str::<ChatMessage>(bad).is_err(), "{bad}");
    }
}

#[test]
fn integral_number_accepts_integral_values_only() {
    for (raw, value) in [
        ("0", 0),
        ("-0.0", 0),
        ("2147483647", i32::MAX),
        ("2147483647.0", i32::MAX),
        ("-2147483648", i32::MIN),
        ("12.0", 12),
    ] {
        assert_eq!(
            serde_json::from_str::<IntegralNumber>(raw).unwrap(),
            IntegralNumber(value),
            "{raw}"
        );
    }
    for raw in [
        "2147483648",
        "2147483648.0",
        "0.5",
        "-1.25",
        "true",
        "null",
        "\"4\"",
    ] {
        assert!(
            serde_json::from_str::<IntegralNumber>(raw).is_err(),
            "{raw}"
        );
    }
    // Written back as an integer.
    assert_eq!(serde_json::to_string(&IntegralNumber(8)).unwrap(), "8");
}

#[test]
fn chat_message_out_writes_the_official_keys_in_order() {
    let line = ChatMessageOut::new(
        "42".to_owned(),
        "Hero".to_owned(),
        1,
        "0".to_owned(),
        ChatMessageOut::IS_GM_PLAYER,
        ChatMessage::MESSAGE_TYPE_YELL,
        "hello".to_owned(),
    );
    // The official key order (capture) and K121 U-3: the address is always 127.0.0.1.
    assert_eq!(
        serde_json::to_string(&line).unwrap(),
        r#"{"PlayerId":"42","PlayerName":"Hero","PlayerNation":1,"channelId":"0","isGM":0,"MessageType":2,"Message":"hello","address":"127.0.0.1"}"#
    );
    assert_eq!(line.address, "127.0.0.1");
}

#[test]
fn pm_block_and_client_registration_accept_the_captured_forms() {
    let unblock: PmBlock = serde_json::from_str(r#"{"action":"unblock"}"#).unwrap();
    assert_eq!(unblock.action.as_deref(), Some("unblock"));
    let empty: PmBlock = serde_json::from_str("{}").unwrap();
    assert_eq!(empty.action, None);
    assert!(serde_json::from_str::<PmBlock>(r#"{"action":5}"#).is_err());

    let reg: ClientRegistration =
        serde_json::from_str(r#"{"clanID":"0","zoneID":"7000"}"#).unwrap();
    assert_eq!(reg.zone_id.as_i64(), Some(7000));
    assert!(serde_json::from_str::<ClientRegistration>(r#"{"clanID":"0"}"#).is_err());
}

#[test]
fn authority_facts_follow_the_client_enum() {
    // G-P2-25: the client's GM check accepts AuthorityTypes::AUTHORITY_GAME_MASTER only.
    assert_eq!(
        facts::TCP_AUTHORITY_CLIENT_GM_VALUE,
        AuthorityTypes::AuthorityGameMaster as i64
    );
    assert_eq!([facts::TCP_AUTHORITY_CARRIERS_MUST_AGREE], [true]);
}
