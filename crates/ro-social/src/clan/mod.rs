//! The clan service: the clan socket (catalog `socketio_service.clan`) and the clan
//! HTTP API (port 8084, K94 P11) on the same listeners.
//!
//! On connect the socket gets `handshake_login` when the session of its `session_key` selected
//! exactly the character its `character_id` claims, with its clan. The members and the changes of a clan are
//! [`seat`]'s (Phase 6 Task 11), its buildings and donations [`buildings`]' (Task 12b), over the
//! [`service::ClanService`] the server puts in. The lucky draw and the spin board are [`games`]' (Phase 7 Tasks 28
//! and 30b), the kingdom window is [`king`]'s (Task 36), the clan boss [`boss`]'s (Task 11c), the Sevenfold gate [`sevenfold`]'s (BATCH18-G).
//! `item-failed-pool` and `item-recovery` go to [`crate::recovery`] (K319), `clan-tickets` to
//! [`crate::tickets`] (K301 (3)), `character-shortcuts` to [`crate::skill_bar`] (F 20690, RE-3.1). An event
//! the catalog refuses on purpose ends before all of them ([`crate::refused`]). `nation-change` is [`nation`]'s (K384 (5)). The Clan Bank log window's `clan-bank` is [`bank_log`]'s (P11-034). The castle tax window's `cdw` is [`castle_tax`]'s (P11-104). Every other clan event is logged by name
//! and ignored: its keys, or those of its answer, are not known (R-PROTO-1).

mod bank_log;
mod buildings;
pub mod castle_tax;
pub mod games;
mod nation;
mod rename;
mod seat;
pub mod service;
mod windows;
mod wire;

pub mod boss;
pub mod king;
pub mod lucky;
pub mod sevenfold;
pub mod spin;

use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use axum::Router;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ro_protocol::facts;
use ro_protocol::socketio::{GetServer, HandshakeLogin, ServerInfo, Service};
use ro_protocol::wire_dump::WireDump;
use ro_util::Clock;
use ro_util::source_limit::SourceRate;
use ro_util::source_places::SOURCE_REFUSED_TOTAL;
use serde_json::{Value, json};
use socketioxide::SocketIo;
use socketioxide::extract::{Event, SocketRef, TryData};
use socketioxide::layer::SocketIoLayer;

use self::seat::ClanSeat;
pub(crate) use self::seat::ClanSlot;
pub use self::seat::ClanSockets;
use crate::actor::{ActorDirectory, ClanCharacter, SessionKey};
use crate::auction::MarketSlot;
use crate::chat::ClanLink;
use crate::companions::{DeskSlot, Seat};
use crate::listener::PeerAddr;
use crate::recovery::{self, RecoverySeat, RecoverySlot};
use crate::refused::RefusedEvents;
use crate::sio::{self, SioTap};
use crate::skill_bar::{self, SkillBarSeat, SkillBarSlot};
use crate::stat_preset::StatPresetSlot;
use crate::tickets::{self, TicketSeat, TicketSlot};
use crate::violation::{Reports, SocialViolation};

const SERVICE: &str = "clan";

/// How long the directory may take to resolve a session. Ours, not protocol: a stalled lookup
/// must not keep the connect handler alive forever.
const DIRECTORY_TIMEOUT: Duration = Duration::from_secs(5);
/// The value of the handshake's `is_king` key for the nation's king (`guessed`, Phase 7: the client opens the
/// king's page by the key).
const IS_KING: i32 = 1;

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
    /// The session lookups of each client address: anybody can invent a key, and one connection can leave
    /// the namespace and enter it again without end. The lookup goes through World's queue, which every
    /// login shares.
    pub lookups: Mutex<SourceRate>,
    /// Where the violations of a verified session go to the server (P9-288).
    pub reports: Reports,
    /// The item windows of the server, once it opened them (K319).
    pub recovery: RecoverySlot,
    /// The ticket desk of the server, once it opened it (K301 (3)).
    pub tickets: TicketSlot,
    /// The skill bar profiles of the server, once it opened them (F 20690, RE-3.1).
    pub skill_bars: SkillBarSlot,
    /// The stat presets of the server, once it opened them (K415 (3)).
    pub stat_presets: StatPresetSlot,
    /// Who answers for the friends and the party board (Phase 6 Tasks 8 and 14).
    pub companions: DeskSlot,
    /// Who answers for the clans (Phase 6 Task 11).
    pub clans: ClanSlot,
    /// Knows the items nobody may order (Phase 6 Task 17).
    pub market: MarketSlot,
    /// The time of the seats that take it (R-ARCH-8; the skill bar seat's pace, social-desks-4).
    pub clock: Arc<dyn Clock>,
}

