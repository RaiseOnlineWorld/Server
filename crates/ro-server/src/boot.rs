//! The boot flow: logging, zlib self-check, database, schema, build compatibility, the game-server
//! rows (K116: every address and port), content, then the game in the order of [`crate::wiring`]
//! (persistence, World, listeners, admin API, instances, zone endpoints, side services, login API
//! last), and the one shutdown path ([`crate::shutdown`]; spec 11.4, 18.4, R-ARCH-9, R-ARCH-10).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use ipnet::IpNet;
use metrics_exporter_prometheus::PrometheusHandle;
use ro_admin::{AdminConfig, AdminError, AdminEvent, LogTail};
use ro_content::{Content, ContentError};
use ro_db::{DbError, PgGameServerRepo, PgPool, PoolSettings, SchemaStatus};
use ro_game::world::{WorldError, WorldHandle};
use ro_game::zone::EndpointError;
use ro_game::zone::world_actors::ZoneSetupError;
use ro_login::LoginError;
use ro_social::SocialError;
use ro_zlib::ZlibError;
use tokio::sync::{broadcast, watch};

use crate::config::{Config, Mode};
use crate::logging::ring::LogRing;
use crate::logging::{Logging, init_logging, subsystem};
use crate::maintenance::{ServerState, StateCell, hold_closed};
use crate::monitor::Monitor;
use crate::network::{Network, build_network};
use crate::outage::OutagePhase;
use crate::shutdown::{
    ADMIN_STOP_LIMIT, POOL_CLOSE_LIMIT, ShutdownLatch, ShutdownReport, StopCause, stop_game,
};
use crate::tasks::{GameTask, first_end};
use crate::wiring::{AdminInputs, BoundAddrs, Game, start_game};

/// Capacity of the admin event channel.
const EVENT_CAPACITY: usize = 256;

