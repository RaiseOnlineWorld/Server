//! What the start of the game is made of (P9-411: moved from `wiring.rs`): the generators, the session deps,
//! the bound addresses, the running [`Game`], the planned instances and channel rows, and the boot's errors.

use super::*;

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
pub(super) async fn event_zone(pool: &PgPool) -> Result<EventZone, BootError> {
    let stored = PgServerSettings::new(pool.clone())
        .get(EVENT_TIME_ZONE)
        .await?;
    EventZone::parse(stored.as_deref().unwrap_or(TURKISH_TIME))
        .map_err(|error| BootError::Config(error.to_string()))
}

/// When a season of the battle points ends: with the month of the action points ([`PointCalendar`]), whose
/// first day is the setting `SeasonResetDayOfMonth` (P9-442) in the server's zone.
pub(super) fn season_rule(
    zone: EventZone,
    mechanics: &ro_content::MechanicSettings,
    server_zone: ServerZone,
) -> Result<SeasonRule, BootError> {
    let calendar = PointCalendar::from_mechanics(mechanics, server_zone);
    u8::try_from(calendar.reset_day_of_month)
        .ok()
        .and_then(|day| SeasonRule::new(day, calendar.reset_minute_utc, zone))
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
        // A zone of rooms only: its row names the endpoint of its rooms ([`crate::rooms`]) and no channel is opened. A
        // zone whose rooms load another level keeps its channels (K399 (1): Narungard and the castle war).
        let rooms = room_only_zones(content);
        check_lone_channels(network, |zone| rooms.contains(&zone)).map_err(BootError::Config)?;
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
pub(super) fn listen_error(service: String, addr: SocketAddr, source: std::io::Error) -> BootError {
    BootError::Listen {
        service,
        addr,
        source,
    }
}

pub(super) fn endpoint_error(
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

pub(super) fn login_error(error: LoginError) -> BootError {
    match error {
        LoginError::Bind { addr, source } => listen_error("login API".to_owned(), addr, source),
        other => BootError::Login(other),
    }
}

pub(super) fn social_error(error: SocialError) -> BootError {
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
pub(super) fn bound(
    service: impl FnOnce() -> String,
    configured: SocketAddr,
    addr: std::io::Result<SocketAddr>,
) -> Result<SocketAddr, BootError> {
    addr.map_err(|source| listen_error(service(), configured, source))
}

/// Logs one boot step (K95) and records it.
pub(super) fn step(steps: &mut Vec<BootStep>, done: BootStep) {
    tracing::info!(target: subsystem::BOOT, step = done.as_str(), "{}", done.message());
    steps.push(done);
}

/// Item protection passwords checked at once (Phase 4 Task 11c): each takes 19 MiB and one core for tens
/// of milliseconds, and a player has one at a time.
pub(super) const SEAL_PERMITS: usize = 2;

/// Password checks of the account web panel at once (Phase 8 Task 12, guessed): its own two permits keep a
/// crowd there away from the logins' hashing.
pub(super) const PANEL_PERMITS: usize = 2;

/// Hashes at once: one per available CPU (Argon2id takes 19 MiB and one core each).
pub(super) fn password_permits() -> usize {
    std::thread::available_parallelism().map_or(1, NonZeroUsize::get)
}

/// Asks every instance that was started to stop (a boot that fails after starting instances).
pub(super) fn stop_instances(instances: &[InstanceHandle]) {
    for instance in instances {
        // A full or closed queue: the instance is busy or gone; the process is ending anyway.
        let _ = instance.tx.try_send(InstanceInput::Shutdown);
    }
}

/// The key of `game.server_settings` for the zone of the event calendar.
pub(super) const EVENT_TIME_ZONE: &str = "event_time_zone";
/// Turkish time, UTC+3 without summer time; the sign of these names is turned round.
pub(super) const TURKISH_TIME: &str = "Etc/GMT-3";
