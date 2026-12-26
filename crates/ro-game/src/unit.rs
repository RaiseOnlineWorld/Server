//! The shared unit core of players and NPCs (spec 9.1): written once, used by every system that
//! works on units.

use crate::buff::BuffSet;
use crate::magic::{ArrowLedger, Charges, Cooldowns, OpenCast, OverTimeSlot};
use crate::movement::{EffectiveSpeed, SpeedModifiers};
use crate::npc::NpcKey;
use crate::posture::Posture;
use crate::random_stream::UnitStreams;
use glam::Vec3;
use ro_content::Nation;
use std::time::Instant;

slotmap::new_key_type! {
    /// Arena key of a player inside one instance (spec 9.2). Never used on the network or in
    /// the database: a stale key of a player who left resolves to nothing (generation check).
    pub struct PlayerId;
}

/// Reference to a unit of an instance, whatever arena it lives in (spec 9.1). Ordered (arena, then
/// key) so interest ties and visible sets iterate deterministically (spec 9.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UnitRef {
    /// A player of this instance.
    Player(PlayerId),
    /// A placed actor of the instance's level (an `NPC_C`, a chat area; Task 35). It has no
    /// [`Unit`] core yet: its position is its level placement, and interest management sees it as
    /// a subject (spec 9.5, Task 14).
    Level(LevelActorIndex),
    /// An NPC the instance spawned (Phase 3 Task 18, [`crate::npc`]): an interest subject and a
    /// dynamic actor on the wire (Task 20, `zone::dynamic_actors`).
    Npc(NpcKey),
    /// A loot box a monster's death left (Phase 3 Task 30, [`crate::loot`]): an interest subject and
    /// a dynamic actor on the wire (`DropBox_C`); no unit core, no combat.
    LootBox(crate::loot::LootBoxId),
    /// The merchant a character hired or the figure of its orders in the marketplace (Phase 6 Tasks 16b and
    /// 17, [`crate::stall::merchant`]): an interest subject and a dynamic actor on the wire; no unit core,
    /// no combat.
    Merchant(crate::social::market::MerchantKey),
    /// The pet a player summoned (Phase 4 Task 13, [`crate::pet`]): an interest subject and a dynamic
    /// actor on the wire; no unit core, so nothing attacks it, hits it or gives it a buff.
    Pet(crate::pet::PetId),
}

/// The position of a placed actor among the instance's level actors (actor-name order, fixed for
/// the instance's life).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LevelActorIndex(u32);

impl LevelActorIndex {
    /// The index `index`; `None` beyond `u32`.
    pub fn new(index: usize) -> Option<Self> {
        u32::try_from(index).ok().map(Self)
    }

    /// The position in the level actors.
    pub fn get(self) -> usize {
        // u32 always fits usize on the 32- and 64-bit targets the server builds for.
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

/// State every unit has, players and NPCs alike. Canonical for game logic (R-ARCH-4); the
/// replicated structs are projections of it, updated only in the apply phase.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    /// World position in Unreal units (f32 inside the server, spec 6.4).
    pub position: Vec3,
    /// Facing yaw in degrees.
    pub yaw_deg: f32,
    /// Current health.
    pub health: i32,
    /// Maximum health.
    pub max_health: i32,
    /// Current mana.
    pub mana: i32,
    /// Maximum mana.
    pub max_mana: i32,
    /// The movement mode and every speed modifier (K96).
    pub speed: SpeedModifiers,
    /// The last accepted SmoothSync state's velocity, movement mode and timestamps (Phase 2 Task
    /// 21): what the movement broadcast carries besides position and yaw.
    pub motion: Motion,
    /// Whose side the unit is on (spec 9.1): a player's nation from its entry, a spawned monster's
    /// [`Faction::MONSTER`].
    pub faction: Faction,
    /// Alive or dead (Phase 3; Task 26 fills the player's death).
    pub life: Life,
    /// The combat bookkeeping (Tasks 24 and 25 fill it).
    pub combat: CombatState,
    /// The active buffs and debuffs (Task 28): one entry per `BuffType`.
    pub buffs: BuffSet,
    /// Standing or sitting (Task 29).
    pub posture: Posture,
    /// The client's two random streams of the unit (Task 24; `fad` §5, `fpl` §7): seeded from the
    /// instance's injected RNG at the spawn and at the entry, kept across a respawn (the same
    /// actor), advanced only in apply.
    pub streams: UnitStreams,
    /// When the unit's next regeneration tick is due (Task 29, [`crate::regen`]): started at a
    /// player's entry and a monster's spawn, restarted by every tick and by a sit, written in apply
    /// only; `None` for a unit that does not regenerate.
    pub next_regen_at: Option<Instant>,
}

/// Whose side a unit is on (spec 9.1 "nation/faction"). The target rules of Task 24 read it with
/// the zone's PvP rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Faction(pub Nation);

impl Faction {
    /// A spawned monster's faction: `Nation::None` (3), the nation every captured monster entry of
    /// s2c 0x03/0x05 carries (`docs/phase-3/observation-offline.md` §3: Chicken, Beast, Manki,
    /// Monkster; observed).
    pub const MONSTER: Self = Self(Nation::None);
}

/// Whether a unit lives (Phase 3). An NPC's corpse and respawn wait are [`crate::npc::NpcLife`];
/// this is the state every combat system reads, players and NPCs alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Life {
    /// Alive.
    #[default]
    Alive,
    /// Dead since `since` (the tick's time of the death's apply).
    Dead {
        /// When the unit died.
        since: Instant,
    },
}

