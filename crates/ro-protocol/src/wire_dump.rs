//! The development wire log (plan Task 41): one line for every message the server receives or
//! sends whose implementation matrix record (K112, [`crate::matrix`]) is not `implemented`, and for
//! every c2s zone TCP frame the reader refuses because it does not decode
//! ([`WireTap::tcp_refused`], G-Q-63) and every received UDP control message that does not decode
//! ([`WireTap::nmt_refused`], G-Q-64; also on a link still in its NMT login), so unknown payloads
//! can be reverse engineered from live traffic. Development only: the server refuses the switch (`log.wire_dump`) in production, and
//! with the switch off every hook is one branch.
//!
//! # Flow
//!
//! A session holds a [`WireTap`]: the shared [`WireDump`] sender and the connection it logs (its
//! [`Peer`]). A hook looks the record up; for a record that is not `implemented` it copies the raw
//! bytes into a [`WireEvent`] and hands it to a bounded channel with `try_send` (R-ARCH-1: it never
//! waits; a full channel drops the event and counts it, [`WireReceiver::take_dropped`]). The writer
//! thread of the server formats the events ([`format_event`]: hex, decoded parameters) and writes
//! them, so no text is formatted in the tick (K95).
//!
//! # Security (R-SEC-1, K120)
//!
//! The wire log is for development: it exists to see unknown packets, so it writes the full
//! payload of every message (bytes, or JSON) whether its record is known or not, IN and OUT. The
//! only redaction left: a record with a field marked `secret` ([`MatrixEntry::redacted`]) gets no
//! raw bytes, only its decoded parameters with the marked members shown as `<redacted>` (the
//! redacting `Debug` of Task 39c); the JSON of a Socket.IO event goes through [`scrub_json`], which
//! replaces the values under the keys of the catalog's secret marks (password, token, session key,
//! ticket) by `<redacted:len>`. `sensitive` data (hardware ids, IP, wallet) is written in full. A
//! refused zone TCP frame gets no raw bytes when any layout of its opcode, direction and
//! sub-opcode has a `secret` field (a malformed login holds the session key; fail closed).
//!
//! The HTTP request that opens a Socket.IO connection gets one line of its own
//! ([`WireTap::socketio_upgrade`]): the method, the request target (path and query) and every
//! request header, names and values, in order. Only the values of the handshake query keys the
//! catalog marks `secret` for the service are replaced by `<redacted:len>`; a header is no catalog
//! field and is written in full (the client's identity token is looked for there, Phase 2 Task 18).
//! The whole line is at most [`HEX_CAP`] bytes (K123).

use std::borrow::Cow;
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::time::Duration;

use ro_bitstream::{BitReader, BitWriter};

use crate::matrix::{
    self, MatrixEntry, ParamValue, nmt_record, rpc_record, socketio_payload_record,
    socketio_record, tcp_record,
};
use crate::nmt::NmtMessage;
use crate::{Dir, TcpMessage, decode_tcp};

/// The most bytes of one message written as hex (and of one `u8` array parameter), and the most
/// bytes of one Socket.IO JSON text; a longer one is cut and marked (`hex_cut=true`,
/// `json_cut=true`), and its full length is still logged. 64 KiB (K123) so that a whole
/// anti-cheat scan result (c2s RPC 95 `AntiCheatMessageToServer`) fits.
pub const HEX_CAP: usize = 64 * 1024;

/// The most characters of one decoded parameter text; a longer one is cut.
pub const TEXT_CAP: usize = 4 * 1024;

/// Events the channel holds before it drops new ones (ours, not protocol).
pub const CHANNEL_CAPACITY: usize = 4096;

/// The record id the log names for a message whose record is not known.
pub const UNKNOWN_RECORD: &str = "?";

/// Received or sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Flow {
    /// From the client.
    In,
    /// To the client.
    Out,
}

impl Flow {
    const fn as_str(self) -> &'static str {
        match self {
            Self::In => "IN",
            Self::Out => "OUT",
        }
    }

    const fn dir(self) -> Dir {
        match self {
            Self::In => Dir::C2S,
            Self::Out => Dir::S2C,
        }
    }
}

/// The connection a line belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Peer {
    /// The zone TCP or UDP connection of a character (its database id).
    Character(i64),
    /// A side-service socket (its Socket.IO session id, a random server-side id).
    Socket(String),
    /// A zone UDP link in its login, before a character owns it (the endpoint's link id; G-Q-64).
    Link(u64),
}

impl std::fmt::Display for Peer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Character(id) => write!(f, "char:{id}"),
            Self::Socket(sid) => write!(f, "sid:{sid}"),
            Self::Link(id) => write!(f, "link:{id}"),
        }
    }
}

