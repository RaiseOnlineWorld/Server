//! K186 as K192 amends it: a stack moved between a bag and the inventory merges whole into a stack of
//! its kind; between two bag slots nothing merges, the slots change places. What differs never
//! merges, nothing is split, and a sum past the stack maximum moves nothing (`Max Amount!`, the
//! official refusal).

use jiff::SignedDuration;
use ro_db::ItemOpRecord;
use ro_protocol::enums::{ItemFlag, MmoBagInvOpr};

use super::*;

/// The player carries up to `maximum` (the stack maximum weighs more than the usual limit).
fn carries(w: &mut Wire, maximum: i32) {
    let viewer = w.h.viewer;
    w.h.instance.player_mut(viewer).unwrap().weight.maximum = maximum;
}

/// Operations 1 and 2 merge the whole source into the target: one Rearrange that grows the target and
/// removes the source, no new serial, no economy row; the answer shows the emptied source and the
/// grown target, and the weight follows.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess rpc:ModularPlayerCharacter_C.ClinetBagProcess
#[tokio::test]
async fn a_stack_merges_whole_into_a_stack_of_its_kind() {
    let mut w = wire().await;
    for (opr, from, to, source, target, carried) in [
        (MmoBagInvOpr::InvToBag, inv(0), bag(0, 3), 0, 3, 0),
        (
            MmoBagInvOpr::BagtoToInv,
            bag(0, 3),
            inv(0),
            3,
            0,
            45 * POTION_WEIGHT,
        ),
    ] {
        let tab = tab0_bag(&w);
        w.set_items(&[(from, potions(1, 40)), (to, potions(2, 5)), tab]);
        let (answers, texts) = w.bag(&request(opr, 0, source, target, 40)).await;
        assert!(texts.is_empty(), "{opr:?}: {texts:?}");
        assert_eq!(answers.len(), 1, "{opr:?}");
        let (src, tgt) = (
            answers[0].source_slot_info.as_ref().unwrap(),
            answers[0].target_slot_info.as_ref().unwrap(),
        );
        assert_eq!((src.item_num, src.slot_number), (0, -1), "{opr:?}: emptied");
        assert_eq!(
            (tgt.item_num, tgt.amount, tgt.slot_number),
            (POTION.0, 45, target),
            "{opr:?}"
        );
        assert!(w.player().inventory.get(from).is_none(), "{opr:?}");
        let held = w.player().inventory.get(to).unwrap();
        assert_eq!((held.serial.0, held.amount), (2, 45), "{opr:?}");
        assert_eq!(w.player().weight.carried, carried, "{opr:?}");
        let job = w.next_job();
        assert!(
            matches!(
                job.record.ops[..],
                [
                    ItemOpRecord::SetAmount {
                        serial: 2,
                        from: 5,
                        to: 45,
                        ..
                    },
                    ItemOpRecord::Delete {
                        serial: 1,
                        amount: 40,
                        ..
                    },
                ]
            ),
            "{opr:?}: {:?}",
            job.record.ops
        );
        assert!(job.record.log.is_empty(), "{opr:?}: no economy row");
        job.done.send(Ok(())).unwrap();
    }
}

/// A merge up to exactly the stack maximum is carried out; one piece more moves nothing.
#[tokio::test]
async fn a_merge_stops_at_the_stack_maximum() {
    let mut w = wire().await;
    // Operation 1 looks for room first: the first stack of the kind has it (slot 0), the target not.
    for (there, refused) in [(9_959, false), (9_960, true)] {
        w.set_items(&[
            (bag(0, 3), potions(1, 40)),
            (inv(0), potions(2, 5)),
            (inv(1), potions(3, there)),
        ]);
        carries(&mut w, 100_000);
        let before = w.state();
        let (answers, texts) = w.bag(&request(MmoBagInvOpr::BagtoToInv, 0, 3, 1, 40)).await;
        if refused {
            assert!(answers.is_empty());
            assert_eq!(texts, text(MAX_AMOUNT));
            assert_eq!(w.state(), before);
            w.no_job();
        } else {
            assert_eq!((answers.len(), texts.len()), (1, 0), "{texts:?}");
            assert_eq!(w.player().inventory.get(inv(1)).unwrap().amount, 9_999);
            w.next_job().done.send(Ok(())).unwrap();
        }
    }
    // Without room in the first stack of the kind, operation 1 finds no slot at all.
    w.set_items(&[(bag(0, 3), potions(1, 40)), (inv(0), potions(2, 9_960))]);
    carries(&mut w, 100_000);
    let before = w.state();
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::BagtoToInv, 0, 3, 0, 40)).await;
    assert!(answers.is_empty());
    assert_eq!(texts, text(TOO_HEAVY));
    assert_eq!(w.state(), before);
    w.no_job();
}

