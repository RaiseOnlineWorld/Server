//! K309 (2) (4): an e-mail address belongs to one account only, compared without case (game 0459,
//! `account_email_key`); the panel's registration and its "add e-mail" form are refused an address in use.

use ro_db::account_email::{EMAIL_KEY, EmailAdding, RegisterError};
use ro_db::{AccountRepo, PanelError, PasswordHash, PgAccountPanel, PgAccountRepo, PgPool};
use ro_util::AccountId;

use super::pg;

/// A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$cGFuZWxwYW5lbA$Zmlyc3RmaXJzdGZpcnN0").unwrap()
}

async fn stored(pool: &PgPool, account: AccountId) -> Option<String> {
    sqlx::query_scalar("SELECT email FROM game.account WHERE account_id = $1")
        .bind(account.0)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn accounts(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM game.account")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[test]
fn the_key_is_the_migrations_index() {
    let migration = include_str!("../../../../migrations/game/0459_account_email_unique.sql");
    assert!(
        migration.contains(&format!(
            "CREATE UNIQUE INDEX {EMAIL_KEY} ON game.account (lower(email COLLATE \"C\"))"
        )),
        "{migration}"
    );
}

/// The registration is refused an address that stands on another account in any case; nothing is made.
#[tokio::test]
async fn a_registration_is_refused_an_address_in_use() {
    let db = ro_db::test_support::TestDb::pooled().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let kaan = panel
        .register("Kaan", &hash(), "Kaan@Example.org")
        .await
        .unwrap();
    for other in ["Kaan@Example.org", "kaan@example.org", "KAAN@EXAMPLE.ORG"] {
        let refused = panel.register("Ayse", &hash(), other).await;
        assert!(
            matches!(refused, Err(RegisterError::EmailTaken)),
            "{other}: {refused:?}"
        );
    }
    // A name taken is still told as such, before the address.
    let name = panel.register("KAAN", &hash(), "other@example.org").await;
    assert!(matches!(name, Err(RegisterError::NameTaken)), "{name:?}");
    let bad = panel.register("no", &hash(), "third@example.org").await;
    assert!(matches!(bad, Err(RegisterError::InvalidLogin)), "{bad:?}");
    assert_eq!(accounts(&pool).await, 1, "nothing else was made");
    let made = panel
        .register("Ayse", &hash(), "ayse@example.org")
        .await
        .unwrap();
    assert_ne!(made, kaan, "vacuum guard: another address is free");
    assert_eq!(accounts(&pool).await, 2);
}

/// K309 (4): an account without an address gets one, stored as typed; a second one, an address in use and
/// a closed account are refused.
#[tokio::test]
async fn an_address_is_added_once_and_only_when_free() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let panel = PgAccountPanel::new(pool.clone());
    let (first, stranger) = (c.first.account, c.stranger.account);
    assert!(!panel.email_in_use("ali@example.org").await.unwrap());
    assert!(!panel.account(first).await.unwrap().unwrap().has_email);

    assert_eq!(
        panel.add_email(first, "Ali@Example.org").await.unwrap(),
        EmailAdding::Added
    );
    assert_eq!(
        stored(&pool, first).await.as_deref(),
        Some("Ali@Example.org")
    );
    assert!(panel.account(first).await.unwrap().unwrap().has_email);
    for same in ["Ali@Example.org", "ali@example.org", "ALI@EXAMPLE.ORG"] {
        assert!(panel.email_in_use(same).await.unwrap(), "{same}");
    }

    assert_eq!(
        panel.add_email(first, "second@example.org").await.unwrap(),
        EmailAdding::HasOne
    );
    assert_eq!(
        stored(&pool, first).await.as_deref(),
        Some("Ali@Example.org"),
        "never replaced"
    );
    assert_eq!(
        panel.add_email(stranger, "ali@EXAMPLE.org").await.unwrap(),
        EmailAdding::Taken
    );
    assert_eq!(stored(&pool, stranger).await, None);

    sqlx::query("UPDATE game.account SET status = 'closed' WHERE account_id = $1")
        .bind(stranger.0)
        .execute(&pool)
        .await
        .unwrap();
    let closed = panel.add_email(stranger, "free@example.org").await;
    assert!(matches!(closed, Err(PanelError::Stale)), "{closed:?}");
    let unknown = panel
        .add_email(AccountId(i64::from(i32::MAX)), "free@example.org")
        .await;
    assert!(matches!(unknown, Err(PanelError::Stale)), "{unknown:?}");
    assert!(!panel.email_in_use("free@example.org").await.unwrap());
}

/// The table itself refuses a second account on an address, in any case: also a write that is not the
/// panel's.
#[tokio::test]
async fn the_table_refuses_a_shared_address() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let set = |account: AccountId, email: &'static str| {
        sqlx::query("UPDATE game.account SET email = $2 WHERE account_id = $1")
            .bind(account.0)
            .bind(email)
            .execute(&pool)
    };
    set(c.first.account, "ali@example.org").await.unwrap();
    let refused = set(c.stranger.account, "ALI@example.ORG")
        .await
        .unwrap_err();
    let refused = refused.as_database_error().unwrap();
    assert_eq!(
        (refused.code().as_deref(), refused.constraint()),
        (Some("23505"), Some(EMAIL_KEY))
    );
}

/// The migration changes no row: when two accounts already share an address it stops with their count
/// and names no address (R-SEC-1); without such rows it makes the index.
#[tokio::test]
async fn the_migration_stops_on_shared_addresses() {
    let db = ro_db::test_support::TestDb::pooled().await;
    let pool = db.pool().clone();
    let migration = include_str!("../../../../migrations/game/0459_account_email_unique.sql");
    let drop = "DROP INDEX game.account_email_key";
    let index_count = async || -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM pg_indexes WHERE schemaname = 'game' AND indexname = 'account_email_key'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    // Without shared addresses the migration makes the index (vacuum guard for the refusal below).
    sqlx::raw_sql(drop).execute(&pool).await.unwrap();
    assert_eq!(index_count().await, 0);
    sqlx::raw_sql(migration).execute(&pool).await.unwrap();
    assert_eq!(index_count().await, 1);

    sqlx::raw_sql(drop).execute(&pool).await.unwrap();
    let repo = PgAccountRepo::new(pool.clone());
    let addresses = [
        "dup@example.org",
        "DUP@example.org",
        "dup@EXAMPLE.org",
        "alone@example.org",
    ];
    for (n, email) in addresses.iter().enumerate() {
        let account = repo
            .create(&format!("Shared{n}"), &hash())
            .await
            .unwrap()
            .id;
        sqlx::query("UPDATE game.account SET email = $2 WHERE account_id = $1")
            .bind(account.0)
            .bind(*email)
            .execute(&pool)
            .await
            .unwrap();
    }
    let error = sqlx::raw_sql(migration).execute(&pool).await.unwrap_err();
    let message = error.as_database_error().unwrap().message().to_owned();
    assert!(
        message.starts_with("K309: 1 e-mail address(es) stand on more than one account"),
        "{message}"
    );
    assert!(!message.to_ascii_lowercase().contains("dup@"), "{message}");
    assert_eq!(index_count().await, 0, "no index");
    let emails: Vec<String> = sqlx::query_scalar(
        "SELECT email FROM game.account WHERE email IS NOT NULL ORDER BY account_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(emails, addresses, "no row changed");
}
