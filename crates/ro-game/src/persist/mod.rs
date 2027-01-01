//! The persistence queue (spec 11.4, R-ARCH-7): character saves leave the tick through a bounded
//! queue and one writer task commits them, so the tick never waits for the database (R-ARCH-1).
//!
//! - **Enqueue.** The tick uses [`PersistHandle::try_enqueue`]: a full queue refuses the job with
//!   an `error` line and `ro_persist_rejected_total`, never a wait, and hands the job back
//!   ([`PersistFull`]). The instance (Task 29) keeps a refused final save and offers it again on
//!   the next ticks with [`PersistHandle::try_enqueue_quiet`] (counted, its own line rate-limited
//!   to one per second per character); it never opens the handover barrier for it, since older
//!   saves of the character may still be queued. Code outside the tick may use
//!   [`PersistHandle::enqueue`], which waits.
//! - **Per-character order** (`queue.rs`). The writer keeps one FIFO per character and runs one
//!   save at a time; characters take turns. A snapshot coalesces with a queued snapshot of the
//!   same character (the newer state wins), and a final save drops the snapshot queued before it
//!   (it carries a newer state). A final save is never coalesced or dropped by the queue: every
//!   final save is attempted, in order.
//! - **Retry** (`writer.rs`), by [`ro_db::Failure`]:
//!   - `Unreachable` (server down, connection lost, pool timeout): the job stays at the head of its
//!     character's queue, the character goes to the back of the turn order, and the writer waits a
//!     capped exponential backoff (`retry_initial_ms` doubling up to `retry_max_ms`, reset by any
//!     success) before the next attempt; retried for as long as the writer runs.
//!   - `Contended` (statement timeout, serialization failure, deadlock, unexpected driver message,
//!     which may be specific to the row): retried the same way, at most `max_contended_attempts`
//!     attempts; then dropped with an `error` line.
//!   - `Permanent` (a constraint the row breaks, a deleted character): dropped with an `error` line;
//!     retrying would block the character's later saves for ever.
//!
//!   Moving a failing character to the back keeps one row from stalling every other character.
//!   A failed snapshot is never retried over a newer one (K94 P10): a newer snapshot or final save
//!   of the character replaces it and the dropped retry is logged at `warn`.
//! - **Item transactions** (Phase 3 Task 15). [`PersistJob::ItemTxn`] is applied by the item
//!   repository in one database transaction and answered on its `done`. It keeps its place in its
//!   character's FIFO and is never coalesced. A conflict or a taken serial is the database's
//!   answer, not a failure of the writer: it is reported and not retried. A database failure
//!   before the commit rolled the transaction back: it is retried or dropped by the rules above.
//!   A failed commit, or a failed task, leaves the outcome unknown
//!   ([`ItemTxnFailure::OutcomeUnknown`]): the transaction is never run again, because its gold
//!   and decrements are relative and could be applied twice (Task 15 review C1). A character
//!   save writes items only relatively or conditionally (the uses kept in memory and the worn
//!   durations, next item) and never gold, so a save queued behind a transaction cannot undo it.
//! - **Uses kept in memory** (K173 (1), [`crate::item::consumed`]). A save carries the player's
//!   item decrements (`CharacterSnapshot::item_decrements`), taken from the player when it is
//!   queued: a snapshot the queue replaces (coalesced, a failed retry superseded, one a final save
//!   drops) hands them on to the save that replaces it, summed per stack; a save whose commit failed
//!   in transport (`DbError::CommitUnknown`: the connection broke, so it may have committed) is
//!   retried without them, so no decrement is written twice; a commit the database itself rejected
//!   (`DbError::Query`) committed nothing and is retried whole; a save the writer drops loses them
//!   (the rollback K173 (1) accepts).
//! - **Points earned in memory** (Phase 6 Task 12, [`crate::player::points`]):
//!   `CharacterSnapshot::points` follows the same rules, summed. The points a stay detached from the stored
//!   character keeps (a death match room) go as [`PersistJob::DetachedPoints`], the final write of that stay: never
//!   coalesced, and after a commit whose outcome is unknown retried without its points, so they are never added twice.
//! - **Quests** (Phase 5 Task 8, [`crate::quest::log`]). A save carries the accepted quests that changed
//!   and the owed points memory holds; the word of a [`PersistJob::NoticedSnapshot`] says which of them
//!   the database has now. A replaced or dropped save needs no hand-on: nothing was taken from the player,
//!   and the next save carries all of it again. [`PersistJob::Quest`] (an abandon, a reset) keeps its
//!   place in its character's FIFO and is never coalesced, so no save queued before it can bring the quest
//!   back after it. It may run twice, so a lost commit answer is a retry, not an unknown outcome.
//! - **Outage.** While the last attempt failed with the database unreachable,
//!   [`PersistHandle::is_degraded`] is `true`: the instance refuses new exchanges until a write
//!   succeeds again (spec 11.4 "new transactional operations are rejected"). A fence writes nothing,
//!   so its end says nothing about the database.
//! - **Save limit** (G-P8-26). A job without an answer of the database within `save_limit_s` is
//!   given up as an unknown outcome, never as a failure before the commit (it may have committed):
//!   an item transaction or a trade is answered [`ItemTxnFailure::OutcomeUnknown`] and never run
//!   again; a save is tried again without its item decrements, as after `DbError::CommitUnknown`,
//!   with the backoff of an unreachable database and never capped like a contended one. Either way
//!   the outage is noted, so new exchanges are refused from then on (G-P8-27). The writer's
//!   connections carry no statement limit of the database: one given up with 57014 would count as
//!   contended.
//! - **Stall** (`stall.rs`, K234 (3)). [`PersistHandle::stalled_for`] is how long work has waited
//!   without an answer of the database: an outage, a statement that hangs or a full disk alike. The
//!   server closes the logins and later sends the players out by it (`ro_server::outage`).
//! - **Isolation.** Each repository call runs in its own task: a panicking save fails that job
//!   (`error` line), not the queue.
//! - **Saved buffs** (Phase 3 Task 28). A final save carries the buffs the character keeps
//!   ([`crate::buff::saved`]) and replaces its `game.character_saved_skill` rows in the save's
//!   transaction; a periodic snapshot carries none and leaves the rows as they are.
//! - **Final save.** [`PersistJob::FinalSave`] reports on its `done`: [`SaveCommitted::Saved`]
//!   once committed, [`SaveCommitted::Failed`] when it was dropped (permanent or capped error, a
//!   panic), not committed by the drain deadline, or lost with the writer. A `done` that closes
//!   without a value means the writer stopped before it took the job (the job was still in the
//!   channel): the same outcome as `Failed`. The writer never reports
//!   [`SaveCommitted::NotLoaded`]; a player that was never fully loaded gets no final save, the
//!   instance reports `NotLoaded` itself (K94 P10, Task 29).
//! - **Drain** (K94 P9). [`PersistHandle::drain`] fixes the deadline (`drain_deadline_s` from the
//!   call) and signals the writer outside the job channel, so it never waits behind a full queue
//!   or a hanging save. The writer finishes every queued job and stops; every save, the one in
//!   flight included, is raced against the deadline. At the deadline every character with a save
//!   not committed gets one `error` line (character id and job kinds, never values) and is counted
//!   in `ro_persist_unsaved_at_shutdown_total`; `drain` returns the number of such characters, or
//!   [`WriterGone`] when the writer task ended without a report. Dropping every handle starts the
//!   same drain. [`PersistHandle::drain_report`] returns the whole [`DrainReport`]: those characters,
//!   and the characters whose final save the writer committed once the drain was asked for
//!   (G-P8-28). The shutdown names the players of an instance that did not stop in time by it: a
//!   late stop queues its final saves while the drain still writes.
//!
//! Time: the writer waits (backoff, drain deadline) on tokio's timer, like the instance's tick
//! interval, so tests run it on paused tokio time; the database latency is measured with the
//! injected [`ro_util::Clock`] (R-ARCH-8).
//!
//! Metrics (R-RUST-8):
//! - `ro_persist_queue_depth`: jobs waiting (in the channel and in the per-character queues)
//! - `ro_persist_stalled_seconds`: how long work has waited without an answer of the database
//! - `ro_persist_db_latency_seconds`: histogram of one save's database time
//! - `ro_persist_retries_total`: attempts of a job whose previous attempt failed transiently
//! - `ro_persist_failures_total{kind}`: failed attempts, `kind` = `unreachable`, `contended`,
//!   `permanent`, `panic`, `outcome_unknown` (an item transaction whose commit failed) or
//!   `timed_out` (a job without an answer within `save_limit_s`)
//! - `ro_persist_superseded_total`: failed snapshots replaced by a newer one instead of retried
//! - `ro_persist_rejected_total{reason}`: jobs refused at enqueue, `reason` = `full` or `stopped`
//! - `ro_persist_item_txn_refused_total`: item transactions the database refused (a conflict or
//!   a taken serial)
//! - `ro_persist_unsaved_at_shutdown_total`: characters with a save not committed when the drain
//!   stopped
//! - `ro_persist_last_commit_timestamp_seconds`: when the last job committed (Unix time; the writer's
//!   start before the first)
//! - `ro_db_transactions_total{kind}`: committed jobs, `kind` = `save`, `item` or `trade`
//! - `ro_economy_gold_total{direction, reason}`, `ro_economy_items_total{direction, reason}`: gold and
//!   pieces of items that committed item transactions gave to characters (`in`) or took from them
//!   (`out`), by the reason of their economy log row (`writer/economy.rs`)
//!
//! Log lines use the `db` subsystem (K95, R-LOG-3).

