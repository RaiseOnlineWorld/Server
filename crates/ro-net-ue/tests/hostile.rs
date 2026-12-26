//! Everything a stranger can send to a zone's UDP port before the join (Phase 8 Task 34, R-PROTO-7):
//! datagrams of an address without a connection, and the bunches of a link that is still in its login.
//! Nothing panics, no forged packet opens a connection, no bunch opens an actor channel, and what the
//! server sends stays within its window.
//!
//! The control messages alone are in `nmt_fuzz.rs`. The generated cases have a fixed seed.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Client, actor_name, control_name, header, nmt_bits};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_bitstream::BitWriter;
use ro_net_ue::packet::write_handshake_datagram;
use ro_net_ue::{
    Bits, ChannelIndex, ConnError, Datagram, HandshakeOutcome, Incoming, InitialSequences,
    StatelessHandshake, UeConnection, WireBunch, finish_packet, read_datagram,
};
use ro_protocol::Dir;
use ro_protocol::enums::{EChannelCloseReason, EHandshakePacketType};
use ro_protocol::nmt::{Netspeed, NmtMessage};
use ro_protocol::packet::{
    HANDSHAKE_CURRENT_VERSION, HANDSHAKE_MIN_VERSION, HISTORY_WINDOW, HandshakePacket,
    MAX_CHANNELS, MAX_PACKET_BYTES, NETWORK_FEATURES, NETWORK_VERSION, StatelessHeader,
};
use ro_protocol::ue::Name;
use ro_util::ManualClock;

/// Generated cases per test.
const CASES: usize = 4096;
const SERVER_FIRST: u16 = 13119;
const CLIENT_FIRST: u16 = 11657;
const CLIENT_ID: u8 = 3;
const TICK: Duration = Duration::from_millis(10);
/// The first channel an actor may have (`FIRST_ACTOR_CHANNEL_INDEX`).
const ACTOR_CHANNEL: u32 = 3;

fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    )
}

// --- Without a connection --------------------------------------------------------------------------

fn peer() -> SocketAddr {
    "203.0.113.7:50000".parse().unwrap()
}

fn client_packet(packet_type: EHandshakePacketType) -> HandshakePacket {
    HandshakePacket {
        restart_handshake: false,
        min_version: HANDSHAKE_MIN_VERSION,
        cur_version: HANDSHAKE_CURRENT_VERSION,
        packet_type,
        sent_count: 0,
        network_version: Some(NETWORK_VERSION),
        network_features: Some(NETWORK_FEATURES),
        secret_id: Some(0),
        timestamp: Some(0.0),
        cookie: Some([0; 20]),
        orig_cookie: None,
        random_padding: vec![0x5a; 12],
    }
}

fn handshake_datagram(packet: &HandshakePacket) -> Vec<u8> {
    let header = StatelessHeader {
        session_id: 0,
        client_id: CLIENT_ID,
        is_handshake: true,
    };
    write_handshake_datagram(&header, packet).unwrap()
}

/// The client packets a stranger can write without having seen a cookie.
fn forgeries() -> Vec<Vec<u8>> {
    let response = |timestamp: f64, secret_id: u8| HandshakePacket {
        timestamp: Some(timestamp),
        secret_id: Some(secret_id),
        cookie: Some([0xa5; 20]),
        ..client_packet(EHandshakePacketType::Response)
    };
    let mut packets = vec![client_packet(EHandshakePacketType::InitialPacket)];
    for timestamp in [
        0.0,
        1.5,
        -1.0,
        1e300,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        packets.push(response(timestamp, 0));
        packets.push(response(timestamp, 1));
    }
    // The answer to a restart carries the cookie of before (only a `RestartResponse` has one).
    packets.push(HandshakePacket {
        restart_handshake: true,
        packet_type: EHandshakePacketType::RestartResponse,
        orig_cookie: Some([0x5a; 20]),
        ..response(1.5, 0)
    });
    packets.iter().map(handshake_datagram).collect()
}

