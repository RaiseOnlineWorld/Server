//! A GM's items and gold (plan Phase 3 Task 32; spec 11.4, D-1, K133): the admin API's `give_item`
//! and `gold` and the GM panel's `Server_GmGiveRewardItem` become one [`Grant`], and the user
//! inventory view (`Server_GmGetUserInventory` → `Client_OutputInventoryDetails`; the admin API's
//! `inventory`).
//!
//! **No side door.** A grant is an Exchange of the item core (`item::txn`, D-1: a GM give creates an
//! item or gold): planned here against the character's inventory, gold and limits, then started by
//! the instance of the online character, which locks it, sends it to persistence with its economy
//! rows in the same database transaction and applies it only when the commit arrives. The rows
//! carry the client's own reasons, `EGiveItemType::GMCommand` for an item and
//! `EGoldLossType::GMProcess` for gold, and the counterpart kind `Gm` of the K133 server enum (the
//! K133 rule: a server reason only where no client enum names one; Task 15's check found both).
//! A character that is not in the game is refused before anything is planned ("log in first",
//! [`GmError::LogInFirst`]), so the economy log and the anti-dupe rules hold for every grant.
//!
//! **Gold** may be taken as well as given (HDKO's `noah ±gold`, inspiration): a gain beyond the
//! carry cap (`GoldCarryCap`, 2,100,000,000) and a loss below 0 are refused, never clamped
//! (K129 money enforcement).
//!
//! **The panel's give.** `ItemId` and `iRewardCount` are served. Its other parameters
//! (`RuneSlotData`, `iRewardDuration`, `ExpirationTime`, `RentalTime`, `Flag`) are read from their
//! names only: a give that sets any of them is refused as not served (R-PROTO-1), so a timed or
//! runed item is never given as a plain one.

use ro_content::Content;
use ro_protocol::FString;
use ro_protocol::enums::{EGiveItemType, EGoldLossType};
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Gold, ItemId};

use super::GmError;
use crate::item::wire::slot_info;
use crate::item::{
    Container, Counterpart, EconomyReason, Exchange, ItemTxn, NewItem, Receive, TxnAction,
    TxnError, TxnId, TxnLimits, TxnRequest, plan,
};
use crate::player::{Player, PlayerError};

/// What a GM gives a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    /// `count` pieces of `item` (at least 1).
    Item {
        /// The item.
        item: ItemId,
        /// The pieces.
        count: u32,
    },
    /// `amount` gold (negative: taken).
    Gold(Gold),
}

impl Grant {
    /// The grant's name, for the logs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Item { .. } => "give_item",
            Self::Gold(_) => "gold",
        }
    }

    /// The bounds both carriers share: at least one piece, a gold change other than 0.
    ///
    /// # Errors
    /// [`GmError::OutOfRange`].
    pub fn check(self) -> Result<(), GmError> {
        match self {
            Self::Item { count: 0, .. } => Err(GmError::OutOfRange("count")),
            Self::Gold(Gold(0)) => Err(GmError::OutOfRange("amount")),
            _ => Ok(()),
        }
    }
}

/// The economy reason of an item a GM gives (`EGiveItemType::GMCommand`, value 1).
pub const ITEM_REASON: EconomyReason = EconomyReason::ItemGain(EGiveItemType::GmCommand);

/// The economy reason of gold a GM gives or takes (`EGoldLossType::GMProcess`, value 12).
pub const GOLD_REASON: EconomyReason = EconomyReason::Gold(EGoldLossType::GmProcess);

