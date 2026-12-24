//! Round trip of every control channel message with a codec (R-PROTO-8), also those the corpus
//! never captured: a constructed value encodes, decodes to the same value consuming exactly the
//! encoded bits, and re-encodes to the same bits.
//!
//! The corpus (`nmt_golden.rs`) only covers 7 messages. Each case here carries the catalog status
//! of its layout, checked against `catalog/udp/nmt.toml`: `Guessed` layouts come from the engine
//! source only (R-PROTO-10), so a passing round trip proves the codec is self-consistent, not that
//! it matches the official server. The non-empty `UniqueNetId` forms are never captured either
//! (the corpus has only the empty form), so the Login/JoinSplit cases with them are guessed too.
//!
//! Also: several messages in one control bunch decode one after the other.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::{decode_nmt, encode_nmt};
use ro_protocol::FString;
use ro_protocol::nmt::{
    Abort, ActorChannelFailure, Challenge, CloseReason, DebugText, EncryptionAck, Failure,
    GameSpecific, Hello, Join, JoinSplit, Login, MESSAGES, NetGuidAssign, NetPing, Netspeed,
    NmtMessage, PcSwap, SecurityViolation, Skip, Upgrade, Welcome,
};
use ro_protocol::ue::{Guid, NetGuid, NetIdPayload, UniqueNetId};

/// Catalog status of the layout a case exercises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    /// Every corpus body decodes with the layout to the last byte.
    Verified,
    /// Engine source only, never captured (R-PROTO-10).
    Guessed,
}

/// `EUniqueIdEncodingFlags::IsEncoded`.
const IS_ENCODED: u8 = 1;
/// The type hash sits above the three flag bits.
const TYPE_HASH_SHIFT: u8 = 3;
/// `TypeHash_V2` and `TypeHash_Other`.
const TYPE_HASH_V2: u8 = 30;
const TYPE_HASH_OTHER: u8 = 31;

fn s(text: &str) -> FString {
    FString::new(text)
}

/// The non-empty `UniqueNetId` forms of `FUniqueNetIdRepl::NetSerialize` (all guessed: never
/// captured).
fn non_empty_ids() -> Vec<(&'static str, UniqueNetId)> {
    vec![
        (
            "v2 account id",
            UniqueNetId {
                flags: IS_ENCODED | (TYPE_HASH_V2 << TYPE_HASH_SHIFT),
                payload: NetIdPayload::V2 {
                    services: 1,
                    data: (1..=16).collect(),
                },
            },
        ),
        (
            "encoded, default subsystem",
            UniqueNetId {
                flags: IS_ENCODED,
                payload: NetIdPayload::Encoded {
                    type_name: None,
                    bytes: vec![0x12, 0x34, 0xab, 0xcd],
                },
            },
        ),
        (
            "encoded, named subsystem",
            UniqueNetId {
                flags: IS_ENCODED | (TYPE_HASH_OTHER << TYPE_HASH_SHIFT),
                payload: NetIdPayload::Encoded {
                    type_name: Some(s("EOS")),
                    bytes: vec![0x01, 0x02],
                },
            },
        ),
        (
            "unencoded, named subsystem",
            UniqueNetId {
                flags: TYPE_HASH_OTHER << TYPE_HASH_SHIFT,
                payload: NetIdPayload::Unencoded {
                    type_name: Some(s("EOS")),
                    contents: s("player-1"),
                },
            },
        ),
        (
            "unencoded, default subsystem, UTF-16 id",
            UniqueNetId {
                flags: 0,
                payload: NetIdPayload::Unencoded {
                    type_name: None,
                    contents: s("oyuncu-ğüş"),
                },
            },
        ),
        (
            "invalid type name",
            UniqueNetId {
                flags: TYPE_HASH_OTHER << TYPE_HASH_SHIFT,
                payload: NetIdPayload::InvalidType {
                    type_name: s("None"),
                },
            },
        ),
    ]
}

