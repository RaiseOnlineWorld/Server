//! The one shutdown path (K94 P8, spec 11.4): Ctrl+C, Ctrl+Break, the Windows console close and
//! system shutdown, SIGTERM and the admin `shutdown` command all request it through one
//! [`ShutdownLatch`]. Only the first request starts the shutdown; a later one is logged and changes
//! nothing, so a second Ctrl+C neither runs the sequence again nor kills the process (the signal
//! handlers stay installed for the whole run). A task the server cannot run without that ends by
//! itself requests it too ([`crate::tasks`]); the process then ends with an error.
//!
//! The sequence itself is [`crate::boot::Running::shutdown`], which consumes the running server and
//! so can run only once: the events that end with the server (Phase 7 Task 5) → stop login, the zone endpoints
//! and the side services from accepting → the owners of clans, market and friends finish what runs → the
//! instances push their players' final saves → the persistence queue drains until
//! `persistence.drain_deadline_s`, every character not saved logged at `error` (K94 P9; a player of an
//! instance that did not stop in time is named unless the writer reports its final save committed during
//! the drain, G-P8-28) → World →
//! the admin API last → the database pool. Every step is a `shutdown:` line (K95).
//!
//! Every step is bounded, so the whole shutdown takes at most `drain_deadline_s` +
//! [`WORST_CASE_FIXED`] (3 × [`ACCEPT_STOP_LIMIT`] for login, the side services and World's list of the
//! open rooms,
//! [`EVENT_STOP_LIMIT`], [`SOCIAL_STOP_LIMIT`], [`INSTANCE_STOP_LIMIT`], [`HUNG_PLAYERS_LIST_LIMIT`] when an
//! instance did not stop, the admin API's 5 s, [`POOL_CLOSE_LIMIT`]): 30 s + 50 s = 80 s with the committed
//! configuration. A service manager's stop timeout (systemd `TimeoutStopSec`, default 90 s) must be above
//! it. A healthy shutdown ends as soon as the queue is empty.
//!
//! Windows limits the time a process has after a console close or a system shutdown (a few
//! seconds); a drain that needs longer is cut there by the system.
//!
//! Inspiration (HDKO, not evidence): `game/core/ShutdownCoordinator` (idempotent latch, bounded
//! drain) and `apps/game-server/main.cpp` (one path for every signal, the console-close handler).

use std::sync::Arc;
use std::time::Duration;

use ro_game::instance::{InstanceId, InstanceInput};
use ro_game::persist::DrainReport;
use ro_game::world::{WorldHandle, WorldOverview};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::logging::subsystem;
use crate::tasks::{GameTask, WatchedTask};
use crate::wiring::Game;

/// How long login and the side services (each) get to stop accepting and close their
/// connections; a task still running then is aborted. Server-side bound (no wire value),
/// `guessed`.
pub const ACCEPT_STOP_LIMIT: Duration = Duration::from_secs(5);

/// How long the event service gets to end what ends with the server (Phase 7 Task 5); the next boot ends the
/// rest. `guessed`.
pub const EVENT_STOP_LIMIT: Duration = Duration::from_secs(5);

/// How long the running changes of clans, market and friend lists get to end. They wait for the database;
/// one that does not end is written or not, and the next start reads which. `guessed`.
pub const SOCIAL_STOP_LIMIT: Duration = Duration::from_secs(5);

/// How long the instances get to take `Shutdown` and queue their players' final saves. A healthy
/// instance does it within one tick; the bound only matters for a hung one, whose players are then
/// logged as not saved. `guessed`.
pub const INSTANCE_STOP_LIMIT: Duration = Duration::from_secs(10);

/// How long World gets to list the players of the instances that did not stop, so that each whose
/// final save the writer did not report is logged as not saved. World answers at once unless it hangs
/// too; the drain runs meanwhile. `guessed`.
pub const HUNG_PLAYERS_LIST_LIMIT: Duration = Duration::from_secs(5);

