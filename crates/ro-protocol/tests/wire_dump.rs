//! The development wire log (plan Task 41): the matrix lookups, the hooks of a connection's tap
//! (only records that are not `implemented`, nothing when off, never waiting on a full channel)
//! and the line format, with the rule that a record with a `secret` or `sensitive` field never
//! gets raw bytes (R-SEC-1).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests"
)]

use ro_bitstream::BitWriter;
use ro_protocol::matrix::{self, Impl};
use ro_protocol::nmt::{Failure, NmtMessage};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{MagicTriggerClear, PingKeepalive};
use ro_protocol::text::AnsiString;
use ro_protocol::wire_dump::{
    Body, Flow, HEX_CAP, Outcome, Peer, RpcObject, WireDump, WireEvent, WireReceiver, WireTap,
    format_dropped, format_event, format_suppressed,
};
use ro_protocol::{FString, TcpMessage};

const PC: &str = "MMOPlayerController_C";
const CHARACTER: i64 = 42;

fn tap() -> (WireTap, WireReceiver) {
    let (dump, rx) = WireDump::channel(64);
    (dump.tap(Peer::Character(CHARACTER)), rx)
}

fn bits_of(write: impl FnOnce(&mut BitWriter)) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    write(&mut w);
    let bits = w.num_bits();
    (w.finish(false), bits)
}

fn anticheat(message: Vec<u8>) -> (Vec<u8>, usize) {
    bits_of(|w| {
        pc::AntiCheatMessageToClientParams {
            message: Some(message),
        }
        .encode(w)
        .unwrap();
    })
}

