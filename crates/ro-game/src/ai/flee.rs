//! The flee of a monster (plan Phase 3 Task 21; Rise, study S10).
//!
//! 25 rows answer a hit with Flee (the Idle configuration's `Damage` message trigger; Chicken 55006,
//! Zebra, Stag): the monster runs `flee_distance` (1000 cm) away from its attacker at the Flee
//! configuration's speed and does not fight back. What ends the flee would follow the Flee
//! configuration's triggers, but the profile carries none (every row's Flee configuration has only a
//! zero-delay `DelayTrigger`, to Idle in 1081 rows and to Flee in 23), so one leg is run and then
//! the monster returns (a registered guess; confirmed by an official hit on a monster with a flee
//! reaction that survives it). A strike during the leg is recorded in the ledger and changes nothing.

use glam::{Vec2, Vec3};
use rand::RngExt;

/// A full turn in radians (the direction of a flee from an attacker standing on the monster).
const FULL_TURN_RAD: f32 = std::f32::consts::TAU;

/// The end of a flee leg from `from`, away from an attacker at `attacker`: `distance_cm` farther in
/// the horizontal direction away from it, at the monster's height. An attacker on the monster's own
/// spot gives a seeded random direction.
pub fn flee_goal(from: Vec3, attacker: Vec3, distance_cm: f32, rng: &mut impl rand::Rng) -> Vec3 {
    let away = (from - attacker).truncate();
    let length = away.length();
    let direction = if length.is_finite() && length > 0.0 {
        away / length
    } else {
        let angle = rng.random_range(0.0..FULL_TURN_RAD);
        Vec2::new(angle.cos(), angle.sin())
    };
    let distance = if distance_cm.is_finite() {
        distance_cm.max(0.0)
    } else {
        0.0
    };
    Vec3::new(
        from.x + direction.x * distance,
        from.y + direction.y * distance,
        from.z,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::Xoshiro256PlusPlus;

    #[test]
    fn a_leg_runs_straight_away_from_the_attacker() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
        let goal = flee_goal(Vec3::new(100.0, 0.0, 30.0), Vec3::ZERO, 1000.0, &mut rng);
        assert_eq!(goal, Vec3::new(1100.0, 0.0, 30.0));
        let on_top = flee_goal(Vec3::ZERO, Vec3::ZERO, 1000.0, &mut rng);
        assert!((on_top.truncate().length() - 1000.0).abs() < 0.01);
    }
}
