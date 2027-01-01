//! Side services (K22): minimal Socket.IO stubs so the client connects to subevent and game
//! events without an error, and the real chat (Phase 2), clan and auction (Phase 6).
//!
//! Every listener speaks HTTP/1.1 with the Socket.IO WebSocket transport (socketioxide, the Phase 0
//! spike decision). Chat, auction, clan and subevent run over TLS (K31, rustls); game events is
//! plaintext (K94 P11). The services, events and payloads are the generated catalog types of
//! `ro_protocol::socketio`; ports come from [`SocialConfig`] only (R-ARCH-9).
//!
//! Logging: the `tracing` target `ro_social::*` maps to the subsystem prefix `social` (K95).
//! Handshake query values are logged as present/absent, payloads by shape, never a value (R-SEC-1).

mod actor;
mod auction;
mod chat;
mod clan;
mod companions;
mod config;
mod game_events;
mod listener;
mod recovery;
mod refused;
mod session_end;
mod shape;
mod sio;
mod skill_bar;
mod stat_preset;
mod subevent;
mod tickets;
pub mod tls;
mod violation;

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;

use ro_protocol::socketio::Service;
use ro_protocol::wire_dump::WireDump;
use ro_util::source_places::SourcePlaces;
use socketioxide::SocketIo;
use tokio::sync::{mpsc, watch};
use tokio_rustls::TlsAcceptor;

pub use actor::{ActorDirectory, ClanCharacter, NoActors, SessionKey};
pub use auction::{
    ChatSalt, MarketGood, MarketList, MarketSeller, MarketService, MarketSlot, registration_hash,
};
pub use chat::binding::{
    ChatDirectory, ChatGroup, ChatHandshake, ChatIdentity, ChatScope, NoChatDirectory,
};
pub use chat::identity::IdentityKey;
pub use chat::limit::ChatLimits;
pub use chat::mute::{Mute, MuteSink, MutedLines};
pub use chat::notice::{
    ItemShout, NoticeScope, NoticeSink, POSITION_OTHER, POSITION_TOP, ServerNotice,
};
pub use chat::presence::{Presence, PresenceSink, PresenceUpdate};
pub use clan::ClanSockets;
pub use clan::boss::{BossAsk, BossDesk, BossRoom};
pub use clan::castle_tax::{
    CastleTaxDesk, CastleTaxMove, CastleTaxRequest, CastleTaxRow, CastleTaxShown,
};
pub use clan::games::{GameDesk, LuckyAnswer};
pub use clan::king::KingDesk;
pub use clan::service::{
    ApplicationView, Asked, BankHeader, BankLog, BankLogRow, BankMove, BuildingBonus,
    BuildingEffect, BuildingView, CapePay, CapeShelf, CapeView, ClanAct, ClanAmounts, ClanForm,
    ClanGood, ClanMemberView, ClanMoney, ClanRole, ClanSearch, ClanService, ClanTerms, ClanView,
    ClanYard, Construction, Need,
};
pub use clan::sevenfold::{GateInfo as SevenfoldGateView, SevenfoldDesk};
pub use clan::{king, lucky, spin};
pub use companions::{
    BoardAnswer, BoardAsk, BoardDraft, BoardEntry, BoardFilter, CompanionDesk, CompanionSockets,
    FriendEntry, FriendsAnswer, FriendsAsk,
};
pub use config::{
    CONNECTIONS_PER_PLAYER, DEVELOPMENT_MAX_CONNECTIONS, PLAYERS_PER_ADDRESS, SocialConfig,
};
pub use recovery::{BuyRefusal, RecoveryClaim, RecoveryEntry, RecoveryWindow, RecoveryWindows};
pub use session_end::SessionSockets;
pub use sio::MAX_MESSAGE_BYTES;
pub use skill_bar::{SkillBarDesk, SkillBarProfile, SkillBarRefusal, SkillBarShortcut};
pub use stat_preset::{PresetRefusal, PresetStats, StatPreset, StatPresetDesk};
pub use tickets::{TicketDesk, TicketLine, TicketNote, TicketRefusal, TicketThread};
pub use tls::{TlsConfig, TlsError};
pub use violation::{REPORT_QUEUE, SocialReport, SocialViolation, VIOLATIONS_TOTAL};

/// Libraries under ro-social that write raw Socket.IO packets or WebSocket frames, session keys
/// included, at `debug` and `trace` (socketioxide `client.rs` "received message", engineioxide
/// "sending packet", tungstenite frame and handshake traces through `log`). The server's log filter
/// must keep these targets at `info` or above whatever the configured level (R-SEC-1); the wiring
/// (Task 34) applies it.
pub const PACKET_LOGGING_TARGETS: [&str; 4] = [
    "socketioxide",
    "engineioxide",
    "tungstenite",
    "tokio_tungstenite",
];

