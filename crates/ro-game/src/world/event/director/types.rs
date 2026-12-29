//! What the [director](super) is told and what it answers.

use std::time::{Duration, Instant};

use ro_content::event::schedule::ChannelScope;
use ro_content::{EventSettingKey as Key, EventSettings};
use ro_util::{EventId, ZoneId};

/// The main channel of a zone.
const MAIN_CHANNEL: i16 = 1;

/// The server's own times, for schedules that name none. All guessed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectorRules {
    /// The registration of an event with rooms opens so long before its start, minutes.
    pub registration_lead_minutes: u32,
    /// Notices before the start of an event with rooms, minutes.
    pub announcement_minutes: Vec<u32>,
    /// A start noticed no later than this is on time, seconds: the director looks once a second, and a
    /// busy server a little later.
    pub on_time_seconds: i64,
    /// A start waits so long for the run before it to be closed.
    pub close_wait: Duration,
}

/// Notices before a start whose schedule names none, minutes (guessed). A list is no setting: the operator
/// writes it into the schedule.
const ANNOUNCEMENT_MINUTES: [u32; 3] = [10, 5, 1];

impl DirectorRules {
    /// The numbers of `content.mechanic_setting`.
    pub fn of(settings: &EventSettings) -> Self {
        let on_time = settings.duration(Key::EventStartOnTimeMs).as_secs();
        Self {
            registration_lead_minutes: u32::try_from(
                settings.count(Key::EventRegistrationLeadMinutes),
            )
            .unwrap_or(0),
            announcement_minutes: ANNOUNCEMENT_MINUTES.to_vec(),
            on_time_seconds: i64::try_from(on_time).unwrap_or(i64::MAX),
            close_wait: settings.duration(Key::EventCloseWaitMs),
        }
    }
}

impl Default for DirectorRules {
    fn default() -> Self {
        Self::of(&EventSettings::seeded())
    }
}

/// Now, on both clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// Unix seconds.
    pub wall_seconds: i64,
    /// The monotonic clock.
    pub monotonic: Instant,
}

/// One occurrence, from its first notice to its end. Not the number of its row, which exists only once it
/// starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RunTicket(pub u64);

/// What started an occurrence (`event_run.trigger`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOrigin {
    /// A schedule.
    Schedule {
        /// `schedule_number`.
        number: i16,
        /// `planned_start_at`, Unix seconds: the start the schedule names, without a random delay.
        planned_at: i64,
    },
    /// An operator.
    Operator {
        /// Who.
        user: String,
    },
    /// A script.
    Script,
}

/// Where an occurrence runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunScope {
    /// The zone; `None` = the whole server.
    pub zone: Option<ZoneId>,
    /// Its channels.
    pub channels: ChannelScope,
}

impl RunScope {
    /// The whole server.
    pub const SERVER: Self = Self {
        zone: None,
        channels: ChannelScope::All,
    };

    /// The place a row of `game.event_run` names: no channel = every channel.
    pub fn stored(zone: Option<ZoneId>, channel: Option<i16>) -> Self {
        Self {
            zone,
            channels: channel.map_or(ChannelScope::All, ChannelScope::One),
        }
    }

    /// One channel of a zone. No server has channels beyond `i16::MAX`; one would share the last number.
    pub fn channel(zone: ZoneId, channel: u16) -> Self {
        Self {
            zone: Some(zone),
            channels: ChannelScope::One(i16::try_from(channel).unwrap_or(i16::MAX)),
        }
    }

    /// Whether channel `channel` of `zone` belongs to it.
    pub fn holds(&self, zone: ZoneId, channel: u16) -> bool {
        self.overlaps(&Self::channel(zone, channel))
    }

    /// Whether the two have a channel in common.
    pub fn overlaps(&self, other: &Self) -> bool {
        let zones = match (self.zone, other.zone) {
            (Some(one), Some(two)) => one == two,
            _ => true,
        };
        let channel = |scope: ChannelScope| match scope {
            ChannelScope::All => None,
            ChannelScope::Main => Some(MAIN_CHANNEL),
            ChannelScope::One(number) => Some(number),
        };
        let channels = match (channel(self.channels), channel(other.channels)) {
            (Some(one), Some(two)) => one == two,
            _ => true,
        };
        zones && channels
    }
}

/// Why an occurrence ends (`event_run.end_reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndCause {
    /// It ran to its end.
    Completed,
    /// An operator stopped it.
    Stopped,
    /// Too few players, or its rooms could not be opened.
    Cancelled,
    /// The server stops.
    ServerStop,
}

