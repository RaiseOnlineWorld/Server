//! The sentences of Exile Island (K245 (2), Phase 8 Task 19): rows of `game.character_punishment` on a character
//! of the kind `TeleportPunishment` (9), which also stops every teleport. Whether somebody is on the island is
//! `game.character.zone_id`; there is no table of its own.
//!
//! **A sentence is open until the player was let out**, not until its time is over: `parameters` says so ([`OPEN`]).
//! Another teleport punishment of the same kind is no sentence and is not touched here. (The column is the client's
//! `PunishmentParameters`, whose meaning is not known; it is ours in the database and is sent empty.)
//!
//! **Phase 6's one way in** (G-P8-70): a sentence is written by `moderation::change_with`, the one entry point of
//! every punishment, which verifies the caller as a full GM from its account's own row, read and locked in the
//! transaction of the change (K240 (5)). The jail adds what is its own: the mark of an open sentence in
//! `parameters`, the end of the sentence before, and the line of the history. A release is verified by the same
//! checks (`moderation::verify_in`). Whoever carries the order out tells World afterwards
//! (`WorldHandle::punishments_changed`), so the player in the game holds the new row.
//!
//! **A transfer at the same instant** (P9-292 (a)). The player's account row is held `FOR SHARE` before anything
//! is written, and the character is looked for on that account only then. A transfer of the character
//! (`character_export::take`) holds the same row `FOR NO KEY UPDATE` from before its own checks to its commit, so
//! the two are one after the other: an order first is a punishment the transfer finds; a transfer first is a
//! character no longer on the account, and the order is refused. `moderation::verify_in` does the same for every
//! punishment of a character.

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId, ZoneId};
use sqlx::{PgConnection, PgPool};

use super::account_event::{AccountEventKind, AccountEventSource};
use super::moderation::{
    PunishmentChange, PunishmentOrder, PunishmentOwner, PunishmentRefusal, change_with, verify_in,
};
use super::timestamp;
use crate::DbError;

/// `EPunishmentTypes::TeleportPunishment`.
const TELEPORT_PUNISHMENT: i16 = 9;

/// `parameters` of an open sentence.
pub(super) const OPEN: &str = "exile_island";
/// `parameters` of a sentence whose player was let out.
const OVER: &str = "exile_island_over";

/// A sentence as it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sentence {
    /// When it began; moved with every absence, so the time served is `now` less this.
    pub starts_at: Timestamp,
    /// When the player may leave.
    pub ends_at: Timestamp,
}

/// A GM's order about one player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JailChange {
    /// The GM's account.
    pub gm: AccountId,
    /// The player's account.
    pub account: AccountId,
    /// The player.
    pub character: CharacterId,
    /// The minutes; `None` ends the sentence.
    pub minutes: Option<i64>,
    /// Server time.
    pub at: Timestamp,
}

/// Why it was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum JailRefusal {
    /// The caller is no full GM.
    #[error("only a full GM may do that")]
    NotAGm,
    /// The player is a GM.
    #[error("a GM is not sent to Exile Island")]
    TargetIsAGm,
    /// There is no such account.
    #[error("the account does not exist")]
    NoAccount,
    /// The character is not (any more) on the account the order names: it was given to another account in the
    /// meantime, or deleted. Nothing was written; the order can be given again.
    #[error("the character is not on that account any more; give the order again")]
    NotOnTheAccount,
}

/// A refusal of Phase 6's entry point as the jail names it.
fn refused(refusal: PunishmentRefusal) -> JailRefusal {
    match refusal {
        PunishmentRefusal::NotAGm => JailRefusal::NotAGm,
        PunishmentRefusal::TargetIsAGm => JailRefusal::TargetIsAGm,
        // The character is not where the order found it: deleted, or on another account by now. (`Times` cannot
        // come: a sentence ends after it starts.)
        PunishmentRefusal::NoTarget | PunishmentRefusal::NotOpen | PunishmentRefusal::Times => {
            JailRefusal::NotOnTheAccount
        }
    }
}

