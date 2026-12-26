//! One channel of a connection (`UChannel`): open state, the sender's reliable list and the
//! receiver's reliable ordering and partial bunch reassembly.
//!
//! Receiving follows `UChannel::ReceivedRawBunch`, `ReceivedNextBunch` and
//! `ReceivedSequencedBunch` (DataChannel.cpp:569-1085):
//!
//! - a reliable bunch whose sequence is not the next one waits in a queue sorted by sequence until
//!   the gap is filled; a queue of [`RELIABLE_BUFFER`](ro_protocol::packet::RELIABLE_BUFFER)
//!   bunches closes the connection;
//! - partial bunches are joined in sequence order; a reliable partial bunch never replaces an
//!   unfinished reliable one; every piece but the last is whole bytes; the joined bunch is at most
//!   [`MAX_BUNCH_BYTES`] bytes;
//! - a channel the other side opened processes nothing before its open bunch.

use std::collections::BTreeMap;

use ro_protocol::enums::EChannelCloseReason;

use crate::bunch::{Bits, ChannelKind, MAX_BUNCH_BYTES};
use crate::conn::ConnError;
use crate::refusal::{RefusalCounter, RefusedBunch};
use crate::reliable::{OutRec, RELIABLE_LIMIT};

/// Bits per byte.
const BYTE_BITS: usize = u8::BITS as usize;

/// A received bunch with its full sequence (`FInBunch`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InBunch {
    /// Full channel sequence of a reliable bunch; the packet id of an unreliable partial bunch;
    /// 0 otherwise (NetConnection.cpp:3744-3766).
    pub(crate) seq: i64,
    pub(crate) reliable: bool,
    pub(crate) open: bool,
    pub(crate) close: bool,
    pub(crate) close_reason: Option<EChannelCloseReason>,
    pub(crate) partial: bool,
    pub(crate) partial_initial: bool,
    pub(crate) partial_custom_exports_final: bool,
    pub(crate) partial_final: bool,
    pub(crate) has_must_be_mapped_guids: bool,
    pub(crate) data: Bits,
}

impl InBunch {
    /// The memory the bunch takes while it waits: an empty one is not free.
    fn cost(&self) -> usize {
        size_of::<Self>().saturating_add(self.data.as_bytes().len())
    }
}

/// A whole bunch the channel hands to its owner (`ReceivedBunch`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Complete {
    pub(crate) has_must_be_mapped_guids: bool,
    pub(crate) data: Bits,
}

/// Why a channel refused a bunch; each closes the connection (`ENetCloseResult`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChannelError {
    /// More than `RELIABLE_BUFFER` reliable bunches queued out of order (`MaxReliableExceeded`).
    #[error("too many reliable bunches queued out of order")]
    MaxReliableExceeded,
    /// A reliable initial partial bunch while a reliable partial bunch is unfinished
    /// (`PartialInitialReliableDestroy`).
    #[error("reliable partial bunch replaces an unfinished reliable partial bunch")]
    PartialInitialReliableDestroy,
    /// An initial partial bunch that is not whole bytes (`PartialInitialNonByteAligned`).
    #[error("initial partial bunch is not byte aligned")]
    PartialInitialNonByteAligned,
    /// A middle partial bunch that is not whole bytes (`PartialNonByteAligned`).
    #[error("partial bunch is not byte aligned")]
    PartialNonByteAligned,
    /// A reliable partial bunch out of sequence while a reliable partial bunch is unfinished
    /// (`PartialMergeReliableDestroy`).
    #[error("reliable partial bunch out of sequence")]
    PartialMergeReliableDestroy,
    /// The joined partial bunch exceeds `MAX_CONSTRUCTED_PARTIAL_BUNCH_BYTES` (`PartialTooLarge`).
    #[error("partial bunch exceeds the size limit")]
    PartialTooLarge,
    /// Custom exports from the client: only the server sends them (`ReceiveCustomExportsBunch`).
    #[error("partial custom exports from the client")]
    CustomExports,
    /// An open bunch on a channel that is already open (`AlreadyOpen`).
    #[error("channel is already open")]
    AlreadyOpen,
    /// A reliable bunch before the channel's open bunch (`ReliableBeforeOpen`).
    #[error("reliable bunch before the channel was open")]
    ReliableBeforeOpen,
}

