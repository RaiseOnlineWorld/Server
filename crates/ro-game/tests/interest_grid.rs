//! The interest grid and the visible-set update (plan Phase 2 Task 10; spec 9.5, K113 Q4).
//!
//! The values here (cell size, radii, hysteresis, cap) are test values: the real enter radius comes
//! from the relevancy facts (Task 16) and the configuration (Task 14).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use glam::Vec3;
use proptest::prelude::*;
use ro_game::interest::{
    InterestConfig, InterestConfigError, InterestGrid, InterestRadius, Subject, VisibleDiff,
    VisibleSet, update_visible,
};
use ro_game::unit::{PlayerId, UnitRef};
use slotmap::SlotMap;
use std::collections::BTreeSet;
use std::num::NonZeroU32;

/// 80 m, the CDO cull radius of the pawn (docs/phase-2/re/R-01-15-relevancy.md); exit 88 m with
/// the 10 % test hysteresis.
const ENTER_CM: u32 = 8000;
const EXIT_CM: u32 = 8800;

fn cfg() -> InterestConfig {
    InterestConfig {
        cell_size_cm: 5000,
        hysteresis_pct: 10,
        max_visible: 100,
        update_every_ticks: 4,
    }
}

/// `n` distinct units in ascending `UnitRef` order.
fn units(n: usize) -> Vec<UnitRef> {
    let mut arena: SlotMap<PlayerId, ()> = SlotMap::with_key();
    let mut out: Vec<UnitRef> = (0..n).map(|_| UnitRef::Player(arena.insert(()))).collect();
    out.sort();
    out
}

fn at_x(x: f32) -> Vec3 {
    Vec3::new(x, 0.0, 0.0)
}

fn subject(unit: UnitRef, pos: Vec3) -> Subject {
    Subject {
        unit,
        pos,
        radius: InterestRadius { enter_cm: ENTER_CM },
        always_relevant: false,
    }
}

fn set_of(units: &[UnitRef]) -> VisibleSet {
    units.iter().copied().collect()
}

/// One update from `current`; the set after it.
fn step(current: &mut VisibleSet, subjects: &[Subject], cfg: &InterestConfig) -> VisibleDiff {
    let diff = update_visible(current, Vec3::ZERO, subjects, cfg);
    current.apply(&diff);
    diff
}

#[test]
fn subject_inside_enter_radius_enters() {
    let u = units(2);
    let diff = update_visible(
        &VisibleSet::default(),
        Vec3::ZERO,
        &[subject(u[0], at_x(7999.0)), subject(u[1], at_x(-3000.0))],
        &cfg(),
    );
    assert_eq!(diff.enter, vec![u[1], u[0]]);
    assert!(diff.leave.is_empty());
}

#[test]
fn subject_between_enter_and_exit_radius_stays_and_does_not_enter() {
    let u = units(2);
    // u[0] is visible, u[1] is not; both stand between the enter and the exit radius (3D distance).
    let current = set_of(&[u[0]]);
    let between = Vec3::new(6000.0, 5000.0, 1000.0); // ~7810 cm horizontally, ~7874 cm in 3D
    let between_3d = Vec3::new(6000.0, 5000.0, 3000.0); // ~8367 cm in 3D
    assert!(between_3d.length() > ENTER_CM as f32 && between_3d.length() < EXIT_CM as f32);
    let diff = update_visible(
        &current,
        Vec3::ZERO,
        &[subject(u[0], between_3d), subject(u[1], between_3d)],
        &cfg(),
    );
    assert!(diff.enter.is_empty(), "{diff:?}");
    assert!(diff.leave.is_empty(), "{diff:?}");
    // Exactly on the exit radius still counts as inside it; exactly on the enter radius does not
    // enter (UE: relevant while the squared distance is below NetCullDistanceSquared).
    let diff = update_visible(
        &current,
        Vec3::ZERO,
        &[
            subject(u[0], at_x(EXIT_CM as f32)),
            subject(u[1], at_x(ENTER_CM as f32)),
        ],
        &cfg(),
    );
    assert_eq!(diff, VisibleDiff::default());
    // Inside the enter radius by the 3D distance only after the height difference shrinks.
    let diff = update_visible(
        &current,
        Vec3::ZERO,
        &[subject(u[0], between), subject(u[1], between)],
        &cfg(),
    );
    assert_eq!(diff.enter, vec![u[1]]);
    assert!(diff.leave.is_empty());
}

