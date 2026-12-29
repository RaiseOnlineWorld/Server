//! The GMs' list of the kicks the rules gave (G-P8-53, `docs/phase-8/violation-policy.md`): every kick of the last
//! day with its reason, and the clearing of an account's kicks that were our fault. The table stays append-only: a
//! clearing is a row of its own ([`AccountEventKind::KicksCleared`]) that names the account and the time up to
//! which its kicks no longer count, and [`PgAccountEvents::kicks_since`] leaves those out at the next start.

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId};

use super::{AccountEventKind, AccountEventSource, PgAccountEvents};
use crate::DbError;
use crate::repo::timestamp;

/// A kick of a rule as the GMs read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KickEntry {
    /// The kicked account.
    pub account: AccountId,
    /// The character it played.
    pub character: Option<CharacterId>,
    /// The violation behind it (enum `AccountViolationKind`).
    pub violation_kind: i16,
    /// How many violations filled the rule.
    pub count: Option<i32>,
    /// The rule's reason.
    pub detail: Option<String>,
    /// When.
    pub at: Timestamp,
    /// A GM found it to be our fault later: it counts no more.
    pub is_cleared: bool,
}

/// A GM clears the kicks of an account up to now: they were our fault (G-P8-53).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KickToClear {
    /// The kicked account.
    pub account: AccountId,
    /// The GM's account.
    pub gm: AccountId,
    /// Why, 1 to 200 characters; no name and no text of a player.
    pub detail: String,
    /// Server time (injected clock); the kicks up to it are cleared.
    pub at: Timestamp,
}

impl PgAccountEvents {
    /// The kicks the rules gave since `since`, the newest first, each with whether a GM cleared it.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn kick_list(&self, since: Timestamp) -> Result<Vec<KickEntry>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT account_id, character_id, violation_kind AS "violation_kind!", count, detail,
                      (extract(epoch FROM occurred_at) * 1000000)::bigint AS "at_micros!",
                      EXISTS (
                          SELECT 1 FROM game.account_event cleared
                          WHERE cleared.account_id = kick.account_id AND cleared.kind = $4
                            AND cleared.occurred_at >= kick.occurred_at) AS "is_cleared!"
               FROM game.account_event kick
               WHERE kind = $1 AND source = $2 AND violation_kind IS NOT NULL
                 AND occurred_at >= TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond'
               ORDER BY occurred_at DESC, account_event_id DESC"#,
            AccountEventKind::Kick.code(),
            AccountEventSource::Policy.code(),
            since.as_microsecond(),
            AccountEventKind::KicksCleared.code(),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(KickEntry {
                    account: AccountId(r.account_id),
                    character: r.character_id.map(CharacterId),
                    violation_kind: r.violation_kind,
                    count: r.count,
                    detail: r.detail,
                    at: timestamp("occurred_at", r.at_micros)?,
                    is_cleared: r.is_cleared,
                })
            })
            .collect()
    }

    /// Writes that a GM cleared the kicks of an account up to `clear.at` ([`AccountEventKind::KicksCleared`],
    /// source [`AccountEventSource::Gm`], the GM as the actor).
    ///
    /// # Errors
    /// [`DbError`]; a `detail` outside 1 to 200 characters is refused by the database.
    pub async fn clear_kicks(&self, clear: &KickToClear) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.account_event
                 (occurred_at, account_id, kind, source, actor_account_id, detail)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3, $4, $5, $6)",
            clear.at.as_microsecond(),
            clear.account.0,
            AccountEventKind::KicksCleared.code(),
            AccountEventSource::Gm.code(),
            clear.gm.0,
            clear.detail,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
