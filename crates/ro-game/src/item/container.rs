//! The containers of a character and the address of one slot (`docs/data/tables/inventory_slot.md`
//! sections 3 and 4).
//!
//! A [`SlotRef`] exists only for a slot the client has: it is built by [`SlotRef::new`], which
//! checks the index against the container's size, so no code behind it repeats the range check.
//! The bank is the one container that belongs to the account, not to the character (K57, K132 Q2): the
//! character in the game holds it beside its own containers ([`Container::is_account`]), and the
//! repository writes its slots under the account. Only one character of an account is in the game at a
//! time, so it has one holder in memory ([`super::bank`]).

use ro_protocol::enums::ELogTimingProcessSourceType;

/// Slots of the inventory (`InventoryArray`, client function 0x1457A6F50; the
/// `inventory_slot_slot_number_check` of `game.inventory_slot`, K58).
const INVENTORY_SLOTS: u16 = 32;
/// Slots of the equipment (`EquipmentArray`; the slot number is the `EquipmentType` value).
const EQUIPMENT_SLOTS: u16 = 40;
/// Slots of the bags (`BagsArray`: one array for all worn bags).
const BAG_SLOTS: u16 = 100;

/// Slots of the bank (`BankaArray`: five pages of 32).
const BANK_SLOTS: u16 = 160;

/// A container that holds items: the character's three and the bank of its account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Container {
    /// The inventory.
    Inventory,
    /// The worn equipment.
    Equipment,
    /// The bags.
    Bag,
    /// The bank of the account (Phase 4 Task 8).
    Bank,
}

impl Container {
    /// Every container, in the order of their numbers.
    pub const ALL: [Self; 4] = [Self::Inventory, Self::Equipment, Self::Bag, Self::Bank];

    /// Number of slots of the container: 32, 40, 100 and 160.
    pub const fn slot_count(self) -> u16 {
        match self {
            Self::Inventory => INVENTORY_SLOTS,
            Self::Equipment => EQUIPMENT_SLOTS,
            Self::Bag => BAG_SLOTS,
            Self::Bank => BANK_SLOTS,
        }
    }

    /// The container's number in `game.inventory_slot.container` and on the wire
    /// (`ELogTimingProcessSourceType`: Inventory 2, Equipment 3, Bag 4, Bank 5).
    pub const fn source_type(self) -> ELogTimingProcessSourceType {
        match self {
            Self::Inventory => ELogTimingProcessSourceType::Inventory,
            Self::Equipment => ELogTimingProcessSourceType::Equipment,
            Self::Bag => ELogTimingProcessSourceType::Bag,
            Self::Bank => ELogTimingProcessSourceType::Bank,
        }
    }

    /// Whether the container belongs to the account, not to the character.
    pub const fn is_account(self) -> bool {
        matches!(self, Self::Bank)
    }

    /// The container of a stored `container` number; `None` for every other number (the animals are
    /// not an item container).
    pub fn from_source_type(source: ELogTimingProcessSourceType) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.source_type() == source)
    }
}

/// One slot of the containers a character holds. The index is always inside the container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SlotRef {
    container: Container,
    index: u16,
}

impl SlotRef {
    /// The slot `index` of `container`; `None` when the container has no such slot.
    pub const fn new(container: Container, index: u16) -> Option<Self> {
        if index < container.slot_count() {
            Some(Self { container, index })
        } else {
            None
        }
    }

    /// The container.
    pub const fn container(self) -> Container {
        self.container
    }

    /// The index inside the container, from 0.
    pub const fn index(self) -> u16 {
        self.index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_counts_equal_the_database_check_of_the_containers() {
        for container in Container::ALL {
            let number = i16::from(u8::from(container.source_type()));
            let stored = ro_db::CHARACTER_CONTAINERS
                .iter()
                .chain([&ro_db::BANK_CONTAINER])
                .find(|(c, _)| *c == number)
                .map(|(_, size)| *size);
            assert_eq!(
                stored,
                Some(i32::from(container.slot_count())),
                "{container:?}"
            );
        }
        assert_eq!(
            Container::ALL.map(Container::slot_count),
            [32, 40, 100, 160],
            "inventory_slot.md section 4"
        );
    }

    #[test]
    fn a_slot_outside_its_container_cannot_be_built() {
        assert!(SlotRef::new(Container::Inventory, 31).is_some());
        assert!(SlotRef::new(Container::Inventory, 32).is_none());
        assert!(SlotRef::new(Container::Equipment, 39).is_some());
        assert!(SlotRef::new(Container::Equipment, 40).is_none());
        assert!(SlotRef::new(Container::Bag, 99).is_some());
        assert!(SlotRef::new(Container::Bag, 100).is_none());
        assert!(SlotRef::new(Container::Bag, u16::MAX).is_none());
        assert!(SlotRef::new(Container::Bank, 159).is_some());
        assert!(SlotRef::new(Container::Bank, 160).is_none());
    }

    #[test]
    fn only_the_item_containers_map_back() {
        assert_eq!(
            Container::from_source_type(ELogTimingProcessSourceType::Bag),
            Some(Container::Bag)
        );
        assert_eq!(
            Container::from_source_type(ELogTimingProcessSourceType::Bank),
            Some(Container::Bank)
        );
        assert_eq!(
            Container::from_source_type(ELogTimingProcessSourceType::Animals),
            None
        );
        assert_eq!(
            Container::ALL.map(Container::is_account),
            [false, false, false, true]
        );
    }
}
