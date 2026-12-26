//! The decided refusals (Phase 8 Task 2; K112, K219 (7)): which requests of the client the server
//! refuses on purpose, why, and whether it answers. One generated table (catalog key `refusal`) that
//! every dispatch point asks before its handlers:
//!
//! | Dispatch point | Lookup |
//! |---|---|
//! | zone TCP, `ro-game` `zone/endpoint_tcp/connection.rs` | [`refused_message`], [`refused_tcp`] |
//! | RPCs, `ro-game` `zone/udp_join/sub_objects.rs` | [`refused_rpc`] |
//! | control messages, `ro-game` `zone/udp_login.rs` (before the welcome) and `zone/udp_join/receive.rs` | [`refused_control`], [`refused_nmt`] |
//! | Socket.IO events of the clients, `ro-social` `clan/mod.rs` | [`refused_socketio`] |
//!
//! A refusal **without an answer** ([`Answer::None`]) ends there: the request is counted and dropped,
//! no handler sees it and nothing is sent. A refusal **with an answer** ([`Answer::Record`]) is
//! counted and goes on to its ordinary handler, which changes nothing but tells the client with the
//! named record.
//!
//! [`never_sent`] lists the messages the server could send and never does (catalog key `never_sent`).

use crate::TcpMessage;
use crate::generated::{matrix, refusals as table};
use crate::nmt::{MESSAGES, NmtMessage};
use crate::socketio::Service;

/// A request the server refuses on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    /// The record id of the request, for example `rpc:NPC_C.ServerChangeItem`.
    pub record: &'static str,
    /// What the request says about its client.
    pub level: RefusalLevel,
    /// What the client is told.
    pub answer: Answer,
    /// The user decision, for example `K218`.
    pub decision: &'static str,
    /// Why the server refuses.
    pub reason: &'static str,
}

/// What a refused request says about its client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefusalLevel {
    /// The unmodified client sends it by itself: counted, never a violation.
    Expected,
    /// A violation that may be a glitch of the client.
    Low,
    /// A violation that is unlikely without a modified client.
    Medium,
    /// A violation that only a modified client can cause.
    High,
}

impl RefusalLevel {
    /// The catalog spelling, also the metric label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Expected => "expected",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// What the client is told about a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Nothing.
    None,
    /// The message with this record id.
    Record(&'static str),
}

impl Refusal {
    /// Whether the dispatch point drops the request: nothing answers it.
    pub const fn is_silent(&self) -> bool {
        matches!(self.answer, Answer::None)
    }
}

/// A message the server never sends on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeverSent {
    /// The record id.
    pub record: &'static str,
    /// The user decision.
    pub decision: &'static str,
    /// Why it is never sent.
    pub reason: &'static str,
}

/// The refusal of the RPC `name` (the client's function name) on `class`.
pub fn refused_rpc(class: &str, name: &str) -> Option<&'static Refusal> {
    let at = table::RPCS
        .binary_search_by(|(c, n, _)| (*c, *n).cmp(&(class, name)))
        .ok()?;
    table::RPCS.get(at).map(|(_, _, refusal)| refusal)
}

/// The refusal of a decoded TCP message.
pub fn refused_message(msg: &TcpMessage) -> Option<&'static Refusal> {
    let id = matrix::tcp_record(msg);
    let at = table::TCP_RECORDS
        .binary_search_by(|refusal| refusal.record.cmp(id))
        .ok()?;
    table::TCP_RECORDS.get(at)
}

/// The refusal of a TCP payload of the client by its first bytes, for a message without a codec:
/// `sub` is the sub-opcode, when the opcode has them.
pub fn refused_tcp(opcode: u8, sub: Option<u8>) -> Option<&'static Refusal> {
    table::TCP
        .iter()
        .find(|(o, s, _)| *o == opcode && (s.is_none() || *s == sub))
        .map(|(_, _, refusal)| refusal)
}

/// The refusal of the control message `name` (without the `NMT_` prefix).
pub fn refused_nmt(name: &str) -> Option<&'static Refusal> {
    let at = table::NMT.binary_search_by(|(n, _)| (*n).cmp(name)).ok()?;
    table::NMT.get(at).map(|(_, refusal)| refusal)
}

/// The refusal of the Socket.IO event `event` (its name on the wire) that a client of `service` emits.
pub fn refused_socketio(service: Service, event: &str) -> Option<&'static Refusal> {
    let service = service.name();
    let at = table::SOCKETIO
        .binary_search_by(|(s, e, _)| (*s, *e).cmp(&(service, event)))
        .ok()?;
    table::SOCKETIO.get(at).map(|(_, _, refusal)| refusal)
}

/// The name of a control message without the `NMT_` prefix.
pub fn control_name(msg: &NmtMessage) -> &'static str {
    let index = msg.index();
    MESSAGES
        .iter()
        .find(|m| m.index == index)
        .map_or("unknown", |m| m.name)
}

/// The refusal of a decoded control message.
pub fn refused_control(msg: &NmtMessage) -> Option<&'static Refusal> {
    refused_nmt(control_name(msg))
}

/// `(class, client function name, refusal)` of every refused RPC, sorted.
pub fn rpcs() -> &'static [(&'static str, &'static str, Refusal)] {
    table::RPCS
}

/// The refused TCP messages, sorted by record id.
pub fn tcp_messages() -> &'static [Refusal] {
    table::TCP_RECORDS
}

/// `(message name, refusal)` of every refused control message, sorted.
pub fn control_messages() -> &'static [(&'static str, Refusal)] {
    table::NMT
}

/// `(service, event name on the wire, refusal)` of every refused Socket.IO event, sorted.
pub fn socketio_events() -> &'static [(&'static str, &'static str, Refusal)] {
    table::SOCKETIO
}

/// The messages the server never sends on purpose, sorted by record id.
pub fn never_sent() -> &'static [NeverSent] {
    table::NEVER_SENT
}
