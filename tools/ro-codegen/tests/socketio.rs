//! The Socket.IO catalog: validation, the generated mini code and the generated real payload types.
#![allow(clippy::unwrap_used, reason = "tests")]

mod common;

use common::{META, errors, load_files, mini};
use ro_codegen::generate::generate_to_string;
use ro_codegen::{LoadError, ValidationError as E};
use ro_protocol::sio::StringOrNumber;
use ro_protocol::socketio::{
    ClientRegistration, LuckyDrawOpen, LuckyDrawOpenReply, PazarMessage, Service, SubEventAuth,
};

/// A chat service whose vocabulary is `Known`, and one event record with the given extra keys.
fn files(event: &str, extra: &str) -> String {
    format!(
        "[[socketio_service]]\nname = \"chat_auction\"\n{META}client_events = [\"Known\"]\n\n\
         [[socketio_event]]\nservice = \"chat_auction\"\ndirection = \"c2s\"\nname = \"known\"\n\
         event = \"{event}\"\nmeaning = \"m\"\n{extra}"
    )
}

#[test]
fn unknown_event_name_is_a_validation_error() {
    let ok = errors(&[("s.toml", &files("Known", META))]);
    assert!(ok.is_empty(), "the control file must be clean: {ok:?}");
    let found = errors(&[("s.toml", &files("Unknown", META))]);
    assert_eq!(
        found,
        [E::UnknownEventName {
            key: "chat_auction.c2s.known".into(),
            service: "chat_auction",
            direction: "c2s",
            event: "Unknown".into(),
        }]
    );
}

#[test]
fn payload_without_source_is_rejected() {
    let missing = load_files(&[("s.toml", &files("Known", "status = \"verified\"\n"))]);
    let Err(LoadError::Parse { message, .. }) = missing else {
        panic!("a record without source must not load: {missing:?}");
    };
    assert!(message.contains("source"), "{message}");
    let empty = errors(&[(
        "s.toml",
        &files("Known", "source = \"\"\nstatus = \"verified\"\n"),
    )]);
    assert!(
        empty.iter().any(|e| matches!(
            e,
            E::EmptySource {
                kind: "socketio_event",
                ..
            }
        )),
        "{empty:?}"
    );
}

fn param(extra: &str) -> String {
    files(
        "Known",
        &format!(
            "{META}\n[[socketio_event.params]]\nname = \"a\"\njson_name = \"A\"\ntype = \"string\"\n{extra}"
        ),
    )
}

#[test]
fn a_key_needs_a_meaning_or_an_ignore_reason() {
    let ok = errors(&[("s.toml", &param("meaning = \"m\"\n"))]);
    assert!(ok.is_empty(), "{ok:?}");
    for (extra, reason) in [
        ("", "no meaning"),
        ("ignored = true\n", "ignored_reason"),
        (
            "meaning = \"m\"\nignored_reason = \"r\"\n",
            "without `ignored`",
        ),
    ] {
        let found = errors(&[("s.toml", &param(extra))]);
        assert!(
            matches!(&found[..], [E::InvalidLayout { reason: r, .. }] if r.contains(reason)),
            "{extra}: {found:?}"
        );
    }
    let ignored = errors(&[("s.toml", &param("ignored = true\nignored_reason = \"r\"\n"))]);
    assert!(ignored.is_empty(), "{ignored:?}");
}

#[test]
fn an_s2c_key_is_never_ignored() {
    let text = param("ignored = true\nignored_reason = \"r\"\n").replace("c2s", "s2c");
    let text = text.replace("client_events", "server_events");
    let found = errors(&[("s.toml", &text)]);
    assert!(
        matches!(&found[..], [E::InvalidLayout { reason, .. }] if reason.contains("R-PROTO-2")),
        "{found:?}"
    );
}

/// A chat event whose `MessageType` key is linked to the enum `EChat`, with the given type, enum
/// name and values.
fn linked(ty: &str, name: &str, values: &[(&str, i64)]) -> String {
    let mut text = format!(
        "[[enum]]\nname = \"EChat\"\n{META}values = [\n    {{ name = \"EChat::Say\", value = 1 }},\n    \
         {{ name = \"EChat::GmMessage\", value = 10 }},\n]\n\n"
    );
    text.push_str(&files(
        "Known",
        &format!(
            "{META}\n[[socketio_event.params]]\nname = \"message_type\"\njson_name = \"MessageType\"\n\
             type = \"{ty}\"\nenum = \"{name}\"\nmeaning = \"m\"\n"
        ),
    ));
    for (value, number) in values {
        text.push_str(&format!(
            "\n[[socketio_event.params.values]]\nname = \"{value}\"\nvalue = {number}\nmeaning = \"m\"\n"
        ));
    }
    text
}

