#![allow(clippy::unwrap_used)]

use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::ValueStatus;
use ro_content::event::schedule::{ChannelScope, Weekdays};
use ro_util::EventId;

use super::*;

const MINUTE: i64 = 60;
const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
/// Tuesday 2026-12-22 00:00 in Turkey.
const TUESDAY: i64 = 1_797_886_800;
/// Saturday 2026-01-03 21:30 in Turkey: the castle war's first start.
const CASTLE: i64 = 1_767_465_000;

fn turkey() -> EventZone {
    EventZone::parse("Etc/GMT-3").unwrap()
}

fn schedule(kind: ScheduleKind) -> EventSchedule {
    EventSchedule {
        event: EventId(-6),
        number: 1,
        kind,
        random_delay_maximum_minutes: 0,
        duration_minutes: None,
        valid_from_seconds: None,
        valid_until_seconds: None,
        registration_lead_minutes: None,
        announcement_minutes: None,
        zone: None,
        channel_scope: ChannelScope::All,
        missed_start: MissedStart::Skip,
        is_enabled: true,
        calendar_event_key: None,
        row_status: ValueStatus::Guessed,
    }
}

fn daily(hour: u16, minute: u16) -> EventSchedule {
    schedule(ScheduleKind::Daily {
        start_minute: hour * 60 + minute,
    })
}

fn weekly(mask: u8, hour: u16) -> EventSchedule {
    schedule(ScheduleKind::Weekly {
        weekdays: Weekdays::from_mask(mask).unwrap(),
        start_minute: hour * 60,
    })
}

fn every(minutes: u32, longest: u32) -> EventSchedule {
    schedule(ScheduleKind::Interval {
        anchor_seconds: CASTLE,
        interval_minutes: minutes,
        interval_maximum_minutes: longest,
    })
}

fn window(start_minute: u16, end_minute: u16) -> EventSchedule {
    schedule(ScheduleKind::Window(Some(HourWindow {
        start_minute,
        end_minute,
        interval_minutes: 30,
        interval_maximum_minutes: 60,
    })))
}

#[test]
fn only_fixed_offsets_are_a_zone() {
    assert_eq!(turkey().offset_seconds(), 3 * HOUR);
    assert_eq!(
        EventZone::parse("Etc/GMT+5").unwrap().offset_seconds(),
        -5 * HOUR
    );
    for zero in ["UTC", "Etc/UTC", "Etc/GMT"] {
        assert_eq!(EventZone::parse(zero).unwrap().offset_seconds(), 0);
    }
    for bad in [
        "Europe/Istanbul",
        "Europe/Berlin",
        "Etc/GMT-15",
        "Etc/GMT+13",
        "Etc/GMT-",
        "Etc/GMT-03",
        "Etc/GMT3",
        "Etc/GMT-3h",
        "+03:00",
        "",
    ] {
        assert_eq!(
            EventZone::parse(bad),
            Err(UnknownEventZone(bad.to_owned())),
            "{bad:?}"
        );
    }
}

#[test]
fn calendar_hour_is_turkish_time() {
    let start = TUESDAY + 14 * HOUR;
    // 14:00 in Turkey is 11:00 UTC.
    assert_eq!(start % DAY, 11 * HOUR);
    let war = daily(14, 0);
    assert_eq!(next_occurrence(&war, start - 1, turkey()), Some(start));
    assert_eq!(next_occurrence(&war, start, turkey()), Some(start + DAY));
    assert_eq!(last_occurrence(&war, start, turkey()), Some(start));
    assert_eq!(
        last_occurrence(&war, start - 1, turkey()),
        Some(start - DAY)
    );
}

#[test]
fn event_day_one_is_monday() {
    // Blood Valley: days 3, 5 and 7 = Wednesday, Friday and Sunday at 22:00.
    let valley = weekly(0b101_0100, 22);
    let wednesday = TUESDAY + DAY + 22 * HOUR;
    let mut at = TUESDAY;
    let mut starts = Vec::new();
    for _ in 0..4 {
        at = next_occurrence(&valley, at, turkey()).unwrap();
        starts.push(at);
    }
    assert_eq!(
        starts,
        [
            wednesday,
            wednesday + 2 * DAY,
            wednesday + 4 * DAY,
            wednesday + 7 * DAY
        ]
    );
    // Monday alone: bit 0.
    assert_eq!(
        next_occurrence(&weekly(1, 0), TUESDAY, turkey()),
        Some(TUESDAY + 6 * DAY)
    );
}

#[test]
fn a_weekly_start_comes_again_after_seven_days() {
    let tuesday = weekly(0b10, 22);
    let start = TUESDAY + 22 * HOUR;
    assert_eq!(
        next_occurrence(&tuesday, start, turkey()),
        Some(start + 7 * DAY)
    );
    assert_eq!(
        last_occurrence(&tuesday, start - 1, turkey()),
        Some(start - 7 * DAY)
    );
}

