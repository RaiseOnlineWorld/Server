#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountAuthority, AccountRepo, CreateAccountError, DbError, PasswordError, PasswordHash,
    PgAccountRepo,
};
use ro_util::AccountId;

/// A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
fn fixture_hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

#[tokio::test]
async fn login_names_are_unique_without_regard_to_case() {
    let db = TestDb::pooled().await;
    let repo = PgAccountRepo::new(db.pool().clone());
    let first = repo.create("Ali", &fixture_hash()).await.unwrap();
    assert_eq!(first.login_name, "Ali");
    assert!(matches!(
        repo.create("ali", &fixture_hash()).await,
        Err(CreateAccountError::NameTaken)
    ));
    assert!(matches!(
        repo.create("ALI", &fixture_hash()).await,
        Err(CreateAccountError::NameTaken)
    ));
    // The name is a different one: no clash.
    assert!(repo.create("Alice", &fixture_hash()).await.is_ok());
}

#[tokio::test]
async fn readable_password_cannot_be_stored() {
    // The type refuses it ...
    assert_eq!(PasswordHash::new("plain"), Err(PasswordError::NotArgon2id));
    // ... and so does the table, should a value get around the type.
    let db = TestDb::tx().await;
    let err = sqlx::query(
        "INSERT INTO game.account (login_name, password_hash) VALUES ('Mallory', 'plain')",
    )
    .execute(db.pool())
    .await
    .unwrap_err();
    assert_eq!(
        err.as_database_error().and_then(|e| e.constraint()),
        Some("account_password_hash_check")
    );
}

/// Phase 2 Task 29 (plan T29-1, review M-7): the admin API's `authority` sets the account's
/// authority by its login name without regard to case, touches no other account and finds no
/// account for an unknown login.
#[tokio::test]
async fn set_authority_finds_the_login_without_regard_to_case() {
    let db = TestDb::tx().await;
    let repo = PgAccountRepo::new(db.pool().clone());
    let ali = repo.create("Ali", &fixture_hash()).await.unwrap();
    let other = repo.create("Alice", &fixture_hash()).await.unwrap();
    assert_eq!(ali.authority, 1, "vacuum guard: a new account is a player");
    assert_eq!(repo.set_authority("aLI", 0).await.unwrap(), Some(ali.id));
    assert_eq!(
        repo.find_by_login("Ali").await.unwrap().unwrap().authority,
        0
    );
    assert_eq!(
        repo.find_by_login("Alice")
            .await
            .unwrap()
            .unwrap()
            .authority,
        other.authority,
        "another account is untouched"
    );
    assert_eq!(repo.set_authority("nobody", 0).await.unwrap(), None);
}

#[tokio::test]
async fn find_by_login_ignores_case_and_returns_the_stored_row() {
    let db = TestDb::tx().await;
    let repo = PgAccountRepo::new(db.pool().clone());
    assert_eq!(repo.find_by_login("nobody").await.unwrap(), None);
    let created = repo.create("Ali", &fixture_hash()).await.unwrap();
    let found = repo.find_by_login("aLI").await.unwrap().unwrap();
    assert_eq!(found, created);
    assert_eq!(found.password_hash, fixture_hash());
    assert_eq!(found.nation, None);
    assert_eq!(found.last_login_at, None);
    assert_eq!(found.bank_money, 0);
    assert_eq!(found.status, "active");
}

