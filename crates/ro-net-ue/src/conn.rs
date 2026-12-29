//! One client connection after the handshake (`UNetConnection` with its channels): reads the
//! client's packets into control messages and actor bunches, and packs the server's bunches into
//! paced datagrams.
//!
//! Receiving follows `UNetConnection::ReceivedPacket` and `DispatchPacket`
//! (NetConnection.cpp:3247-4200): packet notify first (`accepts` → `on_received` → delivery
//! notifications, which resend lost reliable bunches), nothing more while the packet notify waits
//! for a history flush, then the bunches, then the packet's ack (or NAK when a bunch could not be
//! processed).
//!
//! Sending differs from the engine in one point, Review Focus 1: the engine writes a bunch into a
//! packet at once, we queue it and [`UeConnection::poll_transmit`] packs the queue into packets
//! only while the packet notify window has room ([`PacketNotify::can_send`]). The client then
//! never sees more unacknowledged packets than its sequence history covers (prototype
//! `docs/pc-rpc-sequence.md` "iter-61": a 364-packet join burst overflowed it). Lost reliable bunches
//! are queued again in front of new ones, in sequence order; unreliable bunches that did not fit
//! the window by the end of a `poll_transmit` are dropped. A packet never exceeds
//! [`MAX_CONNECTION_PACKET_BITS`] and ends in its termination bits ([`finish_packet`]).
//!
//! Not modelled: the engine's static Voice and DataStream channels (indices 1 and 2; actor
//! channels start at 3). A client bunch on them is acknowledged and discarded with a `debug` log;
//! a Rise client never uses them (Task 30 review M-9, kept).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::facts::{UDP_PACKET_KEEP_ALIVE_MS, UDP_PACKET_SERVER_SESSION_ID};
use ro_protocol::nmt::NmtMessage;
use ro_protocol::packet::{
    BunchHeader, FIRST_ACTOR_CHANNEL_INDEX, JITTER_CLOCK_IGNORED_MS, JITTER_CLOCK_PRECISION_MS,
    MAX_CHANNELS, MAX_PACKETID, MAX_QUEUED_CONTROL_MESSAGES, PARTIAL_BUNCH_RELIABLE_THRESHOLD,
    SEQUENCE_BITS, StatelessHeader,
};
use ro_protocol::{Dir, EncodeError};

use crate::bunch::{
    Bits, BunchError, BunchId, BunchPayload, ChannelIndex, ChannelKind, MAX_SINGLE_BUNCH,
    SplitError, WireBunch, split,
};
use crate::channel::{Channel, ChannelError, Complete, InBunch};
use crate::fault::BadPackets;
use crate::handshake::InitialSequences;
use crate::nmt::{NmtError, decode_nmt, encode_nmt};
use crate::notify::{DeliveryStatus, PacketNotify};
use crate::packet::{
    Datagram, MAX_CONNECTION_PACKET_BITS, PacketError, finish_packet, read_datagram,
};
use crate::packet_id::{PacketId, PacketIdRange};
use crate::refusal::{BunchRefusals, RefusalCounter, RefusedBunch};
use crate::reliable::{OutRecord, RELIABLE_LIMIT, Released, make_relative, wire_sequence};
use crate::{fact_u8, fact_usize};

/// Session id of every server packet (fact `udp.packet.server_session_id`).
const SESSION_ID: u8 = fact_u8(UDP_PACKET_SERVER_SESSION_ID);
/// Idle time after which an empty packet is sent (fact `udp.packet.keep_alive_ms`).
const KEEP_ALIVE: Duration = Duration::from_millis(fact_usize(UDP_PACKET_KEEP_ALIVE_MS) as u64);
/// Mask of a packet sequence number.
const SEQ_MASK: u16 = (1u16 << SEQUENCE_BITS) - 1;
/// Packet sequence numbers.
const SEQ_COUNT: i64 = MAX_PACKETID as i64;
/// Bunches split into this many pieces or more are sent reliable.
const RELIABLE_THRESHOLD: usize = PARTIAL_BUNCH_RELIABLE_THRESHOLD as usize;
/// Most packets waiting for their delivery notification: one per sequence number.
const MAX_SENT_RECORDS: usize = MAX_PACKETID as usize;
/// Most control messages held back while the control channel's reliable list is full.
const MAX_CONTROL_QUEUE: usize = MAX_QUEUED_CONTROL_MESSAGES as usize;

/// Most control messages one bunch of the client may carry. The engine has no such bound; a joined bunch
/// of 64 KiB could hold 65,536 of one byte, all read before the first is looked at. The most captured is
/// 1; a client that reports failed channels may send many at once. 512, guessed.
const MAX_MESSAGES_PER_BUNCH: usize = 512;
/// Most memory the received bunches of one connection may take while they wait for a gap to close or
/// for their last piece ([`UeConnection::set_receive_limit`]). The engine has no such bound: each
/// channel alone may hold 510 bunches and a 64 KiB partial bunch (G-P8-10). 4 MiB, guessed; the
/// captured join needs under 64 KiB even when every bunch of it waits (`tests/bunch_golden.rs`).
pub const DEFAULT_RECEIVE_LIMIT: usize = 4 * 1024 * 1024;

const _: () = assert!(
    MAX_SINGLE_BUNCH < MAX_CONNECTION_PACKET_BITS,
    "a largest bunch fits an empty packet"
);

