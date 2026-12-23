//! The tasks the server cannot run without, and what happens when one of them ends by itself (area
//! review I-1).
//!
//! Without World nobody logs in or leaves; without the persistence writer nothing is saved, while the
//! players go on and lose it all. So [`crate::boot::Running::run`] watches these tasks: the end of
//! one before a stop was requested (a panic, an error or a plain return) is logged at `error` and
//! starts the ordinary shutdown ([`crate::shutdown`]), which saves what can still be saved; the
//! process then ends with an error, so a service manager starts it again.
//!
//! The instances are not among them: World watches them, and the server outlives one that panics
//! (R-ARCH-10, K41).

use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::FutureExt as _;
use futures::future::{BoxFuture, Shared, select_all};
use tokio::task::{AbortHandle, JoinError, JoinHandle};

use crate::logging::subsystem;

/// A task the server cannot run without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameTask {
    /// World: nobody can log in, leave or change the zone without it.
    World,
    /// The persistence writer: nothing is saved without it.
    PersistenceWriter,
    /// The login API's listeners.
    Login,
    /// The side services (chat, clan, events).
    SideServices,
    /// One transport of a zone endpoint.
    ZoneEndpoint,
}

impl GameTask {
    /// The task as logged.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::World => "world",
            Self::PersistenceWriter => "persistence_writer",
            Self::Login => "login",
            Self::SideServices => "side_services",
            Self::ZoneEndpoint => "zone_endpoint",
        }
    }
}

/// How a task ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskEnd {
    /// It returned.
    Returned,
    /// It returned an error.
    Failed(String),
    /// It panicked.
    Panicked(String),
    /// It was cancelled.
    Cancelled,
}

impl std::fmt::Display for TaskEnd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Returned => f.write_str("returned"),
            Self::Failed(error) => write!(f, "failed: {error}"),
            Self::Panicked(message) => write!(f, "panicked: {message}"),
            Self::Cancelled => f.write_str("cancelled"),
        }
    }
}

/// A running [`GameTask`]. Its end can be awaited by the watch and by the shutdown alike.
#[derive(Debug, Clone)]
pub struct WatchedTask {
    kind: GameTask,
    end: Shared<BoxFuture<'static, TaskEnd>>,
    abort: AbortHandle,
    /// Its end was logged.
    logged: Arc<AtomicBool>,
}

impl WatchedTask {
    /// Watches a task that returns nothing.
    pub fn new(kind: GameTask, task: JoinHandle<()>) -> Self {
        Self::with_result(kind, task, |()| Ok(()))
    }

