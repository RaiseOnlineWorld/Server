//! Fix round 1 (Task 15 review): unknown commit outcomes, exchanges applied whole, picked-up
//! serials, sales of gone pieces, the unreachable database and the stored-item names.

use super::*;

// ---------------------------------------------------------------- fix round 1 (Task 15 review)

/// A `tracing` writer that keeps every line (the instance logs on the test's thread).
#[derive(Clone, Default)]
pub(super) struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    /// The lines at `level` that contain `text`.
    pub(super) fn lines(&self, level: &str, text: &str) -> Vec<String> {
        self.text()
            .lines()
            .filter(|l| l.contains(level) && l.contains(text))
            .map(str::to_owned)
            .collect()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Installs a thread-local subscriber that captures every line.
pub(super) fn capture_logs() -> (Captured, tracing::subscriber::DefaultGuard) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    (captured, tracing::subscriber::set_default(subscriber))
}

/// Review C1: when the database may hold a transaction although no commit was reported (its
/// commit failed, or the writer ended first), memory can follow neither way. The player is
/// disconnected in both commit classes, so its next entry loads what the database decided.
#[test]
fn an_unknown_commit_outcome_disconnects_the_player() {
    let (logs, _guard) = capture_logs();
    // A pending exchange.
    let mut w = world();
    w.start(sell(inv(0), 10, 50));
    w.next_job()
        .done
        .send(Err(ItemTxnFailure::OutcomeUnknown))
        .unwrap();
    w.tick();
    assert_eq!(
        w.instance.player_count(),
        0,
        "an exchange with an unknown outcome is neither applied nor released"
    );
    assert_eq!(
        logs.lines("ERROR", "the outcome of the transaction is unknown")
            .len(),
        1,
        "{}",
        logs.text()
    );

    // A write-behind change.
    let mut w = world();
    w.start(TxnAction::Use {
        at: inv(0),
        count: 1,
    });
    w.next_job()
        .done
        .send(Err(ItemTxnFailure::OutcomeUnknown))
        .unwrap();
    w.tick();
    assert_eq!(w.instance.player_count(), 0);

    // A writer that ends without an answer: the outcome is unknown as well.
    let mut w = world();
    w.start(sell(inv(0), 10, 50));
    drop(w.next_job());
    w.tick();
    assert_eq!(w.instance.player_count(), 0);
    assert_eq!(
        logs.lines("ERROR", "the persistence writer is gone").len(),
        1,
        "{}",
        logs.text()
    );
}

/// Review I1: one exchange that receives the same stackable kind twice (two lots of one item, a
/// loot box with two entries of it). The first lot makes a new stack, the second fills it; at
/// apply the drawn serial reaches both ops and the reserved weight counts both lots.
#[test]
fn an_exchange_that_receives_one_kind_twice_is_applied_whole() {
    let mut w = world();
    let two_lots = TxnAction::Exchange(Exchange {
        receive: vec![
            Receive::New(NewItem::plain(ARROW, 5, 0)),
            Receive::New(NewItem::plain(ARROW, 7, 0)),
        ],
        give: Vec::new(),
        gold_delta: -12,
        reason: EconomyReason::ItemGain(EGiveItemType::NpcShop),
        counterpart: Counterpart::Npc(NpcId(7)),
    });
    let player = w.player();
    let txn = plan(
        &player.inventory,
        player.gold,
        &w.content.items,
        &LIMITS,
        request(two_lots),
    )
    .unwrap();
    assert_eq!(
        txn.ops(),
        [
            ItemOp::Create {
                at: inv(2),
                instance: ItemInstance::plain(ItemSerial(FIRST_DRAFT), ARROW, 5, 0)
            },
            ItemOp::SetAmount {
                at: inv(2),
                serial: ItemSerial(FIRST_DRAFT),
                from: 5,
                to: 12
            }
        ]
    );
    assert_eq!(
        txn.weight_in(&player.inventory, &w.content.items),
        12,
        "twelve arrows of weight 1, the second lot read from the stack the first one made"
    );
    w.propose(txn);
    let job = w.next_job();
    assert!(
        matches!(
            job.record.ops[..],
            [
                ItemOpRecord::Create { ref item, .. },
                ItemOpRecord::SetAmount { serial: 5_000, from: 5, to: 12, .. }
            ] if item.serial == 5_000 && item.amount == 5
        ),
        "{:?}",
        job.record.ops
    );
    assert_eq!(w.player().inventory.reserve().weight_in, 12);
    job.done.send(Ok(())).unwrap();
    w.tick();
    assert_eq!(w.state(), (88, vec![(0, 1, 40), (1, 2, 1), (2, 5_000, 12)]));
    assert!(!w.player().inventory.has_locks());
}