/// Why the connection must close. Every variant is a protocol violation of the client or an
/// overflow the engine also closes on (`ENetCloseResult`); none is a panic (R-PROTO-7).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConnError {
    /// The datagram is malformed (framing, packet header).
    #[error("packet: {0}")]
    Packet(#[from] PacketError),
    /// The packet's acknowledgement contradicts our sent packets (`AckSequenceMismatch`).
    #[error("acknowledgement does not match the sent packets")]
    AckSequenceMismatch,
    /// A bunch is malformed (`BunchHeaderOverflow`, `BunchDataOverflow`).
    #[error("bunch: {0}")]
    Bunch(#[from] BunchError),
    /// A channel index at or above the channel count (`BunchBadChannelIndex`).
    #[error("channel index {0} out of range")]
    BadChannelIndex(u32),
    /// The client sent package map exports (`BunchServerPackageMapExports`).
    #[error("client bunch with package map exports")]
    ClientExports,
    /// The bunch names another channel type than its channel's (`BunchWrongChannelType`).
    #[error("bunch names the wrong type for channel {0}")]
    WrongChannelType(u32),
    /// A non-control bunch before the control channel exists (`BunchPrematureControlChannel`).
    #[error("bunch on channel {0} before the control channel was opened")]
    PrematureControlChannel(u32),
    /// A control channel close before its open (`BunchPrematureControlClose`).
    #[error("control channel closed before it was opened")]
    PrematureControlClose,
    /// A bunch opening a channel of an unknown type (`UnknownChannelType`).
    #[error("unknown channel type on channel {0}")]
    UnknownChannelType(u32),
    /// A channel refused a bunch.
    #[error("channel: {0}")]
    Channel(ChannelError),
    /// The bunches waiting for a gap or for their last piece take more memory than one connection may
    /// (our own bound, [`DEFAULT_RECEIVE_LIMIT`]).
    #[error("{bytes} bytes of received bunches wait, more than a connection may hold")]
    ReceiveBudgetExceeded {
        /// The bytes that would wait.
        bytes: usize,
    },
    /// One bunch with more than [`MAX_MESSAGES_PER_BUNCH`] control messages.
    #[error("more than {MAX_MESSAGES_PER_BUNCH} control messages in one bunch")]
    TooManyControlMessages,
    /// A control message could not be written (sending).
    #[error("control message: {0}")]
    Control(#[from] NmtError),
    /// A received control message could not be decoded: an unknown index, a message without a
    /// codec, truncated or malformed parameters.
    #[error("control message: {error}")]
    ControlDecode {
        /// Why it did not decode.
        error: NmtError,
        /// The control bunch's bits from that message's index byte on, for the development wire
        /// log (G-Q-64).
        message: RefusedControl,
    },
    /// Send on a channel that does not exist.
    #[error("channel {0} is not open")]
    UnknownChannel(u32),
    /// Send on a channel whose close was sent.
    #[error("channel {0} is closing")]
    ChannelClosing(u32),
    /// An open bunch that is not reliable: temporary channels are not supported.
    #[error("the open bunch of channel {0} must be reliable")]
    UnreliableOpen(u32),
    /// The channel's reliable list would reach `RELIABLE_BUFFER` (`ReliableBufferOverflow`).
    #[error("reliable buffer of channel {0} overflows")]
    ReliableBufferOverflow(u32),
    /// Every channel index is in use.
    #[error("no free channel index")]
    NoFreeChannel,
    /// More than `MAX_QUEUED_CONTROL_MESSAGES` control messages wait (the engine closes the
    /// connection, `UControlChannel::QueueMessage`).
    #[error("control message queue overflow")]
    ControlQueueOverflow,
    /// The payload cannot be sent.
    #[error("payload: {0}")]
    Split(#[from] SplitError),
    /// A header or message could not be written.
    #[error("encode: {0}")]
    Encode(#[from] EncodeError),
    /// Bad packets came faster than [`crate::fault::BAD_PACKETS_PER_PERIOD`] in
    /// [`crate::fault::BAD_PERIOD_TOLERANCE`] periods (P9-593; the engine's DDoS detection and fault
    /// recovery). Each of them was dropped; who sent them is not proven, so it is no violation of the client.
    #[error("bad packets keep coming faster than the quota")]
    BadPacketRate,
}

/// The bits of a received control message that did not decode ([`ConnError::ControlDecode`]),
/// from its index byte to the end of its bunch. Its `Debug` shows only their number: the bits may
/// hold a credential (an NMT_Login carries the GuidHash, R-SEC-1).
#[derive(Clone, PartialEq, Eq)]
pub struct RefusedControl(Bits);

impl RefusedControl {
    /// Wraps `bits`.
    pub fn new(bits: Bits) -> Self {
        Self(bits)
    }

    /// The bits, the index byte first.
    pub fn bits(&self) -> &Bits {
        &self.0
    }
}

impl std::fmt::Debug for RefusedControl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefusedControl")
            .field("bits", &self.0.len())
            .finish_non_exhaustive()
    }
}

/// What a client datagram brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// A control channel message, in order.
    Control(NmtMessage),
    /// A whole bunch on an actor channel, in order.
    ActorBunch {
        /// The channel.
        channel: ChannelIndex,
        /// The bunch (`exports` is empty).
        bunch: BunchPayload,
    },
    /// The client closed the channel; closing the control channel ends the connection.
    ChannelClosed(ChannelIndex),
    /// The client acknowledged our packet (`ReceivedAck`).
    Delivered(PacketId),
    /// Our packet was lost; its reliable bunches are queued again (`ReceivedNak`).
    Lost(PacketId),
}

/// An export section went out in a packet, first time or resent (`NotifyBunchCommit`): Task
/// 26's package map commits the section's exported NetGUIDs to that packet
/// (`ConnectionPackageMap::commit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportCommit {
    /// The send call ([`UeConnection::send_bunch`]).
    pub bunch: BunchId,
    /// Index of the section in the payload's `exports`.
    pub section: usize,
    /// The packet.
    pub packet: PacketId,
}

/// A send call went out whole for the first time: the packets of its first and last piece
/// (`FPacketIdRange`, the value `UChannel::SendBunch` returns; Task 26's `RepShadow::sent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BunchSent {
    /// The send call.
    pub bunch: BunchId,
    /// The packets it went out in.
    pub packets: PacketIdRange,
}

/// Where a piece belongs in its send call.
#[derive(Debug, Clone, Copy)]
struct PieceOf {
    bunch: BunchId,
    section: Option<usize>,
    first: bool,
    last: bool,
}

/// A bunch waiting for its first transmission.
#[derive(Debug, Clone)]
enum Queued {
    /// A reliable bunch of a channel's reliable list.
    Reliable { channel: u32, seq: i64 },
    /// An unreliable bunch; dropped when it misses the `poll_transmit` after its send.
    Unreliable {
        channel: u32,
        bunch: WireBunch,
        piece: PieceOf,
    },
}

impl Queued {
    fn channel(&self) -> u32 {
        match self {
            Self::Reliable { channel, .. } | Self::Unreliable { channel, .. } => *channel,
        }
    }
}

/// The channels a sent packet carried bunches of (`ChannelRecord`).
#[derive(Debug, Clone, Default)]
struct SentPacket {
    channels: Vec<u32>,
}

