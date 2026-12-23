//! `ro-pcap walk-tcp` (Phase 3 Task 15a, T4-G5).
//!
//! The tests walk a built zone TCP stream (`common::combat_records`): what the walker counts and
//! prints, and that no text of a record reaches its report (K125). The walk of the official
//! captures is `tests/tcp_inventory.rs`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

mod common;

use common::combat_records::{
    CHICKEN, OWN_CHARACTER_ID, OWN_NAME, attack, client_0x06, durability, enc, name_message,
    own_mp, own_record, spawn_list, targeted_cast,
};
use common::tcp_capture::{
    HANDSHAKE_CLIENT_RECORDS, HANDSHAKE_RECORDS, LOGIN_REQUEST_FRAME, LOGIN_RESULT_FRAME,
    PUSH_FRAME, Zone,
};
use ro_pcap::walk_tcp;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EPlayerStateMessageType, Nation};
use ro_protocol::tcp::{
    ChatGeneralReceive, ChatPrivateSend, ChatSaySend, ClanKickMember, MagicTriggerClear,
    WriteLogFromServer,
};
use ro_protocol::text::AnsiString;

/// Whether `report` holds `text` in a form it could be read back from: the text itself, the
/// number list a derived `Debug` prints for its bytes, or its bytes in hexadecimal.
fn shows(report: &str, text: &str) -> bool {
    let bytes = text.as_bytes();
    let numbers: Vec<String> = bytes.iter().map(u8::to_string).collect();
    // Four bytes in a row are enough to recognize a text.
    let start = numbers
        .iter()
        .take(4)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    report.contains(text)
        || report.contains(&start)
        || report.contains(&hex::encode(bytes))
        || report.contains(&hex::encode(bytes.get(..4).unwrap_or(bytes)))
}

/// Walks the capture `zone` recorded and returns the report with every record listed. A failing
/// assertion says which check failed and never prints the report.
fn walked_whole(zone: Zone) -> String {
    let dir = tempfile::tempdir().unwrap();
    let capture = dir.path().join("zone-text.pcapng");
    std::fs::write(&capture, zone.finish()).unwrap();
    walk_tcp(&capture, Some(0..=u64::MAX)).unwrap()
}

/// A second invented name and a chat line.
const OTHER_NAME: &str = "Vexalonius";
const CHAT_LINE: &str = "meet me at the north gate";

#[test]
fn a_record_that_names_a_player_shows_no_text() {
    // Records the catalog does not mark as naming a player, yet whose text field is a player's
    // name: the caster of a magic trigger, the name of a party or clan event line, the member a
    // clan leader kicks.
    let mut zone = Zone::new(22_000);
    let trigger = zone.s2c(&enc(TcpMessage::MagicTriggerClear(MagicTriggerClear {
        trigger_clear_type: 1,
        caller_skill_id: 30_156_912,
        who_is_called: AnsiString::from_ascii(OWN_NAME).unwrap(),
    })));
    let log = zone.s2c(&enc(TcpMessage::WriteLogFromServer(WriteLogFromServer {
        message_type: EPlayerStateMessageType::PartyInvite,
        log_text: OTHER_NAME.into(),
        system_message_type: 0,
        reset_pvp: false,
        log_window_type_group: 0,
    })));
    let kick = zone.c2s(&enc(TcpMessage::ClanKickMember(ClanKickMember {
        target_player_name: OTHER_NAME.into(),
    })));
    let report = walked_whole(zone);
    assert!(
        !shows(&report, OWN_NAME),
        "the caster's name is in the report"
    );
    assert!(
        !shows(&report, OTHER_NAME),
        "a player's name is in the report"
    );
    // The records are listed, each with the length of its text and its other fields.
    for (frame, line) in [
        (trigger, "s2c 0x81/0x02 magic_trigger_clear: "),
        (log, "s2c 0x27/0x15 write_log_from_server: "),
        (kick, "c2s 0x27/0x24 clan_kick_member: "),
    ] {
        assert!(
            report.contains(&format!("  frame {frame} {line}")),
            "the record of frame {frame} is not listed by its catalog name"
        );
    }
    assert!(
        report.contains("caller_skill_id: 30156912, who_is_called: AnsiString(<9 chars>)"),
        "the trigger's other fields and the length of its text are not shown"
    );
    assert!(
        report.contains("message_type: PartyInvite, log_text: Utf8String(<10 chars>)"),
        "the log line's type and the length of its text are not shown"
    );
}

