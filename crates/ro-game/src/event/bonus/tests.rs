#![allow(clippy::panic, reason = "test code")]

use super::*;

const FIRST: (ZoneId, u16) = (ZoneId(7000), 1);
const SECOND: (ZoneId, u16) = (ZoneId(7000), 2);

/// The second channel alone.
fn second() -> RunScope {
    RunScope::stored(Some(ZoneId(7000)), Some(2))
}

fn bonus(
    kind: BonusKind,
    percent: u16,
    scope: RunScope,
    now: Instant,
    seconds: u64,
) -> RunningBonus {
    RunningBonus {
        kind,
        percent,
        scope,
        ends: now + Duration::from_secs(seconds),
    }
}

fn list(running: Vec<RunningBonus>) -> BonusUpdate {
    BonusUpdate {
        generation: 1,
        running,
    }
}

#[test]
fn the_bounds_of_an_order() {
    let read = BonusCommand::read;
    let gold = Some(BonusKind::Gold);
    let mut accepted = 0;
    for (percent, minutes) in [(1, 1), (1000, 1440)] {
        let Ok(BonusCommand::Start(order)) = read(gold, percent, minutes) else {
            panic!("{percent} {minutes}")
        };
        assert_eq!(i32::from(order.percent), percent);
        assert_eq!(i64::from(order.seconds()), i64::from(minutes) * 60);
        accepted += 1;
    }
    assert_eq!(accepted, 2);
    for percent in [0, -1, 1001, i32::MIN, i32::MAX, 65_537] {
        assert_eq!(read(gold, percent, 60), Err(BonusRefusal::Percent));
    }
    for minutes in [0, -1, 1441, i32::MIN, i32::MAX, 65_537] {
        assert_eq!(read(gold, 100, minutes), Err(BonusRefusal::Minutes));
    }
    // The first line of the list closes, whatever stands in the two fields.
    assert_eq!(read(None, 0, -5), Ok(BonusCommand::CloseAll));
}

#[test]
fn bonus_ends_on_time() {
    let now = Instant::now();
    let running = list(vec![bonus(
        BonusKind::Experience,
        100,
        RunScope::SERVER,
        now,
        60,
    )]);
    let at = |ms| {
        running
            .rates(SECOND, now + Duration::from_millis(ms))
            .experience
    };
    assert_eq!(at(0), 100);
    assert_eq!(at(59_999), 100);
    assert_eq!(at(60_000), 0, "the end itself is outside");
}

#[test]
fn a_channel_bonus_stays_in_its_channel_and_a_global_one_is_everywhere() {
    let now = Instant::now();
    let running = list(vec![
        bonus(BonusKind::Gold, 50, second(), now, 60),
        bonus(BonusKind::CraftingExperience, 20, RunScope::SERVER, now, 60),
    ]);
    assert_eq!(
        running.rates(SECOND, now),
        AreaRates {
            gold: 50,
            crafting: 20,
            ..AreaRates::default()
        }
    );
    assert_eq!(
        running.rates(FIRST, now),
        AreaRates {
            crafting: 20,
            ..AreaRates::default()
        }
    );
}

#[test]
fn of_two_of_one_kind_the_higher_counts_and_the_lower_goes_on() {
    let now = Instant::now();
    let running = list(vec![
        bonus(BonusKind::Experience, 200, second(), now, 60),
        bonus(BonusKind::Experience, 50, RunScope::SERVER, now, 600),
    ]);
    let at = |seconds| {
        running
            .rates(SECOND, now + Duration::from_secs(seconds))
            .experience
    };
    assert_eq!((at(0), at(60), at(600)), (200, 50, 0));
    assert_eq!(running.rates(FIRST, now).experience, 50);
}

#[test]
fn every_kind_has_its_own_rate_and_name() {
    let now = Instant::now();
    let mut lines = std::collections::BTreeSet::new();
    for (percent, kind) in (1..).zip(BonusKind::ALL) {
        let running = list(vec![bonus(kind, percent, RunScope::SERVER, now, 60)]);
        let rates = running.rates(SECOND, now);
        let set = [
            rates.experience,
            rates.gold,
            rates.battle_points,
            rates.gathering,
            rates.crafting,
        ];
        let expected: Vec<u16> = (1..=5).map(|n| if n == percent { n } else { 0 }).collect();
        assert_eq!(set.to_vec(), expected, "{kind:?}");
        lines.extend(running.lines(SECOND, now, AreaRates::default(), rates));
    }
    assert_eq!(lines.len(), 5);
}

#[test]
fn a_player_is_told_the_start_the_change_and_the_end() {
    let now = Instant::now();
    let running = list(vec![
        bonus(BonusKind::Experience, 200, RunScope::SERVER, now, 90),
        bonus(BonusKind::Experience, 50, RunScope::SERVER, now, 600),
    ]);
    let nothing = AreaRates::default();
    let rates = |seconds| running.rates(SECOND, now + Duration::from_secs(seconds));
    let lines =
        |seconds, told, new| running.lines(SECOND, now + Duration::from_secs(seconds), told, new);
    assert_eq!(
        lines(0, nothing, rates(0)),
        ["Bonus event: +200% experience, 2 min left."]
    );
    assert_eq!(lines(1, rates(0), rates(1)), Vec::<String>::new());
    assert_eq!(
        lines(90, rates(0), rates(90)),
        ["Bonus event: +50% experience, 9 min left."]
    );
    assert_eq!(
        lines(600, rates(90), rates(600)),
        ["The experience bonus event has ended."]
    );
}