/// One client connection.
#[derive(Debug)]
pub struct UeConnection {
    client_id: u8,
    notify: PacketNotify,
    channels: BTreeMap<u32, Channel>,
    /// Last processed reliable sequence per channel index (`InReliable`); survives a channel.
    in_reliable: HashMap<u32, i64>,
    /// Last sent reliable sequence per channel index (`OutReliable`); survives a channel.
    out_reliable: HashMap<u32, i64>,
    init_in_reliable: i64,
    init_out_reliable: i64,
    /// The sum of the channels' `buffered_bytes`, and the most it may be.
    receive_bytes: usize,
    receive_limit: usize,
    /// Id of our next packet (`OutPacketId`; its low bits are the wire sequence).
    next_packet: u64,
    /// Id of the packet the next delivery notification is about.
    next_notify: u64,
    /// Packets without delivery notification, oldest first (id `next_notify` first).
    sent: VecDeque<SentPacket>,
    /// The client's packet counter (`InPacketId`): the id of unreliable partial bunches.
    in_packet: i64,
    pending: VecDeque<Queued>,
    resend: VecDeque<(u32, i64)>,
    /// Control messages held back while the control channel's reliable list is full
    /// (`UControlChannel::QueuedMessages`).
    control_queue: VecDeque<Bits>,
    next_bunch: u64,
    export_commits: Vec<ExportCommit>,
    bunches_sent: Vec<BunchSent>,
    bunches_dropped: Vec<BunchId>,
    /// The send call whose pieces are going out for the first time, and its first packet.
    open_range: Option<(BunchId, PacketId)>,
    received_client_packet: bool,
    dirty_acks: bool,
    last_send: Option<Instant>,
    last_receive: Option<Instant>,
    jitter_epoch: Instant,
    last_packet_info: Option<Instant>,
    closed: bool,
    /// Counts the client's bunches dropped while the connection stays open (G-P8-36).
    refusals: RefusalCounter,
    /// The datagrams dropped as bad packets (P9-593).
    bad_packets: BadPackets,
}

/// Signed distance `a - b` of two packet sequence numbers.
fn seq_diff(a: u16, b: u16) -> i64 {
    let d = i64::from(a.wrapping_sub(b) & SEQ_MASK);
    if d >= SEQ_COUNT / 2 { d - SEQ_COUNT } else { d }
}

impl UeConnection {
    /// The connection of an accepted handshake: `client_id` of its stateless header, the initial
    /// packet sequences of its cookie. `now` starts the jitter clock.
    pub fn new(client_id: u8, sequences: InitialSequences, now: Instant) -> Self {
        let reliable = |seq: u16| i64::from(wire_sequence(i64::from(seq)));
        Self {
            client_id,
            notify: PacketNotify::new(sequences.client, sequences.server),
            channels: BTreeMap::new(),
            in_reliable: HashMap::new(),
            out_reliable: HashMap::new(),
            init_in_reliable: reliable(sequences.client),
            init_out_reliable: reliable(sequences.server),
            receive_bytes: 0,
            receive_limit: DEFAULT_RECEIVE_LIMIT,
            next_packet: u64::from(sequences.server & SEQ_MASK),
            next_notify: u64::from(sequences.server & SEQ_MASK),
            sent: VecDeque::new(),
            in_packet: i64::from(sequences.client & SEQ_MASK) - 1,
            pending: VecDeque::new(),
            resend: VecDeque::new(),
            control_queue: VecDeque::new(),
            next_bunch: 0,
            export_commits: Vec::new(),
            bunches_sent: Vec::new(),
            bunches_dropped: Vec::new(),
            open_range: None,
            received_client_packet: false,
            dirty_acks: false,
            last_send: None,
            last_receive: None,
            jitter_epoch: now,
            last_packet_info: None,
            closed: false,
            refusals: RefusalCounter::default(),
            bad_packets: BadPackets::default(),
        }
    }

    /// The client id the server writes into its packets and expects in the client's.
    pub fn client_id(&self) -> u8 {
        self.client_id
    }

    /// A restarted handshake (K107) keeps the connection but may change the client id.
    pub fn set_client_id(&mut self, client_id: u8) {
        self.client_id = client_id;
    }

    /// The memory of the received bunches that wait for a gap to close or for their last piece.
    pub fn receive_bytes(&self) -> usize {
        self.receive_bytes
    }

    /// Sets the most [`Self::receive_bytes`] may be; above it the connection must close
    /// ([`ConnError::ReceiveBudgetExceeded`]).
    pub fn set_receive_limit(&mut self, bytes: usize) {
        self.receive_limit = bytes;
    }

    /// Hands in the counter of the client's bunches this connection drops while it stays open, by
    /// [`RefusedBunch`] (G-P8-36). Without one nothing is counted. A restarted handshake (K107) keeps the
    /// connection, and with it the counter.
    pub fn set_refusal_counter(&mut self, counter: Arc<dyn BunchRefusals>) {
        self.refusals = RefusalCounter::new(counter);
    }

    /// When the last packet of the client was read.
    pub fn last_receive(&self) -> Option<Instant> {
        self.last_receive
    }

    /// How many datagrams were dropped as bad packets (P9-593): unreadable, or with a header no correct
    /// sender writes.
    pub fn bad_packets(&self) -> u64 {
        self.bad_packets.total()
    }

    /// Drops a bad packet (`why`) at `now`: the connection goes on unless bad packets keep coming faster
    /// than the quota ([`ConnError::BadPacketRate`], P9-593).
    fn bad_packet(&mut self, why: &ConnError, now: Instant) -> Result<Vec<Incoming>, ConnError> {
        tracing::debug!(error = %why, "bad packet dropped");
        if self.bad_packets.note(now) {
            return Err(ConnError::BadPacketRate);
        }
        Ok(Vec::new())
    }

    /// `true` once the client closed the control channel, or a reliable bunch turned out unsendable
    /// (never with the cataloged sizes); the endpoint then drops the connection.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Whether the client has processed the reliable bunch `bunch` of `channel`: it and every reliable
    /// bunch before it were acknowledged ([`BunchId`] of [`UeConnection::send_bunch`]). A channel that is
    /// gone has nothing outstanding.
    pub fn is_delivered(&self, channel: ChannelIndex, bunch: BunchId) -> bool {
        self.channels
            .get(&channel.get())
            .is_none_or(|c| c.out.delivered(bunch))
    }

    /// Our packets sent and not yet acknowledged or lost.
    pub fn packets_in_flight(&self) -> usize {
        self.sent.len()
    }

    /// `true` while a channel with this index exists.
    pub fn has_channel(&self, channel: ChannelIndex) -> bool {
        self.channels.contains_key(&channel.get())
    }

