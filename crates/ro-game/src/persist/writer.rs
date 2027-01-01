//! The writer task and its handle (rules in the module documentation of [`super`]).
//!
//! The writer is one tokio task that owns the per-character queues (R-ARCH-3). Its loop: take every
//! job already in the channel; notice a drain request; stop if a drain is done or past its
//! deadline; otherwise attempt the next save unless a retry backoff runs; otherwise wait for a
//! job, the end of the backoff, a drain request or the deadline. A save runs in its own task and
//! is raced against the drain request, the deadline and the save limit, so none waits behind it.
//! New jobs wait in the bounded channel while a save runs.
//!
//! The drain request travels outside the job channel: a `watch` holding the deadline that
//! [`PersistHandle::drain`] fixed; the report comes back on another `watch`, whose sender only the
//! writer holds, so a writer that ends without a report shows as [`WriterGone`].

use super::queue::{Queues, Work};
use super::stall::StallClock;
use super::{DrainReport, LOG_TARGET, PersistConfig, PersistFull, PersistJob, WriterGone};
use crate::social::{NoSocial, SocialCommit};
use ::metrics::{Counter, Gauge, Histogram};
use ro_db::{CharacterRepo, ItemRepo};
use ro_util::Clock;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::mpsc::error::{SendError, TrySendError};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, Sleep};

mod economy;
mod task;

use task::{Backoff, Writer, deadline_after};

/// Metric names (R-RUST-8: `ro_` prefix); their meaning is listed in [`super`].
const QUEUE_DEPTH: &str = "ro_persist_queue_depth";
const STALLED: &str = "ro_persist_stalled_seconds";
const DB_LATENCY: &str = "ro_persist_db_latency_seconds";
const RETRIES: &str = "ro_persist_retries_total";
const FAILURES: &str = "ro_persist_failures_total";
const SUPERSEDED: &str = "ro_persist_superseded_total";
const REJECTED: &str = "ro_persist_rejected_total";
const ITEM_TXN_REFUSED: &str = "ro_persist_item_txn_refused_total";
const UNSAVED_AT_SHUTDOWN: &str = "ro_persist_unsaved_at_shutdown_total";
const LAST_COMMIT: &str = "ro_persist_last_commit_timestamp_seconds";
const TRANSACTIONS: &str = "ro_db_transactions_total";

/// The metric handles, registered when the writer is spawned (they bind to the recorder that is
/// active then; production installs the global recorder at boot). Registering never resets a
/// series, so a second writer in one process does not move a counter backwards.
#[derive(Debug, Clone)]
struct Metrics {
    depth: Gauge,
    stalled: Gauge,
    latency: Histogram,
    retries: Counter,
    unreachable: Counter,
    contended: Counter,
    permanent: Counter,
    panicked: Counter,
    outcome_unknown: Counter,
    timed_out: Counter,
    superseded: Counter,
    rejected_full: Counter,
    rejected_stopped: Counter,
    refused: Counter,
    unsaved_at_shutdown: Counter,
    last_commit: Gauge,
    saves: Counter,
    item_txns: Counter,
    trades: Counter,
}

