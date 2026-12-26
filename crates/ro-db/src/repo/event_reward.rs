//! Who was paid for which event (`game.character_event_reward`, `docs/data/tables/character_event_reward.md`;
//! Phase 7 Task 7).
//!
//! **One key, two ways to pay.** The row of a character and a room, or of a character and an occurrence, is
//! the claim, and it exists once. Whoever writes it pays, in the same transaction:
//! - the server's own write, for the end of a room and for people who are not online or have no room in the
//!   bag: the lines go to `game.pending_reward` ([`EventRewardRepo`]);
//! - the item transaction of an online player ([`super::item::RewardWrite::Claim`]): the lines go into the
//!   bag, what does not fit to `game.pending_reward`.
//!
//! The second writer finds the row and changes nothing, whichever way the first one took.
//!
//! **The end of a room is one transaction** ([`EventRewardRepo::finish_room`]): the end, the claims with
//! their lines, and the room records. A crash before its commit pays nobody and the boot closes the room; a
//! crash after it has paid everybody, and the lines wait for the next login.
//!
//! **Who lost the connection a moment before the end** keeps the room record, and what it would get is written
//! with the end, **held** (`pending_reward.held_until`). [`EventRewardRepo::pay_late`] frees it when it is back in
//! time, once, and only while that record stands: giving the place up ([`super::EventRoomRepo::leave`]) deletes
//! record, claim and lines. After a crash the boot frees whatever is held ([`super::EventRoomRepo::clear_ended`]):
//! nobody could come back.
//!
//! Lock order of every writer: the room run, the room records by character number, the charges, the claims by
//! character number.

use jiff::Timestamp;
use ro_util::{CharacterId, ZoneId};
use sqlx::{PgConnection, PgPool};

use super::event_room::{self, ChargeBook, ReleasedEntry};
use super::event_room_run::{EventRoomRunId, STATE_COMPLETED};
use super::event_run::{EndReason, EventRunId};
use super::pending_reward::{self, RewardLineRow, RewardSource};
use crate::DbError;

/// The thing a character is paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventKey {
    /// A room.
    Room(EventRoomRunId),
    /// An occurrence of an event without rooms.
    Occurrence(EventRunId),
}

impl EventKey {
    /// The source and its number in `game.pending_reward`.
    pub const fn source(self) -> (RewardSource, i64) {
        match self {
            Self::Room(run) => (RewardSource::EventRoom, run.0),
            Self::Occurrence(run) => (RewardSource::EventRun, run.0),
        }
    }
}

/// What decided the choice of the lines, kept with the claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RewardBasis {
    /// The team of the character.
    pub team: Option<i16>,
    /// Its place, 1 = first.
    pub placement: Option<i32>,
    /// The level or gear score group.
    pub group: Option<i16>,
}

/// The reward of one character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventPayment {
    /// Who.
    pub character: CharacterId,
    /// Why these lines.
    pub basis: RewardBasis,
    /// The lines; an empty list pays nothing and leaves no claim.
    pub lines: Vec<RewardLineRow>,
}

/// The end of a room that pays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishRoom {
    /// The room.
    pub run: EventRoomRunId,
    /// `EEventRoomWinnerType`; `None` for a room without teams.
    pub winner: Option<i16>,
    /// The scores of team A and team B.
    pub scores: Option<(i32, i32)>,
    /// Who gets what. Only a character that arrived and still has its room record is paid.
    pub payments: Vec<EventPayment>,
    /// Members without a connection whose time to come back is not over: they keep the room record.
    pub late: Vec<CharacterId>,
    /// What they get when they are back in time; written with the end and held until [`Self::hold_until`].
    pub held: Vec<EventPayment>,
    /// How long a late member may come back.
    pub hold_until: Timestamp,
    /// Now.
    pub at: Timestamp,
}

/// What [`EventRewardRepo::finish_room`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomFinish {
    /// This call ended the room and paid.
    Finished {
        /// Who has lines waiting now, in character order: their instances are told.
        paid: Vec<CharacterId>,
        /// Whose room records went.
        released: Vec<ReleasedEntry>,
    },
    /// The room had ended before; nothing changed.
    AlreadyEnded {
        /// Who was paid for the room: after an unknown commit those the first try paid, and nobody when the
        /// room was closed without a payment.
        paid: Vec<CharacterId>,
    },
}

