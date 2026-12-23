//! The packet layer against the captured zone sessions (`tests/golden/2026-12-04/udp-packets.jsonl`,
//! R-TEST-3, R-TEST-4):
//!
//! - every captured datagram reads with [`read_datagram`], matches the fixture's decoded header,
//!   has the fixture's bunch count, and is rebuilt byte for byte (termination bits included);
//! - our replies to the captured client handshake packets have the captured fields and sizes
//!   (cookie, timestamp, secret id and padding are ours: they depend on the server secret, its
//!   clock and its random numbers);
//! - the initial sequences of each captured cookie are the sequences of the first packets;
//! - `PacketNotify` writes every captured packet header again, field for field, when it is fed the
//!   packets the sender had received (the newest of them is the header's `acked_seq`).
//!
//! No tolerance: a difference is fixed in the code, never in the fixture.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::packet::write_handshake_datagram;
use ro_net_ue::{
    Datagram, HandshakeOutcome, PacketNotify, StatelessHandshake, finish_packet, initial_sequences,
    read_datagram,
};
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::Dir;
use ro_protocol::enums::EHandshakePacketType;
use ro_protocol::packet::{
    BunchHeader, CLIENT_ID_BITS, HANDSHAKE_PACKET_SIZE_BITS, HandshakePacket, PacketHeader,
    SESSION_ID_BITS, StatelessHeader,
};
use ro_util::ManualClock;
use serde_json::Value;

const BUILD: &str = "2026-12-04";
const FIXTURE: &str = "udp-packets";
const SEQ_MASK: u16 = 0x3fff;

#[derive(Debug)]
struct Rec {
    source_ref: String,
    session: u64,
    dir: Dir,
    handshake: bool,
    bits: usize,
    bytes: Vec<u8>,
    header: Value,
}

fn records() -> (Fixture, Vec<Rec>) {
    let fx = load_fixture(BUILD, FIXTURE);
    let recs = fx
        .records
        .iter()
        .map(|v| {
            let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap().to_owned();
            Rec {
                source_ref: text("source_ref"),
                session: v.get("session").and_then(Value::as_u64).unwrap(),
                dir: match text("dir").as_str() {
                    "c2s" => Dir::C2S,
                    "s2c" => Dir::S2C,
                    other => panic!("dir {other}"),
                },
                handshake: text("kind") == "handshake",
                bits: usize::try_from(v.get("bits").and_then(Value::as_u64).unwrap()).unwrap(),
                bytes: hex::decode(text("hex")).unwrap(),
                header: v.get("header").unwrap().clone(),
            }
        })
        .collect();
    (fx, recs)
}

/// The fixture's session count (`sessions` of `fixtures.toml`): the vacuum bound of the
/// per-session tests.
fn session_fixture() -> Fixture {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/2026-12-04/fixtures.toml"
    );
    let table: toml::Table = std::fs::read_to_string(path).unwrap().parse().unwrap();
    let sessions = table[FIXTURE]["sessions"].as_integer().unwrap();
    Fixture {
        records: Vec::new(),
        min_samples: usize::try_from(sessions).unwrap(),
    }
}

fn int(h: &Value, k: &str) -> u64 {
    h.get(k)
        .and_then(Value::as_u64)
        .unwrap_or_else(|| panic!("{k}"))
}

fn flag(h: &Value, k: &str) -> bool {
    h.get(k)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| panic!("{k}"))
}

fn opt_int(h: &Value, k: &str) -> Option<u64> {
    h.get(k).and_then(Value::as_u64)
}

fn bytes_of(h: &Value, k: &str) -> Option<Vec<u8>> {
    h.get(k)
        .and_then(Value::as_str)
        .map(|s| hex::decode(s).unwrap())
}

fn stateless_of(h: &Value, is_handshake: bool) -> StatelessHeader {
    StatelessHeader {
        session_id: u8::try_from(int(h, "session_id")).unwrap(),
        client_id: u8::try_from(int(h, "client_id")).unwrap(),
        is_handshake,
    }
}

