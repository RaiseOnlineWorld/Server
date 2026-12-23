//! The statistics of the pre-registered parity tests (Phase 3 Task 34; `docs/phase-3/
//! observation-protocol.md` §8, K134, K161; R-TEST-5): the Pearson chi-square with the §8 bin rules
//! and their merging, its p-value, and the simulation p-value of §8.7. Nothing here knows a game
//! rule; the distributions come from the ports (`support/model.rs`).
//!
//! **The bin rules, as this module reads them** (§8.3, §8.4, §8.8; `parity.md` "Readings"):
//! - *Equal-probability runs:* a discrete distribution (its values in increasing order) is cut into
//!   `k` runs of consecutive values "whose model probabilities are as equal as possible": the cut
//!   whose run probabilities have the least sum of squared deviations from `1 / k` (exact dynamic
//!   programming; on a tie the earliest cut wins).
//! - *Merging ordered bins* (§8.2: "bins whose expected count is below 5 are merged, using the
//!   expected counts only"): while a bin's expected count is below 5 and more than one bin is
//!   left, the bin with the least expected count (the first of equal ones) joins its neighbour with
//!   the smaller expected count (the left one on a tie; at an end its only neighbour). The degrees
//!   of freedom count the bins after merging.
//! - *Pooling cells* (§8.7, P-DROP's unordered cells): every cell whose expected count is below 5
//!   goes into one "rare" cell.
//!
//! The chi-square p-value is the upper tail `Q(df / 2, x / 2)` of the regularized incomplete gamma
//! function (series below `a + 1`, Lentz's continued fraction above), with `Γ(df / 2)` from its
//! exact recurrence on halves; no table stands in for it, and none stands in for the simulation
//! p-value of §8.7.

#![allow(dead_code, reason = "each parity test uses its part of the module")]

use std::f64::consts::PI;

/// §8.2: the least expected count of a bin or cell.
pub const MIN_EXPECTED: f64 = 5.0;
/// The relative size of the last series or continued-fraction term (f64 precision).
const EPS: f64 = 1e-15;
/// The least magnitude of a continued-fraction term (Lentz's guard against a zero divisor).
const FPMIN: f64 = 1e-300;
/// The most terms of a series or continued fraction (never reached for the degrees of freedom of
/// §8, at most 19).
const MAX_TERMS: u32 = 10_000;

/// `ln Γ(df / 2)` for a whole number of degrees of freedom `df ≥ 1`: `Γ(1) = 1`, `Γ(1/2) = √π`,
/// `Γ(a + 1) = a Γ(a)`.
fn ln_gamma_half(df: u32) -> f64 {
    let (mut a, mut ln) = if df.is_multiple_of(2) {
        (1.0, 0.0)
    } else {
        (0.5, 0.5 * PI.ln())
    };
    let target = f64::from(df) / 2.0;
    while a < target {
        ln += a.ln();
        a += 1.0;
    }
    ln
}

/// The upper tail `P(X² ≥ x)` of the chi-square distribution with `df ≥ 1` degrees of freedom.
pub fn chi_square_sf(x: f64, df: u32) -> f64 {
    assert!(df >= 1, "a chi-square has at least one degree of freedom");
    if x <= 0.0 {
        return 1.0;
    }
    let a = f64::from(df) / 2.0;
    let z = x / 2.0;
    let front = (-z + a * z.ln() - ln_gamma_half(df)).exp();
    if z < a + 1.0 {
        // The series of the lower tail P(a, z).
        let mut term = 1.0 / a;
        let mut sum = term;
        let mut n = 0;
        while term.abs() > sum.abs() * EPS {
            n += 1;
            assert!(n < MAX_TERMS, "the gamma series converges");
            term *= z / (a + f64::from(n));
            sum += term;
        }
        1.0 - sum * front
    } else {
        // Lentz's continued fraction of the upper tail Q(a, z).
        let mut b = z + 1.0 - a;
        let mut c = 1.0 / FPMIN;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..MAX_TERMS {
            let an = -f64::from(i) * (f64::from(i) - a);
            b += 2.0;
            d = an * d + b;
            if d.abs() < FPMIN {
                d = FPMIN;
            }
            c = b + an / c;
            if c.abs() < FPMIN {
                c = FPMIN;
            }
            d = 1.0 / d;
            let delta = d * c;
            h *= delta;
            if (delta - 1.0).abs() < EPS {
                return front * h;
            }
        }
        panic!("the gamma continued fraction converges");
    }
}

/// Pearson's `X² = Σ (O − E)² / E` over cells with positive expected counts.
pub fn pearson(observed: &[f64], expected: &[f64]) -> f64 {
    assert_eq!(
        observed.len(),
        expected.len(),
        "one expected count per cell"
    );
    observed
        .iter()
        .zip(expected)
        .map(|(o, e)| {
            assert!(*e > 0.0, "a cell with an expected count of 0");
            (o - e) * (o - e) / e
        })
        .sum()
}

