//! Operation 1 `BagtoToInv`: a bag stack into the inventory.

use ro_db::ItemOpRecord;
use ro_protocol::enums::MmoBagInvOpr;

use super::*;

/// Operation 1 takes a whole stack out of a bag into an empty inventory slot; the weight follows.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess rpc:ModularPlayerCharacter_C.ClinetBagProcess
#[tokio::test]
async fn bag_to_inv_takes_a_whole_stack_out() {
    let mut w = wire().await;
    let worn_bag = tab0_bag(&w);
    w.set_items(&[(bag(1, 4), potions(1, 30)), worn_bag]);
    assert_eq!(
        w.player().weight.carried,
        0,
        "vacuum guard: the bag weighs nothing"
    );
    let (answers, texts) = w
        .bag(&request(MmoBagInvOpr::BagtoToInv, 1, 29, 6, 30))
        .await;
    assert!(texts.is_empty(), "{texts:?}");
    let a = &answers[0];
    assert_eq!(addressing(a), (MmoBagInvOpr::BagtoToInv, 1, 29, 6));
    assert_eq!(a.source_slot_info.as_ref().unwrap().slot_number, -1);
    assert_eq!(
        (
            a.target_slot_info.as_ref().unwrap().item_num,
            a.target_slot_info.as_ref().unwrap().slot_number
        ),
        (POTION.0, 6)
    );
    assert_eq!(w.player().inventory.get(inv(6)).unwrap().amount, 30);
    assert_eq!(w.player().weight.carried, 30 * POTION_WEIGHT);
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Move { serial: 1, .. }]
    ));
    job.done.send(Ok(())).unwrap();
}

/// Operation 1's refusals.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess
#[tokio::test]
async fn bag_to_inv_refusals_follow_the_official_order() {
    let mut w = wire().await;
    let in_bag = (bag(0, 2), potions(1, 40));
    let heavy = (
        bag(0, 3),
        ItemInstance::plain(ItemSerial(2), POTION, 300, 0),
    );
    let full: Vec<(SlotRef, ItemInstance)> = (0..32)
        .map(|i| (inv(i), arrows(100 + i64::from(i), 1)))
        .chain([(bag(0, 4), sword(9))])
        .collect();
    type Out = (
        Vec<(SlotRef, ItemInstance)>,
        i32,
        i32,
        i32,
        Vec<String>,
        bool,
    );
    let cases: Vec<Out> = vec![
        (vec![in_bag], 2, 0, 0, vec![], false),
        (vec![in_bag], 100, 0, 40, text(INDEX_NOT_CORRECT), true),
        (vec![in_bag], 2, 32, 40, text(INDEX_NOT_CORRECT), true),
        (vec![in_bag], 5, 0, 1, vec![], false),
        (vec![in_bag], 2, 0, 41, text(AMOUNT_NOT_EQUAL), false),
        (vec![in_bag], 2, 0, 39, text(AMOUNT_NOT_EQUAL), false),
        // 300 potions weigh 600 of the 500 the player carries at most.
        (vec![heavy], 3, 0, 300, text(TOO_HEAVY), false),
        // A single item and no free inventory slot.
        (full, 4, 0, 1, text(TOO_HEAVY), false),
        // The inventory holds a stack of the kind.
        (
            vec![in_bag, (inv(9), potions(3, 5))],
            2,
            0,
            40,
            text(SLOT_ERROR),
            false,
        ),
        // A filled target: another item, or a single item of the kind.
        (
            vec![in_bag, (inv(0), sword(3))],
            2,
            0,
            40,
            text(ITEM_NOT_EQUAL),
            false,
        ),
        (
            vec![(bag(0, 4), sword(4)), (inv(0), sword(3))],
            4,
            0,
            1,
            text(ONLY_EMPTY_SLOT),
            false,
        ),
    ];
    let mut malformed = 0.0;
    for (items, source, target, amount, expected, violation) in cases {
        w.set_items(&items);
        let before = w.state();
        let (answers, texts) = w
            .bag(&request(
                MmoBagInvOpr::BagtoToInv,
                0,
                source,
                target,
                amount,
            ))
            .await;
        let case = format!("{source} -> {target} x{amount}");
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

/// Phase 4 closing audit A-6 (P9-319): two bag-to-inventory moves sent in one tick, each light enough
/// alone, pass the compute check against the same weight; the apply phase judges the second again beside
/// the first one's weight and refuses it, so the player never carries more than its maximum (K99).
#[tokio::test]
async fn two_moves_out_of_bags_in_one_tick_never_pass_the_weight() {
    // Bag slot, inventory slot, pieces: 300 of the 500 each, either fits alone, both do not.
    const MOVED: [(u16, i32, u32); 2] = [(2, 6, 150), (3, 7, 300)];
    let mut w = wire().await;
    w.set_items(&[
        (bag(0, MOVED[0].0), potions(1, MOVED[0].2)),
        (bag(0, MOVED[1].0), arrows(2, MOVED[1].2)),
    ]);
    let weights = [
        u32::try_from(POTION_WEIGHT).unwrap() * MOVED[0].2,
        MOVED[1].2,
    ];
    let max = u32::try_from(MAX_WEIGHT).unwrap();
    assert!(
        weights.iter().all(|weight| *weight <= max) && weights[0] + weights[1] > max,
        "vacuum guard: each fits alone, both do not"
    );
    assert_eq!(
        w.player().weight.carried,
        0,
        "vacuum guard: nothing carried"
    );
    let calls: Vec<_> = MOVED
        .iter()
        .map(|(source, target, amount)| {
            call(
                &request(
                    MmoBagInvOpr::BagtoToInv,
                    0,
                    i32::from(*source),
                    *target,
                    i32::try_from(*amount).unwrap(),
                ),
                &udp::MODULAR_PLAYER_CHARACTER_C,
            )
        })
        .collect();
    let reliable = pawn::ServerBagProcessParams::INFO.reliable.unwrap_or(true);
    let mark = w.mark();
    let bunch = w.h.client.actor_calls(w.pawn, reliable, &calls);
    w.h.send(&[bunch]);
    assert_eq!(
        w.calls::<pawn::ClinetBagProcessParams>(mark).len(),
        1,
        "the first move is carried out"
    );
    let moved: Vec<u16> = MOVED
        .iter()
        .filter(|(_, target, _)| {
            w.player()
                .inventory
                .get(inv(u16::try_from(*target).unwrap()))
                .is_some()
        })
        .map(|(source, _, _)| *source)
        .collect();
    assert_eq!(moved, [MOVED[0].0], "only the first stack leaves its bag");
    assert!(
        w.player().inventory.get(bag(0, MOVED[1].0)).is_some(),
        "the second stays in its bag"
    );
    let carried = w.player().inventory.total_weight(&w.content.items).unwrap();
    assert_eq!(carried, weights[0]);
    assert!(carried <= max);
    assert_eq!(w.player().weight.carried, i32::try_from(carried).unwrap());
    let job = w.next_job();
    job.done.send(Ok(())).unwrap();
    w.no_job();
}
