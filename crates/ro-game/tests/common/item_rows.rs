//! Item rows and worn instances shared by the equipment tests (`equipment`, `recalc`,
//! `equipment_golden`; Phase 3 Task 22).

#![allow(dead_code, clippy::unwrap_used)]

use ro_content::{Item, ItemDef};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_util::{ItemId, ItemSerial};

/// A `content.item` row without any bonus: kind 0, slot code 0, no requirement, duration 10 000.
pub fn plain_item(id: i32) -> Item {
    Item {
        item_id: ItemId(id),
        extension_number: 0,
        name: format!("item {id}"),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 10_000,
        countable: 0,
    }
}

/// An item row: [`plain_item`] changed by `edit`.
pub fn def(id: i32, edit: impl FnOnce(&mut ItemDef)) -> ItemDef {
    let mut d = ItemDef::from_item(plain_item(id));
    edit(&mut d);
    d
}

/// A club of `Kind` 42 (both captured clubs, `fad` §1.9).
pub fn club(id: i32, damage: i32, max_hp: i32, max_mp: i32) -> ItemDef {
    def(id, |d| {
        d.item.kind = 42;
        d.item.slot = 1;
        d.damage = damage;
        d.item.maximum_health_bonus = max_hp;
        d.item.maximum_mana_bonus = max_mp;
    })
}

/// A piece of armour of the slot code `slot_code` with `ac` defence.
pub fn armour(id: i32, slot_code: i32, ac: i32) -> ItemDef {
    def(id, |d| {
        d.item.slot = slot_code;
        d.item.defense = ac;
    })
}

/// One plain instance of `def` with `duration` left.
pub fn instance(serial: i64, def: &ItemDef, duration: i32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), def.item.item_id, 1, duration)
}

/// The equipment slot `index`.
pub fn equip_at(index: u16) -> SlotRef {
    SlotRef::new(Container::Equipment, index).unwrap()
}
