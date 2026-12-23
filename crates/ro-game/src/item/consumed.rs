//! Consumable uses kept in memory (K173 (1), widened by K176; amending D-1's Consume class for every
//! item an item use or a cast landing takes: arrows, potions, food, scrolls and self-revive items;
//! spec 11.4, `docs/phase-3/anti-dupe.md` §7). The revive stones taken when a skill revive is
//! accepted, the reset item, the gate and the repair cost stay queued Consumes.
//!
//! The item of a cast is taken from its stack in memory when the landing is applied, and no
//! persistence job is queued for it (`instance::items`, `Instance::try_keep_consume`). The pieces
//! are noted here, one entry per stack: its serial, the slot the pieces were taken from and the
//! pieces. An entry leaves the ledger in one of two ways:
//! - **Carried by an item transaction.** A transaction of any class that touches the slot of an
//!   entry (a move, a split, a sale, a purchase or a pick-up into the slot an emptied stack left, a
//!   gate's, a repair's, a revive stone's or a reset item's Consume) takes the entry and writes it
//!   first, in its own database transaction ([`ro_db::ItemTxnRecord::carried`]): its conditions then
//!   meet the stack as memory holds it, and the row of an emptied stack is gone before a new item
//!   takes its slot. The entry is in flight until the answer: a commit ends it, a refusal or a drop
//!   gives it back (the database holds none of it), an unknown outcome ends it as well (the player
//!   is disconnected and loads what the database decided, K145: at most once).
//! - **Written by a save.** Every character save (the periodic one, the level-up's, the final save
//!   of a leave or a transfer) takes every entry ([`ro_db::CharacterSnapshot::item_decrements`]);
//!   a snapshot the queue does not take gives them back.
//!
//! **Why an entry's slot stays right.** An item moves only by a transaction, and a transaction that
//! moves it touches its slot, so it carries the entry first; whatever enters the slot an emptied
//! stack left touches that slot as well. A pending Exchange locks every slot it touches, the
//! carried ones among them, so nothing uses or enters them until its answer. An entry given back
//! keeps the slot it was carried from, which the refused transaction did not change in the
//! database. The key is the serial and the slot, so a serial that memory and the database place
//! apart (a refused write-behind change, after which the player is disconnected) keeps one entry
//! per place instead of merging into a wrong one.
//!
//! **No dupe.** The database holds at least what memory holds: a decrement only takes pieces, and
//! only after memory took them. A crash, or a lost instance, loses the entries not written yet:
//! the uses since the last write come back (a rollback, accepted by K173 (1)), nothing is made
//! twice.
//!
//! Inspiration (K40): HDKO keeps a character's items in memory and writes them with its periodic
//! save (`docs/bot/22-persistence-and-character-lifecycle.md`: the `strItem` blob of `user_data`,
//! the ~60 s autosave of `GameSession.cpp`); the relative decrement and the carrying rule are this
//! project's (K173 (1)).

use std::collections::{BTreeMap, BTreeSet};

use ro_db::ItemDecrement;
use ro_util::ItemSerial;

use super::record::place;
use super::request::ItemTxnFailure;
use super::{SlotRef, TxnId};

/// Pieces taken in memory from one stack and not written yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Consumed {
    /// The stack's serial.
    pub serial: ItemSerial,
    /// The slot the pieces were taken from (the stack's place in the database when the entry is
    /// written).
    pub at: SlotRef,
    /// The pieces, at least 1.
    pub by: u32,
}

impl Consumed {
    /// The decrement the repository writes. A count beyond `i32::MAX` (never reached: a stack
    /// holds far fewer pieces) is written as `i32::MAX`, which the database refuses: memory and
    /// the database then disagree by pieces memory no longer holds, never by pieces it made.
    pub fn record(&self) -> ItemDecrement {
        ItemDecrement {
            at: place(self.at),
            serial: self.serial.0,
            by: i32::try_from(self.by).unwrap_or(i32::MAX),
        }
    }
}

