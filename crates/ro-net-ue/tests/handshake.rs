//! The server side of the stateless connect handshake on synthetic client packets: challenge,
//! response, cookie checks, secret rotation, restart, version checks and malformed input
//! (R-PROTO-7). The captured handshakes are compared in `packet_golden.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_bitstream::BitWriter;
use ro_net_ue::packet::write_handshake_datagram;
use ro_net_ue::{
    Datagram, HandshakeOutcome, InitialSequences, StatelessHandshake, finish_packet,
    initial_sequences, read_datagram,
};
use ro_protocol::Dir;
use ro_protocol::enums::EHandshakePacketType;
use ro_protocol::packet::{
    HANDSHAKE_CURRENT_VERSION, HANDSHAKE_MIN_VERSION, HandshakePacket, NETWORK_FEATURES,
    NETWORK_VERSION, PacketHeader, StatelessHeader,
};
use ro_util::ManualClock;

const CLIENT_ID: u8 = 4;

fn addr(text: &str) -> SocketAddr {
    text.parse().unwrap()
}

/// A handler at 1.5 s of elapsed time (a challenge with timestamp 0 would be ignored by the
/// client, which only accepts positive challenge timestamps).
fn handler(seed: u64) -> (StatelessHandshake, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new(1_000_000));
    let hs = StatelessHandshake::new(Box::new(StdRng::seed_from_u64(seed)), clock.clone());
    clock.advance(Duration::from_millis(1500));
    (hs, clock)
}

fn client_packet(packet_type: EHandshakePacketType, sent_count: u8) -> HandshakePacket {
    HandshakePacket {
        restart_handshake: false,
        min_version: HANDSHAKE_MIN_VERSION,
        cur_version: HANDSHAKE_CURRENT_VERSION,
        packet_type,
        sent_count,
        network_version: Some(NETWORK_VERSION),
        network_features: Some(NETWORK_FEATURES),
        secret_id: Some(0),
        timestamp: Some(0.0),
        cookie: Some([0; 20]),
        orig_cookie: None,
        random_padding: vec![0x5a; 12],
    }
}

fn datagram(session_id: u8, packet: &HandshakePacket) -> Vec<u8> {
    let header = StatelessHeader {
        session_id,
        client_id: CLIENT_ID,
        is_handshake: true,
    };
    write_handshake_datagram(&header, packet).unwrap()
}

fn initial() -> Vec<u8> {
    datagram(0, &client_packet(EHandshakePacketType::InitialPacket, 0))
}

fn decode_reply(outcome: &HandshakeOutcome) -> (StatelessHeader, HandshakePacket) {
    let bytes = match outcome {
        HandshakeOutcome::Reply(bytes) => bytes,
        HandshakeOutcome::Accepted { ack, .. } => ack,
        HandshakeOutcome::Ignore => panic!("expected a reply, got Ignore"),
    };
    match read_datagram(bytes, Dir::S2C).unwrap() {
        Datagram::Handshake { header, packet } => (header, packet),
        Datagram::Connection { .. } => panic!("reply is not a handshake packet"),
    }
}

/// The Response a client writes for `challenge`.
fn response_to(challenge: &HandshakePacket) -> HandshakePacket {
    HandshakePacket {
        secret_id: challenge.secret_id,
        timestamp: challenge.timestamp,
        cookie: challenge.cookie,
        ..client_packet(EHandshakePacketType::Response, 1)
    }
}

/// Initial packet from `from`, then the challenge it gets.
fn challenged(hs: &mut StatelessHandshake, from: SocketAddr) -> HandshakePacket {
    let (_, challenge) = decode_reply(&hs.on_packet(from, &initial()));
    challenge
}

