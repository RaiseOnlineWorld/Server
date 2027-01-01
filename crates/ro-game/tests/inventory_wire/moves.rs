//! Moves, destroy, sort and refresh: the move request and its refusals, the stack rules of the
//! planner, the destroyed item and its log, the sort that keeps every serial and the full resend.

use super::*;

// ---------------------------------------------------------------- moves

/// c2s 0x30 moves, swaps and merges in one apply pass and is answered with s2c 0x30/0x01 carrying
/// both slots as they are now; an emptied slot is the official empty record (`SlotNumber` -1).
// covers: tcp:0x30:server_move_inventory_stack tcp:0x30:inventory_move_stack_result
#[tokio::test]
async fn move_request_moves_and_answers() {
    let mut w = wire().await;
    // A move into an empty slot.
    w.h.send_tcp(move_msg(7, 1));
    assert_eq!(
        w.state(),
        vec![(0, 1, POTION.0, 40), (7, 2, SWORD.0, 1)],
        "applied in the same tick"
    );
    let answers = move_results(&w.h.tcp.drain().await);
    assert_eq!(answers.len(), 1);
    let a = &answers[0];
    assert_eq!((a.new_slot_index, a.old_slot_index), (7, 1));
    assert_eq!(
        (
            a.new_slot_item_num,
            a.new_slot_amount,
            a.new_slot_slot_number
        ),
        (SWORD.0, 1, 7)
    );
    assert_eq!(a.new_slot_serial_num, 2, "a single item keeps its serial");
    assert_eq!(a.new_slot_duration, 100);
    assert_eq!(
        (
            a.old_slot_item_num,
            a.old_slot_amount,
            a.old_slot_serial_num,
            a.old_slot_slot_number
        ),
        (0, 0, 0, -1),
        "the emptied slot is the empty record"
    );
    // Written behind as one Rearrange with no economy row.
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Move { serial: 2, .. }]
    ));
    assert!(job.record.log.is_empty());
    job.done.send(Ok(())).unwrap();

    // A swap: both slots carry the other's item.
    w.h.send_tcp(move_msg(0, 7));
    assert_eq!(w.state(), vec![(0, 2, SWORD.0, 1), (7, 1, POTION.0, 40)]);
    let a = &move_results(&w.h.tcp.drain().await)[0];
    assert_eq!(
        (a.new_slot_item_num, a.old_slot_item_num),
        (SWORD.0, POTION.0)
    );
    assert_eq!((a.new_slot_slot_number, a.old_slot_slot_number), (0, 7));
    assert_eq!(
        a.old_slot_serial_num, 0,
        "a plain stack travels with serial 0"
    );
    assert_eq!(a.old_slot_amount, 40);
    w.next_job().done.send(Ok(())).unwrap();
}

/// The bare refreshes (s2c 0x30/0x00) among `msgs`: the answer of a refused move (RE-24).
pub fn refreshes(msgs: &[TcpMessage]) -> usize {
    msgs.iter()
        .filter(|m| matches!(m, TcpMessage::InventoryRefresh(_)))
        .count()
}

/// A move naming a slot outside the inventory is refused, answered with the bare refresh s2c
/// 0x30/0x00 (the client moved nothing before the answer: RE-24) and recorded as a malformed packet
/// (R-PROTO-7, R-SEC-3); nothing changes and nothing is written.
// covers: tcp:0x30:inventory_refresh
/// K398 (1): the official server answered every bag move of 2026-12-12 with s2c 0x30/0x01 and never with
/// `MoveInventoryStackClinet`. A move and a swap are answered by 0x30/0x01 only; no row of the `never_sent`
/// table reaches the client.
// covers: rpc:ModularPlayerCharacter_C.MoveInventoryStackClinet
#[tokio::test]
async fn moves_send_no_never_sent_record() {
    let unseen = crate::unsent::rows("K398", "");
    assert_eq!(unseen.len(), 23, "{unseen:?}");
    let mut w = wire().await;
    let mut tcp = Vec::new();
    for (new, old) in [(7, 1), (0, 7)] {
        w.h.send_tcp(move_msg(new, old));
        w.next_job().done.send(Ok(())).unwrap();
        tcp.extend(w.h.tcp.drain().await);
    }
    w.h.update();
    tcp.extend(w.h.tcp.drain().await);
    // Vacuum guards: both moves were answered, and the client read its pawn's channel.
    assert_eq!(move_results(&tcp).len(), 2);
    let seen = crate::unsent::Seen::read(&w.h, &tcp);
    assert!(
        seen.bunches_of(&ro_protocol::udp::MODULAR_PLAYER_CHARACTER_C) > 0,
        "{:?}",
        seen.bunches
    );
    let checked = seen.assert_none_never_sent();
    assert!(checked >= unseen.len(), "{checked}");
}