/// One channel.
#[derive(Debug, Clone)]
pub(crate) struct Channel {
    pub(crate) kind: ChannelKind,
    /// We opened it (`OpenedLocally`).
    pub(crate) opened_locally: bool,
    /// Our open bunch has been made: replication is no longer initial (`OpenPacketId` set).
    pub(crate) open_sent: bool,
    /// The other side's open bunch arrived (`OpenAcked` of a channel it opened).
    pub(crate) open_received: bool,
    /// We sent our close bunch (`Closing`): received data is dropped, nothing more is sent.
    pub(crate) closing: bool,
    /// An unreliable bunch of this channel was made reliable for its size: property replication
    /// waits until every reliable bunch is acknowledged (`bPausedUntilReliableACK`).
    pub(crate) paused_until_reliable_ack: bool,
    /// Our unacknowledged reliable bunches.
    pub(crate) out: OutRec,
    /// Reliable bunches received ahead of a gap, by full sequence (`InRec`).
    in_queue: BTreeMap<i64, InBunch>,
    /// The memory of `in_queue` ([`InBunch::cost`]).
    queued_bytes: usize,
    /// The partial bunch being joined (`InPartialBunch`); kept with `partial_final` set after it
    /// completed, as the engine does.
    in_partial: Option<InBunch>,
}

impl Channel {
    /// A channel we open.
    pub(crate) fn local(kind: ChannelKind) -> Self {
        Self::new(kind, true)
    }

    /// A channel the other side opens with its first bunch.
    pub(crate) fn remote(kind: ChannelKind) -> Self {
        Self::new(kind, false)
    }

    fn new(kind: ChannelKind, opened_locally: bool) -> Self {
        Self {
            kind,
            opened_locally,
            open_sent: false,
            open_received: false,
            closing: false,
            paused_until_reliable_ack: false,
            out: OutRec::default(),
            in_queue: BTreeMap::new(),
            queued_bytes: 0,
            in_partial: None,
        }
    }

    /// The memory of what the channel received and could not hand on yet: the bunches behind a gap and
    /// the partial bunch being joined.
    pub(crate) fn buffered_bytes(&self) -> usize {
        let partial = self.in_partial.as_ref().map_or(0, InBunch::cost);
        self.queued_bytes.saturating_add(partial)
    }

