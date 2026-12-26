//! UDP fixtures (Phase 1 Task 17): handshake packets, packet headers and actor-channel bunches of
//! the captured zone sessions, with NetGUID normalization.
//!
//! Inputs: pcapng captures (checked by [`crate::check_capture`]) and the prototype's `data/`
//! directory ([`prototype`]). Output, written by [`crate::convert`]:
//!
//! - `udp-packets.jsonl`: every datagram of each session's first [`JOIN_WINDOW_NS`] (stateless
//!   handshake and the NMT join), and every datagram that carries a bunch of `udp-bunches.jsonl`.
//! - `udp-bunches.jsonl`: every bunch of the data packets of `udp-packets.jsonl`, with its role:
//!   `control` (control channel), `actor_open` (the reference session's opens of its own
//!   PlayerController, pawn and PlayerState, of `SocialGameState_C` and of the Dorion level
//!   actors including `WorldSettings`), `pc_sequence` (the bunches of the prototype's
//!   `docs/pc-rpc-sequence.md` "Sequence"), or `packet_mate` (another bunch that travels in one of
//!   those datagrams, kept so that every packet reassembles from its records).
//!
//! The bits stored are the capture's bits after sanitization: handshake cookies are replaced
//! (their first four bytes, the initial packet sequences, stay), the NMT Login and Challenge
//! strings as in Phase 0, the character names and the character, title owner and clan ids the
//! prototype's walker decoded in actor opens at their exact positions, and every identity the
//! sanitizer knows wherever it occurs at any bit offset of a bunch payload. Headers never
//! change; the conversion proves it, and it scans every datagram and every merged partial
//! payload for the originals.
//!
//! NetGUIDs are read at exact positions only ([`guids`]). Their normalized index is the order of
//! first use within a session over the control, actor_open and pc_sequence bunches; packet
//! mates list their NetGUIDs without an index.

pub(crate) mod capture;
mod guids;
mod prototype;
pub(crate) mod session;
pub(crate) mod walk;

use crate::ConvertError;
use crate::guard::check_capture;
use crate::sanitize::{Kind, Sanitizer, Sweeper, nmt};
use guids::{BlockPlan, Found, NewActor};
use prototype::WalkValue;
use ro_bitstream::BitWriter;
use ro_protocol::Dir;
use ro_protocol::packet::{BunchHeader, ENAME_ACTOR, ENAME_CONTROL, MAX_CHSEQUENCE};
use ro_protocol::ue::Name;
use serde::Serialize;
use session::Session;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use walk::{Parsed, get_bits, parse, put_bits};

/// Length of the join window per session: the brief's "first 2 s" (handshake and NMT join).
pub const JOIN_WINDOW_NS: u128 = 2_000_000_000;

/// Cookie bytes that hold the initial packet sequences (bytes 0..2 the server's, 2..4 the
/// client's, `StatelessConnectHandlerComponent`; catalog `HandshakePacket.cookie`). They stay,
/// because every packet header of the session shows them anyway.
const COOKIE_SEQUENCE_BYTES: usize = 4;

/// Name prefix of a class default object (`UClass::GetDefaultObjectName`), the archetype of a
/// spawned blueprint actor.
const ARCHETYPE_PREFIX: &str = "Default__";

/// Record counts the UDP inputs are expected to give; any difference stops the conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UdpExpected {
    /// Zone sessions found in the captures.
    pub sessions: usize,
    /// Records of `udp-packets.jsonl`.
    pub packets: usize,
    /// Records of `udp-bunches.jsonl`.
    pub bunches: usize,
}

impl UdpExpected {
    /// The Task 17 inputs: the 8 captured zone sessions (catalog/udp/facts.toml "8 of 8
    /// sessions") of the four 2026-12-04 and 2026-12-06 captures.
    pub const BRIEF: Self = Self {
        sessions: 8,
        packets: 240,
        bunches: 368,
    };
}

/// The UDP part of a conversion.
#[derive(Debug, Clone)]
pub struct UdpOptions {
    /// pcapng captures with zone sessions.
    pub captures: Vec<PathBuf>,
    /// The prototype's `data/` directory.
    pub data: PathBuf,
    /// Counts to verify, if any.
    pub expected: Option<UdpExpected>,
    /// Written as `udp-packets.min_samples`.
    pub min_samples_packets: usize,
    /// Written as `udp-bunches.min_samples`.
    pub min_samples_bunches: usize,
}

impl UdpOptions {
    /// The brief's settings: counts verified, every record is a sample.
    #[must_use]
    pub fn brief(captures: Vec<PathBuf>, data: PathBuf) -> Self {
        Self {
            captures,
            data,
            expected: Some(UdpExpected::BRIEF),
            min_samples_packets: UdpExpected::BRIEF.packets,
            min_samples_bunches: UdpExpected::BRIEF.bunches,
        }
    }
}

/// What the UDP part wrote.
#[derive(Debug, Clone, Default)]
pub struct UdpSummary {
    /// Zone sessions.
    pub sessions: usize,
    /// Records of `udp-packets.jsonl`.
    pub packets: usize,
    /// Records of `udp-bunches.jsonl`.
    pub bunches: usize,
    /// Copies of a session seen on a second capture interface.
    pub duplicate_flows: usize,
    /// Bunch records per role.
    pub roles: BTreeMap<&'static str, usize>,
    /// `<capture>#<first frame>` of every session, in session order.
    pub session_refs: Vec<String>,
}

#[derive(Serialize)]
pub(crate) struct HandshakeJson {
    session_id: u8,
    client_id: u8,
    restart_handshake: bool,
    min_version: u8,
    cur_version: u8,
    packet_type: u8,
    sent_count: u8,
    network_version: Option<u32>,
    network_features: Option<u16>,
    secret_id: Option<u8>,
    timestamp: Option<f64>,
    timestamp_bits: Option<u64>,
    cookie: Option<String>,
    orig_cookie: Option<String>,
    random_padding: String,
}

#[derive(Serialize)]
pub(crate) struct DataJson {
    session_id: u8,
    client_id: u8,
    history_word_count_code: u8,
    acked_seq: u16,
    seq: u16,
    history: Vec<u32>,
    acked_history_seq: u16,
    has_packet_info: bool,
    jitter_clock_ms: Option<u32>,
    has_server_frame_time: bool,
    server_frame_time_ms: Option<u8>,
    bunches: usize,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum HeaderJson {
    Handshake(HandshakeJson),
    Data(DataJson),
}

#[derive(Serialize)]
pub(crate) struct PacketRow {
    session: usize,
    dir: &'static str,
    kind: &'static str,
    window: &'static str,
    t_us: u128,
    bits: usize,
    hex: String,
    header: HeaderJson,
    source_ref: String,
}

#[derive(Serialize)]
pub(crate) struct BunchRow {
    session: usize,
    dir: &'static str,
    channel: u32,
    channel_name: &'static str,
    role: &'static str,
    class: Option<String>,
    open: bool,
    close: bool,
    close_reason: Option<u8>,
    reliable: bool,
    partial: bool,
    partial_initial: bool,
    partial_custom_exports_final: bool,
    partial_final: bool,
    ch_seq: Option<u32>,
    has_package_map_exports: bool,
    has_must_be_mapped_guids: bool,
    is_replication_paused: bool,
    data_bits: u32,
    bits: usize,
    hex: String,
    guid_map: Vec<(u64, Option<u64>)>,
    index: usize,
    source_ref: String,
}

/// What the UDP part produced, before writing.
pub(crate) struct UdpOutput {
    pub(crate) packets: Vec<PacketRow>,
    pub(crate) bunches: Vec<BunchRow>,
    /// Sanitized datagrams, for the leak scan.
    pub(crate) datagrams: Vec<Vec<u8>>,
    /// Sanitized payloads of the written logical bunches, merged over their pieces, for the
    /// leak scan (an identity can straddle two pieces).
    pub(crate) streams: Vec<Vec<u8>>,
    pub(crate) summary: UdpSummary,
}

fn layout_err(source_ref: String, reason: &'static str) -> ConvertError {
    ConvertError::Layout { source_ref, reason }
}

fn dir_text(dir: Dir) -> &'static str {
    match dir {
        Dir::C2S => "c2s",
        Dir::S2C => "s2c",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChannelKind {
    Control,
    Actor,
}

impl ChannelKind {
    fn name(self) -> &'static str {
        match self {
            Self::Control => "Control",
            Self::Actor => "Actor",
        }
    }
}

/// Packet index and bunch index within the session.
type PieceId = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    ActorOpen,
    PcSequence,
    Control,
    PacketMate,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Self::ActorOpen => "actor_open",
            Self::PcSequence => "pc_sequence",
            Self::Control => "control",
            Self::PacketMate => "packet_mate",
        }
    }
}

