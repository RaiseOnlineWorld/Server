//! The planner: turns a [`TxnRequest`] into a checked [`ItemTxn`], or refuses it.
//!
//! [`plan`] is pure (compute phase, R-ARCH-2): it reads the inventory, the balance, the content
//! and the limits and changes nothing. It builds the transaction on a copy of the inventory, one
//! op at a time, so a transaction it returns fits the state it was planned against. It checks:
//!
//! - the slots: filled or empty as the action needs, and none held by a pending exchange;
//! - the counts: never 0, never more than a stack holds, never past the stack maximum
//!   (checked arithmetic, R-RUST-3);
//! - a received item: known, reachable by the client, not a pseudo item, a usable flag; a new item
//!   gets a draft serial (the instance draws the final one), an item inserted again keeps its own
//!   and takes a free slot whole (D-2);
//! - the weight (K99) and the gold (the balance and the carry cap, with what pending exchanges
//!   hold back): a refusal, never a clamp;
//! - the test-shop marker (K59): such an item is given to nobody but a GM, and it is received from
//!   the test shop only, which gives nothing else;
//! - the protection (K193 (1), [`super::protection`]): a protected item is neither destroyed nor given;
//! - the reason: it must fit the sign of the change ([`EconomyReason::fits`]).
//!
//! The commit class follows from the action, so a Consume or a Rearrange can never create an
//! item or gold or reach another side: only [`TxnAction::Exchange`] and the bank's three actions
//! ([`super::bank`]) have a counterpart. The item services ([`super::service`]) are Exchanges without one:
//! applied after their commit.

use ro_content::{ItemDef, ItemTable};
use ro_protocol::enums::{EGoldLossType, ItemFlag};
use ro_util::{Gold, ItemId, ItemSerial};

use super::protection::{is_protected, toggled};
use super::request::{Exchange, Receive, TxnAction, TxnError, TxnLimits, TxnRequest};
use super::txn::{Counterpart, EconomyReason, ItemOp, ItemTxn, TxnClass};
use super::weight::weight_of;
use super::{Container, Inventory, ItemInstance, SlotRef, stack};

/// The transaction under construction: the ops so far and the inventory they lead to.
pub(super) struct Draft<'a> {
    pub(super) work: Inventory,
    pub(super) ops: Vec<ItemOp>,
    pub(super) items: &'a ItemTable,
    /// The next draft serial to try ([`Draft::draft_serial`]).
    next_draft: i64,
    /// Serials a draft must not take: those of the items the request inserts again.
    taken: Vec<ItemSerial>,
}

impl<'a> Draft<'a> {
    fn new(inv: &Inventory, items: &'a ItemTable, taken: Vec<ItemSerial>) -> Self {
        Self {
            work: inv.clone(),
            ops: Vec::new(),
            items,
            next_draft: i64::MAX,
            taken,
        }
    }

    /// A serial for a new item of the transaction: unique in the working inventory and among the
    /// serials the request inserts again, counted down from 2^63 - 1. Only the transaction itself
    /// uses it: the instance draws the final serial when it applies the transaction (K58).
    pub(super) fn draft_serial(&mut self) -> Result<ItemSerial, TxnError> {
        while self.next_draft > 0 {
            let serial = ItemSerial(self.next_draft);
            self.next_draft = self.next_draft.saturating_sub(1);
            if self.work.find_serial(serial).is_none() && !self.taken.contains(&serial) {
                return Ok(serial);
            }
        }
        // Unreachable: fewer serials are held than there are values.
        Err(TxnError::InvalidSerial)
    }

    /// Adds `op`, carried out on the working copy.
    pub(super) fn push(&mut self, op: ItemOp) -> Result<(), TxnError> {
        self.work.step(&op, self.items)?;
        self.ops.push(op);
        Ok(())
    }

    /// The item in `at`, which no pending exchange may hold.
    pub(super) fn held(&self, at: SlotRef) -> Result<ItemInstance, TxnError> {
        if self.work.is_locked(at) {
            return Err(TxnError::SlotLocked(at));
        }
        self.work.get(at).copied().ok_or(TxnError::EmptySlot(at))
    }