/// The fixture's decoded handshake packet.
fn handshake_of(h: &Value) -> HandshakePacket {
    let u8_of = |k: &str| u8::try_from(int(h, k)).unwrap();
    let arr = |k: &str| bytes_of(h, k).map(|b| <[u8; 20]>::try_from(b.as_slice()).unwrap());
    HandshakePacket {
        restart_handshake: flag(h, "restart_handshake"),
        min_version: u8_of("min_version"),
        cur_version: u8_of("cur_version"),
        packet_type: EHandshakePacketType::try_from(u8_of("packet_type")).unwrap(),
        sent_count: u8_of("sent_count"),
        network_version: opt_int(h, "network_version").map(|v| u32::try_from(v).unwrap()),
        network_features: opt_int(h, "network_features").map(|v| u16::try_from(v).unwrap()),
        secret_id: opt_int(h, "secret_id").map(|v| u8::try_from(v).unwrap()),
        timestamp: opt_int(h, "timestamp_bits").map(f64::from_bits),
        cookie: arr("cookie"),
        orig_cookie: arr("orig_cookie"),
        random_padding: bytes_of(h, "random_padding").unwrap(),
    }
}

/// The fixture's decoded packet header.
fn packet_header_of(h: &Value) -> PacketHeader {
    PacketHeader {
        history_word_count_code: u8::try_from(int(h, "history_word_count_code")).unwrap(),
        acked_seq: u16::try_from(int(h, "acked_seq")).unwrap(),
        seq: u16::try_from(int(h, "seq")).unwrap(),
        history: h["history"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| u32::try_from(w.as_u64().unwrap()).unwrap())
            .collect(),
        acked_history_seq: u16::try_from(int(h, "acked_history_seq")).unwrap(),
        has_packet_info: flag(h, "has_packet_info"),
        jitter_clock_ms: opt_int(h, "jitter_clock_ms").map(|v| u32::try_from(v).unwrap()),
        has_server_frame_time: flag(h, "has_server_frame_time"),
        server_frame_time_ms: opt_int(h, "server_frame_time_ms").map(|v| u8::try_from(v).unwrap()),
    }
}

/// Copies the remaining bits of `r` to `w`.
fn copy_rest(r: &mut BitReader<'_>, w: &mut BitWriter) {
    while r.remaining() > 0 {
        let n = u32::try_from(r.remaining().min(64)).unwrap();
        w.write_bits(r.read_bits(n).unwrap(), n);
    }
}

/// Number of bunches in the bunch bits (header, then `bunch_data_bits` payload bits, until the
/// bits run out).
fn count_bunches(mut r: BitReader<'_>) -> Result<u64, String> {
    let mut count = 0;
    while r.remaining() > 0 {
        let header = BunchHeader::decode(&mut r).map_err(|e| format!("bunch {count}: {e}"))?;
        let mut left = usize::try_from(header.bunch_data_bits).unwrap();
        if left > r.remaining() {
            return Err(format!("bunch {count}: {left} data bits overrun"));
        }
        while left > 0 {
            let n = left.min(64);
            r.read_bits(u32::try_from(n).unwrap()).unwrap();
            left -= n;
        }
        count += 1;
    }
    Ok(count)
}

