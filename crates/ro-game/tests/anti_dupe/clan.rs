//! The clans in the anti-dupe proof (P9-416; Phase 6 Tasks 10, 12, 12b and 12c; spec 11.4;
//! `docs/phase-3/anti-dupe.md`): a leader and a member put whole stacks and parts into the Clan Bank, take them
//! out whole and in parts, move them inside it, put coins in and take them out, donate gold and materials to the
//! Warehouse, and a third character founds a clan and disbands it again; mixed with uses kept in memory, moves,
//! saves, disconnects and server crashes, under every fault, and a move inside the bank whose answer is lost.
//! The Clan Bank, its coins, the Warehouse and the clan's gold are counted against the log rows after every tick
//! (`AntiDupeSim::check_clan`).

use std::cell::RefCell;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_db::TxnFault;
use ro_db::clan::{ClanCurrency, Recruitment};
use ro_game::instance::LeaveReason;
use ro_game::item::ItemInstance;
use ro_game::social::ClanCommand;
use ro_game::social::clan::ClanDraft;
use ro_util::ItemSerial;

use super::sim::{
    ARROW, AntiDupeSim, BANK_SLOTS, ClanStats, FOUNDER, Fault, LEADER, MATERIAL, MEMBER, POTION,
    SWORD, Start, Stats, inv,
};
use super::{Op, add, fault, faults_fired, run, runner};

/// Cases of `clans_never_duplicate_under_faults`: about 9,000 steps.
const CASES: u32 = 256;
/// Cases of the long run: about 100,000 steps.
const FULL_CASES: u32 = 2_800;
/// The fewest times every path of the clans has to run in the short run (R-TEST-3).
const AT_LEAST: usize = 10;

fn starts() -> [Start; 3] {
    [
        Start {
            gold: 20_000,
            items: vec![
                (0, POTION, 40),
                (1, SWORD, 1),
                (2, MATERIAL, 30),
                (3, SWORD, 1),
                (4, ARROW, 100),
                (5, POTION, 20),
            ],
        },
        Start {
            gold: 15_000,
            items: vec![
                (0, POTION, 40),
                (1, SWORD, 1),
                (2, MATERIAL, 30),
                (3, ARROW, 100),
            ],
        },
        Start {
            gold: 20_000,
            items: vec![(0, POTION, 10)],
        },
    ]
}

#[derive(Debug, Clone)]
enum Step {
    /// `count` pieces of the stack in bag slot `slot` into the bank slot `to` (`None`: where there is room); 0
    /// pieces or more than it holds: the whole stack. With `hold`, the other one closes the bank first.
    Deposit {
        slot: u16,
        count: u32,
        to: Option<i32>,
        hold: bool,
    },
    /// `count` pieces (0 or more than it holds: all) of the `nth` stack of the bank, into the bag slot `into`.
    Withdraw {
        nth: usize,
        count: u32,
        into: Option<u16>,
        hold: bool,
    },
    /// The `nth` stack of the bank `shift` slots on; with `loses`, the answer of its commit is lost.
    Move {
        nth: usize,
        shift: i32,
        loses: bool,
    },
    /// Coins into the bank, out of it below 0.
    Coins {
        amount: i64,
        hold: bool,
    },
    Donate {
        amount: i64,
    },
    Material {
        count: u32,
    },
    /// [`FOUNDER`] founds a clan, or disbands its own.
    Found,
    Disband,
    Crash,
    Core(Op),
}

fn step() -> impl Strategy<Value = (usize, Step)> {
    let hold = || prop::bool::weighted(0.85);
    let step = prop_oneof![
        8 => (0u16..6, 0u32..25, prop::option::weighted(0.5, 0i32..BANK_SLOTS), hold())
            .prop_map(|(slot, count, to, hold)| Step::Deposit { slot, count, to, hold }),
        6 => (0usize..8, 0u32..25, prop::option::weighted(0.3, 0u16..10), hold())
            .prop_map(|(nth, count, into, hold)| Step::Withdraw { nth, count, into, hold }),
        3 => (0usize..8, 1i32..BANK_SLOTS, prop::bool::weighted(0.3))
            .prop_map(|(nth, shift, loses)| Step::Move { nth, shift, loses }),
        4 => (1i64..400, any::<bool>(), hold()).prop_map(|(amount, puts_in, hold)| {
            Step::Coins { amount: if puts_in { amount } else { -amount }, hold }
        }),
        2 => (1i64..300).prop_map(|amount| Step::Donate { amount }),
        3 => (1u32..8).prop_map(|count| Step::Material { count }),
        2 => Just(Step::Found),
        1 => Just(Step::Disband),
        1 => Just(Step::Crash),
        2 => (0u16..8, 0u16..8).prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        2 => (0u16..8).prop_map(|slot| Step::Core(Op::Potion { who: 0, slot })),
        1 => Just(Step::Core(Op::Save { who: 0 })),
        3 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => Just(Step::Core(Op::Leave {
            who: 0,
            reason: LeaveReason::Disconnected,
            to: 0
        })),
    ];
    // The leader does most: only it takes out and moves; what the member asks of that is refused.
    let who = prop_oneof![3 => Just(LEADER), 1 => Just(MEMBER)];
    (who, step)
}

