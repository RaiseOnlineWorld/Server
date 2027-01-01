//! What a castle keeps between two wars (`game.event_state`, `docs/data/tables/event_state.md`; Phase 7
//! Tasks 23a and 23b): its owner and the gold of its tax.
//!
//! **The balance has two writers and neither writes a number it read before.** The director adds
//! ([`EventStateRepo::collect_tax`]) and the leader's own item transaction takes ([`withdraw_tax`]). Both
//! are one relative UPDATE under a condition, so the row's lock puts them in order: a collection after a
//! withdrawal adds to what is left, and two withdrawals never take more than there is. Both name the owner
//! they act for; when the castle has another one by then, nothing is written.
//!
//! The balance belongs to the castle: a change of the owner leaves it where it is.
//!
//! **Weekly** (K409 (7), PN 10.0.6: "the 3% tax share will be assigned to the winning clan on a weekly basis"): a
//! collection goes to the share not yet assigned (`data.tax_pending`), and the director moves it into the balance once a
//! week ([`EventStateRepo::assign_tax`]); the week it did so is `data.tax_assigned_week`, so a week is assigned once
//! whatever restarts come between. Balance and share together never grow above the cap.

use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId, EventId, Gold, ZoneId};
use sqlx::{PgConnection, PgPool};

use super::castle_tax_history::{self, CastleTaxEntryKind};
use super::event_run::EventRunId;
use super::market::{ClaimReason, insert_claim};
use super::social::SocialRepoError;
use crate::DbError;

/// The key of a state row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventStateKey {
    /// The event.
    pub event: EventId,
    /// The zone; `None` = the whole server (K289: `zone_id` NULL), where an event of no zone keeps its row
    /// (P9-281).
    pub zone: Option<ZoneId>,
    /// The channel; 0 = the whole zone. The castle war is one for all channels.
    pub channel_number: i16,
}

/// The owner and the balance of a castle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastleState {
    /// `None` = nobody owns it.
    pub owner: Option<ClanId>,
    /// The owner's alliance.
    pub alliance: Option<i32>,
    /// The gold the owner can take.
    pub balance: Gold,
}

/// The owner's share of the tax of many sales, as one amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxDeposit {
    /// The clan it was collected for.
    pub owner: ClanId,
    /// How much, above 0.
    pub gold: Gold,
    /// The most the balance grows to; `None` = no limit. A balance that is above it already stays.
    pub cap: Option<Gold>,
}

/// A change of the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnerChange {
    /// The owner the castle must still have.
    pub from: Option<ClanId>,
    /// The new one; `None` = nobody.
    pub to: Option<ClanId>,
    /// The alliance of the new one.
    pub alliance: Option<i32>,
}

/// `game.event_state` in Postgres.
#[derive(Debug, Clone)]
pub struct EventStateRepo {
    pool: PgPool,
}

