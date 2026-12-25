//! Punishments of accounts and characters (`game.character_punishment`, Rise `PunishmentDetails`;
//! `docs/data/tables/character_punishment.md`; plan Phase 6 Task 19): read at a login and at an entry,
//! written by a full GM. A row belongs to an account or to a character; it is never deleted, a
//! punishment that is lifted ends early.
//!
//! **One way in:** [`PgModeration::change`], or [`change_in`] for a repository that has a transaction of its
//! own. The GM is verified there, from the row of its account, in the transaction of the change (K240 (5)).
//! Whoever changes a row tells World afterwards, which reads the account's punishments once
//! ([`fetch`]) for the player that is in the game. A line of a history is the caller's.

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};
use sqlx::PgPool;

use super::timestamp;
use crate::DbError;

/// Whom a punishment is given to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PunishmentOwner {
    /// The whole account: every character of it.
    Account(AccountId),
    /// One character.
    Character(CharacterId),
}

/// A stored punishment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PunishmentRow {
    /// `character_punishment_id`.
    pub id: i64,
    /// Whom it was given to.
    pub owner: PunishmentOwner,
    /// `punishment_type` (`EPunishmentTypes`).
    pub kind: i16,
    /// When it starts.
    pub starts_at: Timestamp,
    /// When it ends; `None`: never.
    pub ends_at: Option<Timestamp>,
}

/// What a GM orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PunishmentOrder {
    /// A new punishment.
    Give {
        /// Whom it is given to.
        owner: PunishmentOwner,
        /// `punishment_type` (`EPunishmentTypes`).
        kind: i16,
        /// When it starts.
        starts_at: Timestamp,
        /// When it ends, not before its start; `None`: never.
        ends_at: Option<Timestamp>,
    },
    /// This punishment ends now, or at its start when it has not started.
    Lift {
        /// `character_punishment_id`.
        id: i64,
    },
}

/// An order with who gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PunishmentChange {
    /// The account of the GM.
    pub gm: AccountId,
    /// What it orders.
    pub order: PunishmentOrder,
    /// Server time.
    pub at: Timestamp,
}

/// A carried out order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PunishmentChanged {
    /// The row.
    pub id: i64,
    /// The account whose player it is about.
    pub account: AccountId,
    /// The character, when it is not the whole account.
    pub character: Option<CharacterId>,
}

/// Why an order was not carried out; nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PunishmentRefusal {
    /// The caller is no full GM.
    #[error("only a full GM may do that")]
    NotAGm,
    /// A GM, full or limited, is not punished: it could lock every GM out.
    #[error("a GM cannot be punished")]
    TargetIsAGm,
    /// There is no such account or character.
    #[error("there is no such player")]
    NoTarget,
    /// It ends before it starts.
    #[error("the punishment would end before it starts")]
    Times,
    /// There is none, or it has ended already.
    #[error("there is no such punishment, or it has ended")]
    NotOpen,
}

/// `game.account.authority` of a full GM (`AuthorityTypes`).
const FULL_GM: i32 = 0;
/// The same of a limited GM.
const LIMITED_GM: i32 = 250;

