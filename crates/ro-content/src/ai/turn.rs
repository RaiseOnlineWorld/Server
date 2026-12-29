//! The scripted turns of `npc_agree_mode` as casts (Phase 4 Task 38c): which rows are a plain cast of a
//! skill, when each fires and at whom, and why every other row is held back.
//!
//! **What the columns mean** (evidence in `docs/phase-4/monster-skills.md` section 1): `trigger_info`
//! says when a row fires (a time, a random time, a share of the health), `mode` what it does,
//! `maximum_trigger_count` how often in one life. `turn_index` is the health stage the monster is in
//! ("below 30 % of each health stage", patch note 4.2.0); the developers' own notes in the skill names
//! describe the modes (an area on the chosen target, an area at the boss's centre, seven or eight single
//! areas around it, a throw at ten people).
//!
//! **What is not resolved is not run** (R-PROTO-1): a row that needs `is_debuff_agree_mode`, the mode
//! `RangeAgree` or a wait no column gives is [`HeldTurn`], with its reason; the report lists them.
//! `health_trigger_wait_seconds` is not read: the Snowman's two rows hold 30 there and cast from the first
//! damage on, every few seconds (official recording of 2026-12-22). The summons, the flight and the monuments are Phase 7's.

use std::time::Duration;

use super::{AgreeTringerInfo, AgreeTurn, AiAgreeModeAtack};
use crate::magic::MagicId;

/// The most casts one health stage of a monster may hold; the AI keeps one clock for each. The largest
/// stage of the build has 4.
pub const MAX_STAGE_CASTS: usize = 8;

/// The most areas or victims one row may name (the largest of the build is 20).
const MAX_PLACES: i32 = 32;

/// The number columns of an `npc_agree_mode` row a cast reads, as stored, and the row's measured wait.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AgreeNumbers {
    /// `is_debuff_agree_mode`: not resolved; a row that sets it is held.
    pub debuff_mode: bool,
    /// `health_threshold`: the upper share of the health (0 to 1).
    pub health_high: f32,
    /// `minimum_health_threshold`: the lower share of the health (0 to 1).
    pub health_low: f32,
    /// `health_trigger_minimum_wait_seconds` and `health_trigger_maximum_wait_seconds`.
    pub health_waits_s: (f32, f32),
    /// `trigger_wait_seconds`.
    pub wait_s: f32,
    /// `random_minimum_wait_seconds` and `random_maximum_wait_seconds`.
    pub random_waits_s: (f32, f32),
    /// `range_agree_distance`, cm.
    pub reach_cm: f32,
    /// `range_agree_minimum_wait_seconds` and `range_agree_maximum_wait_seconds`.
    pub range_waits_s: (f32, f32),
    /// `region_skill_count`.
    pub places: i32,
    /// `trigger_radius`, cm.
    pub radius_cm: f32,
    /// Not a column: the measured wait of the row (`content.npc_turn_wait`, K407 (4)), shortest and
    /// longest; where set it replaces the pair the row's trigger reads. `None` for every unmeasured row.
    pub measured_waits: Option<(Duration, Duration)>,
}

/// At whom or where a turn casts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnAim {
    /// The monster's target (`FlaySkill`, `AtakSkill`).
    Target,
    /// The place the target stands at when the cast starts (`TargetRegionSkill`).
    TargetArea,
    /// The monster's own place (`CenterRegionSkill`).
    OwnArea,
    /// `count` places around the monster, one after the other (`RandomRegionSkill`).
    RandomAreas {
        /// How many.
        count: u8,
        /// Within this distance of the monster.
        within_cm: u32,
    },
    /// Up to `count` different players around the monster at once (`MultiAtackSkill`).
    Players {
        /// How many.
        count: u8,
        /// Within this distance of the monster.
        within_cm: u32,
    },
}

/// A share of the health, both ends included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HealthWindow {
    /// The lower end, 0 to 1.
    pub low: f32,
    /// The upper end, 0 to 1.
    pub high: f32,
}