/// Why the server refused to boot.
#[derive(Debug, thiserror::Error)]
pub enum BootError {
    /// `config.client_build`, the catalog build and the imported content build are not all equal,
    /// or (`db: None`, production) the content has not been imported.
    #[error(
        "client build mismatch: config {config}, catalog {catalog}, database {}",
        db.as_deref().unwrap_or("<no content.build_info row>")
    )]
    BuildMismatch {
        /// `client_build` of the configuration.
        config: String,
        /// Build the code was generated for (`ro_protocol::CLIENT_BUILD`).
        catalog: String,
        /// `content.build_info.client_build`, `None` if there is no row.
        db: Option<String>,
    },
    /// Production mode, and tables hold no import of the build made from the snapshot and mapping
    /// this binary was built with ([`ro_db::stale_imports`]): the import never ran to its end, it
    /// read other files, or a migration asks for a new one.
    #[error(
        "{} table(s) hold no import of build {build} from the snapshot and mapping of this release (never imported, imported from other files, or a migration asks for a new one): run `ro-import import --build {build}` before the start: {}",
        tables.len(),
        tables.join(", ")
    )]
    StaleImport {
        /// The build of the configuration.
        build: String,
        /// The tables, with their schema.
        tables: Vec<&'static str>,
    },
    /// Production mode and the database is not at the schema version of this binary.
    #[error(
        "database schema is not up to date (status {0:?}); run a development boot or migrate first"
    )]
    SchemaBehind(SchemaStatus),
    /// The zlib self-check failed.
    #[error("zlib self-check failed: {0}")]
    Zlib(#[from] ZlibError),
    /// The event scripts could not be loaded: a broken file, or an event that is not registered exactly once
    /// (`docs/tools/event-scripts.md`).
    #[error("event scripts: {0}")]
    EventScripts(ro_script::ScriptError),
    /// Database access failed.
    #[error(transparent)]
    Db(#[from] DbError),
    /// The admin API could not start.
    #[error(transparent)]
    Admin(#[from] AdminError),
    /// Logging could not be set up.
    #[error("logging setup failed: {0}")]
    Logging(String),
    /// `admin.allowed_cidrs` holds an entry that is not a CIDR.
    #[error("invalid admin.allowed_cidrs entry {0:?}")]
    InvalidCidr(String),
    /// The global metrics recorder could not be installed.
    #[error("metrics recorder setup failed: {0}")]
    Metrics(String),
    /// The OS signal handlers could not be installed.
    #[error("cannot read the shutdown signal handlers: {0}")]
    Signal(std::io::Error),
    /// The configuration breaks a rule ([`Config::validate`]).
    #[error("invalid config: {0}")]
    Config(String),
    /// The game server the config's `server_id` selects has no row, or its rows break a rule of
    /// [`crate::network::validate_network`] (K116).
    #[error("{0}")]
    GameServer(String),
    /// The content could not be loaded.
    #[error(transparent)]
    Content(#[from] ContentError),
    /// A socket could not be bound. Names the service and the port; a taken port (`EADDRINUSE`)
    /// usually means another server, such as the Node prototype, still runs (K38).
    #[error("{service} cannot listen on {addr}: {}", listen_reason(*.addr, .source))]
    Listen {
        /// The service the socket belongs to.
        service: String,
        /// The configured address.
        addr: SocketAddr,
        /// The operating system's error.
        source: std::io::Error,
    },
    /// The login API could not start (TLS files, `dev_bind`).
    #[error(transparent)]
    Login(LoginError),
    /// The side services could not start (TLS files, ports).
    #[error(transparent)]
    Social(SocialError),
    /// A zone endpoint could not start.
    #[error(transparent)]
    Endpoint(EndpointError),
    /// An instance's world replication could not be set up from the content.
    #[error("zone setup: {0}")]
    ZoneSetup(#[from] ZoneSetupError),
    /// The quest scripts could not be loaded: a broken file, or a quest that is not registered exactly once
    /// (`docs/tools/scripts.md`).
    #[error("quest scripts: {0}")]
    QuestScripts(#[from] ro_script::ScriptError),
    /// World refused a request of the boot.
    #[error("world: {0}")]
    World(WorldError),
    /// The operating system's random generator failed.
    #[error("cannot seed a random generator from the operating system: {0}")]
    Rng(String),
    /// Production mode, and levels that players land in (a zone loads them and they hold town, revive
    /// or gate arrival points) have no ground grid loaded: every town return, gate, revive and teleport
    /// there would keep its point's height (K306, P9-311).
    #[error(
        "{} level(s) that players land in have no ground grid in <zones_dir>/<client_build>/ (a missing or refused grid, a wrong zones_dir or a manifest of another build): {}",
        levels.len(),
        levels.join(", ")
    )]
    GroundMissing {
        /// The level paths.
        levels: Vec<String>,
    },
}

/// The reason part of [`BootError::Listen`]: a taken port says so in words and names it.
fn listen_reason(addr: SocketAddr, source: &std::io::Error) -> String {
    if source.kind() == std::io::ErrorKind::AddrInUse {
        format!(
            "port {} is already in use (EADDRINUSE); is another server (the Node prototype) running?",
            addr.port()
        )
    } else {
        source.to_string()
    }
}

/// The steps of the boot after the database checks, in order (K95: each is a `boot:` line).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootStep {
    /// The game-server rows are loaded and checked (K116).
    GameServer,
    /// The content is loaded.
    Content,
    /// The quest scripts are loaded and fit the content.
    QuestScripts,
    /// The persistence writer runs.
    Persistence,
    /// World runs.
    World,
    /// Every listener is bound (nothing served yet).
    Listeners,
    /// The admin API serves.
    Admin,
    /// The instances run and are registered with World.
    Instances,
    /// The zone endpoints serve.
    ZoneEndpoints,
    /// The side services serve.
    SideServices,
    /// The login API serves: logins are accepted from now on.
    Login,
}

impl BootStep {
    /// The step's name in the `step` field.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GameServer => "game_server",
            Self::Content => "content",
            Self::QuestScripts => "quest_scripts",
            Self::Persistence => "persistence",
            Self::World => "world",
            Self::Listeners => "listeners",
            Self::Admin => "admin",
            Self::Instances => "instances",
            Self::ZoneEndpoints => "zone_endpoints",
            Self::SideServices => "side_services",
            Self::Login => "login",
        }
    }

    /// The step's log message.
    pub const fn message(self) -> &'static str {
        match self {
            Self::GameServer => "game server loaded",
            Self::Content => "content loaded",
            Self::QuestScripts => "quest scripts loaded",
            Self::Persistence => "persistence writer started",
            Self::World => "world started",
            Self::Listeners => "every listener bound",
            Self::Admin => "admin API listening",
            Self::Instances => "instances running",
            Self::ZoneEndpoints => "zone endpoints serving",
            Self::SideServices => "side services serving",
            Self::Login => "login API serving",
        }
    }
}