/// What the server did with the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Received and passed on (the zone TCP reader hands every message to the instance).
    Received,
    /// Decoded and handled by a stub.
    Handled,
    /// Decoded or skipped; no system serves it.
    NotServed,
    /// Its parameters or payload were refused (the violation or the drop of today stays).
    Refused,
    /// A Socket.IO event of the vocabulary that is not modeled, or not in the vocabulary.
    Ignored,
    /// Sent to the client.
    Sent,
    /// Meant for the client but not sent: the connection's queue did not take it, or the message
    /// has no frame kind.
    Dropped,
}

impl Outcome {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Handled => "handled",
            Self::NotServed => "not_served",
            Self::Refused => "refused",
            Self::Ignored => "ignored",
            Self::Sent => "sent",
            Self::Dropped => "dropped",
        }
    }
}

/// The object an RPC is called on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RpcObject {
    /// The channel's actor.
    Actor,
    /// A sub-object of the actor whose class is resolved.
    SubObject,
    /// A sub-object whose class could not be resolved: its fields are not read, so neither the
    /// RPC nor its record is known; the whole block's bytes are logged (K120). The client's export of the object names
    /// it (object name and network checksum, when sent).
    Unresolved {
        /// The object name of the client's export, when it has a path.
        name: Option<String>,
        /// The network checksum of the export, when sent.
        checksum: Option<u32>,
    },
}

/// The carrier-specific part of an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// A zone TCP message: the payload from the opcode on, as decoded, encoded or refused
    /// (plaintext).
    Tcp {
        /// The payload.
        payload: Vec<u8>,
    },
    /// An RPC call: its parameters as on the wire.
    Rpc {
        /// The class the RPC is called on (an unresolved sub-object: empty).
        class: &'static str,
        /// The client's function name (an unresolved sub-object: empty).
        name: &'static str,
        /// The field index in the class net cache.
        index: Option<u32>,
        /// The object it is called on.
        object: RpcObject,
        /// Number of parameter bits.
        bits: usize,
        /// The parameter bits, LSB first, the last byte padded with zero bits.
        data: Vec<u8>,
    },
    /// A control channel message.
    Nmt {
        /// The index byte.
        index: u8,
        /// Number of bits.
        bits: usize,
        /// The message bits, LSB first.
        data: Vec<u8>,
    },
    /// A Socket.IO event.
    SocketIo {
        /// The catalog service name.
        service: &'static str,
        /// The wire event name (an event outside the vocabulary: as the side services log it).
        event: String,
        /// Length of the JSON text of the payload.
        len: usize,
        /// The JSON text; `None` for a redacted or unknown record.
        json: Option<String>,
        /// The redacting `Debug` of the decoded payload of a redacted record, when it decoded.
        params: Option<String>,
    },
    /// The HTTP request that opened a Socket.IO connection (Engine.IO's first request: the
    /// WebSocket upgrade of a client that connects by WebSocket).
    SocketIoUpgrade {
        /// The catalog service name.
        service: &'static str,
        /// The request method.
        method: String,
        /// The request target, path and query, as received.
        target: String,
        /// Every request header in order: its name (lowercase) and its value (lossy UTF-8).
        headers: Vec<(String, String)>,
    },
}

/// One message for the wire log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireEvent {
    /// Received or sent.
    pub flow: Flow,
    /// The connection.
    pub peer: Peer,
    /// The record; `None` when it is not known (the bytes are logged all the same, K120).
    pub entry: Option<&'static MatrixEntry>,
    /// What the server did with it.
    pub outcome: Outcome,
    /// The message.
    pub body: Body,
}

