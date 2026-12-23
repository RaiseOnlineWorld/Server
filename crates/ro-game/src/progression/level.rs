//! The level-up step (plan Phase 3 Task 27): server code with no client body (`LevelChangeJump` is a
//! stub, `fpl` §1.4), so its rules are the data's and are registered.
//!
//! - The counter restarts at every level (`content.level_exp`: a level-57 character holds 16,994,247
//!   of 53,177,947): a gain that fills the level's maximum moves to the next level and carries the
//!   rest. **One gain raises one level, however large the rest is** (observed, official recording
//!   2026-12-22: a quest's 461,210,719 at level 20 left level 21 with 461,190,514, and each of the
//!   next three gains raised one more); the rest is kept whole, above the new level's maximum too, and
//!   nothing rises between two gains.
//! - The highest level is the setting `LevelCap` (K139, 85), never a literal; `content.level_exp`
//!   keeps levels 1 … 100, so raising the setting lets the table's levels through.
//! - At the cap the counter stops at the cap's maximum (`InitMaxExpValue`: the awake row at the cap
//!   with an awake level); the rest of a gain is discarded, and a counter already above the maximum
//!   keeps its value (registered, `blk3` R3-09: the official behaviour at the cap is not observed). A
//!   gain that reaches the cap cuts the whole rest there, also what was held before it.
//! - Each level adds the step of the ported totals ([`points::free_stat_points`],
//!   [`points::free_skill_points`]): 3 stat points up to level 60 and 5 above, 2 skill points from
//!   level 10, so a reset always lands on the formula.
//! - A death loss lowers the counter, never below 0 and never a level ([`lose`], K142); it is a share
//!   of the level's maximum, also when the counter is above it.

use ro_content::LevelTable;
use ro_util::Exp;

use super::points;
use crate::player::Player;

/// A player's level, counter and free points after a gain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelOutcome {
    /// The level.
    pub level: i32,
    /// The experience counter of that level.
    pub exp: Exp,
    /// The free stat points.
    pub stat_points: i32,
    /// The free skill points (`skill_point0`).
    pub skill_points: i32,
    /// The part of the gain the counter took: the gain less what the level cap discarded.
    pub credited: Exp,
}

impl LevelOutcome {
    /// The levels `self` is above `before`.
    pub fn levels_gained(&self, before: i32) -> i32 {
        self.level.saturating_sub(before)
    }
}

/// `player` after gaining `gain` (0 or more) under `LevelCap` `level_cap` with the level maxima of
/// `levels` (module documentation). The arithmetic saturates: a gain never wraps the counter.
pub fn apply(player: &Player, gain: Exp, levels: &LevelTable, level_cap: i64) -> LevelOutcome {
    let mut level = player.level;
    let mut stat_points = player.stat_points;
    let mut skill_points = player.free_skill_points();
    let gain = Exp(gain.0.max(0));
    let mut exp = Exp(player.exp.0.max(0).saturating_add(gain.0));
    let mut discarded: i64 = 0;
    let maximum_of = |level| levels.maximum_experience(level, player.awake_level, level_cap);
    // Without a row for the level (the table ends) the counter keeps what it has.
    if i64::from(level) < level_cap
        && let Some(maximum) = maximum_of(level).filter(|maximum| exp.0 >= maximum.0)
        && let (Ok(from), Ok(to)) = (u8::try_from(level), u8::try_from(level.saturating_add(1)))
    {
        exp = Exp(exp.0.saturating_sub(maximum.0));
        level = level.saturating_add(1);
        stat_points = stat_points.saturating_add(
            points::free_stat_points(to).saturating_sub(points::free_stat_points(from)),
        );
        skill_points = skill_points.saturating_add(
            i32::from(points::free_skill_points(to))
                .saturating_sub(i32::from(points::free_skill_points(from))),
        );
    }
    if i64::from(level) >= level_cap
        && let Some(maximum) = maximum_of(level)
    {
        let excess = exp.0.saturating_sub(maximum.0).max(0);
        discarded = excess.min(gain.0);
        // At the cap before the gain only its own excess goes: a counter already above the maximum (a
        // lowered cap, another awake row) is never lowered by a gain (review m-1). A gain that reaches the
        // cap ends with at most the maximum, whatever rest the levels below had carried.
        let cut = if level == player.level {
            discarded
        } else {
            excess
        };
        exp = Exp(exp.0.saturating_sub(cut));
    }
    LevelOutcome {
        level,
        exp,
        stat_points,
        skill_points,
        credited: Exp(gain.0.saturating_sub(discarded).max(0)),
    }
}

/// The counter after a death loss of `loss` (K142): never below 0, never a level.
pub fn lose(current: Exp, loss: Exp) -> Exp {
    Exp(current.0.saturating_sub(loss.0.max(0)).max(0))
}
