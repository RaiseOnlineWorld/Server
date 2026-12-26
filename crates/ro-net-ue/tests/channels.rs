//! `UeConnection` on synthetic traffic: paced sending under loss (Review Focus 1), datagram limits,
//! partial bunches both ways, reliable ordering, channel open / close, malformed client input.
//! The client side is the engine-derived model of `common/mod.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::{Client, actor_name, control_name, header, nmt_bits};
use proptest::prelude::*;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use ro_bitstream::BitWriter;
use ro_net_ue::{
    Bits, BunchId, BunchPayload, BunchRefusals, ChannelError, ChannelIndex, ConnError,
    DeliveryStatus, Incoming, InitialSequences, MAX_PARTIAL_BUNCH, MAX_SINGLE_BUNCH, PacketId,
    RefusedBunch, UeConnection, WireBunch, decode_nmt, finish_packet,
};
use ro_protocol::FString;
use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::nmt::{Failure, Join, Netspeed, NmtMessage};
use ro_protocol::packet::{HISTORY_WINDOW, MAX_PACKET_BYTES, StatelessHeader};

const SERVER_FIRST: u16 = 13119;
const CLIENT_FIRST: u16 = 11657;
const CLIENT_ID: u8 = 3;
const TICK: Duration = Duration::from_millis(10);

fn seqs() -> InitialSequences {
    InitialSequences {
        server: SERVER_FIRST,
        client: CLIENT_FIRST,
    }
}

fn netspeed(rate: i32) -> NmtMessage {
    NmtMessage::Netspeed(Netspeed { rate })
}

/// A server connection whose control channel the client opened, and that client.
fn connected(t: Instant) -> (UeConnection, Client) {
    let mut server = UeConnection::new(CLIENT_ID, seqs(), t);
    let mut client = Client::new(CLIENT_ID, SERVER_FIRST, CLIENT_FIRST);
    let hello = client.control(&[netspeed(1)], true);
    let incoming = server.on_datagram(&client.packet(&[hello]), t).unwrap();
    assert_eq!(incoming, vec![Incoming::Control(netspeed(1))]);
    (server, client)
}

/// `bits` bits whose first 32 are `tag`, the rest a pattern.
fn tagged(tag: u32, bits: usize) -> Bits {
    let mut w = BitWriter::new();
    w.write_u32_le(tag);
    for i in 32..bits {
        w.write_bit(i % 3 == 0);
    }
    Bits::from_writer(w)
}

fn tag_of(bits: &Bits) -> u32 {
    bits.reader().read_u32_le().unwrap()
}

fn payload(data: Bits) -> BunchPayload {
    BunchPayload {
        data,
        ..BunchPayload::default()
    }
}

fn assert_datagram_limits(d: &[u8]) {
    assert!(
        d.len() <= MAX_PACKET_BYTES as usize,
        "datagram of {} bytes",
        d.len()
    );
    assert_ne!(
        d.last().copied().unwrap_or(0),
        0,
        "datagram ends in a zero byte"
    );
}

/// Runs rounds until the client has `want` whole bunches and nothing is in flight: each round the
/// server sends, `lose` decides which datagrams are lost, and the client answers with one packet.
fn run(
    server: &mut UeConnection,
    client: &mut Client,
    t: &mut Instant,
    want: usize,
    mut lose: impl FnMut() -> bool,
) -> (usize, usize, usize) {
    let mut lost = 0;
    let mut nak = 0;
    let mut max_in_flight = 0;
    for _ in 0..20_000 {
        *t += TICK;
        for d in server.poll_transmit(*t) {
            assert_datagram_limits(&d);
            max_in_flight = max_in_flight.max(server.packets_in_flight());
            if lose() {
                lost += 1;
            } else {
                client.receive(&d);
            }
        }
        assert!(server.packets_in_flight() <= HISTORY_WINDOW as usize);
        let ack = client.packet(&[]);
        for event in server.on_datagram(&ack, *t).unwrap() {
            if matches!(event, Incoming::Lost(_)) {
                nak += 1;
            }
        }
        if client.delivered.len() >= want && server.packets_in_flight() == 0 {
            return (lost, nak, max_in_flight);
        }
    }
    panic!(
        "not delivered: {} of {want} bunches",
        client.delivered.len()
    );
}

#[test]
fn join_burst_larger_than_window_is_paced_and_nak_resent() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    // 400 reliable bunches of one packet each: more packets than the 256-packet window.
    const COUNT: u32 = 400;
    for i in 0..COUNT {
        let bits = 5000 + (i as usize * 37) % 2000;
        server
            .send_bunch(ch, &payload(tagged(i, bits)), true)
            .unwrap();
    }
    let mut rng = StdRng::seed_from_u64(61);
    let (lost, nak, max_in_flight) = run(&mut server, &mut client, &mut t, COUNT as usize, || {
        rng.random_ratio(1, 10)
    });
    // Vacuum guards: the window was really full and packets were really lost and NAK'd.
    assert_eq!(
        max_in_flight, HISTORY_WINDOW as usize,
        "the burst never filled the window"
    );
    assert!(lost > 0 && nak > 0, "no loss: lost {lost}, nak {nak}");
    assert_eq!(
        client.flush_dropped, 0,
        "the client dropped packets in a history flush"
    );
    let tags: Vec<u32> = client.delivered_on(ch.get()).iter().map(tag_of).collect();
    assert_eq!(
        tags,
        (0..COUNT).collect::<Vec<_>>(),
        "delivered in order, each once"
    );
}

#[test]
fn no_datagram_exceeds_1024_bytes_or_ends_in_zero() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    let mut rng = StdRng::seed_from_u64(1024);
    let channels: Vec<ChannelIndex> = (0..8)
        .map(|_| server.open_actor_channel().unwrap())
        .collect();
    let mut sent = 0;
    for i in 0..300u32 {
        let ch = channels[i as usize % channels.len()];
        let bits = match i % 5 {
            0 => MAX_SINGLE_BUNCH,
            1 => MAX_SINGLE_BUNCH + 1,
            2 => rng.random_range(32..40_000),
            3 => 32,
            _ => rng.random_range(32..MAX_SINGLE_BUNCH),
        };
        // All-zero data after the tag: the datagram's last byte must still not be zero.
        let mut w = BitWriter::new();
        w.write_u32_le(i);
        for _ in 32..bits {
            w.write_bit(false);
        }
        let mut p = payload(Bits::from_writer(w));
        if i % 7 == 0 {
            p.exports = vec![tagged(i, rng.random_range(32..=MAX_SINGLE_BUNCH))];
        }
        server.send_bunch(ch, &p, true).unwrap();
        sent += 1;
    }
    run(&mut server, &mut client, &mut t, sent, || false);
    assert_eq!(client.delivered.len(), sent);
}