/// Carries `change` out in the transaction `tx` (module documentation).
///
/// # Errors
/// [`DbError`].
pub(crate) async fn change_in(
    tx: &mut sqlx::PgConnection,
    change: &PunishmentChange,
) -> Result<Result<PunishmentChanged, PunishmentRefusal>, DbError> {
    let owner = match change.order {
        PunishmentOrder::Give { owner, .. } => Some(owner),
        PunishmentOrder::Lift { id } => sqlx::query!(
            "SELECT account_id, character_id FROM game.character_punishment
             WHERE character_punishment_id = $1 FOR UPDATE",
            id
        )
        .fetch_optional(&mut *tx)
        .await?
        .map(|r| owner_of(r.account_id, r.character_id))
        .transpose()?,
    };
    let (account, character) = match owner {
        None => (None, None),
        Some(PunishmentOwner::Account(account)) => (Some(account.0), None),
        Some(PunishmentOwner::Character(character)) => {
            let account = sqlx::query_scalar!(
                "SELECT account_id FROM game.character WHERE character_id = $1",
                character.0
            )
            .fetch_optional(&mut *tx)
            .await?;
            (account, Some(character))
        }
    };
    // Both rows in one order, so two orders cannot wait for each other. The GM's comes from the database and
    // not from what anybody says about the caller.
    let named: Vec<i64> = std::iter::once(change.gm.0).chain(account).collect();
    let ranks = sqlx::query!(
        "SELECT account_id, authority FROM game.account
         WHERE account_id = ANY($1) ORDER BY account_id FOR SHARE",
        &named[..]
    )
    .fetch_all(&mut *tx)
    .await?;
    let rank = |id: i64| {
        ranks
            .iter()
            .find(|r| r.account_id == id)
            .map(|r| r.authority)
    };
    if rank(change.gm.0) != Some(FULL_GM) {
        return Ok(Err(PunishmentRefusal::NotAGm));
    }
    let is_give = matches!(change.order, PunishmentOrder::Give { .. });
    let (Some(account), Some(target)) = (account, account.and_then(rank)) else {
        return Ok(Err(if is_give {
            PunishmentRefusal::NoTarget
        } else {
            PunishmentRefusal::NotOpen
        }));
    };
    let id = match change.order {
        PunishmentOrder::Give {
            kind,
            starts_at,
            ends_at,
            ..
        } => {
            if matches!(target, FULL_GM | LIMITED_GM) {
                return Ok(Err(PunishmentRefusal::TargetIsAGm));
            }
            if ends_at.is_some_and(|end| end < starts_at) {
                return Ok(Err(PunishmentRefusal::Times));
            }
            let whole_account = character.is_none().then_some(account);
            sqlx::query_scalar!(
                "INSERT INTO game.character_punishment
                     (account_id, character_id, punishment_type, starts_at, ends_at)
                 VALUES ($1::int8, $2::int8, $3,
                         TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond',
                         TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond')
                 RETURNING character_punishment_id",
                whole_account,
                character.map(|character| character.0),
                kind,
                starts_at.as_microsecond(),
                ends_at.map(|at| at.as_microsecond()),
            )
            .fetch_one(&mut *tx)
            .await?
        }
        PunishmentOrder::Lift { id } => {
            let lifted = sqlx::query!(
                "UPDATE game.character_punishment
                 SET ends_at = greatest(
                     TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond', starts_at)
                 WHERE character_punishment_id = $1
                   AND (ends_at IS NULL
                        OR ends_at > greatest(
                            TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond', starts_at))",
                id,
                change.at.as_microsecond(),
            )
            .execute(&mut *tx)
            .await?;
            if lifted.rows_affected() != 1 {
                return Ok(Err(PunishmentRefusal::NotOpen));
            }
            id
        }
    };
    Ok(Ok(PunishmentChanged {
        id,
        account: AccountId(account),
        character,
    }))
}

fn owner_of(account: Option<i64>, character: Option<i64>) -> Result<PunishmentOwner, DbError> {
    match (account, character) {
        (Some(account), None) => Ok(PunishmentOwner::Account(AccountId(account))),
        (None, Some(character)) => Ok(PunishmentOwner::Character(CharacterId(character))),
        _ => Err(DbError::StoredValue("character_punishment owner")),
    }
}

/// Every punishment of `account` and, with a `character`, of that character too, the oldest first. Ended ones
/// are among them: whether one holds is asked with the time of the question.
///
/// # Errors
/// [`DbError`].
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
    character: Option<CharacterId>,
) -> Result<Vec<PunishmentRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT character_punishment_id, account_id, character_id, punishment_type,
                  (extract(epoch FROM starts_at) * 1000000)::bigint AS "starts_us!",
                  (extract(epoch FROM ends_at) * 1000000)::bigint AS "ends_us?"
           FROM game.character_punishment
           WHERE account_id = $1 OR character_id = $2::int8
           ORDER BY character_punishment_id"#,
        account.0,
        character.map(|c| c.0),
    )
    .fetch_all(tx)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(PunishmentRow {
                id: r.character_punishment_id,
                owner: owner_of(r.account_id, r.character_id)?,
                kind: r.punishment_type,
                starts_at: timestamp("starts_at", r.starts_us)?,
                ends_at: r.ends_us.map(|us| timestamp("ends_at", us)).transpose()?,
            })
        })
        .collect()
}

/// Reads and writes the punishments in Postgres.
#[derive(Debug, Clone)]
pub struct PgModeration {
    pool: PgPool,
}

impl PgModeration {
    /// A repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every punishment of `account` and, with a `character`, of that character ([`fetch`]).
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn punishments(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
    ) -> Result<Vec<PunishmentRow>, DbError> {
        let mut conn = self.pool.acquire().await?;
        fetch(&mut conn, account, character).await
    }

    /// Carries out a GM's order in one transaction ([`change_in`]).
    ///
    /// # Errors
    /// [`DbError`]; after a failed commit it is not known whether the order stands.
    pub async fn change(
        &self,
        change: &PunishmentChange,
    ) -> Result<Result<PunishmentChanged, PunishmentRefusal>, DbError> {
        let mut tx = self.pool.begin().await?;
        let changed = change_in(&mut tx, change).await?;
        if changed.is_ok() {
            tx.commit().await?;
        }
        Ok(changed)
    }

    /// The character called `name`, without regard to case: the living one, or else the one of that
    /// name that was deleted last (a report may name a player that is gone).
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn find_character(&self, name: &str) -> Result<Option<CharacterId>, DbError> {
        Ok(sqlx::query_scalar!(
            r#"SELECT character_id FROM game.character
               WHERE lower(name COLLATE "C") = lower($1::text COLLATE "C")
               ORDER BY deleted_at DESC NULLS FIRST, character_id DESC
               LIMIT 1"#,
            name
        )
        .fetch_optional(&self.pool)
        .await?
        .map(CharacterId))
    }
}
