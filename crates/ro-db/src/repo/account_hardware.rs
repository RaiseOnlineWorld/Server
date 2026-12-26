//! `game.account_hardware`: the machines an account played on, as keyed hashes (Phase 8 Task 20,
//! `docs/data/tables/account_hardware.md`). The key and the ids never come here.

use jiff::Timestamp;
use ro_util::AccountId;
use sqlx::PgPool;

use crate::DbError;

/// The machines kept for one account. Guessed.
pub const MACHINES_PER_ACCOUNT: i64 = 5;

/// How long a machine is kept after its last login: 12 months, then it is deleted (K301 (1)).
pub const MACHINE_KEEP_MONTHS: i32 = 12;

/// One id on more accounts than this is no machine's own, or an internet cafe's: shown as doubtful and compared
/// with no punishment (Phase 8 plan Task 20). Guessed.
pub const DOUBTFUL_ABOVE_ACCOUNTS: i64 = 5;

/// One machine, seen with one account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenMachine {
    /// Who played on it.
    pub account: AccountId,
    /// The keyed hash of its hardware id.
    pub hardware_hash: [u8; 32],
    /// The keyed hash of its network adapter's value, when the client told one.
    pub mac_hash: Option<[u8; 32]>,
    /// When.
    pub at: Timestamp,
}

/// The table on Postgres.
#[derive(Debug, Clone)]
pub struct PgAccountHardware {
    pool: PgPool,
}

impl PgAccountHardware {
    /// The table on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Deletes every machine not seen for [`MACHINE_KEEP_MONTHS`] months before `now` (K301 (1)) and returns how
    /// many went. The server role may delete rows of this table. `now` is the server's clock, so a test can move it.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn forget_unseen(&self, now: Timestamp) -> Result<u64, DbError> {
        let gone = sqlx::query!(
            "DELETE FROM game.account_hardware
             WHERE last_seen_at < TIMESTAMPTZ 'epoch' + $1::int8 * INTERVAL '1 microsecond'
                                  - make_interval(months => $2)",
            now.as_microsecond(),
            MACHINE_KEEP_MONTHS,
        )
        .execute(&self.pool)
        .await?;
        Ok(gone.rows_affected())
    }

    /// Whether a machine ban of another account holds for `account` at `now` (`moderation::machine_bans`): asked
    /// after a machine was noted, since the id comes only after the join and the login could not know it.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn is_banned_elsewhere(
        &self,
        account: AccountId,
        now: Timestamp,
    ) -> Result<bool, DbError> {
        let mut conn = self.pool.acquire().await?;
        let bans = super::moderation::machine_bans(&mut conn, account).await?;
        Ok(bans
            .iter()
            .any(|ban| ban.starts_at <= now && ban.ends_at.is_none_or(|end| now < end)))
    }

    /// Notes the machine; of more than [`MACHINES_PER_ACCOUNT`] the one not seen the longest goes. Returns how
    /// many accounts were seen on it.
    ///
    /// # Errors
    /// [`DbError`]; nothing changed.
    pub async fn note(&self, seen: &SeenMachine) -> Result<i64, DbError> {
        let mut tx = self.pool.begin().await?;
        // A clock that goes back must not break the row.
        sqlx::query!(
            "INSERT INTO game.account_hardware AS h
                 (account_id, hardware_hash, mac_hash, first_seen_at, last_seen_at, sightings)
             VALUES ($1, $2, $3,
                     TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond',
                     TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond', 1)
             ON CONFLICT (account_id, hardware_hash) DO UPDATE SET
                 mac_hash = coalesce(EXCLUDED.mac_hash, h.mac_hash),
                 last_seen_at = greatest(EXCLUDED.last_seen_at, h.last_seen_at),
                 sightings = least(h.sightings, 2147483646) + 1",
            seen.account.0,
            &seen.hardware_hash[..],
            seen.mac_hash.as_ref().map(|hash| &hash[..]),
            seen.at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM game.account_hardware
             WHERE account_id = $1 AND hardware_hash <> $2 AND hardware_hash NOT IN (
                 SELECT hardware_hash FROM game.account_hardware
                 WHERE account_id = $1 AND hardware_hash <> $2
                 ORDER BY last_seen_at DESC, hardware_hash
                 LIMIT $3
             )",
            seen.account.0,
            &seen.hardware_hash[..],
            MACHINES_PER_ACCOUNT - 1,
        )
        .execute(&mut *tx)
        .await?;
        let accounts = sqlx::query_scalar!(
            r#"SELECT count(*) AS "accounts!" FROM game.account_hardware WHERE hardware_hash = $1"#,
            &seen.hardware_hash[..],
        )
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(accounts)
    }
}
