//! K173 (1): consumable uses kept in memory and carried by the item transactions.

use super::*;

fn decrement(serial: i64, index: i32, by: i32) -> ro_db::ItemDecrement {
    ro_db::ItemDecrement {
        at: place(index),
        serial,
        by,
    }
}

/// K173 (1): a cast's item (a potion's use, an arrow release) is taken from its stack in memory at
/// once and queues no job; the pieces wait in the player's ledger, one entry per stack.
#[test]
fn a_consumables_use_is_kept_in_memory_and_queues_no_job() {
    let mut w = world();
    for _ in 0..3 {
        w.land_item(POTION, 1, Some(inv(0)));
    }
    w.land_item(POTION, 2, None);
    assert_eq!(w.state(), (100, vec![(0, 1, 35), (1, 2, 1)]));
    w.no_job();
    assert_eq!(w.kept(), [(1, 0, 5)]);
    // The carried weight followed the change (K99).
    assert_eq!(w.player().weight.carried, 35 * POTION_WEIGHT + SWORD_WEIGHT);
    // A use the stack cannot pay changes nothing.
    w.land_item(POTION, 36, Some(inv(0)));
    assert_eq!(w.state(), (100, vec![(0, 1, 35), (1, 2, 1)]));
    assert_eq!(w.kept(), [(1, 0, 5)]);
}

/// K173 (1): an item transaction that touches a stack with pieces used in memory carries them
/// first (the Exchange's sale, a Rearrange's move, a queued Consume of the same stack); one that
/// does not touch it carries nothing. The sale's own condition is the count memory holds.
#[test]
fn an_item_transaction_carries_the_pieces_used_from_the_stacks_it_touches() {
    let mut w = world();
    w.land_item(POTION, 5, Some(inv(0)));
    // A purchase into an empty slot does not touch the stack.
    w.start(buy(new_sword(), 10, 7));
    let purchase = w.next_job();
    assert!(purchase.record.carried.is_empty(), "{:?}", purchase.record);
    assert_eq!(w.kept(), [(1, 0, 5)]);
    purchase.done.send(Ok(())).unwrap();
    w.tick();

    // The sale of 10 of the 35 carries the 5 first, then sets 35 → 25.
    w.start(sell(inv(0), 10, 50));
    let sale = w.next_job();
    assert_eq!(sale.record.carried, [decrement(1, 0, 5)]);
    assert!(
        matches!(
            sale.record.ops[..],
            [ItemOpRecord::SetAmount {
                serial: 1,
                from: 35,
                to: 25,
                ..
            }]
        ),
        "{:?}",
        sale.record.ops
    );
    assert!(w.kept().is_empty());
    assert_eq!(w.player().consumed().in_flight().count(), 1);
    sale.done.send(Ok(())).unwrap();
    w.tick();
    assert!(w.player().consumed().is_empty(), "the commit wrote them");
    assert_eq!(w.state(), (140, vec![(0, 1, 25), (1, 2, 1), (2, 5_000, 1)]));

    // A move of the stack carries what was used since.
    w.land_item(POTION, 2, None);
    w.start(TxnAction::Move {
        from: inv(0),
        to: inv(7),
    });
    let moved = w.next_job();
    assert_eq!(moved.record.carried, [decrement(1, 0, 2)]);
    assert!(matches!(
        moved.record.ops[..],
        [ItemOpRecord::Move { serial: 1, .. }]
    ));
    moved.done.send(Ok(())).unwrap();
    w.tick();

    // A queued Consume of the same stack (a revive stone's, a reset item's) carries it as well.
    w.land_item(POTION, 1, Some(inv(7)));
    w.start(TxnAction::Use {
        at: inv(7),
        count: 1,
    });
    let used = w.next_job();
    assert_eq!(used.record.carried, [decrement(1, 7, 1)]);
    assert!(matches!(
        used.record.ops[..],
        [ItemOpRecord::Decrement {
            serial: 1,
            by: 1,
            ..
        }]
    ));
    assert!(w.kept().is_empty());
    assert_eq!(w.state(), (140, vec![(1, 2, 1), (2, 5_000, 1), (7, 1, 21)]));
}

/// K173 (1), the emptied stack: its slot is free in memory, and a purchase into it carries the old
/// serial's pieces first (the database removes its row before the new item takes the slot); they
/// are never taken from the new item.
#[test]
fn an_emptied_stack_is_carried_by_the_purchase_into_its_slot() {
    let mut w = world();
    w.land_item(POTION, 40, Some(inv(0)));
    assert_eq!(w.state(), (100, vec![(1, 2, 1)]));
    assert_eq!(w.kept(), [(1, 0, 40)]);
    w.start(buy(new_potions(3), 6, 7));
    let purchase = w.next_job();
    assert_eq!(purchase.record.carried, [decrement(1, 0, 40)]);
    assert!(
        matches!(
            purchase.record.ops[..],
            [ItemOpRecord::Create { at, ref item }]
                if at == place(0) && item.serial == 5_000 && item.amount == 3
        ),
        "{:?}",
        purchase.record.ops
    );
    // The carried slot is locked with the purchase: nothing else enters it meanwhile.
    assert!(w.player().inventory.is_locked(inv(0)));
    purchase.done.send(Ok(())).unwrap();
    w.tick();
    assert_eq!(w.state(), (94, vec![(0, 5_000, 3), (1, 2, 1)]));
    assert!(w.player().consumed().is_empty());
}

