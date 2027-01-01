//! The writer's per-character queues: FIFO per character, coalescing of snapshots, no stale retry
//! (spec 11.4, K94 P10). Pure data; the writer task owns it alone (R-ARCH-3).
//!
//! Invariants:
//! - a character is in `turns` exactly when its queue is not empty, and at most once;
//! - only the last job of a queue can be a snapshot that a new save replaces: a new snapshot
//!   replaces a trailing snapshot, a new final save removes it, so a queue never holds two
//!   snapshots in a row; the replaced snapshot hands its item decrements (the uses kept in memory,
//!   K173 (1)) on to the save that replaces it;
//! - an item transaction is never coalesced, replaced or skipped, and it replaces nothing: it
//!   keeps its place among the character's jobs (spec 11.4 "transactions are never coalesced or
//!   skipped");
//! - a quest job (Phase 5 Task 8) behaves like an item transaction in this;
//! - `head_failed` / `head_contended` describe the head job only and are cleared when it leaves;
//! - a trade (Phase 4 Task 10) sits in the queues of both characters: the job in the first one's, a
//!   [`Work::Follow`] in the second one's. It runs once both are at the head of their queue, and leaves both
//!   at once. Jobs enter the queues in one global order, so the oldest job of all is always at the head of
//!   every queue it is in: no two trades wait for each other.
//!
//! The writer takes new jobs only between attempts, so the job being saved is never replaced
//! under it.

use super::{ItemTxnJob, JobKind, PersistJob, QuestJob, QuestJobFailure, SocialJob, TradeJob};
use crate::item::ItemTxnFailure;
use crate::social::{PaymentOutcome, SocialCommitted, SocialRecord, SocialRefusal, Ticket};
use crate::world::SaveCommitted;
use ro_db::{CharacterSnapshot, ItemTxnRecord, QuestJobRecord, SaveReport};
use ro_util::CharacterId;
use std::collections::{HashMap, VecDeque};
use tokio::sync::oneshot;

/// The `done` of a queued final save. Reports [`SaveCommitted::Failed`] when it is dropped without
/// a report (job dropped, drain deadline, writer gone).
#[derive(Debug)]
pub(super) struct SaveDone(Option<oneshot::Sender<SaveCommitted>>);

impl SaveDone {
    /// Reports how the final save ended. The receiver may be gone (its instance stopped).
    fn report(mut self, outcome: SaveCommitted) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(outcome);
        }
    }
}

impl Drop for SaveDone {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(SaveCommitted::Failed);
        }
    }
}

/// The `done` of a queued item transaction. Reports [`ItemTxnFailure::Lost`] when it is dropped
/// without a report (drain deadline, writer gone): whether the transaction committed is then
/// unknown to the instance, and the database decides.
#[derive(Debug)]
pub(super) struct ItemsDone(Option<oneshot::Sender<Result<(), ItemTxnFailure>>>);

impl ItemsDone {
    fn report(mut self, outcome: Result<(), ItemTxnFailure>) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(outcome);
        }
    }
}

impl Drop for ItemsDone {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(Err(ItemTxnFailure::Lost));
        }
    }
}

/// The `done` of a queued quest job. Reports [`QuestJobFailure::Lost`] when it is dropped without a
/// report.
#[derive(Debug)]
pub(super) struct QuestDone(Option<oneshot::Sender<Result<(), QuestJobFailure>>>);

impl QuestDone {
    fn report(mut self, outcome: Result<(), QuestJobFailure>) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(outcome);
        }
    }
}

impl Drop for QuestDone {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(Err(QuestJobFailure::Lost));
        }
    }
}

