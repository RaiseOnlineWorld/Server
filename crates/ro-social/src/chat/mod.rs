//! The chat+auction listener (catalog `socketio_service.chat_auction`) and the chat service (Phase 2
//! Task 18). Chat and auction share one listener; the `Host` header of the handshake tells them
//! apart (spike; Node server/index.js:196-205): the auction host goes to [`crate::auction`], every
//! other host to chat, as in the prototype.
//!
//! One chat task owns every chat socket and the character index (R-ARCH-3); the socket handlers
//! only decode and hand the events to it. Lifecycle commands (connect, disconnect, the asks'
//! answers, the clan service's reports) wait for room in its queue; client lines are dropped and
//! counted when it is full. A socket is bound to a character by
//! [`binding`] (the directory finds the identity, the client's `ClientRegistration` must agree);
//! an unbound socket's chat is refused. Lines are routed by [`route`] (K126) within the
//! [`limit`]s, and every delivered line is the s2c `chatMessage` built from the sender's identity,
//! never from the client's claims. A line whose hearers only the game knows (Say, party, clan,
//! alliance) asks for them first ([`hearers`]). Chat text is never logged (R-SEC-1, R-LOG-7/8); the shape and the
//! type are logged at `debug`. World's [`presence`] updates keep the bindings with the players
//! (Phase 2 Task 30): a logout ends a binding, an admission checks the waiting registrations again.
//!
//! **Reconnect (G-P2-14, official session 3 S3.5).** The client reconnects to the same address with
//! a fresh engine.io handshake (new query nonces, no session id) and sends its
//! `ClientRegistration` again; after a server restart that is a new socket of an empty chat task.
//! It is bound like any socket, through the directory (World), never from the URL; while its
//! player is not in the game it stays unbound until the player's admission (a presence update).

pub mod binding;
mod hearers;
pub mod identity;
pub mod limit;
pub mod mute;
pub mod notice;
pub mod presence;
mod route;

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use futures::future::BoxFuture;
use ro_protocol::facts;
use ro_protocol::socketio::{ChatMessage, ChatMessageOut, ClientRegistration, PmBlock, Service};
use ro_protocol::wire_dump::WireDump;
use ro_util::source_places::{REPEATED_LINE_INTERVAL, RepeatedLines};
use serde_json::Value;
use socketioxide::SocketIo;
use socketioxide::extract::{Event, SocketRef, TryData};
use socketioxide::layer::SocketIoLayer;
use socketioxide::socket::Sid;
use tokio::sync::mpsc;

use self::binding::{BindRule, ChatDirectory, ChatHandshake, ChatIdentity, Choice, choose};
use self::hearers::Hearers;
use self::limit::{ChatLimits, INTAKE_RATE, Limiter, REGISTRATION_RATE, check_text};
use self::mute::{Mute, MuteSink};
use self::notice::{NoticeSink, ServerNotice};
use self::presence::{Lookup, News, PresenceSink, PresenceUpdate};
use self::route::{Online, Route, route};
use crate::auction::{AuctionSeat, AuctionState};
use crate::listener::PeerAddr;
use crate::sio::SioTap;
use crate::violation::{Reports, SocialViolation};
use crate::{auction, sio};

const SERVICE: &str = "chat";

/// Commands the chat task queue holds. Ours, not protocol. Lifecycle commands wait for room
/// ([`deliver`]); client lines are dropped and counted when it is full ([`offer`]).
const CHAT_QUEUE: usize = 1024;

/// How long the directory may take to answer one ask. Ours, not protocol.
const DIRECTORY_TIMEOUT: Duration = Duration::from_secs(5);

/// How often a flooding socket gets a `warn` line; repeats are counted at `debug`. Ours.
const FLOOD_WARN_INTERVAL: Duration = REPEATED_LINE_INTERVAL;

/// Client lines the full chat queue dropped.
pub const CHAT_DROPPED_TOTAL: &str = "ro_social_chat_dropped_total";

/// Chat commands whose handling panicked; must stay 0.
pub const CHAT_PANICS_TOTAL: &str = "ro_social_chat_panics_total";

/// What the chat service needs.
pub(crate) struct ChatSettings {
    /// Finds the character behind a socket.
    pub directory: Arc<dyn ChatDirectory>,
    /// The limits of every socket.
    pub limits: ChatLimits,
    /// The development wire log (Task 41; off unless `log.wire_dump`).
    pub wire: WireDump,
    /// Where the violations of bound sockets go to the server (P9-288).
    pub reports: Reports,
    /// What the sockets of the auction host get.
    pub auction: AuctionState,
}

/// The chat+auction router: the Socket.IO layer only.
pub(crate) fn router(layer: SocketIoLayer) -> Router {
    Router::new().layer(layer)
}

/// What the clan service tells the chat task: which session-verified clan socket plays which
/// character from which address (the chat socket's binding, Phase 2 Task 18). Both are lifecycle
/// commands: they wait for room in the queue, never dropped.
#[derive(Debug, Clone)]
pub(crate) struct ClanLink {
    tx: mpsc::Sender<Command>,
}

impl ClanLink {
    /// The clan socket `clan` from `peer` got its `handshake_login` for `character` (its session
    /// selected that character).
    /// `tap` is the clan socket's wire log: the chat task emits its server notices on it.
    pub(crate) async fn verified(
        &self,
        clan: SocketRef,
        tap: SioTap,
        peer: IpAddr,
        character: i64,
    ) {
        deliver(
            &self.tx,
            Command::ClanVerified {
                clan,
                tap,
                peer,
                character,
            },
        )
        .await;
    }

    /// The clan socket `clan` disconnected.
    pub(crate) async fn gone(&self, clan: Sid) {
        deliver(&self.tx, Command::ClanGone { clan }).await;
    }
}

/// The ways into the chat task besides its sockets.
pub(crate) struct ChatLinks {
    /// The clan service reports its verified sockets through it.
    pub clan: ClanLink,
    /// The server wiring hands World's presence updates through it.
    pub presence: PresenceSink,
    /// The server wiring hands the GM notices for the clan sockets through it.
    pub notices: NoticeSink,
    /// The server wiring hands the mutes of the players through it.
    pub mutes: MuteSink,
    /// The end of a login session closes the chat socket of its character through it (Phase 8 Task 19).
    pub ends: EndSink,
}

