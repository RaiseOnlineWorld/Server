//! The equipment records the player writes about itself (R-PROTO-6; plan Phase 3 Task 22): s2c
//! 0x29/0x01 `equip_item_result`, 0x29/0x03 `unequip_item_result`, 0x34/0x00
//! `item_durability_update_self` and 0x34/0x01 `item_durability_update_actor`. Every record is a
//! projection of the canonical items ([`Player::inventory`]).
//!
//! The empty inventory record of 0x29/0x01 (the slot an equipped item left) carries its slot
//! number, as the official answers do (official session 2026-12-12, frames 16722 and 17028; D4-D
//! frame 5609: `ItemNum` 0, `SlotNumber` the inventory index); the 0x30/0x01 empty record carries
//! −1 instead ([`crate::item::wire`]).

use ro_protocol::enums::{EquipmentType, ItemFlag};
use ro_protocol::tcp;

use super::rules::equipment_slot;
use crate::item::{Container, SlotRef};
use crate::player::{ItemSlot, Player, PlayerError};

/// `slot_type` of an inventory slot in 0x34 (`InventoryArray`, catalog `0x34/0x00`).
const SLOT_TYPE_INVENTORY: u8 = 1;
/// `slot_type` of an equipment slot in 0x34 (`EquipmentArray`).
const SLOT_TYPE_EQUIPMENT: u8 = 2;

/// One `RuinSlotDetails` of a 0x29 record (each record has its own generated types).
macro_rules! rune {
    ($rty:ident, $slot:expr, $i:expr) => {{
        let rune = &$slot.runes[$i];
        tcp::$rty {
            is_slot_empty: rune.is_empty,
            is_slot_open: rune.is_open,
            slot_type: rune.kind,
            slot_type_alignment_byte: $slot.fill.after_rune_kind[$i],
            slot_value: rune.value,
            limited_slot: rune.limited,
            ruin_flag: rune.flag,
            ruin_flag_alignment_bytes: u16::from_le_bytes($slot.fill.after_rune_flag[$i]),
            ruin_expiration_time: rune.expiration_time,
        }
    }};
}

/// One `InventorySlotInfo` of a 0x29 record.
macro_rules! slot_info {
    ($fn_name:ident, $ty:ident, $r1:ident, $r2:ident, $r3:ident, $r4:ident) => {
        fn $fn_name(slot: &ItemSlot) -> Result<tcp::$ty, PlayerError> {
            Ok(tcp::$ty {
                item_num: slot.item_num,
                amount: slot.amount,
                slot_number: slot.slot_number,
                duration: slot.duration,
                remaining_rental_time: slot.remaining_rental_time,
                expiration_time: slot.expiration_time,
                ruin_slot1: rune!($r1, slot, 0),
                ruin_slot2: rune!($r2, slot, 1),
                ruin_slot3: rune!($r3, slot, 2),
                ruin_slot4: rune!($r4, slot, 3),
                serial_num: slot.serial,
                item_flag: ItemFlag::try_from(slot.flag)
                    .map_err(|_| PlayerError::OutOfRange("item_flag"))?,
                struct_tail_alignment: slot.fill.tail,
            })
        }
    };
}

slot_info!(
    left_record,
    EquipItemResultInventorySlotItem,
    EquipItemResultInventorySlotItemRuinSlot1,
    EquipItemResultInventorySlotItemRuinSlot2,
    EquipItemResultInventorySlotItemRuinSlot3,
    EquipItemResultInventorySlotItemRuinSlot4
);
slot_info!(
    equipped_record,
    EquipItemResultEquippedItem,
    EquipItemResultEquippedItemRuinSlot1,
    EquipItemResultEquippedItemRuinSlot2,
    EquipItemResultEquippedItemRuinSlot3,
    EquipItemResultEquippedItemRuinSlot4
);
slot_info!(
    returned_record,
    UnequipItemResultReturnedItem,
    UnequipItemResultReturnedItemRuinSlot1,
    UnequipItemResultReturnedItemRuinSlot2,
    UnequipItemResultReturnedItemRuinSlot3,
    UnequipItemResultReturnedItemRuinSlot4
);

