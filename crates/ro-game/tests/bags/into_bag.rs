//! Operation 2 `InvToBag`: an inventory stack into a worn bag's tab.

use jiff::SignedDuration;
use ro_db::ItemOpRecord;
use ro_protocol::enums::{EquipmentType, MmoBagInvOpr};

use super::*;

/// Operation 2 moves a whole stack into an empty slot of a worn bag's tab, answers both slots and
/// lowers the carried weight (the bags weigh nothing, `0x1457BE220`); a single item goes in too.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess rpc:ModularPlayerCharacter_C.ClinetBagProcess
#[tokio::test]
async fn inv_to_bag_moves_a_whole_stack_into_an_open_tab() {
    let mut w = wire().await;
    let worn_bag = tab0_bag(&w);
    w.set_items(&[(inv(0), potions(1, 40)), (inv(1), sword(2)), worn_bag]);
    assert_eq!(w.player().weight.carried, 40 * POTION_WEIGHT + SWORD_WEIGHT);
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::InvToBag, 0, 0, 7, 40)).await;
    assert!(texts.is_empty(), "{texts:?}");
    let a = &answers[0];
    assert_eq!(addressing(a), (MmoBagInvOpr::InvToBag, 0, 0, 7));
    let (src, tgt) = (
        a.source_slot_info.as_ref().unwrap(),
        a.target_slot_info.as_ref().unwrap(),
    );
    assert_eq!(
        (src.item_num, src.slot_number),
        (0, -1),
        "the inventory slot emptied"
    );
    assert_eq!(
        (tgt.item_num, tgt.amount, tgt.slot_number, tgt.serial_num),
        (POTION.0, 40, 7, 0),
        "a plain stack, SlotNumber the BagsArray index"
    );
    assert!(w.player().inventory.get(bag(0, 7)).is_some());
    assert_eq!(
        w.player().weight.carried,
        SWORD_WEIGHT,
        "bag contents weigh nothing"
    );
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Move { serial: 1, .. }]
    ));
    job.done.send(Ok(())).unwrap();

    // A single item into tab 0 (not the material tab).
    let (answers, _) = w.bag(&request(MmoBagInvOpr::InvToBag, 0, 1, 24, 1)).await;
    assert_eq!(answers.len(), 1);
    assert_eq!(w.player().inventory.get(bag(0, 24)).unwrap().serial.0, 2);
    w.next_job().done.send(Ok(())).unwrap();
}