mod queue;
mod stall;
mod writer;

pub use writer::{PersistHandle, spawn_writer, spawn_writer_with};

use crate::item::ItemTxnFailure;
use crate::social::{SocialRecord, Ticket};
use crate::world::SaveCommitted;
use ro_db::{CharacterSnapshot, ItemTxnRecord, QuestJobRecord, SaveReport};
use ro_util::CharacterId;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use tokio::sync::oneshot;

/// The `tracing` target of this module's lines: the `db` subsystem (R-LOG-3).
const LOG_TARGET: &str = "db";

/// One write of a character: a save or an item transaction.
#[derive(Debug)]
pub enum PersistJob {
    /// A periodic save; may be coalesced with a newer one of the same character.
    Snapshot(CharacterSnapshot),
    /// A [`Self::Snapshot`] that tells its instance once it committed: it deletes premiums, which the
    /// later saves then leave out (Phase 4 Task 14), or has a quest part (Phase 5 Task 8), of which the
    /// report says what was written. `committed` closes without a value when the snapshot was replaced by
    /// a newer one, dropped, or its outcome is unknown.
    NoticedSnapshot {
        snapshot: CharacterSnapshot,
        committed: oneshot::Sender<SaveReport>,
    },
    /// The save of a leaving player (logout, disconnect, replaced, instance shutdown). Never
    /// coalesced or skipped; `done` reports how it ended (module documentation).
    FinalSave {
        snapshot: CharacterSnapshot,
        done: oneshot::Sender<SaveCommitted>,
    },
    /// An item transaction (spec 11.4, Phase 3 Task 15). Never coalesced, skipped or moved
    /// among the character's jobs: the writer applies a character's jobs in the order they were
    /// queued, so a save queued after it commits after it.
    ItemTxn(ItemTxnJob),
    /// A trade of two characters (Phase 4 Task 10): both sides in one database transaction. It keeps its
    /// place in the order of both characters: the writer runs it once it is the oldest job of each. Boxed: both
    /// sides' records make it the largest job by far.
    Trade(Box<TradeJob>),
    /// An item transaction with the change of a social service it pays for, one database transaction
    /// (Phase 6 Task 4, [`crate::social`]). It keeps its place like an [`Self::ItemTxn`].
    Social(SocialJob),
    /// An abandon or a reset of quests (Phase 5 Task 8). Never coalesced, skipped or moved among the
    /// character's jobs.
    Quest(QuestJob),
    /// The final write of a stay detached from the stored character ([`crate::player::Player::is_detached`]): the
    /// battle points and action points it earned, added to the stored ones, and nothing else (a death match room: the
    /// battle points stay after the event, official guide F 20151; PN 11.0.4 saves its action points). It stands where
    /// the final save of an attached stay stands and reports on `done` like one; never coalesced or skipped.
    DetachedPoints {
        character: CharacterId,
        points: ro_db::PointDelta,
        /// Where a zone transfer sent the player, written with the points: the login at the destination finds its
        /// zone in the stored row (review r2-lifecycle-1). `None` = it left otherwise.
        exit: Option<ro_db::StayExit>,
        done: oneshot::Sender<SaveCommitted>,
    },
    /// A fence in the character's order (final review B I-1): it writes nothing, and the writer
    /// answers `done` once every job of the character queued before it has ended (committed,
    /// refused or dropped). The leave report of a player its instance lost waits for it, so the
    /// next admission's load comes after every write the lost instance queued. A `done` that
    /// closes without a value means the writer is gone: no later write can land either.
    Barrier {
        character: CharacterId,
        done: oneshot::Sender<()>,
    },
}