/// What a queued job writes.
#[derive(Debug, Clone)]
pub(super) enum Work {
    /// A character save.
    Save(Box<CharacterSnapshot>),
    /// An item transaction (boxed: its record carries the optional awakening and animal entry, clippy
    /// `large_enum_variant`).
    Items(Box<ItemTxnRecord>),
    /// An abandon or a reset of quests ([`PersistJob::Quest`]).
    Quest(QuestJobRecord),
    /// A fence of the character: nothing to write ([`PersistJob::Barrier`]).
    Barrier(CharacterId),
    /// The points of a detached stay ([`PersistJob::DetachedPoints`]).
    Points {
        /// Whose.
        character: CharacterId,
        /// What is added.
        points: ro_db::PointDelta,
        /// Where a zone transfer sent the player.
        exit: Option<ro_db::StayExit>,
    },
    /// A payment to a social service ([`PersistJob::Social`]).
    Social {
        /// Who pays.
        character: CharacterId,
        /// Both sides.
        record: SocialRecord,
    },
    /// A trade, in the queue of its first character (module documentation).
    Trade {
        /// Its number among the trades of the queues.
        seq: u64,
        /// Both sides (boxed: the largest job by far).
        record: Box<ro_db::TradeRecord>,
    },
    /// The place of trade `seq` in the queue of its second character: it writes nothing itself.
    Follow {
        /// The trade.
        seq: u64,
        /// The character of this queue.
        character: CharacterId,
    },
}

/// What a committed job wrote, for the one who waits for it.
#[derive(Debug)]
pub(super) enum Written {
    /// Nothing anybody has to be told.
    Nothing,
    /// A save, with the report of its quest part.
    Save(SaveReport),
    /// A payment to a social service: what it made.
    Social(SocialCommitted),
}

/// Who waits for the outcome of a queued job.
#[derive(Debug)]
pub(super) enum Reply {
    /// Nobody: a periodic snapshot.
    None,
    /// The instance of a snapshot that deletes premiums or has a quest part
    /// ([`PersistJob::NoticedSnapshot`]); dropped unless the snapshot commits.
    Committed(oneshot::Sender<SaveReport>),
    /// The leave report of a final save.
    Save(SaveDone),
    /// The instance of an item transaction.
    Items(ItemsDone),
    /// The instance and the service of a payment; each hears the end by itself, a drop included.
    Social(ItemsDone, Ticket),
    /// The instance of a quest job.
    Quest(QuestDone),
    /// The forwarder of a lost player's leave report ([`PersistJob::Barrier`]).
    Barrier(oneshot::Sender<()>),
}

/// A job in a character's queue.
#[derive(Debug)]
pub(super) struct Queued {
    pub(super) work: Work,
    reply: Reply,
}

impl Queued {
    pub(super) fn kind(&self) -> JobKind {
        match (&self.work, &self.reply) {
            (Work::Items(_) | Work::Trade { .. } | Work::Follow { .. }, _) => JobKind::ItemTxn,
            (Work::Social { .. }, _) => JobKind::Social,
            (Work::Quest(_), _) => JobKind::Quest,
            (Work::Barrier(_), _) => JobKind::Barrier,
            (Work::Save(_), Reply::Save(_)) | (Work::Points { .. }, _) => JobKind::FinalSave,
            (Work::Save(_), _) => JobKind::Snapshot,
        }
    }

    /// The character the job belongs to.
    pub(super) fn character(&self) -> CharacterId {
        match &self.work {
            Work::Save(snapshot) => snapshot.id,
            Work::Items(record) => record.character,
            Work::Quest(record) => record.character,
            Work::Barrier(character)
            | Work::Social { character, .. }
            | Work::Points { character, .. } => *character,
            Work::Trade { record, .. } => record.sides[0].character,
            Work::Follow { character, .. } => *character,
        }
    }

    /// A periodic snapshot: the only job a newer save may replace.
    fn is_plain_snapshot(&self) -> bool {
        self.kind() == JobKind::Snapshot
    }

    /// The job committed and wrote `written`.
    pub(super) fn report_committed(self, written: Written) {
        match self.reply {
            Reply::None => {}
            Reply::Save(done) => done.report(SaveCommitted::Saved),
            Reply::Items(done) => done.report(Ok(())),
            Reply::Quest(done) => done.report(Ok(())),
            // Without what was made only by a mistake of the writer: the ticket says "unknown".
            Reply::Social(done, ticket) => {
                done.report(Ok(()));
                if let Written::Social(made) = written {
                    ticket.end(PaymentOutcome::Committed(made));
                }
            }
            Reply::Committed(done) => {
                let report = match written {
                    Written::Save(report) => report,
                    Written::Nothing | Written::Social(_) => SaveReport::default(),
                };
                let _ = done.send(report);
            }
            Reply::Barrier(done) => {
                let _ = done.send(());
            }
        }
    }

