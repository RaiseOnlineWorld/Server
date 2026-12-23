//! One side of a trade between two players (Phase 4 Task 10, [`crate::trade`]): what it gives, what it
//! receives and the gold that changes, planned as one Exchange whose other side is the partner. The
//! instance plans both sides and writes them in one database transaction (`ro_db::TradeRecord`).
//!
//! What is given leaves first, so a side may receive into the slots it empties; room, stacks and weight are
//! checked after both, with what the side gives away taken into account. A single item and a whole stack
//! keep their serial when they change hands; a part of a stack becomes a new stack with a new serial, and
//! a received stack joins a stack of its kind first.

use ro_util::CharacterId;

use super::planner::{Draft, check_gold, receive_item, take_pieces};
use super::request::{Give, Receive, TxnError, TxnLimits};
use super::txn::{Counterpart, EconomyReason};
use super::{Inventory, ItemInstance, NewItem};
use ro_util::Gold;

/// An item the partner gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handed {
    /// The item; its `amount` is the pieces given.
    pub item: ItemInstance,
    /// The partner gives its whole item (a single item, or a whole stack of one slot): it keeps its serial.
    pub whole: bool,
}

/// One side of a trade (module documentation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TradeSide {
    /// What the side gives, from its inventory slots.
    pub give: Vec<Give>,
    /// What it receives.
    pub receive: Vec<Handed>,
    /// The signed change of its gold: the partner's offer less its own.
    pub gold_delta: i64,
    /// The partner.
    pub partner: CharacterId,
}

/// Plans `side` on `draft` (the inventory `inv` of a player that carries `gold`).
pub(super) fn plan_side(
    draft: &mut Draft<'_>,
    inv: &Inventory,
    gold: Gold,
    limits: &TxnLimits,
    side: &TradeSide,
) -> Result<(), TxnError> {
    let reason = EconomyReason::Trade;
    if !reason.fits(
        !side.receive.is_empty(),
        !side.give.is_empty(),
        side.gold_delta,
    ) {
        return Err(TxnError::ReasonMismatch);
    }
    for give in &side.give {
        let item = draft.held(give.at)?;
        if crate::trade::may_not_be_traded(&item).is_some() {
            return Err(TxnError::Untradeable);
        }
        take_pieces(draft, give.at, &item, give.count)?;
    }
    let counterpart = Counterpart::Player(side.partner);
    for handed in &side.receive {
        let receive = if handed.whole {
            Receive::Existing(handed.item)
        } else {
            Receive::New(NewItem::from(handed.item))
        };
        receive_item(draft, receive, counterpart)?;
    }
    let carried = draft.work.total_weight(draft.items())?;
    let after = carried.checked_add(inv.reserve().weight_in);
    if after.is_none_or(|after| after > limits.max_weight) && !side.receive.is_empty() {
        return Err(TxnError::Overweight);
    }
    check_gold(inv, gold, limits, side.gold_delta)
}
