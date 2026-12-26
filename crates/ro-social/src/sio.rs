//! Socket.IO helpers shared by the services: the socketioxide instance, emitting a cataloged
//! payload, reading the handshake query and decoding a client payload without trusting it.
//!
//! Every helper that sees an event also writes it to the development wire log of its socket
//! ([`SioTap`], plan Task 41) when its matrix record is not `implemented`: the JSON text of a
//! record without a `secret` or `sensitive` key, else only its length and the redacting `Debug` of
//! the decoded payload. Nothing is written when the log is off. Each socket's opening request (the
//! WebSocket upgrade: request line and every header) gets one line when the tap is made.

use std::collections::HashMap;
use std::fmt;

use axum::extract::Query;
use ro_protocol::socketio::Service;
use ro_protocol::wire_dump::{Flow, Outcome, Peer, WireDump, WireTap};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use socketioxide::extract::SocketRef;
use socketioxide::layer::SocketIoLayer;
use socketioxide::{ParserConfig, ParserError, SocketIo, TransportType};

use crate::shape;

/// The largest WebSocket message, and frame, a client may send, in bytes; a larger one closes its
/// connection. Guessed: twice the largest known client event, a Say line (255 characters written as
/// JSON escapes and 200 character ids, under 8 KiB). The library's own bounds are 64 MiB a message and
/// 16 MiB a frame, and a frame's memory is reserved from the length its header claims, so a few hundred
/// strangers could take all memory of the server (Phase 8 Task 34).
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024;

/// The Socket.IO instance of one service: WebSocket transport only (the client never polls, spike),
/// socketioxide defaults for ping (25 s / 20 s, as the spike served), messages of at most
/// [`MAX_MESSAGE_BYTES`], and no binary attachments: no cataloged event has any, and the library would
/// keep 10 MB of them for each connection.
pub(crate) fn socket_io() -> (SocketIoLayer, SocketIo) {
    SocketIo::builder()
        .transports([TransportType::Websocket])
        .ws_max_message_size(MAX_MESSAGE_BYTES)
        .ws_max_frame_size(MAX_MESSAGE_BYTES)
        .with_parser(ParserConfig::common().max_incoming_binaries(0))
        .build_layer()
}

/// The development wire log of one socket (plan Task 41): the socket's tap and the catalog name
/// of its service.
#[derive(Debug, Clone, Default)]
pub(crate) struct SioTap {
    tap: WireTap,
    service: &'static str,
}

impl SioTap {
    /// The tap of `socket` of `service`; logs nothing when `wire` is off. Made once per socket at
    /// connect: it writes the socket's opening request to the wire log (the client's identity token
    /// is looked for in its headers, Phase 2 Task 18).
    pub(crate) fn new(wire: &WireDump, service: Service, socket: &SocketRef) -> Self {
        // The tap follows the log's switch itself: every hook checks it before it copies anything.
        let tap = Self {
            tap: wire.tap(Peer::Socket(socket.id.to_string())),
            service: service.name(),
        };
        tap.upgrade(socket);
        tap
    }

    /// Writes the request that opened `socket` (method, path and query, every header) to the wire
    /// log; the catalog's `secret` query values are redacted when the line is formatted (K120).
    /// Nothing is copied when the log is off.
    fn upgrade(&self, socket: &SocketRef) {
        self.tap.socketio_upgrade(self.service, || {
            let parts = socket.req_parts();
            let target = parts
                .uri
                .path_and_query()
                .map_or_else(|| parts.uri.to_string(), |pq| pq.as_str().to_owned());
            let headers = parts
                .headers
                .iter()
                .map(|(name, value)| {
                    (
                        name.as_str().to_owned(),
                        String::from_utf8_lossy(value.as_bytes()).into_owned(),
                    )
                })
                .collect();
            (parts.method.to_string(), target, headers)
        });
    }
}

/// Emits `payload` as `event`; a failure (socket already closed) is logged at `debug`. The wire
/// log knows the record by the payload type.
pub(crate) fn emit<T: Serialize + fmt::Debug + 'static>(
    tap: &SioTap,
    socket: &SocketRef,
    service: &'static str,
    event: &'static str,
    payload: &T,
) {
    send(socket, service, event, payload);
    tap.tap.socketio_payload::<T>(
        Flow::Out,
        tap.service,
        event,
        Outcome::Sent,
        || serde_json::to_string(payload).unwrap_or_default(),
        || Some(format!("{payload:?}")),
    );
}

