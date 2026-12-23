//! `ServerKostumRuneItem(itemslot, ScrolSlot)`, the costume enhancement window (Phase 4 Task 35,
//! K210 (4); `docs/phase-4/re-sets-runes.md`, "Costume rune"): a coupon of `content.costume_rune` gives a
//! costume one fixed bonus and is used up.
//!
//! **What the client checks, the server checks again:** the coupon is in the table and the item is of
//! the kind the coupon names. The bonus is certain and its price is the table's (0 in this build).
//!
//! **What is ours** (`guessed`, rows "P4 T35"): the bonus goes into the rune slot of its place (the
//! primary bonus into the first slot) and replaces a bonus that is there. The costume keeps everything
//! else it has; like every item a service changes it is a new object ([`Replacement`]). A coupon of the
//! test shop works on a costume of the test shop only, and a protected, sealed or locked item takes no
//! part. The strictest binding of the two is the costume's afterwards (K197 (2), [`crate::item::binding`]).
//!
//! **The answer** is `ClinetKostumRuneItem()`, done or refused: it empties the window and gives its
//! buttons back. A chat line says how it ended.

use std::time::Instant;

use ro_content::{Content, CostumeRune};
use ro_protocol::enums::{EGiveItemType, EGoldLossType, EItemDeleteOperationType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::Gold;

use super::{Replacement, admitted, inventory_slot, planned};
use crate::instance::InstancePlayer;
use crate::item::ItemInstance;
use crate::item::binding::{may_be_used_up, strictest};
use crate::item::protection::is_protected;
use crate::item::request::{Give, TxnAction, TxnError};
use crate::item::txn::{EconomyReason, ItemTxn};
use crate::player::RuneSlot;

/// Why the costume changes (`guessed`: no member of the client's enums names the window).
pub const REASON: EconomyReason = EconomyReason::ItemService {
    gain: EGiveItemType::ChangeItemModule,
    removal: EItemDeleteOperationType::DeleteOperationItemExchange,
    fee: Some(EGoldLossType::RuneCost),
};

/// The chat line of a carried-out request (our own text, as [`refusal_text`]).
pub const DONE_TEXT: &str = "The bonus was added to the costume.";

/// Why a costume gets no bonus. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostumeRuneRefusal {
    /// The player may not act now, asks too soon, or an exchange holds a slot.
    NotNow,
    /// The slots do not hold a coupon and an item it is for.
    WrongItems,
    /// One of the two is protected.
    Protected,
    /// The gold does not cover the price.
    NotEnoughGold,
    /// The planner refused it.
    Failed,
}

/// The chat line of a refusal (`guessed`; the second one is the window's own text).
pub fn refusal_text(refusal: CostumeRuneRefusal) -> &'static str {
    match refusal {
        CostumeRuneRefusal::NotNow => "You are busy right now!",
        CostumeRuneRefusal::WrongItems => "You are trying an incorrect item.",
        CostumeRuneRefusal::Protected => "A protected item cannot be used here.",
        CostumeRuneRefusal::NotEnoughGold => "You don't have enough gold.",
        CostumeRuneRefusal::Failed => "The bonus could not be added.",
    }
}

/// The rune slots of `item` with the coupon's bonus in its place.
fn enhanced(item: &ItemInstance, bonus: &CostumeRune) -> Option<[RuneSlot; 4]> {
    let mut runes = item.runes;
    *runes.get_mut(bonus.slot_index)? = RuneSlot {
        is_empty: false,
        is_open: true,
        kind: bonus.kind,
        value: bonus.value,
        limited: bonus.limited,
        flag: bonus.flag,
        expiration_time: 0,
    };
    Some(runes)
}

/// The change `params` ask for and its price (read-only; module documentation).
///
/// # Errors
/// [`CostumeRuneRefusal`], the first check that fails.
pub fn plan(
    who: &InstancePlayer,
    params: &pc::ServerKostumRuneItemParams,
    content: &Content,
    now: Instant,
) -> Result<(ItemTxn, Gold), CostumeRuneRefusal> {
    use CostumeRuneRefusal as Refusal;
    admitted(who, now).map_err(|_| Refusal::NotNow)?;
    let player = &who.player;
    let held = |slot: Option<u8>| {
        let at = inventory_slot(i32::from(slot.unwrap_or(0)))?;
        Some((at, *player.inventory.get(at)?))
    };
    let (at, costume) = held(params.itemslot).ok_or(Refusal::WrongItems)?;
    let (coupon_at, coupon) = held(params.scrol_slot).ok_or(Refusal::WrongItems)?;
    let bonus = content
        .item_services
        .costume_rune(coupon.item)
        .ok_or(Refusal::WrongItems)?;
    let is_costume = content
        .items
        .get(costume.item)
        .is_some_and(|def| def.item.kind == bonus.item_kind && !def.is_stack());
    if !is_costume {
        return Err(Refusal::WrongItems);
    }
    if is_protected(costume.flag) || is_protected(coupon.flag) {
        return Err(Refusal::Protected);
    }
    if !may_be_used_up(costume.flag) || !may_be_used_up(coupon.flag) {
        return Err(Refusal::WrongItems);
    }
    let runes = enhanced(&costume, bonus).ok_or(Refusal::Failed)?;
    let replacement = Replacement {
        at,
        item: costume.item,
        flag: strictest([costume.flag, coupon.flag]),
        price: bonus.price,
        reason: REASON,
        runes: Some(runes),
        used_up: Some(Give {
            at: coupon_at,
            count: 1,
        }),
    };
    planned(player, content, TxnAction::Replace(replacement))
        .map(|txn| (txn, bonus.price))
        .map_err(|error| match error {
            TxnError::NotEnoughGold => Refusal::NotEnoughGold,
            TxnError::SlotLocked(_) => Refusal::NotNow,
            TxnError::TestShopItem | TxnError::SameSlot => Refusal::WrongItems,
            error => {
                tracing::error!(
                    character_id = player.character.0,
                    %error,
                    "costume bonus refused by the item core"
                );
                Refusal::Failed
            }
        })
}
