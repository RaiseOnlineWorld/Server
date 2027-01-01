//! The writer task: takes jobs from the queue, writes them with retries and backoff, and drains
//! at shutdown.

use super::{Metrics, Shared, wait};
use crate::item::ItemTxnFailure;
use crate::persist::queue::{Pushed, Queues, Work, Written};
use crate::persist::{DrainReport, JobKind, LOG_TARGET, PersistJob, QuestJobFailure};
use crate::social::{SocialCommit, SocialRefusal};
use ro_db::{
    CharacterRepo, DbError, Failure, ItemRepo, ItemRepoError, QuestJobError, SocialRepoError,
};
use ro_util::{CharacterId, Clock, ItemSerial};
use std::collections::BTreeSet;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, Sleep};

/// Capped exponential backoff between attempts while saves fail transiently.
#[derive(Debug)]
pub(super) struct Backoff {
    pub(super) initial: Duration,
    pub(super) max: Duration,
    pub(super) next: Duration,
}

impl Backoff {
    fn next_delay(&mut self) -> Duration {
        let delay = self.next;
        self.next = delay.saturating_mul(2).min(self.max);
        delay
    }

    fn reset(&mut self) {
        self.next = self.initial;
    }
}

/// How one attempt of a job failed.
pub(super) enum JobError {
    /// The database failed before a commit: retried or dropped by its [`Failure`] class.
    Db(DbError),
    /// The database refused an item transaction: its answer, never retried.
    Refused(ItemTxnFailure, ItemRepoError),
    /// The commit of an item transaction failed: the database may hold it or not. Never retried,
    /// since its gold and decrements are relative (Task 15 review C1).
    OutcomeUnknown(ItemRepoError),
    /// The database refused a payment to a social service: its answer, never retried (Phase 6 Task 4).
    SocialRefused(SocialRepoError),
    /// The database refused a quest job: its answer, never retried.
    QuestRefused(QuestJobFailure, QuestJobError),
}

impl From<SocialRepoError> for JobError {
    fn from(error: SocialRepoError) -> Self {
        match error {
            SocialRepoError::Db(error) => Self::Db(error),
            SocialRepoError::OutcomeUnknown(error) => {
                Self::OutcomeUnknown(ItemRepoError::OutcomeUnknown(error))
            }
            refused @ (SocialRepoError::Conflict(_)
            | SocialRepoError::NameTaken
            | SocialRepoError::SerialTaken(_)) => Self::SocialRefused(refused),
        }
    }
}

impl From<QuestJobError> for JobError {
    fn from(error: QuestJobError) -> Self {
        match error {
            // Also a lost commit answer: the job may run twice (`ro_db::QuestJobRecord`).
            QuestJobError::Db(error) => Self::Db(error),
            QuestJobError::Owed(_) => Self::QuestRefused(QuestJobFailure::Owed, error),
            QuestJobError::Conflict(_) | QuestJobError::NoQuests => {
                Self::QuestRefused(QuestJobFailure::Refused, error)
            }
        }
    }
}

impl From<ItemRepoError> for JobError {
    fn from(error: ItemRepoError) -> Self {
        match error {
            ItemRepoError::Db(error) => Self::Db(error),
            ItemRepoError::OutcomeUnknown(_) => Self::OutcomeUnknown(error),
            ItemRepoError::Conflict(_) => Self::Refused(ItemTxnFailure::Conflict, error),
            ItemRepoError::NameTaken => Self::Refused(ItemTxnFailure::NameTaken, error),
            ItemRepoError::SoldOut => Self::Refused(ItemTxnFailure::SoldOut, error),
            ItemRepoError::AccountQuests => Self::Refused(ItemTxnFailure::AccountQuests, error),
            ItemRepoError::SerialTaken(serial) => {
                Self::Refused(ItemTxnFailure::SerialTaken(ItemSerial(serial)), error)
            }
        }
    }
}