/// Operation 2's refusals, each the official one or the no-split rule; nothing changes and
/// nothing is written.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess
#[tokio::test]
async fn inv_to_bag_refusals_follow_the_official_order() {
    let mut w = wire().await;
    let now = w.now();
    let day = now + SignedDuration::from_hours(24);
    let tab0 = (worn(EquipmentType::CospBag1), worn_bag(90, BAG, day));
    let material = (
        worn(EquipmentType::CospBag3),
        worn_bag(91, MATERIAL_BAG, day),
    );
    let base = vec![(inv(0), potions(1, 40)), (inv(1), sword(2)), tab0, material];
    let with = |extra: &[(SlotRef, ItemInstance)]| {
        let mut items = base.clone();
        items.extend_from_slice(extra);
        items
    };
    let expired = vec![
        (inv(0), potions(1, 40)),
        (worn(EquipmentType::CospBag1), worn_bag(90, BAG, now)),
    ];
    let no_expiry = vec![
        (inv(0), potions(1, 40)),
        (worn(EquipmentType::CospBag1), expansion(90, BAG)),
    ];
    // (items, tab, source, target, amount, texts, a violation)
    let cases: Vec<Case> = vec![
        // The tab's bag: not worn (tab 1), expired, or without an expiry.
        (base.clone(), 1, 0, 25, 40, vec![], false),
        (expired, 0, 0, 3, 40, vec![], false),
        (no_expiry, 0, 0, 3, 40, vec![], false),
        (base.clone(), 0, 0, 3, 0, vec![], false),
        (base.clone(), 0, 32, 3, 40, text(INDEX_NOT_CORRECT), true),
        (base.clone(), 0, 0, 100, 40, text(INDEX_NOT_CORRECT), true),
        // A target outside the tab, an empty source.
        (base.clone(), 0, 0, 25, 40, vec![], false),
        (base.clone(), 0, 5, 3, 1, vec![], false),
        // The material tab takes stacks only.
        (base.clone(), 2, 1, 50, 1, text(STACKABLE_ONLY), false),
        // Above the stack (official) and below it (no split).
        (base.clone(), 0, 0, 3, 41, text(AMOUNT_NOT_EQUAL), false),
        (base.clone(), 0, 0, 3, 39, text(AMOUNT_NOT_EQUAL), false),
        // A stack of the kind in the tab already.
        (
            with(&[(bag(0, 9), potions(3, 5))]),
            0,
            0,
            3,
            40,
            text(SLOT_ERROR),
            false,
        ),
        // A filled target: another item, a stack of the kind without room, a single item.
        (
            with(&[(bag(0, 3), arrows(3, 5))]),
            0,
            0,
            3,
            40,
            text(ITEM_NOT_EQUAL),
            false,
        ),
        (
            with(&[(bag(0, 3), potions(3, 9_960))]),
            0,
            0,
            3,
            40,
            text(MAX_AMOUNT),
            false,
        ),
        (
            with(&[(bag(0, 3), sword(3))]),
            0,
            1,
            3,
            1,
            text(ONLY_EMPTY_SLOT),
            false,
        ),
        // A tab outside 0..=3.
        (base.clone(), 4, 0, 100, 40, vec![], false),
        (base.clone(), -1, 0, 3, 40, vec![], false),
    ];
    let mut malformed = 0.0;
    for (items, tab, source, target, amount, expected, violation) in cases {
        w.set_items(&items);
        let before = w.state();
        let (answers, texts) = w
            .bag(&request(
                MmoBagInvOpr::InvToBag,
                tab,
                source,
                target,
                amount,
            ))
            .await;
        let case = format!("tab {tab} {source} -> {target} x{amount}");
        assert!(answers.is_empty(), "{case}: no ClinetBagProcess");
        assert_eq!(texts, expected, "{case}");
        assert_eq!(w.state(), before, "{case}: nothing changed");
        w.no_job();
        if violation {
            malformed += 1.0;
        }
        assert_eq!(w.violations("malformed_packet"), malformed, "{case}");
    }
}

/// Each tab is opened by its own bag only: tab 0..3 by equipment slots 19, 20, 23 and 36. With one
/// bag worn, a stack goes into that bag's tab and into no other.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess
#[tokio::test]
async fn each_bag_opens_its_own_tab_only() {
    let mut w = wire().await;
    let end = w.now() + SignedDuration::from_hours(24);
    let bags = [
        (EquipmentType::CospBag1, BAG),
        (EquipmentType::CospBag2, BAG),
        (EquipmentType::CospBag3, MATERIAL_BAG),
        (EquipmentType::CospBag4, CRAFTED_BAG),
    ];
    for (opened, (slot, item)) in (0i32..).zip(bags) {
        for tab in 0..4i32 {
            w.set_items(&[
                (inv(0), potions(1, 40)),
                (worn(slot), worn_bag(90, item, end)),
            ]);
            let before = w.state();
            let (answers, texts) = w
                .bag(&request(MmoBagInvOpr::InvToBag, tab, 0, tab * 25 + 3, 40))
                .await;
            assert!(texts.is_empty(), "{slot:?} tab {tab}: {texts:?}");
            if tab == opened {
                assert_eq!(answers.len(), 1, "{slot:?} opens tab {tab}");
                let at = bag(u16::try_from(tab).unwrap(), 3);
                assert_eq!(w.player().inventory.get(at).unwrap().amount, 40);
                w.next_job().done.send(Ok(())).unwrap();
            } else {
                assert!(answers.is_empty(), "{slot:?} does not open tab {tab}");
                assert_eq!(w.state(), before);
                w.no_job();
            }
        }
    }
}