/// One session while it is worked on.
struct Work {
    session: Session,
    parsed: Vec<Parsed>,
    kinds: HashMap<PieceId, ChannelKind>,
    /// Logical bunches: the pieces of a partial bunch, or one piece.
    logical: Vec<Vec<PieceId>>,
    logical_of: HashMap<PieceId, usize>,
    roles: HashMap<PieceId, Role>,
    /// Content blocks of the PC sequence row that describes a logical bunch.
    plans: HashMap<usize, Vec<BlockPlan>>,
    /// The open of `pcap-actor-opens-walk.jsonl` (index into `Prototype::opens`) per logical
    /// bunch. Ordered by the logical bunch's index, which `walk_session` assigns when the bunch
    /// completes (a whole bunch at its piece, a partial one at its final piece) in datagram order:
    /// the walked identities are replaced in this order, and a replacement is drawn when its
    /// original is first seen, so every run draws the same values (and every later draw of the
    /// shared generator, such as the cookies and NMT strings of the later sessions, follows the
    /// same way).
    walks: BTreeMap<usize, usize>,
    /// Content position of that open's payload, found while the bits were still captured.
    walk_payload: HashMap<usize, usize>,
    reference: bool,
    fixture: Vec<bool>,
}

impl Work {
    fn bunch(&self, id: PieceId) -> Option<&walk::Bunch> {
        match self.parsed.get(id.0)? {
            Parsed::Data { bunches, .. } => bunches.get(id.1),
            Parsed::Handshake { .. } => None,
        }
    }

    fn source_ref(&self, packet: usize) -> String {
        self.session
            .source_ref(self.session.packets.get(packet).map_or(0, |p| p.frame))
    }

    fn frame(&self, packet: usize) -> u64 {
        self.session.packets.get(packet).map_or(0, |p| p.frame)
    }

    fn dir(&self, packet: usize) -> Dir {
        self.session.packets.get(packet).map_or(Dir::S2C, |p| p.dir)
    }
}

fn read_sessions(captures: &[PathBuf]) -> Result<(Vec<Session>, usize), ConvertError> {
    let mut all = Vec::new();
    let mut duplicates = 0;
    for path in captures {
        let (canonical, bytes) = check_capture(path)?;
        let datagrams = capture::read_datagrams(&bytes)?;
        let name = canonical
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (sessions, dups) = session::find_sessions(&name, &datagrams);
        duplicates += dups;
        all.extend(sessions);
    }
    all.sort_by(|a, b| {
        a.start_ns
            .cmp(&b.start_ns)
            .then_with(|| a.file.cmp(&b.file))
    });
    Ok((all, duplicates))
}

fn channel_kind(name: &Name) -> Option<ChannelKind> {
    match name {
        Name::Hardcoded(i) if *i == ENAME_CONTROL => Some(ChannelKind::Control),
        Name::Hardcoded(i) if *i == ENAME_ACTOR => Some(ChannelKind::Actor),
        _ => None,
    }
}

/// Parses every datagram, names every bunch's channel and assembles partial bunches.
fn walk_session(session: Session, reference: bool) -> Result<Work, ConvertError> {
    let mut parsed = Vec::with_capacity(session.packets.len());
    for p in &session.packets {
        if p.truncated {
            return Err(layout_err(
                session.source_ref(p.frame),
                "datagram truncated in the capture",
            ));
        }
        parsed.push(
            parse(&p.bytes, p.dir).map_err(|e| layout_err(session.source_ref(p.frame), e.0))?,
        );
    }
    let mut work = Work {
        session,
        parsed,
        kinds: HashMap::new(),
        logical: Vec::new(),
        logical_of: HashMap::new(),
        roles: HashMap::new(),
        plans: HashMap::new(),
        walks: BTreeMap::new(),
        walk_payload: HashMap::new(),
        reference,
        fixture: Vec::new(),
    };
    let mut names: HashMap<u32, ChannelKind> = HashMap::new();
    // Open partial chains per direction and channel: pieces, reliable, last ChSequence.
    type Chain = (Vec<PieceId>, bool, Option<u32>);
    let mut chains: HashMap<(Dir, u32), Chain> = HashMap::new();
    for (pi, p) in work.parsed.iter().enumerate() {
        let Parsed::Data { bunches, .. } = p else {
            continue;
        };
        let dir = work.session.packets.get(pi).map_or(Dir::S2C, |x| x.dir);
        let frame = work.session.packets.get(pi).map_or(0, |x| x.frame);
        for (bi, b) in bunches.iter().enumerate() {
            let h = &b.header;
            let id = (pi, bi);
            let key = (dir, h.ch_index);
            // A channel's type is named by its open and its reliable bunches, in either
            // direction; a bunch whose channel was never named here keeps no type (an error
            // only if the bunch is written, see `rows`).
            let kind = match &h.ch_name {
                Some(name) => Some(channel_kind(name).ok_or_else(|| {
                    layout_err(
                        work.session.source_ref(frame),
                        "channel name is neither Control nor Actor",
                    )
                })?),
                None => names.get(&h.ch_index).copied(),
            };
            if let Some(kind) = kind {
                names.insert(h.ch_index, kind);
                work.kinds.insert(id, kind);
            }
            if opens_mid_chain(h.partial, h.partial_initial, h.open) {
                return Err(layout_err(
                    work.session.source_ref(frame),
                    "a continuation piece of a partial bunch opens its channel",
                ));
            }
            let mut done: Option<Vec<PieceId>> = None;
            if !h.partial {
                done = Some(vec![id]);
            } else if h.partial_initial {
                chains.insert(key, (vec![id], h.reliable, h.ch_sequence));
                if h.partial_final {
                    done = chains.remove(&key).map(|c| c.0);
                }
            } else if let Some((pieces, reliable, last)) = chains.get_mut(&key) {
                let next = last.map(|s| (s + 1) % MAX_CHSEQUENCE);
                if *reliable == h.reliable && (!h.reliable || next == h.ch_sequence) {
                    pieces.push(id);
                    *last = h.ch_sequence;
                    if h.partial_final {
                        done = chains.remove(&key).map(|c| c.0);
                    }
                }
            }
            if let Some(pieces) = done {
                let n = work.logical.len();
                for piece in &pieces {
                    work.logical_of.insert(*piece, n);
                }
                work.logical.push(pieces);
            }
        }
    }
    Ok(work)
}