pub(super) struct Writer<R, I> {
    pub(super) repo: Arc<R>,
    pub(super) items: Arc<I>,
    pub(super) social: Arc<dyn SocialCommit>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) rx: mpsc::Receiver<PersistJob>,
    /// The channel may still deliver jobs.
    pub(super) open: bool,
    /// The writer closed the channel to finish a drain.
    pub(super) closed: bool,
    pub(super) drain_rx: watch::Receiver<Option<Instant>>,
    /// The drain signal still has senders (handles).
    pub(super) drain_signal: bool,
    pub(super) report_tx: watch::Sender<Option<DrainReport>>,
    /// The characters whose final save committed once the drain was asked for (G-P8-28); empty
    /// before.
    pub(super) final_saves: BTreeSet<CharacterId>,
    /// Set once a drain started.
    pub(super) deadline: Option<Pin<Box<Sleep>>>,
    pub(super) drain_deadline: Duration,
    /// How long one job may wait for the database's answer (`save_limit_s`, G-P8-26).
    pub(super) save_limit: Duration,
    pub(super) retry_wait: Option<Pin<Box<Sleep>>>,
    pub(super) queues: Queues,
    pub(super) shared: Arc<Shared>,
    pub(super) metrics: Metrics,
    pub(super) backoff: Backoff,
    pub(super) max_contended: u32,
    /// The last attempt failed with the database unreachable (the first failure is logged at
    /// `error`, the recovery at `info`).
    pub(super) outage: bool,
    /// The most jobs the per-character queues take from the channel (`queue_capacity`, G-P8-27): beyond it
    /// the jobs stay in the channel, which fills, so a database that does not answer makes the instances'
    /// offers refused instead of growing the writer's memory. A drain still takes everything.
    pub(super) capacity: usize,
}

impl<R: CharacterRepo + 'static, I: ItemRepo + 'static> Writer<R, I> {
    pub(super) async fn run(mut self) {
        let unsaved = self.work().await;
        self.shared.queued.store(0, Ordering::Relaxed);
        self.metrics.depth.set(0.0);
        self.shared.stall.work_waits(false);
        let report = DrainReport {
            unsaved,
            final_saves: std::mem::take(&mut self.final_saves),
        };
        self.report_tx.send_replace(Some(report));
    }

    /// Runs until the drain ends; returns the characters left unsaved.
    async fn work(&mut self) -> Vec<CharacterId> {
        loop {
            self.absorb();
            self.notice_drain();
            self.publish_depth();
            if let Some(deadline) = self.deadline.as_ref() {
                if deadline.is_elapsed() {
                    self.rx.close();
                    self.open = false;
                    while let Ok(job) = self.rx.try_recv() {
                        self.accept(job);
                    }
                    return self.give_up();
                }
                if self.queues.is_empty() {
                    if !self.closed {
                        self.close_channel().await;
                        continue;
                    }
                    tracing::info!(target: LOG_TARGET, "persistence queue drained");
                    return Vec::new();
                }
            }
            if self.retry_wait.is_none() && !self.queues.is_empty() {
                self.attempt().await;
                continue;
            }
            self.idle().await;
        }
    }

    /// Whether the per-character queues take another job from the channel (`capacity`).
    fn has_room(&self) -> bool {
        self.queues.len() < self.capacity
    }

