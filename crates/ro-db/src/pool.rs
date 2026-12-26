use std::str::FromStr;
use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

use crate::DbError;

/// Pool options. The defaults suit a single game server process talking to a local Postgres.
#[derive(Debug, Clone)]
pub struct PoolSettings {
    /// Upper bound of open connections (default 10).
    pub max_connections: u32,
    /// How long a caller waits for a free connection before failing (default 5 seconds).
    pub acquire_timeout: Duration,
    /// How long one statement may run before the database gives it up (`statement_timeout`, SQLSTATE
    /// 57014: nothing of it is written). `None` (default): as long as it takes.
    pub statement_limit: Option<Duration>,
}

/// [`PoolSettings::for_server`]: a bound for a statement that hangs behind a lock, far above what any
/// statement of the server takes, the loading of the content included. Guessed
/// (`docs/phase-8/guessed-values.md`).
const SERVER_STATEMENT_LIMIT: Duration = Duration::from_secs(60);

impl Default for PoolSettings {
    fn default() -> Self {
        Self {
            max_connections: 10,
            acquire_timeout: Duration::from_secs(5),
            statement_limit: None,
        }
    }
}

impl PoolSettings {
    /// The pool of the running server for everything but the saves: logins, web pages, the admin API,
    /// the content. A caller that gives up leaves its statement behind, which holds one of the ten
    /// connections; without a limit ten that hang would shut the login for good (Phase 8 Task 11, gap 7).
    pub fn for_server() -> Self {
        Self {
            statement_limit: Some(SERVER_STATEMENT_LIMIT),
            ..Self::default()
        }
    }

    /// The pool of the persistence writer, apart from every other caller, so that no number of web
    /// calls makes a character save wait for a connection (Phase 4 area review I-2). The writer
    /// runs one job at a time; the second connection is a spare. The process opens at most
    /// 10 + 2 connections, far below the 100 a PostgreSQL server accepts by default.
    ///
    /// Without a limit per statement, on purpose: the writer drops a save that timed out too often
    /// (`Failure::Contended`), so a disk that hangs for minutes would cost the players their saves. The
    /// outage rule bounds the wait instead (K234 (3)).
    pub fn for_writer() -> Self {
        Self {
            max_connections: 2,
            ..Self::default()
        }
    }
}

/// Connects with the default [`PoolSettings`]. Fails if the database cannot be reached.
pub async fn connect(url: &str) -> Result<PgPool, DbError> {
    connect_with(url, &PoolSettings::default()).await
}

/// Connects with explicit pool options. Errors never contain the URL's password.
pub async fn connect_with(url: &str, settings: &PoolSettings) -> Result<PgPool, DbError> {
    let mut options = PgConnectOptions::from_str(url).map_err(|e| DbError::connect(&e, url))?;
    if let Some(limit) = settings.statement_limit {
        // A plain number is milliseconds.
        options = options.options([("statement_timeout", limit.as_millis().to_string())]);
    }
    PgPoolOptions::new()
        .max_connections(settings.max_connections)
        .acquire_timeout(settings.acquire_timeout)
        .connect_with(options)
        .await
        .map_err(|e| DbError::connect(&e, url))
}

/// Whether the database answers within `limit` (the monitoring's question; it reads no table). A pool
/// without a free connection in that time counts as no answer: nobody else gets one either.
pub async fn is_reachable(pool: &PgPool, limit: Duration) -> bool {
    let question = sqlx::query("SELECT 1").execute(pool);
    matches!(tokio::time::timeout(limit, question).await, Ok(Ok(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `max_connections` of a PostgreSQL server nobody configured.
    const POSTGRES_DEFAULT_CONNECTIONS: u32 = 100;

    #[test]
    fn the_pools_together_leave_room_below_the_servers_default_limit() {
        let writer = PoolSettings::for_writer().max_connections;
        assert!(writer >= 1);
        let total = PoolSettings::default().max_connections + writer;
        assert_eq!(total, 12, "docs/phase-4/web-shop.md section 8");
        assert!(total < POSTGRES_DEFAULT_CONNECTIONS / 2);
    }

    /// Phase 8 Task 11, gap 7: the callers of the web have a limit, the saves must not have one.
    #[test]
    fn only_the_servers_own_statements_have_a_limit() {
        assert_eq!(
            PoolSettings::for_server().statement_limit,
            Some(Duration::from_secs(60))
        );
        assert_eq!(PoolSettings::for_writer().statement_limit, None);
        assert_eq!(PoolSettings::default().statement_limit, None);
        assert_eq!(
            PoolSettings::for_server().max_connections,
            PoolSettings::default().max_connections
        );
    }
}