/// A quest job on its way to the database.
#[derive(Debug)]
pub struct QuestJob {
    /// What the character repository applies in one database transaction.
    pub record: QuestJobRecord,
    /// How it ended; closed without a value: the writer is gone ([`QuestJobFailure::Lost`]).
    pub done: oneshot::Sender<Result<(), QuestJobFailure>>,
}

/// Why a quest job wrote nothing, or may have written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestJobFailure {
    /// A quest of the reset is still owed points: normal, nothing changed, ask again later.
    Owed,
    /// The database holds something else than memory; nothing was written.
    Refused,
    /// The database failed and the job was dropped; nothing was written.
    Database,
    /// Its task or the writer ended first: the database may hold it.
    Lost,
}

/// A trade on its way to the database.
#[derive(Debug)]
pub struct TradeJob {
    /// What the item repository applies in one database transaction.
    pub record: ro_db::TradeRecord,
    /// How it ended, as [`ItemTxnJob::done`].
    pub done: oneshot::Sender<Result<(), ItemTxnFailure>>,
}

/// A payment to a social service on its way to the database.
#[derive(Debug)]
pub struct SocialJob {
    /// The character who pays: the record waits in its queue.
    pub character: CharacterId,
    /// Both sides of the change.
    pub record: SocialRecord,
    /// How it ended, for the character's instance, as [`ItemTxnJob::done`].
    pub done: oneshot::Sender<Result<(), ItemTxnFailure>>,
    /// How it ended, for the service.
    pub ticket: Ticket,
}