/// Where the end of a login session reaches the chat task (Phase 8 Task 19): the chat socket bound to the
/// session's character closes. Waits for room in the queue (a lifecycle command, never dropped); after the
/// chat task ended it does nothing.
#[derive(Debug, Clone)]
pub(crate) struct EndSink {
    tx: mpsc::WeakSender<Command>,
}

impl EndSink {
    /// Closes the chat socket bound to `character`, if one is.
    pub(crate) async fn close(&self, character: i64) {
        if let Some(tx) = self.tx.upgrade() {
            deliver(&tx, Command::SessionEnded { character }).await;
        }
    }
}

/// Starts the chat task and registers the shared namespace on `io`; each socket is routed by its
/// `Host` header. Returns the clan service's link and the presence sink.
pub(crate) fn attach(io: &SocketIo, settings: ChatSettings) -> ChatLinks {
    let (tx, rx) = mpsc::channel(CHAT_QUEUE);
    let wire = settings.wire.clone();
    let auction_state = settings.auction.clone();
    let link = ChatLinks {
        clan: ClanLink { tx: tx.clone() },
        presence: PresenceSink { tx: tx.downgrade() },
        notices: NoticeSink { tx: tx.downgrade() },
        mutes: MuteSink { tx: tx.downgrade() },
        ends: EndSink { tx: tx.downgrade() },
    };
    // The task keeps only a weak sender for its own asks, so it ends once the handlers are gone.
    tokio::spawn(ChatTask::new(settings, tx.downgrade()).run(rx));
    io.ns("/", move |socket: SocketRef| {
        let tap = SioTap::new(&wire, Service::ChatAuction, &socket);
        let tx = tx.clone();
        let auction_state = auction_state.clone();
        async move {
            let query = sio::query(&socket);
            let presence = sio::query_presence(Service::ChatAuction, &query);
            if is_auction_host(&socket) {
                tracing::debug!(service = auction::SERVICE, sid = %socket.id, query = %presence, "connected");
                let seat = Arc::new(AuctionSeat::new(auction_state));
                socket.on_fallback(
                    move |socket: SocketRef, Event(event): Event, TryData(data): TryData<Value>| {
                        let tap = tap.clone();
                        let seat = Arc::clone(&seat);
                        async move {
                            let payload = sio::payload(auction::SERVICE, &event, data);
                            seat.on_event(&tap, &socket, &event, payload).await;
                        }
                    },
                );
                return;
            }
            tracing::debug!(service = SERVICE, sid = %socket.id, query = %presence, "connected");
            let Some(PeerAddr(peer)) = socket.req_parts().extensions.get::<PeerAddr>().copied()
            else {
                tracing::debug!(service = SERVICE, sid = %socket.id, "no peer address, socket not served");
                return;
            };
            let handshake = ChatHandshake::new(
                peer,
                query.get("GUID").cloned(),
                query.get("RND").cloned(),
                query.get("TKN").cloned(),
            );
            deliver(
                &tx,
                Command::Connected {
                    sid: socket.id,
                    socket: socket.clone(),
                    tap: tap.clone(),
                    handshake,
                },
            )
            .await;
            let gone = tx.clone();
            socket.on_disconnect(move |socket: SocketRef| {
                let gone = gone.clone();
                async move { deliver(&gone, Command::Gone { sid: socket.id }).await }
            });
            // A socket that closed before its disconnect handler was registered: no handler will
            // report it.
            if !socket.connected() {
                deliver(&tx, Command::Gone { sid: socket.id }).await;
                return;
            }
            let intake = Arc::new(Mutex::new(Limiter::new(&INTAKE_RATE, Instant::now())));
            socket.on_fallback(
                move |socket: SocketRef, Event(event): Event, TryData(data): TryData<Value>| {
                    let tap = tap.clone();
                    let tx = tx.clone();
                    let intake = Arc::clone(&intake);
                    async move {
                        if !admits(&intake, Instant::now()) {
                            SocialViolation::Flood.record(
                                SERVICE,
                                &socket.id,
                                "client events over the intake rate",
                            );
                            return;
                        }
                        let payload = sio::payload(SERVICE, &event, data);
                        on_event(&tap, &tx, socket.id, &event, payload);
                    }
                },
            );
        }
    });
    link
}

