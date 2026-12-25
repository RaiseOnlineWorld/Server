//! The quest rows of the in-memory character repository, with the rules of the Postgres one
//! ([`super::super::quest`]): what a save may write of a row, and the quest jobs.

use std::collections::BTreeMap;

use ro_util::{AccountId, CharacterId, QuestHash, QuestId};

use super::{Characters, MemCharacterRepo, locked};
use crate::repo::character::CharacterSnapshot;
use crate::repo::item::ItemRepoError;
use crate::repo::quest::{
    AbandonStep, OpenQuestRow, OwedCleared, OwedPoints, QUEST_COUNTERS, QuestChange, QuestCount,
    QuestJobError, QuestJobRecord, QuestRow, SaveReport, StoredState, abandon_step, reset_step,
};
use crate::repo::quest_reset::{DailyQuestReset, QuestResets};
use crate::repo::quest_txn::{
    QuestCompletion, QuestWrite, RowStep, SpinStep, StoredQuest, accept_step, complete_step,
    spin_step,
};
use crate::repo::skill_unlock::{
    SKILL_NOT_UNLOCKED, SKILL_UNLOCKED, SkillUnlock, SkillUnlockChange, SkillUnlockSource,
};

type Rows = BTreeMap<QuestId, QuestRow>;

fn stored(row: &QuestRow) -> StoredQuest {
    StoredQuest {
        completed: row.completed,
        count: row.count,
        accepted_at: row.accepted_at,
        completed_at: row.completed_at,
        owed: !row.owed.is_empty(),
    }
}

/// The partial unique index: whether another open row has `hash`.
fn hash_taken(rows: &Rows, quest: QuestId, hash: QuestHash) -> bool {
    rows.values()
        .any(|r| !r.completed && r.hash == hash && r.quest != quest)
}

/// Writes the accepted quest `new` as `step` says; `false`: its hash is taken.
fn open(rows: &mut Rows, new: &OpenQuestRow, step: RowStep) -> bool {
    let old = rows.get(&new.quest).filter(|_| step == RowStep::Update);
    let hash = old.map_or(new.hash, |old| old.hash);
    if hash_taken(rows, new.quest, hash) {
        return false;
    }
    let row = QuestRow {
        quest: new.quest,
        hash,
        completed: false,
        tasks: new.tasks,
        accepted_at: new.accepted_at,
        completed_at: old.and_then(|old| old.completed_at),
        count: old.map_or(0, |old| old.count),
        repeatable_at: old.and_then(|old| old.repeatable_at),
        expires_at: new.expires_at,
        owed: old.map_or_else(OwedPoints::default, |old| old.owed),
    };
    rows.insert(new.quest, row);
    true
}

fn finish(rows: &mut Rows, done: &QuestCompletion) {
    let hash = rows.get(&done.quest).map_or(done.hash, |old| old.hash);
    let row = QuestRow {
        quest: done.quest,
        hash,
        completed: true,
        tasks: [0; QUEST_COUNTERS],
        accepted_at: done.accepted_at,
        completed_at: Some(done.completed_at),
        count: done.count.saturating_add(1),
        repeatable_at: done.repeatable_at,
        expires_at: None,
        owed: done.owed,
    };
    rows.insert(done.quest, row);
}

/// The rows after the quest part `write` of an item transaction; `None`: refused.
pub(super) fn written(held: Option<&Rows>, write: &QuestWrite) -> Option<Rows> {
    let mut rows = held.cloned().unwrap_or_default();
    match write {
        QuestWrite::Accept(row) => {
            let step = accept_step(rows.get(&row.quest).map(stored).as_ref(), row)?;
            open(&mut rows, row, step).then_some(rows)
        }
        QuestWrite::Complete(done) => {
            complete_step(rows.get(&done.quest).map(stored).as_ref(), done)?;
            finish(&mut rows, done);
            Some(rows)
        }
    }
}

fn abandon(rows: &mut Rows, known: QuestCount) -> Result<(), QuestJobError> {
    match abandon_step(rows.get(&known.quest).map(state_of), known)? {
        AbandonStep::Keep => {}
        AbandonStep::Delete => {
            rows.remove(&known.quest);
        }
        AbandonStep::Close => {
            if let Some(row) = rows.get_mut(&known.quest) {
                row.completed = true;
                row.tasks = [0; QUEST_COUNTERS];
                row.expires_at = None;
            }
        }
    }
    Ok(())
}

