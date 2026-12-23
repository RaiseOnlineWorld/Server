//! The game events service (catalog `socketio_service.game_events`, K22 stub; port 3492, plain
//! WebSocket without TLS, K94 P11). No event is known (fact `socketio.game_events.events`): the
//! stub accepts the connection, emits nothing and logs every event by name. Guessed: register row
//! "Game events 3492".

use axum::Router;
use axum::routing::get;
use ro_protocol::facts;
use ro_protocol::socketio::Service;
use ro_protocol::wire_dump::WireDump;
use serde_json::Value;
use socketioxide::SocketIo;
use socketioxide::extract::{Event, SocketRef, TryData};
use socketioxide::layer::SocketIoLayer;

use crate::clan::json_fact;
use crate::sio::{self, SioTap};

const SERVICE: &str = "game events";

/// The game events router: `GET /` (fact `socketio.game_events.http_root`) and the Socket.IO layer.
pub(crate) fn router(layer: SocketIoLayer) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { json_fact(facts::SOCKETIO_GAME_EVENTS_HTTP_ROOT) }),
        )
        .layer(layer)
}

/// Registers the game events namespace on `io`.
pub(crate) fn attach(io: &SocketIo, wire: WireDump) {
    io.ns("/", move |socket: SocketRef| {
        let tap = SioTap::new(&wire, Service::GameEvents, &socket);
        async move {
            tracing::debug!(service = SERVICE, sid = %socket.id, "connected");
            socket.on_fallback(move |Event(event): Event, TryData(data): TryData<Value>| {
                let tap = tap.clone();
                async move {
                    let payload = sio::payload(SERVICE, &event, data);
                    sio::ignored(
                        &tap,
                        SERVICE,
                        Service::GameEvents.client_events(),
                        &event,
                        &payload,
                    );
                }
            });
        }
    });
}