#[test]
fn subject_outside_exit_radius_leaves() {
    let u = units(3);
    let current = set_of(&u);
    let diff = update_visible(
        &current,
        Vec3::ZERO,
        &[
            subject(u[0], at_x(EXIT_CM as f32 + 1.0)),
            subject(u[1], Vec3::new(0.0, 0.0, -9000.0)),
            subject(u[2], at_x(100.0)),
        ],
        &cfg(),
    );
    assert!(diff.enter.is_empty());
    assert_eq!(diff.leave, vec![u[0], u[1]]);
}

#[test]
fn each_subject_uses_its_own_class_radius() {
    // MerchantProxyLite_C keeps the engine's 150 m cull radius, the pawn 80 m (R-01 CDO reads).
    let u = units(2);
    let far = InterestRadius { enter_cm: 15_000 };
    let wide = Subject {
        radius: far,
        ..subject(u[0], at_x(12_000.0))
    };
    let diff = update_visible(
        &VisibleSet::default(),
        Vec3::ZERO,
        &[wide, subject(u[1], at_x(12_000.0))],
        &cfg(),
    );
    assert_eq!(diff.enter, vec![u[0]]);
    // Its exit radius is its own enter radius plus the hysteresis: 16 500 cm.
    let current = set_of(&[u[0]]);
    let stays = Subject {
        pos: at_x(16_500.0),
        ..wide
    };
    assert!(update_visible(&current, Vec3::ZERO, &[stays], &cfg()).is_empty());
    let leaves = Subject {
        pos: at_x(16_501.0),
        ..wide
    };
    assert_eq!(
        update_visible(&current, Vec3::ZERO, &[leaves], &cfg()).leave,
        vec![u[0]]
    );
}

#[test]
fn visible_unit_missing_from_the_subjects_leaves() {
    let u = units(2);
    let current = set_of(&u);
    let diff = update_visible(&current, Vec3::ZERO, &[subject(u[1], at_x(10.0))], &cfg());
    assert_eq!(diff.leave, vec![u[0]]);
    assert!(diff.enter.is_empty());
}

#[test]
fn walking_across_the_edge_does_not_flap() {
    // Review Focus 1: a subject walks back and forth across the enter radius, then across the exit
    // radius; each crossing band produces exactly one transition.
    let u = units(1)[0];
    let cfg = cfg();
    let mut current = VisibleSet::default();
    let mut enters = 0usize;
    let mut leaves = 0usize;
    let walk: Vec<f32> = [9000.0, 8500.0, 8100.0, 7990.0]
        .into_iter()
        .chain((0..50).flat_map(|_| [8010.0, 7990.0, 8790.0, 7900.0, 8800.0]))
        .chain([8801.0])
        .chain((0..50).flat_map(|_| [8790.0, 8001.0, 8000.0, 8801.0, 8799.0]))
        .collect();
    let mut transitions = Vec::new();
    for (i, x) in walk.iter().enumerate() {
        let diff = step(&mut current, &[subject(u, at_x(*x))], &cfg);
        enters += diff.enter.len();
        leaves += diff.leave.len();
        if !diff.enter.is_empty() || !diff.leave.is_empty() {
            transitions.push(i);
        }
    }
    assert_eq!(enters, 1, "transitions at steps {transitions:?}");
    assert_eq!(leaves, 1, "transitions at steps {transitions:?}");
    assert_eq!(transitions, vec![3, 254]);
    assert!(current.is_empty());
}

