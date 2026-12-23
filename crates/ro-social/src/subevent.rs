//! The subevent / lucky draw service (catalog `socketio_service.subevent`, K22 stub; port 8435,
//! TLS). Every payload is guessed after the Node prototype (luckydraw-socket-server.js:58-108, K93;
//! register rows "Subevent 8435 payloads" and "Subevent payload keys").
//!
//! On connect and on `Server_SubEventAuth` the client gets `Client_SubEventAuthResult {success:true}`
//! and `Client_SubEventList {events:[]}`. The four lucky draw requests get their cataloged replies.
//! The open and session replies copy every request key over their own (Node's `...data`), so a
//! client can set `success` or `sessionId` in them: that is logged, and nothing on the server ever
//! reads those values back (R-PROTO-7).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::Router;
use axum::routing::get;
use ro_protocol::facts;
use ro_protocol::socketio::{
    LuckyDrawCleanReply, LuckyDrawCleanSession, LuckyDrawClose, LuckyDrawCloseReply, LuckyDrawOpen,
    LuckyDrawOpenReply, LuckyDrawSession, LuckyDrawSessionReply, Service, SubEventAuth,
    SubEventAuthResult, SubEventList,
};
use ro_protocol::wire_dump::WireDump;
use serde_json::{Map, Value};
use socketioxide::SocketIo;
use socketioxide::extract::{Event, SocketRef, TryData};
use socketioxide::layer::SocketIoLayer;

use crate::clan::json_fact;
use crate::sio::{self, SioTap};

const SERVICE: &str = "subevent";

/// The reply keys a client could override through the echoed request (catalog
/// `lucky_draw_open_reply` / `lucky_draw_session_reply` params `success` and `sessionId`).
const OVERRIDABLE_KEYS: [&str; 2] = ["success", "sessionId"];

/// What the subevent handlers share.
pub(crate) struct SubeventState {
    /// Source of the draw session ids: a counter, not the clock (R-ARCH-8).
    next_session: AtomicU64,
    /// The development wire log (Task 41; off unless `log.wire_dump`).
    wire: WireDump,
}

impl SubeventState {
    /// The state of a fresh service whose sockets write to the wire log `wire`.
    pub(crate) fn new(wire: WireDump) -> Self {
        Self {
            next_session: AtomicU64::new(0),
            wire,
        }
    }

    fn session_id(&self) -> String {
        let n = self.next_session.fetch_add(1, Ordering::Relaxed);
        format!("{}{n}", facts::SOCKETIO_SUBEVENT_SESSION_ID_PREFIX)
    }
}

/// The subevent router: `GET /` (Node server/index.js:222, guessed) and the Socket.IO layer.
pub(crate) fn router(layer: SocketIoLayer) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { json_fact(facts::SOCKETIO_SUBEVENT_HTTP_ROOT) }),
        )
        .layer(layer)
}

/// Registers the subevent namespace on `io`.
pub(crate) fn attach(io: &SocketIo, state: Arc<SubeventState>) {
    io.ns("/", move |socket: SocketRef| {
        let state = Arc::clone(&state);
        let tap = SioTap::new(&state.wire, Service::Subevent, &socket);
        async move {
            tracing::debug!(service = SERVICE, sid = %socket.id, "connected");
            let handler_tap = tap.clone();
            socket.on_fallback(
                move |socket: SocketRef, Event(event): Event, TryData(data): TryData<Value>| {
                    let state = Arc::clone(&state);
                    let tap = handler_tap.clone();
                    async move {
                        let payload = sio::payload(SERVICE, &event, data);
                        on_event(&tap, &socket, &event, payload, &state);
                    }
                },
            );
            // catalog fact socketio.subevent.on_connect_emit
            send_auth_result(&tap, &socket);
        }
    });
}

fn send_auth_result(tap: &SioTap, socket: &SocketRef) {
    sio::emit(
        tap,
        socket,
        SERVICE,
        SubEventAuthResult::EVENT,
        &SubEventAuthResult::new(true),
    );
    sio::emit(
        tap,
        socket,
        SERVICE,
        SubEventList::EVENT,
        &SubEventList::new(Vec::new()),
    );
}

/// Logs the reply keys the client overrides through the echo (names only).
fn log_overrides(event: &'static str, request: &Map<String, Value>) {
    for key in OVERRIDABLE_KEYS {
        if request.contains_key(key) {
            tracing::debug!(
                service = SERVICE,
                event,
                key,
                "client request overrides a reply key"
            );
        }
    }
}

fn on_event(tap: &SioTap, socket: &SocketRef, event: &str, payload: Value, state: &SubeventState) {
    match event {
        SubEventAuth::EVENT => {
            // The session binding is the prototype's; the stub keeps none and never logs the key.
            if sio::decode::<SubEventAuth>(tap, SERVICE, SubEventAuth::EVENT, payload).is_some() {
                send_auth_result(tap, socket);
            }
        }
        LuckyDrawOpen::EVENT => {
            if let Some(LuckyDrawOpen(request)) =
                sio::decode::<LuckyDrawOpen>(tap, SERVICE, LuckyDrawOpen::EVENT, payload)
            {
                log_overrides(LuckyDrawOpen::EVENT, &request);
                let reply = LuckyDrawOpenReply::new(true, state.session_id(), request);
                emit_json::<LuckyDrawOpenReply>(
                    tap,
                    socket,
                    LuckyDrawOpenReply::EVENT,
                    reply.to_json(),
                );
            }
        }
        LuckyDrawClose::EVENT => {
            if sio::decode::<LuckyDrawClose>(tap, SERVICE, LuckyDrawClose::EVENT, payload).is_some()
            {
                let reply = LuckyDrawCloseReply::new(true);
                sio::emit(tap, socket, SERVICE, LuckyDrawCloseReply::EVENT, &reply);
            }
        }
        LuckyDrawSession::EVENT => {
            if let Some(LuckyDrawSession(request)) =
                sio::decode::<LuckyDrawSession>(tap, SERVICE, LuckyDrawSession::EVENT, payload)
            {
                log_overrides(LuckyDrawSession::EVENT, &request);
                let reply = LuckyDrawSessionReply::new(true, Vec::new(), request);
                emit_json::<LuckyDrawSessionReply>(
                    tap,
                    socket,
                    LuckyDrawSessionReply::EVENT,
                    reply.to_json(),
                );
            }
        }
        LuckyDrawCleanSession::EVENT => {
            if sio::decode::<LuckyDrawCleanSession>(
                tap,
                SERVICE,
                LuckyDrawCleanSession::EVENT,
                payload,
            )
            .is_some()
            {
                let reply = LuckyDrawCleanReply::new(true);
                sio::emit(tap, socket, SERVICE, LuckyDrawCleanReply::EVENT, &reply);
            }
        }
        other => sio::ignored(
            tap,
            SERVICE,
            Service::Subevent.client_events(),
            other,
            &payload,
        ),
    }
}

/// Emits a reply of the record type `R` built as JSON.
fn emit_json<R: 'static>(
    tap: &SioTap,
    socket: &SocketRef,
    event: &'static str,
    reply: Result<Value, serde_json::Error>,
) {
    match reply {
        Ok(value) => sio::emit_value::<R>(tap, socket, SERVICE, event, &value),
        Err(error) => {
            tracing::debug!(service = SERVICE, event, class = ?error.classify(), "reply not encoded")
        }
    }
}
