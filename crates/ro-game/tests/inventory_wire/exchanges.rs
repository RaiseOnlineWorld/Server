//! Receive and exchanges: the full inventory, a request during a pending exchange, the announcement
//! after the commit and the anti-dupe rules of a noticed exchange.

use super::moves::refreshes;
use super::*;

// ---------------------------------------------------------------- receive and exchanges

/// A receive into a full inventory is refused by the planner (no room, or the weight limit) and
/// answered with `InventoryFullError`; nothing changes.
// covers: rpc:ModularPlayerCharacter_C.InventoryFullError
#[tokio::test]
async fn receive_into_a_full_inventory_answers_inventory_full_error() {
    let mut w = wire().await;
    let full: Vec<(u16, ItemInstance)> =
        (0..32u16).map(|i| (i, sword(100 + i64::from(i)))).collect();
    w.set_items(&full);
    w.h.instance.player_mut(w.h.viewer).unwrap().weight.maximum = 10_000;
    let player = w.player().clone();
    let refused = plan(
        &player.inventory,
        player.gold,
        &w.content.items,
        &w.limits(),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: buy(NewItem::plain(SWORD, 1, 100), 10),
        },
    )
    .unwrap_err();
    assert_eq!(refused, TxnError::NoRoom);
    let answer = inventory_full(refused).unwrap();
    assert!(inventory_full(TxnError::NotEnoughGold).is_none());
    assert!(inventory_full(TxnError::Overweight).is_some());
    let (viewer, mark) = (w.h.viewer, w.mark());
    w.apply(vec![Effect::SendItemRpc {
        player: viewer,
        call: ItemCall::InventoryFull(answer.clone()),
    }]);
    assert_eq!(
        w.calls::<pawn::InventoryFullErrorParams>(mark),
        vec![answer]
    );
    assert_eq!(w.state().len(), 32);
    w.no_job();
}

/// A request that touches a slot of a pending exchange is refused and answered with its refusal:
/// a move with s2c 0x30/0x00, a destroy with `DestroyInventoryStackClinet(false)`, a sort with
/// the unchanged layout; nothing changes and nothing is written (anti-dupe, spec 11.4). The client
/// cannot see the lock, so the refusal records no violation.
#[tokio::test]
async fn request_during_a_pending_exchange_is_refused() {
    let mut w = wire().await;
    w.start(sell(inv(0), 10, 50), TxnNotice::Rob);
    let sale = w.next_job();
    let before = w.state();
    assert!(w.player().inventory.is_locked(inv(0)));

    let _ = w.h.tcp.drain().await;
    w.h.send_tcp(move_msg(5, 0));
    assert_eq!(refreshes(&w.h.tcp.drain().await), 1);
    w.h.send_tcp(move_msg(0, 1));
    assert_eq!(
        refreshes(&w.h.tcp.drain().await),
        1,
        "the locked slot is no target either"
    );
    let mark = w.mark();
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: None });
    assert_eq!(
        w.calls::<pawn::DestroyInventoryStackClinetParams>(mark),
        vec![pawn::DestroyInventoryStackClinetParams {
            succes: false,
            // Slot 0 is not sent (the engine's send rule).
            slot: None
        }]
    );
    let mark = w.mark();
    w.pawn_rpc(&pawn::InventorySortServerParams {});
    let sorted = w.calls::<pawn::UpdateSortInventoryParams>(mark);
    assert_eq!(sorted.len(), 1, "the unchanged layout");
    assert_eq!(w.state(), before);
    assert!(move_results(&w.h.tcp.drain().await).is_empty());
    w.no_job();
    assert_eq!(
        w.violations("unexpected_message"),
        0.0,
        "a lock is the server's: refusing it is normal play, no violation"
    );

    // The sale commits: its stack lost 10 pieces.
    let mark = w.mark();
    sale.done.send(Ok(())).unwrap();
    w.h.tick();
    assert_eq!(w.state()[0], (0, 1, POTION.0, 30));
    assert_eq!(
        w.calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark),
        vec![pawn::UpdateInventoryNativeRobItemClinetParams {
            slot: None,
            amount: Some(30),
            is_remove: false
        }]
    );
}