impl WireEvent {
    /// The record id (`?` when it is not known).
    pub fn record_id(&self) -> &'static str {
        self.entry.map_or(UNKNOWN_RECORD, |e| e.id)
    }

    /// The key the throttle counts by: the record id, or for a message whose record is not known
    /// a key derived from what is known of it (`?:sub:<object name>:<checksum>`,
    /// `?:sio:<service>.<event>`, `?:tcp:<opcode>` or, for an opcode with sub-opcodes in that
    /// direction, `?:tcp:<opcode>:<sub-opcode>`, `?:nmt:<index>`), so one chatty unknown message
    /// does not hold back the others.
    pub fn throttle_key(&self) -> Cow<'static, str> {
        if let Some(e) = self.entry {
            return Cow::Borrowed(e.id);
        }
        Cow::Owned(match &self.body {
            Body::Rpc {
                object: RpcObject::Unresolved { name, checksum },
                ..
            } => format!(
                "?:sub:{}:{}",
                name.as_deref().unwrap_or(UNKNOWN_RECORD),
                checksum.map_or_else(|| UNKNOWN_RECORD.to_owned(), |c| format!("{c:#010x}"))
            ),
            Body::Rpc { class, index, .. } => format!("?:rpc:{class}:{index:?}"),
            Body::SocketIo { service, event, .. } => format!("?:sio:{service}.{event}"),
            Body::SocketIoUpgrade { service, .. } => format!("?:sio-upgrade:{service}"),
            Body::Tcp { payload } => match (payload.first(), payload.get(1)) {
                (Some(&opcode), Some(sub))
                    if matrix::tcp_has_sub_opcodes(self.flow.dir(), opcode) =>
                {
                    format!("?:tcp:{opcode:#04x}:{sub:#04x}")
                }
                (Some(opcode), _) => format!("?:tcp:{opcode:#04x}"),
                (None, _) => format!("?:tcp:{UNKNOWN_RECORD}"),
            },
            Body::Nmt { index, .. } => format!("?:nmt:{index}"),
        })
    }

    /// Whether the line may carry raw bytes: a known record without a field marked `secret`
    /// (K120), and a message whose record is not known, except a TCP payload whose key (opcode,
    /// direction, sub-opcode) names a layout with a `secret` field: a refused frame that several
    /// layouts could be (G-Q-63, fail closed).
    pub fn raw_allowed(&self) -> bool {
        match (self.entry, &self.body) {
            (Some(e), _) => !e.redacted,
            (None, Body::Tcp { payload }) => {
                !matrix::tcp_layout_records(self.flow.dir(), payload).any(|e| e.redacted)
            }
            (None, _) => true,
        }
    }

    /// Whether the line may carry decoded parameters (through the redacting `Debug`): a known
    /// record.
    pub fn params_allowed(&self) -> bool {
        self.entry.is_some()
    }
}

/// The sender side of the wire log, shared by every session. [`WireDump::off`] (the default)
/// logs nothing.
#[derive(Clone, Default)]
pub struct WireDump {
    inner: Option<Arc<Inner>>,
}

struct Inner {
    tx: SyncSender<WireEvent>,
    dropped: Arc<AtomicU64>,
    /// Whether the hooks write; `false` only for [`WireDump::switched_off_channel`].
    on: bool,
}

impl std::fmt::Debug for WireDump {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WireDump")
            .field("on", &self.is_on())
            .finish()
    }
}

/// The receiving side, owned by the writer.
#[derive(Debug)]
pub struct WireReceiver {
    rx: Receiver<WireEvent>,
    dropped: Arc<AtomicU64>,
}

impl WireDump {
    /// The switched-off log.
    pub fn off() -> Self {
        Self::default()
    }

    /// A log whose channel holds `capacity` events, and its receiver.
    pub fn channel(capacity: usize) -> (Self, WireReceiver) {
        let (tx, rx) = mpsc::sync_channel(capacity);
        let dropped = Arc::new(AtomicU64::new(0));
        let inner = Inner {
            tx,
            dropped: Arc::clone(&dropped),
            on: true,
        };
        (
            Self {
                inner: Some(Arc::new(inner)),
            },
            WireReceiver { rx, dropped },
        )
    }

    /// Whether the log is switched on.
    pub fn is_on(&self) -> bool {
        self.inner.as_ref().is_some_and(|inner| inner.on)
    }

    /// A switched-off log that keeps a channel and its receiver: every hook sees [`Self::is_on`]
    /// false and writes nothing, while [`Self::submit`] still delivers. Tests use it to show that
    /// a hook honours the switch (a hook that skipped the check would reach the receiver).
    pub fn switched_off_channel(capacity: usize) -> (Self, WireReceiver) {
        let (tx, rx) = mpsc::sync_channel(capacity);
        let dropped = Arc::new(AtomicU64::new(0));
        let inner = Inner {
            tx,
            dropped: Arc::clone(&dropped),
            on: false,
        };
        (
            Self {
                inner: Some(Arc::new(inner)),
            },
            WireReceiver { rx, dropped },
        )
    }

    /// The tap of one connection.
    pub fn tap(&self, peer: Peer) -> WireTap {
        WireTap {
            dump: self.clone(),
            peer: Some(peer),
        }
    }

