//! The planner's part of the bank: the ops of a transfer between the character and the account's
//! bank, of a swap of two bank slots, and the checks of a gold move. The planner knows no bank rule but
//! the owner, the pieces, the weight and the caps; which items may go where is the request's
//! ([`super::moves`]).

use ro_protocol::enums::{EGoldLossType, ServerEconomyReason};
use ro_util::{CharacterId, Gold};

use crate::item::planner::{Draft, check_gold};
use crate::item::request::{TxnAction, TxnError, TxnLimits};
use crate::item::txn::{Counterpart, EconomyReason, ItemOp, ItemTxn, TxnClass, TxnId};
use crate::item::weight::{is_carried, weight_of};
use crate::item::{Inventory, ItemInstance, SlotRef, stack};

/// Plans the bank's actions for the character `who`, which holds `held` (its items and gold): one
/// Exchange with the banker each.
///
/// # Errors
/// [`TxnError`] names why the action is refused; nothing changed.
pub(in crate::item) fn plan(
    mut draft: Draft<'_>,
    who: (TxnId, CharacterId),
    held: (&Inventory, Gold),
    limits: &TxnLimits,
    action: TxnAction,
) -> Result<ItemTxn, TxnError> {
    let (gold_delta, bank_delta, reason, npc) = match action {
        TxnAction::BankMove {
            from,
            to,
            count,
            npc,
        } => {
            let reason = transfer(&mut draft, held.0, limits, (from, to), count)?;
            (0, 0, Some(reason), npc)
        }
        TxnAction::BankSwap { a, b, npc } => {
            swap(&mut draft, a, b)?;
            (0, 0, None, npc)
        }
        TxnAction::BankGold { delta, bank, npc } => {
            check_gold(held.0, held.1, limits, delta)?;
            let reason = EconomyReason::Gold(EGoldLossType::Banka);
            (delta, gold(bank, delta, limits)?, Some(reason), npc)
        }
        // A server fault: the planner hands over the three actions above only.
        _ => return Err(TxnError::ReasonMismatch),
    };
    let counterpart = Counterpart::Npc(npc);
    let class = TxnClass::Exchange;
    Ok(
        ItemTxn::new(who, class, draft.ops, gold_delta, reason, counterpart)
            .with_bank_gold(bank_delta),
    )
}

/// Adds the move of `count` pieces from one side of the bank to the other (`slots`: from, to) and
/// returns its reason. The whole item goes into an empty slot as it is; a part of a stack becomes a
/// new stack there (a draft serial); onto a stack of the kind ([`ItemInstance::stacks_with`]) the
/// pieces join it, never past the stack maximum.
///
/// A single item on its way into the bank writes the duration memory holds with it: its wear is kept
/// in memory for the character's saves (K171 (1)), and no save reaches an item the character no
/// longer holds, so a worn item would come out of the bank as good as at its last save.
///
/// # Errors
/// [`TxnError`], naming why the pieces cannot move. Nothing is decided by the caller's word alone.
fn transfer(
    draft: &mut Draft<'_>,
    inv: &Inventory,
    limits: &TxnLimits,
    (from, to): (SlotRef, SlotRef),
    count: u32,
) -> Result<EconomyReason, TxnError> {
    let deposit = to.container().is_account();
    if deposit == from.container().is_account() {
        // A server fault: a move inside one owner's containers is no transfer.
        return Err(TxnError::ReasonMismatch);
    }
    let source = draft.held(from)?;
    if draft.work.is_locked(to) {
        return Err(TxnError::SlotLocked(to));
    }
    if count == 0 {
        return Err(TxnError::ZeroCount);
    }
    let left = stack::take(source.amount, count).ok_or(TxnError::NotEnough(from))?;
    let def = draft.def(&source)?;
    if !deposit && is_carried(to) {
        let added = weight_of(def, count).ok_or(TxnError::Overweight)?;
        let after = inv
            .total_weight(draft.items)?
            .checked_add(inv.reserve().weight_in)
            .and_then(|held| held.checked_add(added));
        if after.is_none_or(|after| after > limits.max_weight) {
            return Err(TxnError::Overweight);
        }
    }
    match draft.work.get(to).copied() {
        None if left == 0 => {
            if deposit && !def.is_stack() {
                draft.push(ItemOp::SetDuration {
                    at: from,
                    serial: source.serial,
                    to: source.duration,
                })?;
            }
            draft.push(ItemOp::Move {
                serial: source.serial,
                from,
                to,
            })?;
        }
        None => {
            if !def.is_stack() {
                return Err(TxnError::NotStackable);
            }
            let serial = draft.draft_serial()?;
            shrink(draft, from, &source, left)?;
            draft.push(ItemOp::Create {
                at: to,
                instance: ItemInstance {
                    serial,
                    amount: count,
                    ..source
                },
            })?;
        }
        Some(target) => {
            let max = def
                .stack_limit()
                .filter(|_| source.stacks_with(&target))
                .ok_or(TxnError::NotStackable)?;
            let sum = stack::add(target.amount, count, max).ok_or(TxnError::StackOverflow)?;
            draft.push(ItemOp::SetAmount {
                at: to,
                serial: target.serial,
                from: target.amount,
                to: sum,
            })?;
            shrink(draft, from, &source, left)?;
        }
    }
    Ok(EconomyReason::Server(if deposit {
        ServerEconomyReason::BankDeposit
    } else {
        ServerEconomyReason::BankWithdrawal
    }))
}

