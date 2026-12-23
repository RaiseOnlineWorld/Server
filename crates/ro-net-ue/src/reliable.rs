//! Reliable bunch bookkeeping of one channel: the sender's list of unacknowledged reliable bunches
//! (`UChannel::OutRec`) and the reliable sequence numbers (`InReliable`, `OutReliable`).
//!
//! A reliable bunch carries its channel sequence modulo [`MAX_CHSEQUENCE`]; both sides keep the
//! full number and widen the wire value with `MakeRelative` (UnrealNetwork.h:36-43). The first
//! reliable bunch of a channel after the handshake is the connection's initial packet sequence
//! modulo [`MAX_CHSEQUENCE`] plus one (`UNetConnection::InitSequence`, NetConnection.cpp:796-822).
//!
//! The sender keeps every reliable bunch until its packet is acknowledged; a lost packet's
//! unacknowledged bunches are sent again unchanged (`UChannel::ReceivedNak`, DataChannel.cpp:1648).
//! Acknowledged bunches are released in sequence order only (`UChannel::ReceivedAcks`,
//! DataChannel.cpp:453-538).

use std::collections::VecDeque;

use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::packet::{MAX_CHSEQUENCE, RELIABLE_BUFFER};

use crate::bunch::{BunchId, WireBunch};
use crate::packet_id::PacketId;

/// Reliable sequence numbers per channel.
const CHSEQUENCE: i64 = MAX_CHSEQUENCE as i64;

/// Reliable bunches a channel may hold (sender: unacknowledged; receiver: queued out of order).
pub(crate) const RELIABLE_LIMIT: usize = RELIABLE_BUFFER as usize;

/// `MakeRelative(value, reference, MAX_CHSEQUENCE)`: the full sequence number nearest to
/// `reference` whose low bits are `value`.
pub fn make_relative(value: u32, reference: i64) -> i64 {
    let half = CHSEQUENCE / 2;
    let diff = ((i64::from(value) - reference + half) & (CHSEQUENCE - 1)) - half;
    reference + diff
}

/// The wire form of a full sequence number.
pub(crate) fn wire_sequence(seq: i64) -> u32 {
    // `rem_euclid` keeps the value in 0..MAX_CHSEQUENCE.
    u32::try_from(seq.rem_euclid(CHSEQUENCE)).unwrap_or(0)
}

/// One reliable bunch of the sender (`FOutBunch` in `OutRec`).
#[derive(Debug, Clone)]
pub(crate) struct OutRecord {
    /// Full channel sequence.
    pub(crate) seq: i64,
    /// The bunch as it is sent each time.
    pub(crate) bunch: WireBunch,
    /// The send call it came from.
    pub(crate) id: BunchId,
    /// Index of the export section in the payload's `exports`; `None` for data.
    pub(crate) section: Option<usize>,
    /// First and last piece of its send call.
    pub(crate) first_piece: bool,
    pub(crate) last_piece: bool,
    /// Sent at least once.
    pub(crate) sent_once: bool,
    /// Packet of the last transmission; `None` before the first.
    pub(crate) packet: Option<PacketId>,
    /// The packet that carried it was acknowledged (`ReceivedAck`).
    pub(crate) acked: bool,
    /// Waiting in the connection's transmit or resend queue.
    pub(crate) queued: bool,
}

/// The unacknowledged reliable bunches of one channel, in sequence order.
#[derive(Debug, Clone, Default)]
pub(crate) struct OutRec {
    records: VecDeque<OutRecord>,
}

/// What releasing acknowledged bunches found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Released {
    /// Nothing to clean up.
    Open,
    /// Our close bunch was acknowledged: the channel is done.
    Closed(EChannelCloseReason),
}

impl OutRec {
    /// Whether the bunch `bunch` and every reliable bunch before it were acknowledged: the client has
    /// processed them (reliable bunches are processed in their order). A bunch no longer held was.
    pub(crate) fn delivered(&self, bunch: BunchId) -> bool {
        let Some(last) = self.records.iter().rposition(|r| r.id == bunch) else {
            return true;
        };
        self.records
            .iter()
            .take(last.saturating_add(1))
            .all(|r| r.acked)
    }

    /// Bunches held (`NumOutRec`).
    pub(crate) fn len(&self) -> usize {
        self.records.len()
    }

    /// Adds a bunch at the end.
    pub(crate) fn push(&mut self, record: OutRecord) {
        self.records.push_back(record);
    }

    /// The bunch with sequence `seq`.
    pub(crate) fn get(&self, seq: i64) -> Option<&OutRecord> {
        let first = self.records.front()?.seq;
        let index = usize::try_from(seq.checked_sub(first)?).ok()?;
        self.records.get(index).filter(|r| r.seq == seq)
    }

    /// The bunch with sequence `seq`, mutable.
    pub(crate) fn get_mut(&mut self, seq: i64) -> Option<&mut OutRecord> {
        // Sequences increase along the list.
        let first = self.records.front()?.seq;
        let index = usize::try_from(seq.checked_sub(first)?).ok()?;
        self.records.get_mut(index).filter(|r| r.seq == seq)
    }

    /// `UNetConnection::ReceivedAck` for this channel, then `UChannel::ReceivedAcks`: marks the
    /// bunches of `packet` and releases acknowledged bunches from the front. A partial open is
    /// released only when all of its pieces are acknowledged.
    pub(crate) fn on_ack(&mut self, packet: PacketId) -> Released {
        for record in &mut self.records {
            if record.packet == Some(packet) {
                record.acked = true;
            }
        }
        let mut released = Released::Open;
        while let Some(front) = self.records.front() {
            if !front.acked {
                break;
            }
            let header = front.bunch.header();
            if header.open && header.partial && !self.open_pieces_acked() {
                break;
            }
            if header.close {
                released = Released::Closed(
                    header
                        .close_reason
                        .unwrap_or(EChannelCloseReason::Destroyed),
                );
            }
            self.records.pop_front();
        }
        released
    }

    /// Every piece of the partial open at the front is acknowledged.
    fn open_pieces_acked(&self) -> bool {
        for record in &self.records {
            if !record.acked {
                return false;
            }
            if record.bunch.header().partial_final {
                break;
            }
        }
        true
    }

    /// `UChannel::ReceivedNak`: the unacknowledged bunches `packet` carried, in sequence order,
    /// now marked queued for their resend.
    pub(crate) fn on_nak(&mut self, packet: PacketId) -> Vec<i64> {
        let mut resend = Vec::new();
        for record in &mut self.records {
            if record.packet == Some(packet) && !record.acked && !record.queued {
                record.queued = true;
                resend.push(record.seq);
            }
        }
        resend
    }
}