/// Reads, compares and rebuilds one captured datagram.
fn roundtrip(rec: &Rec) -> Result<(), String> {
    let datagram = read_datagram(&rec.bytes, rec.dir).map_err(|e| format!("read: {e}"))?;
    let mut w = BitWriter::new();
    let rebuilt = match datagram {
        Datagram::Handshake { header, packet } => {
            if !rec.handshake {
                return Err("read as handshake".into());
            }
            if header != stateless_of(&rec.header, true) {
                return Err(format!("stateless header {header:?}"));
            }
            let expected = handshake_of(&rec.header);
            // Compare the timestamp by bit pattern (f64 equality would accept -0.0 for 0.0).
            let same_timestamp =
                packet.timestamp.map(f64::to_bits) == expected.timestamp.map(f64::to_bits);
            let rest = HandshakePacket {
                timestamp: None,
                ..packet.clone()
            };
            if !same_timestamp
                || rest
                    != (HandshakePacket {
                        timestamp: None,
                        ..expected
                    })
            {
                return Err(format!("handshake packet {packet:?}"));
            }
            header.encode(&mut w).map_err(|e| e.to_string())?;
            packet.encode(&mut w).map_err(|e| e.to_string())?;
            let bits = w.num_bits();
            if bits != rec.bits {
                return Err(format!("{bits} bits, fixture {}", rec.bits));
            }
            write_handshake_datagram(&header, &packet).map_err(|e| e.to_string())?
        }
        Datagram::Connection {
            header,
            notify,
            mut bunches,
        } => {
            if rec.handshake {
                return Err("read as connection packet".into());
            }
            if header != stateless_of(&rec.header, false) {
                return Err(format!("stateless header {header:?}"));
            }
            if notify != packet_header_of(&rec.header) {
                return Err(format!("packet header {notify:?}"));
            }
            let count = count_bunches(bunches.clone())?;
            if count != int(&rec.header, "bunches") {
                return Err(format!("{count} bunches"));
            }
            header.encode(&mut w).map_err(|e| e.to_string())?;
            notify.encode(rec.dir, &mut w).map_err(|e| e.to_string())?;
            copy_rest(&mut bunches, &mut w);
            if w.num_bits() != rec.bits {
                return Err(format!("{} bits, fixture {}", w.num_bits(), rec.bits));
            }
            finish_packet(w).map_err(|e| e.to_string())?
        }
    };
    if rebuilt != rec.bytes {
        return Err("rebuilt datagram differs".into());
    }
    Ok(())
}

#[test]
fn packet_headers_of_the_capture_roundtrip() {
    let (fx, recs) = records();
    let mut ok = 0;
    let mut fails = Vec::new();
    for rec in &recs {
        match roundtrip(rec) {
            Ok(()) => ok += 1,
            Err(e) => fails.push(format!("{}: {e}", rec.source_ref)),
        }
    }
    eprintln!(
        "udp packets: {ok} of {} rebuilt byte-exact, {} failures",
        recs.len(),
        fails.len()
    );
    assert!(fails.is_empty(), "{fails:#?}");
    assert_non_vacuous(ok, &fx);
}

#[test]
fn truncated_captured_datagrams_are_errors() {
    // Every captured handshake datagram cut to fewer bytes: the cut may still end in a set bit,
    // but then the padding is no longer 8 to 16 whole bytes, or the termination bit is missing.
    // (Connection packets are not cut here: their bunch section may end anywhere, so a cut can
    // be a valid datagram; the bunch layer rejects it.)
    let (fx, recs) = records();
    let mut checked = 0;
    let mut fails = Vec::new();
    for rec in recs.iter().filter(|r| r.handshake) {
        for len in 0..rec.bytes.len() {
            if read_datagram(&rec.bytes[..len], rec.dir).is_ok() {
                fails.push(format!("{} cut to {len} bytes", rec.source_ref));
            }
            checked += 1;
        }
    }
    assert!(fails.is_empty(), "{fails:#?}");
    // 32 handshake packets of 48 to 56 bytes: 1648 cuts.
    assert_non_vacuous(checked, &fx);
}

/// The four handshake packets of each captured session, in order.
fn handshakes(recs: &[Rec]) -> Vec<[&Rec; 4]> {
    let mut sessions: Vec<u64> = recs.iter().map(|r| r.session).collect();
    sessions.dedup();
    sessions
        .iter()
        .map(|s| {
            let hs: Vec<&Rec> = recs
                .iter()
                .filter(|r| r.session == *s && r.handshake)
                .collect();
            <[&Rec; 4]>::try_from(hs).unwrap()
        })
        .collect()
}

fn decode_handshake(bytes: &[u8]) -> (StatelessHeader, HandshakePacket) {
    match read_datagram(bytes, Dir::S2C).unwrap() {
        Datagram::Handshake { header, packet } => (header, packet),
        Datagram::Connection { .. } => panic!("not a handshake packet"),
    }
}

/// A handshake packet without the fields that depend on the server's secret, clock and random
/// numbers.
fn without_secret_parts(p: &HandshakePacket) -> HandshakePacket {
    HandshakePacket {
        secret_id: None,
        timestamp: None,
        cookie: None,
        random_padding: Vec::new(),
        ..p.clone()
    }
}

