//! The gold of the drop generator `0x1457921B0` and `GetPartyCoinDrop` `0x14578C2E0` (`fpl` §5.3,
//! K141): the monster's `money` spread by 70 to 100 percent plus 1 to 9, the party factor of the
//! eligible members, capped at 32,500. The amount is the pool of the looter's party; its split is
//! Phase 6 (`fpl` O7).
//!
//! The spread bounds, the extra of 1 to 9, the party factors and the cap are constants of the body
//! (named here; the keys `LootGoldMinPercent` and `LootGoldMaxPercent` are withdrawn, D-7, F13); the
//! gold mode and the mode-1 factor are compiled tunables (`LootGoldMode`, `LootPartyCoinFactor`).
//! A 32-bit product is computed in `i64` and narrowed with a check (porting rule 3): an amount the
//! body would wrap is a content error, never a copied wrap.

use crate::random_stream::{FRandomStream, truncate};

/// The cap of the gold pool (`0x7EF4`).
pub const GOLD_CAP: i32 = 32_500;
/// The lower bound of the spread, percent (`RandRange(70, 100)`).
const SPREAD_MIN_PERCENT: i32 = 70;
/// The upper bound of the spread, percent.
const SPREAD_MAX_PERCENT: i32 = 100;
/// The divisor of the spread (`/ 100`).
const PERCENT: i64 = 100;
/// The extra pieces of modes 2 and 3 (`RandRange(1, 9)`).
const EXTRA_MIN: i32 = 1;
/// The upper bound of the extra pieces.
const EXTRA_MAX: i32 = 9;
/// Mode 3 adds the extra only above this amount (`if gold > 10`).
const MODE3_EXTRA_ABOVE: i32 = 10;
/// Mode 2 adds the extra to an amount divisible by this (`gold % 10 == 0`).
const MODE2_EXTRA_DIVISOR: i32 = 10;
/// Mode 1: below this amount the extra is at most [`MODE1_SMALL_EXTRA_MAX`] (`gold < 51`).
const MODE1_SMALL_GOLD: i32 = 51;
/// Mode 1: the extra's upper bound for a small amount.
const MODE1_SMALL_EXTRA_MAX: i32 = 5;
/// Mode 1: the extra's upper bound is this percent of `money` otherwise (`(money * 5) / 100`).
const MODE1_EXTRA_PERCENT: i64 = 5;
/// The party factors of mode 3 by eligible members, `f32` immediates of the body (2 … 8).
const MODE3_PARTY_FACTORS: [(u8, f32); 7] = [
    (2, 0.56),
    (3, 0.41),
    (4, 0.36),
    (5, 0.31),
    (6, 0.29),
    (7, 0.27),
    (8, 0.24),
];
/// The range in metres within which a party member is eligible (`fpl` §5.3, `eligible`).
pub const PARTY_RANGE_M: f32 = 50.0;

/// The gold mode of the generator (`LootGoldMode`; compiled 3).
pub mod mode {
    /// Mode 1: the spread of `money`, an extra of up to 5 % and the party factor `0.3 × n`.
    pub const ONE: i64 = 1;
    /// Mode 2: the spread, an extra of 1 to 9 for an amount divisible by 10; no party factor.
    pub const TWO: i64 = 2;
    /// Mode 3 (the compiled value): the spread, an extra of 1 to 9 above 10, the party table.
    pub const THREE: i64 = 3;
}

/// A member of the looter's party as the gold part reads it (`eligible(members)`, `fpl` §5.3).
/// The instance builds it from the members of the looter's party here (Phase 6 Task 6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartyMember {
    /// `m_bLevel`.
    pub level: u8,
    /// The distance to the looter, metres (`MMONativePlayer_GetActorDistance`).
    pub distance_to_looter_m: f32,
    /// The distance to the monster, metres (the drop-percent average of gate 6).
    pub distance_to_npc_m: f32,
    /// Alive.
    pub alive: bool,
    /// `m_bMerchantState` is set (`+0x1D20`).
    pub merchant: bool,
    /// The member byte `+0xF41` or the predicate `0x1455F1C10` excludes it (both OPEN, `fpl` O9:
    /// a named input, false until their writers are read).
    pub excluded: bool,
    /// Its premium `DropPercent` (0 without a premium; Phase 4).
    pub drop_percent: u16,
}

/// The eligible members of a party: their level sum (`i16`, only tested against zero) and count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Eligible {
    /// `sum_levels`.
    pub sum_levels: i16,
    /// `n`.
    pub count: u8,
}

/// `eligible(members)`: the members within 50.0 m of the looter, alive, not merchants and not
/// excluded.
pub fn eligible(members: &[PartyMember]) -> Eligible {
    let mut out = Eligible::default();
    for m in members {
        if m.distance_to_looter_m <= PARTY_RANGE_M && m.alive && !m.merchant && !m.excluded {
            out.sum_levels = out.sum_levels.wrapping_add(i16::from(m.level));
            out.count = out.count.wrapping_add(1);
        }
    }
    out
}

/// Why no amount could be computed: a product beyond the 32-bit range of the body (a content
/// error: a `money` of more than about 21 million).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the gold of money {money} overflows the generator's 32-bit arithmetic")]
pub struct GoldOverflow {
    /// The monster's `money`.
    pub money: i32,
}