#[test]
fn partial_bunches_reassemble() {
    let t = Instant::now();
    let (mut server, mut client) = connected(t);
    // 512 control messages in one bunch, the most one may carry (`conn.rs` MAX_MESSAGES_PER_BUNCH):
    // 20 480 bits, three pieces from the client.
    let msgs: Vec<NmtMessage> = (0..512).map(netspeed).collect();
    let data = nmt_bits(&msgs);
    assert!(data.len() > 2 * MAX_PARTIAL_BUNCH);
    let bytes = data.as_bytes();
    let mut pieces = Vec::new();
    let mut start = 0;
    while start < data.len() {
        let len = (data.len() - start).min(MAX_PARTIAL_BUNCH);
        let last = start + len == data.len();
        let mut h = header(0);
        h.reliable = true;
        h.ch_sequence = Some(client.next_control_seq());
        h.ch_name = Some(control_name());
        h.partial = true;
        h.partial_initial = start == 0;
        h.partial_final = last;
        let chunk = Bits::from_bytes(&bytes[start / 8..], len);
        pieces.push(WireBunch::new(h, chunk).unwrap());
        start += len;
    }
    assert!(pieces.len() >= 3, "{} pieces", pieces.len());
    // The first piece is lost; the others wait in order; the resend completes the bunch.
    let _lost = client.packet(&pieces[..1]);
    let mut got = Vec::new();
    for piece in &pieces[1..] {
        let incoming = server
            .on_datagram(&client.packet(std::slice::from_ref(piece)), t)
            .unwrap();
        assert!(incoming.iter().all(|i| !matches!(i, Incoming::Control(_))));
    }
    got.extend(server.on_datagram(&client.packet(&pieces[..1]), t).unwrap());
    let controls: Vec<NmtMessage> = got
        .into_iter()
        .filter_map(|i| match i {
            Incoming::Control(m) => Some(m),
            _ => None,
        })
        .collect();
    assert_eq!(controls, msgs);
}

#[test]
fn server_partial_bunches_reassemble_on_the_client() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    let data = tagged(7, 3 * MAX_PARTIAL_BUNCH + 123);
    let exports = vec![tagged(70, 900), tagged(71, MAX_SINGLE_BUNCH)];
    let id = server
        .send_bunch(
            ch,
            &BunchPayload {
                exports: exports.clone(),
                has_must_be_mapped_guids: false,
                data: data.clone(),
            },
            true,
        )
        .unwrap();
    t += TICK;
    let datagrams = server.poll_transmit(t);
    let commits = server.export_commits().to_vec();
    assert_eq!(commits.len(), 2, "one commit per export bunch");
    assert!(commits.iter().all(|c| c.bunch == id));
    assert_eq!(
        commits.iter().map(|c| c.section).collect::<Vec<_>>(),
        vec![0, 1]
    );
    // Packet ids continue the wire sequence: the first server packet is the initial sequence.
    let sent = server.bunches_sent().to_vec();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].bunch, id);
    assert_eq!(sent[0].packets.first(), PacketId(u64::from(SERVER_FIRST)));
    assert_eq!(sent[0].packets.first(), commits[0].packet);
    assert_eq!(
        sent[0].packets.last(),
        PacketId(u64::from(SERVER_FIRST) + u64::try_from(datagrams.len()).unwrap() - 1)
    );
    for d in datagrams {
        client.receive(&d);
    }
    assert_eq!(client.delivered_on(ch.get()), vec![data]);
    let sections: Vec<Bits> = client.exports.iter().map(|(_, b)| b.clone()).collect();
    assert_eq!(sections, exports, "export sections are never split");
    let layout: Vec<(bool, bool, bool, bool, usize)> = client
        .seen
        .iter()
        .filter(|s| s.channel == ch.get())
        .map(|s| {
            (
                s.open,
                s.exports,
                s.partial_initial,
                s.partial_final,
                s.data_bits,
            )
        })
        .collect();
    assert_eq!(
        layout,
        vec![
            (true, true, true, false, 900),
            (false, true, false, false, MAX_SINGLE_BUNCH),
            (false, false, false, false, MAX_PARTIAL_BUNCH),
            (false, false, false, false, MAX_PARTIAL_BUNCH),
            (false, false, false, false, MAX_PARTIAL_BUNCH),
            (false, false, false, true, 123),
        ]
    );
}

