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
//! (registered). It is computed exactly in integers ([`PaidPercent`], P9-327): in floats a whole result
//! could fall just below itself and lose one ten-thousandth.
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

/// The scale of a booster's `maximum_bonus` in [`PaidPercent`]: a millionth of a percent. Every
/// `ItemUpgradeExternalBoosterInfoDB` row of client 17.0.0 is a whole percent (4, 5, 8, 9, 10), which
/// the scale carries exactly; a finer value would be rounded to its nearest millionth (ours, `guessed`).
const BONUS_SCALE: u32 = 1_000_000;

/// The most a paid chance can be, in percent of the chance (the load refuses a larger bonus).
const MOST_PERCENT: f64 = 100.0;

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
    pub paid_percent: PaidPercent,
}

/// The paid extra chance in percent of the base chance, kept as the exact fraction
/// `numerator / denominator` (P9-327): the window's `maximum_bonus × price / maximum_price`, so a whole
/// chance is never lost to float drift. The default is [`Self::NONE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaidPercent {
    numerator: i64,
    denominator: i64,
}

impl PaidPercent {
    /// No paid chance.
    pub const NONE: Self = Self {
        numerator: 0,
        denominator: 1,
    };

    /// `maximum_bonus × price / maximum_price` percent: the slider at `price` of a booster whose
    /// `maximum_price` buys `maximum_bonus` percent. [`Self::NONE`] for a price, a maximum price or a
    /// bonus that is no positive number.
    pub fn of_price(price: i32, maximum_price: i32, maximum_bonus: f32) -> Self {
        let bonus = f64::from(maximum_bonus);
        if price <= 0 || maximum_price <= 0 || !bonus.is_finite() || bonus <= 0.0 {
            return Self::NONE;
        }
        let scaled = (bonus.min(MOST_PERCENT) * f64::from(BONUS_SCALE)).round();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "0 ..= 10^8 by the bounds above, a whole number after the rounding"
        )]
        let scaled = scaled as i64;
        Self {
            numerator: i64::from(price).saturating_mul(scaled),
            denominator: i64::from(maximum_price).saturating_mul(i64::from(BONUS_SCALE)),
        }
    }
}

impl Default for PaidPercent {
    fn default() -> Self {
        Self::NONE
    }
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

/// `base × percent / 100`, truncated, in exact integers; 0 for no paid chance. A percent above 100
/// counts as 100.
fn paid(base: i64, percent: PaidPercent) -> i64 {
    if percent.numerator <= 0 || percent.denominator <= 0 {
        return 0;
    }
    // base <= 10^4, numerator <= 2^31 x 10^8: the product fits i128 by far.
    let whole = i128::from(percent.denominator).saturating_mul(i128::from(PERCENT));
    let numerator = i128::from(percent.numerator).min(whole);
    let bonus = i128::from(base)
        .saturating_mul(numerator)
        .checked_div(whole)
        .unwrap_or(0);
    i64::try_from(bonus).unwrap_or(0)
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
    use super::{Bonuses, CERTAIN, Chance, PaidPercent, fee, roll};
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

    /// The slider at `price` of a booster of `maximum_price` and `maximum_bonus` percent.
    fn paid(price: i32, maximum_price: i32, maximum_bonus: f32) -> Bonuses {
        Bonuses {
            paid_percent: PaidPercent::of_price(price, maximum_price, maximum_bonus),
            ..Bonuses::default()
        }
    }

    #[test]
    fn the_paid_chance_is_a_percent_of_the_base_chance() {
        // upgrade_external_booster.md: 10 % on a 75 % chance gives 82.5 %.
        assert_eq!(chance(7_500, 0, paid(100, 100, 10.0)), 8_250);
        // 0.01 % of 7500 is 0.75, truncated; 0.02 % is 1.5.
        assert_eq!(chance(7_500, 0, paid(1, 1_000, 10.0)), 7_500);
        assert_eq!(chance(7_500, 0, paid(2, 1_000, 10.0)), 7_501);
        for (price, maximum_price, maximum_bonus) in [
            (0, 100, 10.0),
            (-3, 100, 10.0),
            (100, 0, 10.0),
            (100, -100, 10.0),
            (100, 100, 0.0),
            (100, 100, -3.0),
            (100, 100, f32::NAN),
            (100, 100, f32::INFINITY),
        ] {
            assert_eq!(
                chance(7_500, 0, paid(price, maximum_price, maximum_bonus)),
                7_500,
                "{price} {maximum_price} {maximum_bonus}"
            );
        }
        assert_eq!(Bonuses::default().paid_percent, PaidPercent::NONE);
    }

    /// P9-327 (audit B-4): the boundaries where floats lost a ten-thousandth, with the real booster
    /// values of client 17.0.0 (`MaxValue` 75,000 / 100,000,000, `MaxPercentage` 10).
    #[test]
    fn the_paid_chance_is_exact_at_whole_results() {
        // 250 × 27,000 × 10 / (75,000 × 100) = 9 exactly; in floats it was 8.
        assert_eq!(chance(250, 0, paid(27_000, 75_000, 10.0)), 259);
        // 7500 × 4,400,000 × 10 / (100,000,000 × 100) = 33 exactly; in floats it was 32.
        assert_eq!(chance(7_500, 0, paid(4_400_000, 100_000_000, 10.0)), 7_533);
        // The first ten-thousandth: 1.000005 and 0.9999975.
        assert_eq!(chance(7_500, 0, paid(133_334, 100_000_000, 10.0)), 7_501);
        assert_eq!(chance(7_500, 0, paid(133_333, 100_000_000, 10.0)), 7_500);
        // The whole price buys the whole bonus, and no more than 100 % of the base.
        assert_eq!(chance(5_000, 0, paid(75_000, 75_000, 9.0)), 5_450);
        assert_eq!(chance(3_000, 0, paid(i32::MAX, 1, 100.0)), 6_000);
        assert_eq!(chance(10_000, 0, paid(i32::MAX, i32::MAX, 100.0)), CERTAIN);
    }

    /// Every seventh price of a booster of `MaxValue` 75,000 with each `MaxPercentage` of 17.0.0, on five
    /// base chances, against the formula in exact integers (the audit found 1,696 of 5,850,000 pairs one
    /// low in floats).
    #[test]
    fn the_paid_chance_matches_the_exact_formula_at_every_seventh_price() {
        const MAXIMUM_PRICE: i64 = 75_000;
        let mut checked = 0;
        for base in [1_i64, 250, 4_620, 7_500, 9_999] {
            for price in (0..=MAXIMUM_PRICE).step_by(7) {
                for bonus in [4_i64, 5, 8, 9, 10] {
                    let exact = base * bonus * price / (MAXIMUM_PRICE * 100);
                    let got = chance(
                        i32::try_from(base).unwrap(),
                        0,
                        paid(
                            i32::try_from(price).unwrap(),
                            i32::try_from(MAXIMUM_PRICE).unwrap(),
                            f32::from(u8::try_from(bonus).unwrap()),
                        ),
                    );
                    // The chance never passes certainty (`Chance::of`).
                    let wanted = (base + exact).min(i64::from(CERTAIN));
                    assert_eq!(i64::from(got), wanted, "{base} {price} {bonus}");
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 5 * 10_715 * 5, "vacuum guard");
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
