//! Packet sequence numbers, acknowledgements and delivery notifications of a connection: a port of
//! the engine's `FNetPacketNotify` (Engine/Private/Net/NetPacketNotify.cpp, Public/Net/NetPacketNotify.h,
//! Public/Net/Util/SequenceHistory.h). Behaviour reference: prototype
//! `server/components/packet-notify.js` and `docs/pc-rpc-sequence.md` "iter-61" (K94 P12).
//!
//! Every connection packet starts with a header ([`PacketHeader`]) that carries the packet's own
//! sequence number, the newest sequence of the other side it acknowledges, and a delivery history:
//! bit `k` of the history (word `k / 32`, bit `k % 32`) is 1 when packet `acked_seq - k` arrived.
//! A sender that waits for a sequence history flush writes the reset code instead of a word count,
//! then all [`NOTIFY_HISTORY_WORDS`] words (fact `udp.packet.reset_history_words`, 8, not 16), and
//! its history then describes `acked_history_seq - k`.
//!
//! Receiving (the order of `UNetConnection::ReceivedPacket`):
//!
//! 1. [`PacketNotify::accepts`]: a packet that is not newer than the last one, or whose
//!    acknowledgement is impossible, is dropped whole.
//! 2. [`PacketNotify::on_received`]: delivery notifications for our own packets
//!    ([`DeliveryStatus`]), oldest first; lost packets' reliable bunches are resent by the caller.
//! 3. While [`PacketNotify::is_waiting_for_history_flush`] the packet's bunches are not processed.
//!    Otherwise the caller processes them and then calls [`PacketNotify::ack_received`] (or
//!    [`PacketNotify::nak_received`] when it rejected the packet).
//!
//! Sending: [`PacketNotify::write_header`] writes the header of the next packet and commits its
//! sequence number; [`PacketNotify::can_send`] says whether another packet fits the window.

use std::collections::VecDeque;

use ro_bitstream::BitWriter;
use ro_protocol::facts::{UDP_PACKET_RESET_HISTORY_WORDS, UDP_PACKET_SERVER_SENDS_FRAME_TIME};
use ro_protocol::packet::{
    HISTORY_WINDOW, MAX_PACKETID, NOTIFY_HISTORY_WORDS, PACKET_HEADER_RESET_HISTORY_CODE,
    PacketHeader, SEQUENCE_BITS,
};
use ro_protocol::{Dir, EncodeError};

use crate::{fact_usize, u32_to_u16};

/// Mask of a packet sequence number (`MAX_PACKETID - 1`).
const SEQ_MASK: u16 = (1u16 << SEQUENCE_BITS) - 1;
/// Half the sequence space: the largest distance two sequence numbers can be compared over.
const SEQ_HALF: u16 = 1u16 << (SEQUENCE_BITS - 1);
/// Words of the sequence history.
const WORDS: usize = NOTIFY_HISTORY_WORDS as usize;
/// Bits of one history word.
const BITS_PER_WORD: usize = u32::BITS as usize;
/// Packets the history covers.
const WINDOW: usize = HISTORY_WINDOW as usize;
/// History length as a sequence distance.
const WINDOW_I32: i32 = HISTORY_WINDOW as i32;
/// History length as a sequence step.
const WINDOW_SEQ: u16 = u32_to_u16(HISTORY_WINDOW);
/// The history-word-count code of a header whose sender waits for a sequence history flush
/// (catalog constant). Every other code is the word count minus one.
const RESET_HISTORY_CODE: u8 = PACKET_HEADER_RESET_HISTORY_CODE;
/// Most send records kept: one per sequence number. More can only accumulate when the other side
/// stops acknowledging; older records are then useless because their numbers repeat.
const MAX_ACK_RECORDS: usize = MAX_PACKETID as usize;

const _: () = assert!(MAX_PACKETID == 1 << SEQUENCE_BITS, "sequence space");
const _: () = assert!(
    WORDS * BITS_PER_WORD == WINDOW,
    "history words cover the window"
);
const _: () = assert!(
    fact_usize(UDP_PACKET_RESET_HISTORY_WORDS) == WORDS,
    "a reset header carries the full history (K94 P12)"
);
const _: () = assert!(
    (RESET_HISTORY_CODE as usize) >= WORDS,
    "the reset code is not a word count"
);
const _: () = assert!(
    !UDP_PACKET_SERVER_SENDS_FRAME_TIME,
    "write_header never answers a frame time request"
);

/// A packet sequence number with the engine's wrapping comparison (`TSequenceNumber<14>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seq(u16);