#[tokio::test]
async fn move_to_an_out_of_range_slot_is_refused_and_recorded() {
    let mut w = wire().await;
    let before = w.state();
    for (new, old) in [(32, 1), (-1, 1), (3, i32::MAX), (5, 5)] {
        let mark = w.mark();
        w.h.send_tcp(move_msg(new, old));
        assert_eq!(w.state(), before, "move {new} <- {old}");
        let answer = w.h.tcp.drain().await;
        assert_eq!(refreshes(&answer), 1, "move {new} <- {old}: {answer:?}");
        assert!(move_results(&answer).is_empty());
        assert!(
            w.calls::<pawn::MoveItemFailedParams>(mark).is_empty(),
            "the build never calls MoveItemFailed"
        );
    }
    w.no_job();
    assert_eq!(w.violations("malformed_packet"), 3.0, "three slots outside");
    assert_eq!(
        w.violations("unexpected_message"),
        1.0,
        "the same slot twice is refused by the planner"
    );
}

/// Two moves of one slot in one tick: the second is accepted in the compute phase, finds the slot empty
/// in apply, and is answered with the same bare refresh.
#[tokio::test]
async fn a_move_refused_in_apply_is_answered_with_the_refresh() {
    let mut w = wire().await;
    for msg in [move_msg(7, 1), move_msg(8, 1)] {
        w.h.inbound
            .try_send(ro_game::instance::InstanceInput::Tcp {
                character: w.h.character,
                admission: w.h.admission,
                msg,
            })
            .unwrap();
    }
    w.h.tick();
    assert_eq!(
        w.state(),
        vec![(0, 1, POTION.0, 40), (7, 2, SWORD.0, 1)],
        "the first move alone took place"
    );
    let answer = w.h.tcp.drain().await;
    assert_eq!(move_results(&answer).len(), 1, "{answer:?}");
    assert_eq!(refreshes(&answer), 1, "{answer:?}");
}

/// No inventory request splits or merges (the user, 2026-12-15: Rise splits and merges stacks only
/// at the bank, on a deposit or a withdrawal; `guessed`): c2s 0x30 onto a stack of the same kind is
/// refused, recorded (R-SEC-3, Low) and answered like every refused move, with s2c 0x30/0x00;
/// nothing is written.
// covers: tcp:0x30:server_move_inventory_stack
#[tokio::test]
async fn an_inventory_merge_is_refused_and_recorded() {
    let mut w = wire().await;
    for (source, target) in [(20, MAX_STACK - 9), (20, 30)] {
        w.set_items(&[(0, arrows(1, source)), (1, arrows(3, target))]);
        let before = w.state();
        w.h.send_tcp(move_msg(1, 0));
        assert_eq!(w.state(), before, "{source} onto {target}: nothing merged");
        let answer = w.h.tcp.drain().await;
        assert!(move_results(&answer).is_empty(), "no s2c 0x30/0x01");
        assert_eq!(refreshes(&answer), 1, "{source} onto {target}: {answer:?}");
        w.no_job();
    }
    assert_eq!(w.violations("unexpected_message"), 2.0, "both recorded");
}