fn only_event(rx: &WireReceiver) -> WireEvent {
    let event = rx.try_recv().expect("one event");
    assert!(rx.try_recv().is_none(), "exactly one event");
    event
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn every_record_is_in_the_sorted_table() {
    let records = matrix::records();
    // Vacuum guard: the committed catalog has more than a thousand message records (K112).
    assert!(records.len() > 1000, "{} records", records.len());
    assert!(records.windows(2).all(|w| w[0].id < w[1].id), "not sorted");
    for r in records {
        assert_eq!(matrix::record(r.id), Some(r), "{}", r.id);
    }
    let anticheat = matrix::rpc_record(PC, "AntiCheatMessageToClient").unwrap();
    assert_eq!(
        anticheat.id,
        "rpc:MMOPlayerController_C.AntiCheatMessageToClient"
    );
    // K363 carried it from phase 8 on to phase 9 (K366 (5)); open at the close of Phase 9, K408 moved it on to
    // phase 11.
    assert_eq!((anticheat.impl_state, anticheat.phase), (Impl::None, 11));
    assert!(!anticheat.redacted, "the scan result is logged in full");
    let hardware = matrix::rpc_record(PC, "Server_SetMyMacAddressAndHardwareID").unwrap();
    assert!(
        !hardware.redacted,
        "K120: sensitive data (hardware ids) is logged in the wire log"
    );
    // P9-509 built NMT_Failure at a refused login (a8b08e95f).
    assert_eq!(
        matrix::nmt_record("Failure").unwrap().impl_state,
        Impl::Implemented
    );
    let auth =
        matrix::socketio_record("subevent", ro_protocol::Dir::C2S, "Server_SubEventAuth").unwrap();
    assert!(auth.redacted, "sub_event_auth carries the session key");
    assert_eq!(matrix::rpc_record(PC, "NoSuchFunction"), None);
}

#[test]
fn the_anticheat_call_is_one_rpc_in_line_with_its_bytes_and_hex() {
    let (tap, rx) = tap();
    let (data, bits) = anticheat(vec![0x0a, 0x0b, 0x0c]);
    tap.rpc(
        Flow::In,
        PC,
        "AntiCheatMessageToClient",
        Some(95),
        RpcObject::Actor,
        Outcome::NotServed,
        &data,
        bits,
    );
    let line = format_event(&only_event(&rx));
    let expected = format!(
        "[RPC-IN rec=rpc:MMOPlayerController_C.AntiCheatMessageToClient impl=none phase=11 \
         peer=char:42 outcome=not_served class=MMOPlayerController_C object=actor idx=95 \
         name=AntiCheatMessageToClient bits={bits} len={} params={{Message=ByteProperty[3]:0a0b0c}} \
         hex={}]",
        data.len(),
        hex(&data)
    );
    assert_eq!(line, expected);
}

#[test]
fn a_scan_result_of_16_kib_is_logged_without_a_cut() {
    let (tap, rx) = tap();
    let message: Vec<u8> = (0..16_000u32)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    let (data, bits) = anticheat(message.clone());
    assert!(data.len() <= HEX_CAP, "the cap holds the whole call");
    tap.rpc(
        Flow::In,
        PC,
        "AntiCheatMessageToClient",
        Some(95),
        RpcObject::Actor,
        Outcome::NotServed,
        &data,
        bits,
    );
    let line = format_event(&only_event(&rx));
    assert!(line.contains(&format!("ByteProperty[16000]:{}", hex(&message))));
    assert!(line.contains(&format!(" hex={}", hex(&data))));
    assert!(!line.contains("_cut"), "nothing is cut");
}

/// The cap is 64 KiB; the codec of the anti-cheat report itself ends just above it, so a longer
/// message is an unmodeled one (an unresolved sub-object block).
#[test]
fn a_longer_message_is_cut_at_the_cap_with_its_full_length() {
    let (tap, rx) = tap();
    let data = vec![0x5a; HEX_CAP + 100];
    tap.unresolved_sub_object(None, None, &data, data.len() * 8);
    let line = format_event(&only_event(&rx));
    assert!(line.contains(&format!(" len={} ", data.len())), "len");
    assert!(line.ends_with(&format!(" hex={} hex_cut=true]", hex(&data[..HEX_CAP]))));
}

#[test]
fn a_reply_not_implemented_is_one_rpc_out_line() {
    // No s2c RPC is a stub any more (Phase 9 built the last ones, ClientExternalBonusInfo among them): a reply
    // that is not implemented (`impl = "none"`) is written the same way, here the area's maximum HP bonus.
    assert_eq!(
        matrix::rpc_record("ModularPlayerCharacter_C", "Client_SetAreaMaxHPBonusResult")
            .map(|r| r.impl_state),
        Some(Impl::None),
        "the test needs a reply that is not implemented"
    );
    let (tap, rx) = tap();
    let (data, bits) = bits_of(|w| {
        pawn::ClientSetAreaMaxHpBonusResultParams {
            bonus_value: Some(7),
        }
        .encode(w)
        .unwrap();
    });
    tap.rpc(
        Flow::Out,
        "ModularPlayerCharacter_C",
        "Client_SetAreaMaxHPBonusResult",
        None,
        RpcObject::Actor,
        Outcome::Sent,
        &data,
        bits,
    );
    let line = format_event(&only_event(&rx));
    let expected = format!(
        "[RPC-OUT rec=rpc:ModularPlayerCharacter_C.Client_SetAreaMaxHPBonusResult impl=none phase=11 \
         peer=char:42 outcome=sent class=ModularPlayerCharacter_C object=actor \
         name=Client_SetAreaMaxHPBonusResult bits={bits} len={} \
         params={{BonusValue=Some(7)}} hex={}]",
        data.len(),
        hex(&data)
    );
    assert_eq!(line, expected);
}

/// K120: a reply that names another player keeps its parameters and hex on its OUT line (nothing is held back).
/// The waiting list's removal `ClinetOpenServerRemovePlayer` is not built (phase 9 since K363, K366 (5)); an
/// implemented record is not logged at all, as the death notice, this test's record until K398 made it never sent,
/// is not any more.
#[test]
fn a_reply_that_may_name_other_players_carries_its_hex() {
    let (tap, rx) = tap();
    let (data, bits) = bits_of(|w| {
        pc::ClinetOpenServerRemovePlayerParams {
            player_name: Some(FString::new("Other")),
            player_count: Some(3),
        }
        .encode(w)
        .unwrap();
    });
    tap.rpc(
        Flow::Out,
        PC,
        "ClinetOpenServerRemovePlayer",
        None,
        RpcObject::Actor,
        Outcome::Sent,
        &data,
        bits,
    );
    let line = format_event(&only_event(&rx));
    assert!(
        line.starts_with(
            "[RPC-OUT rec=rpc:MMOPlayerController_C.ClinetOpenServerRemovePlayer impl=none phase=11 "
        ),
        "{line}"
    );
    assert!(
        line.contains(" outcome=sent class=MMOPlayerController_C object=actor "),
        "{line}"
    );
    assert!(line.contains(" params="), "{line}");
    assert!(line.ends_with(&format!(" hex={}]", hex(&data))), "{line}");
    assert!(
        !line.contains("others=true") && !line.contains("redacted"),
        "{line}"
    );
}

#[test]
fn an_implemented_record_is_not_logged() {
    let (tap, rx) = tap();
    let (data, bits) = bits_of(|w| pc::AuthorizeEnterGameParams {}.encode(w).unwrap());
    tap.rpc(
        Flow::In,
        PC,
        "AuthorizeEnterGame",
        Some(1),
        RpcObject::Actor,
        Outcome::Handled,
        &data,
        bits,
    );
    assert!(!tap.wants_rpc(PC, "AuthorizeEnterGame"));
    assert!(tap.wants_rpc(PC, "AntiCheatMessageToClient"));
    assert!(rx.try_recv().is_none(), "nothing for an implemented record");
}

#[test]
fn the_switched_off_log_writes_nothing() {
    let dump = WireDump::default();
    assert!(!dump.is_on());
    let tap = dump.tap(Peer::Character(CHARACTER));
    assert!(!tap.is_on());
    assert!(!tap.wants_rpc(PC, "AntiCheatMessageToClient"));
    assert!(!WireTap::off().is_on());
}

#[test]
fn a_full_channel_drops_and_counts_without_waiting() {
    let (dump, rx) = WireDump::channel(1);
    let tap = dump.tap(Peer::Character(CHARACTER));
    let (data, bits) = anticheat(vec![1]);
    for _ in 0..3 {
        tap.rpc(
            Flow::In,
            PC,
            "AntiCheatMessageToClient",
            Some(95),
            RpcObject::Actor,
            Outcome::NotServed,
            &data,
            bits,
        );
    }
    assert!(rx.try_recv().is_some());
    assert!(rx.try_recv().is_none());
    assert_eq!(rx.take_dropped(), 2);
    assert_eq!(rx.take_dropped(), 0, "the count restarts");
    assert_eq!(format_dropped(2), "[WIRE-DROPPED count=2]");
}

#[test]
fn a_tcp_record_not_implemented_is_one_tcp_line_with_opcode_and_hex() {
    let (tap, rx) = tap();
    // Phase 3 Task 29 implemented the sit request, the last TCP stub with a sub-opcode; the trigger clear
    // s2c 0x81/0x02 is not implemented (P9-554: its clear type waits for the RE); the HP set 0x07/0x00 this test
    // used is never sent (K398), as is the stance record 0x84/0x02 before it (K386).
    let msg = TcpMessage::MagicTriggerClear(MagicTriggerClear {
        trigger_clear_type: 1,
        caller_skill_id: 30_000_000,
        who_is_called: AnsiString::from_ascii("Caster").unwrap(),
    });
    tap.tcp(Flow::Out, &msg, Outcome::Sent);
    let event = only_event(&rx);
    let Body::Tcp { payload } = &event.body else {
        panic!("{event:?}");
    };
    let line = format_event(&event);
    assert!(
        line.starts_with(&format!(
            "[TCP-OUT rec=tcp:0x81:magic_trigger_clear impl=none phase=11 peer=char:42 \
             outcome=sent opcode=0x81 sub=0x02 len={}",
            payload.len()
        )),
        "{line}"
    );
    assert!(line.ends_with(&format!(" hex={}]", hex(payload))), "{line}");
}

/// An implemented control message writes no line: since P9-509 (a8b08e95f) built `NMT_Failure`, every NMT record
/// is implemented, so the NMT-IN line of a stub has no subject left; a refused one still writes its line.
#[test]
fn an_implemented_control_message_is_not_written() {
    let (tap, rx) = tap();
    tap.nmt(
        Flow::In,
        &NmtMessage::Failure(Failure {
            error_msg: FString::new("x"),
        }),
        Outcome::Handled,
    );
    assert!(
        rx.try_recv().is_none(),
        "an implemented record is not logged"
    );
    // Vacuum guard: the tap is on.
    tap.nmt_refused(16, &[22, 0xab]);
    assert!(
        rx.try_recv().is_some(),
        "control: a refused control message is written"
    );
}

#[test]
fn a_served_hardware_report_is_not_written() {
    const MAC: &str = "0123456789ABCDEF0123456789ABCDEF";
    const HWID: &str = "DEADBEEF-1234-5678-9ABC-DEF012345678";
    let (tap, rx) = tap();
    let (data, bits) = bits_of(|w| {
        pc::ServerSetMyMacAddressAndHardwareIdParams {
            mac_addr_str: Some(FString::new(MAC)),
            hardware_id_str: Some(FString::new(HWID)),
        }
        .encode(w)
        .unwrap();
    });
    tap.rpc(
        Flow::In,
        PC,
        "Server_SetMyMacAddressAndHardwareID",
        Some(158),
        RpcObject::Actor,
        Outcome::Handled,
        &data,
        bits,
    );
    // K120 writes `sensitive` data of an unserved request in full. This one is served since Phase 8 Task 20,
    // so the ids stand in no log at all.
    assert!(rx.try_recv().is_none());
}

/// Every record with a `secret` field, of the byte carriers: its line never carries raw bytes,
/// whatever the bytes are (a Socket.IO line carries its scrubbed JSON instead).
#[test]
fn no_redacted_record_ever_produces_raw_bytes() {
    let payload: Vec<u8> = (0u8..=255).collect();
    let mut checked = 0;
    for entry in matrix::records().iter().filter(|e| e.redacted) {
        let body = match entry.id.split_once(':') {
            Some(("tcp", _)) => Body::Tcp {
                payload: payload.clone(),
            },
            Some(("rpc", key)) => {
                let (class, name) = key.split_once('.').unwrap();
                Body::Rpc {
                    class: Box::leak(class.to_owned().into_boxed_str()),
                    name: Box::leak(name.to_owned().into_boxed_str()),
                    index: None,
                    object: RpcObject::Actor,
                    bits: payload.len() * 8,
                    data: payload.clone(),
                }
            }
            Some(("nmt", _)) => Body::Nmt {
                index: 0,
                bits: payload.len() * 8,
                data: payload.clone(),
            },
            _ => continue,
        };
        let line = format_event(&WireEvent {
            flow: Flow::In,
            peer: Peer::Character(CHARACTER),
            entry: Some(entry),
            outcome: Outcome::Received,
            body,
        });
        assert!(line.contains(" redacted=true"), "{line}");
        assert!(!line.contains("hex="), "{line}");
        checked += 1;
    }
    // Vacuum guard: the catalog marks secret fields in TCP (login), RPCs and NMT.
    assert!(checked >= 3, "only {checked} redacted records");
}

#[test]
fn a_socketio_upgrade_line_carries_the_request_and_every_header() {
    let (dump, rx) = WireDump::channel(8);
    let tap = dump.tap(Peer::Socket("abc".to_owned()));
    let headers = vec![
        (
            "host".to_owned(),
            "chat.riseonlineworld.com:8443".to_owned(),
        ),
        ("upgrade".to_owned(), "websocket".to_owned()),
        ("headertoken".to_owned(), "0123456789abcdef".to_owned()),
    ];
    // GUID and TKN are `secret` handshake keys of chat_auction (catalog); RND is not. A key
    // written with a percent escape or another case is still found; a pair without `=` is kept.
    let target = "/socket.io/?EIO=4&transport=websocket&GUID=gggg&RND=rrr&tkn=tttttt&%47UID=x&TKN";
    tap.socketio_upgrade("chat_auction", || {
        ("GET".to_owned(), target.to_owned(), headers.clone())
    });
    let event = only_event(&rx);
    assert_eq!(event.record_id(), "?");
    assert_eq!(event.throttle_key(), "?:sio-upgrade:chat_auction");
    assert_eq!(
        format_event(&event),
        r#"[SIO-UPGRADE peer=sid:abc service=chat_auction method=GET redacted=true target=/socket.io/?EIO=4&transport=websocket&GUID=<redacted:4>&RND=rrr&tkn=<redacted:6>&%47UID=<redacted:1>&TKN headers=[["host","chat.riseonlineworld.com:8443"],["upgrade","websocket"],["headertoken","0123456789abcdef"]]]"#
    );
    // Without a secret query value nothing says `redacted`; a target without a query is kept.
    tap.socketio_upgrade("clan", || {
        ("GET".to_owned(), "/socket.io/".to_owned(), headers.clone())
    });
    assert_eq!(
        format_event(&only_event(&rx)),
        r#"[SIO-UPGRADE peer=sid:abc service=clan method=GET target=/socket.io/ headers=[["host","chat.riseonlineworld.com:8443"],["upgrade","websocket"],["headertoken","0123456789abcdef"]]]"#
    );
}

#[test]
fn an_upgrade_of_a_service_the_catalog_does_not_name_hides_every_query_value() {
    let (dump, rx) = WireDump::channel(8);
    let tap = dump.tap(Peer::Socket("abc".to_owned()));
    tap.socketio_upgrade("no_such_service", || {
        (
            "GET".to_owned(),
            "/socket.io/?EIO=4&anything=secretish&empty=".to_owned(),
            Vec::new(),
        )
    });
    assert_eq!(
        format_event(&only_event(&rx)),
        "[SIO-UPGRADE peer=sid:abc service=no_such_service method=GET redacted=true \
         target=/socket.io/?EIO=<redacted:1>&anything=<redacted:9>&empty= headers=[]]"
    );
}

#[test]
fn an_upgrade_line_is_cut_at_the_line_cap() {
    // K123: one line is at most HEX_CAP bytes, however many headers the request carries.
    let (dump, rx) = WireDump::channel(8);
    let tap = dump.tap(Peer::Socket("abc".to_owned()));
    let headers: Vec<(String, String)> = (0..2000)
        .map(|n| (format!("x-filler-{n}"), "ü".repeat(60)))
        .collect();
    let raw_len: usize = headers.iter().map(|(k, v)| k.len() + v.len()).sum();
    assert!(
        raw_len > 2 * HEX_CAP,
        "the request must be far over the cap"
    );
    tap.socketio_upgrade("chat_auction", || {
        (
            "GET".to_owned(),
            "/socket.io/?TKN=secret".to_owned(),
            headers,
        )
    });
    let line = format_event(&only_event(&rx));
    // The cut lands on a character boundary; `ü` is 2 bytes, so the line is the cap or 1 byte less.
    assert!(
        (HEX_CAP - 1..=HEX_CAP).contains(&line.len()),
        "{} bytes",
        line.len()
    );
    assert!(
        line.starts_with(
            "[SIO-UPGRADE peer=sid:abc service=chat_auction method=GET redacted=true \
             target=/socket.io/?TKN=<redacted:6> headers=[["
        ),
        "{}",
        line.chars().take(150).collect::<String>()
    );
    assert!(line.ends_with(" line_cut=true]"));
    assert!(!line.contains("secret"));
    // A line under the cap is not marked.
    tap.socketio_upgrade("clan", || ("GET".to_owned(), "/".to_owned(), Vec::new()));
    let short = format_event(&only_event(&rx));
    assert!(!short.contains("line_cut"), "{short}");
}

#[test]
fn a_switched_off_log_writes_no_upgrade_line() {
    // The receiver exists, so a hook that ignored the switch would reach it.
    let (dump, rx) = WireDump::switched_off_channel(8);
    assert!(!dump.is_on());
    let tap = dump.tap(Peer::Socket("abc".to_owned()));
    let mut copied = false;
    tap.socketio_upgrade("chat_auction", || {
        copied = true;
        ("GET".to_owned(), "/".to_owned(), Vec::new())
    });
    assert!(
        !copied,
        "the request is not even copied when the log is off"
    );
    assert!(rx.try_recv().is_none());
    // Vacuum guard: the channel is connected; an event handed to it directly arrives.
    dump.submit(WireEvent {
        flow: Flow::In,
        peer: Peer::Socket("abc".to_owned()),
        entry: None,
        outcome: Outcome::Received,
        body: Body::SocketIoUpgrade {
            service: "clan",
            method: "GET".to_owned(),
            target: "/".to_owned(),
            headers: Vec::new(),
        },
    });
    assert!(rx.try_recv().is_some());
}

#[test]
fn a_socketio_event_carries_json_only_without_a_marked_field() {
    let (dump, rx) = WireDump::channel(8);
    let tap = dump.tap(Peer::Socket("abc".to_owned()));
    // A record that is not implemented (an implemented one is not written, `socketio_event`): the monster shout,
    // since every clan request is served (the last one, character-shortcuts, by P11 forum WP-3.3).
    assert_eq!(
        matrix::socketio_record("clan", ro_protocol::Dir::S2C, "shout-monsterinfo")
            .map(|r| r.impl_state),
        Some(Impl::None),
        "vacuum guard: a record that is not implemented"
    );
    tap.socketio(
        Flow::Out,
        "clan",
        "shout-monsterinfo",
        Outcome::Refused,
        || r#"{"text":"merhaba"}"#.to_owned(),
        || None,
    );
    let line = format_event(&only_event(&rx));
    assert_eq!(
        line,
        "[SIO-OUT rec=socketio:clan.s2c.shout_monster impl=none phase=11 peer=sid:abc \
         outcome=refused service=clan event=shout-monsterinfo len=18 json={\"text\":\"merhaba\"}]"
    );
    // The subevent sign-in carries the session key; it is implemented since P9-499, so it is not written at all.
    tap.socketio(
        Flow::In,
        "subevent",
        "Server_SubEventAuth",
        Outcome::Handled,
        || r#"{"session_key":"SECRETKEY"}"#.to_owned(),
        || Some("SubEventAuth { session_key: \"<redacted>\" }".to_owned()),
    );
    assert!(
        rx.try_recv().is_none(),
        "an implemented record is not written"
    );
    tap.socketio(
        Flow::In,
        "chat_auction",
        "notAnEvent",
        Outcome::Ignored,
        || r#"{"sessionKey":"SECRETKEY"}"#.to_owned(),
        || Some("never".to_owned()),
    );
    // Follow-up 41b: an event outside the catalog writes its scrubbed JSON (no parameters).
    let line = format_event(&only_event(&rx));
    assert!(
        line.starts_with("[SIO-IN rec=? impl=unknown phase=?"),
        "{line}"
    );
    assert!(
        line.contains(r#"json={"sessionKey":"<redacted:9>"}"#),
        "{line}"
    );
    assert!(
        !line.contains("SECRETKEY") && !line.contains("never"),
        "{line}"
    );
}

#[test]
fn an_unresolved_sub_object_call_is_written_with_its_bytes() {
    let (tap, rx) = tap();
    tap.unresolved_sub_object(
        Some("SocialThing".to_owned()),
        Some(0xdead_beef),
        &[0x12, 0xab, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x1f],
        77,
    );
    let line = format_event(&only_event(&rx));
    assert_eq!(
        line,
        "[RPC-IN rec=? impl=unknown phase=? peer=char:42 outcome=not_served \
         object=unresolved_sub_object object_name=SocialThing checksum=0xdeadbeef bits=77 len=10 hex=12ab000102030405061f]"
    );
}

#[test]
fn the_suppressed_line_names_the_record_and_the_count() {
    assert_eq!(
        format_suppressed(
            &Peer::Character(CHARACTER),
            "rpc:MMOPlayerController_C.AntiCheatMessageToClient",
            5
        ),
        "[WIRE-SUPPRESSED rec=rpc:MMOPlayerController_C.AntiCheatMessageToClient peer=char:42 count=5]"
    );
}

#[test]
fn a_reply_is_known_by_its_payload_type_not_its_shared_event_name() {
    let (dump, rx) = WireDump::channel(8);
    let tap = dump.tap(Peer::Socket("abc".to_owned()));
    // the monster announcement is not implemented; its record is found by the payload type
    let json = r#"{"player_name":"P"}"#;
    tap.socketio_payload::<ro_protocol::socketio::ShoutMonster>(
        Flow::Out,
        "clan",
        "message",
        Outcome::Sent,
        || json.to_owned(),
        || None,
    );
    assert_eq!(
        format_event(&only_event(&rx)),
        format!(
            "[SIO-OUT rec=socketio:clan.s2c.shout_monster impl=none phase=11 peer=sid:abc \
             outcome=sent service=clan event=message len={} json={json}]",
            json.len()
        )
    );
    // Two replies of one wire name (`Client_LuckyDrawResult`), told apart by their payload types. Both are
    // implemented since P9-499, so the lookup is checked and nothing is written.
    let id_of = |entry: Option<&'static matrix::MatrixEntry>| entry.map(|e| e.id);
    assert_eq!(
        id_of(matrix::socketio_payload_record::<
            ro_protocol::socketio::LuckyDrawSessionReply,
        >()),
        Some("socketio:subevent.s2c.lucky_draw_session_reply")
    );
    assert_eq!(
        id_of(matrix::socketio_payload_record::<
            ro_protocol::socketio::LuckyDrawCleanReply,
        >()),
        Some("socketio:subevent.s2c.lucky_draw_clean_reply")
    );
    tap.socketio_payload::<ro_protocol::socketio::LuckyDrawCleanReply>(
        Flow::Out,
        "subevent",
        "Client_LuckyDrawResult",
        Outcome::Sent,
        || "{}".to_owned(),
        || None,
    );
    assert!(
        rx.try_recv().is_none(),
        "an implemented record is not written"
    );
    tap.socketio_payload::<String>(
        Flow::Out,
        "clan",
        "message",
        Outcome::Sent,
        || r#"{"token":"SECRET","zone":7}"#.to_owned(),
        || None,
    );
    let line = format_event(&only_event(&rx));
    assert!(line.starts_with("[SIO-OUT rec=? impl=unknown"), "{line}");
    assert!(
        line.contains(r#"json={"token":"<redacted:6>","zone":7}"#),
        "{line}"
    );
    assert!(!line.contains("SECRET"), "{line}");
}

/// Follow-up 41b: a client Socket.IO event the catalog does not model (once the clan `teleport-event`,
/// modelled since Phase 6; here a made-up name) is written with its JSON through the scrubber, so it can
/// be reverse engineered; a session key in it stays redacted. Throttled by service and event.
#[test]
fn an_unknown_socketio_event_writes_its_scrubbed_json() {
    let (dump, rx) = WireDump::channel(8);
    let tap = dump.tap(Peer::Socket("abc".to_owned()));
    let json = r#"{"zone":21,"x":1.5,"inner":{"sessionKey":"KEY123"}}"#;
    tap.socketio(
        Flow::In,
        "clan",
        "unmodelled-event",
        Outcome::Ignored,
        || json.to_owned(),
        || None,
    );
    let event = only_event(&rx);
    assert_eq!(event.throttle_key(), "?:sio:clan.unmodelled-event");
    assert_eq!(
        format_event(&event),
        format!(
            "[SIO-IN rec=? impl=unknown phase=? peer=sid:abc outcome=ignored service=clan event=unmodelled-event len={} json={{\"inner\":{{\"sessionKey\":\"<redacted:6>\"}},\"x\":1.5,\"zone\":21}} redacted=true]",
            json.len()
        )
    );
}

/// The two example lines of `docs/tools/logging.md`, byte for byte (`docs/tools/wire-dump.md` keeps the
/// line its experiment recorded for `AntiCheatMessageToServer`, implemented since and not logged here).
#[test]
fn the_documented_example_lines_are_exact() {
    let (tap, rx) = tap();
    let (data, bits) = anticheat(vec![0xde, 0xad, 0xbe, 0xef]);
    tap.rpc(
        Flow::In,
        PC,
        "AntiCheatMessageToClient",
        Some(95),
        RpcObject::Actor,
        Outcome::NotServed,
        &data,
        bits,
    );
    assert_eq!(
        format_event(&only_event(&rx)),
        "[RPC-IN rec=rpc:MMOPlayerController_C.AntiCheatMessageToClient impl=none phase=11 \
         peer=char:42 outcome=not_served class=MMOPlayerController_C object=actor idx=95 \
         name=AntiCheatMessageToClient bits=49 len=7 params={Message=ByteProperty[4]:deadbeef} \
         hex=0900bc5b7ddf01]"
    );
    // The server writes RPCs with the engine's send rules: a parameter it does not set is not sent. The /who
    // answer (not built) is a reply with one parameter; the event match's reward list this line showed before is
    // implemented since P9-556 and is not logged any more.
    assert_eq!(
        matrix::rpc_record("ModularPlayerCharacter_C", "ChatWhoResponse").map(|r| r.impl_state),
        Some(Impl::None),
        "the example needs a reply that is not implemented"
    );
    tap.rpc(
        Flow::Out,
        "ModularPlayerCharacter_C",
        "ChatWhoResponse",
        Some(129),
        RpcObject::Actor,
        Outcome::Sent,
        &[0x00],
        1,
    );
    assert_eq!(
        format_event(&only_event(&rx)),
        "[RPC-OUT rec=rpc:ModularPlayerCharacter_C.ChatWhoResponse impl=none phase=11 peer=char:42 \
         outcome=sent class=ModularPlayerCharacter_C object=actor idx=129 name=ChatWhoResponse bits=1 \
         len=1 params={NumberOfPlayers=None} hex=00]"
    );
}

/// Fix round 1, I1: a payload whose content is not modeled keeps every key in its JSON, but the string
/// value of a secret-looking key (at any depth) is written as `<redacted:len>`. The records of the catalog
/// that kept any object (the subevent draw requests) are implemented since P9-499 and not written, so an
/// event and a reply outside the catalog stand for them: the scrubber is the same for both.
#[test]
fn an_unvetted_payload_never_writes_a_secret_looking_value() {
    let (dump, rx) = WireDump::channel(8);
    let tap = dump.tap(Peer::Socket("abc".to_owned()));
    let json = r#"{"sessionKey":"S3CR3T","nested":{"token":"T0K3N","list":[{"Password":"PW1"}]},"zone":21}"#;
    tap.socketio(
        Flow::In,
        "subevent",
        "Server_NoSuchDrawEvent",
        Outcome::Handled,
        || json.to_owned(),
        || None,
    );
    tap.socketio_payload::<String>(
        Flow::Out,
        "subevent",
        "Client_NoSuchDrawReply",
        Outcome::Sent,
        || json.to_owned(),
        || None,
    );
    for _ in 0..2 {
        let line = format_event(&rx.try_recv().expect("an event"));
        for secret in ["S3CR3T", "T0K3N", "PW1"] {
            assert!(!line.contains(secret), "{line}");
        }
        assert!(line.contains(r#""sessionKey":"<redacted:6>""#), "{line}");
        assert!(line.contains(r#""token":"<redacted:5>""#), "{line}");
        assert!(line.contains(r#""Password":"<redacted:3>""#), "{line}");
        assert!(line.contains(r#""zone":21"#), "the other keys stay: {line}");
    }
}

/// Fix round 1, M2: the lookup keys the hooks binary-search are unique (the generator refuses a
/// duplicate); the server's replies may share a wire name, they are found by payload type.
#[test]
fn the_lookup_keys_are_unique() {
    let rpcs = matrix::rpc_keys();
    assert!(rpcs.len() > 800, "vacuum guard: {} RPC keys", rpcs.len());
    assert!(
        rpcs.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1)),
        "duplicate or unsorted RPC key"
    );
    let events: Vec<_> = matrix::socketio_keys()
        .iter()
        .filter(|(_, dir, _, _)| *dir == "c2s")
        .collect();
    assert!(
        events.len() > 10,
        "vacuum guard: {} c2s events",
        events.len()
    );
    assert!(
        events
            .windows(2)
            .all(|w| (w[0].0, w[0].2) < (w[1].0, w[1].2)),
        "duplicate or unsorted c2s Socket.IO key"
    );
}

/// K120: nothing is held back for other players: an OUT line of a record that names them carries
/// its hex like any other.
#[test]
fn nothing_is_held_back_for_other_players() {
    let payload: Vec<u8> = (0u8..=255).collect();
    let mut checked = 0;
    for entry in matrix::records()
        .iter()
        .filter(|e| e.others && !e.redacted && e.id.starts_with("rpc:"))
    {
        let (class, name) = entry.id["rpc:".len()..].split_once('.').unwrap();
        let line = format_event(&WireEvent {
            flow: Flow::Out,
            peer: Peer::Character(CHARACTER),
            entry: Some(entry),
            outcome: Outcome::Sent,
            body: Body::Rpc {
                class: Box::leak(class.to_owned().into_boxed_str()),
                name: Box::leak(name.to_owned().into_boxed_str()),
                index: None,
                object: RpcObject::Actor,
                bits: payload.len() * 8,
                data: payload.clone(),
            },
        });
        assert!(line.contains(" hex="), "{line}");
        assert!(
            !line.contains("redacted") && !line.contains("others=true"),
            "{line}"
        );
        checked += 1;
    }
    assert!(checked > 5, "vacuum guard: only {checked} records");
}

/// Fix round 1, M6: messages without a known record are throttled by what is known of them, not
/// in one shared bucket.
#[test]
fn unknown_records_have_their_own_throttle_keys() {
    let event = |body| WireEvent {
        flow: Flow::In,
        peer: Peer::Character(CHARACTER),
        entry: None,
        outcome: Outcome::Ignored,
        body,
    };
    let sub = event(Body::Rpc {
        class: "",
        name: "",
        index: None,
        object: RpcObject::Unresolved {
            name: Some("Thing".to_owned()),
            checksum: Some(0x10),
        },
        bits: 8,
        data: Vec::new(),
    });
    let sio = |name: &str| {
        event(Body::SocketIo {
            service: "clan",
            event: name.to_owned(),
            len: 2,
            json: None,
            params: None,
        })
    };
    assert_eq!(sub.throttle_key(), "?:sub:Thing:0x00000010");
    assert_eq!(sio("a").throttle_key(), "?:sio:clan.a");
    assert_ne!(sio("a").throttle_key(), sio("b").throttle_key());
    let known = matrix::rpc_record(PC, "AntiCheatMessageToClient").unwrap();
    let mut with_record = sio("a");
    with_record.entry = Some(known);
    assert_eq!(with_record.throttle_key(), known.id);
}

#[test]
fn the_scrubber_keeps_keys_and_hides_only_the_catalogs_secret_marks() {
    use ro_protocol::wire_dump::scrub_json;
    assert_eq!(
        scrub_json(r#"{"a":1,"TKN":"x","GUID":42,"deep":[{"MacAddr":"m","ok":true}]}"#),
        r#"{"GUID":"<redacted:2>","TKN":"<redacted:1>","a":1,"deep":[{"MacAddr":"m","ok":true}]}"#
    );
    assert_eq!(
        scrub_json(r#"{"session_key":{"inner":"abc","n":5}}"#),
        r#"{"session_key":{"inner":"<redacted:3>","n":"<redacted:1>"}}"#
    );
    assert_eq!(scrub_json("not json"), "not json");
    assert_eq!(scrub_json("sessionKey=abc"), "<redacted:14>");
}

/// Every Socket.IO field the catalog marks `secret` (handshake query and event params, by wire
/// name) is caught by the scrubber's key list; the list may not drift from the catalog.
#[test]
fn the_scrubbers_keys_cover_every_socketio_secret_mark_of_the_catalog() {
    use ro_protocol::wire_dump::secret_looking_key;
    let path = format!(
        "{}/../../catalog/socketio/events.toml",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).expect("the catalog file");
    let mut names: Vec<String> = Vec::new();
    let mut table: Vec<&str> = Vec::new();
    let mut flush = |table: &mut Vec<&str>| {
        if table.iter().any(|l| l.trim() == "secret = true") {
            let wire = |key: &str| {
                table.iter().find_map(|l| {
                    l.trim()
                        .strip_prefix(key)
                        .and_then(|r| r.trim_start().strip_prefix('='))
                        .map(|v| v.trim().trim_matches('"').to_owned())
                })
            };
            if let Some(name) = wire("json_name ").or_else(|| wire("name ")) {
                names.push(name);
            }
        }
        table.clear();
    };
    for line in text.lines() {
        if line.starts_with("[[") {
            flush(&mut table);
        }
        table.push(line);
    }
    flush(&mut table);
    assert!(
        names.len() >= 5 && names.iter().any(|n| n == "session_key"),
        "vacuum guard: the catalog's secret marks were read: {names:?}"
    );
    for name in &names {
        assert!(secret_looking_key(name), "{name} is not scrubbed");
    }
}

// --- Refused zone TCP frames (G-Q-63) ------------------------------------------------------------

/// The line prefix of a refused c2s frame of the known record `id`, up to `decode_error=`.
fn refused_prefix(id: &str, opcode: &str, sub: &str, len: usize) -> String {
    let e = matrix::record(id).unwrap();
    format!(
        "[TCP-IN rec={} impl={} phase={} peer=char:42 outcome=refused opcode={opcode} sub={sub} \
         len={len} decode_error=",
        e.id,
        e.impl_state.as_str(),
        e.phase
    )
}

/// Every TCP record has exactly one layout key, and a payload finds the records of its opcode,
/// direction and sub-opcode: one, several (told apart by `when`) or none.
#[test]
fn every_tcp_layout_key_names_its_record() {
    use ro_protocol::Dir;
    let keys = matrix::tcp_keys();
    let tcp_records: Vec<_> = matrix::records()
        .iter()
        .filter(|e| e.id.starts_with("tcp:"))
        .collect();
    assert!(
        tcp_records.len() > 100,
        "vacuum guard: {} TCP records",
        tcp_records.len()
    );
    assert_eq!(keys.len(), tcp_records.len(), "one key per record");
    for e in &tcp_records {
        let named = keys.iter().filter(|(_, _, _, id)| *id == e.id).count();
        assert_eq!(named, 1, "{}", e.id);
    }
    let ids = |dir, payload: &[u8]| -> Vec<&str> {
        let mut ids: Vec<_> = matrix::tcp_layout_records(dir, payload)
            .map(|e| e.id)
            .collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(
        ids(Dir::C2S, &[0x05, 0x01]),
        ["tcp:0x05:town_return_request"]
    );
    assert_eq!(
        ids(Dir::S2C, &[0x05, 0x01]),
        ["tcp:0x05:actor_init_transform"],
        "s2c 0x05 has no sub-opcode"
    );
    assert_eq!(
        ids(Dir::C2S, &[0x05, 0x03]),
        ["tcp:0x05:gate_teleport_request"],
        "the gate request (Phase 2 Task 15)"
    );
    assert!(
        ids(Dir::C2S, &[0x05, 0x02]).is_empty(),
        "c2s 0x05/0x02 is not modeled"
    );
    assert!(
        ids(Dir::C2S, &[0x45, 0x01]).is_empty(),
        "an opcode outside the catalog"
    );
    assert!(ids(Dir::C2S, &[]).is_empty());
    assert_eq!(ids(Dir::C2S, &[0x01, 0x00]), ["tcp:0x01:login_request"]);
    assert_eq!(
        ids(Dir::C2S, &[0x41, 0x01]),
        [
            "tcp:0x41:squad_game_cancel_find_match",
            "tcp:0x41:squad_game_find_match"
        ],
        "two layouts told apart by `when`"
    );
}

/// G-Q-63: a c2s frame the zone TCP reader refuses (here a sub-opcode the catalog does not model;
/// 0x05/0x03, the gate click of 2026-12-10, is modeled since Phase 2 Task 15) is one TCP-IN line with
/// its plaintext bytes; no record is known.
#[test]
fn a_refused_frame_of_an_unknown_sub_opcode_is_written_with_its_bytes() {
    let (tap, rx) = tap();
    tap.tcp_refused(&[0x05, 0x02, 0xaa, 0xbb]);
    let event = only_event(&rx);
    assert_eq!(
        (event.flow, event.outcome, event.entry),
        (Flow::In, Outcome::Refused, None)
    );
    assert_eq!(event.throttle_key(), "?:tcp:0x05:0x02");
    assert_eq!(
        format_event(&event),
        "[TCP-IN rec=? impl=unknown phase=? peer=char:42 outcome=refused opcode=0x05 sub=0x02 \
         len=4 decode_error=no layout for opcode 0x05, sub-opcode Some(2), c2s hex=0502aabb]"
    );
}

/// G-Q-63: a frame of a known record whose bytes do not decode names its record, implemented or
/// not (the server could not serve these bytes), with the decode error and the bytes.
#[test]
fn a_refused_frame_of_a_malformed_known_record_is_written_with_its_bytes() {
    let (tap, rx) = tap();
    // c2s 0x05/0x01 `town_return_request` has no field: a byte after the sub-opcode is left over.
    tap.tcp_refused(&[0x05, 0x01, 0xff]);
    let line = format_event(&only_event(&rx));
    assert!(
        line.starts_with(&refused_prefix(
            "tcp:0x05:town_return_request",
            "0x05",
            "0x01",
            3
        )),
        "{line}"
    );
    assert!(line.ends_with(" hex=0501ff]"), "{line}");
    assert!(!line.contains("params="), "{line}");

    // An implemented record: c2s 0x80 keepalive cut short.
    let mut short = Vec::new();
    TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 9 })
        .encode(&mut short)
        .unwrap();
    short.truncate(short.len() - 3);
    tap.tcp_refused(&short);
    let line = format_event(&only_event(&rx));
    assert!(
        line.starts_with(&refused_prefix(
            "tcp:0x80:ping_keepalive",
            "0x80",
            &format!("{:#04x}", short[1]),
            short.len()
        )),
        "{line}"
    );
    assert!(line.ends_with(&format!(" hex={}]", hex(&short))), "{line}");
}

/// R-SEC-1: a refused frame whose key names a record with a `secret` field (the login carries the
/// session key) never carries its bytes, also when the record is not pinned down (fail closed).
#[test]
fn a_refused_frame_of_a_secret_record_never_carries_its_bytes() {
    let (tap, rx) = tap();
    tap.tcp_refused(&[0x01, 0xde, 0xad, 0xbe, 0xef]);
    let event = only_event(&rx);
    let line = format_event(&event);
    assert!(
        line.starts_with("[TCP-IN rec=tcp:0x01:login_request "),
        "{line}"
    );
    assert!(line.contains(" redacted=true opcode=0x01 "), "{line}");
    assert!(line.contains(" len=5"), "{line}");
    assert!(
        !line.contains("hex=") && !line.contains("deadbeef"),
        "{line}"
    );
    // The same bytes without a record (as for a key that several layouts share): the key still
    // names the secret record, so no bytes.
    let unknown = WireEvent {
        entry: None,
        ..event
    };
    let line = format_event(&unknown);
    assert!(line.contains(" redacted=true "), "{line}");
    assert!(!line.contains("hex="), "{line}");
}

/// Several layouts share a key (c2s 0x41/0x01, told apart by `when`): the record stays unknown
/// and the bytes are written; nothing is decoded to choose one.
#[test]
fn a_refused_frame_of_a_shared_key_is_written_with_its_bytes() {
    let (tap, rx) = tap();
    tap.tcp_refused(&[0x41, 0x01]);
    let line = format_event(&only_event(&rx));
    assert!(
        line.starts_with(
            "[TCP-IN rec=? impl=unknown phase=? peer=char:42 outcome=refused opcode=0x41 \
             sub=0x01 len=2 decode_error="
        ),
        "{line}"
    );
    assert!(line.ends_with(" hex=4101]"), "{line}");
}

/// A refused frame is throttled by its opcode and, for an opcode with sub-opcodes in that
/// direction, its sub-opcode, so one chatty unknown message does not hold back another.
#[test]
fn refused_frames_are_throttled_by_opcode_and_sub_opcode() {
    let (tap, rx) = tap();
    for payload in [
        &[0x05u8, 0x02, 0x00][..],
        &[0x05, 0x05],
        &[0x45, 0x01, 0x02],
        &[0x45, 0x09],
    ] {
        tap.tcp_refused(payload);
    }
    let keys: Vec<_> = std::iter::from_fn(|| rx.try_recv())
        .map(|e| e.throttle_key().into_owned())
        .collect();
    assert_eq!(
        keys,
        [
            "?:tcp:0x05:0x02",
            "?:tcp:0x05:0x05",
            "?:tcp:0x45",
            "?:tcp:0x45"
        ]
    );
}

#[test]
fn a_refused_frame_is_not_written_while_the_log_is_off() {
    let (live, rx) = tap();
    WireDump::off()
        .tap(Peer::Character(CHARACTER))
        .tcp_refused(&[0x05, 0x03]);
    WireTap::off().tcp_refused(&[0x05, 0x03]);
    assert!(rx.try_recv().is_none());
    live.tcp_refused(&[0x05, 0x03]);
    assert!(
        rx.try_recv().is_some(),
        "control: the switched-on tap writes it"
    );
}

/// G-Q-64: a received control message that did not decode is one NMT-IN line, `refused`, with
/// its bytes; a known index names its record, an index outside the catalog none.
#[test]
fn a_control_message_that_did_not_decode_is_written_refused_with_its_bytes() {
    let (tap, rx) = tap();
    // NMT_DestructionInfo (22) has no codec (never sent, back in phase 8 by K403 (1)).
    tap.nmt_refused(16, &[22, 0xab]);
    let line = format_event(&only_event(&rx));
    assert!(
        line.starts_with(
            "[NMT-IN rec=nmt:DestructionInfo impl=implemented phase=8 peer=char:42 outcome=refused \
             index=22 name=DestructionInfo bits=16 len=2 decode_error="
        ),
        "{line}"
    );
    assert!(line.ends_with(" hex=16ab]"), "{line}");
    // An index outside the catalog has no record, so its line holds no decoding (as every carrier: the
    // parameters and their decode error are written only for a known record), only its bytes.
    tap.nmt_refused(8, &[0xff]);
    let line = format_event(&only_event(&rx));
    assert_eq!(
        line,
        "[NMT-IN rec=? impl=unknown phase=? peer=char:42 outcome=refused index=255 name=? \
         bits=8 len=1 hex=ff]"
    );
    tap.nmt_refused(0, &[]);
    assert!(rx.try_recv().is_none(), "no bits, no line");
}

/// R-SEC-1: a refused NMT_Login (it carries the GuidHash) never carries its bytes.
#[test]
fn a_refused_control_message_of_a_secret_record_never_carries_its_bytes() {
    let (tap, rx) = tap();
    // NMT_Login (5) with a truncated parameter block.
    tap.nmt_refused(40, &[5, 0xde, 0xad, 0xbe, 0xef]);
    let line = format_event(&only_event(&rx));
    assert!(
        line.starts_with(
            "[NMT-IN rec=nmt:Login impl=implemented phase=1 peer=char:42 outcome=refused \
             redacted=true index=5 name=Login bits=40 len=5"
        ),
        "{line}"
    );
    assert!(
        !line.contains("hex=") && !line.contains("deadbeef"),
        "{line}"
    );
}

#[test]
fn a_refused_control_message_is_not_written_while_the_log_is_off() {
    let (live, rx) = tap();
    WireDump::off()
        .tap(Peer::Character(CHARACTER))
        .nmt_refused(8, &[22]);
    WireTap::off().nmt_refused(8, &[22]);
    assert!(rx.try_recv().is_none());
    live.nmt_refused(8, &[22]);
    assert!(
        rx.try_recv().is_some(),
        "control: the switched-on tap writes it"
    );
}

/// Phase 4 area review M-5: both calls that carry the web shop's order token keep their bytes out of
/// the wire log.
#[test]
fn the_records_with_the_shops_order_token_are_redacted() {
    let mut found = 0;
    for name in ["ServerSendWebShop", "ServerPremiumReloadShop"] {
        for entry in matrix::records() {
            if entry.id.ends_with(name) {
                assert!(entry.redacted, "{}", entry.id);
                found += 1;
            }
        }
    }
    assert_eq!(found, 2, "vacuum guard");
}
