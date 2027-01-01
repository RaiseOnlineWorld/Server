//! The kingdoms of the kings (`game.kingdom_treasury`, `game.king_event`; `docs/data/tables/kingdom_treasury.md`,
//! `king_event.md`; WP-2.2, K412 (5)) and the times of the nation changes the election and the season ask for
//! (`game.account.nation_changed_at`, `game.clan.nation_changed_at`).
//!
//! **One row a reign.** The count that closes an election writes its reign's treasury in its own transaction
//! ([`open_reign`]), full ([`TREASURY_AFTER_ELECTION`]) and without a tax: a new reign never inherits the gold of the
//! last one. The newest row of a nation is its kingdom.
//!
//! **Never below 0.** Every movement of gold is one statement with its condition; one that would leave less than 0
//! changes nothing and answers `None`.

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::{PgConnection, PgPool};

use super::market::{ClaimReason, insert_claim};
use super::social::SocialRepoError;
use super::timestamp;
use crate::DbError;

/// The treasury at the start of every reign: 20 Golden Bars = 2,000,000,000 gold (official "20 GB", F 19669 note 2;
/// the unit K411 (11)).
pub const TREASURY_AFTER_ELECTION: i64 = 2_000_000_000;

/// A kingdom as stored: the newest reign of a nation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredKingdom {
    /// The election whose count began the reign.
    pub election: i64,
    /// Catalog enum `Nation`.
    pub nation: i32,
    /// The tax, 0 to 3 percent.
    pub tax_percent: i16,
    /// The treasury.
    pub gold: i64,
}

/// An event a king started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredKingEvent {
    /// 1 experience, 2 gold, 3 battle points, 4 gathering experience, 5 crafting experience.
    pub kind: i16,
    /// How much more.
    pub value: i32,
    /// The gold the treasury paid.
    pub price: i64,
    /// When it began.
    pub starts_at: Timestamp,
    /// When it ends.
    pub ends_at: Timestamp,
}

