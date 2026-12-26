//! Items of a character and the item transaction core (spec 11.4, R-ARCH-7; plan Phase 3 Task 15).
//!
//! - [`container`]: the character's three containers, the account's bank, and the range-checked
//!   [`SlotRef`].
//! - [`instance`]: one item or stack, [`ItemInstance`].
//! - [`Inventory`] (this file): which item is in which slot, and the locks of pending exchanges.
//! - [`stack`]: checked stack arithmetic. [`weight`]: the carried weight.
//! - [`serial`]: where new serials come from.
//! - [`txn`]: the transaction types; [`plan`], the pure planner; `apply.rs`, carrying a
//!   transaction out on the inventory.
//! - On the wire (Task 19): [`inbound`], the client's inventory requests; [`notice`], what a
//!   change tells the client; [`wire`], the records; [`consume`], item use and ammunition;
//!   [`bag`], the bag requests (Phase 4 Task 7); [`bank`], the bank requests (Phase 4 Task 8);
//!   `layout.rs`, sort and clear.
//! - [`protection`]: the protected item and what it refuses (K193 (1)); [`service`]: the item protection,
//!   the cross exchange, the recovery and the item combine (Phase 4 Task 11c).
//! - [`quiver`]: the Quiver of Eternity, whose holder keeps its arrows (K241).
//! - [`consumed`]: the pieces of consumables used in memory and not written yet (K173 (1)).
//!
//! **Items and gold change only here.** A system never edits a slot or the balance: it plans an
//! [`ItemTxn`] in compute (read-only) and proposes it as
//! [`Effect::ItemTxn`](crate::effect::Effect::ItemTxn); the apply phase executes it
//! (`instance::items`). Character saves never write item places, amounts or gold as values; only
//! item transactions do, in the character's queue order, so a stale save can never move an item or
//! a balance back. A save writes only what memory changed relatively or conditionally: the pieces
//! used in memory ([`consumed`], K173 (1)) and the worn durations (K171 (1)).
//!
//! **Locks.** A pending exchange locks the slots it touches and reserves the gold and the weight it
//! moves ([`Inventory::is_locked`], [`Reserve`]). A locked slot cannot enter a second transaction,
//! is never offered as a free slot and is never merged into. The lock lives in memory only
//! (`item_instance.md` section 4: flag 18 is never stored).
//!
//! Inspiration (K138, K40): HDKO `docs/server/ItemSerial.md` and `PersistenceSystem.md` for the
//! server-made serial and the audit row in the change's transaction. The commit classes, the
//! conditional writes and the locks are this project's design (spec 11.4).

mod apply;
pub mod bag;
pub mod bank;
pub mod become_item;
pub mod binding;
pub mod bound;
pub mod consume;
pub mod consumed;
pub mod container;
pub mod expiry;
pub mod inbound;
pub mod instance;
mod layout;
pub mod link;
pub mod notice;
mod planner;
pub mod protection;
pub mod quiver;
pub mod reason;
mod record;
pub mod registry;
pub mod request;
pub mod rune;
pub mod rune_expiry;
pub mod serial;
pub mod service;
pub mod stack;
mod store;
pub mod trade_side;
pub mod txn;
pub mod weight;
pub mod wire;

use std::collections::BTreeSet;

use ro_content::ItemTable;
use ro_db::CharacterItem;
use ro_protocol::enums::ELogTimingProcessSourceType;
use ro_util::{ItemId, ItemSerial};

pub use become_item::{Upgrade, UpgradeOutcome};
pub use consume::{AmmoKind, UseError, ammo, cast_item, use_for_magic, use_item};
pub use consumed::{ConsumeLedger, Consumed, Settled};
pub use container::{Container, SlotRef};
pub use inbound::ItemRpc;
pub use instance::{ItemInstance, NewItem};
pub use notice::{Outgoing, TxnNotice};
pub use planner::plan;
pub use request::{
    Exchange, Give, ItemTxnFailure, Receive, TxnAction, TxnError, TxnLimits, TxnRequest,
    count_from_wire,
};
pub use serial::{CountingSerials, CsprngSerials, SerialSource};
use store::Store;
pub use txn::{Counterpart, EconomyReason, ItemOp, ItemTxn, TxnClass, TxnId};
pub use wire::ItemCall;