/// Whether the handshake's `Host` header (port removed, case ignored) is the auction host.
fn is_auction_host(socket: &SocketRef) -> bool {
    let Some(host) = socket
        .req_parts()
        .headers
        .get(axum::http::header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    name.eq_ignore_ascii_case(facts::SOCKETIO_AUCTION_HOST)
}

/// Whether a socket's next event may enter the chat task's queue ([`INTAKE_RATE`]).
fn admits(intake: &Mutex<Limiter>, now: Instant) -> bool {
    intake
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take(&INTAKE_RATE, now)
}

/// Decodes a chat event and offers it to the chat task (a client line: dropped when the queue is
/// full).
fn on_event(tap: &SioTap, tx: &mpsc::Sender<Command>, sid: Sid, event: &str, payload: Value) {
    match event {
        ClientRegistration::EVENT => {
            if let Some(registration) =
                sio::decode::<ClientRegistration>(tap, SERVICE, ClientRegistration::EVENT, payload)
            {
                offer(tx, Command::Registration { sid, registration });
            }
        }
        ChatMessage::EVENT => {
            let shape = crate::shape::shape(&payload);
            // Every chat line that reaches the handler is logged by type and shape (never its
            // text), so none can vanish without a line (E2E round 3).
            tracing::debug!(
                service = SERVICE,
                %sid,
                message_type = payload.get("MessageType").and_then(serde_json::Value::as_f64),
                %shape,
                "chat line received"
            );
            match sio::decode::<ChatMessage>(tap, SERVICE, ChatMessage::EVENT, payload) {
                Some(message) => {
                    offer(
                        tx,
                        Command::Message {
                            sid,
                            message,
                            at: Instant::now(),
                        },
                    );
                }
                None => SocialViolation::Malformed.record(SERVICE, &sid, &shape),
            }
        }
        PmBlock::EVENT => {
            if let Some(block) = sio::decode::<PmBlock>(tap, SERVICE, PmBlock::EVENT, payload) {
                offer(tx, Command::PmBlock { sid, block });
            }
        }
        other => sio::ignored(
            tap,
            SERVICE,
            Service::ChatAuction.client_events(),
            other,
            &payload,
        ),
    }
}

/// Hands a lifecycle command to the chat task: waits for room (bounded, never dropped). Only a
/// stopped task loses it.
async fn deliver(tx: &mpsc::Sender<Command>, command: Command) {
    if tx.send(command).await.is_err() {
        tracing::debug!(
            service = SERVICE,
            "chat task stopped, lifecycle command not delivered"
        );
    }
}

/// Offers a client line to the chat task; a full queue drops it and counts it. Whether it was
/// queued.
fn offer(tx: &mpsc::Sender<Command>, command: Command) -> bool {
    match tx.try_send(command) {
        Ok(()) => true,
        Err(_) => {
            metrics::counter!(CHAT_DROPPED_TOTAL).increment(1);
            tracing::debug!(
                service = SERVICE,
                "chat queue full or closed, client line dropped"
            );
            false
        }
    }
}

/// What the handlers, the clan service, World's presence and the asks tell the chat task.
/// `Registration`, `Message` and `PmBlock` are client lines ([`offer`]); every other command is a
/// lifecycle command ([`deliver`]).
enum Command {
    /// World admitted a character to a channel or saw it leave ([`presence`]).
    Presence(PresenceUpdate),
    /// Presence updates were lost: every registered socket is looked up again.
    Resync,
    /// A server notice for the verified clan sockets ([`notice`]).
    Notice(ServerNotice),
    /// All mutes of a character ([`mute`]).
    Mutes {
        character: i64,
        mutes: Vec<Mute>,
    },
    Connected {
        sid: Sid,
        socket: SocketRef,
        tap: SioTap,
        handshake: ChatHandshake,
    },
    Registration {
        sid: Sid,
        registration: ClientRegistration,
    },
    /// The candidates of the registration of `generation`, each with the rule that found it; `None` when the
    /// directory gave no whole answer. `recheck` when the server asked again for a registration already judged.
    Resolved {
        sid: Sid,
        generation: u64,
        registration: ClientRegistration,
        candidates: Option<Vec<(ChatIdentity, BindRule)>>,
        recheck: bool,
    },
    /// Who hears a line of the socket that had to ask ([`hearers`]).
    LineReady {
        sid: Sid,
        line: ChatMessage,
        hearers: Hearers,
    },
    /// What the directory says now of a character whose bound socket was announced again.
    Refreshed(ChatIdentity),
    /// A clan socket got its `handshake_login` (see [`ClanLink`]); taken only while it is still
    /// connected.
    ClanVerified {
        clan: SocketRef,
        tap: SioTap,
        peer: IpAddr,
        character: i64,
    },
    ClanGone {
        clan: Sid,
    },
    Message {
        sid: Sid,
        message: ChatMessage,
        at: Instant,
    },
    PmBlock {
        sid: Sid,
        block: PmBlock,
    },
    Gone {
        sid: Sid,
    },
    /// World ended the login session of `character` (Phase 8 Task 19): its bound chat socket closes.
    SessionEnded {
        character: i64,
    },
}

/// What a `pmBlock` said, bounded: its `action` is not stored as sent (M-3). Nothing reads it back
/// (no s2c exists); it is kept as the notification the client sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PmBlockNote {
    /// `{}`.
    Empty,
    /// `{action: "unblock"}`.
    Unblock,
    /// Any other `action`.
    Other,
}

impl PmBlockNote {
    fn of(block: &PmBlock) -> Self {
        match block.action.as_deref() {
            None => Self::Empty,
            Some(UNBLOCK) => Self::Unblock,
            Some(_) => Self::Other,
        }
    }
}

/// `pmBlock.action` of an unblock (captured at login).
const UNBLOCK: &str = "unblock";

/// One chat socket.
struct Entry {
    socket: SocketRef,
    tap: SioTap,
    handshake: ChatHandshake,
    identity: Option<ChatIdentity>,
    /// The character the socket was last bound to, kept when the binding ends: the end of that character's
    /// session closes the socket even when the player's leave reached the chat task first (Phase 8 Task 19).
    last_character: Option<i64>,
    /// A `pmBlock` that came before the socket was bound (the client sends it at login, before its
    /// `ClientRegistration`); kept for the character the socket binds to.
    pending_pm_block: Option<PmBlockNote>,
    registration_limiter: Limiter,
    /// When the socket's last flood `warn` was written.
    flood_warned: Option<Instant>,
    /// When the socket's last `ambiguous` `info` line was written (K128).
    ambiguous_logged: Option<Instant>,
    /// One ask (binding or hearers) runs at a time per socket.
    asking: bool,
    /// The generation of the socket's latest registration: an answer of an older one is stale.
    generation: u64,
    /// The latest registration not asked for yet (newer ones replace it).
    pending_registration: Option<ClientRegistration>,
    /// The pending registration is a server-side re-check of one already judged: a mismatch it
    /// finds is not recorded again (Task 30 review M-1).
    pending_is_recheck: bool,
    /// A binding lookup is in flight: a presence update that concerns it makes its answer stale (Task 30
    /// review I-1, P9-293).
    lookup: Option<Lookup>,
    /// The socket's latest registration, kept after its lookup: a presence update checks it again
    /// (Task 30; Task 18 review M-2).
    last_registration: Option<ClientRegistration>,
    /// Lines waiting to ask for their hearers. They belong to the character the socket is bound to
    /// and end with the binding.
    pending_lines: VecDeque<ChatMessage>,
}

