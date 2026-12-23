//! The durability wear (`fsd` §8) and the repair price (`fpl` §6.4) against their specifications, and
//! the equip rules: the class, level and race refusals and an unmapped slot code.

use super::*;

// ================================================================================ durability

/// `trunc(sqrtss(f32(damage) × 0.05))` (`fsd` §8.1): 0..19 -> 0, 20..79 -> 1, 80..179 -> 2,
/// 180..319 -> 3, 320..499 -> 4, 2000 -> 10, 200000 -> 100; and the official session's examples
/// (§2: hits 544..596 -> 5, lethal 127/132/144 -> 2, 63 -> 1, 187 -> 3, 820 -> 6).
#[test]
fn wear_is_the_truncated_square_root_of_a_twentieth_of_the_damage() {
    for (damage, wear) in [
        (0, 0),
        (19, 0),
        (20, 1),
        (79, 1),
        (80, 2),
        (179, 2),
        (180, 3),
        (210, 3),
        (319, 3),
        (320, 4),
        (499, 4),
        (2000, 10),
        (200_000, 100),
        (544, 5),
        (596, 5),
        (127, 2),
        (132, 2),
        (144, 2),
        (63, 1),
        (187, 3),
        (820, 6),
    ] {
        assert_eq!(wear_amount(damage), wear, "damage {damage}");
    }
    assert_eq!(wear_amount(-50), 0, "no wear for a heal");
}

/// An item table and an inventory with `worn` = (slot, item, duration) in the equipment.
fn worn_inventory(worn: &[(u16, ItemDef, i32)]) -> (Content, Inventory) {
    let mut builder = common::content_builder(common::dorion());
    for (_, d, _) in worn {
        builder = builder.item_def(d.clone());
    }
    let content = builder.build().unwrap();
    let mut inventory = Inventory::new();
    for (i, (slot, d, duration)) in worn.iter().enumerate() {
        inventory
            .place(
                equip_at(*slot),
                instance(10 + i64::try_from(i).unwrap(), d, *duration),
                false,
            )
            .unwrap();
    }
    (content, inventory)
}

fn slots(changes: &[DurabilityChange]) -> Vec<(u16, i32)> {
    changes.iter().map(|c| (c.at.index(), c.to)).collect()
}

/// A dealt hit (type 1) wears slots 6 and 8, but not a shield (`fsd` §8.2).
#[test]
fn dealt_damage_wears_slots_6_and_8_but_not_a_shield() {
    let sword = def(30, |d| d.item.kind = 21);
    let dagger = def(31, |d| d.item.kind = 11);
    let shield = def(32, |d| d.item.kind = 60);
    let helmet = def(33, |_| {});
    let (content, inv) = worn_inventory(&[
        (6, sword.clone(), 500),
        (8, dagger, 500),
        (1, helmet.clone(), 500),
    ]);
    assert_eq!(
        slots(&wear(&inv, &content.items, WearKind::Dealt, 80)),
        [(6, 498), (8, 498)]
    );
    let (content, inv) = worn_inventory(&[(6, sword, 500), (8, shield, 500), (1, helmet, 500)]);
    assert_eq!(
        slots(&wear(&inv, &content.items, WearKind::Dealt, 80)),
        [(6, 498)]
    );
    // A wear of 0 changes nothing.
    assert!(wear(&inv, &content.items, WearKind::Dealt, 19).is_empty());
}

/// A taken hit (type 2) wears the armour slots 1, 4, 10, 12, 13 and a shield worn in 6 or 8, never
/// a weapon or a gathering tool; a slot reaching 0 stops there (`fsd` §8.2).
#[test]
fn taken_damage_wears_the_five_armour_slots_and_a_worn_shield() {
    let piece = def(40, |_| {});
    let sword = def(41, |d| d.item.kind = 21);
    let shield = def(42, |d| d.item.kind = 60);
    let (content, inv) = worn_inventory(&[
        (1, piece.clone(), 500),
        (4, def(43, |_| {}), 500),
        (10, def(44, |_| {}), 500),
        (12, def(45, |_| {}), 1),
        (13, def(46, |_| {}), 500),
        (6, sword, 500),
        (8, shield, 500),
        (24, def(47, |_| {}), 500),
        (3, def(48, |_| {}), 500),
    ]);
    let changes = wear(&inv, &content.items, WearKind::Taken, 80);
    assert_eq!(
        slots(&changes),
        [(8, 498), (1, 498), (4, 498), (10, 498), (12, 0), (13, 498)],
        "the table order 6, 8, 1, 4, 10, 12, 13"
    );
    let hands = changes.iter().find(|c| c.at.index() == 12).unwrap();
    assert!(hands.notify, "a slot worn to 0 from above 0 notifies");
}