/// The stamps `build.rs` wrote: `<build>=<stamp>` per committed snapshot manifest, by `;`.
const CONTENT_STAMPS: &str = env!("RO_CONTENT_STAMPS");

/// The stamp of the snapshot and mapping this binary was built with, for the build it serves
/// ([`ro_db::content_stamp`]); empty when the source tree held no manifest of that build, which no
/// import matches.
pub fn content_source() -> &'static str {
    CONTENT_STAMPS
        .split(';')
        .filter_map(|entry| entry.split_once('='))
        .find(|(build, _)| *build == ro_protocol::CLIENT_BUILD)
        .map_or("", |(_, stamp)| stamp)
}

/// Where the boot takes the content from.
pub enum ContentSource {
    /// `ro_content::load_content` from the database (production).
    Database,
    /// Content built in memory (tests; its build must equal `client_build`).
    Given(Box<Content>),
}

/// The database pools. Together they stay below PostgreSQL's connection limit
/// (`ro_db::PoolSettings::for_writer`).
#[derive(Debug, Clone)]
pub(crate) struct Pools {
    /// World, the login API, the web shop, the admin API and the boot.
    pub main: PgPool,
    /// The persistence writer alone.
    pub writer: PgPool,
}

/// A booted server. [`Running::run`] waits for the shutdown request and runs the shutdown.
pub struct Running {
    pools: Pools,
    events: broadcast::Sender<AdminEvent>,
    logging: Option<Logging>,
    latch: ShutdownLatch,
    game: Game,
    steps: Vec<BootStep>,
    monitor: Monitor,
}

impl Running {
    /// Address the admin API listens on.
    pub fn admin_addr(&self) -> SocketAddr {
        self.game.admin.local_addr()
    }

    /// The database pool of everything but the persistence writer.
    pub fn pool(&self) -> &PgPool {
        &self.pools.main
    }

    /// The database pool of the persistence writer.
    pub fn writer_pool(&self) -> &PgPool {
        &self.pools.writer
    }

    /// Admin event channel (kept alive for the process lifetime).
    pub fn events(&self) -> &broadcast::Sender<AdminEvent> {
        &self.events
    }

    /// The shutdown request of this server: the signal handlers and the admin command use it.
    pub fn latch(&self) -> &ShutdownLatch {
        &self.latch
    }

    /// The addresses the game listens on.
    pub fn addrs(&self) -> &BoundAddrs {
        &self.game.addrs
    }

    /// World.
    pub fn world(&self) -> &WorldHandle {
        &self.game.world
    }

    /// What a database outage has closed so far (K234 (3), [`crate::outage`]).
    pub fn outage(&self) -> watch::Receiver<OutagePhase> {
        self.game.outage.clone()
    }

    /// The rooms of events and dungeons (Phase 7 Task 4a).
    pub fn rooms(&self) -> &Arc<ro_game::world::event::RoomKeeper> {
        &self.game.rooms
    }

    /// The boot steps after the database checks, in the order they ran.
    pub fn boot_steps(&self) -> &[BootStep] {
        &self.steps
    }

    /// Cancels the first `task`, as if it had ended by itself (the tests of [`crate::tasks`]).
    #[doc(hidden)]
    pub fn abort_task(&self, task: GameTask) {
        if let Some(found) = self
            .game
            .watched_tasks()
            .iter()
            .find(|watched| watched.kind() == task)
        {
            found.abort();
        }
    }

    /// Waits for the first shutdown request ([`Running::latch`]), or for the end of a task the
    /// server cannot run without ([`crate::tasks`]), and runs the shutdown.
    pub async fn run(self) -> ShutdownReport {
        self.run_until(std::future::pending()).await
    }

    /// Like [`Running::run`], but `stop` completing is a shutdown request too (tests, embedding).
    pub async fn run_until(self, stop: impl Future<Output = ()>) -> ShutdownReport {
        let latch = self.latch.clone();
        let task_ended = first_end(self.game.watched_tasks());
        tokio::select! {
            biased;
            _ = latch.wait() => {}
            () = stop => {
                latch.request(StopCause::Requested);
            }
            (task, _) = task_ended => {
                // The shutdown logs it, with every other task that has ended by then.
                latch.request(StopCause::TaskEnded(task));
            }
        }
        let cause = latch.requested().unwrap_or(StopCause::Requested);
        self.shutdown(cause).await
    }

