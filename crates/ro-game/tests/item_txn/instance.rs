//! The instance: the commit classes, the locks of a pending exchange, the handover barrier and the
//! inbound seam.

use super::*;

#[test]
fn a_rearrange_and_a_consume_are_applied_at_once_and_written_behind() {
    let mut w = world();
    w.start(TxnAction::Move {
        from: inv(1),
        to: inv(7),
    });
    // Applied in the same apply pass, before any reply.
    assert_eq!(w.state(), (100, vec![(0, 1, 40), (7, 2, 1)]));
    assert!(!w.player().has_pending_txn());
    let job = w.next_job();
    assert_eq!(job.record.character, HERO);
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Move { serial: 2, .. }]
    ));
    assert!(job.record.log.is_empty());

    w.start(TxnAction::Use {
        at: inv(0),
        count: 3,
    });
    w.start(TxnAction::Pay {
        amount: Gold(30),
        reason: EGoldLossType::GateTeleport,
    });
    assert_eq!(w.state(), (70, vec![(0, 1, 37), (7, 2, 1)]));
    // The jobs leave in the order the changes were applied (per-character order, spec 11.4).
    let used = w.next_job();
    assert!(matches!(
        used.record.ops[..],
        [ItemOpRecord::Decrement { by: 3, .. }]
    ));
    let paid = w.next_job();
    assert_eq!(paid.record.gold.map(|g| g.delta.get()), Some(-30));
    // The carried weight followed the change (K99): 37 potions and the sword.
    assert_eq!(w.player().weight.carried, 37 * POTION_WEIGHT + SWORD_WEIGHT);
    // Their commits change nothing more.
    for job in [job, used, paid] {
        job.done.send(Ok(())).unwrap();
    }
    w.tick();
    assert_eq!(w.state(), (70, vec![(0, 1, 37), (7, 2, 1)]));
    assert_eq!(w.instance.player_count(), 1);
}

#[test]
fn exchange_applies_only_after_commit() {
    let mut w = world();
    let before = w.state();
    // Sell 10 potions for 50 and, in the same tick, buy a sword for 60.
    w.start(sell(inv(0), 10, 50));
    w.start(buy(new_sword(), 60, 7));
    let sale = w.next_job();
    let purchase = w.next_job();

    // Nothing changed yet: the slots are locked, the gold is reserved, the jobs are queued.
    assert_eq!(w.state(), before);
    assert!(w.player().has_pending_txn());
    assert_eq!(w.player().pending_txns().len(), 2);
    assert!(w.player().inventory.is_locked(inv(0)));
    assert!(
        w.player().inventory.is_locked(inv(2)),
        "the sword's slot is held"
    );
    assert_eq!(w.player().inventory.reserve().gold_out, 60);
    assert_eq!(w.player().inventory.reserve().gold_in, 50);
    // The new item got its serial from the instance's source, not the planner's draft.
    assert!(matches!(
        purchase.record.ops[..],
        [ItemOpRecord::Create { ref item, .. }] if item.serial == 5_000
    ));
    // Ticks without a reply change nothing.
    w.tick();
    w.tick();
    assert_eq!(w.state(), before);

    // The sale commits: it alone is applied.
    sale.done.send(Ok(())).unwrap();
    w.tick();
    assert_eq!(w.state(), (150, vec![(0, 1, 30), (1, 2, 1)]));
    assert!(!w.player().inventory.is_locked(inv(0)));
    assert!(w.player().inventory.is_locked(inv(2)));
    assert_eq!(w.player().pending_txns().len(), 1);

    // The purchase commits.
    purchase.done.send(Ok(())).unwrap();
    w.tick();
    assert_eq!(w.state(), (90, vec![(0, 1, 30), (1, 2, 1), (2, 5_000, 1)]));
    assert!(!w.player().has_pending_txn());
    assert!(!w.player().inventory.has_locks());
    assert_eq!(
        w.player().inventory.reserve(),
        ro_game::item::Reserve::default()
    );
    assert_eq!(
        w.player().weight.carried,
        30 * POTION_WEIGHT + 2 * SWORD_WEIGHT
    );
    w.no_job();
}

