//! K287 (1): the 17.0.0 client sends the right-click of a chest (slot code 17, not worn) as an equip,
//! c2s 0x29. It opens the chest as `Server_ExchangeItemRun` without an NPC does: one Exchange that
//! gives the chest and receives its reward; nothing is worn.

use ro_content::{ChestChance, ChestLot, ItemBase};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::EquipmentType;
use ro_protocol::tcp::SendEquipItem;
use ro_util::{ItemId, ItemSerial};

use super::chests::{CHEST_SLOT, half_chance};
use super::{SWORD, content, harness, item, next_job};

/// A chest of slot code 17, the code the build's chests carry.
const NOT_WORN_CHEST: ItemId = ItemId(810_021_000);
/// `content.item.slot` of an item that is not worn (`equipment::rules::NOT_WORN_SLOT_CODES`).
const NOT_WORN: i32 = 17;

// covers: tcp:0x29:send_equip_item
#[tokio::test]
async fn a_right_click_of_a_chest_over_the_equip_request_opens_it() {
    let certain = ChestLot {
        chance: Some(ChestChance::BasisPoints(10_000)),
        ..half_chance(1, SWORD)
    };
    let mut chest = item(NOT_WORN_CHEST, 1, 1);
    chest.item.slot = NOT_WORN;
    let (mut h, _, mut jobs) = harness(content(|b| {
        b.item_def(chest)
            .item_base(ItemBase {
                item_base_id: NOT_WORN_CHEST,
                extension_number: 0,
            })
            .chest_lot(NOT_WORN_CHEST, certain)
    }))
    .await;
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    let viewer = h.viewer;
    let player = h.instance.player_mut(viewer).unwrap();
    let held = ItemInstance::plain(ItemSerial(9), NOT_WORN_CHEST, 2, 0);
    player.inventory.place(at, held, true).unwrap();
    h.send_tcp(TcpMessage::SendEquipItem(SendEquipItem {
        inv_index: i32::from(CHEST_SLOT),
        equip_type: EquipmentType::None,
    }));
    let ops = format!("{:?}", next_job(&mut jobs).record.ops);
    // One of the two chests is given: its stack (serial 9) goes from 2 to 1.
    assert!(
        ops.contains("SetAmount") && ops.contains("serial: 9, from: 2, to: 1"),
        "one chest is given: {ops}"
    );
    assert!(
        ops.contains(&SWORD.0.to_string()),
        "the reward is received: {ops}"
    );
    let worn = h
        .instance
        .player(viewer)
        .unwrap()
        .player
        .inventory
        .iter(Container::Equipment)
        .count();
    assert_eq!(worn, 0, "nothing worn");
}
