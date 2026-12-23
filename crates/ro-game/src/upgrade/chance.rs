//! The chance of an upgrade and its roll (Phase 4 Task 11b), as the client's one complete upgrade
//! executor computes them (the relic upgrade, `0x1457BA9D0`; `docs/data/tables/rewindable_upgrade.md`
//! §2c), and the fee.
//!
//! 1. `chance = base + base × equipment percent / 100` (32-bit integers, the division truncating);
//! 2. the booster adds its part; a guaranteed scroll sets 10000 instead;
//! 3. at most 10000;
//! 4. `roll` is a whole number of 0 ..= 10000, both included, and the attempt **fails when the chance
//!    is below the roll**: a chance `c` succeeds with `(c + 1) / 10001`.
//!
//! The anvil's window (`AnvilUprageUI_C.updateTotalChance`) adds the same terms, and one more: the paid
//! extra chance, `base × percent / 100` with the percent `maximum_bonus × price / maximum_price` (the
//! slider of the window maps one position to both). Its rounding is ours: truncated to a ten-thousandth
//! (registered).
//!
//! The roll is drawn from a stream the instance seeds from its own generator for this one attempt, as
//! the body seeds its stream from a new GUID; the client never sees it before the commit.

use ro_content::UpgradeRate;
use ro_util::Gold;

use crate::random_stream::FRandomStream;

/// A certain success, in ten-thousandths: the immediate 10000 of `0x1457BA9D0`.
pub const CERTAIN: i32 = 10_000;

/// One whole, in percent.
const PERCENT: i64 = 100;

/// What raises a chance.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bonuses {
    /// The upgrade bonus of the worn items, in percent of the chance (`m_IncreaseUpgradeRate` for the
    /// anvil and the accessories, `m_IncreaseRewindableUpgradeRate` for relics and Nyra). The body
    /// ignores a value that is not above 0.
    pub equipment_percent: i32,
    /// A booster is laid in: its part is added.
    pub booster: bool,
    /// A guaranteed scroll is laid in.
    pub guaranteed: bool,
    /// The paid extra chance, in percent of the chance (0 to the booster's maximum).
    pub paid_percent: f64,
}

/// A chance of success in ten-thousandths, 0 ..= [`CERTAIN`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chance(i32);

impl Chance {
    /// The chance of `rate` with `bonuses` (module documentation).
    pub fn of(rate: UpgradeRate, bonuses: &Bonuses) -> Self {
        if bonuses.guaranteed {
            return Self(CERTAIN);
        }
        let base = i64::from(rate.base.clamp(0, CERTAIN));
        let equipment = i64::from(bonuses.equipment_percent.max(0)).saturating_mul(base) / PERCENT;
        let booster = if bonuses.booster {
            i64::from(rate.booster.max(0))
        } else {
            0
        };
        let sum = base
            .saturating_add(equipment)
            .saturating_add(paid(base, bonuses.paid_percent))
            .saturating_add(booster)
            .min(i64::from(CERTAIN));
        Self(i32::try_from(sum).unwrap_or(CERTAIN))
    }

    /// The ten-thousandths.
    pub fn basis_points(self) -> i32 {
        self.0
    }

    /// Whether the roll `roll` succeeds.
    pub fn succeeds(self, roll: i32) -> bool {
        self.0 >= roll
    }
}

/// `base × percent / 100`, truncated; 0 for a percent that is no positive number.
fn paid(base: i64, percent: f64) -> i64 {
    if !percent.is_finite() || percent <= 0.0 {
        return 0;
    }
    // A chance and a percent of at most 100 are small: both are exact in f64, the product is not
    // above CERTAIN.
    let bonus = f64::from(i32::try_from(base).unwrap_or(0)) * percent.min(100.0) / 100.0;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "0 ..= 10000 by the bounds above; the cast truncates"
    )]
    let whole = bonus as i64;
    whole
}

/// The roll of one attempt: 0 ..= [`CERTAIN`], both included (`RandRange`, `0x145686F30`).
pub fn roll(stream: &mut FRandomStream) -> i32 {
    stream.rand_range(0, CERTAIN)
}

/// The fee `gold` less the discount of the premium, `gold − percent × gold / 100`, at least 0
/// (`0x1457BA9D0` adds the clan's discount to the percent; there are no clans yet).
pub fn fee(gold: Gold, premium_discount_percent: u16) -> Gold {
    Gold(crate::premium::discounted(gold.0, premium_discount_percent))
}

#[cfg(test)]
mod tests {
    use super::{Bonuses, CERTAIN, Chance, fee, roll};
    use crate::random_stream::FRandomStream;
    use ro_content::UpgradeRate;
    use ro_util::Gold;