    /// The reliable sequence the channel's next reliable bunch from the client must carry, as the
    /// full number (`InReliable + 1`).
    fn in_reliable(&self, channel: u32) -> i64 {
        self.in_reliable
            .get(&channel)
            .copied()
            .unwrap_or(self.init_in_reliable)
    }

    // ---------------------------------------------------------------------------------------
    // Receiving
    // ---------------------------------------------------------------------------------------

    /// Reads one datagram of the client.
    ///
    /// A handshake packet is ignored here (the endpoint answers it with `StatelessHandshake`); a
    /// packet with another session or client id is ignored, as are old and duplicate packets. A datagram
    /// that does not parse, or whose acknowledgement history passes its acknowledgement, is dropped and
    /// counted as a bad packet; nothing closes the connection before the ids and the sequence window are
    /// checked (P9-593, the engine's model).
    ///
    /// # Errors
    /// [`ConnError`] when the connection must close: a malformed bunch or an impossible acknowledgement
    /// of an accepted packet, a channel rule the client broke, bad packets faster than the quota
    /// ([`ConnError::BadPacketRate`]). Never panics (R-PROTO-7).
    pub fn on_datagram(&mut self, bytes: &[u8], now: Instant) -> Result<Vec<Incoming>, ConnError> {
        let mut incoming = Vec::new();
        if self.closed {
            return Ok(incoming);
        }
        let datagram = match read_datagram(bytes, Dir::C2S) {
            Ok(datagram) => datagram,
            Err(error) => return self.bad_packet(&ConnError::Packet(error), now),
        };
        let (header, notify, mut bunches) = match datagram {
            Datagram::Handshake { .. } => {
                tracing::debug!("handshake packet on a connection, left to the endpoint");
                return Ok(incoming);
            }
            Datagram::Connection {
                header,
                notify,
                bunches,
            } => (header, notify, bunches),
        };
        if header.session_id != SESSION_ID || header.client_id != self.client_id {
            tracing::debug!(
                session_id = header.session_id,
                client_id = header.client_id,
                "packet with another session or client id ignored"
            );
            return Ok(incoming);
        }
        if PacketNotify::is_violation(&notify) {
            // Outside every window: no correct sender writes it (the engine counts `AckSequenceMismatch`).
            return self.bad_packet(&ConnError::AckSequenceMismatch, now);
        }
        self.last_receive = Some(now);
        if !self.notify.accepts(&notify) {
            tracing::debug!(seq = notify.seq, "old or duplicate packet dropped");
            return Ok(incoming);
        }
        self.received_client_packet = true;
        let before = self.notify.in_seq();
        let mut closed_by_ack = Vec::new();
        for status in self.notify.on_received(&notify) {
            self.on_delivery(status, &mut incoming, &mut closed_by_ack)?;
        }
        self.in_packet = self
            .in_packet
            .saturating_add(seq_diff(self.notify.in_seq(), before));

        if self.notify.is_waiting_for_history_flush() {
            // Neither processed nor acknowledged; acknowledge the flush soon.
            self.dirty_acks = true;
        } else {
            let mut skip_ack = false;
            self.dispatch(&mut bunches, &mut skip_ack, &mut incoming)?;
            if skip_ack {
                self.notify.nak_received();
            } else {
                self.notify.ack_received();
            }
        }
        for channel in closed_by_ack {
            self.remove_channel(channel);
        }
        Ok(incoming)
    }

    /// One delivery notification (`HandlePacketNotification`).
    fn on_delivery(
        &mut self,
        status: DeliveryStatus,
        incoming: &mut Vec<Incoming>,
        closed: &mut Vec<u32>,
    ) -> Result<(), ConnError> {
        let id = PacketId(self.next_notify);
        let (seq, delivered) = match status {
            DeliveryStatus::Delivered(seq) => (seq, true),
            DeliveryStatus::Lost(seq) => (seq, false),
        };
        // Reports come in packet order; each names the next packet waiting for one
        // (`LastNotifiedPacketId` check, NetConnection.cpp:3408-3431).
        let newest = PacketId(self.next_packet.saturating_sub(1));
        if PacketId::from_wire(u32::from(seq), newest) != Some(id) {
            return Err(ConnError::AckSequenceMismatch);
        }
        let Some(packet) = self.sent.pop_front() else {
            return Err(ConnError::AckSequenceMismatch);
        };
        self.next_notify = self.next_notify.saturating_add(1);
        for index in packet.channels {
            let Some(channel) = self.channels.get_mut(&index) else {
                continue;
            };
            if delivered {
                if let Released::Closed(_) = channel.out.on_ack(id) {
                    closed.push(index);
                }
                if channel.out.len() == 0 {
                    // ReplicateActor ends the pause once every reliable bunch is acknowledged.
                    channel.paused_until_reliable_ack = false;
                }
            } else {
                for seq in channel.out.on_nak(id) {
                    self.resend.push_back((index, seq));
                }
            }
        }
        incoming.push(if delivered {
            Incoming::Delivered(id)
        } else {
            Incoming::Lost(id)
        });
        Ok(())
    }

    /// The wire sequence of our packet `id`: its low bits.
    fn wire_seq(id: PacketId) -> u16 {
        u16::try_from(id.0 & u64::from(SEQ_MASK)).unwrap_or(0)
    }