fn state_of(row: &QuestRow) -> StoredState {
    StoredState {
        completed: row.completed,
        count: row.count,
        owed: !row.owed.is_empty(),
    }
}

/// Writes one accepted quest; whether the rows hold it now.
fn save_row(rows: &mut Rows, new: &OpenQuestRow) -> bool {
    match rows.get(&new.quest) {
        Some(old) => {
            let fits = if old.completed {
                old.completed_at.is_some_and(|at| at < new.accepted_at)
            } else {
                old.accepted_at <= new.accepted_at
            };
            if old.count != new.count || !fits || hash_taken(rows, new.quest, old.hash) {
                return false;
            }
            let same = !old.completed && old.accepted_at == new.accepted_at;
            let mut tasks = new.tasks;
            if same {
                for (task, stored) in tasks.iter_mut().zip(old.tasks) {
                    *task = stored.max(*task);
                }
            }
            let row = QuestRow {
                completed: false,
                tasks,
                accepted_at: new.accepted_at,
                expires_at: new.expires_at,
                ..old.clone()
            };
            rows.insert(new.quest, row);
            true
        }
        None => {
            if new.count != 0 || hash_taken(rows, new.quest, new.hash) {
                return false;
            }
            let row = QuestRow {
                quest: new.quest,
                hash: new.hash,
                completed: false,
                tasks: new.tasks,
                accepted_at: new.accepted_at,
                completed_at: None,
                count: 0,
                repeatable_at: None,
                expires_at: new.expires_at,
                owed: OwedPoints::default(),
            };
            rows.insert(new.quest, row);
            true
        }
    }
}

/// The quest part of the save `s`, after its character row was written.
pub(super) fn save(state: &mut Characters, s: &CharacterSnapshot) -> SaveReport {
    let awake_level = state
        .rows
        .iter()
        .find(|(row, deleted)| !*deleted && row.id == s.id)
        .map(|(row, _)| row.awake_level);
    let progress = s.progress.map(|p| p.awake_level);
    let rows = state.quests.entry(s.id).or_default();
    let mut paid = 0i64;
    let mut report = SaveReport::default();
    for row in &s.quests.rows {
        if save_row(rows, row) {
            report.quests.push(row.quest);
        }
    }
    for mark in &s.quests.owed {
        let Some(row) = rows
            .get_mut(&mark.quest)
            .filter(|row| row.count == mark.count)
        else {
            continue;
        };
        if progress.is_none() || progress == awake_level {
            row.owed.experience = 0;
        }
        paid = paid.saturating_add(std::mem::take(&mut row.owed.battle_points));
        report.owed.push(OwedCleared {
            mark: *mark,
            experience: row.owed.experience == 0,
            battle_points: row.owed.battle_points == 0,
        });
    }
    if let Some((row, _)) = state
        .rows
        .iter_mut()
        .find(|(row, deleted)| !*deleted && row.id == s.id)
    {
        row.loyalty = row.loyalty.saturating_add(paid);
        row.loyalty_monthly = row.loyalty_monthly.saturating_add(paid);
    }
    report
}

/// The rest of a daily reset: the rows of the account's other characters, and the days.
fn daily_reset(state: &mut Characters, character: CharacterId, reset: &DailyQuestReset) {
    if reset.character {
        state.quest_resets.insert(character, reset.at);
    }
    let Some(shared) = &reset.account else {
        return;
    };
    let others: Vec<CharacterId> = state
        .rows
        .iter()
        .map(|(row, _)| row)
        .filter(|row| row.account == shared.account && row.id != character)
        .map(|row| row.id)
        .collect();
    for other in others {
        if let Some(rows) = state.quests.get_mut(&other) {
            rows.retain(|quest, row| {
                let last = row.completed_at.max(Some(row.accepted_at));
                !shared.quests.contains(quest)
                    || last >= Some(shared.before)
                    || !row.owed.is_empty()
            });
        }
    }
    state.account_quest_resets.insert(shared.account, reset.at);
}

/// Whether a living character of `account` other than `character` has an unfinished quest at `at`.
pub(super) fn others_have_open(
    state: &Characters,
    account: AccountId,
    character: CharacterId,
    at: jiff::Timestamp,
) -> bool {
    let others = state
        .rows
        .iter()
        .filter(|(row, deleted)| !*deleted && row.account == account && row.id != character);
    others
        .filter_map(|(row, _)| state.quests.get(&row.id))
        .flat_map(|rows| rows.values())
        .any(|quest| !quest.completed && quest.expires_at.is_none_or(|end| end > at))
}