    /// Takes the jobs already in the channel, as long as the queues have room. A channel without senders
    /// starts a drain (the server is going away without one).
    fn absorb(&mut self) {
        while self.open && self.has_room() {
            match self.rx.try_recv() {
                Ok(job) => self.accept(job),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.open = false;
                    self.start_drain(deadline_after(self.drain_deadline));
                }
            }
        }
    }

    /// Refuses new jobs, then takes every job still buffered or being sent (bounded: no new send
    /// can start). Raced against the deadline.
    async fn close_channel(&mut self) {
        self.rx.close();
        self.closed = true;
        loop {
            tokio::select! {
                biased;
                () = wait(self.deadline.as_mut()) => return,
                job = self.rx.recv() => match job {
                    Some(job) => self.accept(job),
                    None => {
                        self.open = false;
                        return;
                    }
                },
            }
        }
    }

    /// Waits for a job, the end of the retry backoff, a drain request or the drain deadline.
    async fn idle(&mut self) {
        tokio::select! {
            job = self.rx.recv(), if self.open && !self.closed && self.has_room() => match job {
                Some(job) => self.accept(job),
                None => {
                    self.open = false;
                    self.start_drain(deadline_after(self.drain_deadline));
                }
            },
            () = wait(self.retry_wait.as_mut()), if self.retry_wait.is_some() => {
                self.retry_wait = None;
            }
            () = wait(self.deadline.as_mut()), if self.deadline.is_some() => {}
            changed = self.drain_rx.changed(), if self.deadline.is_none() && self.drain_signal => {
                if changed.is_err() {
                    self.drain_signal = false;
                }
            }
            // Unreachable by the loop's state (without a deadline the channel is open, and full queues
            // are not empty, so they reach this wait only while a retry waits), but
            // `select!` panics when every branch is disabled and it has no `else`; a drain is the
            // safe way out.
            else => self.start_drain(deadline_after(self.drain_deadline)),
        }
    }

    fn accept(&mut self, job: PersistJob) {
        let character_id = job.character().0;
        let kind = job.kind();
        if self.queues.push(job) == Pushed::SupersededFailedRetry {
            self.metrics.superseded.increment(1);
            tracing::warn!(
                target: LOG_TARGET,
                character_id,
                dropped = "snapshot",
                by = %kind.as_str(),
                "failed snapshot superseded by a newer save, its retry is dropped"
            );
        }
    }

    /// Starts the drain if a handle asked for one.
    fn notice_drain(&mut self) {
        if self.deadline.is_some() || !self.drain_signal {
            return;
        }
        let requested = *self.drain_rx.borrow_and_update();
        if let Some(at) = requested {
            self.start_drain(at);
        }
    }

    /// A drain was asked for: by a handle, or by the last handle going away.
    fn drain_asked(&self) -> bool {
        self.deadline.is_some() || self.drain_rx.borrow().is_some()
    }

    fn start_drain(&mut self, at: Instant) {
        if self.deadline.is_some() {
            return;
        }
        tracing::info!(
            target: LOG_TARGET,
            pending = self.queues.len(),
            deadline_s = self.drain_deadline.as_secs(),
            "draining the persistence queue"
        );
        self.deadline = Some(Box::pin(tokio::time::sleep_until(at)));
    }

    /// Attempts the next save in its own task, raced against a drain request, the deadline and the
    /// save limit. Changes the queues only after the save returned or reached the limit, so a save
    /// the deadline interrupts stays queued (and is reported unsaved).
    pub(super) async fn attempt(&mut self) {
        let Some((job, retry)) = self.queues.next() else {
            return;
        };
        let work = job.work.clone();
        let kind = job.kind();
        let id = job.character();
        let character_id = id.0;
        if retry {
            self.metrics.retries.increment(1);
        }
        let repo = Arc::clone(&self.repo);
        let items = Arc::clone(&self.items);
        let social = Arc::clone(&self.social);
        let started = self.clock.now();
        let mut save = tokio::spawn(async move {
            let written = match work {
                Work::Save(snapshot) => {
                    Written::Save(repo.save_snapshot(&snapshot).await.map_err(JobError::Db)?)
                }
                Work::Items(record) => {
                    items.apply_txn(&record).await?;
                    Written::Nothing
                }
                Work::Trade { record, .. } => {
                    items.apply_trade(&record).await?;
                    Written::Nothing
                }
                Work::Quest(record) => {
                    repo.run_quest_job(&record).await?;
                    Written::Nothing
                }
                Work::Points {
                    character,
                    points,
                    exit,
                } => {
                    repo.end_detached_stay(character, &points, exit.as_ref())
                        .await
                        .map_err(JobError::Db)?;
                    Written::Nothing
                }
                Work::Social { record, .. } => Written::Social(social.commit(record).await?),
                // Never the next job (`Queues::next`); nothing to write.
                Work::Follow { .. } => Written::Nothing,
                // A fence writes nothing: it ends once every earlier job of its character did.
                Work::Barrier(_) => Written::Nothing,
            };
            Ok::<_, JobError>(written)
        });
        let mut limit = Box::pin(tokio::time::sleep(self.save_limit));
        let joined = loop {
            tokio::select! {
                biased;
                // Aborting drops the save's future, but a commit the database already received
                // may still land after `give_up` reported this final save `Failed` and so let its
                // character go (shutdown only; the next entry loads what the database holds).
                () = wait(self.deadline.as_mut()), if self.deadline.is_some() => {
                    save.abort();
                    return;
                }
                changed = self.drain_rx.changed(), if self.deadline.is_none() && self.drain_signal => {
                    if changed.is_ok() {
                        self.notice_drain();
                    } else {
                        self.drain_signal = false;
                    }
                }
                joined = &mut save => break joined,
                // After the save: one that ends at the limit counts as answered.
                () = &mut limit => {
                    save.abort();
                    self.no_answer(id, kind);
                    return;
                }
            }
        };
        let took = self.clock.now().saturating_duration_since(started);
        self.metrics.latency.record(took.as_secs_f64());
        let error = match joined {
            Ok(Ok(written)) => {
                // A fence never asked the database (Phase 8 Task 11): it ends no outage.
                if kind != JobKind::Barrier {
                    self.reachable();
                    self.backoff.reset();
                }
                if let Some(job) = self.queues.pop_head(id) {
                    self.metrics
                        .count_commit(&job.work, self.clock.unix_millis());
                    // G-P8-28: the shutdown's authority on a player of an instance that did not
                    // stop in time. Before the drain a final save belongs to an earlier leave.
                    if job.kind() == JobKind::FinalSave && self.drain_asked() {
                        self.final_saves.insert(job.character());
                    }
                    job.report_committed(written);
                }
                return;
            }
            // Another request was first, or the service's memory is behind: the service answers.
            Ok(Err(JobError::SocialRefused(error))) => {
                self.reachable();
                self.backoff.reset();
                self.metrics.refused.increment(1);
                tracing::info!(target: LOG_TARGET, character_id, %error, "social payment refused");
                if let Some(job) = self.queues.pop_head(id) {
                    job.report_social_refused(SocialRefusal::from(&error));
                }
                return;
            }
            Ok(Err(JobError::QuestRefused(failure, error))) => {
                self.reachable();
                self.backoff.reset();
                if failure == QuestJobFailure::Owed {
                    tracing::info!(
                        target: LOG_TARGET,
                        character_id,
                        %error,
                        "quest reset waits for the save of a quest's points"
                    );
                } else {
                    tracing::error!(
                        target: LOG_TARGET,
                        character_id,
                        %error,
                        "quest job refused as a conflict, nothing was written"
                    );
                }
                if let Some(job) = self.queues.pop_head(id) {
                    job.report_quest_refused(failure);
                }
                return;
            }
            // The database answered: the transaction does not fit what is stored. Nothing was
            // written and a retry would be refused again, so the instance gets the answer.
            Ok(Err(JobError::Refused(failure, error))) => {
                self.reachable();
                self.backoff.reset();
                self.metrics.refused.increment(1);
                if matches!(failure, ItemTxnFailure::SerialTaken(_)) {
                    // K58: practically impossible; one points to a broken random source.
                    tracing::warn!(
                        target: LOG_TARGET,
                        character_id,
                        %error,
                        "item transaction refused: a new serial is taken"
                    );
                } else if matches!(failure, ItemTxnFailure::NameTaken) {
                    // The answer to a player's wish, no fault of the server.
                    tracing::info!(
                        target: LOG_TARGET,
                        character_id,
                        "name change refused: another character has the name"
                    );
                } else if matches!(failure, ItemTxnFailure::SoldOut) {
                    // Another buyer took the last piece first: no fault of the server.
                    tracing::info!(
                        target: LOG_TARGET,
                        character_id,
                        "web shop purchase refused: the product is sold out"
                    );
                } else if matches!(failure, ItemTxnFailure::AccountQuests) {
                    tracing::info!(
                        target: LOG_TARGET,
                        character_id,
                        "nation change refused: another character of the account has an unfinished quest"
                    );
                } else {
                    tracing::error!(
                        target: LOG_TARGET,
                        character_id,
                        %error,
                        "item transaction refused as a conflict, nothing was written"
                    );
                }
                if let Some(job) = self.queues.pop_head(id) {
                    job.report_refused(failure);
                }
                return;
            }
            // The connection may have broken after the database committed: running the same
            // transaction again could apply its gold and decrements twice, so it is answered as
            // unknown and the instance disconnects the player (its next entry loads what the
            // database decided).
            Ok(Err(JobError::OutcomeUnknown(error))) => {
                self.metrics.outcome_unknown.increment(1);
                tracing::error!(
                    target: LOG_TARGET,
                    character_id,
                    %error,
                    "item transaction commit failed, its outcome is unknown; it is not run again"
                );
                if let Some(job) = self.queues.pop_head(id) {
                    job.report_unknown();
                }
                return;
            }
            Ok(Err(JobError::Db(error))) => {
                // K173 (1): a save whose commit failed may hold its decrements already; its retry
                // writes the rest of the save without them (at most once: a decrement that did not
                // commit is a use given back, never one taken twice). The same for the points it
                // added (Phase 6 Task 12): at most those since the save before are lost.
                if matches!(error, DbError::CommitUnknown(_))
                    && self.queues.strip_head_differences(id)
                {
                    tracing::error!(
                        target: LOG_TARGET,
                        character_id,
                        job = %kind.as_str(),
                        %error,
                        "save commit failed, its outcome is unknown; its item decrements are not written again, nor its points"
                    );
                }
                error
            }
            Err(join) => {
                self.metrics.panicked.increment(1);
                tracing::error!(
                    target: LOG_TARGET,
                    character_id,
                    job = %kind.as_str(),
                    panicked = join.is_panic(),
                    "save task failed and the save was dropped"
                );
                // Whether an item transaction committed before its task failed is unknown.
                if let Some(job) = self.queues.pop_head(id) {
                    job.report_unknown();
                }
                return;
            }
        };
        match error.failure() {
            Failure::Unreachable => {
                self.metrics.unreachable.increment(1);
                if self.outage {
                    tracing::debug!(
                        target: LOG_TARGET,
                        character_id,
                        job = %kind.as_str(),
                        %error,
                        "save failed again, retrying"
                    );
                } else {
                    self.outage = true;
                    self.shared.outage.store(true, Ordering::Relaxed);
                    tracing::error!(
                        target: LOG_TARGET,
                        character_id,
                        job = %kind.as_str(),
                        %error,
                        "save failed, database unreachable; retrying with backoff"
                    );
                }
                self.queues.fail_head(id, false);
                self.retry_later();
            }
            Failure::Contended => {
                self.metrics.contended.increment(1);
                let attempts = self.queues.fail_head(id, true);
                if attempts >= self.max_contended {
                    tracing::error!(
                        target: LOG_TARGET,
                        character_id,
                        job = %kind.as_str(),
                        attempts,
                        %error,
                        "save failed on a contended row too often and was dropped"
                    );
                    // The dropped job has no retry due, so the next job waits for no backoff
                    // (G-Q-35).
                    self.drop_head(id);
                } else {
                    tracing::warn!(
                        target: LOG_TARGET,
                        character_id,
                        job = %kind.as_str(),
                        attempts,
                        %error,
                        "save failed on a contended row, retrying"
                    );
                    self.retry_later();
                }
            }
            Failure::Permanent => {
                self.metrics.permanent.increment(1);
                tracing::error!(
                    target: LOG_TARGET,
                    character_id,
                    job = %kind.as_str(),
                    %error,
                    "save failed and was dropped"
                );
                self.drop_head(id);
            }
        }
    }

    /// The head job of `id` got no answer within the save limit (G-P8-26). Its commit may have
    /// reached the database, so it ends as an unknown outcome, never as a failure before the commit
    /// (spec 11.4): an item transaction or a trade is answered as unknown and never run again (Task 15
    /// review C1); a save is tried again without its item decrements (K173 (1)), with the backoff of
    /// an unreachable database and never capped as a contended one. The database did not answer, so
    /// the outage is noted and new exchanges are refused until it answers (G-P8-27). The stall goes
    /// on: no answer came.
    fn no_answer(&mut self, id: CharacterId, kind: JobKind) {
        let character_id = id.0;
        let limit_s = self.save_limit.as_secs();
        self.metrics.timed_out.increment(1);
        self.outage = true;
        self.shared.outage.store(true, Ordering::Relaxed);
        match kind {
            JobKind::Snapshot | JobKind::FinalSave => {
                // Its points too (Phase 6 Task 12): written as differences, they would count twice.
                let _ = self.queues.strip_head_differences(id);
                tracing::error!(
                    target: LOG_TARGET,
                    character_id,
                    job = %kind.as_str(),
                    limit_s,
                    "save got no answer of the database within the save limit, its outcome is unknown; it is tried again without its item decrements and points"
                );
                self.queues.fail_head(id, false);
                self.retry_later();
            }
            JobKind::ItemTxn | JobKind::Social | JobKind::Quest | JobKind::Barrier => {
                tracing::error!(
                    target: LOG_TARGET,
                    character_id,
                    job = %kind.as_str(),
                    limit_s,
                    "item transaction got no answer of the database within the save limit, its outcome is unknown; it is not run again"
                );
                if let Some(job) = self.queues.pop_head(id) {
                    job.report_unknown();
                }
            }
        }
    }

    /// Drops the head job of `id`; a final save reports `Failed`, an item transaction
    /// [`ItemTxnFailure::Database`].
    fn drop_head(&mut self, id: CharacterId) {
        if let Some(job) = self.queues.pop_head(id) {
            job.report_dropped();
        }
    }

    /// The database answered a statement: an outage, if one was noted, is over.
    fn reachable(&mut self) {
        self.shared.stall.answered();
        if self.outage {
            self.outage = false;
            self.shared.outage.store(false, Ordering::Relaxed);
            tracing::info!(target: LOG_TARGET, "database reachable again, saves resumed");
        }
    }

    fn retry_later(&mut self) {
        let delay = self.backoff.next_delay();
        self.retry_wait = Some(Box::pin(tokio::time::sleep(delay)));
    }

    /// The drain deadline passed: one `error` line per character with a save not committed, and
    /// the characters. The jobs are dropped; their final saves report `Failed`, even one whose
    /// aborted save may still commit (see `attempt`).
    fn give_up(&mut self) -> Vec<CharacterId> {
        let unsaved = self.queues.take_unsaved();
        for (id, kinds) in &unsaved {
            log_unsaved(id.0, kinds);
        }
        let count = unsaved.len();
        self.metrics
            .unsaved_at_shutdown
            .increment(u64::try_from(count).unwrap_or(u64::MAX));
        tracing::error!(
            target: LOG_TARGET,
            unsaved = count,
            deadline_s = self.drain_deadline.as_secs(),
            "persistence drain stopped at its deadline"
        );
        unsaved.into_iter().map(|(id, _)| id).collect()
    }

    pub(super) fn publish_depth(&self) {
        self.shared
            .queued
            .store(self.queues.len(), Ordering::Relaxed);
        self.shared.stall.work_waits(!self.queues.is_empty());
        self.shared.publish_depth(self.rx.len());
    }
}

/// One `error` line per character not saved at shutdown: character id and job kinds, never values
/// (spec 11.4).
fn log_unsaved(character_id: i64, kinds: &[JobKind]) {
    let jobs = kinds
        .iter()
        .map(|k| k.as_str())
        .collect::<Vec<_>>()
        .join(",");
    tracing::error!(
        target: LOG_TARGET,
        character_id,
        jobs = %jobs,
        "character not saved at shutdown"
    );
}

/// The instant `after` from now on tokio's clock (saturating far in the future, as `sleep` does).
pub(super) fn deadline_after(after: Duration) -> Instant {
    tokio::time::sleep(after).deadline()
}
