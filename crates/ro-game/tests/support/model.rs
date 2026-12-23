//! The distributions of the ported bodies at given inputs (Phase 3 Task 34; K141): the model of
//! every parity test is the production port itself, run on the session's inputs, never a copy of
//! its arithmetic. What this module adds is only the enumeration of the port's random draws.
//!
//! **The draws.** Every draw of the bodies is one step of a unit's `FRandomStream` and reads the
//! top 23 bits of the new state as a fraction `j / 2²³` (`random_stream.rs`). The pre-registered
//! models (protocol §8, the brief of Task 34) take each draw as an independent uniform fraction:
//! the spread `RandRange(0, trunc(0.2 × hitB))` of a hit, the band of a hit roll, the 70 … 100
//! percent and the 1 … 9 pieces of the gold. A distribution over one draw is therefore the share of
//! the 2²³ fractions that give each value; this module finds it exactly, by a boundary search over
//! the fractions (the bodies' results do not decrease when a draw's fraction grows: a
//! `RandRange` truncates `fraction × span`, and every later step adds, multiplies by positive
//! constants and truncates), checked on a regular sample of fractions.
//!
//! **Choosing a draw.** The state that gives a draw a fraction `j` is set by running the
//! generator's step backwards: its constants are read back from the port (`step(0)`, `step(1)`),
//! not copied. A body with a hit roll before its spread (a player's basic attack, a type-1 skill)
//! needs the roll to land: the low 9 bits of the spread's state, which do not change its fraction,
//! are searched until it does. Every call checks that the port took exactly the draws the model
//! names, so a body that changes its draw order fails here instead of giving a wrong distribution.

#![allow(dead_code, reason = "each parity test uses its part of the module")]

use ro_game::random_stream::{FRandomStream, UnitStreams};

/// The number of fractions of one draw (the 23 bits of the mantissa).
pub const FRACTIONS: u32 = 1 << 23;
/// The state bits below the fraction.
const LOW_BITS: u32 = 9;
/// The states that share one fraction.
const LOW_STATES: u32 = 1 << LOW_BITS;
/// The sample check of a boundary search: every `2^SAMPLE_SHIFT`-th fraction.
const SAMPLE_SHIFT: u32 = 11;

/// The generator's step `s × m + c`, read back from the port, with the inverse of `m`.
#[derive(Debug, Clone, Copy)]
pub struct Lcg {
    increment: u32,
    inverse: u32,
}

impl Lcg {
    /// Reads the step's constants from `FRandomStream::step` (`step(0) = c`, `step(1) = m + c`).
    pub fn read() -> Self {
        let increment = FRandomStream::with_seed(0).step();
        let multiplier = FRandomStream::with_seed(1).step().wrapping_sub(increment);
        assert_eq!(
            multiplier % 2,
            1,
            "an odd multiplier has an inverse modulo 2^32"
        );
        // Newton's iteration doubles the correct low bits: 3, 6, 12, 24, 48.
        let mut inverse = multiplier;
        for _ in 0..5 {
            inverse = inverse.wrapping_mul(2u32.wrapping_sub(multiplier.wrapping_mul(inverse)));
        }
        assert_eq!(multiplier.wrapping_mul(inverse), 1);
        Self { increment, inverse }
    }

    /// The state whose step is `state`.
    pub fn previous(&self, state: u32) -> u32 {
        state
            .wrapping_sub(self.increment)
            .wrapping_mul(self.inverse)
    }

    /// A stream whose next draw has the fraction `j / 2²³` (low state bits `low`).
    pub fn stream_drawing(&self, j: u32, low: u32) -> FRandomStream {
        FRandomStream {
            initial_seed: 0,
            seed: self.previous((j << LOW_BITS) | low),
        }
    }

    /// The state after the draw of fraction `j` with low bits `low`.
    pub fn state_of(j: u32, low: u32) -> u32 {
        (j << LOW_BITS) | low
    }
}

