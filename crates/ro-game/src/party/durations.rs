//! A member's worn durations on the other members' frames (plan Phase 6 Task 7; built by Phase 9, K383): the
//! client's `MMO_Native_Player.UpdatePartyEquipDuration(PlayerID, EquipmentSlot, ItemNum, Duration)`, reached
//! by s2c 0x08/0x05 (one slot) and 0x08/0x06 (both weapons; catalog `tcp/opcodes/other.toml`).
//!
//! **When** (`guessed`: neither record was ever captured): a member whose worn armour or weapon changes its
//! item or its duration tells the other members, at most once per [`INTERVAL`] (the plan's "on a change, at
//! most once per second per member"). The slots are the ones that wear (`fsd` §8.2): the five armour slots
//! go one record each as 0x08/0x05, a change of either weapon goes as one 0x08/0x06 with both. An armour
//! slot that became empty is not told (`guessed`); an empty weapon slot is 0 and 0 in 0x08/0x06.

use std::time::Duration;

use ro_protocol::TcpMessage;
use ro_protocol::enums::EquipmentType;
use ro_protocol::tcp::{PartyMemberEquipDuration, PartyMemberWeaponDurations};

use crate::item::{Container, Inventory, SlotRef};

/// The least time between two reports of one member's durations (`guessed`, plan Phase 6 Task 7).
pub const INTERVAL: Duration = Duration::from_secs(1);

/// The worn armour slots that wear (`fsd` §8.2, `WEAR_SLOTS` without the weapons and the tools).
pub const ARMOUR_SLOTS: [EquipmentType; 5] = [
    EquipmentType::Head,
    EquipmentType::Torso,
    EquipmentType::Legs,
    EquipmentType::Hands,
    EquipmentType::Feet,
];

/// What one worn slot holds: the item's number and its duration; 0 and 0 when it is empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Worn {
    /// The item's number (`ITEM.Num`), 0 for none.
    pub item: u32,
    /// What is left of its duration, 0 for none.
    pub duration: u32,
}

impl Worn {
    fn of(inventory: &Inventory, slot: EquipmentType) -> Self {
        SlotRef::new(Container::Equipment, u16::from(u8::from(slot)))
            .and_then(|at| inventory.get(at))
            .map_or_else(Self::default, |item| Self {
                item: u32::try_from(item.item.0).unwrap_or(0),
                duration: u32::try_from(item.duration).unwrap_or(0),
            })
    }

    const fn is_empty(self) -> bool {
        self.item == 0
    }
}

/// The durations a member's frame shows: the armour of [`ARMOUR_SLOTS`] and the two weapons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WornDurations {
    armour: [Worn; ARMOUR_SLOTS.len()],
    right: Worn,
    left: Worn,
}

impl WornDurations {
    /// What `inventory` wears now.
    pub fn of(inventory: &Inventory) -> Self {
        Self {
            armour: ARMOUR_SLOTS.map(|slot| Worn::of(inventory, slot)),
            right: Worn::of(inventory, EquipmentType::WeaponRight),
            left: Worn::of(inventory, EquipmentType::WeaponLeft),
        }
    }

    /// The records that turn the frame of the member `player_id` showing `self` into one showing `new`
    /// (module documentation): one 0x08/0x05 per changed armour slot that holds an item, then one 0x08/0x06
    /// when either weapon changed.
    pub fn changes(&self, new: &Self, player_id: i32) -> Vec<TcpMessage> {
        let character_id = u32::try_from(player_id).unwrap_or(0);
        let mut out = Vec::new();
        for ((slot, old), now) in ARMOUR_SLOTS.iter().zip(&self.armour).zip(&new.armour) {
            if old != now && !now.is_empty() {
                out.push(TcpMessage::PartyMemberEquipDuration(
                    PartyMemberEquipDuration {
                        character_id,
                        equipment_slot: *slot,
                        item_num: now.item,
                        duration: now.duration,
                    },
                ));
            }
        }
        if (self.right, self.left) != (new.right, new.left) {
            out.push(TcpMessage::PartyMemberWeaponDurations(
                PartyMemberWeaponDurations {
                    character_id,
                    weapon_right_duration: new.right.duration,
                    weapon_right_item_num: new.right.item,
                    weapon_left_duration: new.left.duration,
                    weapon_left_item_num: new.left.item,
                },
            ));
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;
    use crate::item::ItemInstance;
    use ro_util::{ItemId, ItemSerial};

    /// The wire id of the member (test value).
    const MEMBER: i32 = 5001;
    const HELMET: ItemId = ItemId(800_450_000);
    const SWORD: ItemId = ItemId(110_110_001);

    fn wear(
        inventory: &mut Inventory,
        slot: EquipmentType,
        serial: i64,
        item: ItemId,
        duration: i32,
    ) {
        let at = SlotRef::new(Container::Equipment, u16::from(u8::from(slot))).unwrap();
        inventory
            .place(
                at,
                ItemInstance::plain(ItemSerial(serial), item, 1, duration),
                false,
            )
            .unwrap();
    }

    fn records(old: &Inventory, new: &Inventory) -> Vec<TcpMessage> {
        WornDurations::of(old).changes(&WornDurations::of(new), MEMBER)
    }

    #[test]
    fn nothing_changed_sends_nothing() {
        let mut inventory = Inventory::new();
        wear(&mut inventory, EquipmentType::Head, 1, HELMET, 900);
        assert_eq!(records(&inventory, &inventory), []);
    }

    #[test]
    fn a_worn_helmet_goes_as_one_equip_duration_record() {
        let mut old = Inventory::new();
        wear(&mut old, EquipmentType::Head, 1, HELMET, 900);
        let mut new = Inventory::new();
        wear(&mut new, EquipmentType::Head, 1, HELMET, 897);
        assert_eq!(
            records(&old, &new),
            [TcpMessage::PartyMemberEquipDuration(
                PartyMemberEquipDuration {
                    character_id: 5001,
                    equipment_slot: EquipmentType::Head,
                    item_num: 800_450_000,
                    duration: 897,
                }
            )]
        );
    }

    #[test]
    fn a_worn_weapon_goes_with_the_other_hand_in_one_record() {
        let mut old = Inventory::new();
        wear(&mut old, EquipmentType::WeaponRight, 2, SWORD, 500);
        let mut new = Inventory::new();
        wear(&mut new, EquipmentType::WeaponRight, 2, SWORD, 499);
        assert_eq!(
            records(&old, &new),
            [TcpMessage::PartyMemberWeaponDurations(
                PartyMemberWeaponDurations {
                    character_id: 5001,
                    weapon_right_duration: 499,
                    weapon_right_item_num: 110_110_001,
                    weapon_left_duration: 0,
                    weapon_left_item_num: 0,
                }
            )]
        );
    }

    #[test]
    fn an_emptied_armour_slot_is_not_told() {
        let mut old = Inventory::new();
        wear(&mut old, EquipmentType::Feet, 3, HELMET, 10);
        assert_eq!(records(&old, &Inventory::new()), []);
    }
}
