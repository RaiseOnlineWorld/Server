//! The items of a quest (Phase 5 Tasks 9b and 11): which pieces the bag hands over, and what a new item of
//! the accept or the turn-in looks like.
//!
//! **What counts as brought.** Pieces in the inventory, bound and timed ones too: a quest uses an item up,
//! it does not trade it. Not counted, and never taken: a piece a pending exchange holds, a protected one
//! (K193 (1)), one in a state that keeps it from being used up ([`may_be_used_up`]), one of the test shop
//! (K59) and one whose time is over and which the next sweep removes. The slots are read in order. The
//! skill quests and the slot teleport pay by the same rule ([`pieces`]).

use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_content::{Expiration, ItemTable};
use ro_protocol::enums::ItemFlag;
use ro_util::ItemId;

use crate::item::binding::may_be_used_up;
use crate::item::protection::is_protected;
use crate::item::request::{Exchange, Give, Receive, TxnAction, TxnError, TxnLimits, TxnRequest};
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn, TxnId};
use crate::item::{Container, NewItem, plan as plan_txn};
use crate::loot::pickup::expiry_of;
use crate::player::Player;

/// The pieces that hand over `amount` of `item`; `None` when the bag has fewer that count. The one rule
/// of every quest payment (module documentation).
pub(super) fn pieces(
    player: &Player,
    item: ItemId,
    amount: u32,
    now: Timestamp,
) -> Option<Vec<Give>> {
    let inventory = &player.inventory;
    let mut left = amount;
    let mut give = Vec::new();
    for (at, held) in inventory.iter(Container::Inventory) {
        if left == 0 {
            break;
        }
        let is_over = held.expires_at.is_some_and(|end| end <= now);
        let is_kept = is_protected(held.flag) || !may_be_used_up(held.flag);
        if held.item != item
            || inventory.is_locked(at)
            || is_kept
            || is_over
            || held.is_test_shop_item
        {
            continue;
        }
        let count = left.min(held.amount);
        give.push(Give { at, count });
        left = left.saturating_sub(count);
    }
    (left == 0).then_some(give)
}

/// The pieces of every item of `wanted`.
///
/// # Errors
/// The first item of which there are too few.
pub(super) fn all_pieces(
    player: &Player,
    wanted: &BTreeMap<ItemId, u32>,
    now: Timestamp,
) -> Result<Vec<Give>, ItemId> {
    let mut give = Vec::new();
    for (item, amount) in wanted {
        give.extend(pieces(player, *item, *amount, now).ok_or(*item)?);
    }
    Ok(give)
}

/// Whether the character holds `item` anywhere: bag, worn, bags or the account's bank.
pub(super) fn holds(player: &Player, item: ItemId) -> bool {
    player.inventory.all().any(|entry| entry.item.item == item)
}

/// A new item of a quest.
#[derive(Debug, Clone, Copy)]
pub(super) struct Gift {
    pub(super) item: ItemId,
    pub(super) amount: u32,
    /// `None`: the item's own.
    pub(super) duration: Option<u32>,
    pub(super) flag: ItemFlag,
    pub(super) expiration: Expiration,
}

impl Gift {
    /// `amount` of `item` as its row describes it.
    pub(super) fn plain(item: ItemId, amount: u32, flag: ItemFlag) -> Self {
        Self {
            item,
            amount,
            duration: None,
            flag,
            expiration: Expiration::Never,
        }
    }

    /// The gift as the lots the planner takes: full stacks and a rest, or one by one when the item does not
    /// stack.
    ///
    /// # Errors
    /// [`TxnError::UnknownItem`]; the loader refuses quest data that names one, a script could.
    pub(super) fn lots(&self, items: &ItemTable, now: Timestamp) -> Result<Vec<Receive>, TxnError> {
        let def = items
            .get(self.item)
            .ok_or(TxnError::UnknownItem(self.item))?;
        let duration = match self.duration {
            Some(own) => i32::try_from(own).unwrap_or(i32::MAX),
            None => def.item.duration,
        };
        let most = def.stack_limit().unwrap_or(1).max(1);
        let mut left = self.amount;
        let mut lots = Vec::new();
        while left > 0 {
            let amount = left.min(most);
            let mut item = NewItem::plain(self.item, amount, duration);
            item.flag = self.flag;
            item.expires_at = expiry_of(self.expiration, now);
            lots.push(Receive::New(item));
            left = left.saturating_sub(amount);
        }
        Ok(lots)
    }
}

/// The Exchange of a quest: `give` leaves, `receive` and the gold come. `None` when nothing moves, which no
/// Exchange of items can say.
///
/// # Errors
/// [`TxnError`]: it does not fit.
pub(super) fn exchange(
    player: &Player,
    give: Vec<Give>,
    receive: Vec<Receive>,
    gold: i64,
    counterpart: Counterpart,
    items: &ItemTable,
    limits: &TxnLimits,
) -> Result<Option<ItemTxn>, TxnError> {
    if give.is_empty() && receive.is_empty() && gold == 0 {
        return Ok(None);
    }
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive,
            give,
            gold_delta: gold,
            reason: EconomyReason::Quest,
            counterpart,
        }),
    };
    plan_txn(&player.inventory, player.gold, items, limits, request).map(Some)
}
