//! The market in the anti-dupe proof (Phase 6 Task 15; spec 11.4; `docs/phase-3/anti-dupe.md`): two players
//! put goods on sale, order, buy, fill orders, take back and collect, at the marketplace, at merchants they
//! open and end, and at the hired stall of a third one who is not in the game; mixed with uses kept in memory, moves, sales to the
//! merchant, purchases, saves, leaves and server crashes, under every fault. The goods and the gold in the
//! market are counted after every tick (`AntiDupeSim::check_market`).

use std::cell::RefCell;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_db::TxnFault;
use ro_db::market::ListingKind;
use ro_game::instance::LeaveReason;
use ro_game::item::ItemInstance;
use ro_game::social::MarketCommand;
use ro_game::social::market::NewLines;

use super::sim::{
    ARROW, AntiDupeSim, Fault, MarketStats, POTION, SWORD, Start, Stats, entries, inv,
};
use super::{Op, add, fault, faults_fired, run, runner};

/// Cases of `market_never_duplicates_under_faults`: about 9,000 steps.
const CASES: u32 = 256;
/// Cases of the long run: about 100,000 steps.
const FULL_CASES: u32 = 2_800;
/// The price of the hired stall: high enough that the tax never takes all of it.
const STALL_PRICE: i64 = 50;
/// The third character, whose goods are sold by its merchant.
const MERCHANT: usize = 2;

fn starts() -> [Start; 3] {
    let player = |gold| Start {
        gold,
        items: vec![
            (0, POTION, 40),
            (1, SWORD, 1),
            (2, ARROW, 100),
            (3, SWORD, 1),
        ],
    };
    [
        player(20_000),
        player(15_000),
        Start {
            gold: 0,
            items: vec![
                (0, POTION, 90),
                (1, SWORD, 1),
                (2, SWORD, 1),
                (3, ARROW, 60),
            ],
        },
    ]
}

#[derive(Debug, Clone)]
enum Step {
    /// `count` pieces of the stack in `slot`; 0: the whole stack.
    Sell {
        slot: u16,
        count: u32,
        price: i64,
    },
    Order {
        ware: usize,
        count: u32,
        price: i64,
    },
    /// The `nth` listing of somebody else; 0 pieces: all that is left.
    Buy {
        nth: usize,
        count: u32,
    },
    /// Both players buy all of the same listing in the same moment.
    BothBuy {
        nth: usize,
    },
    /// The `nth` order of the other one, out of the first stack that fits.
    Fill {
        nth: usize,
        count: u32,
    },
    /// [`Step::Fill`] twice, a moment apart: the second pieces join the box entry of the first when the
    /// order's owner did not collect it meanwhile (`BoxEntry::Join`).
    FillTwice {
        nth: usize,
        count: u32,
    },
    Cancel {
        nth: usize,
        loses: bool,
    },
    /// The other one buys while the seller takes it back.
    BuyAndCancel {
        nth: usize,
    },
    /// Hires a merchant for the stacks of these two slots, whole or `count` pieces each. One that is sold
    /// out is swept first.
    Hire {
        slots: [u16; 2],
        count: u32,
        price: i64,
    },
    /// Orders for two kinds of goods in one payment.
    Want {
        count: u32,
        price: i64,
    },
    /// The own merchant goes; with `sells` the other one buys its first line in the same moment.
    Dismiss {
        sells: bool,
        loses: bool,
    },
    Collect {
        nth: usize,
    },
    /// Uses that memory alone knows, then the same stack goes on sale.
    UseAndSell {
        slot: u16,
        price: i64,
    },
    Crash,
    Core(Op),
}

const WARES: [ro_util::ItemId; 3] = [POTION, SWORD, ARROW];

