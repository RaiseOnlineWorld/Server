//! The world of the AI tests: in-memory content with each test's profiles and stat rows, a
//! hand-ticked instance at 20 Hz, with or without interest management. Shared by the `ai` and
//! `ai_alloc` binaries; its imports are re-exported for the test modules.
#![allow(dead_code, unused_imports)]

use crate::common;

pub use std::num::{NonZeroU32, NonZeroUsize};
pub use std::sync::Arc;
pub use std::time::{Duration, Instant};

pub use glam::Vec3;
pub use ro_content::test_support::ContentBuilder;
pub use ro_content::{
    AggroTrigger, AiProfile, BehaviorSpeeds, DamageReaction, EnumBehaviorType, EnumIdleType,
    EnumScanType, GiveUp, GroupSetting, NpcStat, Placement, RawAiDelay, RawAiSpeed, RawAttackDelay,
    Rotation, SkillWait, SpawnEntryDef, SpawnGroupRef, SpawnPointDef, SpawnPointId, SpawnerClass,
    Stat, TagTrigerGroup, ValueStatus, Wander,
};
pub use ro_game::ai::AiState;
pub use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, InterestRadii,
    InterestSetup, ItemDeps, OpenBudget, WorldNotifier,
};
pub use ro_game::interest::{InterestConfig, InterestRadius};
pub use ro_game::movement::SpeedCheckConfig;
pub use ro_game::nav::{AlwaysWalkable, NavValidator};
pub use ro_game::npc::{Npc, NpcConfig, NpcKey};
pub use ro_game::persist::PersistHandle;
pub use ro_game::player::AbnormalType;
pub use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
pub use ro_game::unit::{PlayerId, UnitRef};
pub use ro_game::world::AdmissionId;
pub use ro_game::zone::TcpSessionDeps;
pub use ro_util::{CharacterId, Clock, Gold, ManualClock, NpcId, ZoneId};
pub use tokio::sync::mpsc;

/// `SpawnFirstDelayMs` as Task 37a approved it (K146) and the builder seeds it.
pub const FIRST_DELAY: Duration = Duration::from_millis(15_000);

/// `AiScanIntervalMs` as Task 37a approved it (K146) and the builder seeds it.
pub const SCAN: Duration = Duration::from_millis(300);

/// The tick of the tests' instances (20 Hz, spec §10).
pub const TICK: Duration = Duration::from_millis(50);

/// The attack interval the tests' stat rows give (`attack_delay` read as milliseconds).
pub const ATTACK_DELAY_MS: u32 = 1500;
/// The HP of a test player: far above the damage of the tests' swings.
pub const PLAYER_HEALTH: i32 = 1_000_000;

/// A monster template of the tests (the Beast's number; every profile is built by the test).
pub const MONSTER: NpcId = NpcId(40021);
/// A second template.
pub const OTHER: NpcId = NpcId(52009);
/// A third template.
pub const THIRD: NpcId = NpcId(55006);

/// The actor ids the tests give spawned NPCs.
const SPAWNED_IDS: ActorIdRange = ActorIdRange {
    first: 1024,
    last: 4095,
};

/// The maximum HP the tests' stat rows give.
pub const MAX_HEALTH: i32 = 1500;

/// The Beast's AI row as `npcst` §1.3 reads it, Stationary: aggro 500 on enemy players, attacks
/// when hit, gives up beyond 5000, melee 500, idle 300 / melee 700 / flee 600 cm/s, slot distance
/// 7000, consideration radius 3500, no group, a melee skill wait of 1 to 20.
pub fn beast() -> AiProfile {
    AiProfile {
        row_name: "40021".to_owned(),
        initial_behavior: EnumBehaviorType::Idle,
        aggro: Some(AggroTrigger {
            distance_cm: 500.0,
            actor_tag: "Player".to_owned(),
            scan_type: EnumScanType::Dusman,
            line_of_sight: false,
            to: EnumBehaviorType::AttackMelee,
        }),
        on_damage: DamageReaction::Attack,
        give_up: Some(GiveUp {
            distance_cm: 5000.0,
            to: EnumBehaviorType::Idle,
        }),
        ranged_switch: None,
        ranged_give_up: None,
        melee_distance_cm: 500.0,
        ranged_distance_cm: 1000.0,
        flee_distance_cm: 1000.0,
        speeds: BehaviorSpeeds {
            idle: Some(RawAiSpeed(300.0)),
            attack_melee: Some(RawAiSpeed(700.0)),
            attack_ranged: Some(RawAiSpeed(600.0)),
            flee: Some(RawAiSpeed(600.0)),
            ..BehaviorSpeeds::default()
        },
        leash_cm: Some(7000),
        wander: Wander {
            kind: EnumIdleType::Stationary,
            radius_cm: 1500.0,
            delay: RawAiDelay(5.0),
        },
        group: GroupSetting {
            kind: TagTrigerGroup::NoGroup,
            radius_cm: 2000.0,
        },
        consideration_radius_cm: 3500.0,
        attack_requires_line_of_sight: false,
        skill_wait: Some(SkillWait {
            melee_min: RawAiDelay(1.0),
            melee_max: RawAiDelay(20.0),
            ranged_min: RawAiDelay(1.0),
            ranged_max: RawAiDelay(20.0),
        }),
        turns: Vec::new(),
        casts: Vec::new(),
        // The Beast's two attack montages (`docs/phase-3/npc-attack-montage-count.jsonl`).
        melee_attack_montage_count: 2,
    }
}