    /// Hands `event` to the writer without waiting; a full channel drops it and counts it, a
    /// writer that is gone drops it silently.
    pub fn submit(&self, event: WireEvent) {
        let Some(inner) = &self.inner else {
            return;
        };
        match inner.tx.try_send(event) {
            Ok(()) | Err(TrySendError::Disconnected(_)) => {}
            Err(TrySendError::Full(_)) => {
                inner.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

impl WireReceiver {
    /// The next event, waiting at most `timeout`.
    ///
    /// # Errors
    /// [`RecvTimeoutError::Timeout`] when none came, [`RecvTimeoutError::Disconnected`] once every
    /// sender is gone and the channel is empty.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<WireEvent, RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }

    /// The next event if one is queued.
    pub fn try_recv(&self) -> Option<WireEvent> {
        self.rx.try_recv().ok()
    }

    /// The events dropped on a full channel since the last call.
    pub fn take_dropped(&self) -> u64 {
        self.dropped.swap(0, Ordering::Relaxed)
    }
}

/// The wire log of one connection. Every hook first checks the switch, then the record: an
/// `implemented` record costs one lookup and nothing else.
#[derive(Debug, Clone, Default)]
pub struct WireTap {
    dump: WireDump,
    peer: Option<Peer>,
}

impl WireTap {
    /// A tap that logs nothing.
    pub fn off() -> Self {
        Self::default()
    }

    /// Whether the log is switched on.
    pub fn is_on(&self) -> bool {
        self.dump.is_on()
    }

    fn submit(
        &self,
        flow: Flow,
        entry: Option<&'static MatrixEntry>,
        outcome: Outcome,
        body: Body,
    ) {
        let Some(peer) = &self.peer else {
            return;
        };
        self.dump.submit(WireEvent {
            flow,
            peer: peer.clone(),
            entry,
            outcome,
            body,
        });
    }

    /// Whether a zone TCP message would be logged: the log is on and its record is not
    /// `implemented`. Lets a caller skip copying the message.
    pub fn wants_tcp(&self, msg: &TcpMessage) -> bool {
        self.is_on() && !tcp_record(msg).is_some_and(MatrixEntry::is_implemented)
    }

    /// A decoded or sent zone TCP message.
    pub fn tcp(&self, flow: Flow, msg: &TcpMessage, outcome: Outcome) {
        if !self.is_on() {
            return;
        }
        let entry = tcp_record(msg);
        if entry.is_some_and(MatrixEntry::is_implemented) {
            return;
        }
        let mut payload = Vec::new();
        if msg.encode(&mut payload).is_err() {
            return;
        }
        self.submit(flow, entry, outcome, Body::Tcp { payload });
    }

    /// A c2s zone TCP payload (plaintext, opcode first) that the reader refused because it did not
    /// decode: an opcode or sub-opcode the catalog has no layout for, a known message without a
    /// codec, or a known message whose bytes are malformed (G-Q-63). Logged as `refused` whatever
    /// the record's state, because the server could not serve these bytes. Nothing is decoded to
    /// find the record: it is named when exactly one layout has the payload's key
    /// ([`matrix::tcp_layout_records`]), and the bytes are left out when any of those layouts has a
    /// `secret` field ([`WireEvent::raw_allowed`]). Copies nothing while the log is off.
    pub fn tcp_refused(&self, payload: &[u8]) {
        if !self.is_on() {
            return;
        }
        let mut layouts = matrix::tcp_layout_records(Dir::C2S, payload);
        let entry = match (layouts.next(), layouts.next()) {
            (Some(only), None) => Some(only),
            _ => None,
        };
        self.submit(
            Flow::In,
            entry,
            Outcome::Refused,
            Body::Tcp {
                payload: payload.to_vec(),
            },
        );
    }

    /// Whether a call of the RPC `class.name` (the client's function name) would be logged: the
    /// log is on and its record is not `implemented`. Lets a caller skip encoding the parameters.
    pub fn wants_rpc(&self, class: &str, name: &str) -> bool {
        self.is_on() && !rpc_record(class, name).is_some_and(MatrixEntry::is_implemented)
    }

    /// An RPC call with its parameter bits (`bits` bits of `data`, LSB first).
    #[allow(
        clippy::too_many_arguments,
        reason = "one call site per direction; the fields are the line's"
    )]
    pub fn rpc(
        &self,
        flow: Flow,
        class: &'static str,
        name: &'static str,
        index: Option<u32>,
        object: RpcObject,
        outcome: Outcome,
        data: &[u8],
        bits: usize,
    ) {
        if !self.wants_rpc(class, name) {
            return;
        }
        let entry = rpc_record(class, name);
        let data = bit_prefix(data, bits);
        self.submit(
            flow,
            entry,
            outcome,
            Body::Rpc {
                class,
                name,
                index,
                object,
                bits,
                data,
            },
        );
    }

    /// A client call on a sub-object whose class is not resolved: logged with its bytes (K120;
    /// neither the RPC nor its record is known, so nothing is withheld and no parameter is decoded).
    pub fn unresolved_sub_object(
        &self,
        name: Option<String>,
        checksum: Option<u32>,
        data: &[u8],
        bits: usize,
    ) {
        if !self.is_on() {
            return;
        }
        let data = bit_prefix(data, bits);
        self.submit(
            Flow::In,
            None,
            Outcome::NotServed,
            Body::Rpc {
                class: "",
                name: "",
                index: None,
                object: RpcObject::Unresolved { name, checksum },
                bits,
                data,
            },
        );
    }

    /// A control channel message.
    pub fn nmt(&self, flow: Flow, msg: &NmtMessage, outcome: Outcome) {
        if !self.is_on() {
            return;
        }
        let index = msg.index();
        let entry = nmt_name(index).and_then(nmt_record);
        if entry.is_some_and(MatrixEntry::is_implemented) {
            return;
        }
        let mut w = BitWriter::new();
        if msg.encode(&mut w).is_err() {
            return;
        }
        let bits = w.num_bits();
        self.submit(
            flow,
            entry,
            outcome,
            Body::Nmt {
                index,
                bits,
                data: w.finish(false),
            },
        );
    }

    /// A received control message that did not decode (an unknown index, a message without a
    /// codec, malformed parameters): `bits` bits of `data`, LSB first, its index byte first
    /// (G-Q-64). Logged as `refused` whatever the record's state, because the server could not
    /// serve these bits; the record is named by the index byte, and a record with a `secret` field
    /// (NMT_Login) gets no raw bytes ([`WireEvent::raw_allowed`]). Copies nothing while the log is
    /// off.
    pub fn nmt_refused(&self, bits: usize, data: &[u8]) {
        if !self.is_on() {
            return;
        }
        let Some(&index) = data.first() else {
            return;
        };
        self.submit(
            Flow::In,
            nmt_name(index).and_then(nmt_record),
            Outcome::Refused,
            Body::Nmt {
                index,
                bits,
                data: data.to_vec(),
            },
        );
    }

    /// A Socket.IO event of `service` (the catalog name), its record found by the wire event name
    /// (unique for the client's events). `json` gives the JSON text of the payload, kept only for
    /// a known record without a marked field; `params` the redacting `Debug` of the decoded
    /// payload, kept only for a known record with one.
    pub fn socketio(
        &self,
        flow: Flow,
        service: &'static str,
        event: &str,
        outcome: Outcome,
        json: impl FnOnce() -> String,
        params: impl FnOnce() -> Option<String>,
    ) {
        if !self.is_on() {
            return;
        }
        let entry = socketio_record(service, flow.dir(), event);
        self.socketio_event(entry, flow, service, event, outcome, json, params);
    }

    /// As [`WireTap::socketio`], the record found by the payload type `T` (a generated
    /// `ro_protocol::socketio` type): the server's replies share wire names.
    pub fn socketio_payload<T: 'static>(
        &self,
        flow: Flow,
        service: &'static str,
        event: &str,
        outcome: Outcome,
        json: impl FnOnce() -> String,
        params: impl FnOnce() -> Option<String>,
    ) {
        if !self.is_on() {
            return;
        }
        let entry = socketio_payload_record::<T>();
        self.socketio_event(entry, flow, service, event, outcome, json, params);
    }

    /// The HTTP request that opened a Socket.IO connection of `service` (the catalog name): one
    /// line per connection, written whatever the records' states. `request` gives the method, the
    /// request target and every header; it is called only when the log is on.
    pub fn socketio_upgrade(
        &self,
        service: &'static str,
        request: impl FnOnce() -> (String, String, Vec<(String, String)>),
    ) {
        if !self.is_on() {
            return;
        }
        let (method, target, headers) = request();
        self.submit(
            Flow::In,
            None,
            Outcome::Received,
            Body::SocketIoUpgrade {
                service,
                method,
                target,
                headers,
            },
        );
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the two public forms differ only in how they find the record"
    )]
    fn socketio_event(
        &self,
        entry: Option<&'static MatrixEntry>,
        flow: Flow,
        service: &'static str,
        event: &str,
        outcome: Outcome,
        json: impl FnOnce() -> String,
        params: impl FnOnce() -> Option<String>,
    ) {
        if entry.is_some_and(MatrixEntry::is_implemented) {
            return;
        }
        let text = json();
        let len = text.len();
        // The JSON text is always written (through `scrub_json`); the decoded parameters of a
        // known record with a secret mark go along with it.
        let params = entry.and_then(|e| if e.redacted { params() } else { None });
        let json = Some(text);
        self.submit(
            flow,
            entry,
            outcome,
            Body::SocketIo {
                service,
                event: event.to_owned(),
                len,
                json,
                params,
            },
        );
    }
}