/// How long a leaving player waits for the answers to its pending exchanges
/// (`ro_game::instance::ItemDeps::pending_deadline`): never longer than half of
/// [`INSTANCE_STOP_LIMIT`]. A player that waits keeps its instance from ending, so a longer wait (the
/// whole `drain_deadline_s`, as before Phase 8 Task 11) lost its final save at a shutdown with a slow
/// or missing database. Leaving earlier loses nothing: its save is queued behind its exchanges and its
/// next entry waits for both.
pub fn leave_wait(drain_deadline: Duration) -> Duration {
    drain_deadline.min(INSTANCE_STOP_LIMIT / 2)
}

/// How long the database pool gets to close. Closing waits for every connection to come back; a
/// connection held by a query against a database that stopped answering would hold it for ever.
/// `guessed`.
pub const POOL_CLOSE_LIMIT: Duration = Duration::from_secs(5);

/// The admin API's stop limit (its own teardown takes up to 1.5 s).
pub const ADMIN_STOP_LIMIT: Duration = Duration::from_secs(5);

/// The bounded steps of the shutdown besides the persistence drain (module documentation).
pub const WORST_CASE_FIXED: Duration = Duration::from_secs(
    ACCEPT_STOP_LIMIT.as_secs() * 3
        + EVENT_STOP_LIMIT.as_secs()
        + SOCIAL_STOP_LIMIT.as_secs()
        + INSTANCE_STOP_LIMIT.as_secs()
        + HUNG_PLAYERS_LIST_LIMIT.as_secs()
        + ADMIN_STOP_LIMIT.as_secs()
        + POOL_CLOSE_LIMIT.as_secs(),
);

/// What requested the shutdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopCause {
    /// Ctrl+C (SIGINT on Unix).
    CtrlC,
    /// Ctrl+Break (Windows).
    CtrlBreak,
    /// The console window was closed (Windows).
    ConsoleClose,
    /// The system shuts down (Windows).
    SystemShutdown,
    /// SIGTERM (Unix; systemd, K30).
    Terminate,
    /// The admin API's `shutdown` command.
    AdminCommand,
    /// The caller of [`crate::boot::Running::run_until`] (tests, embedding).
    Requested,
    /// A task the server cannot run without ended by itself ([`crate::tasks`]).
    TaskEnded(GameTask),
}

impl StopCause {
    /// The cause as logged.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CtrlC => "ctrl_c",
            Self::CtrlBreak => "ctrl_break",
            Self::ConsoleClose => "console_close",
            Self::SystemShutdown => "system_shutdown",
            Self::Terminate => "sigterm",
            Self::AdminCommand => "admin_command",
            Self::Requested => "requested",
            Self::TaskEnded(_) => "task_ended",
        }
    }
}

/// The shutdown request of one server: set once, by the first request. Cheap to clone.
#[derive(Debug, Clone)]
pub struct ShutdownLatch {
    cause: Arc<watch::Sender<Option<StopCause>>>,
}

impl Default for ShutdownLatch {
    fn default() -> Self {
        Self::new()
    }
}

impl ShutdownLatch {
    /// A latch nobody has requested yet.
    pub fn new() -> Self {
        let (cause, _) = watch::channel(None);
        Self {
            cause: Arc::new(cause),
        }
    }

    /// Requests the shutdown. `true` for the first request, which starts it; every later request
    /// is logged at `warn` and returns `false`.
    pub fn request(&self, cause: StopCause) -> bool {
        let first = self.cause.send_if_modified(|current| {
            if current.is_none() {
                *current = Some(cause);
                true
            } else {
                false
            }
        });
        if first {
            tracing::info!(target: subsystem::SHUTDOWN, cause = cause.as_str(), "stop requested");
        } else {
            tracing::warn!(
                target: subsystem::SHUTDOWN,
                cause = cause.as_str(),
                "stop requested again; the shutdown is already running"
            );
        }
        first
    }

    /// The cause of the first request, if there was one.
    pub fn requested(&self) -> Option<StopCause> {
        *self.cause.borrow()
    }

    /// Waits for the first request and returns its cause.
    pub async fn wait(&self) -> StopCause {
        let mut rx = self.cause.subscribe();
        loop {
            if let Some(cause) = *rx.borrow_and_update() {
                return cause;
            }
            // The sender lives in `self`, so the channel cannot close while this waits.
            if rx.changed().await.is_err() {
                return StopCause::Requested;
            }
        }
    }
}