/// [`beast`] without its aggro trigger: a passive monster that fights back (Manki's reading).
pub fn passive() -> AiProfile {
    AiProfile {
        aggro: None,
        ..beast()
    }
}

/// Cyclops 11020's reading (K205): [`beast`] with the `PawnAtack` trigger (scan `Tag`, 10000 cm) of
/// the 64 rows and no `Damage` trigger (none of the 64 carries one).
pub fn cyclops() -> AiProfile {
    AiProfile {
        aggro: Some(AggroTrigger {
            distance_cm: 10_000.0,
            actor_tag: "PawnAtack".to_owned(),
            scan_type: EnumScanType::Tag,
            line_of_sight: false,
            to: EnumBehaviorType::AttackMelee,
        }),
        on_damage: DamageReaction::None,
        ..beast()
    }
}

/// `builder` with the stat row of `npc` replaced by one whose `family_type` is `family`.
pub fn with_family(builder: ContentBuilder, npc: NpcId, family: i32) -> ContentBuilder {
    let family_type = Some(Stat {
        value: family,
        status: ValueStatus::Guessed,
    });
    builder.npc_stat(NpcStat {
        family_type,
        ..stat(npc)
    })
}

/// A combat-ready `npc_stat` row of `npc` with the tests' attack interval.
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
        maximum_mana: guessed(0),
        damage: guessed(20),
        defense: guessed(15),
        attack_delay: Some(Stat {
            value: RawAttackDelay(ATTACK_DELAY_MS as f32),
            status: ValueStatus::Guessed,
        }),
        ..NpcStat::empty(npc)
    }
}

/// The position of the `n`-th test point: 1 km apart along X, so no radius of a test overlaps.
pub fn position(n: u16) -> Vec3 {
    Vec3::new(-200_000.0 + 100_000.0 * f32::from(n), -40_000.0, -1300.0)
}

/// An enabled field slot of the Dorion level group, point number `n`, `count` bodies of `npc`
/// within `radius_cm`; respawn 20 s, corpse 5 s.
pub fn point(n: u16, npc: NpcId, count: u16, radius_cm: f32) -> SpawnPointDef {
    point_at(n, position(n), npc, count, radius_cm)
}

/// [`point`] number `n` standing at `at`.
pub fn point_at(n: u16, at: Vec3, npc: NpcId, count: u16, radius_cm: f32) -> SpawnPointDef {
    SpawnPointDef {
        id: SpawnPointId {
            level_path: common::DORION_LEVEL.to_owned(),
            slot_object_name: format!("Slot{n}"),
        },
        class: SpawnerClass::FieldSlot,
        group: SpawnGroupRef {
            code: "L_Dorion/level".to_owned(),
            is_enabled: true,
            is_level_group: true,
        },
        placement: Placement {
            location_cm: at,
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        },
        radius_cm,
        is_enabled: true,
        is_map_npc: true,
        is_dungeon: false,
        entries: vec![SpawnEntryDef {
            npc,
            count,
            respawn_min_ms: 20_000,
            respawn_max_ms: 20_000,
            corpse_ms: 5_000,
        }],
        untimed_entries: Vec::new(),
        locations: Vec::new(),
    }
}

/// The content of `points` with a stat row and a profile for each of `profiles`.
pub fn content(points: Vec<SpawnPointDef>, profiles: Vec<(NpcId, AiProfile)>) -> ContentBuilder {
    let mut builder = common::content_builder(common::dorion());
    for point in points {
        builder = builder.spawn_point(point);
    }
    for (npc, profile) in profiles {
        // A profile goes by its template id only when its row name is that id (a suffixed row is
        // a variant, `AiProfileTable::new`).
        let profile = AiProfile {
            row_name: npc.0.to_string(),
            ..profile
        };
        builder = builder.npc_stat(stat(npc)).ai_profile(npc, profile);
    }
    builder
}

/// A hand-ticked instance at 20 Hz whose NPCs were populated at its start.
pub struct World {
    pub instance: Instance,
    pub clock: Arc<ManualClock>,
    pub start: Instant,
    /// Kept so the inbound queue stays open (a closed queue stops the instance).
    _inbound: mpsc::Sender<ro_game::instance::InstanceInput>,
}

