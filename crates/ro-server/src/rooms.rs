//! Rooms in the server's wiring (Phase 7 Task 4a): which zones are rooms, which endpoint serves them, and
//! the one place that starts instances ([`InstanceFactory`]), channels at the boot and rooms later.
//!
//! A zone of an event that runs in rooms (`content.event_definition.run_mode = 'instance'`) is never
//! opened as a channel. Its rows of `game.game_server_endpoint_zone` say only which endpoint its rooms are
//! reached at; they are operator data like every address and port (R-ARCH-9).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ro_content::Content;
use ro_content::NavMeshes;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::{EventDefinition, RunMode};
use ro_game::broken_pool::desk::PoolDesk;
use ro_game::cash_shop::token::ShopKey;
use ro_game::event::dungeon::port::{DungeonDesk, DungeonInput, DungeonStart};
use ro_game::gm::{GmForward, GmNotice};
use ro_game::instance::{
    ActorIdRange, InstanceClosed, InstanceConfig, InstanceDef, InstanceDeps, InstanceHandle,
    InstanceId, InstanceInput, InstanceLinks, ItemDeps, WorldNotifier, spawn_zone_instance,
};
use ro_game::item::CsprngSerials;
use ro_game::item::service::SealDesk;
use ro_game::nav::NavMeshValidator;
use ro_game::npc::NpcConfig;
use ro_game::persist::PersistHandle;
use ro_game::reward::desk::RewardDesk;
use ro_game::world::event::{RoomPlan, RoomSpawnError, RoomSpawner, SpawnedRoom};
use ro_game::world::{ChannelNo, EndpointId, RoomKey};
use ro_game::zone::TcpSessionDeps;
use ro_game::zone::remote_actors::InterestTuning;
use ro_game::zone::world_actors::ZoneSetup;
use ro_script::ScriptDesk;
use ro_util::{Clock, Gold, ZoneId};
use tokio::sync::mpsc;

use crate::boot::BootError;
use crate::network::Network;
use crate::wiring::csprng;

/// The zones with rooms: those of every event that runs in rooms, switched on or not. Their rooms are reached at the
/// endpoint of the zone's lowest channel row ([`room_endpoints`]).
pub fn room_zones(content: &Content) -> BTreeSet<ZoneId> {
    content
        .events
        .definitions()
        .filter(|event| event.run_mode == RunMode::Instance)
        .filter_map(|event| event.zone)
        .collect()
}

/// The zones whose instances are rooms only, never channels: the [`room_zones`] whose default level a room loads (or
/// that have none). A zone whose rooms all load another level of it keeps its channels on its default level: zone 5000
/// is Narungard, and the castle war's room loads `L_CastleDefenceWar` (K399 (1)).
pub fn room_only_zones(content: &Content) -> BTreeSet<ZoneId> {
    let zones = &content.zones;
    content
        .events
        .definitions()
        .filter(|event| event.run_mode == RunMode::Instance)
        .filter_map(|event| {
            let zone = event.zone?;
            let default = zones
                .default_level(zone)
                .map(|level| level.level_path.as_str());
            let loads_the_default = default.is_none() || event.level_path.as_deref() == default;
            loads_the_default.then_some(zone)
        })
        .collect()
}

/// The endpoint each room zone is reached at: the one that serves its lowest channel row.
pub fn room_endpoints(network: &Network, rooms: &BTreeSet<ZoneId>) -> BTreeMap<ZoneId, EndpointId> {
    let mut endpoints = BTreeMap::new();
    // In zone-then-channel order, so the first row of a zone is its lowest channel.
    for planned in &network.channels {
        if rooms.contains(&planned.zone) {
            endpoints.entry(planned.zone).or_insert(planned.endpoint);
        }
    }
    endpoints
}

