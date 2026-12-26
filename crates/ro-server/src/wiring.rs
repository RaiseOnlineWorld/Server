//! The Phase 1 wiring (R-ARCH-5: the only place the game crates meet): World behind the login API
//! ([`LoginGateway`]) and the side services ([`SessionDirectory`]), the admin views and the
//! `shutdown` command, and the start of the game in the boot order of plan Task 34:
//!
//! game-server rows (K116) → content → quest scripts → event scripts → persistence writer → the rooms of the
//! last run released → World → (every listener bound, admin API) → the instances of the zones the zone
//! endpoints serve → the events of the last run ended or resumed → the rankings → zone endpoints → side services → login API
//! last, so no login is served before World and the instances run. Every address and
//! port comes from the game-server rows ([`crate::network`]).
//!
//! Every listener is bound before any instance starts, so a taken port (a Node server still
//! running, K38) stops the boot before anything serves; the error names the service and the port
//! ([`BootError::Listen`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::SocketAddr;
use std::num::NonZeroUsize;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::account_panel::{ASKED_QUEUE, PanelBridge, ResetWarnings, tell_of_resets};
use crate::dev_commands::{DEV_SEND_POSITION, register_dev_commands};
use futures::future::BoxFuture;
use metrics_exporter_prometheus::PrometheusHandle;
use rand::rngs::{StdRng, SysRng};
use rand::{CryptoRng, SeedableRng};
use ro_admin::{AdminError, AdminEvent, AdminHandle, CommandRegistry, LogTail, View, spawn_admin};
use ro_content::{Content, ContentHandle};
use ro_db::moderation::PgModeration;
use ro_db::{
    AccountEventKind, AccountEventSource, CharacterRepo, CharacterRow, HuntingRaceRepo,
    LuckyDrawRepo, NewAccountEvent, PasswordHasher, PgAccountEvents, PgAccountPanel, PgAccountRepo,
    PgCharacterRepo, PgItemRepo, PgPool, PgServerSettings, ServerSettingsRepo,
};
use ro_game::channel_load::{ChannelPools, REVIEW_EVERY, spawn_channel_review};
use ro_game::event::dungeon::desk::{
    DungeonDeps, DungeonRules, dungeon_prices, spawn_dungeon_desk,
};
use ro_game::event::dungeon::parties::{WorldParties, spawn_party_watch};
use ro_game::event::dungeon::port::{ClanRooms, DungeonInput};
use ro_game::gm::GmContext;
use ro_game::instance::{
    ActorIdRange, InstanceDef, InstanceHandle, InstanceId, InstanceInput, InstanceLinks,
};
use ro_game::item::CsprngSerials;
use ro_game::item::service::spawn_seal_desk_with_changes;
use ro_game::moderation::report::{PgReportStore, spawn_reports};
use ro_game::movement::{MovementConfig, SpeedCheckConfig};
use ro_game::persist::{PersistHandle, spawn_writer_with};
use ro_game::player::points::PointCalendar;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::reward::desk::spawn_reward_desk;
use ro_game::server_number::ServerNumber;
use ro_game::server_zone::ServerZone;
use ro_game::violation_policy::past_ledgers;
use ro_game::world::event::runs::PgRunLedger;
use ro_game::world::event::schedule::EventZone;
use ro_game::world::event::service::{EventDeps, EventDirectorHandle, EventService};
use ro_game::world::event::{
    PgRoomLedger, ReleasedRooms, RoomKeeper, RoomLedger, release_rooms_of_last_run,
};
use ro_game::world::ranking::ledger::PgRankingLedger;
use ro_game::world::ranking::period::SeasonRule;
use ro_game::world::ranking::service::{RankingDeps, RankingHandle, RankingService};
use ro_game::world::{
    ChannelEntry, ChannelKey, ChannelNo, ChannelOpen, EndpointId, Presence, PresenceUpdate,
    RoomDeps, RoomLimits, SessionAccount, SessionDoor, TransferPort, WorldDeps, WorldError,
    WorldHandle, WorldTransfers, channel_name, spawn_world_with_rooms,
};
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{
    EndpointError, TcpEndpoint, TcpEndpointDeps, TcpSessionDeps, UdpEndpoint, UdpEndpointDeps,
    UeConnector, ZoneEndpointConfig,
};
use ro_login::panel::editor::{EditorDeps, EditorState};
use ro_login::panel::{PanelDeps, PanelState};
use ro_login::{
    GatewayError, LoginConfig, LoginDeps, LoginError, LoginListeners, LoginState, WorldGateway,
    ZoneTicket,
};
use ro_net_tcp::{CipherKey, TcpConn};
use ro_protocol::facts;
use ro_protocol::socketio::Service;
use ro_protocol::wire_dump::WireDump;
use ro_social::{ActorDirectory, ClanCharacter, PresenceSink, SocialError, SocialServer};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, Clock, SystemClock, ZoneId};
use serde_json::json;
use tokio::sync::{broadcast, watch};

use crate::boot::{BootError, BootStep, Pools};
use crate::bosses::ClanBosses;
use crate::channel_starter::{ServerChannels, boot_channels};
use crate::chat_directory::PeerChatDirectory;
use crate::config::{Config, Mode};
use crate::content_editor::{ContentDesk, EditorBridge};
use crate::event_scripts::{EVENT_RELOAD_COMMAND, event_reload_handler, load_event_scripts};
use crate::game_server_admin::register_game_server_admin;
use crate::games::{Games, GamesDesk};
use crate::gm_audit::spawn_gm_audit;
use crate::kick_log::{past_kicks, spawn_kick_log};
use crate::kings::Kings;
use crate::logging::subsystem;
use crate::logging::wire::start_wire_log;
use crate::maintenance::{StateCell, register_state_commands};
use crate::marketplace;
use crate::moderation::{self, ChatPresence, Moderation};
use crate::network::{
    Network, PlannedChannel, channel_capacities, check_channel_wire_numbers, check_lone_channels,
};
use crate::outage::{OutagePhase, watch_outage};
use crate::rooms::{
    InstanceFactory, InstanceNumbers, ServerRooms, closed_events, room_channels, room_endpoints,
    room_zones,
};
use crate::shutdown::{ShutdownLatch, StopCause, leave_wait};
use crate::social_services::{self, SocialServices};
use crate::tasks::{GameTask, WatchedTask};

/// The admin command that requests the shutdown (K94 P8: the same path as the signals).
pub const SHUTDOWN_COMMAND: &str = "shutdown";

// ------------------------------------------------------------------ login API

/// World as the login API sees it (`ro_login::WorldGateway`).
#[derive(Debug, Clone)]
pub struct LoginGateway {
    world: WorldHandle,
    history: Option<LoginHistory>,
    /// The address the client is sent to for each zone endpoint: its advertised address and the
    /// UDP port it listens on.
    endpoints: Arc<HashMap<EndpointId, SocketAddr>>,
    /// What a database outage has closed (K234 (3)); `None`: the logins are always open.
    outage: Option<watch::Receiver<OutagePhase>>,
}

impl LoginGateway {
    /// A gateway to `world` that hands out `endpoints` (endpoint → announced address).
    pub fn new(world: WorldHandle, endpoints: HashMap<EndpointId, SocketAddr>) -> Self {
        Self {
            world,
            history: None,
            endpoints: Arc::new(endpoints),
            outage: None,
        }
    }

    /// This gateway, which opens no session and selects no character while `outage` has closed the
    /// logins (K234 (3), [`crate::outage`]).
    pub fn closed_by(mut self, outage: watch::Receiver<OutagePhase>) -> Self {
        self.outage = Some(outage);
        self
    }

    /// # Errors
    /// [`GatewayError::Unavailable`] while a database outage has closed the logins.
    fn logins_open(&self) -> Result<(), GatewayError> {
        let open = self
            .outage
            .as_ref()
            .is_none_or(|outage| *outage.borrow() == OutagePhase::Open);
        if open {
            Ok(())
        } else {
            // `watch_outage` wrote its error line; every waiting player tries again and again.
            tracing::debug!(target: subsystem::LOGIN, "login refused: the database gives no answer");
            Err(GatewayError::Unavailable)
        }
    }

    /// The gateway that also writes each login into its account's history (Phase 8 Task 12).
    #[must_use]
    pub fn with_history(self, events: PgAccountEvents, clock: Arc<dyn Clock>) -> Self {
        Self {
            history: Some(LoginHistory { events, clock }),
            ..self
        }
    }
}

/// Where the logins of the game are written down for the owner of the account.
#[derive(Clone)]
struct LoginHistory {
    events: PgAccountEvents,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for LoginHistory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoginHistory")
    }
}

impl LoginHistory {
    /// Writes the login of `account` from `from` (its shortened address, K300 (3)); the login does not wait
    /// for it.
    fn note(&self, account: AccountId, from: std::net::IpAddr) {
        let Ok(at) = jiff::Timestamp::from_millisecond(self.clock.unix_millis()) else {
            return;
        };
        let events = self.events.clone();
        tokio::spawn(async move {
            let event = NewAccountEvent {
                account,
                kind: AccountEventKind::GameLogin,
                source: AccountEventSource::Game,
                at,
            };
            if let Err(error) = events.record_login(&event, from).await {
                tracing::warn!(target: subsystem::LOGIN, account_id = account.0, %error, "login missing in the account's history");
            }
        });
    }
}

/// What the login API may learn of a World refusal. Errors without a gateway counterpart are
/// logged here and become `Unavailable`; no error carries a credential (R-SEC-1).
pub fn gateway_error(error: WorldError) -> GatewayError {
    match error {
        WorldError::CredentialRejected { .. } => GatewayError::SessionRejected,
        WorldError::CharacterNotOwned(_) => GatewayError::CharacterNotOwned,
        WorldError::Punished => GatewayError::Punished,
        WorldError::ZoneNotServed { .. } => GatewayError::ZoneNotServed,
        WorldError::ChannelsFull { .. } => GatewayError::ChannelsFull,
        other => {
            tracing::warn!(target: subsystem::LOGIN, error = %other, "world refused a login request");
            GatewayError::Unavailable
        }
    }
}

impl WorldGateway for LoginGateway {
    async fn open_session(&self, account: &ro_db::AccountRow) -> Result<SessionKey, GatewayError> {
        self.logins_open()?;
        let session = self
            .world
            .open_session(SessionAccount::from(account))
            .await
            .map_err(gateway_error)?;
        Ok(session)
    }