    pub(super) fn def(&self, instance: &ItemInstance) -> Result<&'a ItemDef, TxnError> {
        self.item_def(instance.item)
    }

    /// The content row of `item`.
    pub(super) fn item_def(&self, item: ItemId) -> Result<&'a ItemDef, TxnError> {
        self.items.get(item).ok_or(TxnError::UnknownItem(item))
    }

    pub(super) fn items(&self) -> &'a ItemTable {
        self.items
    }
}

/// Plans `request` for the inventory `inv` of a character that carries `gold`.
///
/// # Errors
/// [`TxnError`] names why the request is refused; nothing changed.
pub fn plan(
    inv: &Inventory,
    gold: Gold,
    items: &ItemTable,
    limits: &TxnLimits,
    request: TxnRequest,
) -> Result<ItemTxn, TxnError> {
    let who = (request.id, request.character);
    let reinserted = match &request.action {
        TxnAction::Exchange(exchange) => exchange
            .receive
            .iter()
            .filter_map(|receive| match receive {
                Receive::Existing(item) | Receive::ExistingAt(item, _) => Some(item.serial),
                Receive::New(_) | Receive::NewAt(..) => None,
            })
            .collect(),
        TxnAction::Trade(side) => side
            .receive
            .iter()
            .filter(|handed| handed.whole)
            .map(|handed| handed.item.serial)
            .collect(),
        _ => Vec::new(),
    };
    let mut draft = Draft::new(inv, items, reinserted);
    let rearrange = |draft: Draft<'_>| {
        ItemTxn::new(
            who,
            TxnClass::Rearrange,
            draft.ops,
            0,
            None,
            Counterpart::None,
        )
    };
    match request.action {
        TxnAction::Move { from, to } => {
            move_item(&mut draft, from, to)?;
            Ok(rearrange(draft))
        }
        TxnAction::Moves { moves } => {
            // A list of no move changes nothing (a server fault).
            if moves.is_empty() {
                return Err(TxnError::ReasonMismatch);
            }
            for (from, to) in moves {
                move_item(&mut draft, from, to)?;
            }
            Ok(rearrange(draft))
        }
        TxnAction::Place { from, to } => {
            super::layout::place_item(&mut draft, from, to)?;
            Ok(rearrange(draft))
        }
        TxnAction::Merge { from, to } => {
            super::layout::merge_whole(&mut draft, from, to)?;
            Ok(rearrange(draft))
        }
        TxnAction::Wear {
            from,
            to,
            expires_at,
        } => {
            if draft.work.get(to).is_some() {
                return Err(TxnError::SlotFilled(to));
            }
            let source = draft.held(from)?;
            super::layout::place_item(&mut draft, from, to)?;
            if source.expires_at != expires_at {
                draft.push(ItemOp::SetExpiry {
                    at: to,
                    serial: source.serial,
                    to: expires_at,
                })?;
            }
            Ok(rearrange(draft))
        }
        TxnAction::Split { from, to, count } => {
            if from == to {
                return Err(TxnError::SameSlot);
            }
            let source = draft.held(from)?;
            if draft.work.is_locked(to) {
                return Err(TxnError::SlotLocked(to));
            }
            if draft.work.get(to).is_some() {
                return Err(TxnError::SlotFilled(to));
            }
            if !draft.work.is_stack_at(from) {
                return Err(TxnError::NotStackable);
            }
            if count == 0 {
                return Err(TxnError::ZeroCount);
            }
            let left = stack::split(source.amount, count).ok_or(TxnError::NotEnough(from))?;
            let serial = draft.draft_serial()?;
            draft.push(ItemOp::SetAmount {
                at: from,
                serial: source.serial,
                from: source.amount,
                to: left,
            })?;
            draft.push(ItemOp::Create {
                at: to,
                instance: ItemInstance {
                    serial,
                    amount: count,
                    ..source
                },
            })?;
            Ok(rearrange(draft))
        }
        TxnAction::Destroy { at } => {
            let item = draft.held(at)?;
            if is_protected(item.flag) {
                return Err(TxnError::Protected);
            }
            draft.push(ItemOp::Delete {
                at,
                serial: item.serial,
                amount: item.amount,
            })?;
            Ok(rearrange(draft))
        }
        TxnAction::Sort { container } => {
            super::layout::sort(&mut draft, container)?;
            Ok(rearrange(draft))
        }
        TxnAction::Clear { container } => {
            super::layout::clear(&mut draft, container)?;
            Ok(rearrange(draft))
        }
        TxnAction::UseOf { item, count } => {
            super::layout::use_of(&mut draft, item, count, limits.now)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Consume,
                draft.ops,
                0,
                None,
                Counterpart::None,
            ))
        }
        TxnAction::Use { at, count } => {
            let item = draft.held(at)?;
            if count == 0 {
                return Err(TxnError::ZeroCount);
            }
            stack::take(item.uses(draft.def(&item)?), count).ok_or(TxnError::NotEnough(at))?;
            super::layout::take_uses(&mut draft, at, &item, count)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Consume,
                draft.ops,
                0,
                None,
                Counterpart::None,
            ))
        }
        TxnAction::Pay { amount, reason } => {
            if amount.0 <= 0 {
                return Err(TxnError::ZeroGold);
            }
            let delta = amount.0.checked_neg().ok_or(TxnError::NotEnoughGold)?;
            let reason = EconomyReason::Gold(reason);
            if !reason.fits(false, false, delta) {
                return Err(TxnError::ReasonMismatch);
            }
            check_gold(inv, gold, limits, delta)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Consume,
                Vec::new(),
                delta,
                Some(reason),
                Counterpart::None,
            ))
        }
        TxnAction::Exchange(exchange) => {
            let (gold_delta, reason, counterpart) =
                (exchange.gold_delta, exchange.reason, exchange.counterpart);
            plan_exchange(&mut draft, inv, gold, limits, exchange)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Exchange,
                draft.ops,
                gold_delta,
                Some(reason),
                counterpart,
            ))
        }
        TxnAction::Upgrade(upgrade) => {
            let gold_delta =
                super::become_item::plan_upgrade(&mut draft, inv, gold, limits, &upgrade)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Exchange,
                draft.ops,
                gold_delta,
                Some(EconomyReason::Upgrade),
                Counterpart::None,
            ))
        }
        action @ (TxnAction::BankMove { .. }
        | TxnAction::BankSwap { .. }
        | TxnAction::BankGold { .. }) => {
            super::bank::plan::plan(draft, who, (inv, gold), limits, action)
        }
        TxnAction::Protect {
            at,
            from,
            new_password,
        } => {
            let item = draft.held(at)?;
            let to = toggled(from).ok_or(TxnError::ForbiddenFlag)?;
            draft.push(ItemOp::SetFlag {
                at,
                serial: item.serial,
                from,
                to,
            })?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Exchange,
                draft.ops,
                0,
                None,
                Counterpart::None,
            )
            .with_seal_password(new_password))
        }
        TxnAction::Trade(side) => {
            super::trade_side::plan_side(&mut draft, inv, gold, limits, &side)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Exchange,
                draft.ops,
                side.gold_delta,
                Some(EconomyReason::Trade),
                Counterpart::Player(side.partner),
            ))
        }
        TxnAction::Replace(replacement) => {
            let gold_delta =
                super::service::plan_replacement(&mut draft, inv, gold, limits, &replacement)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Exchange,
                draft.ops,
                gold_delta,
                Some(replacement.reason),
                Counterpart::None,
            ))
        }
        TxnAction::Rune(change) => {
            let (gold_delta, held) =
                super::rune::plan_change(&mut draft, inv, gold, limits, &change)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Exchange,
                draft.ops,
                gold_delta,
                Some(EconomyReason::RUNE),
                Counterpart::None,
            )
            .holding(held, 0))
        }
        TxnAction::SetDurations { changes } => {
            for (at, to) in changes {
                let item = draft.held(at)?;
                draft.push(ItemOp::SetDuration {
                    at,
                    serial: item.serial,
                    to,
                })?;
            }
            Ok(ItemTxn::new(
                who,
                TxnClass::Consume,
                draft.ops,
                0,
                None,
                Counterpart::None,
            ))
        }
        TxnAction::Repair { at, to, price } => {
            let item = draft.held(at)?;
            if item.duration >= to {
                return Err(TxnError::NothingToRepair);
            }
            draft.push(ItemOp::SetDuration {
                at,
                serial: item.serial,
                to,
            })?;
            // A price of 0 (a cheap item missing little) moves no gold and writes no gold row.
            let (delta, reason) = match price.0 {
                0 => (0, None),
                p if p > 0 => (
                    p.checked_neg().ok_or(TxnError::NotEnoughGold)?,
                    Some(EconomyReason::Gold(EGoldLossType::ItemRepair)),
                ),
                _ => return Err(TxnError::ZeroGold),
            };
            if let Some(reason) = reason
                && !reason.fits(false, false, delta)
            {
                return Err(TxnError::ReasonMismatch);
            }
            check_gold(inv, gold, limits, delta)?;
            Ok(ItemTxn::new(
                who,
                TxnClass::Consume,
                draft.ops,
                delta,
                reason,
                Counterpart::None,
            ))
        }
    }
}