/// The channel each room zone's entry tells the client (`ZoneKanalID`): that of the zone's lowest channel row, the row
/// whose endpoint [`room_endpoints`] takes (K349: the snowball room's row is channel 6, as recorded).
pub fn room_channels(network: &Network, rooms: &BTreeSet<ZoneId>) -> BTreeMap<ZoneId, ChannelNo> {
    let mut channels = BTreeMap::new();
    for planned in &network.channels {
        if rooms.contains(&planned.zone)
            && let Some(channel) = ChannelNo::new(planned.channel)
        {
            channels.entry(planned.zone).or_insert(channel);
        }
    }
    channels
}

/// Why an event that is switched on can run nowhere on this server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosedEvent {
    /// Its zone has a provisional number the client does not know (G-P7-05).
    NoWireNumber,
    /// No endpoint of this server serves its zone.
    NoEndpoint,
}

impl ClosedEvent {
    /// The log text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoWireNumber => "its zone has no number the client knows",
            Self::NoEndpoint => {
                "no endpoint of this server serves its zone (docs/tools/game-servers.md)"
            }
        }
    }
}

/// The events that are switched on but can run nowhere here: the boot names them, and every attempt to start one is
/// refused. An event with rooms needs an endpoint for its rooms (`endpoints`, [`room_endpoints`]); one attached to the
/// instances of its zone needs a channel of the zone (`channel_zones`: the zones of the channel rows this server
/// opens). An event without a zone runs everywhere.
pub fn closed_events<'c>(
    content: &'c Content,
    endpoints: &BTreeMap<ZoneId, EndpointId>,
    channel_zones: &BTreeSet<ZoneId>,
) -> Vec<(&'c EventDefinition, ClosedEvent)> {
    content
        .events
        .definitions()
        .filter(|event| event.is_enabled)
        .filter_map(|event| {
            let zone = event.zone?;
            let is_served = match event.run_mode {
                RunMode::Instance => endpoints.contains_key(&zone),
                RunMode::Attach => channel_zones.contains(&zone),
            };
            if zone.0 <= 0 {
                Some((event, ClosedEvent::NoWireNumber))
            } else if is_served {
                None
            } else {
                Some((event, ClosedEvent::NoEndpoint))
            }
        })
        .collect()
}

/// The numbers of the instances started while the server runs, rooms and channels opened by load, after
/// the boot's channels: one counter for both, so that no two instances ever share a number and a channel
/// that opens again gets a new one.
#[derive(Debug)]
pub struct InstanceNumbers(AtomicU32);

impl InstanceNumbers {
    /// The numbers after `last`, the last instance the boot planned.
    pub fn after(last: InstanceId) -> Self {
        Self(AtomicU32::new(last.0))
    }

    /// The next number.
    pub fn next(&self) -> InstanceId {
        InstanceId(self.0.fetch_add(1, Ordering::Relaxed).wrapping_add(1))
    }
}

/// Starts the instances of this server: everything they share.
pub(crate) struct InstanceFactory {
    pub config: InstanceConfig,
    pub clock: Arc<dyn Clock>,
    pub closed: mpsc::Sender<InstanceClosed>,
    pub session: TcpSessionDeps,
    pub persist: PersistHandle,
    pub save_interval: Duration,
    pub gold_carry_cap: Gold,
    pub pending_deadline: Duration,
    pub test_shop_open: bool,
    pub helper_every_channel: bool,
    pub permissive_equip: bool,
    pub seal_desk: SealDesk,
    pub shop_key: ShopKey,
    pub rewards: RewardDesk,
    /// The desk that reads the New Year pool of broken items (K412 (3)).
    pub broken_pool: PoolDesk,
    pub interest: InterestTuning,
    pub gm_forward: mpsc::Sender<GmForward>,
    pub gm_notices: mpsc::Sender<GmNotice>,
    pub npc: NpcConfig,
    pub quest_scripts: Arc<ScriptDesk>,
    /// The quest rules of the settings (`[quest]`, P9-294).
    pub quest: ro_game::quest::rules::QuestSettings,
    /// What a running server connects every instance with (Phase 8).
    pub links: InstanceLinks,
    /// The navmesh of every level that has one (Phase 8 Task 18), read once at the boot; an instance
    /// gets its level's ([`ZoneSetup::level_path`]), a level without one accepts every position.
    pub navmeshes: Arc<NavMeshes>,
}