impl EventStateRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The pool, for the castle's tax history (`castle_tax_history.rs`).
    pub(super) fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// The owner and the balance; `None` = the event has no row yet.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn castle(&self, key: EventStateKey) -> Result<Option<CastleState>, DbError> {
        let row = sqlx::query!(
            "SELECT owner_clan_id, owner_alliance_id, gold_balance FROM game.event_state
             WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3",
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| CastleState {
            owner: row.owner_clan_id.map(ClanId),
            alliance: row.owner_alliance_id,
            balance: Gold(row.gold_balance.unwrap_or(0)),
        }))
    }

    /// Makes sure the event has its row: in `state`, without an owner, when it had none.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn create_missing(
        &self,
        key: EventStateKey,
        state: i16,
        at: Timestamp,
    ) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.event_state (event_id, zone_id, channel_number, state, gold_balance, data, updated_at)
             VALUES ($1, $2::int4, $3, $4, 0, '{}', TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond')
             ON CONFLICT DO NOTHING",
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
            state,
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Adds `deposit` to the share not yet assigned, as far as its cap lets balance and share grow, and returns the
    /// new share. `None` = the castle has another owner by now, or no row: nothing is written.
    ///
    /// # Errors
    /// [`DbError::CommitUnknown`]: the gold may be in the share; the caller must not add it again. With
    /// every other error it is certainly not there.
    pub async fn collect_tax(
        &self,
        key: EventStateKey,
        deposit: &TaxDeposit,
        at: Timestamp,
    ) -> Result<Option<Gold>, DbError> {
        // A transaction of its own although it is one statement: only then is a lost connection before the
        // commit told apart from one during it.
        let mut tx = self.pool.begin().await?;
        // What is added never is negative, so a cap that was lowered takes nothing away, and balance and share
        // stay at or below the cap, so they do not overflow.
        let pending = sqlx::query_scalar!(
            r#"UPDATE game.event_state
               SET data = jsonb_set(data, '{tax_pending}', to_jsonb(
                       COALESCE((data ->> 'tax_pending')::int8, 0)
                       + GREATEST(0, LEAST($5::int8, $6::int8 - COALESCE(gold_balance, 0)
                           - COALESCE((data ->> 'tax_pending')::int8, 0))))),
                   updated_at = TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond'
               WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3 AND owner_clan_id = $4
               RETURNING (data ->> 'tax_pending')::int8 AS "pending!""#,
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
            deposit.owner.0,
            deposit.gold.0,
            deposit.cap.map_or(i64::MAX, |cap| cap.0),
            at.as_microsecond(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(pending.map(Gold))
    }

    /// The weekly assignment (K409 (7)): moves the share not yet assigned into the balance, as far as `cap` lets it,
    /// once for the week that starts at `week_start` (Unix seconds), and returns the new balance. `None` = that week
    /// or a later one is assigned already, or the castle has no row: nothing is written. Calling it again for the same
    /// week is safe. What the cap leaves out is lost, as a collection above the cap is.
    ///
    /// The gold that reached the balance is a collection of the castle's tax history (K418 (1),
    /// [`super::castle_tax_history`]), written in the same transaction, for the owner the row names; a move of
    /// nothing, or one while nobody owns the castle, leaves no entry.
    ///
    /// # Errors
    /// [`DbError`]; [`DbError::CommitUnknown`] when the commit's outcome is not known (the database keeps the week it
    /// assigned, so asking again moves nothing twice).
    pub async fn assign_tax(
        &self,
        key: EventStateKey,
        week_start: i64,
        cap: Option<Gold>,
        at: Timestamp,
    ) -> Result<Option<Gold>, DbError> {
        let mut tx = self.pool.begin().await?;
        // The balance before the move, under the row's lock: the move is the difference.
        let before = sqlx::query!(
            r#"SELECT COALESCE(gold_balance, 0) AS "balance!", owner_clan_id FROM game.event_state
               WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3
               FOR UPDATE"#,
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(before) = before else {
            return Ok(None);
        };
        let balance = sqlx::query_scalar!(
            r#"UPDATE game.event_state
               SET gold_balance = COALESCE(gold_balance, 0)
                       + GREATEST(0, LEAST(COALESCE((data ->> 'tax_pending')::int8, 0),
                           $5::int8 - COALESCE(gold_balance, 0))),
                   data = (data - 'tax_pending') || jsonb_build_object('tax_assigned_week', $4::int8),
                   updated_at = TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond'
               WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3
                 AND COALESCE((data ->> 'tax_assigned_week')::int8, -1) < $4::int8
               RETURNING gold_balance AS "balance!""#,
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
            week_start,
            cap.map_or(i64::MAX, |cap| cap.0),
            at.as_microsecond(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(balance) = balance else {
            // Dropped: rolled back, the week was assigned already.
            return Ok(None);
        };
        let moved = balance
            .checked_sub(before.balance)
            .ok_or(DbError::StoredValue("castle tax balance"))?;
        if let Some(owner) = before.owner_clan_id
            && moved > 0
        {
            castle_tax_history::record(
                &mut tx,
                key,
                CastleTaxEntryKind::Collection,
                ClanId(owner),
                None,
                Gold(moved),
                at,
            )
            .await?;
        }
        tx.commit().await.map_err(DbError::commit)?;
        Ok(Some(Gold(balance)))
    }

    /// Gives the castle another owner: `true` when this call did it, `false` when the castle does not have
    /// the owner `change.from` (nothing is written then). The balance stays with the castle and goes to the new
    /// owner (the user's rule K299 (2)).
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn change_owner(
        &self,
        key: EventStateKey,
        change: &OwnerChange,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let done = sqlx::query!(
            "UPDATE game.event_state
             SET owner_clan_id = $5, owner_alliance_id = $6,
                 updated_at = TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond'
             WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3
               AND owner_clan_id IS NOT DISTINCT FROM $4",
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
            change.from.map(|clan| clan.0),
            change.to.map(|clan| clan.0),
            change.alliance,
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }
}

/// What a running event without rooms keeps over a restart (`event_state.data.run_memory`): the stage and the
/// numbers its script set. JSON of our own; the row's other columns belong to the event's module.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunMemory {
    /// The stage it is in.
    pub stage: Option<i16>,
    /// The script's numbers by name.
    pub values: BTreeMap<String, i64>,
}

impl EventStateRepo {
    /// Keeps `memory` of the occurrence `run`; the memory of an older occurrence goes.
    ///
    /// # Errors
    /// [`DbError`]; writing it again is safe.
    pub async fn keep_run_memory(
        &self,
        key: EventStateKey,
        run: EventRunId,
        state: i16,
        memory: &RunMemory,
        at: Timestamp,
    ) -> Result<(), DbError> {
        let (names, values): (Vec<String>, Vec<i64>) = memory
            .values
            .iter()
            .map(|(name, value)| (name.clone(), *value))
            .unzip();
        sqlx::query!(
            "INSERT INTO game.event_state (event_id, zone_id, channel_number, state, data, updated_at)
             VALUES ($1, $2::int4, $3, $4,
                     jsonb_build_object('run_memory', jsonb_build_object(
                         'run', $5::int8, 'stage', $6::int2, 'values', COALESCE(
                             (SELECT jsonb_object_agg(kept.name, kept.value)
                              FROM unnest($7::text[], $8::int8[]) AS kept(name, value)),
                             '{}'::jsonb))),
                     TIMESTAMPTZ 'epoch' + $9::int8 * INTERVAL '1 microsecond')
             ON CONFLICT (event_id, zone_id, channel_number) DO UPDATE
             SET data = event_state.data || EXCLUDED.data, updated_at = EXCLUDED.updated_at",
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
            state,
            run.0,
            memory.stage,
            &names[..],
            &values[..],
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// What the occurrence `run` kept; empty when it kept nothing or the row belongs to another one.
    ///
    /// # Errors
    /// [`DbError`], also for a memory whose numbers this server cannot read.
    pub async fn run_memory(
        &self,
        key: EventStateKey,
        run: EventRunId,
    ) -> Result<RunMemory, DbError> {
        let stage = sqlx::query_scalar!(
            r#"SELECT (data -> 'run_memory' ->> 'stage')::int2 AS "stage?" FROM game.event_state
               WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3
                 AND (data -> 'run_memory' ->> 'run')::int8 = $4"#,
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
            run.0,
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(stage) = stage else {
            return Ok(RunMemory::default());
        };
        let values = sqlx::query!(
            r#"SELECT kept.key AS "name!", kept.value::int8 AS "value!"
               FROM game.event_state, jsonb_each_text(data -> 'run_memory' -> 'values') AS kept
               WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3"#,
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(RunMemory {
            stage,
            values: values
                .into_iter()
                .map(|row| (row.name, row.value))
                .collect(),
        })
    }
}

/// Takes `gold` from the balance for the clan `owner`, inside the item transaction `tx` that gives it to
/// the leader, and returns what is left. `None` = the clan does not own the castle, the balance is smaller,
/// or `gold` is not above 0: nothing is taken, and the caller refuses the whole transaction.
///
/// # Errors
/// [`DbError`]; the caller's transaction is then rolled back.
pub async fn withdraw_tax(
    tx: &mut PgConnection,
    key: EventStateKey,
    owner: ClanId,
    gold: Gold,
    at: Timestamp,
) -> Result<Option<Gold>, DbError> {
    let left = sqlx::query_scalar!(
        r#"UPDATE game.event_state
           SET gold_balance = gold_balance - $5::int8,
               updated_at = TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond'
           WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3 AND owner_clan_id = $4
             AND $5::int8 > 0 AND gold_balance >= $5::int8
           RETURNING gold_balance AS "balance!""#,
        key.event.0,
        key.zone.map(|zone| zone.0),
        key.channel_number,
        owner.0,
        gold.0,
        at.as_microsecond(),
    )
    .fetch_optional(tx)
    .await?;
    Ok(left.map(Gold))
}

impl EventStateRepo {
    /// The castle tax window's withdrawal (P11-104): takes `gold` from the balance for the clan `owner`
    /// ([`withdraw_tax`]) and puts it into the My Orders box of `to`, the leader ([`ClaimReason::CastleTax`]), both or
    /// neither, with its entry in the castle's tax history (K418 (1)); the balance after it. `None` = the clan does not own the castle, the balance is smaller, or `gold` is
    /// not above 0: nothing is written. Who leads the clan is the caller's to judge.
    ///
    /// # Errors
    /// [`DbError`]; [`DbError::CommitUnknown`] when the commit's outcome is not known (never called again then).
    pub async fn withdraw_tax_to_box(
        &self,
        key: EventStateKey,
        owner: ClanId,
        to: CharacterId,
        gold: Gold,
        at: Timestamp,
    ) -> Result<Option<Gold>, DbError> {
        let mut tx = self.pool.begin().await?;
        let Some(left) = withdraw_tax(&mut tx, key, owner, gold, at).await? else {
            // Dropped: rolled back, nothing was taken.
            return Ok(None);
        };
        // K418 (1): the castle's tax history keeps who took how much, with the gold's own transaction.
        castle_tax_history::record(
            &mut tx,
            key,
            CastleTaxEntryKind::Withdrawal,
            owner,
            Some(to),
            gold,
            at,
        )
        .await?;
        insert_claim(&mut tx, to, ClaimReason::CastleTax, gold.0, 0, None, at)
            .await
            .map_err(|error| match error {
                SocialRepoError::Db(error) | SocialRepoError::OutcomeUnknown(error) => error,
                SocialRepoError::Conflict(_)
                | SocialRepoError::NameTaken
                | SocialRepoError::SerialTaken(_) => DbError::StoredValue("castle tax claim"),
            })?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(Some(left))
    }
}
