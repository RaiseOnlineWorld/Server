//! A simulated UE client for the zone UDP tests: the engine's receive rules for server packets
//! (packet notify, reliable ordering per channel, partial bunch joining; NetConnection.cpp
//! ReceivedPacket, DataChannel.cpp ReceivedRawBunch / ReceivedNextBunch), after `ro-net-ue`'s
//! connection test client and the prototype's `tests/pcap-golden/lib/client_bunch_model.js`, plus
//! a writer of the client's packets: control messages and RPC calls on actor channels.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, HashMap, HashSet};

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::export::{ExportedObject, read_exports};
use ro_net_ue::replication::{
    ContentObject, PlayerControllerInit, read_content_block_header, read_new_actor,
    write_content_block_payload,
};
use ro_net_ue::rpc::{read_field_header, rpc_info, write_rpc};
use ro_net_ue::{
    Bits, Datagram, DeliveryStatus, PacketNotify, WireBunch, encode_nmt, finish_packet,
    read_datagram,
};
use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::nmt::NmtMessage;
use ro_protocol::packet::{BunchHeader, ENAME_ACTOR, ENAME_CONTROL, StatelessHeader};
use ro_protocol::rep::{FieldUpdates, RepContext, ReplicatedClass, Rpc};
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::{Name, ObjectRef};
use ro_protocol::{DecodeError, Dir, EncodeError};

pub const MAX_CHSEQUENCE: i64 = 1024;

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

/// A `RepContext` that takes every object reference.
pub struct AnyRefs;

impl RepContext for AnyRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// One RPC field of a client call, ready for [`Client::actor_calls`].
pub fn call<R: Rpc>(rpc: &R, class: &ClassInfo) -> BitWriter {
    let mut w = BitWriter::new();
    write_rpc(rpc, class, &mut AnyRefs, &mut w).unwrap();
    w
}

/// A whole bunch the client processed, in processing order.
#[derive(Debug, Clone)]
pub struct Delivered {
    pub channel: u32,
    pub data: Bits,
    pub open: bool,
    pub reliable: bool,
    /// Index of the datagram whose processing completed the bunch.
    pub datagram: usize,
}

/// The simulated client.
pub struct Client {
    pub notify: PacketNotify,
    pub client_id: u8,
    init_in: i64,
    init_out: i64,
    in_reliable: HashMap<u32, i64>,
    out_reliable: HashMap<u32, i64>,
    queued: HashMap<u32, BTreeMap<i64, WireBunch>>,
    partial: HashMap<u32, (Bits, bool)>,
    open: HashSet<u32>,
    /// Every piece processed, in processing order (after reliable ordering).
    pub pieces: Vec<WireBunch>,
    /// Whole bunches, in processing order.
    pub delivered: Vec<Delivered>,
    /// Server datagrams received.
    pub datagrams: usize,
    /// Packets dropped while waiting for a history flush.
    pub flush_dropped: usize,
    /// NetGUIDs the export pieces gave a path, in processing order (the objects the client can
    /// resolve).
    pub learned: Vec<u64>,
    /// For each entry of `delivered`: the length of `learned` when it was processed.
    pub known_at: Vec<usize>,
    /// Exports the client could not resolve: a path-less object it never learned.
    pub export_errors: Vec<String>,
    /// Actor channels the server closed, in processing order, with the close reason and the
    /// length of `delivered` at the close (Phase 2 Task 19). A closed channel takes no bunch until
    /// it is opened again.
    pub closed: Vec<(u32, Option<EChannelCloseReason>, usize)>,
    control_opened: bool,
}

impl Client {
    /// `server_first`/`client_first`: the initial packet sequences of the handshake cookie.
    pub fn new(client_id: u8, server_first: u16, client_first: u16) -> Self {
        Self {
            notify: PacketNotify::new(server_first, client_first),
            client_id,
            init_in: i64::from(server_first) % MAX_CHSEQUENCE,
            init_out: i64::from(client_first) % MAX_CHSEQUENCE,
            in_reliable: HashMap::new(),
            out_reliable: HashMap::new(),
            queued: HashMap::new(),
            partial: HashMap::new(),
            open: HashSet::new(),
            pieces: Vec::new(),
            delivered: Vec::new(),
            datagrams: 0,
            flush_dropped: 0,
            learned: Vec::new(),
            known_at: Vec::new(),
            export_errors: Vec::new(),
            closed: Vec::new(),
            control_opened: false,
        }
    }

    fn next_out(&mut self, channel: u32) -> u32 {
        let seq = self.out_reliable.entry(channel).or_insert(self.init_out);
        *seq += 1;
        u32::try_from(*seq % MAX_CHSEQUENCE).unwrap()
    }

