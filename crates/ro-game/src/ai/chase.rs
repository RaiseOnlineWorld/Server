//! Movement and the action cadence of a monster (plan Phase 3 Task 21; D-5, `npcst` §3.3, §4.3).
//!
//! **Movement.** The canonical position advances every tick by speed × dt toward the state's goal
//! (never in think-interval hops): compute emits [`crate::effect::Effect::NpcMove`] with the goal
//! and the speed, apply steps the unit ([`advance`]). A chase stops at the stand-off, the profile's
//! `attack_melee_distance` (its `attack_ranged_distance` beyond the ranged switch); a return walks to
//! the spawn placement at the chase speed (`idle_maximum_slot_speed`'s unit is open, M-7,
//! registered); only `RandomLocation` rows wander. The speed of each state is its behaviour
//! configuration's `movement_speed` in cm/s: Task 20's walk of the captured monster states shows
//! the velocity in cm/s and the wander states at 300 cm/s, Idle's `movement_speed` 300 (M-1). Height
//! without a navmesh (M-6, registered): a step moves the height toward the goal's in proportion to
//! the horizontal way it covers, so a chase blends toward the target's height and an idle body stays
//! at its spawn height. HDKO's step clamp, body blocking, wander pause and radius are not taken.
//!
//! **Cadence.** One action clock for a swing and a cast (taken from HDKO, `Monster.cpp:743, :828`):
//! the interval is the stat row's attack delay; the first swing of a body waits a seeded random part
//! of one think interval so that a pack does not strike in one pass (adapted from HDKO's
//! `constants/Npc.h:16-24`, no new key); HDKO's jitter per swing is not taken. A skill takes the place of
//! a swing's hit ([`super::turns`]).

use std::time::{Duration, Instant};

use glam::Vec3;
use rand::RngExt;
use ro_content::{AiProfile, CastRange, RawAiDelay, RawAiSpeed};

use crate::movement::{SpeedModifiers, SpeedSlot};

/// How far inside its reach a chase stops, cm. Not a game value: a world position in `f32` holds
/// about 0.016 cm at Rise's coordinates (2^-6 near 200 000 cm) and every Rise distance is a whole
/// number of centimetres, so one centimetre absorbs the rounding of the stand-off point and the
/// reach check after the chase sees the target inside `attack_melee_distance`.
pub const ARRIVAL_SLACK_CM: f32 = 1.0;

/// Centimetres in a metre (a skill's `cast_range` is in metres).
const CM_PER_METRE: f32 = 100.0;

/// A behaviour configuration's `movement_speed` in whole cm/s; `None` for a speed that is missing,
/// not finite or not positive (the body then stands).
pub fn speed_cm_s(raw: Option<RawAiSpeed>) -> Option<u32> {
    let speed = f64::from(raw?.0).round();
    if !(speed.is_finite() && speed >= 1.0) {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "integral, at least 1 and clamped to the u32 range"
    )]
    let whole = speed.min(f64::from(u32::MAX)) as u32;
    Some(whole)
}

/// The chase speed (the AttackMelee configuration's, or the AttackRanged one's in ranged mode),
/// which the return uses too.
pub fn chase_speed(profile: &AiProfile, ranged: bool) -> Option<u32> {
    if ranged {
        speed_cm_s(profile.speeds.attack_ranged)
    } else {
        speed_cm_s(profile.speeds.attack_melee)
    }
}

/// The reach of the current mode: `attack_melee_distance`, or `attack_ranged_distance` in ranged
/// mode.
pub fn reach_cm(profile: &AiProfile, ranged: bool) -> f32 {
    if ranged {
        profile.ranged_distance_cm
    } else {
        profile.melee_distance_cm
    }
}

/// The speed of a monster's step whose behaviour runs at `speed_cm_s` under the modifiers of its buffs: the
/// percent of the speed slot, as for a player (`SpeedPercend`). That a slow takes its whole percent from a
/// monster, a boss too, is guessed. A stun stops the step before this is asked (`apply_npc_move`).
pub fn step_speed(speed_cm_s: u32, modifiers: &SpeedModifiers) -> u32 {
    /// The percent base.
    const PERCENT: u64 = 100;
    match modifiers.slot {
        SpeedSlot::Neutral => speed_cm_s,
        SpeedSlot::Percent(percent) => {
            let scaled = u64::from(speed_cm_s).saturating_mul(u64::from(percent)) / PERCENT;
            u32::try_from(scaled).unwrap_or(u32::MAX)
        }
    }
}

/// One step from `from` toward `goal` at `speed_cm_s` for `dt` (D-5): the horizontal way is
/// speed × dt, never past the goal; the height moves toward the goal's in proportion.
pub fn advance(from: Vec3, goal: Vec3, speed_cm_s: u32, dt: Duration) -> Vec3 {
    let way = (goal - from).truncate();
    let distance = way.length();
    #[expect(
        clippy::cast_precision_loss,
        reason = "a speed far below 2^24 cm/s is exact in f32"
    )]
    let step = speed_cm_s as f32 * dt.as_secs_f32();
    if !(distance.is_finite() && step.is_finite()) || distance <= step {
        return goal;
    }
    let fraction = step / distance;
    Vec3::new(
        from.x + way.x * fraction,
        from.y + way.y * fraction,
        from.z + (goal.z - from.z) * fraction,
    )
}