/// A move: onto an empty slot the item moves; onto a stack of the same kind with room it merges,
/// up to the stack maximum, and the rest stays; onto anything else the two items change places.
fn move_item(draft: &mut Draft<'_>, from: SlotRef, to: SlotRef) -> Result<(), TxnError> {
    if from == to {
        return Err(TxnError::SameSlot);
    }
    let source = draft.held(from)?;
    if draft.work.is_locked(to) {
        return Err(TxnError::SlotLocked(to));
    }
    let Some(target) = draft.work.get(to).copied() else {
        return draft.push(ItemOp::Move {
            serial: source.serial,
            from,
            to,
        });
    };
    let both_stack = draft.work.is_stack_at(from) && draft.work.is_stack_at(to);
    let merge = draft
        .def(&source)?
        .stack_limit()
        .filter(|_| both_stack && source.stacks_with(&target))
        .and_then(|max| stack::merge(source.amount, target.amount, max));
    let Some(merge) = merge else {
        return draft.push(ItemOp::Swap { a: from, b: to });
    };
    draft.push(ItemOp::SetAmount {
        at: to,
        serial: target.serial,
        from: target.amount,
        to: merge.target_after,
    })?;
    if merge.source_left == 0 {
        draft.push(ItemOp::Delete {
            at: from,
            serial: source.serial,
            amount: source.amount,
        })
    } else {
        draft.push(ItemOp::SetAmount {
            at: from,
            serial: source.serial,
            from: source.amount,
            to: merge.source_left,
        })
    }
}