/// One case per message with a codec, plus the extra Login/JoinSplit id forms.
fn cases() -> Vec<(String, Status, NmtMessage)> {
    use Status::{Guessed, Verified};
    let mut out: Vec<(String, Status, NmtMessage)> = vec![
        (
            "Hello".into(),
            Verified,
            NmtMessage::Hello(Hello {
                b_is_little_endian: 1,
                local_network_version: 0xDEAD_BEEF,
                encryption_token: s("token"),
                net_features: 0xA5A5,
            }),
        ),
        (
            "Welcome".into(),
            Verified,
            NmtMessage::Welcome(Welcome {
                level_name: s("/Game/Maps/Test/L_Test"),
                game_name: s("/Game/Modes/Test.Test_C"),
                redirect_url: s("127.0.0.1:7777"),
            }),
        ),
        (
            "Upgrade".into(),
            Guessed,
            NmtMessage::Upgrade(Upgrade {
                remote_network_version: 0x0102_0304,
                net_features: 0xFFFF,
            }),
        ),
        (
            "Challenge".into(),
            Verified,
            NmtMessage::Challenge(Challenge {
                challenge: s("CAFEBABE"),
            }),
        ),
        (
            "Netspeed".into(),
            Verified,
            NmtMessage::Netspeed(Netspeed { rate: i32::MIN }),
        ),
        (
            "Login (empty UniqueId)".into(),
            Verified,
            NmtMessage::Login(Login {
                client_response: s("3"),
                url: s("?Name=Test?GuidHash=00000000"),
                unique_id: UniqueNetId::empty(),
                online_platform_name: s("EOS"),
            }),
        ),
        (
            "Failure".into(),
            Guessed,
            NmtMessage::Failure(Failure {
                error_msg: s("Outdated client"),
            }),
        ),
        ("Join".into(), Verified, NmtMessage::Join(Join {})),
        (
            "JoinSplit (empty UniqueId)".into(),
            Guessed,
            NmtMessage::JoinSplit(JoinSplit {
                split_url: s("?SplitscreenCount=2"),
                unique_id: UniqueNetId::empty(),
            }),
        ),
        (
            "Skip".into(),
            Guessed,
            NmtMessage::Skip(Skip {
                package_guid: Guid([1, 0x8000_0000, u32::MAX, 42]),
            }),
        ),
        (
            "Abort".into(),
            Guessed,
            NmtMessage::Abort(Abort {
                package_guid: Guid([7, 6, 5, 4]),
            }),
        ),
        (
            "PCSwap".into(),
            Guessed,
            NmtMessage::PcSwap(PcSwap { child_index: -1 }),
        ),
        (
            "ActorChannelFailure".into(),
            Guessed,
            NmtMessage::ActorChannelFailure(ActorChannelFailure {
                channel_index: 32_767,
            }),
        ),
        (
            "DebugText".into(),
            Guessed,
            NmtMessage::DebugText(DebugText {
                text: s("çalışıyor"),
            }),
        ),
        (
            "NetGUIDAssign (small)".into(),
            Guessed,
            NmtMessage::NetGuidAssign(NetGuidAssign {
                net_guid: NetGuid(2),
                path: s("/Game/Blueprints/Test.Test_C"),
            }),
        ),
        (
            "NetGUIDAssign (large)".into(),
            Guessed,
            NmtMessage::NetGuidAssign(NetGuidAssign {
                net_guid: NetGuid(u64::MAX),
                path: s(""),
            }),
        ),
        (
            "SecurityViolation".into(),
            Guessed,
            NmtMessage::SecurityViolation(SecurityViolation {
                reason: s("bad packet"),
            }),
        ),
        (
            "GameSpecific".into(),
            Guessed,
            NmtMessage::GameSpecific(GameSpecific {
                message_byte: 0xFF,
                message_str: s("hello"),
            }),
        ),
        (
            "EncryptionAck".into(),
            Guessed,
            NmtMessage::EncryptionAck(EncryptionAck {}),
        ),
        (
            "CloseReason".into(),
            Verified,
            NmtMessage::CloseReason(CloseReason {
                reason: s("Shutdown"),
            }),
        ),
        (
            "NetPing".into(),
            Guessed,
            NmtMessage::NetPing(NetPing {
                ping_type: 1,
                payload_str: s("12345"),
            }),
        ),
    ];
    for (form, id) in non_empty_ids() {
        out.push((
            format!("Login ({form})"),
            Guessed,
            NmtMessage::Login(Login {
                client_response: s("3"),
                url: s("?Name=Test"),
                unique_id: id.clone(),
                online_platform_name: s("EOS"),
            }),
        ));
        out.push((
            format!("JoinSplit ({form})"),
            Guessed,
            NmtMessage::JoinSplit(JoinSplit {
                split_url: s("?SplitscreenCount=2"),
                unique_id: id,
            }),
        ));
    }
    out
}