#[test]
fn initial_packet_gets_a_challenge() {
    let (mut hs, _clock) = handler(1);
    let from = addr("10.0.0.1:50000");
    let (header, challenge) = decode_reply(&hs.on_packet(from, &initial()));
    assert_eq!(
        header,
        StatelessHeader {
            session_id: 0,
            client_id: CLIENT_ID,
            is_handshake: true
        }
    );
    assert_eq!(challenge.packet_type, EHandshakePacketType::Challenge);
    assert!(!challenge.restart_handshake);
    assert_eq!(challenge.min_version, HANDSHAKE_MIN_VERSION);
    assert_eq!(challenge.cur_version, HANDSHAKE_CURRENT_VERSION);
    assert_eq!(challenge.sent_count, 0, "echoes the client's count");
    assert_eq!(challenge.network_version, Some(NETWORK_VERSION));
    assert_eq!(challenge.network_features, Some(NETWORK_FEATURES));
    assert_eq!(challenge.secret_id, Some(hs.active_secret()));
    assert_eq!(challenge.timestamp, Some(1.5));
    assert!((8..=16).contains(&challenge.random_padding.len()));
    assert!(challenge.random_padding.iter().all(|b| *b < u8::MAX));
}

#[test]
fn response_with_the_challenge_cookie_is_accepted() {
    let (mut hs, clock) = handler(2);
    let from = addr("10.0.0.1:50000");
    let challenge = challenged(&mut hs, from);
    clock.advance(Duration::from_millis(30));
    let outcome = hs.on_packet(from, &datagram(0, &response_to(&challenge)));
    let HandshakeOutcome::Accepted {
        client_id,
        sequences,
        cookie,
        restarted,
        ..
    } = outcome.clone()
    else {
        panic!("not accepted: {outcome:?}");
    };
    let challenge_cookie = challenge.cookie.unwrap();
    assert_eq!(client_id, CLIENT_ID);
    assert_eq!(cookie, challenge_cookie);
    assert!(!restarted);
    assert_eq!(sequences, Some(initial_sequences(&challenge_cookie)));

    let (header, ack) = decode_reply(&outcome);
    assert_eq!(header.client_id, CLIENT_ID);
    assert_eq!(ack.packet_type, EHandshakePacketType::Ack);
    assert_eq!(ack.sent_count, 1, "echoes the response's count");
    assert_eq!(ack.secret_id, Some(1));
    assert_eq!(ack.timestamp, Some(-1.0));
    assert_eq!(ack.cookie, Some(challenge_cookie));
}

#[test]
fn initial_sequences_are_the_masked_first_cookie_words() {
    let mut cookie = [0u8; 20];
    cookie[..4].copy_from_slice(&[0x3f, 0xb3, 0x89, 0xad]);
    // 0xb33f & 0x3fff, 0xad89 & 0x3fff (captured session 0: first s2c seq 13119, c2s 11657).
    assert_eq!(
        initial_sequences(&cookie),
        InitialSequences {
            server: 13119,
            client: 11657
        }
    );
}

#[test]
fn cookie_from_another_address_is_ignored() {
    let (mut hs, clock) = handler(3);
    let from = addr("10.0.0.1:50000");
    let challenge = challenged(&mut hs, from);
    clock.advance(Duration::from_millis(30));
    let response = datagram(0, &response_to(&challenge));
    for other in ["10.0.0.2:50000", "10.0.0.1:50001", "[::1]:50000"] {
        assert_eq!(
            hs.on_packet(addr(other), &response),
            HandshakeOutcome::Ignore,
            "{other}"
        );
    }
    assert!(matches!(
        hs.on_packet(from, &response),
        HandshakeOutcome::Accepted { .. }
    ));
}

