//! When an event starts (Phase 7 Task 5): the next and the last start a schedule names, the end of a run,
//! and what becomes of a start that passed while the server was down. Pure functions over Unix seconds; the
//! clock and the RNG are the caller's (R-ARCH-8).
//!
//! **One fixed offset.** The calendar is Turkish time, UTC+3 the whole year
//! (`game.server_settings.event_time_zone`, K64). [`EventZone`] accepts fixed offsets only, so a zone with
//! summer time, where an hour is missing or comes twice, stops the boot instead of moving an event. Where a
//! player lives does not matter either: a client is told seconds that are left, never an hour.
//!
//! **A planned start is the key of an occurrence** (`event_run.planned_start_at`), so it never holds a
//! random part. The random delay of a boss is added by the director, after the plan. An `interval` with a
//! random gap has no plan beyond its last start; [`next_in_chain`] draws it.

use rand::RngExt;
use ro_content::event::schedule::{EventSchedule, HourWindow, MissedStart, ScheduleKind};

const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 60 * SECONDS_PER_MINUTE;
const MINUTES_PER_DAY: u16 = 24 * 60;
const SECONDS_PER_DAY: i64 = 24 * SECONDS_PER_HOUR;
const DAYS_PER_WEEK: i64 = 7;
/// Unix day 0 was a Thursday: day 3 of a week whose day 0 is Monday.
const WEEKDAY_OF_DAY_ZERO: i64 = 3;
/// The largest offsets the zone names know.
const EASTMOST_HOURS: i64 = 14;
const WESTMOST_HOURS: i64 = 12;

/// The event time zone: a fixed offset from UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventZone {
    offset_seconds: i64,
}

/// `event_time_zone` names no zone of a fixed offset.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("event_time_zone {0:?} is no fixed offset; Turkish time is Etc/GMT-3")]
pub struct UnknownEventZone(pub String);

impl EventZone {
    /// The zone of a stored name: `UTC`, `Etc/UTC`, `Etc/GMT` or `Etc/GMT±n` with whole hours. The sign of
    /// these names is turned round by their standard: `Etc/GMT-3` is three hours **ahead** of UTC.
    ///
    /// # Errors
    /// [`UnknownEventZone`] for every other name, also for one that exists but has summer time.
    pub fn parse(name: &str) -> Result<Self, UnknownEventZone> {
        let unknown = || UnknownEventZone(name.to_owned());
        if matches!(name, "UTC" | "Etc/UTC") {
            return Ok(Self { offset_seconds: 0 });
        }
        let rest = name.strip_prefix("Etc/GMT").ok_or_else(unknown)?;
        if rest.is_empty() {
            return Ok(Self { offset_seconds: 0 });
        }
        let (ahead, digits, limit) = if let Some(digits) = rest.strip_prefix('-') {
            (1, digits, EASTMOST_HOURS)
        } else if let Some(digits) = rest.strip_prefix('+') {
            (-1, digits, WESTMOST_HOURS)
        } else {
            return Err(unknown());
        };
        if digits.is_empty()
            || digits.starts_with('0')
            || !digits.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(unknown());
        }
        let hours: i64 = digits.parse().map_err(|_| unknown())?;
        if hours > limit {
            return Err(unknown());
        }
        Ok(Self {
            offset_seconds: ahead * hours * SECONDS_PER_HOUR,
        })
    }

    /// The offset from UTC, seconds; positive = ahead.
    pub fn offset_seconds(self) -> i64 {
        self.offset_seconds
    }

    /// The local day of a moment, counted from 1970-01-01.
    fn day_of(self, at: i64) -> i64 {
        at.saturating_add(self.offset_seconds)
            .div_euclid(SECONDS_PER_DAY)
    }

    /// The moment of a local day and minute; `None` beyond the range of the clock.
    fn moment(self, day: i64, minute: u16) -> Option<i64> {
        day.checked_mul(SECONDS_PER_DAY)?
            .checked_add(i64::from(minute) * SECONDS_PER_MINUTE)?
            .checked_sub(self.offset_seconds)
    }
}