/// K173 (1): an exchange the database refuses gives the pieces it carried back, so the next write
/// (here a move of the stack) carries them with the uses made since.
#[test]
fn a_refused_exchange_gives_its_carried_pieces_back_to_the_next_write() {
    let mut w = world();
    w.land_item(POTION, 4, Some(inv(0)));
    w.start(sell(inv(0), 10, 50));
    let sale = w.next_job();
    assert_eq!(sale.record.carried, [decrement(1, 0, 4)]);
    // Locked while it waits: the stack cannot be used.
    w.land_item(POTION, 1, Some(inv(0)));
    assert_eq!(w.state(), (100, vec![(0, 1, 36), (1, 2, 1)]));
    sale.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    w.tick();
    assert_eq!(w.kept(), [(1, 0, 4)], "given back");
    assert_eq!(w.state(), (100, vec![(0, 1, 36), (1, 2, 1)]));
    w.land_item(POTION, 1, Some(inv(0)));
    w.start(TxnAction::Move {
        from: inv(0),
        to: inv(7),
    });
    let moved = w.next_job();
    assert_eq!(moved.record.carried, [decrement(1, 0, 5)]);
    assert!(w.kept().is_empty());
}

/// K173 (1), the database is unreachable: uses go on in memory, one ledger entry per stack however
/// many uses, nothing queued per use and no panic.
#[tokio::test(start_paused = true)]
async fn uses_while_the_database_is_unreachable_stay_one_entry_per_stack() {
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let accounts = Arc::new(ro_db::MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(ro_db::MemCharacterRepo::new(accounts, clock.clone()));
    let (persist, _writer) = ro_game::persist::spawn_writer(
        characters,
        Arc::new(Unreachable),
        ro_game::persist::PersistConfig::default(),
        clock as Arc<dyn Clock>,
    );
    let (_unused, jobs) = mpsc::channel(1);
    let mut w = world_on(persist.clone(), jobs);
    w.start(TxnAction::Use {
        at: inv(0),
        count: 1,
    });
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert!(persist.is_degraded(), "precondition: the outage is known");
    for _ in 0..30 {
        w.land_item(POTION, 1, None);
        w.tick();
    }
    assert_eq!(w.state(), (100, vec![(0, 1, 9), (1, 2, 1)]));
    assert_eq!(w.kept(), [(1, 0, 30)]);
}

/// K173 (1), fix round 1 I-3: an exchange the full queue refuses gives the pieces it took back to
/// the ledger (and its locks), so the next write that touches the stack carries them.
#[test]
fn an_exchange_the_queue_refuses_gives_its_carried_pieces_back() {
    let mut w = world_with_queue(1);
    w.land_item(POTION, 4, Some(inv(0)));
    // A move of the sword fills the queue; it touches no slot of the potions.
    w.start(TxnAction::Move {
        from: inv(1),
        to: inv(7),
    });
    w.start(sell(inv(0), 10, 50));
    assert!(
        !w.player().has_pending_txn(),
        "the full queue refused the sale"
    );
    assert!(!w.player().inventory.has_locks());
    assert_eq!(w.kept(), [(1, 0, 4)], "given back");
    let filler = w.next_job();
    assert!(filler.record.carried.is_empty());
    w.no_job();
    w.start(TxnAction::Move {
        from: inv(0),
        to: inv(8),
    });
    assert_eq!(w.next_job().record.carried, [decrement(1, 0, 4)]);
    assert!(w.kept().is_empty());
}

/// K173 (1), fix round 1 I-3: a write-behind change the full queue refuses changes nothing and
/// gives the pieces it took back, so the next write that touches the stack carries them.
#[test]
fn a_write_behind_change_the_queue_refuses_gives_its_carried_pieces_back() {
    let mut w = world_with_queue(1);
    w.land_item(POTION, 4, Some(inv(0)));
    w.start(TxnAction::Move {
        from: inv(1),
        to: inv(7),
    });
    w.start(TxnAction::Move {
        from: inv(0),
        to: inv(8),
    });
    assert_eq!(
        w.state(),
        (100, vec![(0, 1, 36), (7, 2, 1)]),
        "the refused move changed nothing"
    );
    assert_eq!(w.kept(), [(1, 0, 4)], "given back");
    let filler = w.next_job();
    assert!(filler.record.carried.is_empty());
    w.start(TxnAction::Move {
        from: inv(0),
        to: inv(8),
    });
    assert_eq!(w.next_job().record.carried, [decrement(1, 0, 4)]);
    assert!(w.kept().is_empty());
}