impl HealthWindow {
    /// Whether `health` of `maximum` lies in the window.
    pub fn holds(&self, health: i32, maximum: i32) -> bool {
        let (health, maximum) = (f64::from(health), f64::from(maximum));
        maximum > 0.0
            && health >= f64::from(self.low) * maximum
            && health <= f64::from(self.high) * maximum
    }
}

/// One row of `npc_agree_mode` that casts a skill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnCast {
    /// `turn_index`: the health stage the row belongs to.
    pub stage: i16,
    /// `mode_index`.
    pub mode_index: i16,
    /// Whether the client can mark the area on the ground (`trigger_effect_path` or `trigger_niagara_path`).
    pub marked: bool,
    /// The skill.
    pub magic: MagicId,
    /// At whom or where.
    pub aim: TurnAim,
    /// The shortest wait before the row fires, and between two of its casts.
    pub wait_min: Duration,
    /// The longest.
    pub wait_max: Duration,
    /// The health share a health trigger wants; `None` for a time trigger.
    pub window: Option<HealthWindow>,
    /// How often the row fires in one life.
    pub max_count: u32,
    /// How far the target may be when the cast starts; `None`: only the skill's own range counts.
    pub reach_cm: Option<f32>,
    /// `trigger_radius`: the radius of an area whose skill has none.
    pub radius_cm: u32,
}

/// Why a row casts nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HeldTurn {
    /// The mode summons, flees or belongs to the monuments (Phase 7).
    NotACast,
    /// A casting mode without a skill.
    NoSkill,
    /// The mode `RangeAgree`: when it fires is not resolved.
    RangeMode,
    /// `is_debuff_agree_mode` is set: not resolved.
    DebuffMode,
    /// No column gives a usable wait.
    NoWait,
    /// The health shares are no fractions.
    HealthShare,
    /// Several areas or victims without a radius or a count.
    NoRadius,
    /// `maximum_trigger_count` is 0.
    NoCount,
}

/// A stored pair of seconds as waits; `None` unless it is a pair with a maximum above 0.
fn pair((low, high): (f32, f32)) -> Option<(Duration, Duration)> {
    let usable = low >= 0.0 && high > 0.0 && low <= high;
    if !usable {
        return None;
    }
    Some((
        Duration::try_from_secs_f32(low).ok()?,
        Duration::try_from_secs_f32(high).ok()?,
    ))
}

/// The waits of a time trigger: `trigger_wait_seconds`, or where that is 0 the random pair, or the
/// range pair. The order is a registered guess; only Spikedfang's five rows set two of them (5 s, and
/// the same 5 s again).
fn time_waits(n: &AgreeNumbers) -> Option<(Duration, Duration)> {
    if n.wait_s > 0.0 {
        let wait = Duration::try_from_secs_f32(n.wait_s).ok()?;
        return Some((wait, wait));
    }
    pair(n.random_waits_s).or_else(|| pair(n.range_waits_s))
}

/// A stored length in whole centimetres; 0 for one that is not a positive number.
fn whole_cm(value: f32) -> u32 {
    /// 10 km: far above every row (the largest is 5,000).
    const LIMIT: f32 = 1.0e6;
    if !(value.is_finite() && value > 0.0) {
        return 0;
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive and capped at LIMIT"
    )]
    let cm = value.min(LIMIT) as u32;
    cm
}