impl Seq {
    fn new(value: u16) -> Self {
        Self(value & SEQ_MASK)
    }

    fn add(self, n: u16) -> Self {
        Self::new(self.0.wrapping_add(n))
    }

    fn sub(self, n: u16) -> Self {
        Self::new(self.0.wrapping_sub(n))
    }

    /// `self - other` as a signed distance in `-SEQ_HALF..SEQ_HALF` (`TSequenceNumber::Diff`).
    fn diff(self, other: Self) -> i32 {
        let d = i32::from(self.0.wrapping_sub(other.0) & SEQ_MASK);
        if d >= i32::from(SEQ_HALF) {
            d - i32::from(SEQ_MASK) - 1
        } else {
            d
        }
    }

    /// `self > other` within half the sequence space.
    fn gt(self, other: Self) -> bool {
        self != other && (self.0.wrapping_sub(other.0) & SEQ_MASK) < SEQ_HALF
    }

    /// `self >= other` within half the sequence space.
    fn ge(self, other: Self) -> bool {
        (self.0.wrapping_sub(other.0) & SEQ_MASK) < SEQ_HALF
    }
}

/// What the other side did with one of our packets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryStatus {
    /// The packet with this sequence number arrived and was accepted.
    Delivered(u16),
    /// The packet with this sequence number was lost or rejected: resend its reliable bunches.
    Lost(u16),
}

/// One sent packet: its sequence number and the newest incoming sequence it acknowledged
/// (`FSentAckData`).
#[derive(Debug, Clone, Copy)]
struct SentAck {
    out_seq: Seq,
    in_ack_seq: Seq,
}

/// The sequence and acknowledgement state of one connection (`FNetPacketNotify`).
#[derive(Debug, Clone)]
pub struct PacketNotify {
    /// Per sent packet, the incoming sequence it acknowledged (`AckRecord`).
    ack_record: VecDeque<SentAck>,
    /// Delivery history of incoming packets; bit 0 of word 0 is the newest (`InSeqHistory`).
    history: [u32; WORDS],
    /// Last sequence received from the other side (`InSeq`).
    in_seq: Seq,
    /// Last received sequence we acknowledged or rejected (`InAckSeq`).
    in_ack_seq: Seq,
    /// Last acknowledged sequence the other side knows we acknowledged (`InAckSeqAck`).
    in_ack_seq_ack: Seq,
    /// Our packet whose acknowledgement ends a sequence history flush (`WaitingForFlushSeqAck`).
    waiting_for_flush_seq_ack: Seq,
    /// Sequence number of the next packet we send (`OutSeq`).
    out_seq: Seq,
    /// Newest of our packets the other side acknowledged (`OutAckSeq`).
    out_ack_seq: Seq,
    /// Newest `acked_history_seq` received: the other side's `InAckSeqAck` once it reads our next
    /// packet, which acknowledges the packet that carried it. Only moves forward.
    peer_in_ack_seq_ack: Seq,
    /// `acked_seq` of the last header we wrote.
    last_written_acked_seq: Seq,
}

impl PacketNotify {
    /// The state after the handshake (`UNetConnection::InitSequence`, `FNetPacketNotify::Init`):
    /// `first_in_seq` is the sequence of the first packet the other side sends, `first_out_seq` the
    /// sequence of our first packet. On the server these are the client and the server sequence of
    /// the handshake cookie ([`crate::initial_sequences`]).
    pub fn new(first_in_seq: u16, first_out_seq: u16) -> Self {
        let initial_in = Seq::new(first_in_seq).sub(1);
        let out_seq = Seq::new(first_out_seq);
        let out_ack_seq = out_seq.sub(1);
        Self {
            ack_record: VecDeque::new(),
            history: [0; WORDS],
            in_seq: initial_in,
            in_ack_seq: initial_in,
            in_ack_seq_ack: initial_in,
            waiting_for_flush_seq_ack: out_ack_seq,
            out_seq,
            out_ack_seq,
            // The other side starts with InAckSeqAck = our first sequence minus one.
            peer_in_ack_seq_ack: out_ack_seq,
            last_written_acked_seq: initial_in,
        }
    }

    /// Sequence number of the next packet we send.
    pub fn out_seq(&self) -> u16 {
        self.out_seq.0
    }

    /// Newest of our packets the other side acknowledged.
    pub fn out_ack_seq(&self) -> u16 {
        self.out_ack_seq.0
    }

    /// Last sequence received from the other side.
    pub fn in_seq(&self) -> u16 {
        self.in_seq.0
    }

