//! `Server_RecoverItem(itemslot, ItemId, RecoverItemAsset)`: a bound item of `content.item_recovery` becomes
//! its free version for gold. It does not bring back a destroyed item.
//!
//! The one sender in the client is a button of the GM page `WBP_RAP_SelfPage`, with fixed values
//! (`docs/phase-4/re-item-services.md`). So a full GM alone is served, like the other request of that page
//! (`Server_ClearMyInventoryRequest`); from anyone else it is an unauthorized GM call. No record answers it:
//! the player sees the inventory, the gold and a chat line.
//!
//! The item must carry exactly the flag the list asks for (12 soulbound), so its protected form (112) is
//! refused. The new item gets the flag of the list and keeps the rest of what the old one carried.

use std::time::Instant;

use ro_content::Content;
use ro_protocol::enums::{EGiveItemType, EGoldLossType, EItemDeleteOperationType};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::{Gold, ItemId};

use super::{Replacement, admitted, named, names_asset, planned};
use crate::instance::InstancePlayer;
use crate::item::request::{TxnAction, TxnError};
use crate::item::txn::{EconomyReason, ItemTxn};

/// Why the item is replaced and gold is paid (`EGiveItemType::ItemRecoveryModuleRecover`,
/// `EGoldLossType::ItemRecoveryModule`; no deletion kind names the recovery).
pub const REASON: EconomyReason = EconomyReason::ItemService {
    gain: EGiveItemType::ItemRecoveryModuleRecover,
    removal: EItemDeleteOperationType::DeleteOperationItemExchange,
    fee: Some(EGoldLossType::ItemRecoveryModule),
};

/// The chat line of a recovery (our own text, `guessed`, as [`refusal_text`]).
pub const DONE_TEXT: &str = "Your item was recovered.";

/// Why an item is not recovered. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoverRefusal {
    /// The player may not act now, or asks too soon.
    NotNow,
    /// The slot does not hold an item of the list with the flag it asks for.
    NotRecoverable,
    /// The gold does not cover the price.
    NotEnoughGold,
    /// The planner refused it.
    Failed,
}

/// The chat line of a refusal.
pub fn refusal_text(refusal: RecoverRefusal) -> &'static str {
    match refusal {
        RecoverRefusal::NotNow => "You are busy right now!",
        RecoverRefusal::NotRecoverable => "This item cannot be recovered.",
        RecoverRefusal::NotEnoughGold => "You do not have enough gold.",
        RecoverRefusal::Failed => "The item could not be recovered.",
    }
}

/// The recovery `params` ask for and its price (read-only; the caller checked the authority).
///
/// # Errors
/// [`RecoverRefusal`], the first check that fails.
pub fn plan(
    who: &InstancePlayer,
    params: &pc::ServerRecoverItemParams,
    content: &Content,
    now: Instant,
) -> Result<(ItemTxn, Gold), RecoverRefusal> {
    admitted(who, now).map_err(|_| RecoverRefusal::NotNow)?;
    let player = &who.player;
    let item = ItemId(params.item_id.unwrap_or(0));
    let (at, held) =
        named(player, params.itemslot.unwrap_or(0), item).ok_or(RecoverRefusal::NotRecoverable)?;
    let recovery = content
        .item_services
        .recovery_of(item)
        .filter(|recovery| recovery.flag == held.flag)
        .filter(|recovery| names_asset(params.recover_item_asset.as_ref(), &recovery.asset))
        .ok_or(RecoverRefusal::NotRecoverable)?;
    let replacement = Replacement {
        at,
        item: recovery.recovered,
        flag: recovery.recovered_flag,
        price: recovery.price,
        reason: REASON,
        runes: None,
        used_up: None,
    };
    planned(player, content, TxnAction::Replace(replacement))
        .map(|txn| (txn, recovery.price))
        .map_err(|error| match error {
            TxnError::NotEnoughGold => RecoverRefusal::NotEnoughGold,
            TxnError::SlotLocked(_) => RecoverRefusal::NotNow,
            error => {
                tracing::error!(
                    character_id = player.character.0,
                    %error,
                    "item recovery refused by the item core"
                );
                RecoverRefusal::Failed
            }
        })
}