/// A distribution of whole values: the values in increasing order and their probabilities.
#[derive(Debug, Clone, PartialEq)]
pub struct Pmf {
    /// The values, increasing.
    pub values: Vec<i64>,
    /// Their probabilities (sum 1).
    pub probs: Vec<f64>,
}

impl Pmf {
    /// The least value.
    pub fn min(&self) -> i64 {
        *self.values.first().expect("a distribution has a value")
    }

    /// The largest value.
    pub fn max(&self) -> i64 {
        *self.values.last().expect("a distribution has a value")
    }

    /// The index of `value`, if the distribution holds it.
    pub fn index_of(&self, value: i64) -> Option<usize> {
        self.values.binary_search(&value).ok()
    }

    /// The distribution of `f(value)`.
    pub fn map(&self, mut f: impl FnMut(i64) -> i64) -> Pmf {
        Pmf::from_weighted(
            self.values
                .iter()
                .zip(&self.probs)
                .map(|(v, p)| (f(*v), *p))
                .collect(),
        )
    }

    /// The mixture of `parts` with their weights (normalised to 1).
    pub fn mixture(parts: &[(f64, Pmf)]) -> Pmf {
        let total: f64 = parts.iter().map(|(w, _)| w).sum();
        assert!(total > 0.0, "a mixture with weight");
        Pmf::from_weighted(
            parts
                .iter()
                .flat_map(|(w, pmf)| {
                    pmf.values
                        .iter()
                        .zip(&pmf.probs)
                        .map(move |(v, p)| (*v, w * p / total))
                })
                .collect(),
        )
    }

    /// The distribution of weighted values (equal values summed; the weights normalised to 1).
    pub fn from_weighted(mut pairs: Vec<(i64, f64)>) -> Pmf {
        pairs.sort_by_key(|(v, _)| *v);
        let total: f64 = pairs.iter().map(|(_, p)| p).sum();
        let mut values: Vec<i64> = Vec::new();
        let mut probs: Vec<f64> = Vec::new();
        for (v, p) in pairs {
            if values.last() == Some(&v) {
                *probs.last_mut().expect("a value has its probability") += p / total;
            } else {
                values.push(v);
                probs.push(p / total);
            }
        }
        Pmf { values, probs }
    }
}

/// The distribution of `value_at(j)` over the 2²³ fractions `j` of one draw, for a `value_at` that
/// does not decrease with `j` (module documentation): exponential and binary search of each run of
/// equal values, then a check of every `2^SAMPLE_SHIFT`-th fraction against the runs found.
pub fn by_fraction(mut value_at: impl FnMut(u32) -> i64) -> Pmf {
    let mut runs: Vec<(i64, u32, u32)> = Vec::new();
    let mut start = 0u32;
    while start < FRACTIONS {
        let value = value_at(start);
        if let Some((previous, _, _)) = runs.last() {
            assert!(
                value > *previous,
                "the port's value decreased with the draw's fraction (at {start})"
            );
        }
        // `low` holds the value, `high` does not (or is the end).
        let mut low = start;
        let mut step = 1u32;
        let mut high = loop {
            let probe = low.saturating_add(step);
            if probe >= FRACTIONS {
                break FRACTIONS;
            }
            if value_at(probe) != value {
                break probe;
            }
            low = probe;
            step = step.saturating_mul(2);
        };
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            if value_at(mid) == value {
                low = mid;
            } else {
                high = mid;
            }
        }
        runs.push((value, start, low));
        start = low + 1;
    }
    for j in (0..FRACTIONS).step_by(1 << SAMPLE_SHIFT) {
        let run = runs
            .iter()
            .find(|(_, first, last)| (*first..=*last).contains(&j))
            .expect("every fraction is in a run");
        assert_eq!(
            value_at(j),
            run.0,
            "the sampled fraction {j} leaves its run"
        );
    }
    let total = f64::from(FRACTIONS);
    Pmf {
        values: runs.iter().map(|(v, _, _)| *v).collect(),
        probs: runs
            .iter()
            .map(|(_, first, last)| f64::from(last - first + 1) / total)
            .collect(),
    }
}