/// The chat task: owns every chat socket and the indexes (R-ARCH-3). Socket ids and names are
/// client-influenced keys: std `HashMap` (SipHash, R-SEC-4).
struct ChatTask {
    settings: ChatSettings,
    /// A weak sender for the asks' answers: the task does not keep its own queue open.
    tx: mpsc::WeakSender<Command>,
    sockets: HashMap<Sid, Entry>,
    /// The bound socket of each character.
    by_character: HashMap<i64, Sid>,
    /// The message rate of each character that wrote since it came into the game: of the character,
    /// not of the socket, so a new connection does not fill it again.
    limiters: HashMap<i64, Limiter>,
    /// The last `pmBlock` of each character: the whisper block list is the client's own (official
    /// session S3.8); the server only keeps the notification across reconnects.
    pm_blocks: HashMap<i64, PmBlockNote>,
    /// The session-verified clan sockets of each peer address and their characters.
    clan_peers: HashMap<IpAddr, Vec<(Sid, i64)>>,
    /// The session-verified clan sockets themselves: the server notices go to them.
    clan_sockets: HashMap<Sid, ClanSocket>,
    /// The mutes of each muted character ([`mute`]).
    mutes: HashMap<i64, Vec<Mute>>,
    /// The presence updates the binding lookups in flight may not have seen ([`presence`]).
    news: News,
}

/// A session-verified clan socket.
struct ClanSocket {
    socket: SocketRef,
    tap: SioTap,
    character: i64,
}

impl ChatTask {
    fn new(settings: ChatSettings, tx: mpsc::WeakSender<Command>) -> Self {
        Self {
            settings,
            tx,
            sockets: HashMap::new(),
            by_character: HashMap::new(),
            limiters: HashMap::new(),
            pm_blocks: HashMap::new(),
            clan_peers: HashMap::new(),
            clan_sockets: HashMap::new(),
            mutes: HashMap::new(),
            news: News::default(),
        }
    }

    async fn run(mut self, mut rx: mpsc::Receiver<Command>) {
        let lines = RepeatedLines::new(REPEATED_LINE_INTERVAL);
        while let Some(command) = rx.recv().await {
            self.guarded(&lines, |task| task.handle(command));
        }
    }

    /// Runs `work`; a panic in it costs this one command, not the chat of all players until the next
    /// restart (Phase 8 Task 34, finding 10). The indexes may miss an entry afterwards; they are checked
    /// again with every presence update and every new registration.
    fn guarded(&mut self, lines: &RepeatedLines, work: impl FnOnce(&mut Self)) {
        if catch_unwind(AssertUnwindSafe(|| work(self))).is_err() {
            metrics::counter!(CHAT_PANICS_TOTAL).increment(1);
            if let Some(repeats) = lines.due("panic", Instant::now()) {
                tracing::error!(
                    service = SERVICE,
                    repeats,
                    "a chat command caused a panic; it was dropped"
                );
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Connected {
                sid,
                socket,
                tap,
                handshake,
            } => {
                if !socket.connected() {
                    return;
                }
                let now = Instant::now();
                self.sockets.insert(
                    sid,
                    Entry {
                        socket,
                        tap,
                        handshake,
                        identity: None,
                        last_character: None,
                        pending_pm_block: None,
                        registration_limiter: Limiter::new(&REGISTRATION_RATE, now),
                        flood_warned: None,
                        ambiguous_logged: None,
                        asking: false,
                        generation: 0,
                        pending_registration: None,
                        pending_is_recheck: false,
                        lookup: None,
                        last_registration: None,
                        pending_lines: VecDeque::new(),
                    },
                );
            }
            Command::Registration { sid, registration } => self.registration(sid, registration),
            Command::Resolved {
                sid,
                generation,
                registration,
                candidates,
                recheck,
            } => self.resolved(
                sid,
                generation,
                &registration,
                candidates.as_deref(),
                recheck,
            ),
            Command::LineReady { sid, line, hearers } => self.line_ready(sid, &line, hearers),
            Command::Refreshed(identity) => self.refreshed(identity),
            Command::ClanVerified {
                clan: socket,
                tap,
                peer,
                character,
            } => {
                // A socket that closed since its report has sent (or will send) its ClanGone
                // before this point is taken; it must not be noted then.
                if !socket.connected() {
                    return;
                }
                let clan = socket.id;
                self.clan_sockets.insert(
                    clan,
                    ClanSocket {
                        socket,
                        tap,
                        character,
                    },
                );
                tracing::debug!(service = SERVICE, %clan, character_id = character, "verified clan socket noted");
                let sockets = self.clan_peers.entry(peer).or_default();
                sockets.retain(|(sid, _)| *sid != clan);
                sockets.push((clan, character));
            }
            Command::ClanGone { clan } => {
                self.clan_sockets.remove(&clan);
                let mut removed = false;
                self.clan_peers.retain(|_, sockets| {
                    let before = sockets.len();
                    sockets.retain(|(sid, _)| *sid != clan);
                    removed |= sockets.len() < before;
                    !sockets.is_empty()
                });
                if removed {
                    tracing::debug!(service = SERVICE, %clan, "verified clan socket gone");
                }
            }
            Command::Message { sid, message, at } => self.message(sid, message, at),
            Command::PmBlock { sid, block } => self.pm_block(sid, &block),
            Command::Gone { sid } => self.gone(sid),
            Command::Presence(update) => self.presence(update),
            Command::Resync => self.resync(),
            Command::Notice(notice) => self.notice(&notice),
            Command::Mutes { character, mutes } => self.set_mutes(character, mutes),
            Command::SessionEnded { character } => self.session_ended(character),
        }
    }

    /// World ended the login session of `character` (Phase 8 Task 19): the chat sockets of the character close
    /// their connections: the one bound to it, and one whose binding to it ended without another binding since
    /// (the player's leave reached the chat task first, or a newer socket took over). Each disconnect handler
    /// reports [`Command::Gone`]. A socket bound to another character, or never bound to this one, stays open.
    fn session_ended(&mut self, character: i64) {
        let closing: Vec<Sid> = self
            .sockets
            .iter()
            .filter(|(_, entry)| match &entry.identity {
                Some(identity) => identity.character == character,
                None => entry.last_character == Some(character),
            })
            .map(|(sid, _)| *sid)
            .collect();
        for sid in &closing {
            if let Some(entry) = self.sockets.get(sid) {
                entry.socket.close_connection();
            }
        }
        tracing::debug!(
            service = SERVICE,
            character_id = character,
            closed = closing.len(),
            "session ended: chat sockets of the character closed"
        );
    }

    /// A `ClientRegistration`: sent at every connect and zone or channel change (official session
    /// 3, S3.5), so every one is checked again. Over [`REGISTRATION_RATE`] it is a flood
    /// violation; a newer one replaces one not asked for yet and makes the answer of an older ask
    /// stale.
    fn registration(&mut self, sid: Sid, registration: ClientRegistration) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        if !entry
            .registration_limiter
            .take(&REGISTRATION_RATE, Instant::now())
        {
            const DETAIL: &str = "registrations over the rate";
            match entry.identity.as_ref().map(|identity| identity.character) {
                Some(character) => SocialViolation::Flood.record_of(
                    SERVICE,
                    &sid,
                    DETAIL,
                    character,
                    &self.settings.reports,
                ),
                None => SocialViolation::Flood.record(SERVICE, &sid, DETAIL),
            }
            return;
        }
        entry.generation = entry.generation.wrapping_add(1);
        entry.last_registration = Some(registration.clone());
        entry.pending_registration = Some(registration);
        entry.pending_is_recheck = false;
        if entry.asking {
            tracing::debug!(service = SERVICE, %sid, generation = entry.generation, "chat registration waits for the running lookup");
        }
        self.pump(sid);
    }

