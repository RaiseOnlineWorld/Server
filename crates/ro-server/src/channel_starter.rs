//! Channels opened and closed by load in the server's wiring (Phase 8 Task 25, G-P8-17, K113 Q3): the
//! [`ChannelStarter`] World calls when a zone needs its next channel, and the channels the boot opens.
//!
//! - The pool of a zone is its rows of `game.game_server_zone_endpoint` (K116,
//!   [`ChannelRows::pools`]): no channel and no port is made up. A zone with one row keeps it open.
//! - The boot opens only the first channel of a pooled zone ([`boot_channels`]); World opens and closes
//!   the others by load ([`ro_game::channel_load`]).
//! - A channel that opens is planned from its row as the boot plans every channel ([`ChannelRows::plan`]:
//!   the zone's default level, its actors, the row's endpoint and seats) and started by the one place
//!   that starts instances ([`crate::rooms::InstanceFactory`]), which populates the level's monsters
//!   before the first tick. A channel that opens again is a new instance with a new number
//!   ([`InstanceNumbers`]); nothing of the closed one is kept.
//! - A channel of any zone whose instance panicked is started again by the same starter (K274 (3),
//!   G-P8-24, [`ro_game::world`]'s channel pool): the boot hands World the starter also when no zone is
//!   pooled.
//! - World calls the starter on a blocking thread and never waits for it (R-ARCH-1).
//! - The listeners need nothing: they are bound per endpoint, not per channel.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};

use ro_content::Content;
use ro_game::event::dungeon::port::{DungeonDesk, DungeonInput};
use ro_game::instance::{
    ChannelStartError, ChannelStarter, InstanceDef, InstanceHandle, InstanceId, InstanceInput,
};
use ro_game::world::{ChannelKey, ChannelNo, ChannelOpen, EndpointId};
use ro_game::zone::world_actors::ZoneSetup;
use ro_util::ZoneId;

use crate::boot::BootError;
use crate::rooms::{InstanceFactory, InstanceNumbers};
use crate::wiring::{ChannelRows, PlannedInstance};

/// Starts the instance of a planned channel: the server's [`InstanceFactory`], or a fake of the tests.
pub trait InstanceStart: Send + Sync {
    /// Starts instance `id` of `def` in the world `setup`, its level's monsters populated.
    ///
    /// # Errors
    /// [`BootError`]; nothing runs then.
    fn start_instance(
        &self,
        id: InstanceId,
        def: InstanceDef,
        setup: ZoneSetup,
    ) -> Result<InstanceHandle, BootError>;
}

impl InstanceStart for InstanceFactory {
    fn start_instance(
        &self,
        id: InstanceId,
        def: InstanceDef,
        setup: ZoneSetup,
    ) -> Result<InstanceHandle, BootError> {
        self.start(id, def, setup)
    }
}

/// The server's [`ChannelStarter`].
pub struct ServerChannels {
    instances: Arc<dyn InstanceStart>,
    content: Arc<Content>,
    rows: ChannelRows,
    announced: HashMap<EndpointId, SocketAddr>,
    numbers: Arc<InstanceNumbers>,
    /// The dungeon desk every channel is connected with, as the boot's are; set once it runs.
    dungeon_desk: Arc<OnceLock<DungeonDesk>>,
}

impl ServerChannels {
    /// Channels of `rows` from `content`, started by `instances` with the numbers of `numbers`, reached at
    /// the `announced` address of their endpoint.
    pub fn new(
        instances: Arc<dyn InstanceStart>,
        content: Arc<Content>,
        rows: ChannelRows,
        announced: HashMap<EndpointId, SocketAddr>,
        numbers: Arc<InstanceNumbers>,
        dungeon_desk: Arc<OnceLock<DungeonDesk>>,
    ) -> Self {
        Self {
            instances,
            content,
            rows,
            announced,
            numbers,
            dungeon_desk,
        }
    }
}

impl ChannelStarter for ServerChannels {
    fn start(&self, key: ChannelKey) -> Result<ChannelOpen, ChannelStartError> {
        let started = |error: BootError| ChannelStartError::Start(error.to_string());
        let row = self.rows.row(key).ok_or(ChannelStartError::NoRow(key))?;
        let PlannedInstance {
            id,
            endpoint,
            def,
            setup,
            entry,
            capacity,
        } = self
            .rows
            .plan(row, self.numbers.next(), &self.content)
            .map_err(started)?;
        let handle = self
            .instances
            .start_instance(id, def, setup)
            .map_err(started)?;
        if let Some(desk) = self.dungeon_desk.get() {
            let connect = InstanceInput::Dungeon(Box::new(DungeonInput::Connect(desk.clone())));
            // The queue is new and empty.
            if let Err(error) = handle.tx.try_send(connect) {
                // Nobody knows the instance yet: it is stopped here.
                let _ = handle.tx.try_send(InstanceInput::Shutdown);
                return Err(ChannelStartError::Start(error.to_string()));
            }
        }
        Ok(ChannelOpen {
            entry,
            endpoint,
            // What a zone transfer into the channel names (Phase 2 Task 27), as at the boot.
            address: self.announced.get(&endpoint).copied(),
            capacity: Some(capacity),
            handle,
        })
    }
}

/// The plans the boot starts: every plan but the channels of a pooled zone after its first, which open by
/// load. The first is the lowest number of the pool, the one that never closes.
pub fn boot_channels(
    plans: Vec<PlannedInstance>,
    pools: &BTreeMap<ZoneId, Vec<ChannelNo>>,
) -> Vec<PlannedInstance> {
    plans
        .into_iter()
        .filter(|plan| {
            pools
                .get(&plan.def.zone)
                .and_then(|pool| pool.iter().min())
                .is_none_or(|first| first.get() == plan.def.channel)
        })
        .collect()
}