/// The starts of the `k` equal-probability runs of a distribution whose probabilities, in the
/// order of increasing value, are `probs` (module documentation); `None` when it has fewer than
/// `k` values.
pub fn equal_probability_runs(probs: &[f64], k: usize) -> Option<Vec<usize>> {
    let n = probs.len();
    if k == 0 || n < k {
        return None;
    }
    let target = 1.0 / k as f64;
    let mut prefix = vec![0.0; n + 1];
    for (i, p) in probs.iter().enumerate() {
        prefix[i + 1] = prefix[i] + p;
    }
    let cost = |from: usize, to: usize| {
        let d = prefix[to] - prefix[from] - target;
        d * d
    };
    // best[r][j]: the least cost of cutting the first j values into r runs; from[r][j] the start of
    // the last run.
    let mut best = vec![vec![f64::INFINITY; n + 1]; k + 1];
    let mut from = vec![vec![0usize; n + 1]; k + 1];
    best[0][0] = 0.0;
    for r in 1..=k {
        for j in r..=n {
            for i in (r - 1)..j {
                let c = best[r - 1][i] + cost(i, j);
                if c < best[r][j] {
                    best[r][j] = c;
                    from[r][j] = i;
                }
            }
        }
    }
    let mut starts = vec![0usize; k];
    let mut j = n;
    for r in (1..=k).rev() {
        let i = from[r][j];
        starts[r - 1] = i;
        j = i;
    }
    Some(starts)
}

/// The run (0-based) that holds the value at `index`, for run `starts` from
/// [`equal_probability_runs`].
pub fn run_of(starts: &[usize], index: usize) -> usize {
    starts.iter().rposition(|s| *s <= index).unwrap_or(0)
}

/// The probability of each run.
pub fn run_probabilities(probs: &[f64], starts: &[usize]) -> Vec<f64> {
    let mut out = vec![0.0; starts.len()];
    for (i, p) in probs.iter().enumerate() {
        out[run_of(starts, i)] += p;
    }
    out
}

/// The merged bin of each ordered bin (module documentation): `groups[i]` is the merged bin of bin
/// `i`, numbered from 0 in order.
pub fn merge_ordered(expected: &[f64]) -> Vec<usize> {
    // Each merged bin: (its expected count, the original bins it holds).
    let mut bins: Vec<(f64, Vec<usize>)> = expected
        .iter()
        .enumerate()
        .map(|(i, e)| (*e, vec![i]))
        .collect();
    while bins.len() > 1 {
        let Some((at, _)) = bins
            .iter()
            .enumerate()
            .filter(|(_, (e, _))| *e < MIN_EXPECTED)
            .fold(None::<(usize, f64)>, |least, (i, (e, _))| match least {
                Some((_, l)) if l <= *e => least,
                _ => Some((i, *e)),
            })
        else {
            break;
        };
        let neighbour = if at == 0 {
            1
        } else if at + 1 == bins.len() {
            at - 1
        } else if bins[at + 1].0 < bins[at - 1].0 {
            at + 1
        } else {
            at - 1
        };
        let (low, high) = (at.min(neighbour), at.max(neighbour));
        let (e, members) = bins.remove(high);
        bins[low].0 += e;
        bins[low].1.extend(members);
    }
    let mut groups = vec![0; expected.len()];
    for (g, (_, members)) in bins.iter().enumerate() {
        for m in members {
            groups[*m] = g;
        }
    }
    groups
}

/// The pooled cell of each unordered cell (§8.7): cells with an expected count of at least 5 keep
/// their own cell in order; every other cell goes into one last "rare" cell. The second value is
/// whether a rare cell exists.
pub fn pool_rare(expected: &[f64]) -> (Vec<usize>, bool) {
    let kept = expected.iter().filter(|e| **e >= MIN_EXPECTED).count();
    let mut next = 0;
    let groups = expected
        .iter()
        .map(|e| {
            if *e >= MIN_EXPECTED {
                next += 1;
                next - 1
            } else {
                kept
            }
        })
        .collect();
    (groups, kept < expected.len())
}

/// The counts of `values` summed into `groups` (one per cell) over `n` merged cells.
pub fn sum_into(values: &[f64], groups: &[usize], n: usize) -> Vec<f64> {
    let mut out = vec![0.0; n];
    for (v, g) in values.iter().zip(groups) {
        out[*g] += v;
    }
    out
}

/// The result of one chi-square test.
#[derive(Debug, Clone, PartialEq)]
pub struct ChiSquare {
    /// The observed counts of the cells after merging.
    pub observed: Vec<f64>,
    /// Their expected counts.
    pub expected: Vec<f64>,
    /// The statistic.
    pub x2: f64,
    /// The degrees of freedom: cells − 1 − fitted parameters.
    pub df: u32,
    /// The upper tail at `x2`.
    pub p: f64,
}

/// Pearson's test of ordered bins after [`merge_ordered`], with `fitted` parameters.
pub fn ordered_test(observed: &[f64], expected: &[f64], fitted: u32) -> ChiSquare {
    let groups = merge_ordered(expected);
    let n = groups.iter().max().map_or(0, |g| g + 1);
    let o = sum_into(observed, &groups, n);
    let e = sum_into(expected, &groups, n);
    let x2 = pearson(&o, &e);
    let df = u32::try_from(n)
        .ok()
        .and_then(|n| n.checked_sub(1 + fitted))
        .filter(|df| *df >= 1)
        .expect("at least one degree of freedom is left after merging");
    ChiSquare {
        observed: o,
        expected: e,
        x2,
        df,
        p: chi_square_sf(x2, df),
    }
}

/// The p-value of §8.7 by simulation: `(1 + #{replicates with X² ≥ observed}) / (B + 1)`, and B.
pub fn simulated_p_value(observed: f64, replicates: impl IntoIterator<Item = f64>) -> (f64, usize) {
    let mut b = 0usize;
    let mut at_least = 0usize;
    for x2 in replicates {
        b += 1;
        if x2 >= observed {
            at_least += 1;
        }
    }
    ((1 + at_least) as f64 / (b + 1) as f64, b)
}