    async fn open_session_from(
        &self,
        account: &ro_db::AccountRow,
        from: std::net::IpAddr,
    ) -> Result<SessionKey, GatewayError> {
        self.logins_open()?;
        self.world
            .open_session_from(SessionAccount::from(account), from)
            .await
            .map_err(gateway_error)
    }

    async fn session_from(
        &self,
        session: &SessionKey,
        from: std::net::IpAddr,
    ) -> Result<AccountId, GatewayError> {
        self.world
            .session_account_from(session, from)
            .await
            .map(|account| account.id)
            .map_err(gateway_error)
    }

    async fn logged_in(&self, account: AccountId, from: std::net::IpAddr) {
        if let Some(history) = &self.history {
            history.note(account, from);
        }
    }

    async fn session(&self, session: &SessionKey) -> Result<AccountId, GatewayError> {
        self.world
            .session_account(session)
            .await
            .map(|account| account.id)
            .map_err(gateway_error)
    }

    async fn select(
        &self,
        account: AccountId,
        session: &SessionKey,
        character: CharacterId,
    ) -> Result<ZoneTicket, GatewayError> {
        self.logins_open()?;
        let selection = self
            .world
            .select(account, session, character)
            .await
            .map_err(gateway_error)?;
        let Some(addr) = self.endpoints.get(&selection.zone_endpoint) else {
            tracing::error!(
                target: subsystem::LOGIN,
                endpoint_id = selection.zone_endpoint.0,
                "world picked an endpoint without a configured address"
            );
            return Err(GatewayError::Unavailable);
        };
        let Some(wire_zone) = ChannelKey::new(selection.zone, selection.channel).wire_zone_number()
        else {
            tracing::error!(
                target: subsystem::LOGIN,
                zone_id = selection.zone.0,
                channel = selection.channel.get(),
                "world picked a channel without a wire zone number"
            );
            return Err(GatewayError::Unavailable);
        };
        Ok(ZoneTicket {
            zone_ip: addr.ip(),
            zone_port: addr.port(),
            zone: selection.zone,
            channel: u32::from(selection.channel.get()),
            wire_zone,
        })
    }

    async fn open_channels(&self) -> Result<Vec<(ZoneId, u16)>, GatewayError> {
        let overview = self.world.overview().await.map_err(gateway_error)?;
        Ok(overview
            .instances
            .iter()
            .filter_map(|i| Some((ZoneId(i.zone_id), u16::try_from(i.channel).ok()?)))
            .collect())
    }

    async fn logout(&self, session: &SessionKey) -> Result<(), GatewayError> {
        self.world.logout(session).await.map_err(gateway_error)
    }
}

// ------------------------------------------------------------------ side services

/// The side services' view of a login session: the acting character of a clan socket, resolved
/// from the session key of its handshake (never from the client's claimed character id; ro-social
/// compares the two).
#[derive(Debug)]
pub struct SessionDirectory<R> {
    world: WorldHandle,
    characters: Arc<R>,
}

impl<R> SessionDirectory<R> {
    /// A directory over `world` that reads the character from `characters`.
    pub fn new(world: WorldHandle, characters: Arc<R>) -> Self {
        Self { world, characters }
    }
}

/// The clan socket's `handshake_login` character of a stored character. `nclan_id` = -1
/// (`tcp.player.id_none`; the prototype writes -1 too, `server/components/social-model.js:92`) holds
/// without a clan; with one the clan service names it (Phase 6 Task 11).
pub fn clan_character(row: &CharacterRow) -> ClanCharacter {
    ClanCharacter {
        id: row.id.0,
        user_id: row.account.0,
        name: row.name.clone(),
        level: row.level,
        loyalty: row.loyalty,
        loyalty_monthly: row.loyalty_monthly,
        clan_id: facts::TCP_PLAYER_ID_NONE,
        nation: row.nation,
        class: row.class,
        race: row.race,
        awake_level: row.awake_level,
    }
}

impl<R: CharacterRepo + 'static> ActorDirectory for SessionDirectory<R> {
    fn session_character(
        &self,
        key: &ro_social::SessionKey,
    ) -> BoxFuture<'static, Option<ClanCharacter>> {
        self.clan_character_of(key, None)
    }

    fn session_character_from(
        &self,
        key: &ro_social::SessionKey,
        from: std::net::IpAddr,
    ) -> BoxFuture<'static, Option<ClanCharacter>> {
        self.clan_character_of(key, Some(from))
    }
}

impl<R: CharacterRepo + 'static> SessionDirectory<R> {
    /// The clan character of the session `key`, asked with the client's address when there is one: the
    /// session of a GM answers only at the address of the GM's login, and a handshake from elsewhere ends it
    /// (K309 (6), door `clan`).
    fn clan_character_of(
        &self,
        key: &ro_social::SessionKey,
        from: Option<std::net::IpAddr>,
    ) -> BoxFuture<'static, Option<ClanCharacter>> {
        let world = self.world.clone();
        let characters = Arc::clone(&self.characters);
        let key = SessionKey::new(key.expose().to_owned());
        Box::pin(async move {
            let found = match from {
                Some(from) => {
                    world
                        .session_character_at(&key, from, SessionDoor::Clan)
                        .await
                }
                None => world.session_character(&key).await,
            };
            let session = match found {
                Ok(Some(session)) => session,
                Ok(None) => return None,
                Err(error) => {
                    tracing::warn!(target: subsystem::SOCIAL, %error, "session lookup failed");
                    return None;
                }
            };
            match characters.load(session.character).await {
                Ok(Some(row)) if row.account == session.account => Some(clan_character(&row)),
                Ok(_) => None,
                Err(error) => {
                    tracing::warn!(
                        target: subsystem::SOCIAL,
                        character_id = session.character.0,
                        %error,
                        "character load for the clan socket failed"
                    );
                    None
                }
            }
        })
    }
}

/// The chat task's form of a World presence update (Phase 2 Task 30).
pub fn social_presence(update: &PresenceUpdate) -> ro_social::PresenceUpdate {
    ro_social::PresenceUpdate {
        character: update.character.0,
        presence: match update.presence {
            Presence::Online {
                zone_number,
                instance,
                peer,
                ..
            } => ro_social::Presence::Online {
                zone_number: zone_number.0,
                instance: instance.0,
                // The chat listener compares canonical addresses (an IPv4-mapped IPv6 address is
                // its IPv4 form).
                peer: peer.map(|ip| ip.to_canonical()),
            },
            Presence::Offline => ro_social::Presence::Offline,
        },
    }
}

/// How many GM notices may wait for the side services at once; a fuller queue drops the notice
/// (logged by the instance).
pub const GM_NOTICE_QUEUE: usize = 64;

/// The side services' form of a GM notice: the clan-socket banner for the instance's players, or
/// for every verified clan socket.
pub fn social_notice(notice: ro_game::gm::GmNotice) -> ro_social::ServerNotice {
    ro_social::ServerNotice {
        to: match notice.to {
            ro_game::gm::GmNoticeScope::Characters(characters) => {
                ro_social::NoticeScope::Characters(characters.iter().map(|c| c.0).collect())
            }
            ro_game::gm::GmNoticeScope::Everyone => ro_social::NoticeScope::Everyone,
        },
        text: notice.text,
        top: notice.top,
    }
}

/// Starts the task that hands the instances' GM notices to the side services (the clan-socket
/// `notice-message` banner); returns where the instances send them.
pub fn spawn_gm_notices(
    sink: ro_social::NoticeSink,
) -> tokio::sync::mpsc::Sender<ro_game::gm::GmNotice> {
    let (tx, mut rx) = tokio::sync::mpsc::channel(GM_NOTICE_QUEUE);
    tokio::spawn(async move {
        while let Some(notice) = rx.recv().await {
            sink.send(social_notice(notice)).await;
        }
    });
    tx
}

/// Where [`forward_presence`] hands World's updates: the chat task's [`PresenceSink`] (a recorder
/// in the tests).
pub trait PresenceTarget {
    /// Hands one update on.
    fn update(
        &self,
        update: ro_social::PresenceUpdate,
    ) -> impl std::future::Future<Output = ()> + Send;
    /// Tells the receiver that updates were lost.
    fn resync(&self) -> impl std::future::Future<Output = ()> + Send;
}

impl PresenceTarget for PresenceSink {
    fn update(
        &self,
        update: ro_social::PresenceUpdate,
    ) -> impl std::future::Future<Output = ()> + Send {
        PresenceSink::update(self, update)
    }

    fn resync(&self) -> impl std::future::Future<Output = ()> + Send {
        PresenceSink::resync(self)
    }
}