fn by(op: Op, who: usize) -> Op {
    match op {
        Op::Move { from, to, .. } => Op::Move { who, from, to },
        Op::Potion { slot, .. } => Op::Potion { who, slot },
        Op::Save { .. } => Op::Save { who },
        Op::Leave { reason, to, .. } => Op::Leave { who, reason, to },
        other => other,
    }
}

fn held(sim: &AntiDupeSim, who: usize, slot: u16) -> Option<ItemInstance> {
    sim.player(who)?.inventory.get(inv(slot)).copied()
}

/// `who` opens the bank; with `hold`, whoever else has it closes it first.
fn at_bank(sim: &mut AntiDupeSim, who: usize, hold: bool) {
    if hold {
        let other = if who == LEADER { MEMBER } else { LEADER };
        sim.ask_clan(other, ClanCommand::BankClose);
    }
    sim.ask_clan(who, ClanCommand::BankOpen);
}

/// The `nth` stack of the Clan Bank as the database holds it.
fn banked(sim: &AntiDupeSim, nth: usize) -> Option<ro_db::CharacterItem> {
    let bank = sim.clan_bank();
    bank.get(nth % bank.len().max(1)).cloned()
}

fn deposit(sim: &mut AntiDupeSim, who: usize, (slot, count): (u16, u32), to: Option<i32>) {
    let Some(item) = held(sim, who, slot) else {
        return;
    };
    let count = if count == 0 || count > item.amount {
        item.amount
    } else {
        count
    };
    let command = ClanCommand::BankDeposit {
        item: Box::new(item),
        count,
        slot: to,
    };
    sim.ask_clan(who, command);
}

fn run_step(sim: &mut AntiDupeSim, (who, step): (usize, Step)) {
    match step {
        Step::Deposit {
            slot,
            count,
            to,
            hold,
        } => {
            at_bank(sim, who, hold);
            deposit(sim, who, (slot, count), to);
        }
        Step::Withdraw {
            nth,
            count,
            into,
            hold,
        } => {
            at_bank(sim, who, hold);
            if let Some(row) = banked(sim, nth) {
                let there = u32::try_from(row.amount).unwrap();
                let count = if count == 0 || count > there {
                    there
                } else {
                    count
                };
                let command = ClanCommand::BankWithdraw {
                    slot: row.slot_number,
                    serial: ItemSerial(row.serial),
                    count,
                    into: into.map(inv),
                };
                sim.ask_clan(who, command);
            }
        }
        Step::Move { nth, shift, loses } => {
            at_bank(sim, who, true);
            if let Some(row) = banked(sim, nth) {
                let to = (row.slot_number + shift).rem_euclid(BANK_SLOTS);
                // Only a commit the owner writes itself may take the lost answer: nothing else waits.
                if loses && who == LEADER && sim.clan_is_quiet() {
                    sim.repo.inject_txn_fault(TxnFault::LoseAnswer);
                }
                let command = ClanCommand::BankMove {
                    slot: row.slot_number,
                    serial: ItemSerial(row.serial),
                    to,
                };
                sim.ask_clan(who, command);
            }
        }
        Step::Coins { amount, hold } => {
            at_bank(sim, who, hold);
            sim.ask_clan(who, ClanCommand::BankCoins(amount));
        }
        Step::Donate { amount } => {
            let command = ClanCommand::Donate {
                currency: ClanCurrency::Gold,
                amount,
            };
            sim.ask_clan(who, command);
        }
        Step::Material { count } => {
            let command = ClanCommand::DonateMaterial {
                item: MATERIAL,
                count,
            };
            sim.ask_clan(who, command);
        }
        Step::Found => {
            let draft = ClanDraft {
                name: "Bears".to_owned(),
                symbol: 1,
                recruitment: Recruitment::default(),
            };
            sim.ask_clan(FOUNDER, ClanCommand::Create(draft));
        }
        Step::Disband => sim.ask_clan(FOUNDER, ClanCommand::Disband),
        Step::Crash => sim.restart(),
        Step::Core(op) => run(sim, by(op, who)),
    }
    sim.step();
}