/// The combat bookkeeping of a unit (study S34). Changed only in apply (R-ARCH-2).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CombatState {
    /// The target of the last accepted basic-attack request (c2s 0x06, Task 24).
    pub target: Option<UnitRef>,
    /// The target of server-side swings; filled only if session A (`#a2`) shows them.
    pub auto_attack: Option<UnitRef>,
    /// When the unit's last basic hit landed: the weapon-interval check of Task 24.
    pub last_basic_hit_at: Option<Instant>,
    /// When the unit last took damage.
    pub last_damage_taken_at: Option<Instant>,
    /// When the unit last dealt damage.
    pub last_damage_dealt_at: Option<Instant>,
    /// When the rune critical is ready again (`OPEN(+0x1BF8)`, `fad` §2.6; Task 24).
    pub rune_critical_ready_at: Option<Instant>,
    /// The skill cooldowns (Task 25): when each skill is ready again.
    pub cooldowns: Cooldowns,
    /// The cast-bar skill the client opened with phase 1 (Task 25, D-11).
    pub open_cast: Option<OpenCast>,
    /// The over-time effects on the unit (Task 25, F11), each with its owner.
    pub over_time: Vec<OverTimeSlot>,
    /// The paid arrows in flight (Task 25's projectile ledger).
    pub arrows: ArrowLedger,
    /// The charges of the unit's triggers (Task 25).
    pub charges: Charges,
    /// The stamps of the low-HP set-item triggers (Phase 4 Task 12).
    pub low_hp: crate::regen::LowHpStamps,
    /// The unit's stealth (Task 31, [`crate::magic::type9`]): monsters and hostile targeting skip
    /// it until it is detected.
    pub stealth: Option<crate::magic::type9::Stealth>,
    /// The unit's detection of stealthed units (Task 31, `Sharp Eye`).
    pub detection: Option<crate::magic::type9::Detection>,
    /// The duel of a player (Phase 7 Task 19, [`crate::duel`]): who may harm and help it.
    pub duel: Option<crate::duel::DuelTie>,
    /// The side of a player in the room of an event (Phase 7 Task 6, [`crate::event::side`]).
    pub event_side: Option<crate::event::side::EventSide>,
    /// The anger gauge of a player (Phase 7 Task 20).
    pub anger: crate::combat::anger::AngerGauge,
    /// Until when the unit cannot be blinded again ([`crate::magic::debuff::BLIND_IMMUNITY`]).
    pub blind_free_at: Option<Instant>,
}

/// The last accepted SmoothSync state of a moving unit beyond its position and yaw (Phase 2 Task 21,
/// [`crate::movement::broadcast`]). Changed in apply only (R-ARCH-2).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Motion {
    /// Velocity in cm/s, as the last state that carried one reported it (quantized by the client).
    pub velocity: Option<Vec3>,
    /// Movement mode of the last state that carried one.
    pub movement_mode: Option<ro_protocol::enums::EMovementMode>,
    /// The mover's owner timestamp of the last broadcast state; a later state must be newer.
    pub owner_timestamp: Option<f64>,
    /// The mover's world time of the last broadcast state.
    pub world_time_s: Option<f64>,
}