    /// `UChannel::ReceivedRawBunch`. `in_reliable` is the channel's last processed reliable
    /// sequence. Whole bunches are appended to `out`. Returns `true` when the bunch closed the
    /// channel; the caller then removes it. A bunch dropped without an error is counted in `refusals`.
    pub(crate) fn received_raw(
        &mut self,
        bunch: InBunch,
        in_reliable: &mut i64,
        skip_ack: &mut bool,
        out: &mut Vec<Complete>,
        refusals: &RefusalCounter,
    ) -> Result<bool, ChannelError> {
        if bunch.reliable && bunch.seq != in_reliable.saturating_add(1) {
            // A bunch after a gap waits (the caller dropped older and duplicate ones).
            if bunch.partial_custom_exports_final {
                *skip_ack = true;
            }
            if self.in_queue.contains_key(&bunch.seq) {
                return Ok(false);
            }
            self.queued_bytes = self.queued_bytes.saturating_add(bunch.cost());
            self.in_queue.insert(bunch.seq, bunch);
            if self.in_queue.len() >= RELIABLE_LIMIT {
                return Err(ChannelError::MaxReliableExceeded);
            }
            return Ok(false);
        }
        if self.received_next(bunch, in_reliable, skip_ack, out, refusals)? {
            return Ok(true);
        }
        // Release the bunches the gap held back.
        while let Some(entry) = self.in_queue.first_entry() {
            if *entry.key() != in_reliable.saturating_add(1) {
                break;
            }
            let queued = entry.remove();
            self.queued_bytes = self.queued_bytes.saturating_sub(queued.cost());
            let mut local_skip = false;
            let closed = self.received_next(queued, in_reliable, &mut local_skip, out, refusals)?;
            if local_skip {
                tracing::warn!("queued reliable bunch asked to skip the ack of an acked packet");
            }
            if closed {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// `UChannel::ReceivedNextBunch`: the bunch is in order; joins partial bunches.
    fn received_next(
        &mut self,
        bunch: InBunch,
        in_reliable: &mut i64,
        skip_ack: &mut bool,
        out: &mut Vec<Complete>,
        refusals: &RefusalCounter,
    ) -> Result<bool, ChannelError> {
        if bunch.reliable {
            *in_reliable = bunch.seq;
        }
        let handle = if bunch.partial {
            if bunch.partial_custom_exports_final {
                return Err(ChannelError::CustomExports);
            }
            let Some(handle) = self.join_partial(bunch, skip_ack, refusals)? else {
                return Ok(false);
            };
            handle
        } else {
            bunch
        };

        if handle.open {
            if self.opened_locally || self.open_received {
                return Err(ChannelError::AlreadyOpen);
            }
            self.open_received = true;
        }
        if !self.opened_locally && !self.open_received {
            if handle.reliable {
                return Err(ChannelError::ReliableBeforeOpen);
            }
            // Not processed, so not acknowledged.
            *skip_ack = true;
            refusals.count(RefusedBunch::BeforeOpen);
            return Ok(false);
        }
        Ok(self.received_sequenced(handle, out))
    }

    /// The partial part of `ReceivedNextBunch`: the joined bunch once its last piece arrived.
    fn join_partial(
        &mut self,
        bunch: InBunch,
        skip_ack: &mut bool,
        refusals: &RefusalCounter,
    ) -> Result<Option<InBunch>, ChannelError> {
        let mut handle = None;
        if bunch.partial_initial {
            if let Some(current) = &self.in_partial
                && !current.partial_final
                && current.reliable
            {
                if bunch.reliable {
                    return Err(ChannelError::PartialInitialReliableDestroy);
                }
                *skip_ack = true;
                refusals.count(RefusedBunch::PartialOutOfOrder);
                return Ok(None);
            }
            if !bunch.data.is_empty() && !bunch.data.len().is_multiple_of(BYTE_BITS) {
                return Err(ChannelError::PartialInitialNonByteAligned);
            }
            self.in_partial = Some(bunch);
        } else {
            let joins = self.in_partial.as_ref().is_some_and(|current| {
                let next = bunch.seq == current.seq.saturating_add(1);
                let in_sequence = if current.reliable {
                    next
                } else {
                    // Unreliable pieces carry the packet id; one packet may hold several.
                    next || bunch.seq == current.seq
                };
                !current.partial_final && in_sequence && current.reliable == bunch.reliable
            });
            match self.in_partial.as_mut() {
                Some(current) if joins => {
                    current.data.append(&bunch.data);
                    if !bunch.partial_final && !bunch.data.len().is_multiple_of(BYTE_BITS) {
                        return Err(ChannelError::PartialNonByteAligned);
                    }
                    current.seq = bunch.seq;
                    if bunch.partial_final {
                        current.partial_final = true;
                        current.close = bunch.close;
                        current.close_reason = bunch.close_reason;
                        current.has_must_be_mapped_guids = bunch.has_must_be_mapped_guids;
                        if !too_large(&current.data) {
                            handle = Some(InBunch {
                                data: std::mem::take(&mut current.data),
                                ..current.clone()
                            });
                        }
                    }
                }
                current => {
                    // Not the next piece: the bunch is not processed.
                    *skip_ack = true;
                    if let Some(current) = current
                        && current.reliable
                    {
                        if bunch.reliable {
                            return Err(ChannelError::PartialMergeReliableDestroy);
                        }
                        refusals.count(RefusedBunch::PartialOutOfOrder);
                        return Ok(None);
                    }
                    refusals.count(RefusedBunch::PartialOutOfOrder);
                    self.in_partial = None;
                }
            }
        }
        if self.in_partial.as_ref().is_some_and(|p| too_large(&p.data)) {
            return Err(ChannelError::PartialTooLarge);
        }
        Ok(handle)
    }

    /// `UChannel::ReceivedSequencedBunch`: hands the bunch on; `true` when it closes the channel.
    fn received_sequenced(&mut self, handle: InBunch, out: &mut Vec<Complete>) -> bool {
        if !self.closing {
            out.push(Complete {
                has_must_be_mapped_guids: handle.has_must_be_mapped_guids,
                data: handle.data,
            });
        }
        handle.close
    }
}

/// The joined bunch is larger than the engine accepts (`IsBunchTooLarge`).
fn too_large(data: &Bits) -> bool {
    data.len().div_ceil(BYTE_BITS) > MAX_BUNCH_BYTES
}

impl From<ChannelError> for ConnError {
    fn from(e: ChannelError) -> Self {
        Self::Channel(e)
    }
}