/// The stack `source` at `at` keeps `left` pieces; none left removes it.
fn shrink(
    draft: &mut Draft<'_>,
    at: SlotRef,
    source: &ItemInstance,
    left: u32,
) -> Result<(), TxnError> {
    let serial = source.serial;
    draft.push(if left == 0 {
        ItemOp::Delete {
            at,
            serial,
            amount: source.amount,
        }
    } else {
        ItemOp::SetAmount {
            at,
            serial,
            from: source.amount,
            to: left,
        }
    })
}

/// Adds the exchange of the bank slots `a` and `b`: two items change places, one moves into the
/// empty slot.
///
/// # Errors
/// [`TxnError::SameSlot`], [`TxnError::EmptySlot`] when both are empty, [`TxnError::SlotLocked`],
/// [`TxnError::ReasonMismatch`] for a slot outside the bank (a server fault).
fn swap(draft: &mut Draft<'_>, a: SlotRef, b: SlotRef) -> Result<(), TxnError> {
    if !a.container().is_account() || !b.container().is_account() {
        return Err(TxnError::ReasonMismatch);
    }
    let (from, to) = if draft.work.get(a).is_some() {
        (a, b)
    } else {
        (b, a)
    };
    crate::item::layout::place_item(draft, from, to)
}

/// The change of the bank's balance `bank` for the change `delta` of the carried gold: the same
/// coins, the other way. Refused when the bank does not hold them or would pass the cap.
///
/// # Errors
/// [`TxnError::ZeroGold`], [`TxnError::NotEnoughGold`], [`TxnError::GoldCap`].
fn gold(bank: Gold, delta: i64, limits: &TxnLimits) -> Result<i64, TxnError> {
    if delta == 0 {
        return Err(TxnError::ZeroGold);
    }
    let change = delta.checked_neg().ok_or(TxnError::NotEnoughGold)?;
    if after(bank, change, limits.gold_carry_cap).is_some() {
        Ok(change)
    } else if change < 0 {
        Err(TxnError::NotEnoughGold)
    } else {
        Err(TxnError::GoldCap)
    }
}

/// The bank's balance `bank` after `change`: never below 0, and a gain never past `cap`.
pub(crate) fn after(bank: Gold, change: i64, cap: Gold) -> Option<Gold> {
    bank.0
        .checked_add(change)
        .filter(|after| *after >= 0 && (change < 0 || *after <= cap.0))
        .map(Gold)
}