fn step() -> impl Strategy<Value = (usize, Step)> {
    let price = 40i64..80;
    let step = prop_oneof![
        5 => (0u16..8, 0u32..30, price.clone())
            .prop_map(|(slot, count, price)| Step::Sell { slot, count, price }),
        3 => (0usize..3, 1u32..60, price.clone())
            .prop_map(|(ware, count, price)| Step::Order { ware, count, price }),
        6 => (0usize..8, 0u32..20).prop_map(|(nth, count)| Step::Buy { nth, count }),
        3 => (0usize..8).prop_map(|nth| Step::BothBuy { nth }),
        6 => (0usize..4, 0u32..15).prop_map(|(nth, count)| Step::Fill { nth, count }),
        3 => (0usize..4, 1u32..8).prop_map(|(nth, count)| Step::FillTwice { nth, count }),
        2 => (0usize..4, prop::bool::weighted(0.2))
            .prop_map(|(nth, loses)| Step::Cancel { nth, loses }),
        2 => (0usize..4).prop_map(|nth| Step::BuyAndCancel { nth }),
        4 => (0u16..8, 0u16..8, 0u32..20, price.clone()).prop_map(|(one, two, count, price)| {
            Step::Hire { slots: [one, two], count, price }
        }),
        2 => (1u32..20, price.clone()).prop_map(|(count, price)| Step::Want { count, price }),
        4 => (any::<bool>(), prop::bool::weighted(0.2))
            .prop_map(|(sells, loses)| Step::Dismiss { sells, loses }),
        7 => (0usize..6).prop_map(|nth| Step::Collect { nth }),
        2 => (0u16..8, price).prop_map(|(slot, price)| Step::UseAndSell { slot, price }),
        1 => Just(Step::Crash),
        2 => (0u16..8, 0u16..8).prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        2 => (0u16..8).prop_map(|slot| Step::Core(Op::Potion { who: 0, slot })),
        1 => (0u16..8, 1i32..10)
            .prop_map(|(slot, count)| Step::Core(Op::Sell { who: 0, slot, count })),
        1 => (0usize..3, 1i32..5)
            .prop_map(|(ware, count)| Step::Core(Op::Buy { who: 0, ware, count })),
        1 => Just(Step::Core(Op::Save { who: 0 })),
        3 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => Just(Step::Core(Op::Leave {
            who: 0,
            reason: LeaveReason::Disconnected,
            to: 0
        })),
    ];
    (0usize..2, step)
}

fn by(op: Op, who: usize) -> Op {
    match op {
        Op::Move { from, to, .. } => Op::Move { who, from, to },
        Op::Potion { slot, .. } => Op::Potion { who, slot },
        Op::Sell { slot, count, .. } => Op::Sell { who, slot, count },
        Op::Buy { ware, count, .. } => Op::Buy { who, ware, count },
        Op::Save { .. } => Op::Save { who },
        Op::Leave { reason, to, .. } => Op::Leave { who, reason, to },
        other => other,
    }
}

fn held(sim: &AntiDupeSim, who: usize, slot: u16) -> Option<ItemInstance> {
    sim.player(who)?.inventory.get(inv(slot)).copied()
}

fn sell(sim: &mut AntiDupeSim, who: usize, slot: u16, count: u32, unit_price: i64) {
    let Some(item) = held(sim, who, slot) else {
        return;
    };
    let count = if count == 0 { item.amount } else { count };
    let command = sim.new_orders(who, NewLines::Sells(vec![(item, count, unit_price)]));
    sim.ask_market(who, command);
}

/// A purchase of `count` pieces (0: all) out of the `nth` listing that is not of `who`.
fn purchase(sim: &mut AntiDupeSim, who: usize, nth: usize, count: u32) -> Option<MarketCommand> {
    let listings = sim.listings(who, ListingKind::Sale);
    let row = listings.get(nth % listings.len().max(1))?;
    let left = u32::try_from(row.amount_left).unwrap();
    Some(MarketCommand::Buy {
        listing: row.id,
        count: if count == 0 { left } else { count },
        unit_price: row.unit_price,
    })
}

/// A merchant with nothing left ends as the sweep of a second later ends it.
fn sweep_sold_out(sim: &mut AntiDupeSim, who: usize) {
    let own = sim.shelf(who);
    if own.stall.is_some() && own.stall_lines().next().is_none() {
        let command = sim.end_of_merchant(who);
        sim.ask_market(who, command);
    }
}

/// The `nth` order of the other one, out of the first stack that fits; 0 pieces: all that is left.
fn fill(sim: &mut AntiDupeSim, who: usize, nth: usize, count: u32) {
    let orders = sim.listings(who, ListingKind::BuyOrder);
    let Some(row) = orders.get(nth % orders.len().max(1)) else {
        return;
    };
    let stack = (0..32)
        .filter_map(|slot| held(sim, who, slot))
        .find(|item| item.item.0 == row.item_id);
    if let Some(item) = stack {
        let left = u32::try_from(row.amount_left).unwrap();
        let count = if count == 0 { left } else { count }.min(item.amount);
        let command = MarketCommand::Fill {
            listing: row.id,
            item,
            count,
            unit_price: row.unit_price,
        };
        sim.ask_market(who, command);
    }
}

