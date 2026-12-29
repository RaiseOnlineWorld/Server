//! The daily purges, each a task of its own outside every tick; a refused purge is logged and tried again
//! the next day.
//!
//! - **The economy log** (K276 (3), 2026-12-23): its rows are kept `db.economy_log_keep_days` days
//!   (default 30). The older ones go batch after batch ([`ro_db::PgEconomyLog::purge`], through
//!   `game.purge_economy_log`: the server role may not delete a row itself).
//! - **The machines of the accounts** (K301 (1), 2026-12-24): a machine's hash is kept 12 months after
//!   its last login, then deleted ([`ro_db::PgAccountHardware::forget_unseen`]).
//! - **The logins in the accounts' history** (K300 (3), 2026-12-24): kept [`ro_db::LOGIN_KEEP_DAYS`] days
//!   ([`ro_db::PgAccountEvents::purge_logins`], through `game.purge_login_events`).
//! - **The quest log** (K388, 2026-12-27): its rows are kept `db.quest_log_keep_days` days (default 90)
//!   ([`ro_db::PgQuestLog::purge`], through `game.purge_quest_log`).

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use ro_db::{
    DbError, LOGIN_KEEP_DAYS, PgAccountEvents, PgAccountHardware, PgEconomyLog, PgQuestLog,
};
use ro_util::Clock;
use tokio::task::JoinHandle;

use crate::logging::subsystem;

/// How long after the start the first purge runs: the start is busy enough (ours).
pub const FIRST_DELAY: Duration = Duration::from_secs(10 * 60);
/// How often a purge runs.
pub const EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// One daily purge: what it removes, and the removal.
pub trait DailyPurge: Send + Sync + 'static {
    /// What it removes, for the log.
    fn what(&self) -> &'static str;
    /// Removes what is past its period and says how many rows went.
    fn purge(&self) -> impl Future<Output = Result<u64, DbError>> + Send;
}

/// The economy log's rows older than `keep_days` days.
pub struct EconomyLogPurge {
    /// The log.
    pub log: PgEconomyLog,
    /// Its period.
    pub keep_days: u16,
}

impl DailyPurge for EconomyLogPurge {
    fn what(&self) -> &'static str {
        "economy log rows"
    }

    fn purge(&self) -> impl Future<Output = Result<u64, DbError>> + Send {
        self.log.purge(self.keep_days)
    }
}

/// The quest log's rows older than `keep_days` days (K388).
pub struct QuestLogPurge {
    /// The log.
    pub log: PgQuestLog,
    /// Its period.
    pub keep_days: u16,
}

impl DailyPurge for QuestLogPurge {
    fn what(&self) -> &'static str {
        "quest log rows"
    }

    fn purge(&self) -> impl Future<Output = Result<u64, DbError>> + Send {
        self.log.purge(self.keep_days)
    }
}

/// The machines not seen for 12 months, by the server's clock.
pub struct MachinePurge {
    /// The table.
    pub machines: PgAccountHardware,
    /// The server's clock.
    pub clock: Arc<dyn Clock>,
}

impl DailyPurge for MachinePurge {
    fn what(&self) -> &'static str {
        "machines not seen for 12 months"
    }

    fn purge(&self) -> impl Future<Output = Result<u64, DbError>> + Send {
        let now = jiff::Timestamp::from_millisecond(self.clock.unix_millis());
        async move {
            let now = now.map_err(|_| DbError::StoredValue("the clock is out of range"))?;
            self.machines.forget_unseen(now).await
        }
    }
}

/// The logins of the accounts' history older than [`LOGIN_KEEP_DAYS`] days.
pub struct LoginPurge(pub PgAccountEvents);

impl DailyPurge for LoginPurge {
    fn what(&self) -> &'static str {
        "logins older than 90 days"
    }

    fn purge(&self) -> impl Future<Output = Result<u64, DbError>> + Send {
        self.0.purge_logins(LOGIN_KEEP_DAYS)
    }
}

/// Starts a daily purge: the first after [`FIRST_DELAY`], then every [`EVERY`].
pub fn spawn_daily_purge<P: DailyPurge>(purge: P) -> JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(FIRST_DELAY).await;
        loop {
            match purge.purge().await {
                Ok(removed) => tracing::info!(
                    target: subsystem::DB,
                    removed,
                    what = purge.what(),
                    "daily purge: rows past their period removed"
                ),
                Err(error) => tracing::error!(
                    target: subsystem::DB,
                    %error,
                    what = purge.what(),
                    "daily purge failed; it runs again in a day"
                ),
            }
            tokio::time::sleep(EVERY).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Counts the purges it is asked for; the second one fails.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<u32>>);

    impl DailyPurge for Fake {
        fn what(&self) -> &'static str {
            "test rows"
        }

        fn purge(&self) -> impl Future<Output = Result<u64, DbError>> + Send {
            let calls = {
                let mut calls = self
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                *calls += 1;
                *calls
            };
            async move {
                if calls == 2 {
                    Err(DbError::Connect("the database is away".to_owned()))
                } else {
                    Ok(3)
                }
            }
        }
    }

    fn calls(fake: &Fake) -> u32 {
        *fake
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Lets the task run what is due now.
    async fn settle() {
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_purge_runs_after_its_delay_then_once_a_day_and_a_failure_stops_nothing() {
        let fake = Fake::default();
        let task = spawn_daily_purge(fake.clone());
        settle().await;
        assert_eq!(calls(&fake), 0, "nothing at the start");
        tokio::time::advance(FIRST_DELAY - Duration::from_secs(1)).await;
        settle().await;
        assert_eq!(calls(&fake), 0, "nothing before the delay");
        tokio::time::advance(Duration::from_secs(1)).await;
        settle().await;
        assert_eq!(calls(&fake), 1);
        tokio::time::advance(EVERY - Duration::from_secs(1)).await;
        settle().await;
        assert_eq!(calls(&fake), 1, "once a day");
        tokio::time::advance(Duration::from_secs(1)).await;
        settle().await;
        // The second purge fails; the third still comes a day later.
        assert_eq!(calls(&fake), 2);
        tokio::time::advance(EVERY).await;
        settle().await;
        assert_eq!(calls(&fake), 3);
        assert!(!task.is_finished());
        task.abort();
    }
}