    /// The shutdown sequence ([`crate::shutdown`]): stop accepting, stop the instances, drain the
    /// persistence queue, stop World, the admin API last, close the database pools, flush the log.
    /// Every step is logged under `shutdown:` (K95, R-LOG-6). Consumes the server, so it runs once.
    pub async fn shutdown(self, cause: StopCause) -> ShutdownReport {
        tracing::info!(target: subsystem::SHUTDOWN, cause = cause.as_str(), "shutdown requested");
        let Self {
            pools,
            logging,
            game,
            monitor,
            ..
        } = self;
        let stopped = stop_game(game).await;
        tracing::info!(target: subsystem::SHUTDOWN, "stopping the admin API");
        if let Err(e) = stopped.admin.shutdown(ADMIN_STOP_LIMIT).await {
            tracing::error!(target: subsystem::SHUTDOWN, error = %e, "admin shutdown");
        }
        drop(monitor);
        tracing::info!(target: subsystem::SHUTDOWN, "closing the database pool");
        close_pools(&pools).await;
        tracing::info!(target: subsystem::SHUTDOWN, "shutdown complete");
        drop(logging); // flushes the background log writer
        ShutdownReport {
            cause,
            instances_stopped: stopped.instances_stopped,
            instances: stopped.instances,
            unsaved_characters: stopped.unsaved_characters,
        }
    }
}

/// Closes both pools within one [`POOL_CLOSE_LIMIT`]: closing waits for every connection, and one held
/// by a query against a database that stopped answering would hold the shutdown for ever.
async fn close_pools(pools: &Pools) {
    let closed = async { tokio::join!(pools.main.close(), pools.writer.close()) };
    if tokio::time::timeout(POOL_CLOSE_LIMIT, closed)
        .await
        .is_err()
    {
        tracing::error!(
            target: subsystem::SHUTDOWN,
            limit_s = POOL_CLOSE_LIMIT.as_secs(),
            "database pool did not close in time; connections still in use are left behind"
        );
    }
}

/// The log ring of this process's subscriber (`GET /logs/tail`), `None` before the first boot or
/// with `log.ring_lines = 0`.
pub fn log_ring() -> Option<Arc<LogRing>> {
    LOG_RING.get().and_then(Clone::clone)
}

/// Whether this process already installed its global subscriber (one per process).
static LOGGING_INSTALLED: AtomicBool = AtomicBool::new(false);
/// The process-wide Prometheus handle (the recorder is global too).
static METRICS: Mutex<Option<PrometheusHandle>> = Mutex::new(None);
/// The log ring of the installed subscriber, set once by the first boot of the process.
static LOG_RING: OnceLock<Option<Arc<LogRing>>> = OnceLock::new();

fn setup_logging(cfg: &Config) -> Result<Option<Logging>, BootError> {
    if LOGGING_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(None); // a second boot in one process (tests) reuses the subscriber
    }
    match init_logging(&cfg.log) {
        Ok(logging) => {
            // Only the first successful install gets here, so the cell is still empty.
            let _ = LOG_RING.set(logging.ring());
            Ok(Some(logging))
        }
        Err(e) => {
            LOGGING_INSTALLED.store(false, Ordering::SeqCst);
            Err(BootError::Logging(format!("{e:#}")))
        }
    }
}

fn metrics_handle() -> Result<PrometheusHandle, BootError> {
    let mut slot = METRICS
        .lock()
        .map_err(|_| BootError::Metrics("metrics lock poisoned".to_owned()))?;
    if let Some(handle) = slot.as_ref() {
        return Ok(handle.clone());
    }
    let handle = crate::monitor::recorder()
        .and_then(|recorder| recorder.install_recorder())
        .map_err(|e| BootError::Metrics(e.to_string()))?;
    *slot = Some(handle.clone());
    Ok(handle)
}