#[test]
fn refused_commit_releases_the_locks_and_changes_nothing() {
    let mut w = world();
    let before = w.state();
    w.start(sell(inv(0), 10, 50));
    let sale = w.next_job();
    assert!(w.player().inventory.is_locked(inv(0)));

    // The database refuses the transaction.
    sale.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    w.tick();
    assert_eq!(
        w.state(),
        before,
        "nothing of a refused exchange is applied"
    );
    assert!(!w.player().has_pending_txn());
    assert!(!w.player().inventory.has_locks());
    assert_eq!(
        w.player().inventory.reserve(),
        ro_game::item::Reserve::default()
    );
    assert_eq!(w.instance.player_count(), 1, "the player stays");

    // The slot is usable again.
    w.start(sell(inv(0), 10, 50));
    w.next_job().done.send(Ok(())).unwrap();
    w.tick();
    assert_eq!(w.state(), (150, vec![(0, 1, 30), (1, 2, 1)]));
}

#[test]
fn a_transaction_that_no_longer_fits_at_apply_changes_nothing() {
    let mut w = world();
    // Two requests of one tick, planned against the same state (a double click): the second
    // would sell potions the first already holds.
    let player = w.player();
    let plan_sale = |count| {
        plan(
            &player.inventory,
            player.gold,
            &w.content.items,
            &LIMITS,
            request(sell(inv(0), count, 50)),
        )
        .unwrap()
    };
    let (first, second) = (plan_sale(40), plan_sale(40));
    w.propose(first);
    w.propose(second);
    w.next_job();
    w.no_job();
    assert_eq!(w.player().pending_txns().len(), 1);

    // A write-behind change planned before another one of the same tick: the potions it would
    // use are gone.
    let mut w = world();
    let player = w.player();
    let use_all = plan(
        &player.inventory,
        player.gold,
        &w.content.items,
        &LIMITS,
        request(TxnAction::Use {
            at: inv(0),
            count: 40,
        }),
    )
    .unwrap();
    w.propose(use_all.clone());
    w.propose(use_all);
    assert_eq!(w.state(), (100, vec![(1, 2, 1)]));
    w.next_job();
    w.no_job();
}

#[test]
fn a_taken_serial_is_drawn_again_once() {
    let mut w = world();
    w.start(buy(new_sword(), 60, 7));
    let first = w.next_job();
    first
        .done
        .send(Err(ItemTxnFailure::SerialTaken(ItemSerial(5_000))))
        .unwrap();
    w.tick();
    // The exchange runs again with the next serial and is still pending.
    let second = w.next_job();
    assert!(matches!(
        second.record.ops[..],
        [ItemOpRecord::Create { ref item, .. }] if item.serial == 5_001
    ));
    assert!(w.player().has_pending_txn());
    assert_eq!(w.state(), (100, vec![(0, 1, 40), (1, 2, 1)]));
    // A second collision ends it: nothing changed, nothing is locked.
    second
        .done
        .send(Err(ItemTxnFailure::SerialTaken(ItemSerial(5_001))))
        .unwrap();
    w.tick();
    w.no_job();
    assert!(!w.player().has_pending_txn());
    assert!(!w.player().inventory.has_locks());
    assert_eq!(w.state(), (100, vec![(0, 1, 40), (1, 2, 1)]));
}

#[test]
fn a_transaction_persistence_cannot_take_is_refused() {
    // The queue holds one job: the first change takes its place.
    let mut w = world_with_queue(1);
    w.start(TxnAction::Move {
        from: inv(1),
        to: inv(7),
    });
    let before = w.state();
    assert_eq!(before, (100, vec![(0, 1, 40), (7, 2, 1)]));
    // The queue is full now: an exchange locks nothing and a write-behind change is not applied.
    w.start(sell(inv(0), 10, 50));
    w.start(TxnAction::Use {
        at: inv(0),
        count: 1,
    });
    assert_eq!(
        w.state(),
        before,
        "a full persistence queue refuses the change"
    );
    assert!(!w.player().has_pending_txn());
    assert!(!w.player().inventory.has_locks());
    w.next_job();
    w.no_job();
}

