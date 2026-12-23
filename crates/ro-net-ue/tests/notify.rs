//! `PacketNotify` (the `FNetPacketNotify` port) on synthetic headers: delivery notifications from
//! the ack history, the history reset path, our own ack history, the send window and stale
//! packets. The captured sessions are replayed in `packet_golden.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::{DeliveryStatus, PacketNotify};
use ro_protocol::Dir;
use ro_protocol::packet::{
    HISTORY_WINDOW, PACKET_HEADER_RESET_HISTORY_CODE as RESET_HISTORY_CODE, PacketHeader,
};

const SERVER_FIRST: u16 = 13119;
const CLIENT_FIRST: u16 = 11657;

/// A client header as the client writes it outside a history flush: `acked_history_seq` (its
/// own ack point) equals `acked_seq`.
fn client_header(seq: u16, acked_seq: u16, history: Vec<u32>) -> PacketHeader {
    PacketHeader {
        history_word_count_code: u8::try_from(history.len() - 1).unwrap(),
        acked_seq,
        seq,
        history,
        acked_history_seq: acked_seq,
        has_packet_info: false,
        jitter_clock_ms: None,
        has_server_frame_time: false,
        server_frame_time_ms: None,
    }
}

/// A client header written while the client waits for a history flush: the reset code, all 8
/// words for `acked_history_seq - k`, and `acked_seq` = the newest sequence it received.
fn reset_header(
    seq: u16,
    acked_seq: u16,
    history: Vec<u32>,
    acked_history_seq: u16,
) -> PacketHeader {
    PacketHeader {
        history_word_count_code: RESET_HISTORY_CODE,
        acked_history_seq,
        ..client_header(seq, acked_seq, history)
    }
}

/// Sends `count` packets; returns their sequence numbers.
fn send(n: &mut PacketNotify, count: usize) -> Vec<u16> {
    (0..count)
        .map(|_| {
            let mut w = BitWriter::new();
            n.write_header(&mut w, None).unwrap()
        })
        .collect()
}

/// Writes our next header and reads it back.
fn next_header(n: &mut PacketNotify) -> PacketHeader {
    let mut w = BitWriter::new();
    n.write_header(&mut w, Some(321)).unwrap();
    let bits = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    let h = PacketHeader::decode(Dir::S2C, &mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    h
}

/// Receives a client packet and accepts it.
fn receive(n: &mut PacketNotify, h: &PacketHeader) -> Vec<DeliveryStatus> {
    assert!(n.accepts(h), "header {} not accepted", h.seq);
    let statuses = n.on_received(h);
    n.ack_received();
    statuses
}

#[test]
fn first_packets_use_the_handshake_sequences() {
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    assert_eq!(n.out_seq(), SERVER_FIRST);
    let h = next_header(&mut n);
    assert_eq!(h.seq, SERVER_FIRST);
    // Nothing received yet: acks the sequence before the client's first.
    assert_eq!(h.acked_seq, CLIENT_FIRST - 1);
    assert_eq!(h.acked_history_seq, CLIENT_FIRST - 1);
    assert_eq!((h.history_word_count_code, h.history.clone()), (0, vec![0]));
    assert_eq!(h.jitter_clock_ms, Some(321));
    assert_eq!(n.out_seq(), SERVER_FIRST + 1);
}

#[test]
fn lost_packets_are_reported_from_the_history_bits() {
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let sent = send(&mut n, 5);
    // The client acks the newest (bit 0 = sent[4]); bit k is sent[4 - k]:
    // sent[4] 1, sent[3] 0, sent[2] 1, sent[1] 1, sent[0] 0.
    let history = 0b01101;
    let statuses = receive(&mut n, &client_header(CLIENT_FIRST, sent[4], vec![history]));
    assert_eq!(
        statuses,
        vec![
            DeliveryStatus::Lost(sent[0]),
            DeliveryStatus::Delivered(sent[1]),
            DeliveryStatus::Delivered(sent[2]),
            DeliveryStatus::Lost(sent[3]),
            DeliveryStatus::Delivered(sent[4]),
        ]
    );
    assert_eq!(n.out_ack_seq(), sent[4]);
    // Already notified packets are not notified again.
    let statuses = receive(
        &mut n,
        &client_header(CLIENT_FIRST + 1, sent[4], vec![history << 1]),
    );
    assert!(statuses.is_empty());
}

#[test]
fn packets_beyond_the_history_are_lost() {
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let sent = send(&mut n, 40);
    // One history word covers the newest 32 packets; the 8 before them count as lost.
    let statuses = receive(
        &mut n,
        &client_header(CLIENT_FIRST, sent[39], vec![u32::MAX]),
    );
    let expected: Vec<_> = sent
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if i < 8 {
                DeliveryStatus::Lost(*s)
            } else {
                DeliveryStatus::Delivered(*s)
            }
        })
        .collect();
    assert_eq!(statuses, expected);
}