/// How the transaction that carried entries ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settled {
    /// It committed: the database holds the decrements.
    Committed,
    /// The database holds none of it (refused before the commit, or dropped): the entries come
    /// back.
    NotWritten,
    /// Whether it committed is unknown (K145): the entries are not written again, the player is
    /// disconnected and loads what the database decided.
    Unknown,
}

impl Settled {
    /// The settlement of the writer's answer `result`.
    pub fn of(result: &Result<(), ItemTxnFailure>) -> Self {
        match result {
            Ok(()) => Self::Committed,
            Err(failure) if failure.is_outcome_unknown() => Self::Unknown,
            Err(_) => Self::NotWritten,
        }
    }
}

/// The consumable uses of one player kept in memory (module documentation).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConsumeLedger {
    /// Pieces not handed to the database, by stack and slot.
    pending: BTreeMap<(ItemSerial, SlotRef), u32>,
    /// Pieces an item transaction carries, until its answer.
    in_flight: BTreeMap<TxnId, Vec<Consumed>>,
}

impl ConsumeLedger {
    /// Notes `by` pieces taken from the stack `serial` at `at` (saturating: a stack never holds
    /// enough pieces to reach the bound). A count of 0 notes nothing.
    pub fn note(&mut self, serial: ItemSerial, at: SlotRef, by: u32) {
        if by == 0 {
            return;
        }
        let pieces = self.pending.entry((serial, at)).or_default();
        *pieces = pieces.saturating_add(by);
    }

