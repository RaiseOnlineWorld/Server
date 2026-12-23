//! The clan service (K22 stub): the clan socket (catalog `socketio_service.clan`) and the clan
//! HTTP API (port 8084, K94 P11) on the same listeners.
//!
//! On connect the socket gets `handshake_login` when the session of its `session_key` selected
//! exactly the character its `character_id` claims (never a clan in Phase 1: `clan` is null). `get-server`, `get-members` and `buffs` are answered
//! with the cataloged empty forms. The other clan events (`teleport-event`, `lucky`, `message`) are
//! not modeled: logged by name and ignored.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ro_protocol::facts;
use ro_protocol::socketio::{
    Buffs, BuffsReply, GetMembers, GetServer, HandshakeLogin, MembersReply, ServerInfo, Service,
};
use ro_protocol::wire_dump::WireDump;
use serde_json::{Value, json};
use socketioxide::SocketIo;
use socketioxide::extract::{Event, SocketRef, TryData};
use socketioxide::layer::SocketIoLayer;

use crate::actor::{ActorDirectory, ClanCharacter, SessionKey};
use crate::chat::ClanLink;
use crate::listener::PeerAddr;
use crate::sio::{self, SioTap};
use crate::violation::SocialViolation;

const SERVICE: &str = "clan";

/// How long the directory may take to resolve a session. Ours, not protocol: a stalled lookup
/// must not keep the connect handler alive forever.
const DIRECTORY_TIMEOUT: Duration = Duration::from_secs(5);

/// What the clan handlers share.
pub(crate) struct ClanState {
    /// The shard name of the `get-server` reply.
    pub shard_name: String,
    /// Resolves the acting character of a socket.
    pub directory: Arc<dyn ActorDirectory>,
    /// The development wire log (Task 41; off unless `log.wire_dump`).
    pub wire: WireDump,
    /// Tells the chat task which verified clan socket plays which character from which address
    /// (the chat socket's binding, Phase 2 Task 18).
    pub chat: ClanLink,
}

/// The clan router: the HTTP routes of the clan API (Node server/index.js:253-257, guessed) and the
/// Socket.IO layer.
pub(crate) fn router(layer: SocketIoLayer) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { json_fact(facts::SOCKETIO_CLAN_HTTP_HTTP_ROOT) }),
        )
        .route(
            facts::SOCKETIO_CLAN_HTTP_LIST_ROUTE,
            get(|| async { json_fact(facts::SOCKETIO_CLAN_HTTP_CLAN_LIST) }),
        )
        .route(
            &format!("{}{{id}}", facts::SOCKETIO_CLAN_HTTP_CLAN_ROUTE_PREFIX),
            get(clan_by_id),
        )
        .layer(layer)
}