/// The level [`PACKET_LOGGING_TARGETS`] are capped at.
pub const PACKET_LOGGING_CAP: &str = "info";

/// Library modules whose `error` lines a client can cause at will: socketioxide's `client.rs` writes
/// one for every connect to an unknown namespace once the client no longer reads, so a stranger could
/// fill the disk with packets of a few bytes (Phase 8 Task 34). It has no other line above `debug`
/// that can happen here: the root namespace always exists.
pub const SILENCED_TARGETS: [&str; 1] = ["socketioxide::client"];

/// The directives that switch [`SILENCED_TARGETS`] off. The server's log filter adds them at every
/// level.
pub fn silenced_log_directives() -> Vec<String> {
    SILENCED_TARGETS
        .iter()
        .map(|target| format!("{target}=off"))
        .collect()
}

/// `tracing_subscriber::EnvFilter` directives (`target=level`) that cap every
/// [`PACKET_LOGGING_TARGETS`] entry at [`PACKET_LOGGING_CAP`]. The server's log filter adds them
/// after its own level, whatever that level is (plan Task 34, controller addition 1).
pub fn packet_log_directives() -> Vec<String> {
    PACKET_LOGGING_TARGETS
        .iter()
        .map(|target| format!("{target}={PACKET_LOGGING_CAP}"))
        .collect()
}

/// Why the side services could not start.
#[derive(Debug, thiserror::Error)]
pub enum SocialError {
    /// The TLS files are missing, malformed, refused or do not cover a side-service host.
    #[error(transparent)]
    Tls(#[from] TlsError),
    /// A catalog port fact does not fit a port number.
    #[error("catalog fact {key} is not a port number")]
    FactNotAPort {
        /// The fact key.
        key: &'static str,
    },
    /// A port appears in two port lists (or twice in one).
    #[error("port {port} is configured for both {first} and {second}")]
    PortTwice {
        /// The port.
        port: u16,
        /// The service it was configured for first.
        first: &'static str,
        /// The service it was configured for again.
        second: &'static str,
    },
    /// The connection cap is 0 or larger than a semaphore can count.
    #[error("max_connections {max_connections} is not between 1 and the semaphore limit")]
    ConnectionCap {
        /// The configured cap.
        max_connections: usize,
    },
    /// A listener could not be bound (typically: the port is taken).
    #[error("{service} cannot listen on {addr}: {source}")]
    Bind {
        /// The service of the listener.
        service: &'static str,
        /// The configured address.
        addr: SocketAddr,
        /// The OS error.
        #[source]
        source: std::io::Error,
    },
}

/// The bound side services, not yet serving. [`SocialServer::run`] serves them until shutdown.
pub struct SocialServer {
    listeners: Vec<listener::Listener>,
    addrs: Vec<(Service, SocketAddr)>,
    ios: Vec<SocketIo>,
    presence: PresenceSink,
    notices: NoticeSink,
    reports: Option<mpsc::Receiver<SocialReport>>,
    recovery: recovery::RecoverySlot,
    tickets: tickets::TicketSlot,
    skill_bars: skill_bar::SkillBarSlot,
    stat_presets: stat_preset::StatPresetSlot,
    mutes: MuteSink,
    companions: CompanionSockets,
    clans: ClanSockets,
    market: MarketSlot,
    sessions: SessionSockets,
}

impl std::fmt::Debug for SocialServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SocialServer")
            .field("addrs", &self.addrs)
            .finish_non_exhaustive()
    }
}

impl SocialServer {
    /// Validates the configuration, loads the TLS files (refusing a certificate that misses a
    /// side-service host) and binds every listener. Nothing is served before [`Self::run`]. The
    /// development wire log is off ([`Self::bind_with_wire`]).
    pub async fn bind(
        cfg: &SocialConfig,
        tls: &TlsConfig,
        directory: Arc<dyn ActorDirectory>,
        chat: Arc<dyn ChatDirectory>,
    ) -> Result<Self, SocialError> {
        Self::bind_with_wire(cfg, tls, directory, chat, WireDump::off()).await
    }

