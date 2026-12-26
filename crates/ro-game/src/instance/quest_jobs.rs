//! The quest jobs of an instance (Phase 5 Task 8, [`crate::quest::log`]): abandon and reset are written at
//! once, each in a transaction of its own and in the character's order, never with a later save.
//!
//! - **Abandon** changes memory when its job is queued. When the job ends without a commit, memory and
//!   database disagree, and the player is disconnected as after a refused write-behind item transaction
//!   (K145): the next entry reads what the database holds.
//! - **Reset**, a GM's or the daily one (`quest_time.rs`), changes memory only after the commit; until then
//!   its quests are held, and after it the client gets both lists. A refusal because a
//!   quest is still owed points changes nothing and disconnects nobody: who asked for the reset asks again
//!   ([`crate::quest::log::ResetPlan::waiting`] says beforehand that some must wait).
//! - **A spin of the wheel** (Task 14, `quest_wheel.rs`) changes memory only after the commit too, and a
//!   refusal disconnects nobody.
//!
//! A player who leaves does not wait for its jobs: its final save is queued behind them, and the next entry
//! waits for the final save.

use ro_db::{QuestChange, QuestJobRecord, WheelSpin};
use ro_util::{CharacterId, QuestHash, QuestId};
use tokio::sync::oneshot;

use super::{Instance, LeaveReason};
use crate::persist::{PersistJob, QuestJob, QuestJobFailure};
use crate::quest::log::{LogHash, LogRefusal, ResetPlan};
use crate::quest::wheel::is_wheel_quest;
use crate::unit::PlayerId;

/// A quest job whose answer is awaited.
#[derive(Debug)]
pub(super) struct AwaitedQuestJob {
    change: QuestChange,
    /// A spin for a party, which its answer names.
    is_party: bool,
    done: oneshot::Receiver<Result<(), QuestJobFailure>>,
}

impl AwaitedQuestJob {
    /// Whether it is a daily reset.
    pub(super) fn is_daily(&self) -> bool {
        matches!(self.change, QuestChange::Daily(_))
    }
}

/// Why a quest was not abandoned. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbandonRefusal {
    /// The player is not here.
    NoPlayer,
    /// The log refuses it.
    Log(LogRefusal),
    /// The persistence queue took no job.
    Unavailable,
}

impl Instance {
    /// Ends the accepted quest `quest` of player `id` without a reward (an abandon, an expiry); the place
    /// it had in the list. Apply phase.
    pub fn abandon_quest(&mut self, id: PlayerId, quest: QuestId) -> Result<usize, AbandonRefusal> {
        let placed = self.players.get(id).ok_or(AbandonRefusal::NoPlayer)?;
        let known = placed
            .player
            .quests
            .may_abandon(quest)
            .map_err(AbandonRefusal::Log)?;
        // A quest of the wheel that ends unfinished starts the wait of a failure (Task 14).
        let next_spin = self
            .session
            .content
            .quests
            .quest(quest)
            .filter(|quest| is_wheel_quest(quest))
            .and_then(|_| {
                let ends = placed.player.quests.get(quest)?.expires_at;
                Some(
                    self.quest_settings
                        .wheel
                        .after_failure(self.quest_time()?, ends),
                )
            });
        let change = match next_spin {
            Some(next_spin) => QuestChange::AbandonWheel(known, next_spin),
            None => QuestChange::Abandon(known),
        };
        if !self.queue_quest_job(id, change, false) {
            return Err(AbandonRefusal::Unavailable);
        }
        let placed = self.players.get_mut(id).ok_or(AbandonRefusal::NoPlayer)?;
        let log = &mut placed.player.quests;
        if next_spin.is_some() {
            log.set_next_spin(next_spin);
        }
        log.abandon(quest).map_err(AbandonRefusal::Log)
    }

    /// Resets the quests of player `id` that `which` names, by number or hash, finished ones too: a GM's
    /// reset or the daily one. What is left waiting is in the plan. Apply phase.
    pub fn reset_quests(
        &mut self,
        id: PlayerId,
        which: impl Fn(QuestId, &LogHash) -> bool,
    ) -> ResetPlan {
        let Some(placed) = self.players.get_mut(id) else {
            return ResetPlan::default();
        };
        let mut plan = placed.player.quests.begin_reset(which);
        if plan.quests.is_empty() {
            return plan;
        }
        if !self.queue_quest_job(id, QuestChange::Reset(plan.quests.clone()), false) {
            if let Some(placed) = self.players.get_mut(id) {
                placed.player.quests.reset_released(&plan.quests);
            }
            plan.waiting = plan.waiting.saturating_add(plan.quests.len());
            plan.quests.clear();
        }
        plan
    }

