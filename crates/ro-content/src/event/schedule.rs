//! When an event starts (`content.event_schedule`). Times of day are minutes after midnight of the
//! event time zone (`game.server_settings.event_time_zone`, fixed UTC+3); points in time are Unix
//! seconds. The next start is computed by the event director, not here.

use ro_util::{EventId, ZoneId};

use super::{EventProblem, above_zero};
use crate::ValueStatus;

const MINUTES_PER_DAY: u16 = 24 * 60;
/// Monday to Sunday, one bit each.
const EVERY_WEEKDAY: u8 = 0b0111_1111;
const DAYS_PER_WEEK: u8 = 7;

/// `content.event_schedule` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventScheduleRow {
    /// The event.
    pub event: EventId,
    /// The number within the event.
    pub schedule_number: i16,
    /// `daily`, `weekly`, `once`, `interval` or `window`.
    pub kind: String,
    /// Bit 0 = Monday … bit 6 = Sunday.
    pub weekday_mask: Option<i16>,
    /// Minutes after midnight.
    pub start_minute_of_day: Option<i16>,
    /// The end of a window, minutes after midnight.
    pub end_minute_of_day: Option<i16>,
    /// The single start of `once`.
    pub start_at_seconds: Option<i64>,
    /// Between two starts of `interval`, or two spawns of a window.
    pub interval_minutes: Option<i32>,
    /// The upper end when the wait is random.
    pub interval_maximum_minutes: Option<i32>,
    /// A random delay after the start time.
    pub random_delay_maximum_minutes: Option<i32>,
    /// Replaces the running time of the event.
    pub duration_minutes: Option<i32>,
    /// The schedule counts from here; the anchor of `interval`.
    pub valid_from_seconds: Option<i64>,
    /// The schedule counts until here.
    pub valid_until_seconds: Option<i64>,
    /// The registration opens this long before the start.
    pub registration_lead_minutes: Option<i32>,
    /// JSON array of minutes.
    pub announcement_minutes_before_start: Option<String>,
    /// Replaces the host zone of the event.
    pub zone: Option<ZoneId>,
    /// `all`, `main` or `one`.
    pub channel_scope: String,
    /// The channel of `one`.
    pub channel_number: Option<i16>,
    /// `skip`, `run_late` or `run_if_within`.
    pub missed_start: String,
    /// The minutes of `run_if_within`.
    pub missed_grace_minutes: Option<i32>,
    /// `false` = starts nothing.
    pub is_enabled: bool,
    /// The row of the client's calendar this schedule stands for.
    pub calendar_event_key: Option<String>,
    /// The status of the row.
    pub row_status: ValueStatus,
}

/// The days of a weekly schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weekdays(u8);

impl Weekdays {
    /// The days of a mask, bit 0 = Monday … bit 6 = Sunday; `None` for no day or an eighth one.
    pub fn from_mask(mask: u8) -> Option<Self> {
        (1..=EVERY_WEEKDAY).contains(&mask).then_some(Self(mask))
    }

    /// Whether the schedule counts on `day`, 0 = Monday … 6 = Sunday.
    pub fn contains(self, day: u8) -> bool {
        day < DAYS_PER_WEEK && self.0 & (1 << day) != 0
    }
}

/// The open hours of a window and the wait between two spawns inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HourWindow {
    /// Opens, minutes after midnight.
    pub start_minute: u16,
    /// Closes; before the start = on the next day.
    pub end_minute: u16,
    /// The shortest wait.
    pub interval_minutes: u32,
    /// The longest wait; equal to the shortest = no chance in it.
    pub interval_maximum_minutes: u32,
}