/// Writes the treasury of the reign that the count of `election` begins, in the count's transaction.
///
/// # Errors
/// [`DbError`].
pub(super) async fn open_reign(
    tx: &mut PgConnection,
    election: i64,
    nation: i32,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO game.kingdom_treasury (king_election_id, nation, tax_percent, gold, updated_at) VALUES ($1, $2, 0, $3, TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond') ON CONFLICT (king_election_id) DO NOTHING",
        election,
        nation,
        TREASURY_AFTER_ELECTION,
        at.as_microsecond(),
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// Writes that the nation of `account` changed at `at`, in the change's transaction. `at` is the change's time on the
/// injected clock, which the readers of the stamp compare it with (R-ARCH-8, review r2-persistence-5).
///
/// # Errors
/// [`DbError`].
pub(super) async fn account_nation_changed(
    tx: &mut PgConnection,
    account: i64,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE game.account SET nation_changed_at = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond' WHERE account_id = $1",
        account,
        at.as_microsecond(),
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// Writes that `clan` moved to the other nation at `at` (the change's time on the injected clock, as
/// [`account_nation_changed`]), in the change's transaction.
///
/// # Errors
/// [`DbError`].
pub(super) async fn clan_nation_changed(
    tx: &mut PgConnection,
    clan: i32,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE game.clan SET nation_changed_at = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond' WHERE clan_id = $1",
        clan,
        at.as_microsecond(),
    )
    .execute(tx)
    .await?;
    Ok(())
}

/// The kingdoms and the nation changes.
#[derive(Debug, Clone)]
pub struct KingdomRepo {
    pool: PgPool,
}

impl KingdomRepo {
    /// The repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The kingdom of each nation that had a reign.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn kingdoms(&self) -> Result<Vec<StoredKingdom>, DbError> {
        let rows = sqlx::query!(
            "SELECT DISTINCT ON (nation) king_election_id, nation, tax_percent, gold FROM game.kingdom_treasury ORDER BY nation, king_election_id DESC"
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| StoredKingdom {
                election: row.king_election_id,
                nation: row.nation,
                tax_percent: row.tax_percent,
                gold: row.gold,
            })
            .collect())
    }

    /// The events of the reign of `election` that have not ended at `now`, the oldest first.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn events(
        &self,
        election: i64,
        now: Timestamp,
    ) -> Result<Vec<StoredKingEvent>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT kind, value, price, (extract(epoch FROM starts_at) * 1000000)::int8 AS "starts!", (extract(epoch FROM ends_at) * 1000000)::int8 AS "ends!" FROM game.king_event WHERE king_election_id = $1 AND ends_at > TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond' ORDER BY starts_at"#,
            election,
            now.as_microsecond(),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(StoredKingEvent {
                    kind: row.kind,
                    value: row.value,
                    price: row.price,
                    starts_at: timestamp("king_event.starts_at", row.starts)?,
                    ends_at: timestamp("king_event.ends_at", row.ends)?,
                })
            })
            .collect()
    }

    /// The events of every reign of `nation` that have not ended at `now`, the oldest first: a king's event still
    /// running when a new reign begins runs to its end (K424 (2)).
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn running_events(
        &self,
        nation: i32,
        now: Timestamp,
    ) -> Result<Vec<StoredKingEvent>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT e.kind, e.value, e.price, (extract(epoch FROM e.starts_at) * 1000000)::int8 AS "starts!", (extract(epoch FROM e.ends_at) * 1000000)::int8 AS "ends!" FROM game.king_event e JOIN game.kingdom_treasury t ON t.king_election_id = e.king_election_id WHERE t.nation = $1 AND e.ends_at > TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond' ORDER BY e.starts_at"#,
            nation,
            now.as_microsecond(),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(StoredKingEvent {
                    kind: row.kind,
                    value: row.value,
                    price: row.price,
                    starts_at: timestamp("king_event.starts_at", row.starts)?,
                    ends_at: timestamp("king_event.ends_at", row.ends)?,
                })
            })
            .collect()
    }

    /// Sets the tax of the reign of `election`; `false` = it has no treasury.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn set_tax(
        &self,
        election: i64,
        percent: i16,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let done = sqlx::query!(
            "UPDATE game.kingdom_treasury SET tax_percent = $2, updated_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond' WHERE king_election_id = $1",
            election,
            percent,
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Adds `delta` (taxes collected) to the treasury of `election`; the treasury after it, `None` = no treasury, or
    /// it would fall below 0.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn add_gold(
        &self,
        election: i64,
        delta: i64,
        at: Timestamp,
    ) -> Result<Option<i64>, DbError> {
        let mut tx = self.pool.begin().await?;
        let after = move_gold(&mut tx, election, delta, at).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(after)
    }

    /// The treasury of `election` pays `event`'s price and the event is written, both or neither; the treasury after
    /// it, `None` = it holds too little.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn start_event(
        &self,
        election: i64,
        event: &StoredKingEvent,
        at: Timestamp,
    ) -> Result<Option<i64>, DbError> {
        let mut tx = self.pool.begin().await?;
        let price = event
            .price
            .checked_neg()
            .ok_or(DbError::StoredValue("king_event.price"))?;
        let Some(after) = move_gold(&mut tx, election, price, at).await? else {
            return Ok(None);
        };
        sqlx::query!(
            "INSERT INTO game.king_event (king_election_id, kind, value, price, starts_at, ends_at) VALUES ($1, $2, $3, $4, TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond', TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond')",
            election,
            event.kind,
            event.value,
            event.price,
            event.starts_at.as_microsecond(),
            event.ends_at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(Some(after))
    }

    /// The treasury of `election` sends `gold` to `to`: it waits in the character's My Orders box
    /// ([`ClaimReason::KingdomGift`]), both or neither; the treasury after it, `None` = it holds too little.
    ///
    /// # Errors
    /// [`SocialRepoError`].
    pub async fn send_gold(
        &self,
        election: i64,
        to: CharacterId,
        gold: i64,
        at: Timestamp,
    ) -> Result<Option<i64>, SocialRepoError> {
        let mut tx = self.pool.begin().await?;
        let taken = gold
            .checked_neg()
            .ok_or(DbError::StoredValue("kingdom gift"))?;
        let Some(after) = move_gold(&mut tx, election, taken, at).await? else {
            return Ok(None);
        };
        insert_claim(&mut tx, to, ClaimReason::KingdomGift, gold, 0, None, at).await?;
        tx.commit()
            .await
            .map_err(|error| SocialRepoError::OutcomeUnknown(DbError::commit(error)))?;
        Ok(Some(after))
    }

    /// When the nation of `account` last changed; `None` = never, or before the column existed.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn account_changed_at(&self, account: i64) -> Result<Option<Timestamp>, DbError> {
        let micros = sqlx::query_scalar!(
            "SELECT (extract(epoch FROM nation_changed_at) * 1000000)::int8 AS changed FROM game.account WHERE account_id = $1",
            account
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        micros
            .map(|micros| timestamp("account.nation_changed_at", micros))
            .transpose()
    }

    /// When `clan` last moved to the other nation; `None` = never, or before the column existed.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn clan_changed_at(&self, clan: i32) -> Result<Option<Timestamp>, DbError> {
        let micros = sqlx::query_scalar!(
            "SELECT (extract(epoch FROM nation_changed_at) * 1000000)::int8 AS changed FROM game.clan WHERE clan_id = $1",
            clan
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        micros
            .map(|micros| timestamp("clan.nation_changed_at", micros))
            .transpose()
    }
}

/// Moves `delta` into the treasury of `election`; `None` = no treasury, or it would fall below 0.
async fn move_gold(
    tx: &mut PgConnection,
    election: i64,
    delta: i64,
    at: Timestamp,
) -> Result<Option<i64>, DbError> {
    let after = sqlx::query_scalar!(
        "UPDATE game.kingdom_treasury SET gold = gold + $2, updated_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond' WHERE king_election_id = $1 AND gold + $2 >= 0 RETURNING gold",
        election,
        delta,
        at.as_microsecond(),
    )
    .fetch_optional(tx)
    .await?;
    Ok(after)
}
