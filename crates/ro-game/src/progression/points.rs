//! The client's point formulas (`fpl` §3, verified from the bodies, K141) and the checks of the
//! point requests.
//!
//! **Ported** (each a named constant beside its body, D-7 porting rule 6):
//!
//! - [`free_stat_points`]: `AllPointChange` `0x145776F20` (`fpl` §3.1): `L × 2 + 7 + L` up to level
//!   60, `L × 4 − 113 + L` above, in `i32`. Captured anchors: P57 178, P82 297.
//! - [`free_skill_points`]: `AllSkillPointChange` `0x145777380` (`fpl` §3.2): 0 below level 10, else
//!   `L × 2 − 18` in `u8`.
//! - [`class_base_stats`]: the five base stats a full reset sets per class category (`fpl` §3.1).
//! - [`stat_reset_gate`] and [`ResetCode`]: the stat reset's gates in the body's order and its result
//!   codes (`fpl` §3.1).
//! - [`SkillResetCode`]: the skill reset's result codes (`0x145777380`, read 2026-12-19, K184:
//!   `docs/phase-4/re-skill-points.md`).
//! - [`reset_cost`]: `0x1457CAE90` (stats) / `0x1457CAA90` (skills) (`fpl` §3.3).
//! - [`spend_skill`]: `MMONativePlayer_SkillPointPlus_ApplyAndCaps` `0x1457C24B0` (the body behind
//!   `SkillPointChangeServer`, read 2026-12-19, K184): a tree (5 … 8), a free point, fewer points
//!   than the level in the tree, no base class (`class % 100` 1 … 4), the master tree only for
//!   `class % 100` in 6, 8, 10, 12 and below `min(LevelCap − 60, level − 60)`, nothing in a
//!   death match or a snow war.
//!
//! **Guessed** (register rows): the checks of a single stat point and of the presets (no body), and
//! that a preset only adds points (it never lowers a stat or a category, so it is never a free
//! reset).

use ro_content::PlayerClass;
use ro_protocol::enums::{PlayerStatType, SkillPointCategory};
use ro_util::Gold;

use crate::player::stats::class_category;
use crate::player::{Player, Stats};

/// The level from which a level adds 5 stat points instead of 3 (`AllPointChange`: `0x3C < L`).
pub const STAT_POINTS_BREAK_LEVEL: i32 = 60;
/// The level from which skill points exist (`AllSkillPointChange`: `L < 10` clears them).
pub const SKILL_POINTS_FROM_LEVEL: u8 = 10;
/// `AllSkillPointChange`: the free skill points are `L × 2 − 18`.
const SKILL_POINTS_OFFSET: u8 = 18;
/// The highest value of a base stat: `m_bStrStats … m_bChaStats` are `u8` (`fpl` §3.1).
pub const STAT_MAXIMUM: i32 = 255;
/// The index of the free (unspent) skill points in the skill point array (`+0x30DC`,
/// `SkillPointCategory::SkillPointFree`).
pub const FREE_SKILL_POINTS: usize = 0;

/// The four categories a skill point goes into (`SkillPointCategory` 5 … 8), in the order of the
/// preset's pages (`PointPage1` … `PointPage4`).
pub const CATEGORIES: [SkillPointCategory; 4] = [
    SkillPointCategory::SkillPointCat1,
    SkillPointCategory::SkillPointCat2,
    SkillPointCategory::SkillPointCat3,
    SkillPointCategory::SkillPointMaster,
];

/// The reset cost is 0 below this level (`0x1457CAE90`: `L < 45`).
pub const RESET_FREE_BELOW_LEVEL: u8 = 45;
/// From this level the reset cost is raised (`L >= 60`: `× 1.6f`).
pub const RESET_RAISED_FROM_LEVEL: u8 = 60;
/// `(f32)L × 2.5f`.
const RESET_LEVEL_FACTOR: f32 = 2.5;
/// The exponent `3.2f` (`0x404CCCCD`).
const RESET_EXPONENT: f32 = 3.2;
/// The raise `1.6f` from level 60.
const RESET_RAISE_FACTOR: f32 = 1.6;
/// The inventory item the reset's payment consumes before gold (`0x1457CCC30`: `810410600`,
/// `0x304DE268`).
pub const RESET_ITEM: ro_util::ItemId = ro_util::ItemId(810_410_600);