    /// As [`Self::bind`]; every socket writes the events whose matrix record is not
    /// `implemented` to the development wire log `wire` (plan Task 41).
    /// `chat` finds the character behind a chat socket (Phase 2 Task 18).
    pub async fn bind_with_wire(
        cfg: &SocialConfig,
        tls: &TlsConfig,
        directory: Arc<dyn ActorDirectory>,
        chat: Arc<dyn ChatDirectory>,
        wire: WireDump,
    ) -> Result<Self, SocialError> {
        cfg.validate()?;
        let needs_tls =
            !(cfg.chat_auction.is_empty() && cfg.clan.is_empty() && cfg.subevent.is_empty());
        let acceptor = if needs_tls {
            Some(TlsAcceptor::from(tls::server_config(tls, &tls::TLS_HOSTS)?))
        } else {
            None
        };

        let (reports, reports_rx) = violation::Reports::channel();
        let market = MarketSlot::default();
        let (chat_layer, chat_io) = sio::socket_io();
        let links = chat::attach(
            &chat_io,
            chat::ChatSettings {
                directory: chat,
                limits: cfg.chat_limits,
                wire: wire.clone(),
                reports: reports.clone(),
                auction: auction::AuctionState {
                    market: market.clone(),
                    directory: Arc::clone(&directory),
                    lookups: Arc::new(std::sync::Mutex::new(cfg.rate())),
                    salt: cfg.chat_salt.clone(),
                },
            },
        );
        let (clan_layer, clan_io) = sio::socket_io();
        let recovery: recovery::RecoverySlot = Arc::new(std::sync::OnceLock::new());
        let tickets: tickets::TicketSlot = Arc::new(std::sync::OnceLock::new());
        let skill_bars: skill_bar::SkillBarSlot = Arc::new(std::sync::OnceLock::new());
        let stat_presets: stat_preset::StatPresetSlot = Arc::new(std::sync::OnceLock::new());
        let clan_slot = clan::ClanSlot::default();
        let clans = ClanSockets::new(clan_io.clone(), clan_slot.clone());
        let desk = companions::DeskSlot::default();
        let companions = CompanionSockets::new(clan_io.clone(), desk.clone());
        let (subevent_layer, subevent_io) = sio::socket_io();
        let sessions = SessionSockets::new(
            clan_io.clone(),
            chat_io.clone(),
            subevent_io.clone(),
            links.ends.clone(),
        );
        // P9-499: the subevent sign-in looks its session up like the clan socket, with its own budget per address.
        subevent::attach(
            &subevent_io,
            Arc::new(subevent::SubeventState::new(
                Arc::clone(&directory),
                cfg.rate(),
                wire.clone(),
            )),
        );
        clan::attach(
            &clan_io,
            Arc::new(clan::ClanState {
                shard_name: cfg.shard_name.clone(),
                directory,
                wire: wire.clone(),
                chat: links.clan,
                lookups: std::sync::Mutex::new(cfg.rate()),
                reports,
                recovery: Arc::clone(&recovery),
                tickets: Arc::clone(&tickets),
                skill_bars: Arc::clone(&skill_bars),
                stat_presets: Arc::clone(&stat_presets),
                companions: desk,
                clans: clan_slot,
                market: market.clone(),
                // The one system clock of the clan sockets (R-ARCH-8: read only inside `SystemClock`).
                clock: Arc::new(ro_util::SystemClock),
            }),
        );
        let (events_layer, events_io) = sio::socket_io();
        game_events::attach(&events_io, wire);

        let services = [
            (
                Service::ChatAuction,
                "chat+auction",
                &cfg.chat_auction,
                chat::router(chat_layer),
                true,
            ),
            (
                Service::Clan,
                "clan",
                &cfg.clan,
                clan::router(clan_layer),
                true,
            ),
            (
                Service::Subevent,
                "subevent",
                &cfg.subevent,
                subevent::router(subevent_layer),
                true,
            ),
            (
                Service::GameEvents,
                "game events",
                &cfg.game_events,
                game_events::router(events_layer),
                false,
            ),
        ];
        let mut server = Self {
            listeners: Vec::new(),
            addrs: Vec::new(),
            ios: vec![chat_io, clan_io, subevent_io, events_io],
            presence: links.presence,
            notices: links.notices,
            reports: Some(reports_rx),
            recovery,
            tickets,
            skill_bars,
            stat_presets,
            mutes: links.mutes,
            companions,
            clans,
            market,
            sessions,
        };
        for (kind, service, addrs, app, with_tls) in services {
            for &addr in addrs {
                let bound = listener::bind(service, addr).await?;
                let local = bound.local_addr().map_err(|source| SocialError::Bind {
                    service,
                    addr,
                    source,
                })?;
                tracing::info!(service, addr = %local, tls = with_tls, "listening");
                server.addrs.push((kind, local));
                server.listeners.push(listener::Listener {
                    service,
                    listener: bound,
                    tls: if with_tls { acceptor.clone() } else { None },
                    slots: SourcePlaces::new(
                        cfg.places(),
                        cfg.sources.clone(),
                        listener::REFUSED_LOG_INTERVAL,
                    ),
                    new_connections: cfg.rate(),
                    app: app.clone(),
                });
            }
        }
        Ok(server)
    }

    /// Where World's presence updates go (Phase 2 Task 30): the server wiring forwards every
    /// admission and leave so that the chat bindings follow the players.
    pub fn presence(&self) -> PresenceSink {
        self.presence.clone()
    }