impl World {
    /// The instance of `builder`'s content, RNG seed `seed`, populated at the start; nothing is
    /// spawned until [`FIRST_DELAY`]. No interest management (players come from the instance's
    /// list).
    pub fn new(builder: ContentBuilder, seed: u64) -> Self {
        Self::build(builder, seed, None, Arc::new(AlwaysWalkable))
    }

    /// [`World::new`] over the navigation `nav` (Phase 8 Task 18), ticked to the first spawn as
    /// [`World::spawned`] is.
    pub fn spawned_with_nav(builder: ContentBuilder, nav: Arc<dyn NavValidator>) -> Self {
        let mut w = Self::build(builder, 21, None, nav);
        w.tick_at(FIRST_DELAY);
        w
    }

    /// [`World::new`] with interest management on, as development and production run it: the
    /// AI's scans read the players from the interest grid.
    pub fn with_interest(builder: ContentBuilder, seed: u64) -> Self {
        Self::build(
            builder,
            seed,
            Some(interest_setup()),
            Arc::new(AlwaysWalkable),
        )
    }

    fn build(
        builder: ContentBuilder,
        seed: u64,
        interest: Option<InterestSetup>,
        nav: Arc<dyn NavValidator>,
    ) -> Self {
        let content = builder.build().unwrap();
        let clock = Arc::new(ManualClock::new(0));
        let start = clock.now();
        let (inbound, rx) = mpsc::channel(16);
        let def = InstanceDef {
            name: "Dorion 1".to_owned(),
            zone: ZoneId(common::DORION),
            channel: 1,
        };
        let (world_tx, _) = mpsc::channel(1);
        let deps = InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(20).unwrap(),
                inbound_capacity: NonZeroUsize::new(16).unwrap(),
                player_actor_ids: ActorIdRange {
                    first: 4096,
                    last: 300_000,
                },
            },
            clock: clock.clone(),
            nav,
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
            save_interval: Duration::from_secs(3600),
            rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(
                seed,
            )),
            items: ItemDeps::new(Gold(2_100_000_000)),
        };
        let mut instance = Instance::new(InstanceId(1), def, deps, rx);
        if let Some(setup) = interest {
            instance.set_interest(setup).unwrap();
        }
        instance.populate_npcs(
            NpcConfig {
                max_per_instance: NonZeroU32::new(2000).unwrap(),
            },
            SPAWNED_IDS,
        );
        Self {
            instance,
            clock,
            start,
            _inbound: inbound,
        }
    }

    /// [`World::new`] with seed 21, ticked to the first spawn: every body stands.
    pub fn spawned(builder: ContentBuilder) -> Self {
        let mut w = Self::new(builder, 21);
        w.tick_at(FIRST_DELAY);
        w
    }

    /// The time since the start.
    pub fn elapsed(&self) -> Duration {
        self.clock.now() - self.start
    }

    /// Moves the clock to `elapsed` after the start and runs one tick there.
    pub fn tick_at(&mut self, elapsed: Duration) {
        let now = self.clock.now();
        let target = self.start + elapsed;
        assert!(target >= now, "the clock only moves forward");
        self.clock.advance(target - now);
        self.instance.tick(self.clock.now());
    }

    /// One tick, [`TICK`] after the last.
    pub fn step(&mut self) {
        let next = self.elapsed() + TICK;
        self.tick_at(next);
    }

    /// Ticks for `duration`.
    pub fn run(&mut self, duration: Duration) {
        let end = self.elapsed() + duration;
        while self.elapsed() < end {
            self.step();
        }
    }

    /// Ticks until `done` holds of the world (at most `limit`); whether it did.
    pub fn run_until(&mut self, limit: Duration, mut done: impl FnMut(&Self) -> bool) -> bool {
        let end = self.elapsed() + limit;
        while self.elapsed() < end {
            if done(self) {
                return true;
            }
            self.step();
        }
        done(self)
    }

    /// Adds player `c` at `at`: not blinking, so a monster may target it, and with HP enough to
    /// outlive every swing of these tests (a monster's hit lands since Task 24, and a death ends the
    /// target since Task 26).
    pub fn add_player(&mut self, c: i64, at: Vec3) -> PlayerId {
        let mut player = common::player(&common::warrior_row(), 1);
        player.character = CharacterId(c);
        player.unit.position = at;
        player.abnormal_type = AbnormalType::Normal;
        player.unit.max_health = PLAYER_HEALTH;
        player.unit.health = PLAYER_HEALTH;
        self.instance
            .add_player(player, AdmissionId::new(u64::try_from(c).unwrap()))
            .unwrap()
    }

    /// Moves player `id` to `at` (between ticks), through the apply of a server-side move, so the
    /// interest grid files it at its new place.
    pub fn move_player(&mut self, id: PlayerId, at: Vec3) {
        self.instance
            .apply(&mut vec![ro_game::effect::Effect::MoveTo {
                unit: UnitRef::Player(id),
                position: at,
                yaw_deg: None,
            }]);
    }

    /// The keys of the NPCs, in slot order.
    pub fn keys(&self) -> Vec<NpcKey> {
        self.instance.npcs().iter().map(|(k, _)| k).collect()
    }

    /// The only NPC.
    pub fn the_npc(&self) -> NpcKey {
        let keys = self.keys();
        assert_eq!(keys.len(), 1, "one NPC expected");
        keys[0]
    }

    /// The NPC of `key`.
    pub fn npc(&self, key: NpcKey) -> &Npc {
        self.instance.npc(key).expect("the npc exists")
    }

    /// The NPC of `key`, to set up (between ticks).
    pub fn npc_mut(&mut self, key: NpcKey) -> &mut Npc {
        self.instance.npc_mut(key).expect("the npc exists")
    }

    /// Places the NPC `key` at `at`, standing (between ticks), through Task 20's movement hook, so
    /// the interest grid files it at its new place.
    pub fn place_npc(&mut self, key: NpcKey, at: Vec3) {
        let yaw_deg = self.npc(key).unit.yaw_deg;
        self.instance.set_npc_motion(key, at, yaw_deg, None);
    }

    /// The target of `key`'s chase or attack.
    pub fn target(&self, key: NpcKey) -> Option<UnitRef> {
        self.npc(key).ai.target()
    }

    /// The effects compute would propose one tick from now (compute is read-only; the tick then
    /// computes the same effects again and applies them).
    pub fn peek(&self) -> Vec<ro_game::effect::Effect> {
        let mut out = Vec::new();
        self.instance.compute(self.clock.now() + TICK, &mut out);
        out
    }

    /// `by` strikes `npc` for `amount` now (the struck hook Task 24's damage apply calls).
    pub fn strike(&mut self, npc: NpcKey, by: PlayerId, amount: i32) {
        let now = self.clock.now();
        self.instance
            .on_npc_struck(npc, UnitRef::Player(by), amount, now);
    }
}