#[test]
fn cap_keeps_the_nearest() {
    let u = units(5);
    let cfg = InterestConfig {
        max_visible: 2,
        ..cfg()
    };
    let subjects = [
        subject(u[0], at_x(100.0)),
        subject(u[1], at_x(300.0)),
        subject(u[2], at_x(-200.0)),
        subject(u[3], at_x(400.0)),
    ];
    let diff = update_visible(&VisibleSet::default(), Vec3::ZERO, &subjects, &cfg);
    assert_eq!(diff.enter, vec![u[0], u[2]]);

    // A visible but farther subject gives its slot to a nearer newcomer.
    let current = set_of(&[u[1], u[3]]);
    let diff = update_visible(&current, Vec3::ZERO, &subjects, &cfg);
    assert_eq!(diff.enter, vec![u[0], u[2]]);
    assert_eq!(diff.leave, vec![u[1], u[3]]);

    // Equal distances: the lower `UnitRef` wins.
    let tie = [
        subject(u[4], at_x(500.0)),
        subject(u[3], at_x(-500.0)),
        subject(u[1], at_x(50.0)),
    ];
    let diff = update_visible(&VisibleSet::default(), Vec3::ZERO, &tie, &cfg);
    assert_eq!(diff.enter, vec![u[1], u[3]]);
}

#[test]
fn enter_list_is_sorted_by_distance() {
    let u = units(6);
    let subjects = [
        subject(u[0], at_x(5000.0)),
        subject(u[1], Vec3::new(0.0, -1000.0, 0.0)),
        subject(u[2], at_x(3000.0)),
        subject(u[3], Vec3::new(0.0, 0.0, 2000.0)),
        subject(u[4], at_x(-1000.0)),
        subject(u[5], at_x(9000.0)),
    ];
    let diff = update_visible(&VisibleSet::default(), Vec3::ZERO, &subjects, &cfg());
    assert_eq!(diff.enter, vec![u[1], u[4], u[3], u[2], u[0]]);
}

#[test]
fn always_relevant_never_leaves() {
    let u = units(3);
    let always = |unit, pos| Subject {
        always_relevant: true,
        ..subject(unit, pos)
    };
    let mut current = VisibleSet::default();
    // Enters at any distance.
    let diff = step(&mut current, &[always(u[0], at_x(1.0e6))], &cfg());
    assert_eq!(diff.enter, vec![u[0]]);
    // Never leaves by distance, nor when the cap is full of nearer subjects.
    let capped = InterestConfig {
        max_visible: 1,
        ..cfg()
    };
    for x in [1.0e7_f32, -5.0e5, 20000.0, 8801.0] {
        let diff = step(
            &mut current,
            &[
                always(u[0], at_x(x)),
                subject(u[1], at_x(10.0)),
                subject(u[2], at_x(20.0)),
            ],
            &capped,
        );
        assert!(!diff.leave.contains(&u[0]), "{diff:?}");
    }
    assert!(current.contains(u[0]));
    assert_eq!(
        current.len(),
        1,
        "the cap leaves no room beside the always-relevant subject"
    );
}

#[test]
fn cap_does_not_flap_between_subjects_at_similar_distances() {
    // Task 10 review I-1: with one place left, a visible subject and a newcomer whose distances
    // cross back and forth inside the hysteresis band never swap.
    let u = units(2);
    let cfg = InterestConfig {
        max_visible: 1,
        ..cfg()
    };
    let mut current = VisibleSet::default();
    let diff = step(&mut current, &[subject(u[0], at_x(3000.0))], &cfg);
    assert_eq!(diff.enter, vec![u[0]]);
    let mut transitions = 0usize;
    for i in 0..100 {
        let (a, b) = if i % 2 == 0 {
            (3000.0, 2900.0)
        } else {
            (2900.0, 3000.0)
        };
        let diff = step(
            &mut current,
            &[subject(u[0], at_x(a)), subject(u[1], at_x(-b))],
            &cfg,
        );
        transitions += diff.enter.len() + diff.leave.len();
    }
    assert_eq!(transitions, 0);
    assert!(current.contains(u[0]));
    // A newcomer nearer by more than the hysteresis factor takes the place (3000 / 1.1 = 2727).
    let diff = step(
        &mut current,
        &[subject(u[0], at_x(3000.0)), subject(u[1], at_x(-2700.0))],
        &cfg,
    );
    assert_eq!(diff.enter, vec![u[1]]);
    assert_eq!(diff.leave, vec![u[0]]);
    // Without hysteresis an exact tie keeps the visible subject, even against a lower UnitRef.
    let no_band = InterestConfig {
        hysteresis_pct: 0,
        ..cfg
    };
    let diff = step(
        &mut current,
        &[subject(u[0], at_x(2000.0)), subject(u[1], at_x(-2000.0))],
        &no_band,
    );
    assert!(diff.is_empty(), "{diff:?}");
    assert!(current.contains(u[1]));
}