fn admin_config(cfg: &Config) -> Result<AdminConfig, BootError> {
    let allowed_cidrs = cfg
        .admin
        .allowed_cidrs
        .iter()
        .map(|c| {
            c.parse::<IpNet>()
                .map_err(|_| BootError::InvalidCidr(c.clone()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(AdminConfig {
        bind: cfg.admin.bind,
        token: cfg.admin.token.as_ref().map(|t| t.expose().to_owned()),
        allowed_cidrs,
        loopback_without_token: cfg.admin.loopback_without_token,
    })
}

/// Pure build compatibility rule (spec 18.4). `db: None` is a warning in development and an
/// error in production.
fn check_build(config: &str, catalog: &str, db: Option<&str>, mode: Mode) -> Result<(), BootError> {
    let ok = match db {
        Some(db) => config == catalog && catalog == db,
        None if config == catalog && mode == Mode::Development => {
            tracing::warn!("content.build_info has no row: content not imported yet");
            true
        }
        None => false,
    };
    if ok {
        Ok(())
    } else {
        Err(BootError::BuildMismatch {
            config: config.to_owned(),
            catalog: catalog.to_owned(),
            db: db.map(str::to_owned),
        })
    }
}

/// Boots the server with the content of the database ([`boot_with`]).
///
/// # Errors
/// [`BootError`] of the first step that failed.
pub async fn boot(cfg: Config) -> Result<Running, BootError> {
    boot_with(cfg, ContentSource::Database).await
}

/// Boots the server in the order of the spec: configuration check, logging, zlib self-check,
/// database, schema, build compatibility, content, then the game ([`crate::wiring`]). With
/// `maintenance` it stops before the game, closed to players, until it is opened
/// ([`crate::maintenance`]).
///
/// A boot error after logging is up is logged (`boot: boot failed`) before the log is flushed,
/// so it reaches the log file too (R-LOG-7).
///
/// # Errors
/// [`BootError`] of the first step that failed; what was started is stopped again.
pub async fn boot_with(cfg: Config, content: ContentSource) -> Result<Running, BootError> {
    let logging = setup_logging(&cfg)?;
    match connect_and_start(&cfg, content).await {
        Ok(started) => {
            tracing::info!(addr = %started.game.admin.local_addr(), client_build = %cfg.client_build, mode = cfg.mode.as_str(), "boot complete");
            Ok(Running {
                pools: started.pools,
                events: started.events,
                logging,
                latch: started.latch,
                game: started.game,
                steps: started.steps,
                monitor: started.monitor,
            })
        }
        Err(e) => {
            tracing::error!(target: subsystem::BOOT, error = %e, "boot failed");
            drop(logging); // flushes the background log writer
            Err(e)
        }
    }
}

/// What [`connect_and_start`] started.
struct Started {
    pools: Pools,
    events: broadcast::Sender<AdminEvent>,
    latch: ShutdownLatch,
    game: Game,
    steps: Vec<BootStep>,
    monitor: Monitor,
}

/// Configuration check, zlib self-check, database connection, then [`start`]; closes the pool when
/// `start` fails.
async fn connect_and_start(cfg: &Config, content: ContentSource) -> Result<Started, BootError> {
    cfg.validate()
        .map_err(|e| BootError::Config(format!("{e:#}")))?;
    ro_zlib::self_check()?;
    let url = cfg.db.url.expose();
    let pools = Pools {
        main: ro_db::connect_with(url, &PoolSettings::for_server()).await?,
        writer: ro_db::connect_with(url, &PoolSettings::for_writer()).await?,
    };
    match start(cfg, pools.clone(), content).await {
        Ok(started) => Ok(started),
        Err(e) => {
            close_pools(&pools).await;
            Err(e)
        }
    }
}

/// The rows of the game server `cfg.server_id` selects, checked and turned into what the process
/// binds (K116), and the server list of `/servers`.
pub(crate) async fn load_network(cfg: &Config, pool: &PgPool) -> Result<Network, BootError> {
    let repo = PgGameServerRepo::new(pool.clone());
    let Some(rows) = repo.network(cfg.server_id).await? else {
        return Err(BootError::GameServer(format!(
            "config server_id {} has no row in game.game_server (K116): in development run `ro-import import`, which seeds the development row into an empty table; otherwise insert the rows (docs/phase-2/two-pc-setup.md)",
            cfg.server_id
        )));
    };
    let servers = repo.servers().await?;
    let limits = cfg.zone_endpoint_limits.unwrap_or_default();
    let mut network = build_network(
        &rows,
        &servers,
        cfg.mode,
        cfg.social.max_connections,
        &limits,
    )
    .map_err(|e| BootError::GameServer(e.to_string()))?;
    network
        .limit_addresses(&cfg.limits.clone().unwrap_or_default())
        .map_err(|e| BootError::Config(format!("{e:#}")))?;
    network.social.chat_salt = cfg.chat.salt();
    if network.social.chat_salt.is_none() {
        tracing::info!(
            target: subsystem::BOOT,
            "the hash of the auction socket's pazarItems is not checked: RO_CHAT_SALT is not set (K417)"
        );
    }
    tracing::info!(
        target: subsystem::BOOT,
        step = BootStep::GameServer.as_str(),
        game_server_id = rows.server.id,
        name = %rows.server.name,
        listeners = rows.listeners.iter().filter(|l| l.enabled).count(),
        zone_endpoints = network.zone_endpoints.len(),
        listed = network.listed.len(),
        "{}",
        BootStep::GameServer.message()
    );
    Ok(network)
}

/// Everything after the connection: schema, build check, game-server rows, content, metrics, the
/// game.
async fn start(cfg: &Config, pools: Pools, content: ContentSource) -> Result<Started, BootError> {
    let pool = &pools.main;
    match cfg.mode {
        Mode::Development => ro_db::migrate_all(pool).await?,
        Mode::Production => match ro_db::schema_versions_match(pool).await? {
            SchemaStatus::UpToDate => {}
            other => return Err(BootError::SchemaBehind(other)),
        },
    }
    let db = ro_db::content_build(pool).await?;
    check_build(
        &cfg.client_build.to_string(),
        ro_protocol::CLIENT_BUILD,
        db.as_deref(),
        cfg.mode,
    )?;
    if db.is_some() && matches!(content, ContentSource::Database) {
        check_imports(cfg, pool).await?;
    }
    let network = load_network(cfg, pool).await?;
    let (mut content, from_database) = match content {
        ContentSource::Database => (ro_content::load_content(pool).await?, true),
        ContentSource::Given(content) => (*content, false),
    };
    if content.build != cfg.client_build {
        return Err(BootError::BuildMismatch {
            config: cfg.client_build.to_string(),
            catalog: ro_protocol::CLIENT_BUILD.to_owned(),
            db: Some(content.build.to_string()),
        });
    }
    // Phase 4 Task 4b: the ground grids of the build; a given content (tests) keeps its own. K306,
    // P9-311: every level players land in must have one.
    if from_database {
        content.ground = load_ground(cfg).await;
        check_ground(&content, cfg.mode)?;
    }
    let mut steps = vec![BootStep::GameServer, BootStep::Content];
    tracing::info!(
        target: subsystem::BOOT,
        step = BootStep::Content.as_str(),
        counts = ?content.counts(),
        "{}",
        BootStep::Content.message()
    );
    warn_of_content_gaps(&content);
    crate::content_reload::log_edits(&content);
    // G-P4-05: monsters whose drop table has no slot with a chance never drop (monster_drop_slot.md 2e).
    tracing::info!(
        target: subsystem::BOOT,
        drop_coverage = ?content.drops.coverage(),
        "drop coverage"
    );
    // Task 13b: how the group weights fill the client's 10,000-cell lottery (fpl 5.3); the operator
    // enters the weights, so these are report lines, not errors.
    tracing::info!(
        target: subsystem::BOOT,
        group_report = ?content.drops.group_report().summary(),
        "drop group report"
    );
    let metrics = metrics_handle()?;
    ro_admin::mark_up();
    let monitor = Monitor::start(cfg, &metrics, &pools);
    let (events, _) = broadcast::channel(EVENT_CAPACITY);
    let latch = ShutdownLatch::new();
    let state = StateCell::new(cfg.maintenance);
    let admin = AdminInputs {
        config: admin_config(cfg)?,
        events: events.clone(),
        metrics,
        log_tail: log_ring().map(|ring| ring as Arc<dyn LogTail>),
        state: state.clone(),
    };
    if cfg.maintenance {
        hold_closed(cfg, &network, pool, &content, admin.clone()).await?;
    }
    let game = start_game(cfg, &network, &pools, content, &latch, admin, &mut steps).await?;
    state.set(ServerState::Open);
    Ok(Started {
        pools,
        events,
        latch,
        game,
        steps,
        monitor,
    })
}

/// Every imported table holds an import of the configured build: a migration that made an import
/// incomplete says so by its mark ([`ro_db::stale_imports`]). Production refuses, since players would
/// meet empty systems and keep items made from default values; development warns and goes on.
async fn check_imports(cfg: &Config, pool: &PgPool) -> Result<(), BootError> {
    let build = cfg.client_build.to_string();
    let tables = ro_db::stale_imports(pool, &build, content_source()).await?;
    if tables.is_empty() {
        return Ok(());
    }
    let stale = BootError::StaleImport { build, tables };
    if cfg.mode == Mode::Production {
        return Err(stale);
    }
    tracing::warn!(
        target: subsystem::BOOT,
        "the content is incomplete, systems will be missing or wrong: {stale}"
    );
    Ok(())
}

/// Logs what loaded but cannot work: useless single rows.
fn warn_of_content_gaps(content: &Content) {
    /// Rows of a table named in the line.
    const NAMED: usize = 10;
    for gap in content.gaps() {
        tracing::warn!(
            target: subsystem::BOOT,
            table = gap.table,
            rows = gap.rows.len(),
            first = ?gap.rows.iter().take(NAMED).collect::<Vec<_>>(),
            "content rows without use: {}",
            gap.problem
        );
    }
}

/// The levels players land in must have ground (K306, P9-311): a level a zone loads that holds start
/// points (town, revive or gate arrival points) without a loaded grid would keep every server-chosen
/// player position there at its point's height. Production refuses to boot, naming the levels;
/// development logs them at `error` and goes on, as it does with an incomplete import
/// ([`check_imports`]): a development machine may run a build whose grids were not exported yet.
fn check_ground(content: &Content, mode: Mode) -> Result<(), BootError> {
    let missing = content.ground.player_levels_without_ground(&content.zones);
    if missing.is_empty() {
        return Ok(());
    }
    for level in &missing {
        tracing::error!(
            target: subsystem::BOOT,
            level = %level.level,
            points = level.points,
            "level without ground: players land there at their points' height (K306)"
        );
    }
    let missing = BootError::GroundMissing {
        levels: missing.into_iter().map(|level| level.level).collect(),
    };
    if mode == Mode::Production {
        return Err(missing);
    }
    tracing::error!(target: subsystem::BOOT, "development goes on: {missing}");
    Ok(())
}

/// The ground grids of `<zones_dir>/<client_build>/` (Phase 4 Task 4b), read off the async
/// runtime's threads. Without them (no folder, a manifest of another build) no level has ground
/// data: every NPC and every player position the server chooses keeps its height. The load only
/// warns; [`check_ground`] then refuses a production boot when a level players land in has none
/// (K306, P9-311).
async fn load_ground(cfg: &Config) -> ro_content::GroundGrids {
    let dir = cfg.zones_dir.join(cfg.client_build.as_str());
    let build = cfg.client_build.clone();
    let shown = dir.display().to_string();
    let loaded = tokio::task::spawn_blocking(move || {
        ro_content::GroundGrids::load_dir(&dir, &build).map_err(|e| e.to_string())
    })
    .await;
    match loaded {
        Ok(Ok((grids, report))) => {
            tracing::info!(
                target: subsystem::BOOT,
                dir = %shown,
                levels = report.loaded.len(),
                without_ground = report.without_file.len(),
                refused = report.refused.len(),
                "ground heights loaded"
            );
            for refused in &report.refused {
                tracing::warn!(
                    target: subsystem::BOOT,
                    level = %refused.level,
                    reason = %refused.reason,
                    "ground grid refused: the level's NPCs and players keep their height"
                );
            }
            grids
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: subsystem::BOOT,
                dir = %shown,
                %error,
                "no ground heights: every NPC and player keeps its height"
            );
            ro_content::GroundGrids::new()
        }
        Err(error) => {
            tracing::error!(
                target: subsystem::BOOT,
                dir = %shown,
                %error,
                "the ground height load failed: every NPC and player keeps its height"
            );
            ro_content::GroundGrids::new()
        }
    }
}

/// The navmeshes of `<navmesh_dir>/<client_build>/` (Phase 8 Task 18), every level of its manifest
/// (the rooms of events and dungeons run levels of their own), read off the async runtime's threads.
/// A level without a mesh (none exported, a refused file, no folder, a manifest of another build)
/// accepts every position and its monsters walk straight: the load only warns, also in production,
/// since the players' moves are only observed (K18, Task 18).
pub(crate) async fn load_navmeshes(cfg: &Config) -> ro_content::NavMeshes {
    let dir = cfg.navmesh_dir.join(cfg.client_build.as_str());
    let build = cfg.client_build.clone();
    let shown = dir.display().to_string();
    let loaded = tokio::task::spawn_blocking(move || {
        ro_content::NavMeshes::load_dir(&dir, &build, |_| true).map_err(|e| e.to_string())
    })
    .await;
    match loaded {
        Ok(Ok((meshes, report))) => {
            tracing::info!(
                target: subsystem::BOOT,
                dir = %shown,
                levels = report.loaded.len(),
                without_mesh = report.without_mesh.len(),
                refused = report.refused.len(),
                memory_bytes = report.memory_bytes,
                "navmeshes loaded"
            );
            for refused in &report.refused {
                tracing::warn!(
                    target: subsystem::BOOT,
                    level = %refused.level,
                    reason = %refused.reason,
                    "navmesh refused: the level accepts every position"
                );
            }
            meshes
        }
        Ok(Err(error)) => {
            tracing::warn!(
                target: subsystem::BOOT,
                dir = %shown,
                %error,
                "no navmeshes: every level accepts every position"
            );
            ro_content::NavMeshes::new()
        }
        Err(error) => {
            tracing::error!(
                target: subsystem::BOOT,
                dir = %shown,
                %error,
                "the navmesh load failed: every level accepts every position"
            );
            ro_content::NavMeshes::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P9-311 (K306): a level a zone loads that holds town or arrival points without a loaded ground grid
    /// refuses a production boot, naming the level; development logs it and goes on; with the level's
    /// grid both go on.
    #[test]
    fn a_level_players_land_in_without_ground_refuses_a_production_boot() {
        const BARE: &str = "/Game/Maps/Test/L_Bare";
        let content = ro_content::test_support::ContentBuilder::new(
            ro_util::ClientBuild::new(ro_protocol::CLIENT_BUILD).unwrap(),
        )
        .zone_level(ro_content::ZoneLevel {
            zone_id: ro_util::ZoneId(7000),
            level_path: BARE.to_owned(),
            map_name: None,
            level_selection: ro_content::LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ro_content::ValueStatus::Observed,
        })
        .start_point(ro_content::StartPoint {
            level_path: BARE.to_owned(),
            actor_name: "PlayerTown_Test".to_owned(),
            location_cm: glam::Vec3::ZERO,
            rotation_pitch_deg: 0.0,
            rotation_yaw_deg: 0.0,
            rotation_roll_deg: 0.0,
            town_nation: ro_content::Nation::Karus,
            random_radius_cm: 100.0,
            nation: ro_content::Nation::Karus,
            minimum_level: 1,
            maximum_level: 85,
            level_number: 7000,
            gate_name: String::new(),
            player_level_cap: 0,
        })
        .build()
        .unwrap();
        assert!(check_ground(&content, Mode::Development).is_ok());
        let error = check_ground(&content, Mode::Production).unwrap_err();
        assert!(
            matches!(&error, BootError::GroundMissing { levels } if *levels == [BARE]),
            "{error:?}"
        );
        assert!(error.to_string().contains(BARE), "{error}");
        // Vacuum guard: with the level's grid the production boot goes on.
        let mut grounded = content;
        let spec = ro_content::ground::GridSpec::new(0.0, 0.0, 200.0, 1, 1).unwrap();
        let grid = ro_content::LayeredGrid::from_cells(spec, &[vec![0]]).unwrap();
        grounded.ground.insert(BARE, grid, 35.0).unwrap();
        assert!(check_ground(&grounded, Mode::Production).is_ok());
    }

    #[test]
    fn build_rule() {
        let dev = Mode::Development;
        let prod = Mode::Production;
        assert!(check_build("a", "a", Some("a"), prod).is_ok());
        assert!(check_build("a", "a", None, dev).is_ok());
        assert!(check_build("a", "a", None, prod).is_err());
        assert!(check_build("b", "a", Some("a"), dev).is_err());
        assert!(check_build("a", "a", Some("b"), dev).is_err());
        assert!(check_build("a", "b", Some("a"), dev).is_err());
    }
}
