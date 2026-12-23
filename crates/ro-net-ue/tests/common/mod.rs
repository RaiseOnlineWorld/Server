//! A simulated client for the connection tests: the engine's receive rules for server packets
//! (packet notify, reliable ordering per channel, partial bunch joining; NetConnection.cpp
//! ReceivedPacket, DataChannel.cpp ReceivedRawBunch / ReceivedNextBunch), modelled after the
//! prototype's `tests/pcap-golden/lib/client_bunch_model.js`, and a writer of client packets.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, HashMap, HashSet};

use ro_bitstream::BitWriter;
use ro_net_ue::{
    Bits, Datagram, DeliveryStatus, PacketNotify, WireBunch, finish_packet, read_datagram,
};
use ro_protocol::Dir;
use ro_protocol::nmt::NmtMessage;
use ro_protocol::packet::{BunchHeader, ENAME_ACTOR, ENAME_CONTROL, StatelessHeader};
use ro_protocol::ue::Name;

pub const MAX_CHSEQUENCE: i64 = 1024;
pub const RELIABLE_BUFFER: usize = 512;

/// `MakeRelative(value, reference, MAX_CHSEQUENCE)`.
pub fn make_relative(value: u32, reference: i64) -> i64 {
    let half = MAX_CHSEQUENCE / 2;
    reference + (((i64::from(value) - reference + half) & (MAX_CHSEQUENCE - 1)) - half)
}

/// A bunch header without flags.
pub fn header(ch_index: u32) -> BunchHeader {
    BunchHeader {
        open_or_close: false,
        open: false,
        close: false,
        close_reason: None,
        is_replication_paused: false,
        reliable: false,
        ch_index,
        has_package_map_exports: false,
        has_must_be_mapped_guids: false,
        partial: false,
        ch_sequence: None,
        partial_initial: false,
        partial_custom_exports_final: false,
        partial_final: false,
        ch_name: None,
        bunch_data_bits: 0,
    }
}

pub fn control_name() -> Name {
    Name::Hardcoded(ENAME_CONTROL)
}

pub fn actor_name() -> Name {
    Name::Hardcoded(ENAME_ACTOR)
}

/// Encoded control messages.
pub fn nmt_bits(msgs: &[NmtMessage]) -> Bits {
    let mut w = BitWriter::new();
    for m in msgs {
        ro_net_ue::encode_nmt(m, &mut w).unwrap();
    }
    Bits::from_writer(w)
}

/// One piece the client model saw, in arrival order after reliable ordering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub channel: u32,
    pub open: bool,
    pub close: bool,
    pub exports: bool,
    pub reliable: bool,
    pub must_be_mapped: bool,
    pub partial_initial: bool,
    pub partial_final: bool,
    pub data_bits: usize,
}

/// The simulated client.
pub struct Client {
    pub notify: PacketNotify,
    pub client_id: u8,
    init_in: i64,
    in_reliable: HashMap<u32, i64>,
    queued: HashMap<u32, BTreeMap<i64, WireBunch>>,
    partial: HashMap<u32, Bits>,
    open: HashSet<u32>,
    out_control: i64,
    /// Whole bunches, in order, per channel.
    pub delivered: Vec<(u32, Bits)>,
    /// Export sections, in order.
    pub exports: Vec<(u32, Bits)>,
    /// Every processed piece.
    pub seen: Vec<Seen>,
    /// Channels whose close arrived.
    pub closed: Vec<u32>,
    /// Most bunches one channel held out of order.
    pub max_queued: usize,
    /// Packets dropped because the client waited for a history flush.
    pub flush_dropped: usize,
    /// Sequence of the client's last packet.
    pub last_seq: u16,
}

impl Client {
    pub fn new(client_id: u8, server_first: u16, client_first: u16) -> Self {
        Self {
            notify: PacketNotify::new(server_first, client_first),
            client_id,
            init_in: i64::from(server_first) % MAX_CHSEQUENCE,
            in_reliable: HashMap::new(),
            queued: HashMap::new(),
            partial: HashMap::new(),
            open: HashSet::new(),
            out_control: i64::from(client_first) % MAX_CHSEQUENCE,
            delivered: Vec::new(),
            exports: Vec::new(),
            seen: Vec::new(),
            closed: Vec::new(),
            max_queued: 0,
            flush_dropped: 0,
            last_seq: 0,
        }
    }

    /// A reliable control bunch with `msgs`; the first one opens the channel.
    pub fn control(&mut self, msgs: &[NmtMessage], open: bool) -> WireBunch {
        self.out_control += 1;
        let mut h = header(0);
        h.open_or_close = open;
        h.open = open;
        h.reliable = true;
        h.ch_sequence = Some(u32::try_from(self.out_control % MAX_CHSEQUENCE).unwrap());
        h.ch_name = Some(control_name());
        WireBunch::new(h, nmt_bits(msgs)).unwrap()
    }