/// The free stat points of a character of `level` with no point spent (`AllPointChange`,
/// `fpl` §3.1).
pub fn free_stat_points(level: u8) -> i32 {
    let l = i32::from(level);
    if l > STAT_POINTS_BREAK_LEVEL {
        // `L × 4 − 113 + L` (`-0x71`).
        l.saturating_mul(4).saturating_sub(113).saturating_add(l)
    } else {
        // `L × 2 + 7 + L`.
        l.saturating_mul(2).saturating_add(7).saturating_add(l)
    }
}

/// The free skill points of a character of `level` with no point spent (`AllSkillPointChange`,
/// `fpl` §3.2): `u8` arithmetic as the body's.
pub fn free_skill_points(level: u8) -> u8 {
    if level < SKILL_POINTS_FROM_LEVEL {
        return 0;
    }
    // The body's `u8` arithmetic wraps (porting rule 3): the doubling wraps from level 128, far
    // above any level the cap lets through.
    level.wrapping_mul(2).wrapping_sub(SKILL_POINTS_OFFSET)
}

/// The five base stats a full reset sets for `class` (its class category, `fpl` §3.1); `None` for a
/// class outside the four categories.
pub fn class_base_stats(class: PlayerClass) -> Option<Stats> {
    // The stores of the body, little-endian from `+0x12CC` (`fpl` §3.1 table).
    let [strength, stamina, dexterity, intelligence, charisma] =
        match class_category(u8::from(class)) {
            1 => [70, 70, 60, 50, 40],
            2 => [60, 55, 70, 55, 50],
            3 => [50, 40, 50, 80, 70],
            4 => [50, 60, 55, 75, 50],
            _ => return None,
        };
    Some(Stats {
        strength,
        stamina,
        dexterity,
        intelligence,
        charisma,
    })
}

/// The result codes of the stat reset (`AllPointChangeClinet.succes`, `fpl` §3.1, verified).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetCode {
    /// The reset was done.
    Done,
    /// An equipped item's row asks for a base stat (`ReqStr` … `ReqCha` not 0).
    RequiredStats,
    /// The level is above the highest level (`LevelCap`).
    AboveLevelCap,
    /// The payment was refused.
    PaymentRefused,
    /// The reset is switched off for the character or the server, or a special mode runs.
    Disabled,
}

impl ResetCode {
    /// The code on the wire.
    pub const fn code(self) -> u8 {
        match self {
            Self::Done => 0,
            Self::RequiredStats => 1,
            Self::AboveLevelCap => 2,
            Self::PaymentRefused => 4,
            Self::Disabled => 5,
        }
    }
}

/// The result codes of the skill reset (`AllSkillPointChangeClinet.succes`): the values the reset
/// body `0x145777380` leaves in `dil` before it sends `AllSkillPointChangeClinet(code, free)`
/// (`0x1454EFCF0`) on every path (read 2026-12-19, K184; verified).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillResetCode {
    /// The reset was done: free `L × 2 − 18`, the trees cleared, the skill bar emptied.
    Done,
    /// The level is below [`SKILL_POINTS_FROM_LEVEL`]: every entry cleared, nothing paid.
    BelowSkillLevel,
    /// No tree (entries 1 … 8) holds a point and the free points are not 0: nothing to reset.
    NothingToReset,
    /// The payment was refused.
    PaymentRefused,
    /// The reset is switched off for the character or the server, or a death match or a snow war
    /// runs.
    Disabled,
}

impl SkillResetCode {
    /// The code on the wire.
    pub const fn code(self) -> u8 {
        match self {
            Self::Done => 0,
            Self::BelowSkillLevel => 1,
            Self::NothingToReset => 2,
            Self::PaymentRefused => 3,
            Self::Disabled => 4,
        }
    }
}

/// The entries the skill reset reads as held points (`0x145777380` sums `+0x30DD … +0x30E4`): every
/// entry from 1 to 8, not only the four trees.
pub const SKILL_RESET_HELD: std::ops::RangeInclusive<usize> = 1..=8;

/// What the stat reset's gates read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetCheck {
    /// The reset is switched off: the character switch `+0x2D89` or the server switch `0x14C48DFDB`
    /// (neither exists yet: `false`), or a death match or a snow war runs (the instance's
    /// `special_mode`, from the server's events).
    pub disabled: bool,
    /// An equipped item's row has a non-zero `ReqStr` … `ReqCha`.
    pub worn_requires_stats: bool,
    /// The character's level.
    pub level: i32,
    /// `LevelCap` (K139).
    pub level_cap: i64,
}

