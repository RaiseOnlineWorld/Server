//! The three moves of `ServerBagProcess`: between two bag slots (0), out of a bag (1) and into one
//! (2); the rules are in the table of [`super`].

use jiff::Timestamp;
use ro_content::ItemTable;
use ro_protocol::enums::EquipmentType;
use ro_protocol::facts;

use super::checks::{
    bag_of, def_of, has_room, holds_stack_of, onto_filled, slot, tab_open, whole_stack,
};
use super::{BagRequest, Outcome, Refusal};
use crate::item::weight::weight_of;
use crate::item::{Container, TxnAction, TxnLimits};
use crate::player::Player;
use crate::zone::channel_info::fact_i32;

/// Slots per bag tab (`udp.bag.tab_slots`).
pub(super) const TAB_SLOTS: i32 = fact_i32(facts::UDP_BAG_TAB_SLOTS);
/// The bag whose tab takes stackable items only: the Material Bag (`ServerBagProcess_Log11`).
const MATERIAL_BAG: EquipmentType = EquipmentType::CospBag3;

/// Operation 0: the two bag slots change places, whatever they hold (K192, as the official handler).
pub(super) fn bag_to_bag(player: &Player, request: &BagRequest) -> Result<Outcome, Refusal> {
    let (Some(source_at), Some(target_at)) = (
        slot(Container::Bag, request.source),
        slot(Container::Bag, request.target),
    ) else {
        return Err(Refusal::Silent("a bag slot outside the bags"));
    };
    let notice = request.notice(source_at, target_at);
    if source_at == target_at {
        return Ok(Outcome::Unchanged(notice));
    }
    let inventory = &player.inventory;
    let place = |from, to| TxnAction::Place { from, to };
    let action = match (inventory.get(source_at), inventory.get(target_at)) {
        (None, None) => return Ok(Outcome::Unchanged(notice)),
        (None, Some(_)) => place(target_at, source_at),
        (Some(_), _) => place(source_at, target_at),
    };
    Ok(Outcome::Txn(action, notice))
}

/// Operation 1: the whole stack of a bag slot into an empty inventory slot, or onto the stack of
/// its kind there.
pub(super) fn bag_to_inventory(
    player: &Player,
    request: &BagRequest,
    items: &ItemTable,
    limits: &TxnLimits,
) -> Result<Outcome, Refusal> {
    if request.amount < 1 {
        return Err(Refusal::Silent("an amount below 1"));
    }
    let (Some(source_at), Some(target_at)) = (
        slot(Container::Bag, request.source),
        slot(Container::Inventory, request.target),
    ) else {
        return Err(Refusal::Malformed(facts::UDP_BAG_TEXT_INDEX_NOT_CORRECT));
    };
    let inventory = &player.inventory;
    let held = *inventory
        .get(source_at)
        .ok_or(Refusal::Silent("an empty bag slot"))?;
    let def = def_of(items, &held)?;
    whole_stack(request.amount, &held)?;
    let too_heavy = Refusal::Text(facts::UDP_BAG_TEXT_TOO_HEAVY);
    let added = weight_of(def, held.amount).ok_or(too_heavy)?;
    let carried = inventory.total_weight(items).map_err(|_| too_heavy)?;
    let after = carried
        .checked_add(inventory.reserve().weight_in)
        .and_then(|held| held.checked_add(added));
    if after.is_none_or(|after| after > limits.max_weight) {
        return Err(too_heavy);
    }
    if !has_room(player, &held, held.amount, def) {
        return Err(too_heavy);
    }
    let action = match inventory.get(target_at) {
        Some(there) => onto_filled(def, (source_at, &held), (target_at, there), false),
        None if def.is_stack() && holds_stack_of(player, held.item) => {
            Err(Refusal::Text(facts::UDP_BAG_TEXT_SLOT_ERROR))
        }
        None => Ok(TxnAction::Place {
            from: source_at,
            to: target_at,
        }),
    }?;
    Ok(Outcome::Txn(action, request.notice(source_at, target_at)))
}

/// Operation 2: the whole stack of an inventory slot into an empty slot of the tab, or onto the
/// stack of its kind there.
pub(super) fn inventory_to_bag(
    player: &Player,
    request: &BagRequest,
    items: &ItemTable,
    now: Timestamp,
) -> Result<Outcome, Refusal> {
    if !tab_open(player, request.tab, now) {
        return Err(Refusal::Silent("the tab's bag is not worn or expired"));
    }
    if request.amount < 1 {
        return Err(Refusal::Silent("an amount below 1"));
    }
    let (Some(target_at), Some(source_at)) = (
        slot(Container::Bag, request.target),
        slot(Container::Inventory, request.source),
    ) else {
        return Err(Refusal::Malformed(facts::UDP_BAG_TEXT_INDEX_NOT_CORRECT));
    };
    let first = request.tab.saturating_mul(TAB_SLOTS);
    let window = first..first.saturating_add(TAB_SLOTS);
    if !window.contains(&request.target) {
        return Err(Refusal::Silent("a target slot outside the tab"));
    }
    let inventory = &player.inventory;
    let held = *inventory
        .get(source_at)
        .ok_or(Refusal::Silent("an empty inventory slot"))?;
    if inventory.is_locked(source_at) {
        return Err(Refusal::Silent("a slot locked by a pending exchange"));
    }
    let def = def_of(items, &held)?;
    if bag_of(request.tab) == Some(MATERIAL_BAG) && !def.is_stack() {
        return Err(Refusal::Text(facts::UDP_BAG_TEXT_STACKABLE_ONLY));
    }
    whole_stack(request.amount, &held)?;
    let action = match inventory.get(target_at) {
        Some(there) => onto_filled(def, (source_at, &held), (target_at, there), true),
        None if def.is_stack()
            && window
                .clone()
                .filter_map(|index| slot(Container::Bag, index))
                .any(|at| {
                    inventory
                        .get(at)
                        .is_some_and(|there| there.item == held.item)
                }) =>
        {
            Err(Refusal::Text(facts::UDP_BAG_TEXT_SLOT_ERROR))
        }
        None => Ok(TxnAction::Place {
            from: source_at,
            to: target_at,
        }),
    }?;
    Ok(Outcome::Txn(action, request.notice(source_at, target_at)))
}
