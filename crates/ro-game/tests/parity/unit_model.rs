//! The draw enumeration and Θ (`support/model.rs`) on hand-computed cases (Task 34).

use crate::model::*;
use ro_game::random_stream::FRandomStream;

#[test]
fn the_step_runs_backwards() {
    let lcg = Lcg::read();
    for seed in [0u32, 1, 0xDEAD_BEEF, u32::MAX] {
        let mut s = FRandomStream::with_seed(lcg.previous(seed));
        assert_eq!(s.step(), seed);
    }
    // A stream drawing fraction j: its draw is j / 2^23.
    let mut s = lcg.stream_drawing(3, 7);
    assert_eq!(s.fraction(), 3.0_f32 / 8_388_608.0_f32);
    assert_eq!(s.seed, Lcg::state_of(3, 7));
}

#[test]
fn a_rand_range_distribution_counts_its_fractions() {
    // RandRange(0, 1): trunc(f × 2) is 0 for the lower half of the fractions, 1 for the upper.
    let lcg = Lcg::read();
    let pmf = one_draw_pmf(&lcg, |s| i64::from(s.rand_range(0, 1)));
    assert_eq!(pmf.values, vec![0, 1]);
    assert_eq!(pmf.probs, vec![0.5, 0.5]);
    // RandRange(1, 3): every value has about a third; the shares sum to 1.
    let pmf = one_draw_pmf(&lcg, |s| i64::from(s.rand_range(1, 3)));
    assert_eq!(pmf.values, vec![1, 2, 3]);
    assert!((pmf.probs.iter().sum::<f64>() - 1.0).abs() < 1e-15);
    assert!(pmf.probs.iter().all(|p| (p - 1.0 / 3.0).abs() < 1e-6));
}

#[test]
fn theta_finds_the_fitting_box_of_a_monotone_model() {
    // A model whose range is [100 − d − r, 120 − d − r]: a hit of 90 needs min ≤ 90 and max ≥
    // 90, so 10 ≤ d + r ≤ 30, with d, r ≥ 0 and d ≤ 40.
    let needs = [KindNeeds {
        least: 90,
        largest: 90,
        lethal: None,
    }];
    let model = |d: i32, r: i32| vec![(i64::from(100 - d - r), i64::from(120 - d - r))];
    let set = theta(0..=40, 100, &needs, model);
    let expected: i32 = (0..=30).map(|d| 30 - d - (10 - d).max(0) + 1).sum();
    assert_eq!(set.len(), usize::try_from(expected).unwrap());
    assert!(set.contains(&(0, 10)) && set.contains(&(30, 0)) && !set.contains(&(0, 9)));
    // Defences 0 … 30; the lower middle 15 holds the resistances 0 … 15 → 7.
    assert_eq!(middle_of(&set), Some((15, 7)));
}
