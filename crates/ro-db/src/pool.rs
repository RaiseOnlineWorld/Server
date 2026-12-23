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
}

impl Default for PoolSettings {
    fn default() -> Self {
        Self {
            max_connections: 10,
            acquire_timeout: Duration::from_secs(5),
        }
    }
}

impl PoolSettings {
    /// The pool of the persistence writer, apart from every other caller, so that no number of web
    /// calls makes a character save wait for a connection (Phase 4 area review I-2). The writer
    /// runs one job at a time; the second connection is a spare. The process opens at most
    /// 10 + 2 connections, far below the 100 a PostgreSQL server accepts by default.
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
    let options = PgConnectOptions::from_str(url).map_err(|e| DbError::connect(&e, url))?;
    PgPoolOptions::new()
        .max_connections(settings.max_connections)
        .acquire_timeout(settings.acquire_timeout)
        .connect_with(options)
        .await
        .map_err(|e| DbError::connect(&e, url))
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
}