    fn rate(base: i32, booster: i32) -> UpgradeRate {
        UpgradeRate { base, booster }
    }

    fn chance(base: i32, booster: i32, bonuses: Bonuses) -> i32 {
        Chance::of(rate(base, booster), &bonuses).basis_points()
    }

    fn worn(equipment_percent: i32) -> Bonuses {
        Bonuses {
            equipment_percent,
            ..Bonuses::default()
        }
    }

    /// Vectors computed by hand from the arithmetic of `0x1457BA9D0`.
    #[test]
    fn the_terms_are_added_to_the_base_chance_as_the_executor_adds_them() {
        assert_eq!(chance(7_500, 1_000, Bonuses::default()), 7_500);
        // 1 % of 7500 is 75; 1 % of 4620 is 46.2, truncated.
        assert_eq!(chance(7_500, 1_000, worn(1)), 7_575);
        assert_eq!(chance(4_620, 0, worn(1)), 4_666);
        assert_eq!(chance(99, 0, worn(1)), 99);
        // The percent is of the base alone, not of the boosted chance: 3000 + 300 + 3000.
        let both = Bonuses {
            booster: true,
            ..worn(10)
        };
        assert_eq!(chance(3_000, 3_000, both), 6_300);
        // The body ignores a bonus that is not above 0.
        assert_eq!(chance(3_000, 0, worn(-50)), 3_000);
    }

    #[test]
    fn a_chance_never_passes_the_cap_and_a_guaranteed_scroll_is_the_cap() {
        let boosted = Bonuses {
            booster: true,
            ..Bonuses::default()
        };
        assert_eq!(chance(9_900, 3_000, boosted), CERTAIN);
        assert_eq!(chance(10_000, 0, worn(i32::MAX)), CERTAIN);
        let guaranteed = Bonuses {
            guaranteed: true,
            ..Bonuses::default()
        };
        assert_eq!(chance(0, 0, guaranteed), CERTAIN);
        // A stored value outside the scale cannot make a chance outside it.
        assert_eq!(chance(-5, -5, boosted), 0);
        assert_eq!(chance(i32::MAX, i32::MAX, boosted), CERTAIN);
    }

    #[test]
    fn the_paid_chance_is_a_percent_of_the_base_chance() {
        let paid = |paid_percent: f64| Bonuses {
            paid_percent,
            ..Bonuses::default()
        };
        // upgrade_external_booster.md: 10 % on a 75 % chance gives 82.5 %.
        assert_eq!(chance(7_500, 0, paid(10.0)), 8_250);
        assert_eq!(chance(7_500, 0, paid(0.01)), 7_500);
        assert_eq!(chance(7_500, 0, paid(0.02)), 7_501);
        for nothing in [0.0, -3.0, f64::NAN, f64::INFINITY] {
            assert_eq!(chance(7_500, 0, paid(nothing)), 7_500, "{nothing}");
        }
    }

    /// Point 4 of the parity protocol (`docs/phase-4/upgrade-parity.md` §8): a chance `c` succeeds with
    /// `c + 1` of the 10,001 rolls, counted, not sampled.
    #[test]
    fn a_chance_succeeds_with_one_more_than_its_ten_thousandths_of_the_rolls() {
        for c in [0, 1, 500, 7_500, 9_999, 10_000] {
            let chance = Chance::of(rate(c, 0), &Bonuses::default());
            let good = (0..=CERTAIN).filter(|roll| chance.succeeds(*roll)).count();
            assert_eq!(good, usize::try_from(c).unwrap() + 1, "{c}");
        }
    }

    #[test]
    fn a_roll_lies_in_the_scale_and_fills_both_halves_of_it() {
        let mut low = 0;
        let mut rolls = 0;
        for seed in 0..20_000_u32 {
            let value = roll(&mut FRandomStream::with_seed(
                seed.wrapping_mul(0x9E37_79B9),
            ));
            assert!((0..=CERTAIN).contains(&value), "{value}");
            low += u32::from(value < 5_000);
            rolls += 1;
        }
        // The seeds are fixed, so the count is exact; the distribution itself is the generator's, which
        // has its own tests.
        assert_eq!((rolls, low), (20_000, 9_999));
    }

    #[test]
    fn the_fee_is_lowered_by_the_truncated_discount() {
        assert_eq!(fee(Gold(800), 0), Gold(800));
        assert_eq!(fee(Gold(800), 5), Gold(760));
        assert_eq!(fee(Gold(199), 5), Gold(190));
        assert_eq!(fee(Gold(800), 200), Gold(0));
    }
}