/// Emits the JSON `payload` of the record type `R` as `event` (a reply built as JSON).
pub(crate) fn emit_value<R: 'static>(
    tap: &SioTap,
    socket: &SocketRef,
    service: &'static str,
    event: &'static str,
    payload: &Value,
) {
    send(socket, service, event, payload);
    tap.tap.socketio_payload::<R>(
        Flow::Out,
        tap.service,
        event,
        Outcome::Sent,
        || payload.to_string(),
        || None,
    );
}

fn send<T: Serialize + ?Sized>(
    socket: &SocketRef,
    service: &'static str,
    event: &'static str,
    payload: &T,
) {
    if let Err(error) = socket.emit(event, payload) {
        tracing::debug!(service, sid = %socket.id, event, %error, "emit failed");
    }
}

/// The handshake query of the socket (decoded, last value of a repeated key wins). A query that
/// does not parse counts as empty. Keys are client-controlled: std `HashMap` (SipHash, R-SEC-4).
pub(crate) fn query(socket: &SocketRef) -> HashMap<String, String> {
    Query::<HashMap<String, String>>::try_from_uri(&socket.req_parts().uri)
        .map(|Query(map)| map)
        .unwrap_or_default()
}

/// The handshake keys of `service` as `key=present|absent`. Values are never logged (R-SEC-1).
pub(crate) fn query_presence(service: Service, query: &HashMap<String, String>) -> String {
    service
        .handshake_query()
        .iter()
        .map(|key| {
            let state = if query.contains_key(key.name) {
                "present"
            } else {
                "absent"
            };
            format!("{}={state}", key.name)
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// The payload of an event: the decoded value, or `null` when the event had none or it did not
/// decode (logged, the event is still handled as one without payload).
pub(crate) fn payload(
    service: &'static str,
    event: &str,
    data: Result<Value, ParserError>,
) -> Value {
    match data {
        Ok(value) => value,
        // The parser's message can quote the payload (R-SEC-1): it is not logged.
        Err(_) => {
            tracing::debug!(service, event = %shape::event_name(event), "payload did not decode");
            Value::Null
        }
    }
}

/// Decodes a modeled client payload. A payload of the wrong shape is logged by event name and
/// error class only (a serde message can quote the value, R-SEC-1) and dropped (R-PROTO-7). The
/// wire log gets the event either way (`handled` or `refused`).
///
/// No modeled client payload is an array; an array is refused here with its own log line, and the
/// generated client payload types refuse every value that is not a JSON object as well (G-Q-31).
pub(crate) fn decode<T: DeserializeOwned + fmt::Debug + 'static>(
    tap: &SioTap,
    service: &'static str,
    event: &'static str,
    value: Value,
) -> Option<T> {
    let text = tap.tap.is_on().then(|| value.to_string());
    let decoded = if value.is_array() {
        tracing::debug!(service, event, "payload rejected: an array, not an object");
        None
    } else {
        match serde_json::from_value::<T>(value) {
            Ok(decoded) => Some(decoded),
            Err(error) => {
                tracing::debug!(service, event, class = ?error.classify(), "payload rejected");
                None
            }
        }
    };
    let outcome = if decoded.is_some() {
        Outcome::Handled
    } else {
        Outcome::Refused
    };
    tap.tap.socketio_payload::<T>(
        Flow::In,
        tap.service,
        event,
        outcome,
        || text.unwrap_or_default(),
        || decoded.as_ref().map(|d| format!("{d:?}")),
    );
    decoded
}

/// Logs an event the stub accepts without acting on it, by shape (R-SEC-1).
pub(crate) fn accepted(service: &'static str, event: &'static str, value: &Value) {
    tracing::debug!(service, event, shape = %shape::shape(value), "event accepted");
}

/// Logs an event that is not handled: a known but not modeled one, or an unknown one, by name.
/// The wire log gets it as `ignored` (an event without a record: its length only).
pub(crate) fn ignored(
    tap: &SioTap,
    service: &'static str,
    known: &[&str],
    event: &str,
    payload: &Value,
) {
    tap.tap.socketio(
        Flow::In,
        tap.service,
        event,
        Outcome::Ignored,
        || payload.to_string(),
        || None,
    );
    let kind = if known.contains(&event) {
        "not modeled"
    } else {
        "unknown"
    };
    tracing::debug!(service, event = %shape::event_name(event), kind, "event ignored");
}