    /// `UNetConnection::DispatchPacket`: the bunches of an accepted packet.
    fn dispatch(
        &mut self,
        r: &mut BitReader<'_>,
        skip_ack: &mut bool,
        incoming: &mut Vec<Incoming>,
    ) -> Result<(), ConnError> {
        while r.remaining() > 0 && !self.closed {
            let (h, data) = WireBunch::read(r)?.into_parts();
            let index = h.ch_index;
            if ChannelIndex::new(index).is_none() {
                return Err(ConnError::BadChannelIndex(index));
            }
            if h.has_package_map_exports {
                return Err(ConnError::ClientExports);
            }
            let kind = h.ch_name.as_ref().map(ChannelKind::from_name);
            let exists = self.channels.contains_key(&index);
            if let (Some(channel), Some(kind)) = (self.channels.get(&index), kind)
                && kind != Some(channel.kind)
            {
                return Err(ConnError::WrongChannelType(index));
            }
            let is_control_open =
                index == ChannelIndex::CONTROL.get() && kind == Some(Some(ChannelKind::Control));
            if !exists
                && !is_control_open
                && !self.channels.contains_key(&ChannelIndex::CONTROL.get())
            {
                return Err(ConnError::PrematureControlChannel(index));
            }
            if !exists && is_control_open && h.close {
                return Err(ConnError::PrematureControlClose);
            }
            if (ChannelIndex::CONTROL.get() + 1..FIRST_ACTOR_CHANNEL_INDEX).contains(&index) {
                // The engine's static Voice and DataStream channels: not used by the game.
                tracing::debug!(channel = index, "bunch on a static channel ignored");
                self.refusals.count(RefusedBunch::StaticChannel);
                continue;
            }
            let in_reliable = self.in_reliable(index);
            let seq = if h.reliable {
                make_relative(h.ch_sequence.unwrap_or(0), in_reliable)
            } else if h.partial {
                self.in_packet
            } else {
                0
            };
            if h.reliable && seq <= in_reliable {
                tracing::trace!(channel = index, seq, "reliable bunch already processed");
                continue;
            }
            if !exists {
                if !h.reliable && !(h.open && (h.close || h.partial)) {
                    // Unreliable bunch before the open: not processed, so not acknowledged.
                    *skip_ack = true;
                    self.refusals.count(RefusedBunch::BeforeOpen);
                    continue;
                }
                match kind.flatten() {
                    Some(ChannelKind::Control) if index == ChannelIndex::CONTROL.get() => {
                        self.channels
                            .insert(index, Channel::remote(ChannelKind::Control));
                    }
                    Some(_) => {
                        // Only the server opens actor channels; a control channel lives on 0.
                        // One packet can hold a hundred of them.
                        tracing::debug!(channel = index, "client tried to open a channel, ignored");
                        self.refusals.count(RefusedBunch::ClientOpen);
                        continue;
                    }
                    None => return Err(ConnError::UnknownChannelType(index)),
                }
            }
            let bunch = InBunch {
                seq,
                reliable: h.reliable,
                open: h.open,
                close: h.close,
                close_reason: h.close_reason,
                partial: h.partial,
                partial_initial: h.partial_initial,
                partial_custom_exports_final: h.partial_custom_exports_final,
                partial_final: h.partial_final,
                has_must_be_mapped_guids: h.has_must_be_mapped_guids,
                data,
            };
            let init = self.init_in_reliable;
            let Some(channel) = self.channels.get_mut(&index) else {
                continue;
            };
            let kind = channel.kind;
            let last = self.in_reliable.entry(index).or_insert(init);
            let mut complete = Vec::new();
            let mut local_skip = false;
            let before = channel.buffered_bytes();
            let closed = channel.received_raw(
                bunch,
                last,
                &mut local_skip,
                &mut complete,
                &self.refusals,
            )?;
            self.receive_bytes = self
                .receive_bytes
                .saturating_sub(before)
                .saturating_add(channel.buffered_bytes());
            if self.receive_bytes > self.receive_limit {
                return Err(ConnError::ReceiveBudgetExceeded {
                    bytes: self.receive_bytes,
                });
            }
            if local_skip {
                *skip_ack = true;
            }
            for bunch in complete {
                Self::deliver(index, kind, bunch, incoming)?;
            }
            if closed {
                self.remove_channel(index);
                if let Some(channel) = ChannelIndex::new(index) {
                    incoming.push(Incoming::ChannelClosed(channel));
                }
                if index == ChannelIndex::CONTROL.get() {
                    self.closed = true;
                }
            }
        }
        Ok(())
    }

    /// `ReceivedBunch` of the channel type: control messages, or the actor bunch.
    fn deliver(
        index: u32,
        kind: ChannelKind,
        bunch: Complete,
        incoming: &mut Vec<Incoming>,
    ) -> Result<(), ConnError> {
        match kind {
            ChannelKind::Control => {
                // One control bunch may carry several messages (UControlChannel::ReceivedBunch).
                let mut r = bunch.data.reader();
                let mut messages = 0_usize;
                while r.remaining() > 0 {
                    if messages >= MAX_MESSAGES_PER_BUNCH {
                        return Err(ConnError::TooManyControlMessages);
                    }
                    messages = messages.saturating_add(1);
                    let start = r.clone();
                    match decode_nmt(&mut r) {
                        Ok(msg) => incoming.push(Incoming::Control(msg)),
                        Err(error) => {
                            // The refused message and what follows it in the bunch, for the
                            // wire log; `len` is what remains, so the copy cannot fail.
                            let mut rest = start;
                            let len = rest.remaining();
                            let message = Bits::read(&mut rest, len).unwrap_or_default();
                            return Err(ConnError::ControlDecode {
                                error,
                                message: RefusedControl(message),
                            });
                        }
                    }
                }
            }
            ChannelKind::Actor => {
                if let Some(channel) = ChannelIndex::new(index) {
                    incoming.push(Incoming::ActorBunch {
                        channel,
                        bunch: BunchPayload {
                            exports: Vec::new(),
                            has_must_be_mapped_guids: bunch.has_must_be_mapped_guids,
                            data: bunch.data,
                        },
                    });
                }
            }
        }
        Ok(())
    }

    /// Forgets a channel and every bunch of it still waiting; its index is free again.
    fn remove_channel(&mut self, index: u32) {
        if let Some(channel) = self.channels.remove(&index) {
            self.receive_bytes = self.receive_bytes.saturating_sub(channel.buffered_bytes());
        }
        self.pending.retain(|q| q.channel() != index);
        self.resend.retain(|(channel, _)| *channel != index);
    }

    // ---------------------------------------------------------------------------------------
    // Sending
    // ---------------------------------------------------------------------------------------

    /// Opens an actor channel at the lowest free index from [`FIRST_ACTOR_CHANNEL_INDEX`]
    /// (`GetFreeChannelIndex`). Its first bunch opens it on the client.
    ///
    /// # Errors
    /// [`ConnError::NoFreeChannel`] when every index below `MAX_CHANNELS` is in use.
    pub fn open_actor_channel(&mut self) -> Result<ChannelIndex, ConnError> {
        let index = (FIRST_ACTOR_CHANNEL_INDEX..MAX_CHANNELS)
            .find(|i| !self.channels.contains_key(i))
            .ok_or(ConnError::NoFreeChannel)?;
        self.channels
            .insert(index, Channel::local(ChannelKind::Actor));
        ChannelIndex::new(index).ok_or(ConnError::NoFreeChannel)
    }

    /// `true` while the channel's next bunch is its open bunch: replication writes its initial
    /// state (`bNetInitial`). A resent open bunch never makes it initial again.
    pub fn is_net_initial(&self, channel: ChannelIndex) -> bool {
        self.channels
            .get(&channel.get())
            .is_some_and(|c| c.opened_locally && !c.open_sent)
    }