/// The inventory still moves and swaps: a stack moves whole into an empty slot (c2s 0x30 has no
/// count, so it never splits), and two stacks of different items change places.
#[tokio::test]
async fn inventory_moves_and_swaps_of_stacks_stay_allowed() {
    let mut w = wire().await;
    w.set_items(&[(0, arrows(1, 20)), (1, potions(2, 30))]);
    w.h.send_tcp(move_msg(5, 0));
    assert_eq!(
        w.state(),
        vec![(1, 2, POTION.0, 30), (5, 1, ARROW.0, 20)],
        "the whole stack moved"
    );
    assert_eq!(move_results(&w.h.tcp.drain().await).len(), 1);
    w.next_job().done.send(Ok(())).unwrap();
    w.h.send_tcp(move_msg(1, 5));
    assert_eq!(
        w.state(),
        vec![(1, 1, ARROW.0, 20), (5, 2, POTION.0, 30)],
        "swapped"
    );
    assert_eq!(move_results(&w.h.tcp.drain().await).len(), 1);
    w.next_job().done.send(Ok(())).unwrap();
    assert_eq!(w.violations("unexpected_message"), 0.0);
}

/// The planner's merge and split stay for the bank (Phase 4: a deposit or a withdrawal) and follow
/// the stack rules: a merge stops at the stack maximum and leaves the rest, a whole merge empties
/// the source, a split keeps the total and gives the new stack a drawn serial, announced as a
/// change.
#[tokio::test]
async fn the_planner_merge_and_split_follow_the_stack_rules() {
    let mut w = wire().await;
    w.set_items(&[(0, arrows(1, 20)), (1, arrows(3, MAX_STACK - 9))]);
    w.start(
        TxnAction::Move {
            from: inv(0),
            to: inv(1),
        },
        TxnNotice::Changed,
    );
    assert_eq!(
        w.state(),
        vec![(0, 1, ARROW.0, 11), (1, 3, ARROW.0, MAX_STACK)],
        "the merge stops at the stack maximum and the rest stays"
    );
    w.next_job().done.send(Ok(())).unwrap();

    // A whole merge empties the source.
    w.set_items(&[(0, arrows(1, 20)), (1, arrows(3, 30))]);
    w.start(
        TxnAction::Move {
            from: inv(0),
            to: inv(1),
        },
        TxnNotice::Changed,
    );
    assert_eq!(w.state(), vec![(1, 3, ARROW.0, 50)]);
    w.next_job().done.send(Ok(())).unwrap();

    // The split: the total stays, the new stack gets the instance's serial.
    let mark = w.mark();
    w.start(
        TxnAction::Split {
            from: inv(1),
            to: inv(4),
            count: 15,
        },
        TxnNotice::Changed,
    );
    assert_eq!(
        w.state(),
        vec![(1, 3, ARROW.0, 35), (4, 5_000, ARROW.0, 15)]
    );
    let pushed = w.calls::<pawn::UpdateInventoryParams>(mark);
    assert_eq!(pushed.len(), 1, "a change no request names is pushed whole");
    assert_eq!(pushed[0].items_array.as_ref().unwrap().len(), 2);
    w.next_job().done.send(Ok(())).unwrap();
}

/// A change no request names tells every inventory slot it emptied with
/// `UpdateInventoryNativeRobItemClinet(slot, 0, IsRemove)`: `UpdateInventory` alone writes filled
/// slots only, so the client would go on showing the item that is gone
/// (`docs/phase-4/re-bank.md`). A slot that keeps or changes its item is told by the list.
// covers: rpc:ModularPlayerCharacter_C.UpdateInventoryNativeRobItemClinet rpc:ModularPlayerCharacter_C.UpdateInventory
#[tokio::test]
async fn a_change_no_request_names_empties_the_slots_of_the_client() {
    let mut w = wire().await;
    let cases = [
        (TxnAction::Destroy { at: inv(2) }, vec![2]),
        (
            TxnAction::Moves {
                moves: vec![(inv(0), inv(5)), (inv(1), inv(6))],
            },
            vec![0, 1],
        ),
        // Pieces leave a stack that stays; two items change places.
        (
            TxnAction::Use {
                at: inv(0),
                count: 3,
            },
            vec![],
        ),
        (
            TxnAction::Move {
                from: inv(0),
                to: inv(2),
            },
            vec![],
        ),
    ];
    for (action, emptied) in cases {
        w.set_items(&[(0, arrows(1, 20)), (1, sword(2)), (2, sword(3))]);
        let mark = w.mark();
        w.start(action.clone(), TxnNotice::Changed);
        let removed: Vec<(i32, Option<i32>, bool)> = w
            .calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark)
            .into_iter()
            .map(|r| (r.slot.unwrap_or(0), r.amount, r.is_remove))
            .collect();
        let expected: Vec<_> = emptied.into_iter().map(|slot| (slot, None, true)).collect();
        assert_eq!(removed, expected, "{action:?}");
        assert_eq!(
            w.calls::<pawn::UpdateInventoryParams>(mark).len(),
            1,
            "{action:?}: the list as before"
        );
        w.next_job().done.send(Ok(())).unwrap();
    }
}