#[test]
fn zone_udp_handshake_survives_hostile_input() {
    let clock = Arc::new(ManualClock::new(1_000_000));
    let mut server = StatelessHandshake::new(Box::new(StdRng::seed_from_u64(34)), clock.clone());
    clock.advance(Duration::from_millis(1500));
    let forgeries = forgeries();
    let strategy = prop_oneof![
        1 => prop::collection::vec(any::<u8>(), 0..1100),
        3 => (
            prop::sample::select(forgeries.clone()),
            prop::collection::vec(any::<usize>(), 0..8),
            prop::option::weighted(0.2, any::<usize>()),
        )
            .prop_map(|(mut bytes, flips, cut)| {
                for flip in flips {
                    let bit = flip % (bytes.len() * 8);
                    bytes[bit / 8] ^= 1 << (bit % 8);
                }
                if let Some(cut) = cut {
                    bytes.truncate(cut % (bytes.len() + 1));
                }
                bytes
            }),
    ];
    let mut runner = runner();
    let (mut replies, mut ignored) = (0, 0);
    let generated = (0..CASES).map(|_| strategy.new_tree(&mut runner).unwrap().current());
    for bytes in forgeries.into_iter().chain(generated) {
        match server.on_packet(peer(), &bytes) {
            HandshakeOutcome::Reply(reply) => {
                replies += 1;
                assert!(reply.len() <= 64, "{} bytes", reply.len());
                assert!(matches!(
                    read_datagram(&reply, Dir::S2C),
                    Ok(Datagram::Handshake { .. })
                ));
            }
            HandshakeOutcome::Ignore => ignored += 1,
            HandshakeOutcome::Accepted { .. } => {
                panic!("a forged cookie opened a connection: {bytes:02x?}")
            }
        }
        clock.advance(Duration::from_millis(20));
    }
    eprintln!("handshake: {replies} answered, {ignored} ignored");
    assert!(replies >= 30, "vacuum: {replies} answered");
    assert!(ignored >= 1000, "vacuum: {ignored} ignored");
    // It still serves an honest client.
    let initial = handshake_datagram(&client_packet(EHandshakePacketType::InitialPacket));
    assert!(matches!(
        server.on_packet(peer(), &initial),
        HandshakeOutcome::Reply(_)
    ));
}

// --- A link in its login ---------------------------------------------------------------------------

/// One bunch a hostile client writes. Every combination of flags the header can say.
#[derive(Debug, Clone)]
struct Forged {
    channel: u32,
    open: bool,
    close: bool,
    /// `Some`: reliable, this far from the next sequence of the channel.
    sequence: Option<i64>,
    exports: bool,
    must_be_mapped: bool,
    /// Initial, custom exports, final.
    partial: Option<(bool, bool, bool)>,
    name: Name,
    data: Vec<u8>,
    data_bits: usize,
}

fn forged() -> impl Strategy<Value = Forged> {
    let channel = prop_oneof![
        8 => Just(0u32),
        1 => 1u32..6,
        1 => Just(MAX_CHANNELS - 1),
        1 => MAX_CHANNELS..u32::MAX,
    ];
    let name = prop_oneof![
        8 => Just(control_name()),
        2 => Just(actor_name()),
        1 => any::<u32>().prop_map(Name::Hardcoded),
    ];
    let sequence = prop::option::weighted(0.8, prop_oneof![4 => Just(0i64), 1 => -3i64..600]);
    let partial = prop::option::weighted(0.4, any::<(bool, bool, bool)>());
    // A whole control message, or random bytes less up to seven bits.
    let message = nmt_bits(&[NmtMessage::Netspeed(Netspeed { rate: 1 })]);
    let random = prop_oneof![
        prop::collection::vec(any::<u8>(), 0..64),
        prop::collection::vec(any::<u8>(), 300..301),
    ];
    let data = prop_oneof![
        1 => Just((message.as_bytes().to_vec(), message.len())),
        2 => (random, 0usize..8).prop_map(|(bytes, short)| {
            let bits = (bytes.len() * 8).saturating_sub(short);
            (bytes, bits)
        }),
    ];
    (
        channel,
        (prop::bool::weighted(0.3), prop::bool::weighted(0.1)),
        sequence,
        (prop::bool::weighted(0.05), prop::bool::weighted(0.1)),
        partial,
        name,
        data,
    )
        .prop_map(
            |(
                channel,
                (open, close),
                sequence,
                (exports, must_be_mapped),
                partial,
                name,
                (data, data_bits),
            )| {
                Forged {
                    channel,
                    open,
                    close,
                    sequence,
                    exports,
                    must_be_mapped,
                    partial,
                    name,
                    data,
                    data_bits,
                }
            },
        )
}