#[test]
fn forged_or_altered_responses_are_ignored() {
    let (mut hs, clock) = handler(4);
    let from = addr("10.0.0.1:50000");
    let challenge = challenged(&mut hs, from);
    clock.advance(Duration::from_millis(30));

    let mut cookie = response_to(&challenge);
    cookie.cookie.as_mut().unwrap()[19] ^= 1;
    let mut timestamp = response_to(&challenge);
    timestamp.timestamp = Some(challenge.timestamp.unwrap() + 0.001);
    let mut secret = response_to(&challenge);
    secret.secret_id = Some(1 - challenge.secret_id.unwrap());
    let mut future = response_to(&challenge);
    future.timestamp = Some(1.0e9);
    let mut nan = response_to(&challenge);
    nan.timestamp = Some(f64::NAN);
    let session = response_to(&challenge);
    for (name, packet, session_id) in [
        ("cookie", cookie, 0),
        ("timestamp", timestamp, 0),
        ("secret id", secret, 0),
        ("future timestamp", future, 0),
        ("NaN timestamp", nan, 0),
        ("session id", session, 1),
    ] {
        assert_eq!(
            hs.on_packet(from, &datagram(session_id, &packet)),
            HandshakeOutcome::Ignore,
            "{name}"
        );
    }
}

#[test]
fn expired_cookie_is_ignored() {
    let (mut hs, clock) = handler(5);
    let from = addr("10.0.0.1:50000");
    let challenge = challenged(&mut hs, from);
    // MAX_COOKIE_LIFETIME_S = 40: a cookie exactly 40 s old is no longer valid.
    clock.advance(Duration::from_secs(40));
    assert_eq!(
        hs.on_packet(from, &datagram(0, &response_to(&challenge))),
        HandshakeOutcome::Ignore
    );
}

#[test]
fn secrets_rotate_after_15_to_20_seconds_and_cookies_survive_one_rotation() {
    let (mut hs, clock) = handler(6);
    let from = addr("10.0.0.1:50000");
    assert_eq!(hs.active_secret(), 0);
    // The first rotation is due 15 to 20 s after creation (elapsed is 1.5 s now).
    clock.advance(Duration::from_millis(13_400));
    hs.tick();
    assert_eq!(hs.active_secret(), 0, "rotated before 15 s");
    let challenge = challenged(&mut hs, from);
    assert_eq!(challenge.secret_id, Some(0));
    clock.advance(Duration::from_millis(5_200));
    hs.tick();
    assert_eq!(hs.active_secret(), 1, "not rotated after 20 s");

    // The cookie of secret 0 is still valid after one rotation.
    let challenge_2 = challenged(&mut hs, from);
    assert_eq!(challenge_2.secret_id, Some(1));
    assert!(matches!(
        hs.on_packet(from, &datagram(0, &response_to(&challenge))),
        HandshakeOutcome::Accepted { .. }
    ));
    // A second rotation replaces secret 0: its old cookies are gone.
    hs.rotate();
    assert_eq!(hs.active_secret(), 0);
    clock.advance(Duration::from_millis(10));
    assert_eq!(
        hs.on_packet(from, &datagram(0, &response_to(&challenge))),
        HandshakeOutcome::Ignore
    );
    // The cookie of secret 1, made before this rotation, is still valid.
    assert!(matches!(
        hs.on_packet(from, &datagram(0, &response_to(&challenge_2))),
        HandshakeOutcome::Accepted { .. }
    ));
}

/// A connection packet (two termination bits) as a client writes it.
fn connection_packet(session_id: u8) -> Vec<u8> {
    connection_packet_of(session_id, CLIENT_ID)
}

/// [`connection_packet`] of the client id `client_id`.
fn connection_packet_of(session_id: u8, client_id: u8) -> Vec<u8> {
    let mut w = BitWriter::new();
    StatelessHeader {
        session_id,
        client_id,
        is_handshake: false,
    }
    .encode(&mut w)
    .unwrap();
    PacketHeader {
        history_word_count_code: 0,
        acked_seq: 100,
        seq: 200,
        history: vec![1],
        acked_history_seq: 100,
        has_packet_info: false,
        jitter_clock_ms: None,
        has_server_frame_time: false,
        server_frame_time_ms: None,
    }
    .encode(Dir::C2S, &mut w)
    .unwrap();
    finish_packet(w).unwrap()
}