impl AgreeTurn {
    /// The row as a cast.
    ///
    /// # Errors
    /// Why it casts nothing.
    pub fn cast(&self) -> Result<TurnCast, HeldTurn> {
        use AiAgreeModeAtack as Mode;
        let n = &self.numbers;
        let radius_cm = whole_cm(n.radius_cm);
        let places = || {
            let count = u8::try_from(n.places.clamp(0, MAX_PLACES)).unwrap_or(0);
            if count == 0 || radius_cm == 0 {
                Err(HeldTurn::NoRadius)
            } else {
                Ok(count)
            }
        };
        if !matches!(
            self.mode,
            Mode::TargetRegionSkill
                | Mode::CenterRegionSkill
                | Mode::RandomRegionSkill
                | Mode::MultiAtackSkill
                | Mode::FlaySkill
                | Mode::AtakSkill
                | Mode::RangeAgree
        ) {
            return Err(HeldTurn::NotACast);
        }
        let magic = self.magic.ok_or(HeldTurn::NoSkill)?;
        if self.mode == Mode::RangeAgree {
            return Err(HeldTurn::RangeMode);
        }
        if n.debuff_mode {
            return Err(HeldTurn::DebuffMode);
        }
        let max_count = u32::try_from(self.maximum_trigger_count)
            .ok()
            .filter(|count| *count > 0)
            .ok_or(HeldTurn::NoCount)?;
        let aim = match self.mode {
            Mode::TargetRegionSkill => TurnAim::TargetArea,
            Mode::CenterRegionSkill => TurnAim::OwnArea,
            Mode::RandomRegionSkill => TurnAim::RandomAreas {
                count: places()?,
                within_cm: radius_cm,
            },
            Mode::MultiAtackSkill => TurnAim::Players {
                count: places()?,
                within_cm: radius_cm,
            },
            _ => TurnAim::Target,
        };
        let (waits, window) = match self.trigger {
            AgreeTringerInfo::TimeTringer => (time_waits(n), None),
            AgreeTringerInfo::RandomTimeTringer => (pair(n.random_waits_s), None),
            AgreeTringerInfo::HpTringer => {
                let window = HealthWindow {
                    low: n.health_low,
                    high: n.health_high,
                };
                let fractions = window.low >= 0.0 && window.low < window.high && window.high <= 1.0;
                if !fractions {
                    return Err(HeldTurn::HealthShare);
                }
                (pair(n.health_waits_s), Some(window))
            }
            _ => return Err(HeldTurn::NoWait),
        };
        // A measured wait wins over the columns (K407 (4)).
        let (wait_min, wait_max) = n.measured_waits.or(waits).ok_or(HeldTurn::NoWait)?;
        Ok(TurnCast {
            stage: self.turn_index,
            mode_index: self.mode_index,
            marked: self.mark.is_some(),
            magic,
            aim,
            wait_min,
            wait_max,
            window,
            max_count,
            reach_cm: (n.reach_cm.is_finite() && n.reach_cm > 0.0).then_some(n.reach_cm),
            radius_cm,
        })
    }
}

/// The casts of `turns`, in row order, at most [`MAX_STAGE_CASTS`] for each health stage (the loader
/// refuses a monster with more, so none is lost silently).
pub(crate) fn casts(turns: &[AgreeTurn]) -> Vec<TurnCast> {
    turns.iter().filter_map(|turn| turn.cast().ok()).collect()
}