/// The landed result of `body`, which draws a hit roll and then its spread from stream A (a
/// player's basic attack, a type-1 skill), when the spread draws the fraction `j`: the low bits of
/// the spread's state are searched until the hit roll lands (`body` returns `Some`); the port must
/// have taken exactly these two draws from A and none from B.
pub fn landed_at(lcg: &Lcg, j: u32, mut body: impl FnMut(&mut UnitStreams) -> Option<i64>) -> i64 {
    for low in 0..LOW_STATES {
        let spread_state = Lcg::state_of(j, low);
        let roll_state = lcg.previous(spread_state);
        let b = FRandomStream::with_seed(1);
        let mut streams = UnitStreams {
            a: FRandomStream {
                initial_seed: 0,
                seed: lcg.previous(roll_state),
            },
            b,
        };
        let out = body(&mut streams);
        if let Some(value) = out {
            assert_eq!(
                streams.a.seed, spread_state,
                "the body took its hit roll and its spread, and nothing else, from stream A"
            );
            assert_eq!(streams.b, b, "the body drew nothing from stream B");
            return value;
        }
    }
    panic!("no state of fraction {j} lets the hit roll land");
}

/// The distribution of the landed results of `body` (see [`landed_at`]) over the spread's
/// fractions.
pub fn landed_pmf(lcg: &Lcg, mut body: impl FnMut(&mut UnitStreams) -> Option<i64>) -> Pmf {
    by_fraction(|j| landed_at(lcg, j, &mut body))
}

/// The least and the largest landed result of `body` (the spread's first and last fraction).
pub fn landed_range(
    lcg: &Lcg,
    mut body: impl FnMut(&mut UnitStreams) -> Option<i64>,
) -> (i64, i64) {
    (
        landed_at(lcg, 0, &mut body),
        landed_at(lcg, FRACTIONS - 1, &mut body),
    )
}

/// The distribution of a value that one draw of `stream_of` takes (the band of a monster's hit
/// roll on stream B, a `RandRange`): `body` runs with the draw at fraction `j` and must step the
/// stream exactly once.
pub fn one_draw_pmf(lcg: &Lcg, mut body: impl FnMut(&mut FRandomStream) -> i64) -> Pmf {
    by_fraction(|j| {
        let mut stream = lcg.stream_drawing(j, 0);
        let value = body(&mut stream);
        assert_eq!(
            stream.seed,
            Lcg::state_of(j, 0),
            "the body took exactly one draw"
        );
        value
    })
}