/// Takes `count` pieces of `item` at `at`: the item is removed when none is left.
pub(super) fn take_pieces(
    draft: &mut Draft<'_>,
    at: SlotRef,
    item: &ItemInstance,
    count: u32,
) -> Result<(), TxnError> {
    if count == 0 {
        return Err(TxnError::ZeroCount);
    }
    let left = stack::take(item.amount, count).ok_or(TxnError::NotEnough(at))?;
    draft.push(if left == 0 {
        ItemOp::Delete {
            at,
            serial: item.serial,
            amount: item.amount,
        }
    } else {
        ItemOp::SetAmount {
            at,
            serial: item.serial,
            from: item.amount,
            to: left,
        }
    })
}

/// The balance covers a loss beside what pending exchanges will take, and a gain stays inside the
/// carry cap beside what they will give. A refusal, never a clamp (R-RUST-3).
pub(super) fn check_gold(
    inv: &Inventory,
    gold: Gold,
    limits: &TxnLimits,
    delta: i64,
) -> Result<(), TxnError> {
    let reserve = inv.reserve();
    if delta < 0 {
        let left = gold
            .0
            .checked_sub(reserve.gold_out)
            .and_then(|free| free.checked_add(delta));
        if left.is_none_or(|left| left < 0) {
            return Err(TxnError::NotEnoughGold);
        }
    } else if delta > 0 {
        let after = gold
            .0
            .checked_add(reserve.gold_in)
            .and_then(|held| held.checked_add(delta));
        if after.is_none_or(|after| after > limits.gold_carry_cap.0) {
            return Err(TxnError::GoldCap);
        }
    }
    Ok(())
}

