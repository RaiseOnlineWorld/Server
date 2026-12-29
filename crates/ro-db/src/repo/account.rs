use std::future::Future;

use jiff::Timestamp;
use ro_util::AccountId;
use sqlx::PgPool;

use super::{timestamp, violated_constraint};
use crate::DbError;
use crate::password::PasswordHash;

/// A row of `game.account`. `Debug` redacts the personal data (`email`, `sub`; the password hash
/// redacts itself).
#[derive(Clone, PartialEq, Eq)]
pub struct AccountRow {
    pub id: AccountId,
    pub login_name: String,
    pub password_hash: PasswordHash,
    /// `AuthorityTypes` as stored; the default 1 is a normal player.
    pub authority: i32,
    /// `None` until the first character is created.
    pub nation: Option<i32>,
    pub status: String,
    pub created_at: Timestamp,
    pub last_login_at: Option<Timestamp>,
    pub bank_money: i64,
    /// The account's e-mail address; `None` = none (sent as an empty `email` claim, K123).
    /// Personal data: never logged.
    pub email: Option<String>,
    /// The account's subject, a random UUID drawn at creation (the `sub` claim, K123), in the
    /// hyphenated lower-case text form. Personal data: never logged.
    pub sub: String,
    /// No login before this time: the pause of a clan nation change (K391 (2), K392); `None` or a past time:
    /// none.
    pub login_paused_until: Option<Timestamp>,
}

impl AccountRow {
    /// Whether a login of the account waits at `now`.
    pub fn is_login_paused(&self, now: Timestamp) -> bool {
        self.login_paused_until.is_some_and(|until| until > now)
    }
}

impl std::fmt::Debug for AccountRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountRow")
            .field("id", &self.id)
            .field("login_name", &self.login_name)
            .field("password_hash", &self.password_hash)
            .field("authority", &self.authority)
            .field("nation", &self.nation)
            .field("status", &self.status)
            .field("created_at", &self.created_at)
            .field("last_login_at", &self.last_login_at)
            .field("bank_money", &self.bank_money)
            .field("email", &self.email.as_ref().map(|_| "<redacted>"))
            .field("sub", &"<redacted>")
            .field("login_paused_until", &self.login_paused_until)
            .finish()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CreateAccountError {
    /// Another account has this name, ignoring case.
    #[error("login name is taken")]
    NameTaken,
    /// Not 3 to 32 characters of `A-Z a-z 0-9 _ . -`.
    #[error("login name is not valid")]
    InvalidLogin,
    #[error(transparent)]
    Db(#[from] DbError),
}

/// The table's rule for login names: `^[A-Za-z0-9_.-]{3,32}$`.
pub fn valid_login_name(name: &str) -> bool {
    (3..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

pub trait AccountRepo: Send + Sync {
    /// Case-insensitive lookup of a login name.
    fn find_by_login(
        &self,
        login: &str,
    ) -> impl Future<Output = Result<Option<AccountRow>, DbError>> + Send;

    fn create(
        &self,
        login: &str,
        password_hash: &PasswordHash,
    ) -> impl Future<Output = Result<AccountRow, CreateAccountError>> + Send;

    fn touch_login(
        &self,
        id: AccountId,
        at: Timestamp,
    ) -> impl Future<Output = Result<(), DbError>> + Send;
}

/// Sets an account's authority (`game.account.authority`, K94 P4): the admin API's
/// `POST /cmd/authority` (Phase 2 Task 29, plan T29-1). The player gets it at its next login: both
/// client carriers (0x03/0x01 and 0x31) take it from the admission.
pub trait AccountAuthority: Send + Sync {
    /// Sets the authority of the account with login `login` (case-insensitive) and returns its id;
    /// `None` when no such account exists.
    fn set_authority(
        &self,
        login: &str,
        authority: i32,
    ) -> impl Future<Output = Result<Option<AccountId>, DbError>> + Send;
}

impl AccountAuthority for PgAccountRepo {
    fn set_authority(
        &self,
        login: &str,
        authority: i32,
    ) -> impl Future<Output = Result<Option<AccountId>, DbError>> + Send {
        let pool = self.pool.clone();
        let login = login.to_owned();
        async move {
            let id = sqlx::query_scalar!(
                r#"UPDATE game.account SET authority = $2
                   WHERE lower(login_name COLLATE "C") = lower($1::text COLLATE "C")
                   RETURNING account_id"#,
                login,
                authority
            )
            .fetch_optional(&pool)
            .await?;
            Ok(id.map(AccountId))
        }
    }
}

struct RawAccount {
    account_id: i64,
    login_name: String,
    password_hash: String,
    authority: i32,
    nation: Option<i32>,
    status: String,
    created_micros: i64,
    last_login_micros: Option<i64>,
    bank_money: i64,
    email: Option<String>,
    sub: String,
    paused_micros: Option<i64>,
}

impl TryFrom<RawAccount> for AccountRow {
    type Error = DbError;

    fn try_from(raw: RawAccount) -> Result<Self, DbError> {
        Ok(Self {
            id: AccountId(raw.account_id),
            login_name: raw.login_name,
            password_hash: PasswordHash::new(raw.password_hash)
                .map_err(|_| DbError::StoredValue("password_hash"))?,
            authority: raw.authority,
            nation: raw.nation,
            status: raw.status,
            created_at: timestamp("created_at", raw.created_micros)?,
            last_login_at: raw
                .last_login_micros
                .map(|m| timestamp("last_login_at", m))
                .transpose()?,
            bank_money: raw.bank_money,
            email: raw.email,
            sub: raw.sub,
            login_paused_until: raw
                .paused_micros
                .map(|m| timestamp("login_paused_until", m))
                .transpose()?,
        })
    }
}

/// Accounts in Postgres.
#[derive(Debug, Clone)]
pub struct PgAccountRepo {
    pool: PgPool,
}

impl PgAccountRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub(super) fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// The stored authority of each of `accounts` whose account is active, in one query (P9-620): the
    /// server compares it with the authority the GMs' sessions began with. A closed or unknown account
    /// is not named.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn authorities(
        &self,
        accounts: &[AccountId],
    ) -> Result<Vec<(AccountId, i32)>, DbError> {
        let ids: Vec<i64> = accounts.iter().map(|account| account.0).collect();
        let rows = sqlx::query!(
            "SELECT account_id, authority FROM game.account
             WHERE account_id = ANY($1::int8[]) AND status = 'active'",
            &ids[..],
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (AccountId(row.account_id), row.authority))
            .collect())
    }
}