/// Hands World's presence updates to the chat task (Phase 2 Task 30) until `stop` resolves or
/// World is gone. Updates lost because the task fell behind make the chat task check every binding
/// again.
pub async fn forward_presence<T: PresenceTarget>(
    mut updates: broadcast::Receiver<PresenceUpdate>,
    sink: T,
    stop: impl std::future::Future<Output = ()>,
) {
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => return,
            update = updates.recv() => match update {
                Ok(update) => sink.update(social_presence(&update)).await,
                Err(broadcast::error::RecvError::Lagged(lost)) => {
                    tracing::warn!(target: subsystem::SOCIAL, lost, "presence updates lost; the chat bindings are checked again");
                    sink.resync().await;
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

/// Hands the login sessions World ends against the player's will (Phase 8 Task 19: a kick, a changed
/// password, a GM's key from elsewhere, a ban) to the side services, which close every socket bound to the
/// session's character, until `stop` resolves or World is gone. Ends lost because this task fell behind leave
/// their sockets open: logged at `error`, since a kicked player's sockets then outlive its session.
pub async fn forward_session_ends(
    mut ends: broadcast::Receiver<ro_game::world::SessionEnded>,
    sockets: ro_social::SessionSockets,
    stop: impl std::future::Future<Output = ()>,
) {
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => return,
            end = ends.recv() => match end {
                Ok(end) => {
                    let closed = sockets.close(end.character.0).await;
                    tracing::info!(target: subsystem::SOCIAL, account_id = end.account.0, character_id = end.character.0, cause = end.cause, closed, "session ended: its side-service sockets are closed");
                }
                Err(broadcast::error::RecvError::Lagged(lost)) => {
                    tracing::error!(target: subsystem::SOCIAL, lost, "session ends lost; their side-service sockets stay open");
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

/// `https://<host>:<port>/`: the form of the side-service URLs the zone announces in s2c 0x35
/// (catalog `socketio.url_source`: `https://chat.riseonlineworld.com:8443/`).
fn service_url(host: &str, port: u16) -> String {
    format!("https://{host}:{port}/")
}

/// The side-service URLs of s2c 0x35: the catalog hosts of chat and auction and `clan_host` (the
/// clan listener's advertised host, by default the catalog host) with the first port each service
/// listens on (a server of our own announces its own ports, `catalog/socketio/facts.toml`).
///
/// # Errors
/// [`BootError::GameServer`] when chat+auction or clan has no listener.
pub fn social_ports(server: &SocialServer, clan_host: &str) -> Result<SocialPorts, BootError> {
    let first = |service: Service, kind: &str| {
        server
            .local_addrs(service)
            .first()
            .map(SocketAddr::port)
            .ok_or_else(|| {
                BootError::GameServer(format!(
                    "no {kind} listener is bound: the zone announces this service in s2c 0x35"
                ))
            })
    };
    let chat = first(Service::ChatAuction, "chat_auction")?;
    let clan = first(Service::Clan, "clan")?;
    Ok(SocialPorts {
        chat_url: service_url(facts::SOCKETIO_CHAT_HOST, chat),
        auction_url: service_url(facts::SOCKETIO_AUCTION_HOST, chat),
        clan_url: service_url(clan_host, clan),
    })
}

// ------------------------------------------------------------------ admin API

/// Registers the admin views of World (`GET /sessions`, `GET /world/instances`), the
/// `shutdown` command, which requests the same shutdown as a signal (K94 P8), and the view and
/// commands of the game-server rows ([`crate::game_server_admin`], K116; this process runs
/// `own_server` in `mode`).
///
/// # Errors
/// A name or view that is already registered.
pub fn register_admin(
    registry: &mut CommandRegistry,
    world: &WorldHandle,
    latch: &ShutdownLatch,
    pool: &PgPool,
    own_server: i32,
    mode: Mode,
) -> Result<(), AdminError> {
    register_game_server_admin(registry, pool, own_server, mode)?;
    let sessions = world.clone();
    registry.register_view(
        View::Sessions,
        Arc::new(move |_| {
            let world = sessions.clone();
            Box::pin(async move {
                let overview = world.overview().await.map_err(|e| e.to_string())?;
                serde_json::to_value(overview.sessions).map_err(|e| e.to_string())
            })
        }),
    )?;
    let instances = world.clone();
    registry.register_view(
        View::WorldInstances,
        Arc::new(move |_| {
            let world = instances.clone();
            Box::pin(async move {
                let overview = world.overview().await.map_err(|e| e.to_string())?;
                serde_json::to_value(overview.instances).map_err(|e| e.to_string())
            })
        }),
    )?;
    let latch = latch.clone();
    registry.register(
        SHUTDOWN_COMMAND,
        Arc::new(move |_| {
            let started = latch.request(StopCause::AdminCommand);
            Box::pin(async move {
                Ok(json!({
                    "shutdown": if started { "started" } else { "already running" }
                }))
            })
        }),
    )
}

// ------------------------------------------------------------------ the game

/// A cryptographically secure generator seeded from the operating system (Task 21 review): every
/// consumer gets its own.
///
/// # Errors
/// [`BootError::Rng`] when the operating system's generator fails.
pub fn csprng() -> Result<Box<dyn CryptoRng + Send>, BootError> {
    StdRng::try_from_rng(&mut SysRng)
        .map(|rng| Box::new(rng) as Box<dyn CryptoRng + Send>)
        .map_err(|e| BootError::Rng(e.to_string()))
}

/// What the zone TCP session of every instance needs: the content, the side-service URLs of
/// s2c 0x35, no server event (Phase 1), the speed check's tolerance (K91 (6), K108), the movement
/// rules (Task 22), the development wire log (Task 41; off unless `log.wire_dump`), the zone
/// transfers of gates (Task 27), the server's local time (`docs/phase-4/wire-times.md`) and the server's
/// own number, which the premiums and the recipe list follow (G-P4-55, N-4).
#[expect(
    clippy::too_many_arguments,
    reason = "one argument per dependency of the session, each named"
)]
pub fn tcp_session_deps(
    content: Arc<Content>,
    social: SocialPorts,
    speed_check: SpeedCheckConfig,
    movement: MovementConfig,
    wire: WireDump,
    transfers: Arc<dyn TransferPort>,
    server_zone: ServerZone,
    server: ServerNumber,
) -> TcpSessionDeps {
    TcpSessionDeps {
        content,
        social,
        events: ServerEvents::default(),
        speed_check,
        movement,
        wire,
        transfers,
        server_zone,
        server,
    }
}

/// The addresses the server listens on (resolved, so port 0 shows the port the system chose).
#[derive(Debug, Clone, Default)]
pub struct BoundAddrs {
    /// The login API's TLS listener.
    pub login: Option<SocketAddr>,
    /// The login API's development listener.
    pub login_dev: Option<SocketAddr>,
    /// The account web panel.
    pub panel: Option<SocketAddr>,
    /// The side-service listeners.
    pub social: Vec<(Service, SocketAddr)>,
    /// The zone endpoints.
    pub zone: Vec<ZoneAddrs>,
}

/// The sockets of one zone endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneAddrs {
    /// The endpoint.
    pub endpoint: EndpointId,
    /// The TCP listener.
    pub tcp: SocketAddr,
    /// The UDP socket.
    pub udp: SocketAddr,
    /// What the login API hands to the client: the advertised address and the UDP port.
    pub announced: SocketAddr,
}

/// What the admin API is started with.
#[derive(Clone)]
pub(crate) struct AdminInputs {
    pub config: ro_admin::AdminConfig,
    pub events: broadcast::Sender<AdminEvent>,
    pub metrics: PrometheusHandle,
    pub log_tail: Option<Arc<dyn LogTail>>,
    /// Whether players can come in ([`crate::maintenance`]).
    pub state: StateCell,
}

/// The running game: everything the shutdown stops.
pub(crate) struct Game {
    pub world: WorldHandle,
    pub world_task: WatchedTask,
    pub writer_task: WatchedTask,
    pub persist: PersistHandle,
    /// The channels; the open rooms are World's ([`WorldHandle::stop_rooms`]).
    pub instances: Vec<InstanceHandle>,
    /// Opens the rooms and keeps their records (Phase 7 Task 4a).
    pub rooms: Arc<RoomKeeper>,
    /// The event service (Phase 7 Task 5).
    pub events: EventDirectorHandle,
    /// Writes what World reports about rooms.
    pub rooms_task: tokio::task::JoinHandle<()>,
    pub endpoint_tasks: Vec<WatchedTask>,
    /// The owners of clans, market and friends.
    pub services: SocialServices,
    pub social_task: WatchedTask,
    pub login_task: WatchedTask,
    /// `true` stops login and the side services from accepting.
    pub stop_accepting: watch::Sender<bool>,
    pub admin: AdminHandle,
    pub addrs: BoundAddrs,
    /// What a database outage has closed ([`crate::outage`]).
    pub outage: watch::Receiver<OutagePhase>,
    /// `persistence.drain_deadline_s`: also the time the instances get to queue their final saves.
    pub drain_deadline: Duration,
}

impl Game {
    /// Every task the server cannot run without ([`crate::tasks`]).
    pub(crate) fn watched_tasks(&self) -> Vec<WatchedTask> {
        [
            &self.world_task,
            &self.writer_task,
            &self.login_task,
            &self.social_task,
        ]
        .into_iter()
        .chain(&self.endpoint_tasks)
        .cloned()
        .collect()
    }
}

/// The zone the event calendar counts in (`game.server_settings`, K64); without a row Turkish time.
///
/// # Errors
/// [`BootError::Config`] for a zone without a fixed offset: every start would be at a wrong hour.
async fn event_zone(pool: &PgPool) -> Result<EventZone, BootError> {
    let stored = PgServerSettings::new(pool.clone())
        .get(EVENT_TIME_ZONE)
        .await?;
    EventZone::parse(stored.as_deref().unwrap_or(TURKISH_TIME))
        .map_err(|error| BootError::Config(error.to_string()))
}

/// When a season of the battle points ends: with the month of the action points ([`PointCalendar`]).
fn season_rule(zone: EventZone) -> Result<SeasonRule, BootError> {
    let calendar = PointCalendar::default();
    u8::try_from(calendar.reset_day_of_month)
        .ok()
        .zip(u16::try_from(calendar.reset_minute_utc).ok())
        .and_then(|(day, minute)| SeasonRule::new(day, minute, zone))
        .ok_or_else(|| BootError::Config("the end of a season is no day of a month".to_owned()))
}

/// One instance to start: a channel of a zone on an endpoint.
#[derive(Debug)]
pub struct PlannedInstance {
    /// The instance's id (1.., in plan order).
    pub id: InstanceId,
    /// The endpoint that serves the channel.
    pub endpoint: EndpointId,
    /// The instance's name, zone and channel.
    pub def: InstanceDef,
    /// The zone's world: its default level and the level's actors.
    pub setup: ZoneSetup,
    /// The channel's row of the zone's channel list (`zoneChannelInfo`).
    pub entry: ChannelEntry,
    /// The channel's seats (`[[channel_capacity]]` or `world.instance_capacity`).
    pub capacity: u32,
}

/// The instances of the game-server rows: one per channel row, with the row's channel number (World takes
/// it from here, never from the registration order), in zone-then-channel order. A zone whose instances
/// are rooms has none ([`crate::rooms`]).
/// A channel whose wire zone number (`zone + channel - 1`) is the number of another zone of the
/// content is refused (K119 (1); `validate_network` refuses the collisions among the rows), and so
/// is a zone the content cannot open: no definition, no default level (`content.zone_map`), or a
/// default level without any placed actor (`content.map_replicated_actor`; every level of the
/// build has at least its WorldSettings actor, Task 24).
///
/// Every row is planned, also those of the channels the boot leaves to the load
/// ([`crate::channel_starter::boot_channels`]): a row the content cannot open stops the boot, not the
/// first player who needs it.
///
/// # Errors
/// [`BootError::Config`] or [`BootError::ZoneSetup`] naming the zone.
pub fn plan_instances(
    cfg: &Config,
    network: &Network,
    content: &Content,
) -> Result<Vec<PlannedInstance>, BootError> {
    let rows = ChannelRows::new(cfg, network, content)?;
    let mut plans = Vec::new();
    let mut next_id: u32 = 0;
    for row in rows.rows() {
        next_id = next_id
            .checked_add(1)
            .ok_or_else(|| BootError::Config("too many instances".to_owned()))?;
        plans.push(rows.plan(row, InstanceId(next_id), content)?);
    }
    Ok(plans)
}

/// The channel rows of this server and what planning one of them needs besides the content: the rows of the
/// game-server tables (K116) without those of room zones, their seats and the actor-id ranges of the
/// configuration. The boot plans every row with it ([`plan_instances`]); a channel opened by load is
/// planned the same way ([`crate::channel_starter::ServerChannels`], Phase 8 Task 25).
#[derive(Debug, Clone)]
pub struct ChannelRows {
    /// The rows, in zone-then-channel order.
    rows: Vec<PlannedChannel>,
    /// Each row's seats (`[[channel_capacity]]` or `world.instance_capacity`).
    seats: BTreeMap<(ZoneId, u16), u32>,
    npc_actor_ids: ActorIdRange,
    spawned_actor_ids: ActorIdRange,
}

impl ChannelRows {
    /// The channel rows of `network`, checked against `content` as [`plan_instances`] says.
    ///
    /// # Errors
    /// [`BootError::Config`] for seats without a row, a wire zone number of another zone or a zone of one
    /// row that names another channel than 1 and is no room zone (K349, [`check_lone_channels`]).
    pub fn new(cfg: &Config, network: &Network, content: &Content) -> Result<Self, BootError> {
        let seats = channel_capacities(
            network,
            cfg.channel_capacity.as_deref().unwrap_or(&[]),
            cfg.world.instance_capacity,
        )
        .map_err(BootError::Config)?;
        check_channel_wire_numbers(network, |zone| content.zones.definition(zone).is_some())
            .map_err(BootError::Config)?;
        let rooms = room_zones(content);
        check_lone_channels(network, |zone| rooms.contains(&zone)).map_err(BootError::Config)?;
        // The row names the endpoint of the zone's rooms ([`crate::rooms`]); no channel is opened.
        let rows = network
            .channels
            .iter()
            .filter(|row| !rooms.contains(&row.zone))
            .copied()
            .collect();
        Ok(Self {
            rows,
            seats,
            npc_actor_ids: cfg.instance.npc_actor_ids,
            spawned_actor_ids: cfg.instance.spawned_actor_ids,
        })
    }

    /// The rows, in zone-then-channel order.
    pub fn rows(&self) -> &[PlannedChannel] {
        &self.rows
    }

    /// The row of channel `key`; `None`: no enabled game-server row of this server serves it.
    pub fn row(&self, key: ChannelKey) -> Option<&PlannedChannel> {
        self.rows
            .iter()
            .find(|row| row.zone == key.zone && row.channel == key.channel.get())
    }

    /// The zones whose channels open and close by load (K113 Q3): those with more than one row, each with
    /// its rows' channel numbers, the pool of K116. A zone with one row keeps it open.
    pub fn pools(&self) -> BTreeMap<ZoneId, Vec<ChannelNo>> {
        let mut pools: BTreeMap<ZoneId, Vec<ChannelNo>> = BTreeMap::new();
        for row in &self.rows {
            if let Some(number) = ChannelNo::new(row.channel) {
                pools.entry(row.zone).or_default().push(number);
            }
        }
        pools.retain(|_, channels| {
            channels.sort_unstable();
            channels.dedup();
            channels.len() > 1
        });
        pools
    }

    /// Instance `id` of `row`: its level from `content`, its list entry, its endpoint and its seats.
    ///
    /// # Errors
    /// [`BootError::Config`] or [`BootError::ZoneSetup`] naming the zone.
    pub fn plan(
        &self,
        row: &PlannedChannel,
        id: InstanceId,
        content: &Content,
    ) -> Result<PlannedInstance, BootError> {
        let (zone, channel) = (row.zone, u32::from(row.channel));
        let number = ChannelNo::new(row.channel)
            .ok_or_else(|| BootError::Config(format!("zone {} has a channel 0", zone.0)))?;
        let key = ChannelKey::new(zone, number);
        let wire = key.wire_zone_number().ok_or_else(|| {
            BootError::Config(format!(
                "zone {} channel {number} has no wire zone number",
                zone.0
            ))
        })?;
        // `None`: the level's WorldSettings row in `content.map_replicated_actor` names the actor
        // (Task 22, never hard-coded); the level NPCs and the spawned NPCs take their ids from
        // their configured ranges, disjoint from each other and from the players' (K148, checked at
        // load and by `set_zone`).
        let setup = ZoneSetup::from_content(
            content,
            zone,
            channel,
            None,
            self.npc_actor_ids,
            self.spawned_actor_ids,
        )?;
        if setup.world_settings.is_none() && setup.level_actors.is_empty() {
            return Err(BootError::Config(format!(
                "zone {} default level {} has no WorldSettings or placed actor (content.map_replicated_actor)",
                zone.0, setup.level_path
            )));
        }
        let entry = ChannelEntry {
            key,
            wire_zone: wire,
            name: channel_name(&setup.zone_name, number),
            rules: setup.channel_rules,
        };
        let capacity = self
            .seats
            .get(&(zone, row.channel))
            .copied()
            .ok_or_else(|| {
                BootError::Config(format!("zone {} channel {number} has no seats", zone.0))
            })?;
        let def = InstanceDef {
            name: entry.name.clone(),
            zone,
            channel: row.channel,
        };
        Ok(PlannedInstance {
            id,
            endpoint: row.endpoint,
            def,
            setup,
            entry,
            capacity,
        })
    }
}

/// The error of a socket that could not be bound, with the service it belongs to.
fn listen_error(service: String, addr: SocketAddr, source: std::io::Error) -> BootError {
    BootError::Listen {
        service,
        addr,
        source,
    }
}

fn endpoint_error(
    endpoint: &ZoneEndpointConfig,
    transport: &str,
    error: EndpointError,
) -> BootError {
    match error {
        EndpointError::Bind { addr, source } => listen_error(
            format!("zone endpoint {} ({transport})", endpoint.endpoint.0),
            addr,
            source,
        ),
        other => BootError::Endpoint(other),
    }
}

fn login_error(error: LoginError) -> BootError {
    match error {
        LoginError::Bind { addr, source } => listen_error("login API".to_owned(), addr, source),
        other => BootError::Login(other),
    }
}

fn social_error(error: SocialError) -> BootError {
    match error {
        SocialError::Bind {
            service,
            addr,
            source,
        } => listen_error(format!("side service {service}"), addr, source),
        other => BootError::Social(other),
    }
}

pub(crate) fn admin_error(error: AdminError) -> BootError {
    match error {
        AdminError::Bind { addr, source } => listen_error("admin API".to_owned(), addr, source),
        other => BootError::Admin(other),
    }
}

/// A bound address, or the listen error of `service`.
fn bound(
    service: impl FnOnce() -> String,
    configured: SocketAddr,
    addr: std::io::Result<SocketAddr>,
) -> Result<SocketAddr, BootError> {
    addr.map_err(|source| listen_error(service(), configured, source))
}

/// Logs one boot step (K95) and records it.
fn step(steps: &mut Vec<BootStep>, done: BootStep) {
    tracing::info!(target: subsystem::BOOT, step = done.as_str(), "{}", done.message());
    steps.push(done);
}

/// Item protection passwords checked at once (Phase 4 Task 11c): each takes 19 MiB and one core for tens
/// of milliseconds, and a player has one at a time.
const SEAL_PERMITS: usize = 2;

/// Password checks of the account web panel at once (Phase 8 Task 12, guessed): its own two permits keep a
/// crowd there away from the logins' hashing.
const PANEL_PERMITS: usize = 2;

/// Hashes at once: one per available CPU (Argon2id takes 19 MiB and one core each).
fn password_permits() -> usize {
    std::thread::available_parallelism().map_or(1, NonZeroUsize::get)
}

/// Asks every instance that was started to stop (a boot that fails after starting instances).
fn stop_instances(instances: &[InstanceHandle]) {
    for instance in instances {
        // A full or closed queue: the instance is busy or gone; the process is ending anyway.
        let _ = instance.tx.try_send(InstanceInput::Shutdown);
    }
}

/// The key of `game.server_settings` for the zone of the event calendar.
const EVENT_TIME_ZONE: &str = "event_time_zone";
/// Turkish time, UTC+3 without summer time; the sign of these names is turned round.
const TURKISH_TIME: &str = "Etc/GMT-3";

/// Starts the game in the boot order (module documentation). A failure stops what was started:
/// dropped listeners close, dropped World and persistence handles end their tasks, started
/// instances are told to stop.
pub(crate) async fn start_game(
    cfg: &Config,
    network: &Network,
    pools: &Pools,
    content: Content,
    latch: &ShutdownLatch,
    admin: AdminInputs,
    steps: &mut Vec<BootStep>,
) -> Result<Game, BootError> {
    let pool = &pools.main;
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    // The development wire log (Task 41): off unless `log.wire_dump`, refused in production.
    let wire =
        start_wire_log(&cfg.log, cfg.mode).map_err(|e| BootError::Logging(format!("{e:#}")))?;
    let instance_config = cfg
        .instance_config()
        .map_err(|e| BootError::Config(format!("{e:#}")))?;
    let content = ContentHandle::new(content);
    let snapshot = content.snapshot();
    // Before anything serves (Phase 5 Task 12b): a broken script file stops the boot with its line.
    let quest_scripts = crate::quest_scripts::load_quest_scripts_with(
        cfg.quest_scripts_dir.clone(),
        Arc::clone(&snapshot),
        Arc::clone(&clock),
        cfg.quest_script_limits.limits(),
    )
    .await?;
    let loaded = quest_scripts.report();
    tracing::info!(
        target: subsystem::BOOT,
        files = loaded.files,
        quests = loaded.quests,
        special_quests = loaded.special_quests,
        "quest scripts checked"
    );
    step(steps, BootStep::QuestScripts);
    // Before anything serves (Phase 7 Task 6): a broken script file stops the boot with its line.
    let (event_desk, event_scripts) =
        load_event_scripts(cfg.event_scripts_dir.clone(), &snapshot, Arc::clone(&clock))
            .await
            .map_err(BootError::EventScripts)?;
    // Its start items' and its mount or pet entries' ends follow the server's clock (P9-326).
    let characters = Arc::new(PgCharacterRepo::with_clock(
        pool.clone(),
        Arc::clone(&clock),
    ));
    // The key of the web shop's order tokens (Phase 4 Task 28): drawn now, shared read-only by the
    // shop and every instance; a restart makes the open pages' tokens stale (the page reads them
    // again).
    let shop_key = {
        let mut bytes = [0u8; ro_game::cash_shop::token::KEY_BYTES];
        csprng()?.fill_bytes(&mut bytes);
        ro_game::cash_shop::token::ShopKey::new(bytes)
    };
    let cash_shop = Arc::new(ro_db::PgCashShop::new(pool.clone()));
    // K55: the developer test shop (list 1000) is open unless `game.server_settings` says
    // `test_shop_open = false` (npc_shop_item.md 2d.4: a missing row means the default, open), and
    // only where `[items] test_shop_open` allows it at all (final review B m-6: closed in
    // production). The admin command `setting` changes it in the running server.
    let test_shop_open = cfg.items.test_shop_open(
        PgServerSettings::new(pool.clone())
            .get_bool(crate::setting_command::TEST_SHOP_OPEN)
            .await?,
    );

    // Character saves and item transactions share the writer and its per-character order
    // (spec 11.4).
    // Its connections are its own, so no other caller makes a save wait (area review I-2).
    // So do the payments to clans and market (Phase 6 Task 4).
    let social_repositories = social_services::repositories(&pools.writer);
    let (persist, writer_task) = spawn_writer_with(
        Arc::new(PgCharacterRepo::with_clock(
            pools.writer.clone(),
            Arc::clone(&clock),
        )),
        Arc::new(PgItemRepo::new(pools.writer.clone())),
        social_repositories.commits(),
        cfg.persistence,
        Arc::clone(&clock),
    );
    step(steps, BootStep::Persistence);

    // No room outlives its server: the ones of the last run are ended and their players released before
    // anybody can log in (Phase 7 Task 4a, D7). Who had paid and never arrived gets its entry or key back
    // (Task 10).
    let dungeon_rules = DungeonRules::of(&snapshot.event_settings);
    let charges = ro_db::DungeonCharges::new(dungeon_prices(&snapshot, &dungeon_rules));
    let room_ledger: Arc<dyn RoomLedger> = Arc::new(PgRoomLedger::new(pool.clone(), charges));
    let released = release_rooms_of_last_run(&*room_ledger, &*clock).await?;
    if released != ReleasedRooms::default() {
        tracing::warn!(
            target: subsystem::BOOT,
            ?released,
            "rooms of the last run ended; their players are back at their old places"
        );
    }
    let (spawned, room_notices) = spawn_world_with_rooms(
        cfg.world,
        WorldDeps {
            clock: Arc::clone(&clock),
            rng: csprng()?,
            characters: Arc::clone(&characters),
        },
        // The party rules of the settings (`[party]`, P9-294).
        cfg.party.rules(),
        RoomDeps {
            limits: RoomLimits::of(&snapshot.event_settings),
            ledger: Arc::clone(&room_ledger),
        },
    );
    let world = spawned.handle;
    step(steps, BootStep::World);

    let server_zone = cfg
        .server_zone()
        .map_err(|e| BootError::Config(e.to_string()))?;
    let mut services = social_services::start(social_services::Parts {
        repositories: social_repositories,
        world: &world,
        content: content.clone(),
        serials: Box::new(CsprngSerials::new(csprng()?)),
        bank_serials: Box::new(CsprngSerials::new(csprng()?)),
        clock: Arc::clone(&clock),
        not_ordered: marketplace::not_ordered(&cfg.market_not_ordered_file),
        server_zone,
    })
    .await?;

    let plans = plan_instances(cfg, network, &snapshot)?;
    // The zones whose channels open and close by load (Phase 8 Task 25, K113 Q3): their rows are the pool.
    let channel_rows = ChannelRows::new(cfg, network, &snapshot)?;
    let channel_pools = channel_rows.pools();

    // Every listener, before anything serves.
    let mut addrs = BoundAddrs::default();
    let mut endpoints = Vec::new();
    let mut announced = HashMap::new();
    for endpoint in &network.zone_endpoints {
        let tcp = TcpEndpoint::bind(endpoint).map_err(|e| endpoint_error(endpoint, "tcp", e))?;
        let udp = UdpEndpoint::bind(endpoint).map_err(|e| endpoint_error(endpoint, "udp", e))?;
        let name = || format!("zone endpoint {}", endpoint.endpoint.0);
        let tcp_configured = endpoint
            .tcp_bind_addr()
            .unwrap_or_else(|_| endpoint.udp_bind_addr());
        let tcp_addr = bound(name, tcp_configured, tcp.local_addr())?;
        let udp_addr = bound(name, endpoint.udp_bind_addr(), udp.local_addr())?;
        let public = SocketAddr::new(endpoint.public_ip, udp_addr.port());
        announced.insert(endpoint.endpoint, public);
        addrs.zone.push(ZoneAddrs {
            endpoint: endpoint.endpoint,
            tcp: tcp_addr,
            udp: udp_addr,
            announced: public,
        });
        endpoints.push((tcp, udp));
    }
    let directory = Arc::new(SessionDirectory::new(
        world.clone(),
        Arc::clone(&characters),
    ));
    let identity_key = cfg.chat.identity_key();
    if identity_key.is_some() {
        tracing::info!(target: subsystem::SOCIAL, "chat sockets are bound by the client's identity token");
    } else {
        tracing::info!(target: subsystem::SOCIAL, "no RO_CHAT_IDENTITY_KEY: chat sockets are bound by address, and two players of one address, zone and clan cannot chat (K128)");
    }
    let chat = PeerChatDirectory::new(world.clone(), identity_key);
    let chat = Arc::new(chat.with_groups(services.groups.clone()));
    let mut social = SocialServer::bind_with_wire(
        &network.social,
        &cfg.social_tls,
        directory,
        chat,
        wire.clone(),
    )
    .await
    .map_err(social_error)?;
    // The item windows of the clan socket (K319): read when a window asks, a buy goes to the buyer's instance;
    // a lost item is reclaimed by the same buy on its recovery row's terms (K341 (3)).
    social.open_recovery(Arc::new(crate::item_recovery::RecoveryDesk::new(
        Arc::new(world.clone()),
        Arc::new(PgItemRepo::new(pool.clone())),
        content.clone(),
        Arc::clone(&clock),
    )));
    // The in-game ticket window of the clan socket (K301 (3), P9-224): the support tickets of the web window,
    // read and written when the window asks (K171); the GMs answer them in the content editor.
    let ticket_store: Arc<dyn ro_login::support::TicketStore> =
        Arc::new(ro_db::support_ticket::PgSupportTickets::new(pool.clone()));
    social.open_tickets(Arc::new(crate::ticket_desk::SupportTicketDesk::new(
        ticket_store,
        Arc::clone(&clock),
    )));
    for service in Service::ALL {
        for addr in social.local_addrs(service) {
            addrs.social.push((service, addr));
        }
    }
    let social_ports = social_ports(&social, &network.clan_host)?;
    let clan_sockets = social.clans();
    let companions = services.connect(social_services::Sockets {
        world: &world,
        social: &social,
        characters: Arc::clone(&characters),
        pool,
        content: &snapshot,
        clock: Arc::clone(&clock),
        rng: csprng()?,
    });
    let login_config = LoginConfig {
        bind: network.login_bind,
        dev_bind: network.login_dev_bind,
        tls: cfg.login.tls.clone(),
        server_id: network.server_id,
        servers: network.listed.clone(),
        session_ttl_s: cfg.login.session_ttl_s,
        lan_public_ip: network.lan_public_ip,
        limits: cfg
            .limits
            .clone()
            .unwrap_or_default()
            .login()
            .map_err(|e| BootError::Config(format!("{e:#}")))?,
        gm_networks: cfg
            .gm_networks()
            .map_err(|e| BootError::Config(format!("{e:#}")))?,
        pre_login_salt: cfg
            .pre_login_salt
            .as_ref()
            .and_then(|salt| ro_login::PreLoginSalt::new(salt.expose())),
    };
    if login_config.pre_login_salt.is_none() {
        tracing::info!(
            target: subsystem::BOOT,
            "the secret of /pre-login is not checked: RO_PRELOGIN_SALT is not set"
        );
    }
    if login_config.gm_networks.is_nobody() {
        tracing::warn!(
            target: subsystem::BOOT,
            "no GM can log in: RO_GM_NETWORKS names no network (docs/tools/deployment.md)"
        );
    }
    let login = LoginListeners::bind(&login_config)
        .await
        .map_err(login_error)?;
    addrs.login = Some(bound(
        || "login API".to_owned(),
        login_config.bind,
        login.local_addr(),
    )?);
    if let (Some(configured), Some(addr)) = (login_config.dev_bind, login.dev_local_addr()) {
        addrs.login_dev = Some(bound(|| "login API (dev)".to_owned(), configured, addr)?);
    }
    let panel = crate::account_panel::bind(cfg, network, &login_config.limits).await?;
    let editor = crate::content_editor::bind(cfg, &login_config.limits).await?;
    if let Some((listener, _)) = &panel {
        let configured = network.panel.map_or(login_config.bind, |(addr, _)| addr);
        addrs.panel = Some(bound(
            || "account panel".to_owned(),
            configured,
            listener.local_addr(),
        )?);
    }
    step(steps, BootStep::Listeners);

    // A gate into another zone and a GM teleport into another zone ask World (Phase 2 Tasks 27 and
    // 29); the zones this server opens channels of are the ones it serves (K122 G4).
    let world_transfers = Arc::new(
        WorldTransfers::new(world.clone(), plans.iter().map(|plan| plan.def.zone))
            .with_social(services.ports.clone())
            .with_companions(companions)
            // Phase 6 Task 19: the players' reports about chat; the task ends with the instances.
            .with_reports(spawn_reports(PgReportStore::new(pool.clone())).0),
    );
    // The event service answers from the end of its boot on (Phase 7 Task 5); a command that comes earlier
    // waits.
    let (event_commands, event_inbox) = EventDirectorHandle::channel();
    let (rankings, ranking_inbox) = RankingHandle::channel();
    // The GM commands of both carriers (Phase 2 Task 29): the admin API's and the GM panel's go
    // through one context.
    let gm_notices = spawn_gm_notices(social.notices());
    let gm_audit = spawn_gm_audit(PgAccountEvents::new(pool.clone()), Arc::clone(&clock));
    let gm = GmContext {
        world: world.clone(),
        transfer: world_transfers.clone(),
        development: cfg.mode == Mode::Development,
        // A global notice (the panel's and the admin API's) goes to every verified clan socket.
        notices: Some(gm_notices.clone()),
        clock: Arc::clone(&clock),
        audit: Some(gm_audit.clone()),
        events: Some(event_commands.clone()),
    };
    let content_desk = ContentDesk::new(pool.clone(), content.clone());
    let mut registry = CommandRegistry::new();
    register_admin(
        &mut registry,
        &world,
        latch,
        pool,
        network.server_id,
        cfg.mode,
    )?;
    register_state_commands(&mut registry, &admin.state)?;
    // Phase 8 Task 30 (K228 (5)): the permit of the load client; a server without `load_test` or without an
    // admin token answers with the reason.
    let load_switch = crate::load_permit::LoadSwitch {
        load_test: cfg.load_test,
        admin_token: admin
            .config
            .token
            .as_deref()
            .is_some_and(|token| !token.trim().is_empty()),
    };
    if load_switch.load_test {
        tracing::warn!(
            target: subsystem::BOOT,
            admin_token = load_switch.admin_token,
            "load_test is on: the load client may ask for a permit"
        );
    }
    crate::load_permit::register_load_permit(
        &mut registry,
        &Arc::new(crate::load_permit::LoadPermits::new(
            load_switch,
            Arc::clone(&clock),
            csprng()?,
        )),
    )?;
    // GM commands (Phase 2 Task 29): only on a loopback admin API; the development-only ones only
    // in development.
    if crate::admin_commands::register_gm_commands(
        &mut registry,
        &gm,
        Arc::new(PgAccountRepo::new(pool.clone())),
        admin.config.bind,
    )? {
        // Phase 8 Task 22: the content of the database again, without a restart.
        crate::content_reload::register_reload(&mut registry, &content_desk)?;
        // Phase 8 Task 21: the settings the running server follows (G-P3-57).
        crate::setting_command::register_setting(
            &mut registry,
            pool,
            &world,
            cfg.items.test_shop_open(None),
        )?;
        // Phase 8 Task 11: the characters that broke their instance.
        crate::held_back::register_held_back(&mut registry, &world)?;
        crate::admin_commands::events::register_event_commands(&mut registry, &event_commands)?;
        crate::admin_commands::ranking::register_ranking_commands(&mut registry, &rankings)?;
        crate::admin_commands::dungeons::register_dungeon_commands(
            &mut registry,
            &ro_db::DungeonEntryRepo::new(pool.clone()),
        )?;
        registry.register(
            EVENT_RELOAD_COMMAND,
            event_reload_handler(event_desk, event_commands.clone()),
        )?;
        // Phase 4 Task 28: Cash of an account, online or not (Cash is not kept in memory).
        // Phase 6 Task 19: a GM punishes and pardons.
        let desk = Moderation::new(
            PgModeration::new(pool.clone()),
            world.clone(),
            Arc::clone(&clock),
        );
        for name in [moderation::PUNISH_COMMAND, moderation::PARDON_COMMAND] {
            let accounts = Arc::new(PgAccountRepo::new(pool.clone()));
            registry.register(name, moderation::handler(name, desk.clone(), accounts))?;
        }
        registry.register(
            "cash_give",
            crate::web_shop::cash_give_handler(Arc::clone(&cash_shop), Arc::clone(&clock)),
        )?;
        // Phase 5 Task 12b: the quest scripts, read again while the server runs.
        registry.register(
            crate::quest_scripts::RELOAD_COMMAND,
            crate::quest_scripts::reload_handler(Arc::clone(&quest_scripts)),
        )?;
        tracing::info!(target: subsystem::BOOT, "GM admin commands registered");
    }
    // K278: the calls no recording shows, to a GM's own client; development only, behind a setting.
    if crate::admin_commands::register_debug_call(
        &mut registry,
        &gm,
        cfg.admin.debug_calls,
        admin.config.bind,
    )? {
        tracing::info!(
            target: subsystem::BOOT,
            command = "debug_call",
            "development admin command registered"
        );
    }
    // Development-only commands (Task 37): never in production, only on a loopback admin API.
    if register_dev_commands(&mut registry, &world, cfg.mode, admin.config.bind)? {
        tracing::info!(
            target: subsystem::BOOT,
            command = DEV_SEND_POSITION,
            "development admin command registered"
        );
    }
    let admin = spawn_admin(
        admin.config,
        registry,
        admin.events,
        admin.metrics,
        admin.log_tail,
    )
    .map_err(admin_error)?;
    step(steps, BootStep::Admin);

    // Every generator before the first instance, so nothing below can fail but the instances.
    let mut endpoint_deps = Vec::new();
    for _ in &endpoints {
        endpoint_deps.push((
            TcpEndpointDeps {
                conn: TcpConn::new(CipherKey::from_facts(), cfg.net, Arc::clone(&clock)),
                rng: csprng()?,
                clock: Arc::clone(&clock),
                wire: wire.clone(),
            },
            UdpEndpointDeps {
                connector: UeConnector,
                handshake_rng: csprng()?,
                rng: csprng()?,
                clock: Arc::clone(&clock),
                wire: wire.clone(),
            },
        ));
    }
    let login_rng = csprng()?;
    let panel_rng = csprng()?;
    let editor_rng = csprng()?;

    let movement = cfg
        .movement
        .config()
        .map_err(|e| BootError::Config(e.to_string()))?;
    let transfers: Arc<dyn TransferPort> = world_transfers;
    // K374: the row's crafting_recipe_list, when set, names the recipe list this server offers.
    let server = ServerNumber::new(network.server_id)
        .ok_or_else(|| {
            BootError::Config(format!(
                "server_id {} is not a game_server_id",
                network.server_id
            ))
        })?
        .with_recipe_list(network.crafting_recipe_list);
    if let Some(list) = network.crafting_recipe_list {
        tracing::info!(
            target: subsystem::BOOT,
            list,
            server_id = network.server_id,
            "the crafting recipe list is game_server.crafting_recipe_list, not server_id"
        );
    }
    let session = tcp_session_deps(
        Arc::clone(&snapshot),
        social_ports,
        cfg.speed_check,
        movement,
        wire,
        transfers,
        server_zone,
        server,
    );
    let save_interval = Duration::from_secs(cfg.persistence.save_interval_s.get());
    let jail = crate::jail::Jail::new(ro_db::jail::PgJail::new(pool.clone()), content.clone())
        .in_zone(server_zone);
    // P9-292 (b): an island the rows do not serve keeps its prisoners out of the game; the operator is told.
    let serves_island = plans
        .iter()
        .any(|plan| plan.def.zone == ro_game::jail::JAIL_ZONE);
    match jail.locked_out(serves_island).await {
        Ok(0) => {}
        Ok(held) => tracing::error!(
            target: subsystem::BOOT,
            held,
            "no channel of Exile Island (zone 5500) is in the game-server rows: characters on the island or sent there cannot log in until one is (docs/phase-8/jail.md)"
        ),
        Err(error) => tracing::error!(
            target: subsystem::DB,
            %error,
            "jail: who is held on Exile Island is not read"
        ),
    }
    let gm_forward = crate::gm_panel::spawn_gm_forward(
        gm.clone(),
        Arc::new(PgAccountRepo::new(pool.clone())),
        crate::gm_panel::Desks {
            content: Some(content_desk.clone()),
            jail: Some(jail.clone()),
            // The typed punishments (G-P8-56) through the one way in of Phase 6.
            moderation: Some(Moderation::new(
                PgModeration::new(pool.clone()),
                world.clone(),
                Arc::clone(&clock),
            )),
        },
    );
    let jail_desk = crate::jail::spawn_jail_desk(gm.clone(), jail);
    // One desk for every channel: the count of wrong protection passwords is the account's (Phase 4
    // Task 11c). Its own two permits keep a flood of them away from the logins' hashing.
    let (seal_desk, seal_changes) =
        spawn_seal_desk_with_changes(PasswordHasher::new(SEAL_PERMITS), Arc::clone(&clock));
    // Reads what waits for the players, off the ticks (Phase 7 Task 7).
    let rewards = spawn_reward_desk(Arc::new(ro_db::PgPendingRewardRepo::new(pool.clone())));
    let mut instances: Vec<InstanceHandle> = Vec::new();
    let mut violation_policy =
        crate::violation_config::policy(cfg.violation.as_ref(), cfg.violation_rule.as_deref())
            .map_err(|e| BootError::Config(format!("{e:#}")))?;
    let events = PgAccountEvents::new(pool.clone());
    let past = past_kicks(&events, &*clock, &violation_policy.rules).await?;
    let ledgers = past_ledgers(&past, clock.now(), &violation_policy.rules);
    world
        .restore_ledgers(ledgers)
        .await
        .map_err(BootError::World)?;
    violation_policy.kicks = Some(spawn_kick_log(events, Arc::clone(&clock)));
    // The daily purges, each a task of its own: the economy log's period (K276 (3)) and the machines not
    // seen for 12 months (K301 (1)).
    drop(crate::economy_purge::spawn_daily_purge(
        crate::economy_purge::EconomyLogPurge {
            log: ro_db::PgEconomyLog::new(pool.clone()),
            keep_days: cfg.db.economy_log_keep_days,
        },
    ));
    drop(crate::economy_purge::spawn_daily_purge(
        crate::economy_purge::MachinePurge {
            machines: ro_db::PgAccountHardware::new(pool.clone()),
            clock: Arc::clone(&clock),
        },
    ));
    // And the logins of the accounts' history, kept 90 days (K300 (3)).
    drop(crate::economy_purge::spawn_daily_purge(
        crate::economy_purge::LoginPurge(PgAccountEvents::new(pool.clone())),
    ));
    violation_policy.world = Some(world.clone());
    let play_log =
        crate::play_log::spawn_play_log(PgAccountEvents::new(pool.clone()), Arc::clone(&clock));
    let hardware = cfg
        .hardware_key()
        .map_err(|e| BootError::Config(format!("{e:#}")))?
        .map(|key| {
            let machines = ro_db::PgAccountHardware::new(pool.clone());
            crate::hardware_log::spawn_hardware_log(
                key,
                machines,
                Arc::clone(&clock),
                world.clone(),
            )
        });
    if hardware.is_none() {
        tracing::info!(
            target: subsystem::BOOT,
            "the machines of the players are not noted: RO_HARDWARE_KEY is not set"
        );
    }
    // Phase 8 Task 18: the navmeshes of the levels, read off the async threads.
    let navmeshes = Arc::new(crate::boot::load_navmeshes(cfg).await);
    // The one place that starts instances (Phase 7 Task 4a): the channels below and the rooms of events
    // and dungeons later, each with the links of Phase 8.
    let factory = Arc::new(InstanceFactory {
        config: instance_config,
        clock: Arc::clone(&clock),
        closed: spawned.instance_closed.clone(),
        session,
        persist: persist.clone(),
        save_interval,
        gold_carry_cap: snapshot.mechanics.gold_carry_cap(),
        // A leaving player never outwaits the stop of its instance (Phase 8 Task 11).
        pending_deadline: leave_wait(Duration::from_secs(cfg.persistence.drain_deadline_s.get())),
        test_shop_open,
        helper_every_channel: cfg.items.helper_every_channel,
        permissive_equip: cfg.items.permissive_equip,
        seal_desk: seal_desk.clone(),
        shop_key: shop_key.clone(),
        rewards,
        interest: cfg.interest.clone(),
        gm_forward,
        gm_notices: gm_notices.clone(),
        npc: cfg.npc,
        quest_scripts,
        // The quest rules of the settings (`[quest]`, P9-294; `[quest_wheel]` and `daily_reset_minute_utc`,
        // P9-355).
        quest: cfg.quest_settings(),
        // What a running server connects an instance with (Phase 8, `InstanceLinks`).
        links: InstanceLinks {
            content: Some(content.clone()),
            policy: Some(violation_policy),
            gm_audit: Some(gm_audit.clone()),
            hardware,
            play_log: Some(play_log),
            jail: Some(jail_desk),
            // `[items] announce_rare_drops` (K308 (5)).
            announce_rare_drops: cfg.items.announce_rare_drops,
            // `[items] upgrade_captcha_every` (K324).
            upgrade_captcha_every: Some(cfg.items.upgrade_captcha_every),
        },
        navmeshes,
    });
    // Rooms and channels opened by load are numbered after every planned channel, opened at the boot or not.
    let numbers = Arc::new(InstanceNumbers::after(
        plans
            .iter()
            .map(|plan| plan.id)
            .max()
            .unwrap_or(InstanceId(0)),
    ));
    // A pooled zone starts with its first channel; World opens the others by load.
    for plan in boot_channels(plans, &channel_pools) {
        let zone = plan.def.zone;
        let name = plan.def.name.clone();
        let (entry, capacity) = (plan.entry, plan.capacity);
        let handle = match factory.start(plan.id, plan.def, plan.setup) {
            Ok(handle) => handle,
            Err(e) => {
                stop_instances(&instances);
                return Err(e);
            }
        };
        instances.push(handle.clone());
        let open = ChannelOpen {
            entry,
            endpoint: plan.endpoint,
            // What a zone transfer into the channel names (Phase 2 Task 27): the address the
            // login API hands out for the endpoint.
            address: announced.get(&plan.endpoint).copied(),
            capacity: Some(capacity),
            handle,
        };
        if let Err(e) = world.open_channel(open).await {
            stop_instances(&instances);
            return Err(BootError::World(e));
        }
        tracing::info!(
            target: subsystem::BOOT,
            instance_id = plan.id.0,
            zone_id = zone.0,
            endpoint_id = plan.endpoint.0,
            "instance {name} running"
        );
    }
    // The rooms of events and dungeons (Phase 7 Task 4a): opened while the server runs, at the endpoints
    // of their zones.
    let room_zones_here = room_zones(&snapshot);
    let room_endpoints = room_endpoints(network, &room_zones_here);
    let room_channels = room_channels(network, &room_zones_here);
    let mut closed = BTreeSet::new();
    for (event, why) in closed_events(&snapshot, &room_endpoints) {
        closed.insert(event.id);
        tracing::warn!(
            target: subsystem::BOOT,
            event_id = event.id.0,
            event = %event.code,
            "the event stays off: {}",
            why.as_str()
        );
    }
    let dungeon_desk = Arc::new(OnceLock::new());
    let rooms = RoomKeeper::new(
        world.clone(),
        room_ledger,
        Arc::new(
            ServerRooms::new(
                Arc::clone(&factory),
                Arc::clone(&snapshot),
                room_endpoints,
                announced.clone(),
                (cfg.instance.npc_actor_ids, cfg.instance.spawned_actor_ids),
                Arc::clone(&numbers),
                Arc::clone(&dungeon_desk),
            )
            .with_channels(room_channels),
        ),
        Arc::clone(&clock),
    );
    let rooms_task = tokio::spawn(Arc::clone(&rooms).serve(room_notices));
    // The dungeons (Phase 7 Task 10).
    let (clan_rooms, shown_rooms) = tokio::sync::watch::channel(ClanRooms::new());
    let desk = spawn_dungeon_desk(DungeonDeps {
        world: world.clone(),
        keeper: Arc::clone(&rooms),
        content: Arc::clone(&snapshot),
        entries: Arc::new(ro_db::DungeonEntryRepo::new(pool.clone())),
        groups: Arc::new(WorldParties(world.clone())),
        clock: Arc::clone(&clock),
        rng: csprng()?,
        rules: dungeon_rules,
        clan_rooms,
    });
    // The boss of the clans (Task 11c).
    let bosses = ClanBosses {
        clans: services.clans(),
        world: world.clone(),
        desk: desk.clone(),
        rooms: shown_rooms,
    };
    clan_sockets.open_bosses(Arc::new(bosses.clone()));
    if let Some(changes) = services.take_clan_changes() {
        tokio::spawn(bosses.follow(clan_sockets.clone(), changes));
    }
    for instance in &instances {
        let connect = InstanceInput::Dungeon(Box::new(DungeonInput::Connect(desk.clone())));
        if instance.tx.send(connect).await.is_err() {
            tracing::warn!(
                instance_id = instance.id.0,
                "instance ended before the dungeon desk began"
            );
        }
    }
    // Ends with World.
    spawn_party_watch(&world, desk.clone());
    // A room is opened by the desk itself, so it is there before the first one.
    let _ = dungeon_desk.set(desk);
    // Channels by load (Phase 8 Task 25, G-P8-17): from here on World opens the next channel of a pooled zone
    // when every open one is at its limit and closes one that stayed empty; the desk above is set, so a
    // channel opened by load is connected with it like the boot's. The same starter opens a channel of any
    // zone again after its instance panicked (K274 (3), G-P8-24), so World gets it also without a pool.
    let starter = ServerChannels::new(
        factory,
        Arc::clone(&snapshot),
        channel_rows,
        announced.clone(),
        Arc::clone(&numbers),
        Arc::clone(&dungeon_desk),
    );
    let has_pools = !channel_pools.is_empty();
    world
        .manage_channels(ChannelPools {
            zones: channel_pools,
            starter: Arc::new(starter),
        })
        .await
        .map_err(|error| {
            stop_instances(&instances);
            BootError::World(error)
        })?;
    if has_pools {
        // Wakes World without another message, so an empty channel closes in time; ends with World.
        drop(spawn_channel_review(world.clone(), REVIEW_EVERY));
    }
    // The lucky draw and the spin board on the clan sockets (Phase 7 Tasks 28 and 30b).
    let games = Arc::new(Games::new(
        world.clone(),
        Arc::clone(&snapshot),
        pool,
        Arc::clone(&clock),
        csprng()?,
    ));
    let (lucky_news, lucky_heard) = tokio::sync::mpsc::unbounded_channel();
    clan_sockets.open_games(Arc::new(GamesDesk(Arc::clone(&games))));
    clan_sockets.open_kings(Arc::new(Kings(rankings.clone())));
    tokio::spawn(crate::games::spread(games, clan_sockets, lucky_heard));
    // The events (Phase 7 Task 5): what the last run of the server left is ended or goes on here, before the
    // endpoints and the login API serve anybody.
    let zone = event_zone(pool).await?;
    let events = EventService::boot(
        EventDeps {
            world: world.clone(),
            rooms: Arc::clone(&rooms),
            runs: Arc::new(PgRunLedger::new(pool.clone())),
            content: Arc::clone(&snapshot),
            clock: Arc::clone(&clock),
            rng: csprng()?,
            lucky: Arc::new(LuckyDrawRepo::new(pool.clone())),
            hunts: Arc::new(HuntingRaceRepo::new(pool.clone())),
            lucky_news: Some(lucky_news),
            seeds: csprng()?,
            scripts: event_scripts,
            zone,
            closed,
        },
        event_inbox,
    )
    .await
    .inspect_err(|_| stop_instances(&instances))?;
    let events_task = tokio::spawn(events.run());
    tokio::spawn(async move {
        // The players go on without events; the operator has to know.
        if let Err(error) = events_task.await {
            tracing::error!(target: subsystem::BOOT, %error, "event service failed: no event starts or ends until a restart");
        }
    });
    // The rankings (Phase 7 Task 25): a season whose end passed is closed here, before anybody plays. A season
    // ends with the month of the action points, on the 1st at 22:00 Turkish time (K247 (4)).
    let ranking_service = RankingService::boot(
        RankingDeps {
            halls: Arc::new(world.clone()),
            ledger: Arc::new(PgRankingLedger::new(pool.clone())),
            clans: Arc::new(services.clans()),
            content: Arc::clone(&snapshot),
            clock: Arc::clone(&clock),
            rule: Some(season_rule(zone)?),
        },
        ranking_inbox,
    )
    .await
    .inspect_err(|_| stop_instances(&instances))?;
    let ranking_task = tokio::spawn(ranking_service.run());
    tokio::spawn(async move {
        // The players go on without titles; the operator has to know.
        if let Err(error) = ranking_task.await {
            tracing::error!(target: subsystem::BOOT, %error, "ranking service failed: no titles change until a restart");
        }
    });
    step(steps, BootStep::Instances);

    let mut endpoint_tasks = Vec::new();
    for ((tcp, udp), (tcp_deps, udp_deps)) in endpoints.into_iter().zip(endpoint_deps) {
        for task in [
            tokio::spawn(tcp.run(world.clone(), tcp_deps)),
            tokio::spawn(udp.run(world.clone(), udp_deps)),
        ] {
            endpoint_tasks.push(WatchedTask::new(GameTask::ZoneEndpoint, task));
        }
    }
    step(steps, BootStep::ZoneEndpoints);

    let (stop_accepting, stop_rx) = watch::channel(false);
    let stopped = |mut rx: watch::Receiver<bool>| async move {
        // Err: the sender is gone, which also means stop.
        let _ = rx.wait_for(|stop| *stop).await;
    };
    tokio::spawn(forward_presence(
        world.subscribe_presence(),
        ChatPresence::new(
            world.clone(),
            social.presence(),
            social.mutes(),
            Arc::clone(&clock),
        ),
        stopped(stop_rx.clone()),
    ));
    // Phase 8 Task 19: a session World ends closes its side-service sockets.
    tokio::spawn(forward_session_ends(
        world.subscribe_session_ends(),
        social.sessions(),
        stopped(stop_rx.clone()),
    ));
    // P9-288: the side services' violations reach the player's instance.
    if let Some(reports) = social.take_reports() {
        let world = world.clone();
        tokio::spawn(crate::side_violations::forward_side_violations(
            reports,
            move |character, violation| world.report_side_violation(character, violation),
            stopped(stop_rx.clone()),
        ));
    }
    let social_task = WatchedTask::with_result(
        GameTask::SideServices,
        tokio::spawn(social.run(stopped(stop_rx.clone()))),
        |ended| ended.map_err(|error| error.to_string()),
    );
    step(steps, BootStep::SideServices);

    // K234 (3): a long database outage closes the logins, then moves the players out.
    let (outage_tx, outage) = watch::channel(OutagePhase::Open);
    tokio::spawn(watch_outage(
        persist.clone(),
        cfg.outage.unwrap_or_default(),
        gm,
        outage_tx,
        stopped(stop_rx.clone()),
    ));

    // K308 (6): the support tickets, written by the players beside the shop and answered by the GMs in the
    // content editor; both are web requests, so they reach the database directly (K171).
    let support_tickets: Arc<dyn ro_login::support::TicketStore> =
        Arc::new(ro_db::support_ticket::PgSupportTickets::new(pool.clone()));
    // Phase 4 Task 28: the web shop on the login listener, for its host, once its folder is set.
    let login = if cfg.web_shop_dir.as_os_str().is_empty() {
        tracing::warn!(
            target: subsystem::BOOT,
            "the web shop is off: web_shop_dir names no folder (docs/phase-4/web-shop.md section 3)"
        );
        login
    } else {
        let shop_bridge = crate::web_shop::ShopBridge::new(
            Arc::new(world.clone()),
            Arc::clone(&characters),
            Arc::clone(&cash_shop),
            content.snapshot(),
            shop_key,
            Arc::clone(&clock),
        );
        let shop = ro_login::webshop::ShopState::new(
            cfg.web_shop_host.clone(),
            Arc::new(shop_bridge),
            content.snapshot(),
            ro_login::webshop::ShopAssets::load(cfg.web_shop_dir.clone()),
            csprng()?,
            Arc::clone(&clock),
        );
        let place = cfg
            .support_ticket_place()
            .map_err(|e| BootError::Config(format!("{e:#}")))?;
        let shop = shop
            .with_limits(&login_config.limits)
            .with_tickets(place, Arc::clone(&support_tickets));
        login.with_shop(Arc::new(shop))
    };
    let state = LoginState::new(
        &login_config,
        LoginDeps {
            accounts: Arc::new(PgAccountRepo::new(pool.clone())),
            characters,
            settings: Arc::new(PgServerSettings::new(pool.clone())),
            gateway: Arc::new(
                LoginGateway::new(world.clone(), announced)
                    .closed_by(outage.clone())
                    .with_history(PgAccountEvents::new(pool.clone()), Arc::clone(&clock)),
            ),
            passwords: PasswordHasher::new(password_permits()),
            content,
            clock: Arc::clone(&clock),
            rng: login_rng,
        },
    )
    .map_err(login_error)?;
    // Phase 8 Task 12. The warnings run without the panel too: a reset may have been asked for before
    // the panel was switched off.
    let warnings = ResetWarnings::new(
        world.clone(),
        PgAccountPanel::new(pool.clone()),
        gm_notices.clone(),
        Arc::clone(&clock),
    );
    let (reset_asked, asked) = tokio::sync::mpsc::channel(ASKED_QUEUE);
    tokio::spawn(tell_of_resets(warnings, asked, stopped(stop_rx.clone())));
    if let Some((listener, origin)) = panel {
        let (registration, mail) =
            crate::account_panel::registration_and_mail(cfg, Arc::clone(&clock))?;
        let bridge = PanelBridge::new(
            pool,
            world.clone(),
            (seal_desk, seal_changes),
            reset_asked,
            clock,
        );
        let panel = PanelState::new(PanelDeps {
            login: state.clone(),
            gateway: Arc::new(bridge),
            passwords: PasswordHasher::new(PANEL_PERMITS),
            rng: panel_rng,
            origin,
            registration,
            mail,
        });
        // Not a task the game needs: without it the players play on.
        tokio::spawn(listener.serve(Arc::new(panel), stopped(stop_rx.clone())));
    }
    if let Some((listener, origin)) = editor {
        let editor = EditorState::new(EditorDeps {
            login: state.clone(),
            gateway: Arc::new(EditorBridge::new(content_desk, Some(gm_audit.clone()))),
            passwords: PasswordHasher::new(PANEL_PERMITS),
            rng: editor_rng,
            origin,
        })
        .with_tickets(support_tickets);
        // As the panel: the players play on without it.
        tokio::spawn(listener.serve_editor(Arc::new(editor), stopped(stop_rx.clone())));
    }
    let login_task = WatchedTask::new(
        GameTask::Login,
        tokio::spawn(login.serve(state, stopped(stop_rx))),
    );
    step(steps, BootStep::Login);

    Ok(Game {
        world,
        world_task: WatchedTask::new(GameTask::World, spawned.task),
        writer_task: WatchedTask::new(GameTask::PersistenceWriter, writer_task),
        persist,
        instances,
        rooms,
        events: event_commands,
        rooms_task,
        endpoint_tasks,
        services,
        social_task,
        login_task,
        stop_accepting,
        admin,
        addrs,
        outage,
        drain_deadline: Duration::from_secs(cfg.persistence.drain_deadline_s.get()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_util::ZoneId;

    /// Fix round 1 (item 3): a global notice is addressed to every verified clan socket, a scoped
    /// one to its players' characters.
    #[test]
    fn a_global_gm_notice_is_addressed_to_everyone() {
        let notice = |to| {
            social_notice(ro_game::gm::GmNotice {
                to,
                text: "t".to_owned(),
                top: true,
            })
            .to
        };
        assert_eq!(
            notice(ro_game::gm::GmNoticeScope::Everyone),
            ro_social::NoticeScope::Everyone
        );
        assert_eq!(
            notice(ro_game::gm::GmNoticeScope::Characters(vec![CharacterId(7)])),
            ro_social::NoticeScope::Characters(vec![7])
        );
    }

    /// Records what [`forward_presence`] hands on (`None`: a resync).
    #[derive(Clone, Default)]
    struct Recorder(Arc<std::sync::Mutex<Vec<Option<ro_social::PresenceUpdate>>>>);

    impl PresenceTarget for Recorder {
        fn update(
            &self,
            update: ro_social::PresenceUpdate,
        ) -> impl std::future::Future<Output = ()> + Send {
            let this = self.clone();
            async move { this.0.lock().unwrap().push(Some(update)) }
        }

        fn resync(&self) -> impl std::future::Future<Output = ()> + Send {
            let this = self.clone();
            async move { this.0.lock().unwrap().push(None) }
        }
    }

    /// Phase 2 Task 30 (review M-7): the forwarder maps World's updates to the chat task's form
    /// (the admission's address canonical), asks for a resync when it fell behind, and ends when
    /// World is gone or at `stop`.
    #[tokio::test]
    async fn forward_presence_maps_updates_and_resyncs_after_a_lag() {
        let (tx, rx) = broadcast::channel(2);
        let left = |c: i64| PresenceUpdate {
            character: CharacterId(c),
            presence: Presence::Offline,
        };
        let mapped = std::net::Ipv4Addr::LOCALHOST.to_ipv6_mapped();
        let online = PresenceUpdate {
            character: CharacterId(4),
            presence: Presence::Online {
                channel: ChannelKey::new(ZoneId(7000), ChannelNo::new(2).unwrap()),
                zone_number: ZoneId(7001),
                instance: InstanceId(5),
                peer: Some(std::net::IpAddr::V6(mapped)),
            },
        };
        // Capacity 2: the first two are lost before the forwarder reads.
        for update in [left(1), left(2), left(3), online] {
            tx.send(update).unwrap();
        }
        drop(tx);
        let recorder = Recorder::default();
        forward_presence(rx, recorder.clone(), std::future::pending()).await;
        assert_eq!(
            *recorder.0.lock().unwrap(),
            [
                None,
                Some(ro_social::PresenceUpdate {
                    character: 3,
                    presence: ro_social::Presence::Offline,
                }),
                Some(ro_social::PresenceUpdate {
                    character: 4,
                    presence: ro_social::Presence::Online {
                        zone_number: 7001,
                        instance: 5,
                        peer: Some(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)),
                    },
                }),
            ]
        );
        // `stop` ends it while World still runs.
        let (_world, rx) = broadcast::channel::<PresenceUpdate>(2);
        let stopped = tokio::time::timeout(
            Duration::from_secs(5),
            forward_presence(rx, Recorder::default(), std::future::ready(())),
        )
        .await;
        assert!(stopped.is_ok(), "the forwarder did not stop");
    }

    #[test]
    fn service_urls_have_the_announced_form() {
        assert_eq!(
            service_url(facts::SOCKETIO_CHAT_HOST, 8443),
            "https://chat.riseonlineworld.com:8443/"
        );
    }

    #[test]
    fn world_errors_map_to_the_gateway_refusals() {
        use ro_game::world::CredentialKind;
        assert_eq!(
            gateway_error(WorldError::CredentialRejected {
                kind: CredentialKind::SessionKey
            }),
            GatewayError::SessionRejected
        );
        assert_eq!(
            gateway_error(WorldError::CharacterNotOwned(CharacterId(1))),
            GatewayError::CharacterNotOwned
        );
        assert_eq!(
            gateway_error(WorldError::ZoneNotServed { zone: ZoneId(1) }),
            GatewayError::ZoneNotServed
        );
        assert_eq!(
            gateway_error(WorldError::ChannelsFull { zone: ZoneId(1) }),
            GatewayError::ChannelsFull
        );
        assert_eq!(gateway_error(WorldError::Closed), GatewayError::Unavailable);
    }
}