#[test]
fn restart_handshake_is_answered() {
    let (mut hs, clock) = handler(7);
    let old = addr("10.0.0.1:50000");
    let new = addr("10.0.0.9:61000");

    // The original handshake.
    let challenge = challenged(&mut hs, old);
    let HandshakeOutcome::Accepted {
        cookie: orig_cookie,
        ..
    } = hs.on_packet(old, &datagram(0, &response_to(&challenge)))
    else {
        panic!("original handshake not accepted");
    };

    // A connection packet from an address without connection is answered with RestartHandshake.
    let reply = hs.on_packet(new, &connection_packet(0));
    let (header, restart) = decode_reply(&reply);
    assert_eq!(header.client_id, CLIENT_ID);
    assert_eq!(restart.packet_type, EHandshakePacketType::RestartHandshake);
    assert!(restart.restart_handshake);
    assert_eq!(restart.cur_version, HANDSHAKE_MIN_VERSION);
    assert_eq!(restart.secret_id, None);
    assert_eq!(restart.cookie, None);
    // The server's own packet count: Challenge and Ack went out before.
    assert_eq!(restart.sent_count, 2);
    // ... unless its session id is not ours.
    assert_eq!(
        hs.on_packet(new, &connection_packet(2)),
        HandshakeOutcome::Ignore
    );

    // The client redoes the handshake with the restart flag and its original cookie.
    let restarted_initial = HandshakePacket {
        restart_handshake: true,
        ..client_packet(EHandshakePacketType::InitialPacket, 0)
    };
    let (_, challenge) = decode_reply(&hs.on_packet(new, &datagram(0, &restarted_initial)));
    assert_eq!(challenge.packet_type, EHandshakePacketType::Challenge);
    clock.advance(Duration::from_millis(30));
    let restart_response = HandshakePacket {
        restart_handshake: true,
        packet_type: EHandshakePacketType::RestartResponse,
        orig_cookie: Some(orig_cookie),
        ..response_to(&challenge)
    };
    let outcome = hs.on_packet(new, &datagram(0, &restart_response));
    let HandshakeOutcome::Accepted {
        cookie,
        restarted,
        sequences,
        ..
    } = outcome.clone()
    else {
        panic!("restart response not accepted: {outcome:?}");
    };
    assert!(restarted);
    assert_eq!(cookie, orig_cookie, "the original connection's cookie");
    // The moved connection keeps its own sequences: none are handed out.
    assert_eq!(sequences, None);
    let (_, ack) = decode_reply(&outcome);
    assert_eq!(ack.packet_type, EHandshakePacketType::Ack);
    assert_eq!(ack.cookie, Some(orig_cookie));
}

#[test]
fn incompatible_versions_are_refused() {
    let (mut hs, _clock) = handler(8);
    let from = addr("10.0.0.1:50000");
    // Minimum below ours; minimum above the sender's own current version.
    let below = HandshakePacket {
        min_version: HANDSHAKE_MIN_VERSION - 1,
        cur_version: HANDSHAKE_MIN_VERSION,
        ..client_packet(EHandshakePacketType::InitialPacket, 0)
    };
    let inverted = HandshakePacket {
        min_version: HANDSHAKE_CURRENT_VERSION,
        cur_version: HANDSHAKE_MIN_VERSION,
        ..client_packet(EHandshakePacketType::InitialPacket, 0)
    };
    for (name, packet) in [("below", below), ("inverted", inverted)] {
        assert_eq!(
            hs.on_packet(from, &datagram(0, &packet)),
            HandshakeOutcome::Ignore,
            "{name}"
        );
    }
    // A newer client, or one with other runtime features, is told to upgrade.
    let newer = HandshakePacket {
        min_version: HANDSHAKE_CURRENT_VERSION + 1,
        cur_version: HANDSHAKE_CURRENT_VERSION + 1,
        ..client_packet(EHandshakePacketType::InitialPacket, 0)
    };
    let features = HandshakePacket {
        network_features: Some(NETWORK_FEATURES ^ 1),
        ..client_packet(EHandshakePacketType::InitialPacket, 0)
    };
    for (name, packet) in [("newer", newer), ("features", features)] {
        let (_, upgrade) = decode_reply(&hs.on_packet(from, &datagram(0, &packet)));
        assert_eq!(
            upgrade.packet_type,
            EHandshakePacketType::VersionUpgrade,
            "{name}"
        );
        assert_eq!(upgrade.cur_version, HANDSHAKE_CURRENT_VERSION, "{name}");
        assert_eq!(upgrade.secret_id, None, "{name}");
    }
    // An older client in range is answered in its own version.
    let older = HandshakePacket {
        cur_version: HANDSHAKE_MIN_VERSION,
        ..client_packet(EHandshakePacketType::InitialPacket, 0)
    };
    let (_, challenge) = decode_reply(&hs.on_packet(from, &datagram(0, &older)));
    assert_eq!(challenge.cur_version, HANDSHAKE_MIN_VERSION);
}

