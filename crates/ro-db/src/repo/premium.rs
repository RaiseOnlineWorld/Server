//! The premiums of an account (`game.account_premium`, Rise `PlayerControllerNative.PremiumInfoAllDB`;
//! `docs/data/tables/account_premium.md`; plan Phase 4 Task 14): read with the character's entry and
//! written by its save, in the save's transaction (K171). The table belongs to the account; World
//! lets one character of an account into the game at a time, so one player writes it.

use jiff::Timestamp;

use super::timestamp;
use crate::DbError;

/// One premium of an account (Rise `PREMIUM_MAININFO`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountPremium {
    /// The kind (`content.premium_type.premium_type`), 1 to 255.
    pub premium_type: i16,
    /// The number of the only game server it works on; 0 = every server.
    pub active_server: i16,
    /// When it ends, a whole second.
    pub expires_at: Timestamp,
    /// The premium the player uses (at most one per account).
    pub is_active: bool,
}

/// The key of a premium in its account: its kind and the server it works on.
pub type PremiumKey = (i16, i16);

/// What a save writes of the account's premiums: the rows the player holds, and the ones taken from
/// it. A row of the account that is in neither list (bought while the player was in the game) stays,
/// but no longer as the active one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AccountPremiumSave {
    /// Every premium the player holds.
    pub rows: Vec<AccountPremium>,
    /// The premiums removed since the entry whose deletion is not known to be committed.
    pub removed: Vec<PremiumKey>,
}

/// The premiums of `account`, by kind and server; ended ones included (the game drops them with its
/// own clock).
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    account: i64,
) -> Result<Vec<AccountPremium>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT premium_type, active_server, is_active,
                  (extract(epoch FROM expires_at) * 1000000)::bigint AS "expires_us!"
           FROM game.account_premium WHERE account_id = $1 ORDER BY premium_type, active_server"#,
        account
    )
    .fetch_all(&mut *tx)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(AccountPremium {
                premium_type: r.premium_type,
                active_server: r.active_server,
                expires_at: timestamp("expires_at", r.expires_us)?,
                is_active: r.is_active,
            })
        })
        .collect()
}

/// Writes `save` for the account of `character`: the removed rows go, the held ones are inserted or
/// take their new end and mark. The mark is cleared first, since one row per account may carry it.
pub(crate) async fn store(
    tx: &mut sqlx::PgConnection,
    character: i64,
    save: &AccountPremiumSave,
) -> Result<(), DbError> {
    let account = sqlx::query_scalar!(
        "SELECT account_id FROM game.character WHERE character_id = $1",
        character
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(DbError::NoSuchRow("character"))?;
    if !save.removed.is_empty() {
        let (kinds, servers): (Vec<i16>, Vec<i16>) = save.removed.iter().copied().unzip();
        sqlx::query!(
            r#"DELETE FROM game.account_premium AS p
               USING unnest($2::int2[], $3::int2[]) AS gone(premium_type, active_server)
               WHERE p.account_id = $1 AND p.premium_type = gone.premium_type
                 AND p.active_server = gone.active_server"#,
            account,
            &kinds[..],
            &servers[..],
        )
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query!(
        "UPDATE game.account_premium SET is_active = false WHERE account_id = $1 AND is_active",
        account
    )
    .execute(&mut *tx)
    .await?;
    if save.rows.is_empty() {
        return Ok(());
    }
    let kinds: Vec<i16> = save.rows.iter().map(|p| p.premium_type).collect();
    let servers: Vec<i16> = save.rows.iter().map(|p| p.active_server).collect();
    let ends: Vec<i64> = save
        .rows
        .iter()
        .map(|p| p.expires_at.as_microsecond())
        .collect();
    let active: Vec<bool> = save.rows.iter().map(|p| p.is_active).collect();
    sqlx::query!(
        r#"INSERT INTO game.account_premium
               (account_id, premium_type, active_server, expires_at, is_active)
           SELECT $1, t, s, TIMESTAMPTZ 'epoch' + e * INTERVAL '1 microsecond', a
           FROM unnest($2::int2[], $3::int2[], $4::int8[], $5::bool[]) AS held(t, s, e, a)
           ON CONFLICT (account_id, premium_type, active_server)
           DO UPDATE SET expires_at = excluded.expires_at, is_active = excluded.is_active"#,
        account,
        &kinds[..],
        &servers[..],
        &ends[..],
        &active[..],
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
