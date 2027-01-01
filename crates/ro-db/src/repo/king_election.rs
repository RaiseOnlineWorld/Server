//! The elections of the kings (`game.king_election`, `game.king_candidate`, `game.king_vote`;
//! `docs/data/tables/king_election.md`; Phase 7 Task 36).
//!
//! The keys of the tables are the rules: one open election per nation, one candidate per clan, one vote per account.
//! A candidate or a vote takes a share of the election's row while it is open; the end takes the row for itself, so what
//! is under way at the last second is counted or refused, never lost.

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};
use sqlx::{PgConnection, PgPool};

use super::king_title::KingTitleRepo;
use super::timestamp;
use crate::DbError;

/// The times of an election, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredElectionTimes {
    /// `nomination_starts_at`.
    pub nomination_starts_at: Timestamp,
    /// `voting_starts_at`.
    pub voting_starts_at: Timestamp,
    /// `counting_starts_at`.
    pub counting_starts_at: Timestamp,
    /// `reign_starts_at`.
    pub reign_starts_at: Timestamp,
    /// `reign_ends_at`.
    pub reign_ends_at: Timestamp,
}

/// A candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredCandidate {
    /// The candidate.
    pub character: CharacterId,
    /// The clan behind it.
    pub clan: i32,
    /// Who named it.
    pub nominated_by: CharacterId,
    /// When.
    pub at: Timestamp,
    /// `note` (K258 (1)); `None` = none. Never empty: the table refuses that.
    pub note: Option<String>,
}

/// An open election with everything that belongs to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredElection {
    /// Its number.
    pub id: i64,
    /// `Nation`, 1 or 2.
    pub nation: i32,
    /// Its times.
    pub times: StoredElectionTimes,
    /// The candidates, in the order of their nomination.
    pub candidates: Vec<StoredCandidate>,
    /// Each account and the candidate it voted for.
    pub votes: Vec<(AccountId, CharacterId)>,
}

/// A vote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredVote {
    /// The account: it has one vote.
    pub account: AccountId,
    /// The character that votes.
    pub voter: CharacterId,
    /// For whom.
    pub candidate: CharacterId,
    /// When.
    pub at: Timestamp,
}

/// A king of the past.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastKing {
    /// `Nation`.
    pub nation: i32,
    /// Its name now.
    pub name: String,
    /// The planned end of its reign.
    pub until: Timestamp,
}

/// The elections in Postgres.
#[derive(Debug, Clone)]
pub struct KingElectionRepo {
    pool: PgPool,
}

async fn insert(
    tx: &mut PgConnection,
    nation: i32,
    times: &StoredElectionTimes,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO game.king_election
             (nation, nomination_starts_at, voting_starts_at, counting_starts_at, reign_starts_at, reign_ends_at)
         VALUES ($1, TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond',
                     TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond',
                     TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond',
                     TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond',
                     TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond')
         ON CONFLICT DO NOTHING
         RETURNING king_election_id",
        nation,
        times.nomination_starts_at.as_microsecond(),
        times.voting_starts_at.as_microsecond(),
        times.counting_starts_at.as_microsecond(),
        times.reign_starts_at.as_microsecond(),
        times.reign_ends_at.as_microsecond(),
    )
    .fetch_optional(&mut *tx)
    .await
}