/// Bits of a handshake packet of the Initial/Challenge/Response/Ack size with `padding` bytes.
fn handshake_bits(padding: usize) -> usize {
    usize::try_from(SESSION_ID_BITS + CLIENT_ID_BITS + HANDSHAKE_PACKET_SIZE_BITS).unwrap()
        + padding * 8
}

#[test]
fn challenge_reply_and_accept_match_the_captured_handshake() {
    let (_, recs) = records();
    let from: SocketAddr = "198.51.100.7:50123".parse().unwrap();
    let mut compared = 0;
    for (i, [initial, challenge, response, ack]) in handshakes(&recs).into_iter().enumerate() {
        let clock = Arc::new(ManualClock::new(0));
        let rng = StdRng::seed_from_u64(u64::try_from(i).unwrap());
        let mut hs = StatelessHandshake::new(Box::new(rng), clock.clone());
        clock.advance(Duration::from_millis(2500));

        // Challenge.
        let HandshakeOutcome::Reply(ours) = hs.on_packet(from, &initial.bytes) else {
            panic!("{}: no challenge", initial.source_ref);
        };
        let (our_header, our_challenge) = decode_handshake(&ours);
        let (captured_header, captured_challenge) = decode_handshake(&challenge.bytes);
        assert_eq!(our_header, captured_header, "{}", challenge.source_ref);
        assert_eq!(
            without_secret_parts(&our_challenge),
            without_secret_parts(&captured_challenge),
            "{}",
            challenge.source_ref
        );
        assert_eq!(our_challenge.secret_id, Some(hs.active_secret()));
        assert_eq!(our_challenge.timestamp, Some(2.5));
        let padding = our_challenge.random_padding.len();
        assert!((8..=16).contains(&padding));
        assert_eq!(ours.len(), (handshake_bits(padding) + 1).div_ceil(8));

        // The client's response, echoing our challenge.
        let response_header = stateless_of(&response.header, true);
        let our_response = HandshakePacket {
            secret_id: our_challenge.secret_id,
            timestamp: our_challenge.timestamp,
            cookie: our_challenge.cookie,
            ..handshake_of(&response.header)
        };
        clock.advance(Duration::from_millis(40));
        let outcome = hs.on_packet(
            from,
            &write_handshake_datagram(&response_header, &our_response).unwrap(),
        );
        let HandshakeOutcome::Accepted {
            client_id,
            sequences,
            cookie,
            restarted,
            ack: our_ack_bytes,
        } = outcome
        else {
            panic!("{}: not accepted: {outcome:?}", response.source_ref);
        };
        let our_cookie = our_challenge.cookie.unwrap();
        assert_eq!(client_id, response_header.client_id);
        assert_eq!(cookie, our_cookie);
        assert!(!restarted);
        assert_eq!(sequences, Some(initial_sequences(&our_cookie)));

        // Ack.
        let (our_header, our_ack) = decode_handshake(&our_ack_bytes);
        let (captured_header, captured_ack) = decode_handshake(&ack.bytes);
        assert_eq!(our_header, captured_header, "{}", ack.source_ref);
        assert_eq!(
            our_ack.secret_id, captured_ack.secret_id,
            "{}",
            ack.source_ref
        );
        assert_eq!(
            our_ack.timestamp.map(f64::to_bits),
            captured_ack.timestamp.map(f64::to_bits)
        );
        assert_eq!(
            without_secret_parts(&our_ack),
            without_secret_parts(&captured_ack),
            "{}",
            ack.source_ref
        );
        assert_eq!(our_ack.cookie, Some(our_cookie));
        let padding = our_ack.random_padding.len();
        assert_eq!(
            our_ack_bytes.len(),
            (handshake_bits(padding) + 1).div_ceil(8)
        );
        compared += 1;
    }
    assert_eq!(compared, session_fixture().min_samples);
    assert_non_vacuous(compared, &session_fixture());
}