/// The first health stage of `casts` with more casts than the AI keeps clocks for.
pub(crate) fn overfull_stage(casts: &[TurnCast]) -> Option<i16> {
    casts
        .iter()
        .map(|cast| cast.stage)
        .find(|stage| casts.iter().filter(|c| c.stage == *stage).count() > MAX_STAGE_CASTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Undead King 60016's second row: a random wait of 15 to 30 s, an area on the target.
    fn row() -> AgreeTurn {
        AgreeTurn {
            turn_index: 0,
            mode_index: 1,
            trigger: AgreeTringerInfo::RandomTimeTringer,
            mode: AiAgreeModeAtack::TargetRegionSkill,
            magic: Some(MagicId(29_979_296)),
            maximum_trigger_count: 1000,
            spawns: Vec::new(),
            animation: None,
            mark: crate::ai::GroundMark::default(),
            numbers: AgreeNumbers {
                random_waits_s: (15.0, 30.0),
                places: 1,
                radius_cm: 1000.0,
                ..AgreeNumbers::default()
            },
        }
    }

    fn with(change: impl FnOnce(&mut AgreeTurn)) -> Result<TurnCast, HeldTurn> {
        let mut turn = row();
        change(&mut turn);
        turn.cast()
    }

    #[test]
    fn a_random_time_row_waits_its_pair() {
        let cast = row().cast().unwrap();
        assert_eq!(cast.aim, TurnAim::TargetArea);
        assert_eq!(cast.wait_min, Duration::from_secs(15));
        assert_eq!(cast.wait_max, Duration::from_secs(30));
        assert_eq!((cast.window, cast.max_count), (None, 1000));
        assert_eq!((cast.reach_cm, cast.radius_cm), (None, 1000));
    }

    #[test]
    fn a_health_row_takes_the_health_pair_and_its_window() {
        let health = |t: &mut AgreeTurn| {
            t.trigger = AgreeTringerInfo::HpTringer;
            t.numbers.health_waits_s = (15.0, 25.0);
            t.numbers.health_low = 0.1;
            t.numbers.health_high = 0.9;
        };
        let cast = with(health).unwrap();
        assert_eq!(cast.wait_min, Duration::from_secs(15));
        assert_eq!(cast.wait_max, Duration::from_secs(25));
        let window = cast.window.unwrap();
        // 0.1 and 0.9 of 1000, both ends in (the stored f32 shares lie a hair above).
        assert!(!window.holds(99, 1000) && window.holds(101, 1000));
        assert!(window.holds(899, 1000) && !window.holds(901, 1000));
        assert!(!window.holds(1, 0));
        // A percent is no fraction.
        assert_eq!(
            with(|t| {
                health(t);
                t.numbers.health_low = 40.0;
                t.numbers.health_high = 70.0;
            }),
            Err(HeldTurn::HealthShare)
        );
    }

    #[test]
    fn a_time_row_takes_the_first_wait_that_is_set() {
        let time = |wait_s: f32, random: (f32, f32), range: (f32, f32)| {
            with(|t| {
                t.trigger = AgreeTringerInfo::TimeTringer;
                t.numbers.wait_s = wait_s;
                t.numbers.random_waits_s = random;
                t.numbers.range_waits_s = range;
            })
            .map(|c| (c.wait_min.as_secs(), c.wait_max.as_secs()))
        };
        assert_eq!(time(120.0, (0.0, 0.0), (0.0, 0.0)), Ok((120, 120)));
        assert_eq!(time(0.0, (60.0, 80.0), (0.0, 0.0)), Ok((60, 80)));
        assert_eq!(time(0.0, (0.0, 0.0), (3.0, 5.0)), Ok((3, 5)));
        assert_eq!(time(0.0, (0.0, 0.0), (0.0, 0.0)), Err(HeldTurn::NoWait));
        // The goblins' pair 10 to 0 is no pair, also for a random time.
        assert_eq!(
            with(|t| t.numbers.random_waits_s = (10.0, 0.0)),
            Err(HeldTurn::NoWait)
        );
    }

    /// K407 (4), P9-258 (guessed): a measured wait (`content.npc_turn_wait`, the Snowman's) replaces the pair
    /// the row's trigger reads, for a health, a random-time and a time row alike, and keeps the health window.
    #[test]
    fn a_measured_wait_replaces_the_pair_of_the_rows_trigger() {
        let (low, high) = (Duration::from_millis(3548), Duration::from_millis(4216));
        let snowman = |t: &mut AgreeTurn| {
            t.trigger = AgreeTringerInfo::HpTringer;
            t.numbers.health_waits_s = (10.0, 20.0);
            t.numbers.health_low = 0.1;
            t.numbers.health_high = 0.9;
        };
        let columns = with(snowman).unwrap();
        assert_eq!(
            (columns.wait_min, columns.wait_max),
            (Duration::from_secs(10), Duration::from_secs(20)),
            "vacuum guard: without a measurement the columns count"
        );
        let measured = |change: &dyn Fn(&mut AgreeTurn)| {
            with(|t| {
                change(t);
                t.numbers.measured_waits = Some((low, high));
            })
        };
        let cast = measured(&snowman).unwrap();
        assert_eq!((cast.wait_min, cast.wait_max), (low, high));
        assert_eq!(cast.window, columns.window, "the health window stays");
        let random = measured(&|_: &mut AgreeTurn| {}).unwrap();
        assert_eq!((random.wait_min, random.wait_max), (low, high));
        let time = measured(&|t: &mut AgreeTurn| {
            t.trigger = AgreeTringerInfo::TimeTringer;
            t.numbers.wait_s = 120.0;
        })
        .unwrap();
        assert_eq!((time.wait_min, time.wait_max), (low, high));
        // A measurement makes no cast of a row that is held for another reason.
        assert_eq!(
            measured(&|t: &mut AgreeTurn| t.numbers.debuff_mode = true),
            Err(HeldTurn::DebuffMode)
        );
    }

    #[test]
    fn each_mode_aims_as_its_name_says_and_the_others_are_held() {
        use AiAgreeModeAtack as Mode;
        let mode = |mode: Mode| with(|t| t.mode = mode).map(|c| c.aim);
        assert_eq!(mode(Mode::CenterRegionSkill), Ok(TurnAim::OwnArea));
        assert_eq!(mode(Mode::FlaySkill), Ok(TurnAim::Target));
        assert_eq!(mode(Mode::AtakSkill), Ok(TurnAim::Target));
        let many = |mode: Mode, places: i32, radius_cm: f32| {
            with(|t| {
                t.mode = mode;
                t.numbers.places = places;
                t.numbers.radius_cm = radius_cm;
            })
            .map(|c| c.aim)
        };
        assert_eq!(
            many(Mode::RandomRegionSkill, 7, 3000.0),
            Ok(TurnAim::RandomAreas {
                count: 7,
                within_cm: 3000
            })
        );
        assert_eq!(
            many(Mode::MultiAtackSkill, 10, 5000.0),
            Ok(TurnAim::Players {
                count: 10,
                within_cm: 5000
            })
        );
        for (places, radius_cm) in [(0, 3000.0), (7, 0.0), (-1, 3000.0), (7, f32::NAN)] {
            assert_eq!(
                many(Mode::RandomRegionSkill, places, radius_cm),
                Err(HeldTurn::NoRadius)
            );
        }
        assert_eq!(mode(Mode::RangeAgree), Err(HeldTurn::RangeMode));
        for other in [
            Mode::SpawnMonster,
            Mode::FleeMode,
            Mode::RangeHelpMonster,
            Mode::DeadSpawnMonster,
            Mode::MonomentDeadtOrcSpawn,
        ] {
            assert_eq!(mode(other), Err(HeldTurn::NotACast), "{other:?}");
        }
    }

    #[test]
    fn a_row_with_an_open_column_or_without_a_skill_is_held() {
        assert_eq!(
            with(|t| t.numbers.debuff_mode = true),
            Err(HeldTurn::DebuffMode)
        );
        assert_eq!(with(|t| t.magic = None), Err(HeldTurn::NoSkill));
        for count in [0, -1] {
            assert_eq!(
                with(|t| t.maximum_trigger_count = count),
                Err(HeldTurn::NoCount)
            );
        }
        assert_eq!(
            with(|t| t.numbers.reach_cm = 2000.0).unwrap().reach_cm,
            Some(2000.0)
        );
    }

    #[test]
    fn a_stage_with_more_casts_than_clocks_is_found() {
        let cast = row().cast().unwrap();
        let mut list = vec![cast; MAX_STAGE_CASTS];
        assert_eq!(overfull_stage(&list), None);
        list.push(TurnCast { stage: 1, ..cast });
        assert_eq!(overfull_stage(&list), None, "another stage has its own");
        list.push(cast);
        assert_eq!(overfull_stage(&list), Some(0));
    }
}