#[test]
fn non_finite_positions_never_enter_and_visible_ones_leave() {
    // Task 10 review I-2 (R-PROTO-7): a NaN or infinite position measures as never within reach.
    let u = units(4);
    let current = set_of(&[u[0], u[1]]);
    let subjects = [
        subject(u[0], Vec3::new(f32::NAN, 0.0, 0.0)),
        subject(u[1], Vec3::new(f32::INFINITY, 0.0, 0.0)),
        subject(u[2], Vec3::new(0.0, f32::NAN, 0.0)),
        subject(u[3], Vec3::new(f32::NEG_INFINITY, 0.0, 0.0)),
    ];
    let diff = update_visible(&current, Vec3::ZERO, &subjects, &cfg());
    assert!(diff.enter.is_empty(), "{diff:?}");
    assert_eq!(diff.leave, vec![u[0], u[1]]);
    // A viewer at a non-finite position sees nothing new and keeps nothing.
    let near = [subject(u[0], at_x(10.0)), subject(u[2], at_x(20.0))];
    for viewer in [
        Vec3::NAN,
        Vec3::new(f32::INFINITY, 0.0, 0.0),
        Vec3::new(0.0, 0.0, f32::NEG_INFINITY),
    ] {
        let diff = update_visible(&set_of(&[u[0]]), viewer, &near, &cfg());
        assert!(diff.enter.is_empty(), "{viewer:?}: {diff:?}");
        assert_eq!(diff.leave, vec![u[0]], "{viewer:?}");
    }
}

#[test]
fn huge_coordinates_are_measured_without_overflow() {
    // The distance is taken in f64, so f32::MAX coordinates neither overflow nor panic.
    let u = units(2);
    let edge = Vec3::splat(f32::MAX);
    let diff = update_visible(
        &VisibleSet::default(),
        edge,
        &[subject(u[0], edge), subject(u[1], -edge)],
        &cfg(),
    );
    assert_eq!(diff.enter, vec![u[0]]);
    assert!(diff.leave.is_empty());
}

#[test]
fn grid_files_non_finite_and_huge_positions_without_panic() {
    // Task 10 review I-2: a NaN coordinate files to cell 0 (the caller's distance check refuses
    // it), an infinite or huge one to the clamped outermost cell; removal at the filed position
    // finds every one again.
    let u = units(5);
    let mut grid = grid();
    let nan = Vec3::new(f32::NAN, f32::NAN, 0.0);
    let inf = Vec3::new(f32::INFINITY, f32::INFINITY, 0.0);
    let neg_huge = Vec3::new(-f32::MAX, -f32::MAX, 0.0);
    let huge_x = Vec3::new(f32::MAX, 1.0, 0.0);
    let origin = Vec3::new(1.0, 1.0, 0.0);
    let filed = [nan, inf, neg_huge, huge_x, origin];
    for (unit, pos) in u.iter().zip(filed) {
        grid.insert(*unit, pos);
    }
    assert_eq!(grid.len(), 5);

    let near: BTreeSet<UnitRef> = candidates(&grid, Vec3::ZERO, 100).into_iter().collect();
    assert_eq!(near, BTreeSet::from([u[0], u[4]]));
    for centre in [nan, inf, Vec3::new(0.0, f32::NEG_INFINITY, 0.0)] {
        assert!(candidates(&grid, centre, 100).is_empty(), "{centre:?}");
    }
    let far: BTreeSet<UnitRef> = candidates(&grid, Vec3::splat(f32::MAX), 100)
        .into_iter()
        .collect();
    assert_eq!(far, BTreeSet::from([u[1]]));
    let far_low: BTreeSet<UnitRef> = candidates(&grid, Vec3::splat(-f32::MAX), u32::MAX)
        .into_iter()
        .collect();
    assert!(far_low.contains(&u[2]), "{far_low:?}");

    for (unit, pos) in u.iter().zip(filed) {
        grid.remove(*unit, pos);
    }
    assert_eq!(grid.len(), 0);
    assert!(candidates(&grid, Vec3::ZERO, u32::MAX).is_empty());
}