/// What the shutdown did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShutdownReport {
    /// What requested it.
    pub cause: StopCause,
    /// Instances that ended within the deadline.
    pub instances_stopped: usize,
    /// Instances that were running.
    pub instances: usize,
    /// Characters whose save was not committed by the drain deadline (each logged at `error`);
    /// `None` when the persistence writer was gone and could not report.
    pub unsaved_characters: Option<usize>,
}

impl ShutdownReport {
    /// Why the process must end with an error, so that a service manager can tell the stop from a
    /// clean one and start the server again; `None` for a clean stop.
    pub fn failure(&self) -> Option<String> {
        let saves = match self.unsaved_characters {
            Some(0) => None,
            Some(unsaved) => Some(format!("shutdown left {unsaved} characters not saved")),
            None => Some("shutdown could not drain the persistence queue".to_owned()),
        };
        let StopCause::TaskEnded(task) = self.cause else {
            return saves;
        };
        let ended = format!("the task {} ended by itself", task.as_str());
        Some(match saves {
            None => ended,
            Some(saves) => format!("{ended}; {saves}"),
        })
    }
}

/// The game part of the shutdown sequence (module documentation), up to and including World.
/// The admin API and the database pool follow in [`crate::boot::Running::shutdown`].
pub(crate) async fn stop_game(game: Game) -> GameStopped {
    // Nothing was told to stop yet: whatever has ended did so by itself.
    for task in game.watched_tasks() {
        task.log_if_ended();
    }
    let Game {
        world,
        world_task,
        writer_task,
        persist,
        mut instances,
        rooms: _,
        events,
        rooms_task,
        endpoint_tasks,
        services,
        social_task,
        login_task,
        stop_accepting,
        admin,
        addrs: _,
        outage: _,
        drain_deadline,
    } = game;

    // First the events: a room is closed and its row ended while its players are still connected; nothing
    // starts after it.
    tracing::info!(target: subsystem::SHUTDOWN, "ending the events that end with the server");
    if tokio::time::timeout(EVENT_STOP_LIMIT, events.shut_down())
        .await
        .is_err()
    {
        tracing::error!(target: subsystem::SHUTDOWN, "events not ended in time; the next boot settles them");
    }

    tracing::info!(target: subsystem::SHUTDOWN, "stopping login, the zone endpoints and the side services from accepting");
    stop_accepting.send_replace(true);
    if !stop_within(&login_task, ACCEPT_STOP_LIMIT).await {
        tracing::error!(target: subsystem::SHUTDOWN, "login API did not stop in time; aborted");
    }
    for task in &endpoint_tasks {
        task.abort();
    }
    for task in &endpoint_tasks {
        task.stopped().await;
    }
    if !stop_within(&social_task, ACCEPT_STOP_LIMIT).await {
        tracing::error!(target: subsystem::SHUTDOWN, "side services did not stop in time; aborted");
    }

    // From here on no room opens and nobody enters one; the open ones stop like the channels. Their players
    // are saved at the places they came from, and the next boot releases their records (Phase 7 Task 4a).
    match tokio::time::timeout(ACCEPT_STOP_LIMIT, world.stop_rooms()).await {
        Ok(Ok(rooms)) => instances.extend(rooms),
        Ok(Err(error)) => {
            tracing::error!(target: subsystem::SHUTDOWN, %error, "World did not name the open rooms; they are not stopped");
        }
        Err(_) => {
            tracing::error!(target: subsystem::SHUTDOWN, "World did not name the open rooms in time; they are not stopped");
        }
    }
    // Before the instances and the writer: a running payment needs both (Phase 6 Task 4).
    if tokio::time::timeout(SOCIAL_STOP_LIMIT, services.stop())
        .await
        .is_err()
    {
        tracing::error!(
            target: subsystem::SHUTDOWN,
            "a change of a clan, the market or a friend list did not end in time; the next start reads what \
             the database holds"
        );
    }

    let total = instances.len();
    tracing::info!(
        target: subsystem::SHUTDOWN,
        instances = total,
        "stopping the instances; their players' final saves go to the persistence queue"
    );
    let deadline = tokio::time::Instant::now() + INSTANCE_STOP_LIMIT;
    for instance in &instances {
        if tokio::time::timeout_at(deadline, instance.tx.send(InstanceInput::Shutdown))
            .await
            .is_err()
        {
            tracing::error!(
                target: subsystem::SHUTDOWN,
                instance_id = instance.id.0,
                "instance did not take the shutdown in time"
            );
        }
    }
    let mut stopped = 0usize;
    let mut hung: Vec<InstanceId> = Vec::new();
    for instance in &instances {
        // The receiver is dropped when the instance task ends, after its final saves are queued.
        if tokio::time::timeout_at(deadline, instance.tx.closed())
            .await
            .is_ok()
        {
            stopped = stopped.saturating_add(1);
        } else {
            tracing::error!(
                target: subsystem::SHUTDOWN,
                instance_id = instance.id.0,
                "instance did not stop in time; its players are named unless the writer reports their final saves"
            );
            hung.push(instance.id);
        }
    }
    drop(instances);
    tracing::info!(target: subsystem::SHUTDOWN, stopped, instances = total, "instances stopped");
    rooms_task.abort();

    tracing::info!(
        target: subsystem::SHUTDOWN,
        deadline_s = drain_deadline.as_secs(),
        "draining the persistence queue"
    );
    // The drain is asked for at once, so a final save a late instance queues counts from now on
    // (G-P8-28); World lists the players of the instances that did not stop meanwhile.
    let (listed, drained) = tokio::join!(players_of(&world, &hung), persist.drain_report());
    let unsaved = match drained {
        Ok(report) => {
            let lost = listed.map_or(0, |overview| log_players_in(&overview, &hung, &report));
            let unsaved = unsaved_total(&report, lost);
            if unsaved == 0 {
                tracing::info!(target: subsystem::SHUTDOWN, unsaved = 0, "persistence drained");
            } else {
                tracing::error!(
                    target: subsystem::SHUTDOWN,
                    unsaved,
                    "persistence drained; characters not saved (each logged above)"
                );
            }
            Some(unsaved)
        }
        Err(error) => {
            // No report: every player of an instance that did not stop is named.
            if let Some(overview) = listed {
                log_players_in(&overview, &hung, &DrainReport::default());
            }
            // The writer is gone; how it ended says why.
            writer_task.stopped().await;
            tracing::error!(target: subsystem::SHUTDOWN, %error, "persistence not drained");
            None
        }
    };

    drop(world);
    world_task.abort();
    world_task.stopped().await;
    tracing::info!(target: subsystem::SHUTDOWN, "world stopped");
    GameStopped {
        admin,
        instances_stopped: stopped,
        instances: total,
        unsaved_characters: unsaved,
    }
}

