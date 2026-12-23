//! A bag's life around the operations: taken off with items inside, item use (G-P3-42), the
//! carried weight and the 0x31 bag list.

use std::time::Duration;

use jiff::SignedDuration;
use ro_content::{
    CastRange, MagicBase, MagicId, MagicServerSetting, RawCastTime, RawItemGroup, RawSuccessRate,
};
use ro_game::item::weight::is_carried;
use ro_game::item::{TxnError, UseError, cast_item, use_for_magic};
use ro_protocol::enums::{EMagicEtcTypes, EquipmentType, MmoBagInvOpr, SkillMoral};
use ro_protocol::tcp::SendUnequipItem;

use super::*;

/// The potion's magic (a test row: `required_item` is the potion).
fn potion_magic() -> MagicBase {
    MagicBase {
        magic_id: MagicId(30_019_902),
        english_name: String::new(),
        skill_page_id: 0,
        class: None,
        category: None,
        required_skill_points: 0,
        needs_unlock: false,
        mana_cost: 0,
        required_item: Some(POTION),
        cast_time: RawCastTime(0.0),
        cooldown: Duration::ZERO,
        cast_range: CastRange::SelfOrWeapon,
        target: SkillMoral::MoralSelf,
        special_type: EMagicEtcTypes::None,
        first_effect_type: 3,
        second_effect_type: 0,
        success_rate: RawSuccessRate(100),
        item_group: RawItemGroup(9),
        setting: MagicServerSetting::default(),
    }
}

/// A bag taken off (c2s 0x29/0x00, the equipment path) keeps its items in `BagsArray`
/// (`docs/phase-4/re-bags.md` "Q7-2 tail"): operation 1 still takes them out, operation 2 into its
/// tab is refused without an answer; worn again (operation 3), the tab takes items again.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess tcp:0x29:send_unequip_item
#[tokio::test]
async fn a_bag_taken_off_keeps_its_items_and_lets_them_out_only() {
    let mut w = wire().await;
    let end = w.now() + SignedDuration::from_hours(24);
    w.set_items(&[
        (worn(EquipmentType::CospBag1), worn_bag(1, BAG, end)),
        (bag(0, 2), potions(2, 30)),
        (bag(0, 5), sword(3)),
        (inv(0), arrows(4, 10)),
    ]);
    w.h.send_tcp(TcpMessage::SendUnequipItem(SendUnequipItem {
        item_id: BAG.0,
        equip_slot_type: EquipmentType::CospBag1,
    }));
    w.h.tcp.drain().await;
    let held = &w.player().inventory;
    assert!(
        held.get(worn(EquipmentType::CospBag1)).is_none(),
        "the bag is off"
    );
    assert_eq!(
        held.get(inv(1)).unwrap().item,
        BAG,
        "into the first free slot"
    );
    assert_eq!(held.get(bag(0, 2)).unwrap().amount, 30, "its items stay");
    assert!(held.get(bag(0, 5)).is_some());
    w.next_job().done.send(Ok(())).unwrap();

    // Nothing goes in.
    let before = w.state();
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::InvToBag, 0, 0, 9, 10)).await;
    assert!(
        answers.is_empty() && texts.is_empty(),
        "refused without an answer"
    );
    assert_eq!(w.state(), before);
    w.no_job();
    // Everything comes out.
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::BagtoToInv, 0, 2, 7, 30)).await;
    assert_eq!((answers.len(), texts.len()), (1, 0), "{texts:?}");
    assert_eq!(w.player().inventory.get(inv(7)).unwrap().amount, 30);
    w.next_job().done.send(Ok(())).unwrap();

    // Worn again, the tab opens again.
    let (answers, _) = w.bag(&request(MmoBagInvOpr::BagItemInit, 0, 1, 0, 0)).await;
    assert_eq!(answers.len(), 1);
    w.next_job().done.send(Ok(())).unwrap();
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::InvToBag, 0, 0, 9, 10)).await;
    assert_eq!((answers.len(), texts.len()), (1, 0), "{texts:?}");
    w.next_job().done.send(Ok(())).unwrap();
}

/// G-P3-42: a cast's item is taken from the inventory only, as the official consume
/// (`RobItemItemID` `0x1457AECF0`) scans `InventoryArray` alone: a potion in a bag is neither
/// found for a use nor taken by a landing; out in the inventory it is.
#[tokio::test]
async fn a_cast_takes_no_item_from_a_bag() {
    let mut w = wire().await;
    let now = w.now();
    w.set_items(&[(bag(0, 0), potions(1, 10))]);
    let (player, viewer) = (w.player().clone(), w.h.viewer);
    let items = &w.content.items;
    assert_eq!(
        use_for_magic(&player, viewer, &potion_magic(), items, now).unwrap_err(),
        UseError::Missing
    );
    assert_eq!(
        cast_item(&player, POTION, 1, None, items, now).unwrap_err(),
        UseError::Txn(TxnError::NotEnoughOf(POTION))
    );
    assert!(
        cast_item(&player, POTION, 1, Some(bag(0, 0)), items, now).is_ok(),
        "only a slot named by the server reaches it (no client carrier names a bag slot)"
    );
    // Vacuum guard: the same potion in the inventory is used.
    w.set_items(&[(inv(0), potions(1, 10))]);
    let player = w.player().clone();
    assert!(use_for_magic(&player, viewer, &potion_magic(), &w.content.items, now).is_ok());
    assert!(cast_item(&player, POTION, 1, None, &w.content.items, now).is_ok());
}

/// The carried weight counts the inventory and the equipment but not the bags' contents nor the
/// worn bags (`0x1457BE220`, mask `0x1000980000`).
#[test]
fn the_bags_and_the_worn_bags_carry_no_weight() {
    for slot in [
        EquipmentType::CospBag1,
        EquipmentType::CospBag2,
        EquipmentType::CospBag3,
        EquipmentType::CospBag4,
    ] {
        assert!(!is_carried(worn(slot)), "{slot:?}");
    }
    for slot in [
        EquipmentType::Head,
        EquipmentType::CospBreast,
        EquipmentType::CospFairy,
    ] {
        assert!(is_carried(worn(slot)), "{slot:?}");
    }
    assert!(is_carried(inv(31)));
    assert!(!is_carried(bag(3, 24)));
}

/// The 0x31 inventory sync lists every filled bag slot with its BagsArray index (Phase 4 Task 7; the
/// client writes each into `BagsArray[SlotNumber]`) and the inventory apart.
// covers: tcp:0x31:inventory_full_sync
#[tokio::test]
async fn the_inventory_sync_lists_the_bag_items() {
    let mut w = wire().await;
    w.set_items(&[
        (inv(0), arrows(1, 10)),
        (bag(0, 3), potions(2, 30)),
        (bag(3, 24), sword(3)),
    ]);
    let sync = w.player().inventory_sync().unwrap();
    let bags: Vec<(i32, i32, i32)> = sync
        .bags_list
        .iter()
        .map(|b| (b.item_num, b.amount, b.slot_number))
        .collect();
    assert_eq!(bags, vec![(POTION.0, 30, 3), (SWORD.0, 1, 99)]);
    assert_eq!(
        sync.bags_list[1].serial_num, 3,
        "a single item keeps its serial"
    );
    assert_eq!(sync.inventory_list.len(), 1, "the inventory apart");
}