/// The NMT name of an index byte.
fn nmt_name(index: u8) -> Option<&'static str> {
    crate::nmt::MESSAGES
        .iter()
        .find(|m| m.index == index)
        .map(|m| m.name)
}

/// The bytes that hold the first `bits` bits of `data`.
fn bit_prefix(data: &[u8], bits: usize) -> Vec<u8> {
    let len = bits.div_ceil(8).min(data.len());
    data.get(..len).map(<[u8]>::to_vec).unwrap_or_default()
}

/// Appends ` key=<hex>` of at most [`HEX_CAP`] bytes, and ` key_cut=true` when cut.
fn push_hex(line: &mut String, key: &str, data: &[u8]) {
    let shown = data.get(..HEX_CAP).unwrap_or(data);
    let _ = write!(line, " {key}=");
    for b in shown {
        let _ = write!(line, "{b:02x}");
    }
    if shown.len() < data.len() {
        let _ = write!(line, " {key}_cut=true");
    }
}

/// A text on one line, at most [`TEXT_CAP`] characters.
fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(TEXT_CAP));
    for (n, c) in text.chars().enumerate() {
        if n >= TEXT_CAP {
            out.push('…');
            break;
        }
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

/// ` params={Name=value, …}` of an RPC view.
fn push_view(line: &mut String, view: &matrix::ParamsView) {
    line.push_str(" params={");
    for (n, p) in view.params().iter().enumerate() {
        if n > 0 {
            line.push_str(", ");
        }
        let _ = write!(line, "{}=", p.name);
        match &p.value {
            ParamValue::Text(text) => line.push_str(&one_line(text)),
            ParamValue::Bytes(bytes) => {
                let _ = write!(line, "ByteProperty[{}]:", bytes.len());
                let shown = bytes.get(..HEX_CAP).unwrap_or(bytes);
                for b in shown {
                    let _ = write!(line, "{b:02x}");
                }
                if shown.len() < bytes.len() {
                    line.push('…');
                }
            }
            ParamValue::Array { elem, count } => {
                let _ = write!(line, "{elem}[{count}]");
            }
            ParamValue::Absent => line.push_str("absent"),
            ParamValue::Redacted => line.push_str("<redacted>"),
        }
    }
    line.push('}');
}

/// The line of one event, without the time stamp:
/// `[<CARRIER>-<IN|OUT> rec=<id> impl=<state> phase=<n> peer=<peer> outcome=<outcome> … len=<n>
/// params=… hex=…]`. The raw bytes (`hex`) are left out when [`WireEvent::raw_allowed`] says so (a
/// record with a `secret` field); a Socket.IO line carries its scrubbed JSON.
pub fn format_event(event: &WireEvent) -> String {
    let carrier = match &event.body {
        Body::Tcp { .. } => "TCP",
        Body::Rpc { .. } => "RPC",
        Body::Nmt { .. } => "NMT",
        Body::SocketIo { .. } => "SIO",
        Body::SocketIoUpgrade {
            service,
            method,
            target,
            headers,
        } => return format_upgrade(&event.peer, service, method, target, headers),
    };
    let mut line = String::new();
    let _ = write!(
        line,
        "[{carrier}-{} rec={}",
        event.flow.as_str(),
        event.record_id()
    );
    match event.entry {
        Some(e) => {
            let _ = write!(line, " impl={} phase={}", e.impl_state.as_str(), e.phase);
        }
        None => line.push_str(" impl=unknown phase=?"),
    }
    let _ = write!(
        line,
        " peer={} outcome={}",
        event.peer,
        event.outcome.as_str()
    );
    let raw = event.raw_allowed();
    let params_shown = event.params_allowed();
    // A Socket.IO line always carries its (scrubbed) JSON; it says `redacted=true` after the JSON
    // when the scrub replaced a value.
    let redacted = !raw && !matches!(event.body, Body::SocketIo { .. });
    if redacted {
        line.push_str(" redacted=true");
    }
    match &event.body {
        Body::Tcp { payload } => {
            let opcode = payload
                .first()
                .map_or_else(|| "?".to_owned(), |o| format!("{o:#04x}"));
            let _ = write!(line, " opcode={opcode}");
            if let Some(sub) = payload.get(1) {
                let _ = write!(line, " sub={sub:#04x}");
            }
            let _ = write!(line, " len={}", payload.len());
            match decode_tcp(event.flow.dir(), payload) {
                Ok(msg) if params_shown => {
                    let _ = write!(line, " params={}", one_line(&format!("{msg:?}")));
                }
                Ok(_) => {}
                Err(error) => {
                    let _ = write!(line, " decode_error={}", one_line(&error.to_string()));
                }
            }
            if raw {
                push_hex(&mut line, "hex", payload);
            }
        }
        Body::Rpc {
            class,
            name,
            index,
            object,
            bits,
            data,
        } => {
            match object {
                RpcObject::Actor => {
                    let _ = write!(line, " class={class} object=actor");
                }
                RpcObject::SubObject => {
                    let _ = write!(line, " class={class} object=sub_object");
                }
                RpcObject::Unresolved { name, checksum } => {
                    line.push_str(" object=unresolved_sub_object");
                    if let Some(name) = name {
                        let _ = write!(line, " object_name={}", one_line(name));
                    }
                    if let Some(checksum) = checksum {
                        let _ = write!(line, " checksum={checksum:#010x}");
                    }
                }
            }
            if let Some(index) = index {
                let _ = write!(line, " idx={index}");
            }
            if !name.is_empty() {
                let _ = write!(line, " name={name}");
            }
            let _ = write!(line, " bits={bits} len={}", data.len());
            if params_shown {
                let mut r = BitReader::new(data, *bits);
                match matrix::rpc_view(class, name, &mut r) {
                    Some(Ok(view)) => {
                        push_view(&mut line, &view);
                        if r.remaining() > 0 {
                            let _ = write!(line, " rest_bits={}", r.remaining());
                        }
                    }
                    Some(Err(error)) => {
                        let _ = write!(line, " decode_error={}", one_line(&error.to_string()));
                    }
                    None => line.push_str(" params=no_codec"),
                }
            }
            if raw {
                push_hex(&mut line, "hex", data);
            }
        }
        Body::Nmt { index, bits, data } => {
            let name = nmt_name(*index).unwrap_or(UNKNOWN_RECORD);
            let _ = write!(
                line,
                " index={index} name={name} bits={bits} len={}",
                data.len()
            );
            if params_shown {
                let mut r = BitReader::new(data, *bits);
                match NmtMessage::decode(&mut r) {
                    Ok(msg) => {
                        let _ = write!(line, " params={}", one_line(&format!("{msg:?}")));
                    }
                    Err(error) => {
                        let _ = write!(line, " decode_error={}", one_line(&error.to_string()));
                    }
                }
            }
            if raw {
                push_hex(&mut line, "hex", data);
            }
        }
        // Formatted above.
        Body::SocketIoUpgrade { .. } => {}
        Body::SocketIo {
            service,
            event: name,
            len,
            json,
            params,
        } => {
            let _ = write!(
                line,
                " service={service} event={} len={len}",
                one_line(name)
            );
            if let Some(params) = params.as_ref().filter(|_| params_shown) {
                let _ = write!(line, " params={}", one_line(params));
            }
            if let Some(json) = json.as_ref() {
                let (json, scrubbed) = scrub_json_marked(json);
                let shown = json
                    .get(..json.floor_char_boundary(HEX_CAP))
                    .unwrap_or(&json);
                let _ = write!(line, " json={}", one_line_unbounded(shown));
                if shown.len() < json.len() {
                    line.push_str(" json_cut=true");
                }
                if scrubbed {
                    line.push_str(" redacted=true");
                }
            }
        }
    }
    line.push(']');
    line
}

/// The line of a Socket.IO connection's opening request:
/// `[SIO-UPGRADE peer=<peer> service=<service> method=<method> [redacted=true] target=<path?query>
/// headers=[["name","value"],…]]`. The values of the service's `secret` handshake query keys are
/// `<redacted:len>` (then `redacted=true`, written before the target so that a cut line keeps it).
/// The whole line is at most [`HEX_CAP`] bytes (K123): a longer one is cut and ends with
/// ` line_cut=true]`.
fn format_upgrade(
    peer: &Peer,
    service: &str,
    method: &str,
    target: &str,
    headers: &[(String, String)],
) -> String {
    let mut line = String::new();
    let _ = write!(
        line,
        "[SIO-UPGRADE peer={peer} service={service} method={}",
        one_line(method)
    );
    let (target, scrubbed) = redact_target(service, target);
    if scrubbed {
        line.push_str(" redacted=true");
    }
    let _ = write!(line, " target={}", one_line_unbounded(&target));
    let pairs: Vec<[&str; 2]> = headers
        .iter()
        .map(|(name, value)| [name.as_str(), value.as_str()])
        .collect();
    let headers = serde_json::to_string(&pairs).unwrap_or_default();
    let _ = write!(line, " headers={headers}");
    cap_line(line)
}

/// The end of a line [`cap_line`] cut.
const LINE_CUT: &str = " line_cut=true]";

/// Closes `line` with `]`, cut so that the whole line is at most [`HEX_CAP`] bytes (on a character
/// boundary, ending with [`LINE_CUT`]).
fn cap_line(mut line: String) -> String {
    if line.len() < HEX_CAP {
        line.push(']');
        return line;
    }
    let keep = line.floor_char_boundary(HEX_CAP.saturating_sub(LINE_CUT.len()));
    line.truncate(keep);
    line.push_str(LINE_CUT);
    line
}

/// The request target with the value of every handshake query key the catalog marks `secret` for
/// `service` replaced by `<redacted:len>` (`len`: the raw value's length), and whether it replaced
/// one. Keys compare ignoring ASCII case after percent-decoding; for a service the catalog does not
/// name every query value is replaced (fail closed). A pair without `=` carries no value and is kept
/// as written; `+` is not decoded in a key (the client's keys are plain ASCII names).
fn redact_target(service: &str, target: &str) -> (String, bool) {
    let Some((path, query)) = target.split_once('?') else {
        return (target.to_owned(), false);
    };
    let secret: Option<Vec<&str>> = crate::socketio::Service::ALL
        .iter()
        .find(|s| s.name() == service)
        .map(|s| {
            s.handshake_query()
                .iter()
                .filter(|key| key.secret)
                .map(|key| key.name)
                .collect()
        });
    let mut replaced = false;
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let decoded = percent_decode(key);
            let hide = secret
                .as_ref()
                .is_none_or(|names| names.iter().any(|n| n.eq_ignore_ascii_case(&decoded)));
            if hide && !value.is_empty() {
                replaced = true;
                format!("{key}=<redacted:{}>", value.len())
            } else {
                pair.to_owned()
            }
        })
        .collect();
    (format!("{path}?{}", pairs.join("&")), replaced)
}