impl Metrics {
    fn register() -> Self {
        let metrics = Self {
            depth: ::metrics::gauge!(QUEUE_DEPTH),
            stalled: ::metrics::gauge!(STALLED),
            latency: ::metrics::histogram!(DB_LATENCY),
            retries: ::metrics::counter!(RETRIES),
            unreachable: ::metrics::counter!(FAILURES, "kind" => "unreachable"),
            contended: ::metrics::counter!(FAILURES, "kind" => "contended"),
            permanent: ::metrics::counter!(FAILURES, "kind" => "permanent"),
            panicked: ::metrics::counter!(FAILURES, "kind" => "panic"),
            outcome_unknown: ::metrics::counter!(FAILURES, "kind" => "outcome_unknown"),
            timed_out: ::metrics::counter!(FAILURES, "kind" => "timed_out"),
            superseded: ::metrics::counter!(SUPERSEDED),
            rejected_full: ::metrics::counter!(REJECTED, "reason" => "full"),
            rejected_stopped: ::metrics::counter!(REJECTED, "reason" => "stopped"),
            refused: ::metrics::counter!(ITEM_TXN_REFUSED),
            unsaved_at_shutdown: ::metrics::counter!(UNSAVED_AT_SHUTDOWN),
            last_commit: ::metrics::gauge!(LAST_COMMIT),
            saves: ::metrics::counter!(TRANSACTIONS, "kind" => "save"),
            item_txns: ::metrics::counter!(TRANSACTIONS, "kind" => "item"),
            trades: ::metrics::counter!(TRANSACTIONS, "kind" => "trade"),
        };
        // Creates the series (a dashboard shows them before the first event) without resetting.
        for counter in [
            &metrics.retries,
            &metrics.unreachable,
            &metrics.contended,
            &metrics.permanent,
            &metrics.panicked,
            &metrics.outcome_unknown,
            &metrics.timed_out,
            &metrics.superseded,
            &metrics.rejected_full,
            &metrics.rejected_stopped,
            &metrics.refused,
            &metrics.unsaved_at_shutdown,
            &metrics.saves,
            &metrics.item_txns,
            &metrics.trades,
        ] {
            counter.increment(0);
        }
        metrics
    }

    /// The time of the last commit, or of the writer's start: "no commit since" then never counts
    /// from 1970.
    fn committed_at(&self, unix_millis: i64) {
        #[allow(
            clippy::cast_precision_loss,
            reason = "milliseconds since 1970 are far below 2^52; the gauge is f64 by the metrics API"
        )]
        self.last_commit.set(unix_millis as f64 / 1000.0);
    }

    /// Counts a committed job; a fence writes nothing and counts nowhere.
    fn count_commit(&self, work: &Work, unix_millis: i64) {
        match work {
            Work::Save(_) | Work::Points { .. } => self.saves.increment(1),
            Work::Items(record) => {
                self.item_txns.increment(1);
                economy::count(&record.log);
            }
            Work::Trade { record, .. } => {
                self.trades.increment(1);
                for side in &record.sides {
                    economy::count(&side.log);
                }
            }
            // A quest job (Phase 5 Task 8) is no save, item transaction or trade: it has no counter.
            Work::Quest(_) => {}
            // A payment to a social service (Phase 6 Task 4) has no counter of its own either.
            Work::Social { .. } => {}
            Work::Barrier(_) | Work::Follow { .. } => return,
        }
        self.committed_at(unix_millis);
    }
}

/// What the handles share with the writer.
#[derive(Debug)]
struct Shared {
    /// The drain deadline; `None` until the first [`PersistHandle::drain`].
    drain: watch::Sender<Option<Instant>>,
    /// The writer's report, `Some` once it stopped.
    report: watch::Receiver<Option<DrainReport>>,
    drain_deadline: Duration,
    /// Jobs in the writer's per-character queues, for the depth gauge.
    queued: AtomicUsize,
    /// The writer's last attempt failed with the database unreachable.
    outage: AtomicBool,
    /// Since when work has waited without an answer of the database.
    stall: StallClock,
    metrics: Metrics,
}

impl Shared {
    fn publish_depth(&self, channel: usize) {
        let depth = self.queued.load(Ordering::Relaxed).saturating_add(channel);
        #[allow(
            clippy::cast_precision_loss,
            reason = "a queue depth is far below 2^52; the gauge is f64 by the metrics API"
        )]
        self.metrics.depth.set(depth as f64);
    }
}

/// The way to the writer. Cheap to clone; every instance holds one.
#[derive(Debug, Clone)]
pub struct PersistHandle {
    tx: mpsc::Sender<PersistJob>,
    shared: Arc<Shared>,
}

impl PersistHandle {
    /// Queues `job` without waiting (the tick's way, R-ARCH-1). A full queue or a stopped writer
    /// refuses it with an `error` line and `ro_persist_rejected_total`, and gives it back.
    pub fn try_enqueue(&self, job: PersistJob) -> Result<(), PersistFull> {
        self.offer(job, true)
    }