/// A miss or a heal is no damaging HP change: nothing wears ([`equipment::wear_effect`] is not
/// called, and a damage of 0 or below wears nothing).
#[test]
fn a_miss_costs_no_durability() {
    let (content, inv) = worn_inventory(&[(6, def(50, |d| d.item.kind = 21), 500)]);
    assert!(wear(&inv, &content.items, WearKind::Dealt, 0).is_empty());
    assert!(wear(&inv, &content.items, WearKind::Dealt, -300).is_empty());
    let player = {
        let mut p = common::player(&common::warrior_row(), 1);
        p.inventory = inv;
        p
    };
    let limits = TxnLimits {
        gold_carry_cap: Gold(2_100_000_000),
        max_weight: 10_000,
        now: None,
    };
    let id = ro_game::unit::PlayerId::default();
    assert!(
        equipment::wear_effect(&player, id, &content.items, &limits, WearKind::Dealt, 0).is_none()
    );
    let effect =
        equipment::wear_effect(&player, id, &content.items, &limits, WearKind::Dealt, 20).unwrap();
    // K171 (1): a wear is applied in memory, never queued as an item transaction.
    assert!(matches!(effect, Effect::WearItems { .. }));
}

/// The restore types 3 (to the maximum) and 4 (by percent), always notified (`fsd` §8.2), held at the
/// maximum by the store callee `0x1457BCFA0`, which changes no costume, accessory or uses.
#[test]
fn restore_sets_the_maximum_or_adds_a_percent() {
    let piece = def(60, |d| d.item.duration = 8000);
    let (content, inv) = worn_inventory(&[(1, piece.clone(), 100), (6, piece, 7900)]);
    let full = restore(&inv, &content.items, Restore::Full);
    assert_eq!(slots(&full), [(6, 8000), (1, 8000)]);
    assert!(full.iter().all(|c| c.notify));
    let part = restore(&inv, &content.items, Restore::Percent(10));
    assert_eq!(slots(&part), [(6, 8000), (1, 900)], "held at the maximum");
    // A broken item comes back, one at its maximum changes nothing, nor do the kinds no repair touches.
    let (content, inv) = worn_inventory(&[
        (1, def(61, |d| d.item.duration = 8000), 0),
        (4, def(62, |d| d.item.duration = 8000), 8000),
        (10, def(63, |d| d.item.kind = 255), 5),
        (12, def(64, |d| d.item.kind = 252), 5),
        (13, def(65, |d| d.item.kind = 91), 5),
        (24, def(66, |d| d.item.duration = 100), 5),
        (3, def(67, |_| {}), 5),
    ]);
    for how in [Restore::Full, Restore::Percent(100)] {
        let changes = restore(&inv, &content.items, how);
        assert_eq!(slots(&changes), [(1, 8000), (24, 100)], "{how:?}");
    }
}

/// `GetNeedRepairGold` (`fpl` §6.4) in single precision: 0 when nothing is missing; `BuyPrice`
/// 38400 at 5000 of 10000 -> 1373 (the document's double-precision value; `f32::powf` gives the
/// same here).
#[test]
fn repair_price_matches_the_client_form() {
    assert_eq!(repair_price(Gold(38_400), 5000, 10_000), Gold(1373));
    assert_eq!(repair_price(Gold(38_400), 10_000, 10_000), Gold(0));
    // A cheap item missing little costs 0 (`trunc`), never below 0.
    assert_eq!(repair_price(Gold(2), 99, 100), Gold(0));
    // BuyPrice 880 (`Priest Leather Pants (+2)`) at 7922 of 8000: (161.57 + 0.087) x 78 / 8000 =
    // 1.58 -> 1; at 0 of 8000: 161.66 -> 161.
    assert_eq!(repair_price(Gold(880), 7922, 8000), Gold(1));
    assert_eq!(repair_price(Gold(880), 0, 8000), Gold(161));
}

// ================================================================================ the rules