    /// Watches a task whose result `check` reads: `Err` with the text of its error.
    pub fn with_result<T: Send + 'static>(
        kind: GameTask,
        task: JoinHandle<T>,
        check: fn(T) -> Result<(), String>,
    ) -> Self {
        let abort = task.abort_handle();
        let end = async move {
            match task.await.map(check) {
                Ok(Ok(())) => TaskEnd::Returned,
                Ok(Err(error)) => TaskEnd::Failed(error),
                Err(error) => ended_early(error),
            }
        };
        Self {
            kind,
            end: end.boxed().shared(),
            abort,
            logged: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Which task it is.
    pub fn kind(&self) -> GameTask {
        self.kind
    }

    /// Resolves when the task has ended, at once if it had before.
    pub async fn ended(&self) -> TaskEnd {
        self.end.clone().await
    }

    /// Logs the end of the task if it has ended already: nobody asked for it yet. Called when the
    /// shutdown starts, for every task, so that none hides behind the one seen first (re-review
    /// N-2).
    pub fn log_if_ended(&self) {
        if let Some(end) = self.ended().now_or_never() {
            self.log_end(&end);
        }
    }

    /// Waits for the end the shutdown asked for; a panic or an error on the way is logged.
    pub async fn stopped(&self) -> TaskEnd {
        let end = self.ended().await;
        if matches!(end, TaskEnd::Panicked(_) | TaskEnd::Failed(_)) {
            self.log_end(&end);
        }
        end
    }

    /// One line for the task, whoever asks first.
    fn log_end(&self, end: &TaskEnd) {
        if !self.logged.swap(true, Ordering::Relaxed) {
            tracing::error!(
                target: subsystem::SHUTDOWN,
                task = self.kind.as_str(),
                %end,
                "a task the server cannot run without ended by itself"
            );
        }
    }

    /// Cancels the task.
    pub fn abort(&self) {
        self.abort.abort();
    }
}

fn ended_early(error: JoinError) -> TaskEnd {
    match error.try_into_panic() {
        Ok(payload) => TaskEnd::Panicked(panic_message(payload.as_ref()).to_owned()),
        Err(_) => TaskEnd::Cancelled,
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}

/// Resolves when the first of `tasks` ends; never for none.
pub async fn first_end(tasks: Vec<WatchedTask>) -> (GameTask, TaskEnd) {
    if tasks.is_empty() {
        return std::future::pending().await;
    }
    let ends = tasks
        .into_iter()
        .map(|task| async move { (task.kind, task.ended().await) }.boxed());
    select_all(ends).await.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_lines::Lines;

    fn running(kind: GameTask) -> WatchedTask {
        WatchedTask::new(kind, tokio::spawn(std::future::pending()))
    }

    #[tokio::test]
    async fn the_first_end_names_the_task_and_how_it_ended() {
        let failing: JoinHandle<Result<(), String>> =
            tokio::spawn(async { Err("no socket".to_owned()) });
        let cancelled = running(GameTask::World);
        cancelled.abort();
        for (task, end) in [
            (
                WatchedTask::new(GameTask::Login, tokio::spawn(async {})),
                TaskEnd::Returned,
            ),
            (
                WatchedTask::new(
                    GameTask::PersistenceWriter,
                    tokio::spawn(async { panic!("queue {}", 7) }),
                ),
                TaskEnd::Panicked("queue 7".to_owned()),
            ),
            (
                WatchedTask::with_result(GameTask::SideServices, failing, |r| r),
                TaskEnd::Failed("no socket".to_owned()),
            ),
            (cancelled, TaskEnd::Cancelled),
        ] {
            let tasks = vec![running(GameTask::ZoneEndpoint), task.clone()];
            assert_eq!(first_end(tasks).await, (task.kind(), end.clone()));
            // The shutdown awaits the same task again.
            assert_eq!(task.ended().await, end);
        }
    }

    /// Re-review N-2: the line carries the panic's text, and there is one, whoever sees the end first.
    #[tokio::test]
    async fn an_end_is_logged_once_with_the_text_of_its_panic() {
        let lines = Lines::default();
        let _guard = lines.install();
        let count = |part: &str| {
            let found = lines.with(part);
            found.iter().filter(|line| line.contains("ERROR")).count()
        };
        let task = |kind, text: &'static str| {
            WatchedTask::new(kind, tokio::spawn(async move { panic!("{text}") }))
        };
        let early = task(GameTask::World, "early panic");
        early.ended().await;
        early.log_if_ended();
        early.stopped().await;
        assert_eq!(count("early panic"), 1);
        // One that panics on its way out.
        let late = task(GameTask::Login, "late panic");
        late.log_if_ended();
        assert_eq!(count("late panic"), 0);
        late.stopped().await;
        assert_eq!(count("late panic"), 1);
        // The ends the shutdown asks for are no error.
        let asked = running(GameTask::ZoneEndpoint);
        asked.log_if_ended();
        asked.abort();
        assert_eq!(asked.stopped().await, TaskEnd::Cancelled);
        assert_eq!(count("zone_endpoint"), 0);
    }

    #[tokio::test]
    async fn running_tasks_end_nothing() {
        let tasks = vec![running(GameTask::World), running(GameTask::Login)];
        assert!(first_end(tasks).now_or_never().is_none());
        assert!(first_end(Vec::new()).now_or_never().is_none());
    }
}
