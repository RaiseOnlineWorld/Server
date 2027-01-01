//! The occurrences of events (`game.event_run`, `docs/data/tables/event_run.md`; Phase 7 Task 4a, K226
//! (4)): one row per due schedule, start by an operator or start by a script. The row is the guard of a
//! schedule: the same planned start never begins twice, a restart included, and events of one exclusive
//! group never run together. It says nothing about rooms: those are [`super::event_room_run`].

use jiff::Timestamp;
use ro_util::{EventId, ZoneId};
use sqlx::PgPool;

use super::timestamp;
use crate::DbError;

/// The `content.event_definition.run_mode` of the events that take a registration: they open rooms for players.
pub const REGISTRATION_RUN_MODE: &str = "instance";

/// The `content.event_definition.module` names of the events that take a registration when they run as
/// [`REGISTRATION_RUN_MODE`] (the director's `takes_registration`, `ro_game::world::event::director`). Only these
/// can bar a character, so only their occurrences count a GM's event ban down (K423 (3)); a lucky draw, a time
/// boss, a bonus event or the hunt never does.
pub const REGISTRATION_MODULES: [&str; 4] = ["team_war", "mount_race", "deathmatch", "castle_war"];

/// Number of an occurrence (`event_run_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventRunId(pub i64);

/// What started an occurrence (`trigger`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunStart {
    /// The schedule `number` of the event, due at `planned_start_at`.
    Schedule {
        /// `schedule_number`.
        number: i16,
        /// `planned_start_at`: the start the schedule names, not the moment it was noticed.
        planned_start_at: Timestamp,
    },
    /// An operator (`requested_by`).
    Admin {
        /// Who asked for it.
        user: String,
    },
    /// Another event or a script.
    Script,
}

/// An occurrence to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEventRun {
    /// The event.
    pub event: EventId,
    /// What starts it.
    pub start: RunStart,
    /// The zone it runs in; `None` = the whole server.
    pub zone: Option<ZoneId>,
    /// The channel of the zone; `None` = every one.
    pub channel: Option<i16>,
    /// Occurrences of one group are never open together.
    pub exclusive_group: Option<String>,
    /// `EEVTRoomStatement`.
    pub state: i16,
    /// The planned end.
    pub ends_at: Option<Timestamp>,
    /// Now.
    pub at: Timestamp,
}

/// Why an occurrence was not opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenRunError {
    /// The schedule's planned start has a row already: it ran, runs, or was closed.
    #[error("this start of the schedule has its run already")]
    AlreadyRan,
    /// Another occurrence of the exclusive group is open.
    #[error("another event of the group is running")]
    GroupBusy,
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

/// Why an occurrence or a room ended (`end_reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EndReason {
    /// It ran to its end.
    Completed,
    /// An operator stopped it.
    Stopped,
    /// It never began: too few players, or the room could not be opened.
    Cancelled,
    /// Nobody was inside (rooms only).
    Empty,
    /// The server stopped; written at the next boot.
    ServerStop,
    /// The room's instance broke down (rooms only).
    InstanceFailed,
    /// The room ran to its result, but the database refused its paid end for good: nobody was paid (rooms
    /// only, P9-484).
    Unpaid,
}

impl EndReason {
    /// Whether an occurrence that ends so counts a GM's event ban down (K413 (3): every event that passes,
    /// joined or not): all but a cancelled one, which never began (guessed, as the leave ban counts them).
    pub const fn counts_a_ban_down(self) -> bool {
        !matches!(self, Self::Cancelled)
    }

    /// The stored text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Stopped => "stopped",
            Self::Cancelled => "cancelled",
            Self::Empty => "empty",
            Self::ServerStop => "server_stop",
            Self::InstanceFailed => "instance_failed",
            Self::Unpaid => "unpaid",
        }
    }
}

/// An occurrence without an end, as the boot finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenEventRun {
    /// The occurrence.
    pub run: EventRunId,
    /// Its event.
    pub event: EventId,
    /// The zone it runs in; `None` = the whole server.
    pub zone: Option<ZoneId>,
    /// The channel of the zone; `None` = every one.
    pub channel: Option<i16>,
    /// The schedule that started it, if one did.
    pub schedule_number: Option<i16>,
    /// The start that schedule named; `None` = an operator or a script started it.
    pub planned_start_at: Option<Timestamp>,
    /// Its planned end.
    pub ends_at: Option<Timestamp>,
}