/// The sentences in Postgres.
#[derive(Debug, Clone)]
pub struct PgJail {
    pool: PgPool,
}

impl PgJail {
    /// A repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Ends what `change.character` has open, and gives it the new sentence if there is one. One sentence at a
    /// time: a second order replaces the first.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn change(&self, change: &JailChange) -> Result<Result<(), JailRefusal>, DbError> {
        let mut tx = self.pool.begin().await?;
        // Phase 6's one way in (G-P8-70): the GM and the player are verified there, with the rows held.
        let owner = PunishmentOwner::Character(change.character);
        let gives = change.minutes.is_some();
        let verified = match verify_in(&mut tx, change.gm, Some(owner), gives).await? {
            Ok(verified) => verified,
            Err(refusal) => return Ok(Err(refused(refusal))),
        };
        if verified.account != change.account {
            return Ok(Err(JailRefusal::NotOnTheAccount));
        }
        // Read after the account's row is held: a transfer out of it can no longer commit before this one.
        let is_on_the_account = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM game.character
                   WHERE character_id = $1 AND account_id = $2 AND deleted_at IS NULL) AS "is_on!""#,
            change.character.0,
            change.account.0,
        )
        .fetch_one(&mut *tx)
        .await?;
        if !is_on_the_account {
            return Ok(Err(JailRefusal::NotOnTheAccount));
        }
        close(&mut tx, change.character, change.at).await?;
        if let Some(minutes) = change.minutes {
            let ends_us = change
                .at
                .as_microsecond()
                .saturating_add(minutes.saturating_mul(60_000_000));
            let ends_at = Timestamp::from_microsecond(ends_us)
                .map_err(|_| DbError::StoredValue("jail end"))?;
            let give = PunishmentChange {
                gm: change.gm,
                order: PunishmentOrder::Give {
                    owner,
                    kind: TELEPORT_PUNISHMENT,
                    starts_at: change.at,
                    ends_at: Some(ends_at),
                    machine: false,
                },
                at: change.at,
            };
            if let Err(refusal) = change_with(&mut tx, &give, OPEN).await? {
                return Ok(Err(refused(refusal)));
            }
        }
        let (kind, detail) = match change.minutes {
            Some(minutes) => (
                AccountEventKind::PunishmentGiven,
                format!("Exile Island, {minutes} minutes"),
            ),
            None => (
                AccountEventKind::PunishmentLifted,
                "let out of Exile Island".to_owned(),
            ),
        };
        sqlx::query!(
            "INSERT INTO game.account_event
                 (occurred_at, account_id, character_id, kind, source, actor_account_id, detail)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond',
                     $2, $3, $4, $5, $6, $7)",
            change.at.as_microsecond(),
            change.account.0,
            change.character.0,
            kind.code(),
            AccountEventSource::Gm.code(),
            change.gm.0,
            detail,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(Ok(()))
    }

    /// The player was let out by the gate at `at`.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn release(&self, character: CharacterId, at: Timestamp) -> Result<(), DbError> {
        let mut conn = self.pool.acquire().await?;
        close(&mut conn, character, at).await
    }

    /// The character came to the island for the first time: its time begins at `now` and is as long as it was given.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn begin(&self, character: CharacterId, now: Timestamp) -> Result<(), DbError> {
        sqlx::query!(
            "UPDATE game.character_punishment
             SET starts_at = TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond',
                 ends_at = TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond'
                           + (ends_at - starts_at)
             WHERE character_id = $1 AND parameters = $2",
            character.0,
            OPEN,
            now.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The characters with an open sentence that are stored in another zone than `island`, with their nation: sent
    /// there, and never arrived.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn absent(&self, island: ZoneId) -> Result<Vec<(CharacterId, i32)>, DbError> {
        let rows = sqlx::query!(
            "SELECT DISTINCT c.character_id, c.nation
             FROM game.character_punishment p JOIN game.character c ON c.character_id = p.character_id
             WHERE p.parameters = $1 AND c.zone_id <> $2 AND c.deleted_at IS NULL
             ORDER BY c.character_id",
            OPEN,
            island.0,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (CharacterId(r.character_id), r.nation))
            .collect())
    }

    /// How many characters cannot log in while no channel of `island` is open (P9-292 (b)): those stored there, and
    /// those with an open sentence stored elsewhere, whom the desk puts there. Deleted ones are not counted.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn held(&self, island: ZoneId) -> Result<i64, DbError> {
        let held = sqlx::query_scalar!(
            r#"SELECT count(*) AS "held!" FROM game.character c
               WHERE c.deleted_at IS NULL
                 AND (c.zone_id = $1
                      OR EXISTS (SELECT 1 FROM game.character_punishment p
                                 WHERE p.character_id = c.character_id AND p.parameters = $2))"#,
            island.0,
            OPEN,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(held)
    }

    /// Puts a character that is not in the game onto `island` at `position` (whole cm), if its sentence is open.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn bring_in(
        &self,
        character: CharacterId,
        island: ZoneId,
        position: [i32; 3],
    ) -> Result<(), DbError> {
        let [x, y, z] = position;
        sqlx::query!(
            "UPDATE game.character
             SET zone_id = $2, channel = NULL, position_x = $3, position_y = $4, position_z = $5
             WHERE character_id = $1 AND zone_id <> $2 AND deleted_at IS NULL
               AND EXISTS (SELECT 1 FROM game.character_punishment
                           WHERE character_id = $1 AND parameters = $6)",
            character.0,
            island.0,
            x,
            y,
            z,
            OPEN,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The character came back to the island at `now` and had left at `left`: the time between is no time on
    /// the island, so the open sentence moves by it. It never grows longer than it was given: after a
    /// crash, when `left` is older than the last entry, it at most begins again.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn resume(
        &self,
        character: CharacterId,
        left: Timestamp,
        now: Timestamp,
    ) -> Result<(), DbError> {
        sqlx::query!(
            "WITH away AS (
                 SELECT character_punishment_id,
                        TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond'
                        - greatest(TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond',
                                   starts_at) AS span
                 FROM game.character_punishment
                 WHERE character_id = $1 AND parameters = $2
                   AND ends_at > greatest(
                       TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond', starts_at))
             UPDATE game.character_punishment p
             SET starts_at = p.starts_at + away.span, ends_at = p.ends_at + away.span
             FROM away
             WHERE p.character_punishment_id = away.character_punishment_id
               AND away.span > INTERVAL '0'",
            character.0,
            OPEN,
            left.as_microsecond(),
            now.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The open sentence of the character; `None`: it has none, or was let out.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn sentence(&self, character: CharacterId) -> Result<Option<Sentence>, DbError> {
        let row = sqlx::query!(
            r#"SELECT (extract(epoch FROM starts_at) * 1000000)::bigint AS "starts_us!",
                      (extract(epoch FROM ends_at) * 1000000)::bigint AS "ends_us!"
               FROM game.character_punishment
               WHERE character_id = $1 AND parameters = $2 AND ends_at IS NOT NULL
               ORDER BY ends_at DESC LIMIT 1"#,
            character.0,
            OPEN,
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| {
            Ok(Sentence {
                starts_at: timestamp("starts_at", r.starts_us)?,
                ends_at: timestamp("ends_at", r.ends_us)?,
            })
        })
        .transpose()
    }
}

/// Closes the open sentence of `character` at `at`; the row stays.
async fn close(
    conn: &mut PgConnection,
    character: CharacterId,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query!(
        "UPDATE game.character_punishment
         SET parameters = $3,
             ends_at = greatest(starts_at, least(ends_at,
                 TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond'))
         WHERE character_id = $1 AND parameters = $2",
        character.0,
        OPEN,
        OVER,
        at.as_microsecond(),
    )
    .execute(conn)
    .await?;
    Ok(())
}
