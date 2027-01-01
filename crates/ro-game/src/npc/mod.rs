//! The NPCs an instance spawns (spec 9.1, 9.2; plan Phase 3 Task 18): the arena of spawned NPCs, the
//! spawn manager with its time-ordered queue, the respawn rule of the field slots and the boss rules
//! of the `bossSpawner_C` points.
//!
//! Rise decides what spawns, when and where: the spawn tables of Task 14 and the rules read from
//! Rise's Blueprint bytecode (`docs/data/event-spawn-model.md` §1.2, §3). HDKO (K138) supplied only
//! the structure: revive the same body with a reset list, stamp the respawn once, and start the
//! clocks of a new body with a random phase (`docs/phase-3/hdko-npc-ai.md` §5, §8, §10 "Task 18").
//! Not taken (study §9 item 8): HDKO's 2 m range, 15 s respawn and square scatter as defaults, and
//! "home never changes".
//!
//! On the wire (Task 20): a spawned NPC is an interest subject of its instance, a dynamic actor
//! `BP_NPC_Base_C` on UDP ([`replicated`], `zone::dynamic_actors`), its entry of s2c 0x03/0x05 on
//! TCP ([`tcp_out`]) and its movement as s2c 0x02/0x02 ([`broadcast`]).

mod arena;
mod attach;
pub(crate) mod boss;
pub mod broadcast;
mod dungeon;
mod placement;
mod queue;
pub mod replicated;
mod respawn;
mod schedule;
pub mod skill_calls;
mod spawn;
pub mod tcp_out;

pub use arena::{Npc, NpcArena, NpcInit, NpcKey, NpcLife, SpawnSlot, Vitals};
pub use attach::{AttachMode, AttachRefused, Leave, SpawnOwner};
pub use replicated::{NpcAnimationKind, NpcNet};
pub use spawn::{SpawnManager, SpawnSettings};

use ro_content::NpcTemplate;
use serde::Deserialize;
use std::num::NonZeroU32;

/// The `[npc]` section of the server configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NpcConfig {
    /// The most NPCs one instance is meant to hold (guessed, `docs/phase-3/guessed-values.md`): the
    /// boot warns when an instance's level schedules more bodies. A warning only; the bodies spawn.
    pub max_per_instance: NonZeroU32,
}

/// The height of a spawned body's location above the surface it stands on: the half height of its
/// capsule, cm; 0 for a template without one that is finite and not negative (guessed).
///
/// The column is `pawn_capsule_height` (observed, `docs/phase-4/ground-height.md` section 8): the
/// captured Gloomgongs (`capsule_height` 110, `pawn_capsule_height` 90) stand as high above the
/// grid as the monsters of 90 in both columns.
pub fn half_height_cm(template: &NpcTemplate) -> f32 {
    let half = template.pawn_capsule_height_cm;
    if half.is_finite() && half >= 0.0 {
        half
    } else {
        0.0
    }
}
