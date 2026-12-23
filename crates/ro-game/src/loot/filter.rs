//! The auto-loot filter on an item: a port of the client's `CheckLootOptions` (0x145677830), which the
//! server body of `TyLooatMagic` asks for every item of a box (Phase 4 Task 35).
//!
//! In its order: gold passes; an item an NPC takes at its full price passes; an item that sells for
//! less than the limit does not; a countable item passes when the filter takes countable items; an item
//! of a class the filter does not list does not; then its group decides, and an empty list of groups
//! takes every one. An item without a row does not pass.

use ro_content::{Content, ItemDef};
use ro_protocol::enums::AutoLootItemGroup;
use ro_util::ItemId;

use super::GOLD_ITEM;
use crate::options::AutoLootFilter;
use crate::player::Player;
use crate::shop::price;

/// `ItemExt` of the mount and wing table: its items are miscellaneous whatever their kind is.
const MISC_EXTENSION: i32 = 22;
/// `Countable` of a stackable item.
const STACKABLE: i32 = 1;

/// Whether the filter of `player` takes `item` from a box.
pub fn takes(player: &Player, item: ItemId, content: &Content) -> bool {
    if item == GOLD_ITEM {
        return true;
    }
    let percent = player
        .premiums
        .modifiers(&content.premiums)
        .item_sell_percent();
    content
        .items
        .get(item)
        .is_some_and(|def| lets_through(player.auto_loot.filter(), def, percent))
}

fn lets_through(filter: &AutoLootFilter, def: &ItemDef, sell_percent: u16) -> bool {
    if def.sells_at_full_price {
        return true;
    }
    let minimum = filter.minimum_price();
    let is_cheap = || {
        price::sell_unit_of(def.buy_price.0, false, sell_percent).is_none_or(|sell| sell < minimum)
    };
    if minimum != 0 && is_cheap() {
        return false;
    }
    if def.item.countable == STACKABLE {
        return filter.takes_countable();
    }
    if def.gear.quality != 0 && !filter.takes_class(def.gear.quality) {
        return false;
    }
    let groups = filter.groups();
    groups.is_empty()
        || groups.iter().any(|group| {
            u8::try_from(*group)
                .ok()
                .and_then(|group| AutoLootItemGroup::try_from(group).ok())
                .is_some_and(|group| is_of(group, &def.item))
        })
}

/// Whether the kind is a weapon's (the tens of `Kind`: 1 to 5, 7, 8, 11, 14 and 18).
fn is_weapon(kind: i32) -> bool {
    matches!(kind / 10, 1..=5 | 7 | 8 | 11 | 14 | 18)
}

/// Whether the kind is a shield's (6x).
fn is_shield(kind: i32) -> bool {
    kind / 10 == 6
}

/// The kinds of the four classes' armor.
const WARRIOR_ARMOR: i32 = 210;
const ROGUE_ARMOR: i32 = 220;
const MAGE_ARMOR: i32 = 230;
const PRIEST_ARMOR: i32 = 240;

fn is_armor(kind: i32) -> bool {
    [WARRIOR_ARMOR, ROGUE_ARMOR, MAGE_ARMOR, PRIEST_ARMOR].contains(&kind)
}

fn is_jewelry(kind: i32) -> bool {
    (91..=94).contains(&kind)
}