/// An item transaction on its way to the database.
#[derive(Debug)]
pub struct ItemTxnJob {
    /// What the item repository applies in one database transaction.
    pub record: ItemTxnRecord,
    /// How it ended: `Ok` once committed; the failure when the database refused it, when it was
    /// dropped, or when the writer ended first ([`ItemTxnFailure::Lost`], also when this sender
    /// is dropped without a value).
    pub done: oneshot::Sender<Result<(), ItemTxnFailure>>,
}

impl PersistJob {
    /// The character the job writes.
    pub fn character(&self) -> CharacterId {
        match self {
            Self::Snapshot(snapshot)
            | Self::NoticedSnapshot { snapshot, .. }
            | Self::FinalSave { snapshot, .. } => snapshot.id,
            Self::ItemTxn(job) => job.record.character,
            Self::Trade(job) => job.record.sides[0].character,
            Self::Social(job) => job.character,
            Self::Quest(job) => job.record.character,
            Self::Barrier { character, .. } | Self::DetachedPoints { character, .. } => *character,
        }
    }

    /// The job's kind, for logs and metrics.
    pub fn kind(&self) -> JobKind {
        match self {
            Self::Snapshot(_) | Self::NoticedSnapshot { .. } => JobKind::Snapshot,
            Self::FinalSave { .. } | Self::DetachedPoints { .. } => JobKind::FinalSave,
            Self::ItemTxn(_) | Self::Trade(_) => JobKind::ItemTxn,
            Self::Social(_) => JobKind::Social,
            Self::Quest(_) => JobKind::Quest,
            Self::Barrier { .. } => JobKind::Barrier,
        }
    }
}