    /// [`Self::reset_quests`] of every quest with one of `hashes`.
    pub fn reset_quest_hashes(&mut self, id: PlayerId, hashes: &[QuestHash]) -> ResetPlan {
        self.reset_quests(id, |_, held| hashes.iter().any(|hash| held.is(*hash)))
    }

    /// What the entry of player `id` found in its quest rows, right after it was inserted: a save that
    /// clears the owed points first, then the jobs that end the accepted quests this build does not have.
    pub(super) fn settle_loaded_quests(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let ended = placed.player.quests.take_ended();
        if !placed.player.quests.owed_points().is_empty() {
            self.save_progression(id);
        }
        for known in ended {
            // Refused by a full queue: the row stays, the next entry ends it (the queue logged it).
            self.queue_quest_job(id, QuestChange::Abandon(known), false);
        }
    }

    /// Queues `change` for player `id`; whether the queue took it. `is_party` is the kind of a spin.
    pub(super) fn queue_quest_job(
        &mut self,
        id: PlayerId,
        change: QuestChange,
        is_party: bool,
    ) -> bool {
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        // Nothing of a stay in a room of prepared characters is written (Phase 7 Task 17).
        if placed.player.is_detached() {
            return false;
        }
        let (done, answer) = oneshot::channel();
        let job = PersistJob::Quest(QuestJob {
            record: QuestJobRecord {
                character: placed.player.character,
                change: change.clone(),
            },
            done,
        });
        if self.persist.try_enqueue(job).is_err() {
            return false;
        }
        placed.quest_jobs.push_back(AwaitedQuestJob {
            change,
            is_party,
            done: answer,
        });
        true
    }

    /// Start of the apply phase: the answers to quest jobs that came in, without waiting.
    pub(super) fn settle_quest_jobs(&mut self) {
        let mut lost: Vec<(PlayerId, CharacterId, QuestJobFailure)> = Vec::new();
        let mut spins: Vec<(PlayerId, WheelSpin, bool, bool)> = Vec::new();
        let mut reset: Vec<PlayerId> = Vec::new();
        for (id, placed) in &mut self.players {
            while let Some(job) = placed.quest_jobs.front_mut() {
                let result = match job.done.try_recv() {
                    Ok(result) => result,
                    Err(oneshot::error::TryRecvError::Empty) => break,
                    Err(oneshot::error::TryRecvError::Closed) => Err(QuestJobFailure::Lost),
                };
                let Some(job) = placed.quest_jobs.pop_front() else {
                    break;
                };
                let log = &mut placed.player.quests;
                match (job.change, result) {
                    (QuestChange::Abandon(_) | QuestChange::AbandonWheel(..), Ok(())) => {}
                    (QuestChange::Spin(spin), Ok(())) => {
                        spins.push((id, spin, job.is_party, true));
                    }
                    // Nothing was written.
                    (
                        QuestChange::Spin(spin),
                        Err(QuestJobFailure::Refused | QuestJobFailure::Database),
                    ) => spins.push((id, spin, job.is_party, false)),
                    (QuestChange::Reset(quests), Ok(())) => {
                        log.reset_done(&quests);
                        reset.push(id);
                    }
                    (QuestChange::Daily(done), Ok(())) => {
                        log.reset_done(&done.quests);
                        let days = &mut placed.quest_resets;
                        if done.character {
                            days.character = Some(done.at);
                        }
                        if done.account.is_some() {
                            days.account = Some(done.at);
                        }
                        reset.push(id);
                    }
                    (QuestChange::Daily(refused), Err(QuestJobFailure::Owed)) => {
                        log.reset_released(&refused.quests);
                    }
                    (QuestChange::Reset(quests), Err(QuestJobFailure::Owed)) => {
                        log.reset_released(&quests);
                    }
                    // A reset without an answer keeps its quests held, so the final save does not write
                    // back what the database may have deleted.
                    (_, Err(failure)) => {
                        lost.push((id, placed.player.character, failure));
                        break;
                    }
                }
            }
        }
        for (id, spin, is_party, is_written) in spins {
            if is_written {
                self.spin_committed(id, &spin, is_party);
            } else {
                self.spin_refused(id, &spin);
            }
        }
        for id in reset {
            self.tell_quests(id);
        }
        for (id, character, failure) in lost {
            tracing::error!(
                character_id = character.0,
                ?failure,
                "a quest job was not written: memory and database disagree; the player is disconnected \
                 and loads the stored state next"
            );
            self.remove_player(id, LeaveReason::Kicked);
        }
    }
}
