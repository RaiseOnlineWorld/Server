//! The records the notices share: the inventory list, the received slots, the gold, the chat line and
//! the robbed stacks.

use ro_protocol::TcpMessage;
use ro_util::Gold;

use super::{Container, ItemCall, Outgoing, SlotChange};
use crate::player::{Player, PlayerError};
use crate::shop::wire::GoldChangeKind;

/// The records of a change no record of its own describes ([`TxnNotice::Changed`]): the list alone writes
/// filled slots only, so a slot the change emptied is told first.
pub(super) fn changed(
    player: &Player,
    changes: &[SlotChange],
    out: &mut Outgoing,
) -> Result<(), PlayerError> {
    let emptied = changes.iter().filter(|change| change.item.is_none());
    robbed(player, emptied, out)?;
    out.calls
        .push(ItemCall::UpdateInventory(player.update_inventory()?));
    Ok(())
}

/// `ClientReceiveLoot(slot, false)` for every inventory slot of `changes` that holds an item now: the
/// slot as it is after the change (a stack it grew carries its new amount). The client writes the
/// slot into `InventoryArray` from it (a purchase, observed; a give, Task 29).
pub(super) fn delivered(
    player: &Player,
    changes: &[SlotChange],
    out: &mut Outgoing,
) -> Result<(), PlayerError> {
    for change in changes
        .iter()
        .filter(|change| change.at.container() == Container::Inventory && change.item.is_some())
    {
        out.calls
            .push(ItemCall::ReceiveLoot(player.received_loot(change.at)?));
    }
    Ok(())
}

/// `ChangeGoldClinetSend` of `cost` gold spent; not sent for a zero amount (the engine's send rule).
pub(super) fn paid(
    player: &Player,
    cost: Gold,
    cap: Gold,
    out: &mut Outgoing,
) -> Result<(), PlayerError> {
    if cost.0 > 0 {
        let spent = player.gold_change(GoldChangeKind::Spent, cost, cap)?;
        out.calls.push(ItemCall::ChangeGold(spent));
    }
    Ok(())
}

/// `ChangeGoldClinetSend` of a gold change `delta` of either direction (a gain told like a pick-up, a
/// loss like a spending, as the GM's gold); nothing for 0.
pub(super) fn gold_moved(
    player: &Player,
    delta: Gold,
    cap: Gold,
    out: &mut Outgoing,
) -> Result<(), PlayerError> {
    let (kind, amount) = if delta.0 >= 0 {
        (GoldChangeKind::Loot, delta)
    } else {
        let lost = delta
            .0
            .checked_neg()
            .ok_or(PlayerError::OutOfRange("newGold"))?;
        (GoldChangeKind::Spent, Gold(lost))
    };
    if amount.0 > 0 {
        out.calls
            .push(ItemCall::ChangeGold(player.gold_change(kind, amount, cap)?));
    }
    Ok(())
}

/// The chat line of a service.
pub(super) fn line(player: &Player, text: &str, done: bool) -> TcpMessage {
    TcpMessage::WriteLogFromServer(player.service_line(text, done))
}

/// `UpdateInventoryNativeRobItemClinet` for every inventory slot of `changes` (a stack that lost
/// pieces or was emptied).
pub(super) fn robbed<'a>(
    player: &Player,
    changes: impl IntoIterator<Item = &'a SlotChange>,
    out: &mut Outgoing,
) -> Result<(), PlayerError> {
    for change in changes
        .into_iter()
        .filter(|change| change.at.container() == Container::Inventory)
    {
        out.calls
            .push(ItemCall::RobItem(player.item_robbed(change)?));
    }
    Ok(())
}