#[test]
fn bunch_on_unopened_channel_is_an_error_not_a_panic() {
    let t = Instant::now();
    // Before the control channel exists.
    let mut server = UeConnection::new(CLIENT_ID, seqs(), t);
    let mut client = Client::new(CLIENT_ID, SERVER_FIRST, CLIENT_FIRST);
    // The first reliable sequence of a channel: the client's initial sequence modulo 1024, plus 1.
    let first_seq = u32::from(CLIENT_FIRST) % 1024 + 1;
    let mut h = header(5);
    h.reliable = true;
    h.ch_sequence = Some(first_seq);
    h.ch_name = Some(actor_name());
    let early = WireBunch::new(h.clone(), tagged(1, 40)).unwrap();
    assert_eq!(
        server.on_datagram(&client.packet(&[early]), t),
        Err(ConnError::PrematureControlChannel(5))
    );

    // After it: an actor bunch on a channel the server never opened is ignored.
    let (mut server, mut client) = connected(t);
    let reliable = WireBunch::new(h.clone(), tagged(2, 40)).unwrap();
    let incoming = server.on_datagram(&client.packet(&[reliable]), t).unwrap();
    assert!(incoming.is_empty(), "{incoming:?}");
    assert!(!server.has_channel(ChannelIndex::new(5).unwrap()));
    let mut unreliable = header(5);
    unreliable.ch_index = 6;
    let unreliable = WireBunch::new(unreliable, tagged(3, 40)).unwrap();
    assert!(
        server
            .on_datagram(&client.packet(&[unreliable]), t)
            .unwrap()
            .is_empty()
    );

    // The server cannot send on it either.
    let ch7 = ChannelIndex::new(7).unwrap();
    assert_eq!(
        server.send_bunch(ch7, &payload(tagged(4, 40)), true),
        Err(ConnError::UnknownChannel(7))
    );
    assert_eq!(
        server.close_channel(ch7, EChannelCloseReason::Destroyed),
        Err(ConnError::UnknownChannel(7))
    );

    // An unknown channel type, an index out of range, exports from the client: closed.
    let mut odd = header(12);
    odd.reliable = true;
    odd.ch_sequence = Some(first_seq);
    odd.ch_name = Some(ro_protocol::ue::Name::Hardcoded(7));
    let odd = WireBunch::new(odd, Bits::new()).unwrap();
    assert_eq!(
        server.on_datagram(&client.packet(&[odd]), t),
        Err(ConnError::UnknownChannelType(12))
    );
    let (mut server, mut client) = connected(t);
    let far = WireBunch::new(header(40_000), Bits::new()).unwrap();
    assert_eq!(
        server.on_datagram(&client.packet(&[far]), t),
        Err(ConnError::BadChannelIndex(40_000))
    );
    let (mut server, mut client) = connected(t);
    let mut exp = header(0);
    exp.reliable = true;
    exp.ch_sequence = Some(client.next_control_seq());
    exp.ch_name = Some(control_name());
    exp.has_package_map_exports = true;
    let exp = WireBunch::new(exp, tagged(5, 40)).unwrap();
    assert_eq!(
        server.on_datagram(&client.packet(&[exp]), t),
        Err(ConnError::ClientExports)
    );
    // The wrong type for an existing channel.
    let (mut server, mut client) = connected(t);
    let mut wrong = header(0);
    wrong.reliable = true;
    wrong.ch_sequence = Some(client.next_control_seq());
    wrong.ch_name = Some(actor_name());
    let wrong = WireBunch::new(wrong, Bits::new()).unwrap();
    assert_eq!(
        server.on_datagram(&client.packet(&[wrong]), t),
        Err(ConnError::WrongChannelType(0))
    );
}

#[test]
fn reliable_bunches_after_a_gap_wait_within_the_sequence_window() {
    let t = Instant::now();
    let (mut server, mut client) = connected(t);
    // Skip one sequence, then send RELIABLE_BUFFER bunches after the gap. The 10-bit wire
    // sequence reaches 511 past the last processed bunch (MakeRelative); bunches further ahead
    // read as old ones and are dropped, so at most 510 wait (fewer than RELIABLE_BUFFER).
    let gap_seq = client.next_control_seq();
    let bunches: Vec<WireBunch> = (0..common::RELIABLE_BUFFER)
        .map(|i| client.control(&[netspeed(i32::try_from(i).unwrap())], false))
        .collect();
    for chunk in bunches.chunks(64) {
        let incoming = server.on_datagram(&client.packet(chunk), t).unwrap();
        assert!(incoming.iter().all(|i| !matches!(i, Incoming::Control(_))));
    }
    let mut h = header(0);
    h.reliable = true;
    h.ch_sequence = Some(gap_seq);
    h.ch_name = Some(control_name());
    let gap = WireBunch::new(h, nmt_bits(&[netspeed(-1)])).unwrap();
    let controls: Vec<NmtMessage> = server
        .on_datagram(&client.packet(&[gap]), t)
        .unwrap()
        .into_iter()
        .filter_map(|i| match i {
            Incoming::Control(m) => Some(m),
            _ => None,
        })
        .collect();
    let mut expected = vec![netspeed(-1)];
    expected.extend((0..510).map(netspeed));
    assert_eq!(controls, expected);
}

#[test]
fn reassembled_bunch_larger_than_the_limit_closes() {
    let t = Instant::now();
    let (mut server, mut client) = connected(t);
    let piece = tagged(9, MAX_PARTIAL_BUNCH);
    let mut result = Ok(Vec::new());
    for i in 0..100 {
        let mut h = header(0);
        h.reliable = true;
        h.ch_sequence = Some(client.next_control_seq());
        h.ch_name = Some(control_name());
        h.partial = true;
        h.partial_initial = i == 0;
        let b = WireBunch::new(h, piece.clone()).unwrap();
        result = server.on_datagram(&client.packet(&[b]), t);
        if result.is_err() {
            break;
        }
    }
    assert_eq!(
        result,
        Err(ConnError::Channel(ChannelError::PartialTooLarge))
    );
}

#[test]
fn middle_partial_bunch_must_be_whole_bytes() {
    let t = Instant::now();
    let (mut server, mut client) = connected(t);
    let mut make = |initial: bool, bits: usize| {
        let mut h = header(0);
        h.reliable = true;
        h.ch_sequence = Some(client.next_control_seq());
        h.ch_name = Some(control_name());
        h.partial = true;
        h.partial_initial = initial;
        WireBunch::new(h, tagged(1, bits)).unwrap()
    };
    let first = make(true, 800);
    let odd = make(false, 801);
    assert_eq!(
        server.on_datagram(&client.packet(&[first, odd]), t),
        Err(ConnError::Channel(ChannelError::PartialNonByteAligned))
    );
}

#[test]
fn actor_channels_take_the_lowest_free_index_and_close_on_ack() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    let a = server.open_actor_channel().unwrap();
    let b = server.open_actor_channel().unwrap();
    assert_eq!((a.get(), b.get()), (3, 4));
    assert!(server.is_net_initial(a));
    server.send_bunch(a, &payload(tagged(1, 64)), true).unwrap();
    assert!(!server.is_net_initial(a), "only the open bunch is initial");
    server
        .close_channel(a, EChannelCloseReason::Relevancy)
        .unwrap();
    assert_eq!(
        server.send_bunch(a, &payload(tagged(2, 64)), true),
        Err(ConnError::ChannelClosing(3))
    );
    // Until the close is acknowledged, index 3 stays taken.
    assert_eq!(server.open_actor_channel().unwrap().get(), 5);
    run(&mut server, &mut client, &mut t, 2, || false);
    assert_eq!(client.closed, vec![3]);
    assert!(!server.has_channel(a));
    assert_eq!(server.open_actor_channel().unwrap().get(), 3);
}

