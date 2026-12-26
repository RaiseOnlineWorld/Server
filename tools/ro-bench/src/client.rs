//! The client's half of one UDP connection, as far as the server's cost depends on it: it takes the
//! server's packets, acknowledges them, knows which channel carries which actor, and writes control
//! messages and calls. It has no socket, no handshake and no login, and it reads no property.
//!
//! Nothing is lost between the instance and the tool, so there is no reordering and no resend here; a
//! reliable bunch out of order is an error of the run.

use anyhow::{Context, Result, bail};
use ro_bitstream::BitWriter;
use ro_net_ue::replication::{ContentObject, read_new_actor, write_content_block_payload};
use ro_net_ue::rpc::write_rpc;
use ro_net_ue::{
    Bits, Datagram, PacketNotify, WireBunch, encode_nmt, finish_packet, make_relative,
    read_datagram,
};
use ro_protocol::nmt::NmtMessage;
use ro_protocol::packet::{BunchHeader, ENAME_ACTOR, ENAME_CONTROL, StatelessHeader};
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::{Name, ObjectRef};
use ro_protocol::{DecodeError, Dir, EncodeError};
use std::collections::HashMap;

/// The modulus of a channel's reliable sequence on the wire (`MAX_CHSEQUENCE`).
const CHANNEL_SEQUENCES: i64 = 1024;

/// The channel of the control messages.
const CONTROL_CHANNEL: u32 = 0;

/// A `RepContext` that takes every object reference as it is.
struct AnyRefs;

impl RepContext for AnyRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// What a server bunch is, for the counts per kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BunchKind {
    /// A control message.
    Control,
    /// A piece of an actor channel's open.
    Open,
    /// The close of an actor channel.
    Close,
    /// A reliable bunch on an open channel: calls.
    Call,
    /// An unreliable bunch on an open channel: property updates.
    Update,
}

impl BunchKind {
    /// The name in the report.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Control => "udp control",
            Self::Open => "udp actor open",
            Self::Close => "udp actor close",
            Self::Call => "udp reliable call",
            Self::Update => "udp property update",
        }
    }
}

/// The client's half of one UDP connection.
#[derive(Debug)]
pub struct UeClient {
    notify: PacketNotify,
    client_id: u8,
    first_in: i64,
    first_out: i64,
    in_reliable: HashMap<u32, i64>,
    out_reliable: HashMap<u32, i64>,
    control_opened: bool,
    /// Channels whose open is still arriving, and whether its actor was read already.
    opening: HashMap<u32, bool>,
    /// The channel of each open actor, by NetGUID.
    channels: HashMap<u64, u32>,
    /// Datagrams taken since the last packet this client wrote.
    unacknowledged: usize,
}

impl UeClient {
    /// `server_first` and `client_first`: the first packet sequences of the two directions.
    pub fn new(client_id: u8, server_first: u16, client_first: u16) -> Self {
        Self {
            notify: PacketNotify::new(server_first, client_first),
            client_id,
            first_in: i64::from(server_first) % CHANNEL_SEQUENCES,
            first_out: i64::from(client_first) % CHANNEL_SEQUENCES,
            in_reliable: HashMap::new(),
            out_reliable: HashMap::new(),
            control_opened: false,
            opening: HashMap::new(),
            channels: HashMap::new(),
            unacknowledged: 0,
        }
    }

    /// Whether server packets wait for their acknowledgement.
    pub fn owes_acknowledgement(&self) -> bool {
        self.unacknowledged > 0
    }

    /// The channel the server opened for the actor `net_guid`.
    pub fn channel_of(&self, net_guid: u64) -> Option<u32> {
        self.channels.get(&net_guid).copied()
    }

    /// Takes one server datagram and tells `count` the kind and size in bits of each bunch.
    ///
    /// # Errors
    /// A packet or bunch that cannot be read, a handshake packet, or a reliable bunch out of order.
    pub fn receive(&mut self, bytes: &[u8], mut count: impl FnMut(BunchKind, usize)) -> Result<()> {
        let datagram = read_datagram(bytes, Dir::S2C).context("server datagram")?;
        let Datagram::Connection {
            notify,
            mut bunches,
            ..
        } = datagram
        else {
            bail!("the instance sent a handshake packet");
        };
        if !self.notify.accepts(&notify) {
            bail!("a server packet out of sequence, though nothing is lost here");
        }
        let _delivered = self.notify.on_received(&notify);
        if self.notify.is_waiting_for_history_flush() {
            // Not acknowledged: the server sends its reliable bunches again.
            self.unacknowledged = self.unacknowledged.saturating_add(1);
            return Ok(());
        }
        while bunches.remaining() > 0 {
            let bunch = WireBunch::read(&mut bunches).context("server bunch")?;
            let kind = self.take(&bunch)?;
            count(kind, bunch.data().len());
        }
        self.notify.ack_received();
        self.unacknowledged = self.unacknowledged.saturating_add(1);
        Ok(())
    }

