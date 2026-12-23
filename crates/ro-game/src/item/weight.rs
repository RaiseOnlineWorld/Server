//! The carried weight (K99: the 0x12 weight follows every inventory change).
//!
//! Every carried item weighs its `content.item.weight`; a stack weighs `weight x amount`. The stack
//! rule and the containers are read (Phase 4 Task 7; they were `guessed`, register row
//! `item_weight` of Phase 1 Task 29): the official weight sum `0x1457BE220`, which
//! `ServerBagProcess_Impl` (`0x1457B52A0`) runs after a move between a bag and the inventory, adds
//! every `InventoryArray` item and every `EquipmentArray` item but the worn bags (slots 19, 20, 23
//! and 36, mask `0x1000980000`), a countable item as `weight x amount`, and sends s2c 0x12. **The
//! bags' contents (`BagsArray`) and the worn bags do not count** (`docs/phase-4/re-bags.md`).
//! Checked arithmetic throughout (R-RUST-3): a sum that does not fit is an error, never a wrapped
//! weight.

use ro_content::{ItemDef, ItemTable};

use ro_protocol::enums::EquipmentType;

use super::{Container, Inventory, ItemError, SlotRef};

/// The equipment slots of the worn bags, by the tab each opens (0..3): they hold no carried weight
/// (module documentation).
pub const BAG_SLOTS: [EquipmentType; 4] = [
    EquipmentType::CospBag1,
    EquipmentType::CospBag2,
    EquipmentType::CospBag3,
    EquipmentType::CospBag4,
];

/// Whether an item in `at` counts as carried weight: an inventory slot, or an equipment slot that
/// is no worn bag's.
pub fn is_carried(at: SlotRef) -> bool {
    match at.container() {
        Container::Inventory => true,
        Container::Equipment => !BAG_SLOTS
            .iter()
            .any(|slot| u16::from(u8::from(*slot)) == at.index()),
        // The bank is the account's, not carried (`0x1457BE220` never reads `BankaArray`).
        Container::Bag | Container::Bank => false,
    }
}

/// The weight of `amount` pieces of the item `def`: `weight x amount` for a stack, `weight` for a
/// single item. `None` when it does not fit `u32` or the stored weight is negative.
pub fn weight_of(def: &ItemDef, amount: u32) -> Option<u32> {
    let piece = u32::try_from(def.item.weight).ok()?;
    if def.is_stack() {
        piece.checked_mul(amount)
    } else {
        Some(piece)
    }
}

impl Inventory {
    /// The weight of everything the character carries: the inventory and the equipment, not the
    /// bags' contents, the worn bags nor the bank ([`is_carried`], module documentation).
    ///
    /// # Errors
    /// [`ItemError::UnknownItem`] when the content lacks a carried item,
    /// [`ItemError::WeightOverflow`] when the sum does not fit.
    pub fn total_weight(&self, items: &ItemTable) -> Result<u32, ItemError> {
        // The containers that can hold carried items; the bags' and the bank's slots are many.
        [Container::Inventory, Container::Equipment]
            .into_iter()
            .flat_map(|container| self.entries(container))
            .filter(|entry| is_carried(entry.at))
            .try_fold(0u32, |sum, entry| {
                let def = items
                    .get(entry.item.item)
                    .ok_or(ItemError::UnknownItem(entry.item.item.0))?;
                weight_of(def, entry.item.amount)
                    .and_then(|weight| sum.checked_add(weight))
                    .ok_or(ItemError::WeightOverflow)
            })
    }
}