/// Whether `item` belongs to `group`. The class numbers are the item's `Class` column (`ClassType`: 1
/// to 4 the base classes, 5 to 12 their two steps); the weapons of a warrior and of a priest include
/// those of no class (0), those of a rogue and of a mage do not.
fn is_of(group: AutoLootItemGroup, item: &ro_content::Item) -> bool {
    use AutoLootItemGroup as Group;
    let (kind, class) = (item.kind, item.class_code);
    let is_armed = is_weapon(kind) || is_shield(kind);
    match group {
        Group::Weapon => is_weapon(kind),
        Group::Armor => is_armor(kind),
        Group::Shield => is_shield(kind),
        Group::Jewelry => is_jewelry(kind),
        Group::WarriorArmor => kind == WARRIOR_ARMOR && matches!(class, 1 | 5 | 6),
        Group::WarriorWeapon => is_armed && matches!(class, 0 | 1 | 5 | 6),
        Group::RogueArmor => kind == ROGUE_ARMOR && matches!(class, 2 | 7 | 8),
        Group::RogueWeapon => is_armed && matches!(class, 2 | 7 | 8),
        Group::MageArmor => kind == MAGE_ARMOR && matches!(class, 3 | 9 | 10),
        Group::MageWeapon => is_armed && matches!(class, 3 | 9 | 10),
        Group::PriestArmor => kind == PRIEST_ARMOR && matches!(class, 4 | 11 | 12),
        Group::PriestWeapon => is_armed && matches!(class, 0 | 4 | 11 | 12),
        Group::Misc => {
            item.extension_number == MISC_EXTENSION
                || !(is_armed || is_armor(kind) || is_jewelry(kind))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::Item;
    use ro_protocol::structs::AutoLootSettings;
    use ro_util::Gold;

    fn def(kind: i32, class_code: i32, quality: i32) -> ItemDef {
        let mut def = ItemDef::from_item(Item {
            item_id: ItemId(1000),
            extension_number: 0,
            name: String::new(),
            kind,
            slot: 0,
            race_code: 0,
            class_code,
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
            duration: 0,
            countable: 0,
        });
        def.buy_price = Gold(500);
        def.gear.quality = quality;
        def
    }

    fn filter(groups: &[i32], classes: &[i32], countable: bool, price: i32) -> AutoLootFilter {
        AutoLootFilter::try_from(AutoLootSettings {
            item_kind_list: groups.to_vec(),
            item_class_list: classes.to_vec(),
            is_counteable_loot: countable,
            min_sell_price: price,
        })
        .unwrap()
    }

    /// The items of every group: (kind, class), then the groups that take it.
    #[test]
    fn each_item_belongs_to_the_groups_of_the_client() {
        for (kind, class, expected) in [
            (11, 2, vec![1, 8]),
            (22, 0, vec![1, 6, 12]),
            (52, 5, vec![1, 6]),
            (110, 9, vec![1, 10]),
            (180, 12, vec![1, 12]),
            (60, 0, vec![3, 6, 12]),
            (61, 11, vec![3, 12]),
            (210, 1, vec![2, 5]),
            (210, 2, vec![2]),
            (220, 7, vec![2, 7]),
            (230, 10, vec![2, 9]),
            (240, 4, vec![2, 11]),
            (91, 0, vec![4]),
            (94, 0, vec![4]),
            (95, 0, vec![13]),
            (252, 0, vec![13]),
        ] {
            let item = def(kind, class, 0);
            let took: Vec<i32> = (1..=13)
                .filter(|group| lets_through(&filter(&[*group], &[], true, 0), &item, 0))
                .collect();
            assert_eq!(took, expected, "kind {kind} class {class}");
            assert!(lets_through(&filter(&[], &[], true, 0), &item, 0));
        }
        let mut wings = def(11, 0, 0);
        wings.item.extension_number = MISC_EXTENSION;
        assert!(lets_through(&filter(&[13], &[], true, 0), &wings, 0));
    }

    #[test]
    fn price_countable_and_class_come_before_the_group() {
        // It sells for 100, with 20 percent more of a premium for 120.
        let sword = def(11, 0, 3);
        for (minimum, percent, passes) in [(100, 0, true), (101, 0, false), (120, 20, true)] {
            assert_eq!(
                lets_through(&filter(&[], &[3], true, minimum), &sword, percent),
                passes,
                "{minimum} {percent}"
            );
        }
        assert!(!lets_through(&filter(&[], &[2], true, 0), &sword, 0));
        let mut full = sword.clone();
        full.sells_at_full_price = true;
        assert!(lets_through(&filter(&[4], &[], false, 9_999), &full, 0));
        let mut potion = def(97, 0, 3);
        potion.item.countable = STACKABLE;
        assert!(lets_through(&filter(&[1], &[], true, 0), &potion, 0));
        assert!(!lets_through(&filter(&[], &[3], false, 0), &potion, 0));
    }
}
