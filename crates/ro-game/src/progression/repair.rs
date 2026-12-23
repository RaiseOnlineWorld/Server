//! The load-time check of a character's points (K184 (1), `docs/phase-4/skill-points.md` §5).
//!
//! A character's points obey two invariants that the client's own reset bodies keep:
//!
//! - **Skill points:** the free points (entry 0) plus the four trees (5 … 8) equal
//!   [`points::free_skill_points`] of the level (`2·L − 18` from level 10), every entry is at least
//!   0, and the entries 1 … 4, 9 and 10 are 0. Verified: the client's reset body `0x145777380`, the
//!   official captures (level 82: 6 + 60 + 68 + 2 + 10 = 146; level 57: 40 + 56 = 96) and the 48
//!   rows of `deathmatch_character_data`.
//! - **Stat points:** the free stat points plus the five stats less the class's base stats equal
//!   [`points::free_stat_points`] of the level, the free points are at least 0 and every stat lies in
//!   0 … [`points::STAT_MAXIMUM`]. Verified: the stat reset body `0x145776F20` (`fpl` §3.1) and the
//!   48 rows (290 + 212 at level 65, 290 + 312 at level 85). Only the sum is checked: the creation
//!   values of a mage (`content.class_start`) spread the same 290 points differently from the
//!   reset's base block.
//!
//! **The repair is a guessed policy** (registered, `docs/phase-3/guessed-values.md`, Phase 4 Task
//! 21b): a row that breaks an invariant gets what the client's reset would set — the skill side
//! all trees 0 and the formula's free points, the stat side the class's base stats and the formula's
//! free stat points — with a `warn` line. The official server's handling of such a row is not
//! observable. The skill bar is kept. A level above `LevelCap` or a class outside the formulas is
//! not repaired (an `error` line): there is nothing to repair it to.

use ro_content::PlayerClass;
use ro_db::SKILL_POINT_COLUMNS;
use ro_util::CharacterId;

use super::points::{self, FREE_SKILL_POINTS};
use crate::player::Stats;

/// The skill point entries that hold points: the free entry and the four trees (5 … 8).
const HOLDING_ENTRIES: [usize; 5] = [FREE_SKILL_POINTS, 5, 6, 7, 8];

/// The points of a stored character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredPoints {
    /// The five stats.
    pub stats: Stats,
    /// The free stat points.
    pub stat_points: i32,
    /// The eleven skill point entries (`skill_point0` … `skill_point10`).
    pub skill_points: [i32; SKILL_POINT_COLUMNS],
}

/// The outcome of one invariant's check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointsCheck {
    /// The points obey the invariant.
    Consistent,
    /// The points break it: `held` points (free and spent) where the level gives `expected`, or an
    /// entry outside its range.
    Broken {
        /// The free and spent points the row holds.
        held: i64,
        /// The level's total.
        expected: i64,
    },
    /// The level or the class lies outside the formula: nothing to check against.
    OutsideFormula,
}

impl PointsCheck {
    /// Whether the check found a broken row.
    pub const fn is_broken(self) -> bool {
        matches!(self, Self::Broken { .. })
    }
}

/// Checks the skill point invariant of a character of `level` holding `skill_points`.
pub fn skill_check(level: i32, skill_points: &[i32; SKILL_POINT_COLUMNS]) -> PointsCheck {
    let Ok(level) = u8::try_from(level) else {
        return PointsCheck::OutsideFormula;
    };
    let expected = i64::from(points::free_skill_points(level));
    let held: i64 = skill_points.iter().map(|v| i64::from(*v)).sum();
    let in_range = skill_points.iter().enumerate().all(|(index, value)| {
        if HOLDING_ENTRIES.contains(&index) {
            *value >= 0
        } else {
            *value == 0
        }
    });
    if in_range && held == expected {
        PointsCheck::Consistent
    } else {
        PointsCheck::Broken { held, expected }
    }
}

/// Checks the stat point invariant of a `class` of `level` holding `stats` and `stat_points`.
pub fn stat_check(level: i32, class: PlayerClass, stats: &Stats, stat_points: i32) -> PointsCheck {
    let (Ok(level), Some(base)) = (u8::try_from(level), points::class_base_stats(class)) else {
        return PointsCheck::OutsideFormula;
    };
    let expected = i64::from(points::free_stat_points(level));
    let values = stat_values(stats);
    let spent: i64 = values
        .iter()
        .zip(stat_values(&base))
        .map(|(value, base)| i64::from(*value).saturating_sub(i64::from(base)))
        .sum();
    let held = i64::from(stat_points).saturating_add(spent);
    let in_range = stat_points >= 0
        && values
            .iter()
            .all(|v| (0..=points::STAT_MAXIMUM).contains(v));
    if in_range && held == expected {
        PointsCheck::Consistent
    } else {
        PointsCheck::Broken { held, expected }
    }
}

/// The five stats in `PlayerStatType` order.
fn stat_values(stats: &Stats) -> [i32; 5] {
    [
        stats.strength,
        stats.stamina,
        stats.dexterity,
        stats.intelligence,
        stats.charisma,
    ]
}

/// The points after the load-time check, and what each check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repaired {
    /// The points to load: the stored ones, or the reset values of a broken side.
    pub points: StoredPoints,
    /// The skill side's check of the stored points.
    pub skill: PointsCheck,
    /// The stat side's check of the stored points.
    pub stat: PointsCheck,
}

/// Checks the `stored` points of a `class` of `level` under `LevelCap` `level_cap` and resets each
/// broken side (module documentation). A level above the cap (or below 0) is outside the formulas
/// on both sides and is left as it is: the client's `u8` doubling of [`points::free_skill_points`]
/// wraps from level 128, so no total exists to repair it to.
pub fn repair(level: i32, class: PlayerClass, level_cap: i64, stored: StoredPoints) -> Repaired {
    if level < 0 || i64::from(level) > level_cap {
        return Repaired {
            points: stored,
            skill: PointsCheck::OutsideFormula,
            stat: PointsCheck::OutsideFormula,
        };
    }
    let skill = skill_check(level, &stored.skill_points);
    let stat = stat_check(level, class, &stored.stats, stored.stat_points);
    let mut points = stored;
    if skill.is_broken()
        && let Ok(level) = u8::try_from(level)
    {
        points.skill_points = [0; SKILL_POINT_COLUMNS];
        if let Some(free) = points.skill_points.get_mut(FREE_SKILL_POINTS) {
            *free = i32::from(points::free_skill_points(level));
        }
    }
    if stat.is_broken()
        && let (Ok(level), Some(base)) = (u8::try_from(level), points::class_base_stats(class))
    {
        points.stats = base;
        points.stat_points = points::free_stat_points(level);
    }
    Repaired {
        points,
        skill,
        stat,
    }
}

impl Repaired {
    /// Logs what the check of `character` (of `level`) found: a `warn` line per repaired side, an
    /// `error` line per side outside the formulas, nothing for a consistent row.
    pub fn log(&self, character: CharacterId, level: i32) {
        for (side, check) in [("skill", self.skill), ("stat", self.stat)] {
            match check {
                PointsCheck::Consistent => {}
                PointsCheck::Broken { held, expected } => tracing::warn!(
                    character_id = character.0,
                    level,
                    side,
                    held,
                    expected,
                    "stored points do not match the level: reset to the level's total"
                ),
                PointsCheck::OutsideFormula => tracing::error!(
                    character_id = character.0,
                    level,
                    side,
                    "stored points not checked: the level or class is outside the formula"
                ),
            }
        }
    }
}