#[test]
fn a_chat_line_shows_no_text() {
    let mut zone = Zone::new(22_000);
    let say = zone.c2s(&enc(TcpMessage::ChatSaySend(ChatSaySend {
        message: CHAT_LINE.into(),
    })));
    zone.c2s(&enc(TcpMessage::ChatPrivateSend(ChatPrivateSend {
        message: CHAT_LINE.into(),
        target_player_id: 77,
    })));
    zone.s2c(&enc(TcpMessage::ChatGeneralReceive(ChatGeneralReceive {
        sender_name: OTHER_NAME.into(),
        message_text: CHAT_LINE.into(),
        my_player_id: 77,
        channel_id: 1,
        user_nation: Nation::Karus,
    })));
    let report = walked_whole(zone);
    assert!(!shows(&report, CHAT_LINE), "a chat line is in the report");
    assert!(
        !shows(&report, OTHER_NAME),
        "a chat sender's name is in the report"
    );
    assert!(
        report.contains(&format!(
            "  frame {say} c2s 0x27/0x10 chat_say_send: ChatSaySend(ChatSaySend {{ message: Utf8String(<25 chars>) }})"
        )),
        "the chat record is not listed with the length of its text"
    );
}

#[test]
fn an_undecodable_record_of_an_opcode_that_can_carry_text_shows_no_bytes() {
    // Records no catalog layout decodes, of opcodes whose catalog records hold a text: a squad
    // match request (0x41), a client status report (0x82), a chat or clan record (0x27). The
    // catalog marks none of the 0x41 and 0x82 records as naming a player.
    let with_name = |head: &[u8]| {
        let mut record = head.to_vec();
        record.extend(OWN_NAME.as_bytes());
        record
    };
    let mut zone = Zone::new(22_000);
    let squad = zone.c2s(&with_name(&[0x41, 0x01, 0x01, 0xff, 0xff, 0xff, 0x7f]));
    let status = zone.c2s(&with_name(&[0x82, 0xff]));
    let chat = zone.c2s(&with_name(&[0x27, 0xee]));
    // An open record of an opcode whose catalog records hold numbers only still shows its bytes:
    // a basic-attack request with one byte too many.
    let mut odd = client_0x06(CHICKEN);
    odd.push(0x01);
    let select = zone.c2s(&odd);
    let report = walked_whole(zone);
    assert!(
        !shows(&report, OWN_NAME),
        "the bytes of an open record are in the report"
    );
    for (frame, code, length) in [
        (squad, "0x41/0x01", 16),
        (status, "0x82", 11),
        (chat, "0x27/0xee", 11),
    ] {
        assert!(
            report.contains(&format!(
                "  frame {frame} c2s {code} open: no catalog layout decodes it, bytes 0..{length} ({length} bytes), raw bytes withheld"
            )),
            "the open record of frame {frame} is not listed with its position and length only"
        );
    }
    assert!(
        report.contains(&format!(
            "  frame {select} c2s 0x06 open: no catalog layout decodes it, bytes 0..12 (12 bytes), raw {}",
            hex::encode(&odd)
        )),
        "an open record of a numbers-only opcode lost its bytes"
    );
}