#[test]
fn initial_packet_with_another_session_id_is_answered() {
    let (mut hs, _clock) = handler(9);
    let reply = hs.on_packet(
        addr("10.0.0.1:50000"),
        &datagram(3, &client_packet(EHandshakePacketType::InitialPacket, 0)),
    );
    let (header, challenge) = decode_reply(&reply);
    assert_eq!(header.session_id, 0, "the server's own session id");
    assert_eq!(challenge.packet_type, EHandshakePacketType::Challenge);
}

#[test]
fn server_only_packet_types_are_ignored() {
    let (mut hs, _clock) = handler(10);
    for packet_type in [
        EHandshakePacketType::RestartHandshake,
        EHandshakePacketType::VersionUpgrade,
    ] {
        let packet = HandshakePacket {
            secret_id: None,
            timestamp: None,
            cookie: None,
            ..client_packet(packet_type, 0)
        };
        assert_eq!(
            hs.on_packet(addr("10.0.0.1:50000"), &datagram(0, &packet)),
            HandshakeOutcome::Ignore,
            "{packet_type:?}"
        );
    }
}

#[test]
fn every_truncation_of_a_client_packet_is_ignored() {
    let (mut hs, _clock) = handler(11);
    let from = addr("10.0.0.1:50000");
    let whole = initial();
    let mut checked = 0;
    for len in 0..whole.len() {
        assert_eq!(
            hs.on_packet(from, &whole[..len]),
            HandshakeOutcome::Ignore,
            "{len} bytes"
        );
        checked += 1;
    }
    assert_eq!(checked, whole.len());
}

proptest! {
    #[test]
    fn random_datagrams_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..1100)) {
        let (mut hs, _clock) = handler(12);
        let _ = hs.on_packet(addr("10.0.0.1:50000"), &bytes);
    }
}

/// The bytes of the answer, 0 without one.
fn answer_len(outcome: &HandshakeOutcome) -> usize {
    match outcome {
        HandshakeOutcome::Reply(bytes) => bytes.len(),
        HandshakeOutcome::Ignore => 0,
        HandshakeOutcome::Accepted { .. } => panic!("nothing was verified yet"),
    }
}

/// Phase 8 Task 4: an address that has echoed no cookie may be forged, so the server never sends it
/// more than it got. A RestartHandshake has one fixed, shortest length.
#[test]
fn no_unverified_answer_is_larger_than_its_request() {
    let (mut hs, clock) = handler(14);
    let from = addr("10.0.0.9:61000");
    let (mut challenges, mut upgrades, mut restarts) = (0, 0, 0);
    for round in 0..400 {
        // Past the version-upgrade budget of a period now and then.
        clock.advance(Duration::from_secs(1));
        for padding in 8..=16 {
            let request = |min_version: u8| {
                datagram(
                    0,
                    &HandshakePacket {
                        min_version,
                        cur_version: HANDSHAKE_CURRENT_VERSION.max(min_version),
                        random_padding: vec![0x5a; padding],
                        ..client_packet(EHandshakePacketType::InitialPacket, 0)
                    },
                )
            };
            let initial = request(HANDSHAKE_MIN_VERSION);
            let len = answer_len(&hs.on_packet(from, &initial));
            assert!(len > 0 && len <= initial.len(), "round {round}: {len}");
            challenges += 1;
            // A client no version of which we speak.
            let foreign = request(HANDSHAKE_CURRENT_VERSION + 1);
            let len = answer_len(&hs.on_packet(from, &foreign));
            assert!(len <= foreign.len(), "round {round}: {len}");
            upgrades += usize::from(len > 0);
        }
        let len = answer_len(&hs.on_packet(from, &connection_packet(0)));
        assert_eq!(len, ro_net_ue::handshake::RESTART_REPLY_BYTES);
        restarts += 1;
    }
    assert_eq!((challenges, restarts), (3_600, 400));
    assert!(upgrades > 0, "vacuum guard: no version upgrade was sent");
}

