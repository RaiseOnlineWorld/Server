//! K287 (1): the 17.0.0 client sends the right-click of a chest (slot code 17, not worn) as an equip,
//! c2s 0x29. It opens the chest as `Server_ExchangeItemRun` without an NPC does: one Exchange that
//! gives the chest and receives its reward; nothing is worn. P9-312 (Phase 4 closing audit D-1): a
//! right-click and a wheel request for the same slot in one tick use one chest, not two.

use bytes::Bytes;
use ro_content::{ChestChance, ChestLot, ItemBase};
use ro_game::instance::InstanceInput;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::persist::PersistJob;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::EquipmentType;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::SendEquipItem;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, TcpMessage, udp};
use ro_util::{ItemId, ItemSerial};
use tokio::sync::mpsc;

use super::chests::{CHEST_SLOT, enter_game, half_chance};
use super::{SWORD, content, harness, item, next_job};
use crate::remote::{Harness, LINK};
use crate::ue_client::call;

/// A chest of slot code 17, the code the build's chests carry.
const NOT_WORN_CHEST: ItemId = ItemId(810_021_000);
/// `content.item.slot` of an item that is not worn (`equipment::rules::NOT_WORN_SLOT_CODES`).
const NOT_WORN: i32 = 17;

// covers: tcp:0x29:send_equip_item
#[tokio::test]
async fn a_right_click_of_a_chest_over_the_equip_request_opens_it() {
    let (mut h, mut jobs) = holding_two_chests().await;
    let viewer = h.viewer;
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

/// The viewer holds two chests of slot code 17 (serial 9) in [`CHEST_SLOT`]; each lot is certain.
async fn holding_two_chests() -> (Harness, mpsc::Receiver<PersistJob>) {
    let certain = ChestLot {
        chance: Some(ChestChance::BasisPoints(10_000)),
        ..half_chance(1, SWORD)
    };
    let mut chest = item(NOT_WORN_CHEST, 1, 1);
    chest.item.slot = NOT_WORN;
    let (mut h, _, jobs) = harness(content(|b| {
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
    (h, jobs)
}

/// The client's `Server_ExchangeItemRun` without an NPC for the chest in [`CHEST_SLOT`], as a datagram
/// that is queued, not yet ticked.
fn queue_wheel_request(h: &mut Harness) {
    let controller = h.session().actor_ids().unwrap().controller;
    let target = ContentObject::ClientSubObject(ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
            path: Some(ObjectPath {
                outer: ObjectRef::new(controller.0),
                name: FString::new("SocialSystemComponent"),
                network_checksum: udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
            }),
        })),
    });
    let request = social::ServerExchangeItemRunParams {
        p_target_npc: Some(ObjectRef::new(0)),
        required_item_id: Some(NOT_WORN_CHEST.0),
        required_slot: Some(CHEST_SLOT),
    };
    let channel = h.pc_channel();
    let bunch = h.client.object_calls(
        channel,
        &target,
        &[call(&request, &udp::SOCIAL_SYSTEM_COMPONENT_C)],
    );
    let datagram = h.client.packet(&[bunch]);
    h.inbound
        .try_send(InstanceInput::Udp {
            character: h.character,
            link: LINK,
            client_id: h.client.client_id,
            datagram: Bytes::from(datagram),
        })
        .unwrap();
}

/// The item transactions queued for the writer so far (a save beside them is not counted).
fn item_txns_queued(jobs: &mut mpsc::Receiver<PersistJob>) -> usize {
    std::iter::from_fn(|| jobs.try_recv().ok())
        .filter(|job| matches!(job, PersistJob::ItemTxn(_)))
        .count()
}

/// P9-312 (audit D-1, play row of the p4-playfix build): if the 17.0.0 client sent its normal open
/// beside the 0x29 right-click, both requests would name the same chest slot in one tick. The first
/// starts one Exchange that gives one chest and locks the stack until its commit; the other finds it
/// locked and is refused. So the stack of two is lowered by one, not by two.
// covers: tcp:0x29:send_equip_item rpc:SocialSystemComponent_C.Server_ExchangeItemRun
#[tokio::test]
async fn a_right_click_and_a_wheel_request_for_one_chest_in_one_tick_use_one_chest() {
    let (mut h, mut jobs) = holding_two_chests().await;
    // The controller's `SocialSystemComponent` exists once the client entered (as `chests.rs`).
    enter_game(&mut h);
    h.tcp.drain().await;
    queue_wheel_request(&mut h);
    h.inbound
        .try_send(InstanceInput::Tcp {
            character: h.character,
            admission: h.admission,
            msg: TcpMessage::SendEquipItem(SendEquipItem {
                inv_index: i32::from(CHEST_SLOT),
                equip_type: EquipmentType::None,
            }),
        })
        .unwrap();
    // One tick takes both requests.
    h.tick();
    let job = next_job(&mut jobs);
    let ops = format!("{:?}", job.record.ops);
    // Vacuum guard: one of the two requests opened a chest.
    assert!(
        ops.contains("SetAmount") && ops.contains("serial: 9, from: 2, to: 1"),
        "one chest is given: {ops}"
    );
    assert_eq!(
        item_txns_queued(&mut jobs),
        0,
        "the other request of the tick opens no second chest"
    );
    job.done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(
        item_txns_queued(&mut jobs),
        0,
        "the refused request is not carried out after the commit"
    );
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    let left = h
        .instance
        .player(h.viewer)
        .unwrap()
        .player
        .inventory
        .get(at)
        .map(|held| (held.serial, held.amount));
    assert_eq!(left, Some((ItemSerial(9), 1)), "one chest is left");
}