    /// A reliable control bunch with `msgs`; the first one opens the control channel.
    pub fn control(&mut self, msgs: &[NmtMessage]) -> WireBunch {
        let open = !self.control_opened;
        self.control_opened = true;
        let mut h = header(0);
        h.open_or_close = open;
        h.open = open;
        h.reliable = true;
        h.ch_sequence = Some(self.next_out(0));
        h.ch_name = Some(Name::Hardcoded(ENAME_CONTROL));
        let mut w = BitWriter::new();
        for m in msgs {
            encode_nmt(m, &mut w).unwrap();
        }
        WireBunch::new(h, Bits::from_writer(w)).unwrap()
    }

    /// A reliable control bunch carrying `data` as it is (for undecodable messages).
    pub fn control_raw(&mut self, data: Bits) -> WireBunch {
        let open = !self.control_opened;
        self.control_opened = true;
        let mut h = header(0);
        h.open_or_close = open;
        h.open = open;
        h.reliable = true;
        h.ch_sequence = Some(self.next_out(0));
        h.ch_name = Some(Name::Hardcoded(ENAME_CONTROL));
        WireBunch::new(h, data).unwrap()
    }

    /// The client's close of actor channel `channel` (a reliable close bunch); the client forgets
    /// the channel at once, so the server may open the index again.
    pub fn close_actor(&mut self, channel: u32) -> WireBunch {
        let mut h = header(channel);
        h.open_or_close = true;
        h.close = true;
        h.close_reason = Some(EChannelCloseReason::Destroyed);
        h.reliable = true;
        h.ch_sequence = Some(self.next_out(channel));
        h.ch_name = Some(Name::Hardcoded(ENAME_ACTOR));
        self.open.remove(&channel);
        WireBunch::new(h, Bits::new()).unwrap()
    }

    /// A bunch on actor channel `channel` with one content block (the actor) holding `fields`.
    pub fn actor_calls(&mut self, channel: u32, reliable: bool, fields: &[BitWriter]) -> WireBunch {
        let mut payload = BitWriter::new();
        for f in fields {
            payload.append(f);
        }
        let mut w = BitWriter::new();
        write_content_block_payload(&ContentObject::Actor, false, &payload, &mut AnyRefs, &mut w)
            .unwrap();
        let mut h = header(channel);
        h.reliable = reliable;
        if reliable {
            h.ch_sequence = Some(self.next_out(channel));
            h.ch_name = Some(Name::Hardcoded(ENAME_ACTOR));
        }
        WireBunch::new(h, Bits::from_writer(w)).unwrap()
    }

    /// A reliable bunch on `channel` with one content block for `target` (a sub-object, Task 41)
    /// carrying `fields`.
    pub fn object_calls(
        &mut self,
        channel: u32,
        target: &ContentObject,
        fields: &[BitWriter],
    ) -> WireBunch {
        let mut payload = BitWriter::new();
        for f in fields {
            payload.append(f);
        }
        let mut w = BitWriter::new();
        write_content_block_payload(target, false, &payload, &mut AnyRefs, &mut w).unwrap();
        let mut h = header(channel);
        h.reliable = true;
        h.ch_sequence = Some(self.next_out(channel));
        h.ch_name = Some(Name::Hardcoded(ENAME_ACTOR));
        WireBunch::new(h, Bits::from_writer(w)).unwrap()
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
        self.notify.write_header(&mut w, None).unwrap();
        for b in bunches {
            b.write(&mut w).unwrap();
        }
        finish_packet(w).unwrap()
    }

