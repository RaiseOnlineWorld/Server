//! Player trade in the anti-dupe proof (Phase 4 Task 10; spec 11.4; `docs/phase-3/anti-dupe.md` row
//! "trade"): two players of one channel open windows, offer items and gold, confirm, change offers after a
//! confirmation and cancel, mixed with uses kept in memory, sales, purchases, kills and pick-ups, saves,
//! leaves and server crashes, under every fault. Both sides of a trade commit together or not at all; the
//! invariant is the suite's.

use std::cell::RefCell;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_game::instance::LeaveReason;
use ro_game::item::{Container, SlotRef};
use ro_game::trade::TradeRpc;
use ro_protocol::enums::ETradeType;

use super::sim::{ARROW, AntiDupeSim, Fault, POTION, SWORD, Start, Stats};
use super::{Op, add, fault, faults_fired, run, runner};

/// Cases of `trades_never_duplicate_under_faults`.
const TRADE_CASES: u32 = 256;

fn starts() -> [Start; 2] {
    [
        Start {
            gold: 1_000,
            items: vec![
                (0, POTION, 40),
                (1, SWORD, 1),
                (2, ARROW, 100),
                (3, SWORD, 1),
            ],
        },
        Start {
            gold: 500,
            items: vec![(0, POTION, 20), (4, SWORD, 1)],
        },
    ]
}

/// One step of a trade run.
#[derive(Debug, Clone)]
enum Step {
    Open {
        who: usize,
    },
    /// An offer from `slot`; a `count` of 0 offers the whole stack as memory holds it.
    Item {
        who: usize,
        slot: i32,
        count: i32,
    },
    Gold {
        who: usize,
        amount: u64,
    },
    Decide {
        who: usize,
    },
    Cancel {
        who: usize,
    },
    /// Both confirm one after the other.
    Both,
    Core(Op),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (0usize..2).prop_map(|who| Step::Open { who }),
        4 => (0usize..2, 0i32..6, 1i32..30).prop_map(|(who, slot, count)| Step::Item { who, slot, count }),
        4 => (0usize..2, 0i32..6).prop_map(|(who, slot)| Step::Item { who, slot, count: 0 }),
        3 => (0usize..2, 1u64..300).prop_map(|(who, amount)| Step::Gold { who, amount }),
        3 => (0usize..2).prop_map(|who| Step::Decide { who }),
        6 => Just(Step::Both),
        1 => (0usize..2).prop_map(|who| Step::Cancel { who }),
        3 => (0usize..2, 0u16..6).prop_map(|(who, slot)| Step::Core(Op::Potion { who, slot })),
        2 => (0usize..2, 1u32..4).prop_map(|(who, count)| Step::Core(Op::Release { who, count })),
        2 => (0usize..2, 0u16..6, 1i32..10).prop_map(|(who, slot, count)| Step::Core(Op::Sell { who, slot, count })),
        2 => (0usize..2, 0usize..3, 1i32..5).prop_map(|(who, ware, count)| Step::Core(Op::Buy { who, ware, count })),
        1 => (0usize..2).prop_map(|who| Step::Core(Op::Kill { who })),
        2 => (0usize..2, 0i32..3).prop_map(|(who, slot)| Step::Core(Op::Loot { who, slot })),
        1 => (0usize..2).prop_map(|who| Step::Core(Op::Save { who })),
        2 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => (0usize..2).prop_map(|who| Step::Core(Op::Leave { who, reason: LeaveReason::Disconnected, to: 0 })),
    ]
}

fn run_step(sim: &mut AntiDupeSim, step: Step) {
    let normal = ETradeType::Normal;
    match step {
        Step::Open { who } => sim.open_trade(who, 1 - who),
        Step::Item { who, slot, count } => {
            let count = if count == 0 {
                u16::try_from(slot)
                    .ok()
                    .and_then(|index| SlotRef::new(Container::Inventory, index))
                    .and_then(|at| sim.player(who).and_then(|p| p.inventory.get(at)))
                    .map_or(1, |item| i32::try_from(item.amount).unwrap_or(1))
            } else {
                count
            };
            sim.trade(who, TradeRpc::Item { slot, count });
        }
        Step::Gold { who, amount } => sim.trade(who, TradeRpc::Gold { amount }),
        Step::Decide { who } => sim.trade(who, TradeRpc::Decide { kind: normal }),
        Step::Cancel { who } => sim.trade(who, TradeRpc::Cancel),
        Step::Both => {
            sim.trade(0, TradeRpc::Decide { kind: normal });
            sim.trade(1, TradeRpc::Decide { kind: normal });
        }
        Step::Core(op) => run(sim, op),
    }
    sim.step();
}