#[test]
fn reset_header_reports_the_flushed_packets_as_lost() {
    // docs/pc-rpc-sequence.md iter-61: the client waits for a history flush; its header carries
    // code 15, all 8 words for acked_history_seq - k, and everything after acked_history_seq up to
    // acked_seq counts as lost.
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let sent = send(&mut n, 20);
    let mut history = vec![0u32; 8];
    history[0] = 0b111; // sent[11], sent[10], sent[9] delivered; sent[8] and older lost.
    let statuses = receive(
        &mut n,
        &reset_header(CLIENT_FIRST, sent[19], history, sent[11]),
    );
    let expected: Vec<_> = sent
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if (9..=11).contains(&i) {
                DeliveryStatus::Delivered(*s)
            } else {
                DeliveryStatus::Lost(*s)
            }
        })
        .collect();
    assert_eq!(statuses, expected);
}

#[test]
fn our_history_bit_k_is_acked_seq_minus_k() {
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let c = CLIENT_FIRST;
    // Client packets c, c+1 (lost), c+2, c+3 (rejected by us), c+4.
    receive(&mut n, &client_header(c, SERVER_FIRST - 1, vec![0]));
    receive(&mut n, &client_header(c + 2, SERVER_FIRST - 1, vec![0]));
    let h = client_header(c + 3, SERVER_FIRST - 1, vec![0]);
    assert!(n.accepts(&h));
    n.on_received(&h);
    n.nak_received();
    receive(&mut n, &client_header(c + 4, SERVER_FIRST - 1, vec![0]));

    let h = next_header(&mut n);
    assert_eq!(h.acked_seq, c + 4);
    assert_eq!(h.acked_history_seq, c + 4);
    // bit 0: c+4 yes, bit 1: c+3 no (nak), bit 2: c+2 yes, bit 3: c+1 no, bit 4: c yes.
    assert_eq!(h.history, vec![0b10101]);
}

#[test]
fn stale_and_duplicate_packets_are_dropped() {
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let sent = send(&mut n, 2);
    let first = client_header(CLIENT_FIRST + 1, sent[0], vec![1]);
    receive(&mut n, &first);
    // The same sequence again, an older one, and an ack of a packet we never sent.
    let duplicate = client_header(CLIENT_FIRST + 1, sent[1], vec![1]);
    let older = client_header(CLIENT_FIRST, sent[1], vec![1]);
    let unsent = client_header(CLIENT_FIRST + 2, sent[1].wrapping_add(1), vec![1]);
    for h in [&duplicate, &older, &unsent] {
        assert!(!n.accepts(h), "seq {} acked {}", h.seq, h.acked_seq);
        assert!(n.on_received(h).is_empty());
    }
    assert_eq!(n.in_seq(), CLIENT_FIRST + 1);
}

#[test]
fn window_full_blocks_sending_until_acked() {
    let window = usize::try_from(HISTORY_WINDOW).unwrap();
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let mut sent = Vec::new();
    while n.can_send() {
        sent.extend(send(&mut n, 1));
        assert!(sent.len() <= window, "window never fills");
    }
    assert_eq!(sent.len(), window, "{} packets in flight", sent.len());

    // The client acks every packet.
    let newest = *sent.last().unwrap();
    receive(
        &mut n,
        &client_header(CLIENT_FIRST, newest, vec![u32::MAX; 8]),
    );
    assert!(n.can_send());
}

#[test]
fn a_flushing_peer_limits_sending_to_its_own_ack_point_until_its_flush_ends() {
    // The other side drops a packet more than 256 past the newest acknowledgement it knows we
    // received (WillSequenceFitInSequenceHistory; docs/pc-rpc-sequence.md iter-61). While it waits
    // for a history flush its header acks our newest packet, but its own ack point
    // (acked_history_seq) stays behind: the window is measured from there.
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let sent = send(&mut n, 200);
    let mut history = vec![0u32; 8];
    history[0] = 1;
    receive(
        &mut n,
        &reset_header(CLIENT_FIRST, sent[199], history.clone(), sent[99]),
    );
    assert_eq!(n.out_ack_seq(), sent[199]);
    let mut more = 0;
    while n.can_send() {
        send(&mut n, 1);
        more += 1;
        assert!(more <= 256, "window never fills");
    }
    // sent[100..200] and the new packets: 256 packets after the peer's ack point sent[99].
    assert_eq!(100 + more, 256);

    // The client, still flushing, sends its next packet: its ack point is unchanged, but our
    // acknowledgement of this packet is what ends its flush, so exactly one packet may go.
    let newest = n.out_seq().wrapping_sub(1);
    receive(
        &mut n,
        &reset_header(CLIENT_FIRST + 1, newest, history, sent[99]),
    );
    assert!(
        n.can_send(),
        "the packet that ends the peer's flush is held back"
    );
    let ack_carrier = send(&mut n, 1)[0];
    assert!(
        !n.can_send(),
        "only the acknowledgement may pass the peer's window"
    );

    // The flush is over: the client's next normal header has its ack point at our ack carrier.
    receive(
        &mut n,
        &client_header(CLIENT_FIRST + 2, ack_carrier, vec![1]),
    );
    let mut resumed = 0;
    while n.can_send() {
        send(&mut n, 1);
        resumed += 1;
        assert!(resumed <= 256, "window never fills");
    }
    assert_eq!(resumed, 256, "sending resumes with a full window");
}