impl Motion {
    /// Whether the last reported velocity is not 0.
    pub fn is_moving(&self) -> bool {
        self.velocity.is_some_and(|v| v.length_squared() > 0.0)
    }

    /// Whether the last reported movement mode is falling (a jump or a fall).
    pub fn is_falling(&self) -> bool {
        self.movement_mode == Some(ro_protocol::enums::EMovementMode::MoveFalling)
    }
}

impl Unit {
    /// Whether the unit is hidden from `viewer` (Task 31): it is stealthed, and no detection of the
    /// viewer reaches it ([`crate::magic::type9::Detection::radius_cm`]). A monster never detects.
    pub fn hidden_from(&self, viewer: &Unit) -> bool {
        self.combat.stealth.is_some()
            && viewer.combat.detection.is_none_or(|detection| {
                // A detection's radius is far below 2^24 cm: exact in f32.
                self.position.distance(viewer.position) > detection.radius_cm as f32
            })
    }

    /// Forgets the last accepted SmoothSync state (velocity, movement mode, timestamps), so the
    /// mover's next state starts a new owner timestamp baseline. The hook a server-side position set
    /// calls in apply (Task 22 `server_set_position`): after a teleport the client's clock may
    /// restart, and a frozen baseline would refuse every later state (Task 21 concern 2).
    pub fn reset_motion(&mut self) {
        self.motion = Motion::default();
    }

    /// The effective movement speed: the base of the movement mode and every active modifier
    /// (K96, [`SpeedModifiers::effective`]). The speed check never uses a fixed base speed.
    pub fn effective_speed(&self) -> EffectiveSpeed {
        self.speed.effective()
    }

    /// Whether a buff or debuff of `kind` runs on the unit at `now`.
    pub fn holds_buff(&self, kind: crate::buff::BuffType, now: Instant) -> bool {
        self.buffs.get(kind).is_some_and(|b| b.ends_at > now)
    }

    /// Whether a stun or a freeze holds the unit at `now` (Task 28): it can neither attack nor cast
    /// (Task 24's first gate, Task 25's gate 3), and a monster neither moves nor swings, until the
    /// lock entry's own end. The movement of a player follows the freeze slot instead
    /// ([`crate::movement::SpeedModifiers::freeze`]), which a speed removal clears like the client;
    /// that release never frees the actions (review I-1).
    pub fn is_frozen(&self, now: Instant) -> bool {
        self.buffs
            .iter()
            .any(|b| b.kind.is_lock() && b.ends_at > now)
    }

    /// Whether a blind (`BuffType` 20) holds the unit at `now`: until the blind ends it casts no skill (K281) and
    /// makes no basic attack (K282), a player and a monster alike; a player may still use an item (K282).
    pub fn is_blinded(&self, now: Instant) -> bool {
        self.holds_buff(crate::buff::BuffType::BLIND, now)
    }
}

/// Access to the [`Unit`] core of an entity (spec 9.1), so systems written against units work for
/// every entity type.
pub trait AsUnit {
    /// The unit core.
    fn unit(&self) -> &Unit;
    /// The unit core, mutable. Called only from the apply phase (R-ARCH-2).
    fn unit_mut(&mut self) -> &mut Unit;
}

/// The runtime actor id of a unit (K94 P5, `docs/phase-1/blockers.md` "K94 P5"): the `actor_id` of
/// the zone TCP messages and, for a player's pawn, its replicated `IRep`. Allocated by the instance
/// for every entry ([`crate::instance::ActorIdAllocator`]); never stored in the database.
///
/// Held as the non-negative `i64` of `IRep`, so the same value fits the TCP `u64` and the UDP
/// `IRep` (`i64`) without a fallible conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActorId(i64);

impl ActorId {
    /// The id `value`; `None` above `i64::MAX` (it would not fit `IRep`).
    pub fn new(value: u64) -> Option<Self> {
        i64::try_from(value).ok().map(Self)
    }

    /// The value of the TCP `actor_id` fields.
    pub const fn get(self) -> u64 {
        // Never negative: `new` is the only constructor.
        self.0.unsigned_abs()
    }

    /// The value of the pawn's replicated `IRep` (`int64`): the same number.
    pub const fn irep(self) -> i64 {
        self.0
    }
}
