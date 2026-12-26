//! Rewards of the in-memory character repository (Phase 7 Task 7), with the rules of the Postgres tables
//! ([`super::super::event_reward`], [`super::super::pending_reward`]): one claim per character and event,
//! one waiting line per key, each delivered once.

use std::collections::BTreeMap;

use ro_util::CharacterId;

use super::{Characters, MemCharacterRepo, locked};
use crate::DbError;
use crate::repo::event_reward::EventKey;
use crate::repo::event_room_run::EventRoomRunId;
use crate::repo::item::{
    ACTION_POINTS_FULL, ENTRY_REFUSED, ItemRepoError, ItemTxnRecord, REWARD_TAKEN, RewardWrite,
    SPIN_REFUSED, TICKET_REFUSED,
};
use crate::repo::pending_reward::{
    PendingReward, PendingRewardRepo, RewardContent, RewardLineRow, RewardSource,
};
use crate::repo::spin::SpinCount;

/// A row of `game.pending_reward` in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MemReward {
    character: CharacterId,
    source_id: i64,
    number: i16,
    row: PendingReward,
    delivered: bool,
}

/// The rewards of every character.
#[derive(Debug, Clone, Default)]
pub(super) struct MemRewards {
    rows: Vec<MemReward>,
    claims: Vec<(CharacterId, EventKey)>,
    /// The room each character entered with a key.
    entered: BTreeMap<CharacterId, EventRoomRunId>,
    /// The lucky draw tickets by round and player; every round sells.
    tickets: BTreeMap<(i64, CharacterId), i16>,
    /// The spins by player and wheel: the day and its count.
    spins: BTreeMap<(CharacterId, i16), (i32, i16)>,
}

impl MemRewards {
    fn holds_key(
        &self,
        character: CharacterId,
        source: RewardSource,
        source_id: i64,
        number: i16,
    ) -> bool {
        self.rows.iter().any(|held| {
            held.character == character
                && held.row.source == source
                && held.source_id == source_id
                && held.number == number
        })
    }

    fn park(
        &mut self,
        character: CharacterId,
        source: RewardSource,
        source_id: i64,
        lines: &[RewardLineRow],
    ) -> bool {
        if lines.is_empty()
            || lines
                .iter()
                .any(|line| self.holds_key(character, source, source_id, line.number))
        {
            return false;
        }
        for line in lines {
            let id = i64::try_from(self.rows.len())
                .unwrap_or(i64::MAX)
                .saturating_add(1);
            self.rows.push(MemReward {
                character,
                source_id,
                number: line.number,
                row: PendingReward {
                    id,
                    source,
                    content: line.content,
                },
                delivered: false,
            });
        }
        true
    }

    fn waits(&self, character: CharacterId, id: i64) -> bool {
        self.rows
            .iter()
            .any(|held| held.row.id == id && held.character == character && !held.delivered)
    }

    fn mark(&mut self, character: CharacterId, ids: &[i64], when: impl Fn(&RewardContent) -> bool) {
        for held in &mut self.rows {
            if held.character == character && ids.contains(&held.row.id) && when(&held.row.content)
            {
                held.delivered = true;
            }
        }
    }
}

/// Whether what `txn` writes of a reward is possible; checked before anything of the transaction is applied.
/// Returns the action points of the character afterwards, when they change.
pub(super) fn check(
    state: &Characters,
    txn: &ItemTxnRecord,
    action_points: i32,
) -> Result<Option<i32>, ItemRepoError> {
    let taken = ItemRepoError::Conflict(REWARD_TAKEN);
    match txn.reward.as_deref() {
        None | Some(RewardWrite::Settle { .. }) => Ok(None),
        // The rooms are not in this memory: only that a character enters one at a time.
        Some(RewardWrite::EnterRoom(batch)) => {
            if batch
                .members
                .iter()
                .any(|m| state.rewards.entered.contains_key(&m.character))
            {
                Err(ItemRepoError::Conflict(ENTRY_REFUSED))
            } else {
                Ok(None)
            }
        }
        Some(RewardWrite::LuckyTicket(ticket)) => {
            let owned = state
                .rewards
                .tickets
                .get(&(ticket.run.0, txn.character))
                .copied()
                .unwrap_or(0);
            if owned.saturating_add(ticket.tickets) <= ticket.limit {
                Ok(None)
            } else {
                Err(ItemRepoError::Conflict(TICKET_REFUSED))
            }
        }
        Some(RewardWrite::Spin(spin)) => {
            let count = spun(state, txn.character, *spin).1;
            if spin.limit.is_none_or(|limit| count <= limit) {
                Ok(None)
            } else {
                Err(ItemRepoError::Conflict(SPIN_REFUSED))
            }
        }
        Some(RewardWrite::Claim { key, waiting, .. }) => {
            let (source, number) = key.source();
            let free = !state.rewards.claims.contains(&(txn.character, *key))
                && !waiting.iter().any(|line| {
                    state
                        .rewards
                        .holds_key(txn.character, source, number, line.number)
                });
            if free { Ok(None) } else { Err(taken) }
        }
        Some(RewardWrite::Deliver {
            rows,
            action_points: given,
        }) => {
            if !rows
                .iter()
                .all(|id| state.rewards.waits(txn.character, *id))
            {
                return Err(taken);
            }
            match given {
                0 => Ok(None),
                given => action_points
                    .checked_add(*given)
                    .filter(|_| *given > 0)
                    .map(Some)
                    .ok_or(ItemRepoError::Conflict(ACTION_POINTS_FULL)),
            }
        }
    }
}

