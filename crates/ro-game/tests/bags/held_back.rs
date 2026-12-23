//! What a pending exchange holds back, seen by the handler itself: the busy check hides these cases
//! from a request, so the handler is called with a player whose slots are locked and whose weight is
//! reserved but that has no pending exchange.

use ro_game::effect::Effect;
use ro_game::item::bag::{BagRequest, bag_process};
use ro_game::item::{TxnAction, TxnId, TxnRequest, plan};
use ro_protocol::enums::{EquipmentType, MmoBagInvOpr};

use super::*;

/// Runs `ask` for the player with `locked` held and `weight_in` reserved.
fn handle(w: &Wire, ask: &BagRequest, locked: Option<SlotRef>, weight_in: u32) -> Vec<Effect> {
    let limits = w.h.instance.txn_limits(w.h.viewer).unwrap();
    let mut player = w.player().clone();
    // Any transaction that touches the slot locks it; a worn sword stands for "no bag slot".
    let at = locked.unwrap_or(worn(EquipmentType::WeaponRight));
    if locked.is_none() {
        player.inventory.place(at, sword(99), false).unwrap();
    }
    let txn = plan(
        &player.inventory,
        player.gold,
        &w.content.items,
        &limits,
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Destroy { at },
        },
    )
    .unwrap();
    player.inventory.lock(&txn, weight_in).unwrap();
    assert!(!player.is_busy(), "the busy check does not decide");
    bag_process(&player, w.h.viewer, ask, &w.content.items, &limits, w.now())
}

fn is_planned(effects: &[Effect]) -> bool {
    matches!(effects, [Effect::ItemTxnNoticed { .. }])
}

/// No operation takes or fills a locked slot, and none answers: the client cannot see the lock.
#[tokio::test]
async fn a_locked_slot_is_neither_taken_nor_filled() {
    let mut w = wire().await;
    let tab = tab0_bag(&w);
    w.set_items(&[
        (inv(0), potions(1, 40)),
        (inv(1), arrows(2, 7)),
        (inv(2), expansion(3, MATERIAL_BAG)),
        (bag(0, 3), potions(4, 5)),
        (bag(0, 4), arrows(5, 6)),
        tab,
    ]);
    for (opr, source, target, amount, slots) in [
        (MmoBagInvOpr::BagToBag, 3, 4, 0, vec![bag(0, 3), bag(0, 4)]),
        (MmoBagInvOpr::BagtoToInv, 3, 0, 5, vec![bag(0, 3), inv(0)]),
        (MmoBagInvOpr::InvToBag, 1, 4, 7, vec![inv(1), bag(0, 4)]),
        (MmoBagInvOpr::BagItemInit, 2, 0, 0, vec![inv(2)]),
    ] {
        let ask = BagRequest::of(&request(opr, 0, source, target, amount));
        for at in slots {
            let effects = handle(&w, &ask, Some(at), 0);
            assert!(
                effects.is_empty(),
                "{opr:?} with {at:?} locked: {effects:?}"
            );
        }
        assert!(
            is_planned(&handle(&w, &ask, None, 0)),
            "vacuum guard: {opr:?} is planned without the lock"
        );
    }
}

/// A locked source of operation 2 is ignored before the amount is looked at (the official handler
/// reads the waiting-process flag first), so a wrong amount gets no text either.
#[tokio::test]
async fn a_locked_source_is_ignored_before_its_amount_is_checked() {
    let mut w = wire().await;
    let tab = tab0_bag(&w);
    w.set_items(&[(inv(1), arrows(2, 7)), tab]);
    let ask = BagRequest::of(&request(MmoBagInvOpr::InvToBag, 0, 1, 4, 6));
    assert!(handle(&w, &ask, Some(inv(1)), 0).is_empty());
    assert!(
        matches!(handle(&w, &ask, None, 0)[..], [Effect::SendTcp { .. }]),
        "vacuum guard: without the lock the amount is refused with its text"
    );
}

/// Operation 1 counts the weight a pending exchange reserved: 40 potions weigh 80, the player
/// carries at most 500.
#[tokio::test]
async fn the_reserved_weight_counts_when_a_stack_leaves_a_bag() {
    let mut w = wire().await;
    w.set_items(&[(bag(0, 3), potions(1, 40))]);
    let ask = BagRequest::of(&request(MmoBagInvOpr::BagtoToInv, 0, 3, 0, 40));
    // The sword that carries the lock weighs 30.
    assert!(
        is_planned(&handle(&w, &ask, None, 390)),
        "390 + 30 + 80 fits"
    );
    let effects = handle(&w, &ask, None, 391);
    let [Effect::SendTcp { msg, .. }] = &effects[..] else {
        panic!("one text: {effects:?}");
    };
    assert_eq!(texts(std::slice::from_ref(msg)), text(TOO_HEAVY));
}