/// Finds the logical bunch whose first piece matches.
fn find_logical(
    work: &Work,
    matches: impl Fn(PieceId, Dir, u64, &BunchHeader) -> bool,
) -> Vec<usize> {
    work.logical
        .iter()
        .enumerate()
        .filter(|(_, pieces)| {
            pieces.first().is_some_and(|id| {
                work.bunch(*id)
                    .is_some_and(|b| matches(*id, work.dir(id.0), work.frame(id.0), &b.header))
            })
        })
        .map(|(i, _)| i)
        .collect()
}

/// Gives the reference session's bunches their roles and the prototype's NetGUID values.
fn assign_roles(work: &mut Work, proto: &prototype::Prototype) -> Result<(), ConvertError> {
    let err = |reason| layout_err(proto.reference.clone(), reason);
    for lt in proto.lifetimes.iter().filter(|l| l.selected) {
        let found = find_logical(work, |_, dir, frame, h| {
            dir == Dir::S2C && h.open && h.ch_index == lt.channel && frame == lt.open_frame
        });
        let [one] = found.as_slice() else {
            return Err(err(
                "a selected actor open is not in the capture exactly once",
            ));
        };
        for id in work.logical.get(*one).cloned().unwrap_or_default() {
            work.roles.insert(id, Role::ActorOpen);
        }
    }
    for row in &proto.rpc_rows {
        let dir = if row.c2s { Dir::C2S } else { Dir::S2C };
        let found = find_logical(work, |id, d, frame, h| {
            d == dir
                && h.ch_index == row.channel
                && match row.ch_seq {
                    Some(seq) => h.ch_sequence == Some(seq) && frame == row.first_frame,
                    None => !h.reliable && frame == row.frame && id.1 == row.bunch_index,
                }
        });
        let [one] = found.as_slice() else {
            return Err(err(
                "a PC sequence bunch is not in the capture exactly once",
            ));
        };
        let pieces = work.logical.get(*one).cloned().unwrap_or_default();
        if pieces.last().map(|id| work.frame(id.0)) != Some(row.frame) {
            return Err(err("a PC sequence bunch ends in another frame"));
        }
        for id in pieces {
            work.roles.entry(id).or_insert(Role::PcSequence);
        }
        if !row.blocks.is_empty() && work.plans.insert(*one, row.blocks.clone()).is_some() {
            return Err(err("two PC sequence rows describe one bunch"));
        }
    }
    for (n, open) in proto.opens.iter().enumerate() {
        let found = find_logical(work, |_, dir, frame, h| {
            dir == Dir::S2C && h.open && h.ch_index == open.channel && frame == open.frame
        });
        // An open the walk decoded but the capture does not hold as one complete bunch (a
        // continuation piece lost or merged elsewhere) would keep its identities unreplaced.
        let [one] = found.as_slice() else {
            return Err(err(
                "a walked actor open is not in the capture exactly once",
            ));
        };
        work.walks.insert(*one, n);
    }
    Ok(())
}

fn mark_fixture(work: &mut Work) {
    let n = work.session.packets.len();
    let mut fixture = vec![false; n];
    for (i, p) in work.session.packets.iter().enumerate() {
        if p.t_ns < JOIN_WINDOW_NS {
            fixture[i] = true;
        }
    }
    for id in work.roles.keys() {
        if let Some(slot) = fixture.get_mut(id.0) {
            *slot = true;
        }
    }
    work.fixture = fixture;
}

fn nmt_name(index: u8) -> &'static str {
    if index == ro_protocol::nmt::Login::INDEX {
        "Login"
    } else if index == ro_protocol::nmt::Challenge::INDEX {
        "Challenge"
    } else {
        ""
    }
}

/// First pass: the fields the layouts name (handshake cookies, NMT Login and Challenge).
fn sanitize_known(work: &mut Work, sanitizer: &mut Sanitizer) -> Result<(), ConvertError> {
    for pi in 0..work.session.packets.len() {
        if !work.fixture.get(pi).copied().unwrap_or(false) {
            continue;
        }
        let source_ref = work.source_ref(pi);
        let parsed = work.parsed.get(pi).cloned();
        let Some(packet) = work.session.packets.get_mut(pi) else {
            continue;
        };
        match parsed {
            Some(Parsed::Handshake {
                stateless,
                packet: mut hp,
                ..
            }) => {
                for cookie in [&mut hp.cookie, &mut hp.orig_cookie].into_iter().flatten() {
                    // The InitialPacket's cookie is zero filler (PacketSizeFiller): no value.
                    if cookie.iter().all(|b| *b == 0) {
                        continue;
                    }
                    let new = sanitizer.replace_binary(
                        cookie,
                        COOKIE_SEQUENCE_BYTES,
                        Kind::HandshakeCookie,
                    );
                    cookie.copy_from_slice(&new);
                }
                let mut w = BitWriter::new();
                stateless
                    .encode(&mut w)
                    .and_then(|()| hp.encode(&mut w))
                    .map_err(|_| layout_err(source_ref.clone(), "handshake does not encode"))?;
                let bytes = w.finish(true);
                if bytes.len() != packet.bytes.len() {
                    return Err(layout_err(
                        source_ref,
                        "sanitized handshake changed its size",
                    ));
                }
                packet.bytes = bytes;
            }
            Some(Parsed::Data { bunches, .. }) => {
                for (bi, b) in bunches.iter().enumerate() {
                    if work.kinds.get(&(pi, bi)) != Some(&ChannelKind::Control) {
                        continue;
                    }
                    let bits = b.end - b.data_start;
                    let mut data = get_bits(&packet.bytes, b.data_start, bits)
                        .ok_or_else(|| layout_err(source_ref.clone(), "bunch bits"))?;
                    let Some(index) = data.first().copied() else {
                        continue;
                    };
                    nmt::sanitize_body(sanitizer, nmt_name(index), index, &mut data, bits)
                        .map_err(|e| layout_err(source_ref.clone(), e.0))?;
                    put_bits(&mut packet.bytes, b.data_start, &data, bits)
                        .ok_or_else(|| layout_err(source_ref.clone(), "bunch bits"))?;
                }
            }
            None => {}
        }
    }
    Ok(())
}

/// Replaces every known original in `data` at each of the eight bit offsets.
fn sweep_bits(sweeper: &Sweeper, sanitizer: &mut Sanitizer, data: &mut [u8], bits: usize) {
    for k in 0..8usize.min(bits) {
        let whole = (bits - k) / 8;
        let Some(mut view) = get_bits(data, k, whole * 8) else {
            continue;
        };
        for (a, b) in sweeper.sweep(sanitizer, &mut view) {
            if let Some(chunk) = view.get(a..b) {
                let _ = put_bits(data, k + a * 8, chunk, (b - a) * 8);
            }
        }
    }
}

/// Second pass: the token net over every FString position and the sweep of every known
/// original, in every bunch payload of the fixture packets.
fn sanitize_payloads(
    work: &mut Work,
    sweeper: &Sweeper,
    sanitizer: &mut Sanitizer,
) -> Result<(), ConvertError> {
    for pi in 0..work.session.packets.len() {
        if !work.fixture.get(pi).copied().unwrap_or(false) {
            continue;
        }
        let source_ref = work.source_ref(pi);
        let Some(Parsed::Data { bunches, .. }) = work.parsed.get(pi) else {
            continue;
        };
        let Some(packet) = work.session.packets.get_mut(pi) else {
            continue;
        };
        for b in bunches {
            let bits = b.end - b.data_start;
            let mut data = get_bits(&packet.bytes, b.data_start, bits)
                .ok_or_else(|| layout_err(source_ref.clone(), "bunch bits"))?;
            nmt::net_over_bit_positions(sanitizer, &mut data, bits, 0);
            sweep_bits(sweeper, sanitizer, &mut data, bits);
            put_bits(&mut packet.bytes, b.data_start, &data, bits)
                .ok_or_else(|| layout_err(source_ref.clone(), "bunch bits"))?;
        }
    }
    Ok(())
}

