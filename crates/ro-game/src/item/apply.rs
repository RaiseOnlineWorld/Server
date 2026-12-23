//! Carrying out a planned transaction on an [`Inventory`], and the locks of a pending exchange.
//!
//! Every op is checked against the inventory as it is now: the slot must hold the serial the op
//! names, an amount must be the amount the op read, a target slot must be empty. A transaction is
//! applied whole or not at all ([`Inventory::apply`] works on a copy), so a transaction planned
//! against an older state changes nothing and is reported as [`ItemError::Stale`].
//!
//! Only the apply phase calls the changing functions here (R-ARCH-2).

use ro_content::{ItemDef, ItemTable};

use super::txn::{ItemOp, ItemTxn};
use super::{Held, Inventory, ItemError, ItemInstance, SlotChange, SlotRef};
use ro_util::ItemSerial;

impl Inventory {
    /// The item `serial` in `at`, or the reason it is not there.
    fn expect(&self, at: SlotRef, serial: ItemSerial) -> Result<&Held, ItemError> {
        self.slots
            .get(&at)
            .filter(|held| held.instance.serial == serial)
            .ok_or(ItemError::Stale("the slot does not hold the expected item"))
    }

    /// Carries out one op.
    ///
    /// # Errors
    /// [`ItemError::Stale`] when the op does not fit the inventory, [`ItemError::UnknownItem`]
    /// when the content lacks a new item. Nothing is changed then.
    pub(crate) fn step(&mut self, op: &ItemOp, items: &ItemTable) -> Result<(), ItemError> {
        match *op {
            ItemOp::Create { at, instance } | ItemOp::Reinsert { at, instance } => {
                self.create(at, instance, items)
            }
            ItemOp::Delete { at, serial, amount } => {
                // The pieces the op was planned for: a sale or a drop is priced for them.
                if self.expect(at, serial)?.instance.amount != amount {
                    return Err(ItemError::Stale(
                        "the stack does not hold the expected amount",
                    ));
                }
                self.slots.remove(&at);
                Ok(())
            }
            ItemOp::Move { serial, from, to } => {
                self.expect(from, serial)?;
                if from == to || self.slots.contains_key(&to) {
                    return Err(ItemError::Stale("the target slot is not empty"));
                }
                if let Some(held) = self.slots.remove(&from) {
                    self.slots.insert(to, held);
                }
                Ok(())
            }
            ItemOp::Swap { a, b } => {
                let (Some(first), Some(second)) =
                    (self.slots.get(&a).copied(), self.slots.get(&b).copied())
                else {
                    return Err(ItemError::Stale("a swap needs two filled slots"));
                };
                if a == b {
                    return Err(ItemError::Stale("a swap needs two slots"));
                }
                self.slots.insert(a, second);
                self.slots.insert(b, first);
                Ok(())
            }
            ItemOp::SetAmount {
                at,
                serial,
                from,
                to,
            } => {
                let held = *self.expect(at, serial)?;
                if held.instance.amount != from {
                    return Err(ItemError::Stale(
                        "the stack does not hold the expected amount",
                    ));
                }
                if to == 0 {
                    return Err(ItemError::Stale("a stack keeps at least one piece"));
                }
                // Only a growing stack is held to the maximum: taking pieces is always allowed.
                if to > from && !fits_stack(&held.instance, to, items)? {
                    return Err(ItemError::Stale("the amount passes the stack maximum"));
                }
                if let Some(slot) = self.slots.get_mut(&at) {
                    slot.instance.amount = to;
                }
                Ok(())
            }
            ItemOp::Decrement { at, serial, by } => {
                let amount = self.expect(at, serial)?.instance.amount;
                let left = super::stack::take(amount, by).ok_or(ItemError::Stale(
                    "the stack holds fewer pieces than the decrement",
                ))?;
                if left == 0 {
                    self.slots.remove(&at);
                } else if let Some(slot) = self.slots.get_mut(&at) {
                    slot.instance.amount = left;
                }
                Ok(())
            }
            ItemOp::TakeUses { at, serial, by } => {
                let uses = u32::try_from(self.expect(at, serial)?.instance.duration).unwrap_or(0);
                let left = super::stack::take(uses, by).ok_or(ItemError::Stale(
                    "the item holds fewer uses than the transaction takes",
                ))?;
                if left == 0 {
                    self.slots.remove(&at);
                } else if let Some(slot) = self.slots.get_mut(&at) {
                    slot.instance.duration = i32::try_from(left)
                        .map_err(|_| ItemError::Stale("the uses left fit no duration"))?;
                }
                Ok(())
            }
            ItemOp::SetDuration { at, serial, to } => {
                self.expect(at, serial)?;
                if to < 0 {
                    return Err(ItemError::Stale("a duration is not negative"));
                }
                if let Some(slot) = self.slots.get_mut(&at) {
                    slot.instance.duration = to;
                }
                Ok(())
            }
            ItemOp::SetExpiry { at, serial, to } => {
                self.expect(at, serial)?;
                if let Some(slot) = self.slots.get_mut(&at) {
                    slot.instance.expires_at = to;
                }
                Ok(())
            }
            ItemOp::SetFlag {
                at,
                serial,
                from,
                to,
            } => {
                if self.expect(at, serial)?.instance.flag != from {
                    return Err(ItemError::Stale("the item carries another flag"));
                }
                if let Some(slot) = self.slots.get_mut(&at) {
                    slot.instance.flag = to;
                }
                Ok(())
            }
            ItemOp::Become {
                at,
                serial,
                from,
                to,
                duration,
                flag,
            } => {
                let held = *self.expect(at, serial)?;
                let def = items.get(to).ok_or(ItemError::UnknownItem(to.0))?;
                if held.instance.item != from {
                    return Err(ItemError::Stale("the slot holds another item"));
                }
                if held.stack || held.instance.amount != 1 || def.is_stack() || def.is_pseudo() {
                    return Err(ItemError::Stale("only a single item becomes another one"));
                }
                if duration < 0 {
                    return Err(ItemError::Stale("a duration is not negative"));
                }
                if let Some(slot) = self.slots.get_mut(&at) {
                    slot.instance.item = to;
                    slot.instance.duration = duration;
                    slot.instance.flag = flag;
                }
                Ok(())
            }
        }
    }