    /// [`PersistHandle::try_enqueue`] without the `error` line on a refusal (the refusal is still
    /// counted): for a caller that offers the same refused job again and rate-limits its own line
    /// (the instance's waiting final saves, Task 29).
    pub fn try_enqueue_quiet(&self, job: PersistJob) -> Result<(), PersistFull> {
        self.offer(job, false)
    }

    fn offer(&self, job: PersistJob, log: bool) -> Result<(), PersistFull> {
        let result = match self.tx.try_send(job) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(job)) => Err(self.refuse(PersistFull::Full(Box::new(job)), log)),
            Err(TrySendError::Closed(job)) => {
                Err(self.refuse(PersistFull::Stopped(Box::new(job)), log))
            }
        };
        self.publish_depth();
        result
    }

    /// Queues `job`, waiting for room. Only outside the tick. Fails only when the writer has
    /// stopped.
    pub async fn enqueue(&self, job: PersistJob) -> Result<(), PersistFull> {
        let result = self
            .tx
            .send(job)
            .await
            .map_err(|SendError(job)| self.refuse(PersistFull::Stopped(Box::new(job)), true));
        self.publish_depth();
        result
    }

    /// Makes the writer commit every queued job and stop, at the latest `drain_deadline_s` after
    /// the first `drain` call (K94 P9). Returns the number of characters with a save that was not
    /// committed (each logged at `error`), also to a later call; [`WriterGone`] when the writer
    /// ended without a report.
    pub async fn drain(self) -> Result<usize, WriterGone> {
        self.drain_report().await.map(|report| report.unsaved.len())
    }

    /// [`Self::drain`] with the writer's whole report: the characters it left unsaved and those whose
    /// final save it committed once the drain was asked for (G-P8-28). The shutdown compares the
    /// players of an instance that did not stop in time with it.
    pub async fn drain_report(self) -> Result<DrainReport, WriterGone> {
        let deadline = deadline_after(self.shared.drain_deadline);
        self.shared.drain.send_if_modified(|at| {
            if at.is_none() {
                *at = Some(deadline);
                true
            } else {
                false
            }
        });
        let mut report = self.shared.report.clone();
        loop {
            let done = report.borrow_and_update().clone();
            if let Some(done) = done {
                return Ok(done);
            }
            if report.changed().await.is_err() {
                let done = report.borrow().clone();
                if let Some(done) = done {
                    return Ok(done);
                }
                tracing::error!(
                    target: LOG_TARGET,
                    "persistence writer is gone, its queued saves are lost"
                );
                return Err(WriterGone);
            }
        }
    }

    /// Whether the database is unreachable as far as the writer knows: its last attempt failed
    /// that way and none has succeeded since. The instance refuses new exchanges meanwhile
    /// (spec 11.4); a relaxed read, so it may lag one attempt.
    pub fn is_degraded(&self) -> bool {
        self.shared.outage.load(Ordering::Relaxed)
    }

    /// How long work has waited in the writer without an answer of the database (`persist/stall.rs`,
    /// K234 (3)); zero while nothing waits. A database that is gone, one that hangs and one that is
    /// full look the same here.
    pub fn stalled_for(&self) -> Duration {
        self.shared.stall.stalled_for()
    }

    /// [`Self::stalled_for`], also shown as the gauge `ro_persist_stalled_seconds`. The writer cannot
    /// show it itself: a statement that hangs holds it.
    pub fn publish_stall(&self) -> Duration {
        let stalled = self.stalled_for();
        self.shared.metrics.stalled.set(stalled.as_secs_f64());
        stalled
    }

    /// A handle without a writer: its jobs land in the returned receiver, which the caller reads
    /// (or drops: the handle then refuses with [`PersistFull::Stopped`]). Test and setup support:
    /// production code uses [`spawn_writer`].
    #[doc(hidden)]
    pub fn unattached(capacity: std::num::NonZeroUsize) -> (Self, mpsc::Receiver<PersistJob>) {
        let (tx, rx) = mpsc::channel(capacity.get());
        let (drain, _) = watch::channel(None);
        let (_, report) = watch::channel(None);
        let metrics = Metrics::register();
        let shared = Arc::new(Shared {
            drain,
            report,
            drain_deadline: Duration::ZERO,
            queued: AtomicUsize::new(0),
            outage: AtomicBool::new(false),
            stall: StallClock::default(),
            metrics,
        });
        (Self { tx, shared }, rx)
    }

    fn refuse(&self, refused: PersistFull, log: bool) -> PersistFull {
        let (counter, job) = match &refused {
            PersistFull::Full(job) => (&self.shared.metrics.rejected_full, job),
            PersistFull::Stopped(job) => (&self.shared.metrics.rejected_stopped, job),
        };
        counter.increment(1);
        if !log {
            return refused;
        }
        let character_id = job.character().0;
        let kind = job.kind().as_str();
        match refused {
            PersistFull::Full(_) => tracing::error!(
                target: LOG_TARGET,
                character_id,
                job = %kind,
                "persistence queue is full, save refused"
            ),
            PersistFull::Stopped(_) => tracing::error!(
                target: LOG_TARGET,
                character_id,
                job = %kind,
                "persistence writer has stopped, save refused"
            ),
        }
        refused
    }

    fn publish_depth(&self) {
        let channel = self.tx.max_capacity().saturating_sub(self.tx.capacity());
        self.shared.publish_depth(channel);
    }
}

