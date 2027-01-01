//! The New Year pool of broken items (K412 (3), `game.event_broken_item`, `docs/data/tables/event_broken_item.md`):
//! official (patch 17.0.0, F 31188 the 2027 text, K411 (23)): during the New Year event a Common, Rare, Epic or
//! Unique item that breaks in an upgrade attempt to +7 or higher goes into a server-wide pool as its +1 form, and the
//! Christmas present box gives one of the pool's items with 10 %.
//!
//! **Writes** ride the item transaction ([`super::item::ItemTxnRecord::broken_pool`]): [`BrokenPoolWrite::Pool`]
//! inserts the row in the database transaction of the failed upgrade, [`BrokenPoolWrite::Draw`] marks one row drawn
//! in the database transaction of the box that gives its item. The mark is a conditional update (`drawn_at IS
//! NULL`); when it changes no row the whole transaction is refused with [`POOL_ITEM_TAKEN`], so a pooled item is
//! drawn once even when two boxes race (spec 11.4).
//!
//! **Reads** happen only when a box draws from the pool ([`BrokenItemPool::oldest_undrawn`], K171): the oldest
//! undrawn item of the occurrence's pool (guessed: the draw order is not published).

use std::future::Future;

use jiff::Timestamp;
use ro_util::CharacterId;

use super::event_run::EventRunId;
use super::item::ItemRepoError;
use crate::DbError;

/// The conflict of a draw of a pooled item that another box drew already.
pub const POOL_ITEM_TAKEN: &str = "the pooled item was drawn already";

/// An item a failed upgrade broke, as it goes into the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrokenItem {
    /// The occurrence of the New Year event whose pool takes it.
    pub run: EventRunId,
    /// The item that broke in an attempt to +7 or higher, as it was before the attempt.
    pub broken_item_id: i32,
    /// Its +1 form: the item a draw gives.
    pub pool_item_id: i32,
}

/// What an item transaction writes of the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokenPoolWrite {
    /// Puts the item into the pool, broken by the transaction's character at the transaction's time.
    Pool(BrokenItem),
    /// Marks the pooled item `id` drawn by the transaction's character at the transaction's time: refused with
    /// [`POOL_ITEM_TAKEN`] unless it is still in the pool.
    Draw {
        /// `event_broken_item_id`.
        id: i64,
    },
}

/// An undrawn item of the pool, as a box reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PooledItem {
    /// `event_broken_item_id`: what a draw marks.
    pub id: i64,
    /// The item a draw gives.
    pub pool_item_id: i32,
}

/// A row of the pool as the memory repository keeps it (`MemCharacterRepo::broken_items`, test support).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolRow {
    /// `event_broken_item_id`, from 1 in the order the rows were written.
    pub id: i64,
    /// The character whose upgrade broke the item.
    pub character: CharacterId,
    /// The item and its pool.
    pub item: BrokenItem,
    /// When it broke.
    pub broken_at: Timestamp,
    /// When and by whom it was drawn; `None` while it is in the pool.
    pub drawn: Option<(Timestamp, CharacterId)>,
}

/// Reads the pool.
pub trait BrokenItemPool: Send + Sync {
    /// The oldest undrawn item of the pool of `run` (by the time it broke, then by its number); `None` for an empty
    /// pool.
    fn oldest_undrawn(
        &self,
        run: EventRunId,
    ) -> impl Future<Output = Result<Option<PooledItem>, DbError>> + Send;
}

/// Writes `write` for `character` in the transaction `tx`, at `now`.
pub(super) async fn write(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    write: &BrokenPoolWrite,
    now: Timestamp,
) -> Result<(), ItemRepoError> {
    match *write {
        BrokenPoolWrite::Pool(item) => {
            sqlx::query!(
                "INSERT INTO game.event_broken_item
                     (event_run_id, character_id, broken_item_id, pool_item_id, broken_at)
                 VALUES ($1, $2, $3, $4, TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond')",
                item.run.0,
                character.0,
                item.broken_item_id,
                item.pool_item_id,
                now.as_microsecond(),
            )
            .execute(&mut *tx)
            .await?;
            Ok(())
        }
        BrokenPoolWrite::Draw { id } => {
            let done = sqlx::query!(
                "UPDATE game.event_broken_item
                 SET drawn_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond',
                     drawn_by_character_id = $2
                 WHERE event_broken_item_id = $1 AND drawn_at IS NULL",
                id,
                character.0,
                now.as_microsecond(),
            )
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 1 {
                Ok(())
            } else {
                Err(ItemRepoError::Conflict(POOL_ITEM_TAKEN))
            }
        }
    }
}

/// [`BrokenItemPool::oldest_undrawn`] in Postgres (the partial index `event_broken_item_event_run_id_undrawn_idx`).
pub(super) async fn oldest_undrawn(
    pool: &sqlx::PgPool,
    run: EventRunId,
) -> Result<Option<PooledItem>, DbError> {
    let row = sqlx::query!(
        "SELECT event_broken_item_id, pool_item_id FROM game.event_broken_item
         WHERE event_run_id = $1 AND drawn_at IS NULL
         ORDER BY broken_at, event_broken_item_id
         LIMIT 1",
        run.0,
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| PooledItem {
        id: row.event_broken_item_id,
        pool_item_id: row.pool_item_id,
    }))
}