#[test]
fn the_clients_record_before_the_nonce_frame_is_read_plain() {
    // Catalog `tcp.cipher.start`: the session cipher starts after the nonce frame. The client's
    // 0x79 is sent before it, as a plain frame of the cipher type. Run through the cipher it
    // would be counted under an opcode that is not on the wire.
    let mut zone = Zone::new(22_000);
    let aimed = zone.c2s(&client_0x06(CHICKEN));
    let report = walked_whole(zone);
    assert!(
        report.contains(&format!(
            "  c2s 0x79: 1 ({PUSH_FRAME}..{PUSH_FRAME}) [login_push 1]\n"
        )),
        "the client's record before the nonce frame is not counted as 0x79 login_push"
    );
    assert!(
        report.contains(&format!("  frame {PUSH_FRAME} c2s 0x79 login_push: ")),
        "the client's record before the nonce frame is not listed as 0x79 login_push"
    );
    // The records after the nonce frame are still decrypted, in both directions.
    assert!(
        report.contains("[login_request 1]") && report.contains("[login_result 1]"),
        "the login pair after the nonce frame is not decoded"
    );
    assert!(
        report.contains(&format!("  frame {LOGIN_REQUEST_FRAME} c2s "))
            && report.contains(&format!("  frame {LOGIN_RESULT_FRAME} s2c ")),
        "the login pair is not listed at its frames"
    );
    assert!(
        report.contains(&format!(
            "  c2s 0x06: 1 ({aimed}..{aimed}) [basic_attack_request 1]\n"
        )),
        "a client record after the nonce frame is not decrypted"
    );
    // The client sent three records: no count line of a fourth opcode exists.
    assert_eq!(
        report.lines().filter(|l| l.starts_with("  c2s ")).count(),
        3,
        "the client's count lines"
    );
}

#[test]
fn a_connection_without_the_zone_login_shows_counts_only() {
    // A nonce frame alone does not make a connection a zone stream. What may be printed is
    // argued from the zone catalog, so fields and bytes are shown only when the first encrypted
    // records are the login request and its answer (`tcp.cipher.start`). Any other connection
    // that begins with a nonce frame shows counts by first byte and nothing else.
    let mut zone = Zone::without_login(40_000);
    let first = zone.c2s(&client_0x06(CHICKEN));
    zone.c2s(&enc(TcpMessage::ChatSaySend(ChatSaySend {
        message: CHAT_LINE.into(),
    })));
    let last = zone.s2c(&enc(TcpMessage::MagicTriggerClear(MagicTriggerClear {
        trigger_clear_type: 1,
        caller_skill_id: 30_156_912,
        who_is_called: AnsiString::from_ascii(OWN_NAME).unwrap(),
    })));
    let report = walked_whole(zone);
    assert!(
        report.contains("0 zone TCP streams, 1 other connection"),
        "the connection is counted as a zone stream"
    );
    assert!(
        report.contains(&format!(
            "stream 0: port 40000, no zone login after the nonce frame, 4 records (3 c2s), frames {PUSH_FRAME}..{last}"
        )),
        "the connection's header does not say that it is no zone stream"
    );
    assert!(
        !report.contains("\n  frame "),
        "a record of a connection that is no zone stream is listed"
    );
    assert!(
        !shows(&report, CHAT_LINE) && !shows(&report, OWN_NAME),
        "a text of a connection that is no zone stream is in the report"
    );
    assert!(
        !report.contains(&hex::encode(client_0x06(CHICKEN))),
        "bytes of a connection that is no zone stream are in the report"
    );
    // Counted by first byte, without a catalog name.
    assert!(
        report.contains(&format!("  c2s 0x06: 1 ({first}..{first})\n")),
        "the records are not counted by their first byte"
    );
    assert!(
        !report.contains("magic_trigger_clear") && !report.contains("chat_say_send"),
        "a catalog name is given to a record of a connection that is no zone stream"
    );
}