#[test]
fn reliable_buffer_overflow_is_refused() {
    let t = Instant::now();
    let (mut server, _client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    for i in 0..common::RELIABLE_BUFFER - 1 {
        server
            .send_bunch(ch, &payload(tagged(u32::try_from(i).unwrap(), 32)), true)
            .unwrap();
    }
    assert_eq!(
        server.send_bunch(ch, &payload(tagged(0, 32)), true),
        Err(ConnError::ReliableBufferOverflow(ch.get()))
    );
}

#[test]
fn control_messages_merge_into_one_bunch_and_decode_in_order() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    server.send_control(&netspeed(10)).unwrap();
    server.send_control(&netspeed(11)).unwrap();
    t += TICK;
    for d in server.poll_transmit(t) {
        client.receive(&d);
    }
    let control = client.delivered_on(0);
    assert_eq!(control, vec![nmt_bits(&[netspeed(10), netspeed(11)])]);
    // Client messages in one bunch arrive in order.
    let both = client.control(&[netspeed(20), netspeed(21)], false);
    let incoming = server.on_datagram(&client.packet(&[both]), t).unwrap();
    let controls: Vec<_> = incoming
        .into_iter()
        .filter(|i| matches!(i, Incoming::Control(_)))
        .collect();
    assert_eq!(
        controls,
        vec![
            Incoming::Control(netspeed(20)),
            Incoming::Control(netspeed(21))
        ]
    );
}

#[test]
fn nothing_is_sent_before_the_client_packet_and_keep_alive_when_idle() {
    let t = Instant::now();
    let mut server = UeConnection::new(CLIENT_ID, seqs(), t);
    assert!(server.poll_transmit(t + Duration::from_secs(1)).is_empty());
    let mut client = Client::new(CLIENT_ID, SERVER_FIRST, CLIENT_FIRST);
    let hello = client.control(&[netspeed(1)], true);
    server.on_datagram(&client.packet(&[hello]), t).unwrap();
    assert_eq!(server.poll_transmit(t).len(), 1, "first packet");
    assert!(
        server
            .poll_transmit(t + Duration::from_millis(200))
            .is_empty()
    );
    let keep_alive = server.poll_transmit(t + Duration::from_millis(201));
    assert_eq!(keep_alive.len(), 1, "keep-alive after 200 ms idle");
    client.receive(&keep_alive[0]);
    assert!(client.delivered.is_empty(), "a keep-alive carries no bunch");
}

#[test]
fn client_closing_the_control_channel_ends_the_connection() {
    let t = Instant::now();
    let (mut server, mut client) = connected(t);
    let mut h = header(0);
    h.open_or_close = true;
    h.close = true;
    h.close_reason = Some(EChannelCloseReason::Destroyed);
    h.reliable = true;
    h.ch_sequence = Some(client.next_control_seq());
    h.ch_name = Some(control_name());
    let close = WireBunch::new(h, Bits::new()).unwrap();
    let incoming = server.on_datagram(&client.packet(&[close]), t).unwrap();
    assert_eq!(
        incoming,
        vec![Incoming::ChannelClosed(ChannelIndex::CONTROL)]
    );
    assert!(server.is_closed());
    assert!(server.poll_transmit(t + Duration::from_secs(1)).is_empty());
}

