//! Punishments of accounts and characters (`game.character_punishment`, Rise `PunishmentDetails`;
//! `docs/data/tables/character_punishment.md`; plan Phase 6 Task 19): read at a login and at an entry,
//! written by a full GM. A row belongs to an account or to a character; it is never deleted, a
//! punishment that is lifted ends early.
//!
//! **One way in:** [`PgModeration::change`], or [`change_in`] for a repository that has a transaction of its
//! own. The GM is verified there, from the row of its account, in the transaction of the change (K240 (5)).
//! Whoever changes a row tells World afterwards, which reads the account's punishments once
//! ([`fetch`]) for the player that is in the game. A line of a history is the caller's.
//!
//! **Machine bans** (Phase 8 Task 20, Q6): a punishment of an account with `AffectHardware` holds for every other
//! account that played on one of its machines ([`machine_bans`]); [`fetch`] gives it to them as their own.

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};
use sqlx::PgPool;

use super::account_hardware::DOUBTFUL_ABOVE_ACCOUNTS;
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

/// A living character a GM's typed command names ([`PgModeration::find_player`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedPlayer {
    /// Its account.
    pub account: AccountId,
    /// The character.
    pub character: CharacterId,
    /// Its name as stored, whatever case the GM typed (K377 (2): the ban notice shows it).
    pub name: String,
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
    /// `is_ip_address_affected` (`AffectIP`).
    pub affect_ip: bool,
    /// `is_hardware_affected` (`AffectHardware`); a machine ban of another account ([`machine_bans`]) has it.
    pub affect_hardware: bool,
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
        /// `AffectHardware`: it holds for every account that played on a machine of the punished one
        /// ([`machine_bans`]). It counts on a punishment of an account only.
        machine: bool,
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

impl PunishmentRefusal {
    /// The kind, for the logs and the audit rows.
    pub const fn kind(self) -> &'static str {
        match self {
            Self::NotAGm => "not_a_gm",
            Self::TargetIsAGm => "target_is_a_gm",
            Self::NoTarget => "no_target",
            Self::Times => "times",
            Self::NotOpen => "not_open",
        }
    }
}

/// `game.account.authority` of a full GM (`AuthorityTypes`).
const FULL_GM: i32 = 0;
/// The same of a limited GM.
const LIMITED_GM: i32 = 250;
/// The same of a player.
const PLAYER: i32 = 1;
/// The same of a banned account, written before the one store of punishments (`AuthorityBanned`).
const BANNED: i32 = 255;
/// `EPunishmentTypes::LoginPunishment`: the ban.
const LOGIN_PUNISHMENT: i16 = 1;

/// Carries `change` out in the transaction `tx` (module documentation).
///
/// # Errors
/// [`DbError`].
pub(crate) async fn change_in(
    tx: &mut sqlx::PgConnection,
    change: &PunishmentChange,
) -> Result<Result<PunishmentChanged, PunishmentRefusal>, DbError> {
    change_with(tx, change, "").await
}

/// Whom a verified order is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Verified {
    /// The account of the player, held `FOR SHARE` until the transaction ends.
    pub account: AccountId,
    /// The character, when the order is about one.
    pub character: Option<CharacterId>,
}

/// The checks of every order, in `tx`: the GM is a full GM with an active account, read from its row and not
/// from what anybody says (K240 (5)); the target exists, and is no GM when something is `given`. Both account
/// rows are held `FOR SHARE` in the order of their ids, so two orders cannot wait for each other. A character
/// that moved to another account while its account row was waited for is refused (P9-292 (a)): the transfer
/// (`character_export::take`) holds the same row until its commit. `owner` is `None` for a lift of a row that
/// does not exist.
///
/// # Errors
/// [`DbError`].
pub(crate) async fn verify_in(
    tx: &mut sqlx::PgConnection,
    gm: AccountId,
    owner: Option<PunishmentOwner>,
    gives: bool,
) -> Result<Result<Verified, PunishmentRefusal>, DbError> {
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
    let named: Vec<i64> = std::iter::once(gm.0).chain(account).collect();
    let ranks = sqlx::query!(
        "SELECT account_id, authority, status = 'active' AS \"is_active!\" FROM game.account
         WHERE account_id = ANY($1) ORDER BY account_id FOR SHARE",
        &named[..]
    )
    .fetch_all(&mut *tx)
    .await?;
    let rank = |id: i64| {
        ranks
            .iter()
            .find(|r| r.account_id == id)
            .map(|r| (r.authority, r.is_active))
    };
    if rank(gm.0) != Some((FULL_GM, true)) {
        return Ok(Err(PunishmentRefusal::NotAGm));
    }
    let missing = if gives {
        PunishmentRefusal::NoTarget
    } else {
        PunishmentRefusal::NotOpen
    };
    let (Some(account), Some((target, _))) = (account, account.and_then(rank)) else {
        return Ok(Err(missing));
    };
    if gives && matches!(target, FULL_GM | LIMITED_GM) {
        return Ok(Err(PunishmentRefusal::TargetIsAGm));
    }
    if let Some(character) = character {
        // Read again now that the account's row is held.
        let now_on = sqlx::query_scalar!(
            "SELECT account_id FROM game.character WHERE character_id = $1",
            character.0
        )
        .fetch_optional(&mut *tx)
        .await?;
        if now_on != Some(account) {
            return Ok(Err(missing));
        }
    }
    Ok(Ok(Verified {
        account: AccountId(account),
        character,
    }))
}