    /// Queues a bunch on a channel (`UChannel::SendBunch`): export sections first, the data split
    /// into partial bunches when it does not fit one; the first bunch of a channel we opened opens
    /// it. Returns the id [`ExportCommit`]s name.
    ///
    /// # Errors
    /// [`ConnError::UnknownChannel`], [`ConnError::ChannelClosing`],
    /// [`ConnError::UnreliableOpen`], [`ConnError::Split`] for a payload too large, and
    /// [`ConnError::ReliableBufferOverflow`], on which the engine closes the connection.
    pub fn send_bunch(
        &mut self,
        channel: ChannelIndex,
        payload: &BunchPayload,
        reliable: bool,
    ) -> Result<BunchId, ConnError> {
        self.send(channel.get(), payload, reliable, None)
    }

    /// Queues a control message on the control channel (`FNetControlMessage::Send`, merged into
    /// the previous control bunch while that one is unsent and has room).
    ///
    /// # Errors
    /// [`ConnError::UnknownChannel`] before the client opened the control channel,
    /// [`ConnError::Control`] when the message cannot be written, and the errors of
    /// [`UeConnection::send_bunch`].
    ///
    /// While the control channel holds `RELIABLE_BUFFER - 1` unacknowledged bunches, or older
    /// messages still wait, the message waits in a queue of at most
    /// [`MAX_QUEUED_CONTROL_MESSAGES`] that [`UeConnection::poll_transmit`] empties as acks free
    /// room (`UControlChannel::SendBunch`, `Tick`, DataChannel.cpp:2189-2280);
    /// [`ConnError::ControlQueueOverflow`] beyond it.
    pub fn send_control(&mut self, msg: &NmtMessage) -> Result<(), ConnError> {
        let mut w = BitWriter::new();
        encode_nmt(msg, &mut w)?;
        let data = Bits::from_writer(w);
        let index = ChannelIndex::CONTROL.get();
        let held = self
            .channels
            .get(&index)
            .ok_or(ConnError::UnknownChannel(index))?
            .out
            .len();
        if !self.control_queue.is_empty() || held >= RELIABLE_LIMIT - 1 {
            if self.control_queue.len() >= MAX_CONTROL_QUEUE {
                return Err(ConnError::ControlQueueOverflow);
            }
            self.control_queue.push_back(data);
            return Ok(());
        }
        self.send_control_bits(data)
    }

    /// Sends one encoded control message, merged into the previous control bunch when possible.
    fn send_control_bits(&mut self, data: Bits) -> Result<(), ConnError> {
        if self.merge_control(&data)? {
            return Ok(());
        }
        let payload = BunchPayload {
            data,
            ..BunchPayload::default()
        };
        self.send(ChannelIndex::CONTROL.get(), &payload, true, None)
            .map(|_| ())
    }

    /// `UControlChannel::Tick`: sends held-back control messages while the reliable list has room.
    fn flush_control_queue(&mut self) -> Result<(), ConnError> {
        let index = ChannelIndex::CONTROL.get();
        while !self.control_queue.is_empty() {
            let room = self
                .channels
                .get(&index)
                .is_some_and(|c| !c.closing && c.out.len() < RELIABLE_LIMIT - 1);
            if !room {
                break;
            }
            let Some(data) = self.control_queue.pop_front() else {
                break;
            };
            self.send_control_bits(data)?;
        }
        Ok(())
    }

    /// Control messages held back (see [`UeConnection::send_control`]).
    pub fn queued_control_messages(&self) -> usize {
        self.control_queue.len()
    }

    /// `UChannel::IsNetReady`: the channel exists, is not closing and can take another reliable
    /// bunch (fewer than `RELIABLE_BUFFER - 1` unacknowledged). The connection's own saturation is
    /// the pacing of [`UeConnection::poll_transmit`], not part of this answer.
    pub fn is_net_ready(&self, channel: ChannelIndex) -> bool {
        self.channels
            .get(&channel.get())
            .is_some_and(|c| !c.closing && c.out.len() < RELIABLE_LIMIT - 1)
    }

    /// `bPausedUntilReliableACK`: an unreliable bunch of the channel was sent reliable for its size
    /// (DataChannel.cpp:1416-1423); property replication on the channel waits until every reliable
    /// bunch of it is acknowledged (ReplicateActor, DataChannel.cpp:3670-3678).
    pub fn is_replication_paused(&self, channel: ChannelIndex) -> bool {
        self.channels
            .get(&channel.get())
            .is_some_and(|c| c.paused_until_reliable_ack && c.out.len() > 0)
    }

    /// Appends `data` to the last queued control bunch when the engine would merge it: same
    /// channel and reliability, not yet sent, not partial, room left (DataChannel.cpp:1341-1365).
    fn merge_control(&mut self, data: &Bits) -> Result<bool, ConnError> {
        let index = ChannelIndex::CONTROL.get();
        let Some(Queued::Reliable { channel, seq }) = self.pending.back() else {
            return Ok(false);
        };
        if *channel != index {
            return Ok(false);
        }
        let seq = *seq;
        let Some(record) = self
            .channels
            .get_mut(&index)
            .and_then(|c| c.out.get_mut(seq))
        else {
            return Ok(false);
        };
        let header = record.bunch.header();
        let fits = record.bunch.data().len().saturating_add(data.len()) <= MAX_SINGLE_BUNCH;
        if record.packet.is_some() || header.partial || header.close || !fits {
            return Ok(false);
        }
        record.bunch.append_data(data)?;
        Ok(true)
    }

    /// Closes a channel we opened (`UChannel::Close`): queues a reliable close bunch; the channel
    /// is freed when the client acknowledges it.
    ///
    /// # Errors
    /// As [`UeConnection::send_bunch`].
    pub fn close_channel(
        &mut self,
        channel: ChannelIndex,
        reason: EChannelCloseReason,
    ) -> Result<(), ConnError> {
        self.send(channel.get(), &BunchPayload::default(), true, Some(reason))
            .map(|_| ())
    }