    /// Starts the socket's next ask when none runs: the pending registration first, then the
    /// oldest waiting line. The answer comes back as a lifecycle command.
    fn pump(&mut self, sid: Sid) {
        let Some(tx) = self.tx.upgrade() else {
            return;
        };
        let directory = Arc::clone(&self.settings.directory);
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        if entry.asking {
            return;
        }
        if let Some(registration) = entry.pending_registration.take() {
            entry.asking = true;
            let recheck = std::mem::take(&mut entry.pending_is_recheck);
            entry.lookup = Some(Lookup {
                since: self.news.now(),
            });
            let generation = entry.generation;
            // The candidates: the characters of the session-verified clan sockets from the same
            // address, then the players admitted from it (controller ruling, K128, guessed).
            let by_clan: Vec<_> = self
                .clan_peers
                .get(&entry.handshake.peer().ip())
                .into_iter()
                .flatten()
                .map(|&(_, character)| directory.character_identity(character))
                .collect();
            let by_admission = directory.candidates(&entry.handshake);
            tracing::debug!(service = SERVICE, %sid, generation, "chat binding lookup started");
            tokio::spawn(async move {
                // A lookup that times out, or that does not know every player of the address, decides
                // nothing: its partial candidates are dropped (review N-1), and a binding stays as it is
                // (P9-293).
                let candidates = lookup_candidates(by_clan, by_admission, DIRECTORY_TIMEOUT).await;
                if candidates.is_none() {
                    tracing::debug!(service = SERVICE, %sid, "chat binding lookup without a whole answer");
                }
                let answer = Command::Resolved {
                    sid,
                    generation,
                    registration,
                    candidates,
                    recheck,
                };
                deliver(&tx, answer).await;
            });
            return;
        }
        let Some(character) = entry.identity.as_ref().map(|i| i.character) else {
            // Unbound now: its waiting lines go nowhere.
            entry.pending_lines.clear();
            return;
        };
        if let Some(line) = entry.pending_lines.pop_front() {
            entry.asking = true;
            let ask = hearers::ask(directory.as_ref(), character, &line, DIRECTORY_TIMEOUT);
            tokio::spawn(async move {
                let hearers = ask.await;
                deliver(&tx, Command::LineReady { sid, line, hearers }).await;
            });
        }
    }

