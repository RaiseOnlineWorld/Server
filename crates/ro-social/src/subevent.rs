//! The subevent / lucky draw service (catalog `socketio_service.subevent`; port 8435, TLS). Plan Phase 7
//! Task 30b and P9-499: a frame only. The lucky draw runs over the clan socket and the zone; no window of the
//! client needs this service (RE 7-24, `docs/phase-7/re-daily.md`). Payload shapes follow the Node prototype
//! (luckydraw-socket-server.js:58-108, K93) and stay guessed (register rows "Subevent 8435 payloads").
//!
//! - **Nothing before the sign-in.** The client signs in with `Server_SubEventAuth` first (RE 7-24); a socket
//!   that never does hears nothing (catalog fact `socketio.subevent.on_connect_emit`). Node's priming success on
//!   connect is not carried over: it told every socket it was accepted.
//! - **The sign-in looks the session up.** A key that names a live session which selected a character gets
//!   `Client_SubEventAuthResult {success:true}` and the empty `Client_SubEventList`, and the socket is bound to
//!   that character: it joins the character's room, so the end of the login closes it
//!   ([`crate::session_end`]). Every other key gets `{success:false}` and no list. The lookups of one client
//!   address are limited, as the clan socket's are; the key is never logged (R-SEC-1).
//! - **The draw requests are refused and logged** (K219 (7), catalog key `refusal`): open, close, session and
//!   clean are counted by [`RefusedEvents`] and answered with their reply saying that nothing was done. A
//!   request's content is never read and nothing of it goes back to the client: Node's echo (`...data`), a
//!   reflection channel, is gone (R-PROTO-7).

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use ro_protocol::facts;
use ro_protocol::socketio::{
    LuckyDrawCleanReply, LuckyDrawCleanSession, LuckyDrawClose, LuckyDrawCloseReply, LuckyDrawOpen,
    LuckyDrawOpenReply, LuckyDrawSession, LuckyDrawSessionReply, Service, SubEventAuth,
    SubEventAuthResult, SubEventList,
};
use ro_protocol::wire_dump::WireDump;
use ro_util::source_limit::SourceRate;
use ro_util::source_places::SOURCE_REFUSED_TOTAL;
use serde_json::Value;
use socketioxide::SocketIo;
use socketioxide::extract::{Event, SocketRef, TryData};
use socketioxide::layer::SocketIoLayer;

use crate::actor::{ActorDirectory, SessionKey};
use crate::clan::json_fact;
use crate::companions::room;
use crate::listener::PeerAddr;
use crate::refused::RefusedEvents;
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

const SERVICE: &str = "subevent";

/// How long the directory may take to resolve a session. Ours, not protocol (the clan socket's value): a
/// stalled lookup must not keep the handler alive forever.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);

/// What the subevent handlers share.
pub(crate) struct SubeventState {
    /// Resolves the session key of a sign-in.
    directory: Arc<dyn ActorDirectory>,
    /// The session lookups of each client address: anybody can invent a key, and every lookup goes through
    /// World's queue, which every login shares.
    lookups: Mutex<SourceRate>,
    /// The development wire log (Task 41; off unless `log.wire_dump`).
    wire: WireDump,
}

impl SubeventState {
    /// The state of a fresh service that looks sessions up in `directory`, at most as often per address as
    /// `lookups` allows, and whose sockets write to the wire log `wire`.
    pub(crate) fn new(
        directory: Arc<dyn ActorDirectory>,
        lookups: SourceRate,
        wire: WireDump,
    ) -> Self {
        Self {
            directory,
            lookups: Mutex::new(lookups),
            wire,
        }
    }

    /// Whether the client of `socket` may have one more session looked up now.
    fn may_look_up(&self, socket: &SocketRef) -> bool {
        let Some(PeerAddr(peer)) = socket.req_parts().extensions.get::<PeerAddr>().copied() else {
            return true;
        };
        self.lookups
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .admit(peer.ip(), tokio::time::Instant::now().into_std())
    }
}

/// What one subevent socket is: whose, once a sign-in was accepted, and its refused requests.
struct SubeventSeat {
    /// The character the accepted session selected. A socket is bound once.
    character: OnceLock<i64>,
    refused: RefusedEvents,
}