impl Forged {
    /// The bunch, its reliable sequence counted from `next`.
    fn write(&self, next: i64) -> WireBunch {
        let mut h = header(self.channel);
        h.open_or_close = self.open || self.close;
        h.open = self.open;
        h.close = self.close;
        h.close_reason = self.close.then_some(EChannelCloseReason::Destroyed);
        h.reliable = self.sequence.is_some();
        h.ch_sequence = self
            .sequence
            .map(|ahead| u32::try_from((next + ahead).rem_euclid(common::MAX_CHSEQUENCE)).unwrap());
        h.has_package_map_exports = self.exports;
        h.has_must_be_mapped_guids = self.must_be_mapped;
        if let Some((initial, custom_exports, last)) = self.partial {
            h.partial = true;
            h.partial_initial = initial;
            h.partial_custom_exports_final = custom_exports;
            h.partial_final = last;
        }
        h.ch_name = (self.open || h.reliable).then(|| self.name.clone());
        WireBunch::new(h, Bits::from_bytes(&self.data, self.data_bits)).unwrap()
    }
}

fn link(t: Instant) -> (UeConnection, Client) {
    let sequences = InitialSequences {
        server: SERVER_FIRST,
        client: CLIENT_FIRST,
    };
    (
        UeConnection::new(CLIENT_ID, sequences, t),
        Client::new(CLIENT_ID, SERVER_FIRST, CLIENT_FIRST),
    )
}

/// The name of an error: its variant, and that of the channel's refusal inside.
fn name_of(error: &ConnError) -> String {
    let text = format!("{error:?}");
    let parts: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
    match parts.as_slice() {
        ["Channel", inner, ..] => format!("Channel::{inner}"),
        [name, ..] => (*name).to_owned(),
        [] => text,
    }
}

/// What the server sends in one tick: whole datagrams, never more than the window.
fn check_transmit(server: &mut UeConnection, t: Instant) {
    let sent = server.poll_transmit(t);
    assert!(sent.len() <= HISTORY_WINDOW as usize, "{}", sent.len());
    for datagram in sent {
        assert!(datagram.len() <= MAX_PACKET_BYTES as usize);
    }
}

