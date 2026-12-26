//! What a dungeon entry costs (`game.account_dungeon_entry`, `docs/data/tables/account_dungeon_entry.md`;
//! Phase 7 Task 10): the real [`ChargeBook`].
//!
//! - **A counted entry** ([`EntryCharge::Count`]) belongs to the account (K229 (1)) and to a dungeon day,
//!   which begins at 12:00 in Turkey (K226 (1)). Taking it is one conditional write, so two characters of an
//!   account, two sessions or two servers never use one entry twice: whoever comes second waits at the row
//!   and finds the count of the first.
//! - **A key** ([`EntryCharge::Item`]) lies in the bag, which only the player's item transaction changes.
//!   So this book never takes one: that transaction carries the whole entry
//!   ([`super::item::RewardWrite::EnterRoom`]).
//!
//! **Given back** once, by the transaction that deletes the room record: the count goes down while the row
//! still belongs to the charged day, the key waits in `game.pending_reward`.
//!
//! The rules are those of `ro_game`'s `EntryCount`, which answers the player; this write is the guard.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId, ItemId, ZoneId};
use sqlx::{PgConnection, PgPool};

use super::event_room::{ChargeBook, ChargedEntry, EntryCharge};
use super::pending_reward::{self, RewardContent, RewardItem, RewardLineRow, RewardSource};
use crate::DbError;

/// The prices of the dungeons, as the content sets them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DungeonPrices {
    /// Entries a day, per dungeon. A dungeon that is not in it has no counted entry.
    pub daily_limits: BTreeMap<ZoneId, i32>,
    /// The duration a new key has, per key: a key that comes back is a new one.
    pub key_durations: BTreeMap<ItemId, i32>,
    /// Entries renew only for an account with a premium (official, a setting).
    pub renewal_needs_premium: bool,
}

/// The [`ChargeBook`] of the dungeons.
#[derive(Debug, Clone, Default)]
pub struct DungeonCharges(Arc<DungeonPrices>);

/// The entries an account has used in a dungeon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsedEntries {
    /// The account.
    pub account: AccountId,
    /// The dungeon day of the last one.
    pub day: i32,
    /// How many on that day.
    pub count: i32,
}

impl DungeonCharges {
    /// The book with `prices`.
    pub fn new(prices: DungeonPrices) -> Self {
        Self(Arc::new(prices))
    }