/// Proves that sanitization changed payload bits and cookies only.
fn prove_headers_unchanged(work: &Work) -> Result<(), ConvertError> {
    for (pi, packet) in work.session.packets.iter().enumerate() {
        if !work.fixture.get(pi).copied().unwrap_or(false) {
            continue;
        }
        let source_ref = work.source_ref(pi);
        let now =
            parse(&packet.bytes, packet.dir).map_err(|e| layout_err(source_ref.clone(), e.0))?;
        let same = match (work.parsed.get(pi), &now) {
            (
                Some(Parsed::Handshake {
                    stateless,
                    packet: before,
                    bits,
                }),
                Parsed::Handshake {
                    stateless: s2,
                    packet: after,
                    bits: b2,
                },
            ) => {
                let mut expected = before.clone();
                expected.cookie = after.cookie;
                expected.orig_cookie = after.orig_cookie;
                stateless == s2 && bits == b2 && &expected == after
            }
            (Some(before), after) => before == after,
            (None, _) => false,
        };
        if !same {
            return Err(layout_err(source_ref, "sanitization changed a header"));
        }
    }
    Ok(())
}

/// Where one piece sits in the payload streams of its logical bunch.
struct Span {
    id: PieceId,
    /// First payload bit of the piece in its datagram.
    data_start: usize,
    /// First bit in the full stream (all piece payloads).
    full_start: usize,
    /// Payload bits of the piece.
    len: usize,
    /// First bit in the content stream (payloads without their export blocks).
    content_start: usize,
    /// Bits of the piece's export block.
    export_bits: usize,
}

/// The payload of a logical bunch, merged over its pieces.
struct Stream {
    spans: Vec<Span>,
    full: Vec<u8>,
    full_bits: usize,
    content: Vec<u8>,
    content_bits: usize,
    /// NetGUIDs of the export blocks (full-stream positions).
    exports: Vec<Found>,
    /// Exported object names by NetGUID.
    names: Vec<(u64, String)>,
}

impl Stream {
    fn full_of_content(&self, pos: usize) -> Option<usize> {
        self.spans
            .iter()
            .find(|s| s.content_start <= pos && pos < s.content_start + (s.len - s.export_bits))
            .map(|s| s.full_start + s.export_bits + (pos - s.content_start))
    }

    fn span_of_full(&self, pos: usize) -> Option<&Span> {
        self.spans
            .iter()
            .find(|s| s.full_start <= pos && pos < s.full_start + s.len)
    }

    /// Datagram and bit of a content position.
    fn packet_bit_of_content(&self, pos: usize) -> Option<(usize, usize)> {
        let full = self.full_of_content(pos)?;
        let span = self.span_of_full(full)?;
        Some((span.id.0, span.data_start + (full - span.full_start)))
    }
}

fn stream(work: &Work, index: usize) -> Result<Stream, ConvertError> {
    let pieces = work.logical.get(index).cloned().unwrap_or_default();
    let first = pieces.first().copied().unwrap_or_default();
    let source_ref = work.source_ref(first.0);
    let err = |reason: &'static str| layout_err(source_ref.clone(), reason);
    let mut full = BitWriter::new();
    let mut content = BitWriter::new();
    let mut out = Stream {
        spans: Vec::new(),
        full: Vec::new(),
        full_bits: 0,
        content: Vec::new(),
        content_bits: 0,
        exports: Vec::new(),
        names: Vec::new(),
    };
    for id in &pieces {
        let b = work.bunch(*id).ok_or_else(|| err("bunch"))?;
        let bits = b.end - b.data_start;
        let bytes = work
            .session
            .packets
            .get(id.0)
            .map_or(&[][..], |x| x.bytes.as_slice());
        let data = get_bits(bytes, b.data_start, bits).ok_or_else(|| err("bunch bits"))?;
        let base = full.num_bits();
        let mut export_bits = 0;
        if b.header.has_package_map_exports {
            let ex = guids::read_exports(&data, bits, base).map_err(|e| err(e.0))?;
            export_bits = ex.bits;
            out.exports.extend(ex.guids);
            out.names.extend(ex.names);
        }
        out.spans.push(Span {
            id: *id,
            data_start: b.data_start,
            full_start: base,
            len: bits,
            content_start: content.num_bits(),
            export_bits,
        });
        full.write_raw_bits(&data, bits)
            .map_err(|_| err("bunch bits"))?;
        let rest =
            get_bits(&data, export_bits, bits - export_bits).ok_or_else(|| err("bunch bits"))?;
        content
            .write_raw_bits(&rest, bits - export_bits)
            .map_err(|_| err("bunch bits"))?;
    }
    out.full_bits = full.num_bits();
    out.full = full.finish(false);
    out.content_bits = content.num_bits();
    out.content = content.finish(false);
    Ok(out)
}

/// Content positions where `pattern` (`bits` long) occurs.
fn occurrences(data: &[u8], data_bits: usize, pattern: &[u8], bits: usize) -> Vec<usize> {
    let Some(last) = data_bits.checked_sub(bits) else {
        return Vec::new();
    };
    let Some(head) = get_bits(pattern, 0, bits.min(32)) else {
        return Vec::new();
    };
    (0..=last)
        .filter(|pos| {
            get_bits(data, *pos, bits.min(32)).is_some_and(|b| b == head)
                && get_bits(data, *pos, bits).is_some_and(|b| b == pattern)
        })
        .collect()
}

/// Writes `n` bits of `data` at content position `pos` of the logical bunch into its datagrams.
fn write_content(work: &mut Work, st: &Stream, pos: usize, data: &[u8], n: usize) -> Option<()> {
    for i in 0..n {
        let (packet, bit) = st.packet_bit_of_content(pos + i)?;
        let value = get_bits(data, i, 1)?;
        let bytes = &mut work.session.packets.get_mut(packet)?.bytes;
        put_bits(bytes, bit, &value, 1)?;
    }
    Some(())
}