    /// `true` while we wait for the other side to acknowledge our history reset; incoming packets
    /// are then not processed.
    pub fn is_waiting_for_history_flush(&self) -> bool {
        self.waiting_for_flush_seq_ack.gt(self.out_ack_seq)
    }

    /// `true` if another packet can be sent: fewer than [`HISTORY_WINDOW`] of our packets are
    /// unacknowledged (`!FNetPacketNotify::IsSequenceWindowFull()`), and either the packet fits
    /// the other side's sequence history or it carries an acknowledgement newer than our last
    /// header's.
    ///
    /// The receiver drops a packet more than [`HISTORY_WINDOW`] past the newest acknowledgement it
    /// knows we received (`WillSequenceFitInSequenceHistory`): its `acked_history_seq`, which our
    /// next packet confirms. For a normal header that point equals its `acked_seq`, so the check
    /// equals the window above; while the other side waits for a history flush its point stays
    /// behind (prototype `docs/pc-rpc-sequence.md` "iter-61": a 364-packet burst overflowed the
    /// client's history and lost 110 packets). A packet with a new acknowledgement is never held
    /// back: it is the one that ends the other side's flush, after which its point moves on.
    pub fn can_send(&self) -> bool {
        let in_flight = usize::from(self.out_seq.0.wrapping_sub(self.out_ack_seq.0) & SEQ_MASK);
        let peer_distance = self.out_seq.diff(self.peer_in_ack_seq_ack);
        let fits_peer = (0..=WINDOW_I32).contains(&peer_distance);
        let carries_new_ack = self.next_acked_seq().gt(self.last_written_acked_seq);
        in_flight <= WINDOW && (fits_peer || carries_new_ack)
    }

    /// The `acked_seq` our next header carries (`InSeq` while we wait for a history flush).
    fn next_acked_seq(&self) -> Seq {
        if self.is_waiting_for_history_flush() {
            self.in_seq
        } else {
            self.in_ack_seq
        }
    }

    /// `true` if `header` is newer than the last received packet and acknowledges a packet we
    /// sent (`GetSequenceDelta > 0`). Other packets are dropped whole.
    ///
    /// A header whose `acked_history_seq` is newer than its `acked_seq` is refused: the sender's
    /// history point (`InAckSeq`) can never pass the newest packet it received (`InSeq`,
    /// NetPacketNotify.cpp WriteHeader). Such a reset header would report packets after
    /// `acked_seq`, even unsent ones (the engine records it as the fault
    /// `AckSequenceMismatch`, NetConnection.cpp:3415-3431). It is logged; the caller drops it as a
    /// bad packet and counts it (P9-593: the engine's fault recovery closes only on a sustained rate).
    pub fn accepts(&self, header: &PacketHeader) -> bool {
        if Self::history_after_ack(header) {
            tracing::warn!(
                seq = header.seq,
                acked_seq = header.acked_seq,
                acked_history_seq = header.acked_history_seq,
                "packet notify: acked_history_seq after acked_seq, packet refused"
            );
            return false;
        }
        self.sequence_delta(header) > 0
    }

    /// `true` if [`PacketNotify::accepts`] refuses `header` as a protocol violation rather than as
    /// an old or duplicate packet: its `acked_history_seq` is newer than its `acked_seq`. The
    /// connection drops it as a bad packet (`AckSequenceMismatch`, counted, P9-593).
    pub fn is_violation(header: &PacketHeader) -> bool {
        Self::history_after_ack(header)
    }

    /// `true` if the header's history point is newer than its acknowledgement (never written by
    /// a correct sender).
    fn history_after_ack(header: &PacketHeader) -> bool {
        !Seq::new(header.acked_seq).ge(Seq::new(header.acked_history_seq))
    }

    fn sequence_delta(&self, header: &PacketHeader) -> i32 {
        let seq = Seq::new(header.seq);
        let acked = Seq::new(header.acked_seq);
        if Self::history_after_ack(header) {
            return 0;
        }
        if seq.gt(self.in_seq) && acked.ge(self.out_ack_seq) && self.out_seq.gt(acked) {
            seq.diff(self.in_seq)
        } else {
            0
        }
    }

    /// Takes in the header of a received packet (`FNetPacketNotify::Update`) and returns the
    /// delivery status of every one of our packets it newly acknowledges, oldest first. A header
    /// that [`PacketNotify::accepts`] rejects changes nothing and yields nothing.
    pub fn on_received(&mut self, header: &PacketHeader) -> Vec<DeliveryStatus> {
        let mut statuses = Vec::new();
        if self.sequence_delta(header) <= 0 {
            return statuses;
        }
        self.process_received_acks(header, &mut statuses);
        self.internal_update(header);
        let peer = Seq::new(header.acked_history_seq);
        if peer.gt(self.peer_in_ack_seq_ack) {
            self.peer_in_ack_seq_ack = peer;
        }
        statuses
    }

