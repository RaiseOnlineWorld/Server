//! The friend lists (`game.character_friend`, Phase 6 Task 3, used by Task 14;
//! `docs/data/tables/character_friend.md`): a friendship is two rows, written and removed in one statement,
//! and the table's mirror key refuses half of one.

use std::future::Future;

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use super::social::SocialRepoError;
use super::{item_pg, timestamp, trade, violated_constraint};
use crate::DbError;

/// Why a change of a friendship was refused.
pub type FriendError = SocialRepoError;

/// A friend as the list shows it while it is away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendRow {
    /// The friend.
    pub friend: CharacterId,
    /// Its present name.
    pub name: String,
    /// Its stored level.
    pub level: i32,
    /// `PlayerClass`.
    pub class: i32,
    /// The zone it was saved in.
    pub zone_id: i32,
    /// Since when.
    pub created_at: Timestamp,
}

/// A change of a friendship: always of both sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendChange {
    /// Two characters become friends.
    Add {
        /// One of them.
        a: CharacterId,
        /// The other.
        b: CharacterId,
        /// The most friends a character has.
        limit: i64,
        /// Server time.
        at: Timestamp,
    },
    /// A friendship ends.
    Remove {
        /// One of them.
        a: CharacterId,
        /// The other.
        b: CharacterId,
    },
}

/// The conflict of a friendship that stands already, or of a character with itself.
pub(crate) const FRIENDS_ALREADY: &str = "the two are friends already or one character";
/// The conflict of a friendship that is not there.
pub(crate) const NO_FRIENDS: &str = "the two are not friends";
/// The conflict of a full list.
pub(crate) const LIST_FULL: &str = "a friend list is full";

/// Reads and changes friend lists.
pub trait FriendRepo: Send + Sync {
    /// The living friends of a character, by number.
    fn load(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<FriendRow>, DbError>> + Send;

    /// [`Self::load`] once no earlier [`Self::commit`] for the character runs any more: it waits for the
    /// locks they hold. For the read after a commit whose outcome is unknown (K145).
    fn load_settled(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<FriendRow>, DbError>> + Send;

    /// Applies `change` in one database transaction: both rows or neither.
    fn commit(&self, change: FriendChange) -> impl Future<Output = Result<(), FriendError>> + Send;
}

/// Friend lists in Postgres.
#[derive(Debug, Clone)]
pub struct PgFriendRepo {
    pool: PgPool,
}

impl PgFriendRepo {
    /// A repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

async fn load(
    db: &mut sqlx::PgConnection,
    character: CharacterId,
) -> Result<Vec<FriendRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT f.friend_character_id, c.name, c.level, c.class, c.zone_id,
                  (extract(epoch FROM f.created_at) * 1000000)::bigint AS "created_us!"
           FROM game.character_friend f
           JOIN game.character c ON c.character_id = f.friend_character_id
           WHERE f.character_id = $1 AND c.deleted_at IS NULL
           ORDER BY f.friend_character_id"#,
        character.0
    )
    .fetch_all(&mut *db)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(FriendRow {
                friend: CharacterId(r.friend_character_id),
                name: r.name,
                level: r.level,
                class: r.class,
                zone_id: r.zone_id,
                created_at: timestamp("created_at", r.created_us)?,
            })
        })
        .collect()
}

async fn load_now(pool: PgPool, character: CharacterId) -> Result<Vec<FriendRow>, DbError> {
    let mut db = pool.acquire().await?;
    load(&mut db, character).await
}

async fn load_settled(pool: PgPool, character: CharacterId) -> Result<Vec<FriendRow>, DbError> {
    let mut tx = pool.begin().await?;
    // Every change locks the rows of both characters first ([`apply`]).
    sqlx::query_scalar!(
        "SELECT character_id FROM game.character WHERE character_id = $1 FOR NO KEY UPDATE",
        character.0
    )
    .fetch_optional(&mut *tx)
    .await?;
    let rows = load(&mut tx, character).await?;
    tx.commit().await?;
    Ok(rows)
}

async fn apply(pool: PgPool, change: FriendChange) -> Result<(), FriendError> {
    let mut tx = pool.begin().await?;
    match change {
        FriendChange::Add { a, b, limit, at } => {
            if a == b {
                return Err(FriendError::Conflict(FRIENDS_ALREADY));
            }
            // Both characters' rows, the lower id first: two additions to one list wait for each other,
            // so the count below is right.
            trade::lock_characters(&mut tx, &[a, b]).await?;
            sqlx::query!(
                "INSERT INTO game.character_friend (character_id, friend_character_id, created_at)
                 SELECT p.x, p.y, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'
                 FROM (VALUES ($1::int8, $2::int8), ($2::int8, $1::int8)) AS p(x, y)",
                a.0,
                b.0,
                at.as_microsecond(),
            )
            .execute(&mut *tx)
            .await
            .map_err(|error| match violated_constraint(&error) {
                Some("character_friend_pkey") => FriendError::Conflict(FRIENDS_ALREADY),
                _ => FriendError::from(error),
            })?;
            let longest = sqlx::query_scalar!(
                r#"SELECT GREATEST(
                       (SELECT count(*) FROM game.character_friend WHERE character_id = $1),
                       (SELECT count(*) FROM game.character_friend WHERE character_id = $2))
                   AS "longest!""#,
                a.0,
                b.0,
            )
            .fetch_one(&mut *tx)
            .await?;
            if longest > limit {
                return Err(FriendError::Conflict(LIST_FULL));
            }
        }
        FriendChange::Remove { a, b } => {
            // The same lock as an addition, so that a settled read sees this removal ended.
            trade::lock_characters(&mut tx, &[a, b]).await?;
            let done = sqlx::query!(
                "DELETE FROM game.character_friend
                 WHERE (character_id = $1 AND friend_character_id = $2)
                    OR (character_id = $2 AND friend_character_id = $1)",
                a.0,
                b.0,
            )
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() != 2 {
                return Err(FriendError::Conflict(NO_FRIENDS));
            }
        }
    }
    item_pg::commit(tx).await?;
    Ok(())
}

impl FriendRepo for PgFriendRepo {
    fn load(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<FriendRow>, DbError>> + Send {
        load_now(self.pool.clone(), character)
    }

    fn load_settled(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<FriendRow>, DbError>> + Send {
        load_settled(self.pool.clone(), character)
    }

    fn commit(&self, change: FriendChange) -> impl Future<Output = Result<(), FriendError>> + Send {
        apply(self.pool.clone(), change)
    }
}
