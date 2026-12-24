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

/// The chest's row (slot code 15, as the build's) and its two lots.
pub fn wheel_rows(builder: ContentBuilder) -> ContentBuilder {
    builder
        .item_base(ItemBase {
            item_base_id: WHEEL,
            extension_number: 0,
        })
        .item(ro_content::Item {
            slot: 15,
            ..item(WHEEL, 97, 1, 1, 0)
        })
        .chest_lot(WHEEL, lot(1, POTION))
        .chest_lot(WHEEL, lot(2, ORB))
}

fn spin(s: &mut Services, slot: u8) {
    s.social_rpc(&social::ServerExchangeItemRunParams {
        p_target_npc: Some(ObjectRef::new(0)),
        required_item_id: Some(WHEEL.0),
        required_slot: Some(slot),
    });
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
