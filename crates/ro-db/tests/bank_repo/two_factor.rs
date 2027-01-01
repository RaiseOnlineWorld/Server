//! The two-factor authentication of the item lock on Postgres (K412 (2)): a setup stores a pending secret,
//! the first right code enables exactly that one, and switching off clears it; every change locks the
//! account, is conditional on what the caller judged and writes its event in the same transaction.

use ro_db::{
    AccountEventKind, AccountEventSource, GmTwoFactorError, GmTwoFactorOff, PanelError,
    PgAccountEvents, PgAccountPanel, PgPool, TwoFactor,
};
use ro_util::AccountId;

use super::cash_shop::at;
use super::pg;

/// Two sealed blobs as the panel writes them; their bytes mean nothing here (fixtures, not secrets).
fn blobs() -> [Vec<u8>; 2] {
    [vec![1; 69], vec![2; 69]]
}

async fn kinds(pool: &PgPool, account: AccountId) -> Vec<AccountEventKind> {
    let mut kinds: Vec<_> = PgAccountEvents::new(pool.clone())
        .for_owner(account, 100)
        .await
        .unwrap()
        .iter()
        .map(|event| event.kind)
        .collect();
    kinds.reverse();
    kinds
}

#[tokio::test]
async fn a_setup_is_enabled_only_with_the_pending_secret_the_caller_verified() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let account = c.first.account;
    let [first, second] = blobs();
    assert_eq!(panel.two_factor(account).await.unwrap(), TwoFactor::Off);

    panel.start_two_factor(account, &first, at()).await.unwrap();
    assert_eq!(
        panel.two_factor(account).await.unwrap(),
        TwoFactor::Pending(first.clone())
    );
    // A second setup replaces the pending secret: the code of the first one no longer enables anything.
    panel
        .start_two_factor(account, &second, at())
        .await
        .unwrap();
    let stale = panel.enable_two_factor(account, &first, at()).await;
    assert!(
        matches!(stale, Err(PanelError::TwoFactorChanged)),
        "{stale:?}"
    );
    assert_eq!(
        panel.two_factor(account).await.unwrap(),
        TwoFactor::Pending(second.clone())
    );

    panel
        .enable_two_factor(account, &second, at())
        .await
        .unwrap();
    assert_eq!(
        panel.two_factor(account).await.unwrap(),
        TwoFactor::Enabled(second.clone())
    );
    assert_eq!(
        panel.two_factor(account).await.unwrap().enabled(),
        Some(second.clone())
    );
    // Enabled: no new setup replaces it, and enabling twice is refused.
    let again = panel.start_two_factor(account, &first, at()).await;
    assert!(
        matches!(again, Err(PanelError::TwoFactorChanged)),
        "{again:?}"
    );
    let twice = panel.enable_two_factor(account, &second, at()).await;
    assert!(
        matches!(twice, Err(PanelError::TwoFactorChanged)),
        "{twice:?}"
    );
    assert_eq!(
        panel.two_factor(c.stranger.account).await.unwrap(),
        TwoFactor::Off,
        "another account"
    );
    assert_eq!(
        kinds(&pool, account).await,
        [
            AccountEventKind::TwoFactorSetupStarted,
            AccountEventKind::TwoFactorSetupStarted,
            AccountEventKind::TwoFactorEnabled
        ]
    );
}

#[tokio::test]
async fn switching_off_clears_the_secret_and_only_when_it_is_on() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let account = c.first.account;
    let [blob, _] = blobs();
    let off = panel.disable_two_factor(account, at()).await;
    assert!(matches!(off, Err(PanelError::TwoFactorChanged)), "{off:?}");
    panel.start_two_factor(account, &blob, at()).await.unwrap();
    let pending = panel.disable_two_factor(account, at()).await;
    assert!(
        matches!(pending, Err(PanelError::TwoFactorChanged)),
        "a pending setup is not on: {pending:?}"
    );
    panel.enable_two_factor(account, &blob, at()).await.unwrap();
    panel.disable_two_factor(account, at()).await.unwrap();
    assert_eq!(panel.two_factor(account).await.unwrap(), TwoFactor::Off);
    let (secret, enabled): (Option<Vec<u8>>, Option<i64>) = sqlx::query_as(
        "SELECT totp_secret_encrypted, extract(epoch FROM totp_enabled_at)::bigint
         FROM game.account WHERE account_id = $1",
    )
    .bind(account.0)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((secret, enabled), (None, None), "nothing of it is kept");
    assert_eq!(
        kinds(&pool, account).await.last(),
        Some(&AccountEventKind::TwoFactorDisabled)
    );
}