/// Why an item value or an inventory change is not usable. A server-side fault or a stale
/// change, never a client's choice: the client-facing refusals are [`TxnError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ItemError {
    /// A stored value is not a value of its enum or does not fit its type; names the column.
    #[error("stored value of `{0}` is out of range")]
    StoredValue(&'static str),
    /// A stored value of the item `serial` is not a value of its enum or does not fit its type
    /// (the character's entry is refused, Task 15 review M17).
    #[error("stored item {serial}: `{column}` is out of range")]
    StoredItem {
        /// The item's serial.
        serial: i64,
        /// The column.
        column: &'static str,
    },
    /// The content has no such item.
    #[error("unknown item {0}")]
    UnknownItem(i32),
    /// A stored item lies outside the character's containers or slots.
    #[error("item {serial} in container {container} slot {slot} has no place")]
    NoPlace {
        /// The item's serial.
        serial: i64,
        /// Its stored container.
        container: i16,
        /// Its stored slot.
        slot: i32,
    },
    /// The slot already holds an item.
    #[error("slot {0:?} already holds an item")]
    Occupied(SlotRef),
    /// The serial is already in the inventory: a dupe signal (item_instance.md "Duplicate
    /// detection").
    #[error("serial {0} is already in the inventory")]
    DuplicateSerial(i64),
    /// A weight does not fit its type.
    #[error("the carried weight overflows")]
    WeightOverflow,
    /// A change does not fit the inventory as it is now (it was planned against another state);
    /// names the check that failed. Nothing was changed.
    #[error("item change does not fit the inventory: {0}")]
    Stale(&'static str),
}

/// What the pending exchanges of a character hold back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reserve {
    /// Gold the pending exchanges will take: not spendable by another transaction.
    pub gold_out: i64,
    /// Gold the pending exchanges will give: it counts against the carry cap.
    pub gold_in: i64,
    /// Weight the pending exchanges will add: it counts against the maximum weight.
    pub weight_in: u32,
}

/// An exchange that waits for its database commit (spec 11.4 "lock first, apply after commit"):
/// its slots are locked and its gold and weight reserved in the owner's [`Inventory`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTxn {
    /// The exchange.
    pub txn: ItemTxn,
    /// The weight it reserved.
    pub weight_in: u32,
    /// Its first attempt was refused because a serial was taken; it runs with new serials (K58).
    pub retried: bool,
    /// What its owner's client is told when the reply arrives (Task 19).
    pub notice: TxnNotice,
}

/// An item in a slot and what the wire writer needs to know about its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    instance: ItemInstance,
    /// The item's kind stacks (`content.item.countable` = 1): a plain stack is sent with serial 0.
    stack: bool,
}

/// One filled slot, as the writers and the weight read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    /// The slot.
    pub at: SlotRef,
    /// The item in it.
    pub item: &'a ItemInstance,
    /// Whether the item's kind stacks.
    pub is_stack: bool,
}

/// A slot whose content changed, with the item it holds now (`None` = empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotChange {
    /// The slot.
    pub at: SlotRef,
    /// What it holds after the change.
    pub item: Option<ItemInstance>,
    /// The kind of that item counts uses in its duration (`ItemDef::counts_uses`).
    pub counts_uses: bool,
}

/// The items a character holds: its inventory, equipment and bags, and the bank of its account.
/// Empty slots have no entry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Inventory {
    slots: Store,
    /// Slots a pending exchange touches.
    locked: BTreeSet<SlotRef>,
    /// Slots a trade offer holds (Phase 4 Task 10, [`crate::trade`]): locked as well.
    offered: BTreeSet<SlotRef>,
    reserve: Reserve,
    /// When the first binding of a web shop piece ends ([`bound`]).
    earliest_bound_end: bound::EarliestEnd,
}