/// Trades of every kind under every fault, mixed with the other requests (module documentation).
#[test]
fn trades_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(TRADE_CASES)
        .run(
            &(vec(step(), 10..48), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::new(1, &starts());
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                add(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    assert!(stats.trade_windows >= 200, "{stats:?}");
    assert!(stats.trades >= 60, "{stats:?}");
    assert!(stats.trades_with_gold >= 20, "{stats:?}");
    assert!(stats.trades_keeping_serials >= 20, "{stats:?}");
    assert!(stats.trades_carrying >= 5, "{stats:?}");
}

fn open_with_sword() -> AntiDupeSim {
    let mut sim = AntiDupeSim::new(1, &starts());
    sim.open_trade(0, 1);
    assert!(
        sim.player(0).unwrap().trading(),
        "vacuum guard: the window is open"
    );
    sim.trade(0, TradeRpc::Item { slot: 1, count: 1 });
    sim.trade(1, TradeRpc::Gold { amount: 100 });
    // The windows are told of the offers at the end of the tick; nobody confirms one that is not shown.
    sim.step();
    sim
}

pub(super) fn decide(sim: &mut AntiDupeSim, who: usize) {
    sim.trade(
        who,
        TradeRpc::Decide {
            kind: ETradeType::Normal,
        },
    );
}

/// A sword for 100 gold, through every end of its commit: committed, refused, the answer lost, late, a
/// crash before and after the commit, a leave of either side while it waits. Both sides hold the whole
/// trade or nothing of it, in memory after the answer and in the database.
#[test]
fn a_trade_is_whole_or_nothing_however_it_ends() {
    for end in 0..7 {
        let mut sim = open_with_sword();
        let sword = sim.stored_serials(0)[1];
        match end {
            1 => sim.faults([Some(Fault::Refuse)]),
            2 => sim.faults([Some(Fault::CrashBeforeReply)]),
            3 => sim.faults([Some(Fault::Delay { ticks: 3 })]),
            _ => {}
        }
        decide(&mut sim, 0);
        decide(&mut sim, 1);
        match end {
            4 => sim.leave(0, LeaveReason::Disconnected, 0),
            5 => {
                sim.stub.paused = true;
                sim.step();
                sim.stub.paused = false;
                sim.persist_now();
                sim.restart();
            }
            6 => {
                sim.stub.paused = true;
                sim.step();
                sim.restart();
            }
            _ => {}
        }
        sim.settle();
        let (a, b) = (sim.stored(0), sim.stored(1));
        let moved = sim.stored_serials(1).contains(&sword);
        assert_eq!(
            sim.stored_serials(0).contains(&sword),
            !moved,
            "end {end}: one holder"
        );
        match end {
            1 | 6 => assert!(!moved, "end {end}: nothing of it"),
            0 | 3 | 4 | 5 => assert!(moved, "end {end}: all of it"),
            _ => {}
        }
        assert_eq!(a.0 + b.0, 1_500, "end {end}: no gold made");
        assert_eq!(
            (a.0, b.0),
            if moved { (1_100, 400) } else { (1_000, 500) },
            "end {end}"
        );
        for who in 0..2 {
            if let Some(memory) = sim.memory(who) {
                assert_eq!(
                    memory,
                    sim.stored(who),
                    "end {end}: memory holds the database"
                );
            }
        }
    }
}

/// The swap trick: a change of an offer after a confirmation takes both confirmations back, in every
/// order; the trade then needs both again and carries out the offers as they are at the end.
#[test]
fn a_change_after_a_confirmation_takes_both_back() {
    for (first, changer) in [(0, 1), (1, 0), (0, 0)] {
        let mut sim = open_with_sword();
        decide(&mut sim, first);
        // The changer adds 5 potions (the own one after its own confirmation is refused).
        sim.trade(changer, TradeRpc::Item { slot: 0, count: 5 });
        decide(&mut sim, 1 - first);
        sim.settle();
        let own_refused = first == changer;
        if own_refused {
            // The own change after the own confirmation was refused: the confirmations stand.
            assert_eq!(sim.stub.stats.trades, 1, "({first}, {changer})");
        } else {
            assert_eq!(
                sim.stub.stats.trades, 0,
                "({first}, {changer}): no trade on a taken-back confirmation"
            );
            decide(&mut sim, first);
            decide(&mut sim, 1 - first);
            sim.settle();
            assert_eq!(sim.stub.stats.trades, 1, "({first}, {changer})");
        }
        let potions = |sim: &AntiDupeSim, who| -> u32 {
            sim.stored(who)
                .1
                .iter()
                .filter(|(_, item, _)| *item == POTION)
                .map(|(_, _, n)| n)
                .sum()
        };
        let moved = if own_refused { 0 } else { 5 };
        let (giver, taker) = if changer == 0 { (0, 1) } else { (1, 0) };
        let start = [40, 20];
        assert_eq!(
            potions(&sim, giver),
            start[giver] - moved,
            "({first}, {changer})"
        );
        assert_eq!(
            potions(&sim, taker),
            start[taker] + moved,
            "({first}, {changer})"
        );
    }
}

/// What a trade refuses: an item offered beyond its pieces, gold beyond the balance, a request to a
/// player far away, the windows of a player who dies, walks away or leaves.
#[test]
fn a_trade_ends_when_a_side_cannot_go_on() {
    let mut sim = open_with_sword();
    sim.trade(0, TradeRpc::Item { slot: 0, count: 41 });
    sim.trade(1, TradeRpc::Gold { amount: 401 });
    decide(&mut sim, 0);
    decide(&mut sim, 1);
    sim.settle();
    assert_eq!(
        sim.stored(1).0,
        400,
        "vacuum guard: the trade of the sword went through"
    );
    assert_eq!(sim.stub.stats.trades, 1);
    // Walking away ends an open window; nothing changes.
    let mut sim = open_with_sword();
    sim.walk(1, 2_000.0);
    sim.step();
    assert!(!sim.player(0).unwrap().trading(), "the window closed");
    decide(&mut sim, 0);
    decide(&mut sim, 1);
    sim.settle();
    assert_eq!(sim.stub.stats.trades, 0);
    assert_eq!((sim.stored(0).0, sim.stored(1).0), (1_000, 500));
    // A request to a player too far away is not started.
    sim.open_trade(0, 1);
    assert!(!sim.player(1).unwrap().trading());
    // A leave of a side ends the window; the other one gets its sword back.
    let mut sim = open_with_sword();
    sim.leave(1, LeaveReason::Disconnected, 0);
    sim.step();
    assert!(!sim.player(0).unwrap().trading());
    assert!(
        !sim.player(0).unwrap().inventory.has_locks(),
        "the offer holds nothing any more"
    );
}

/// An offered item is held while the window is open: it is not used, moved or offered twice; when the
/// window closes it is free again.
#[test]
fn an_offered_item_is_held_until_the_window_closes() {
    let mut sim = open_with_sword();
    sim.trade(0, TradeRpc::Item { slot: 0, count: 5 });
    let held = |sim: &AntiDupeSim, index: u16| {
        sim.player(0)
            .and_then(|p| {
                p.inventory
                    .get(SlotRef::new(Container::Inventory, index)?)
                    .copied()
            })
            .map(|item| (item.serial, item.amount))
    };
    let (potions, sword) = (held(&sim, 0), held(&sim, 1));
    assert!(potions.is_some() && sword.is_some(), "vacuum guard");
    run(&mut sim, Op::Potion { who: 0, slot: 0 });
    run(
        &mut sim,
        Op::Move {
            who: 0,
            from: 1,
            to: 7,
        },
    );
    sim.step();
    assert_eq!(held(&sim, 0), potions, "an offered stack is not used");
    assert_eq!(held(&sim, 1), sword, "an offered item does not move");
    assert!(
        sim.player(0).unwrap().consumed().pending().next().is_none(),
        "no use was kept"
    );
    sim.trade(0, TradeRpc::Cancel);
    sim.step();
    run(&mut sim, Op::Potion { who: 0, slot: 0 });
    run(
        &mut sim,
        Op::Move {
            who: 0,
            from: 1,
            to: 7,
        },
    );
    sim.settle();
    assert_ne!(held(&sim, 0), potions, "free again: used");
    assert_eq!(held(&sim, 1), None, "free again: moved");
}
