//! What a player's memory holds of rewards the database still lists as waiting, or has just marked
//! delivered (Phase 7 Task 7).
//!
//! Experience and battle points are given in memory first. Their lines are named by every save from then on
//! until the player leaves ([`RewardLedger::settled_by_a_save`]), so the save that writes the new values
//! marks the lines in the same transaction, and a save that was coalesced, dropped or repeated changes
//! nothing about that.

use ro_db::{EventRoomRunId, EventRunId, RewardContent, RewardWrite};

/// A delivery that the database committed and memory has followed; the player is told of it once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivered {
    /// The lines.
    pub rows: Vec<i64>,
    /// The gold among them.
    pub gold: i64,
    /// The action points among them.
    pub action_points: i32,
}

/// The rewards of a player in this entry (module documentation).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RewardLedger {
    experience: Vec<i64>,
    loyalty: Vec<i64>,
    delivered: Vec<Delivered>,
    /// The rooms whose key was paid, until the dungeon desk is told (Phase 7 Task 10).
    entered: Vec<EventRoomRunId>,
    /// The rounds of a lucky draw a ticket was paid for, until the event service is told (Task 30a).
    tickets: Vec<EventRunId>,
    /// The wheels a spin was paid for, until who asked is told (Task 28).
    spins: Vec<i16>,
}

impl RewardLedger {
    /// The line `id` is about to be given in memory. Noted before the value changes: a level-up queues a
    /// save at once, and that save holds the value.
    pub(crate) fn given_in_memory(&mut self, id: i64, content: &RewardContent) {
        match content {
            RewardContent::Experience(_) => self.experience.push(id),
            RewardContent::Loyalty(_) => self.loyalty.push(id),
            RewardContent::Item(_) | RewardContent::Gold(_) | RewardContent::ActionPoints(_) => {}
        }
    }

    /// The lines a save settles: the experience when the save `writes_experience` (not while a price in
    /// experience waits, plan Phase 7 rules 4 and 5), the battle points when it `writes_loyalty`.
    pub fn settled_by_a_save(&self, writes_experience: bool, writes_loyalty: bool) -> Vec<i64> {
        let pick = |rows: &[i64], is_written: bool| {
            if is_written {
                rows.to_vec()
            } else {
                Vec::new()
            }
        };
        [
            pick(self.experience.as_slice(), writes_experience),
            pick(self.loyalty.as_slice(), writes_loyalty),
        ]
        .concat()
    }

    /// Whether battle points of rewards were given in memory.
    pub fn has_battle_points(&self) -> bool {
        !self.loyalty.is_empty()
    }

    /// The experience lines alone: for a transaction that writes the experience counter as a number.
    pub fn experience_rows(&self) -> &[i64] {
        &self.experience
    }

    /// The database committed `write`, whose transaction gave `gold` (apply phase).
    pub(crate) fn committed(&mut self, write: &RewardWrite, gold: i64) {
        match write {
            RewardWrite::Deliver {
                rows,
                action_points,
            } => self.delivered.push(Delivered {
                rows: rows.clone(),
                gold,
                action_points: *action_points,
            }),
            RewardWrite::Settle { .. } => {}
            RewardWrite::EnterRoom(entry) => self.entered.push(entry.run),
            RewardWrite::LuckyTicket(ticket) => self.tickets.push(ticket.run),
            RewardWrite::Spin(spin) => self.spins.push(spin.group_type),
            RewardWrite::Points { spin, .. } => {
                if let Some(spin) = spin {
                    self.spins.push(spin.group_type);
                }
            }
        }
    }

    /// Takes the word that the lines `rows` were delivered, if it came.
    pub(crate) fn take_delivered(&mut self, rows: &[i64]) -> Option<Delivered> {
        let index = self.delivered.iter().position(|done| done.rows == rows)?;
        Some(self.delivered.swap_remove(index))
    }

    /// Takes the word that the key for `room` is paid, if it came.
    pub(crate) fn take_entered(&mut self, room: EventRoomRunId) -> bool {
        let index = self.entered.iter().position(|entered| *entered == room);
        index.map(|index| self.entered.swap_remove(index)).is_some()
    }

    /// Takes the word that a ticket of the lucky draw `round` is paid, if it came.
    pub(crate) fn take_ticket(&mut self, round: EventRunId) -> bool {
        let index = self.tickets.iter().position(|paid| *paid == round);
        index.map(|index| self.tickets.swap_remove(index)).is_some()
    }

    /// Takes the word that a spin of the wheel is paid, if it came.
    pub(crate) fn take_spin(&mut self, wheel: i16) -> bool {
        let index = self.spins.iter().position(|paid| *paid == wheel);
        index.map(|index| self.spins.swap_remove(index)).is_some()
    }
}