    /// Receives one server datagram as the engine does.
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
        assert!(bytes.len() <= 1024, "datagram over 1024 bytes");
        assert_ne!(bytes.last(), Some(&0), "datagram ends in a zero byte");
        self.datagrams += 1;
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
            self.queued.entry(ch).or_default().insert(seq, b);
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
        self.pieces.push(b.clone());
        if h.has_package_map_exports {
            let mut r = b.data().reader();
            for object in read_exports(&mut r).unwrap() {
                self.learn(&object);
            }
        }
        if h.open {
            assert!(self.open.insert(ch), "channel {ch} opened twice");
        } else if ch != 0 {
            assert!(
                self.open.contains(&ch),
                "bunch on channel {ch} before its open"
            );
        }
        let whole = if h.partial {
            if h.partial_initial {
                let data = if h.has_package_map_exports {
                    Bits::new()
                } else {
                    b.data().clone()
                };
                self.partial.insert(ch, (data, h.open));
            } else {
                let p = self
                    .partial
                    .get_mut(&ch)
                    .expect("partial bunch without its start");
                if !h.has_package_map_exports {
                    p.0.append(b.data());
                }
            }
            if h.partial_final {
                self.partial.remove(&ch)
            } else {
                None
            }
        } else if h.has_package_map_exports {
            None
        } else {
            Some((b.data().clone(), h.open))
        };
        if let Some((data, open)) = whole {
            self.known_at.push(self.learned.len());
            self.delivered.push(Delivered {
                channel: ch,
                data,
                open,
                reliable: h.reliable,
                datagram: self.datagrams,
            });
        }
        if h.close && ch != 0 && (!h.partial || h.partial_final) {
            self.open.remove(&ch);
            self.closed.push((ch, h.close_reason, self.delivered.len()));
        }
    }

    /// Takes one exported object as `InternalLoadObject` does: an object with a path is learned
    /// (after its outer), one without must be known already.
    fn learn(&mut self, object: &ExportedObject) {
        if !object.guid.is_valid() {
            return;
        }
        match &object.path {
            Some(path) => {
                self.learn(&path.outer);
                if !self.learned.contains(&object.guid.0) {
                    self.learned.push(object.guid.0);
                }
            }
            None => {
                if !self.learned.contains(&object.guid.0) {
                    self.export_errors.push(format!(
                        "NetGUID {} exported without a path before the client learned it",
                        object.guid.0
                    ));
                }
            }
        }
    }

    /// The whole bunches on actor channels, in processing order.
    pub fn actor_bunches(&self) -> Vec<&Delivered> {
        self.delivered.iter().filter(|d| d.channel != 0).collect()
    }

    /// The control messages the client received, in order.
    pub fn control_messages(&self) -> Vec<NmtMessage> {
        let mut out = Vec::new();
        for d in self.delivered.iter().filter(|d| d.channel == 0) {
            let mut r = d.data.reader();
            while r.remaining() > 0 {
                out.push(ro_net_ue::decode_nmt(&mut r).unwrap());
            }
        }
        out
    }
}

/// What a server bunch carries, as the client reads it.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// The open's new actor.
    Open,
    /// A property block.
    Props,
    /// An RPC call: its name and parameter bits.
    Rpc(&'static str, Bits),
    /// A content block of a stably named sub-object without RPC calls (its NetGUID).
    SubObject(u64),
    /// An RPC call on a stably named sub-object of the actor: the sub-object's NetGUID, the name
    /// and the parameter bits. The only sub-object the server writes calls on is the player
    /// controller's `SocialSystemComponent_C`.
    SubRpc(u64, &'static str, Bits),
}

/// The RPC calls of a sub-object block payload read as the `SocialSystemComponent_C`'s (the one
/// sub-object the server calls RPCs on); `None` when it is not a sequence of its RPC fields (the
/// level NPCs' `BehaviorComponent` blocks carry other content).
fn sub_rpcs(payload: &Bits) -> Option<Vec<(&'static str, Bits)>> {
    let component = &ro_protocol::udp::SOCIAL_SYSTEM_COMPONENT_C;
    let mut p = payload.reader();
    let mut calls = Vec::new();
    while p.remaining() > 0 {
        let f = read_field_header(&mut p, component).ok()?;
        if f.payload_bits > p.remaining() {
            return None;
        }
        let params = take(&mut p, f.payload_bits);
        calls.push((rpc_info(component.name, f.index)?.name, params));
    }
    Some(calls)
}

/// The calls of `R` on the actor's sub-objects in a whole server bunch that opens nothing, each with
/// the sub-object's NetGUID. `R` belongs to another component than [`sub_rpcs`] reads.
#[allow(
    dead_code,
    reason = "each test binary compiles this module; not all use it"
)]
pub fn component_calls<R: Rpc>(d: &Delivered, component: &'static ClassInfo) -> Vec<(u64, R)> {
    let mut out = Vec::new();
    let mut r = d.data.reader();
    while r.remaining() > 0 {
        let h = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
        let payload = take(&mut r, h.payload_bits);
        let ContentObject::StablyNamed(guid) = h.object else {
            continue;
        };
        let mut p = payload.reader();
        while p.remaining() > 0 {
            let Ok(f) = read_field_header(&mut p, component) else {
                break;
            };
            if f.payload_bits > p.remaining() {
                break;
            }
            let params = take(&mut p, f.payload_bits);
            if rpc_info(component.name, f.index).is_some_and(|info| info.name == R::INFO.name) {
                out.push((guid.0, decode::<R>(&params)));
            }
        }
    }
    out
}