    fn send(
        &mut self,
        index: u32,
        payload: &BunchPayload,
        reliable: bool,
        close: Option<EChannelCloseReason>,
    ) -> Result<BunchId, ConnError> {
        let init_out = self.init_out_reliable;
        let id = BunchId(self.next_bunch);
        let channel = self
            .channels
            .get_mut(&index)
            .ok_or(ConnError::UnknownChannel(index))?;
        if channel.closing {
            return Err(ConnError::ChannelClosing(index));
        }
        let open = channel.opened_locally && !channel.open_sent;
        let pieces = split(payload)?;
        let close_slot = usize::from(close.is_some());
        let overflows =
            channel.out.len().saturating_add(pieces.len()) >= RELIABLE_LIMIT + close_slot;
        let mut reliable = reliable;
        if !reliable && pieces.len() >= RELIABLE_THRESHOLD {
            if overflows {
                tracing::warn!(channel = index, "large unreliable bunch stays unreliable");
            } else {
                reliable = true;
                channel.paused_until_reliable_ack = true;
            }
        }
        if open && !reliable {
            return Err(ConnError::UnreliableOpen(index));
        }
        if reliable && overflows {
            return Err(ConnError::ReliableBufferOverflow(index));
        }
        let partial = pieces.len() > 1;
        let last = pieces.len().saturating_sub(1);
        let name = channel.kind.name();
        let mut bunches = Vec::with_capacity(pieces.len());
        for (i, piece) in pieces.into_iter().enumerate() {
            let of = PieceOf {
                bunch: id,
                section: piece.exports.then_some(i),
                first: i == 0,
                last: i == last,
            };
            let piece_open = open && i == 0;
            let piece_close = close.is_some() && i == last;
            let header = BunchHeader {
                open_or_close: piece_open || piece_close,
                open: piece_open,
                close: piece_close,
                close_reason: if piece_close { close } else { None },
                is_replication_paused: false,
                reliable,
                ch_index: index,
                has_package_map_exports: piece.exports,
                has_must_be_mapped_guids: !piece.exports && payload.has_must_be_mapped_guids,
                partial,
                ch_sequence: None,
                partial_initial: partial && i == 0,
                partial_custom_exports_final: false,
                partial_final: partial && i == last,
                ch_name: (piece_open || reliable).then(|| name.clone()),
                bunch_data_bits: 0,
            };
            bunches.push((header, piece.data, of));
        }
        let out_reliable = self.out_reliable.entry(index).or_insert(init_out);
        for (mut header, data, of) in bunches {
            if reliable {
                *out_reliable = out_reliable.saturating_add(1);
                let seq = *out_reliable;
                header.ch_sequence = Some(wire_sequence(seq));
                channel.out.push(OutRecord {
                    seq,
                    bunch: WireBunch::new(header, data)?,
                    id,
                    section: of.section,
                    first_piece: of.first,
                    last_piece: of.last,
                    sent_once: false,
                    packet: None,
                    acked: false,
                    queued: true,
                });
                self.pending.push_back(Queued::Reliable {
                    channel: index,
                    seq,
                });
            } else {
                let bunch = WireBunch::new(header, data)?;
                self.pending.push_back(Queued::Unreliable {
                    channel: index,
                    bunch,
                    piece: of,
                });
            }
        }
        channel.open_sent |= open;
        if close.is_some() {
            channel.closing = true;
        }
        self.next_bunch = self.next_bunch.saturating_add(1);
        Ok(id)
    }

    /// The export commits of the last [`UeConnection::poll_transmit`], in packet order.
    pub fn export_commits(&self) -> &[ExportCommit] {
        &self.export_commits
    }

    /// The send calls the last [`UeConnection::poll_transmit`] completed for the first time.
    pub fn bunches_sent(&self) -> &[BunchSent] {
        &self.bunches_sent
    }

    /// The unreliable send calls the last [`UeConnection::poll_transmit`] dropped, whole or after
    /// some of their pieces went out: the window was full (Review Focus 1) or a piece could not be
    /// written. They never appear in [`UeConnection::bunches_sent`].
    pub fn bunches_dropped(&self) -> &[BunchId] {
        &self.bunches_dropped
    }

    fn note_dropped(&mut self, id: BunchId) {
        if self.bunches_dropped.last() != Some(&id) {
            self.bunches_dropped.push(id);
        }
        if self.open_range.is_some_and(|(open, _)| open == id) {
            self.open_range = None;
        }
    }

    /// Records the first or a later transmission of a piece in packet `packet`.
    fn note_piece(&mut self, piece: PieceOf, first_time: bool, packet: PacketId) {
        if let Some(section) = piece.section {
            self.export_commits.push(ExportCommit {
                bunch: piece.bunch,
                section,
                packet,
            });
        }
        if !first_time {
            return;
        }
        if piece.first {
            self.open_range = Some((piece.bunch, packet));
        }
        if piece.last {
            let first = match self.open_range.take() {
                Some((bunch, first)) if bunch == piece.bunch => first,
                _ => packet,
            };
            if let Some(packets) = PacketIdRange::new(first, packet) {
                self.bunches_sent.push(BunchSent {
                    bunch: piece.bunch,
                    packets,
                });
            }
        }
    }

    /// The datagrams to send now: queued bunches packed into packets while the packet notify
    /// window has room (lost reliable bunches first), then an empty packet when nothing was sent
    /// for the keep-alive time or the client waits for our acknowledgement of its history flush.
    /// Nothing is sent before the client's first packet arrived (`HasReceivedClientPacket`).
    pub fn poll_transmit(&mut self, now: Instant) -> Vec<Vec<u8>> {
        self.export_commits.clear();
        self.bunches_sent.clear();
        self.bunches_dropped.clear();
        let mut out = Vec::new();
        if !self.received_client_packet || self.closed {
            return out;
        }
        if let Err(error) = self.flush_control_queue() {
            tracing::error!(%error, "held-back control message could not be sent");
        }
        let mut first_of_frame = true;
        while !self.closed
            && self.prune_queue()
            && self.notify.can_send()
            && self.sent.len() < MAX_SENT_RECORDS
        {
            match self.write_packet(now, first_of_frame, true) {
                Ok(datagram) => out.push(datagram),
                Err(error) => {
                    // The packet is recorded; the client reports it lost.
                    tracing::error!(%error, "packet could not be finished");
                }
            }
            first_of_frame = false;
        }
        let mut dropped = Vec::new();
        self.pending.retain(|q| match q {
            Queued::Reliable { .. } => true,
            Queued::Unreliable { piece, .. } => {
                dropped.push(piece.bunch);
                false
            }
        });
        if !dropped.is_empty() {
            tracing::debug!(
                pieces = dropped.len(),
                "unreliable bunches dropped, the window is full"
            );
        }
        for id in dropped {
            self.note_dropped(id);
        }
        let idle = self
            .last_send
            .is_none_or(|t| now.saturating_duration_since(t) > KEEP_ALIVE);
        if out.is_empty()
            && !self.closed
            && (self.dirty_acks || idle)
            && self.notify.can_send()
            && self.sent.len() < MAX_SENT_RECORDS
        {
            match self.write_packet(now, first_of_frame, false) {
                Ok(datagram) => out.push(datagram),
                Err(error) => tracing::error!(%error, "keep-alive packet could not be written"),
            }
        }
        out
    }