/// The 0x34 `slot_index` and `slot_type` of a slot; an error for a bag or bank slot
/// (the client has no 0x34 form for one).
fn durability_slot(at: SlotRef) -> Result<(u8, u8), PlayerError> {
    let slot_type = match at.container() {
        Container::Inventory => SLOT_TYPE_INVENTORY,
        Container::Equipment => SLOT_TYPE_EQUIPMENT,
        Container::Bag | Container::Bank => return Err(PlayerError::OutOfRange("slot_type")),
    };
    let index = u8::try_from(at.index()).map_err(|_| PlayerError::OutOfRange("slot_index"))?;
    Ok((index, slot_type))
}

impl Player {
    /// The record of the slot `at` of a 0x29 answer: its item, or the empty record that carries the
    /// slot's own number (module documentation).
    fn equipment_answer_record(&self, at: SlotRef) -> Result<ItemSlot, PlayerError> {
        match self.inventory.get(at) {
            Some(_) => self.slot_record(at),
            None => Ok(ItemSlot {
                slot_number: i32::from(at.index()),
                ..ItemSlot::default()
            }),
        }
    }

    /// s2c 0x29/0x01 `equip_item_result`: the inventory slot `inventory` as it is now (empty, or
    /// the item a swap brought there) and the equipment slot `slot`; the client writes the first
    /// (`skip_inventory_write` false, as every captured answer).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn equip_result(
        &self,
        inventory: SlotRef,
        slot: EquipmentType,
    ) -> Result<tcp::EquipItemResult, PlayerError> {
        let worn = equipment_slot(slot).ok_or(PlayerError::OutOfRange("equip_slot"))?;
        Ok(tcp::EquipItemResult {
            skip_inventory_write: false,
            inventory_slot_item: left_record(&self.equipment_answer_record(inventory)?)?,
            equipped_item: equipped_record(&self.equipment_answer_record(worn)?)?,
        })
    }

    /// s2c 0x29/0x01 for an equipment slot whose item ceased to exist (its time passed): the slot as
    /// it is now, with no inventory slot to write (`skip_inventory_write`).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn worn_item_gone(&self, slot: EquipmentType) -> Result<tcp::EquipItemResult, PlayerError> {
        let worn = equipment_slot(slot).ok_or(PlayerError::OutOfRange("equip_slot"))?;
        Ok(tcp::EquipItemResult {
            skip_inventory_write: true,
            inventory_slot_item: left_record(&ItemSlot::default())?,
            equipped_item: equipped_record(&self.equipment_answer_record(worn)?)?,
        })
    }

    /// s2c 0x29/0x03 `unequip_item_result`: the inventory slot `inventory` the item went to.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn unequip_result(
        &self,
        inventory: SlotRef,
    ) -> Result<tcp::UnequipItemResult, PlayerError> {
        Ok(tcp::UnequipItemResult {
            returned_item: returned_record(&self.equipment_answer_record(inventory)?)?,
        })
    }

    /// s2c 0x34/0x00 `item_durability_update_self`: the duration the item of `at` has now (0 for
    /// an empty slot).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] for a bag slot.
    pub fn durability_update(
        &self,
        at: SlotRef,
    ) -> Result<tcp::ItemDurabilityUpdateSelf, PlayerError> {
        let (slot_index, slot_type) = durability_slot(at)?;
        Ok(tcp::ItemDurabilityUpdateSelf {
            slot_index,
            durability: self.inventory.get(at).map_or(0, |item| item.duration),
            slot_type,
        })
    }

    /// s2c 0x34/0x01 `item_durability_update_actor`: the observers' form of
    /// [`Self::durability_update`], naming the player's actor. Not sent on a wear: no official
    /// stream holds it, although another player's landed arrows (79 in the official session
    /// 2026-12-12, S1 and S4) wore its bow in view (`docs/phase-3/guessed-values.md`).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] for a bag slot.
    pub fn durability_update_actor(
        &self,
        at: SlotRef,
    ) -> Result<tcp::ItemDurabilityUpdateActor, PlayerError> {
        let own = self.durability_update(at)?;
        Ok(tcp::ItemDurabilityUpdateActor {
            actor_id: self.actor_id.get(),
            slot_index: own.slot_index,
            durability: own.durability,
            slot_type: own.slot_type,
        })
    }
}