/// The start of the week of the event zone that holds `at`: Monday 00:00 there (the castle tax's weekly assignment,
/// K409 (7): that the official week starts on Monday at midnight is `guessed`). `None` beyond the range of the clock.
pub fn week_start(at: i64, zone: EventZone) -> Option<i64> {
    let day = zone.day_of(at);
    let monday = day.checked_sub(i64::from(weekday(day)))?;
    zone.moment(monday, 0)
}

/// The weekday of a day counted from 1970-01-01: 0 = Monday … 6 = Sunday.
fn weekday(day: i64) -> u8 {
    let weekday = day
        .saturating_add(WEEKDAY_OF_DAY_ZERO)
        .rem_euclid(DAYS_PER_WEEK);
    u8::try_from(weekday).unwrap_or(0)
}

/// The start minute of a kind that names one, and whether it counts on a day.
fn minute_on(kind: &ScheduleKind, day: i64) -> Option<u16> {
    match kind {
        ScheduleKind::Daily { start_minute } => Some(*start_minute),
        ScheduleKind::Weekly {
            weekdays,
            start_minute,
        } => weekdays.contains(weekday(day)).then_some(*start_minute),
        ScheduleKind::Window(Some(window)) => Some(window.start_minute),
        ScheduleKind::Window(None) | ScheduleKind::Once { .. } | ScheduleKind::Interval { .. } => {
            None
        }
    }
}

/// Whether the gap between two starts is drawn, so that only [`next_in_chain`] knows the next one.
pub fn is_random_interval(kind: &ScheduleKind) -> bool {
    matches!(
        kind,
        ScheduleKind::Interval { interval_minutes, interval_maximum_minutes, .. }
            if interval_maximum_minutes > interval_minutes
    )
}

/// Whether the schedule may start something at `at`: both ends of its validity count.
pub fn is_valid_at(schedule: &EventSchedule, at: i64) -> bool {
    schedule.valid_from_seconds.is_none_or(|from| at >= from)
        && schedule.valid_until_seconds.is_none_or(|until| at <= until)
}

/// The first start the schedule names strictly after `after`; `None` when there is none, when the schedule
/// is switched off, or after the anchor of an interval with a random gap ([`next_in_chain`]).
///
/// A `window` starts when it opens; the waits inside it belong to its module.
pub fn next_occurrence(schedule: &EventSchedule, after: i64, zone: EventZone) -> Option<i64> {
    if !schedule.is_enabled {
        return None;
    }
    // The start at `valid_from` itself counts.
    let after = schedule
        .valid_from_seconds
        .map_or(after, |from| after.max(from.saturating_sub(1)));
    let start = match schedule.kind {
        ScheduleKind::Once { start_at_seconds } => {
            Some(start_at_seconds).filter(|start| *start > after)
        }
        ScheduleKind::Interval {
            anchor_seconds,
            interval_minutes,
            ..
        } => {
            if after < anchor_seconds {
                Some(anchor_seconds)
            } else if is_random_interval(&schedule.kind) {
                None
            } else {
                let step = i64::from(interval_minutes.max(1)) * SECONDS_PER_MINUTE;
                let passed = after.checked_sub(anchor_seconds)? / step;
                passed
                    .checked_add(1)?
                    .checked_mul(step)?
                    .checked_add(anchor_seconds)
            }
        }
        ScheduleKind::Daily { .. } | ScheduleKind::Weekly { .. } | ScheduleKind::Window(_) => {
            let today = zone.day_of(after);
            (0..=DAYS_PER_WEEK)
                .filter_map(|ahead| {
                    let day = today.checked_add(ahead)?;
                    zone.moment(day, minute_on(&schedule.kind, day)?)
                })
                .find(|start| *start > after)
        }
    };
    start.filter(|start| is_valid_at(schedule, *start))
}

