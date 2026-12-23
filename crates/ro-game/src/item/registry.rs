//! Who holds which item in an instance (spec 11.4 "Registry scope", G-P3-31, Phase 4 Task 9): one serial
//! is held by one player of the instance in memory.
//!
//! **Why beside the database.** The primary key of the items refuses a second copy when it is written.
//! This registry finds one before it is used: an item that the memory of two players holds, after a fault
//! of the server, could be worn, used or offered by both until one of them writes it. It belongs to the
//! instance alone (R-ARCH-3); between two instances the database's key and the handover barrier stand.
//!
//! **How it stays right.** Every serial enters with its player ([`SerialRegistry::enter`]) or with the
//! transaction that makes or brings the item ([`SerialRegistry::insert`]), and goes the same two ways
//! ([`SerialRegistry::leave`], [`SerialRegistry::release`]). A player's items change in memory only where a
//! transaction is carried out, so the instance updates it there. The account's bank is part of its
//! character's inventory and is registered with it.
//!
//! **A second holder is refused and reported** (the instance's `serials.rs`): the player does not enter,
//! the item is not received. The first holder keeps it.

use std::collections::HashMap;

use ro_util::ItemSerial;

use super::Inventory;
use super::txn::{ItemOp, ItemTxn};
use crate::unit::PlayerId;

/// A serial that a second player would hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldElsewhere {
    /// The serial.
    pub serial: ItemSerial,
    /// The player that holds it.
    pub holder: PlayerId,
}

/// The holder of every serial in an instance (module documentation).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SerialRegistry {
    holders: HashMap<ItemSerial, PlayerId>,
}

impl SerialRegistry {
    /// The player that holds `serial`.
    pub fn holder(&self, serial: ItemSerial) -> Option<PlayerId> {
        self.holders.get(&serial).copied()
    }

    /// Serials held.
    pub fn len(&self) -> usize {
        self.holders.len()
    }

    /// `true` when nobody holds an item.
    pub fn is_empty(&self) -> bool {
        self.holders.is_empty()
    }

    /// The first item of `inventory`, of a player about to enter, that a player holds already.
    pub fn held_by_another(&self, inventory: &Inventory) -> Option<HeldElsewhere> {
        inventory.all().find_map(|entry| {
            let serial = entry.item.serial;
            let holder = self.holder(serial)?;
            Some(HeldElsewhere { serial, holder })
        })
    }

    /// The first item that `txn` would put into the inventory of `player` while another player holds it.
    pub fn taken_by_another(&self, player: PlayerId, txn: &ItemTxn) -> Option<HeldElsewhere> {
        inserted(txn).find_map(|serial| {
            let holder = self.holder(serial).filter(|holder| *holder != player)?;
            Some(HeldElsewhere { serial, holder })
        })
    }

    /// `player` entered with `inventory` (checked with [`Self::held_by_another`]).
    pub(crate) fn enter(&mut self, player: PlayerId, inventory: &Inventory) {
        for entry in inventory.all() {
            self.holders.insert(entry.item.serial, player);
        }
    }

    /// `player` left with `inventory`.
    pub(crate) fn leave(&mut self, player: PlayerId, inventory: &Inventory) {
        for entry in inventory.all() {
            self.remove(entry.item.serial, player);
        }
    }

    /// The items `txn` took from `player`, whose inventory is `after` now, are no longer held.
    pub(crate) fn release(&mut self, player: PlayerId, txn: &ItemTxn, after: &Inventory) {
        for op in txn.ops() {
            if let ItemOp::Delete { serial, .. }
            | ItemOp::Decrement { serial, .. }
            | ItemOp::TakeUses { serial, .. } = *op
                && after.find_serial(serial).is_none()
            {
                self.remove(serial, player);
            }
        }
    }

    /// The items `txn` put into the inventory of `player` (checked with [`Self::taken_by_another`]).
    pub(crate) fn insert(&mut self, player: PlayerId, txn: &ItemTxn) {
        for serial in inserted(txn) {
            self.holders.insert(serial, player);
        }
    }

    fn remove(&mut self, serial: ItemSerial, player: PlayerId) {
        if self.holder(serial) == Some(player) {
            self.holders.remove(&serial);
        }
    }
}

/// The serials `txn` puts into an inventory: a new item's and those of an item that exists already.
fn inserted(txn: &ItemTxn) -> impl Iterator<Item = ItemSerial> + '_ {
    txn.ops().iter().filter_map(|op| match op {
        ItemOp::Create { instance, .. } | ItemOp::Reinsert { instance, .. } => {
            Some(instance.serial)
        }
        _ => None,
    })
}
