//! The NPC arena, the spawn manager, the respawn and the boss spawners (plan Phase 3 Task 18):
//! in-memory content built with the spawn rows of each test, a hand-ticked instance with an injected
//! clock and a seeded RNG (R-ARCH-8); no database, no fixture.
//!
//! The real snapshot's `npc_stat` holds only the town NPC seeds (no monster has combat values until
//! Task 35), so every test builds its monsters' stat rows itself.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../common/mod.rs"]
mod common;

mod boss;
mod dungeon;
mod field;
mod groups;
mod respawn;
mod zone;

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    NpcStat, Placement, Rotation, SpawnEntryDef, SpawnGroupRef, SpawnLocationDef, SpawnPointDef,
    SpawnPointId, SpawnerClass, Stat, ValueStatus,
};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, ItemDeps,
    WorldNotifier,
};
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::npc::{Npc, NpcConfig, NpcKey, NpcLife};
use ro_game::persist::PersistHandle;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::UnitRef;
use ro_game::zone::TcpSessionDeps;
use ro_util::{Clock, Gold, ManualClock, NpcId, ZoneId};
use tokio::sync::mpsc;

/// `SpawnFirstDelayMs` as Task 37a approved it (K146) and the builder seeds it.
pub const FIRST_DELAY: Duration = Duration::from_millis(15_000);

/// The actor ids the tests give spawned NPCs.
pub const SPAWNED_IDS: ActorIdRange = ActorIdRange {
    first: 300,
    last: 100_000,
};

/// A monster with combat values.
pub const MONSTER: NpcId = NpcId(52021);
/// A second monster with combat values.
pub const OTHER_MONSTER: NpcId = NpcId(40021);
/// A boss with combat values.
pub const BOSS: NpcId = NpcId(20116);
/// The maximum HP the tests' stat rows give.
pub const MAX_HEALTH: i32 = 1500;
/// The maximum MP the tests' stat rows give.
pub const MAX_MANA: i32 = 300;

/// A combat-ready `npc_stat` row of `npc`.
pub fn stat(npc: NpcId) -> NpcStat {
    let guessed = |value| {
        Some(Stat {
            value,
            status: ValueStatus::Guessed,
        })
    };
    NpcStat {
        level: guessed(10),
        maximum_health: guessed(MAX_HEALTH),
        maximum_mana: guessed(MAX_MANA),
        damage: guessed(20),
        defense: guessed(15),
        ..NpcStat::empty(npc)
    }
}

/// The position of the `n`-th test point: 100 m apart along X, so radii never overlap.
pub fn position(n: u16) -> Vec3 {
    Vec3::new(-200_000.0 + 10_000.0 * f32::from(n), -40_000.0, -1300.0)
}

/// An entry of `npc` × `count` with times in seconds.
pub fn entry(npc: NpcId, count: u16, reg_s: u32, max_s: u32, corpse_s: u32) -> SpawnEntryDef {
    SpawnEntryDef {
        npc,
        count,
        respawn_min_ms: reg_s * 1000,
        respawn_max_ms: max_s * 1000,
        corpse_ms: corpse_s * 1000,
    }
}

/// An enabled field slot of the Dorion level group, point number `n`, radius 200 cm, map NPC.
pub fn field(name: &str, n: u16, entries: Vec<SpawnEntryDef>) -> SpawnPointDef {
    SpawnPointDef {
        id: SpawnPointId {
            level_path: common::DORION_LEVEL.to_owned(),
            slot_object_name: name.to_owned(),
        },
        class: SpawnerClass::FieldSlot,
        group: SpawnGroupRef {
            code: "L_Dorion/level".to_owned(),
            is_enabled: true,
            is_level_group: true,
        },
        placement: Placement {
            location_cm: position(n),
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 37.5,
                roll_deg: 0.0,
            },
        },
        radius_cm: 200.0,
        is_enabled: true,
        is_map_npc: true,
        is_dungeon: false,
        entries,
        untimed_entries: Vec::new(),
        locations: Vec::new(),
    }
}

/// A boss point (`bossSpawner_C`) number `n` with `locations` of radius `radius_cm` 1 m apart.
pub fn boss_point(
    name: &str,
    n: u16,
    entries: Vec<SpawnEntryDef>,
    locations: usize,
    radius_cm: f32,
) -> SpawnPointDef {
    let center = position(n);
    SpawnPointDef {
        class: SpawnerClass::Boss,
        radius_cm: 0.0,
        locations: (0..locations)
            .map(|i| SpawnLocationDef {
                placement: Placement {
                    location_cm: center + Vec3::new(0.0, 100.0 * i as f32, 0.0),
                    rotation: Rotation {
                        pitch_deg: 0.0,
                        yaw_deg: 0.0,
                        roll_deg: 0.0,
                    },
                },
                radius_cm,
            })
            .collect(),
        ..field(name, n, entries)
    }
}

