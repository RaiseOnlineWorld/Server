//! The scores of the weekly hunting race (`game.hunting_race_score`; `docs/data/tables/hunting_race_score.md`; Phase 7
//! Task 31). Written together once a minute, never per kill (K171).

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use super::event_reward::{EventPayment, pay_occurrence};
use super::event_run::EventRunId;
use crate::DbError;

/// The score of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HuntScoreRow {
    /// The player.
    pub character: CharacterId,
    /// Its points, above 0.
    pub points: i64,
    /// When the last of them came.
    pub reached_at: Timestamp,
}

/// The scores in Postgres.
#[derive(Debug, Clone)]
pub struct HuntingRaceRepo {
    pool: PgPool,
}

impl HuntingRaceRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every score of a race.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn scores(&self, run: EventRunId) -> Result<Vec<HuntScoreRow>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT character_id, points,
                      (extract(epoch FROM reached_at) * 1000000)::int8 AS "reached_us!"
               FROM game.hunting_race_score WHERE event_run_id = $1 ORDER BY character_id"#,
            run.0,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(HuntScoreRow {
                    character: CharacterId(row.character_id),
                    points: row.points,
                    reached_at: super::timestamp("reached_at", row.reached_us)?,
                })
            })
            .collect()
    }

    /// Writes `scores` in one statement. A score only rises: an older write that comes late changes nothing.
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe.
    pub async fn write(&self, run: EventRunId, scores: &[HuntScoreRow]) -> Result<(), DbError> {
        let characters: Vec<i64> = scores.iter().map(|score| score.character.0).collect();
        let points: Vec<i64> = scores.iter().map(|score| score.points).collect();
        let times: Vec<i64> = scores
            .iter()
            .map(|score| score.reached_at.as_microsecond())
            .collect();
        sqlx::query!(
            "INSERT INTO game.hunting_race_score AS s (event_run_id, character_id, points, reached_at)
             SELECT $1::int8, n.character_id, n.points,
                    TIMESTAMPTZ 'epoch' + n.reached_us * INTERVAL '1 microsecond'
             FROM unnest($2::int8[], $3::int8[], $4::int8[]) AS n(character_id, points, reached_us)
             ON CONFLICT (event_run_id, character_id) DO UPDATE
             SET points = excluded.points, reached_at = excluded.reached_at
             WHERE s.points < excluded.points",
            run.0,
            &characters,
            &points,
            &times,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Pays the prizes of a race ([`super::event_reward::EventRewardRepo::pay`]): once, whoever calls it again.
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe.
    pub async fn pay(
        &self,
        run: EventRunId,
        payments: &[EventPayment],
        at: Timestamp,
    ) -> Result<Vec<CharacterId>, DbError> {
        pay_occurrence(&self.pool, run, payments, at).await
    }
}