/// `trunc_i32` of an `f32` that must fit `i32`.
fn whole(value: f32, money: i32) -> Result<i32, GoldOverflow> {
    let truncated = truncate(value);
    // `truncate` gives i32::MIN for a value outside the range; i32::MIN itself is not a gold term.
    if truncated == i32::MIN {
        return Err(GoldOverflow { money });
    }
    Ok(truncated)
}

/// `(a × b) / 100` in `i64`, narrowed.
fn percent_of(a: i32, b: i32, money: i32) -> Result<i32, GoldOverflow> {
    let product = i64::from(a)
        .checked_mul(i64::from(b))
        .ok_or(GoldOverflow { money })?;
    i32::try_from(product / PERCENT).map_err(|_| GoldOverflow { money })
}

fn add(a: i32, b: i32, money: i32) -> Result<i32, GoldOverflow> {
    a.checked_add(b).ok_or(GoldOverflow { money })
}

/// The gold amount of the generator's gold part for `money` (`> 0`, gated by the caller) in gold
/// `mode`, with the looter's `members` (empty without a party), drawing from the monster's stream
/// B; capped at [`GOLD_CAP`], not yet floored at 0 (the caller pushes `max(gold, 0)`). A mode other
/// than 1, 2 and 3 gives 0, as the body's switch without an arm.
///
/// # Errors
/// [`GoldOverflow`] when an intermediate amount does not fit 32 bits.
pub fn gold_amount(
    mode: i64,
    money: i32,
    members: &[PartyMember],
    party_coin_factor: f32,
    stream_b: &mut FRandomStream,
) -> Result<i32, GoldOverflow> {
    let mut gold: i32 = 0;
    match mode {
        mode::ONE => {
            let spread = stream_b.rand_range(SPREAD_MIN_PERCENT, SPREAD_MAX_PERCENT);
            gold = percent_of(money, spread, money)?;
            let extra_max = if gold < MODE1_SMALL_GOLD {
                MODE1_SMALL_EXTRA_MAX
            } else {
                let five = i64::from(money)
                    .checked_mul(MODE1_EXTRA_PERCENT)
                    .ok_or(GoldOverflow { money })?;
                i32::try_from(five / PERCENT).map_err(|_| GoldOverflow { money })?
            };
            gold = add(gold, stream_b.rand_range(EXTRA_MIN, extra_max), money)?;
            if gold > 0 && !members.is_empty() {
                let e = eligible(members);
                if e.sum_levels != 0 && e.count != 0 {
                    #[expect(clippy::cast_precision_loss, reason = "cvtsi2ss of the body")]
                    let term = gold as f32 * party_coin_factor * f32::from(e.count);
                    gold = add(gold, whole(term, money)?, money)?;
                }
            }
        }
        mode::TWO => {
            let spread = stream_b.rand_range(SPREAD_MIN_PERCENT, SPREAD_MAX_PERCENT);
            gold = percent_of(spread, money, money)?;
            if gold % MODE2_EXTRA_DIVISOR == 0 {
                gold = add(gold, stream_b.rand_range(EXTRA_MIN, EXTRA_MAX), money)?;
            }
        }
        mode::THREE => {
            let spread = stream_b.rand_range(SPREAD_MIN_PERCENT, SPREAD_MAX_PERCENT);
            gold = percent_of(spread, money, money)?;
            if gold > 0 {
                if gold > MODE3_EXTRA_ABOVE {
                    gold = add(gold, stream_b.rand_range(EXTRA_MIN, EXTRA_MAX), money)?;
                }
                if !members.is_empty() {
                    let e = eligible(members);
                    if e.sum_levels != 0 && e.count != 0 {
                        let factor = MODE3_PARTY_FACTORS
                            .iter()
                            .find(|(n, _)| *n == e.count)
                            .map_or(0.0, |(_, f)| *f);
                        #[expect(clippy::cast_precision_loss, reason = "cvtsi2ss of the body")]
                        let term = gold as f32 * factor * f32::from(e.count);
                        gold = add(gold, whole(term, money)?, money)?;
                    }
                }
            }
        }
        _ => {}
    }
    Ok(gold.min(GOLD_CAP))
}

/// `GetPartyCoinDrop(iGold, sumOfLevels, PartyUserCount)` (`0x145530260` → `0x14578C2E0`): the mode-1
/// party bonus as a helper. `iGold` unchanged without a party (`in_party` false), for an amount
/// below 1, a level sum of 0 or no member; else `trunc(iGold × factor × n + iGold)` in `f32`.
///
/// # Errors
/// [`GoldOverflow`] when the result does not fit 32 bits.
pub fn party_coin_drop(
    gold: i32,
    in_party: bool,
    eligible: Eligible,
    factor: f32,
) -> Result<i32, GoldOverflow> {
    if gold < 1 || !in_party || eligible.sum_levels == 0 || eligible.count == 0 {
        return Ok(gold);
    }
    #[expect(clippy::cast_precision_loss, reason = "cvtsi2ss of the body")]
    let value = gold as f32 * factor * f32::from(eligible.count) + gold as f32;
    whole(value, gold)
}
