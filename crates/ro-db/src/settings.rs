use std::collections::HashMap;
use std::future::Future;

use sqlx::PgPool;

use crate::DbError;

/// Parses a boolean setting. Accepted, case-insensitive and trimmed: `true`/`false`, `yes`/`no`,
/// `on`/`off`, `1`/`0`. Anything else is `None`.
pub fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

/// Read access to `game.server_settings`. The futures are `Send`, so the repo can be used from
/// spawned tokio tasks (return-position `impl Future + Send` instead of bare `async fn`).
pub trait ServerSettingsRepo: Sync {
    fn get(&self, key: &str) -> impl Future<Output = Result<Option<String>, DbError>> + Send;

    /// `Ok(None)` if the key is absent; an unparsable value is an error, never `false`.
    fn get_bool(&self, key: &str) -> impl Future<Output = Result<Option<bool>, DbError>> + Send {
        async move {
            match self.get(key).await? {
                None => Ok(None),
                Some(value) => parse_bool(&value)
                    .map(Some)
                    .ok_or_else(|| DbError::InvalidBool {
                        key: key.to_owned(),
                        value,
                    }),
            }
        }
    }
}

/// Settings stored in Postgres.
#[derive(Debug, Clone)]
pub struct PgServerSettings {
    pool: PgPool,
}

impl PgServerSettings {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl PgServerSettings {
    /// Changes the setting `key`, which must exist: a new one comes with a migration and its description.
    /// Returns the value it had, `None` when there is no such setting.
    ///
    /// # Errors
    /// [`DbError`] of the database.
    pub async fn set(&self, key: &str, value: &str) -> Result<Option<String>, DbError> {
        let before = sqlx::query_scalar!(
            "WITH before AS (
                 SELECT key, value FROM game.server_settings WHERE key = $1 FOR UPDATE
             )
             UPDATE game.server_settings AS s SET value = $2, updated_at = now()
             FROM before WHERE s.key = before.key
             RETURNING before.value AS \"value!\"",
            key,
            value,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(before)
    }
}

impl ServerSettingsRepo for PgServerSettings {
    fn get(&self, key: &str) -> impl Future<Output = Result<Option<String>, DbError>> + Send {
        let pool = self.pool.clone();
        let key = key.to_owned();
        async move {
            let value =
                sqlx::query_scalar!("SELECT value FROM game.server_settings WHERE key = $1", key)
                    .fetch_optional(&pool)
                    .await?;
            Ok(value)
        }
    }
}

/// In-memory settings for tests of code that needs a [`ServerSettingsRepo`].
#[derive(Debug, Clone, Default)]
pub struct MemServerSettings {
    values: HashMap<String, String>,
}

impl MemServerSettings {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with(mut self, key: &str, value: &str) -> Self {
        self.values.insert(key.to_owned(), value.to_owned());
        self
    }
}

impl ServerSettingsRepo for MemServerSettings {
    fn get(&self, key: &str) -> impl Future<Output = Result<Option<String>, DbError>> + Send {
        let value = self.values.get(key).cloned();
        async move { Ok(value) }
    }
}