/// The unlocked skills after `change`, or the conflict that refuses it.
pub(super) fn changed_unlocks(
    held: Option<&BTreeMap<i32, SkillUnlockSource>>,
    change: &SkillUnlockChange,
) -> Result<BTreeMap<i32, SkillUnlockSource>, ItemRepoError> {
    let mut skills = held.cloned().unwrap_or_default();
    let mut open = |magic, source| match skills.insert(magic, source) {
        None => Ok(()),
        Some(_) => Err(ItemRepoError::Conflict(SKILL_UNLOCKED)),
    };
    match change {
        SkillUnlockChange::Open(unlock) => open(unlock.magic, unlock.source)?,
        SkillUnlockChange::Give(given) => {
            for magic in given {
                open(*magic, SkillUnlockSource::ClassChange)?;
            }
        }
        SkillUnlockChange::Move(moves) => {
            for step in moves {
                let source = skills
                    .remove(&step.from)
                    .ok_or(ItemRepoError::Conflict(SKILL_NOT_UNLOCKED))?;
                let kept = skills.entry(step.to).or_insert(source);
                *kept = source.min(*kept);
            }
        }
    }
    Ok(skills)
}

impl MemCharacterRepo {
    /// The quest rows of a character, by quest (empty for an unknown id).
    pub fn quests(&self, id: CharacterId) -> Vec<QuestRow> {
        locked(&self.state)
            .quests
            .get(&id)
            .map(|rows| rows.values().cloned().collect())
            .unwrap_or_default()
    }

    /// Writes a quest row as if it was stored before (a turn-in, for tests).
    pub fn set_quest(&self, id: CharacterId, row: QuestRow) {
        let mut state = locked(&self.state);
        state.quests.entry(id).or_default().insert(row.quest, row);
    }

    /// The earliest next spin of a character's quest wheel.
    pub fn next_wheel_spin(&self, id: CharacterId) -> Option<jiff::Timestamp> {
        locked(&self.state).wheel_spins.get(&id).copied()
    }

    /// The quest skills a character has unlocked, by number (empty for an unknown id).
    pub fn unlocked_skills(&self, id: CharacterId) -> Vec<SkillUnlock> {
        let state = locked(&self.state);
        let Some(skills) = state.unlocked_skills.get(&id) else {
            return Vec::new();
        };
        skills
            .iter()
            .map(|(magic, source)| SkillUnlock {
                magic: *magic,
                source: *source,
            })
            .collect()
    }

    /// The last daily quest resets of a character and its account.
    pub fn quest_resets(&self, id: CharacterId, account: AccountId) -> QuestResets {
        let state = locked(&self.state);
        QuestResets {
            character: state.quest_resets.get(&id).copied(),
            account: state.account_quest_resets.get(&account).copied(),
        }
    }

    pub(super) fn run_quest_job_now(&self, job: &QuestJobRecord) -> Result<(), QuestJobError> {
        let mut state = locked(&self.state);
        let state = &mut *state;
        let rows = state.quests.entry(job.character).or_default();
        match &job.change {
            QuestChange::Abandon(known) => abandon(rows, *known)?,
            QuestChange::AbandonWheel(known, next_spin) => {
                abandon(rows, *known)?;
                state.wheel_spins.insert(job.character, *next_spin);
            }
            QuestChange::Spin(spin) => {
                let refused = || QuestJobError::Conflict(spin.row.quest);
                let next = state.wheel_spins.get(&job.character).copied();
                let old = rows.get(&spin.row.quest).map(stored);
                match spin_step(next, old.as_ref(), spin).ok_or_else(refused)? {
                    SpinStep::Done => {}
                    SpinStep::Write(step) => {
                        if !open(rows, &spin.row, step) {
                            return Err(refused());
                        }
                        state.wheel_spins.insert(job.character, spin.next_spin);
                    }
                }
            }
            QuestChange::Reset(quests) => {
                // Every check before the first change: the job is one transaction.
                for known in quests {
                    reset_step(rows.get(&known.quest).map(state_of), *known)?;
                }
                for known in quests {
                    rows.remove(&known.quest);
                }
            }
            QuestChange::Daily(reset) => {
                for known in &reset.quests {
                    reset_step(rows.get(&known.quest).map(state_of), *known)?;
                }
                for known in &reset.quests {
                    rows.remove(&known.quest);
                }
                daily_reset(state, job.character, reset);
            }
        }
        Ok(())
    }
}