impl Inventory {
    /// An inventory without items.
    pub fn new() -> Self {
        Self::default()
    }

    /// The stored items of a character and of its account's bank, placed by container and slot.
    ///
    /// An item the content does not know is left out and reported at `error` (G-P4-16, Phase 8 Task 11):
    /// its owner plays without it and its row stays, since no save and no transaction names a serial that
    /// memory does not hold. The key of `content.item` keeps such a row out today; one is a fault of an
    /// import, not of the player. Its slot looks free: a change into it is refused by the database and
    /// disconnects (K145), so nothing is lost there either.
    ///
    /// # Errors
    /// [`ItemError`] when an item lies outside the containers, shares a slot or a serial with another
    /// one, or carries a value outside its type ([`ItemError::StoredItem`] names the item and the
    /// column).
    pub fn from_stored(stored: &[CharacterItem], items: &ItemTable) -> Result<Self, ItemError> {
        let mut inventory = Self::new();
        for row in stored {
            let Some(def) = items.get(ItemId(row.item_id)) else {
                tracing::error!(
                    item_serial = row.serial,
                    item_id = row.item_id,
                    container = row.container,
                    slot = row.slot_number,
                    "a stored item the content does not know is kept aside; its owner plays without it"
                );
                continue;
            };
            let instance = ItemInstance::from_stored(row).map_err(|error| match error {
                ItemError::StoredValue(column) => ItemError::StoredItem {
                    serial: row.serial,
                    column,
                },
                other => other,
            })?;
            let no_place = ItemError::NoPlace {
                serial: row.serial,
                container: row.container,
                slot: row.slot_number,
            };
            let at = u8::try_from(row.container)
                .ok()
                .and_then(|c| ELogTimingProcessSourceType::try_from(c).ok())
                .and_then(Container::from_source_type)
                .zip(u16::try_from(row.slot_number).ok())
                .and_then(|(container, index)| SlotRef::new(container, index))
                .ok_or(no_place)?;
            inventory.place(at, instance, def.is_stack())?;
        }
        Ok(inventory)
    }

    /// Puts `instance` into the empty slot `at`; `is_stack` says whether its kind stacks. For a
    /// loaded character and for tests: a running game changes items only through transactions.
    ///
    /// # Errors
    /// [`ItemError::Occupied`], [`ItemError::DuplicateSerial`], or [`ItemError::StoredValue`] for
    /// an item without pieces or without a valid serial.
    pub fn place(
        &mut self,
        at: SlotRef,
        instance: ItemInstance,
        is_stack: bool,
    ) -> Result<(), ItemError> {
        if !instance.serial.is_valid() {
            return Err(ItemError::StoredValue("item_serial"));
        }
        if instance.amount == 0 {
            return Err(ItemError::StoredValue("amount"));
        }
        if self.slots.contains_key(&at) {
            return Err(ItemError::Occupied(at));
        }
        if self.find_serial(instance.serial).is_some() {
            return Err(ItemError::DuplicateSerial(instance.serial.0));
        }
        self.earliest_bound_end.note(&instance);
        self.slots.insert(
            at,
            Held {
                instance,
                stack: is_stack,
            },
        );
        Ok(())
    }

    /// The item in `at`, if the slot is filled.
    pub fn get(&self, at: SlotRef) -> Option<&ItemInstance> {
        self.slots.get(&at).map(|held| &held.instance)
    }

    /// The filled slots of `container`, by slot.
    pub fn iter(&self, container: Container) -> impl Iterator<Item = (SlotRef, &ItemInstance)> {
        self.entries(container).map(|entry| (entry.at, entry.item))
    }