/// The kind of a [`PersistJob`], as logs name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Snapshot,
    FinalSave,
    ItemTxn,
    Social,
    Quest,
    Barrier,
}

impl JobKind {
    /// The name in log fields (`job=snapshot`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::FinalSave => "final_save",
            Self::ItemTxn => "item_txn",
            Self::Social => "social",
            Self::Quest => "quest",
            Self::Barrier => "barrier",
        }
    }
}

/// The queue did not take a job; the job comes back to the caller (a final save with its `done`).
/// Boxed: the error stays small on the tick's `Ok` path.
#[derive(Debug, thiserror::Error)]
pub enum PersistFull {
    /// The queue is full (`queue_capacity` jobs wait).
    #[error("persistence queue is full")]
    Full(Box<PersistJob>),
    /// The writer has stopped (after a drain).
    #[error("persistence writer has stopped")]
    Stopped(Box<PersistJob>),
}

impl PersistFull {
    /// The refused job.
    pub fn into_job(self) -> PersistJob {
        match self {
            Self::Full(job) | Self::Stopped(job) => *job,
        }
    }

    /// The job is refused because the queue is full (it may be offered again later).
    pub fn is_full(&self) -> bool {
        matches!(self, Self::Full(_))
    }
}

/// What the writer reports when its drain ended (K94 P9, G-P8-28).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrainReport {
    /// The characters with a save not committed at the drain deadline, in the writer's turn order;
    /// the writer named each at `error` and counted it in `ro_persist_unsaved_at_shutdown_total`.
    pub unsaved: Vec<CharacterId>,
    /// The characters whose final save the writer committed after the drain was asked for (also one
    /// queued before the request). A final save committed earlier belongs to an earlier leave: an
    /// entry waits for the final save of the leave before it, so it is never this one.
    pub final_saves: BTreeSet<CharacterId>,
}

/// The writer task ended without reporting a drain (it panicked or was aborted); its queued saves
/// are lost (their final saves report [`SaveCommitted::Failed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("persistence writer is gone")]
pub struct WriterGone;

/// The `[persistence]` section of the server configuration. Every value is a server-side choice
/// with status `guessed` (docs/phase-1/guessed-values.md); a missing key takes its default. Loading
/// refuses zeros and `retry_max_ms` below `retry_initial_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "PersistConfigFile")]
pub struct PersistConfig {
    /// Jobs the queue holds before [`PersistHandle::try_enqueue`] refuses one. Default 12 000: one
    /// final save of each of 5 000 players (K13), as many item transactions, and a spare (Phase 8
    /// Task 11). It bounds the channel and, as much again, the writer's own per-character queues
    /// (G-P8-27): at most twice this many jobs wait in all.
    pub queue_capacity: NonZeroUsize,
    /// First wait after a transient database error, in milliseconds; doubled after each further
    /// failure. Default 250.
    pub retry_initial_ms: NonZeroU64,
    /// Longest wait between two attempts, in milliseconds; at least `retry_initial_ms` (a value
    /// built in code below it acts as `retry_initial_ms`). Default 10 000.
    pub retry_max_ms: NonZeroU64,
    /// How long the shutdown drain may take, in seconds (K94 P9; `persistence.drain_deadline_s`
    /// of spec 11.4). Default 30.
    pub drain_deadline_s: NonZeroU64,
    /// Attempts of one save that fails with a contended error before it is dropped. Default 5.
    pub max_contended_attempts: NonZeroU32,
    /// Seconds between two periodic saves of one player, counted from its join so the saves of a
    /// channel are spread over the interval (K94 P13). Default 60 (K91 (9); the value is
    /// `guessed`).
    pub save_interval_s: NonZeroU64,
    /// Seconds one job of the writer (a save, an item transaction or a trade, its commit included)
    /// may wait for the database's answer (G-P8-26). A job without an answer by then ends as an
    /// unknown outcome, never as a failure before the commit: the database may hold it (spec 11.4).
    /// Default 120: twice the 60 s statement limit of every other caller
    /// (`ro_db::PoolSettings::for_server`), so a save that waits behind a row lock of such a
    /// statement is never cut (`guessed`, docs/phase-8/guessed-values.md).
    pub save_limit_s: NonZeroU64,
}

