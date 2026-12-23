//! The behaviour state of a spawned NPC and the bookkeeping beside it (plan Phase 3 Task 21).
//!
//! The state is never on the wire (`BP_BehaviorComponent_C` replicates nothing but `bIsActive`,
//! `docs/phase-3/hdko-npc-ai.md` §1.3): observers see only its movement, attacks and HP. Death and
//! sleep are flags beside it ([`crate::npc::NpcLife`], and Task 31's sleep deadline): effects tick,
//! decisions stop, and the think clock is not consumed.

use std::time::Instant;

use glam::Vec3;
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;

use super::AiClocks;
use super::turns::TurnMemory;
use crate::unit::UnitRef;

/// The behaviour state of an NPC.
///
/// `Chase` and `Attack` are two server states driven by Rise's one AttackMelee (or AttackRanged)
/// configuration; `Return` has no Rise behaviour of its own (Rise goes back to Idle after the
/// give-up, `npcst` §1.4); `Flee` is Rise's Flee behaviour of the 25 rows that flee from a hit
/// (study S10).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AiState {
    /// At rest since `since`: a new or revived body starts here.
    Idle {
        /// When the rest began.
        since: Instant,
    },
    /// Walking to a random point near home (only `RandomLocation` rows wander).
    Wander {
        /// The point.
        to: Vec3,
    },
    /// Moving toward a target that is beyond its reach.
    Chase {
        /// The target.
        target: UnitRef,
        /// When the chase began.
        since: Instant,
    },
    /// Within reach of a target: one swing (or cast) per action clock.
    Attack {
        /// The target.
        target: UnitRef,
        /// When the next swing or cast may happen (the one action clock, taken from HDKO).
        next_swing_at: Instant,
    },
    /// Running away from an attacker; a fleeing monster does not fight back.
    Flee {
        /// Whom it flees from.
        from: UnitRef,
        /// Where the leg ends.
        to: Vec3,
    },
    /// Walking back to its spawn placement after a give-up, a lost target or a flee leg.
    Return {
        /// The spawn placement.
        to: Vec3,
    },
    /// A corpse, or waiting for its respawn.
    Dead,
}

impl AiState {
    /// The target of a chase or an attack.
    pub fn target(&self) -> Option<UnitRef> {
        match *self {
            Self::Chase { target, .. } | Self::Attack { target, .. } => Some(target),
            _ => None,
        }
    }

    /// Whether the state moves the body every tick (wander, chase, flee, return).
    pub fn moves(&self) -> bool {
        matches!(
            self,
            Self::Wander { .. } | Self::Chase { .. } | Self::Flee { .. } | Self::Return { .. }
        )
    }

    /// Whether the NPC is idle: at rest or wandering. Only an idle member answers a group assist.
    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Idle { .. } | Self::Wander { .. })
    }

    /// Whether `other` is the same kind of state (data aside).
    pub(crate) fn same_kind(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// A strike recorded by [`super::on_struck`] since the last think.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strike {
    /// Who struck.
    pub by: UnitRef,
    /// The damage of the strike (0 for a miss).
    pub amount: i32,
    /// When it landed.
    pub at: Instant,
}

/// A taunt's forced target (Task 31, type-7 `target_change` 1): the monster attacks `by` until
/// `until`, whoever strikes it; it lets go at its give-up distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Forced {
    /// The taunter.
    pub by: UnitRef,
    /// When the taunt ends.
    pub until: Instant,
}

/// The decision stream of one NPC: xoshiro256++ (a fixed, portable algorithm), seeded from the
/// instance's RNG at every spawn and respawn ([`AiClocks::stream_seed`]). Compute draws from a copy
/// and the think's effect writes the advanced copy back in apply, so every random choice of the AI
/// (the target switch, the pack stagger, the wander point) repeats with the instance's seed.
pub type AiRng = Xoshiro256PlusPlus;

/// The bookkeeping of the AI beside the state: clocks, the pending strike, the decision stream.
/// Reset at every spawn and respawn; written in apply only (R-ARCH-2).
#[derive(Debug, Clone, PartialEq)]
pub struct AiMemory {
    /// The spawn placement: where a return goes and around which the body wanders.
    pub home: Vec3,
    /// The spawn point's position: the slot distance (leash) is measured from it, not from the
    /// drawn placement (`npcst` §5.4 item 6, our reading of the name, registered). For a boss point
    /// with locations, the centre of the location the body was placed in.
    pub anchor: Vec3,
    /// When the next think is due; `None` before the first, which is due one random phase of the
    /// interval after the birth ([`AiClocks::think_phase`], [`AiClocks::born_at`]). The thinks keep
    /// that phase: each next think is the first phase point after the last.
    pub next_think_at: Option<Instant>,
    /// When the next wander starts; `None` before the first (one random phase of the pause after
    /// the birth, [`AiClocks::wander_phase`]).
    pub next_wander_at: Option<Instant>,
    /// When the action clock allows the next swing or cast; `None` until the first is scheduled.
    pub next_action_at: Option<Instant>,
    /// The clocks of the scripted casts and the cast that is shown (Phase 4 Task 38c).
    pub turns: TurnMemory,
    /// Whether the body fights from its ranged distance (the AttackMelee → AttackRanged switch).
    pub ranged: bool,
    /// Whether the body walks home after a give-up (the target beyond the give-up distance, or a
    /// leash break): until it is home a strike is recorded in the ledger and nothing else, and at
    /// home it heals to full (our guesses, registered) with its ledger and pending strike cleared
    /// (K171 (2): the damage before the heal earns neither loot nor experience).
    pub gave_up: bool,
    /// Whether the last think found a player inside the activity radius or the body engaged
    /// (`ro_ai_active_npcs`).
    pub active: bool,
    /// The strike recorded since the last think, if any (the latest one; HDKO coalesces too).
    pub strike: Option<Strike>,
    /// How many strikes were recorded in this body life: apply keeps a strike that arrived after the
    /// think was computed.
    pub strikes: u32,
    /// How many group assists the body answered in this body life: apply keeps an assist that
    /// arrived after the think was computed.
    pub assists: u32,
    /// When the body's position last advanced (apply only): the next step covers the time since.
    pub stepped_at: Option<Instant>,
    /// A taunt's forced target (Task 31), if one holds.
    pub forced: Option<Forced>,
    /// How many taunts the body took in this body life: apply keeps a taunt that arrived after the
    /// think was computed.
    pub taunts: u32,
    /// The decision stream.
    pub rng: AiRng,
}

impl AiMemory {
    /// The memory of a body born with `clocks` at `home` (anchored there until the instance sets the
    /// spawn point's position).
    pub fn born(clocks: &AiClocks, home: Vec3) -> Self {
        Self {
            home,
            anchor: home,
            next_think_at: None,
            next_wander_at: None,
            next_action_at: None,
            turns: TurnMemory::default(),
            ranged: false,
            gave_up: false,
            active: false,
            strike: None,
            strikes: 0,
            assists: 0,
            stepped_at: None,
            forced: None,
            taunts: 0,
            rng: AiRng::seed_from_u64(clocks.stream_seed),
        }
    }
}
