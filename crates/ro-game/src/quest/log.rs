//! The quest log of a player (Phase 5 Task 8): built from every stored row at the entry, kept in memory,
//! written with the character save (K171).
//!
//! **A finished quest stays finished (K228 (1)).** [`QuestLog::has_finished`] is the one question every
//! way to take a quest asks. It looks at the number, at the hash stored when the quest was accepted and at
//! the hash the quest has today, so neither a patch nor the copy of the other nation opens it again. The
//! log only forgets a finished quest in [`QuestLog::reset_done`], after the database did.
//!
//! **What a save carries.** The accepted quests that changed since the last save the writer confirmed, and
//! every owed mark ([`QuestLog::save`]). Nothing is taken out when a save is queued: the writer's word
//! ([`QuestLog::confirm`]) removes exactly the versions it wrote. So a save that was replaced, dropped or
//! never answered loses nothing.
//!
//! **Held quests.** A quest with a turn-in under way, or in a running reset, belongs to that job: no save
//! carries it, the final one included, and nothing else changes it. Otherwise a save queued behind the
//! job would write back what the job has ended.
//!
//! **Owed values.** The experience and battle points of a turn-in are stored as owed with the completion.
//! Memory adds them once and remembers it with an [`Owed`] mark; the save that holds them clears them in
//! the same transaction. While a mark stands the quest can be neither turned in again nor reset.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use ro_content::quest::{Quest, QuestCatalog, TaskIndex};
use ro_db::{
    OpenQuestRow, OwedMark, OwedPoints, QUEST_COUNTERS, QuestCount, QuestRow, QuestSave, SaveReport,
};
use ro_util::{CharacterId, QuestHash, QuestId};

use crate::item::TxnId;

/// The hashes a quest of the log answers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogHash {
    /// The hash in the row.
    pub stored: QuestHash,
    /// The hash the quest has in this build; `None` when the build no longer has the quest.
    pub current: Option<QuestHash>,
}

impl LogHash {
    fn of(quest: &Quest) -> Self {
        Self {
            stored: quest.hash,
            current: Some(quest.hash),
        }
    }

    /// Whether `hash` is one of them.
    pub fn is(&self, hash: QuestHash) -> bool {
        self.stored == hash || self.current == Some(hash)
    }

    /// Whether a quest with these hashes counts as `quest`: by its hash or by its friend hash.
    fn counts_as(&self, quest: &Quest) -> bool {
        self.is(quest.hash) || quest.friend_hash.is_some_and(|hash| self.is(hash))
    }
}

/// A finished quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompletedQuest {
    /// The quest; the build may not have it any more.
    pub quest: QuestId,
    /// Its hashes.
    pub hash: LogHash,
    /// The last acceptance.
    pub accepted_at: Timestamp,
    /// The last completion.
    pub completed_at: Timestamp,
    /// The completions, 1 or more.
    pub count: i32,
    /// From then on it may be taken again, if its data allows that.
    pub repeatable_at: Option<Timestamp>,
}

/// Whether an accepted quest is being turned in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnInState {
    /// No turn-in.
    Open,
    /// The turn-in waits for its commit.
    Pending(TxnId),
    /// The commit's answer was lost: only the next entry knows how it ended.
    Unknown,
}

/// An accepted quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptedQuest {
    /// The quest.
    pub quest: QuestId,
    /// Its hashes.
    pub hash: LogHash,
    /// The kill counters, by [`TaskIndex`].
    pub tasks: [i32; QUEST_COUNTERS],
    /// When it was accepted.
    pub accepted_at: Timestamp,
    /// When it ends unfinished.
    pub expires_at: Option<Timestamp>,
    /// Its last completion, when it was finished before; an abandon goes back to it.
    pub before: Option<CompletedQuest>,
    /// Its turn-in.
    pub turn_in: TurnInState,
}

impl AcceptedQuest {
    /// The completions so far.
    pub fn count(&self) -> i32 {
        self.before.map_or(0, |before| before.count)
    }
}

/// An accept that waits for the commit of its item transaction (Task 9b). It counts for the hash rule and
/// the limit; it is neither sent nor saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingAccept {
    /// The transaction.
    pub txn: TxnId,
    /// The quest.
    pub quest: QuestId,
    /// Its hashes.
    pub hash: LogHash,
}