/// The content of the tests: the common Dorion zone with `points` and a stat row for each of
/// `monsters`.
pub fn content(points: Vec<SpawnPointDef>, monsters: &[NpcId]) -> ContentBuilder {
    let mut builder = common::content_builder(common::dorion());
    for point in points {
        builder = builder.spawn_point(point);
    }
    for monster in monsters {
        builder = builder.npc_stat(stat(*monster));
    }
    builder
}

/// A hand-ticked instance of Dorion channel `channel` whose NPCs were populated at its start.
pub struct World {
    pub instance: Instance,
    pub clock: Arc<ManualClock>,
    pub start: Instant,
    /// The inbound queue; kept open, since a closed queue stops the instance.
    pub inbound: mpsc::Sender<ro_game::instance::InstanceInput>,
}

impl World {
    /// The instance of `builder`'s content on channel `channel`, RNG seed `seed`, populated now
    /// with the spawned actor ids [`SPAWNED_IDS`].
    pub fn new(builder: ContentBuilder, channel: u16, seed: u64) -> Self {
        let mut w = Self::unpopulated(builder.build().unwrap(), channel, seed);
        w.instance.populate_npcs(
            NpcConfig {
                max_per_instance: NonZeroU32::new(2000).unwrap(),
            },
            SPAWNED_IDS,
        );
        w
    }

    /// The instance of `content` on channel `channel`, RNG seed `seed`, without NPCs yet.
    pub fn unpopulated(content: ro_content::Content, channel: u16, seed: u64) -> Self {
        let clock = Arc::new(ManualClock::new(0));
        let start = clock.now();
        let (inbound, rx) = mpsc::channel(16);
        let def = InstanceDef {
            name: format!("Dorion {channel}"),
            zone: ZoneId(common::DORION),
            channel,
        };
        let (world_tx, _) = mpsc::channel(1);
        let deps = InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(30).unwrap(),
                inbound_capacity: NonZeroUsize::new(16).unwrap(),
                player_actor_ids: ActorIdRange {
                    first: 200_000,
                    last: 300_000,
                },
            },
            clock: clock.clone(),
            nav: Arc::new(AlwaysWalkable),
            systems: Vec::new(),
            world: WorldNotifier::new(world_tx),
            session: TcpSessionDeps {
                content: Arc::new(content),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: SpeedCheckConfig::K91,
                movement: ro_game::movement::MovementConfig::default(),
                wire: ro_protocol::wire_dump::WireDump::off(),
                transfers: Arc::new(ro_game::world::NoTransfers),
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist: PersistHandle::unattached(NonZeroUsize::new(1).unwrap()).0,
            save_interval: Duration::from_secs(60),
            rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(
                seed,
            )),
            items: ItemDeps::new(Gold(2_100_000_000)),
        };
        let instance = Instance::new(InstanceId(1), def, deps, rx);
        Self {
            instance,
            clock,
            start,
            inbound,
        }
    }

    /// Channel 1, seed 18.
    pub fn of(builder: ContentBuilder) -> Self {
        Self::new(builder, 1, 18)
    }

    /// The instant `elapsed` after the start.
    pub fn at(&self, elapsed: Duration) -> Instant {
        self.start + elapsed
    }

    /// Moves the clock to `elapsed` after the start and runs one tick there.
    pub fn tick_at(&mut self, elapsed: Duration) {
        let now = self.clock.now();
        let target = self.at(elapsed);
        assert!(target >= now, "the clock only moves forward");
        self.clock.advance(target - now);
        self.instance.tick(self.clock.now());
    }

    /// The NPCs, alive or not, in slot order.
    pub fn npcs(&self) -> Vec<(NpcKey, &Npc)> {
        self.instance.npcs().iter().collect()
    }

    /// The keys of the living NPCs.
    pub fn alive(&self) -> Vec<NpcKey> {
        self.npcs()
            .into_iter()
            .filter(|(_, n)| n.life == NpcLife::Alive)
            .map(|(k, _)| k)
            .collect()
    }

    /// Kills `npc` in an apply pass at the last tick's time.
    pub fn kill(&mut self, npc: NpcKey) {
        self.instance.apply(&mut vec![Effect::Kill {
            unit: UnitRef::Npc(npc),
            killer: None,
        }]);
    }

    /// The NPC of `key`.
    pub fn npc(&self, key: NpcKey) -> &Npc {
        self.instance.npc(key).expect("the npc exists")
    }
}

/// `seconds` as a duration.
pub fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

/// `millis` as a duration.
pub fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// The horizontal distance of `a` from `b`.
pub fn horizontal(a: Vec3, b: Vec3) -> f32 {
    (a - b).truncate().length()
}