    /// The next reliable sequence of the client's control channel (for hand-made bunches).
    pub fn next_control_seq(&mut self) -> u32 {
        self.out_control += 1;
        u32::try_from(self.out_control % MAX_CHSEQUENCE).unwrap()
    }

    /// A client packet carrying `bunches`.
    pub fn packet(&mut self, bunches: &[WireBunch]) -> Vec<u8> {
        let mut w = BitWriter::new();
        StatelessHeader {
            session_id: 0,
            client_id: self.client_id,
            is_handshake: false,
        }
        .encode(&mut w)
        .unwrap();
        self.last_seq = self.notify.write_header(&mut w, None).unwrap();
        for b in bunches {
            b.write(&mut w).unwrap();
        }
        finish_packet(w).unwrap()
    }

    /// Receives one server datagram as the engine does; returns the delivery reports of the
    /// client's own packets it carried.
    pub fn receive(&mut self, bytes: &[u8]) -> Vec<DeliveryStatus> {
        let Datagram::Connection {
            notify: h,
            mut bunches,
            header,
        } = read_datagram(bytes, Dir::S2C).unwrap()
        else {
            panic!("server sent a handshake packet");
        };
        assert_eq!(header.client_id, self.client_id);
        if !self.notify.accepts(&h) {
            return Vec::new();
        }
        let reports = self.notify.on_received(&h);
        if self.notify.is_waiting_for_history_flush() {
            self.flush_dropped += 1;
            return reports;
        }
        while bunches.remaining() > 0 {
            let b = WireBunch::read(&mut bunches).unwrap();
            self.bunch(b);
        }
        self.notify.ack_received();
        reports
    }

    fn bunch(&mut self, b: WireBunch) {
        let ch = b.header().ch_index;
        if !b.header().reliable {
            self.process(b);
            return;
        }
        let last = *self.in_reliable.get(&ch).unwrap_or(&self.init_in);
        let seq = make_relative(b.header().ch_sequence.unwrap(), last);
        if seq <= last {
            return;
        }
        if seq != last + 1 {
            let q = self.queued.entry(ch).or_default();
            q.insert(seq, b);
            self.max_queued = self.max_queued.max(q.len());
            assert!(
                q.len() < RELIABLE_BUFFER,
                "MaxReliableExceeded on channel {ch}"
            );
            return;
        }
        self.in_reliable.insert(ch, seq);
        self.process(b);
        loop {
            let last = self.in_reliable[&ch];
            let Some(next) = self.queued.get_mut(&ch).and_then(|q| q.remove(&(last + 1))) else {
                break;
            };
            self.in_reliable.insert(ch, last + 1);
            self.process(next);
        }
    }

    fn process(&mut self, b: WireBunch) {
        let h = b.header().clone();
        let ch = h.ch_index;
        self.seen.push(Seen {
            channel: ch,
            open: h.open,
            close: h.close,
            exports: h.has_package_map_exports,
            reliable: h.reliable,
            must_be_mapped: h.has_must_be_mapped_guids,
            partial_initial: h.partial_initial,
            partial_final: h.partial_final,
            data_bits: b.data().len(),
        });
        if h.open {
            assert!(self.open.insert(ch), "channel {ch} opened twice");
        } else if ch != 0 {
            assert!(
                self.open.contains(&ch),
                "bunch on channel {ch} before its open"
            );
        }
        if h.has_package_map_exports {
            self.exports.push((ch, b.data().clone()));
        }
        let whole = if h.partial {
            if h.partial_initial {
                assert!(
                    h.partial_final
                        || h.has_package_map_exports
                        || b.data().len().is_multiple_of(8),
                    "initial partial bunch not byte aligned"
                );
                let data = if h.has_package_map_exports {
                    Bits::new()
                } else {
                    b.data().clone()
                };
                self.partial.insert(ch, data);
            } else {
                let p = self
                    .partial
                    .get_mut(&ch)
                    .expect("partial bunch without its start");
                if !h.has_package_map_exports {
                    p.append(b.data());
                }
                assert!(
                    h.partial_final
                        || h.has_package_map_exports
                        || b.data().len().is_multiple_of(8),
                    "middle partial bunch not byte aligned"
                );
            }
            if h.partial_final {
                self.partial.remove(&ch)
            } else {
                None
            }
        } else {
            Some(b.data().clone())
        };
        if let Some(data) = whole {
            if !h.has_package_map_exports || h.partial {
                self.delivered.push((ch, data));
            }
            if h.close {
                self.closed.push(ch);
                self.open.remove(&ch);
            }
        }
    }

    /// Whole bunches of one channel.
    pub fn delivered_on(&self, ch: u32) -> Vec<Bits> {
        self.delivered
            .iter()
            .filter(|(c, _)| *c == ch)
            .map(|(_, d)| d.clone())
            .collect()
    }
}