/// A JSON body taken verbatim from a catalog fact.
pub(crate) fn json_fact(body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// `GET /api/clan/:id`: no clans exist, so every id is the unknown clan without members. The id is
/// echoed only when it is a decimal integer; anything else is not a clan route (404).
async fn clan_by_id(Path(id): Path<String>) -> Response {
    if id.parse::<i64>().is_err() {
        return StatusCode::NOT_FOUND.into_response();
    }
    axum::Json(json!({
        "id": id,
        "name": facts::SOCKETIO_CLAN_HTTP_UNKNOWN_CLAN_NAME,
        "members": [],
    }))
    .into_response()
}

/// Registers the clan namespace on `io`.
pub(crate) fn attach(io: &SocketIo, state: Arc<ClanState>) {
    io.ns("/", move |socket: SocketRef| {
        let state = Arc::clone(&state);
        async move { on_connect(socket, state).await }
    });
}

/// The handshake claim of a clan socket: the session key and the claimed character id (both
/// client-controlled). Only their presence is logged (R-SEC-1).
fn claim(socket: &SocketRef) -> (Option<SessionKey>, Option<i64>) {
    let query = sio::query(socket);
    tracing::debug!(
        service = SERVICE,
        sid = %socket.id,
        query = %sio::query_presence(Service::Clan, &query),
        "connected"
    );
    let session_key = query
        .get("session_key")
        .filter(|key| !key.is_empty())
        .map(|key| SessionKey::new(key.clone()));
    let character_id = query.get("character_id").and_then(|id| id.parse().ok());
    (session_key, character_id)
}

async fn on_connect(socket: SocketRef, state: Arc<ClanState>) {
    let (session_key, claimed) = claim(&socket);
    let tap = SioTap::new(&state.wire, Service::Clan, &socket);
    let handler_state = Arc::clone(&state);
    let handler_tap = tap.clone();
    socket.on_fallback(
        move |socket: SocketRef, Event(event): Event, TryData(data): TryData<Value>| {
            let state = Arc::clone(&handler_state);
            let tap = handler_tap.clone();
            async move {
                let payload = sio::payload(SERVICE, &event, data);
                on_event(&tap, &socket, &event, payload, &state);
            }
        },
    );
    let chat = state.chat.clone();
    socket.on_disconnect(move |socket: SocketRef| {
        let chat = chat.clone();
        async move { chat.gone(socket.id).await }
    });
    let (Some(key), Some(claimed)) = (session_key, claimed) else {
        tracing::debug!(
            service = SERVICE,
            sid = %socket.id,
            "session_key or character_id missing or malformed, no handshake_login"
        );
        return;
    };
    let lookup = state.directory.session_character(&key);
    match tokio::time::timeout(DIRECTORY_TIMEOUT, lookup).await {
        Ok(Some(character)) if character.id == claimed => {
            let message = HandshakeLogin::new(character_json(&character), None);
            sio::emit(&tap, &socket, SERVICE, HandshakeLogin::EVENT, &message);
            // The chat socket of the same client binds to this character (Phase 2 Task 18).
            let peer = socket.req_parts().extensions.get::<PeerAddr>().copied();
            // The chat task checks that the socket is still connected when it takes the report,
            // so a disconnect in between cannot leave a dead clan socket behind.
            if let Some(PeerAddr(peer)) = peer {
                state
                    .chat
                    .verified(socket.clone(), tap.clone(), peer.ip(), character.id)
                    .await;
            }
        }
        // The session selected another character than the client claims: never trust the claim.
        // A client-caused line: a counted violation at `debug`, not a `warn` (G-P2-24, R-SEC-3).
        Ok(Some(_)) => SocialViolation::BindingMismatch.record(
            SERVICE,
            &socket.id,
            "character_id mismatch: the session selected another character, no handshake_login",
        ),
        Ok(None) => tracing::debug!(
            service = SERVICE,
            sid = %socket.id,
            "session not resolved, no handshake_login"
        ),
        Err(_) => tracing::debug!(
            service = SERVICE,
            sid = %socket.id,
            "session lookup timed out, no handshake_login"
        ),
    }
}

/// The `character` object of `handshake_login` (key names as captured, prototype
/// docs/auxiliary-sockets.md 6.2; `loyalty` is a decimal string there).
fn character_json(c: &ClanCharacter) -> Value {
    json!({
        "id": c.id,
        "user_id": c.user_id,
        "name": c.name,
        "level": c.level,
        "loyalty": c.loyalty.to_string(),
        "loyaltymonthly": c.loyalty_monthly,
        "nclan_id": c.clan_id,
        "nation": c.nation,
        "class": c.class,
        "race": c.race,
        "awakelevel": c.awake_level,
        // Meaning unresolved: sent as captured, by user decision (fact, guessed).
        "seek_open": facts::SOCKETIO_CLAN_HANDSHAKE_LOGIN_SEEK_OPEN,
    })
}

fn on_event(tap: &SioTap, socket: &SocketRef, event: &str, payload: Value, state: &ClanState) {
    match event {
        GetServer::EVENT => {
            if sio::decode::<GetServer>(tap, SERVICE, GetServer::EVENT, payload).is_some() {
                let reply = ServerInfo::new(state.shard_name.clone());
                sio::emit(tap, socket, SERVICE, ServerInfo::EVENT, &reply);
            }
        }
        GetMembers::EVENT => {
            if sio::decode::<GetMembers>(tap, SERVICE, GetMembers::EVENT, payload).is_some() {
                sio::emit(
                    tap,
                    socket,
                    SERVICE,
                    MembersReply::EVENT,
                    &MembersReply::new(Vec::new()),
                );
            }
        }
        Buffs::EVENT => {
            if sio::decode::<Buffs>(tap, SERVICE, Buffs::EVENT, payload).is_some() {
                // catalog buffs_reply.results: the lists buffs, passives and active_buffs, empty.
                let results = json!({"buffs": [], "passives": [], "active_buffs": []});
                sio::emit(
                    tap,
                    socket,
                    SERVICE,
                    BuffsReply::EVENT,
                    &BuffsReply::new(results, None),
                );
            }
        }
        other => sio::ignored(tap, SERVICE, Service::Clan.client_events(), other, &payload),
    }
}
