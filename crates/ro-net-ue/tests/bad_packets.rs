//! P9-593: a live link drops a bad packet and goes on, as the engine does (RE
//! `docs/phase-9/re-p9-593-malformed-datagram-handling.md`): a datagram that does not parse, or whose
//! acknowledgement history passes its acknowledgement, is dropped and counted; one that fails the session id,
//! client id or sequence window check is dropped without a count. Only bad packets faster than the quota,
//! period after period, close the link. Before, one forged datagram from the player's address closed it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::Client;
use ro_bitstream::BitWriter;
use ro_net_ue::{
    BAD_PACKET_COOLOFF, BAD_PACKET_PERIOD, BAD_PACKETS_PER_PERIOD, BAD_PERIOD_TOLERANCE, ConnError,
    Incoming, InitialSequences, UeConnection, finish_packet,
};
use ro_protocol::Dir;
use ro_protocol::nmt::{Netspeed, NmtMessage};
use ro_protocol::packet::{MAX_PACKET_BYTES, PacketHeader, StatelessHeader};

const SERVER_FIRST: u16 = 13119;
const CLIENT_FIRST: u16 = 11657;
const CLIENT_ID: u8 = 3;

/// A link whose control channel the client opened.
fn link(t: Instant) -> (UeConnection, Client) {
    let sequences = InitialSequences {
        server: SERVER_FIRST,
        client: CLIENT_FIRST,
    };
    let mut server = UeConnection::new(CLIENT_ID, sequences, t);
    let mut client = Client::new(CLIENT_ID, SERVER_FIRST, CLIENT_FIRST);
    let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })], true);
    let taken = server.on_datagram(&client.packet(&[hello]), t).unwrap();
    assert!(
        taken
            .iter()
            .any(|item| matches!(item, Incoming::Control(_))),
        "vacuum guard: the link is open"
    );
    (server, client)
}

/// A connection packet of `client_id` whose acknowledgement history passes its acknowledgement: no correct
/// sender writes it.
fn history_after_ack(client_id: u8) -> Vec<u8> {
    let mut w = BitWriter::new();
    StatelessHeader {
        session_id: 0,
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
        acked_history_seq: 101,
        has_packet_info: false,
        jitter_clock_ms: None,
        has_server_frame_time: false,
        server_frame_time_ms: None,
    }
    .encode(Dir::C2S, &mut w)
    .unwrap();
    finish_packet(w).unwrap()
}

/// The datagrams that do not parse: empty, without a termination bit, larger than a packet may be.
fn unreadable() -> [Vec<u8>; 3] {
    [
        Vec::new(),
        vec![0, 0],
        vec![0xFF; MAX_PACKET_BYTES as usize + 1],
    ]
}

#[test]
fn a_bad_packet_on_a_live_link_is_dropped_and_counted() {
    let t = Instant::now();
    let (mut server, mut client) = link(t);
    for bad in unreadable() {
        assert_eq!(server.on_datagram(&bad, t), Ok(Vec::new()), "{}", bad.len());
    }
    assert_eq!(
        server.on_datagram(&history_after_ack(CLIENT_ID), t),
        Ok(Vec::new())
    );
    assert_eq!(server.bad_packets(), 4);
    // The link goes on: the client's next packet is taken.
    let next = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 2 })], false);
    let taken = server.on_datagram(&client.packet(&[next]), t).unwrap();
    assert!(
        taken
            .iter()
            .any(|item| matches!(item, Incoming::Control(_)))
    );
    assert!(!server.is_closed());
}

#[test]
fn a_packet_of_another_client_id_is_dropped_without_a_count() {
    let t = Instant::now();
    let (mut server, _client) = link(t);
    let other = (CLIENT_ID + 1) % 8;
    assert_eq!(
        server.on_datagram(&history_after_ack(other), t),
        Ok(Vec::new())
    );
    assert_eq!(server.bad_packets(), 0);
}

#[test]
fn bad_packets_faster_than_the_quota_close_the_link() {
    let start = Instant::now();
    let (mut server, _client) = link(start);
    let over = BAD_PACKETS_PER_PERIOD + 1;
    for period in 0..BAD_PERIOD_TOLERANCE {
        let t = start + BAD_PACKET_PERIOD * period;
        for n in 0..over {
            let result = server.on_datagram(&[], t);
            let is_last = period + 1 == BAD_PERIOD_TOLERANCE && n + 1 == over;
            if is_last {
                assert_eq!(result, Err(ConnError::BadPacketRate));
            } else {
                assert_eq!(result, Ok(Vec::new()), "period {period}, packet {n}");
            }
        }
    }
}

#[test]
fn bad_packets_within_the_quota_or_cooled_off_never_close_the_link() {
    let start = Instant::now();
    let (mut server, _client) = link(start);
    for period in 0..5 * BAD_PERIOD_TOLERANCE {
        let t = start + BAD_PACKET_PERIOD * period;
        for _ in 0..BAD_PACKETS_PER_PERIOD {
            assert_eq!(server.on_datagram(&[], t), Ok(Vec::new()));
        }
    }
    let later = start + Duration::from_secs(3_600);
    for strike in 0..5 * BAD_PERIOD_TOLERANCE {
        let t = later + BAD_PACKET_COOLOFF * strike;
        for _ in 0..=BAD_PACKETS_PER_PERIOD {
            assert_eq!(server.on_datagram(&[], t), Ok(Vec::new()));
        }
    }
}