#[test]
fn reset_header_with_acked_history_after_acked_seq_is_refused() {
    // A correct sender's history point never passes its newest received packet (InAckSeq <=
    // InSeq). A forged reset header with acked_history_seq beyond acked_seq would report packets
    // we never sent.
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let sent = send(&mut n, 3);
    let forged = reset_header(
        CLIENT_FIRST,
        sent[0],
        vec![u32::MAX; 8],
        sent[0].wrapping_add(4000),
    );
    assert!(!n.accepts(&forged));
    assert!(
        n.on_received(&forged).is_empty(),
        "notifications for a refused header"
    );
    assert_eq!(
        n.out_ack_seq(),
        SERVER_FIRST - 1,
        "state changed by a refused header"
    );
    // The same header with a sound history point is taken in.
    let sound = reset_header(CLIENT_FIRST, sent[0], vec![1, 0, 0, 0, 0, 0, 0, 0], sent[0]);
    assert!(n.accepts(&sound));
    assert_eq!(
        n.on_received(&sound),
        vec![DeliveryStatus::Delivered(sent[0])]
    );
}

#[test]
fn the_peers_ack_point_only_moves_forward() {
    // A header with an older ack point (a reordered or forged packet) does not shrink the window
    // the peer has already shown us.
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let sent = send(&mut n, 10);
    receive(
        &mut n,
        &client_header(CLIENT_FIRST, sent[9], vec![u32::MAX]),
    );
    let mut history = vec![0u32; 8];
    history[0] = 1;
    receive(
        &mut n,
        &reset_header(CLIENT_FIRST + 1, sent[9], history, sent[0]),
    );
    let mut more = 0;
    while n.can_send() {
        send(&mut n, 1);
        more += 1;
        assert!(more <= 256);
    }
    // Measured from sent[9] (the newest ack point), not sent[0].
    assert_eq!(more, 256);
}

#[test]
fn overflowing_our_history_starts_a_flush_with_a_reset_header() {
    let mut n = PacketNotify::new(CLIENT_FIRST, SERVER_FIRST);
    let sent = send(&mut n, 1);
    // The client sends 300 packets without ever learning our acks (it acks our only packet
    // but none of our headers that ack its packets arrive).
    let mut seq = CLIENT_FIRST;
    for _ in 0..256 {
        receive(&mut n, &client_header(seq, sent[0] - 1, vec![0]));
        seq += 1;
    }
    assert!(!n.is_waiting_for_history_flush());
    let h = client_header(seq, sent[0] - 1, vec![0]);
    assert!(n.accepts(&h));
    n.on_received(&h);
    assert!(
        n.is_waiting_for_history_flush(),
        "history overflow not detected"
    );
    n.ack_received(); // ignored while flushing

    let reset = next_header(&mut n);
    assert_eq!(reset.history_word_count_code, RESET_HISTORY_CODE);
    assert_eq!(reset.history.len(), 8);
    assert_eq!(reset.acked_seq, seq, "acks the newest received sequence");
    // The history was clamped to the 256 packets after our ack point.
    assert_eq!(reset.acked_history_seq, CLIENT_FIRST - 1 + 256);

    // When the client acks the reset header's packet, the flush ends.
    let flushed = client_header(seq + 1, reset.seq, vec![1]);
    receive(&mut n, &flushed);
    assert!(!n.is_waiting_for_history_flush());
    assert_ne!(
        next_header(&mut n).history_word_count_code,
        RESET_HISTORY_CODE
    );
}

#[test]
fn sequences_wrap_around() {
    let mut n = PacketNotify::new(16383, 16382);
    let sent = send(&mut n, 3);
    assert_eq!(sent, vec![16382, 16383, 0]);
    let statuses = receive(&mut n, &client_header(16383, 0, vec![0b111]));
    assert_eq!(
        statuses,
        vec![
            DeliveryStatus::Delivered(16382),
            DeliveryStatus::Delivered(16383),
            DeliveryStatus::Delivered(0)
        ]
    );
    receive(&mut n, &client_header(0, 0, vec![1]));
    let h = next_header(&mut n);
    assert_eq!((h.seq, h.acked_seq, h.history.clone()), (1, 0, vec![0b11]));
}
