//! A taunt's forced target (plan Phase 3 Task 31, type-7 `target_change` 1): step 4b of a think pass
//! ([`super::think`]), split out of `think.rs` (R-RUST-12). While the taunt holds, its taunter is the
//! monster's target whatever strikes it; the monster lets go at its give-up distance ("loses its
//! attention when you're out of monster's range", the rows' description) or when the taunt ends.

use std::time::Instant;

use glam::Vec3;

use super::decide::{Limits, is_target};
use super::scan::{AiView, UnitFacts, horizontal_cm};
use super::state::AiMemory;

/// What the taunt of a monster decides in this pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Forcing {
    /// No taunt holds.
    Absent,
    /// The taunt ended, its taunter is no target any more or is beyond the give-up distance.
    Lost,
    /// The taunter is the target, `ranged` the mode it is fought in.
    Holds {
        /// The taunter.
        facts: UnitFacts,
        /// Whether the monster fights it from its ranged distance.
        ranged: bool,
    },
}

/// The taunt of `memory` for a monster at `position` at `now` (module documentation).
pub(super) fn forcing(
    memory: &AiMemory,
    view: &AiView<'_>,
    limits: &Limits,
    position: Vec3,
    now: Instant,
) -> Forcing {
    let Some(forced) = memory.forced else {
        return Forcing::Absent;
    };
    let Some(facts) = view.unit(forced.by).filter(is_target) else {
        return Forcing::Lost;
    };
    if forced.until <= now {
        return Forcing::Lost;
    }
    let target_cm = horizontal_cm(position, facts.position);
    let ranged = limits.ranged_at(target_cm);
    let from_anchor_cm = horizontal_cm(position, memory.anchor);
    if limits.give_up(ranged, target_cm, from_anchor_cm).is_some() {
        Forcing::Lost
    } else {
        Forcing::Holds { facts, ranged }
    }
}
