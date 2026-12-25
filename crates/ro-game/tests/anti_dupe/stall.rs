//! Stalls in the anti-dupe proof (Phase 6 Task 16a): one player sells out of its bag, two buy, often the
//! same last piece in one tick, while the owner closes and opens the stall, uses, moves and sells its other
//! goods, walks, leaves and the server crashes, under every fault.

use std::cell::RefCell;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_game::instance::LeaveReason;
use ro_game::item::wire::slot_info;
use ro_game::player::ItemSlot;
use ro_game::stall::StallRpc;
use ro_protocol::FString;
use ro_protocol::structs::PazarSlotInfo;

use super::sim::{ARROW, AntiDupeSim, POTION, SWORD, Start, Stats, inv};
use super::{Op, add, fault, faults_fired, run, runner};

/// Cases of `stalls_never_duplicate_under_faults`.
const CASES: u32 = 256;
/// Who sells; the other two buy.
const OWNER: usize = 0;

fn starts() -> [Start; 3] {
    let buyer = |gold| Start {
        gold,
        items: vec![(0, POTION, 20)],
    };
    [
        Start {
            gold: 100,
            items: vec![
                (0, POTION, 40),
                (1, SWORD, 1),
                (2, ARROW, 100),
                (3, SWORD, 1),
                (4, POTION, 7),
            ],
        },
        buyer(3_000),
        buyer(1_000),
    ]
}

#[derive(Debug, Clone)]
enum Step {
    /// The goods of these slots, `part` of 4 quarters of each stack.
    Open {
        slots: Vec<u16>,
        part: u32,
    },
    Close,
    View {
        who: usize,
    },
    Buy {
        who: usize,
        line: i32,
        count: i32,
    },
    /// Both buy the whole line in one tick.
    Both {
        line: usize,
    },
    Crash,
    Core(Op),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => (vec(0u16..6, 1..5), 1u32..5).prop_map(|(slots, part)| Step::Open { slots, part }),
        2 => Just(Step::Close),
        5 => (1usize..3).prop_map(|who| Step::View { who }),
        7 => (1usize..3, -1i32..5, 0i32..12)
            .prop_map(|(who, line, count)| Step::Buy { who, line, count }),
        6 => (0usize..4).prop_map(|line| Step::Both { line }),
        1 => Just(Step::Crash),
        2 => (0usize..3, 0u16..6).prop_map(|(who, slot)| Step::Core(Op::Potion { who, slot })),
        2 => (0usize..3, 0u16..6, 0u16..8)
            .prop_map(|(who, from, to)| Step::Core(Op::Move { who, from, to })),
        1 => (0u16..6, 1i32..10)
            .prop_map(|(slot, count)| Step::Core(Op::Sell { who: OWNER, slot, count })),
        1 => (0usize..3).prop_map(|who| Step::Core(Op::Save { who })),
        3 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => (0usize..3).prop_map(|who| Step::Core(Op::Leave {
            who,
            reason: LeaveReason::Disconnected,
            to: 0
        })),
    ]
}

fn goods(sim: &AntiDupeSim, slot: u16, part: u32) -> Option<PazarSlotInfo> {
    let player = sim.player(OWNER)?;
    let item = player.inventory.get(inv(slot))?;
    let record = player.slot_record(inv(slot)).ok()?;
    let amount = (item.amount * part / 4).max(1);
    Some(PazarSlotInfo {
        price: FString::new(if item.item == SWORD { "150" } else { "7" }),
        items: slot_info(&ItemSlot {
            amount: i32::try_from(amount).unwrap(),
            ..record
        }),
    })
}

fn view(sim: &mut AntiDupeSim, who: usize) {
    let owner = sim.pawn(OWNER);
    sim.stall(who, StallRpc::View { owner });
}

fn run_step(sim: &mut AntiDupeSim, step: Step) {
    match step {
        Step::Open { slots, part } => {
            // The characters enter 2 m apart; a stall needs 3 m around it.
            let far = |sim: &AntiDupeSim| {
                let at = |who| sim.player(who).map(|p| p.unit.position);
                (1..3).all(|who| match (at(OWNER), at(who)) {
                    (Some(a), Some(b)) => a.distance(b) >= 300.0,
                    _ => true,
                })
            };
            if !far(sim) {
                sim.walk(OWNER, 350.0);
            }
            let mut slots = slots;
            slots.sort_unstable();
            slots.dedup();
            let goods = slots.iter().filter_map(|s| goods(sim, *s, part)).collect();
            sim.stall(
                OWNER,
                StallRpc::Open {
                    hired: false,
                    goods,
                },
            );
        }
        Step::Close => sim.stall(OWNER, StallRpc::Close),
        Step::View { who } => view(sim, who),
        Step::Buy { who, line, count } => sim.stall(who, StallRpc::Buy { line, count }),
        Step::Both { line } => {
            let left = sim
                .for_sale(OWNER)
                .and_then(|lines| lines.get(line).copied());
            if let Some(left) = left {
                let request = StallRpc::Buy {
                    line: i32::try_from(line).unwrap(),
                    count: i32::try_from(left).unwrap(),
                };
                for who in [1, 2] {
                    view(sim, who);
                    sim.stall(who, request.clone());
                }
            }
        }
        Step::Crash => sim.restart(),
        Step::Core(op) => run(sim, op),
    }
    sim.step();
}

#[test]
fn stalls_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(CASES)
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
    // Every trade of this run is a sale at a stall.
    assert_eq!(stats.trade_windows, 0, "{stats:?}");
    assert!(stats.trades >= 60, "{stats:?}");
    assert_eq!(stats.trades_with_gold, stats.trades, "{stats:?}");
    assert!(stats.trades_keeping_serials >= 20, "{stats:?}");
    assert!(stats.trades_carrying > 0, "{stats:?}");
}

/// Both want the whole line in one tick: one gets it, and the owner is paid once.
#[test]
fn the_last_pieces_go_to_one_buyer() {
    let mut sim = AntiDupeSim::new(1, &starts());
    run_step(
        &mut sim,
        Step::Open {
            slots: vec![1],
            part: 4,
        },
    );
    assert_eq!(sim.for_sale(OWNER), Some(vec![1]), "vacuum guard");
    run_step(&mut sim, Step::Both { line: 0 });
    sim.settle();
    assert_eq!(sim.stub.stats.trades, 1);
    assert_eq!(sim.for_sale(OWNER), None, "sold out");
    let gold = [0, 1, 2].map(|who| sim.stored(who).0);
    assert_eq!(gold, [250, 2_850, 1_000]);
}