/// K192: two stacks of one kind in two bag slots change places, as the official operation 0 does with
/// every pair: each keeps its serial and its pieces, also across tabs and where a sum would fit.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess rpc:ModularPlayerCharacter_C.ClinetBagProcess
#[tokio::test]
async fn two_stacks_of_a_kind_in_bags_change_places() {
    let mut w = wire().await;
    for (to, target) in [(bag(0, 4), 4), (bag(2, 1), 51)] {
        w.set_items(&[(bag(0, 3), potions(1, 40)), (to, potions(2, 5))]);
        let (answers, texts) = w
            .bag(&request(MmoBagInvOpr::BagToBag, 0, 3, target, 40))
            .await;
        assert_eq!((answers.len(), texts.len()), (1, 0), "{texts:?}");
        let held = &w.player().inventory;
        let at = |slot| held.get(slot).map(|i| (i.serial.0, i.amount));
        assert_eq!((at(bag(0, 3)), at(to)), (Some((2, 5)), Some((1, 40))));
        let job = w.next_job();
        assert!(
            matches!(job.record.ops[..], [ItemOpRecord::Swap { .. }]),
            "{:?}",
            job.record.ops
        );
        job.done.send(Ok(())).unwrap();
    }
}

/// Stacks that differ in anything but the amount never merge: an expiring stack must not become
/// permanent, nor lose its flag, runes, duration, rental time or test-shop mark. Into or out of a bag
/// they are refused; between bags they change places.
#[tokio::test]
async fn stacks_that_differ_never_merge() {
    let mut w = wire().await;
    let plain = potions(1, 40);
    let mut rune = plain;
    rune.runes[0].is_open = !rune.runes[0].is_open;
    let others = [
        ItemInstance {
            expires_at: Some(w.now() + SignedDuration::from_hours(1)),
            ..plain
        },
        ItemInstance {
            flag: ItemFlag::ItemFlagRented,
            ..plain
        },
        ItemInstance {
            duration: 7,
            ..plain
        },
        ItemInstance {
            remaining_rental_time: 9,
            ..plain
        },
        ItemInstance {
            is_test_shop_item: true,
            ..plain
        },
        rune,
    ];
    for (case, other) in others.into_iter().enumerate() {
        for (opr, from, to, source, target) in [
            (MmoBagInvOpr::InvToBag, inv(0), bag(0, 3), 0, 3),
            (MmoBagInvOpr::BagtoToInv, bag(0, 3), inv(0), 3, 0),
            (MmoBagInvOpr::BagToBag, bag(0, 3), bag(0, 4), 3, 4),
        ] {
            let tab = tab0_bag(&w);
            w.set_items(&[(from, other), (to, potions(2, 5)), tab]);
            let before = w.state();
            let (answers, texts) = w.bag(&request(opr, 0, source, target, 40)).await;
            if opr == MmoBagInvOpr::BagToBag {
                assert_eq!(answers.len(), 1, "case {case}");
                let held = &w.player().inventory;
                assert_eq!(held.get(to).unwrap().serial.0, 1, "case {case}: swapped");
                assert_eq!(held.get(from).unwrap().serial.0, 2, "case {case}: swapped");
                w.next_job().done.send(Ok(())).unwrap();
            } else {
                assert!(answers.is_empty(), "case {case} {opr:?}");
                assert_eq!(texts, text(ITEM_NOT_EQUAL), "case {case} {opr:?}");
                assert_eq!(w.state(), before, "case {case} {opr:?}");
                w.no_job();
            }
        }
    }
}

/// A part of a stack is not merged either: splitting is the bank's (K186).
#[tokio::test]
async fn a_merge_never_splits() {
    let mut w = wire().await;
    for (opr, from, to, source, target) in [
        (MmoBagInvOpr::InvToBag, inv(0), bag(0, 3), 0, 3),
        (MmoBagInvOpr::BagtoToInv, bag(0, 3), inv(0), 3, 0),
    ] {
        let tab = tab0_bag(&w);
        w.set_items(&[(from, potions(1, 40)), (to, potions(2, 5)), tab]);
        let before = w.state();
        let (answers, texts) = w.bag(&request(opr, 0, source, target, 39)).await;
        assert!(answers.is_empty(), "{opr:?}");
        assert_eq!(texts, text(AMOUNT_NOT_EQUAL), "{opr:?}");
        assert_eq!(w.state(), before, "{opr:?}");
        w.no_job();
    }
}