/// The stat reset's gates in the body's order (`fpl` §3.1); the payment (code 4) is the caller's.
///
/// # Errors
/// The first gate's [`ResetCode`].
pub fn stat_reset_gate(check: ResetCheck) -> Result<(), ResetCode> {
    if check.disabled {
        return Err(ResetCode::Disabled);
    }
    if check.worn_requires_stats {
        return Err(ResetCode::RequiredStats);
    }
    if i64::from(check.level) > check.level_cap {
        return Err(ResetCode::AboveLevelCap);
    }
    Ok(())
}

/// The cost of a reset (`0x1457CAE90` stats, `0x1457CAA90` skills; `fpl` §3.3): 0 below level 45 or
/// with a premium whose free redistribution is 1 (`free_redistribution`), else `trunc(powf((f32)L × 2.5f, 3.2f))`, `× 1.6f` from level 60, at least 0. The port uses
/// `f32::powf`; the specification's vectors were computed with a double `pow` and may differ by one.
pub fn reset_cost(level: u8, free_redistribution: bool) -> Gold {
    if level < RESET_FREE_BELOW_LEVEL || free_redistribution {
        return Gold(0);
    }
    let mut cost = truncate_f32((f32::from(level) * RESET_LEVEL_FACTOR).powf(RESET_EXPONENT));
    if level >= RESET_RAISED_FROM_LEVEL {
        cost = truncate_f32(i32_to_f32(cost) * RESET_RAISE_FACTOR);
    }
    Gold(i64::from(cost.max(0)))
}

/// `cvttss2si`: an `f32` truncated toward zero; NaN and values outside `i32` give `i32::MIN` (the
/// instruction's "integer indefinite"), as the body's conversion does.
fn truncate_f32(value: f32) -> i32 {
    const LIMIT: f32 = 2_147_483_648.0;
    if value.is_nan() || !(-LIMIT..LIMIT).contains(&value) {
        return i32::MIN;
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a finite value inside the i32 range (checked above), truncated as cvttss2si"
    )]
    let whole = value as i32;
    whole
}

/// `cvtsi2ss`: an `i32` as the nearest `f32` (the body's `(f32)c`).
fn i32_to_f32(value: i32) -> f32 {
    #[allow(
        clippy::cast_precision_loss,
        reason = "the body's own conversion: an i32 rounded to the nearest f32"
    )]
    let float = value as f32;
    float
}

/// Why a point request is refused; nothing changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PointRefusal {
    /// `TypeValue` names no stat (`PlayerStatType` 0 … 4).
    #[error("unknown stat {0}")]
    UnknownStat(u8),
    /// `TypeValue` names no skill category a point can go into (5 … 8).
    #[error("unknown skill category {0}")]
    UnknownCategory(u8),
    /// No free point is left.
    #[error("no free point")]
    NoFreePoint,
    /// The stat is at its highest value.
    #[error("the stat is at its maximum")]
    StatAtMaximum,
    /// The class cannot use the category (no job change, or not a master class).
    #[error("the category is closed to the class")]
    CategoryClosed,
    /// The category holds as many points as the level allows.
    #[error("the category is full")]
    CategoryFull,
    /// A preset value is below the current value, or needs more points than are free.
    #[error("the preset does not fit")]
    PresetDoesNotFit,
    /// A death match or a snow war runs (`g_bDeathMatchModeActive`, `g_bSnowWarModeActive`).
    #[error("a death match or a snow war runs")]
    SpecialMode,
}

/// One stat point spent: the stat, its value after the spend and the free points left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatSpend {
    /// The stat.
    pub stat: PlayerStatType,
    /// Its value after the spend.
    pub value: i32,
    /// The free stat points left.
    pub free: i32,
}

/// The value of `stat` in `stats`; `None` for a type that is not one of the five stats.
pub fn stat_of(stats: &Stats, stat: PlayerStatType) -> Option<i32> {
    match stat {
        PlayerStatType::StatStr => Some(stats.strength),
        PlayerStatType::StatSta => Some(stats.stamina),
        PlayerStatType::StatDex => Some(stats.dexterity),
        PlayerStatType::StatInt => Some(stats.intelligence),
        PlayerStatType::StatCha => Some(stats.charisma),
        _ => None,
    }
}

