//! What the bag operations check: the slots, the amount, the room, and what may go onto what.

use jiff::Timestamp;
use ro_content::{ItemDef, ItemTable};
use ro_protocol::enums::{EquipmentType, ItemFlag};
use ro_protocol::facts;
use ro_util::ItemId;

use super::Refusal;
use crate::item::weight::BAG_SLOTS;
use crate::item::{Container, ItemInstance, SlotRef, TxnAction, stack};
use crate::player::Player;

/// The equipment slot whose bag opens `tab` (`ServerBagProcess_Impl` operation 2:
/// `EquipmentArray[19, 20, 23, 36]`).
pub(super) fn bag_of(tab: i32) -> Option<EquipmentType> {
    usize::try_from(tab)
        .ok()
        .and_then(|tab| BAG_SLOTS.get(tab))
        .copied()
}

/// The slot `index` of `container`; `None` outside it.
pub(in crate::item) fn slot(container: Container, index: i32) -> Option<SlotRef> {
    u16::try_from(index)
        .ok()
        .and_then(|index| SlotRef::new(container, index))
}

/// The content row of a held item (`FUN_145739BA0`): `item_not_found` without one.
pub(super) fn def_of<'a>(
    items: &'a ItemTable,
    item: &ItemInstance,
) -> Result<&'a ItemDef, Refusal> {
    items
        .get(item.item)
        .ok_or(Refusal::Text(facts::UDP_BAG_TEXT_ITEM_NOT_FOUND))
}

/// `Amount` against the source stack: above it is the official refusal, below it a split (the
/// user's rule, module documentation).
pub(super) fn whole_stack(amount: i32, held: &ItemInstance) -> Result<(), Refusal> {
    if u32::try_from(amount).is_ok_and(|amount| amount == held.amount) {
        Ok(())
    } else {
        Err(Refusal::Text(facts::UDP_BAG_TEXT_AMOUNT_NOT_EQUAL))
    }
}

/// Operations 1 and 2 onto the filled slot `to`: the merge, or why not. Another item is
/// `item_not_equal`, as is a stack that differs in anything but its pieces; a single item of the
/// kind is `only_empty_slot` (`strict`, operation 2: with another flag or expiry it is another
/// item); a sum past the stack maximum is `max_amount` and moves nothing.
pub(super) fn onto_filled(
    def: &ItemDef,
    from: (SlotRef, &ItemInstance),
    to: (SlotRef, &ItemInstance),
    strict: bool,
) -> Result<TxnAction, Refusal> {
    let (held, there) = (from.1, to.1);
    let differs = held.item != there.item
        || (def.is_stack() && !held.stacks_with(there))
        || (strict && (held.flag != there.flag || held.expires_at != there.expires_at));
    if differs {
        return Err(Refusal::Text(facts::UDP_BAG_TEXT_ITEM_NOT_EQUAL));
    }
    if !def.is_stack() {
        return Err(Refusal::Text(facts::UDP_BAG_TEXT_ONLY_EMPTY_SLOT));
    }
    def.stack_limit()
        .and_then(|max| stack::add(there.amount, held.amount, max))
        .map(|_| TxnAction::Merge {
            from: from.0,
            to: to.0,
        })
        .ok_or(Refusal::Text(facts::UDP_BAG_TEXT_MAX_AMOUNT))
}

/// `FUN_145785750` (the inventory slot `count` pieces of `held`'s kind would take): a single item needs a
/// free slot; a stack takes the first slot of its kind (flag 0) with room for the pieces or else a
/// free slot, and none when a slot of its kind would pass the stack maximum first.
pub(in crate::item) fn has_room(
    player: &Player,
    held: &ItemInstance,
    count: u32,
    def: &ItemDef,
) -> bool {
    let inventory = &player.inventory;
    let Some(max) = def.stack_limit() else {
        return inventory.first_free(Container::Inventory).is_some();
    };
    let mut free = false;
    for index in 0..Container::Inventory.slot_count() {
        let Some(at) = SlotRef::new(Container::Inventory, index) else {
            continue;
        };
        match inventory.get(at) {
            Some(there) if there.item == held.item => {
                let fits = there
                    .amount
                    .checked_add(count)
                    .is_some_and(|sum| sum <= max);
                if !fits {
                    return false;
                }
                if there.flag == ItemFlag::ItemFlagNone {
                    return true;
                }
            }
            Some(_) => {}
            None => free = free || !inventory.is_locked(at),
        }
    }
    free
}

/// `0x14577C8B0(item, 1)`: the inventory holds a stack of `item` (not flagged as a duplicate).
pub(super) fn holds_stack_of(player: &Player, item: ItemId) -> bool {
    player
        .inventory
        .iter(Container::Inventory)
        .any(|(_, there)| there.item == item && there.flag != ItemFlag::ItemFlagDuplicate)
}

/// Whether the bag of `tab` is worn and not expired at `now` (`EquipmentArray[slot].ItemNum >= 1`
/// and `ExpirationTime > now`: a bag without an expiry counts as expired, as its 0 does
/// officially).
pub fn tab_open(player: &Player, tab: i32, now: Timestamp) -> bool {
    bag_of(tab)
        .and_then(crate::equipment::equipment_slot)
        .and_then(|at| player.inventory.get(at))
        .and_then(|bag| bag.expires_at)
        .is_some_and(|end| end > now)
}