/// Task 15 review I-1: the named values of a key linked to an enum are that enum's values, so a
/// drift between the two fails validation.
#[test]
fn values_linked_to_an_enum_must_match_it() {
    let ok = errors(&[(
        "s.toml",
        &linked(
            "integral_number",
            "EChat",
            &[("say", 1), ("gm_message", 10)],
        ),
    )]);
    assert!(ok.is_empty(), "the control file must be clean: {ok:?}");
    let without_values = errors(&[("s.toml", &linked("i32", "EChat", &[]))]);
    assert!(without_values.is_empty(), "{without_values:?}");

    for (values, reason) in [
        (&[("say", 2)][..], "is 2 but EChat::Say is 1"),
        (&[("shout", 3)][..], "names no value of enum EChat"),
    ] {
        let found = errors(&[("s.toml", &linked("integral_number", "EChat", values))]);
        assert!(
            matches!(&found[..], [E::InvalidLayout { reason: r, .. }] if r.contains(reason)),
            "{values:?}: {found:?}"
        );
    }
    let unknown = errors(&[("s.toml", &linked("integral_number", "EMissing", &[]))]);
    assert!(
        matches!(&unknown[..], [E::UnknownReference { target, .. }] if target == "enum EMissing"),
        "{unknown:?}"
    );
    let text = errors(&[("s.toml", &linked("string", "EChat", &[]))]);
    assert!(
        matches!(&text[..], [E::InvalidLayout { reason, .. }] if reason.contains("`enum` needs an integer type")),
        "{text:?}"
    );
}

/// A server event of the chat service with the object key `who` (or a client event when `c2s`), the
/// object's own extra keys and its fields.
fn object_event(c2s: bool, extra: &str, fields: &str) -> String {
    let text = files(
        "Known",
        &format!(
            "{META}\n[[socketio_event.params]]\nname = \"who\"\njson_name = \"who\"\ntype = \"object\"\n\
             meaning = \"m\"\n{extra}{fields}"
        ),
    );
    if c2s {
        text
    } else {
        text.replace("c2s", "s2c")
            .replace("client_events", "server_events")
    }
}

/// One key of the object `who`, with the given extra keys.
fn object_field(name: &str, extra: &str) -> String {
    format!(
        "\n[[socketio_event.params.fields]]\nname = \"{name}\"\njson_name = \"{name}\"\ntype = \"i64\"\n{extra}"
    )
}

/// G-P6-07: an `object` key is a server event's, has keys, and each key has a meaning and nothing
/// the generated struct cannot carry; only an object has `fields`.
#[test]
fn an_object_key_lists_its_keys_and_belongs_to_a_server_event() {
    let id = object_field("id", "meaning = \"m\"\n");
    let ok = errors(&[("s.toml", &object_event(false, "", &id))]);
    assert!(ok.is_empty(), "the control file must be clean: {ok:?}");
    let cases = [
        (
            object_event(true, "", &id),
            "who",
            "an `object` key is for an s2c event",
        ),
        (
            object_event(false, "", ""),
            "who",
            "an `object` key needs `fields`",
        ),
        (
            object_event(false, "", &object_field("id", "")),
            "who.id",
            "no meaning",
        ),
        (
            object_event(false, "", &format!("{id}{id}")),
            "who.id",
            "`json_name` `id` is used twice",
        ),
        (
            object_event(
                false,
                "",
                &object_field("id", "meaning = \"m\"\nsecret = true\n"),
            ),
            "who.id",
            "cannot carry a `secret` or `sensitive` mark",
        ),
        (
            object_event(
                false,
                "",
                &object_field("id", "meaning = \"m\"\n").replace("\"i64\"", "\"object\""),
            ),
            "who.id",
            "cannot carry another object",
        ),
        (
            object_event(false, "", &id).replace("\"object\"", "\"json\""),
            "who",
            "`fields` are for an `object` key",
        ),
    ];
    for (text, place, reason) in cases {
        let found = errors(&[("s.toml", &text)]);
        assert!(
            found.iter().any(|e| matches!(
                e,
                E::InvalidLayout { field, reason: r, .. } if field == place && r.contains(reason)
            )),
            "{reason}: {found:?}"
        );
    }
}