/// Points of a completion that memory holds and no confirmed save does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Owed {
    count: i32,
    left: OwedPoints,
}

/// Why the log does not take a change. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogRefusal {
    /// The quest is accepted already, or its accept waits.
    Accepted,
    /// The quest is not accepted.
    NotAccepted,
    /// A turn-in or a reset of the quest is under way.
    Held,
    /// The points of its last completion are not saved yet.
    Owed,
}

/// The versions of the quests a queued save carries, for the word of the writer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestCarry(Vec<(QuestId, u64)>);

/// What a reset takes out of the log.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResetPlan {
    /// The quests to delete, accepted and finished, with their completions.
    pub quests: Vec<QuestCount>,
    /// Quests that match but wait for a turn-in, an accept, another reset or a save: ask again later.
    pub waiting: usize,
}

/// The quests of a player (module documentation).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuestLog {
    /// In the order of the client's list, whose places the records name.
    accepted: Vec<AcceptedQuest>,
    /// Finished and not accepted now.
    completed: BTreeMap<QuestId, CompletedQuest>,
    pending_accepts: Vec<PendingAccept>,
    owed: BTreeMap<QuestId, Owed>,
    /// The version of each accepted quest that no confirmed save holds.
    changed: BTreeMap<QuestId, u64>,
    version: u64,
    resetting: BTreeSet<QuestId>,
    /// Quests whose row the database refused, named in the log once.
    reported: BTreeSet<QuestId>,
    /// The earliest next spin of the wheel ([`super::wheel`]).
    next_spin: Option<Timestamp>,
    /// Accepted rows of quests the build no longer has: ended at the entry, their jobs not queued yet.
    ended: Vec<QuestCount>,
    /// The finished quests whose repeat time has passed (Phase 5 Task 13).
    open_again: BTreeSet<QuestId>,
}

impl QuestLog {
    /// The log of the stored `rows`. An accepted quest the build no longer has is ended
    /// ([`Self::take_ended`]); a finished one stays and counts by its stored hash. Stored owed values
    /// become marks at once: the caller adds [`Self::owed_points`] to the player before anything is saved.
    pub fn from_stored(character: CharacterId, rows: &[QuestRow], catalog: &QuestCatalog) -> Self {
        let mut log = Self::default();
        for row in rows {
            let hash = LogHash {
                stored: row.hash,
                current: catalog.quest(row.quest).map(|quest| quest.hash),
            };
            let finished = row
                .completed_at
                .filter(|_| row.count > 0)
                .map(|at| CompletedQuest {
                    quest: row.quest,
                    hash,
                    accepted_at: row.accepted_at,
                    completed_at: at,
                    count: row.count,
                    repeatable_at: row.repeatable_at,
                });
            if !row.owed.is_empty() {
                let owed = Owed {
                    count: row.count,
                    left: row.owed,
                };
                log.owed.insert(row.quest, owed);
            }
            if !row.completed && hash.current.is_some() {
                log.accepted.push(AcceptedQuest {
                    quest: row.quest,
                    hash,
                    tasks: row.tasks,
                    accepted_at: row.accepted_at,
                    expires_at: row.expires_at,
                    before: finished,
                    turn_in: TurnInState::Open,
                });
                continue;
            }
            if !row.completed {
                tracing::warn!(
                    character_id = character.0,
                    quest_id = row.quest.0,
                    "an accepted quest is not in this build any more; it ends without a reward"
                );
                log.ended.push(QuestCount {
                    quest: row.quest,
                    count: row.count,
                });
            }
            if let Some(finished) = finished {
                log.completed.insert(row.quest, finished);
            }
        }
        // The order they were accepted in, as before the logout.
        log.accepted.sort_by_key(|q| (q.accepted_at, q.quest));
        log
    }

    /// The accepted quests, in the order of the client's list.
    pub fn accepted(&self) -> &[AcceptedQuest] {
        &self.accepted
    }

    /// The finished quests that are not accepted now, by number.
    pub fn completed(&self) -> impl Iterator<Item = &CompletedQuest> {
        self.completed.values()
    }

    /// The accepts that wait for their commit.
    pub fn pending_accepts(&self) -> &[PendingAccept] {
        &self.pending_accepts
    }