    async fn count(
        &self,
        tx: &mut PgConnection,
        entry: &ChargedEntry,
        day: i32,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let Some(limit) = self.0.daily_limits.get(&entry.zone).filter(|l| **l > 0) else {
            return Ok(false);
        };
        let renews = !self.0.renewal_needs_premium
            || sqlx::query_scalar!(
                r#"SELECT EXISTS (
                       SELECT 1 FROM game.account_premium
                       WHERE account_id = $1
                         AND expires_at > TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond'
                   ) AS "holds!""#,
                entry.account.0,
                at.as_microsecond(),
            )
            .fetch_one(&mut *tx)
            .await?;
        // One write: the row, or the key of a row another transaction inserts, is locked before the count
        // is compared.
        let done = sqlx::query!(
            "INSERT INTO game.account_dungeon_entry AS e
                 (account_id, zone_id, counted_day, entry_count, updated_at)
             VALUES ($1, $2, $3, 1, TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond')
             ON CONFLICT (account_id, zone_id) DO UPDATE
             SET entry_count = CASE WHEN $5::bool AND e.counted_day < excluded.counted_day
                                    THEN 1 ELSE e.entry_count + 1 END,
                 counted_day = GREATEST(e.counted_day, excluded.counted_day),
                 updated_at = GREATEST(e.updated_at, excluded.updated_at)
             WHERE ($5::bool AND e.counted_day < excluded.counted_day) OR e.entry_count < $4::int4",
            entry.account.0,
            entry.zone.0,
            day,
            *limit,
            renews,
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// The key comes back as a waiting item. The deleted room record makes this happen once; the line
    /// number keeps a second unused key of the same room beside the first.
    async fn return_key(
        &self,
        tx: &mut PgConnection,
        entry: &ChargedEntry,
        item: ItemId,
        count: i32,
    ) -> Result<(), DbError> {
        let next = sqlx::query!(
            r#"SELECT (coalesce(max(line_number), 0) + 1)::int2 AS "line!",
                      (extract(epoch FROM now()) * 1000000)::int8 AS "now_us!"
               FROM game.pending_reward
               WHERE character_id = $1 AND source_kind = $2 AND source_id = $3"#,
            entry.character.0,
            RewardSource::EntryKey.as_str(),
            entry.run.0,
        )
        .fetch_one(&mut *tx)
        .await?;
        let at = super::timestamp("now", next.now_us)?;
        let line = RewardLineRow {
            number: next.line,
            content: RewardContent::Item(RewardItem {
                item,
                count,
                duration: self.0.key_durations.get(&item).copied().unwrap_or(0),
                // Only a plain key is taken at the door (`ro_game`, `plan_key`), so a plain one returns.
                remaining_rental_time: 0,
                expiration_time: 0,
                flag: 0,
            }),
        };
        let parked = pending_reward::park(
            &mut *tx,
            entry.character,
            RewardSource::EntryKey,
            entry.run.0,
            &[line],
            at,
        )
        .await?;
        if !parked {
            tracing::warn!(
                character_id = entry.character.0,
                event_room_run_id = entry.run.0,
                item_id = item.0,
                "the key of an unused entry was not given back: the character is deleted"
            );
        }
        Ok(())
    }
}

impl ChargeBook for DungeonCharges {
    async fn take(
        &self,
        tx: &mut PgConnection,
        entry: &ChargedEntry,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        match entry.charge {
            EntryCharge::Free => Ok(true),
            EntryCharge::Count { day } => self.count(tx, entry, day, at).await,
            EntryCharge::Item { .. } => Ok(false),
        }
    }

    async fn give_back(&self, tx: &mut PgConnection, entry: &ChargedEntry) -> Result<(), DbError> {
        match entry.charge {
            EntryCharge::Free => Ok(()),
            EntryCharge::Count { day } => {
                // A row of a later day: that entry is history.
                sqlx::query!(
                    "UPDATE game.account_dungeon_entry
                     SET entry_count = entry_count - 1, updated_at = GREATEST(updated_at, now())
                     WHERE account_id = $1 AND zone_id = $2 AND counted_day = $3 AND entry_count > 0",
                    entry.account.0,
                    entry.zone.0,
                    day,
                )
                .execute(&mut *tx)
                .await?;
                Ok(())
            }
            EntryCharge::Item { item, count } => self.return_key(tx, entry, item, count).await,
        }
    }
}

/// Reads the used entries, and gives one back for an operator; taking them is [`DungeonCharges`]'s alone.
#[derive(Debug, Clone)]
pub struct DungeonEntryRepo {
    pool: PgPool,
}

impl DungeonEntryRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The entries `accounts` used in `zone`, by account; an account that never entered is not in the
    /// answer.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn used(
        &self,
        accounts: &[AccountId],
        zone: ZoneId,
    ) -> Result<Vec<UsedEntries>, DbError> {
        let accounts: Vec<i64> = accounts.iter().map(|account| account.0).collect();
        let rows = sqlx::query!(
            "SELECT account_id, counted_day, entry_count FROM game.account_dungeon_entry
             WHERE account_id = ANY($1::int8[]) AND zone_id = $2 ORDER BY account_id",
            &accounts[..],
            zone.0,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| UsedEntries {
                account: AccountId(row.account_id),
                day: row.counted_day,
                count: row.entry_count,
            })
            .collect())
    }

    /// Gives one used entry of the character's account in `zone` back, by hand; how many it has used now.
    /// `None` = it has used none there, or the character does not exist.
    ///
    /// The last counted day stays: an account whose entries do not renew (no premium) gets its entry too.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn give_one(
        &self,
        character: CharacterId,
        zone: ZoneId,
    ) -> Result<Option<i32>, DbError> {
        Ok(sqlx::query_scalar!(
            "UPDATE game.account_dungeon_entry AS e
             SET entry_count = e.entry_count - 1, updated_at = GREATEST(e.updated_at, now())
             FROM game.character AS c
             WHERE c.character_id = $1 AND c.deleted_at IS NULL AND e.account_id = c.account_id
               AND e.zone_id = $2 AND e.entry_count > 0
             RETURNING e.entry_count",
            character.0,
            zone.0,
        )
        .fetch_optional(&self.pool)
        .await?)
    }
}