/// Replaces the identities the prototype's walk decoded at their exact positions (character
/// names, character, title owner and clan ids); records where the walk's payload starts.
fn sanitize_walked_identities(
    work: &mut Work,
    proto: &prototype::Prototype,
    sanitizer: &mut Sanitizer,
) -> Result<(), ConvertError> {
    let walked: Vec<(usize, usize)> = work.walks.iter().map(|(l, w)| (*l, *w)).collect();
    for (logical, walk_index) in walked {
        let touches_fixture = work.logical.get(logical).is_some_and(|pieces| {
            pieces
                .iter()
                .any(|id| work.fixture.get(id.0).copied().unwrap_or(false))
        });
        let Some(open) = proto.opens.get(walk_index) else {
            continue;
        };
        if !touches_fixture {
            continue;
        }
        let st = stream(work, logical)?;
        let first = work
            .logical
            .get(logical)
            .and_then(|p| p.first().copied())
            .unwrap_or_default();
        let source_ref = work.source_ref(first.0);
        let err = |reason: &'static str| layout_err(source_ref.clone(), reason);
        let found = occurrences(
            &st.content,
            st.content_bits,
            &open.payload,
            open.payload_bits,
        );
        let [payload_pos] = found.as_slice() else {
            return Err(err("the walk's payload is not in the bunch exactly once"));
        };
        work.walk_payload.insert(logical, *payload_pos);
        for field in &open.fields {
            let pos = payload_pos + field.value_bit_start;
            match &field.value {
                WalkValue::Guid(_) => {}
                WalkValue::Name(text) => {
                    let len = get_bits(&st.content, pos, 32)
                        .and_then(|b| b.try_into().ok())
                        .map(i32::from_le_bytes)
                        .ok_or_else(|| err("name length"))?;
                    // A UTF-16 name (negative length) has no sanitizer layout here.
                    let chars = usize::try_from(len)
                        .map_err(|_| err("a UTF-16 character name"))?
                        .checked_sub(1)
                        .ok_or_else(|| err("empty character name"))?;
                    let original = get_bits(&st.content, pos + 32, chars * 8)
                        .ok_or_else(|| err("name bits"))?;
                    if original != text.as_bytes() {
                        return Err(err(
                            "a character name differs from the walk at its position",
                        ));
                    }
                    let replacement = sanitizer.replace(&original, Kind::PlayerName);
                    write_content(work, &st, pos + 32, &replacement, chars * 8)
                        .ok_or_else(|| err("name bits"))?;
                }
                WalkValue::Id(value) => {
                    let raw = get_bits(&st.content, pos, 32)
                        .and_then(|b| b.try_into().ok())
                        .map(i32::from_le_bytes)
                        .ok_or_else(|| err("id bits"))?;
                    if i64::from(raw) != *value {
                        return Err(err("an id differs from the walk at its position"));
                    }
                    // 0 and -1 are "none", not identities (as in the TCP fixtures).
                    if raw == 0 || raw == -1 {
                        continue;
                    }
                    let id = u32::try_from(raw).map_err(|_| err("a negative id"))?;
                    let text = sanitizer.replace(id.to_string().as_bytes(), Kind::BinaryId);
                    let synthetic = std::str::from_utf8(&text)
                        .ok()
                        .and_then(|t| t.parse::<u32>().ok())
                        .ok_or_else(|| err("id replacement"))?;
                    write_content(work, &st, pos, &synthetic.to_le_bytes(), 32)
                        .ok_or_else(|| err("id bits"))?;
                }
            }
        }
    }
    Ok(())
}

/// Compares the `SerializeNewActor` read from a walked open with the prototype's walk of it. A
/// bunch without one is not the open the walk decoded, so the walk's identity positions do not
/// apply to it: an error, not a pass (fail closed, G-Q-32).
fn check_new_actor(mine: Option<&NewActor>, theirs: &NewActor) -> Result<(), &'static str> {
    match mine {
        None => Err("a walked open carries no SerializeNewActor"),
        Some(m) if m != theirs => Err("SerializeNewActor differs from the prototype's walk"),
        Some(_) => Ok(()),
    }
}

/// Whether a piece continues a partial bunch and still opens its channel. The engine sets `bOpen`
/// on the first piece only (UE 5.8 DataChannel.cpp:1475, `NextBunch->bOpen &= (PartialNum == 0)`),
/// and the conversion locates an open and its walked identities by its first piece; such a piece
/// would put an open where none is expected.
fn opens_mid_chain(partial: bool, partial_initial: bool, open: bool) -> bool {
    partial && !partial_initial && open
}

/// NetGUIDs of one logical bunch, with the piece each one belongs to, each read at its exact
/// position.
fn logical_guids(
    work: &Work,
    proto: &prototype::Prototype,
    index: usize,
    class: Option<&str>,
) -> Result<(Vec<(PieceId, u64)>, Stream), ConvertError> {
    let st = stream(work, index)?;
    let first = work
        .logical
        .get(index)
        .and_then(|p| p.first().copied())
        .unwrap_or_default();
    let source_ref = work.source_ref(first.0);
    let err = |reason: &'static str| layout_err(source_ref.clone(), reason);
    let first_header = &work.bunch(first).ok_or_else(|| err("bunch"))?.header;
    let opens_actor = first_header.open
        && work.dir(first.0) == Dir::S2C
        && work.kinds.get(&first) == Some(&ChannelKind::Actor);
    let start = guids::read_content(
        &st.content,
        st.content_bits,
        first_header.has_must_be_mapped_guids,
        opens_actor,
    )
    .map_err(|e| err(e.0))?;
    let mut in_content = start.guids.clone();
    if let Some(plan) = work.plans.get(&index) {
        in_content.extend(
            guids::walk_blocks(
                &st.content,
                st.content_bits,
                start.blocks_start,
                work.dir(first.0) == Dir::S2C,
                plan,
            )
            .map_err(|e| err(e.0))?,
        );
    }
    if let Some(open) = work.walks.get(&index).and_then(|w| proto.opens.get(*w)) {
        let mine = start.new_actor.clone();
        let theirs = NewActor {
            actor: open.actor,
            archetype: open.archetype,
            level: open.level,
        };
        check_new_actor(mine.as_ref(), &theirs).map_err(err)?;
        let payload = *work
            .walk_payload
            .get(&index)
            .ok_or_else(|| err("the walk's payload was not located"))?;
        for field in &open.fields {
            if let WalkValue::Guid(guid) = field.value {
                let pos = payload + field.value_bit_start;
                if guid != 0 {
                    if !guids::guid_at(&st.content, st.content_bits, pos, guid) {
                        return Err(err("a property NetGUID is not at the walk's position"));
                    }
                    in_content.push(Found { pos, guid });
                }
            }
        }
    }
    // Class check: the archetype a dynamic actor is spawned from is `Default__<class>`.
    if let (
        Some(NewActor {
            archetype: Some(archetype),
            ..
        }),
        Some(class),
    ) = (&start.new_actor, class)
        && let Some((_, name)) = st.names.iter().find(|(g, _)| g == archetype)
        && name.starts_with(ARCHETYPE_PREFIX)
        && name.strip_prefix(ARCHETYPE_PREFIX) != Some(class)
    {
        return Err(err("the archetype export names another class"));
    }
    let mut found = st.exports.clone();
    for f in in_content {
        let pos = st
            .full_of_content(f.pos)
            .ok_or_else(|| err("NetGUID outside the bunch"))?;
        found.push(Found { pos, guid: f.guid });
    }
    found.sort_by_key(|f| f.pos);
    let mut out: Vec<(PieceId, u64)> = Vec::new();
    for f in found {
        let span = st
            .span_of_full(f.pos)
            .ok_or_else(|| err("NetGUID outside the bunch"))?;
        if !out.iter().any(|(id, g)| *id == span.id && *g == f.guid) {
            out.push((span.id, f.guid));
        }
    }
    Ok((out, st))
}

/// NetGUIDs of a piece that belongs to no complete logical bunch: its exports only.
fn orphan_guids(work: &Work, id: PieceId) -> Result<Vec<(PieceId, u64)>, ConvertError> {
    let source_ref = work.source_ref(id.0);
    let b = work
        .bunch(id)
        .ok_or_else(|| layout_err(source_ref.clone(), "bunch"))?;
    if !b.header.has_package_map_exports {
        return Ok(Vec::new());
    }
    let bytes = work
        .session
        .packets
        .get(id.0)
        .map_or(&[][..], |x| x.bytes.as_slice());
    let bits = b.end - b.data_start;
    let data = get_bits(bytes, b.data_start, bits)
        .ok_or_else(|| layout_err(source_ref.clone(), "bunch bits"))?;
    let ex = guids::read_exports(&data, bits, 0).map_err(|e| layout_err(source_ref, e.0))?;
    let mut out: Vec<(PieceId, u64)> = Vec::new();
    for f in ex.guids {
        if !out.iter().any(|(_, g)| *g == f.guid) {
            out.push((id, f.guid));
        }
    }
    Ok(out)
}