#[test]
fn transfer_waits_for_a_pending_exchange() {
    let mut w = world();
    w.start(sell(inv(0), 10, 50));
    let sale = w.next_job();
    let leave = |w: &World| {
        w.tx.try_send(InstanceInput::PlayerLeave {
            character: HERO,
            admission: AdmissionId::new(10),
            reason: LeaveReason::Transfer,
        })
        .unwrap();
    };
    // The zone transfer's leave arrives while the exchange is pending: the player stays.
    leave(&w);
    w.tick();
    assert_eq!(
        w.instance.player_count(),
        1,
        "the handover waits for the reply"
    );
    assert!(w.instance.player(w.hero).unwrap().is_leaving());
    // No new transaction starts for a leaving player.
    w.start(TxnAction::Move {
        from: inv(1),
        to: inv(7),
    });
    w.no_job();
    assert_eq!(w.player().inventory.get(inv(7)), None);
    // It keeps waiting, tick after tick, well inside the deadline.
    w.clock.advance(DEADLINE / 2);
    w.tick();
    assert_eq!(w.instance.player_count(), 1);

    // The commit arrives: the exchange is applied, then the player leaves.
    sale.done.send(Ok(())).unwrap();
    w.tick();
    w.tick();
    assert_eq!(
        w.instance.player_count(),
        0,
        "the player left after the reply"
    );

    // Without a reply the leave is carried out at the deadline.
    let mut w = world();
    w.start(sell(inv(0), 10, 50));
    let _unanswered = w.next_job();
    leave(&w);
    w.tick();
    w.clock.advance(DEADLINE - Duration::from_millis(1));
    w.tick();
    assert_eq!(w.instance.player_count(), 1);
    w.clock.advance(Duration::from_millis(1));
    w.tick();
    assert_eq!(w.instance.player_count(), 0, "the deadline ends the wait");

    // A player without a pending exchange leaves at once.
    let mut w = world();
    leave(&w);
    w.tick();
    assert_eq!(w.instance.player_count(), 0);
}

#[test]
fn inbound_seam_dispatches_the_existing_requests_unchanged() {
    // Every zone TCP request the instance served before the seam is classified once, as its
    // variant; the handlers behind the variants are the Phase 1 and 2 ones, whose own suites
    // (tcp_session, udp_join, shortcuts, gm, town_return, gate, channel_change) run through the
    // seam unchanged.
    let keepalive = TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 77 });
    assert!(matches!(
        inbound_tcp(&keepalive),
        Some(InboundTcp::Ping {
            sub_op: PingKeepalive::SUB_OPCODE,
            qpc_ticks: 77,
            widget_ping: false
        })
    ));
    let widget = TcpMessage::PingWidget(PingWidget {
        qpc_ticks: 78,
        widget_ping: true,
    });
    assert!(matches!(
        inbound_tcp(&widget),
        Some(InboundTcp::Ping {
            sub_op: PingWidget::SUB_OPCODE,
            qpc_ticks: 78,
            widget_ping: true
        })
    ));
    assert!(matches!(
        inbound_tcp(&TcpMessage::TownReturnRequest(TownReturnRequest {})),
        Some(InboundTcp::TownReturn)
    ));
    assert!(matches!(
        inbound_tcp(&TcpMessage::ActorStateFlag01(ActorStateFlag01 {})),
        Some(InboundTcp::StateFlag(ActorStateFlag01::SUB_OPCODE))
    ));
    // A message the instance does not serve (here one of its own answers) is no request.
    let answer = TcpMessage::Pong(Pong {
        sub_op: 0,
        qpc_ticks: 0,
        widget_ping: false,
    });
    assert!(inbound_tcp(&answer).is_none());
}