/// `stats` with `stat` set to `value`.
pub fn with_stat(stats: Stats, stat: PlayerStatType, value: i32) -> Stats {
    let mut s = stats;
    match stat {
        PlayerStatType::StatStr => s.strength = value,
        PlayerStatType::StatSta => s.stamina = value,
        PlayerStatType::StatDex => s.dexterity = value,
        PlayerStatType::StatInt => s.intelligence = value,
        PlayerStatType::StatCha => s.charisma = value,
        _ => {}
    }
    s
}

/// The five stats in `PlayerStatType` order (STR, STA, DEX, INT, CHA).
const STATS: [PlayerStatType; 5] = [
    PlayerStatType::StatStr,
    PlayerStatType::StatSta,
    PlayerStatType::StatDex,
    PlayerStatType::StatInt,
    PlayerStatType::StatCha,
];

/// Checks `PointChangeServer(code)` of `player` (guessed: the code is `PlayerStatType`, one free
/// point is needed and the stat must be below [`STAT_MAXIMUM`]).
///
/// # Errors
/// [`PointRefusal`].
pub fn spend_stat(player: &Player, code: u8) -> Result<StatSpend, PointRefusal> {
    let stat = PlayerStatType::try_from(code)
        .ok()
        .filter(|s| STATS.contains(s))
        .ok_or(PointRefusal::UnknownStat(code))?;
    let current = stat_of(&player.stats, stat).ok_or(PointRefusal::UnknownStat(code))?;
    if player.stat_points <= 0 {
        return Err(PointRefusal::NoFreePoint);
    }
    if current >= STAT_MAXIMUM {
        return Err(PointRefusal::StatAtMaximum);
    }
    Ok(StatSpend {
        stat,
        value: current.saturating_add(1),
        free: player.stat_points.saturating_sub(1),
    })
}

/// The class's `class % 100` (`EPlayerClass`: 1 … 4 base, 5 … 12 the job classes).
fn class_line(class: PlayerClass) -> u8 {
    u8::from(class) % CLASS_BLOCK
}

/// `class % 100`: the class within its nation's block.
const CLASS_BLOCK: u8 = 100;
/// The base classes' `class % 100` (no job change yet): no tree takes a point. Verified:
/// `0x1457C24B0` refuses `(u8)(class % 100 − 1) < 4`.
const BASE_CLASSES: std::ops::RangeInclusive<u8> = 1..=4;
/// The master classes' `class % 100` (Warlord, Bounty Hunter, Archmage, Paladin). Verified:
/// `0x1457C24B0` lets category 8 through only for `(class % 100 − 6) & 0xF9 == 0`, the same set
/// as the client's class gate of `HpChange` (`fsd` §7.4, G-P3-73).
const MASTER_CLASSES: [u8; 4] = [6, 8, 10, 12];
/// The level the master tree counts from: it holds fewer points than `min(LevelCap − 60,
/// level − 60)` allows. Verified: `0x1457C24B0` refuses category 8 when
/// `LevelCap − 0x3C <= master` or `level − 0x3C <= master`.
const MASTER_FROM_LEVEL: i64 = 60;

/// The most points `category` can hold for a `class` of `level` under `level_cap`; `None` when the
/// class cannot use it (`0x1457C24B0`, verified): a tree holds at most `level` points (the body
/// refuses `level < points + 1`), the master tree at most `min(LevelCap − 60, level − 60)`.
pub fn category_limit_of(
    class: PlayerClass,
    level: i32,
    category: SkillPointCategory,
    level_cap: i64,
) -> Option<i32> {
    let line = class_line(class);
    if BASE_CLASSES.contains(&line) {
        return None;
    }
    let level = i64::from(level);
    let limit = if category == SkillPointCategory::SkillPointMaster {
        if !MASTER_CLASSES.contains(&line) {
            return None;
        }
        level_cap
            .saturating_sub(MASTER_FROM_LEVEL)
            .min(level.saturating_sub(MASTER_FROM_LEVEL))
            .min(level)
    } else {
        level
    };
    Some(i32::try_from(limit.max(0)).unwrap_or(i32::MAX))
}