    /// Marks the last received packet as accepted (`AckSeq`). Does nothing while we wait for a
    /// sequence history flush: such packets are neither processed nor acknowledged.
    pub fn ack_received(&mut self) {
        if !self.is_waiting_for_history_flush() {
            self.ack_seq(self.in_seq, true);
        }
    }

    /// Marks the last received packet as rejected (`NakSeq`): the other side learns it as lost.
    /// Does nothing while we wait for a sequence history flush.
    pub fn nak_received(&mut self) {
        if !self.is_waiting_for_history_flush() {
            self.ack_seq(self.in_seq, false);
        }
    }

    /// Writes the header of the next packet (`WriteHeader`, then `CommitAndIncrementOutSeq`) and
    /// returns its sequence number. `jitter_clock_ms` is the packet info of the first packet of a
    /// frame (`None` for the others). The server never sends its frame time (fact
    /// `udp.packet.server_sends_frame_time`). On error nothing is written and nothing committed.
    ///
    /// # Errors
    /// [`EncodeError::OutOfRange`] when `jitter_clock_ms` is 1024 or more.
    pub fn write_header(
        &mut self,
        w: &mut BitWriter,
        jitter_clock_ms: Option<u32>,
    ) -> Result<u16, EncodeError> {
        let waiting = self.is_waiting_for_history_flush();
        let acked_seq = self.next_acked_seq();
        let words = if waiting {
            WORDS
        } else {
            self.current_history_len()
                .div_ceil(BITS_PER_WORD)
                .clamp(1, WORDS)
        };
        let history_word_count_code = if waiting {
            RESET_HISTORY_CODE
        } else {
            // `words` is 1..=WORDS, so the code is 0..WORDS.
            u8::try_from(words.saturating_sub(1)).unwrap_or(RESET_HISTORY_CODE)
        };
        let header = PacketHeader {
            history_word_count_code,
            acked_seq: acked_seq.0,
            seq: self.out_seq.0,
            history: self.history.iter().copied().take(words).collect(),
            acked_history_seq: self.in_ack_seq.0,
            has_packet_info: jitter_clock_ms.is_some(),
            jitter_clock_ms,
            has_server_frame_time: false,
            server_frame_time_ms: None,
        };
        header.encode(Dir::S2C, w)?;
        let seq = self.out_seq;
        self.ack_record.push_back(SentAck {
            out_seq: seq,
            in_ack_seq: self.in_ack_seq,
        });
        if self.ack_record.len() > MAX_ACK_RECORDS {
            self.ack_record.pop_front();
        }
        self.out_seq = seq.add(1);
        self.last_written_acked_seq = acked_seq;
        Ok(seq.0)
    }

    /// History bits our next header must carry (`GetCurrentSequenceHistoryLength`).
    fn current_history_len(&self) -> usize {
        if self.in_ack_seq.ge(self.in_ack_seq_ack) {
            usize::try_from(self.in_ack_seq.diff(self.in_ack_seq_ack))
                .unwrap_or(0)
                .min(WINDOW)
        } else {
            WINDOW
        }
    }

    fn is_delivered(history: &[u32], index: usize) -> bool {
        history
            .get(index / BITS_PER_WORD)
            .is_some_and(|word| (word >> (index % BITS_PER_WORD)) & 1 == 1)
    }

    /// `TSequenceHistory::AddDeliveryStatus`: shifts the history by one, newest in bit 0.
    fn add_delivery_status(&mut self, delivered: bool) {
        let mut carry = u32::from(delivered);
        for word in &mut self.history {
            let old = carry;
            carry = *word >> (u32::BITS - 1);
            *word = (*word << 1) | old;
        }
    }

    fn has_unacknowledged_acks(&self) -> bool {
        (0..self.current_history_len()).any(|i| Self::is_delivered(&self.history, i))
    }

    /// `FNetPacketNotify::AckSeq`: every sequence up to `acked` enters the history; only `acked`
    /// itself with `is_ack`.
    fn ack_seq(&mut self, acked: Seq, is_ack: bool) {
        while acked.gt(self.in_ack_seq) {
            self.in_ack_seq = self.in_ack_seq.add(1);
            let report = self.in_ack_seq == acked && is_ack;
            self.add_delivery_status(report);
        }
    }

