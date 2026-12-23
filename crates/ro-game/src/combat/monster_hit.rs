//! A monster's hit on a player (plan Phase 3 Task 24): **no client body** (`GetDamageNpcToPlayer`
//! `0x145527090` → the stub `0x1412B4120`, `fad` §7), so K141's fallback applies and the formula is
//! HDKO's F7, `guessed (HDKO)` (`hdko/game/math/CombatMath.cpp:85-138`, `hdko-magic-engine.md` §5),
//! its constants as `content.mechanic_setting` keys ([`MonsterHitGuess`]):
//!
//! `hitB = damage × 200 / (defence + 240)` (`i64`); no landed hit when it is 0 or less; the rate
//! `hit rate / evasion` **without** the player's `+ 1.0`, one hit roll on the nine rows (stream B:
//! the roller is not a player); then `trunc(0.85 × hitB + 0.3 × RandRange(0, hitB))`
//! in `f64`, × 1.5 for a great success, at least 1.
//!
//! **A monster never misses** (observed, Phase 4 Task 38c): the roll's fail deals a normal hit. On the
//! official server about 950 swings of 16 monsters had at most 1 without a hit, where the table misses
//! at least 2 percent; the great successes (1.6 to 34 percent) fit its rows. Limit: one Rogue of
//! level 16 to 57. A player's own roll keeps its misses ([`super::damage`], [`super::skill_damage`]).
//!
//! Task 10b's fit compares F7 with the client's unit-against-non-player form (`fad` §7,
//! `0x145786CB0`); the shape the official hits taken support replaces it as `observed`.

use super::arith::{CombatError, mul_div, narrow, truncate_f64};
use super::damage::ALL_MONSTER_BONUS;
use super::hit_roll::{HitBand, get_hit_rate};
use super::settings::MonsterHitGuess;
use super::stats::CombatFields;
use crate::random_stream::UnitStreams;

/// The evasion a target without one divides by (HDKO: `targetEvade <= 0 → 1.0`).
const NO_EVASION: f32 = 1.0;

/// The damage of `monster`'s swing at `target` and the band of its roll; `streams` are the
/// monster's.
///
/// # Errors
/// [`CombatError::Overflow`] for content outside `i32`.
pub fn monster_hit(
    monster: &CombatFields,
    target: &CombatFields,
    streams: &mut UnitStreams,
    guess: &MonsterHitGuess,
) -> Result<(i32, HitBand), CombatError> {
    // The gear's, runes' and food's defence against every monster, in the form of the client's own term
    // against a player (`fad` §2.2; guessed for a monster's hit, Phase 4 Task 38c).
    let bonus = i32::from(target.defence_bonus_by_type.get(ALL_MONSTER_BONUS));
    let ac = mul_div(bonus.saturating_add(100), target.total_ac.max(0), 100)?;
    let divisor = i64::from(ac) + i64::from(guess.defence_offset);
    if divisor <= 0 {
        return Err(CombatError::Overflow);
    }
    let hit_b = narrow(i64::from(monster.total_hit) * i64::from(guess.attack_factor) / divisor)?;
    if hit_b <= 0 {
        return Ok((0, HitBand::Fail));
    }
    let evasion = if target.evasion_rate <= 0.0 {
        NO_EVASION
    } else {
        target.evasion_rate
    };
    let band = match get_hit_rate(monster.unit_type, streams, monster.hit_rate / evasion) {
        // Observed: see the module documentation.
        HitBand::Fail => HitBand::Normal,
        landed => landed,
    };
    let roll = streams.a.rand_range(0, hit_b);
    let mut damage =
        truncate_f64(guess.base_factor * f64::from(hit_b) + guess.spread_factor * f64::from(roll));
    if band == HitBand::GreatSuccess {
        damage = mul_div(damage, guess.great_percent, 100)?;
    }
    Ok((damage.max(guess.minimum_damage), band))
}
