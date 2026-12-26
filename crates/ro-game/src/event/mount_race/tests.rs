#![allow(clippy::unwrap_used)]

use super::*;

const SPEED: f32 = 1000.0;
const LIMIT: Duration = Duration::from_secs(30 * 60);

fn at(x: f32) -> Vec3 {
    Vec3::new(x, 0.0, 0.0)
}

/// The finish: a box from x = 9,900 to 10,100.
fn finish() -> TriggerBox {
    TriggerBox {
        center: at(10_000.0),
        half_extent: Vec3::new(100.0, 500.0, 300.0),
    }
}

/// Racers 1 to `racers` stand at x = 0; the shortest time to the finish is 9.9 seconds.
fn race(racers: i64) -> (Race, Instant) {
    let started = Instant::now();
    let course = RaceCourse::new(finish(), SPEED, LIMIT).unwrap();
    let line = (1..=racers).map(|id| (CharacterId(id), at(0.0)));
    (Race::new(course, line, started), started)
}

fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn step(from: f32, to: f32, began: Instant, ended: Instant) -> RaceStep {
    RaceStep {
        from: at(from),
        to: at(to),
        began,
        ended,
    }
}

/// Racer `id` crosses the finish `after` the start.
fn cross(race: &mut Race, started: Instant, id: i64, after: Duration) -> RaceProgress {
    let began = started + after;
    race.step(
        CharacterId(id),
        &step(9_900.0, 9_950.0, began, began + millis(100)),
    )
}

fn places(race: &Race) -> Vec<(i64, u32)> {
    race.standings()
        .iter()
        .map(|standing| (standing.character.0, standing.place))
        .collect()
}

#[test]
fn a_step_through_the_box_touches_it_on_its_way() {
    let finish = finish();
    assert_eq!(finish.touched_after(at(9_800.0), at(10_200.0)), Some(0.25));
    assert_eq!(finish.touched_after(at(10_200.0), at(9_800.0)), Some(0.25));
    assert_eq!(finish.touched_after(at(9_950.0), at(20_000.0)), Some(0.0));
    assert_eq!(finish.touched_after(at(9_800.0), at(9_899.0)), None);
    assert_eq!(finish.touched_after(at(9_950.0), at(9_950.0)), Some(0.0));
    // Past the box, 600 to the side.
    let beside = Vec3::new(0.0, 600.0, 0.0);
    assert_eq!(
        finish.touched_after(at(9_800.0) + beside, at(10_200.0) + beside),
        None
    );
}

#[test]
fn a_course_needs_a_box_and_a_speed() {
    for speed in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(RaceCourse::new(finish(), speed, LIMIT), None);
    }
    let mut inside_out = finish();
    inside_out.half_extent.x = -1.0;
    assert_eq!(RaceCourse::new(inside_out, SPEED, LIMIT), None);
}

#[test]
fn rank_follows_progress() {
    let (mut race, started) = race(4);
    for (id, x) in [(1, 2_000.0), (2, 7_500.0), (3, 5_000.0)] {
        assert_eq!(
            race.step(
                CharacterId(id),
                &step(0.0, x, started, started + millis(8_000))
            ),
            RaceProgress::OnTheWay
        );
    }
    cross(&mut race, started, 4, millis(12_000));
    assert_eq!(places(&race), [(4, 1), (2, 2), (3, 3), (1, 4)]);
    let ways: Vec<u16> = race.standings().iter().map(|s| s.way_permille).collect();
    assert_eq!(ways, [1000, 750, 500, 200]);
}

#[test]
fn finishers_are_ordered_by_the_moment_inside_the_step() {
    let (mut race, started) = race(3);
    let (began, ended) = (started + millis(20_000), started + millis(20_400));
    // Both steps are reported in the same tick; racer 1 is 100 further from the box.
    assert_eq!(
        race.step(CharacterId(1), &step(9_700.0, 10_100.0, began, ended)),
        RaceProgress::Finished(millis(20_200))
    );
    assert_eq!(
        race.step(CharacterId(2), &step(9_800.0, 10_200.0, began, ended)),
        RaceProgress::Finished(millis(20_100))
    );
    // A longer step arrives later and holds an earlier crossing.
    assert_eq!(
        race.step(
            CharacterId(3),
            &step(
                9_900.0,
                10_000.0,
                started + millis(20_050),
                started + millis(21_000)
            )
        ),
        RaceProgress::Finished(millis(20_050))
    );
    assert_eq!(places(&race), [(3, 1), (2, 2), (1, 3)]);
}

#[test]
fn equal_times_have_a_stable_order() {
    let (mut race, started) = race(3);
    for id in [3, 1, 2] {
        cross(&mut race, started, id, millis(15_000));
    }
    assert_eq!(places(&race), [(1, 1), (2, 2), (3, 3)]);
}

#[test]
fn a_racer_finishes_once() {
    let (mut race, started) = race(2);
    assert_eq!(
        cross(&mut race, started, 1, millis(15_000)),
        RaceProgress::Finished(millis(15_000))
    );
    assert_eq!(
        cross(&mut race, started, 1, millis(11_000)),
        RaceProgress::Ignored
    );
    assert_eq!(
        cross(&mut race, started, 9, millis(15_000)),
        RaceProgress::Ignored
    );
    assert!(!race.is_over(started + millis(15_000)));
    cross(&mut race, started, 2, millis(16_000));
    assert!(race.is_over(started + millis(16_000)));
}

#[test]
fn nobody_finishes_faster_than_a_mount_runs() {
    let (mut race, started) = race(1);
    assert_eq!(
        cross(&mut race, started, 1, millis(9_800)),
        RaceProgress::TooFast
    );
    assert_eq!(race.rewarded(), []);
    assert_eq!(
        cross(&mut race, started, 1, millis(10_000)),
        RaceProgress::Finished(millis(10_000))
    );
}

#[test]
fn the_race_ends_after_its_time() {
    let (mut race, started) = race(2);
    assert_eq!(
        cross(
            &mut race,
            started,
            1,
            LIMIT.checked_sub(millis(100)).unwrap()
        ),
        RaceProgress::Finished(LIMIT.checked_sub(millis(100)).unwrap())
    );
    assert_eq!(cross(&mut race, started, 2, LIMIT), RaceProgress::Ignored);
    assert!(!race.is_over(started + LIMIT.checked_sub(millis(1)).unwrap()));
    assert!(race.is_over(started + LIMIT));
    // The second place has not finished and gets nothing.
    assert_eq!(places(&race), [(1, 1), (2, 2)]);
    assert_eq!(race.rewarded(), [(CharacterId(1), 1)]);
}

#[test]
fn a_step_before_the_start_does_not_count() {
    let (mut race, started) = race(1);
    let before = started.checked_sub(millis(500)).unwrap();
    assert_eq!(
        race.step(CharacterId(1), &step(0.0, 5_000.0, before, started)),
        RaceProgress::Ignored
    );
}

#[test]
fn a_leaver_gets_no_reward_and_nobody_moves_up() {
    let (mut race, started) = race(3);
    cross(&mut race, started, 1, millis(15_000));
    cross(&mut race, started, 2, millis(16_000));
    race.leave(CharacterId(1));
    race.leave(CharacterId(3));
    race.leave(CharacterId(77));
    assert_eq!(places(&race), [(1, 1), (2, 2)]);
    assert_eq!(race.rewarded(), [(CharacterId(2), 2)]);
    assert!(race.is_over(started + millis(16_000)));
}
