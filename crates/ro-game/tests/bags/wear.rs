//! Operation 3 `BagItemInit`: a bag expansion worn from the inventory.

use jiff::SignedDuration;
use ro_db::ItemOpRecord;
use ro_game::item::Container;
use ro_protocol::enums::{EquipmentType, MmoBagInvOpr};

use super::*;

/// Operation 3 wears each expansion in its slot with `Duration` hours of life, answers
/// `ClinetBagProcess` with the emptied inventory slot and the equipment slot, and writes one
/// Rearrange (the move and the expiry, no economy row).
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess rpc:ModularPlayerCharacter_C.ClinetBagProcess
#[tokio::test]
async fn bag_item_init_wears_each_expansion_in_its_slot() {
    let mut w = wire().await;
    w.set_items(&[
        (inv(0), expansion(1, BAG)),
        (inv(1), expansion(2, BAG)),
        (inv(2), expansion(3, MATERIAL_BAG)),
        (inv(3), expansion(4, CRAFTED_BAG)),
    ]);
    let now = w.now();
    let hours = SignedDuration::from_hours(i64::from(BAG_HOURS));
    for (source, slot, serial) in [
        (0, EquipmentType::CospBag1, 1),
        (1, EquipmentType::CospBag2, 2),
        (2, EquipmentType::CospBag3, 3),
        (3, EquipmentType::CospBag4, 4),
    ] {
        let (answers, texts) = w
            .bag(&request(MmoBagInvOpr::BagItemInit, 0, source, 0, 0))
            .await;
        assert!(texts.is_empty(), "{texts:?}");
        assert_eq!(answers.len(), 1, "slot {slot:?}");
        let a = &answers[0];
        let equip = i32::from(u8::from(slot));
        assert_eq!(
            addressing(a),
            (MmoBagInvOpr::BagItemInit, 0, source, equip),
            "the target is the equipment slot the server chose"
        );
        let emptied = a.source_slot_info.as_ref().unwrap();
        assert_eq!(
            (emptied.item_num, emptied.amount, emptied.slot_number),
            (0, 0, source),
            "the emptied slot under its own number (official recording 2026-12-22), unlike operation 2"
        );
        let on = a.target_slot_info.as_ref().unwrap();
        assert_eq!((on.slot_number, on.amount), (equip, 1));
        let end = now + hours;
        // The server's local time, 3 hours ahead (docs/phase-4/wire-times.md).
        assert_eq!(i64::from(on.expiration_time), end.as_second() + 3 * 3600);
        let held = *w.player().inventory.get(worn(slot)).unwrap();
        assert_eq!((held.serial.0, held.expires_at), (serial, Some(end)));
        let job = w.next_job();
        assert!(
            matches!(
                job.record.ops[..],
                [ItemOpRecord::Move { serial: s, .. }, ItemOpRecord::SetExpiry { serial: t, to: Some(e), .. }]
                    if s == serial && t == serial && e == end
            ),
            "{:?}",
            job.record.ops
        );
        assert!(
            job.record.log.is_empty(),
            "a Rearrange writes no economy row"
        );
        job.done.send(Ok(())).unwrap();
    }
    assert!(
        w.player()
            .inventory
            .iter(Container::Inventory)
            .next()
            .is_none(),
        "every expansion left the inventory"
    );
}