#[test]
fn an_open_record_longer_than_the_catalog_records_of_its_opcode_shows_no_bytes() {
    // The catalog records of 0x19 hold numbers only, and the longest counts 49 bytes (the
    // server's cast announcement with a secondary target; the client's targeted cast is 40). An
    // undecodable record is by definition none of them: one that is longer has room for
    // something the catalog does not know, so its bytes are not shown.
    let mut long = targeted_cast(CHICKEN);
    long.extend(OWN_NAME.as_bytes());
    long.resize(70, 0);
    // A targeted cast with one byte too many is undecodable and within the length.
    let mut odd = targeted_cast(CHICKEN);
    odd.push(0x01);
    let mut zone = Zone::new(22_000);
    let cast = zone.c2s(&odd);
    let padded = zone.c2s(&long);
    let report = walked_whole(zone);
    assert!(
        !shows(&report, OWN_NAME),
        "the bytes of a long open record are in the report"
    );
    assert!(
        report.contains(&format!(
            "  frame {padded} c2s 0x19 open: no catalog layout decodes it, bytes 0..70 (70 bytes), raw bytes withheld"
        )),
        "the long open record is not listed with its position and length only"
    );
    assert!(
        report.contains(&format!(
            "  frame {cast} c2s 0x19 open: no catalog layout decodes it, bytes 0..41 (41 bytes), raw {}",
            hex::encode(&odd)
        )),
        "an open record within the catalog's lengths lost its bytes"
    );
}