/// The latest planned start of a schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatestStart {
    /// The event.
    pub event: EventId,
    /// `schedule_number`.
    pub schedule_number: i16,
    /// `planned_start_at`.
    pub planned_start_at: Timestamp,
}

/// `game.event_run` in Postgres.
#[derive(Debug, Clone)]
pub struct EventRunRepo {
    pool: PgPool,
}

impl EventRunRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Opens an occurrence.
    ///
    /// # Errors
    /// [`OpenRunError`]; nothing is written then.
    pub async fn open(&self, new: &NewEventRun) -> Result<EventRunId, OpenRunError> {
        let (trigger, number, planned, user) = match &new.start {
            RunStart::Schedule {
                number,
                planned_start_at,
            } => (
                "schedule",
                Some(*number),
                Some(planned_start_at.as_microsecond()),
                None,
            ),
            RunStart::Admin { user } => ("admin", None, None, Some(user.as_str())),
            RunStart::Script => ("script", None, None, None),
        };
        // Two unique indexes guard the row: the planned start and the open exclusive group.
        let opened = sqlx::query_scalar!(
            r#"INSERT INTO game.event_run
                   (event_id, schedule_number, planned_start_at, trigger, requested_by, zone_id,
                    channel_number, exclusive_group, state, started_at, ends_at, updated_at)
               VALUES ($1, $2, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond', $4, $5, $6, $11, $7, $8,
                       TIMESTAMPTZ 'epoch' + $9::int8 * INTERVAL '1 microsecond',
                       TIMESTAMPTZ 'epoch' + $10::int8 * INTERVAL '1 microsecond',
                       TIMESTAMPTZ 'epoch' + $9::int8 * INTERVAL '1 microsecond')
               ON CONFLICT DO NOTHING
               RETURNING event_run_id"#,
            new.event.0,
            number,
            planned,
            trigger,
            user,
            new.zone.map(|zone| zone.0),
            new.exclusive_group.as_deref(),
            new.state,
            new.at.as_microsecond(),
            new.ends_at.map(Timestamp::as_microsecond),
            new.channel,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)?;
        if let Some(run) = opened {
            return Ok(EventRunId(run));
        }
        let ran = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM game.event_run
                   WHERE event_id = $1 AND schedule_number = $2
                     AND planned_start_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
               ) AS "ran!""#,
            new.event.0,
            number,
            planned,
        )
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from)?;
        Err(if ran {
            OpenRunError::AlreadyRan
        } else {
            OpenRunError::GroupBusy
        })
    }

    /// The row an earlier [`Self::open`] of the same `new` wrote although its answer was lost; `None` = it
    /// wrote nothing. A row that has ended since is not named: somebody else dealt with it.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn written(&self, new: &NewEventRun) -> Result<Option<EventRunId>, DbError> {
        let (number, planned, user) = match &new.start {
            RunStart::Schedule {
                number,
                planned_start_at,
            } => (Some(*number), Some(planned_start_at.as_microsecond()), None),
            RunStart::Admin { user } => (None, None, Some(user.as_str())),
            RunStart::Script => (None, None, None),
        };
        // The moment of the start is this process's own, to the microsecond: no other start has it.
        let run = sqlx::query_scalar!(
            "SELECT event_run_id FROM game.event_run
             WHERE event_id = $1 AND schedule_number IS NOT DISTINCT FROM $2::int2
               AND planned_start_at IS NOT DISTINCT FROM
                   TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
               AND requested_by IS NOT DISTINCT FROM $4::text
               AND started_at = TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond'
               AND ended_at IS NULL
             ORDER BY event_run_id DESC LIMIT 1",
            new.event.0,
            number,
            planned,
            user,
            new.at.as_microsecond(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(run.map(EventRunId))
    }

    /// The latest planned start of every schedule that ever started a run: an interval with a random gap
    /// goes on from it.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn latest_planned(&self) -> Result<Vec<LatestStart>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT event_id, schedule_number AS "schedule_number!",
                      (extract(epoch FROM max(planned_start_at)) * 1000000)::bigint AS "planned_us!"
               FROM game.event_run
               WHERE schedule_number IS NOT NULL AND planned_start_at IS NOT NULL
               GROUP BY event_id, schedule_number"#
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(LatestStart {
                    event: EventId(row.event_id),
                    schedule_number: row.schedule_number,
                    planned_start_at: timestamp("planned_start_at", row.planned_us)?,
                })
            })
            .collect()
    }

    /// Moves the planned end of an open occurrence (an operator gave it another time), so that the next boot
    /// resumes it with that end. `false` = it is not open.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn set_end(
        &self,
        run: EventRunId,
        ends_at: Timestamp,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let done = sqlx::query!(
            "UPDATE game.event_run
             SET ends_at = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond',
                 updated_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
             WHERE event_run_id = $1 AND ended_at IS NULL",
            run.0,
            ends_at.as_microsecond(),
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Ends an occurrence: `true` when this call ended it, `false` when it had ended before (nothing
    /// changes then) or does not exist. Its rooms are ended first, by the caller.
    ///
    /// An occurrence that ends, unless it was cancelled, counts down every GM's event ban counted in events
    /// (`game.character_event_ban_by_count`, K413 (3)) in the same statement, so a close written once counts once,
    /// when its event takes a registration ([`REGISTRATION_MODULES`] run as [`REGISTRATION_RUN_MODE`], K423 (3):
    /// the events the ban can bar);
    /// a ban whose last event this was goes. Only a ban given by the occurrence's start counts it: the row is
    /// written at the start, after the registration closed, so an occurrence already under way when the GM
    /// gave the ban never kept the character out and is none of "the next events" (F 19955; review db-3). That
    /// rule is guessed, and so is its edge: a ban given at the very microsecond of the start counts it
    /// (`docs/phase-11/guessed-values-b26.md`). `started_at` is nullable; [`Self::open`] always writes it, and an
    /// occurrence without one shows no start the ban predates, so it counts no ban down, as a cancelled one that
    /// never began (guessed).
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn close(
        &self,
        run: EventRunId,
        reason: EndReason,
        state: i16,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let modules = REGISTRATION_MODULES.map(str::to_owned);
        // A clock that stepped back does not put the end before the start.
        let closed = sqlx::query_scalar!(
            r#"WITH closed AS (
                   UPDATE game.event_run
                   SET ended_at = GREATEST(started_at, TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'),
                       end_reason = $2, state = $3,
                       updated_at = TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'
                   WHERE event_run_id = $1 AND ended_at IS NULL
                   RETURNING event_run_id, event_id, started_at
               ), passed AS (
                   SELECT closed.started_at FROM closed
                   JOIN content.event_definition AS definition ON definition.event_id = closed.event_id
                   WHERE $5::bool AND definition.run_mode = $6 AND definition.module = ANY($7::text[])
               ), finished AS (
                   DELETE FROM game.character_event_ban_by_count
                   WHERE events_left <= 1 AND given_at <= (SELECT started_at FROM passed)
               ), counted AS (
                   UPDATE game.character_event_ban_by_count SET events_left = events_left - 1
                   WHERE events_left > 1 AND given_at <= (SELECT started_at FROM passed)
               )
               SELECT count(*) AS "closed!" FROM closed"#,
            run.0,
            reason.as_str(),
            state,
            at.as_microsecond(),
            reason.counts_a_ban_down(),
            REGISTRATION_RUN_MODE,
            &modules[..],
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(closed == 1)
    }

    /// The occurrences without an end, oldest first.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn open_ones(&self) -> Result<Vec<OpenEventRun>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT event_run_id, event_id, zone_id, channel_number, schedule_number,
                      (extract(epoch FROM planned_start_at) * 1000000)::bigint AS "planned_us?",
                      (extract(epoch FROM ends_at) * 1000000)::bigint AS "ends_us?"
               FROM game.event_run WHERE ended_at IS NULL ORDER BY event_run_id"#
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(OpenEventRun {
                    run: EventRunId(row.event_run_id),
                    event: EventId(row.event_id),
                    zone: row.zone_id.map(ZoneId),
                    channel: row.channel_number,
                    schedule_number: row.schedule_number,
                    planned_start_at: row
                        .planned_us
                        .map(|us| timestamp("planned_start_at", us))
                        .transpose()?,
                    ends_at: row.ends_us.map(|us| timestamp("ends_at", us)).transpose()?,
                })
            })
            .collect()
    }
}