/// Review I2: an item that exists already (one another player gives) is inserted
/// again with its own serial and is never merged into a stack, so the primary key refuses a
/// second copy. A taken serial is then a dupe attempt: refused, logged at `error`, never drawn
/// again. A new item keeps the redraw (`a_taken_serial_is_drawn_again_once`).
#[test]
fn an_item_taken_over_keeps_its_serial_and_a_taken_one_is_a_dupe_attempt() {
    let (logs, _guard) = capture_logs();
    let mut w = world();
    let before = w.state();
    // The player's potion stack in slot 0 has room; the stack taken over still takes a free slot.
    let player = w.player();
    let txn = plan(
        &player.inventory,
        player.gold,
        &w.content.items,
        &LIMITS,
        request(take_over(potions(777, 5))),
    )
    .unwrap();
    assert_eq!(
        txn.ops(),
        [ItemOp::Reinsert {
            at: inv(2),
            instance: potions(777, 5)
        }]
    );
    w.propose(txn);
    let job = w.next_job();
    assert!(
        matches!(
            job.record.ops[..],
            [ItemOpRecord::Create { ref item, at }]
                if item.serial == 777 && item.amount == 5 && at.slot_number == 2
        ),
        "the serial is kept, not drawn: {:?}",
        job.record.ops
    );
    job.done
        .send(Err(ItemTxnFailure::SerialTaken(ItemSerial(777))))
        .unwrap();
    w.tick();
    w.no_job();
    assert!(!w.player().has_pending_txn());
    assert!(!w.player().inventory.has_locks());
    assert_eq!(w.state(), before);
    assert_eq!(w.instance.player_count(), 1);
    assert_eq!(
        logs.lines("ERROR", "dupe attempt").len(),
        1,
        "{}",
        logs.text()
    );

    // An item the player holds cannot be inserted again.
    let content = content();
    let bag = inventory(&[(0, potions(1, 40))], &content);
    assert_eq!(
        refused(&bag, 0, &content, take_over(potions(1, 5))),
        TxnError::InvalidSerial
    );
}

/// Review I3: a sale of a whole stack is priced for the pieces it read. When another change of
/// the same tick took pieces first, the sale no longer fits: it is refused at apply instead of
/// paying for pieces that are gone.
#[test]
fn a_sale_of_pieces_that_are_gone_at_apply_is_refused() {
    let mut w = world();
    let player = w.player();
    let plan_now = |action| {
        plan(
            &player.inventory,
            player.gold,
            &w.content.items,
            &LIMITS,
            request(action),
        )
        .unwrap()
    };
    let sale = plan_now(sell(inv(0), 40, 50));
    assert!(matches!(sale.ops(), [ItemOp::Delete { amount: 40, .. }]));
    let use_three = plan_now(TxnAction::Use {
        at: inv(0),
        count: 3,
    });
    w.propose(use_three);
    w.propose(sale);
    let used = w.next_job();
    assert!(matches!(
        used.record.ops[..],
        [ItemOpRecord::Decrement { by: 3, .. }]
    ));
    w.no_job();
    assert!(!w.player().has_pending_txn());
    assert_eq!(w.state(), (100, vec![(0, 1, 37), (1, 2, 1)]));

    // The record of a whole-stack sale names the pieces the database must hold.
    let mut w = world();
    w.start(sell(inv(0), 40, 50));
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Delete {
            serial: 1,
            amount: 40,
            ..
        }]
    ));
}