    /// Where the GM notices for the clan sockets go: the clan-socket `notice-message` banner.
    pub fn notices(&self) -> NoticeSink {
        self.notices.clone()
    }

    /// Opens the item windows of the clan socket (K319) over `windows`: until then their requests are refused with
    /// a logged reason. The first call counts; a later one is ignored (logged).
    pub fn open_recovery(&self, windows: Arc<dyn RecoveryWindows>) {
        if self.recovery.set(windows).is_err() {
            tracing::warn!("the item windows were opened already, a second desk is ignored");
        }
    }

    /// Opens the ticket window of the clan socket (`clan-tickets`, K301 (3)) over `desk`: until then its requests are
    /// refused with a logged reason and a notice. The first call counts; a later one is ignored (logged).
    pub fn open_tickets(&self, desk: Arc<dyn TicketDesk>) {
        if self.tickets.set(desk).is_err() {
            tracing::warn!("the ticket window was opened already, a second desk is ignored");
        }
    }

    /// Opens the skill bar profiles of the clan socket (`character-shortcuts`, F 20690, RE-3.1) over `desk`: until then
    /// their requests are answered as errors. The first call counts; a later one is ignored (logged).
    pub fn open_skill_bars(&self, desk: Arc<dyn SkillBarDesk>) {
        if self.skill_bars.set(desk).is_err() {
            tracing::warn!("the skill bar profiles were opened already, a second desk is ignored");
        }
    }

    /// Opens the stat presets of the clan socket (`character-shortcuts` with `action` `stats`, K415 (3)) over `desk`:
    /// until then their requests are answered as errors. The first call counts; a later one is ignored (logged).
    pub fn open_stat_presets(&self, desk: Arc<dyn StatPresetDesk>) {
        if self.stat_presets.set(desk).is_err() {
            tracing::warn!("the stat presets were opened already, a second desk is ignored");
        }
    }

    /// The violations of sockets whose character the server knows (P9-288): the server wiring hands them to
    /// the player's instance. Only the first call gets them; untaken, they are dropped once
    /// [`REPORT_QUEUE`] wait.
    pub fn take_reports(&mut self) -> Option<mpsc::Receiver<SocialReport>> {
        self.reports.take()
    }

    /// Where the mutes of the players go: the chat task drops the lines of a muted player.
    pub fn mutes(&self) -> MuteSink {
        self.mutes.clone()
    }

    /// The clan sockets as the friends reach them (Phase 6 Task 14), and the place where the server puts
    /// who answers for the friends and the party board ([`CompanionSockets::open`]).
    pub fn companions(&self) -> CompanionSockets {
        self.companions.clone()
    }

    /// The clan sockets for the clans' owner, and the place of the clan service.
    pub fn clans(&self) -> ClanSockets {
        self.clans.clone()
    }

    /// The place of the market, whose lists the auction sockets show (Phase 6 Task 17).
    pub fn market(&self) -> MarketSlot {
        self.market.clone()
    }

    /// Where the server wiring closes the sockets of a login session World ended (Phase 8 Task 19).
    pub fn sessions(&self) -> SessionSockets {
        self.sessions.clone()
    }

    /// The bound addresses of `service`, in configuration order.
    pub fn local_addrs(&self, service: Service) -> Vec<SocketAddr> {
        self.addrs
            .iter()
            .filter(|(kind, _)| *kind == service)
            .map(|(_, addr)| *addr)
            .collect()
    }

    /// Serves every listener until `shutdown` resolves, then stops accepting, closes every open
    /// connection and returns.
    pub async fn run(self, shutdown: impl Future<Output = ()> + Send) -> Result<(), SocialError> {
        let (stop_tx, stop_rx) = watch::channel(false);
        let mut loops = tokio::task::JoinSet::new();
        for listener in self.listeners {
            loops.spawn(listener::accept_loop(listener, stop_rx.clone()));
        }
        shutdown.await;
        tracing::info!("stopping the side services");
        // Err: every receiver is gone already, nothing left to stop.
        let _ = stop_tx.send(true);
        while let Some(result) = loops.join_next().await {
            if let Err(error) = result {
                tracing::error!(%error, "a side-service listener task failed");
            }
        }
        for io in self.ios {
            io.close().await;
        }
        Ok(())
    }
}

/// Binds and serves the side services until `shutdown` resolves (see [`SocialServer`]).
/// `directory` resolves the acting character of a clan socket for `handshake_login`.
pub async fn serve(
    cfg: SocialConfig,
    tls: TlsConfig,
    directory: Arc<dyn ActorDirectory>,
    chat: Arc<dyn ChatDirectory>,
    shutdown: impl Future<Output = ()> + Send,
) -> Result<(), SocialError> {
    SocialServer::bind(&cfg, &tls, directory, chat)
        .await?
        .run(shutdown)
        .await
}