    /// The database refused the quest job; nothing of it was written.
    pub(super) fn report_quest_refused(self, failure: QuestJobFailure) {
        if let Reply::Quest(done) = self.reply {
            done.report(Err(failure));
        }
    }

    /// The job was dropped after a database failure before its commit that will not pass.
    pub(super) fn report_dropped(self) {
        match self.reply {
            Reply::None | Reply::Committed(_) => {}
            Reply::Save(done) => done.report(SaveCommitted::Failed),
            Reply::Items(done) => done.report(Err(ItemTxnFailure::Database)),
            Reply::Social(done, ticket) => {
                done.report(Err(ItemTxnFailure::Database));
                ticket.refuse(SocialRefusal::Database);
            }
            Reply::Quest(done) => done.report(Err(QuestJobFailure::Database)),
            Reply::Barrier(done) => {
                let _ = done.send(());
            }
        }
    }

    /// Whether the job committed is unknown: its commit failed, or its task failed. An item
    /// transaction reports [`ItemTxnFailure::OutcomeUnknown`] (never retried, Task 15 review C1);
    /// a final save reports [`SaveCommitted::Failed`] as when it is dropped.
    pub(super) fn report_unknown(self) {
        match self.reply {
            Reply::None | Reply::Committed(_) => {}
            Reply::Save(done) => done.report(SaveCommitted::Failed),
            Reply::Items(done) => done.report(Err(ItemTxnFailure::OutcomeUnknown)),
            Reply::Social(done, ticket) => {
                done.report(Err(ItemTxnFailure::OutcomeUnknown));
                ticket.end(PaymentOutcome::Unknown);
            }
            Reply::Quest(done) => done.report(Err(QuestJobFailure::Lost)),
            Reply::Barrier(done) => {
                let _ = done.send(());
            }
        }
    }

    /// The database refused the item transaction (`failure`); nothing of it was written.
    pub(super) fn report_refused(self, failure: ItemTxnFailure) {
        match self.reply {
            Reply::Items(done) => done.report(Err(failure)),
            Reply::Barrier(done) => {
                let _ = done.send(());
            }
            // A save or a quest job is never refused this way; dropping the reply reports its
            // failure. A payment is refused with its own reason ([`Self::report_social_refused`]).
            Reply::None
            | Reply::Committed(_)
            | Reply::Save(_)
            | Reply::Quest(_)
            | Reply::Social(..) => {}
        }
    }

    /// The database refused a payment; nothing of it was written.
    pub(super) fn report_social_refused(self, reason: SocialRefusal) {
        if let Reply::Social(done, ticket) = self.reply {
            done.report(Err(ItemTxnFailure::Conflict));
            ticket.refuse(reason);
        }
    }
}

impl From<PersistJob> for Queued {
    fn from(job: PersistJob) -> Self {
        match job {
            PersistJob::Snapshot(snapshot) => Self {
                work: Work::Save(Box::new(snapshot)),
                reply: Reply::None,
            },
            PersistJob::NoticedSnapshot {
                snapshot,
                committed,
            } => Self {
                work: Work::Save(Box::new(snapshot)),
                reply: Reply::Committed(committed),
            },
            PersistJob::FinalSave { snapshot, done } => Self {
                work: Work::Save(Box::new(snapshot)),
                reply: Reply::Save(SaveDone(Some(done))),
            },
            PersistJob::ItemTxn(ItemTxnJob { record, done }) => Self {
                work: Work::Items(Box::new(record)),
                reply: Reply::Items(ItemsDone(Some(done))),
            },
            PersistJob::Social(SocialJob {
                character,
                record,
                done,
                mut ticket,
            }) => {
                // The writer has it: from here on a drop no longer means that nothing was written.
                ticket.sent();
                Self {
                    work: Work::Social { character, record },
                    reply: Reply::Social(ItemsDone(Some(done)), ticket),
                }
            }
            PersistJob::Quest(QuestJob { record, done }) => Self {
                work: Work::Quest(record),
                reply: Reply::Quest(QuestDone(Some(done))),
            },
            PersistJob::Barrier { character, done } => Self {
                work: Work::Barrier(character),
                reply: Reply::Barrier(done),
            },
            PersistJob::DetachedPoints {
                character,
                points,
                exit,
                done,
            } => Self {
                work: Work::Points {
                    character,
                    points,
                    exit,
                },
                reply: Reply::Save(SaveDone(Some(done))),
            },
            // The leader's part; `Queues::push` numbers it and queues its follower.
            PersistJob::Trade(job) => {
                let TradeJob { record, done } = *job;
                Self {
                    work: Work::Trade {
                        seq: 0,
                        record: Box::new(record),
                    },
                    reply: Reply::Items(ItemsDone(Some(done))),
                }
            }
        }
    }
}