#[tokio::test]
async fn a_closed_account_changes_nothing_and_the_table_refuses_an_enable_time_alone() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let account = c.first.account;
    let [blob, _] = blobs();
    sqlx::query("UPDATE game.account SET status = 'closed' WHERE account_id = $1")
        .bind(account.0)
        .execute(&pool)
        .await
        .unwrap();
    let closed = panel.start_two_factor(account, &blob, at()).await;
    assert!(matches!(closed, Err(PanelError::Stale)), "{closed:?}");
    assert_eq!(panel.two_factor(account).await.unwrap(), TwoFactor::Off);
    assert_eq!(kinds(&pool, account).await, []);
    let refused =
        sqlx::query("UPDATE game.account SET totp_enabled_at = now() WHERE account_id = $1")
            .bind(c.stranger.account.0)
            .execute(&pool)
            .await
            .unwrap_err();
    assert_eq!(
        refused.as_database_error().and_then(|e| e.constraint()),
        Some("account_totp_check")
    );
}

async fn set_authority(pool: &PgPool, account: AccountId, authority: i32) {
    sqlx::query("UPDATE game.account SET authority = $2 WHERE account_id = $1")
        .bind(account.0)
        .bind(authority)
        .execute(pool)
        .await
        .unwrap();
}

/// K414 (3): a full GM switches a player's 2FA off (a lost phone) with a reason; the GM's rank is asked in the
/// same transaction, and the player's history gets kind 25 from the GM with the reason.
#[tokio::test]
async fn a_full_gm_switches_a_players_2fa_off_with_a_reason() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let (player, gm) = (c.first.account, c.stranger.account);
    let reason = "lost phone, ticket 12";
    let off = |name: &str| GmTwoFactorOff {
        login_name: name.to_owned(),
        gm,
        reason: reason.to_owned(),
        at: at(),
    };
    set_authority(&pool, gm, 0).await;
    let without = panel.gm_disable_two_factor(&off("BankOwner")).await;
    assert!(
        matches!(without, Err(GmTwoFactorError::NotEnabled)),
        "{without:?}"
    );
    let [blob, _] = blobs();
    panel.start_two_factor(player, &blob, at()).await.unwrap();
    panel.enable_two_factor(player, &blob, at()).await.unwrap();
    for rank in [1, 250] {
        set_authority(&pool, gm, rank).await;
        let refused = panel.gm_disable_two_factor(&off("BankOwner")).await;
        assert!(
            matches!(refused, Err(GmTwoFactorError::NotFullGm)),
            "{rank}: {refused:?}"
        );
    }
    set_authority(&pool, gm, 0).await;
    let unknown = panel.gm_disable_two_factor(&off("NoSuchAccount")).await;
    assert!(
        matches!(unknown, Err(GmTwoFactorError::NoSuchAccount)),
        "{unknown:?}"
    );
    assert!(
        panel.two_factor(player).await.unwrap().is_enabled(),
        "nothing changed yet"
    );

    // The name as the player tells it, in any case.
    let done = panel
        .gm_disable_two_factor(&off("bankowner"))
        .await
        .unwrap();
    assert_eq!(done, player);
    assert_eq!(panel.two_factor(player).await.unwrap(), TwoFactor::Off);
    let (kind, source, actor, detail): (i16, i16, Option<i64>, Option<String>) = sqlx::query_as(
        "SELECT kind, source, actor_account_id, detail FROM game.account_event
         WHERE account_id = $1 ORDER BY account_event_id DESC LIMIT 1",
    )
    .bind(player.0)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (kind, source, actor, detail.as_deref()),
        (
            AccountEventKind::TwoFactorDisabled.code(),
            AccountEventSource::Gm.code(),
            Some(gm.0),
            Some(reason)
        )
    );
    let again = panel.gm_disable_two_factor(&off("BankOwner")).await;
    assert!(
        matches!(again, Err(GmTwoFactorError::NotEnabled)),
        "{again:?}"
    );
}