/// Waits up to `limit` for `task` to stop by itself; aborts it then and waits for its end. `false`
/// when it had to be aborted.
async fn stop_within(task: &WatchedTask, limit: Duration) -> bool {
    if tokio::time::timeout(limit, task.stopped()).await.is_ok() {
        return true;
    }
    task.abort();
    task.stopped().await;
    false
}

/// What World lists of the sessions when an instance did not stop (its final saves may never have
/// reached the persistence queue, so the writer cannot name its players, spec 11.4); `None` when
/// every instance stopped, or World could not answer (logged).
async fn players_of(world: &WorldHandle, hung: &[InstanceId]) -> Option<WorldOverview> {
    if hung.is_empty() {
        return None;
    }
    match tokio::time::timeout(HUNG_PLAYERS_LIST_LIMIT, world.overview()).await {
        Ok(Ok(overview)) => Some(overview),
        Ok(Err(error)) => {
            tracing::error!(target: subsystem::SHUTDOWN, %error, "cannot list the players of the instances that did not stop");
            None
        }
        Err(_) => {
            tracing::error!(target: subsystem::SHUTDOWN, "world did not list the players of the instances that did not stop in time");
            None
        }
    }
}

/// Logs one `error` line per character World listed in an instance that did not stop, and returns
/// their number, leaving out (G-P8-28) a character whose final save the writer reports committed
/// during the drain (the instance stopped late) and one the writer named itself (a save of it still
/// waited at the deadline), so no character is named or counted twice. The writer's report is the
/// authority, never what the instance holds.
fn log_players_in(overview: &WorldOverview, hung: &[InstanceId], report: &DrainReport) -> usize {
    let mut lost = 0usize;
    for session in &overview.sessions {
        let (Some(character_id), Some(instance_id)) = (session.character_id, session.instance_id)
        else {
            continue;
        };
        if !hung.iter().any(|id| id.0 == instance_id) {
            continue;
        }
        let character = ro_util::CharacterId(character_id);
        if report.final_saves.contains(&character) || report.unsaved.contains(&character) {
            continue;
        }
        tracing::error!(
            target: subsystem::SHUTDOWN,
            character_id,
            instance_id,
            "character not saved at shutdown: its instance did not stop"
        );
        lost = lost.saturating_add(1);
    }
    lost
}