#[test]
fn initial_sequences_match_the_first_packets() {
    let (_, recs) = records();
    let mut compared = 0;
    for [_, _, _, ack] in handshakes(&recs) {
        let (_, packet) = decode_handshake(&ack.bytes);
        // The sanitizer keeps the first four cookie bytes (fixtures.toml udp_method).
        let seqs = initial_sequences(&packet.cookie.unwrap());
        let (server, client) = (seqs.server, seqs.client);
        let first = |dir: Dir| {
            recs.iter()
                .find(|r| r.session == ack.session && !r.handshake && r.dir == dir)
                .map(|r| u16::try_from(int(&r.header, "seq")).unwrap())
                .unwrap()
        };
        assert_eq!(server, first(Dir::S2C), "{}", ack.source_ref);
        assert_eq!(client, first(Dir::C2S), "{}", ack.source_ref);
        compared += 1;
    }
    assert_eq!(compared, session_fixture().min_samples);
    assert_non_vacuous(compared, &session_fixture());
}

/// `a >= b` in the 14-bit sequence space.
fn seq_ge(a: u16, b: u16) -> bool {
    (a.wrapping_sub(b) & SEQ_MASK) < 0x2000
}

/// Replays the sender `ours` of every session: before each of its packets, `PacketNotify` takes
/// in the other side's packets up to the header's `acked_seq`, then writes the header. Stops at
/// the first gap in the sender's sequence (the fixture keeps only bunch-carrying packets after
/// the join window). Returns (matched, failures).
fn replay(recs: &[Rec], ours: Dir) -> (usize, Vec<String>) {
    let theirs = if ours == Dir::S2C { Dir::C2S } else { Dir::S2C };
    let mut matched = 0;
    let mut fails = Vec::new();
    for [_, _, _, ack] in handshakes(recs) {
        let (_, packet) = decode_handshake(&ack.bytes);
        let seqs = initial_sequences(&packet.cookie.unwrap());
        let (server, client) = (seqs.server, seqs.client);
        let (first_ours, first_theirs) = if ours == Dir::S2C {
            (server, client)
        } else {
            (client, server)
        };
        let mut notify = PacketNotify::new(first_theirs, first_ours);
        let data: Vec<&Rec> = recs
            .iter()
            .filter(|r| r.session == ack.session && !r.handshake)
            .collect();
        let mut fed = vec![false; data.len()];
        let mut expected_seq = first_ours;
        for rec in data.iter().filter(|r| r.dir == ours) {
            let captured = packet_header_of(&rec.header);
            if captured.seq != expected_seq {
                break;
            }
            expected_seq = (expected_seq + 1) & SEQ_MASK;
            for (j, other) in data.iter().enumerate() {
                if fed[j] || other.dir != theirs {
                    continue;
                }
                let h = packet_header_of(&other.header);
                if seq_ge(captured.acked_seq, h.seq) && seq_ge(h.seq, first_theirs) {
                    fed[j] = true;
                    if notify.accepts(&h) {
                        notify.on_received(&h);
                        notify.ack_received();
                    }
                }
            }
            let mut w = BitWriter::new();
            notify
                .write_header(&mut w, captured.jitter_clock_ms)
                .unwrap();
            let bits = w.num_bits();
            let bytes = w.finish(false);
            let ours_header =
                PacketHeader::decode(rec.dir, &mut BitReader::new(&bytes, bits)).unwrap();
            if ours_header == captured {
                matched += 1;
            } else {
                fails.push(format!(
                    "{}: wrote {ours_header:?}, captured {captured:?}",
                    rec.source_ref
                ));
            }
        }
    }
    (matched, fails)
}

#[test]
fn server_packet_headers_of_the_capture_are_reproduced() {
    let (_, recs) = records();
    let (matched, fails) = replay(&recs, Dir::S2C);
    eprintln!(
        "server headers: {matched} reproduced, {} failures",
        fails.len()
    );
    assert!(fails.is_empty(), "{fails:#?}");
    // Every contiguous s2c header of the 8 sessions (13, 14, 14, 13, 13, 13, 13, 12).
    assert_eq!(matched, 105);
    assert_non_vacuous(matched, &session_fixture());
}

#[test]
fn client_packet_headers_of_the_capture_are_reproduced() {
    // The client runs the same FNetPacketNotify: its headers check the port from the other side.
    let (_, recs) = records();
    let (matched, fails) = replay(&recs, Dir::C2S);
    eprintln!(
        "client headers: {matched} reproduced, {} failures",
        fails.len()
    );
    assert!(fails.is_empty(), "{fails:#?}");
    assert_eq!(matched, 36);
    assert_non_vacuous(matched, &session_fixture());
}