#[tokio::test]
async fn invalid_login_names_are_reported_not_a_db_error() {
    let db = TestDb::pooled().await;
    let repo = PgAccountRepo::new(db.pool().clone());
    for bad in ["ab", "has space", "ünicode", &"x".repeat(33)] {
        assert!(
            matches!(
                repo.create(bad, &fixture_hash()).await,
                Err(CreateAccountError::InvalidLogin)
            ),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn touch_login_stores_the_instant_to_the_microsecond() {
    let db = TestDb::tx().await;
    let repo = PgAccountRepo::new(db.pool().clone());
    let created = repo.create("Ali", &fixture_hash()).await.unwrap();
    let at = Timestamp::from_microsecond(1_765_000_000_123_456).unwrap();
    repo.touch_login(created.id, at).await.unwrap();
    let found = repo.find_by_login("Ali").await.unwrap().unwrap();
    assert_eq!(found.last_login_at, Some(at));
    assert!(matches!(
        repo.touch_login(AccountId(created.id.0 + 1000), at).await,
        Err(DbError::NoSuchRow(_))
    ));
}

#[tokio::test]
async fn authority_defaults_to_player_and_a_stored_value_round_trips() {
    let db = TestDb::tx().await;
    let repo = PgAccountRepo::new(db.pool().clone());
    let created = repo.create("Ali", &fixture_hash()).await.unwrap();
    // 1 = normal player (account.md decision 2); the client compares it in 0x03/01/01 and 0x31.
    assert_eq!(created.authority, 1);
    assert_eq!(
        repo.find_by_login("Ali").await.unwrap().unwrap().authority,
        1
    );
    for stored in [0, 250, 255] {
        sqlx::query("UPDATE game.account SET authority = $2 WHERE account_id = $1")
            .bind(created.id.0)
            .bind(stored)
            .execute(db.pool())
            .await
            .unwrap();
        let found = repo.find_by_login("ali").await.unwrap().unwrap();
        assert_eq!(found.authority, stored);
    }
}

#[tokio::test]
async fn every_account_gets_its_own_subject_and_an_optional_email() {
    // K123: the `sub` claim is a random UUID per account, the `email` claim a stored address. A
    // pool database: two statements below fail, which would abort a rollback-mode transaction.
    let db = TestDb::pooled().await;
    let repo = PgAccountRepo::new(db.pool().clone());
    let ali = repo.create("Ali", &fixture_hash()).await.unwrap();
    let kaan = repo.create("Kaan", &fixture_hash()).await.unwrap();
    assert_eq!(ali.email, None, "no address until one is set");
    for sub in [&ali.sub, &kaan.sub] {
        assert_eq!(sub.len(), 36, "hyphenated UUID text: {sub}");
        assert_eq!(sub.matches('-').count(), 4, "{sub}");
    }
    assert_ne!(ali.sub, kaan.sub);
    sqlx::query("UPDATE game.account SET email = 'ali@example.com' WHERE account_id = $1")
        .bind(ali.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    let found = repo.find_by_login("ali").await.unwrap().unwrap();
    assert_eq!(found.email.as_deref(), Some("ali@example.com"));
    assert_eq!(found.sub, ali.sub, "the subject is stable");
    // personal data: never in `Debug`
    let shown = format!("{found:?}");
    assert!(
        !shown.contains("ali@example.com") && !shown.contains(&found.sub),
        "{shown}"
    );
    assert!(shown.contains("Ali"), "vacuum guard: {shown}");
    // Not an address, and a second account with the same subject: refused by the table.
    for (sql, constraint) in [
        (
            "UPDATE game.account SET email = 'no address' WHERE account_id = $1",
            "account_email_check",
        ),
        (
            "UPDATE game.account SET sub = (SELECT sub FROM game.account WHERE login_name = 'Kaan') WHERE account_id = $1",
            "account_sub_key",
        ),
    ] {
        let err = sqlx::query(sql)
            .bind(ali.id.0)
            .execute(db.pool())
            .await
            .unwrap_err();
        assert_eq!(
            err.as_database_error().and_then(|e| e.constraint()),
            Some(constraint)
        );
    }
}

/// P9-620: the stored authority of the named active accounts, in one query; a closed or unknown account is
/// not named, so the server ends its GM session too.
#[tokio::test]
async fn authorities_name_the_active_accounts_with_their_stored_authority() {
    let db = TestDb::pooled().await;
    let repo = PgAccountRepo::new(db.pool().clone());
    let boss = repo.create("Boss", &fixture_hash()).await.unwrap();
    let helper = repo.create("Helper", &fixture_hash()).await.unwrap();
    let gone = repo.create("Gone", &fixture_hash()).await.unwrap();
    repo.set_authority("Boss", 0).await.unwrap();
    repo.set_authority("Helper", 250).await.unwrap();
    sqlx::query("UPDATE game.account SET status = 'closed' WHERE account_id = $1")
        .bind(gone.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    let mut found = repo
        .authorities(&[boss.id, helper.id, gone.id, AccountId(i64::MAX)])
        .await
        .unwrap();
    found.sort();
    assert_eq!(
        found,
        vec![(boss.id, 0), (helper.id, 250)],
        "vacuum guard: two active accounts"
    );
    assert!(repo.authorities(&[]).await.unwrap().is_empty());
}