    /// `FNetPacketNotify::UpdateInAckSeqAck`.
    fn update_in_ack_seq_ack(&mut self, ack_count: i32, acked: Seq) -> Seq {
        let count = usize::try_from(ack_count).unwrap_or(0);
        if count >= 1 && count <= self.ack_record.len() {
            self.ack_record.drain(..count - 1);
            if let Some(data) = self.ack_record.pop_front()
                && data.out_seq == acked
            {
                return data.in_ack_seq;
            }
        }
        // The engine treats this as impossible (ensureMsgf) and assumes the worst.
        tracing::warn!(
            acked_seq = acked.0,
            "packet notify: no send record for an acknowledged packet"
        );
        acked.sub(WINDOW_SEQ)
    }

    /// `FNetPacketNotify::ProcessReceivedAcks`.
    fn process_received_acks(&mut self, header: &PacketHeader, out: &mut Vec<DeliveryStatus>) {
        let acked = Seq::new(header.acked_seq);
        if !acked.gt(self.out_ack_seq) {
            return;
        }
        let mut ack_count = acked.diff(self.out_ack_seq);
        let new_in_ack_seq_ack = self.update_in_ack_seq_ack(ack_count, acked);
        if new_in_ack_seq_ack.gt(self.in_ack_seq_ack) {
            self.in_ack_seq_ack = new_in_ack_seq_ack;
        }

        let mut current = self.out_ack_seq.add(1);
        let words = header.history.len().min(WORDS);
        let history_bits = i32::try_from(words * BITS_PER_WORD).unwrap_or(0);
        let history = &header.history;
        let mut emit = |delivered: bool, current: &mut Seq| {
            out.push(if delivered {
                DeliveryStatus::Delivered(current.0)
            } else {
                DeliveryStatus::Lost(current.0)
            });
            *current = current.add(1);
        };

        if header.history_word_count_code == RESET_HISTORY_CODE {
            // The sender flushes its history: the history describes acked_history_seq - k, and
            // everything after acked_history_seq up to acked_seq was discarded.
            let acked_history = Seq::new(header.acked_history_seq);
            if acked_history.gt(self.out_ack_seq) {
                let mut in_history = acked_history.diff(self.out_ack_seq);
                while in_history > history_bits {
                    in_history -= 1;
                    ack_count -= 1;
                    emit(false, &mut current);
                }
                while in_history > 0 {
                    in_history -= 1;
                    ack_count -= 1;
                    let index = usize::try_from(in_history).unwrap_or(usize::MAX);
                    emit(Self::is_delivered(history, index), &mut current);
                }
            }
            while ack_count > 0 {
                ack_count -= 1;
                emit(false, &mut current);
            }
        } else {
            while ack_count > history_bits {
                ack_count -= 1;
                emit(false, &mut current);
            }
            while ack_count > 0 {
                ack_count -= 1;
                let index = usize::try_from(ack_count).unwrap_or(usize::MAX);
                emit(Self::is_delivered(history, index), &mut current);
            }
        }

        if self.is_waiting_for_history_flush() && acked.ge(self.waiting_for_flush_seq_ack) {
            self.history = [0; WORDS];
            self.waiting_for_flush_seq_ack = acked;
        }
        self.out_ack_seq = acked;
        if self.out_ack_seq.gt(self.waiting_for_flush_seq_ack) {
            self.waiting_for_flush_seq_ack = self.out_ack_seq;
        }
    }

    /// `FNetPacketNotify::InternalUpdate`: starts a history flush when the packet does not fit our
    /// history and the history still holds acknowledgements the other side has not seen.
    fn internal_update(&mut self, header: &PacketHeader) {
        let seq = Seq::new(header.seq);
        let fits = seq.ge(self.in_ack_seq_ack) && seq.diff(self.in_ack_seq_ack) <= WINDOW_I32;
        if !fits && !self.is_waiting_for_history_flush() {
            if self.has_unacknowledged_acks() {
                // SetWaitForSequenceHistoryFlush: headers are written and committed in one step,
                // so the flush ends with the acknowledgement of our next packet.
                self.waiting_for_flush_seq_ack = self.out_seq;
                tracing::debug!(
                    seq = seq.0,
                    "packet notify: sequence history full, waiting for a flush"
                );
                let clamped = self.in_ack_seq_ack.add(WINDOW_SEQ);
                if clamped.ge(self.in_ack_seq) {
                    self.in_seq = clamped;
                    self.ack_seq(clamped, false);
                }
            } else {
                // No acknowledgement in the history: it can be reset safely.
                self.in_ack_seq_ack = seq.sub(1);
                self.history = [0; WORDS];
            }
        }
        self.in_seq = seq;
    }
}