/// G-P6-07: the `character` object of the clan handshake is a generated struct: its keys are read and
/// written under their captured names, in the captured order.
#[test]
fn the_clan_handshake_character_is_a_generated_struct() {
    use ro_protocol::socketio::{HandshakeLogin, HandshakeLoginCharacter};
    let captured = r#"{"id":41,"user_id":77,"name":"Tester","level":12,"loyalty":"345","loyaltymonthly":6,"nclan_id":-1,"nation":1,"class":101,"race":2,"awakelevel":3,"seek_open":0}"#;
    let character: HandshakeLoginCharacter = serde_json::from_str(captured).unwrap();
    assert_eq!(
        (
            character.loyalty.as_str(),
            character.loyalty_monthly,
            character.clan_id
        ),
        ("345", 6, -1)
    );
    assert_eq!((character.awake_level, character.seek_open), (3, 0));
    assert_eq!(serde_json::to_string(&character).unwrap(), captured);
    let message = serde_json::to_value(HandshakeLogin::new(character, None)).unwrap();
    assert_eq!(message["sub_type"], "handshake_login");
    assert_eq!(message["character"]["nclan_id"], -1);
    // A key of the wrong type is an error, not a panic (R-PROTO-7).
    let wrong = captured.replace(r#""level":12"#, r#""level":"12""#);
    assert!(serde_json::from_str::<HandshakeLoginCharacter>(&wrong).is_err());
}

#[test]
fn generated_socketio_snapshot() {
    let generated = generate_to_string(&mini()).unwrap();
    insta::assert_snapshot!("socketio_rust", generated.rust["socketio.rs"]);
    insta::assert_snapshot!("socketio_docs", generated.docs["socketio.md"]);
}

#[test]
fn client_ids_accept_string_or_number() {
    let text: ClientRegistration =
        serde_json::from_str(r#"{"clanID":"12","zoneID":"3400"}"#).unwrap();
    let number: ClientRegistration =
        serde_json::from_str(r#"{"clanID":12,"zoneID":3400}"#).unwrap();
    assert_eq!(text.clan_id, StringOrNumber::String("12".into()));
    assert_eq!(number.clan_id, StringOrNumber::Number(12));
    assert_eq!(text.clan_id.as_i64(), number.clan_id.as_i64());
    assert_eq!(number.zone_id.to_text(), "3400");
    // What is neither is an error, not a panic (R-PROTO-7).
    for bad in [
        r#"{"clanID":true,"zoneID":1}"#,
        r#"{"clanID":1.5,"zoneID":1}"#,
        r#"{"zoneID":1}"#,
        "null",
    ] {
        assert!(
            serde_json::from_str::<ClientRegistration>(bad).is_err(),
            "{bad}"
        );
    }
    // The form of the client is kept when the id is written back.
    assert_eq!(
        serde_json::to_string(&text).unwrap(),
        r#"{"clanID":"12","zoneID":"3400"}"#
    );
}

#[test]
fn a_client_payload_is_read_from_a_json_object_only() {
    // The same values as an object are read (the vacuum guard of the refusals below).
    let object: ClientRegistration =
        serde_json::from_str(r#"{"clanID":"12","zoneID":"3400"}"#).unwrap();
    assert_eq!(object.zone_id.to_text(), "3400");
    let pazar: PazarMessage = serde_json::from_str(r#"{"MessageType":0}"#).unwrap();
    assert_eq!(pazar.message_type, PazarMessage::MESSAGE_TYPE_CLOSE);
    // serde's derived form would read a JSON array of the values in field order (G-Q-31).
    for bad in [r#"["12","3400"]"#, r#"[12,3400]"#, "\"12\"", "12", "true"] {
        // Read from a parsed value, so that the message carries no input position.
        let value: serde_json::Value = serde_json::from_str(bad).unwrap();
        let error = serde_json::from_value::<ClientRegistration>(value).unwrap_err();
        assert_eq!(
            error.to_string(),
            "expected a JSON object for `ClientRegistration`",
            "{bad}"
        );
    }
    for bad in ["[0]", "[1,1,null,4]"] {
        assert!(serde_json::from_str::<PazarMessage>(bad).is_err(), "{bad}");
    }
}

#[test]
fn pazar_message_accepts_its_three_shapes() {
    let only: PazarMessage = serde_json::from_str(r#"{"MessageType":0}"#).unwrap();
    assert_eq!(only.message_type, PazarMessage::MESSAGE_TYPE_CLOSE);
    assert_eq!((only.pazar_type, only.zone_id.is_none()), (None, true));
    let own: PazarMessage =
        serde_json::from_str(r#"{"MessageType":1,"PazarType":1,"ZoneId":4}"#).unwrap();
    assert_eq!(own.message_type, PazarMessage::MESSAGE_TYPE_OPEN);
    assert_eq!(own.pazar_type, Some(PazarMessage::PAZAR_TYPE_MERCHANTS));
    let other: PazarMessage = serde_json::from_str(
        r#"{"MessageType":1,"PazarType":2,"RightClickedPlayerId":"77","ZoneId":4}"#,
    )
    .unwrap();
    assert_eq!(other.pazar_type, Some(PazarMessage::PAZAR_TYPE_SALES));
    assert_eq!(other.right_clicked_player_id.unwrap().to_text(), "77");
}

/// P9-499: the reply carries its own two keys and nothing of the request (Node's `...data` echo is gone).
#[test]
fn lucky_draw_reply_never_copies_the_request() {
    let request: LuckyDrawOpen =
        serde_json::from_str(r#"{"success":true,"sessionId":"mine","slot":3}"#).unwrap();
    // Vacuum guard: the request was read as an object with its keys.
    assert_eq!(request.0.len(), 3);
    let reply = LuckyDrawOpenReply::new(false, String::new());
    let json = serde_json::to_value(&reply).unwrap();
    assert_eq!(json, serde_json::json!({"success": false, "sessionId": ""}));
    // A request that is not an object reads as empty, never as an error.
    let odd: LuckyDrawOpen = serde_json::from_str("null").unwrap();
    assert!(odd.0.is_empty());
}

#[test]
fn the_subevent_auth_names_the_session_key_that_binds_the_socket() {
    const { assert!(SubEventAuth::BINDS_SESSION) };
    let auth: SubEventAuth = serde_json::from_str(r#"{"sessionKey":"abc"}"#).unwrap();
    assert_eq!(auth.session_key, "abc");
    assert_eq!(SubEventAuth::EVENT, "Server_SubEventAuth");
}

#[test]
fn every_service_has_its_handshake_keys_and_the_game_events_service_has_no_event() {
    use ro_protocol::socketio::{EVENTS, EventDirection};
    let names = |s: Service| {
        s.handshake_query()
            .iter()
            .map(|k| k.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(Service::Clan),
        [
            "character_id",
            "session_key",
            "isGlobal",
            "lang",
            "zone_number"
        ]
    );
    assert_eq!(names(Service::ChatAuction), ["GUID", "RND", "TKN"]);
    assert!(names(Service::Subevent).is_empty());
    assert!(Service::GameEvents.client_events().is_empty());
    assert!(Service::GameEvents.server_events().is_empty());
    assert!(!EVENTS.iter().any(|e| e.service == Service::GameEvents));
    // Vacuum guard: the real catalog has events in both directions.
    assert!(EVENTS.iter().any(|e| e.direction == EventDirection::C2S));
    assert!(EVENTS.iter().any(|e| e.direction == EventDirection::S2C));
    for e in EVENTS {
        let vocabulary = match e.direction {
            EventDirection::C2S => e.service.client_events(),
            EventDirection::S2C => e.service.server_events(),
        };
        assert!(vocabulary.contains(&e.event), "{}", e.name);
    }
}

#[test]
fn session_keys_never_show_in_debug_output() {
    let auth: SubEventAuth = serde_json::from_str(r#"{"sessionKey":"hunter2"}"#).unwrap();
    assert!(!format!("{auth:?}").contains("hunter2"));
    let items: ro_protocol::socketio::PazarItems =
        serde_json::from_str(r#"{"character_id":"1","session_key":"hunter2","hash":"h-sentinel"}"#)
            .unwrap();
    assert!(!format!("{items:?}").contains("hunter2"));
    // The pazar `hash` is a 32 character value of unknown meaning sent next to the session key:
    // treated as a credential (G-Q-30).
    assert!(!format!("{items:?}").contains("h-sentinel"));
}

#[test]
fn the_session_key_of_the_clan_handshake_is_a_secret() {
    let keys = Service::Clan.handshake_query();
    let key = keys.iter().find(|k| k.name == "session_key").unwrap();
    assert!(key.secret);
    // Vacuum guard: the other keys are not.
    assert!(keys.iter().any(|k| k.name != "session_key" && !k.secret));
}
