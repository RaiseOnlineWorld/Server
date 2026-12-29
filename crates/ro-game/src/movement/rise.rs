//! The vertical bound of the speed check (P9-521, K397 (2); RE8-9, `docs/phase-9/re-re8-9-jump-gravity-vertical-bound.md`).
//!
//! The horizontal check ([`super::speed`]) lets a changed client send any height. A pawn rises in three ways
//! only, and the bound is their sum over the same measurement as the horizontal allowance:
//!
//! - **one step up**: a grounded pawn walks up a ledge of at most `MaxStepHeight` (45 cm, measured) in one move;
//! - **one jump**: `JumpZVelocity` 210 cm/s against gravity 980 cm/s² (measured) reaches `v² / 2g` = 22.5 cm,
//!   and `JumpMaxCount` is 1 (no double jump);
//! - **a slope or a staircase**: it rises at most as far as it goes forward, so its rise is bounded by the
//!   horizontal allowance of the same measurement (the speed cap with its tolerance over the interval, at least
//!   the window). That a walkable floor is no steeper than 45° is the engine's default walkable angle
//!   (44.765°, not read from this client): `guessed`.
//!
//! Falling is free: gravity drives it, not the client's speed. A rise beyond the bound is refused like a move
//! beyond the speed (`InvalidPosition`); the tolerance is the horizontal check's own, so no tolerance of its own
//! is added.

use glam::Vec3;
use ro_protocol::facts;

use super::speed::{AcceptedMove, SpeedMeasure};

/// `MaxStepHeight`, cm (measured).
const MAX_STEP_HEIGHT_CM: f64 = facts::PAWN_MOVEMENT_MAX_STEP_HEIGHT_CM as f64;
/// `JumpZVelocity`, cm/s (measured).
const JUMP_Z_VELOCITY_CM_PER_S: f64 = facts::PAWN_MOVEMENT_JUMP_Z_VELOCITY_CM_PER_S as f64;
/// The pawn's gravity, cm/s² (measured).
const GRAVITY_CM_PER_S2: f64 = facts::PAWN_MOVEMENT_GRAVITY_CM_PER_S2 as f64;
/// The `2` of `v² / 2g`.
const TWO: f64 = 2.0;

/// The apex of one jump over its launch point, cm: `v² / 2g` (22.5 cm).
pub fn jump_apex_cm() -> f64 {
    JUMP_Z_VELOCITY_CM_PER_S * JUMP_Z_VELOCITY_CM_PER_S / (TWO * GRAVITY_CM_PER_S2)
}

/// The rise a pawn gets without going forward: one step up and one jump (67.5 cm).
pub fn free_rise_cm() -> f64 {
    MAX_STEP_HEIGHT_CM + jump_apex_cm()
}

/// The rise from `from` to `next` that `measure`, the horizontal measurement from the same point, allows (module
/// documentation).
pub fn rise_limit_cm(measure: &SpeedMeasure) -> f64 {
    measure.limit_cm + free_rise_cm()
}

/// Whether the move from `from` to `next` rises more than `measure` allows. Written as "not within", so a rise
/// that is not a number is refused too; a fall never is.
pub fn rises_too_far(from: &AcceptedMove, next: Vec3, measure: &SpeedMeasure) -> bool {
    let rise = f64::from(next.z) - f64::from(from.position.z);
    let within = rise <= rise_limit_cm(measure);
    !within
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn measure(limit_cm: f64) -> SpeedMeasure {
        SpeedMeasure {
            distance_cm: 0.0,
            interval: Duration::from_secs(1),
            limit_cm,
            speed_cm_per_s: 450.0,
        }
    }

    #[test]
    fn the_jump_apex_is_the_measured_22_and_a_half_centimetres() {
        assert_eq!(jump_apex_cm(), 22.5);
        assert_eq!(free_rise_cm(), 67.5);
    }

    #[test]
    fn a_step_a_jump_and_a_slope_are_within_and_a_hover_is_not() {
        let from = AcceptedMove {
            position: Vec3::ZERO,
            at: Instant::now(),
        };
        let m = measure(562.5);
        assert!(!rises_too_far(&from, Vec3::new(0.0, 0.0, 630.0), &m));
        assert!(rises_too_far(&from, Vec3::new(0.0, 0.0, 630.5), &m));
        assert!(
            !rises_too_far(&from, Vec3::new(0.0, 0.0, -100_000.0), &m),
            "a fall is free"
        );
        assert!(rises_too_far(&from, Vec3::new(0.0, 0.0, f32::NAN), &m));
    }
}