/// [`category_limit_of`] for `player`.
fn category_limit(player: &Player, category: SkillPointCategory, level_cap: i64) -> Option<i32> {
    category_limit_of(player.class, player.level, category, level_cap)
}

/// The points `player` holds in `category`.
fn category_points(player: &Player, category: SkillPointCategory) -> i32 {
    player
        .skill_points
        .get(usize::from(u8::from(category)))
        .copied()
        .unwrap_or(0)
}

/// One skill point spent: the category, its points after the spend and the free points left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillSpend {
    /// The category.
    pub category: SkillPointCategory,
    /// Its points after the spend.
    pub points: i32,
    /// The free skill points left.
    pub free: i32,
}

/// Checks `SkillPointChangeServer(code)` of `player` under `LevelCap` `level_cap` while a death
/// match or a snow war runs (`special_mode`) or not: the port of `0x1457C24B0` (module
/// documentation). A code outside the trees is a violation the body answers with nothing; every
/// other refusal is answered with `SkillPointChangeClinet(0, …)`.
///
/// # Errors
/// [`PointRefusal`].
pub fn spend_skill(
    player: &Player,
    code: u8,
    level_cap: i64,
    special_mode: bool,
) -> Result<SkillSpend, PointRefusal> {
    let category = SkillPointCategory::try_from(code)
        .ok()
        .filter(|c| CATEGORIES.contains(c))
        .ok_or(PointRefusal::UnknownCategory(code))?;
    if special_mode {
        return Err(PointRefusal::SpecialMode);
    }
    let free = player.free_skill_points();
    if free <= 0 {
        return Err(PointRefusal::NoFreePoint);
    }
    let limit = category_limit(player, category, level_cap).ok_or(PointRefusal::CategoryClosed)?;
    let points = category_points(player, category);
    if points >= limit {
        return Err(PointRefusal::CategoryFull);
    }
    Ok(SkillSpend {
        category,
        points: points.saturating_add(1),
        free: free.saturating_sub(1),
    })
}

/// Checks `AllStatPointPreset` of `player`: the stats after it (guessed: every value at least the
/// current one, the increases paid from the free points).
///
/// # Errors
/// [`PointRefusal::PresetDoesNotFit`].
pub fn stat_preset(player: &Player, preset: [i32; 5]) -> Result<(Stats, i32), PointRefusal> {
    let mut stats = player.stats;
    let mut used: i32 = 0;
    for (stat, value) in STATS.into_iter().zip(preset) {
        let current = stat_of(&player.stats, stat).ok_or(PointRefusal::PresetDoesNotFit)?;
        if value < current || value > STAT_MAXIMUM {
            return Err(PointRefusal::PresetDoesNotFit);
        }
        used = used.saturating_add(value.saturating_sub(current));
        stats = with_stat(stats, stat, value);
    }
    if used > player.stat_points {
        return Err(PointRefusal::PresetDoesNotFit);
    }
    Ok((stats, player.stat_points.saturating_sub(used)))
}

/// Checks `AllSkillPointPreset` of `player`: the four categories (5 … 8) after it and the free
/// points left (guessed: every category at least its current points, the increases paid from the
/// free points, each category within the single-point checks' limits). While a death match or a
/// snow war runs (`special_mode`) it is refused like the single point (P9-599).
///
/// # Errors
/// [`PointRefusal::SpecialMode`], [`PointRefusal::PresetDoesNotFit`].
pub fn skill_preset(
    player: &Player,
    preset: [i32; 4],
    level_cap: i64,
    special_mode: bool,
) -> Result<([i32; 4], i32), PointRefusal> {
    if special_mode {
        return Err(PointRefusal::SpecialMode);
    }
    let mut used: i32 = 0;
    for (category, value) in CATEGORIES.into_iter().zip(preset) {
        let current = category_points(player, category);
        if value < current {
            return Err(PointRefusal::PresetDoesNotFit);
        }
        if value > current {
            let limit = category_limit(player, category, level_cap)
                .ok_or(PointRefusal::PresetDoesNotFit)?;
            if value > limit {
                return Err(PointRefusal::PresetDoesNotFit);
            }
        }
        used = used.saturating_add(value.saturating_sub(current));
    }
    let free = player.free_skill_points();
    if used > free {
        return Err(PointRefusal::PresetDoesNotFit);
    }
    Ok((preset, free.saturating_sub(used)))
}