impl InstanceFactory {
    /// Starts instance `id` of `def` in the world `setup`.
    ///
    /// # Errors
    /// [`BootError::ZoneSetup`], [`BootError::Rng`] or [`BootError::QuestScripts`]; nothing runs then.
    pub fn start(
        &self,
        id: InstanceId,
        def: InstanceDef,
        setup: ZoneSetup,
    ) -> Result<InstanceHandle, BootError> {
        let followed = self.quest_scripts.host()?;
        let mesh = self.navmeshes.level(&setup.level_path).cloned();
        let deps = InstanceDeps {
            config: self.config,
            clock: Arc::clone(&self.clock),
            // Phase 8 Task 18: the navmesh of the instance's level, or none.
            nav: Arc::new(NavMeshValidator::new(mesh)),
            systems: Vec::new(),
            world: WorldNotifier::new(self.closed.clone()),
            session: self.session.clone(),
            persist: self.persist.clone(),
            save_interval: self.save_interval,
            // The landing spot of a town return (Task 25); not a secret, the boot CSPRNG serves.
            rng: csprng()?,
            items: ItemDeps {
                // Item serials are random 63-bit numbers from a CSPRNG (K58).
                serials: Some(Box::new(CsprngSerials::new(csprng()?))),
                // `GoldCarryCap` of `content.mechanic_setting` (D-7), never a literal. Read once at
                // the boot: a content reload (`ContentHandle::replace`) does not reach the cap of a
                // running instance, so a changed cap needs a restart.
                gold_carry_cap: self.gold_carry_cap,
                pending_deadline: self.pending_deadline,
                test_shop_open: self.test_shop_open,
                helper_every_channel: self.helper_every_channel,
                // `[items] permissive_equip` (K102, D-3): false in production.
                permissive_equip: self.permissive_equip,
                seal_desk: Some(self.seal_desk.clone()),
                shop_key: Some(self.shop_key.clone()),
                rewards: Some(self.rewards.clone()),
                broken_pool: Some(self.broken_pool.clone()),
            },
        };
        let handle = spawn_zone_instance(
            id,
            def,
            deps,
            setup,
            Some(&self.interest),
            Some(self.gm_forward.clone()),
            Some(self.gm_notices.clone()),
            // The level's NPCs are populated before the first tick (Phase 3 Task 18).
            Some(self.npc),
            self.links.clone(),
            Some(followed),
            Some(self.quest),
        )?;
        Ok(handle)
    }
}

/// The server's [`RoomSpawner`].
pub(crate) struct ServerRooms {
    factory: Arc<InstanceFactory>,
    content: Arc<Content>,
    endpoints: BTreeMap<ZoneId, EndpointId>,
    /// The channel each room zone's entry tells the client ([`room_channels`]); the first when it is not named.
    channels: BTreeMap<ZoneId, ChannelNo>,
    announced: HashMap<EndpointId, SocketAddr>,
    npc_actor_ids: ActorIdRange,
    spawned_actor_ids: ActorIdRange,
    /// The numbers of the instances started while the server runs, shared with the channels opened by load.
    numbers: Arc<InstanceNumbers>,
    /// The dungeon desk, which needs the keeper of these rooms and so is started after them.
    dungeon_desk: Arc<OnceLock<DungeonDesk>>,
}

impl ServerRooms {
    /// Rooms at `endpoints`, numbered by `numbers`.
    pub fn new(
        factory: Arc<InstanceFactory>,
        content: Arc<Content>,
        endpoints: BTreeMap<ZoneId, EndpointId>,
        announced: HashMap<EndpointId, SocketAddr>,
        (npc_actor_ids, spawned_actor_ids): (ActorIdRange, ActorIdRange),
        numbers: Arc<InstanceNumbers>,
        dungeon_desk: Arc<OnceLock<DungeonDesk>>,
    ) -> Self {
        Self {
            factory,
            content,
            endpoints,
            channels: BTreeMap::new(),
            announced,
            npc_actor_ids,
            spawned_actor_ids,
            numbers,
            dungeon_desk,
        }
    }