/// Plans `grant` for `player` under the carry cap `gold_carry_cap`: one Exchange with the GM as the
/// counterpart (module documentation).
///
/// # Errors
/// [`TxnError`]: an unknown item, no room, too much weight, the carry cap, not enough gold, a
/// pending exchange in the way.
pub fn plan_grant(
    player: &Player,
    grant: Grant,
    content: &Content,
    gold_carry_cap: Gold,
) -> Result<ItemTxn, TxnError> {
    let (receive, gold_delta, reason) = match grant {
        Grant::Item { item, count } => {
            let def = content.items.get(item).ok_or(TxnError::UnknownItem(item))?;
            (vec![Receive::New(given(def, count))], 0, ITEM_REASON)
        }
        Grant::Gold(amount) => (Vec::new(), amount.0, GOLD_REASON),
    };
    plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, gold_carry_cap),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive,
                give: Vec::new(),
                gold_delta,
                reason,
                counterpart: Counterpart::Gm,
            }),
        },
    )
}

/// `count` new pieces of the item `def` as a GM gives them: the item's own durability, no flag,
/// no rune, no marker (the item core's plain new item).
fn given(def: &ro_content::ItemDef, count: u32) -> NewItem {
    crate::shop::buy::bought_item(def, count)
}

/// One slot of a character's items for the admin API's `inventory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldItem {
    /// The container (`inventory` or `equipment`).
    pub container: &'static str,
    /// The slot index in it.
    pub slot: u16,
    /// The item.
    pub item: ItemId,
    /// The pieces.
    pub amount: u32,
}

/// A character's items and gold as a GM sees them: the admin API's answer and the panel's
/// `Client_OutputInventoryDetails`.
#[derive(Debug, Clone, PartialEq)]
pub struct InventoryView {
    /// The character's gold.
    pub gold: Gold,
    /// Every filled slot, the inventory first, each container in slot order.
    pub items: Vec<HeldItem>,
    /// `Client_OutputInventoryDetails(UserName, InventoryItems, EquipmentItems, GoldText)`.
    pub details: social::ClientOutputInventoryDetailsParams,
}

/// The inventory view of `player` (`UserName` its name, the two containers' filled slots as
/// `InventorySlotInfo`, `GoldText` the gold in decimal digits; the meanings are read from the
/// parameter names, registered).
///
/// # Errors
/// [`PlayerError::OutOfRange`] when a value of an item does not fit its field.
pub fn inventory_view(player: &Player) -> Result<InventoryView, PlayerError> {
    let mut items = Vec::new();
    for (container, name) in [
        (Container::Inventory, "inventory"),
        (Container::Equipment, "equipment"),
    ] {
        items.extend(player.inventory.iter(container).map(|(at, held)| HeldItem {
            container: name,
            slot: at.index(),
            item: held.item,
            amount: held.amount,
        }));
    }
    let infos = |container| -> Result<Vec<_>, PlayerError> {
        Ok(player
            .wire_items(container)?
            .iter()
            .map(slot_info)
            .collect())
    };
    let details = social::ClientOutputInventoryDetailsParams {
        user_name: Some(FString::new(&player.name)),
        inventory_items: Some(infos(Container::Inventory)?),
        equipment_items: Some(infos(Container::Equipment)?),
        gold_text: Some(FString::new(&player.gold.0.to_string())),
    };
    Ok(InventoryView {
        gold: player.gold,
        items,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grant_of_nothing_is_refused() {
        assert_eq!(
            Grant::Item {
                item: ItemId(1),
                count: 0
            }
            .check(),
            Err(GmError::OutOfRange("count"))
        );
        assert_eq!(
            Grant::Gold(Gold(0)).check(),
            Err(GmError::OutOfRange("amount"))
        );
        assert_eq!(Grant::Gold(Gold(-5)).check(), Ok(()));
    }

    #[test]
    fn the_reasons_are_the_client_enums_gm_members() {
        assert_eq!(
            ITEM_REASON,
            EconomyReason::ItemGain(EGiveItemType::GmCommand)
        );
        assert!(ITEM_REASON.fits(true, false, 0));
        assert!(GOLD_REASON.fits(false, false, 500));
        assert!(GOLD_REASON.fits(false, false, -500));
        assert!(!GOLD_REASON.fits(true, false, 500));
    }
}