#[test]
fn midnight_event_belongs_to_the_next_day() {
    // Sevenfold, day 6 at 00:00: the night from Friday to Saturday, which is Friday 21:00 UTC.
    let sevenfold = weekly(0b10_0000, 0);
    let saturday = TUESDAY + 4 * DAY;
    assert_eq!(
        next_occurrence(&sevenfold, TUESDAY, turkey()),
        Some(saturday)
    );
    assert_eq!(
        last_occurrence(&sevenfold, saturday + HOUR, turkey()),
        Some(saturday)
    );
}

#[test]
fn a_day_has_a_start_at_the_end_of_a_month_and_of_a_year() {
    let late = daily(23, 30);
    let new_years_eve = 1_798_749_000;
    assert_eq!(
        next_occurrence(&late, new_years_eve - 1, turkey()),
        Some(new_years_eve)
    );
    assert_eq!(
        next_occurrence(&late, new_years_eve, turkey()),
        Some(new_years_eve + DAY)
    );
    // 29 February 2028, 10:00 in Turkey.
    let leap_day = 1_835_420_400;
    assert_eq!(
        next_occurrence(&daily(10, 0), leap_day - DAY, turkey()),
        Some(leap_day)
    );
}

#[test]
fn summer_time_elsewhere_moves_nothing() {
    // The night in which most of Europe puts its clocks forward, 29 March 2026, 02:30 in Turkey.
    let night = 1_774_740_600;
    let start = daily(2, 30);
    assert_eq!(next_occurrence(&start, night - DAY, turkey()), Some(night));
    assert_eq!(next_occurrence(&start, night, turkey()), Some(night + DAY));
}

#[test]
fn interval_of_two_weeks_keeps_its_anchor() {
    let castle = every(20_160, 20_160);
    assert_eq!(next_occurrence(&castle, CASTLE - 1, turkey()), Some(CASTLE));
    assert_eq!(
        next_occurrence(&castle, CASTLE, turkey()),
        Some(CASTLE + 14 * DAY)
    );
    // However late the server looks, the start stays on the grid.
    assert_eq!(
        next_occurrence(&castle, CASTLE + 99 * DAY + 5, turkey()),
        Some(CASTLE + 112 * DAY)
    );
    assert_eq!(
        last_occurrence(&castle, CASTLE + 99 * DAY + 5, turkey()),
        Some(CASTLE + 98 * DAY)
    );
    assert_eq!(last_occurrence(&castle, CASTLE - 1, turkey()), None);
}

#[test]
fn a_random_interval_is_drawn_from_its_last_start() {
    let chain = every(60, 120);
    assert_eq!(next_occurrence(&chain, CASTLE - 1, turkey()), Some(CASTLE));
    assert_eq!(next_occurrence(&chain, CASTLE, turkey()), None);
    assert_eq!(last_occurrence(&chain, CASTLE + DAY, turkey()), None);
    let mut rng = StdRng::seed_from_u64(7);
    for _ in 0..200 {
        let next = next_in_chain(&chain, CASTLE, &mut rng).unwrap();
        assert!((CASTLE + HOUR..=CASTLE + 2 * HOUR).contains(&next));
    }
    assert_eq!(next_in_chain(&every(60, 60), CASTLE, &mut rng), None);
    assert_eq!(next_in_chain(&daily(1, 0), CASTLE, &mut rng), None);
}

#[test]
fn a_single_start_comes_once() {
    let once = schedule(ScheduleKind::Once {
        start_at_seconds: CASTLE,
    });
    assert_eq!(next_occurrence(&once, CASTLE - 1, turkey()), Some(CASTLE));
    assert_eq!(next_occurrence(&once, CASTLE, turkey()), None);
    assert_eq!(last_occurrence(&once, CASTLE + DAY, turkey()), Some(CASTLE));
    assert_eq!(last_occurrence(&once, CASTLE - 1, turkey()), None);
}

#[test]
fn both_ends_of_the_validity_count() {
    let start = TUESDAY + 14 * HOUR;
    let mut war = daily(14, 0);
    war.valid_from_seconds = Some(start);
    war.valid_until_seconds = Some(start + DAY);
    assert_eq!(next_occurrence(&war, 0, turkey()), Some(start));
    assert_eq!(next_occurrence(&war, start, turkey()), Some(start + DAY));
    assert_eq!(next_occurrence(&war, start + DAY, turkey()), None);
    assert_eq!(last_occurrence(&war, start - 1, turkey()), None);
    assert_eq!(
        last_occurrence(&war, start + 30 * DAY, turkey()),
        Some(start + DAY)
    );
}