#[test]
fn tcp_walk_counts_match_what_the_stream_holds() {
    let mut zone = Zone::new(22_000);
    let own = zone.s2c(&own_record());
    let spawn = zone.s2c(&spawn_list());
    let select = zone.c2s(&client_0x06(CHICKEN));
    zone.c2s(&[0x18, 0x01]);
    let first = zone.s2c(&durability());
    zone.s2c(&durability());
    let last = zone.s2c_pair(
        &name_message(1, -20, "Chicken", CHICKEN, 0),
        &attack(CHICKEN),
    );
    let mp = zone.s2c_enveloped(&own_mp());
    let dir = tempfile::tempdir().unwrap();
    let capture = dir.path().join("zone-walk.pcapng");
    std::fs::write(&capture, zone.finish()).unwrap();
    let report = walk_tcp(&capture, None).unwrap();
    assert!(
        report.starts_with("zone-walk.pcapng: 1 zone TCP streams"),
        "the walker report lacks the expected line (the report is not printed)"
    );
    // The nine records sent above and the three of the handshake (the nonce frame is no record).
    assert!(
        report.contains(&format!(
            "stream 0: zone port 22000, {} records ({} c2s), frames {PUSH_FRAME}..{mp}, bytes after the last whole frame: s2c 0, c2s 0",
            9 + HANDSHAKE_RECORDS,
            2 + HANDSHAKE_CLIENT_RECORDS
        )),
        "the walker report lacks the expected line (the report is not printed)"
    );
    for line in [
        format!(
            "  s2c 0x34/0x00: 2 ({first}..{}) [item_durability_update_self 2]\n",
            first + 1
        ),
        format!("  s2c 0x06: 1 ({last}..{last}) [player_attack_event 1]\n"),
        format!("  s2c 0x15/0x02: 1 ({last}..{last}) [name_message_hp_2 1]\n"),
        // The envelope is counted as its inner record.
        format!("  s2c 0x08/0x01: 1 ({mp}..{mp}) [party_member_mp_update 1]\n"),
        format!("  s2c 0x03/0x01: 1 ({own}..{own}) [actor_spawn_self_compact 1]\n"),
        format!("  s2c 0x03/0x05: 1 ({spawn}..{spawn}) [actor_spawn_full_list 1]\n"),
        format!("  spawn list entries UnitMonster: 3 ({spawn}..{spawn})\n"),
        "  c2s 0x18/0x01: 1 ".to_owned(),
        // The basic-attack request (Phase 3 Task 16).
        format!("  c2s 0x06: 1 ({select}..{select}) [basic_attack_request 1]\n"),
    ] {
        assert!(report.contains(&line), "the report lacks: {line}");
    }
    assert!(
        !report.contains(
            "
  frame "
        ),
        "no record is listed without a frame range"
    );

    // Per frame: the record name with its fields; a name only as its length (K125).
    let detail = walk_tcp(&capture, Some(last..=last)).unwrap();
    assert!(
        detail.contains(&format!(
            "  frame {last} s2c 0x15/0x02 name_message_hp_2: scope 1 attached_value {} name <7 chars> event_flag 0 actor_registry 0 actor_id 505 hp 0\n",
            -20
        )),
        "the walker report lacks the expected line (the report is not printed)"
    );
    assert!(
        detail.contains(&format!(
            "  frame {last} s2c 0x06 player_attack_event: PlayerAttackEvent(PlayerAttackEvent {{ attack_kind: 1, attacker_actor_id: 97, "
        )),
        "the walker report lacks the expected line (the report is not printed)"
    );
    // The name of a name message is a count, also when the message is about a monster.
    assert!(
        detail
            .lines()
            .filter(|l| l.starts_with("  frame "))
            .all(|l| !l.contains("Chicken"))
    );
    assert_eq!(
        detail.matches("\n  frame ").count(),
        2,
        "only the range asked for"
    );

    let all = walk_tcp(&capture, Some(0..=u64::MAX)).unwrap();
    // A monster's name is game text; the own record names a player: its fields are withheld.
    assert!(
        all.contains("player_name \"Chicken\" level 4"),
        "a monster's name is not shown as text"
    );
    assert!(
        all.contains("player_name \"Beast\" level 38"),
        "a monster's name is not shown as text"
    );
    assert!(!all.contains(OWN_NAME));
    assert!(
        all.contains(&format!(
            "  frame {own} s2c 0x03/0x01 actor_spawn_self_compact: fields withheld: the catalog marks the record as naming a player"
        )),
        "the walker report lacks the expected line (the report is not printed)"
    );
    // The character id of a party member update is shown as its order of first appearance.
    assert!(
        !all.contains(&OWN_CHARACTER_ID.to_string()),
        "the character id is in the report"
    );
    assert!(
        all.contains(&format!(
            "  frame {mp} s2c 0x08/0x01 party_member_mp_update: PartyMemberMpUpdate(PartyMemberMpUpdate {{ character_id: 1, max_mp: 1914, mp: 1634, "
        )) && all.contains("(enveloped)\n"),
        "the walker report lacks the expected line (the report is not printed)"
    );
    // The basic-attack request: its fields, numbers only (no catalog record of opcode 0x06 names a
    // player).
    assert!(
        all.contains(&format!(
            "  frame {select} c2s 0x06 basic_attack_request: BasicAttackRequest(BasicAttackRequest {{ request_flag: 1, target_registry: AiRep, target_actor_id: {CHICKEN} }})\n"
        )),
        "the walker report lacks the expected line (the report is not printed)"
    );
    // Nonce and key never appear.
    assert!(!all.contains("TESTNONC") && !all.contains(&hex::encode("TESTNONC")));
}

#[test]
fn an_open_record_of_an_opcode_that_names_players_shows_no_bytes() {
    // 0x03 has catalog records that name players, 0xee has no catalog record at all: an open
    // record of either shows its position and length only.
    let mut zone = Zone::new(22_000);
    let mut cut = own_record();
    cut.truncate(12);
    let named = zone.s2c(&cut);
    let unknown = zone.s2c(&[0xee, 0x5a, 0x6f, 0x72]);
    let dir = tempfile::tempdir().unwrap();
    let capture = dir.path().join("zone-open.pcapng");
    std::fs::write(&capture, zone.finish()).unwrap();
    let report = walk_tcp(&capture, Some(0..=u64::MAX)).unwrap();
    for (frame, code, length) in [(named, "0x03/0x01", 12), (unknown, "0xee", 4)] {
        assert!(
            report.contains(&format!(
                "  frame {frame} s2c {code} open: no catalog layout decodes it, bytes 0..{length} ({length} bytes), raw bytes withheld"
            )),
            "the walker report lacks the expected line (the report is not printed)"
        );
    }
    assert!(!report.contains(&hex::encode(&cut)) && !report.contains("ee5a6f72"));
}