/// Writes what [`check`] allowed.
pub(super) fn write(state: &mut Characters, txn: &ItemTxnRecord) {
    match txn.reward.as_deref() {
        None => {}
        Some(RewardWrite::Claim { key, waiting, .. }) => {
            let (source, number) = key.source();
            state.rewards.claims.push((txn.character, *key));
            state.rewards.park(txn.character, source, number, waiting);
        }
        Some(RewardWrite::Deliver { rows, .. } | RewardWrite::Settle { rows }) => {
            state.rewards.mark(txn.character, rows, |_| true);
        }
        Some(RewardWrite::LuckyTicket(ticket)) => {
            let owned = state
                .rewards
                .tickets
                .entry((ticket.run.0, txn.character))
                .or_default();
            *owned = owned.saturating_add(ticket.tickets);
        }
        Some(RewardWrite::Spin(spin)) => {
            let after = spun(state, txn.character, *spin);
            let key = (txn.character, spin.group_type);
            state.rewards.spins.insert(key, after);
        }
        Some(RewardWrite::EnterRoom(batch)) => {
            for member in &batch.members {
                state.rewards.entered.insert(member.character, batch.run);
            }
        }
    }
}

/// The day and its count after `spin`, by the rule of Postgres.
fn spun(state: &Characters, character: CharacterId, spin: SpinCount) -> (i32, i16) {
    match state.rewards.spins.get(&(character, spin.group_type)) {
        Some((day, count)) if *day >= spin.day => (*day, count.saturating_add(spin.spins)),
        _ => (spin.day, spin.spins),
    }
}

/// Settles the rows a save names, like the Postgres save: experience only when the save wrote it.
pub(super) fn settle(
    state: &mut Characters,
    character: CharacterId,
    ids: &[i64],
    wrote_experience: bool,
) {
    state.rewards.mark(character, ids, |content| match content {
        RewardContent::Experience(_) => wrote_experience,
        RewardContent::Loyalty(_) => true,
        _ => false,
    });
}

impl MemCharacterRepo {
    /// The server's own write of a reward (test support): the claim of an event, if `key` names one, and
    /// the lines. `false` = it was written before.
    pub fn pay_reward(
        &self,
        character: CharacterId,
        key: EventKey,
        lines: &[RewardLineRow],
    ) -> bool {
        let mut state = locked(&self.state);
        if state.rewards.claims.contains(&(character, key)) {
            return false;
        }
        let (source, number) = key.source();
        state.rewards.claims.push((character, key));
        state.rewards.park(character, source, number, lines)
    }

    /// The room `character` entered with a key (test support).
    pub fn entered_room(&self, character: CharacterId) -> Option<EventRoomRunId> {
        locked(&self.state).rewards.entered.get(&character).copied()
    }

    /// The lines of a character that are not delivered.
    pub fn waiting_rewards(&self, character: CharacterId) -> Vec<PendingReward> {
        locked(&self.state)
            .rewards
            .rows
            .iter()
            .filter(|held| held.character == character && !held.delivered)
            .map(|held| held.row)
            .collect()
    }
}

impl PendingRewardRepo for MemCharacterRepo {
    fn waiting(
        &self,
        character: CharacterId,
        after: i64,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<PendingReward>, DbError>> + Send {
        let mut rows = self.waiting_rewards(character);
        rows.retain(|row| row.id > after);
        rows.sort_by_key(|row| row.id);
        rows.truncate(usize::from(limit));
        std::future::ready(Ok(rows))
    }
}
