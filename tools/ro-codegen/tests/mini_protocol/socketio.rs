//! The Socket.IO payload types of the mini catalog.
#![allow(clippy::unwrap_used, reason = "tests")]

use ro_protocol::sio::StringOrNumber;
use ro_protocol::socketio::{EVENTS, Hello, Ping, Raw, RawReply, Service, Welcome};

#[test]
fn a_payload_reads_the_wire_names_and_both_id_forms() {
    let hello: Hello = serde_json::from_str(
        r#"{"sessionKey":"k","clubID":7,"Mode":1,"blob":{"anything":1},"unknown":true}"#,
    )
    .unwrap();
    assert_eq!(hello.key, "k");
    assert_eq!(hello.club, StringOrNumber::Number(7));
    assert_eq!(hello.mode, Some(Hello::MODE_ON));
    assert!(hello.ids.is_empty());
    let text: Hello = serde_json::from_str(r#"{"sessionKey":"k","clubID":"7"}"#).unwrap();
    assert_eq!(text.club, StringOrNumber::String("7".into()));
    assert_eq!(text.mode, None);
    assert!(std::hint::black_box(Hello::BINDS_SESSION));
    assert!(serde_json::from_str::<Hello>(r#"{"clubID":7}"#).is_err());
}

#[test]
fn a_payload_with_keys_is_read_from_a_json_object_only() {
    let object: Hello = serde_json::from_str(r#"{"sessionKey":"k","clubID":7}"#).unwrap();
    assert_eq!(object.club, StringOrNumber::Number(7));
    for bad in [r#"["k",[],7,1,null]"#, r#"["k"]"#, "null", "7"] {
        // Read from a parsed value, so that the message carries no input position.
        let value: serde_json::Value = serde_json::from_str(bad).unwrap();
        let error = serde_json::from_value::<Hello>(value).unwrap_err();
        assert_eq!(
            error.to_string(),
            "expected a JSON object for `Hello`",
            "{bad}"
        );
    }
}

#[test]
fn an_empty_payload_is_not_read_and_written_as_an_empty_object() {
    for text in ["{}", "null", r#"{"x":1}"#, "[1]"] {
        assert_eq!(serde_json::from_str::<Ping>(text).unwrap(), Ping);
    }
    assert_eq!(serde_json::to_string(&Ping).unwrap(), "{}");
}

#[test]
fn a_reply_sets_its_fixed_keys_and_writes_null_for_a_nullable_one() {
    let welcome = Welcome::new(vec![serde_json::json!(1)], None);
    assert_eq!(
        serde_json::to_string(&welcome).unwrap(),
        r#"{"type":"ok","items":[1],"extra":null}"#
    );
}

#[test]
fn a_reply_copies_a_raw_request_over_its_own_keys() {
    let request: Raw = serde_json::from_str(r#"{"success":false,"n":1}"#).unwrap();
    let json = RawReply::new(true, request.0).to_json().unwrap();
    assert_eq!(json["success"], false);
    assert_eq!(json["n"], 1);
}

#[test]
fn the_tables_list_every_event_and_service() {
    assert_eq!(EVENTS.len(), 5);
    assert_eq!(Service::ChatAuction.name(), "chat_auction");
    assert_eq!(Service::ChatAuction.handshake_query().len(), 2);
    assert!(Service::ChatAuction.handshake_query()[1].ignored);
    assert!(Service::Clan.handshake_query().is_empty());
}

#[test]
fn a_secret_key_is_redacted_in_debug() {
    let hello: Hello = serde_json::from_str(r#"{"sessionKey":"hunter2","clubID":7}"#).unwrap();
    let shown = format!("{hello:?}");
    assert!(!shown.contains("hunter2"), "{shown}");
    assert!(
        shown.contains("<redacted>") && shown.contains("club"),
        "{shown}"
    );
}