fn plan_exchange(
    draft: &mut Draft<'_>,
    inv: &Inventory,
    gold: Gold,
    limits: &TxnLimits,
    exchange: Exchange,
) -> Result<(), TxnError> {
    let gained = !exchange.receive.is_empty();
    let removed = !exchange.give.is_empty();
    if !exchange.reason.fits(gained, removed, exchange.gold_delta) {
        return Err(TxnError::ReasonMismatch);
    }
    for give in &exchange.give {
        let item = draft.held(give.at)?;
        // K59: a test-shop item leaves its owner only through a GM, when its time is over, or when
        // it is registered as a mount or pet: a use, not a sale or trade, whose entry never leaves
        // the character (Phase 4 Task 13, review M-2 ruling).
        if item.is_test_shop_item
            && exchange.counterpart != Counterpart::Gm
            && exchange.reason != super::expiry::EXPIRED
            && exchange.reason != crate::animal::REGISTERED
        {
            return Err(TxnError::TestShopItem);
        }
        // A protected item leaves only when its time ends (K191) or it is registered as a mount or
        // pet, which is a use (K193 (1), Phase 4 Task 13).
        if is_protected(item.flag)
            && exchange.reason != super::expiry::EXPIRED
            && exchange.reason != crate::animal::REGISTERED
        {
            return Err(TxnError::Protected);
        }
        take_pieces(draft, give.at, &item, give.count)?;
    }
    let mut added_weight = 0u32;
    for receive in &exchange.receive {
        let weight = receive_item(draft, *receive, exchange.counterpart)?;
        added_weight = added_weight
            .checked_add(weight)
            .ok_or(TxnError::Overweight)?;
    }
    if gained {
        let carried = inv.total_weight(draft.items)?;
        let after = carried
            .checked_add(inv.reserve().weight_in)
            .and_then(|held| held.checked_add(added_weight));
        if after.is_none_or(|after| after > limits.max_weight) {
            return Err(TxnError::Overweight);
        }
    }
    check_gold(inv, gold, limits, exchange.gold_delta)
}

/// Adds the op that puts `item` into the inventory slot `at` a client aimed it at, when it fits there: a free
/// slot no pending exchange holds takes it whole, and a new stack of the kind there takes all of its pieces.
/// `false` when it does not fit, and nothing was added: the item finds a place as without an aim.
fn receive_at(
    draft: &mut Draft<'_>,
    at: SlotRef,
    item: &ItemInstance,
    existing: bool,
    max: Option<u32>,
) -> Result<bool, TxnError> {
    if at.container() != Container::Inventory || draft.work.is_locked(at) {
        return Ok(false);
    }
    let held = draft
        .work
        .entries(Container::Inventory)
        .find(|entry| entry.at == at)
        .map(|entry| (entry.is_stack, *entry.item));
    let op = match (held, max) {
        (None, _) if existing => ItemOp::Reinsert {
            at,
            instance: *item,
        },
        (None, _) => ItemOp::Create {
            at,
            instance: ItemInstance {
                serial: draft.draft_serial()?,
                ..*item
            },
        },
        (Some((true, held)), Some(max)) if !existing && held.stacks_with(item) => {
            let Some(to) = stack::add(held.amount, item.amount, max) else {
                return Ok(false);
            };
            ItemOp::SetAmount {
                at,
                serial: held.serial,
                from: held.amount,
                to,
            }
        }
        _ => return Ok(false),
    };
    draft.push(op)?;
    Ok(true)
}

