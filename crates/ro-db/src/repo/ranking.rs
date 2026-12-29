//! The seasons of the battle points and what the board of the rankings starts from (`game.ranking_period`,
//! `game.ranking_result`, the battle points of `game.character`; Phase 7 Task 25).
//!
//! **The end of a season is one transaction** ([`RankingRepo::close_season`]): the season is closed, its places
//! are written, the next one opens and the points of the month are 0. It happens once: a second call finds the
//! season closed and changes nothing. A save that was queued before it carries the old season and leaves the
//! points of the month alone ([`super::CharacterProgress::loyalty_period`]).
//!
//! **The rank rewards of a season** are parked in the same transaction (P9-480): `game.pending_reward` rows with
//! the source `ranking` and the number of the closed season. A season closes once, so they are written once; the
//! key of the lines refuses a second writer all the same.

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use super::pending_reward::{self, RewardLineRow, RewardSource};
use crate::DbError;

/// The open season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredSeason {
    /// `ranking_period_id`.
    pub id: i64,
    /// Its end; `None` = an operator ends it.
    pub ends_at: Option<Timestamp>,
}

/// The battle points of a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredScore {
    /// The character.
    pub character: CharacterId,
    /// `Nation`.
    pub nation: i32,
    /// `loyalty`.
    pub overall: i64,
    /// `loyalty_monthly`, of the open season; 0 when the row belongs to an earlier one.
    pub season: i64,
}

/// A place at the end of a season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeasonPlace {
    /// `Nation`, 1 or 2.
    pub nation: i32,
    /// From 1.
    pub place: i32,
    /// Who.
    pub character: CharacterId,
    /// With how many points.
    pub points: i64,
}

/// What a place of a season gets: the lines of its rank rewards (P9-480).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonPrize {
    /// Who.
    pub character: CharacterId,
    /// The lines, numbered from 1.
    pub lines: Vec<RewardLineRow>,
}

/// The rankings in Postgres.
#[derive(Debug, Clone)]
pub struct RankingRepo {
    pool: PgPool,
}

impl RankingRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The open season. The first call of a database opens one from `now`; points of the month without a
    /// season belong to the open one. An open season without an end takes `ends_at`, one with an end keeps it.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn open_season(
        &self,
        now: Timestamp,
        ends_at: Option<Timestamp>,
    ) -> Result<StoredSeason, DbError> {
        let ends = ends_at.map(Timestamp::as_microsecond);
        let mut tx = self.pool.begin().await?;
        sqlx::query!(
            "INSERT INTO game.ranking_period (started_at)
             SELECT TIMESTAMPTZ 'epoch' + $1::int8 * INTERVAL '1 microsecond'
             WHERE NOT EXISTS (SELECT FROM game.ranking_period WHERE closed_at IS NULL)",
            now.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        let row = sqlx::query!(
            r#"UPDATE game.ranking_period
               SET ends_at = COALESCE(ends_at, TIMESTAMPTZ 'epoch' + $1::int8 * INTERVAL '1 microsecond')
               WHERE closed_at IS NULL
               RETURNING ranking_period_id,
                         (extract(epoch FROM ends_at) * 1000000)::bigint AS ends_micros"#,
            ends,
        )
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE game.character SET loyalty_period_id = $1
             WHERE loyalty_period_id IS NULL AND loyalty_monthly > 0",
            row.ranking_period_id,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(StoredSeason {
            id: row.ranking_period_id,
            ends_at: row
                .ends_micros
                .map(|at| {
                    Timestamp::from_microsecond(at)
                        .map_err(|_| DbError::StoredValue("ranking_period.ends_at"))
                })
                .transpose()?,
        })
    }

    /// The battle points of every living character that has any, for the board of the season `open`.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn scores(&self, open: i64) -> Result<Vec<StoredScore>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT character_id, nation, loyalty,
                      CASE WHEN loyalty_period_id = $1 THEN loyalty_monthly ELSE 0 END AS "season!"
               FROM game.character
               WHERE deleted_at IS NULL AND (loyalty > 0 OR loyalty_monthly > 0)"#,
            open,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| StoredScore {
                character: CharacterId(row.character_id),
                nation: row.nation,
                overall: row.loyalty,
                season: row.season,
            })
            .collect())
    }

    /// Ends the season `id` at `at` with the places `places`, parks the rank rewards `prizes` and opens the next
    /// one, which ends at `ends_at`. `None` = it was closed before and nothing changed, no reward included.
    ///
    /// # Errors
    /// [`DbError`]; after an unknown commit a second call answers `None` when the first one held.
    pub async fn close_season(
        &self,
        id: i64,
        places: &[SeasonPlace],
        prizes: &[SeasonPrize],
        at: Timestamp,
        ends_at: Option<Timestamp>,
    ) -> Result<Option<StoredSeason>, DbError> {
        let mut tx = self.pool.begin().await?;
        let closed = sqlx::query!(
            "UPDATE game.ranking_period
             SET closed_at = GREATEST(started_at, TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond')
             WHERE ranking_period_id = $1 AND closed_at IS NULL",
            id,
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        if closed.rows_affected() == 0 {
            return Ok(None);
        }
        let nations: Vec<i32> = places.iter().map(|place| place.nation).collect();
        let numbers: Vec<i32> = places.iter().map(|place| place.place).collect();
        let characters: Vec<i64> = places.iter().map(|place| place.character.0).collect();
        let points: Vec<i64> = places.iter().map(|place| place.points).collect();
        sqlx::query!(
            "INSERT INTO game.ranking_result (ranking_period_id, nation, placement, character_id, battle_points)
             SELECT $1::int8, p.nation, p.placement, p.character_id, p.points
             FROM unnest($2::int4[], $3::int4[], $4::int8[], $5::int8[])
                  AS p(nation, placement, character_id, points)",
            id,
            &nations,
            &numbers,
            &characters,
            &points,
        )
        .execute(&mut *tx)
        .await?;
        for prize in prizes {
            // `false`: the character was deleted; its place stands without a reward.
            pending_reward::park(
                &mut tx,
                prize.character,
                RewardSource::Ranking,
                id,
                &prize.lines,
                at,
            )
            .await?;
        }
        let next = sqlx::query_scalar!(
            "INSERT INTO game.ranking_period (started_at, ends_at)
             VALUES (TIMESTAMPTZ 'epoch' + $1::int8 * INTERVAL '1 microsecond',
                     TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond')
             RETURNING ranking_period_id",
            at.as_microsecond(),
            ends_at.map(Timestamp::as_microsecond),
        )
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE game.character SET loyalty_monthly = 0, loyalty_period_id = $1
             WHERE loyalty_monthly > 0",
            next,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(Some(StoredSeason { id: next, ends_at }))
    }
}
