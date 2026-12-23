//! The statistics module (`support/stats.rs`) on hand-computed cases (Task 34).

use crate::stats::*;

/// The bound of a floating-point comparison: the relative precision the series and the
/// continued fraction stop at, with room for the rounding of the closed forms.
const CLOSE: f64 = 1e-12;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= CLOSE * b.abs().max(1.0)
}

#[test]
fn chi_square_tail_matches_the_closed_forms() {
    // df 2: e^(−x/2); df 4: e^(−x/2)(1 + x/2); df 6: e^(−x/2)(1 + x/2 + x²/8); both branches
    // (x/2 below and above a + 1).
    for x in [0.5_f64, 1.0, 3.0, 4.0, 9.0, 20.0, 40.0] {
        let h = x / 2.0;
        let e = (-h).exp();
        assert!(close(chi_square_sf(x, 2), e), "df 2, x {x}");
        assert!(close(chi_square_sf(x, 4), e * (1.0 + h)), "df 4, x {x}");
        assert!(
            close(chi_square_sf(x, 6), e * (1.0 + h + h * h / 2.0)),
            "df 6, x {x}"
        );
    }
    assert_eq!(chi_square_sf(0.0, 3), 1.0);
}

#[test]
fn chi_square_tail_brackets_the_registered_critical_values() {
    // §8.3 (11 and, after K161, 10 degrees of freedom), §8.4 (4): each published critical value
    // at α = 0.01 is the exact one rounded to three decimals (24.72497, 23.20925, 13.27670), so
    // the exact one lies within 0.001 of it on the side the rounding left.
    for (df, low, high) in [
        (11, 24.724, 24.725),
        (10, 23.209, 23.210),
        (4, 13.276, 13.277),
    ] {
        assert!(chi_square_sf(low, df) > 0.01, "df {df}");
        assert!(chi_square_sf(high, df) < 0.01, "df {df}");
    }
}

#[test]
fn pearson_sums_the_cells() {
    // (10 − 20)² / 20 + 0 + (30 − 20)² / 20 = 10.
    assert_eq!(pearson(&[10.0, 20.0, 30.0], &[20.0, 20.0, 20.0]), 10.0);
}

#[test]
fn runs_take_the_least_squared_deviation() {
    // 0.1 0.2 0.3 0.4 into 2: {0.1 0.2 0.3}{0.4} costs 0.02, {0.1 0.2}{0.3 0.4} 0.08,
    // {0.1}{…} 0.32.
    assert_eq!(
        equal_probability_runs(&[0.1, 0.2, 0.3, 0.4], 2),
        Some(vec![0, 3])
    );
    // Four equal values into 2: the even cut.
    assert_eq!(equal_probability_runs(&[0.25; 4], 2), Some(vec![0, 2]));
    // A tie (0.5 | 0.25 0.25 and 0.5 0.25 | 0.25 both cost 0.125 … the first cut wins).
    assert_eq!(
        equal_probability_runs(&[0.25, 0.5, 0.25], 2),
        Some(vec![0, 1])
    );
    // Fewer values than runs.
    assert_eq!(equal_probability_runs(&[0.5, 0.5], 3), None);
    let starts = vec![0, 3];
    assert_eq!(run_of(&starts, 2), 0);
    assert_eq!(run_of(&starts, 3), 1);
    let p = run_probabilities(&[0.1, 0.2, 0.3, 0.4], &starts);
    assert!(close(p[0], 0.6) && close(p[1], 0.4));
}

#[test]
fn small_ordered_bins_merge_by_expected_counts() {
    // 2 has one neighbour → [12, 3, 10]; 3 joins its smaller neighbour 10 → [12, 13].
    assert_eq!(merge_ordered(&[2.0, 10.0, 3.0, 10.0]), vec![0, 0, 1, 1]);
    // Nothing below 5.
    assert_eq!(merge_ordered(&[5.0, 6.0]), vec![0, 1]);
    // A tie of the neighbours goes left: 4 between 7 and 7 → [11, 7].
    assert_eq!(merge_ordered(&[7.0, 4.0, 7.0]), vec![0, 0, 1]);
    // Everything below 5 ends in one bin.
    assert_eq!(merge_ordered(&[1.0, 1.0, 1.0]), vec![0, 0, 0]);
}

#[test]
fn rare_cells_are_pooled() {
    assert_eq!(pool_rare(&[10.0, 2.0, 7.0, 4.9]), (vec![0, 2, 1, 2], true));
    assert_eq!(pool_rare(&[10.0, 7.0]), (vec![0, 1], false));
}

#[test]
fn ordered_test_counts_the_merged_bins() {
    // Bins [2, 10, 3, 10] merge to [12, 13]; observed [1, 12, 4, 8] → [13, 12]; X² = 1/12 +
    // 1/13; no fitted parameter: 2 merged bins leave 1 degree of freedom.
    let t = ordered_test(&[1.0, 12.0, 4.0, 8.0], &[2.0, 10.0, 3.0, 10.0], 0);
    assert_eq!(
        (t.observed.clone(), t.expected.clone()),
        (vec![13.0, 12.0], vec![12.0, 13.0])
    );
    assert!(close(t.x2, 1.0 / 12.0 + 1.0 / 13.0));
    assert_eq!(t.df, 1);
    assert!(close(t.p, chi_square_sf(t.x2, 1)));
}

#[test]
fn simulated_p_value_counts_replicates_at_least_as_large() {
    // Two of four replicates reach 5: (1 + 2) / (4 + 1).
    assert_eq!(simulated_p_value(5.0, [1.0, 5.0, 7.0, 2.0]), (0.6, 4));
    assert_eq!(simulated_p_value(5.0, []), (1.0, 0));
}