/// `%XX` escapes decoded (lossy UTF-8); a malformed escape is kept as written.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b, hex) {
            (b'%', Some(decoded)) => {
                out.push(decoded);
                i += 3;
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A text on one line, without a length cap (the caller caps it).
fn one_line_unbounded(text: &str) -> String {
    text.replace('\n', "\\n").replace('\r', "\\r")
}

/// The line that reports the lines the throttle held back for one connection and record in the
/// window that just ended.
pub fn format_suppressed(peer: &Peer, record: &str, count: u64) -> String {
    format!("[WIRE-SUPPRESSED rec={record} peer={peer} count={count}]")
}

/// The line that reports events dropped on a full channel.
pub fn format_dropped(count: u64) -> String {
    format!("[WIRE-DROPPED count={count}]")
}

/// Parts of a key name that mark a credential of the catalog's secret marks (password, token,
/// session key, ticket), matched anywhere in the key with `_`, `-` and `.` removed, case-insensitive.
const SECRET_KEY_PARTS: [&str; 5] = ["password", "passwd", "token", "sessionkey", "ticket"];

/// Whole keys (as above) that the catalog marks `secret` as well: the handshake `TKN` and `GUID`,
/// the `hash` of a login and of an invitation, and the `accept_hash` of an alliance (Phase 6).
const SECRET_KEY_NAMES: [&str; 4] = ["tkn", "guid", "hash", "accepthash"];

/// Whether a JSON key is one of the catalog's secret marks (case-insensitive).
pub fn secret_looking_key(key: &str) -> bool {
    let norm: String = key
        .chars()
        .filter(|c| !matches!(c, '_' | '-' | '.' | ' '))
        .flat_map(char::to_lowercase)
        .collect();
    SECRET_KEY_PARTS.iter().any(|p| norm.contains(p)) || SECRET_KEY_NAMES.contains(&norm.as_str())
}

/// The JSON text of a Socket.IO payload with every key kept and the values of secret-looking keys
/// ([`secret_looking_key`], at any depth; every value below such a key too) replaced by
/// `"<redacted:len>"` (`len`: the length of the value's text). A text that is not JSON is written
/// as it is, unless it holds a secret key anywhere: then only `<redacted:len>`.
///
/// The JSON is parsed and written again, so the logged text is not the original bytes: keys come
/// out sorted and numbers normalized (a lossy view; `len` still gives the original size).
pub fn scrub_json(text: &str) -> String {
    scrub_json_marked(text).0
}

/// [`scrub_json`] and whether it replaced anything (the line then says `redacted=true`).
pub fn scrub_json_marked(text: &str) -> (String, bool) {
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(mut value) => {
            let replaced = scrub_value(&mut value, false);
            (value.to_string(), replaced)
        }
        Err(_) if secret_looking_key(text) => (format!("<redacted:{}>", text.len()), true),
        Err(_) => (text.to_owned(), false),
    }
}

/// Replaces the values below a secret key; whether it replaced any.
fn scrub_value(value: &mut serde_json::Value, secret: bool) -> bool {
    use serde_json::Value;
    let mut any = false;
    let replaced = match value {
        Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                any |= scrub_value(inner, secret || secret_looking_key(key));
            }
            None
        }
        Value::Array(items) => {
            for inner in items {
                any |= scrub_value(inner, secret);
            }
            None
        }
        Value::Null => None,
        Value::String(text) => secret.then_some(text.len()),
        Value::Bool(_) | Value::Number(_) => secret.then(|| value.to_string().len()),
    };
    if let Some(len) = replaced {
        *value = Value::String(format!("<redacted:{len}>"));
        any = true;
    }
    any
}