#[test]
fn packets_of_another_client_id_are_ignored() {
    let t = Instant::now();
    let (mut server, _) = connected(t);
    let mut other = Client::new(CLIENT_ID + 1, SERVER_FIRST, CLIENT_FIRST + 1);
    let b = other.control(&[netspeed(5)], false);
    assert!(
        server
            .on_datagram(&other.packet(&[b]), t)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn connection_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<UeConnection>();
}

/// A valid client packet header followed by `tail` bits, then the termination bits.
fn packet_with_tail(client: &mut Client, tail: &[u8], tail_bits: usize) -> Vec<u8> {
    let mut w = BitWriter::new();
    StatelessHeader {
        session_id: 0,
        client_id: CLIENT_ID,
        is_handshake: false,
    }
    .encode(&mut w)
    .unwrap();
    client.notify.write_header(&mut w, None).unwrap();
    w.write_raw_bits(tail, tail_bits.min(tail.len() * 8))
        .unwrap();
    finish_packet(w).unwrap()
}

proptest! {
    /// A valid client packet with a control bunch and an unreliable partial piece, with random
    /// bits flipped: reaches the packet header, bunch header and channel layers (review M-7).
    #[test]
    fn flipped_bits_in_valid_datagrams_never_panic(
        flips in proptest::collection::vec(any::<usize>(), 1..12),
    ) {
        let t = Instant::now();
        let (mut server, mut client) = connected(t);
        let control = client.control(&[netspeed(7), netspeed(8)], false);
        let mut piece = header(0);
        piece.partial = true;
        piece.partial_initial = true;
        let piece = WireBunch::new(piece, tagged(3, 64)).unwrap();
        let mut datagram = client.packet(&[control, piece]);
        let bits = datagram.len() * 8;
        for flip in flips {
            let bit = flip % bits;
            datagram[bit / 8] ^= 1 << (bit % 8);
        }
        let _ = server.on_datagram(&datagram, t);
        let _ = server.poll_transmit(t + TICK);
    }

    #[test]
    fn random_bunch_bits_never_panic(
        tail in proptest::collection::vec(any::<u8>(), 0..900),
        cut in 0usize..7200,
    ) {
        let t = Instant::now();
        let (mut server, mut client) = connected(t);
        let datagram = packet_with_tail(&mut client, &tail, cut);
        let _ = server.on_datagram(&datagram, t);
        let _ = server.poll_transmit(t + TICK);
    }
}

#[test]
fn packet_ids_continue_the_initial_sequence_across_the_wrap() {
    // Initial sequences just below the 14-bit wrap (MAX_PACKETID 16384).
    let server_first = 16_380;
    let client_first = 16_383;
    let seqs = InitialSequences {
        server: server_first,
        client: client_first,
    };
    let mut t = Instant::now();
    let mut server = UeConnection::new(CLIENT_ID, seqs, t);
    let mut client = Client::new(CLIENT_ID, server_first, client_first);
    let hello = client.control(&[netspeed(1)], true);
    server.on_datagram(&client.packet(&[hello]), t).unwrap();
    let ch = server.open_actor_channel().unwrap();
    const COUNT: u32 = 40;
    for i in 0..COUNT {
        server
            .send_bunch(ch, &payload(tagged(i, 6000)), true)
            .unwrap();
    }
    let mut rng = StdRng::seed_from_u64(14);
    let mut reported = Vec::new();
    let mut lost = 0;
    for _ in 0..1000 {
        t += TICK;
        for d in server.poll_transmit(t) {
            if rng.random_ratio(1, 5) {
                lost += 1;
            } else {
                client.receive(&d);
            }
        }
        for event in server.on_datagram(&client.packet(&[]), t).unwrap() {
            match event {
                Incoming::Delivered(id) | Incoming::Lost(id) => reported.push(id.0),
                _ => {}
            }
        }
        if client.delivered_on(ch.get()).len() == COUNT as usize && server.packets_in_flight() == 0
        {
            break;
        }
    }
    assert!(lost > 0, "vacuous: nothing lost");
    let first = u64::from(server_first);
    let expected: Vec<u64> = (first..first + reported.len() as u64).collect();
    assert_eq!(
        reported, expected,
        "one report per packet, in order, ids past the wrap"
    );
    assert!(*reported.last().unwrap() >= u64::from(ro_protocol::packet::MAX_PACKETID));
    let tags: Vec<u32> = client.delivered_on(ch.get()).iter().map(tag_of).collect();
    assert_eq!(tags, (0..COUNT).collect::<Vec<_>>());
}

// --- Unreliable paths (review I-1) -----------------------------------------------------------

/// A whole-packet reliable bunch size: one bunch per packet.
const ONE_PACKET_BITS: usize = 6000;

/// Delivers everything queued: rounds of send, receive, acknowledge.
fn drain(server: &mut UeConnection, client: &mut Client, t: &mut Instant) {
    for _ in 0..200 {
        *t += TICK;
        for d in server.poll_transmit(*t) {
            client.receive(&d);
        }
        server.on_datagram(&client.packet(&[]), *t).unwrap();
        if server.packets_in_flight() == 0 {
            return;
        }
    }
    panic!("not drained");
}

#[test]
fn large_unreliable_bunch_is_sent_reliable_and_pauses_replication() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    server
        .send_bunch(ch, &payload(tagged(0, 64)), true)
        .unwrap();
    drain(&mut server, &mut client, &mut t);
    assert!(!server.is_replication_paused(ch));
    let seen_before = client.seen.len();

    // Seven pieces: stays unreliable.
    let seven = tagged(7, 6 * MAX_PARTIAL_BUNCH + 1);
    server
        .send_bunch(ch, &payload(seven.clone()), false)
        .unwrap();
    assert!(!server.is_replication_paused(ch));
    // Eight pieces (PARTIAL_BUNCH_RELIABLE_THRESHOLD): sent reliable, replication paused.
    let eight = tagged(8, 7 * MAX_PARTIAL_BUNCH + 1);
    server
        .send_bunch(ch, &payload(eight.clone()), false)
        .unwrap();
    assert!(
        server.is_replication_paused(ch),
        "paused until the reliable pieces are acked"
    );
    drain(&mut server, &mut client, &mut t);
    assert!(
        !server.is_replication_paused(ch),
        "the pause ends once everything is acked"
    );

    let pieces: Vec<(bool, bool)> = client.seen[seen_before..]
        .iter()
        .map(|s| (s.reliable, s.partial_final))
        .collect();
    assert_eq!(pieces.len(), 15);
    assert!(
        pieces[..7].iter().all(|p| !p.0),
        "seven pieces stay unreliable"
    );
    assert!(
        pieces[7..].iter().all(|p| p.0),
        "eight pieces are all reliable"
    );
    assert_eq!(client.delivered_on(ch.get())[1..], [seven, eight]);
}