#[test]
fn restart_replies_are_rate_limited() {
    // K107: RestartHandshake answers are counted like the engine's VersionUpgrade answers
    // (HANDSHAKE_RESTART_MESSAGES_PER_PERIOD per HANDSHAKE_RESTART_MESSAGE_PERIOD_S).
    use ro_protocol::packet::{
        HANDSHAKE_RESTART_MESSAGE_PERIOD_S, HANDSHAKE_RESTART_MESSAGES_PER_PERIOD,
    };
    let (mut hs, clock) = handler(13);
    let from = addr("10.0.0.9:61000");
    let limit = usize::try_from(HANDSHAKE_RESTART_MESSAGES_PER_PERIOD).unwrap();
    let replies = (0..limit + 10)
        .filter(|_| {
            matches!(
                hs.on_packet(from, &connection_packet(0)),
                HandshakeOutcome::Reply(_)
            )
        })
        .count();
    // As the engine's counter: the first period starts at time 0 and counts every reply before
    // its check, so it allows one reply less; a period started by a reply allows `limit`.
    assert_eq!(replies, limit - 1);
    // A new period allows replies again.
    clock.advance(Duration::from_secs(u64::from(
        HANDSHAKE_RESTART_MESSAGE_PERIOD_S,
    )));
    assert!(matches!(
        hs.on_packet(from, &connection_packet(0)),
        HandshakeOutcome::Reply(_)
    ));
}

/// P9-597: spoofed connection packets of many addresses use up the common RestartHandshake budget; a packet with
/// a client id the caller awaits (a connection whose address went quiet) is still answered from a budget of its
/// own, and one with any other id is not.
#[test]
fn an_awaited_client_is_answered_when_spoofed_restarts_used_up_the_budget() {
    use ro_protocol::packet::HANDSHAKE_RESTART_MESSAGES_PER_PERIOD;
    let (mut hs, _clock) = handler(17);
    let awaited_id = CLIENT_ID.wrapping_add(1);
    let awaits = move |id: u8| id == awaited_id;
    let limit = usize::try_from(HANDSHAKE_RESTART_MESSAGES_PER_PERIOD).unwrap();
    let spoofed = (0..limit + 10)
        .filter(|n| {
            let from = addr(&format!("203.0.113.{}:{}", n % 250 + 1, 40_000 + n / 250));
            matches!(
                hs.on_packet_awaiting(from, &connection_packet(0), awaits),
                HandshakeOutcome::Reply(_)
            )
        })
        .count();
    // Vacuum guard: the common budget is used up.
    assert_eq!(spoofed, limit - 1);
    let other = addr("203.0.113.251:61000");
    assert!(matches!(
        hs.on_packet_awaiting(other, &connection_packet(0), awaits),
        HandshakeOutcome::Ignore
    ));
    let moved = addr("203.0.113.252:61000");
    let outcome = hs.on_packet_awaiting(moved, &connection_packet_of(0, awaited_id), awaits);
    let (header, packet) = decode_reply(&outcome);
    assert_eq!(packet.packet_type, EHandshakePacketType::RestartHandshake);
    assert_eq!(header.client_id, awaited_id);
}