// ---------------------------------------------------------------- destroy

/// `DestroyInventoryStack` removes the item, answers `DestroyInventoryStackClinet(true, slot)` and
/// traces the deletion like the client's `AddDeleteItemLogCPP` (serial, item, amount, kind).
// covers: rpc:ModularPlayerCharacter_C.DestroyInventoryStack rpc:ModularPlayerCharacter_C.DestroyInventoryStackClinet
#[tokio::test]
async fn destroy_removes_the_item_and_logs_it() {
    let mut w = wire().await;
    let (logs, _guard) = capture_logs();
    let mark = w.mark();
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(1) });
    assert_eq!(w.state(), vec![(0, 1, POTION.0, 40)]);
    let answers = w.calls::<pawn::DestroyInventoryStackClinetParams>(mark);
    assert_eq!(
        answers,
        vec![pawn::DestroyInventoryStackClinetParams {
            succes: true,
            slot: Some(1)
        }]
    );
    let lines = logs.lines("item destroyed");
    assert_eq!(lines.len(), 1, "{}", logs.text());
    for field in [
        "item_serial=2",
        "item_id=120010041",
        "amount=1",
        "delete_operation=DeleteOperationUserSelf",
    ] {
        assert!(lines[0].contains(field), "{field} in {}", lines[0]);
    }

    // Slot 0 (an absent parameter) and an empty slot: refused, nothing changes.
    let mark = w.mark();
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(5) });
    assert_eq!(
        w.calls::<pawn::DestroyInventoryStackClinetParams>(mark),
        vec![pawn::DestroyInventoryStackClinetParams {
            succes: false,
            slot: Some(5)
        }]
    );
    assert_eq!(w.state(), vec![(0, 1, POTION.0, 40)]);
    // A slot outside the inventory: a violation, no answer.
    let mark = w.mark();
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(40) });
    assert!(
        w.calls::<pawn::DestroyInventoryStackClinetParams>(mark)
            .is_empty()
    );
    assert_eq!(w.violations("malformed_packet"), 1.0);
}

/// A destroy is a Rearrange (D-1): its job writes no `game.economy_log` row and moves no gold
/// (`economy_log.md` decision 5, K133).
#[tokio::test]
async fn destroy_writes_no_economy_row() {
    let mut w = wire().await;
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: None });
    assert_eq!(
        w.state(),
        vec![(1, 2, SWORD.0, 1)],
        "an absent slot is slot 0"
    );
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Delete { serial: 1, .. }]
    ));
    assert!(job.record.log.is_empty(), "no economy row");
    assert!(job.record.gold.is_none(), "no gold");
    w.no_job();
}

/// K412 (1): a thrown-away item joins the item recovery list in the deletion's own transaction, whole, for a
/// flat 1,000,000 gold; a stackable item (the potions) is never kept (official forum F 31073).
#[tokio::test]
async fn a_destroy_keeps_the_thrown_away_item_and_a_stackable_destroy_keeps_nothing() {
    use ro_db::{RecoverableSource, RecoveryWrite};
    let mut w = wire().await;
    // Slot 1: the sword.
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(1) });
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Delete { serial: 2, .. }]
    ));
    let Some(RecoveryWrite::Keep(kept)) = &job.record.recovery else {
        panic!("the deletion keeps nothing: {:?}", job.record.recovery);
    };
    let rows: Vec<_> = kept
        .iter()
        .map(|kept| {
            (
                kept.source,
                kept.item.serial,
                kept.item.item_id,
                kept.item.amount,
                kept.item.duration,
                kept.sale_price,
                kept.price,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [(
            RecoverableSource::ThrownAway,
            2,
            SWORD.0,
            1,
            100,
            0,
            1_000_000
        )]
    );
    assert!(job.record.log.is_empty(), "still no economy row");
    assert!(job.record.gold.is_none(), "still no gold");
    job.done.send(Ok(())).unwrap();
    w.h.tick();
    w.no_job();

    // Slot 0: the potions, stackable.
    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(0) });
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Delete { serial: 1, .. }]
    ));
    assert_eq!(
        job.record.recovery, None,
        "a stackable deletion keeps nothing"
    );
}