impl AccountRepo for PgAccountRepo {
    fn find_by_login(
        &self,
        login: &str,
    ) -> impl Future<Output = Result<Option<AccountRow>, DbError>> + Send {
        let pool = self.pool.clone();
        let login = login.to_owned();
        async move {
            let raw = sqlx::query_as!(
                RawAccount,
                r#"SELECT account_id, login_name, password_hash, authority, nation, status,
                       (extract(epoch FROM created_at) * 1000000)::bigint AS "created_micros!",
                       (extract(epoch FROM last_login_at) * 1000000)::bigint AS last_login_micros,
                       bank_money, email, sub::text AS "sub!",
                       (extract(epoch FROM login_paused_until) * 1000000)::bigint AS paused_micros
                   FROM game.account
                   WHERE lower(login_name COLLATE "C") = lower($1::text COLLATE "C")"#,
                login
            )
            .fetch_optional(&pool)
            .await?;
            raw.map(AccountRow::try_from).transpose()
        }
    }

    fn create(
        &self,
        login: &str,
        password_hash: &PasswordHash,
    ) -> impl Future<Output = Result<AccountRow, CreateAccountError>> + Send {
        let pool = self.pool.clone();
        let login = login.to_owned();
        let hash = password_hash.as_str().to_owned();
        async move {
            let result = sqlx::query_as!(
                RawAccount,
                r#"INSERT INTO game.account (login_name, password_hash)
                   VALUES ($1, $2)
                   RETURNING account_id, login_name, password_hash, authority, nation, status,
                       (extract(epoch FROM created_at) * 1000000)::bigint AS "created_micros!",
                       (extract(epoch FROM last_login_at) * 1000000)::bigint AS last_login_micros,
                       bank_money, email, sub::text AS "sub!",
                       (extract(epoch FROM login_paused_until) * 1000000)::bigint AS paused_micros"#,
                login,
                hash
            )
            .fetch_one(&pool)
            .await;
            match result {
                Ok(raw) => Ok(AccountRow::try_from(raw)?),
                Err(e) => Err(match violated_constraint(&e) {
                    Some("account_login_name_key") => CreateAccountError::NameTaken,
                    Some("account_login_name_check") => CreateAccountError::InvalidLogin,
                    _ => CreateAccountError::Db(e.into()),
                }),
            }
        }
    }

    fn touch_login(
        &self,
        id: AccountId,
        at: Timestamp,
    ) -> impl Future<Output = Result<(), DbError>> + Send {
        let pool = self.pool.clone();
        async move {
            let done = sqlx::query!(
                "UPDATE game.account
                 SET last_login_at = TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond'
                 WHERE account_id = $1",
                id.0,
                at.as_microsecond()
            )
            .execute(&pool)
            .await?;
            if done.rows_affected() == 0 {
                return Err(DbError::NoSuchRow("account"));
            }
            Ok(())
        }
    }
}