impl ClanState {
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

/// The clan router: the HTTP routes of the clan API (Node server/index.js:261-265, guessed) and the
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
    // The character the session selected, once the handshake verified it (K319: the item windows name a
    // character, which is compared with this one, never trusted).
    let bound: Arc<OnceLock<ClanCharacter>> = Arc::new(OnceLock::new());
    let handler_bound = Arc::clone(&bound);
    let recovery_seat = Arc::new(RecoverySeat::new(Arc::clone(&state.recovery)));
    let ticket_seat = Arc::new(TicketSeat::new(Arc::clone(&state.tickets)));
    let skill_bar_seat = Arc::new(SkillBarSeat::new(
        Arc::clone(&state.skill_bars),
        Arc::clone(&state.stat_presets),
        Arc::clone(&state.clock),
    ));
    let seat = Arc::new(Seat::new(state.companions.clone()));
    let handler_seat = Arc::clone(&seat);
    let clan_seat = Arc::new(ClanSeat::new(
        state.clans.clone(),
        state.market.clone(),
        Arc::clone(&state.directory),
    ));
    let handler_clan_seat = Arc::clone(&clan_seat);
    let refused = Arc::new(RefusedEvents::new(Service::Clan));
    socket.on_fallback(
        move |socket: SocketRef, Event(event): Event, TryData(data): TryData<Value>| {
            let state = Arc::clone(&handler_state);
            let tap = handler_tap.clone();
            let bound = Arc::clone(&handler_bound);
            let recovery_seat = Arc::clone(&recovery_seat);
            let ticket_seat = Arc::clone(&ticket_seat);
            let skill_bar_seat = Arc::clone(&skill_bar_seat);
            let seat = Arc::clone(&handler_seat);
            let clan_seat = Arc::clone(&handler_clan_seat);
            let refused = Arc::clone(&refused);
            async move {
                // A decided refusal without an answer: its payload is not read (K219 (7), K376 (3)).
                if refused.ends_here(&socket.id, &event) {
                    return;
                }
                let payload = sio::payload(SERVICE, &event, data);
                if recovery::takes(&event) {
                    if !recovery_seat.in_time(&socket)
                        || !still_plays(&bound, &clan_seat, &socket).await
                    {
                        return;
                    }
                    let reports = &state.reports;
                    recovery::on_event(
                        &tap,
                        &socket,
                        &event,
                        payload,
                        bound.get(),
                        reports,
                        &recovery_seat,
                    )
                    .await;
                    return;
                }
                if tickets::takes(&event) {
                    if !ticket_seat.in_time(&socket)
                        || !still_plays(&bound, &clan_seat, &socket).await
                    {
                        return;
                    }
                    tickets::on_event(&tap, &socket, payload, bound.get(), &ticket_seat).await;
                    return;
                }
                if skill_bar::takes(&event) {
                    if !skill_bar_seat.in_time(&socket)
                        || !still_plays(&bound, &clan_seat, &socket).await
                    {
                        return;
                    }
                    skill_bar::on_event(&tap, &socket, payload, bound.get(), &skill_bar_seat).await;
                    return;
                }
                if Seat::takes(&event) {
                    if !seat.in_time(&socket) || !still_plays(&bound, &clan_seat, &socket).await {
                        return;
                    }
                    seat.on_event(&tap, &socket, &event, payload).await;
                    return;
                }
                if ClanSeat::takes(&event) {
                    clan_seat.on_event(&tap, &socket, &event, payload).await;
                    return;
                }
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
    if !state.may_look_up(&socket) {
        metrics::counter!(SOURCE_REFUSED_TOTAL, "limit" => "clan_sessions").increment(1);
        tracing::debug!(
            service = SERVICE,
            sid = %socket.id,
            "too many session lookups of the address, no handshake_login"
        );
        return;
    }
    // The session of a GM answers only at the address of the GM's login; a handshake from elsewhere ends it
    // (K309 (6)).
    let lookup = match socket.req_parts().extensions.get::<PeerAddr>().copied() {
        Some(PeerAddr(peer)) => state.directory.session_character_from(&key, peer.ip()),
        None => state.directory.session_character(&key),
    };
    match tokio::time::timeout(DIRECTORY_TIMEOUT, lookup).await {
        Ok(Some(character)) if character.id == claimed => {
            // A socket connects once: the first verification stays.
            let _ = bound.set(character.clone());
            let clan = state.clans.clan(character.id).await;
            let mut own = wire::character(&character, clan.as_ref());
            // The page of the king opens by this key. No recording of a king's login shows where the official
            // server puts it (`guessed`), so nobody else gets it.
            if state.clans.is_king(character.id).await {
                own.is_king = Some(IS_KING);
            }
            let message = HandshakeLogin::new(own, clan.as_ref().map(wire::clan));
            clan_seat.verified(character.id, key);
            seat.verified(&socket, character.id);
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
            seat.tell_state(&tap, &socket).await;
        }
        // The session selected another character than the client claims: never trust the claim.
        // A client-caused line: a counted violation at `debug`, not a `warn` (G-P2-24, R-SEC-3). It is
        // reported for the session's own character, never for the claimed one (P9-288).
        Ok(Some(character)) => SocialViolation::BindingMismatch.record_of(
            SERVICE,
            &socket.id,
            "character_id mismatch: the session selected another character, no handshake_login",
            character.id,
            &state.reports,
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

/// Whether the session of a verified socket still plays its character (P9-603): the item windows, the tickets, the
/// skill bar profiles,
/// the friends and the board act for the character of the handshake, so each of their requests asks again, as the
/// clan requests do. A socket that was never verified passes; its request is refused by its own handler.
async fn still_plays(
    bound: &OnceLock<ClanCharacter>,
    clan_seat: &ClanSeat,
    socket: &SocketRef,
) -> bool {
    bound.get().is_none() || clan_seat.playing(socket).await.is_some()
}

fn on_event(tap: &SioTap, socket: &SocketRef, event: &str, payload: Value, state: &ClanState) {
    match event {
        GetServer::EVENT => {
            if sio::decode::<GetServer>(tap, SERVICE, GetServer::EVENT, payload).is_some() {
                let reply = ServerInfo::new(state.shard_name.clone());
                sio::emit(tap, socket, SERVICE, ServerInfo::EVENT, &reply);
            }
        }
        other => sio::ignored(tap, SERVICE, Service::Clan.client_events(), other, &payload),
    }
}