/// The interest management of development and production (`config/*.toml`: 8000 cm cells, 80 m
/// pawn radius, 10 % hysteresis, 128 visible, an update every 6 ticks).
pub fn interest_setup() -> InterestSetup {
    InterestSetup {
        config: InterestConfig {
            cell_size_cm: 8000,
            hysteresis_pct: 10,
            max_visible: 128,
            update_every_ticks: 6,
        },
        budget: OpenBudget {
            per_connection_per_tick: 10,
        },
        relevant_timeout_ms: 0,
        radii: InterestRadii {
            player_pawn: InterestRadius { enter_cm: 8000 },
            level_classes: std::collections::BTreeMap::new(),
            // The spawned NPCs' class (Task 20), with the pawn's radius.
            dynamic_classes: std::collections::BTreeMap::from([(
                ro_protocol::udp::BP_NPC_BASE_C.name.to_owned(),
                InterestRadius { enter_cm: 8000 },
            )]),
        },
    }
}

/// A world with one Stationary body of `profile` at point 0, spawned: the world, its key and its
/// home (the point itself, radius 0).
pub fn one(profile: AiProfile) -> (World, NpcKey, Vec3) {
    let w = World::spawned(content(
        vec![point(0, MONSTER, 1, 0.0)],
        vec![(MONSTER, profile)],
    ));
    let npc = w.the_npc();
    let home = w.npc(npc).unit.position;
    assert_eq!(home, position(0), "radius 0 places the body on its point");
    (w, npc, home)
}

/// The point `distance_cm` away from `from` along X.
pub fn east(from: Vec3, distance_cm: f32) -> Vec3 {
    from + Vec3::new(distance_cm, 0.0, 0.0)
}

/// The horizontal distance of `a` from `b`.
pub fn horizontal(a: Vec3, b: Vec3) -> f32 {
    (a - b).truncate().length()
}

/// Whether `state` holds `target` (a chase or an attack of it).
pub fn engaged_with(state: &AiState, target: PlayerId) -> bool {
    state.target() == Some(UnitRef::Player(target))
}

/// `millis` as a duration.
pub fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// `seconds` as a duration.
pub fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

/// The value of the metric series `name` whose labels contain every one of `parts`, in a
/// Prometheus rendering.
pub fn sample(rendered: &str, name: &str, parts: &[&str]) -> Option<f64> {
    rendered.lines().find_map(|line| {
        let (series, value) = line.rsplit_once(' ')?;
        (series.starts_with(name) && parts.iter().all(|p| series.contains(p)))
            .then(|| value.trim().parse().ok())
            .flatten()
    })
}
