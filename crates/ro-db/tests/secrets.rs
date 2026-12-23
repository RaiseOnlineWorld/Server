#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use ro_db::{DbError, PoolSettings, connect, connect_with};
use std::time::Duration;

const SYNTHETIC: &str = "synthetic-pw-7Qx9";

fn assert_clean(err: &DbError) {
    for text in [err.to_string(), format!("{err:?}"), format!("{err:#?}")] {
        assert!(!text.contains(SYNTHETIC), "password leaked: {text}");
    }
}

#[tokio::test]
async fn unreachable_server_error_has_no_password() {
    let settings = PoolSettings {
        acquire_timeout: Duration::from_secs(2),
        ..PoolSettings::default()
    };
    // Port 1 on loopback: nothing listens there.
    let url = format!("postgres://postgres:{SYNTHETIC}@127.0.0.1:1/db");
    let err = connect_with(&url, &settings).await.unwrap_err();
    assert!(matches!(err, DbError::Connect(_)), "{err:?}");
    assert_clean(&err);
}

#[tokio::test]
async fn malformed_url_error_has_no_password() {
    for url in [
        format!("postgres://postgres:{SYNTHETIC}@127.0.0.1:notaport/db"),
        format!("postgres://postgres:{SYNTHETIC}@[::1/db"),
        format!("mysql://postgres:{SYNTHETIC}@127.0.0.1/db"),
    ] {
        let err = connect(&url).await.unwrap_err();
        assert!(matches!(err, DbError::Connect(_)), "{err:?}");
        assert_clean(&err);
    }
}