    fn create(
        &mut self,
        at: SlotRef,
        instance: ItemInstance,
        items: &ItemTable,
    ) -> Result<(), ItemError> {
        let def = items
            .get(instance.item)
            .ok_or(ItemError::UnknownItem(instance.item.0))?;
        if def.is_pseudo() {
            return Err(ItemError::Stale("a pseudo item is never held in a slot"));
        }
        if !fits_stack(&instance, instance.amount, items)? {
            return Err(ItemError::Stale("the amount passes the stack maximum"));
        }
        self.place(at, instance, def.is_stack())
            .map_err(|error| match error {
                ItemError::Occupied(_) => ItemError::Stale("the target slot is not empty"),
                ItemError::DuplicateSerial(_) => ItemError::Stale("the serial is already held"),
                other => other,
            })
    }

    /// The first slot of `txn` that a pending exchange holds, if any: such a transaction must not
    /// start.
    pub fn blocked_by_lock(&self, txn: &ItemTxn) -> Option<SlotRef> {
        txn.touched().into_iter().find(|at| self.is_locked(*at))
    }

    /// Checks that `txn` fits the inventory as it is now, without changing it.
    ///
    /// # Errors
    /// As [`Self::apply`].
    pub fn check(&self, txn: &ItemTxn, items: &ItemTable) -> Result<(), ItemError> {
        let mut next = self.clone();
        txn.ops().iter().try_for_each(|op| next.step(op, items))
    }

    /// Carries out `txn` whole: every op in order, or nothing. Returns the slots whose content
    /// changed, by slot. The locks are not consulted: a transaction that starts is checked with
    /// [`Self::blocked_by_lock`] first, and a committed exchange is unlocked before it is applied.
    ///
    /// # Errors
    /// [`ItemError`] when an op does not fit the inventory; nothing is changed then.
    pub fn apply(
        &mut self,
        txn: &ItemTxn,
        items: &ItemTable,
    ) -> Result<Vec<SlotChange>, ItemError> {
        let mut next = self.clone();
        for op in txn.ops() {
            next.step(op, items)?;
        }
        let changes = txn
            .touched()
            .into_iter()
            .filter(|at| self.get(*at) != next.get(*at))
            .map(|at| {
                let item = next.get(at).copied();
                SlotChange {
                    at,
                    item,
                    counts_uses: item
                        .and_then(|item| items.get(item.item))
                        .is_some_and(ItemDef::counts_uses),
                }
            })
            .collect();
        *self = next;
        Ok(changes)
    }

    /// Locks the slots of the pending exchange `txn` and reserves its gold and the weight
    /// `weight_in` it adds.
    ///
    /// # Errors
    /// [`ItemError::Stale`] when one of its slots is locked already; nothing is locked then.
    pub fn lock(&mut self, txn: &ItemTxn, weight_in: u32) -> Result<(), ItemError> {
        if self.blocked_by_lock(txn).is_some() {
            return Err(ItemError::Stale("a slot is locked by a pending exchange"));
        }
        self.locked.extend(txn.touched());
        let delta = txn.gold_delta();
        if delta < 0 {
            self.reserve.gold_out = self.reserve.gold_out.saturating_add(delta.saturating_neg());
        } else {
            self.reserve.gold_in = self.reserve.gold_in.saturating_add(delta);
        }
        self.reserve.weight_in = self.reserve.weight_in.saturating_add(weight_in);
        Ok(())
    }

    /// Releases what [`Self::lock`] took for `txn` (the commit reply arrived, either way).
    pub fn unlock(&mut self, txn: &ItemTxn, weight_in: u32) {
        for at in txn.touched() {
            self.locked.remove(&at);
        }
        let delta = txn.gold_delta();
        if delta < 0 {
            self.reserve.gold_out = self
                .reserve
                .gold_out
                .saturating_sub(delta.saturating_neg())
                .max(0);
        } else {
            self.reserve.gold_in = self.reserve.gold_in.saturating_sub(delta).max(0);
        }
        self.reserve.weight_in = self.reserve.weight_in.saturating_sub(weight_in);
    }
}

/// Whether `amount` pieces of `instance`'s item fit one slot: up to the stack maximum for a stack,
/// exactly one for a single item.
fn fits_stack(instance: &ItemInstance, amount: u32, items: &ItemTable) -> Result<bool, ItemError> {
    let def = items
        .get(instance.item)
        .ok_or(ItemError::UnknownItem(instance.item.0))?;
    Ok(match def.stack_limit() {
        Some(max) => amount <= max,
        None => amount == 1,
    })
}
