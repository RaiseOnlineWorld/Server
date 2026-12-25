//! The Fortune Teller's wheel (play test 2026-12-23; `docs/phase-4/re-fortune-teller-exchange.md`, K294):
//! the client sends `Server_ExchangeItemRun` and waits for `Client_ExchangeItemRunResult` without a
//! timeout. Every request is answered (RE8-14's codes): 0 and the one won lot after the opening committed;
//! on a refusal its code and an empty group, and no chat line: the client shows its own text. The play
//! test's case: a full bag with the chest as the last piece in the last slot, code 2.

use ro_content::test_support::ContentBuilder;
use ro_content::{ChestChance, ChestLot, DropReward, ItemBase, Nation};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_protocol::enums::ItemFlag;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_util::ItemId;

use crate::{ORB, POTION, Services, held, inv, item, services};

/// The Fortune Teller's chest.
pub const WHEEL: ItemId = ItemId(385_152_000);
/// A chest of kind 97 with wheel rows (`Ramazan Feast`, slot code 17): Fortune Teller only too (K313 (2)).
pub const FEAST: ItemId = ItemId(617_110_008);
/// A chest of kind 97 without wheel rows: its right-click opens it (K287 (1)).
pub const PLAIN_CHEST: ItemId = ItemId(617_110_100);

/// One lot of `reward` as the copy writes it (the K172 placeholder chance, no weight).
fn lot(slot_number: u16, reward: ItemId) -> ChestLot {
    ChestLot {
        slot_number,
        reward: DropReward::Item(reward),
        count: Some(1),
        duration: None,
        expiration: None,
        item_flag: ItemFlag::ItemFlagNone,
        nation: Nation::All,
        level_minimum: 0,
        level_maximum: 0,
        chance: Some(ChestChance::BasisPoints(5_000)),
        is_active: true,
    }
}

/// The chest's row (kind 95 and slot code 15, as the build's) and its two lots.
pub fn wheel_rows(builder: ContentBuilder) -> ContentBuilder {
    builder
        .item_base(ItemBase {
            item_base_id: WHEEL,
            extension_number: 0,
        })
        .item(ro_content::Item {
            slot: 15,
            // Kind 95, as the build's chests (ITEMEXT_22; RE 79d247862).
            ..item(WHEEL, 95, 1, 1, 0)
        })
        .chest_lot(WHEEL, lot(1, POTION))
        .chest_lot(WHEEL, lot(2, ORB))
        // Its rows in the client's wheel list (`content.exchange_reward_info`, K313).
        .wheel_chest(WHEEL)
        .item_base(ItemBase {
            item_base_id: FEAST,
            extension_number: 0,
        })
        .item(ro_content::Item {
            slot: 17,
            ..item(FEAST, 97, 1, 1, 0)
        })
        .chest_lot(FEAST, lot(1, POTION))
        .wheel_chest(FEAST)
        .item_base(ItemBase {
            item_base_id: PLAIN_CHEST,
            extension_number: 0,
        })
        .item(ro_content::Item {
            slot: 17,
            ..item(PLAIN_CHEST, 97, 1, 1, 0)
        })
        .chest_lot(PLAIN_CHEST, lot(1, POTION))
}

fn spin(s: &mut Services, slot: u8) {
    spin_chest(s, WHEEL, slot);
}

fn spin_chest(s: &mut Services, chest: ItemId, slot: u8) {
    s.social_rpc(&social::ServerExchangeItemRunParams {
        p_target_npc: Some(ObjectRef::new(0)),
        required_item_id: Some(chest.0),
        required_slot: Some(slot),
    });
}

/// The right-click of the stack in inventory slot 0 (c2s 0x29, as the 17.0.0 client sends it).
fn right_click(s: &mut Services) {
    s.h.send_tcp(ro_protocol::TcpMessage::SendEquipItem(
        ro_protocol::tcp::SendEquipItem {
            inv_index: 0,
            equip_type: ro_protocol::enums::EquipmentType::None,
        },
    ));
    s.h.tick();
}

/// The items the next job creates.
fn created(s: &mut Services) -> usize {
    s.next_job()
        .record
        .ops
        .iter()
        .filter(|op| matches!(op, ro_db::ItemOpRecord::Create { .. }))
        .count()
}