    fn resolved(
        &mut self,
        sid: Sid,
        generation: u64,
        registration: &ClientRegistration,
        candidates: Option<&[(ChatIdentity, BindRule)]>,
        recheck: bool,
    ) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        entry.asking = false;
        let lookup = entry.lookup.take();
        let is_current = generation == entry.generation;
        let bound = entry.identity.as_ref().map(|i| i.character);
        let peer = entry.handshake.peer().ip();
        let is_concerned = |lookup: Lookup| {
            let named = candidates
                .into_iter()
                .flatten()
                .map(|(who, _)| who.character);
            let clan = self.clan_peers.get(&peer).into_iter().flatten();
            let clan = clan.map(|&(_, character)| character);
            let characters = bound.into_iter().chain(named).chain(clan);
            self.news.concerns(lookup.since, peer, characters)
        };
        if !is_current {
            // A newer registration came while this one was asked for, or the socket was superseded:
            // the newer lookup decides.
            tracing::debug!(service = SERVICE, %sid, "stale chat binding answer dropped");
        } else if lookup.is_some_and(is_concerned) {
            // A presence update that concerns the answer came while it was asked for (review I-1): the
            // registration is asked for again.
            tracing::debug!(service = SERVICE, %sid, "stale chat binding answer dropped");
            if let Some(entry) = self.sockets.get_mut(&sid) {
                entry.generation = entry.generation.wrapping_add(1);
                entry.pending_registration = Some(registration.clone());
                entry.pending_is_recheck = recheck;
            }
        } else if let Some(candidates) = candidates {
            self.bind(sid, registration, candidates, recheck);
        } else if let Some(character) = bound {
            // No whole answer decides nothing (P9-293): the binding stays until World says the player left
            // (a presence update) or an answer finds another character.
            tracing::debug!(service = SERVICE, %sid, character_id = character, "chat binding kept without a whole answer");
        } else {
            // Unbound, it stays so: the same as an answer that finds nobody.
            self.bind(sid, registration, &[], recheck);
        }
        self.pump(sid);
    }

    fn bind(
        &mut self,
        sid: Sid,
        registration: &ClientRegistration,
        candidates: &[(ChatIdentity, BindRule)],
        recheck: bool,
    ) {
        let Some(entry) = self.sockets.get(&sid) else {
            return;
        };
        let choice = match self.settings.directory.identity_key() {
            Some(key) => identity::choose_by_token(key, &entry.handshake, candidates, registration),
            None => choose(candidates, registration),
        };
        let (identity, rule) = match choice {
            Choice::Bind(identity, rule) => (identity, rule),
            Choice::Nobody => {
                self.unbind(sid);
                tracing::debug!(service = SERVICE, %sid, "no character found for the chat socket");
                return;
            }
            Choice::Mismatch(_) if recheck => {
                // Review M-1: the client's registration was judged when it came; a server-side
                // re-check records nothing again.
                self.unbind(sid);
                tracing::debug!(service = SERVICE, %sid, "chat re-check found no confirming character");
                return;
            }
            Choice::Mismatch(mismatch) => {
                self.unbind(sid);
                SocialViolation::BindingMismatch.record(SERVICE, &sid, mismatch.as_str());
                return;
            }
            Choice::Transferring => {
                // Task 18 review M-2: a socket in transfer is no violation; the player's admission
                // (a presence update) checks the registration again.
                self.unbind(sid);
                tracing::debug!(service = SERVICE, %sid, "chat socket waits for its player's transfer");
                return;
            }
            Choice::Ambiguous(count) => {
                // K128: players behind one address in the same zone; not a violation. A later
                // registration tries again. One `info` line per socket per minute (review N-3).
                self.unbind(sid);
                let now = Instant::now();
                let first = self.sockets.get_mut(&sid).is_some_and(|entry| {
                    let due = entry.ambiguous_logged.is_none_or(|last| {
                        now.saturating_duration_since(last) >= FLOOD_WARN_INTERVAL
                    });
                    if due {
                        entry.ambiguous_logged = Some(now);
                    }
                    due
                });
                if first {
                    tracing::info!(
                        service = SERVICE,
                        %sid,
                        rule = "ambiguous",
                        candidates = count,
                        "chat socket not bound: more than one character behind the address confirms it"
                    );
                } else {
                    tracing::debug!(service = SERVICE, %sid, rule = "ambiguous", candidates = count, "chat socket still ambiguous");
                }
                return;
            }
        };
        // A socket that was bound to another character drops that binding first, with the lines that
        // still wait: they must not be spoken as the new one.
        if self.bound_character(sid) != Some(identity.character) {
            self.unbind(sid);
        }
        // A newer socket of the character takes over (reconnect: a fresh handshake, S3.5). The
        // superseded socket forgets its registrations and its lookup in flight, so no presence
        // re-check can bind it back (Task 30 review I-2); a registration of its own would.
        if let Some(older) = self.by_character.insert(identity.character, sid)
            && older != sid
            && let Some(entry) = self.sockets.get_mut(&older)
        {
            entry.identity = None;
            entry.last_registration = None;
            entry.pending_registration = None;
            entry.pending_is_recheck = false;
            entry.generation = entry.generation.wrapping_add(1);
            tracing::debug!(service = SERVICE, sid = %older, "chat socket superseded by a newer one");
        }
        tracing::debug!(
            service = SERVICE,
            %sid,
            character_id = identity.character,
            zone = identity.zone_number,
            rule = rule.as_str(),
            "chat socket bound"
        );
        let character = identity.character;
        let pending = self.sockets.get_mut(&sid).and_then(|entry| {
            entry.identity = Some(identity);
            entry.last_character = Some(character);
            entry.pending_pm_block.take()
        });
        if let Some(note) = pending {
            self.keep_pm_block(sid, character, note);
        }
    }

    /// The character the socket speaks for now.
    fn bound_character(&self, sid: Sid) -> Option<i64> {
        Some(self.sockets.get(&sid)?.identity.as_ref()?.character)
    }

    /// Drops the socket's binding (its character keeps no socket).
    fn unbind(&mut self, sid: Sid) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        entry.pending_lines.clear();
        if let Some(identity) = entry.identity.take()
            && self.by_character.get(&identity.character) == Some(&sid)
        {
            self.by_character.remove(&identity.character);
        }
    }

    fn gone(&mut self, sid: Sid) {
        self.unbind(sid);
        if self.sockets.remove(&sid).is_some() {
            tracing::debug!(service = SERVICE, %sid, "chat socket gone");
        }
    }

    /// `pmBlock`: the client keeps its whisper block list itself and hides blocked names' whispers
    /// (peer static RE, official session S3.8); the c2s event only notifies. The server keeps the
    /// character's last one and enforces nothing. The client sends it at login before its
    /// `ClientRegistration`: an unbound socket keeps it until it is bound.
    fn pm_block(&mut self, sid: Sid, block: &PmBlock) {
        let Some(entry) = self.sockets.get_mut(&sid) else {
            return;
        };
        let note = PmBlockNote::of(block);
        let Some(character) = entry.identity.as_ref().map(|i| i.character) else {
            tracing::debug!(service = SERVICE, %sid, "pmBlock kept until the socket is bound");
            entry.pending_pm_block = Some(note);
            return;
        };
        self.keep_pm_block(sid, character, note);
    }

    fn keep_pm_block(&mut self, sid: Sid, character: i64, note: PmBlockNote) {
        tracing::debug!(
            service = SERVICE,
            %sid,
            character_id = character,
            with_action = note != PmBlockNote::Empty,
            "pmBlock kept"
        );
        self.pm_blocks.insert(character, note);
    }

    fn message(&mut self, sid: Sid, message: ChatMessage, at: Instant) {
        let limits = self.settings.limits;
        let reports = &self.settings.reports;
        let Some(entry) = self.sockets.get_mut(&sid) else {
            tracing::debug!(service = SERVICE, %sid, "chat line dropped: the socket is gone");
            return;
        };
        let Some(identity) = entry.identity.clone() else {
            SocialViolation::Unbound.record(SERVICE, &sid, "chat line of an unbound socket");
            return;
        };
        let limiter = self
            .limiters
            .entry(identity.character)
            .or_insert_with(|| Limiter::new(&limits, at));
        if !limiter.take(&limits, at) {
            let warn = entry
                .flood_warned
                .is_none_or(|last| at.saturating_duration_since(last) >= FLOOD_WARN_INTERVAL);
            if warn {
                entry.flood_warned = Some(at);
                tracing::warn!(service = SERVICE, %sid, character_id = identity.character, "chat flood: lines over the rate refused");
            }
            SocialViolation::Flood.record_of(
                SERVICE,
                &sid,
                "over the rate",
                identity.character,
                reports,
            );
            return;
        }
        if let Err(problem) = check_text(&message.message, &limits) {
            SocialViolation::Malformed.record_of(
                SERVICE,
                &sid,
                problem.as_str(),
                identity.character,
                reports,
            );
            return;
        }
        if hearers::must_ask(message.message_type.get()) {
            self.queue_line(sid, message);
            return;
        }
        self.deliver_line(sid, &identity, &message, None);
    }

    fn deliver_line(
        &mut self,
        sid: Sid,
        identity: &ChatIdentity,
        message: &ChatMessage,
        hearers: Option<&[i64]>,
    ) {
        let message_type = message.message_type.get();
        if self.is_muted(identity.character, message_type, Instant::now()) {
            tracing::debug!(
                service = SERVICE,
                %sid,
                character_id = identity.character,
                message_type,
                "chat line of a muted player dropped"
            );
            let is_whisper = message_type == ChatMessage::MESSAGE_TYPE_WHISPER;
            self.settings
                .directory
                .tell_muted(identity.character, is_whisper);
            return;
        }
        let online = self.online();
        let Some(sender) = online.iter().find(|o| o.character == identity.character) else {
            tracing::debug!(
                service = SERVICE,
                %sid,
                character_id = identity.character,
                message_type,
                "chat line not delivered: the sender is not online"
            );
            return;
        };
        match route(sender, message, &online, hearers) {
            Route::Deliver(targets) => {
                let out = outgoing(identity, message_type, &message.message);
                // Say, Whisper and Party keep their recipient ids in the log; the others reach many
                // sockets and log counts only (rate-safe), and nothing is collected unless debug
                // logging is on. A Say line's ids are bounded by the players in range of the
                // sender, which in a crowd (a town square, an event) makes a long debug line.
                let debug = tracing::enabled!(tracing::Level::DEBUG);
                let counts_only = matches!(
                    message_type,
                    ChatMessage::MESSAGE_TYPE_YELL
                        | ChatMessage::MESSAGE_TYPE_GLOBAL
                        | ChatMessage::MESSAGE_TYPE_GUILD
                        | ChatMessage::MESSAGE_TYPE_ALLIANCE
                );
                let mut sockets = 0_usize;
                let mut sent = Vec::new();
                for target in &targets {
                    if let Some((target_sid, entry)) = self
                        .by_character
                        .get(target)
                        .and_then(|sid| self.sockets.get(sid).map(|entry| (sid, entry)))
                    {
                        sio::emit(
                            &entry.tap,
                            &entry.socket,
                            SERVICE,
                            ChatMessageOut::EVENT,
                            &out,
                        );
                        sockets = sockets.saturating_add(1);
                        if debug && !counts_only {
                            sent.push(target_sid.to_string());
                        }
                    }
                }
                if counts_only {
                    tracing::debug!(
                        service = SERVICE,
                        %sid,
                        character_id = identity.character,
                        message_type,
                        recipients = targets.len(),
                        sockets,
                        "chat line delivered"
                    );
                } else {
                    // The resolved recipients (character ids, the sender's own echo included) and
                    // the sockets that got the line (E2E round 3: the whisper target).
                    tracing::debug!(
                        service = SERVICE,
                        %sid,
                        character_id = identity.character,
                        message_type,
                        recipients = ?targets,
                        sockets = ?sent,
                        "chat line delivered"
                    );
                }
            }
            Route::Undelivered(reason) => {
                tracing::debug!(service = SERVICE, %sid, message_type, reason, "chat line not delivered");
            }
            Route::NotOnline => {
                // The client shows its own whisper itself, so without a word the sender would think
                // that it arrived (official: `Player is not online`).
                tracing::debug!(service = SERVICE, %sid, message_type, reason = "unknown or offline player id", "chat line not delivered");
                self.settings.directory.tell_not_online(identity.character);
            }
            Route::Malformed(reason) => SocialViolation::Malformed.record_of(
                SERVICE,
                &sid,
                reason,
                identity.character,
                &self.settings.reports,
            ),
            Route::Unexpected => SocialViolation::UnexpectedType.record_of(
                SERVICE,
                &sid,
                "message type not taken",
                identity.character,
                &self.settings.reports,
            ),
        }
    }

    /// Every bound socket as the router sees it.
    fn online(&self) -> Vec<Online> {
        self.by_character
            .iter()
            .filter_map(|(character, sid)| {
                let entry = self.sockets.get(sid)?;
                let identity = entry.identity.as_ref()?;
                Some(Online {
                    character: *character,
                    instance: identity.instance,
                })
            })
            .collect()
    }
}