#[test]
fn a_schedule_switched_off_names_no_start() {
    let mut war = daily(14, 0);
    war.is_enabled = false;
    assert_eq!(next_occurrence(&war, TUESDAY, turkey()), None);
    assert_eq!(last_occurrence(&war, TUESDAY, turkey()), None);
    let unknown_hours = schedule(ScheduleKind::Window(None));
    assert_eq!(next_occurrence(&unknown_hours, TUESDAY, turkey()), None);
}

#[test]
fn a_window_may_run_over_midnight() {
    let night = window(22 * 60, 2 * 60);
    assert_eq!(
        next_occurrence(&night, TUESDAY, turkey()),
        Some(TUESDAY + 22 * HOUR)
    );
    assert_eq!(run_seconds(&night, Some(5)), Some(4 * HOUR));
    assert_eq!(run_seconds(&window(600, 660), None), Some(HOUR));
    assert_eq!(run_seconds(&window(600, 600), None), Some(DAY));
}

#[test]
fn the_schedule_length_replaces_the_events_own() {
    let mut war = daily(14, 0);
    assert_eq!(run_seconds(&war, Some(20)), Some(20 * MINUTE));
    war.duration_minutes = Some(2880);
    assert_eq!(run_seconds(&war, Some(20)), Some(2 * DAY));
    war.duration_minutes = None;
    assert_eq!(run_seconds(&war, None), None);
}

#[test]
fn missed_start_follows_its_rule() {
    let planned = TUESDAY;
    let mut late = daily(0, 0);
    assert_eq!(late_run(&late, planned, Some(2 * DAY), planned + 1), None);

    late.missed_start = MissedStart::RunLate;
    assert_eq!(
        late_run(&late, planned, Some(2 * DAY), planned + DAY),
        Some(LateRun::Seconds(DAY))
    );
    assert_eq!(
        late_run(&late, planned, Some(2 * DAY), planned + 2 * DAY),
        None
    );

    late.missed_start = MissedStart::RunIfWithin { minutes: 59 };
    assert_eq!(
        late_run(&late, planned, None, planned + 59 * MINUTE),
        Some(LateRun::Open)
    );
    assert_eq!(
        late_run(&late, planned, None, planned + 59 * MINUTE + 1),
        None
    );
    assert_eq!(
        late_run(&late, planned, Some(HOUR), planned + 30 * MINUTE),
        Some(LateRun::Seconds(HOUR))
    );
}

#[test]
fn a_late_window_still_closes_at_its_hour() {
    let mut open = window(0, 60);
    open.missed_start = MissedStart::RunIfWithin { minutes: 90 };
    assert_eq!(
        late_run(&open, TUESDAY, Some(HOUR), TUESDAY + 20 * MINUTE),
        Some(LateRun::Seconds(40 * MINUTE))
    );
    assert_eq!(late_run(&open, TUESDAY, Some(HOUR), TUESDAY + HOUR), None);
}

/// K409 (6), content 0980: the castle war every two weeks from Saturday 9 Jan 2027 21:30 (UTC+3): the guide's next war
/// on 23 Jan 2027, and none on the Saturday between.
#[test]
fn the_castle_war_comes_every_second_saturday_from_the_guides_week() {
    const FIRST: i64 = 1_799_519_400;
    const TWO_WEEKS: i64 = 14 * DAY;
    let war = schedule(ScheduleKind::Interval {
        anchor_seconds: FIRST,
        interval_minutes: 20_160,
        interval_maximum_minutes: 20_160,
    });
    assert_eq!(next_occurrence(&war, FIRST - 1, turkey()), Some(FIRST));
    assert_eq!(
        next_occurrence(&war, FIRST, turkey()),
        Some(FIRST + TWO_WEEKS)
    );
    assert_eq!(FIRST + TWO_WEEKS, 1_800_729_000, "23 Jan 2027 21:30 UTC+3");
    assert_eq!(
        next_occurrence(&war, FIRST + 7 * DAY, turkey()),
        Some(FIRST + TWO_WEEKS),
        "not the Saturday between"
    );
}

/// K409 (7): the castle tax is assigned once a week; the week of the event zone starts on Monday 00:00 (guessed).
#[test]
fn the_event_week_starts_on_monday_at_midnight_in_turkey() {
    let monday = TUESDAY - DAY;
    assert_eq!(week_start(monday, turkey()), Some(monday));
    assert_eq!(week_start(TUESDAY + 14 * HOUR, turkey()), Some(monday));
    assert_eq!(
        week_start(monday + 7 * DAY - 1, turkey()),
        Some(monday),
        "Sunday 23:59:59"
    );
    assert_eq!(
        week_start(monday + 7 * DAY, turkey()),
        Some(monday + 7 * DAY)
    );
    assert_eq!(week_start(monday - 1, turkey()), Some(monday - 7 * DAY));
}