/// [`change_in`] whose new row carries `parameters` (`PunishmentParameters`; the jail's mark of an open
/// sentence, `jail.rs`); empty for every other caller.
///
/// # Errors
/// [`DbError`].
pub(crate) async fn change_with(
    tx: &mut sqlx::PgConnection,
    change: &PunishmentChange,
    parameters: &str,
) -> Result<Result<PunishmentChanged, PunishmentRefusal>, DbError> {
    let (owner, gives) = match change.order {
        PunishmentOrder::Give { owner, .. } => (Some(owner), true),
        PunishmentOrder::Lift { id } => (
            sqlx::query!(
                "SELECT account_id, character_id FROM game.character_punishment
                 WHERE character_punishment_id = $1 FOR UPDATE",
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|r| owner_of(r.account_id, r.character_id))
            .transpose()?,
            false,
        ),
    };
    let verified = match verify_in(tx, change.gm, owner, gives).await? {
        Ok(verified) => verified,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (account, character) = (verified.account.0, verified.character);
    let id = match change.order {
        PunishmentOrder::Give {
            kind,
            starts_at,
            ends_at,
            machine,
            ..
        } => {
            if ends_at.is_some_and(|end| end < starts_at) {
                return Ok(Err(PunishmentRefusal::Times));
            }
            let whole_account = character.is_none().then_some(account);
            sqlx::query_scalar!(
                "INSERT INTO game.character_punishment
                     (account_id, character_id, punishment_type, starts_at, ends_at,
                      is_hardware_affected, parameters)
                 VALUES ($1::int8, $2::int8, $3,
                         TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond',
                         TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond',
                         $6, $7)
                 RETURNING character_punishment_id",
                whole_account,
                character.map(|character| character.0),
                kind,
                starts_at.as_microsecond(),
                ends_at.map(|at| at.as_microsecond()),
                machine,
                parameters,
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
            // One store for a ban (Phase 8 plan Task 21): the old mark of a banned account, authority 255, goes
            // with the lift of an account's ban, so that no second store keeps the player out.
            if character.is_none() {
                sqlx::query!(
                    "UPDATE game.account SET authority = $2
                     WHERE account_id = $1 AND authority = $3
                       AND EXISTS (SELECT 1 FROM game.character_punishment
                                   WHERE character_punishment_id = $4 AND punishment_type = $5)",
                    account,
                    PLAYER,
                    BANNED,
                    id,
                    LOGIN_PUNISHMENT,
                )
                .execute(&mut *tx)
                .await?;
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
                  (extract(epoch FROM ends_at) * 1000000)::bigint AS "ends_us?",
                  is_ip_address_affected, is_hardware_affected
           FROM game.character_punishment
           WHERE account_id = $1 OR character_id = $2::int8
           ORDER BY character_punishment_id"#,
        account.0,
        character.map(|c| c.0),
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut punishments = rows
        .into_iter()
        .map(|r| {
            Ok(PunishmentRow {
                id: r.character_punishment_id,
                owner: owner_of(r.account_id, r.character_id)?,
                kind: r.punishment_type,
                starts_at: timestamp("starts_at", r.starts_us)?,
                ends_at: r.ends_us.map(|us| timestamp("ends_at", us)).transpose()?,
                affect_ip: r.is_ip_address_affected,
                affect_hardware: r.is_hardware_affected,
            })
        })
        .collect::<Result<Vec<_>, DbError>>()?;
    punishments.extend(machine_bans(tx, account).await?);
    Ok(punishments)
}

/// The machine bans that hold for `account` (Phase 8 Task 20, Q6): every punishment with `AffectHardware` of
/// **another** account that played on a machine `account` played on (`game.account_hardware`), as a punishment
/// of `account`'s own, so that every gate that asks for the login (the selection, the entry, World after a
/// change) refuses it. A machine noted for more than [`DOUBTFUL_ABOVE_ACCOUNTS`] accounts is no machine's own
/// (an internet cafe, a forged id) and bans nobody. A GM's account is never banned this way, as no GM is punished:
/// a GM who tried something on a player's machine would be locked out. The ids are those of the other account's rows: a lift of
/// that row ends it here too. Its own rows with the flag are among [`fetch`]'s already.
///
/// # Errors
/// [`DbError`].
pub(crate) async fn machine_bans(
    tx: &mut sqlx::PgConnection,
    account: AccountId,
) -> Result<Vec<PunishmentRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT DISTINCT p.character_punishment_id, p.punishment_type,
                  (extract(epoch FROM p.starts_at) * 1000000)::bigint AS "starts_us!",
                  (extract(epoch FROM p.ends_at) * 1000000)::bigint AS "ends_us?",
                  p.is_ip_address_affected
           FROM game.account_hardware mine
           JOIN game.account_hardware theirs
             ON theirs.hardware_hash = mine.hardware_hash AND theirs.account_id <> mine.account_id
           JOIN game.character_punishment p
             ON p.account_id = theirs.account_id AND p.is_hardware_affected
           WHERE mine.account_id = $1
             AND (SELECT count(*) FROM game.account_hardware h
                  WHERE h.hardware_hash = mine.hardware_hash) <= $2
             AND NOT EXISTS (SELECT 1 FROM game.account g
                             WHERE g.account_id = $1 AND g.authority IN ($3, $4))
           ORDER BY p.character_punishment_id"#,
        account.0,
        DOUBTFUL_ABOVE_ACCOUNTS,
        FULL_GM,
        LIMITED_GM,
    )
    .fetch_all(&mut *tx)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(PunishmentRow {
                id: r.character_punishment_id,
                owner: PunishmentOwner::Account(account),
                kind: r.punishment_type,
                starts_at: timestamp("starts_at", r.starts_us)?,
                ends_at: r.ends_us.map(|us| timestamp("ends_at", us)).transpose()?,
                affect_ip: r.is_ip_address_affected,
                affect_hardware: true,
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
            // A commit whose answer was lost is told apart (`DbError::CommitUnknown`, P9-446).
            tx.commit().await.map_err(DbError::commit)?;
        }
        Ok(changed)
    }

    /// The open punishments of exactly `owner` and `kind` at `now`: those that hold, and those that begin later.
    /// What a typed `Un…` command lifts (K293 (1)); a machine ban of another account is none of them.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn open_of(
        &self,
        owner: PunishmentOwner,
        kind: i16,
        now: Timestamp,
    ) -> Result<Vec<i64>, DbError> {
        let (account, character) = match owner {
            PunishmentOwner::Account(account) => (Some(account.0), None),
            PunishmentOwner::Character(character) => (None, Some(character.0)),
        };
        Ok(sqlx::query_scalar!(
            "SELECT character_punishment_id FROM game.character_punishment
             WHERE (account_id = $1::int8 OR character_id = $2::int8) AND punishment_type = $3
               AND (ends_at IS NULL
                    OR ends_at > TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond')
             ORDER BY character_punishment_id",
            account,
            character,
            kind,
            now.as_microsecond(),
        )
        .fetch_all(&self.pool)
        .await?)
    }

    /// The living character called `name`, without regard to case, with its account and its name as stored:
    /// whom a GM's typed command names, in the game or not.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn find_player(&self, name: &str) -> Result<Option<NamedPlayer>, DbError> {
        let row = sqlx::query!(
            r#"SELECT account_id, character_id, name FROM game.character
               WHERE lower(name COLLATE "C") = lower($1::text COLLATE "C") AND deleted_at IS NULL
               LIMIT 1"#,
            name
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|r| NamedPlayer {
            account: AccountId(r.account_id),
            character: CharacterId(r.character_id),
            name: r.name,
        }))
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
