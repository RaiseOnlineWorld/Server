//! Golden test of the chat Socket.IO shapes (plan Phase 2 Task 34 step 3; `docs/phase-2/blockers.md`
//! R-08 #2, #3, #4, #8; `docs/phase-2/official-session.md` S3.1, S3.5) against
//! `tests/golden/2026-12-04/sio-chat.jsonl` (`ro-pcap convert-sio-chat`): the payloads of the real
//! client and of the official server, from the prototype's records of the proxied official session
//! 3 and from our development wire log of 2026-12-10, identities and chat text replaced.
//!
//! - Every c2s payload (`chatMessage` of every captured type, `pmBlock`, `ClientRegistration`)
//!   decodes with the generated types the way the chat service decodes it (an array refused, then
//!   serde), and the decoded fields are the payload's.
//! - Every s2c `chatMessage` of the official server is written again by our writer
//!   (`ChatMessageOut::new`, serialized by serde as the service emits it) from its values, and the
//!   text is the captured one byte for byte: key order, JSON types and number forms. Only `address`
//!   is set to the captured value afterwards: our server writes 127.0.0.1 there (K121 U-3, a
//!   registered deviation), which the test checks too.
//!
//! No tolerance (R-TEST-4): a difference is fixed in the code or the catalog, never in the fixture.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use std::collections::BTreeSet;

use ro_pcap::{assert_non_vacuous, load_fixture};
use ro_protocol::socketio::{ChatMessage, ChatMessageOut, ClientRegistration, PmBlock};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The chat types the client sent in the captures (S3.1: all seven c2s types the UI offers).
const CAPTURED_TYPES: [i32; 7] = [1, 2, 4, 5, 6, 8, 12];

/// Decodes a client payload as the chat service does (`ro-social` `sio::decode`): an array is
/// refused before serde.
fn decode<T: DeserializeOwned>(json: &str, at: &str) -> T {
    let value: Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("{at}: {e}"));
    assert!(!value.is_array(), "{at}: an array");
    serde_json::from_value(value).unwrap_or_else(|e| panic!("{at}: refused: {e}"))
}

fn text<'a>(value: &'a Value, key: &str, at: &str) -> &'a str {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("{at}: {key} is not a string"))
}

fn int(value: &Value, key: &str, at: &str) -> i32 {
    value[key]
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or_else(|| panic!("{at}: {key} is not an integer"))
}

// covers: socketio:chat_auction.c2s.chat_message socketio:chat_auction.c2s.pm_block
// covers: socketio:chat_auction.c2s.client_registration socketio:chat_auction.s2c.chat_message_out
#[test]
fn every_captured_chat_payload_matches_our_codec() {
    let fx = load_fixture("2026-12-04", "sio-chat");
    let mut types = BTreeSet::new();
    let (mut c2s, mut s2c, mut registrations) = (0usize, 0usize, 0usize);
    let mut pm_blocks = BTreeSet::new();
    let mut float_types = 0usize;
    for record in &fx.records {
        let at = record["source_ref"].as_str().unwrap();
        assert_eq!(record["service"], "chat_auction", "{at}");
        let json = record["json"].as_str().unwrap();
        let raw: Value = serde_json::from_str(json).unwrap();
        match (
            record["dir"].as_str().unwrap(),
            record["event"].as_str().unwrap(),
        ) {
            ("c2s", "chatMessage") => {
                let line: ChatMessage = decode(json, at);
                let message_type = line.message_type.get();
                assert_eq!(
                    raw["MessageType"].as_f64(),
                    Some(f64::from(message_type)),
                    "{at}"
                );
                float_types += usize::from(raw["MessageType"].is_f64());
                assert_eq!(line.message, text(&raw, "Message", at), "{at}");
                let irp: Vec<&str> = raw["IRP"]
                    .as_array()
                    .map(|ids| ids.iter().map(|id| id.as_str().unwrap()).collect())
                    .unwrap_or_default();
                assert_eq!(line.irp, irp, "{at}");
                assert_eq!(line.rmp.as_deref(), raw["RMP"].as_str(), "{at}");
                // S3.1: Say and Yell name their recipients in IRP, a Whisper its target's player
                // id in RMP, the membership-routed types neither.
                let say_or_yell = message_type == ChatMessage::MESSAGE_TYPE_SAY
                    || message_type == ChatMessage::MESSAGE_TYPE_YELL;
                assert_eq!(!line.irp.is_empty(), say_or_yell, "{at}");
                let whisper = message_type == ChatMessage::MESSAGE_TYPE_WHISPER;
                assert_eq!(line.rmp.is_some(), whisper, "{at}");
                if let Some(rmp) = &line.rmp {
                    assert!(rmp.bytes().all(|b| b.is_ascii_digit()), "{at}");
                }
                types.insert(message_type);
                c2s += 1;
            }
            ("c2s", "pmBlock") => {
                let block: PmBlock = decode(json, at);
                assert_eq!(block.action.as_deref(), raw["action"].as_str(), "{at}");
                pm_blocks.insert(json.to_owned());
                c2s += 1;
            }
            ("c2s", "ClientRegistration") => {
                let registration: ClientRegistration = decode(json, at);
                assert_eq!(
                    serde_json::to_value(&registration.clan_id).unwrap(),
                    raw["clanID"],
                    "{at}"
                );
                assert_eq!(
                    serde_json::to_value(&registration.zone_id).unwrap(),
                    raw["zoneID"],
                    "{at}"
                );
                registrations += 1;
                c2s += 1;
            }
            ("s2c", "chatMessage") => {
                let mut ours = ChatMessageOut::new(
                    text(&raw, "PlayerId", at).to_owned(),
                    text(&raw, "PlayerName", at).to_owned(),
                    int(&raw, "PlayerNation", at),
                    text(&raw, "channelId", at).to_owned(),
                    int(&raw, "isGM", at),
                    int(&raw, "MessageType", at),
                    text(&raw, "Message", at).to_owned(),
                );
                assert_eq!(ours.address, "127.0.0.1", "K121 U-3");
                ours.address = text(&raw, "address", at).to_owned();
                assert_eq!(serde_json::to_string(&ours).unwrap(), json, "{at}");
                s2c += 1;
            }
            (dir, event) => panic!("{at}: {dir} {event} is not a chat record"),
        }
    }
    // Every captured shape is there: the seven c2s types (in the client's float form too), both
    // pmBlock forms, the registration, and the official server's lines.
    assert_eq!(
        types,
        CAPTURED_TYPES.into_iter().collect::<BTreeSet<_>>(),
        "c2s chat types"
    );
    assert!(float_types > 0, "no MessageType in the client's float form");
    assert_eq!(
        pm_blocks,
        ["{}", "{\"action\":\"unblock\"}"]
            .into_iter()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>()
    );
    assert!(registrations > 0 && s2c > 0, "c2s {c2s}, s2c {s2c}");
    assert_eq!(c2s + s2c, fx.records.len());
    assert_non_vacuous(c2s + s2c, &fx);
}