fn grid() -> InterestGrid {
    InterestGrid::new(NonZeroU32::new(1000).unwrap())
}

fn candidates(grid: &InterestGrid, center: Vec3, radius_cm: u32) -> Vec<UnitRef> {
    grid.candidates(center, radius_cm).collect()
}

#[test]
fn relocate_across_cells_keeps_one_entry() {
    let u = units(1)[0];
    let mut grid = grid();
    let a = Vec3::new(100.0, 100.0, 0.0);
    let b = Vec3::new(5500.0, -2500.0, 0.0);
    grid.insert(u, a);
    grid.relocate(u, a, b);
    assert_eq!(grid.len(), 1);
    assert_eq!(candidates(&grid, Vec3::ZERO, 20_000), vec![u]);
    assert!(candidates(&grid, a, 10).is_empty());
    assert_eq!(candidates(&grid, b, 10), vec![u]);
    // A move inside one cell changes nothing.
    let c = Vec3::new(5900.0, -2100.0, 50.0);
    grid.relocate(u, b, c);
    assert_eq!(grid.len(), 1);
    assert_eq!(candidates(&grid, c, 10), vec![u]);
    grid.remove(u, c);
    assert_eq!(grid.len(), 0);
    assert!(candidates(&grid, Vec3::ZERO, 20_000).is_empty());
}

#[test]
fn candidates_cover_cells_overlapping_the_radius() {
    // Cells of 1000 cm; a circle of 600 cm around (500, 500) overlaps cells -1..=1 on each axis
    // except the four corner cells.
    let u = units(6);
    let mut grid = grid();
    grid.insert(u[0], Vec3::new(1900.0, 500.0, 0.0)); // cell (1, 0): overlaps, unit itself 1400 cm away
    grid.insert(u[1], Vec3::new(500.0, -999.0, 0.0)); // cell (0, -1): overlaps
    grid.insert(u[2], Vec3::new(1001.0, 1001.0, 0.0)); // cell (1, 1): corner, 707 cm from its nearest point
    grid.insert(u[3], Vec3::new(2100.0, 500.0, 0.0)); // cell (2, 0): outside the radius
    grid.insert(u[4], Vec3::new(-1.0, -1.0, 0.0)); // cell (-1, -1): corner
    grid.insert(u[5], Vec3::new(600.0, 400.0, 99_999.0)); // cell (0, 0): the grid is horizontal
    let got: BTreeSet<UnitRef> = candidates(&grid, Vec3::new(500.0, 500.0, 0.0), 600)
        .into_iter()
        .collect();
    assert_eq!(got, BTreeSet::from([u[0], u[1], u[5]]));
}

#[test]
fn config_validate_refuses_zero_values() {
    assert_eq!(cfg().validate(), Ok(()));
    let zero_cell = InterestConfig {
        cell_size_cm: 0,
        ..cfg()
    };
    assert_eq!(zero_cell.validate(), Err(InterestConfigError::ZeroCellSize));
    let zero_cap = InterestConfig {
        max_visible: 0,
        ..cfg()
    };
    assert_eq!(
        zero_cap.validate(),
        Err(InterestConfigError::ZeroMaxVisible)
    );
    let zero_period = InterestConfig {
        update_every_ticks: 0,
        ..cfg()
    };
    assert_eq!(
        zero_period.validate(),
        Err(InterestConfigError::ZeroUpdateInterval)
    );
    let overflowing = InterestConfig {
        hysteresis_pct: u32::MAX,
        ..cfg()
    };
    assert_eq!(
        overflowing.validate(),
        Err(InterestConfigError::HysteresisOverflow)
    );
}