// covers: rpc:SocialSystemComponent_C.Server_ExchangeItemRun rpc:SocialSystemComponent_C.Client_ExchangeItemRunResult
#[tokio::test]
async fn the_wheel_gets_result_zero_with_the_one_lot_it_won() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, WHEEL, 2))]);
    let mark = s.mark();
    spin(&mut s, 0);
    let job = s.next_job();
    let created: Vec<i32> = job
        .record
        .ops
        .iter()
        .filter_map(|op| match op {
            ro_db::ItemOpRecord::Create { item, .. } => Some(item.item_id),
            _ => None,
        })
        .collect();
    assert_eq!(created.len(), 1, "K294: one reward: {created:?}");
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    let results = s.controller_calls::<social::ClientExchangeItemRunResultParams>(mark);
    assert_eq!(results.len(), 1, "one answer");
    // An absent code is 0: the engine does not send a zero parameter.
    assert_eq!(results[0].result_code.unwrap_or(0), 0);
    let group = results[0].exchange_item_group.as_ref().unwrap();
    assert_eq!(group.required_id, WHEEL.0);
    assert_eq!(group.item_id, created[0], "the won lot is the created item");
    assert_eq!(group.droprate, 5_000, "one of two equal lots");
    assert_eq!(s.violations("unexpected_message"), 0.0);
}

// covers: rpc:SocialSystemComponent_C.Client_ExchangeItemRunResult
#[tokio::test]
async fn a_full_bag_stops_the_wheel_with_code_two_and_no_line() {
    let mut s = services().await;
    let last = Container::Inventory.slot_count() - 1;
    let mut items: Vec<(SlotRef, ItemInstance)> = (0..last)
        .map(|index| (inv(index), held(100 + i64::from(index), POTION, 1)))
        .collect();
    // The play test: the last chest in the last slot of a full bag.
    items.push((inv(last), held(1, WHEEL, 1)));
    s.set_items(&items);
    assert_eq!(s.player().inventory.free_slots(Container::Inventory), 0);
    let mark = s.mark();
    spin(&mut s, u8::try_from(last).unwrap());
    s.no_job();
    let results = s.controller_calls::<social::ClientExchangeItemRunResultParams>(mark);
    assert_eq!(results.len(), 1, "the wheel is answered");
    assert_eq!(
        results[0].result_code,
        Some(2),
        "RE8-14: bag full or weight"
    );
    let group = results[0].exchange_item_group.as_ref().unwrap();
    assert_eq!((group.item_id, group.item_count), (0, 0), "an empty group");
    let lines = s.lines().await;
    assert!(lines.is_empty(), "the client shows its own text: {lines:?}");
    assert_eq!(
        s.item(inv(last)).map(|i| i.item),
        Some(WHEEL),
        "the chest is kept"
    );
}

/// K313: a chest with wheel rows opens only at the Fortune Teller, whatever its kind (K313 (2): the kind-95
/// `Elite Chest`, the kind-97 `Ramazan Feast`). Its right-click (c2s 0x29) changes nothing: nothing is
/// opened, taken or written, and no answer is sent (the official server sends none, RE 79d247862). The same
/// chest still opens at the wheel; a chest without wheel rows still opens on its right-click (K287 (1)).
// covers: tcp:0x29:send_equip_item
#[tokio::test]
async fn a_right_click_of_a_fortune_teller_chest_changes_nothing() {
    for chest in [WHEEL, FEAST] {
        let mut s = services().await;
        s.set_items(&[(inv(0), held(1, chest, 2))]);
        let gold = s.player().gold;
        // The lines before the right-click are not its.
        let _ = s.lines().await;
        let mark = s.mark();
        right_click(&mut s);
        s.no_job();
        assert_eq!(
            s.item(inv(0)).map(|i| (i.item, i.amount)),
            Some((chest, 2)),
            "{chest:?}: the chests are kept"
        );
        assert_eq!(s.player().gold, gold, "{chest:?}: no gold moves");
        assert!(
            s.controller_calls::<social::ClientExchangeItemRunResultParams>(mark)
                .is_empty(),
            "{chest:?}: no wheel answer"
        );
        assert_eq!(
            s.lines().await,
            [] as [(String, bool); 0],
            "{chest:?}: no line"
        );
        assert_eq!(s.violations("unexpected_message"), 0.0, "normal play");
        // Vacuum guard: the same chest opens at the Fortune Teller's wheel.
        spin_chest(&mut s, chest, 0);
        assert_eq!(created(&mut s), 1, "{chest:?}: the wheel opens it");
    }
    // A chest without wheel rows opens on its right-click.
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, PLAIN_CHEST, 2))]);
    right_click(&mut s);
    assert_eq!(created(&mut s), 1, "a chest outside the wheel list opens");
}