/// The receive notice of an exchange (Tasks 23, 30, 32; Phase 4 Task 29): `ClientReceiveLoot` for
/// the slot it filled, then `UpdateInventoryNativeGiveItem` with the changed slots, are sent only
/// once the commit arrives, never before.
// covers: rpc:ModularPlayerCharacter_C.UpdateInventoryNativeGiveItem
#[tokio::test]
async fn a_received_item_is_announced_only_after_its_commit() {
    let mut w = wire().await;
    let mark = w.mark();
    w.start(
        buy(NewItem::plain(POTION, 5, 0), 20),
        TxnNotice::Give {
            item: POTION,
            amount: 5,
        },
    );
    let purchase = w.next_job();
    w.h.tick();
    assert!(
        w.calls::<pawn::UpdateInventoryNativeGiveItemParams>(mark)
            .is_empty(),
        "nothing before the commit"
    );
    assert!(
        w.calls::<pawn::ClientReceiveLootParams>(mark).is_empty(),
        "no slot record before the commit"
    );
    assert_eq!(w.state()[0], (0, 1, POTION.0, 40));
    purchase.done.send(Ok(())).unwrap();
    w.h.tick();
    assert_eq!(w.state()[0], (0, 1, POTION.0, 45));
    let given = w.calls::<pawn::UpdateInventoryNativeGiveItemParams>(mark);
    assert_eq!(given.len(), 1);
    let list: Vec<_> = given[0]
        .change_inventtiry_list
        .as_ref()
        .unwrap()
        .iter()
        .map(|s| (s.slot_number, s.item_num, s.amount))
        .collect();
    assert_eq!(list, vec![(0, POTION.0, 45)]);
    let slots: Vec<_> = w
        .calls::<pawn::ClientReceiveLootParams>(mark)
        .iter()
        .map(|call| {
            let s = call.new_item.as_ref().unwrap();
            (s.slot_number, s.item_num, s.amount, call.picket)
        })
        .collect();
    assert_eq!(
        slots,
        vec![(0, POTION.0, 45, false)],
        "the slot as it is now"
    );
    assert_eq!(
        (given[0].item_num, given[0].amount),
        (Some(POTION.0), Some(5))
    );
    let weight = weight_pushes(&w.h.tcp.drain().await);
    assert_eq!(weight.len(), 1, "the weight push follows the commit");
}

/// Anti-dupe (spec 11.4, K145) on the noticed exchange path: a refused commit changes nothing and
/// announces nothing; an unknown outcome disconnects the player without an answer; a pending one
/// holds the handover until its reply.
#[tokio::test]
async fn a_noticed_exchange_keeps_the_anti_dupe_rules() {
    // A refused commit.
    let mut w = wire().await;
    let before = w.state();
    let mark = w.mark();
    w.start(
        buy(NewItem::plain(POTION, 5, 0), 20),
        TxnNotice::Give {
            item: POTION,
            amount: 5,
        },
    );
    w.next_job()
        .done
        .send(Err(ro_game::item::ItemTxnFailure::Conflict))
        .unwrap();
    w.h.tick();
    assert_eq!(
        w.state(),
        before,
        "nothing of a refused exchange is applied"
    );
    assert!(!w.player().inventory.has_locks());
    assert!(
        w.calls::<pawn::UpdateInventoryNativeGiveItemParams>(mark)
            .is_empty()
    );
    assert_eq!(w.player().gold, Gold(100));

    // An unknown outcome: the player is disconnected, nothing is announced.
    let mark = w.mark();
    w.start(sell(inv(0), 10, 50), TxnNotice::Rob);
    w.next_job()
        .done
        .send(Err(ro_game::item::ItemTxnFailure::OutcomeUnknown))
        .unwrap();
    w.h.tick();
    assert_eq!(w.h.instance.player_count(), 0, "disconnected");
    assert!(
        w.calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark)
            .is_empty()
    );

    // A pending exchange holds the handover.
    let mut w = wire().await;
    w.start(sell(inv(0), 10, 50), TxnNotice::Rob);
    let sale = w.next_job();
    w.h.input(InstanceInput::PlayerLeave {
        character: w.h.character,
        admission: w.h.admission,
        reason: LeaveReason::Transfer,
    });
    assert_eq!(
        w.h.instance.player_count(),
        1,
        "the handover waits for the reply"
    );
    // A request of the leaving player starts nothing.
    w.h.send_tcp(move_msg(7, 1));
    assert_eq!(w.player().inventory.get(inv(7)), None);
    sale.done.send(Ok(())).unwrap();
    w.h.tick();
    w.h.tick();
    assert_eq!(w.h.instance.player_count(), 0, "it leaves after the reply");
}
