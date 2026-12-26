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
mod shape;
mod sio;
mod subevent;
pub mod tls;
mod violation;

use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;

use ro_protocol::socketio::Service;
use ro_protocol::wire_dump::WireDump;
use socketioxide::SocketIo;
use tokio::sync::watch;
use tokio_rustls::TlsAcceptor;

pub use actor::{ActorDirectory, ClanCharacter, NoActors, SessionKey};
pub use auction::{MarketGood, MarketList, MarketSeller, MarketService, MarketSlot};
pub use chat::binding::{
    ChatDirectory, ChatGroup, ChatHandshake, ChatIdentity, ChatScope, NoChatDirectory,
};
pub use chat::identity::IdentityKey;
pub use chat::limit::ChatLimits;
pub use chat::mute::{Mute, MuteSink, MutedLines};
pub use chat::notice::{NoticeScope, NoticeSink, POSITION_OTHER, POSITION_TOP, ServerNotice};
pub use chat::presence::{Presence, PresenceSink, PresenceUpdate};
pub use clan::ClanSockets;
pub use clan::boss::{BossAsk, BossDesk, BossRoom};
pub use clan::games::{GameDesk, LuckyAnswer};
pub use clan::king::KingDesk;
pub use clan::service::{
    ApplicationView, Asked, BuildingBonus, BuildingEffect, BuildingView, CapePay, CapeShelf,
    CapeView, ClanAct, ClanAmounts, ClanForm, ClanGood, ClanMemberView, ClanMoney, ClanRole,
    ClanSearch, ClanService, ClanTerms, ClanView, ClanYard, Construction, Need,
};
pub use clan::{king, lucky, spin};
pub use companions::{
    BoardAnswer, BoardAsk, BoardDraft, BoardEntry, BoardFilter, CompanionDesk, CompanionSockets,
    FriendEntry, FriendsAnswer, FriendsAsk,
};
pub use config::{DEVELOPMENT_MAX_CONNECTIONS, SocialConfig};
pub use tls::{TlsConfig, TlsError};
pub use violation::{SocialViolation, VIOLATIONS_TOTAL};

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
    mutes: MuteSink,
    companions: CompanionSockets,
    clans: ClanSockets,
    market: MarketSlot,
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

        let market = MarketSlot::default();
        let (chat_layer, chat_io) = sio::socket_io();
        let links = chat::attach(
            &chat_io,
            chat::ChatSettings {
                directory: chat,
                limits: cfg.chat_limits,
                wire: wire.clone(),
                auction: auction::AuctionState {
                    market: market.clone(),
                    directory: Arc::clone(&directory),
                },
            },
        );
        let (clan_layer, clan_io) = sio::socket_io();
        let clan_slot = clan::ClanSlot::default();
        let clans = ClanSockets::new(clan_io.clone(), clan_slot.clone());
        let desk = companions::DeskSlot::default();
        let companions = CompanionSockets::new(clan_io.clone(), desk.clone());
        clan::attach(
            &clan_io,
            Arc::new(clan::ClanState {
                shard_name: cfg.shard_name.clone(),
                directory,
                wire: wire.clone(),
                chat: links.clan,
                companions: desk,
                clans: clan_slot,
                market: market.clone(),
            }),
        );
        let (subevent_layer, subevent_io) = sio::socket_io();
        subevent::attach(
            &subevent_io,
            Arc::new(subevent::SubeventState::new(wire.clone())),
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
            mutes: links.mutes,
            companions,
            clans,
            market,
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
                    slots: Arc::new(tokio::sync::Semaphore::new(cfg.max_connections)),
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
