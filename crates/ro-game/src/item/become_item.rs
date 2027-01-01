//! The transaction of one upgrade attempt (Phase 4 Task 11b; [`crate::upgrade`]): one Exchange that
//! takes the materials and the gold and changes or destroys the item, with its economy rows, in one
//! database transaction.
//!
//! The outcome is rolled before the transaction is planned, so the request names it. The item that is
//! upgraded keeps its slot and its **serial**: the client writes the new item number into the slot it
//! holds and is told no serial (`ItemUprageClinetRemoveItem` 0x14579C1D0, the two native result handlers
//! 0x14577E5D0 and 0x14577E860), so the item stays the same object. Its runes, expiry, rental time and
//! test-shop mark stay with it.
//!
//! The materials are used up, but their value goes into the item: a test-shop item among them is refused
//! unless the item carries the mark too (K59), whatever the outcome. The mark of the item stays.
//! A protected item is neither upgraded nor used up ([`super::protection`], K193 (1)).
//!
//! **A split.** An accessory degrade gives two pieces of the grade below (official: F 21292 / F 21293,
//! 2025-06-05): the item becomes the result in its slot as above, and a second piece of the result, with
//! the same duration, flag and test-shop mark and closed rune sockets, takes the first free inventory slot
//! with a new serial. Whether the official server sends it as one more record is not known (RE-1.3).

use ro_protocol::enums::ItemFlag;
use ro_util::{Gold, ItemId};

use super::planner::{Draft, check_gold, take_pieces};
use super::protection::is_protected;
use super::request::{Give, TxnError, TxnLimits};
use super::txn::{EconomyReason, ItemOp};
use super::weight::weight_of;
use super::{Container, Inventory, ItemInstance, SlotRef};
use crate::player::RuneSlot;

/// What an upgrade attempt does to the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeOutcome {
    /// It becomes the item `item` (the same number: it stays as it is).
    Becomes {
        /// The item number.
        item: ItemId,
        /// The duration it gets.
        duration: i32,
        /// The flag it gets.
        flag: ItemFlag,
    },
    /// It is destroyed.
    Destroyed,
}

/// One upgrade attempt with its rolled outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upgrade {
    /// The slot of the item.
    pub at: SlotRef,
    /// What becomes of it.
    pub outcome: UpgradeOutcome,
    /// The pieces the attempt takes besides it: the scroll, the shards, the boosters, the second
    /// accessory.
    pub take: Vec<Give>,
    /// The gold the attempt costs, not negative.
    pub gold: Gold,
    /// A success also gives a second piece of the result (an accessory degrade); ignored when the item is
    /// destroyed.
    pub second_piece: bool,
}

/// Adds the ops of `upgrade` and returns the gold change.
pub(super) fn plan_upgrade(
    draft: &mut Draft<'_>,
    inv: &Inventory,
    gold: Gold,
    limits: &TxnLimits,
    upgrade: &Upgrade,
) -> Result<i64, TxnError> {
    if upgrade.gold.0 < 0 {
        return Err(TxnError::ZeroGold);
    }
    let delta = upgrade
        .gold
        .0
        .checked_neg()
        .ok_or(TxnError::NotEnoughGold)?;
    let item = draft.held(upgrade.at)?;
    if is_protected(item.flag) {
        return Err(TxnError::Protected);
    }
    for give in &upgrade.take {
        if give.at == upgrade.at {
            return Err(TxnError::SameSlot);
        }
        let piece = draft.held(give.at)?;
        if is_protected(piece.flag) {
            return Err(TxnError::Protected);
        }
        if piece.is_test_shop_item && !item.is_test_shop_item {
            return Err(TxnError::TestShopItem);
        }
        take_pieces(draft, give.at, &piece, give.count)?;
    }
    match upgrade.outcome {
        UpgradeOutcome::Destroyed => take_pieces(draft, upgrade.at, &item, item.amount)?,
        UpgradeOutcome::Becomes {
            item: to,
            duration,
            flag,
        } => {
            let new = draft.item_def(to)?;
            if to != item.item && !draft.items().is_reachable(to) {
                return Err(TxnError::UnreachableItem(to));
            }
            let heavier = weight_of(new, 1)
                .zip(weight_of(draft.def(&item)?, 1))
                .map(|(new, old)| new.saturating_sub(old))
                .ok_or(TxnError::Overweight)?;
            draft.push(ItemOp::Become {
                at: upgrade.at,
                serial: item.serial,
                from: item.item,
                to,
                duration,
                flag,
            })?;
            let heavier = if upgrade.second_piece {
                let free = draft
                    .work
                    .first_free(Container::Inventory)
                    .ok_or(TxnError::NoRoom)?;
                let serial = draft.draft_serial()?;
                draft.push(ItemOp::Create {
                    at: free,
                    instance: ItemInstance {
                        serial,
                        item: to,
                        amount: 1,
                        duration,
                        flag,
                        expires_at: item.expires_at,
                        runes: [RuneSlot::default(); 4],
                        remaining_rental_time: item.remaining_rental_time,
                        is_test_shop_item: item.is_test_shop_item,
                    },
                })?;
                weight_of(new, 1)
                    .and_then(|twin| heavier.checked_add(twin))
                    .ok_or(TxnError::Overweight)?
            } else {
                heavier
            };
            let after = inv
                .total_weight(draft.items())?
                .checked_add(inv.reserve().weight_in)
                .and_then(|held| held.checked_add(heavier));
            if heavier > 0 && after.is_none_or(|after| after > limits.max_weight) {
                return Err(TxnError::Overweight);
            }
        }
    }
    let removed = !upgrade.take.is_empty() || upgrade.outcome == UpgradeOutcome::Destroyed;
    if !EconomyReason::Upgrade.fits(false, removed, delta) {
        return Err(TxnError::ReasonMismatch);
    }
    check_gold(inv, gold, limits, delta)?;
    Ok(delta)
}