#[test]
fn large_unreliable_bunch_stays_unreliable_when_reliable_would_overflow() {
    let t = Instant::now();
    let (mut server, _client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    // 505 unacknowledged reliable bunches: 505 + 8 pieces reach RELIABLE_BUFFER.
    for i in 0..505 {
        server
            .send_bunch(ch, &payload(tagged(i, 32)), true)
            .unwrap();
    }
    assert!(server.is_net_ready(ch));
    server
        .send_bunch(ch, &payload(tagged(8, 7 * MAX_PARTIAL_BUNCH + 1)), false)
        .unwrap();
    assert!(
        !server.is_replication_paused(ch),
        "not converted, so not paused"
    );
    // IsNetReady: false from RELIABLE_BUFFER - 1 unacknowledged reliable bunches.
    for i in 505..511 {
        server
            .send_bunch(ch, &payload(tagged(i, 32)), true)
            .unwrap();
    }
    assert!(!server.is_net_ready(ch));
}

#[test]
fn unreliable_open_is_refused() {
    let t = Instant::now();
    let (mut server, _client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    assert_eq!(
        server.send_bunch(ch, &payload(tagged(1, 64)), false),
        Err(ConnError::UnreliableOpen(ch.get()))
    );
    assert!(
        server.is_net_initial(ch),
        "the refused send did not open the channel"
    );
}

#[test]
fn unreliable_bunches_missing_the_window_are_dropped_and_reported() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    // 255 one-packet reliable bunches, then an unreliable bunch of three pieces of which only the
    // first fits the 256-packet window, then a small unreliable bunch.
    for i in 0..255 {
        server
            .send_bunch(ch, &payload(tagged(i, ONE_PACKET_BITS)), true)
            .unwrap();
    }
    let split = server
        .send_bunch(
            ch,
            &payload(tagged(900, 2 * MAX_PARTIAL_BUNCH + 100)),
            false,
        )
        .unwrap();
    let small = server
        .send_bunch(ch, &payload(tagged(901, 64)), false)
        .unwrap();
    t += TICK;
    let datagrams = server.poll_transmit(t);
    assert_eq!(datagrams.len(), HISTORY_WINDOW as usize);
    assert_eq!(server.bunches_dropped(), &[split, small]);
    let mut sent: Vec<BunchId> = server.bunches_sent().iter().map(|b| b.bunch).collect();
    for d in &datagrams {
        client.receive(d);
    }
    // Acknowledge and drain: the dropped bunches never go out.
    for _ in 0..50 {
        server.on_datagram(&client.packet(&[]), t).unwrap();
        t += TICK;
        for d in server.poll_transmit(t) {
            client.receive(&d);
        }
        sent.extend(server.bunches_sent().iter().map(|b| b.bunch));
        assert!(server.bunches_dropped().is_empty());
    }
    assert!(!sent.contains(&split) && !sent.contains(&small));
    let tags: Vec<u32> = client.delivered_on(ch.get()).iter().map(tag_of).collect();
    assert_eq!(
        tags,
        (0..255).collect::<Vec<_>>(),
        "only the reliable bunches arrived"
    );
    assert!(
        client.seen.iter().any(|s| !s.reliable && s.partial_initial),
        "the first piece of the split bunch went out"
    );
}

/// Unreliable partial pieces of a control bunch (no channel sequence; joined by packet id).
fn unreliable_pieces(msgs: &[NmtMessage], piece_bits: usize) -> Vec<WireBunch> {
    let data = nmt_bits(msgs);
    let mut out = Vec::new();
    let mut start = 0;
    while start < data.len() {
        let len = (data.len() - start).min(piece_bits);
        let mut h = header(0);
        h.partial = true;
        h.partial_initial = start == 0;
        h.partial_final = start + len == data.len();
        out.push(WireBunch::new(h, Bits::from_bytes(&data.as_bytes()[start / 8..], len)).unwrap());
        start += len;
    }
    out
}

fn controls(incoming: Vec<Incoming>) -> Vec<NmtMessage> {
    incoming
        .into_iter()
        .filter_map(|i| match i {
            Incoming::Control(m) => Some(m),
            _ => None,
        })
        .collect()
}

#[test]
fn client_unreliable_partial_bunches_join_by_packet_id() {
    let mut t = Instant::now();
    let msgs: Vec<NmtMessage> = (0..50).map(netspeed).collect();

    // All pieces in one packet: they share the packet id.
    let (mut server, mut client) = connected(t);
    let pieces = unreliable_pieces(&msgs, 640);
    assert!(pieces.len() >= 3);
    let got = controls(server.on_datagram(&client.packet(&pieces), t).unwrap());
    assert_eq!(got, msgs);

    // One piece per consecutive packet: the packet id grows by one.
    let mut got = Vec::new();
    for piece in &pieces {
        got.extend(controls(
            server
                .on_datagram(&client.packet(std::slice::from_ref(piece)), t)
                .unwrap(),
        ));
    }
    assert_eq!(got, msgs);

    // A packet missing between two pieces: the partial bunch is dropped and the packet NAK'd.
    let mut got = Vec::new();
    got.extend(controls(
        server.on_datagram(&client.packet(&pieces[..1]), t).unwrap(),
    ));
    let _lost = client.packet(&[]);
    got.extend(controls(
        server
            .on_datagram(&client.packet(&pieces[1..2]), t)
            .unwrap(),
    ));
    let nakd = client.last_seq;
    for piece in &pieces[2..] {
        got.extend(controls(
            server
                .on_datagram(&client.packet(std::slice::from_ref(piece)), t)
                .unwrap(),
        ));
    }
    assert!(
        got.is_empty(),
        "a broken partial bunch is not delivered: {got:?}"
    );
    t += TICK;
    let mut reports = Vec::new();
    for d in server.poll_transmit(t) {
        reports.extend(client.receive(&d));
    }
    assert!(
        reports.contains(&DeliveryStatus::Lost(nakd)),
        "the packet with the out-of-sequence piece is NAK'd: {reports:?}"
    );
}

#[test]
fn lost_export_piece_is_committed_again_with_its_new_packet() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    let id = server
        .send_bunch(
            ch,
            &BunchPayload {
                exports: vec![tagged(70, 300)],
                has_must_be_mapped_guids: false,
                data: tagged(7, 200),
            },
            true,
        )
        .unwrap();
    t += TICK;
    let lost = server.poll_transmit(t);
    assert_eq!(lost.len(), 1);
    let first = server.export_commits().to_vec();
    assert_eq!(first.len(), 1);
    assert_eq!(server.bunches_sent().len(), 1);
    // The datagram is lost; a keep-alive arrives; the client's ack reports the loss.
    t += Duration::from_millis(250);
    let keep_alive = server.poll_transmit(t);
    assert_eq!(keep_alive.len(), 1);
    client.receive(&keep_alive[0]);
    let incoming = server.on_datagram(&client.packet(&[]), t).unwrap();
    assert!(incoming.contains(&Incoming::Lost(first[0].packet)));
    t += TICK;
    let resent = server.poll_transmit(t);
    assert_eq!(resent.len(), 1);
    let second = server.export_commits().to_vec();
    assert_eq!(
        second.len(),
        1,
        "the resent export piece is committed again"
    );
    assert_eq!((second[0].bunch, second[0].section), (id, 0));
    assert!(second[0].packet > first[0].packet);
    assert!(
        server.bunches_sent().is_empty(),
        "a resend is not a first transmission"
    );
    client.receive(&resent[0]);
    assert_eq!(client.delivered_on(ch.get()), vec![tagged(7, 200)]);
}

#[test]
fn control_messages_wait_while_the_control_reliable_list_is_full() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    // 511 control messages too large to merge: RELIABLE_BUFFER - 1 unacknowledged bunches.
    let big = |i: usize| {
        NmtMessage::Failure(Failure {
            error_msg: FString::new(&format!("{i:04}{}", "x".repeat(500))),
        })
    };
    let mut expected: Vec<NmtMessage> = (0..511).map(big).collect();
    for m in &expected {
        server.send_control(m).unwrap();
    }
    assert_eq!(server.queued_control_messages(), 0);
    server.send_control(&netspeed(1000)).unwrap();
    server.send_control(&netspeed(1001)).unwrap();
    assert_eq!(
        server.queued_control_messages(),
        2,
        "held back, not an overflow"
    );
    expected.extend([netspeed(1000), netspeed(1001)]);
    // As acks free room the held messages follow, in order.
    for _ in 0..100 {
        t += TICK;
        for d in server.poll_transmit(t) {
            client.receive(&d);
        }
        server.on_datagram(&client.packet(&[]), t).unwrap();
        if server.queued_control_messages() == 0 && server.packets_in_flight() == 0 {
            break;
        }
    }
    assert_eq!(server.queued_control_messages(), 0);
    let mut got = Vec::new();
    for bunch in client.delivered_on(0) {
        let mut r = bunch.reader();
        while r.remaining() > 0 {
            got.push(decode_nmt(&mut r).unwrap());
        }
    }
    assert_eq!(got, expected);
}