/// Collects a socket's candidates: the clan-socket identities, then the admissions. `None` when the
/// directory does not know every admission, or `timeout` runs out first: the candidates collected so far are dropped, never decided on (an
/// incomplete list could bind the only answer of two players, review N-1).
async fn lookup_candidates(
    by_clan: Vec<BoxFuture<'static, Option<ChatIdentity>>>,
    by_admission: BoxFuture<'static, Option<Vec<ChatIdentity>>>,
    timeout: Duration,
) -> Option<Vec<(ChatIdentity, BindRule)>> {
    let lookup = async move {
        let mut candidates = Vec::new();
        for ask in by_clan {
            if let Some(identity) = ask.await {
                candidates.push((identity, BindRule::ClanSocket));
            }
        }
        for identity in by_admission.await? {
            candidates.push((identity, BindRule::ZoneAdmission));
        }
        Some(candidates)
    };
    tokio::time::timeout(timeout, lookup).await.ok().flatten()
}

/// The s2c `chatMessage` of a line of `sender` (identity from World, R-08; `address` 127.0.0.1,
/// K121 U-3).
fn outgoing(sender: &ChatIdentity, message_type: i32, text: &str) -> ChatMessageOut {
    let channel_id = if message_type == ChatMessage::MESSAGE_TYPE_GUILD {
        sender.clan_id.to_string()
    } else {
        NO_CHANNEL.to_owned()
    };
    let is_gm = if sender.is_gm {
        ChatMessageOut::IS_GM_GAME_MASTER
    } else {
        ChatMessageOut::IS_GM_PLAYER
    };
    ChatMessageOut::new(
        sender.character.to_string(),
        sender.name.clone(),
        sender.nation,
        channel_id,
        is_gm,
        message_type,
        text.to_owned(),
    )
}