/// Starts the writer task. The repositories are the only way to the database: `repo` writes the
/// character saves, `items` the item transactions. The clock measures the database latency
/// (R-ARCH-8). It refuses every payment to a social service ([`spawn_writer_with`]).
pub fn spawn_writer<R, I>(
    repo: Arc<R>,
    items: Arc<I>,
    cfg: PersistConfig,
    clock: Arc<dyn Clock>,
) -> (PersistHandle, JoinHandle<()>)
where
    R: CharacterRepo + 'static,
    I: ItemRepo + 'static,
{
    spawn_writer_with(repo, items, Arc::new(NoSocial), cfg, clock)
}

/// [`spawn_writer`] for a server with social services: `social` writes the payments to them (Phase 6
/// Task 4).
pub fn spawn_writer_with<R, I>(
    repo: Arc<R>,
    items: Arc<I>,
    social: Arc<dyn SocialCommit>,
    cfg: PersistConfig,
    clock: Arc<dyn Clock>,
) -> (PersistHandle, JoinHandle<()>)
where
    R: CharacterRepo + 'static,
    I: ItemRepo + 'static,
{
    let (tx, rx) = mpsc::channel(cfg.queue_capacity.get());
    let (drain_tx, drain_rx) = watch::channel(None);
    let (report_tx, report_rx) = watch::channel(None);
    let drain_deadline = Duration::from_secs(cfg.drain_deadline_s.get());
    let metrics = Metrics::register();
    let shared = Arc::new(Shared {
        drain: drain_tx,
        report: report_rx,
        drain_deadline,
        queued: AtomicUsize::new(0),
        outage: AtomicBool::new(false),
        stall: StallClock::default(),
        metrics: metrics.clone(),
    });
    shared.publish_depth(0);
    metrics.committed_at(clock.unix_millis());
    let initial = Duration::from_millis(cfg.retry_initial_ms.get());
    let writer = Writer {
        repo,
        items,
        social,
        clock,
        rx,
        open: true,
        closed: false,
        drain_rx,
        drain_signal: true,
        report_tx,
        final_saves: std::collections::BTreeSet::new(),
        deadline: None,
        drain_deadline,
        save_limit: Duration::from_secs(cfg.save_limit_s.get()),
        retry_wait: None,
        queues: Queues::default(),
        shared: shared.clone(),
        metrics,
        backoff: Backoff {
            initial,
            max: Duration::from_millis(cfg.retry_max_ms.get()).max(initial),
            next: initial,
        },
        max_contended: cfg.max_contended_attempts.get(),
        outage: false,
        capacity: cfg.queue_capacity.get(),
    };
    let task = tokio::spawn(writer.run());
    (PersistHandle { tx, shared }, task)
}

/// Waits for `sleep`; never completes without one (the `select!` guards keep it from being polled).
async fn wait(sleep: Option<&mut Pin<Box<Sleep>>>) {
    match sleep {
        Some(sleep) => sleep.as_mut().await,
        None => std::future::pending().await,
    }
}