    fn take(&mut self, bunch: &WireBunch) -> Result<BunchKind> {
        let header = bunch.header();
        let channel = header.ch_index;
        if let Some(sequence) = header.ch_sequence.filter(|_| header.reliable) {
            let last = self
                .in_reliable
                .get(&channel)
                .copied()
                .unwrap_or(self.first_in);
            let sequence = make_relative(sequence, last);
            if sequence != last.saturating_add(1) {
                bail!("reliable bunch {sequence} after {last} on channel {channel}");
            }
            self.in_reliable.insert(channel, sequence);
        }
        if channel == CONTROL_CHANNEL {
            return Ok(BunchKind::Control);
        }
        if header.close && (!header.partial || header.partial_final) {
            self.opening.remove(&channel);
            self.channels.retain(|_, c| *c != channel);
            return Ok(BunchKind::Close);
        }
        if header.open {
            self.opening.insert(channel, false);
        }
        if let Some(read) = self.opening.get_mut(&channel) {
            // The first piece without exports begins with the actor; a piece of about 1,000 bytes
            // always holds that beginning.
            if !header.has_package_map_exports && !*read {
                let actor = read_new_actor(&mut bunch.data().reader(), true, &mut AnyRefs)
                    .context("the actor of an open")?;
                self.channels.insert(actor.actor.0, channel);
                *read = true;
            }
            if header.partial_final || (!header.partial && !header.has_package_map_exports) {
                self.opening.remove(&channel);
            }
            return Ok(BunchKind::Open);
        }
        Ok(if header.reliable {
            BunchKind::Call
        } else {
            BunchKind::Update
        })
    }

    /// A packet with `bunches` and the acknowledgement of everything received.
    ///
    /// # Errors
    /// A header or bunch that cannot be written.
    pub fn packet(&mut self, bunches: &[WireBunch]) -> Result<Vec<u8>> {
        let mut w = BitWriter::new();
        StatelessHeader {
            session_id: 0,
            client_id: self.client_id,
            is_handshake: false,
        }
        .encode(&mut w)?;
        self.notify.write_header(&mut w, None)?;
        for bunch in bunches {
            bunch.write(&mut w)?;
        }
        self.unacknowledged = 0;
        Ok(finish_packet(w)?)
    }

    /// A reliable bunch of control messages; the first one opens the control channel.
    ///
    /// # Errors
    /// A message that cannot be written.
    pub fn control(&mut self, messages: &[NmtMessage]) -> Result<WireBunch> {
        let open = !self.control_opened;
        self.control_opened = true;
        let mut header = self.reliable_header(CONTROL_CHANNEL, ENAME_CONTROL)?;
        header.open_or_close = open;
        header.open = open;
        let mut w = BitWriter::new();
        for message in messages {
            encode_nmt(message, &mut w)?;
        }
        Ok(WireBunch::new(header, Bits::from_writer(w))?)
    }

    /// A reliable call on the actor of channel `channel`, an actor of `class`.
    ///
    /// # Errors
    /// Parameters that cannot be written.
    pub fn call<R: Rpc>(&mut self, channel: u32, class: &ClassInfo, rpc: &R) -> Result<WireBunch> {
        let mut field = BitWriter::new();
        write_rpc(rpc, class, &mut AnyRefs, &mut field)?;
        let mut w = BitWriter::new();
        write_content_block_payload(&ContentObject::Actor, false, &field, &mut AnyRefs, &mut w)?;
        let header = self.reliable_header(channel, ENAME_ACTOR)?;
        Ok(WireBunch::new(header, Bits::from_writer(w))?)
    }

    fn reliable_header(&mut self, channel: u32, name: u32) -> Result<BunchHeader> {
        let sequence = self.out_reliable.entry(channel).or_insert(self.first_out);
        *sequence = sequence.saturating_add(1);
        let ch_sequence = u32::try_from(*sequence % CHANNEL_SEQUENCES)?;
        Ok(BunchHeader {
            open_or_close: false,
            open: false,
            close: false,
            close_reason: None,
            is_replication_paused: false,
            reliable: true,
            ch_index: channel,
            has_package_map_exports: false,
            has_must_be_mapped_guids: false,
            partial: false,
            ch_sequence: Some(ch_sequence),
            partial_initial: false,
            partial_custom_exports_final: false,
            partial_final: false,
            ch_name: Some(Name::Hardcoded(name)),
            bunch_data_bits: 0,
        })
    }
}