#[test]
fn zone_udp_link_before_the_join_survives_hostile_input() {
    let strategy = (
        // Whether the link opens its control channel as the client does.
        prop::bool::weighted(0.7),
        prop::collection::vec(prop::collection::vec(forged(), 1..4), 1..12),
    );
    let mut runner = runner();
    let mut ends: BTreeMap<String, usize> = BTreeMap::new();
    let (mut controls, mut survived) = (0, 0);
    for _ in 0..CASES {
        let (opens, packets) = strategy.new_tree(&mut runner).unwrap().current();
        let mut t = Instant::now();
        let (mut server, mut client) = link(t);
        let mut next = i64::from(CLIENT_FIRST) + 1;
        if opens {
            let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })], true);
            next += 1;
            server.on_datagram(&client.packet(&[hello]), t).unwrap();
        }
        let mut end = None;
        for packet in packets {
            t += TICK;
            let bunches: Vec<WireBunch> = packet
                .iter()
                .map(|forged| {
                    let bunch = forged.write(next);
                    if forged.sequence == Some(0) && forged.channel == 0 {
                        next += 1;
                    }
                    bunch
                })
                .collect();
            match server.on_datagram(&client.packet(&bunches), t) {
                Ok(incoming) => {
                    for item in incoming {
                        match item {
                            Incoming::Control(_) => controls += 1,
                            Incoming::ActorBunch { .. } => {
                                panic!("an actor bunch without an actor channel")
                            }
                            _ => {}
                        }
                    }
                }
                Err(error) => {
                    end = Some(name_of(&error));
                    break;
                }
            }
            let actors = ACTOR_CHANNEL..ACTOR_CHANNEL + 4;
            assert!(
                actors
                    .clone()
                    .all(|index| { !server.has_channel(ChannelIndex::new(index).unwrap()) }),
                "the client opened an actor channel"
            );
            check_transmit(&mut server, t);
        }
        match end {
            Some(end) => *ends.entry(end).or_default() += 1,
            None => survived += 1,
        }
    }
    eprintln!("links: {survived} survived, {controls} control messages, ended by {ends:?}");
    // Vacuum guard: the packets reach the channel layer and its many refusals.
    assert!(controls >= 100, "vacuum: {controls} control messages");
    assert!(survived >= 20, "vacuum: {survived} survived");
    assert!(ends.len() >= 6, "vacuum: only {ends:?}");
    assert!(
        ends.keys().any(|end| end.starts_with("Channel::")),
        "vacuum: no channel refused anything: {ends:?}"
    );
}

/// Random bits behind a valid packet header, many packets on one link: the state one packet leaves is
/// what the next one meets.
#[test]
fn random_bunch_bits_on_a_living_link_never_panic() {
    let strategy = prop::collection::vec(prop::collection::vec(any::<u8>(), 0..120), 1..20);
    let mut runner = runner();
    let (mut refused, mut taken) = (0, 0);
    for _ in 0..CASES {
        let mut t = Instant::now();
        let (mut server, mut client) = link(t);
        let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })], true);
        server.on_datagram(&client.packet(&[hello]), t).unwrap();
        for tail in strategy.new_tree(&mut runner).unwrap().current() {
            t += TICK;
            let mut w = BitWriter::new();
            StatelessHeader {
                session_id: 0,
                client_id: CLIENT_ID,
                is_handshake: false,
            }
            .encode(&mut w)
            .unwrap();
            client.notify.write_header(&mut w, None).unwrap();
            w.write_raw_bits(&tail, tail.len() * 8).unwrap();
            if server.on_datagram(&finish_packet(w).unwrap(), t).is_err() {
                refused += 1;
                break;
            }
            taken += 1;
            check_transmit(&mut server, t);
        }
    }
    assert!(refused >= 1000, "vacuum: {refused} refused");
    assert!(taken >= 10, "vacuum: {taken} taken");
}

/// One packet full of the smallest bunches that try to open actor channels: each is dropped, none
/// leaves anything behind.
#[test]
fn a_packet_full_of_actor_opens_opens_nothing() {
    let t = Instant::now();
    let (mut server, mut client) = link(t);
    let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })], true);
    server.on_datagram(&client.packet(&[hello]), t).unwrap();
    let opens: Vec<WireBunch> = (0..100)
        .map(|n| {
            let mut h = header(ACTOR_CHANNEL + n);
            h.open_or_close = true;
            h.open = true;
            h.reliable = true;
            h.ch_sequence = Some(
                u32::try_from((i64::from(CLIENT_FIRST) + 1) % common::MAX_CHSEQUENCE).unwrap(),
            );
            h.ch_name = Some(actor_name());
            WireBunch::new(h, Bits::new()).unwrap()
        })
        .collect();
    assert_eq!(
        server.on_datagram(&client.packet(&opens), t),
        Ok(Vec::new())
    );
    for n in 0..100 {
        assert!(!server.has_channel(ChannelIndex::new(ACTOR_CHANNEL + n).unwrap()));
    }
}