    /// The same, whose entries tell the client `channels` ([`room_channels`], K349).
    #[must_use]
    pub fn with_channels(mut self, channels: BTreeMap<ZoneId, ChannelNo>) -> Self {
        self.channels = channels;
        self
    }
}

impl ServerRooms {
    /// Tells a room that it is a dungeon, before anybody else can speak to it.
    fn start_dungeon(
        &self,
        plan: &RoomPlan,
        room: i32,
        level: String,
        handle: &InstanceHandle,
    ) -> Result<(), RoomSpawnError> {
        let is_dungeon = self
            .content
            .events
            .definition(plan.event)
            .is_some_and(|event| matches!(event.config, EventConfig::Dungeon(_)));
        if !is_dungeon {
            return Ok(());
        }
        let desk = self
            .dungeon_desk
            .get()
            .ok_or_else(|| RoomSpawnError::Content("no dungeon desk runs".to_owned()))?;
        let start = DungeonStart {
            room: RoomKey {
                zone: plan.zone,
                room,
            },
            level_path: level,
            difficulty: plan.difficulty.unwrap_or(0),
            roster: plan.roster.clone(),
        };
        for input in [
            DungeonInput::Connect(desk.clone()),
            DungeonInput::Start(start),
        ] {
            // The queue is new and empty.
            handle
                .tx
                .try_send(InstanceInput::Dungeon(Box::new(input)))
                .map_err(|error| RoomSpawnError::Content(error.to_string()))?;
        }
        Ok(())
    }
}

/// The channel a room's instance runs as: the first, whose wire number is the zone's own (the client is told the
/// zone's number for every room, K349).
const ROOM_CHANNEL: u16 = 1;

impl RoomSpawner for ServerRooms {
    fn spawn(&self, plan: &RoomPlan, room: i32) -> Result<SpawnedRoom, RoomSpawnError> {
        let content_error = |error: String| RoomSpawnError::Content(error);
        let endpoint = *self
            .endpoints
            .get(&plan.zone)
            .ok_or(RoomSpawnError::NoEndpoint(plan.zone))?;
        let level = match &plan.level_path {
            Some(level) => level.clone(),
            None => self
                .content
                .zones
                .default_level(plan.zone)
                .map(|level| level.level_path.clone())
                .ok_or_else(|| {
                    content_error(format!("zone {} has no default level", plan.zone.0))
                })?,
        };
        let mut setup = ZoneSetup::for_level(
            &self.content,
            plan.zone,
            &level,
            u32::from(ROOM_CHANNEL),
            None,
            self.npc_actor_ids,
            self.spawned_actor_ids,
        )
        .map_err(|error| content_error(error.to_string()))?;
        // A room's server replicates its own merchant tax (P11 follow-ups, sweep A).
        setup.room_market_taxes(&self.content);
        if setup.world_settings.is_none() && setup.level_actors.is_empty() {
            return Err(content_error(format!(
                "zone {} level {level} has no WorldSettings or placed actor",
                plan.zone.0
            )));
        }
        let (name, rules) = (setup.zone_name.clone(), setup.channel_rules);
        let id = self.numbers.next();
        let def = InstanceDef {
            name: format!("{name} room {room}"),
            zone: plan.zone,
            channel: ROOM_CHANNEL,
        };
        let handle = self
            .factory
            .start(id, def, setup)
            .map_err(|error| content_error(error.to_string()))?;
        if let Err(error) = self.start_dungeon(plan, room, level, &handle) {
            // Nobody knows the instance yet: it is stopped here.
            let _ = handle.tx.try_send(InstanceInput::Shutdown);
            return Err(error);
        }
        let channel = self
            .channels
            .get(&plan.zone)
            .copied()
            .unwrap_or(ChannelNo::FIRST);
        Ok(SpawnedRoom {
            name,
            rules,
            channel,
            endpoint,
            address: self.announced.get(&endpoint).copied(),
            handle,
        })
    }
}