    /// Drops queue entries whose bunch is gone (acknowledged, channel closed); `true` when a bunch
    /// waits.
    fn prune_queue(&mut self) -> bool {
        while let Some(&(index, seq)) = self.resend.front() {
            if self.live_record(index, seq) {
                return true;
            }
            self.resend.pop_front();
        }
        while let Some(front) = self.pending.front() {
            let live = match front {
                Queued::Reliable { channel, seq } => self.live_record(*channel, *seq),
                Queued::Unreliable { channel, .. } => self.channels.contains_key(channel),
            };
            if live {
                return true;
            }
            self.pending.pop_front();
        }
        false
    }

    fn live_record(&self, index: u32, seq: i64) -> bool {
        self.channels
            .get(&index)
            .and_then(|c| c.out.get(seq))
            .is_some_and(|r| !r.acked && r.queued)
    }

    /// The jitter clock of the first packet of a frame (`WriteFinalPacketInfo`).
    fn jitter_clock(&mut self, now: Instant) -> u32 {
        let precision = Duration::from_millis(u64::from(JITTER_CLOCK_PRECISION_MS));
        let value = match self.last_packet_info {
            Some(previous) if now.saturating_duration_since(previous) < precision => {
                let millis = now.saturating_duration_since(self.jitter_epoch).as_millis();
                u32::try_from(millis % u128::from(JITTER_CLOCK_PRECISION_MS))
                    .unwrap_or(JITTER_CLOCK_IGNORED_MS)
            }
            _ => JITTER_CLOCK_IGNORED_MS,
        };
        self.last_packet_info = Some(now);
        value
    }

    /// Writes one packet: stateless header, packet header, then queued bunches while they fit.
    ///
    /// The packet is recorded for its delivery report as soon as its header has taken a sequence
    /// number, so the records stay in step with the sequences whatever happens after.
    fn write_packet(
        &mut self,
        now: Instant,
        first_of_frame: bool,
        with_bunches: bool,
    ) -> Result<Vec<u8>, ConnError> {
        let mut w = BitWriter::new();
        StatelessHeader {
            session_id: SESSION_ID,
            client_id: self.client_id,
            is_handshake: false,
        }
        .encode(&mut w)?;
        let jitter = first_of_frame.then(|| self.jitter_clock(now));
        let seq = self.notify.write_header(&mut w, jitter)?;
        let id = PacketId(self.next_packet);
        self.next_packet = self.next_packet.saturating_add(1);
        self.sent.push_back(SentPacket::default());
        self.dirty_acks = false;
        self.last_send = Some(now);
        if seq != Self::wire_seq(id) {
            tracing::error!(seq, "packet id and sequence disagree");
        }
        if with_bunches {
            let mut wrote_any = false;
            while !self.closed && self.prune_queue() {
                match self.write_next_bunch(&mut w, id, wrote_any) {
                    Step::Wrote => wrote_any = true,
                    Step::Skipped => {}
                    Step::Full => break,
                }
            }
        }
        Ok(finish_packet(w)?)
    }

    /// Writes the front bunch of the queues into the packet `id` if it fits.
    ///
    /// A bunch that does not fit an empty packet or cannot be encoded never will: an unreliable
    /// one is dropped, a reliable one breaks the connection (its channel could never go on); the
    /// constants rule both out (the largest bunch fits an empty packet).
    fn write_next_bunch(&mut self, w: &mut BitWriter, id: PacketId, wrote_any: bool) -> Step {
        let room = MAX_CONNECTION_PACKET_BITS.saturating_sub(w.num_bits());
        let from_resend = !self.resend.is_empty();
        let (index, seq) = if let Some(&(index, seq)) = self.resend.front() {
            (index, Some(seq))
        } else {
            match self.pending.front() {
                Some(Queued::Reliable { channel, seq }) => (*channel, Some(*seq)),
                Some(Queued::Unreliable { channel, .. }) => (*channel, None),
                None => return Step::Full,
            }
        };
        if let Some(seq) = seq {
            let pop = |this: &mut Self| {
                if from_resend {
                    this.resend.pop_front();
                } else {
                    this.pending.pop_front();
                }
            };
            let Some(record) = self
                .channels
                .get_mut(&index)
                .and_then(|c| c.out.get_mut(seq))
            else {
                pop(self);
                return Step::Skipped;
            };
            match record.bunch.num_bits() {
                Ok(bits) if bits <= room => {}
                Ok(_) if wrote_any => return Step::Full,
                Ok(_) | Err(_) => {
                    tracing::error!(channel = index, seq, "reliable bunch cannot be sent");
                    self.closed = true;
                    return Step::Full;
                }
            }
            if record.bunch.write(w).is_err() {
                tracing::error!(channel = index, seq, "reliable bunch cannot be written");
                self.closed = true;
                return Step::Full;
            }
            record.packet = Some(id);
            record.queued = false;
            let first_time = !record.sent_once;
            record.sent_once = true;
            let piece = PieceOf {
                bunch: record.id,
                section: record.section,
                first: record.first_piece,
                last: record.last_piece,
            };
            pop(self);
            self.note_piece(piece, first_time, id);
        } else {
            let Some(Queued::Unreliable { bunch, piece, .. }) = self.pending.front() else {
                return Step::Full;
            };
            let piece = *piece;
            let fits = match bunch.num_bits() {
                Ok(bits) if bits <= room => true,
                Ok(_) if wrote_any => return Step::Full,
                Ok(_) | Err(_) => false,
            };
            if !fits || bunch.write(w).is_err() {
                tracing::error!(channel = index, "unreliable bunch cannot be sent, dropped");
                self.pending.pop_front();
                self.note_dropped(piece.bunch);
                return Step::Skipped;
            }
            self.pending.pop_front();
            self.note_piece(piece, true, id);
        }
        if let Some(packet) = self.sent.back_mut()
            && packet.channels.last() != Some(&index)
        {
            packet.channels.push(index);
        }
        Step::Wrote
    }
}

/// What writing the front bunch did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The bunch is in the packet.
    Wrote,
    /// The front entry was stale or dropped; try the next.
    Skipped,
    /// The packet is full (or the connection broke).
    Full,
}