/// Review I4: a write-behind change the database refused means memory and database disagree:
/// the player is disconnected and loads the stored state next (D-1; G-P3-27).
#[test]
fn a_refused_write_behind_transaction_disconnects_the_player() {
    let (logs, _guard) = capture_logs();
    let mut w = world();
    w.start(TxnAction::Use {
        at: inv(0),
        count: 1,
    });
    assert_eq!(w.state(), (100, vec![(0, 1, 39), (1, 2, 1)]));
    w.next_job()
        .done
        .send(Err(ItemTxnFailure::Conflict))
        .unwrap();
    w.tick();
    assert_eq!(w.instance.player_count(), 0);
    assert_eq!(
        logs.lines("ERROR", "memory and database disagree").len(),
        1,
        "{}",
        logs.text()
    );
}

/// Review I4 (spec 11.4): while the writer reports the database unreachable, a new exchange is
/// refused and locks nothing; a write-behind change is still applied and queued.
#[tokio::test(start_paused = true)]
async fn an_exchange_is_refused_while_the_database_is_unreachable() {
    let (logs, _guard) = capture_logs();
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
    // A write-behind change reaches the writer, which finds the database down.
    w.start(TxnAction::Use {
        at: inv(0),
        count: 1,
    });
    tokio::time::sleep(Duration::from_millis(1)).await;
    assert!(persist.is_degraded(), "precondition: the outage is known");
    let before = w.state();
    assert_eq!(before, (100, vec![(0, 1, 39), (1, 2, 1)]));

    w.start(sell(inv(0), 10, 50));
    assert!(!w.player().has_pending_txn());
    assert!(!w.player().inventory.has_locks());
    assert_eq!(
        w.player().inventory.reserve(),
        ro_game::item::Reserve::default()
    );
    assert_eq!(w.state(), before);
    assert_eq!(
        logs.lines(
            "item transaction refused",
            "failure=item transactions are not available"
        )
        .len(),
        1,
        "{}",
        logs.text()
    );
}

/// Review M5 (K59): the test-shop marker comes only from the test shop, and the test shop gives
/// only marked items.
#[test]
fn the_test_shop_marker_comes_only_from_the_test_shop() {
    let content = content();
    let bag = Inventory::new();
    let receive = |item: NewItem, counterpart| {
        TxnAction::Exchange(Exchange {
            receive: vec![Receive::New(item)],
            give: Vec::new(),
            gold_delta: 0,
            reason: EconomyReason::ItemGain(EGiveItemType::FreeShopReward),
            counterpart,
        })
    };
    let marked = NewItem {
        is_test_shop_item: true,
        flag: ItemFlag::ItemFlagNotTrademerchant,
        ..new_potions(1)
    };
    assert_eq!(
        refused(
            &bag,
            0,
            &content,
            receive(marked, Counterpart::Npc(NpcId(7)))
        ),
        TxnError::TestShopItem
    );
    assert_eq!(
        refused(
            &bag,
            0,
            &content,
            receive(new_potions(1), Counterpart::TestShop)
        ),
        TxnError::TestShopItem
    );
    planned(&bag, 0, &content, receive(marked, Counterpart::TestShop));
    planned(&bag, 0, &content, receive(new_potions(1), Counterpart::Gm));
}

/// Review M17: a stored item whose value lies outside its type refuses the character's entry and
/// names the item, not only the column.
#[test]
fn a_stored_item_outside_its_type_is_named_by_its_serial() {
    let content = content();
    let row = ro_db::CharacterItem {
        serial: 77,
        item_id: POTION.0,
        container: 2,
        slot_number: 0,
        amount: 5,
        duration: 0,
        remaining_rental_time: 0,
        expires_at: None,
        item_flag: 250,
        is_test_shop_item: false,
        runes: [ro_db::ItemRune::default(); 4],
    };
    assert_eq!(
        Inventory::from_stored(&[row], &content.items),
        Err(ro_game::item::ItemError::StoredItem {
            serial: 77,
            column: "item_flag"
        })
    );
}

/// Review M3: the instance names the limits a transaction is planned and applied against, from
/// the player and the instance's carry cap; without a cap every transaction fails closed.
#[test]
fn the_instance_names_the_limits_of_a_player() {
    let w = world();
    assert_eq!(w.instance.txn_limits(w.hero), Some(LIMITS));
    assert_eq!(
        TxnLimits::for_player(w.player(), CAP),
        LIMITS,
        "the planner's limits are the instance's"
    );
}
