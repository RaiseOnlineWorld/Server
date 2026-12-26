//! The world of the flow tests: in-memory content with one field slot of a monster, a hand-ticked
//! instance at 20 Hz with an injected clock and a seeded RNG, players added without a connection
//! (their records go nowhere; the wire tests read them, `wire.rs`). The monster has no AI profile:
//! it stands, so a test decides every swing.

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    AiProfile, BehaviorSpeeds, DamageReaction, EnumBehaviorType, EnumIdleType, GroupSetting,
    NpcStat, NpcTemplate, Placement, RawAiDelay, RawBoxLife, Rotation, SpawnEntryDef,
    SpawnGroupRef, SpawnPointDef, SpawnPointId, SpawnerClass, Stat, TagTrigerGroup, ValueStatus,
    Wander,
};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, InstanceInput,
    ItemDeps, WorldNotifier,
};
use ro_game::nav::AlwaysWalkable;
use ro_game::npc::{Npc, NpcConfig, NpcKey};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::AbnormalType;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{ActorId, PlayerId, UnitRef};
use ro_game::world::AdmissionId;
use ro_game::zone::TcpSessionDeps;
use ro_protocol::TcpMessage;
use ro_protocol::enums::ReplicationType;
use ro_protocol::tcp::BasicAttackRequest;
use ro_util::{CharacterId, Clock, Gold, ManualClock, NpcId, ZoneId};
use tokio::sync::mpsc;

use crate::common;

/// The monster of the flow tests.
pub const MONSTER: NpcId = NpcId(52_021);
/// Its name.
pub const MONSTER_NAME: &str = "Testmonster";
/// Its maximum HP.
pub const MAX_HEALTH: i32 = 1500;
/// `SpawnFirstDelayMs` as the builder seeds it.
pub const FIRST_DELAY: Duration = Duration::from_millis(15_000);
/// The tick (20 Hz).
pub const TICK: Duration = Duration::from_millis(50);
/// Where the monster's slot stands.
pub const HOME: Vec3 = Vec3::new(-100_000.0, -40_000.0, -1300.0);
/// The unarmed swing interval (`fad` §6).
pub const UNARMED: Duration = Duration::from_secs(2);

fn guessed<T>(value: T) -> Option<Stat<T>> {
    Some(Stat {
        value,
        status: ValueStatus::Guessed,
    })
}

/// The monster's stat row: defence 15, hit and evade rates 10.
pub fn stat(max_health: i32) -> NpcStat {
    NpcStat {
        level: guessed(10),
        maximum_health: guessed(max_health),
        maximum_mana: guessed(0),
        damage: guessed(60),
        defense: guessed(15),
        hit_rate: guessed(10.0),
        evade_rate: guessed(10.0),
        ..NpcStat::empty(MONSTER)
    }
}