/// The last start the schedule named at or before `until`; `None` as for [`next_occurrence`].
pub fn last_occurrence(schedule: &EventSchedule, until: i64, zone: EventZone) -> Option<i64> {
    if !schedule.is_enabled {
        return None;
    }
    let until = schedule
        .valid_until_seconds
        .map_or(until, |last| until.min(last));
    let start = match schedule.kind {
        ScheduleKind::Once { start_at_seconds } => {
            Some(start_at_seconds).filter(|start| *start <= until)
        }
        ScheduleKind::Interval {
            anchor_seconds,
            interval_minutes,
            ..
        } => {
            if until < anchor_seconds || is_random_interval(&schedule.kind) {
                None
            } else {
                let step = i64::from(interval_minutes.max(1)) * SECONDS_PER_MINUTE;
                let passed = until.checked_sub(anchor_seconds)? / step;
                passed.checked_mul(step)?.checked_add(anchor_seconds)
            }
        }
        ScheduleKind::Daily { .. } | ScheduleKind::Weekly { .. } | ScheduleKind::Window(_) => {
            let today = zone.day_of(until);
            (0..=DAYS_PER_WEEK)
                .filter_map(|back| {
                    let day = today.checked_sub(back)?;
                    zone.moment(day, minute_on(&schedule.kind, day)?)
                })
                .find(|start| *start <= until)
        }
    };
    start.filter(|start| is_valid_at(schedule, *start))
}

/// The start after `previous` of an interval with a random gap, drawn between its shortest and its longest
/// distance; `None` for every other schedule, for one that is switched off, and beyond its validity.
pub fn next_in_chain(
    schedule: &EventSchedule,
    previous: i64,
    rng: &mut impl rand::Rng,
) -> Option<i64> {
    let ScheduleKind::Interval {
        interval_minutes,
        interval_maximum_minutes,
        ..
    } = schedule.kind
    else {
        return None;
    };
    if !schedule.is_enabled || !is_random_interval(&schedule.kind) {
        return None;
    }
    let shortest = i64::from(interval_minutes) * SECONDS_PER_MINUTE;
    let longest = i64::from(interval_maximum_minutes) * SECONDS_PER_MINUTE;
    previous
        .checked_add(rng.random_range(shortest..=longest))
        .filter(|start| is_valid_at(schedule, *start))
}

/// How long a window stays open, seconds. One that closes before it opens runs over midnight; one that
/// closes at its own opening minute is open the whole day (guessed).
pub fn window_seconds(window: &HourWindow) -> i64 {
    let minutes = if window.end_minute > window.start_minute {
        window.end_minute - window.start_minute
    } else {
        MINUTES_PER_DAY
            .saturating_sub(window.start_minute)
            .saturating_add(window.end_minute)
    };
    i64::from(minutes) * SECONDS_PER_MINUTE
}

/// How long a run of this schedule lasts, seconds: its window, its own length, or the event's
/// (`event_minutes`). `None` = the event has no fixed length.
pub fn run_seconds(schedule: &EventSchedule, event_minutes: Option<u32>) -> Option<i64> {
    match &schedule.kind {
        ScheduleKind::Window(Some(window)) => Some(window_seconds(window)),
        _ => schedule
            .duration_minutes
            .or(event_minutes)
            .map(|minutes| i64::from(minutes) * SECONDS_PER_MINUTE),
    }
}

/// How long a start that is made up for still runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LateRun {
    /// So many seconds.
    Seconds(i64),
    /// The event has no fixed length.
    Open,
}

/// Whether the start planned at `planned` still happens when it can only begin at `begins_at`, and how
/// long it lasts then ([`MissedStart`]); `run_seconds` is the full length ([`run_seconds`]).
///
/// - `run_late` and every window end when they would have ended; nothing left = no run.
/// - `run_if_within` counts the lateness of `begins_at` and runs the full length.
pub fn late_run(
    schedule: &EventSchedule,
    planned: i64,
    run_seconds: Option<i64>,
    begins_at: i64,
) -> Option<LateRun> {
    let late = begins_at.saturating_sub(planned).max(0);
    let left = |full: i64| {
        Some(full.saturating_sub(late))
            .filter(|left| *left > 0)
            .map(LateRun::Seconds)
    };
    let is_window = matches!(schedule.kind, ScheduleKind::Window(_));
    match (schedule.missed_start, run_seconds) {
        (MissedStart::Skip, _) => None,
        (MissedStart::RunLate, Some(full)) => left(full),
        (MissedStart::RunLate, None) => Some(LateRun::Open),
        (MissedStart::RunIfWithin { minutes }, full) => {
            if late > i64::from(minutes) * SECONDS_PER_MINUTE {
                return None;
            }
            match full {
                Some(full) if is_window => left(full),
                Some(full) => Some(LateRun::Seconds(full)),
                None => Some(LateRun::Open),
            }
        }
    }
}

#[cfg(test)]
mod tests;