/// What [`EventRewardRepo::pay_late`] and [`EventRewardRepo::pay`] did for one character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paid {
    /// The lines wait for the character.
    Now,
    /// Nothing was paid: it was paid before, it gave its place up, it does not exist any more, or its
    /// reward has no line.
    NotNow,
}

/// Payments of events; `B` gives entries and keys back.
#[derive(Debug, Clone)]
pub struct EventRewardRepo<B> {
    pool: PgPool,
    charges: B,
}

/// Writes the claim of `character` for `key`; `false` = it exists, or the character was deleted.
pub(super) async fn claim(
    tx: &mut PgConnection,
    character: CharacterId,
    key: EventKey,
    basis: RewardBasis,
    at: Timestamp,
) -> Result<bool, sqlx::Error> {
    let (room, occurrence) = match key {
        EventKey::Room(run) => (Some(run.0), None),
        EventKey::Occurrence(run) => (None, Some(run.0)),
    };
    let done = sqlx::query!(
        "INSERT INTO game.character_event_reward
             (character_id, event_run_id, event_room_run_id, team_number, placement, reward_group, granted_at)
         SELECT character_id, $2::int8, $3::int8, $4::int2, $5::int4, $6::int2,
                TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond'
         FROM game.character WHERE character_id = $1 AND deleted_at IS NULL
         ON CONFLICT DO NOTHING",
        character.0,
        occurrence,
        room,
        basis.team,
        basis.placement,
        basis.group,
        at.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// [`EventRewardRepo::pay`].
pub(super) async fn pay_occurrence(
    pool: &PgPool,
    run: EventRunId,
    payments: &[EventPayment],
    at: Timestamp,
) -> Result<Vec<CharacterId>, DbError> {
    let mut tx = pool.begin().await?;
    let mut ordered: Vec<&EventPayment> = payments.iter().collect();
    ordered.sort_by_key(|payment| payment.character);
    let mut paid = Vec::with_capacity(ordered.len());
    for payment in ordered {
        if claim_and_park(&mut tx, EventKey::Occurrence(run), payment, at).await? {
            paid.push(payment.character);
        }
    }
    tx.commit().await.map_err(DbError::commit)?;
    Ok(paid)
}

/// The claim and the lines of `payment`, all of them waiting; `false` = nothing was written.
async fn claim_and_park(
    tx: &mut PgConnection,
    key: EventKey,
    payment: &EventPayment,
    at: Timestamp,
) -> Result<bool, DbError> {
    if payment.lines.is_empty()
        || !claim(&mut *tx, payment.character, key, payment.basis, at).await?
    {
        return Ok(false);
    }
    let (source, number) = key.source();
    if pending_reward::park(
        &mut *tx,
        payment.character,
        source,
        number,
        &payment.lines,
        at,
    )
    .await?
    {
        Ok(true)
    } else {
        // The claim was free and its lines are not: they were written without one.
        Err(DbError::StoredValue("pending_reward.source_id"))
    }
}

impl<B: ChargeBook> EventRewardRepo<B> {
    /// The repository over `pool`.
    pub fn new(pool: PgPool, charges: B) -> Self {
        Self { pool, charges }
    }

    /// Ends a room and pays it, in one transaction (module documentation).
    ///
    /// # Errors
    /// [`DbError`]: nothing changed, or with [`DbError::CommitUnknown`] everything did. Calling it again
    /// with the same value is safe in both cases and tells which it was.
    pub async fn finish_room(&self, finish: &FinishRoom) -> Result<RoomFinish, DbError> {
        let mut tx = self.pool.begin().await?;
        let room = sqlx::query!(
            r#"SELECT zone_id, ended_at IS NOT NULL AS "ended!" FROM game.event_room_run
               WHERE event_room_run_id = $1 FOR UPDATE"#,
            finish.run.0
        )
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(DbError::NoSuchRow("event_room_run"))?;
        if room.ended {
            // A statement of its own: it sees what the transaction committed that held the room's row.
            let paid = sqlx::query_scalar!(
                "SELECT r.character_id FROM game.character_event_reward AS r
                 WHERE r.event_room_run_id = $1 AND NOT EXISTS (
                     SELECT FROM game.pending_reward AS p
                     WHERE p.character_id = r.character_id AND p.source_kind = 'event_room'
                       AND p.source_id = $1 AND p.held_until IS NOT NULL)
                 ORDER BY r.character_id",
                finish.run.0
            )
            .fetch_all(&mut *tx)
            .await?;
            return Ok(RoomFinish::AlreadyEnded {
                paid: paid.into_iter().map(CharacterId).collect(),
            });
        }
        let released = event_room::release_room(
            &mut tx,
            &self.charges,
            finish.run,
            ZoneId(room.zone_id),
            &finish.late,
        )
        .await?;
        let mut payments: Vec<&EventPayment> = finish.payments.iter().collect();
        payments.sort_by_key(|payment| payment.character);
        let mut paid = Vec::with_capacity(payments.len());
        for payment in payments {
            // Who left on purpose, or never arrived, has no record of an arrival: it gets nothing,
            // whatever the room believed a moment ago.
            let was_inside = released
                .iter()
                .any(|entry| entry.character == payment.character && entry.arrived);
            if was_inside
                && claim_and_park(&mut tx, EventKey::Room(finish.run), payment, finish.at).await?
            {
                paid.push(payment.character);
            } else if !payment.lines.is_empty() {
                tracing::warn!(
                    character_id = payment.character.0,
                    event_room_run_id = finish.run.0,
                    was_inside,
                    "room reward not written: the character is not in the room any more or was paid"
                );
            }
        }
        let mut held: Vec<&EventPayment> = finish.held.iter().collect();
        held.sort_by_key(|payment| payment.character);
        for payment in held {
            // Its record stands: it was inside and lost the connection a moment ago.
            let stands = sqlx::query_scalar!(
                r#"SELECT EXISTS (
                       SELECT 1 FROM game.character_event_room
                       WHERE character_id = $1 AND event_room_run_id = $2 AND arrived_at IS NOT NULL
                   ) AS "stands!""#,
                payment.character.0,
                finish.run.0,
            )
            .fetch_one(&mut *tx)
            .await?;
            if stands
                && claim_and_park(&mut tx, EventKey::Room(finish.run), payment, finish.at).await?
            {
                pending_reward::hold(&mut tx, payment.character, finish.run.0, finish.hold_until)
                    .await?;
            }
        }
        let (team_a, team_b) = finish.scores.unzip();
        sqlx::query!(
            "UPDATE game.event_room_run
             SET ended_at = GREATEST(started_at, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'),
                 end_reason = $2, state = $4, winner = $5, team_a_score = $6, team_b_score = $7
             WHERE event_room_run_id = $1",
            finish.run.0,
            EndReason::Completed.as_str(),
            finish.at.as_microsecond(),
            STATE_COMPLETED,
            finish.winner,
            team_a,
            team_b,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(RoomFinish::Finished { paid, released })
    }

    /// A member that was late at the end of the room `run` came back in time: its room record goes and its
    /// held reward is free, in one transaction. Only a finish leaves a record behind an ended room.
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe, also after an unknown commit.
    pub async fn pay_late(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> Result<Paid, DbError> {
        let mut tx = self.pool.begin().await?;
        let done = sqlx::query!(
            "DELETE FROM game.character_event_room AS c USING game.event_room_run AS r
             WHERE c.character_id = $1 AND c.event_room_run_id = $2 AND c.arrived_at IS NOT NULL
               AND r.event_room_run_id = c.event_room_run_id AND r.ended_at IS NOT NULL",
            character.0,
            run.0,
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(Paid::NotNow);
        }
        let paid = pending_reward::free_held(&mut tx, character, run.0).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(if paid { Paid::Now } else { Paid::NotNow })
    }

    /// Pays characters for an occurrence of an event without rooms, online or not, in one transaction.
    /// Returns who has lines waiting now; who was paid before is not among them.
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe, also after an unknown commit. The answer of a second call
    /// leaves out who the first one paid, so after an unknown commit everybody is told
    /// ([`EventPayment::character`]).
    pub async fn pay(
        &self,
        run: EventRunId,
        payments: &[EventPayment],
        at: Timestamp,
    ) -> Result<Vec<CharacterId>, DbError> {
        pay_occurrence(&self.pool, run, payments, at).await
    }
}
