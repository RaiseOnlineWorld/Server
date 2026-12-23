//! The items that add time to the helper (`ServerPlayerHelperUpdate(itemslot)`): Magic Puppet and Power
//! Up. The hours come from the item row (`Duration`). The use is one Exchange of [`crate::item::txn`]
//! that takes one piece and adds the time in the same database transaction
//! ([`ro_db::HelperCharge`]); memory follows after the commit, so an item is never gone without its time
//! and never counted twice.

use std::time::Instant;

use ro_content::Content;
use ro_db::HelperCharge;
use ro_protocol::enums::EItemDeleteOperationType;
use ro_protocol::facts;
use ro_util::ItemId;

use crate::instance::InstancePlayer;
use crate::item::request::{Exchange, Give, TxnAction, TxnLimits, TxnRequest};
use crate::item::service::admitted;
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn, TxnId};
use crate::item::{Container, SlotRef, plan as plan_txn};

/// Why the item is used up: the deletion kind named after the bot ("ROCO"; which kind the official server
/// logs is not known, `guessed`).
pub const REASON: EconomyReason =
    EconomyReason::ItemRemoval(EItemDeleteOperationType::DeleteOperationRoco);

/// Why the item was not used. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseRefusal {
    /// The player may not act now, or asks too soon.
    NotNow,
    /// The slot is empty: a second click on an item that is used up.
    EmptySlot,
    /// No slot of the inventory, or an item that adds no time: the client's dialog offers neither, so the
    /// request is a violation (R-SEC-3).
    Impossible,
    /// The balance is full.
    Full,
    /// The planner refused it.
    Failed,
}

/// The chat line of a refusal (our own texts, `guessed`; a use that succeeds has none, as recorded).
pub fn refusal_text(refusal: UseRefusal) -> &'static str {
    match refusal {
        UseRefusal::NotNow => "You are busy right now!",
        UseRefusal::EmptySlot | UseRefusal::Impossible => {
            "This item adds no time to the R.O.W. Assistant."
        }
        UseRefusal::Full => "Your R.O.W. Assistant cannot hold more time.",
        UseRefusal::Failed => "The item could not be used.",
    }
}

/// The time one piece of `item` with the row's `Duration` adds; `None` for every other item.
pub fn time_of(item: ItemId, duration: i32) -> Option<HelperCharge> {
    let seconds = i64::from(duration)
        .checked_mul(facts::UDP_HELPER_SECONDS_PER_DURATION)
        .filter(|seconds| *seconds > 0)?;
    match i64::from(item.0) {
        facts::UDP_HELPER_MAGIC_PUPPET_ITEM => Some(HelperCharge {
            magic_puppet_s: seconds,
            power_up_s: 0,
        }),
        facts::UDP_HELPER_POWER_UP_ITEM => Some(HelperCharge {
            magic_puppet_s: 0,
            power_up_s: seconds,
        }),
        _ => None,
    }
}

/// The use of the item in the inventory slot `slot` (read-only).
///
/// # Errors
/// [`UseRefusal`], the first check that fails.
pub fn plan(
    who: &InstancePlayer,
    slot: u8,
    content: &Content,
    now: Instant,
) -> Result<ItemTxn, UseRefusal> {
    admitted(who, now).map_err(|_| UseRefusal::NotNow)?;
    let player = &who.player;
    let at = SlotRef::new(Container::Inventory, u16::from(slot)).ok_or(UseRefusal::Impossible)?;
    let held = player.inventory.get(at).ok_or(UseRefusal::EmptySlot)?;
    let charge = content
        .items
        .get(held.item)
        .and_then(|def| time_of(held.item, def.item.duration))
        .ok_or(UseRefusal::Impossible)?;
    if !player.helper.has_room(charge) {
        return Err(UseRefusal::Full);
    }
    let request = TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action: TxnAction::Exchange(Exchange {
            receive: Vec::new(),
            give: vec![Give { at, count: 1 }],
            gold_delta: 0,
            reason: REASON,
            counterpart: Counterpart::None,
        }),
    };
    plan_txn(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        request,
    )
    .map(|txn| txn.with_helper(charge))
    .map_err(|error| {
        tracing::debug!(
            character_id = player.character.0,
            %error,
            "helper item refused by the item core"
        );
        UseRefusal::Failed
    })
}