/// The monster's template (its name is the 0x15 record's).
pub fn template() -> NpcTemplate {
    NpcTemplate {
        npc_id: MONSTER,
        name: MONSTER_NAME.to_owned(),
        actor_class_path: "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base.BP_NPC_Base_C"
            .to_owned(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: 90.0,
        capsule_radius_cm: 40.0,
        pawn_capsule_height_cm: 90.0,
        pawn_capsule_radius_cm: 40.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: RawBoxLife(0.0),
    }
}

/// An AI profile of the monster with which it still stands (no aggro, no reaction to a hit,
/// stationary), whose AttackMelee configuration lists `montages` attack montages (G-P3-70: the
/// bound of its s2c 0x26 index).
pub fn standing(montages: u8) -> AiProfile {
    AiProfile {
        // A profile goes by its template id only when its row name is that id (`AiProfileTable::new`).
        row_name: MONSTER.0.to_string(),
        initial_behavior: EnumBehaviorType::Idle,
        aggro: None,
        on_damage: DamageReaction::None,
        give_up: None,
        ranged_switch: None,
        ranged_give_up: None,
        melee_distance_cm: 500.0,
        ranged_distance_cm: 1000.0,
        flee_distance_cm: 1000.0,
        speeds: BehaviorSpeeds::default(),
        leash_cm: None,
        wander: Wander {
            kind: EnumIdleType::Stationary,
            radius_cm: 0.0,
            delay: RawAiDelay(5.0),
        },
        group: GroupSetting {
            kind: TagTrigerGroup::NoGroup,
            radius_cm: 0.0,
        },
        consideration_radius_cm: 3500.0,
        attack_requires_line_of_sight: false,
        skill_wait: None,
        turns: Vec::new(),
        casts: Vec::new(),
        melee_attack_montage_count: montages,
    }
}

/// A field slot of one monster at `at`, radius 0; respawn 20 s, corpse 5 s.
pub fn slot(at: Vec3) -> SpawnPointDef {
    SpawnPointDef {
        id: SpawnPointId {
            level_path: common::DORION_LEVEL.to_owned(),
            slot_object_name: "Combat".to_owned(),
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
        radius_cm: 0.0,
        is_enabled: true,
        is_map_npc: true,
        is_dungeon: false,
        entries: vec![SpawnEntryDef {
            npc: MONSTER,
            count: 1,
            respawn_min_ms: 20_000,
            respawn_max_ms: 20_000,
            corpse_ms: 5_000,
        }],
        untimed_entries: Vec::new(),
        locations: Vec::new(),
    }
}

/// The content of one monster with `max_health` HP at [`HOME`].
pub fn content(max_health: i32) -> ContentBuilder {
    content_at(max_health, HOME)
}

/// The content of one monster with `max_health` HP at `at`.
pub fn content_at(max_health: i32, at: Vec3) -> ContentBuilder {
    common::content_builder(common::dorion())
        .spawn_point(slot(at))
        .npc_stat(stat(max_health))
        .npc(template())
}

/// A hand-ticked instance at 20 Hz whose monster stands.
pub struct World {
    pub instance: Instance,
    pub clock: Arc<ManualClock>,
    pub start: Instant,
    pub inbound: mpsc::Sender<InstanceInput>,
    pub npc: NpcKey,
    /// The persistence queue: an item transaction (a wear) is carried out once its job is queued.
    pub jobs: mpsc::Receiver<PersistJob>,
    /// The instance's content.
    #[allow(dead_code, reason = "read by the binaries that run the recalc")]
    pub content: Arc<ro_content::Content>,
}

impl World {
    /// The world of `builder`'s content with RNG seed `seed`, ticked to the monster's spawn.
    pub fn new(builder: ContentBuilder, seed: u64) -> Self {
        let content = Arc::new(builder.build().unwrap());
        let clock = Arc::new(ManualClock::new(0));
        let start = clock.now();
        let (inbound, rx) = mpsc::channel(64);
        let (world_tx, _) = mpsc::channel(1);
        let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
        let deps = InstanceDeps {
            config: InstanceConfig {
                tick_hz: NonZeroU32::new(20).unwrap(),
                inbound_capacity: NonZeroUsize::new(64).unwrap(),
                player_actor_ids: ActorIdRange {
                    first: 4096,
                    last: 300_000,
                },
            },
            clock: clock.clone(),
            nav: Arc::new(AlwaysWalkable),
            systems: Vec::new(),
            world: WorldNotifier::new(world_tx),
            session: TcpSessionDeps {
                content: Arc::clone(&content),
                social: SocialPorts {
                    chat_url: "https://chat.example.test:9443/".to_owned(),
                    auction_url: "https://auction.example.test:9444/".to_owned(),
                    clan_url: "https://clan.example.test:9096/".to_owned(),
                },
                events: ServerEvents::default(),
                speed_check: ro_game::movement::SpeedCheckConfig::K91,
                movement: ro_game::movement::MovementConfig::default(),
                wire: ro_protocol::wire_dump::WireDump::off(),
                transfers: Arc::new(ro_game::world::NoTransfers),
                server_zone: ro_game::server_zone::ServerZone::default(),
                server: ro_game::server_number::ServerNumber::DEVELOPMENT,
            },
            persist,
            save_interval: Duration::from_secs(3600),
            rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(
                seed,
            )),
            items: ItemDeps::new(Gold(2_100_000_000)),
        };
        let def = InstanceDef {
            name: "Dorion 1".to_owned(),
            zone: ZoneId(common::DORION),
            channel: 1,
        };
        let mut instance = Instance::new(InstanceId(1), def, deps, rx);
        instance.populate_npcs(
            NpcConfig {
                max_per_instance: NonZeroU32::new(100).unwrap(),
            },
            ActorIdRange {
                first: 1024,
                last: 4095,
            },
        );
        let mut w = Self {
            instance,
            clock,
            start,
            inbound,
            npc: NpcKey::default(),
            jobs,
            content,
        };
        w.tick_at(FIRST_DELAY);
        let keys: Vec<NpcKey> = w.instance.npcs().iter().map(|(k, _)| k).collect();
        assert_eq!(keys.len(), 1, "one monster");
        w.npc = keys[0];
        w
    }

    /// The time since the start.
    pub fn elapsed(&self) -> Duration {
        self.clock.now() - self.start
    }

    /// Moves the clock to `elapsed` after the start and runs one tick there.
    pub fn tick_at(&mut self, elapsed: Duration) {
        let target = self.start + elapsed;
        let now = self.clock.now();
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

    /// Adds player `c` (actor id `9000 + c`) `east_cm` east of the monster, not blinking.
    pub fn add_player(&mut self, c: i64, east_cm: f32) -> PlayerId {
        let mut player = common::player(&common::warrior_row(), 1);
        player.character = CharacterId(c);
        player.actor_id = ActorId::new(9000 + u64::try_from(c).unwrap()).unwrap();
        player.unit.position = HOME + Vec3::X * east_cm;
        player.abnormal_type = AbnormalType::Normal;
        self.instance
            .add_player(player, AdmissionId::new(u64::try_from(c).unwrap()))
            .unwrap()
    }

    /// The monster.
    pub fn monster(&self) -> &Npc {
        self.instance.npc(self.npc).unwrap()
    }

    /// The monster's actor id.
    pub fn monster_actor(&self) -> u64 {
        self.monster().actor_id.get()
    }

    /// Queues `msg` as the zone TCP input of player `c` (its admission is `c`).
    pub fn send(&mut self, c: i64, msg: TcpMessage) {
        self.inbound
            .try_send(InstanceInput::Tcp {
                character: CharacterId(c),
                admission: AdmissionId::new(u64::try_from(c).unwrap()),
                msg,
            })
            .unwrap();
    }

    /// Queues player `c`'s c2s 0x06 at the monster.
    pub fn attack(&mut self, c: i64) {
        let target = self.monster_actor();
        self.send(c, attack_request(ReplicationType::AiRep, target));
    }

    /// The effects compute would propose one tick from now for the queued inputs is not readable
    /// (the inputs are taken by the tick); the effects a tick applies are checked by their state.
    /// Applies `effects` between ticks (test support).
    pub fn apply(&mut self, effects: Vec<Effect>) {
        let mut effects = effects;
        self.instance.apply(&mut effects);
    }

    /// The unit of `unit`.
    pub fn unit(&self, unit: UnitRef) -> &ro_game::unit::Unit {
        self.instance.unit(unit).unwrap()
    }
}

/// c2s 0x06 at `actor_id` of `registry` (request flag 1, as captured).
pub fn attack_request(registry: ReplicationType, actor_id: u64) -> TcpMessage {
    TcpMessage::BasicAttackRequest(BasicAttackRequest {
        request_flag: 1,
        target_registry: registry,
        target_actor_id: actor_id,
    })
}
