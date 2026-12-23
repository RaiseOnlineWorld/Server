//! Changes over many slots (plan Phase 3 Task 19): the sort of `InventorySortServer` and the clear
//! of a full GM's `Server_ClearMyInventoryRequest` (Rearranges of a whole container), and the draw
//! of ammunition across stacks (a Consume); and the two steps of the bag moves (Phase 4 Task 7), a
//! whole merge and a place. Each is planned op by op on the planner's working copy, so the
//! transaction fits the state it was planned against.
//!
//! **Sort order (`guessed`).** The official sort was never observed: the items take the first
//! slots of the container ordered by item number, then by serial (a stable order of our own), and
//! no stacks are merged, so every serial keeps its item and amount. Register row "inventory sort
//! order" (`docs/phase-3/guessed-values.md`); its confirming observation is a sort in the official
//! session B.

use jiff::Timestamp;

use super::planner::Draft;
use super::protection::is_protected;
use super::request::TxnError;
use super::txn::ItemOp;
use super::{Container, ItemInstance, SlotRef, stack};
use ro_util::{ItemId, ItemSerial};

/// Refuses when a pending exchange holds a slot of `container`: a whole-container change touches
/// every slot.
fn unlocked(draft: &Draft<'_>, container: Container) -> Result<(), TxnError> {
    let locked = (0..container.slot_count())
        .filter_map(|index| SlotRef::new(container, index))
        .find(|at| draft.work.is_locked(*at));
    match locked {
        Some(at) => Err(TxnError::SlotLocked(at)),
        None => Ok(()),
    }
}

/// Adds the moves and swaps that sort `container` (module documentation). A container that is
/// sorted already gets no op.
///
/// # Errors
/// [`TxnError::SlotLocked`] when a pending exchange holds a slot of the container.
pub(super) fn sort(draft: &mut Draft<'_>, container: Container) -> Result<(), TxnError> {
    unlocked(draft, container)?;
    let mut order: Vec<(i32, ItemSerial)> = draft
        .work
        .entries(container)
        .map(|entry| (entry.item.item.0, entry.item.serial))
        .collect();
    order.sort_unstable();
    for (target, (_, serial)) in (0..container.slot_count()).zip(order) {
        let to = SlotRef::new(container, target).ok_or(TxnError::NoRoom)?;
        let from =
            draft
                .work
                .find_serial(serial)
                .ok_or(TxnError::Inventory(super::ItemError::Stale(
                    "a sorted item left the container",
                )))?;
        if from == to {
            continue;
        }
        let op = if draft.work.get(to).is_some() {
            ItemOp::Swap { a: to, b: from }
        } else {
            ItemOp::Move { serial, from, to }
        };
        draft.push(op)?;
    }
    Ok(())
}

/// Adds the destruction of every item of `container`, by slot, but the protected ones: a clear is no way
/// around the protection (K193 (1)), and the request says nothing about them.
///
/// # Errors
/// [`TxnError::SlotLocked`] when a pending exchange holds a slot of the container.
pub(super) fn clear(draft: &mut Draft<'_>, container: Container) -> Result<(), TxnError> {
    unlocked(draft, container)?;
    let held: Vec<(SlotRef, ItemSerial, u32)> = draft
        .work
        .entries(container)
        .filter(|entry| !is_protected(entry.item.flag))
        .map(|entry| (entry.at, entry.item.serial, entry.item.amount))
        .collect();
    for (at, serial, amount) in held {
        draft.push(ItemOp::Delete { at, serial, amount })?;
    }
    Ok(())
}

/// `count` uses of `item` come off the inventory's stacks of it, lowest slot first; one that a pending
/// exchange holds is skipped, and at `now` one whose time is over (the sweep of ended items waits while
/// the database is unreachable). Refused when the rest pays fewer.
pub(super) fn use_of(
    draft: &mut Draft<'_>,
    item: ItemId,
    count: u32,
    now: Option<Timestamp>,
) -> Result<(), TxnError> {
    if count == 0 {
        return Err(TxnError::ZeroCount);
    }
    let stacks: Vec<(SlotRef, ItemInstance)> = draft
        .work
        .entries(Container::Inventory)
        .filter(|entry| entry.item.item == item && !draft.work.is_locked(entry.at))
        .filter(|entry| now.is_none_or(|now| !entry.item.has_ended(now)))
        .map(|entry| (entry.at, *entry.item))
        .collect();
    let mut left = count;
    for (at, held) in stacks {
        let by = left.min(held.uses(draft.def(&held)?));
        if by > 0 {
            take_uses(draft, at, &held, by)?;
            left = left.saturating_sub(by);
        }
    }
    if left > 0 {
        return Err(TxnError::NotEnoughOf(item));
    }
    Ok(())
}

/// `by` uses come off `held`, the item at `at`: off its duration when its kind counts them there, else
/// off its pieces.
pub(super) fn take_uses(
    draft: &mut Draft<'_>,
    at: SlotRef,
    held: &ItemInstance,
    by: u32,
) -> Result<(), TxnError> {
    let serial = held.serial;
    let op = if draft.def(held)?.counts_uses() {
        ItemOp::TakeUses { at, serial, by }
    } else {
        ItemOp::Decrement { at, serial, by }
    };
    draft.push(op)
}

/// A whole merge: the stack of `to` grows by the stack of `from`, which is used up. Both must be
/// stacks of one kind ([`ItemInstance::stacks_with`]) and the sum stay within the stack maximum.
pub(super) fn merge_whole(
    draft: &mut Draft<'_>,
    from: SlotRef,
    to: SlotRef,
) -> Result<(), TxnError> {
    if from == to {
        return Err(TxnError::SameSlot);
    }
    let (source, target) = (draft.held(from)?, draft.held(to)?);
    let max = draft
        .def(&source)?
        .stack_limit()
        .filter(|_| source.stacks_with(&target))
        .ok_or(TxnError::NotStackable)?;
    let sum = stack::add(target.amount, source.amount, max).ok_or(TxnError::StackOverflow)?;
    draft.push(ItemOp::SetAmount {
        at: to,
        serial: target.serial,
        from: target.amount,
        to: sum,
    })?;
    draft.push(ItemOp::Delete {
        at: from,
        serial: source.serial,
        amount: source.amount,
    })
}

/// A place: onto an empty slot the item moves, onto a filled one the two items change places;
/// stacks never merge.
pub(super) fn place_item(
    draft: &mut Draft<'_>,
    from: SlotRef,
    to: SlotRef,
) -> Result<(), TxnError> {
    if from == to {
        return Err(TxnError::SameSlot);
    }
    let source = draft.held(from)?;
    if draft.work.is_locked(to) {
        return Err(TxnError::SlotLocked(to));
    }
    if draft.work.get(to).is_some() {
        draft.push(ItemOp::Swap { a: from, b: to })
    } else {
        draft.push(ItemOp::Move {
            serial: source.serial,
            from,
            to,
        })
    }
}