/// G-Q-43: the held-back control messages are bounded by `MAX_QUEUED_CONTROL_MESSAGES` (32768);
/// one more is `ControlQueueOverflow` (the engine closes the connection) and is not queued.
#[test]
fn a_control_message_beyond_the_queue_bound_is_an_overflow() {
    let t = Instant::now();
    let (mut server, _client) = connected(t);
    let big = |i: usize| {
        NmtMessage::Failure(Failure {
            error_msg: FString::new(&format!("{i:04}{}", "x".repeat(500))),
        })
    };
    // RELIABLE_BUFFER - 1 unacknowledged bunches fill the control channel's reliable list.
    for i in 0..511 {
        server.send_control(&big(i)).unwrap();
    }
    assert_eq!(server.queued_control_messages(), 0);
    let bound = usize::try_from(ro_protocol::packet::MAX_QUEUED_CONTROL_MESSAGES).unwrap();
    assert_eq!(bound, 32_768);
    for i in 0..bound {
        server
            .send_control(&netspeed(i32::try_from(i).unwrap()))
            .unwrap();
    }
    assert_eq!(server.queued_control_messages(), bound);
    assert_eq!(
        server.send_control(&netspeed(1)),
        Err(ConnError::ControlQueueOverflow)
    );
    assert_eq!(server.queued_control_messages(), bound);
}

/// `is_delivered` (Phase 4 Task 10): a reliable bunch counts as processed once it and every reliable
/// bunch before it on its channel were acknowledged; a lost packet holds back the bunches behind it.
#[test]
fn a_bunch_is_delivered_once_it_and_every_bunch_before_it_are_acknowledged() {
    let mut t = Instant::now();
    let (mut server, mut client) = connected(t);
    let ch = server.open_actor_channel().unwrap();
    let first = server
        .send_bunch(ch, &payload(tagged(1, 64)), true)
        .unwrap();
    t += TICK;
    let lost = server.poll_transmit(t);
    assert!(!lost.is_empty(), "vacuum guard: the first bunch went out");
    let second = server
        .send_bunch(ch, &payload(tagged(2, 64)), true)
        .unwrap();
    t += TICK;
    for d in server.poll_transmit(t) {
        client.receive(&d);
    }
    // The client acknowledges the second packet only: the first one is lost.
    server.on_datagram(&client.packet(&[]), t).unwrap();
    assert!(!server.is_delivered(ch, first));
    assert!(
        !server.is_delivered(ch, second),
        "a bunch behind a lost one waits"
    );
    // The resend arrives; both are delivered.
    run(&mut server, &mut client, &mut t, 2, || false);
    assert!(server.is_delivered(ch, first));
    assert!(server.is_delivered(ch, second));
}

/// Bunches of `bytes` payload bytes on `channel` with the reliable sequences `seqs`.
fn waiting_bunches(
    channel: ChannelIndex,
    seqs: std::ops::Range<u32>,
    bytes: usize,
) -> impl Iterator<Item = WireBunch> {
    seqs.map(move |seq| {
        let mut h = header(channel.get());
        h.reliable = true;
        h.ch_sequence = Some(seq % 1024);
        h.ch_name = Some(actor_name());
        WireBunch::new(h, Bits::from_bytes(&vec![0xAB; bytes], bytes * 8)).unwrap()
    })
}

/// L5, G-P8-10 (Phase 8 Task 4): bunches that wait behind a gap on many channels take memory together;
/// over the limit the connection closes. A bunch without payload is not free either.
#[test]
fn a_connection_over_its_receive_budget_is_closed() {
    const LIMIT: usize = 64 * 1024;
    for payload in [0, 900] {
        let t = Instant::now();
        let mut now = t;
        let (mut server, mut client) = connected(t);
        server.set_receive_limit(LIMIT);
        assert_eq!(server.receive_bytes(), 0);
        // The first sequence of each channel never comes.
        let missing = u32::from(CLIENT_FIRST) % 1024 + 1;
        let mut sent = 0_usize;
        let mut result = Ok(Vec::new());
        'channels: for _ in 0..40 {
            let channel = server.open_actor_channel().unwrap();
            for bunch in waiting_bunches(channel, missing + 1..missing + 101, payload) {
                let before = server.receive_bytes();
                assert!(before <= LIMIT);
                now += TICK;
                result = server.on_datagram(&client.packet(&[bunch]), now);
                sent += 1;
                if result.is_err() {
                    break 'channels;
                }
                // The server acknowledges what it got: without its packets the client's sequence would run
                // past the window of packets the server can acknowledge (256), and the later ones are dropped.
                for d in server.poll_transmit(now) {
                    client.receive(&d);
                }
                // Diagnostic (p8-fix3): what the server did with the bunch when it was not counted.
                let after = server.receive_bytes();
                assert!(
                    after > before + payload,
                    "it is counted: bunch {sent} on {channel:?} (first missing {missing}), payload {payload}, \
                     before {before}, after {after}, answer {result:?}"
                );
            }
        }
        assert!(
            matches!(result, Err(ConnError::ReceiveBudgetExceeded { bytes }) if bytes > LIMIT),
            "after {sent} bunches of {payload} bytes: {result:?}"
        );
        assert!(sent > 1, "vacuum guard: the first one fits");
    }
}

/// A bunch full of one-message bytes is refused by their number; as many as the bound are read.
#[test]
fn a_bunch_of_endless_control_messages_closes() {
    for (count, is_read) in [(512, true), (513, false)] {
        let t = Instant::now();
        let (mut server, mut client) = connected(t);
        let messages = vec![NmtMessage::Join(Join {}); count];
        let bunch = client.control(&messages, false);
        let result = server.on_datagram(&client.packet(&[bunch]), t);
        if is_read {
            assert_eq!(result.unwrap().len(), count);
        } else {
            assert_eq!(result, Err(ConnError::TooManyControlMessages));
        }
    }
}