/// Adds the ops that receive `receive` from `counterpart`. A new stack fills the stacks of its
/// kind first and takes a free slot for the rest; a new single item takes a free slot; both get a
/// draft serial. An item inserted again keeps its serial and takes a free slot whole, never
/// merging, so the primary key of its serial refuses a second pick-up (D-2). Returns the weight it
/// adds.
pub(super) fn receive_item(
    draft: &mut Draft<'_>,
    receive: Receive,
    counterpart: Counterpart,
) -> Result<u32, TxnError> {
    // A new item's serial is set when its stack is made: no op carries this placeholder.
    let (item, existing, aim) = match receive {
        Receive::New(item) => (item.with_serial(ItemSerial(0)), false, None),
        Receive::Existing(item) => (item, true, None),
        Receive::NewAt(item, at) => (item.with_serial(ItemSerial(0)), false, Some(at)),
        Receive::ExistingAt(item, at) => (item, true, Some(at)),
    };
    // K59: the marker comes from the test shop only, and the test shop gives nothing else.
    if item.is_test_shop_item != (counterpart == Counterpart::TestShop) {
        return Err(TxnError::TestShopItem);
    }
    let def = draft.def(&item)?;
    if def.is_pseudo() {
        return Err(TxnError::PseudoItem(item.item));
    }
    if !draft.items.is_reachable(item.item) {
        return Err(TxnError::UnreachableItem(item.item));
    }
    if matches!(
        item.flag,
        ItemFlag::ItemFlagDuplicate
            | ItemFlag::ItemFlagWaitingprocess
            | ItemFlag::ItemFlagNosaveitem
    ) {
        return Err(TxnError::ForbiddenFlag);
    }
    if item.amount == 0 {
        return Err(TxnError::ZeroCount);
    }
    if existing && (!item.serial.is_valid() || draft.work.find_serial(item.serial).is_some()) {
        return Err(TxnError::InvalidSerial);
    }
    let max = def.stack_limit();
    match max {
        Some(max) if item.amount > max => return Err(TxnError::StackOverflow),
        None if item.amount != 1 => return Err(TxnError::NotStackable),
        _ => {}
    }
    let weight = weight_of(def, item.amount).ok_or(TxnError::Overweight)?;
    if let Some(at) = aim
        && receive_at(draft, at, &item, existing, max)?
    {
        return Ok(weight);
    }
    let (Some(max), false) = (max, existing) else {
        // A single item, or an item inserted again: one free slot, whole.
        let at = draft
            .work
            .first_free(Container::Inventory)
            .ok_or(TxnError::NoRoom)?;
        let op = if existing {
            ItemOp::Reinsert { at, instance: item }
        } else {
            ItemOp::Create {
                at,
                instance: ItemInstance {
                    serial: draft.draft_serial()?,
                    ..item
                },
            }
        };
        draft.push(op)?;
        return Ok(weight);
    };
    let mut left = item.amount;
    // The stacks of the same kind that have room and that no pending exchange holds.
    let stacks: Vec<(SlotRef, ItemInstance)> = draft
        .work
        .entries(Container::Inventory)
        .filter(|entry| {
            entry.is_stack
                && entry.item.stacks_with(&item)
                && entry.item.amount < max
                && !draft.work.is_locked(entry.at)
        })
        .map(|entry| (entry.at, *entry.item))
        .collect();
    for (at, held) in stacks {
        if left == 0 {
            break;
        }
        let room = max.saturating_sub(held.amount);
        let moved = left.min(room);
        let to = stack::add(held.amount, moved, max).ok_or(TxnError::StackOverflow)?;
        draft.push(ItemOp::SetAmount {
            at,
            serial: held.serial,
            from: held.amount,
            to,
        })?;
        left = left.saturating_sub(moved);
    }
    if left > 0 {
        let at = draft
            .work
            .first_free(Container::Inventory)
            .ok_or(TxnError::NoRoom)?;
        let serial = draft.draft_serial()?;
        draft.push(ItemOp::Create {
            at,
            instance: ItemInstance {
                serial,
                amount: left,
                ..item
            },
        })?;
    }
    Ok(weight)
}