/// The client's checks refuse a wrong class, level or race (the usable test `0x14579EDD0`, in its
/// order); the client is answered with nothing (R3-02: there is no equip result code).
// covers: tcp:0x29:send_equip_item
#[test]
fn wrong_class_level_or_race_is_refused_with_the_client_code() {
    let warrior = common::player(&common::warrior_row(), 1);
    let sword = def(70, |d| {
        d.item.slot = 1;
        d.item.kind = 21;
    });
    assert_eq!(
        equipment::check(&sword, &warrior, EquipmentType::WeaponRight),
        Ok(())
    );
    let class = def(71, |d| {
        d.item.slot = 1;
        d.item.class_code = 3;
    });
    assert_eq!(
        equipment::check(&class, &warrior, EquipmentType::WeaponRight),
        Err(EquipRefusal::Requirement(Requirement::Class))
    );
    let level = def(72, |d| {
        d.item.slot = 1;
        d.item.required_level = 2;
        d.item.class_code = 3;
    });
    assert_eq!(
        equipment::check(&level, &warrior, EquipmentType::WeaponRight),
        Err(EquipRefusal::Requirement(Requirement::Level)),
        "the level comes before the class"
    );
    let race = def(73, |d| {
        d.item.slot = 1;
        d.item.race_code = 10 + i32::from(u8::from(Race::OrcMageMale));
    });
    assert_eq!(
        equipment::check(&race, &warrior, EquipmentType::WeaponRight),
        Err(EquipRefusal::Requirement(Requirement::Race))
    );
    let own_race = def(74, |d| {
        d.item.slot = 1;
        d.item.race_code = 10 + i32::from(u8::from(Race::OrcWarriorMale));
    });
    assert_eq!(
        equipment::check(&own_race, &warrior, EquipmentType::WeaponRight),
        Ok(())
    );
    assert_eq!(
        equipment::check(&sword, &warrior, EquipmentType::Head),
        Err(EquipRefusal::WrongSlot(EquipmentType::Head))
    );
}

/// A slot code without a verified mapping is refused (D-3): code 17 is shared by the bags and the
/// consumables, the badges and bangles 121..=125 are observed as a group only, 15, 16, 120, 126 and
/// 127 are not observed worn. Codes 113..=119 are right-hand weapons (`ItemEquipmentType`, E2E-A
/// Q4) and the costume codes observed one to one go to their costume slots (`item.md` §4).
#[test]
fn unmapped_slot_code_is_refused_and_recorded() {
    let inv = Inventory::new();
    for code in [15, 16, 17, 120, 121, 122, 123, 124, 125, 126, 127] {
        let item = def(80, |d| d.item.slot = code);
        assert_eq!(
            equipment::resolve_slot(&item, EquipmentType::None, &inv),
            Err(EquipRefusal::UnmappedSlotCode(code)),
            "code {code}"
        );
    }
    // The decompiled switch (`0x145746060`): codes 0..=14.
    for (code, expected) in [
        (0, EquipmentType::WeaponRight),
        (1, EquipmentType::WeaponRight),
        (2, EquipmentType::WeaponLeft),
        (3, EquipmentType::WeaponRight),
        (4, EquipmentType::WeaponLeft),
        (5, EquipmentType::Torso),
        (6, EquipmentType::Legs),
        (7, EquipmentType::Head),
        (8, EquipmentType::Hands),
        (9, EquipmentType::Feet),
        (10, EquipmentType::Rightear),
        (11, EquipmentType::Neck),
        (12, EquipmentType::Rightring),
        (13, EquipmentType::Shoulder),
        (14, EquipmentType::Waist),
        // The same switch: 113..=119 (0x71..=0x77) are right-hand weapons (E2E-A Q4).
        (113, EquipmentType::WeaponRight),
        (116, EquipmentType::WeaponRight),
        (119, EquipmentType::WeaponRight),
        // The costume codes observed one to one (`item.md` §4: 334 worn items of others).
        (100, EquipmentType::CospGlove),
        (105, EquipmentType::CospBreast),
        (107, EquipmentType::CospHelmet),
        (110, EquipmentType::CospWings),
        (111, EquipmentType::CospFairy),
        (112, EquipmentType::CospTattoo),
    ] {
        let item = def(81, |d| d.item.slot = code);
        assert_eq!(
            equipment::resolve_slot(&item, EquipmentType::None, &inv),
            Ok(expected),
            "code {code}"
        );
    }
    // The second slot of a pair when the first is filled.
    let ring = def(82, |d| d.item.slot = 12);
    let mut filled = Inventory::new();
    filled
        .place(equip_at(9), instance(5, &ring, 1), false)
        .unwrap();
    assert_eq!(
        equipment::resolve_slot(&ring, EquipmentType::None, &filled),
        Ok(EquipmentType::Leftring)
    );
}
