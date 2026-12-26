//! A GM of the game changes the authority of an account (Phase 8 Task 21). The rules are looked at under the
//! lock of both rows, with what the database says at that moment and not with what a session remembers, and
//! the row of the history is written in the same transaction.
//!
//! **Nobody rises by the panel.** It knows two levels, player (1) and limited GM (250); a full GM (0) is made
//! only by the admin API on the machine itself. A GM never changes its own account, up or down, and never
//! another full GM's: a stolen GM account can neither make a second one nor lock the others out. The mute, the
//! block of attacks and the ban are punishments with a time and a reason, no authority (Phase 6).

use std::future::Future;

use jiff::Timestamp;
use ro_util::AccountId;

use super::PgAccountRepo;
use super::account_event::{AccountEventKind, AccountEventSource};
use crate::DbError;

const FULL_GM: i32 = 0;
const PLAYER: i32 = 1;
const LIMITED_GM: i32 = 250;

/// A change of `target`'s authority by the GM `actor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorityChange {
    /// The GM's account.
    pub actor: AccountId,
    /// The account that is changed.
    pub target: AccountId,
    /// The new value (enum `AuthorityTypes`).
    pub authority: i32,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// Why it was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AuthorityRefusal {
    /// The caller is no full GM.
    #[error("only a full GM may change an authority")]
    NotAGm,
    /// It is the caller's own account.
    #[error("nobody changes the authority of their own account")]
    OwnAccount,
    /// The account is a full GM's.
    #[error("the authority of a full GM is changed by the admin of the server only")]
    TargetIsAGm,
    /// The panel does not give this one.
    #[error("the panel gives player (1) and limited GM (250) only")]
    NotGiven,
    /// It has it already.
    #[error("the account has this authority already")]
    Unchanged,
    /// One of the two accounts is not there.
    #[error("the account does not exist")]
    NoAccount,
}

impl AuthorityRefusal {
    /// The kind, for the logs.
    pub const fn kind(self) -> &'static str {
        match self {
            Self::NotAGm => "not_a_gm",
            Self::OwnAccount => "own_account",
            Self::TargetIsAGm => "target_is_a_gm",
            Self::NotGiven => "authority_not_given",
            Self::Unchanged => "unchanged",
            Self::NoAccount => "no_account",
        }
    }
}

/// Whether the change may be made, with the authorities both accounts have now; the old one then.
pub(super) fn judge(
    change: &AuthorityChange,
    actor: Option<i32>,
    target: Option<i32>,
) -> Result<i32, AuthorityRefusal> {
    if actor != Some(FULL_GM) {
        return Err(AuthorityRefusal::NotAGm);
    }
    if change.actor == change.target {
        return Err(AuthorityRefusal::OwnAccount);
    }
    let old = target.ok_or(AuthorityRefusal::NoAccount)?;
    if old == FULL_GM {
        return Err(AuthorityRefusal::TargetIsAGm);
    }
    if !matches!(change.authority, PLAYER | LIMITED_GM) {
        return Err(AuthorityRefusal::NotGiven);
    }
    if old == change.authority {
        return Err(AuthorityRefusal::Unchanged);
    }
    Ok(old)
}

/// The change by a GM of the game.
pub trait GmAuthority: Send + Sync {
    /// Makes `change`; the authority the account had before.
    ///
    /// # Errors
    /// [`DbError`]; an [`AuthorityRefusal`] changes nothing.
    fn change_authority(
        &self,
        change: AuthorityChange,
    ) -> impl Future<Output = Result<Result<i32, AuthorityRefusal>, DbError>> + Send;
}

impl GmAuthority for PgAccountRepo {
    async fn change_authority(
        &self,
        change: AuthorityChange,
    ) -> Result<Result<i32, AuthorityRefusal>, DbError> {
        let mut tx = self.pool().begin().await?;
        // In the order of the ids, so two GMs who change each other wait instead of blocking for good.
        let rows = sqlx::query!(
            "SELECT account_id, authority FROM game.account WHERE account_id = ANY($1::bigint[])
             ORDER BY account_id FOR UPDATE",
            &[change.actor.0, change.target.0][..],
        )
        .fetch_all(&mut *tx)
        .await?;
        let of = |id: AccountId| {
            rows.iter()
                .find(|r| r.account_id == id.0)
                .map(|r| r.authority)
        };
        let old = match judge(&change, of(change.actor), of(change.target)) {
            Ok(old) => old,
            Err(refusal) => return Ok(Err(refusal)),
        };
        sqlx::query!(
            "UPDATE game.account SET authority = $2 WHERE account_id = $1",
            change.target.0,
            change.authority,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "INSERT INTO game.account_event
                 (occurred_at, account_id, kind, source, actor_account_id, detail)
             VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3, $4, $5, $6)",
            change.at.as_microsecond(),
            change.target.0,
            AccountEventKind::AuthorityChanged.code(),
            AccountEventSource::Gm.code(),
            change.actor.0,
            format!("authority {old} -> {}", change.authority),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Ok(old))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GM: AccountId = AccountId(1);
    const OTHER: AccountId = AccountId(2);

    fn change(target: AccountId, authority: i32) -> AuthorityChange {
        AuthorityChange {
            actor: GM,
            target,
            authority,
            at: Timestamp::UNIX_EPOCH,
        }
    }

    #[test]
    fn a_full_gm_makes_and_unmakes_limited_gms_only() {
        assert_eq!(judge(&change(OTHER, 250), Some(0), Some(1)), Ok(1));
        assert_eq!(judge(&change(OTHER, 1), Some(0), Some(250)), Ok(250));
        for never in [0, 11, 12, 255, 2, -1] {
            assert_eq!(
                judge(&change(OTHER, never), Some(0), Some(1)),
                Err(AuthorityRefusal::NotGiven),
                "{never}"
            );
        }
        assert_eq!(
            judge(&change(OTHER, 1), Some(0), Some(0)),
            Err(AuthorityRefusal::TargetIsAGm)
        );
        assert_eq!(
            judge(&change(OTHER, 1), Some(0), Some(1)),
            Err(AuthorityRefusal::Unchanged)
        );
        assert_eq!(
            judge(&change(OTHER, 1), Some(0), None),
            Err(AuthorityRefusal::NoAccount)
        );
    }

    #[test]
    fn a_lower_rank_changes_nothing_and_nobody_changes_themselves() {
        for rank in [Some(1), Some(250), Some(11), Some(12), Some(255), None] {
            for authority in [0, 1, 250] {
                for target in [GM, OTHER] {
                    assert_eq!(
                        judge(&change(target, authority), rank, Some(1)),
                        Err(AuthorityRefusal::NotAGm),
                        "{rank:?}"
                    );
                }
            }
        }
        for authority in [0, 1, 250] {
            assert_eq!(
                judge(&change(GM, authority), Some(0), Some(0)),
                Err(AuthorityRefusal::OwnAccount)
            );
        }
    }
}