fn class_of(work: &Work, proto: &prototype::Prototype, id: PieceId) -> Option<String> {
    if !work.reference || work.kinds.get(&id) != Some(&ChannelKind::Actor) {
        return None;
    }
    let b = work.bunch(id)?;
    proto
        .class_at(b.header.ch_index, work.frame(id.0))
        .map(|l| l.class.clone())
}

fn handshake_json(
    stateless: &ro_protocol::packet::StatelessHeader,
    hp: &ro_protocol::packet::HandshakePacket,
) -> HandshakeJson {
    HandshakeJson {
        session_id: stateless.session_id,
        client_id: stateless.client_id,
        restart_handshake: hp.restart_handshake,
        min_version: hp.min_version,
        cur_version: hp.cur_version,
        packet_type: u8::from(hp.packet_type),
        sent_count: hp.sent_count,
        network_version: hp.network_version,
        network_features: hp.network_features,
        secret_id: hp.secret_id,
        timestamp: hp.timestamp,
        timestamp_bits: hp.timestamp.map(f64::to_bits),
        cookie: hp.cookie.map(hex::encode),
        orig_cookie: hp.orig_cookie.map(hex::encode),
        random_padding: hex::encode(&hp.random_padding),
    }
}

/// Rows of one session; `next_guid` per session starts at 0.
fn rows(
    s: usize,
    work: &Work,
    proto: &prototype::Prototype,
    out: &mut UdpOutput,
) -> Result<(), ConvertError> {
    // NetGUIDs per fixture piece.
    let mut piece_guids: HashMap<PieceId, Vec<u64>> = HashMap::new();
    let mut done_logical: Vec<usize> = Vec::new();
    for (pi, fixture) in work.fixture.iter().enumerate() {
        let Some(Parsed::Data { bunches, .. }) = work.parsed.get(pi).filter(|_| *fixture) else {
            continue;
        };
        for bi in 0..bunches.len() {
            let id = (pi, bi);
            let list = match work.logical_of.get(&id) {
                Some(l) if done_logical.contains(l) => continue,
                Some(l) => {
                    done_logical.push(*l);
                    let first = work
                        .logical
                        .get(*l)
                        .and_then(|p| p.first().copied())
                        .unwrap_or(id);
                    let (list, st) =
                        logical_guids(work, proto, *l, class_of(work, proto, first).as_deref())?;
                    out.streams.push(st.full);
                    list
                }
                None => orphan_guids(work, id)?,
            };
            for (piece, guid) in list {
                piece_guids.entry(piece).or_default().push(guid);
            }
        }
    }
    let mut normal: HashMap<u64, u64> = HashMap::new();
    for (pi, packet) in work.session.packets.iter().enumerate() {
        if !work.fixture.get(pi).copied().unwrap_or(false) {
            continue;
        }
        let source_ref = work.source_ref(pi);
        // The header record comes from the sanitized datagram (cookies are replaced);
        // `prove_headers_unchanged` showed that nothing else differs from the capture.
        let sanitized =
            parse(&packet.bytes, packet.dir).map_err(|e| layout_err(source_ref.clone(), e.0))?;
        let parsed = &sanitized;
        let window = if packet.t_ns < JOIN_WINDOW_NS {
            "join"
        } else {
            "bunches"
        };
        let (kind, bits, header) = match parsed {
            Parsed::Handshake {
                stateless,
                packet: hp,
                bits,
            } => (
                "handshake",
                *bits,
                HeaderJson::Handshake(handshake_json(stateless, hp)),
            ),
            Parsed::Data {
                stateless,
                header,
                bunches,
                bits,
            } => {
                for (bi, b) in bunches.iter().enumerate() {
                    let id = (pi, bi);
                    let h = &b.header;
                    let kind = work.kinds.get(&id).copied().ok_or_else(|| {
                        layout_err(source_ref.clone(), "bunch on a channel without a name")
                    })?;
                    let role = match work.roles.get(&id) {
                        Some(r) => *r,
                        None if kind == ChannelKind::Control => Role::Control,
                        None => Role::PacketMate,
                    };
                    // Packet mates keep their captured NetGUIDs without an index: only the
                    // bunches the server reproduces (opens, PC sequence) take part in the
                    // order of first use.
                    let mut map = Vec::new();
                    for guid in piece_guids.get(&id).into_iter().flatten() {
                        let n = if role == Role::PacketMate {
                            None
                        } else {
                            let next = u64::try_from(normal.len()).unwrap_or(u64::MAX);
                            Some(*normal.entry(*guid).or_insert(next))
                        };
                        map.push((*guid, n));
                    }
                    let bunch_bits = b.end - b.start;
                    let bytes = get_bits(&packet.bytes, b.start, bunch_bits)
                        .ok_or_else(|| layout_err(source_ref.clone(), "bunch bits"))?;
                    *out.summary.roles.entry(role.name()).or_insert(0) += 1;
                    out.bunches.push(BunchRow {
                        session: s,
                        dir: dir_text(packet.dir),
                        channel: h.ch_index,
                        channel_name: kind.name(),
                        role: role.name(),
                        class: class_of(work, proto, id),
                        open: h.open,
                        close: h.close,
                        close_reason: h.close_reason.map(u8::from),
                        reliable: h.reliable,
                        partial: h.partial,
                        partial_initial: h.partial_initial,
                        partial_custom_exports_final: h.partial_custom_exports_final,
                        partial_final: h.partial_final,
                        ch_seq: h.ch_sequence,
                        has_package_map_exports: h.has_package_map_exports,
                        has_must_be_mapped_guids: h.has_must_be_mapped_guids,
                        is_replication_paused: h.is_replication_paused,
                        data_bits: h.bunch_data_bits,
                        bits: bunch_bits,
                        hex: hex::encode(bytes),
                        guid_map: map,
                        index: bi,
                        source_ref: source_ref.clone(),
                    });
                }
                (
                    "data",
                    *bits,
                    HeaderJson::Data(DataJson {
                        session_id: stateless.session_id,
                        client_id: stateless.client_id,
                        history_word_count_code: header.history_word_count_code,
                        acked_seq: header.acked_seq,
                        seq: header.seq,
                        history: header.history.clone(),
                        acked_history_seq: header.acked_history_seq,
                        has_packet_info: header.has_packet_info,
                        jitter_clock_ms: header.jitter_clock_ms,
                        has_server_frame_time: header.has_server_frame_time,
                        server_frame_time_ms: header.server_frame_time_ms,
                        bunches: bunches.len(),
                    }),
                )
            }
        };
        if let HeaderJson::Handshake(h) = &header
            && h.timestamp.is_some_and(|t| !t.is_finite())
        {
            return Err(layout_err(source_ref, "handshake timestamp is not finite"));
        }
        out.datagrams.push(packet.bytes.clone());
        out.packets.push(PacketRow {
            session: s,
            dir: dir_text(packet.dir),
            kind,
            window,
            t_us: packet.t_ns / 1_000,
            bits,
            hex: hex::encode(&packet.bytes),
            header,
            source_ref,
        });
    }
    Ok(())
}