/// The names of every RPC called on the actor's sub-objects in a whole server bunch that opens
/// nothing, read as `component`'s, each with the sub-object's NetGUID. A block that is not a sequence
/// of `component`'s RPC fields ends at its first field that does not read; the caller keeps the calls
/// of the component's own NetGUID.
#[allow(
    dead_code,
    reason = "each test binary compiles this module; not all use it"
)]
pub fn component_rpc_names(
    d: &Delivered,
    component: &'static ClassInfo,
) -> Vec<(u64, &'static str)> {
    let mut out = Vec::new();
    let mut r = d.data.reader();
    while r.remaining() > 0 {
        let h = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
        let payload = take(&mut r, h.payload_bits);
        let ContentObject::StablyNamed(guid) = h.object else {
            continue;
        };
        let mut p = payload.reader();
        while p.remaining() > 0 {
            let Ok(f) = read_field_header(&mut p, component) else {
                break;
            };
            if f.payload_bits > p.remaining() {
                break;
            }
            take(&mut p, f.payload_bits);
            let Some(info) = rpc_info(component.name, f.index) else {
                break;
            };
            out.push((guid.0, info.name));
        }
    }
    out
}

/// Reads the content of a whole server bunch of an actor of `class`.
pub fn items(d: &Delivered, class: &'static ClassInfo) -> Vec<Item> {
    let mut out = Vec::new();
    let mut r = d.data.reader();
    if d.open {
        read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
        if class.name == "MMOPlayerController_C" {
            PlayerControllerInit::read(&mut r).unwrap();
        }
        out.push(Item::Open);
    }
    while r.remaining() > 0 {
        let h = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap_or_else(|e| {
            panic!(
                "{}: block header after {out:?} on channel {} (open {}): {e}",
                class.name, d.channel, d.open
            )
        });
        let payload = take(&mut r, h.payload_bits);
        match h.object {
            ContentObject::Actor => {}
            ContentObject::StablyNamed(guid) => {
                match (!h.has_rep_layout)
                    .then(|| sub_rpcs(&payload))
                    .flatten()
                    .filter(|calls| !calls.is_empty())
                {
                    Some(calls) => {
                        out.extend(calls.into_iter().map(|(n, p)| Item::SubRpc(guid.0, n, p)));
                    }
                    None => out.push(Item::SubObject(guid.0)),
                }
                continue;
            }
            other => panic!("{}: server block of {other:?}", class.name),
        }
        if h.has_rep_layout {
            out.push(Item::Props);
            continue;
        }
        let mut p = payload.reader();
        while p.remaining() > 0 {
            let f = read_field_header(&mut p, class).unwrap();
            let params = take(&mut p, f.payload_bits);
            let info = rpc_info(class.name, f.index).expect("field is an RPC");
            out.push(Item::Rpc(info.name, params));
        }
    }
    out
}

/// The actor's property tape in a whole server bunch of an actor of class `T` (an open or an
/// update); `None` when the bunch carries no property block of the actor.
pub fn actor_props<T: ReplicatedClass>(d: &Delivered) -> Option<FieldUpdates<T>> {
    let mut r = d.data.reader();
    if d.open {
        read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
        if T::CLASS.name == "MMOPlayerController_C" {
            PlayerControllerInit::read(&mut r).unwrap();
        }
    }
    while r.remaining() > 0 {
        let h = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
        let payload = take(&mut r, h.payload_bits);
        if matches!(h.object, ContentObject::Actor) && h.has_rep_layout {
            return Some(T::read_props(&mut payload.reader(), &mut AnyRefs).unwrap());
        }
    }
    None
}

/// The bits of the actor's property tape in a whole server update bunch: bytes (the last one padded
/// with zeros) and bit count, as `ro-pcap walk-zone --pawn-props` prints a captured one.
pub fn actor_tape(d: &Delivered) -> Option<(Vec<u8>, usize)> {
    assert!(!d.open, "an update");
    let mut r = d.data.reader();
    while r.remaining() > 0 {
        let h = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
        let mut w = BitWriter::new();
        for _ in 0..h.payload_bits {
            w.write_bit(r.read_bit().unwrap());
        }
        if matches!(h.object, ContentObject::Actor) && h.has_rep_layout {
            return Some((w.finish(false), h.payload_bits));
        }
    }
    None
}

/// Reads `n` bits into their own buffer.
pub fn take(r: &mut BitReader<'_>, n: usize) -> Bits {
    let mut w = BitWriter::new();
    for _ in 0..n {
        w.write_bit(r.read_bit().unwrap());
    }
    Bits::from_writer(w)
}

/// Decodes an RPC's parameters with every bit used.
pub fn decode<R: Rpc>(params: &Bits) -> R {
    let mut r = params.reader();
    let value = R::read_params(&mut r, &mut AnyRefs).unwrap();
    assert_eq!(r.remaining(), 0, "{}: bits left", R::INFO.name);
    value
}