/// Operation 3's refusals: the official texts, nothing changed, nothing written.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess
#[tokio::test]
async fn bag_item_init_refusals_send_the_official_texts() {
    let mut w = wire().await;
    let end = w.now() + SignedDuration::from_hours(24);
    let long = ItemInstance {
        duration: i32::MAX,
        ..expansion(8, CRAFTED_BAG)
    };
    type Init = (Vec<(SlotRef, ItemInstance)>, i32, &'static str);
    let cases: [Init; 7] = [
        (
            vec![
                (inv(0), expansion(1, BAG)),
                (worn(EquipmentType::CospBag1), worn_bag(2, BAG, end)),
                (worn(EquipmentType::CospBag2), worn_bag(3, BAG, end)),
            ],
            0,
            EXPANSION_FULL,
        ),
        (
            vec![
                (inv(0), expansion(1, MATERIAL_BAG)),
                (
                    worn(EquipmentType::CospBag3),
                    worn_bag(2, MATERIAL_BAG, end),
                ),
            ],
            0,
            MATERIAL_FULL,
        ),
        (
            vec![
                (inv(0), expansion(1, CRAFTED_BAG)),
                (worn(EquipmentType::CospBag4), worn_bag(2, CRAFTED_BAG, end)),
            ],
            0,
            CRAFTED_FULL,
        ),
        (vec![(inv(0), potions(1, 5))], 0, UNKNOWN_EXPANSION),
        (vec![], 0, UNKNOWN_EXPANSION),
        (vec![(inv(0), long)], 0, BAD_ITEM),
        (vec![(inv(0), expansion(1, BAG))], 32, INVALID_ITEM_SLOT),
    ];
    for (items, source, refusal) in cases {
        w.set_items(&items);
        let before = w.state();
        let (answers, texts) = w
            .bag(&request(MmoBagInvOpr::BagItemInit, 0, source, 0, 0))
            .await;
        assert!(answers.is_empty(), "{refusal}: no ClinetBagProcess");
        assert_eq!(texts, text(refusal));
        assert_eq!(w.state(), before, "{refusal}: nothing changed");
        w.no_job();
    }
    assert_eq!(w.violations("malformed_packet"), 1.0, "the slot outside");
}

/// A bag that was worn before keeps its expiry when it is worn again: taking it off and wearing it
/// again never renews the rental (`guessed`, fix round 1: the official unequip is not read).
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess
#[tokio::test]
async fn a_bag_worn_again_keeps_its_expiry() {
    let mut w = wire().await;
    let end = w.now() + SignedDuration::from_secs(90);
    w.set_items(&[(inv(0), worn_bag(1, BAG, end))]);
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::BagItemInit, 0, 0, 0, 0)).await;
    assert_eq!((answers.len(), texts.len()), (1, 0), "{texts:?}");
    let on = answers[0].target_slot_info.as_ref().unwrap();
    // The server's local time, 3 hours ahead (docs/phase-4/wire-times.md).
    assert_eq!(i64::from(on.expiration_time), end.as_second() + 3 * 3600);
    let held = w
        .player()
        .inventory
        .get(worn(EquipmentType::CospBag1))
        .unwrap();
    assert_eq!(held.expires_at, Some(end));
    let job = w.next_job();
    assert!(
        matches!(job.record.ops[..], [ItemOpRecord::Move { serial: 1, .. }]),
        "the expiry is not written again: {:?}",
        job.record.ops
    );
    job.done.send(Ok(())).unwrap();
}

/// An expired bag is not worn again (`guessed`, as above): refused with `Bad Item #1`, nothing
/// changes. One second before its end it is.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess
#[tokio::test]
async fn an_expired_bag_is_not_worn() {
    let mut w = wire().await;
    for (left, is_worn) in [(1, true), (0, false), (-1, false)] {
        let end = w.now() + SignedDuration::from_secs(left);
        w.set_items(&[(inv(0), worn_bag(1, BAG, end))]);
        let before = w.state();
        let (answers, texts) = w.bag(&request(MmoBagInvOpr::BagItemInit, 0, 0, 0, 0)).await;
        if is_worn {
            assert_eq!((answers.len(), texts.len()), (1, 0), "{texts:?}");
            w.next_job().done.send(Ok(())).unwrap();
        } else {
            assert!(answers.is_empty(), "{left} s left");
            assert_eq!(texts, text(BAD_ITEM), "{left} s left");
            assert_eq!(w.state(), before, "{left} s left");
            w.no_job();
        }
    }
}

/// The weights of the s2c 0x12 since the last drain.
async fn weights(w: &mut Wire) -> Vec<u32> {
    w.h.tcp
        .drain()
        .await
        .iter()
        .filter_map(|msg| match msg {
            ro_protocol::TcpMessage::ItemWeightUpdate(weight) => Some(weight.item_weight),
            _ => None,
        })
        .collect()
}