/// A snapshot the newer save `newer` replaces hands on what it took from the player and only a save
/// writes, or it would be lost: the item decrements (K173 (1)), summed per stack and place, the older
/// first, one decrement per stack and none written twice; and the points earned (Phase 6 Task 12).
fn hand_on_differences(replaced: Queued, newer: &mut Queued) {
    let (Work::Save(replaced), Work::Save(newer)) = (replaced.work, &mut newer.work) else {
        return;
    };
    newer.points = match (replaced.points, newer.points) {
        (Some(older), Some(newer)) => Some(older.then(newer)),
        (older, newer) => newer.or(older),
    };
    if replaced.item_decrements.is_empty() {
        return;
    }
    let mut merged = replaced.item_decrements;
    for d in newer.item_decrements.drain(..) {
        match merged
            .iter_mut()
            .find(|m| m.serial == d.serial && m.at == d.at)
        {
            Some(m) => m.by = m.by.saturating_add(d.by),
            None => merged.push(d),
        }
    }
    newer.item_decrements = merged;
}

/// What happened to a queued job when a new job of its character arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pushed {
    /// Appended; nothing was replaced.
    Appended,
    /// A queued snapshot that was not yet attempted was replaced (coalesced).
    Coalesced,
    /// The head snapshot, whose last attempt failed and which waited for its retry, was replaced
    /// by the newer job: the old retry is dropped (K94 P10).
    SupersededFailedRetry,
}

#[derive(Debug, Default)]
struct CharacterQueue {
    jobs: VecDeque<Queued>,
    /// The head job's last attempt failed transiently.
    head_failed: bool,
    /// Failed attempts of the head job with a contended error.
    head_contended: u32,
}

/// The queues of every character with work, and the order in which characters take turns.
#[derive(Debug, Default)]
pub(super) struct Queues {
    by_character: HashMap<CharacterId, CharacterQueue>,
    /// Characters with work, the one to save next first.
    turns: VecDeque<CharacterId>,
    /// Jobs in all queues.
    len: usize,
    /// The number of the last trade queued.
    trades: u64,
}

impl Queues {
    /// Jobs waiting in all queues.
    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Queues `job` behind the jobs of its character, coalescing as the module documentation says.
    pub(super) fn push(&mut self, job: PersistJob) -> Pushed {
        if let PersistJob::Trade(trade) = job {
            self.push_trade(trade);
            return Pushed::Appended;
        }
        let mut job = Queued::from(job);
        let id = job.character();
        let queue = self.by_character.entry(id).or_default();
        if queue.jobs.is_empty() {
            self.turns.push_back(id);
        }
        let mut pushed = Pushed::Appended;
        // Only a save replaces a trailing snapshot; an item transaction replaces nothing.
        let is_save = matches!(job.work, Work::Save(_));
        if is_save && matches!(queue.jobs.back(), Some(q) if q.is_plain_snapshot()) {
            // The trailing snapshot gives way to the newer state (a snapshot replaces it, a final
            // save carries a newer state).
            if queue.jobs.len() == 1 && queue.head_failed {
                queue.head_failed = false;
                queue.head_contended = 0;
                pushed = Pushed::SupersededFailedRetry;
            } else {
                pushed = Pushed::Coalesced;
            }
            if let Some(replaced) = queue.jobs.pop_back() {
                hand_on_differences(replaced, &mut job);
            }
            self.len = self.len.saturating_sub(1);
        }
        queue.jobs.push_back(job);
        self.len = self.len.saturating_add(1);
        pushed
    }