/// `channelId` of every line but Guild chat (R-08).
const NO_CHANNEL: &str = "0";

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_full_queue_drops_client_lines_but_never_a_lifecycle_command() {
        let (tx, mut rx) = mpsc::channel(1);
        let sid = Sid::new();
        // The queue is full: a client line is dropped and counted.
        assert!(offer(&tx, Command::Gone { sid }));
        let line = Command::PmBlock {
            sid,
            block: PmBlock { action: None },
        };
        assert!(!offer(&tx, line));
        // Lifecycle commands wait for room instead.
        let sender = tokio::spawn({
            let tx = tx.clone();
            async move {
                for _ in 0..3 {
                    deliver(&tx, Command::Gone { sid }).await;
                }
            }
        });
        let mut received = 0;
        while received < 4 {
            assert!(matches!(rx.recv().await, Some(Command::Gone { .. })));
            received += 1;
        }
        sender.await.unwrap();
        assert!(rx.try_recv().is_err(), "nothing else was queued");
    }

    /// Phase 8 Task 34: one socket cannot fill the queue every player's lines go through.
    #[test]
    fn one_socket_cannot_fill_the_chat_queue() {
        let start = Instant::now();
        let intake = Mutex::new(Limiter::new(&INTAKE_RATE, start));
        let admitted = (0..100 * CHAT_QUEUE)
            .filter(|_| admits(&intake, start))
            .count();
        assert_eq!(admitted, 60);
        let second = start + Duration::from_secs(1);
        let admitted = (0..CHAT_QUEUE).filter(|_| admits(&intake, second)).count();
        assert_eq!(admitted, 20);
    }

    /// Phase 8 Task 34, finding 10: the chat goes on after a command that panicked.
    #[test]
    fn a_panic_costs_one_command_not_the_chat() {
        let (tx, _rx) = mpsc::channel(1);
        let settings = ChatSettings {
            directory: Arc::new(binding::NoChatDirectory),
            limits: ChatLimits::DEVELOPMENT,
            wire: WireDump::off(),
            reports: Reports::default(),
            auction: AuctionState {
                market: crate::auction::MarketSlot::default(),
                directory: Arc::new(crate::actor::NoActors),
            },
        };
        let mut task = ChatTask::new(settings, tx.downgrade());
        let lines = RepeatedLines::new(REPEATED_LINE_INTERVAL);
        let mut served = 0;
        task.guarded(&lines, |_| panic!("a fault in one command"));
        task.guarded(&lines, |task| {
            task.handle(Command::Resync);
            served += 1;
        });
        assert_eq!(served, 1);
    }

    fn identity(character: i64, zone_number: i32) -> ChatIdentity {
        ChatIdentity {
            account: character,
            character,
            name: "Ali".to_owned(),
            nation: 1,
            is_gm: false,
            zone_number,
            instance: 1,
            clan_id: -1,
            transfer_to: None,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_timed_out_lookup_drops_its_partial_candidates() {
        // Review N-1: one clan candidate answers, the admission ask is held past the timeout.
        let by_clan: Vec<BoxFuture<'static, Option<ChatIdentity>>> =
            vec![Box::pin(std::future::ready(Some(identity(7, 7000))))];
        let held: BoxFuture<'static, Option<Vec<ChatIdentity>>> = Box::pin(std::future::pending());
        assert_eq!(
            lookup_candidates(by_clan, held, DIRECTORY_TIMEOUT).await,
            None
        );
        // Within the timeout every candidate counts.
        let by_clan: Vec<BoxFuture<'static, Option<ChatIdentity>>> =
            vec![Box::pin(std::future::ready(Some(identity(7, 7000))))];
        let answered: BoxFuture<'static, Option<Vec<ChatIdentity>>> = Box::pin(async {
            tokio::time::sleep(DIRECTORY_TIMEOUT / 2).await;
            Some(vec![identity(8, 7000)])
        });
        let found = lookup_candidates(by_clan, answered, DIRECTORY_TIMEOUT)
            .await
            .unwrap();
        assert_eq!(
            found,
            vec![
                (identity(7, 7000), BindRule::ClanSocket),
                (identity(8, 7000), BindRule::ZoneAdmission)
            ]
        );
    }

    /// Two players of one house: one's clan is not known now. The other one must not become the only answer.
    #[tokio::test]
    async fn an_admission_that_is_not_known_leaves_the_question_open() {
        let by_clan = |character| -> BoxFuture<'static, Option<ChatIdentity>> {
            Box::pin(std::future::ready(Some(identity(character, 7000))))
        };
        let unknown: BoxFuture<'static, Option<Vec<ChatIdentity>>> =
            Box::pin(std::future::ready(None));
        let found = lookup_candidates(vec![by_clan(8)], unknown, DIRECTORY_TIMEOUT).await;
        assert_eq!(found, None);
        // Vacuum guard: with an answer, also an empty one, it counts.
        let nobody: BoxFuture<'static, Option<Vec<ChatIdentity>>> =
            Box::pin(std::future::ready(Some(Vec::new())));
        let found = lookup_candidates(vec![by_clan(8)], nobody, DIRECTORY_TIMEOUT).await;
        assert_eq!(found, Some(vec![(identity(8, 7000), BindRule::ClanSocket)]));
    }

    #[test]
    fn a_pm_block_is_kept_bounded() {
        let note = |action: Option<&str>| {
            PmBlockNote::of(&PmBlock {
                action: action.map(str::to_owned),
            })
        };
        assert_eq!(note(None), PmBlockNote::Empty);
        assert_eq!(note(Some("unblock")), PmBlockNote::Unblock);
        assert_eq!(note(Some(&"x".repeat(100_000))), PmBlockNote::Other);
    }

    #[test]
    fn the_outgoing_line_takes_the_senders_identity() {
        let sender = ChatIdentity {
            account: 5,
            character: 42,
            name: "Dabrin".to_owned(),
            nation: 2,
            is_gm: true,
            zone_number: 7000,
            instance: 1,
            clan_id: 9,
            transfer_to: None,
        };
        let out = outgoing(&sender, ChatMessage::MESSAGE_TYPE_SAY, "hello");
        assert_eq!(
            (
                out.player_id.as_str(),
                out.player_name.as_str(),
                out.player_nation,
                out.channel_id.as_str(),
                out.is_gm,
                out.message_type,
                out.message.as_str(),
                out.address.as_str()
            ),
            ("42", "Dabrin", 2, "0", 1, 1, "hello", "127.0.0.1")
        );
        assert_eq!(
            outgoing(&sender, ChatMessage::MESSAGE_TYPE_GUILD, "x").channel_id,
            "9"
        );
    }
}