    /// The filled slots of `container`, by slot, with what the writers need.
    pub fn entries(&self, container: Container) -> impl Iterator<Item = Entry<'_>> {
        self.slots.of(container).map(|(at, held)| Entry {
            at: *at,
            item: &held.instance,
            is_stack: held.stack,
        })
    }

    /// Every filled slot, by container and slot.
    pub fn all(&self) -> impl Iterator<Item = Entry<'_>> {
        self.slots.iter().map(|(at, held)| Entry {
            at: *at,
            item: &held.instance,
            is_stack: held.stack,
        })
    }

    /// Number of filled slots.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// `true` when the character holds no item.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The slot that holds the item with this serial.
    pub fn find_serial(&self, serial: ItemSerial) -> Option<SlotRef> {
        self.slots
            .iter()
            .find(|(_, held)| held.instance.serial == serial)
            .map(|(at, _)| *at)
    }

    /// The lowest slot of `container` that is neither filled nor locked by a pending exchange.
    pub fn first_free(&self, container: Container) -> Option<SlotRef> {
        (0..container.slot_count())
            .filter_map(|index| SlotRef::new(container, index))
            .find(|at| !self.slots.contains_key(at) && !self.is_locked(*at))
    }

    /// How many slots of `container` are neither filled nor locked by a pending exchange.
    pub fn free_slots(&self, container: Container) -> usize {
        (0..container.slot_count())
            .filter_map(|index| SlotRef::new(container, index))
            .filter(|at| !self.slots.contains_key(at) && !self.is_locked(*at))
            .count()
    }

    /// The lowest inventory slot that holds a stack `like` may join ([`ItemInstance::stacks_with`]:
    /// the same item, flag, test-shop marker, expiry and runes, K59) with room below `max_stack`,
    /// and that no pending exchange locks. The equipment and the bags are not searched: a received
    /// item goes to the inventory.
    pub fn find_stack(&self, like: &ItemInstance, max_stack: u32) -> Option<SlotRef> {
        self.entries(Container::Inventory)
            .find(|entry| {
                entry.is_stack
                    && entry.item.stacks_with(like)
                    && entry.item.amount < max_stack
                    && !self.is_locked(entry.at)
            })
            .map(|entry| entry.at)
    }

    /// Whether a pending exchange holds the slot: it cannot enter a second transaction.
    pub fn is_locked(&self, at: SlotRef) -> bool {
        self.locked.contains(&at) || self.offered.contains(&at)
    }

    /// Whether a trade offer holds the slot.
    pub fn is_offered(&self, at: SlotRef) -> bool {
        self.offered.contains(&at)
    }

    /// A trade offer holds the slot `at` (apply phase): no other transaction touches it.
    pub(crate) fn hold_offered(&mut self, at: SlotRef) {
        self.offered.insert(at);
    }

    /// A trade offer holds `gold` more back from every other payment (apply phase).
    pub(crate) fn hold_offered_gold(&mut self, gold: i64) {
        self.reserve.gold_out = self.reserve.gold_out.saturating_add(gold.max(0));
    }

    /// A trade offer no longer holds `slots` and `gold` (it ended, or its Exchange takes them over).
    pub(crate) fn release_offered(&mut self, slots: impl Iterator<Item = SlotRef>, gold: i64) {
        for at in slots {
            self.offered.remove(&at);
        }
        self.reserve.gold_out = self.reserve.gold_out.saturating_sub(gold.max(0)).max(0);
    }

    /// The offer holds `slots` and `gold` again (a trade whose start was taken back).
    pub(crate) fn hold_offered_again(&mut self, slots: impl Iterator<Item = SlotRef>, gold: i64) {
        self.offered.extend(slots);
        self.hold_offered_gold(gold);
    }

    /// Whether any slot is locked.
    pub fn has_locks(&self) -> bool {
        !self.locked.is_empty() || !self.offered.is_empty()
    }

    /// What the pending exchanges hold back.
    pub fn reserve(&self) -> Reserve {
        self.reserve
    }

    /// Whether the item in `at` is of a kind that stacks; `false` for an empty slot.
    pub(crate) fn is_stack_at(&self, at: SlotRef) -> bool {
        self.slots.get(&at).is_some_and(|held| held.stack)
    }
}