/// Why an occurrence did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StartRefusal {
    /// The catalog has no such event.
    #[error("unknown event")]
    UnknownEvent,
    /// The event is switched off.
    #[error("the event is switched off")]
    Disabled,
    /// The same event is announced already.
    #[error("the event is announced already")]
    Announced,
    /// The same event runs in the same place.
    #[error("the event is still running")]
    StillRunning,
    /// Another event of its exclusive group runs.
    #[error("another event of the group is running")]
    GroupBusy,
    /// Its row could not be written.
    #[error("the run could not be recorded")]
    NotRecorded,
    /// The server is stopping.
    #[error("the server is stopping")]
    Stopping,
}

/// The answer to [`DirectorAction::OpenRun`]. A write with an unknown outcome is read back first; it is
/// never answered as [`Self::Failed`] while a row may exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenAnswer {
    /// The row stands.
    Opened,
    /// This planned start has its row already.
    AlreadyRan,
    /// The database knows an open run of the exclusive group.
    GroupBusy,
    /// Nothing was written.
    Failed,
}

/// What the task around the director has to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectorAction {
    /// The registration opens.
    RegistrationOpened {
        /// The occurrence.
        ticket: RunTicket,
        /// The event.
        event: EventId,
        /// The seconds until the start.
        starts_in_seconds: u64,
    },
    /// A notice before the start.
    Notice {
        /// The occurrence.
        ticket: RunTicket,
        /// The event.
        event: EventId,
        /// The minutes until the planned start.
        minutes_left: u32,
    },
    /// Write the row, then answer with [`Director::opened`](super::Director::opened).
    OpenRun {
        /// The occurrence.
        ticket: RunTicket,
        /// The event.
        event: EventId,
        /// What started it.
        origin: RunOrigin,
        /// Where.
        scope: RunScope,
        /// Its exclusive group.
        exclusive_group: Option<String>,
        /// How long it runs, seconds; `None` = no fixed length.
        seconds: Option<i64>,
    },
    /// Its row stands: open the rooms or attach the module.
    RunStarted {
        /// The occurrence.
        ticket: RunTicket,
        /// The event.
        event: EventId,
    },
    /// End it and close its row, then answer with [`Director::closed`](super::Director::closed).
    EndRun {
        /// The occurrence.
        ticket: RunTicket,
        /// The event.
        event: EventId,
        /// Why.
        cause: EndCause,
    },
    /// It does not take place. Whoever registered is told and gets a paid cost back.
    NotStarted {
        /// The occurrence.
        ticket: RunTicket,
        /// The event.
        event: EventId,
        /// Why; `None` = it was called off.
        why: Option<StartRefusal>,
    },
    /// Boot: the open row `run_id` goes on under `ticket`; attach its module again.
    ResumeRun {
        /// `event_run_id`.
        run_id: i64,
        /// The occurrence from now on.
        ticket: RunTicket,
        /// The event.
        event: EventId,
        /// The schedule that started it (`event_run.schedule_number`); `None` = an operator or a script.
        schedule: Option<i16>,
    },
    /// Boot: close the open row `run_id` (`server_stop`).
    CloseStored {
        /// `event_run_id`.
        run_id: i64,
        /// The event.
        event: EventId,
        /// What becomes of a round of the lucky draw it has.
        round: LeftRound,
    },
}

/// What becomes of the round of the lucky draw that an open row may have. Its tickets are paid, so no row is closed
/// before they are drawn or paid back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftRound {
    /// The event has no rounds.
    Nothing,
    /// It is drawn and paid.
    Draw,
    /// Every ticket is paid back: the event is off or unknown by now.
    PayBack,
}

/// An occurrence that has not started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnnouncedRun {
    /// The occurrence.
    pub ticket: RunTicket,
    /// The event.
    pub event: EventId,
    /// Where it will run.
    pub scope: RunScope,
    /// Seconds until the start the players were told; a random delay is not in it.
    pub starts_in_seconds: u64,
}

/// A row of `game.event_run` without an end, as the boot finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredRun {
    /// `event_run_id`.
    pub run_id: i64,
    /// Its event.
    pub event: EventId,
    /// `zone_id` and `channel_number`: where it runs when no schedule says so.
    pub scope: RunScope,
    /// The schedule and its planned start, Unix seconds.
    pub planned: Option<(i16, i64)>,
    /// Its planned end, Unix seconds.
    pub ends_at: Option<i64>,
}