    /// The job to attempt next: the head of the first character in turn order whose head may run
    /// ([`Self::runnable`]), and whether its last attempt failed (the attempt is then a retry).
    pub(super) fn next(&self) -> Option<(&Queued, bool)> {
        let id = self.turns.iter().find(|id| self.runnable(**id))?;
        let queue = self.by_character.get(id)?;
        Some((queue.jobs.front()?, queue.head_failed))
    }

    /// Removes the head job of `id` (committed, or dropped) and puts the character, if it has more
    /// work, at the back of the turn order.
    pub(super) fn pop_head(&mut self, id: CharacterId) -> Option<Queued> {
        let queue = self.by_character.get_mut(&id)?;
        let job = queue.jobs.pop_front();
        // A trade leaves the queue of its second character with it.
        if let Some(Queued {
            work: Work::Trade { seq, record },
            ..
        }) = &job
        {
            let (seq, follower) = (*seq, record.sides[1].character);
            self.pop_follow(follower, seq);
        }
        let Some(queue) = self.by_character.get_mut(&id) else {
            return job;
        };
        queue.head_failed = false;
        queue.head_contended = 0;
        if job.is_some() {
            self.len = self.len.saturating_sub(1);
        }
        let more = !queue.jobs.is_empty();
        if !more {
            self.by_character.remove(&id);
        }
        self.requeue(id, more);
        job
    }

    /// The head job of `id` is a save whose commit failed, so it may have committed (K173 (1)): its
    /// item decrements and its points are dropped, so its retry does not write them twice. Whether it
    /// had any. The points of a detached stay are emptied the same way: its retry writes only its exit, if it has one, and
    /// reports.
    pub(super) fn strip_head_differences(&mut self, id: CharacterId) -> bool {
        let Some(head) = self
            .by_character
            .get_mut(&id)
            .and_then(|queue| queue.jobs.front_mut())
        else {
            return false;
        };
        let snapshot = match &mut head.work {
            Work::Save(snapshot) => snapshot,
            Work::Points { points, .. } => {
                let had = !points.is_empty();
                *points = ro_db::PointDelta::none(points.period);
                return had;
            }
            _ => return false,
        };
        let had = !snapshot.item_decrements.is_empty() || snapshot.points.is_some();
        snapshot.item_decrements.clear();
        snapshot.points = None;
        had
    }

    /// Marks the head job of `id` as failed transiently (`contended` counts towards the cap): it
    /// stays at the head of its character's queue and the character goes to the back of the turn
    /// order, so one failing row does not stall the others. Returns the contended failures of the
    /// head job so far.
    pub(super) fn fail_head(&mut self, id: CharacterId, contended: bool) -> u32 {
        let Some(queue) = self.by_character.get_mut(&id) else {
            return 0;
        };
        queue.head_failed = true;
        if contended {
            queue.head_contended = queue.head_contended.saturating_add(1);
        }
        let count = queue.head_contended;
        self.requeue(id, true);
        count
    }

    /// Takes `id` out of the turn order and, if it still has work, appends it.
    fn requeue(&mut self, id: CharacterId, has_work: bool) {
        if let Some(at) = self.turns.iter().position(|t| *t == id) {
            self.turns.remove(at);
        }
        if has_work {
            self.turns.push_back(id);
        }
    }

    /// Empties every queue (the drain deadline passed): each character with work and the kinds of
    /// its jobs, in turn order. The jobs are dropped (a final save's `done` reports `Failed`).
    pub(super) fn take_unsaved(&mut self) -> Vec<(CharacterId, Vec<JobKind>)> {
        let mut unsaved = Vec::with_capacity(self.turns.len());
        for id in self.turns.drain(..) {
            if let Some(queue) = self.by_character.remove(&id) {
                unsaved.push((id, queue.jobs.iter().map(Queued::kind).collect()));
            }
        }
        self.by_character.clear();
        self.len = 0;
        unsaved
    }
}

#[path = "queue/trade.rs"]
mod trade;