/// `name -> status` of `catalog/udp/nmt.toml`.
fn catalog_status() -> BTreeMap<String, Status> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog/udp/nmt.toml");
    let text = std::fs::read_to_string(path).unwrap();
    let doc: toml::Table = toml::from_str(&text).unwrap();
    doc["nmt"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            let name = m["name"].as_str().unwrap().to_owned();
            let status = match m["status"].as_str().unwrap() {
                "verified" => Status::Verified,
                "guessed" => Status::Guessed,
                other => panic!("{name}: unknown status {other}"),
            };
            (name, status)
        })
        .collect()
}

fn catalog_name(msg: &NmtMessage) -> &'static str {
    MESSAGES
        .iter()
        .find(|info| info.index == msg.index())
        .map(|info| info.name)
        .unwrap()
}

fn encode(msg: &NmtMessage) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    encode_nmt(msg, &mut w).unwrap();
    let bits = w.num_bits();
    (w.finish(false), bits)
}

// covers: nmt:Hello nmt:Welcome nmt:Upgrade nmt:Challenge nmt:Netspeed
// covers: nmt:Login nmt:Failure nmt:Join nmt:JoinSplit nmt:Skip
// covers: nmt:Abort nmt:PCSwap nmt:ActorChannelFailure nmt:DebugText nmt:NetGUIDAssign
// covers: nmt:SecurityViolation nmt:GameSpecific nmt:EncryptionAck nmt:CloseReason nmt:NetPing
#[test]
fn every_message_with_a_codec_roundtrips() {
    let status = catalog_status();
    let mut covered = BTreeSet::new();
    let mut fails = Vec::new();
    let cases = cases();
    for (label, case_status, msg) in &cases {
        let name = catalog_name(msg);
        // The case is guessed when its layout is, or when it carries a non-empty id.
        let expected = match msg {
            NmtMessage::Login(Login { unique_id, .. })
            | NmtMessage::JoinSplit(JoinSplit { unique_id, .. })
                if *unique_id != UniqueNetId::empty() =>
            {
                Status::Guessed
            }
            _ => status[name],
        };
        if *case_status != expected {
            fails.push(format!(
                "{label}: marked {case_status:?}, catalog says {expected:?}"
            ));
        }
        covered.insert(msg.index());
        let (bytes, bits) = encode(msg);
        let mut r = BitReader::new(&bytes, bits);
        match decode_nmt(&mut r) {
            Ok(back) if back == *msg && r.position() == bits => {
                let (again, again_bits) = encode(&back);
                if again != bytes || again_bits != bits {
                    fails.push(format!("{label}: re-encoded bits differ"));
                }
            }
            Ok(back) => fails.push(format!(
                "{label}: decoded {back:?} after {} of {bits} bits",
                r.position()
            )),
            Err(e) => fails.push(format!("{label}: decode: {e}")),
        }
    }
    let with_codec: BTreeSet<u8> = MESSAGES
        .iter()
        .filter(|info| info.has_codec)
        .map(|info| info.index)
        .collect();
    eprintln!(
        "nmt constructed round trip: {} cases over {} of {} messages with a codec, {} failures",
        cases.len(),
        covered.len(),
        with_codec.len(),
        fails.len()
    );
    assert!(fails.is_empty(), "{fails:#?}");
    assert_eq!(covered, with_codec, "every message with a codec has a case");
}

#[test]
fn several_messages_in_one_bunch_decode_in_order() {
    let messages: Vec<NmtMessage> = cases()
        .into_iter()
        .map(|(_, _, msg)| msg)
        .filter(|msg| {
            matches!(
                msg,
                NmtMessage::Login(_) | NmtMessage::Join(_) | NmtMessage::NetGuidAssign(_)
            )
        })
        .collect();
    assert!(messages.len() >= 3, "vacuum: {} messages", messages.len());
    let mut w = BitWriter::new();
    for msg in &messages {
        encode_nmt(msg, &mut w).unwrap();
    }
    let bits = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    let mut decoded = Vec::new();
    while r.remaining() > 0 {
        decoded.push(decode_nmt(&mut r).unwrap());
    }
    assert_eq!(decoded, messages);
    assert_eq!(r.position(), bits);
}