/// The kind of a schedule with what it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleKind {
    /// Every day.
    Daily {
        /// Minutes after midnight.
        start_minute: u16,
    },
    /// On some days of the week.
    Weekly {
        /// The days.
        weekdays: Weekdays,
        /// Minutes after midnight.
        start_minute: u16,
    },
    /// One time.
    Once {
        /// Unix seconds.
        start_at_seconds: i64,
    },
    /// Again and again from an anchor.
    Interval {
        /// The first start, Unix seconds.
        anchor_seconds: i64,
        /// The shortest distance.
        interval_minutes: u32,
        /// The longest distance; equal to the shortest = no chance in it.
        interval_maximum_minutes: u32,
    },
    /// Open between two hours. `None` = the hours are not known, which only a schedule that is
    /// switched off may say.
    Window(Option<HourWindow>),
}

/// The channels a schedule starts the event in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelScope {
    /// Every channel of the zone.
    All,
    /// The main channel only.
    Main,
    /// This channel.
    One(i16),
}

/// What happens to a start that passed while the server was down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissedStart {
    /// Nothing.
    Skip,
    /// The event runs for the time that is left.
    RunLate,
    /// The event runs if not more than this many minutes passed.
    RunIfWithin {
        /// Minutes.
        minutes: u32,
    },
}

/// One schedule of an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSchedule {
    /// The event.
    pub event: EventId,
    /// The number within the event.
    pub number: i16,
    /// The kind with its times.
    pub kind: ScheduleKind,
    /// A random delay after the start time, minutes; 0 = none.
    pub random_delay_maximum_minutes: u32,
    /// Replaces the running time of the event, minutes.
    pub duration_minutes: Option<u32>,
    /// The schedule counts from here, Unix seconds.
    pub valid_from_seconds: Option<i64>,
    /// The schedule counts until here, Unix seconds.
    pub valid_until_seconds: Option<i64>,
    /// The registration opens this long before the start; `None` = the server's own time.
    pub registration_lead_minutes: Option<u32>,
    /// Notices before the start, minutes; `None` = the server's own list.
    pub announcement_minutes: Option<Vec<u32>>,
    /// Replaces the host zone of the event.
    pub zone: Option<ZoneId>,
    /// The channels.
    pub channel_scope: ChannelScope,
    /// What happens to a missed start.
    pub missed_start: MissedStart,
    /// `false` = starts nothing.
    pub is_enabled: bool,
    /// The row of the client's calendar this schedule stands for.
    pub calendar_event_key: Option<String>,
    /// The status of the row.
    pub row_status: ValueStatus,
}

fn minute_of_day(value: Option<i16>) -> Option<u16> {
    value
        .and_then(|v| u16::try_from(v).ok())
        .filter(|v| *v < MINUTES_PER_DAY)
}

fn minutes(value: Option<i32>) -> Option<u32> {
    value.and_then(|v| u32::try_from(v).ok()).filter(|v| *v > 0)
}

impl EventScheduleRow {
    /// The shortest and the longest wait.
    fn interval(&self) -> Result<(u32, u32), EventProblem> {
        let shortest =
            minutes(self.interval_minutes).ok_or_else(|| self.missing("interval_minutes"))?;
        let longest = match self.interval_maximum_minutes {
            None => shortest,
            some => minutes(some)
                .filter(|v| *v >= shortest)
                .ok_or_else(|| self.missing("interval_maximum_minutes"))?,
        };
        Ok((shortest, longest))
    }

    fn missing(&self, column: &'static str) -> EventProblem {
        EventProblem::MissingColumn {
            kind: self.kind.clone(),
            column,
        }
    }

    fn start_minute(&self) -> Result<u16, EventProblem> {
        minute_of_day(self.start_minute_of_day).ok_or_else(|| self.missing("start_minute_of_day"))
    }