/// G-Q-64: a control message that does not decode closes the connection, and the error carries
/// its bits from the index byte to the end of the bunch for the wire log; its `Debug` shows only
/// their number.
#[test]
fn a_control_message_without_codec_is_refused_with_its_bits() {
    /// `NMT_` index 22 has no codec in the catalog (`ro_protocol::nmt`, `NmtNoCodec`).
    const NO_CODEC: u8 = 22;
    const TRAILER: u8 = 0xAB;
    let t = Instant::now();
    let (mut server, mut client) = connected(t);
    let mut w = BitWriter::new();
    ro_net_ue::encode_nmt(&NmtMessage::Join(Join {}), &mut w).unwrap();
    let join_bits = w.num_bits();
    assert_eq!(join_bits, 8, "vacuum guard: the message before it is whole");
    w.write_bits(u64::from(NO_CODEC), 8);
    w.write_bits(u64::from(TRAILER), 8);
    let mut h = header(0);
    h.reliable = true;
    h.ch_sequence = Some(client.next_control_seq());
    h.ch_name = Some(control_name());
    let bunch = WireBunch::new(h, Bits::from_writer(w)).unwrap();
    let result = server.on_datagram(&client.packet(&[bunch]), t);
    let Err(ConnError::ControlDecode { error, message }) = &result else {
        panic!("refused as a control decode: {result:?}");
    };
    assert_eq!(
        *error,
        ro_net_ue::NmtError::Decode(ro_protocol::DecodeError::NmtNoCodec { index: NO_CODEC })
    );
    assert_eq!(message.bits().len(), 16);
    assert_eq!(message.bits().as_bytes(), [NO_CODEC, TRAILER]);
    assert_eq!(
        format!("{message:?}"),
        "RefusedControl { bits: 16, .. }",
        "no bits in the Debug"
    );
}

/// What waited is given back when the gap closes and when the channel goes.
#[test]
fn the_receive_budget_is_freed_with_the_bunches() {
    let t = Instant::now();
    let (mut server, mut client) = connected(t);
    let missing = u32::from(CLIENT_FIRST) % 1024 + 1;
    let channel = server.open_actor_channel().unwrap();
    let mut bunches: Vec<WireBunch> =
        waiting_bunches(channel, missing..missing + 11, 100).collect();
    let first = bunches.remove(0);
    for bunch in bunches {
        server.on_datagram(&client.packet(&[bunch]), t).unwrap();
    }
    assert!(server.receive_bytes() > 1_000);
    let incoming = server.on_datagram(&client.packet(&[first]), t).unwrap();
    assert_eq!(incoming.len(), 11, "handed on in order");
    assert_eq!(server.receive_bytes(), 0);
}

/// The bunches a test connection refused, in order (G-P8-36).
#[derive(Default)]
struct Refused(std::sync::Mutex<Vec<RefusedBunch>>);

impl BunchRefusals for Refused {
    fn refused(&self, reason: RefusedBunch) {
        self.0.lock().unwrap().push(reason);
    }
}

impl Refused {
    fn taken(&self) -> Vec<RefusedBunch> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// G-P8-36: each bunch the connection drops without closing is counted once, by its reason; an accepted
/// bunch counts nothing, and the connection goes on.
#[test]
fn every_refused_bunch_is_counted_by_its_reason() {
    let t = Instant::now();
    let refused = std::sync::Arc::new(Refused::default());
    let mut server = UeConnection::new(CLIENT_ID, seqs(), t);
    server.set_refusal_counter(refused.clone());
    let mut client = Client::new(CLIENT_ID, SERVER_FIRST, CLIENT_FIRST);
    let hello = client.control(&[netspeed(1)], true);
    let incoming = server.on_datagram(&client.packet(&[hello]), t).unwrap();
    assert_eq!(incoming, vec![Incoming::Control(netspeed(1))]);
    assert!(
        refused.taken().is_empty(),
        "an accepted bunch is no refusal"
    );

    // An actor channel the client tries to open: only the server opens them.
    let mut open = header(5);
    open.reliable = true;
    open.ch_sequence = Some(u32::from(CLIENT_FIRST) % 1024 + 1);
    open.ch_name = Some(actor_name());
    let open = WireBunch::new(open, tagged(1, 40)).unwrap();
    // The engine's static Voice channel, which the game does not use.
    let voice = WireBunch::new(header(1), tagged(2, 40)).unwrap();
    // An unreliable bunch on a channel that was never opened.
    let early = WireBunch::new(header(6), tagged(3, 40)).unwrap();
    // A middle piece of a partial bunch on the control channel, without its first piece.
    let mut piece = header(0);
    piece.partial = true;
    let piece = WireBunch::new(piece, tagged(4, 64)).unwrap();
    for bunch in [open, voice, early, piece] {
        let incoming = server.on_datagram(&client.packet(&[bunch]), t).unwrap();
        assert!(incoming.is_empty(), "{incoming:?}");
    }
    let counted = refused.taken();
    assert_eq!(
        counted,
        [
            RefusedBunch::ClientOpen,
            RefusedBunch::StaticChannel,
            RefusedBunch::BeforeOpen,
            RefusedBunch::PartialOutOfOrder,
        ]
    );
    // Vacuum guard: every reason was met once.
    assert_eq!(counted.len(), RefusedBunch::ALL.len());

    // The connection goes on.
    assert!(!server.is_closed());
    let next = client.control(&[netspeed(2)], false);
    let incoming = server.on_datagram(&client.packet(&[next]), t).unwrap();
    assert_eq!(incoming, vec![Incoming::Control(netspeed(2))]);
    assert!(refused.taken().is_empty());
}

/// A bunch that closes the connection is a violation, not a refused bunch: it is not counted here.
#[test]
fn a_bunch_that_closes_the_connection_is_not_counted_as_refused() {
    let t = Instant::now();
    let refused = std::sync::Arc::new(Refused::default());
    let (mut server, mut client) = connected(t);
    server.set_refusal_counter(refused.clone());
    let far = WireBunch::new(header(40_000), Bits::new()).unwrap();
    assert_eq!(
        server.on_datagram(&client.packet(&[far]), t),
        Err(ConnError::BadChannelIndex(40_000))
    );
    assert!(refused.taken().is_empty());
}

/// The reasons are the `reason` label values of the zone endpoint's counter: distinct, and words of
/// the code only.
#[test]
fn every_refusal_reason_has_its_own_label() {
    let names: Vec<&str> = RefusedBunch::ALL.iter().map(|r| r.as_str()).collect();
    assert_eq!(
        names,
        [
            "client_open",
            "static_channel",
            "before_open",
            "partial_out_of_order"
        ]
    );
}