fn run_step(sim: &mut AntiDupeSim, (who, step): (usize, Step)) {
    let other = 1 - who;
    match step {
        Step::Sell { slot, count, price } => sell(sim, who, slot, count, price),
        Step::Order { ware, count, price } => {
            let wanted = vec![(WARES[ware], count, price)];
            let command = sim.new_orders(who, NewLines::Buys(wanted));
            sim.ask_market(who, command);
        }
        Step::Buy { nth, count } => {
            if let Some(command) = purchase(sim, who, nth, count) {
                sim.ask_market(who, command);
            }
        }
        Step::BothBuy { nth } => {
            // The merchant's lines are nobody's of the two.
            if let Some(command) = purchase(sim, who, nth, 0) {
                sim.ask_market(who, command.clone());
                sim.ask_market(other, command);
            }
        }
        Step::Fill { nth, count } => fill(sim, who, nth, count),
        Step::FillTwice { nth, count } => {
            fill(sim, who, nth, count);
            run(sim, Op::Wait { ticks: 2 });
            fill(sim, who, nth, count);
        }
        Step::Cancel { nth, loses } => {
            let own: Vec<_> = sim.shelf(who).listings.keys().copied().collect();
            if let Some(listing) = own.get(nth % own.len().max(1)) {
                if loses {
                    sim.repo.inject_txn_fault(TxnFault::LoseAnswer);
                }
                sim.ask_market(who, MarketCommand::Cancel { listing: *listing });
            }
        }
        Step::BuyAndCancel { nth } => {
            let own: Vec<_> = sim.shelf(who).listings.values().cloned().collect();
            let own: Vec<_> = own
                .into_iter()
                .filter(|row| row.kind == ListingKind::Sale)
                .collect();
            if let Some(row) = own.get(nth % own.len().max(1)) {
                let command = MarketCommand::Buy {
                    listing: row.id,
                    count: 1,
                    unit_price: row.unit_price,
                };
                sim.ask_market(other, command);
                sim.ask_market(who, MarketCommand::Cancel { listing: row.id });
            }
        }
        Step::Hire {
            slots,
            count,
            price,
        } => {
            sweep_sold_out(sim, who);
            let goods = slots
                .into_iter()
                .filter_map(|slot| held(sim, who, slot))
                .map(|item| {
                    let all = count == 0 || count > item.amount;
                    (item, if all { item.amount } else { count }, price)
                })
                .collect();
            let command = sim.new_merchant(who, goods);
            sim.ask_market(who, command);
        }
        Step::Want { count, price } => {
            let orders = vec![(POTION, count, price), (ARROW, count, price + 1)];
            let command = sim.new_orders(who, NewLines::Buys(orders));
            sim.ask_market(who, command);
        }
        Step::Dismiss { sells, loses } => {
            let first = sim.shelf(who).stall_lines().next().cloned();
            if let Some(row) = first.filter(|_| sells) {
                let command = MarketCommand::Buy {
                    listing: row.id,
                    count: u32::try_from(row.amount_left).unwrap(),
                    unit_price: row.unit_price,
                };
                sim.ask_market(other, command);
            }
            if loses {
                sim.repo.inject_txn_fault(TxnFault::LoseAnswer);
            }
            sim.ask_market(who, MarketCommand::Dismiss);
        }
        Step::Collect { nth } => {
            let own = entries(&sim.shelf(who));
            if let Some(claim) = own.get(nth % own.len().max(1)) {
                sim.ask_market(who, MarketCommand::Collect { claim: *claim });
            }
        }
        Step::UseAndSell { slot, price } => {
            run(sim, Op::Potion { who, slot });
            sell(sim, who, slot, 0, price);
        }
        Step::Crash => sim.restart(),
        Step::Core(op) => run(sim, by(op, who)),
    }
    sim.step();
}

fn sum(total: &mut MarketStats, run: &MarketStats) {
    total.listed += run.listed;
    total.ordered += run.ordered;
    total.bought_to_box += run.bought_to_box;
    total.bought_to_bag += run.bought_to_bag;
    total.filled += run.filled;
    total.joined += run.joined;
    total.collected += run.collected;
    total.closed += run.closed;
    total.hired += run.hired;
    total.together += run.together;
    total.dismissed += run.dismissed;
    total.refused += run.refused;
    total.unknown += run.unknown;
    total.while_frozen += run.while_frozen;
    total.restarts += run.restarts;
}