/// A fraction of `pmf`'s run of `value` (for a body whose draws are set one by one), found again
/// by its boundary search on `value_at`.
pub fn fraction_of_value(value_at: impl Fn(u32) -> i64, value: i64) -> u32 {
    let (mut low, mut high) = (0u32, FRACTIONS - 1);
    // The first fraction whose value is at least `value` (the values do not decrease).
    while low < high {
        let mid = low + (high - low) / 2;
        if value_at(mid) < value {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    assert_eq!(value_at(low), value, "{value} is a value of the draw");
    low
}

// ============================================================================== Θ (§8.3)

/// What the recorded hits of one attack kind require of the model's range (§8.3 check 2): the
/// least and the largest landed non-lethal hit, and the largest lethal lower bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindNeeds {
    /// The least recorded landed non-lethal hit.
    pub least: i64,
    /// The largest recorded landed non-lethal hit.
    pub largest: i64,
    /// The largest lower bound of a lethal hit (`None` without one).
    pub lethal: Option<i64>,
}

impl KindNeeds {
    /// Whether the model's landed range `(min, max)` holds every hit and reaches every bound.
    pub fn fits(&self, (min, max): (i64, i64)) -> bool {
        min <= self.least && max >= self.largest && self.lethal.is_none_or(|b| max >= b)
    }
}

/// The set Θ of (defence, resistance) pairs under which every kind's range fits its needs
/// (§8.3 as corrected by K161: two parameters), for `ranges(defence, resistance)` giving one landed
/// range per kind in the order of `needs`. Both bounds of a landed range do not increase with
/// either parameter (a larger defence lowers `hitB`, a larger resistance the elemental term), so
/// at each defence the fitting resistances are found by two binary searches in
/// `0 ..= resistance_bound`; every pair found is checked again, and the pairs just outside each
/// interval are checked to fail. Θ must not reach `defences`' upper end or the resistance bound:
/// the search box would cut it.
pub fn theta(
    defences: std::ops::RangeInclusive<i32>,
    resistance_bound: i32,
    needs: &[KindNeeds],
    mut ranges: impl FnMut(i32, i32) -> Vec<(i64, i64)>,
) -> Vec<(i32, i32)> {
    let mut fits = |d: i32, r: i32| {
        let got = ranges(d, r);
        assert_eq!(got.len(), needs.len(), "one range per attack kind");
        let reach = needs
            .iter()
            .zip(&got)
            .all(|(n, (_, max))| *max >= n.largest && n.lethal.is_none_or(|b| *max >= b));
        let cover = needs.iter().zip(&got).all(|(n, (min, _))| *min <= n.least);
        (reach, cover)
    };
    let upper = *defences.end();
    let mut out = Vec::new();
    for d in defences {
        // "Covers" (every least hit above the model's minimum) holds on a suffix of
        // 0 ..= bound: none at this defence when the bound does not cover.
        if !fits(d, resistance_bound).1 {
            continue;
        }
        let (mut low, mut high) = (-1, resistance_bound);
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            if fits(d, mid).1 {
                high = mid;
            } else {
                low = mid;
            }
        }
        let cover_start = high;
        // "Reaches" (the model's maximum at every largest hit and lethal bound) holds on a prefix:
        // none of the covering resistances reaches when the least of them does not.
        if !fits(d, cover_start).0 {
            continue;
        }
        let (mut low, mut high) = (cover_start, resistance_bound);
        assert!(
            !fits(d, resistance_bound).0,
            "Θ reaches the resistance bound {resistance_bound} at defence {d}"
        );
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            if fits(d, mid).0 {
                low = mid;
            } else {
                high = mid;
            }
        }
        let reach_end = low;
        assert_ne!(d, upper, "Θ reaches the defence bound {upper}");
        for r in cover_start..=reach_end {
            let (reach, cover) = fits(d, r);
            assert!(reach && cover, "({d}, {r}) is in Θ");
            out.push((d, r));
        }
        if cover_start > 0 {
            assert!(
                !fits(d, cover_start - 1).1,
                "({d}, {}) is not in Θ",
                cover_start - 1
            );
        }
        assert!(
            !fits(d, reach_end + 1).0,
            "({d}, {}) is not in Θ",
            reach_end + 1
        );
    }
    out
}

/// The approved element of Θ (§8.3, K161): the middle defence among those that admit a
/// resistance (the lower one of an even count), then the middle resistance at that defence.
pub fn middle_of(theta: &[(i32, i32)]) -> Option<(i32, i32)> {
    let mut defences: Vec<i32> = theta.iter().map(|(d, _)| *d).collect();
    defences.dedup();
    let d = *defences.get((defences.len().checked_sub(1)?) / 2)?;
    let resistances: Vec<i32> = theta
        .iter()
        .filter(|(x, _)| *x == d)
        .map(|(_, r)| *r)
        .collect();
    let r = *resistances.get((resistances.len().checked_sub(1)?) / 2)?;
    Some((d, r))
}
