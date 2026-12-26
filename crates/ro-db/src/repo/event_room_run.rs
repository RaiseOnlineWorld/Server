//! The rooms of events and dungeons (`game.event_room_run`, `docs/data/tables/event_room_run.md`; Phase 7
//! Task 4a, K226 (4)): one row per opened room. A room of a scheduled event names its occurrence
//! ([`super::event_run`]); a dungeon a party opens has none, so any number of parties open the same
//! dungeon at once.
//!
//! **A room ends once.** [`EventRoomRunRepo::end`] writes the end, takes every character's room record away
//! and gives back what the ones who never arrived had paid, in one transaction. A second call finds the end
//! and changes nothing, so a stop, a panic and a boot may all ask for it.

use jiff::Timestamp;
use ro_util::{EventId, ZoneId};
use sqlx::PgPool;

use super::event_room::{self, ChargeBook, ReleasedEntry};
use super::event_run::{EndReason, EventRunId};
use crate::DbError;

/// Number of an opened room (`event_room_run_id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventRoomRunId(pub i64);

/// Who opened a room (`opened_by`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomOpener {
    /// The event director, for registered players.
    Match,
    /// A player or a party.
    Player,
    /// An operator.
    Admin,
}

impl RoomOpener {
    /// The stored text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Match => "match",
            Self::Player => "player",
            Self::Admin => "admin",
        }
    }
}

/// A room to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRoomRun {
    /// The event.
    pub event: EventId,
    /// The occurrence the room belongs to; `None` for a dungeon a player opened.
    pub occurrence: Option<EventRunId>,
    /// The zone the room is an instance of.
    pub zone: ZoneId,
    /// The room's number; two open rooms of a zone never share one.
    pub room: i32,
    /// `EDungeonDifficulty`; `None` for a room without one.
    pub difficulty: Option<i16>,
    /// Who opened it.
    pub opened_by: RoomOpener,
    /// `EEVTRoomStatement`.
    pub state: i16,
    /// The planned end.
    pub ends_at: Option<Timestamp>,
    /// Now.
    pub at: Timestamp,
}

/// Why a room was not opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenRoomRunError {
    /// An open room of the zone has the number.
    #[error("an open room of the zone has this number")]
    NumberTaken,
    /// The database failed.
    #[error(transparent)]
    Db(#[from] DbError),
}

/// What [`EventRoomRunRepo::end`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomEnd {
    /// This call ended the room; the characters whose records went with it.
    Ended(Vec<ReleasedEntry>),
    /// It had ended before: nothing changed.
    AlreadyEnded,
}

/// A room without an end, as the boot finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenRoomRun {
    /// The room.
    pub run: EventRoomRunId,
    /// Its event.
    pub event: EventId,
    /// Its zone.
    pub zone: ZoneId,
}

/// `EEVTRoomStatement::Completed`, the state of a room that ended.
pub(super) const STATE_COMPLETED: i16 = 10;

/// `game.event_room_run` in Postgres; `B` gives entries and keys back.
#[derive(Debug, Clone)]
pub struct EventRoomRunRepo<B> {
    pool: PgPool,
    charges: B,
}

impl<B: ChargeBook> EventRoomRunRepo<B> {
    /// The repository over `pool`.
    pub fn new(pool: PgPool, charges: B) -> Self {
        Self { pool, charges }
    }

    /// Opens a room.
    ///
    /// # Errors
    /// [`OpenRoomRunError`]; nothing is written then.
    pub async fn open(&self, new: &NewRoomRun) -> Result<EventRoomRunId, OpenRoomRunError> {
        let opened = sqlx::query_scalar!(
            r#"INSERT INTO game.event_room_run
                   (event_run_id, event_id, zone_id, room_id, difficulty, opened_by, state, started_at, ends_at)
               VALUES ($1, $2, $3, $4, $5, $6, $7,
                       TIMESTAMPTZ 'epoch' + $8::int8 * INTERVAL '1 microsecond',
                       TIMESTAMPTZ 'epoch' + $9::int8 * INTERVAL '1 microsecond')
               ON CONFLICT DO NOTHING
               RETURNING event_room_run_id"#,
            new.occurrence.map(|run| run.0),
            new.event.0,
            new.zone.0,
            new.room,
            new.difficulty,
            new.opened_by.as_str(),
            new.state,
            new.at.as_microsecond(),
            new.ends_at.map(Timestamp::as_microsecond),
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)?;
        opened
            .map(EventRoomRunId)
            .ok_or(OpenRoomRunError::NumberTaken)
    }

    /// Ends a room without paying anything: the end, the room records and the charges of the characters
    /// who never arrived, in one transaction (K226 (4): who arrived gets nothing back). The end of a room
    /// that pays is [`super::event_reward::EventRewardRepo::finish_room`], with the same lock order.
    ///
    /// # Errors
    /// [`DbError`]: nothing changed, or with [`DbError::CommitUnknown`] everything did. Calling it again is
    /// safe in both cases.
    pub async fn end(
        &self,
        run: EventRoomRunId,
        reason: EndReason,
        at: Timestamp,
    ) -> Result<RoomEnd, DbError> {
        let mut tx = self.pool.begin().await?;
        // Lock order of every writer: the room, then room records by character, then the charges.
        let zone = sqlx::query_scalar!(
            "SELECT zone_id FROM game.event_room_run
             WHERE event_room_run_id = $1 AND ended_at IS NULL FOR UPDATE",
            run.0
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(zone) = zone else {
            return Ok(RoomEnd::AlreadyEnded);
        };
        let released =
            event_room::release_room(&mut tx, &self.charges, run, ZoneId(zone), &[]).await?;
        sqlx::query!(
            "UPDATE game.event_room_run
             SET ended_at = GREATEST(started_at, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'),
                 end_reason = $2, state = $4
             WHERE event_room_run_id = $1",
            run.0,
            reason.as_str(),
            at.as_microsecond(),
            STATE_COMPLETED,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(RoomEnd::Ended(released))
    }

    /// The rooms without an end, oldest first.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn open_ones(&self) -> Result<Vec<OpenRoomRun>, DbError> {
        let rows = sqlx::query!(
            "SELECT event_room_run_id, event_id, zone_id FROM game.event_room_run
             WHERE ended_at IS NULL ORDER BY event_room_run_id"
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| OpenRoomRun {
                run: EventRoomRunId(row.event_room_run_id),
                event: EventId(row.event_id),
                zone: ZoneId(row.zone_id),
            })
            .collect())
    }
}
