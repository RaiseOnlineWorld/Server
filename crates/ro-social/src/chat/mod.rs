//! The chat+auction listener (catalog `socketio_service.chat_auction`) and the chat service (Phase 2
//! Task 18). Chat and auction share one listener; the `Host` header of the handshake tells them
//! apart (spike; Node server/index.js:196-205): the auction host goes to [`crate::auction`], the chat
//! host to chat. A host that names neither (a client sent here by address reaches both at one
//! `address:port`) is chat unless its first client event is one of the marketplace's window; then it
//! is an auction socket (live report 2026-12-28, `sockets.rs`).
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
//!
//! The parts of the chat task beside this file: the Socket.IO side (`sockets.rs`), the bindings
//! (`registrations.rs`) and the lines (`lines.rs`).

pub mod binding;
mod hearers;
pub mod identity;
pub mod limit;
mod lines;
pub mod mute;
pub mod notice;
pub mod presence;
mod registrations;
mod route;
mod sockets;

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

pub(crate) use self::sockets::{ClanLink, EndSink, attach, router};
// The lifecycle commands of the service tasks beside this one (mute, notice, presence, hearers).
use self::sockets::deliver;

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

/// What the handlers, the clan service, World's presence and the asks tell the chat task.
/// `Registration`, `Message` and `PmBlock` are client lines ([`sockets::offer`]); every other command is a
/// lifecycle command ([`sockets::deliver`]).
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
    /// The rule that bound [`Self::identity`] ([`binding::BindRule`]); `None` while unbound.
    bound_by: Option<BindRule>,
    /// The character whose still-connected, clan-verified chat socket kept this one from binding (K418 (2)): when that
    /// socket lets the character go, this one's registration is checked again.
    waits_for: Option<i64>,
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
                        bound_by: None,
                        waits_for: None,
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
                // The client opens its chat and clan sockets together at every zone change: a chat
                // registration asked for before this report found no candidate and would stay unbound
                // until the client registers again (live 2026-12-28, after a teleport). The unbound sockets
                // of the address are asked for again, as at an admission.
                let waiting: Vec<Sid> = self
                    .sockets
                    .iter()
                    .filter(|(_, entry)| {
                        entry.identity.is_none()
                            && entry.last_registration.is_some()
                            && entry.handshake.peer().ip() == peer
                    })
                    .map(|(sid, _)| *sid)
                    .collect();
                for sid in waiting {
                    tracing::debug!(service = SERVICE, %sid, %clan, "chat registration checked again at a verified clan socket");
                    self.recheck(sid);
                }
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
}

#[cfg(test)]
mod tests;