/// The UDP conversion, sanitizing with `sanitizer` (which already knows the TCP and NMT
/// originals, so the same identity gets the same replacement in every fixture).
pub(crate) fn convert_udp(
    options: &UdpOptions,
    sanitizer: &mut Sanitizer,
) -> Result<UdpOutput, ConvertError> {
    if options.min_samples_packets == 0 || options.min_samples_bunches == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let proto = prototype::load(&options.data)?;
    let (sessions, duplicate_flows) = read_sessions(&options.captures)?;
    let session_refs: Vec<String> = sessions
        .iter()
        .map(|s| s.source_ref(s.packets.first().map_or(0, |p| p.frame)))
        .collect();
    let mut works = Vec::with_capacity(sessions.len());
    let mut references = 0;
    for session in sessions {
        let reference = session.file == proto.reference;
        let mut work = walk_session(session, reference)?;
        if reference {
            references += 1;
            assign_roles(&mut work, &proto)?;
        }
        mark_fixture(&mut work);
        works.push(work);
    }
    if references != 1 {
        return Err(ConvertError::CountMismatch {
            what: "sessions of the prototype's reference capture",
            expected: 1,
            actual: references,
        });
    }
    for work in &mut works {
        sanitize_known(work, sanitizer)?;
        if work.reference {
            sanitize_walked_identities(work, &proto, sanitizer)?;
        }
    }
    // Every character name the walker decoded in the reference capture is a known original for
    // the sweep, also where no layout names it (the name of an actor that opens outside the
    // written datagrams can still occur in them). Ids are not swept at arbitrary bit offsets:
    // their 4-byte forms occur in unrelated bits (a 4-byte id can read as the text "er" and two zero bytes),
    // and replacing those would corrupt the bunch. Ids are replaced only where the walk decoded
    // them: the identity properties of the walked opens, at the walk's positions
    // (`sanitize_walked_identities`; a property that may hold an identity the sanitizer does not
    // know stops the conversion, `prototype::opens`). An id in a bunch the walk did not decode
    // (an RPC parameter, a property update after the open) is not located; such residual ids are
    // the policy of gap G-P8-06.
    for open in &proto.opens {
        for field in &open.fields {
            if let WalkValue::Name(text) = &field.value {
                sanitizer.replace(text.as_bytes(), Kind::PlayerName);
            }
        }
    }
    // Machine ids the walker decoded (MAC address, hardware id): known originals for the sweep.
    for text in &proto.machine_ids {
        sanitizer.replace(text.as_bytes(), Kind::LoginKvDeviceId);
    }
    let sweeper = Sweeper::new(sanitizer);
    for work in &mut works {
        sanitize_payloads(work, &sweeper, sanitizer)?;
        prove_headers_unchanged(work)?;
    }
    let mut out = UdpOutput {
        packets: Vec::new(),
        bunches: Vec::new(),
        datagrams: Vec::new(),
        streams: Vec::new(),
        summary: UdpSummary {
            sessions: works.len(),
            duplicate_flows,
            session_refs,
            ..UdpSummary::default()
        },
    };
    for (s, work) in works.iter().enumerate() {
        rows(s, work, &proto, &mut out)?;
    }
    out.summary.packets = out.packets.len();
    out.summary.bunches = out.bunches.len();
    if let Some(expected) = &options.expected {
        for (what, expected, actual) in [
            ("udp sessions", expected.sessions, out.summary.sessions),
            ("udp packets", expected.packets, out.summary.packets),
            ("udp bunches", expected.bunches, out.summary.bunches),
        ] {
            if expected != actual {
                return Err(ConvertError::CountMismatch {
                    what,
                    expected,
                    actual,
                });
            }
        }
    }
    for (what, records, min_samples) in [
        (
            "udp-packets",
            out.packets.len(),
            options.min_samples_packets,
        ),
        (
            "udp-bunches",
            out.bunches.len(),
            options.min_samples_bunches,
        ),
    ] {
        if records < min_samples {
            return Err(ConvertError::TooFewSamples {
                what,
                records,
                min_samples,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use super::*;
    use prototype::{OpenWalk, Prototype};
    use ro_protocol::facts::UDP_PACKET_CONNECTION_TERMINATION_BITS;
    use ro_protocol::packet::{ENAME_CONTROL, PacketHeader, StatelessHeader};
    use session::SessionPacket;

    /// Frame of the synthetic open.
    const OPEN_FRAME: u64 = 10;
    /// Channel of the synthetic open.
    const OPEN_CHANNEL: u32 = 5;

    /// One reliable piece of channel [`OPEN_CHANNEL`], named `ch_name` (a hardcoded name), with
    /// eight zero payload bits; `partial` is (initial, final) of a partial piece.
    fn piece(seq: u32, open: bool, partial: Option<(bool, bool)>, ch_name: u32) -> BunchHeader {
        let (initial, last) = partial.unwrap_or((false, false));
        BunchHeader {
            open_or_close: open,
            open,
            close: false,
            close_reason: None,
            is_replication_paused: false,
            reliable: true,
            ch_index: OPEN_CHANNEL,
            has_package_map_exports: false,
            has_must_be_mapped_guids: false,
            partial: partial.is_some(),
            ch_sequence: Some(seq),
            partial_initial: initial,
            partial_custom_exports_final: false,
            partial_final: last,
            ch_name: Some(Name::Hardcoded(ch_name)),
            bunch_data_bits: 8,
        }
    }

    /// A server data datagram holding `bunches`, each followed by its zero payload bits.
    fn datagram(bunches: &[BunchHeader]) -> Vec<u8> {
        let zeros: Vec<(BunchHeader, u64)> = bunches.iter().map(|b| (b.clone(), 0)).collect();
        datagram_with(&zeros)
    }

    /// A server data datagram holding `bunches`, each followed by its data bits: the low
    /// `bunch_data_bits` (at most 64) bits of its value, LSB first.
    fn datagram_with(bunches: &[(BunchHeader, u64)]) -> Vec<u8> {
        let mut w = BitWriter::new();
        StatelessHeader {
            session_id: 0,
            client_id: 0,
            is_handshake: false,
        }
        .encode(&mut w)
        .unwrap();
        PacketHeader {
            history_word_count_code: 0,
            acked_seq: 0,
            seq: 1,
            history: vec![0],
            acked_history_seq: 0,
            has_packet_info: false,
            jitter_clock_ms: None,
            has_server_frame_time: false,
            server_frame_time_ms: None,
        }
        .encode(Dir::S2C, &mut w)
        .unwrap();
        for (b, value) in bunches {
            b.encode(&mut w).unwrap();
            w.write_bits(*value, b.bunch_data_bits);
        }
        // The last termination bit is the one `finish` writes.
        for _ in 1..UDP_PACKET_CONNECTION_TERMINATION_BITS {
            w.write_bit(true);
        }
        w.finish(true)
    }

    /// A session of one datagram per (frame, bunches).
    fn session(datagrams: &[(u64, Vec<BunchHeader>)]) -> Session {
        Session {
            file: "synthetic.pcap".to_owned(),
            start_ns: 0,
            server: std::net::SocketAddrV4::new(std::net::Ipv4Addr::new(203, 0, 113, 1), 7000),
            client_port: 50_000,
            packets: datagrams
                .iter()
                .map(|(frame, bunches)| SessionPacket {
                    frame: *frame,
                    dir: Dir::S2C,
                    t_ns: 0,
                    bytes: datagram(bunches),
                    truncated: false,
                })
                .collect(),
        }
    }

    /// An open of channel [`OPEN_CHANNEL`] in two pieces; `again` sets `open` on the second.
    fn two_piece_open(again: bool, ch_name: u32) -> Session {
        session(&[
            (
                OPEN_FRAME,
                vec![piece(1, true, Some((true, false)), ch_name)],
            ),
            (
                OPEN_FRAME + 1,
                vec![piece(2, again, Some((false, true)), ch_name)],
            ),
        ])
    }

    /// A prototype whose walk decoded one open at `frame`, with no field.
    fn walked_open(frame: u64) -> Prototype {
        Prototype {
            reference: "synthetic.pcap".to_owned(),
            lifetimes: Vec::new(),
            rpc_rows: Vec::new(),
            opens: vec![OpenWalk {
                channel: OPEN_CHANNEL,
                frame,
                actor: 7,
                archetype: None,
                level: None,
                payload: vec![0],
                payload_bits: 8,
                fields: Vec::new(),
            }],
            machine_ids: Vec::new(),
        }
    }

    fn reason<T>(result: Result<T, ConvertError>) -> &'static str {
        match result {
            Err(ConvertError::Layout { reason, .. }) => reason,
            Err(other) => panic!("a layout error expected, got {other:?}"),
            Ok(_) => panic!("a layout error expected, got success"),
        }
    }

    #[test]
    fn a_continuation_piece_that_opens_its_channel_stops_the_walk() {
        assert_eq!(
            reason(walk_session(two_piece_open(true, ENAME_ACTOR), true)),
            "a continuation piece of a partial bunch opens its channel"
        );
        // Vacuum guard: the same open with `open` on the first piece only is one logical bunch.
        let work = walk_session(two_piece_open(false, ENAME_ACTOR), true).unwrap();
        assert_eq!(work.logical, [vec![(0, 0), (1, 0)]]);
    }

    #[test]
    fn a_walked_open_missing_from_the_capture_stops_the_conversion() {
        let mut work = walk_session(two_piece_open(false, ENAME_ACTOR), true).unwrap();
        assert_eq!(
            reason(assign_roles(&mut work, &walked_open(OPEN_FRAME + 5))),
            "a walked actor open is not in the capture exactly once"
        );
        // Vacuum guard: the walk of the open that is there is assigned to it.
        let mut work = walk_session(two_piece_open(false, ENAME_ACTOR), true).unwrap();
        assign_roles(&mut work, &walked_open(OPEN_FRAME)).unwrap();
        assert_eq!(work.walks.get(&0), Some(&0));
    }

    #[test]
    fn a_walked_open_without_serialize_new_actor_stops_the_conversion() {
        // The walk names an open whose bunch is no actor open (its channel is a control
        // channel), so the bunch carries no SerializeNewActor.
        let proto = walked_open(OPEN_FRAME);
        let mut work = walk_session(two_piece_open(false, ENAME_CONTROL), true).unwrap();
        assign_roles(&mut work, &proto).unwrap();
        assert_eq!(work.walks.get(&0), Some(&0));
        assert_eq!(
            reason(logical_guids(&work, &proto, 0, None)),
            "a walked open carries no SerializeNewActor"
        );
    }

    fn actor(actor: u64) -> NewActor {
        NewActor {
            actor,
            archetype: Some(2),
            level: None,
        }
    }

    #[test]
    fn only_the_first_piece_of_a_partial_bunch_may_open_the_channel() {
        assert!(opens_mid_chain(true, false, true));
        // Vacuum guard: the first piece, a whole bunch and a plain continuation are fine.
        assert!(!opens_mid_chain(true, true, true));
        assert!(!opens_mid_chain(false, false, true));
        assert!(!opens_mid_chain(true, false, false));
    }

    /// Invented ids of the synthetic walked opens: six digits, all different.
    const WALKED_IDS: [u32; 12] = [
        104_729, 130_363, 155_921, 181_081, 206_369, 231_661, 257_093, 282_661, 308_129, 333_667,
        359_207, 384_751,
    ];

    /// One whole actor open per id of [`WALKED_IDS`], each on its own channel in its own
    /// datagram, whose 32 data bits are the id; and the prototype's walk of each (one id at bit 0).
    fn walked_ids() -> (Session, Prototype) {
        let mut packets = Vec::new();
        let mut opens = Vec::new();
        for (k, id) in (0u32..).zip(WALKED_IDS) {
            let channel = OPEN_CHANNEL + 1 + k;
            let frame = OPEN_FRAME + u64::from(k);
            let mut header = piece(1, true, None, ENAME_ACTOR);
            header.ch_index = channel;
            header.bunch_data_bits = 32;
            packets.push(SessionPacket {
                frame,
                dir: Dir::S2C,
                t_ns: 0,
                bytes: datagram_with(&[(header, u64::from(id))]),
                truncated: false,
            });
            opens.push(OpenWalk {
                channel,
                frame,
                actor: u64::from(k),
                archetype: None,
                level: None,
                payload: id.to_le_bytes().to_vec(),
                payload_bits: 32,
                fields: vec![prototype::WalkField {
                    value_bit_start: 0,
                    value: prototype::WalkValue::Id(i64::from(id)),
                }],
            });
        }
        let session = Session {
            file: "synthetic.pcap".to_owned(),
            start_ns: 0,
            server: std::net::SocketAddrV4::new(std::net::Ipv4Addr::new(203, 0, 113, 1), 7000),
            client_port: 50_000,
            packets,
        };
        let proto = Prototype {
            reference: "synthetic.pcap".to_owned(),
            lifetimes: Vec::new(),
            rpc_rows: Vec::new(),
            opens,
            machine_ids: Vec::new(),
        };
        (session, proto)
    }

    /// The ids the walked opens of [`walked_ids`] hold after a new sanitizer replaced them, in the
    /// order of their logical bunches (here capture order: every open is a whole bunch).
    fn replaced_walked_ids() -> Vec<u32> {
        let (session, proto) = walked_ids();
        let mut work = walk_session(session, true).unwrap();
        assign_roles(&mut work, &proto).unwrap();
        mark_fixture(&mut work);
        let mut sanitizer = Sanitizer::new();
        sanitize_walked_identities(&mut work, &proto, &mut sanitizer).unwrap();
        (0..WALKED_IDS.len())
            .map(|logical| {
                let st = stream(&work, logical).unwrap();
                let bits = get_bits(&st.content, 0, 32).unwrap();
                u32::from_le_bytes(<[u8; 4]>::try_from(bits).unwrap())
            })
            .collect()
    }

    #[test]
    fn the_walked_identities_are_replaced_in_logical_bunch_order_in_every_run() {
        // A replacement is drawn when its original is first seen, so the order in which the
        // walked opens are sanitized decides every synthetic id and every name number. That order
        // is the order of the logical bunches (completion order; capture order for these whole
        // bunches), the same in every run: the UDP fixtures reproduce byte for byte
        // (`ro-pcap::reproduction`).
        let mut sanitizer = Sanitizer::new();
        let draw = |sanitizer: &mut Sanitizer, id: u32| -> u32 {
            let text = sanitizer.replace(id.to_string().as_bytes(), Kind::BinaryId);
            std::str::from_utf8(&text).unwrap().parse().unwrap()
        };
        let expected: Vec<u32> = WALKED_IDS
            .iter()
            .map(|id| draw(&mut sanitizer, *id))
            .collect();
        // Vacuum guard: every id is replaced, and a replacement depends on the order (the last
        // id drawn first gets another value).
        assert!(expected.iter().zip(WALKED_IDS).all(|(got, id)| *got != id));
        let last = WALKED_IDS[WALKED_IDS.len() - 1];
        assert_ne!(Some(&draw(&mut Sanitizer::new(), last)), expected.last());
        for run in 0..5 {
            assert_eq!(replaced_walked_ids(), expected, "run {run}");
        }
    }

    #[test]
    fn a_walked_open_must_carry_the_walks_new_actor() {
        assert_eq!(check_new_actor(Some(&actor(1)), &actor(1)), Ok(()));
        assert!(check_new_actor(Some(&actor(3)), &actor(1)).is_err());
        // An open the walk decoded but whose bunch has no SerializeNewActor is not the walked
        // open: its identities would not be where the walk says (fail closed).
        assert!(check_new_actor(None, &actor(1)).is_err());
    }
}