const fn non_zero_usize(n: usize) -> NonZeroUsize {
    match NonZeroUsize::new(n) {
        Some(n) => n,
        None => NonZeroUsize::MIN,
    }
}

const fn non_zero_u64(n: u64) -> NonZeroU64 {
    match NonZeroU64::new(n) {
        Some(n) => n,
        None => NonZeroU64::MIN,
    }
}

const fn non_zero_u32(n: u32) -> NonZeroU32 {
    match NonZeroU32::new(n) {
        Some(n) => n,
        None => NonZeroU32::MIN,
    }
}

impl Default for PersistConfig {
    /// The guessed defaults (docs/phase-1/guessed-values.md).
    fn default() -> Self {
        Self {
            queue_capacity: non_zero_usize(12_000),
            retry_initial_ms: non_zero_u64(250),
            retry_max_ms: non_zero_u64(10_000),
            drain_deadline_s: non_zero_u64(30),
            max_contended_attempts: non_zero_u32(5),
            save_interval_s: non_zero_u64(60),
            save_limit_s: non_zero_u64(120),
        }
    }
}

/// [`PersistConfig`] as written in the file, before its cross-field check.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct PersistConfigFile {
    queue_capacity: NonZeroUsize,
    retry_initial_ms: NonZeroU64,
    retry_max_ms: NonZeroU64,
    drain_deadline_s: NonZeroU64,
    max_contended_attempts: NonZeroU32,
    save_interval_s: NonZeroU64,
    save_limit_s: NonZeroU64,
}

impl Default for PersistConfigFile {
    fn default() -> Self {
        let d = PersistConfig::default();
        Self {
            queue_capacity: d.queue_capacity,
            retry_initial_ms: d.retry_initial_ms,
            retry_max_ms: d.retry_max_ms,
            drain_deadline_s: d.drain_deadline_s,
            max_contended_attempts: d.max_contended_attempts,
            save_interval_s: d.save_interval_s,
            save_limit_s: d.save_limit_s,
        }
    }
}

/// A `[persistence]` section whose values contradict each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("persistence.retry_max_ms ({max}) is below persistence.retry_initial_ms ({initial})")]
pub struct PersistConfigError {
    pub initial: u64,
    pub max: u64,
}

impl TryFrom<PersistConfigFile> for PersistConfig {
    type Error = PersistConfigError;

    fn try_from(f: PersistConfigFile) -> Result<Self, Self::Error> {
        if f.retry_max_ms < f.retry_initial_ms {
            return Err(PersistConfigError {
                initial: f.retry_initial_ms.get(),
                max: f.retry_max_ms.get(),
            });
        }
        Ok(Self {
            queue_capacity: f.queue_capacity,
            retry_initial_ms: f.retry_initial_ms,
            retry_max_ms: f.retry_max_ms,
            drain_deadline_s: f.drain_deadline_s,
            max_contended_attempts: f.max_contended_attempts,
            save_interval_s: f.save_interval_s,
            save_limit_s: f.save_limit_s,
        })
    }
}