// ---------------------------------------------------------------- sort and refresh

/// `InventorySortServer` packs the inventory into its first slots by item number, keeping every
/// serial with its item and amount, and answers `UpdateSortInventory` with the whole layout.
// covers: rpc:ModularPlayerCharacter_C.InventorySortServer rpc:ModularPlayerCharacter_C.UpdateSortInventory
#[tokio::test]
async fn sort_keeps_every_serial() {
    let mut w = wire().await;
    w.set_items(&[
        (2, potions(1, 40)),
        (5, sword(2)),
        (9, arrows(3, 7)),
        (11, potions(4, 3)),
    ]);
    let mut before: Vec<_> = w.state().iter().map(|s| (s.1, s.2, s.3)).collect();
    let mark = w.mark();
    w.pawn_rpc(&pawn::InventorySortServerParams {});
    let after = w.state();
    assert_eq!(
        after.iter().map(|s| s.0).collect::<Vec<_>>(),
        vec![0, 1, 2, 3],
        "the first slots"
    );
    assert_eq!(
        after.iter().map(|s| s.2).collect::<Vec<_>>(),
        vec![SWORD.0, POTION.0, POTION.0, ARROW.0],
        "by item number"
    );
    let mut kept: Vec<_> = after.iter().map(|s| (s.1, s.2, s.3)).collect();
    before.sort_unstable();
    kept.sort_unstable();
    assert_eq!(kept, before, "every serial keeps its item and amount");
    let answer = w.calls::<pawn::UpdateSortInventoryParams>(mark);
    assert_eq!(answer.len(), 1);
    let slots: Vec<_> = answer[0]
        .new_inventory
        .as_ref()
        .unwrap()
        .iter()
        .map(|s| (s.slot_number, s.item_num))
        .collect();
    assert_eq!(
        slots,
        vec![(0, SWORD.0), (1, POTION.0), (2, POTION.0), (3, ARROW.0)]
    );
    w.next_job().done.send(Ok(())).unwrap();

    // Sorted already: answered at once, nothing is written.
    let mark = w.mark();
    w.pawn_rpc(&pawn::InventorySortServerParams {});
    assert_eq!(w.calls::<pawn::UpdateSortInventoryParams>(mark).len(), 1);
    w.no_job();
}

/// `InventoryYenileServer` resends the whole inventory (`UpdateInventory`) and s2c 0x30/0x00 for
/// the client's redraw; nothing changes.
// covers: rpc:ModularPlayerCharacter_C.InventoryYenileServer rpc:ModularPlayerCharacter_C.UpdateInventory tcp:0x30:inventory_refresh
#[tokio::test]
async fn refresh_resends_the_full_inventory() {
    let mut w = wire().await;
    let mark = w.mark();
    w.pawn_rpc(&pawn::InventoryYenileServerParams {});
    let sent = w.calls::<pawn::UpdateInventoryParams>(mark);
    assert_eq!(sent.len(), 1);
    let items: Vec<_> = sent[0]
        .items_array
        .as_ref()
        .unwrap()
        .iter()
        .map(|s| (s.slot_number, s.item_num, s.amount, s.serial_num))
        .collect();
    assert_eq!(
        items,
        vec![(0, POTION.0, 40, 0), (1, SWORD.0, 1, 2)],
        "every filled slot, a plain stack with serial 0"
    );
    let tcp = w.h.tcp.drain().await;
    assert!(
        tcp.contains(&TcpMessage::InventoryRefresh(InventoryRefresh {})),
        "{tcp:?}"
    );
    w.no_job();
}