fn sum(total: &mut ClanStats, run: &ClanStats) {
    total.deposited_whole += run.deposited_whole;
    total.deposited_part += run.deposited_part;
    total.deposited_joined += run.deposited_joined;
    total.withdrawn_whole += run.withdrawn_whole;
    total.withdrawn_part += run.withdrawn_part;
    total.moved += run.moved;
    total.moves_lost += run.moves_lost;
    total.coins_in += run.coins_in;
    total.coins_out += run.coins_out;
    total.donated_gold += run.donated_gold;
    total.donated_material += run.donated_material;
    total.founded += run.founded;
    total.disbanded += run.disbanded;
    total.refused += run.refused;
    total.unknown += run.unknown;
    total.unknown_written += run.unknown_written;
    total.while_frozen += run.while_frozen;
    total.restarts += run.restarts;
}

fn clan_runs(cases: u32) {
    let total = RefCell::new((Stats::default(), ClanStats::default()));
    runner(cases)
        .run(
            &(vec(step(), 15..60), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::with_clan(&starts());
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                let mut total = total.borrow_mut();
                sum(&mut total.1, &sim.clan.as_ref().unwrap().stats);
                let stats = RefCell::new(std::mem::take(&mut total.0));
                add(&stats, &sim.stub.stats);
                total.0 = stats.into_inner();
                Ok(())
            },
        )
        .unwrap();
    let (stats, clans) = total.into_inner();
    faults_fired(&stats);
    eprintln!("{clans:?}");
    // Every path of the clans ran, and every way it can end.
    for (what, seen) in [
        ("whole stacks deposited", clans.deposited_whole),
        ("parts deposited under a new serial", clans.deposited_part),
        ("pieces joined a stack of the bank", clans.deposited_joined),
        ("whole stacks withdrawn", clans.withdrawn_whole),
        ("parts withdrawn", clans.withdrawn_part),
        ("moves inside the bank", clans.moved),
        ("moves whose answer was lost", clans.moves_lost),
        ("coins in", clans.coins_in),
        ("coins out", clans.coins_out),
        ("gold donated", clans.donated_gold),
        ("materials donated", clans.donated_material),
        ("clans founded", clans.founded),
        ("clans disbanded", clans.disbanded),
        ("refused", clans.refused),
        ("unknown", clans.unknown),
        ("unknown and written", clans.unknown_written),
        ("restarts", clans.restarts),
    ] {
        assert!(seen >= AT_LEAST, "{what}: {clans:?}");
    }
}

/// Every path of the clans under every fault, mixed with the other requests (module documentation).
#[test]
fn clans_never_duplicate_under_faults() {
    clan_runs(CASES);
}

#[test]
#[ignore = "full data: the long run of the clans, about 100,000 steps"]
fn clans_never_duplicate_in_the_long_run() {
    clan_runs(FULL_CASES);
}

/// A whole sword into the Clan Bank, through every end of its commit: it lies in the bank or in the bag, never
/// in both and never in neither, and the owner knows which (the quiet check of `settle`).
#[test]
fn a_deposited_sword_lies_in_one_place_however_its_commit_ends() {
    for end in 0..5 {
        let mut sim = AntiDupeSim::with_clan(&starts());
        match end {
            1 => sim.faults([Some(Fault::Refuse)]),
            2 => sim.faults([Some(Fault::CrashBeforeReply)]),
            3 => sim.faults([Some(Fault::Delay { ticks: 3 })]),
            _ => {}
        }
        let sword = held(&sim, LEADER, 1).unwrap();
        assert_eq!(sword.item, SWORD);
        at_bank(&mut sim, LEADER, true);
        deposit(&mut sim, LEADER, (1, 0), Some(0));
        // The process dies before the commit.
        if end == 4 {
            sim.stub.paused = true;
            sim.step();
            sim.restart();
        }
        sim.settle();
        let banked = sim.clan_bank().iter().any(|i| i.serial == sword.serial.0);
        let bagged = sim.stored_serials(LEADER).contains(&sword.serial.0);
        assert!(banked != bagged, "end {end}: the sword lies in one place");
        match end {
            1 | 4 => assert!(bagged, "end {end}: nothing was written"),
            _ => assert!(banked, "end {end}: it went in"),
        }
    }
}