/// A bag operation and a destroy tell the carried weight with s2c 0x12 also when it stayed the same
/// (official recording 2026-12-22, each 0x12 once: 15 of 15 bag operations, 18 of 18 destroys): the item
/// moved and destroyed here weighs nothing.
// covers: tcp:0x12:item_weight_update
#[tokio::test]
async fn an_item_without_weight_tells_the_unchanged_weight() {
    let mut w = wire().await;
    let worn = (
        worn(EquipmentType::CospBag1),
        worn_bag(3, BAG, w.now() + SignedDuration::from_hours(5)),
    );
    w.set_items(&[
        (inv(0), expansion(1, BAG)),
        (inv(1), potions(2, 40)),
        (inv(2), expansion(4, BAG)),
        worn,
    ]);
    let carried = u32::try_from(w.player().weight.carried).unwrap();
    assert!(carried > 0, "vacuum guard");
    let _ = weights(&mut w).await;

    let mark = w.mark();
    w.pawn_rpc(&request(MmoBagInvOpr::InvToBag, 0, 0, 7, 1));
    assert_eq!(w.calls::<pawn::ClinetBagProcessParams>(mark).len(), 1);
    assert!(w.player().inventory.get(bag(0, 7)).is_some());
    assert_eq!(weights(&mut w).await, [carried]);

    let mark = w.mark();
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(2) });
    let answers = w.calls::<pawn::DestroyInventoryStackClinetParams>(mark);
    assert_eq!(answers.len(), 1);
    assert!(answers[0].succes);
    assert_eq!(weights(&mut w).await, [carried]);
}

/// A destroy that lightens the load tells the new weight once: the change of the items told it already, so
/// the destroy's own 0x12 (the one it sends when nothing weighed anything) is not sent again.
#[tokio::test]
async fn a_destroy_that_changes_the_weight_tells_it_once() {
    let mut w = wire().await;
    w.set_items(&[(inv(0), expansion(1, BAG)), (inv(1), potions(2, 40))]);
    let before = w.player().weight.carried;
    let _ = weights(&mut w).await;
    let mark = w.mark();
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(1) });
    let answers = w.calls::<pawn::DestroyInventoryStackClinetParams>(mark);
    assert_eq!(answers.len(), 1);
    assert!(answers[0].succes);
    let after = w.player().weight.carried;
    assert!(
        after < before,
        "vacuum guard: the potions weighed something"
    );
    assert_eq!(weights(&mut w).await, [u32::try_from(after).unwrap()]);
}

/// A bag worn from the inventory tells the weight once, whether the recalc of the worn items moved a
/// value (the first bag here: the harness's maximum weight is not the recalc's) or not (the second).
/// It guards against a second 0x12; the first case held before the weight was told every time.
#[tokio::test]
async fn a_worn_bag_tells_the_weight_once() {
    let mut w = wire().await;
    w.set_items(&[
        (inv(0), expansion(1, BAG)),
        (inv(1), expansion(2, BAG)),
        (inv(2), potions(3, 40)),
    ]);
    let carried = u32::try_from(w.player().weight.carried).unwrap();
    let _ = weights(&mut w).await;
    for slot in [0, 1] {
        let mark = w.mark();
        w.pawn_rpc(&request(MmoBagInvOpr::BagItemInit, 0, slot, 0, 0));
        assert_eq!(w.calls::<pawn::ClinetBagProcessParams>(mark).len(), 1);
        assert_eq!(weights(&mut w).await, [carried], "slot {slot}");
    }
}

/// An end at the last second of the field ("never", as an operator may store it) is sent as that second:
/// the record does not fail for the 3 hours of the server's local time.
#[tokio::test]
async fn an_end_at_the_fields_last_second_is_still_sent() {
    let mut w = wire().await;
    let last = jiff::Timestamp::from_second(i64::from(i32::MAX)).unwrap();
    w.set_items(&[(inv(0), worn_bag(1, BAG, last))]);
    let record = w.player().slot_record(inv(0)).unwrap();
    assert_eq!(record.expiration_time, i32::MAX);
}