    /// The entries not handed to the database, by serial and slot.
    pub fn pending(&self) -> impl Iterator<Item = Consumed> + '_ {
        self.pending
            .iter()
            .map(|(&(serial, at), &by)| Consumed { serial, at, by })
    }

    /// The pieces of `serial` not handed to the database, over every slot.
    pub fn pending_of(&self, serial: ItemSerial) -> u32 {
        self.pending
            .iter()
            .filter(|((s, _), _)| *s == serial)
            .fold(0u32, |sum, (_, by)| sum.saturating_add(*by))
    }

    /// The entries carried by item transactions that wait for their answers.
    pub fn in_flight(&self) -> impl Iterator<Item = Consumed> + '_ {
        self.in_flight.values().flatten().copied()
    }

    /// Whether no entry waits to be written (pending or in flight).
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.in_flight.is_empty()
    }

    /// Takes the entries whose slot is in `touched` (a transaction's slots): what that
    /// transaction carries.
    pub fn take_touched(&mut self, touched: &BTreeSet<SlotRef>) -> Vec<Consumed> {
        let keys: Vec<(ItemSerial, SlotRef)> = self
            .pending
            .keys()
            .filter(|(_, at)| touched.contains(at))
            .copied()
            .collect();
        keys.into_iter()
            .filter_map(|key| {
                self.pending.remove(&key).map(|by| Consumed {
                    serial: key.0,
                    at: key.1,
                    by,
                })
            })
            .collect()
    }

    /// Takes every entry not handed to the database: what a save writes.
    pub fn take_all(&mut self) -> Vec<Consumed> {
        std::mem::take(&mut self.pending)
            .into_iter()
            .map(|((serial, at), by)| Consumed { serial, at, by })
            .collect()
    }

    /// Gives `taken` back (a job the queue did not take, a transaction the database did not
    /// write), added to what was noted since.
    pub fn give_back(&mut self, taken: impl IntoIterator<Item = Consumed>) {
        for entry in taken {
            self.note(entry.serial, entry.at, entry.by);
        }
    }

    /// The transaction `txn` was queued carrying `carried`: they wait for its answer.
    pub fn carry(&mut self, txn: TxnId, carried: Vec<Consumed>) {
        if !carried.is_empty() {
            self.in_flight.entry(txn).or_default().extend(carried);
        }
    }

    /// The transaction `txn` ended as `settled`: what it carried is written, comes back, or is left
    /// to the database (module documentation).
    pub fn settle(&mut self, txn: TxnId, settled: Settled) {
        let Some(carried) = self.in_flight.remove(&txn) else {
            return;
        };
        if settled == Settled::NotWritten {
            self.give_back(carried);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ConsumeLedger, Consumed, Settled};
    use crate::item::{Container, ItemTxnFailure, SlotRef, TxnId};
    use ro_util::ItemSerial;
    use std::collections::BTreeSet;

    fn inv(index: u16) -> SlotRef {
        SlotRef::new(Container::Inventory, index).unwrap_or_else(|| panic!("slot {index}"))
    }

    #[test]
    fn many_uses_of_one_stack_are_one_entry() {
        let mut ledger = ConsumeLedger::default();
        for _ in 0..10_000 {
            ledger.note(ItemSerial(7), inv(2), 1);
        }
        ledger.note(ItemSerial(8), inv(3), 0);
        let entries: Vec<Consumed> = ledger.pending().collect();
        assert_eq!(
            entries,
            [Consumed {
                serial: ItemSerial(7),
                at: inv(2),
                by: 10_000
            }]
        );
        ledger.note(ItemSerial(7), inv(2), u32::MAX);
        assert_eq!(ledger.pending_of(ItemSerial(7)), u32::MAX, "saturated");
    }

    #[test]
    fn a_transaction_takes_the_entries_of_the_slots_it_touches_only() {
        let mut ledger = ConsumeLedger::default();
        ledger.note(ItemSerial(7), inv(2), 3);
        ledger.note(ItemSerial(8), inv(5), 4);
        let touched: BTreeSet<SlotRef> = [inv(2), inv(9)].into_iter().collect();
        let carried = ledger.take_touched(&touched);
        assert_eq!(
            carried,
            [Consumed {
                serial: ItemSerial(7),
                at: inv(2),
                by: 3
            }]
        );
        assert_eq!(ledger.pending_of(ItemSerial(7)), 0);
        assert_eq!(ledger.pending_of(ItemSerial(8)), 4);
    }

    #[test]
    fn a_refusal_gives_the_carried_pieces_back_a_commit_or_an_unknown_outcome_does_not() {
        for (result, back) in [
            (Ok(()), 0),
            (Err(ItemTxnFailure::Conflict), 3),
            (Err(ItemTxnFailure::Database), 3),
            (Err(ItemTxnFailure::OutcomeUnknown), 0),
            (Err(ItemTxnFailure::Lost), 0),
        ] {
            let mut ledger = ConsumeLedger::default();
            ledger.note(ItemSerial(7), inv(2), 3);
            let carried = ledger.take_touched(&[inv(2)].into_iter().collect());
            ledger.carry(TxnId(4), carried);
            assert_eq!(ledger.in_flight().count(), 1, "vacuum guard: in flight");
            // Used again while the transaction waits (a write-behind one does not lock).
            ledger.note(ItemSerial(7), inv(2), 1);
            ledger.settle(TxnId(4), Settled::of(&result));
            assert_eq!(ledger.in_flight().count(), 0);
            assert_eq!(
                ledger.pending_of(ItemSerial(7)),
                1 + back,
                "{result:?}: given back {back}"
            );
        }
    }

    #[test]
    fn a_save_takes_everything_and_a_refused_save_gives_it_back() {
        let mut ledger = ConsumeLedger::default();
        ledger.note(ItemSerial(7), inv(2), 3);
        ledger.note(ItemSerial(8), inv(5), 4);
        let taken = ledger.take_all();
        assert_eq!(taken.len(), 2);
        assert!(ledger.is_empty());
        ledger.note(ItemSerial(7), inv(2), 1);
        ledger.give_back(taken);
        assert_eq!(ledger.pending_of(ItemSerial(7)), 4);
        assert_eq!(ledger.pending_of(ItemSerial(8)), 4);
    }

    #[test]
    fn one_serial_in_two_places_keeps_two_entries() {
        let mut ledger = ConsumeLedger::default();
        ledger.note(ItemSerial(7), inv(2), 3);
        ledger.note(ItemSerial(7), inv(6), 1);
        assert_eq!(ledger.pending().count(), 2);
        assert_eq!(ledger.pending_of(ItemSerial(7)), 4);
    }
}