    fn read_kind(&self) -> Result<ScheduleKind, EventProblem> {
        Ok(match self.kind.as_str() {
            "daily" => ScheduleKind::Daily {
                start_minute: self.start_minute()?,
            },
            "weekly" => ScheduleKind::Weekly {
                weekdays: self
                    .weekday_mask
                    .and_then(|mask| u8::try_from(mask).ok())
                    .and_then(Weekdays::from_mask)
                    .ok_or_else(|| self.missing("weekday_mask"))?,
                start_minute: self.start_minute()?,
            },
            "once" => ScheduleKind::Once {
                start_at_seconds: self
                    .start_at_seconds
                    .ok_or_else(|| self.missing("start_at"))?,
            },
            "interval" => {
                let (interval_minutes, interval_maximum_minutes) = self.interval()?;
                ScheduleKind::Interval {
                    anchor_seconds: self
                        .valid_from_seconds
                        .ok_or_else(|| self.missing("valid_from"))?,
                    interval_minutes,
                    interval_maximum_minutes,
                }
            }
            "window" if !self.is_enabled && self.start_minute_of_day.is_none() => {
                ScheduleKind::Window(None)
            }
            "window" => {
                let (interval_minutes, interval_maximum_minutes) = self.interval()?;
                ScheduleKind::Window(Some(HourWindow {
                    start_minute: self.start_minute()?,
                    end_minute: minute_of_day(self.end_minute_of_day)
                        .ok_or_else(|| self.missing("end_minute_of_day"))?,
                    interval_minutes,
                    interval_maximum_minutes,
                }))
            }
            _ => {
                return Err(EventProblem::UnknownText {
                    column: "kind",
                    value: self.kind.clone(),
                });
            }
        })
    }

    fn read_channels(&self) -> Result<ChannelScope, EventProblem> {
        match (self.channel_scope.as_str(), self.channel_number) {
            ("all", None) => Ok(ChannelScope::All),
            ("main", None) => Ok(ChannelScope::Main),
            ("one", Some(channel)) => Ok(ChannelScope::One(channel)),
            _ => Err(EventProblem::UnknownText {
                column: "channel_scope",
                value: self.channel_scope.clone(),
            }),
        }
    }

    fn read_missed_start(&self) -> Result<MissedStart, EventProblem> {
        match self.missed_start.as_str() {
            "skip" => Ok(MissedStart::Skip),
            "run_late" => Ok(MissedStart::RunLate),
            "run_if_within" => minutes(self.missed_grace_minutes)
                .map(|minutes| MissedStart::RunIfWithin { minutes })
                .ok_or(EventProblem::OutOfRange {
                    column: "missed_grace_minutes",
                    value: i64::from(self.missed_grace_minutes.unwrap_or(0)),
                }),
            _ => Err(EventProblem::UnknownText {
                column: "missed_start",
                value: self.missed_start.clone(),
            }),
        }
    }
}

impl EventSchedule {
    pub(super) fn read(row: EventScheduleRow) -> Result<Self, EventProblem> {
        let kind = row.read_kind()?;
        let channel_scope = row.read_channels()?;
        let missed_start = row.read_missed_start()?;
        let announcement_minutes = row
            .announcement_minutes_before_start
            .as_deref()
            .map(|text| {
                serde_json::from_str::<Vec<u32>>(text).map_err(|_| EventProblem::UnknownText {
                    column: "announcement_minutes_before_start",
                    value: text.to_owned(),
                })
            })
            .transpose()?;
        let random_delay_maximum_minutes = match row.random_delay_maximum_minutes {
            None | Some(0) => 0,
            Some(value) => above_zero("random_delay_maximum_minutes", value)?,
        };
        let duration_minutes = row
            .duration_minutes
            .map(|value| above_zero("duration_minutes", value))
            .transpose()?;
        let registration_lead_minutes = row
            .registration_lead_minutes
            .map(|value| {
                u32::try_from(value).map_err(|_| EventProblem::OutOfRange {
                    column: "registration_lead_minutes",
                    value: i64::from(value),
                })
            })
            .transpose()?;
        Ok(Self {
            event: row.event,
            number: row.schedule_number,
            kind,
            random_delay_maximum_minutes,
            duration_minutes,
            valid_from_seconds: row.valid_from_seconds,
            valid_until_seconds: row.valid_until_seconds,
            registration_lead_minutes,
            announcement_minutes,
            zone: row.zone,
            channel_scope,
            missed_start,
            is_enabled: row.is_enabled,
            calendar_event_key: row.calendar_event_key,
            row_status: row.row_status,
        })
    }
}