/// The stand-off point of a chase from `from` toward a target at `target`: on the line between them,
/// `reach_cm` (less [`ARRIVAL_SLACK_CM`]) from the target, at the target's height; `from` itself
/// when it already stands that close.
pub fn stand_off(from: Vec3, target: Vec3, reach_cm: f32) -> Vec3 {
    let away = (from - target).truncate();
    let distance = away.length();
    let stop = (reach_cm - ARRIVAL_SLACK_CM).max(0.0);
    if !distance.is_finite() || distance <= stop {
        return from;
    }
    let direction = away / distance;
    Vec3::new(
        target.x + direction.x * stop,
        target.y + direction.y * stop,
        target.z,
    )
}

/// Whether a body at `at` has reached `goal`: exactly, because the last step of a walk lands on the
/// goal itself ([`advance`]), so a body never rests a fraction of a centimetre short of home.
pub fn arrived(at: Vec3, goal: Vec3) -> bool {
    at.truncate() == goal.truncate()
}

/// The yaw (degrees, UE: `atan2(y, x)`) of the way from `from` to `to`; `None` without a horizontal
/// way. A moving monster faces its velocity (Task 20's walk of the captures, M-4).
pub fn heading_deg(from: Vec3, to: Vec3) -> Option<f32> {
    let way = (to - from).truncate();
    (way.length_squared() > 0.0).then(|| way.y.atan2(way.x).to_degrees())
}

/// When the first swing of a body may happen after it came within reach at `now`: a seeded random
/// part of one think interval later (the pack stagger).
pub fn first_swing_at(now: Instant, scan_interval: Duration, rng: &mut impl rand::Rng) -> Instant {
    let interval_ms = u64::try_from(scan_interval.as_millis()).unwrap_or(u64::MAX);
    let delay = if interval_ms == 0 {
        0
    } else {
        rng.random_range(0..interval_ms)
    };
    now.checked_add(Duration::from_millis(delay)).unwrap_or(now)
}

/// The action clock after a swing or a cast at `now` that was due at `due`: one interval after the
/// due time (so the think grid does not stretch the interval), but never sooner than one interval
/// after `now` when the swing came more than an interval late.
pub fn next_action_at(due: Instant, now: Instant, interval: Duration) -> Instant {
    match due.checked_add(interval) {
        Some(next) if next > now => next,
        _ => now.checked_add(interval).unwrap_or(now),
    }
}

/// A delay of the AI tables read as seconds (unit open, `npcst` M-7 and O-4, registered); `None` for
/// a value that is not finite or negative.
pub fn delay_of(raw: RawAiDelay) -> Option<Duration> {
    Duration::try_from_secs_f32(raw.0).ok()
}

/// A skill's range in cm: a skill of the caster or the weapon reaches as far as `reach_cm`, "any
/// distance" everywhere.
pub fn skill_range_cm(range: CastRange, reach_cm: f32) -> f32 {
    match range {
        CastRange::SelfOrWeapon => reach_cm,
        CastRange::Metres(metres) => metres * CM_PER_METRE,
        CastRange::Any => f32::INFINITY,
    }
}

#[cfg(test)]
mod tests {
    use super::super::scan::horizontal_cm;
    use super::*;

    #[test]
    fn a_step_never_passes_its_goal_and_blends_the_height() {
        let from = Vec3::new(0.0, 0.0, 100.0);
        let goal = Vec3::new(1000.0, 0.0, 200.0);
        let step = advance(from, goal, 700, Duration::from_millis(500));
        assert_eq!(step, Vec3::new(350.0, 0.0, 135.0));
        assert_eq!(advance(from, goal, 700, Duration::from_secs(5)), goal);
    }

    #[test]
    fn the_stand_off_lies_inside_the_reach() {
        let target = Vec3::new(1000.0, 0.0, 50.0);
        let goal = stand_off(Vec3::ZERO, target, 500.0);
        assert!(horizontal_cm(goal, target) <= 500.0);
        assert_eq!(goal.z, 50.0);
        let near = Vec3::new(700.0, 0.0, 0.0);
        assert_eq!(stand_off(near, target, 500.0), near);
    }

    #[test]
    fn the_action_clock_follows_the_due_time() {
        let t0 = Instant::now();
        let interval = Duration::from_millis(1000);
        let due = t0;
        let late = t0 + Duration::from_millis(200);
        assert_eq!(next_action_at(due, late, interval), t0 + interval);
        let very_late = t0 + Duration::from_millis(1500);
        assert_eq!(
            next_action_at(due, very_late, interval),
            very_late + interval
        );
    }
}