fn market_runs(cases: u32) {
    let total = RefCell::new((Stats::default(), MarketStats::default()));
    runner(cases)
        .run(
            &(vec(step(), 15..60), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::with_market(&starts(), STALL_PRICE);
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                let mut total = total.borrow_mut();
                sum(&mut total.1, &sim.market.as_ref().unwrap().stats);
                let stats = RefCell::new(std::mem::take(&mut total.0));
                add(&stats, &sim.stub.stats);
                total.0 = stats.into_inner();
                Ok(())
            },
        )
        .unwrap();
    let (stats, market) = total.into_inner();
    faults_fired(&stats);
    eprintln!("{market:?}");
    assert!(stats.carried_by_exchange > 0, "{stats:?}");
    // Every step of the market ran, whole and in every way it can end.
    for (what, seen) in [
        ("listed", market.listed),
        ("ordered", market.ordered),
        ("bought into the box", market.bought_to_box),
        ("bought into the bag", market.bought_to_bag),
        ("filled", market.filled),
        ("joined", market.joined),
        ("collected", market.collected),
        ("taken back", market.closed),
        ("merchants hired", market.hired),
        ("ordered together", market.together),
        ("merchants ended", market.dismissed),
        ("refused", market.refused),
        ("unknown", market.unknown),
        ("restarts", market.restarts),
    ] {
        assert!(seen >= 20, "{what}: {market:?}");
    }
}

/// All steps of the market under every fault, mixed with the other requests (module documentation).
#[test]
fn market_never_duplicates_under_faults() {
    market_runs(CASES);
}

#[test]
#[ignore = "full data: the long run of the market, about 100,000 steps"]
fn market_never_duplicates_in_the_long_run() {
    market_runs(FULL_CASES);
}

/// How many pieces of `item` the bag of `who` holds in the database.
fn pieces(sim: &AntiDupeSim, who: usize, item: ro_util::ItemId) -> u32 {
    let (_, items) = sim.stored(who);
    items.iter().filter(|i| i.1 == item).map(|i| i.2).sum()
}

/// A purchase at the merchant, through every end of its commit: the gold and the goods change hands
/// together or not at all, the goods are in the bag, and the owner knows which.
#[test]
fn a_purchase_at_a_merchant_is_whole_or_nothing_however_it_ends() {
    for end in 0..7 {
        let mut sim = AntiDupeSim::with_market(&starts(), STALL_PRICE);
        match end {
            1 => sim.faults([Some(Fault::Refuse)]),
            2 => sim.faults([Some(Fault::CrashBeforeReply)]),
            3 => sim.faults([Some(Fault::Delay { ticks: 3 })]),
            _ => {}
        }
        let line = sim.listings(0, ListingKind::Sale)[0].clone();
        assert_eq!((line.item_id, line.amount_left), (POTION.0, 90));
        let command = MarketCommand::Buy {
            listing: line.id,
            count: 10,
            unit_price: STALL_PRICE,
        };
        sim.ask_market(0, command);
        match end {
            4 => sim.leave(0, LeaveReason::Disconnected, 0),
            // The commit is written and the process dies before anybody hears it.
            5 => {
                sim.stub.paused = true;
                sim.step();
                sim.stub.paused = false;
                sim.persist_now();
                sim.restart();
            }
            // The process dies before the commit.
            6 => {
                sim.stub.paused = true;
                sim.step();
                sim.restart();
            }
            _ => {}
        }
        sim.settle();
        let bought = pieces(&sim, 0, POTION) == 50;
        match end {
            1 | 6 => assert!(!bought, "end {end}: nothing of it"),
            0 | 2 | 3 | 5 => assert!(bought, "end {end}: all of it"),
            // The leave may be first.
            _ => {}
        }
        let (gold, left) = if bought { (19_500, 80) } else { (20_000, 90) };
        assert_eq!(sim.stored(0).0, gold, "end {end}");
        let lines = sim.listings(0, ListingKind::Sale);
        assert_eq!(lines[0].amount_left, left, "end {end}");
        // 500 less 3 %.
        let sold = sim.shelf(MERCHANT).claims.len();
        assert_eq!(sold, usize::from(bought), "end {end}");
        if let Some(memory) = sim.memory(0) {
            assert_eq!(memory, sim.stored(0), "end {end}");
        }
    }
}