#[test]
fn exit_radius_is_the_enter_radius_plus_hysteresis_checked() {
    let r = InterestRadius { enter_cm: ENTER_CM };
    assert_eq!(r.exit_cm(10), Some(EXIT_CM));
    assert_eq!(r.exit_cm(0), Some(ENTER_CM));
    assert_eq!(r.exit_cm(25), Some(10_000));
    assert_eq!(InterestRadius { enter_cm: u32::MAX }.exit_cm(1), None);
}

#[derive(Debug, Clone)]
enum GridOp {
    Insert(Vec3),
    Relocate(usize, Vec3),
    Remove(usize),
}

fn coord() -> impl Strategy<Value = f32> {
    -20_000.0_f32..20_000.0
}

fn pos() -> impl Strategy<Value = Vec3> {
    (coord(), coord(), -2_000.0_f32..2_000.0).prop_map(|(x, y, z)| Vec3::new(x, y, z))
}

fn grid_op() -> impl Strategy<Value = GridOp> {
    prop_oneof![
        3 => pos().prop_map(GridOp::Insert),
        2 => (any::<usize>(), pos()).prop_map(|(i, p)| GridOp::Relocate(i, p)),
        1 => any::<usize>().prop_map(GridOp::Remove),
    ]
}

fn within(a: Vec3, b: Vec3, radius_cm: u32) -> bool {
    let d = (a - b).as_dvec3();
    d.length_squared() <= f64::from(radius_cm) * f64::from(radius_cm)
}

proptest! {
    #[test]
    fn grid_candidates_equal_brute_force_within_radius(
        cell in 100u32..5_000,
        ops in prop::collection::vec(grid_op(), 0..80),
        center in pos(),
        radius_cm in 0u32..15_000,
    ) {
        let mut grid = InterestGrid::new(NonZeroU32::new(cell).unwrap());
        let mut arena: SlotMap<PlayerId, ()> = SlotMap::with_key();
        // The live units and their positions, as the instance keeps them.
        let mut live: Vec<(UnitRef, Vec3)> = Vec::new();
        for op in ops {
            match op {
                GridOp::Insert(p) => {
                    let u = UnitRef::Player(arena.insert(()));
                    grid.insert(u, p);
                    live.push((u, p));
                }
                GridOp::Relocate(i, to) if !live.is_empty() => {
                    let i = i % live.len();
                    let (u, from) = live[i];
                    grid.relocate(u, from, to);
                    live[i].1 = to;
                }
                GridOp::Remove(i) if !live.is_empty() => {
                    let (u, p) = live.swap_remove(i % live.len());
                    grid.remove(u, p);
                }
                GridOp::Relocate(..) | GridOp::Remove(_) => {}
            }
        }
        prop_assert_eq!(grid.len(), live.len());
        let got: Vec<UnitRef> = grid.candidates(center, radius_cm).collect();
        let unique: BTreeSet<UnitRef> = got.iter().copied().collect();
        prop_assert_eq!(unique.len(), got.len(), "a candidate is yielded once");
        let positions: std::collections::HashMap<UnitRef, Vec3> = live.iter().copied().collect();
        let in_range: BTreeSet<UnitRef> = unique
            .iter()
            .copied()
            .filter(|u| within(positions[u], center, radius_cm))
            .collect();
        let brute: BTreeSet<UnitRef> = live
            .iter()
            .filter(|(_, p)| within(*p, center, radius_cm))
            .map(|(u, _)| *u)
            .collect();
        prop_assert_eq!(in_range, brute);
    }
}