    /// The place of `quest` in [`Self::accepted`].
    pub fn index_of(&self, quest: QuestId) -> Option<usize> {
        self.accepted.iter().position(|q| q.quest == quest)
    }

    /// The accepted quest `quest`.
    pub fn get(&self, quest: QuestId) -> Option<&AcceptedQuest> {
        self.accepted.iter().find(|q| q.quest == quest)
    }

    /// Whether a quest that counts as `quest` is accepted or its accept waits: the quest itself, one of
    /// the same name, or its copy for the other nation.
    pub fn has_accepted(&self, quest: &Quest) -> bool {
        let same = |id: QuestId, hash: &LogHash| id == quest.id || hash.counts_as(quest);
        self.accepted.iter().any(|q| same(q.quest, &q.hash))
            || self.pending_accepts.iter().any(|q| same(q.quest, &q.hash))
    }

    /// The completions that count as `quest` (module documentation). A quest that was finished and is
    /// accepted again is among them.
    pub fn finished<'log>(
        &'log self,
        quest: &'log Quest,
    ) -> impl Iterator<Item = &'log CompletedQuest> {
        self.all_finished()
            .filter(move |q| q.quest == quest.id || q.hash.counts_as(quest))
    }

    /// Whether `quest` was finished: the rule of K228 (1) for every way to take a quest. Whether its data
    /// allows it again is the caller's question.
    pub fn has_finished(&self, quest: &Quest) -> bool {
        self.finished(quest).next().is_some()
    }

    /// Whether a quest with `hash` was finished (the previous quest of a chain, which is known by its
    /// hash).
    pub fn has_finished_hash(&self, hash: QuestHash) -> bool {
        self.all_finished().any(|q| q.hash.is(hash))
    }

    fn all_finished(&self) -> impl Iterator<Item = &CompletedQuest> {
        let again = self.accepted.iter().filter_map(|q| q.before.as_ref());
        self.completed.values().chain(again)
    }

    /// Why `quest` belongs to a job of its own now, if it does.
    fn held(&self, quest: QuestId) -> Option<LogRefusal> {
        let turning_in = self
            .get(quest)
            .is_some_and(|q| q.turn_in != TurnInState::Open);
        (turning_in || self.resetting.contains(&quest)).then_some(LogRefusal::Held)
    }

    fn touch(&mut self, quest: QuestId) {
        self.version = self.version.saturating_add(1);
        self.changed.insert(quest, self.version);
    }

    /// Adds `quest` to the end of the list; its place there. The rules of an accept are the caller's; the
    /// log refuses only what would break it.
    pub fn accept(
        &mut self,
        quest: &Quest,
        now: Timestamp,
        expires_at: Option<Timestamp>,
    ) -> Result<usize, LogRefusal> {
        let index = self.insert(quest, now, expires_at)?;
        self.touch(quest.id);
        Ok(index)
    }

    fn insert(
        &mut self,
        quest: &Quest,
        now: Timestamp,
        expires_at: Option<Timestamp>,
    ) -> Result<usize, LogRefusal> {
        if self.has_accepted(quest) {
            return Err(LogRefusal::Accepted);
        }
        if let Some(refusal) = self.held(quest.id) {
            return Err(refusal);
        }
        let before = self.completed.remove(&quest.id);
        self.open_again.remove(&quest.id);
        // The database reopens a row only for an acceptance after its completion, also when the clock of
        // the machine was set back.
        let accepted_at = before.map_or(now, |before| later(before.completed_at, now));
        self.accepted.push(AcceptedQuest {
            quest: quest.id,
            hash: before.map_or_else(
                || LogHash::of(quest),
                |before| LogHash {
                    current: Some(quest.hash),
                    ..before.hash
                },
            ),
            tasks: [0; QUEST_COUNTERS],
            accepted_at,
            expires_at,
            before,
            turn_in: TurnInState::Open,
        });
        Ok(self.accepted.len().saturating_sub(1))
    }

    /// The row an accept of `quest` at `now` writes in the transaction that gives its items: with the past
    /// the quest has here, and accepted after its last completion.
    pub fn accepted_row(
        &self,
        quest: &Quest,
        now: Timestamp,
        expires_at: Option<Timestamp>,
    ) -> OpenQuestRow {
        let before = self.completed.get(&quest.id);
        OpenQuestRow {
            quest: quest.id,
            hash: before.map_or(quest.hash, |before| before.hash.stored),
            tasks: [0; QUEST_COUNTERS],
            accepted_at: before.map_or(now, |before| later(before.completed_at, now)),
            expires_at,
            count: before.map_or(0, |before| before.count),
        }
    }

    /// The earliest next spin of the wheel; `None` before the first one.
    pub fn next_spin(&self) -> Option<Timestamp> {
        self.next_spin
    }

    /// Sets the earliest next spin: what the entry read, or what a job or a turn-in wrote.
    pub fn set_next_spin(&mut self, at: Option<Timestamp>) {
        self.next_spin = at;
    }

    /// The transaction the accept or the turn-in of `quest` waits for.
    pub fn waiting_txn(&self, quest: QuestId) -> Option<TxnId> {
        if let Some(waiting) = self.pending_accepts.iter().find(|p| p.quest == quest) {
            return Some(waiting.txn);
        }
        match self.get(quest)?.turn_in {
            TurnInState::Pending(txn) => Some(txn),
            TurnInState::Open | TurnInState::Unknown => None,
        }
    }

    /// Holds the accept of `quest` until the transaction `txn` is answered.
    pub fn hold_accept(&mut self, quest: &Quest, txn: TxnId) -> Result<(), LogRefusal> {
        if self.has_accepted(quest) {
            return Err(LogRefusal::Accepted);
        }
        if let Some(refusal) = self.held(quest.id) {
            return Err(refusal);
        }
        self.pending_accepts.push(PendingAccept {
            txn,
            quest: quest.id,
            hash: LogHash::of(quest),
        });
        Ok(())
    }

    /// The transaction `txn` ended without an accept: its quest is free again.
    pub fn release_accept(&mut self, txn: TxnId) -> Option<QuestId> {
        let at = self.pending_accepts.iter().position(|p| p.txn == txn)?;
        Some(self.pending_accepts.remove(at).quest)
    }

    /// The transaction `txn` committed the accept of `quest` with these times: it joins the list, and no
    /// save has to write it.
    pub fn accept_committed(
        &mut self,
        txn: TxnId,
        quest: &Quest,
        accepted_at: Timestamp,
        expires_at: Option<Timestamp>,
    ) -> Result<usize, LogRefusal> {
        if self.release_accept(txn) != Some(quest.id) {
            return Err(LogRefusal::NotAccepted);
        }
        self.insert(quest, accepted_at, expires_at)
    }

    /// Raises the counter `task` of `quest` by `by`, at most to `most`; the new value, or `None` when
    /// nothing changed (not accepted, being turned in, full).
    pub fn raise(&mut self, quest: QuestId, task: TaskIndex, by: i32, most: i32) -> Option<i32> {
        if self.held(quest).is_some() {
            return None;
        }
        let accepted = self.accepted.iter_mut().find(|q| q.quest == quest)?;
        let counter = accepted.tasks.get_mut(usize::from(task.0))?;
        let raised = counter.saturating_add(by.max(0)).min(most);
        if raised <= *counter {
            return None;
        }
        *counter = raised;
        self.touch(quest);
        Some(raised)
    }

    /// Whether `quest` may be abandoned now.
    pub fn may_abandon(&self, quest: QuestId) -> Result<QuestCount, LogRefusal> {
        let accepted = self.get(quest).ok_or(LogRefusal::NotAccepted)?;
        match self.held(quest) {
            Some(refusal) => Err(refusal),
            None => Ok(QuestCount {
                quest,
                count: accepted.count(),
            }),
        }
    }

    /// Ends the accepted quest `quest` without a reward; the place it had. A quest that was finished
    /// before is finished again as it was. Its job must be queued already.
    pub fn abandon(&mut self, quest: QuestId) -> Result<usize, LogRefusal> {
        self.may_abandon(quest)?;
        let index = self.index_of(quest).ok_or(LogRefusal::NotAccepted)?;
        let accepted = self.accepted.remove(index);
        self.changed.remove(&quest);
        if let Some(before) = accepted.before {
            self.completed.insert(quest, before);
        }
        Ok(index)
    }

    /// Starts the turn-in of `quest` with the transaction `txn`.
    pub fn begin_turn_in(&mut self, quest: QuestId, txn: TxnId) -> Result<(), LogRefusal> {
        if let Some(refusal) = self.held(quest) {
            return Err(refusal);
        }
        if self.owed.contains_key(&quest) {
            return Err(LogRefusal::Owed);
        }
        let accepted = self
            .accepted
            .iter_mut()
            .find(|q| q.quest == quest)
            .ok_or(LogRefusal::NotAccepted)?;
        accepted.turn_in = TurnInState::Pending(txn);
        Ok(())
    }

    fn turned_in_by(&mut self, txn: TxnId) -> Option<&mut AcceptedQuest> {
        self.accepted
            .iter_mut()
            .find(|q| q.turn_in == TurnInState::Pending(txn))
    }

    /// The database refused the turn-in `txn`: the quest is open again.
    pub fn turn_in_refused(&mut self, txn: TxnId) -> Option<QuestId> {
        let accepted = self.turned_in_by(txn)?;
        accepted.turn_in = TurnInState::Open;
        Some(accepted.quest)
    }

    /// Whether the turn-in `txn` committed is unknown: no save of this stay writes the quest any more.
    pub fn turn_in_unknown(&mut self, txn: TxnId) -> Option<QuestId> {
        let accepted = self.turned_in_by(txn)?;
        accepted.turn_in = TurnInState::Unknown;
        Some(accepted.quest)
    }

    /// The turn-in `txn` committed: the quest is finished once more, and `owed` is what its row owes. The
    /// place it had in the list. The caller adds `owed` to the player in the same apply phase, before a
    /// save is built.
    pub fn turned_in(
        &mut self,
        txn: TxnId,
        completed_at: Timestamp,
        repeatable_at: Option<Timestamp>,
        owed: OwedPoints,
    ) -> Option<usize> {
        let index = self
            .accepted
            .iter()
            .position(|q| q.turn_in == TurnInState::Pending(txn))?;
        let accepted = self.accepted.remove(index);
        let count = accepted.count().saturating_add(1);
        self.changed.remove(&accepted.quest);
        self.completed.insert(
            accepted.quest,
            CompletedQuest {
                quest: accepted.quest,
                hash: accepted.hash,
                accepted_at: accepted.accepted_at,
                completed_at,
                count,
                repeatable_at,
            },
        );
        if !owed.is_empty() {
            self.owed.insert(accepted.quest, Owed { count, left: owed });
        }
        Some(index)
    }

    /// Whether points of a completion of `quest` are not saved yet.
    pub fn is_owed(&self, quest: QuestId) -> bool {
        self.owed.contains_key(&quest)
    }

    /// Whether experience of any completion is not saved yet. An awakening writes the experience counter
    /// in its own transaction and must wait until this is `false`: a crash after it would give the
    /// experience a second time.
    pub fn owes_experience(&self) -> bool {
        self.owed.values().any(|owed| owed.left.experience > 0)
    }

    /// The points of all marks together.
    pub fn owed_points(&self) -> OwedPoints {
        self.owed
            .values()
            .fold(OwedPoints::default(), |sum, owed| OwedPoints {
                experience: sum.experience.saturating_add(owed.left.experience),
                battle_points: sum.battle_points.saturating_add(owed.left.battle_points),
            })
    }

    /// Whether an accept, a turn-in or a reset of any quest is under way.
    pub fn is_busy(&self) -> bool {
        let mut turn_ins = self.accepted.iter().map(|q| q.turn_in);
        !self.resetting.is_empty()
            || !self.pending_accepts.is_empty()
            || turn_ins.any(|state| state != TurnInState::Open)
    }

    /// Notes which finished quests may come again by now ([`super::schedule::open_again`]); whether that
    /// changed. They stay finished here, with their completions; only the client's list leaves them out.
    pub fn set_open_again(&mut self, quests: BTreeSet<QuestId>) -> bool {
        let is_new = self.open_again != quests;
        self.open_again = quests;
        is_new
    }

    /// Whether the finished quest `quest` may come again, as last noted.
    pub fn is_open_again(&self, quest: QuestId) -> bool {
        self.open_again.contains(&quest)
    }

    /// Starts a reset of the quests `which` names, accepted and finished: they are held until
    /// [`Self::reset_done`] or [`Self::reset_released`].
    pub fn begin_reset(&mut self, which: impl Fn(QuestId, &LogHash) -> bool) -> ResetPlan {
        let accepted = self.accepted.iter().map(|q| (q.quest, q.hash, q.count()));
        let finished = self.completed.values().map(|q| (q.quest, q.hash, q.count));
        let mut plan = ResetPlan::default();
        for (quest, hash, count) in accepted.chain(finished) {
            if !which(quest, &hash) {
                continue;
            }
            let waits = self.held(quest).is_some()
                || self.owed.contains_key(&quest)
                || self.pending_accepts.iter().any(|p| p.quest == quest);
            if waits {
                plan.waiting = plan.waiting.saturating_add(1);
            } else {
                plan.quests.push(QuestCount { quest, count });
            }
        }
        self.resetting
            .extend(plan.quests.iter().map(|known| known.quest));
        plan
    }

    /// The database deleted the rows of `quests`: the log forgets them.
    pub fn reset_done(&mut self, quests: &[QuestCount]) {
        for known in quests {
            self.resetting.remove(&known.quest);
            self.changed.remove(&known.quest);
            self.completed.remove(&known.quest);
            self.open_again.remove(&known.quest);
            self.accepted.retain(|q| q.quest != known.quest);
        }
    }

    /// The database deleted nothing: the quests go on as before.
    pub fn reset_released(&mut self, quests: &[QuestCount]) {
        for known in quests {
            self.resetting.remove(&known.quest);
        }
    }

    /// The accepted quests the entry ended ([`Self::from_stored`]), once: each needs its abandon job.
    pub fn take_ended(&mut self) -> Vec<QuestCount> {
        std::mem::take(&mut self.ended)
    }

    /// The changed quests a save may carry now.
    fn savable(&self) -> impl Iterator<Item = (&AcceptedQuest, u64)> {
        self.accepted
            .iter()
            .filter(move |q| self.held(q.quest).is_none())
            .filter_map(move |q| Some((q, *self.changed.get(&q.quest)?)))
    }

    /// What the next save writes (module documentation).
    pub fn save(&self) -> QuestSave {
        QuestSave {
            rows: self
                .savable()
                .map(|(q, _)| OpenQuestRow {
                    quest: q.quest,
                    hash: q.hash.stored,
                    tasks: q.tasks,
                    accepted_at: q.accepted_at,
                    expires_at: q.expires_at,
                    count: q.count(),
                })
                .collect(),
            owed: self
                .owed
                .iter()
                .map(|(quest, owed)| OwedMark {
                    quest: *quest,
                    count: owed.count,
                })
                .collect(),
        }
    }

    /// The versions [`Self::save`] carries now, to be kept until the writer's word.
    pub fn carry(&self) -> QuestCarry {
        QuestCarry(self.savable().map(|(q, v)| (q.quest, v)).collect())
    }

    /// The save that carried `carry` committed and wrote `report`: what did not change since is saved. A
    /// quest whose row the database did not take stays changed and is logged once.
    pub fn confirm(&mut self, character: CharacterId, carry: &QuestCarry, report: &SaveReport) {
        for (quest, version) in &carry.0 {
            if report.quests.contains(quest) {
                if self.changed.get(quest) == Some(version) {
                    self.changed.remove(quest);
                }
            } else if self.changed.contains_key(quest) && self.reported.insert(*quest) {
                tracing::error!(
                    character_id = character.0,
                    quest_id = quest.0,
                    "the database does not take the accepted quest; it is lost at the next logout"
                );
            }
        }
        for cleared in &report.owed {
            let Some(owed) = self
                .owed
                .get_mut(&cleared.mark.quest)
                .filter(|owed| owed.count == cleared.mark.count)
            else {
                continue;
            };
            if cleared.experience {
                owed.left.experience = 0;
            }
            if cleared.battle_points {
                owed.left.battle_points = 0;
            }
            if owed.left.is_empty() {
                self.owed.remove(&cleared.mark.quest);
            }
        }
    }
}

/// `now`, or the next microsecond after `past` when the clock says less.
fn later(past: Timestamp, now: Timestamp) -> Timestamp {
    if now > past {
        return now;
    }
    past.checked_add(jiff::SignedDuration::from_micros(1))
        .unwrap_or(past)
}