impl KingElectionRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// The open elections, at most one per nation, with their candidates and votes.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn open(&self) -> Result<Vec<StoredElection>, DbError> {
        let mut tx = self.pool.begin().await?;
        let rows = sqlx::query!(
            r#"SELECT king_election_id, nation,
                      (extract(epoch FROM nomination_starts_at) * 1000000)::int8 AS "nomination!",
                      (extract(epoch FROM voting_starts_at) * 1000000)::int8 AS "voting!",
                      (extract(epoch FROM counting_starts_at) * 1000000)::int8 AS "counting!",
                      (extract(epoch FROM reign_starts_at) * 1000000)::int8 AS "reign!",
                      (extract(epoch FROM reign_ends_at) * 1000000)::int8 AS "reign_end!"
               FROM game.king_election WHERE closed_at IS NULL ORDER BY nation"#
        )
        .fetch_all(&mut *tx)
        .await?;
        let mut elections = Vec::with_capacity(rows.len());
        for row in rows {
            let candidates = sqlx::query!(
                r#"SELECT character_id, clan_id, nominated_by_character_id, note,
                          (extract(epoch FROM created_at) * 1000000)::int8 AS "at!"
                   FROM game.king_candidate WHERE king_election_id = $1
                   ORDER BY created_at, character_id"#,
                row.king_election_id,
            )
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|c| {
                Ok(StoredCandidate {
                    character: CharacterId(c.character_id),
                    clan: c.clan_id,
                    nominated_by: CharacterId(c.nominated_by_character_id),
                    at: timestamp("king_candidate.created_at", c.at)?,
                    note: c.note,
                })
            })
            .collect::<Result<Vec<_>, DbError>>()?;
            let votes = sqlx::query!(
                "SELECT account_id, candidate_character_id FROM game.king_vote
                 WHERE king_election_id = $1 ORDER BY account_id",
                row.king_election_id,
            )
            .fetch_all(&mut *tx)
            .await?;
            elections.push(StoredElection {
                id: row.king_election_id,
                nation: row.nation,
                times: StoredElectionTimes {
                    nomination_starts_at: timestamp("nomination_starts_at", row.nomination)?,
                    voting_starts_at: timestamp("voting_starts_at", row.voting)?,
                    counting_starts_at: timestamp("counting_starts_at", row.counting)?,
                    reign_starts_at: timestamp("reign_starts_at", row.reign)?,
                    reign_ends_at: timestamp("reign_ends_at", row.reign_end)?,
                },
                candidates,
                votes: votes
                    .into_iter()
                    .map(|v| {
                        (
                            AccountId(v.account_id),
                            CharacterId(v.candidate_character_id),
                        )
                    })
                    .collect(),
            });
        }
        tx.commit().await?;
        Ok(elections)
    }

    /// Opens an election; `None` = the nation has an open one.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn start(
        &self,
        nation: i32,
        times: &StoredElectionTimes,
    ) -> Result<Option<i64>, DbError> {
        let mut conn = self.pool.acquire().await?;
        Ok(insert(&mut conn, nation, times).await?)
    }

    /// Adds a candidate; `false` = the clan or the character stands already, or the nominations are over.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn nominate(&self, election: i64, who: &StoredCandidate) -> Result<bool, DbError> {
        let done = sqlx::query!(
            "INSERT INTO game.king_candidate
                 (king_election_id, character_id, clan_id, nominated_by_character_id, created_at, note)
             SELECT e.king_election_id, $2::int8, $3::int4, $4::int8,
                    TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond', $6::text
             FROM game.king_election e
             WHERE e.king_election_id = $1 AND e.closed_at IS NULL
               AND TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond' < e.voting_starts_at
             FOR SHARE
             ON CONFLICT DO NOTHING",
            election,
            who.character.0,
            who.clan,
            who.nominated_by.0,
            who.at.as_microsecond(),
            who.note.as_deref(),
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Writes the note of `candidate`, `None` takes it away; `false` = it stands in no open election, or the count has
    /// begun at `at`.
    ///
    /// # Errors
    /// [`DbError`], also for a note the table refuses (empty, or longer than 255 characters).
    pub async fn set_note(
        &self,
        election: i64,
        candidate: CharacterId,
        note: Option<&str>,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let done = sqlx::query!(
            "UPDATE game.king_candidate c SET note = $3::text
             FROM game.king_election e
             WHERE c.king_election_id = $1 AND c.character_id = $2
               AND e.king_election_id = c.king_election_id AND e.closed_at IS NULL
               AND TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond' < e.counting_starts_at",
            election,
            candidate.0,
            note,
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Adds a vote; `false` = the account has voted, or the voting is over.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn vote(&self, election: i64, vote: &StoredVote) -> Result<bool, DbError> {
        let done = sqlx::query!(
            "INSERT INTO game.king_vote
                 (king_election_id, account_id, voter_character_id, candidate_character_id, created_at)
             SELECT e.king_election_id, $2::int8, $3::int8, $4::int8,
                    TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond'
             FROM game.king_election e
             WHERE e.king_election_id = $1 AND e.closed_at IS NULL
               AND TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond' < e.counting_starts_at
             FOR SHARE
             ON CONFLICT DO NOTHING",
            election,
            vote.account.0,
            vote.voter.0,
            vote.candidate.0,
            vote.at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Ends an election in one transaction: the result, the titles of the nation, which all fall, the king's own for
    /// `king`, and the next election. `false` = it was ended before; nothing changed.
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe.
    pub async fn close(
        &self,
        election: i64,
        king: Option<CharacterId>,
        next: Option<&StoredElectionTimes>,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let mut tx = self.pool.begin().await?;
        let nation = sqlx::query_scalar!(
            "UPDATE game.king_election
             SET closed_at = TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond',
                 elected_character_id = $2
             WHERE king_election_id = $1 AND closed_at IS NULL
             RETURNING nation",
            election,
            king.map(|character| character.0),
            at.as_microsecond(),
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(nation) = nation else {
            return Ok(false);
        };
        KingTitleRepo::crown(&mut tx, nation, king, at).await?;
        // Every reign starts with a full treasury and no tax (WP-2.2, K412 (5)).
        super::kingdom::open_reign(&mut tx, election, nation, at).await?;
        if let Some(next) = next {
            insert(&mut tx, nation, next).await?;
        }
        tx.commit().await.map_err(DbError::commit)?;
        Ok(true)
    }

    /// The last `limit` elected kings, the newest first; a deleted character is left out.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn past(&self, limit: i64) -> Result<Vec<PastKing>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT e.nation, c.name,
                      (extract(epoch FROM e.reign_ends_at) * 1000000)::int8 AS "until!"
               FROM game.king_election e
               JOIN game.character c ON c.character_id = e.elected_character_id
               WHERE e.closed_at IS NOT NULL AND c.deleted_at IS NULL
               ORDER BY e.reign_starts_at DESC, e.nation LIMIT $1"#,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(PastKing {
                    nation: row.nation,
                    name: row.name,
                    until: timestamp("reign_ends_at", row.until)?,
                })
            })
            .collect()
    }

    /// Whether `account` holds a premium at `at` that is not of the kind `but`.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn has_premium_but(
        &self,
        account: AccountId,
        but: i16,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM game.account_premium
                   WHERE account_id = $1 AND premium_type <> $2
                     AND expires_at > TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
               ) AS "holds!""#,
            account.0,
            but,
            at.as_microsecond(),
        )
        .fetch_one(&self.pool)
        .await?)
    }

    /// The living character called `name`, without regard to case.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn living_character(&self, name: &str) -> Result<Option<CharacterId>, DbError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT character_id FROM game.character
               WHERE lower(name COLLATE "C") = lower($1::text COLLATE "C") AND deleted_at IS NULL"#,
            name,
        )
        .fetch_optional(&self.pool)
        .await?
        .map(CharacterId))
    }
}
