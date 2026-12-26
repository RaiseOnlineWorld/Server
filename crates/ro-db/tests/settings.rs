#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use ro_db::test_support::TestDb;
use ro_db::{DbError, MemServerSettings, PgServerSettings, ServerSettingsRepo, parse_bool};

#[tokio::test]
async fn auto_register_seed_is_true() {
    let db = TestDb::tx().await;
    let settings = PgServerSettings::new(db.pool().clone());
    assert_eq!(
        settings.get_bool("auto_register").await.unwrap(),
        Some(true)
    );
    assert_eq!(
        settings.get("auto_register").await.unwrap().as_deref(),
        Some("true")
    );
}

#[tokio::test]
async fn a_setting_changes_and_none_is_made_up() {
    let db = TestDb::tx().await;
    let settings = PgServerSettings::new(db.pool().clone());
    let was = settings.set("test_shop_open", "false").await.unwrap();
    assert_eq!(was.as_deref(), Some("true"));
    assert_eq!(
        settings.get_bool("test_shop_open").await.unwrap(),
        Some(false)
    );
    assert_eq!(
        settings.get_bool("auto_register").await.unwrap(),
        Some(true),
        "the others stay"
    );
    assert_eq!(settings.set("no_such_key", "true").await.unwrap(), None);
    assert_eq!(settings.get("no_such_key").await.unwrap(), None);
}

#[tokio::test]
async fn missing_key_is_none() {
    let db = TestDb::tx().await;
    let settings = PgServerSettings::new(db.pool().clone());
    assert_eq!(settings.get("no_such_key").await.unwrap(), None);
    assert_eq!(settings.get_bool("no_such_key").await.unwrap(), None);
}

#[tokio::test]
async fn unparsable_boolean_is_an_error_not_false() {
    let db = TestDb::tx().await;
    sqlx::query("UPDATE game.server_settings SET value = 'ture' WHERE key = 'auto_register'")
        .execute(db.pool())
        .await
        .unwrap();
    let settings = PgServerSettings::new(db.pool().clone());
    match settings.get_bool("auto_register").await {
        Err(DbError::InvalidBool { key, value }) => {
            assert_eq!((key.as_str(), value.as_str()), ("auto_register", "ture"));
        }
        other => panic!("expected InvalidBool, got {other:?}"),
    }
}

#[test]
fn documented_spellings_parse() {
    let truthy = ["true", "TRUE", " True ", "yes", "on", "1"];
    let falsy = ["false", "False", "no", "OFF", "0", "\toff\n"];
    for v in truthy {
        assert_eq!(parse_bool(v), Some(true), "{v:?}");
    }
    for v in falsy {
        assert_eq!(parse_bool(v), Some(false), "{v:?}");
    }
    for v in ["", "ture", "2", "t", "y", "enabled", "null"] {
        assert_eq!(parse_bool(v), None, "{v:?}");
    }
}

#[tokio::test]
async fn mem_settings_behave_like_the_database_ones() {
    let mem = MemServerSettings::new().with("a", "yes").with("b", "maybe");
    assert_eq!(mem.get_bool("a").await.unwrap(), Some(true));
    assert_eq!(mem.get_bool("zzz").await.unwrap(), None);
    assert!(matches!(
        mem.get_bool("b").await,
        Err(DbError::InvalidBool { .. })
    ));
}

#[tokio::test]
async fn repo_futures_are_send_for_spawned_tasks() {
    let db = TestDb::tx().await;
    let settings = PgServerSettings::new(db.pool().clone());
    // tokio::spawn requires a Send future; this fails to compile otherwise.
    let handle = tokio::spawn(async move { settings.get_bool("auto_register").await });
    assert_eq!(handle.await.unwrap().unwrap(), Some(true));
}

/// Compile-time proof for every implementation of the trait: its futures are `Send`.
#[allow(dead_code, reason = "only has to compile")]
fn assert_futures_are_send<R: ServerSettingsRepo>(repo: &R) {
    fn is_send<T: Send>(_: &T) {}
    is_send(&repo.get("k"));
    is_send(&repo.get_bool("k"));
}

#[test]
fn every_implementation_has_send_futures() {
    let _ = assert_futures_are_send::<MemServerSettings>;
    let _ = assert_futures_are_send::<PgServerSettings>;
}