/// The subevent router: `GET /` (Node server/index.js:230, guessed) and the Socket.IO layer.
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
            let seat = Arc::new(SubeventSeat {
                character: OnceLock::new(),
                refused: RefusedEvents::new(Service::Subevent),
            });
            // catalog fact socketio.subevent.on_connect_emit: nothing is sent before the sign-in.
            socket.on_fallback(
                move |socket: SocketRef, Event(event): Event, TryData(data): TryData<Value>| {
                    let state = Arc::clone(&state);
                    let tap = tap.clone();
                    let seat = Arc::clone(&seat);
                    async move {
                        // A decided refusal is counted and logged before anything reads its payload (K219 (7)).
                        if seat.refused.ends_here(&socket.id, &event) {
                            return;
                        }
                        let payload = sio::payload(SERVICE, &event, data);
                        on_event(&tap, &socket, &event, payload, &state, &seat).await;
                    }
                },
            );
        }
    });
}

async fn on_event(
    tap: &SioTap,
    socket: &SocketRef,
    event: &str,
    payload: Value,
    state: &SubeventState,
    seat: &SubeventSeat,
) {
    match event {
        SubEventAuth::EVENT => {
            let Some(auth) =
                sio::decode::<SubEventAuth>(tap, SERVICE, SubEventAuth::EVENT, payload)
            else {
                SocialViolation::Malformed.record(SERVICE, &socket.id, "subevent sign-in");
                return;
            };
            let key = SessionKey::new(auth.session_key);
            let is_accepted = sign_in(socket, &key, state, seat).await;
            let result = SubEventAuthResult::new(is_accepted);
            emit(tap, socket, SubEventAuthResult::EVENT, &result);
            if is_accepted {
                let list = SubEventList::new(Vec::new());
                emit(tap, socket, SubEventList::EVENT, &list);
            }
        }
        // The answers of the refused draw requests (catalog `refusal` answers): nothing was done, and the
        // request is not read.
        LuckyDrawOpen::EVENT => {
            let reply = LuckyDrawOpenReply::new(false, String::new());
            emit(tap, socket, LuckyDrawOpenReply::EVENT, &reply);
        }
        LuckyDrawClose::EVENT => {
            let reply = LuckyDrawCloseReply::new(false);
            emit(tap, socket, LuckyDrawCloseReply::EVENT, &reply);
        }
        LuckyDrawSession::EVENT => {
            let reply = LuckyDrawSessionReply::new(false, Vec::new());
            emit(tap, socket, LuckyDrawSessionReply::EVENT, &reply);
        }
        LuckyDrawCleanSession::EVENT => {
            let reply = LuckyDrawCleanReply::new(false);
            emit(tap, socket, LuckyDrawCleanReply::EVENT, &reply);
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

/// Whether the session of `key` is live, selected a character and may own the socket; binds the socket to that
/// character the first time. Every refusal is logged without the key (R-SEC-1).
async fn sign_in(
    socket: &SocketRef,
    key: &SessionKey,
    state: &SubeventState,
    seat: &SubeventSeat,
) -> bool {
    if key.expose().is_empty() {
        SocialViolation::Malformed.record(SERVICE, &socket.id, "subevent sign-in without a key");
        return false;
    }
    if !state.may_look_up(socket) {
        metrics::counter!(SOURCE_REFUSED_TOTAL, "limit" => "subevent_sessions").increment(1);
        tracing::debug!(
            service = SERVICE,
            sid = %socket.id,
            "too many session lookups of the address, sign-in refused"
        );
        return false;
    }
    // The session of a GM answers only at the address of the GM's login (K309 (6)), as on the clan socket.
    let lookup = match socket.req_parts().extensions.get::<PeerAddr>().copied() {
        Some(PeerAddr(peer)) => state.directory.session_character_from(key, peer.ip()),
        None => state.directory.session_character(key),
    };
    let character = match tokio::time::timeout(LOOKUP_TIMEOUT, lookup).await {
        Ok(Some(character)) => character.id,
        Ok(None) => {
            tracing::debug!(
                service = SERVICE,
                sid = %socket.id,
                "session not resolved, sign-in refused"
            );
            return false;
        }
        Err(_) => {
            tracing::debug!(
                service = SERVICE,
                sid = %socket.id,
                "session lookup timed out, sign-in refused"
            );
            return false;
        }
    };
    let bound = *seat.character.get_or_init(|| {
        socket.join(room(character));
        character
    });
    if bound != character {
        // The socket belongs to another character's session already: a second key never takes it over.
        SocialViolation::BindingMismatch.record(
            SERVICE,
            &socket.id,
            "subevent sign-in with the session of another character",
        );
        return false;
    }
    true
}

/// Sends `message` as the event `event` of this service.
fn emit<T: serde::Serialize + std::fmt::Debug + 'static>(
    tap: &SioTap,
    socket: &SocketRef,
    event: &'static str,
    message: &T,
) {
    sio::emit(tap, socket, SERVICE, event, message);
}