/// The characters not saved: those the writer named and those [`log_players_in`] named (`lost`).
fn unsaved_total(report: &DrainReport, lost: usize) -> usize {
    report.unsaved.len().saturating_add(lost)
}

/// What [`stop_game`] leaves: the admin API, which stops last, and the counts of the report.
pub(crate) struct GameStopped {
    pub admin: ro_admin::AdminHandle,
    pub instances_stopped: usize,
    pub instances: usize,
    pub unsaved_characters: Option<usize>,
}

/// Installs the handlers of every stop signal of the platform; each request goes to `latch`. The
/// handlers stay installed until the process ends, so a second signal is logged, not fatal.
///
/// # Errors
/// A handler the operating system refuses.
pub fn listen_for_signals(latch: &ShutdownLatch) -> std::io::Result<Vec<JoinHandle<()>>> {
    let mut tasks = Vec::new();
    platform::install(latch, &mut tasks)?;
    Ok(tasks)
}

/// Spawns a task that forwards every occurrence of one signal to the latch.
fn forward<S>(latch: &ShutdownLatch, cause: StopCause, mut signal: S) -> JoinHandle<()>
where
    S: SignalStream + Send + 'static,
{
    let latch = latch.clone();
    tokio::spawn(async move {
        while signal.next().await {
            latch.request(cause);
        }
    })
}

/// One kind of signal: resolves `true` on every occurrence, `false` when the stream ends.
trait SignalStream {
    fn next(&mut self) -> impl Future<Output = bool> + Send;
}

#[cfg(unix)]
mod platform {
    use super::{ShutdownLatch, SignalStream, StopCause, forward};
    use tokio::signal::unix::{Signal, SignalKind, signal};
    use tokio::task::JoinHandle;

    impl SignalStream for Signal {
        async fn next(&mut self) -> bool {
            self.recv().await.is_some()
        }
    }

    pub(super) fn install(
        latch: &ShutdownLatch,
        tasks: &mut Vec<JoinHandle<()>>,
    ) -> std::io::Result<()> {
        tasks.push(forward(
            latch,
            StopCause::CtrlC,
            signal(SignalKind::interrupt())?,
        ));
        tasks.push(forward(
            latch,
            StopCause::Terminate,
            signal(SignalKind::terminate())?,
        ));
        Ok(())
    }
}

#[cfg(windows)]
mod platform {
    use super::{ShutdownLatch, SignalStream, StopCause, forward};
    use tokio::signal::windows::{
        CtrlBreak, CtrlC, CtrlClose, CtrlShutdown, ctrl_break, ctrl_c, ctrl_close, ctrl_shutdown,
    };
    use tokio::task::JoinHandle;

    macro_rules! signal_stream {
        ($($ty:ty),*) => {$(
            impl SignalStream for $ty {
                async fn next(&mut self) -> bool {
                    self.recv().await.is_some()
                }
            }
        )*};
    }
    signal_stream!(CtrlC, CtrlBreak, CtrlClose, CtrlShutdown);

    pub(super) fn install(
        latch: &ShutdownLatch,
        tasks: &mut Vec<JoinHandle<()>>,
    ) -> std::io::Result<()> {
        tasks.push(forward(latch, StopCause::CtrlC, ctrl_c()?));
        tasks.push(forward(latch, StopCause::CtrlBreak, ctrl_break()?));
        tasks.push(forward(latch, StopCause::ConsoleClose, ctrl_close()?));
        tasks.push(forward(latch, StopCause::SystemShutdown, ctrl_shutdown()?));
        Ok(())
    }
}

#[cfg(test)]
mod tests;
