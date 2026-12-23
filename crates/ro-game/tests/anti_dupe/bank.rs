//! The account bank in the anti-dupe proof (plan Phase 4 Task 8; spec §11.4; `docs/phase-3/anti-dupe.md`
//! row "bank"): deposits, withdrawals, swaps and gold as the inbound seam calls them, mixed with
//! moves, purchases, sales, uses kept in memory, saves and handovers, by two characters of one account
//! that relog to each other, under every fault. The invariant is the suite's (`AntiDupeSim::check`):
//! an item is held once, in memory and in the database, the bank included; the rows name what
//! crossed; and no character ever loads a bank another one's commit has overtaken.

use std::cell::RefCell;
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_game::item::{Container, SlotRef};
use ro_protocol::enums::{EBankaServer, ItemFlag};
use ro_util::Clock;

use super::sim::{ARROW, AntiDupeSim, BankStats, CAPE, Fault, Marks, POTION, SWORD, Start, Stats};
use super::{Op, add, fault, faults_fired, leave, run, runner};

/// Cases of `bank_operations_never_duplicate_under_faults`.
const BANK_CASES: u32 = 384;
/// The slots of both containers the operations draw from.
const SLOTS: u16 = 8;

/// One step of a bank run.
#[derive(Debug, Clone)]
enum Step {
    /// A bank request; an `amount` of 0 asks for the whole source stack as memory holds it.
    Bank {
        operation: EBankaServer,
        bank: u16,
        other: u16,
        amount: i32,
    },
    Gold {
        kind: u8,
        amount: u64,
    },
    /// The player logs out and enters with the account's other character.
    Relog,
    /// The clock passes the next end of an item the character holds, the bank's among them (K191).
    EndTime,
    /// The first sword from `slot` on is taken in hand, wears by a hit of `damage` and goes into the
    /// bank, its wear known to memory only. One step: drawn one by one the four would hardly ever meet.
    WearAndBank {
        slot: u16,
        damage: i32,
        bank: u16,
    },
    /// An operation of the suite by the character that plays.
    Core(Op),
}

fn step() -> impl Strategy<Value = Step> {
    let amount = || prop_oneof![3 => Just(0i32), 2 => 1i32..40];
    let request = |operation| {
        (0..SLOTS, 0..SLOTS, amount()).prop_map(move |(bank, other, amount)| Step::Bank {
            operation,
            bank,
            other,
            amount,
        })
    };
    prop_oneof![
        6 => request(EBankaServer::InventoryToBanka),
        5 => request(EBankaServer::BankaToInventory),
        2 => request(EBankaServer::BankaToBanka),
        3 => (1u8..3, 1u64..400).prop_map(|(kind, amount)| Step::Gold { kind, amount }),
        2 => Just(Step::Relog),
        1 => Just(Step::EndTime),
        2 => (0..SLOTS, 2_000i32..200_000, 0..SLOTS)
            .prop_map(|(slot, damage, bank)| Step::WearAndBank { slot, damage, bank }),
        3 => (0usize..3, 1i32..30).prop_map(|(ware, count)| Step::Core(Op::Buy { who: 0, ware, count })),
        2 => (0..SLOTS, 1i32..20).prop_map(|(slot, count)| Step::Core(Op::Sell { who: 0, slot, count })),
        2 => (0..SLOTS, 0..SLOTS).prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        4 => (0..SLOTS).prop_map(|slot| Step::Core(Op::Potion { who: 0, slot })),
        2 => (1u32..4).prop_map(|count| Step::Core(Op::Release { who: 0, count })),
        2 => Just(Step::Core(Op::Save { who: 0 })),
        2 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => leave(1, 2).prop_map(Step::Core),
    ]
}

/// The operation `op` by the character `playing`.
fn by(mut op: Op, playing: usize) -> Op {
    match &mut op {
        Op::Buy { who, .. }
        | Op::Sell { who, .. }
        | Op::Move { who, .. }
        | Op::Potion { who, .. }
        | Op::Release { who, .. }
        | Op::Save { who }
        | Op::Leave { who, .. } => *who = playing,
        Op::Wait { .. } => {}
        other => panic!("no step draws {other:?}"),
    }
    op
}

fn run_step(sim: &mut AntiDupeSim, step: Step) {
    let who = sim.playing();
    match step {
        Step::Bank {
            operation,
            bank,
            other,
            amount,
        } => {
            let (container, index) = match operation {
                EBankaServer::InventoryToBanka => (Container::Inventory, other),
                _ => (Container::Bank, bank),
            };
            let held = SlotRef::new(container, index)
                .and_then(|at| sim.player(who).and_then(|p| p.inventory.get(at)))
                .map_or(0, |item| i32::try_from(item.amount).unwrap());
            let amount = if amount == 0 { held } else { amount };
            sim.bank(who, (operation, i32::from(bank), i32::from(other), amount));
            sim.step();
        }
        Step::Gold { kind, amount } => {
            sim.bank_gold(who, kind, amount);
            sim.step();
        }
        Step::Relog => {
            sim.relog(who, 1 - who);
            sim.step();
        }
        Step::EndTime => {
            let end = sim
                .player(who)
                .and_then(|p| p.inventory.all().filter_map(|e| e.item.expires_at).min());
            if let Some(end) = end {
                let left = end.as_millisecond() - sim.clock.unix_millis();
                sim.advance(Duration::from_millis(u64::try_from(left).unwrap_or(0)));
            }
            sim.step();
        }
        Step::WearAndBank { slot, damage, bank } => {
            let sword = |sim: &AntiDupeSim, from: u16| {
                let inventory = &sim.player(who)?.inventory;
                let is_sword = |at: &SlotRef| inventory.get(*at).is_some_and(|i| i.item == SWORD);
                (0..SLOTS)
                    .filter_map(|i| SlotRef::new(Container::Inventory, (from + i) % SLOTS))
                    .find(is_sword)
                    .map(SlotRef::index)
            };
            let Some(at) = sword(sim, slot) else {
                return;
            };
            sim.equip(who, at);
            sim.step();
            sim.wear(who, damage);
            sim.unequip(who);
            sim.step();
            // The take-off put it into the first free slot, or the equip was refused: any sword.
            if let Some(at) = sword(sim, 0) {
                sim.bank(
                    who,
                    (
                        EBankaServer::InventoryToBanka,
                        i32::from(bank),
                        i32::from(at),
                        1,
                    ),
                );
            }
            sim.step();
        }
        Step::Core(op) => run(sim, by(op, who)),
    }
}

fn starts() -> [Start; 2] {
    [
        Start {
            gold: 2000,
            items: vec![
                (0, POTION, 40),
                (1, ARROW, 500),
                (2, SWORD, 1),
                (3, SWORD, 1),
                (4, ARROW, 30),
                (5, CAPE, 1),
                (6, CAPE, 1),
            ],
        },
        Start {
            gold: 500,
            items: vec![(0, POTION, 15), (4, SWORD, 1), (5, CAPE, 1)],
        },
    ]
}

/// The items of [`starts`] that are not plain: capes that end after so many hours, a worn sword, and a
/// stack (a sword for the second character) with the test shop's flag.
const MARKS: Marks<'static> = Marks {
    timed: &[(5, 48), (6, 72)],
    flagged: &[(4, ItemFlag::ItemFlagNotTrademerchant)],
    worn: &[(2, 3000)],
};

fn add_bank(total: &RefCell<Stats>, run: &Stats) {
    add(total, run);
    let t = &mut total.borrow_mut().bank;
    let r = &run.bank;
    *t = BankStats {
        planned: t.planned + r.planned,
        while_pending: t.while_pending + r.while_pending,
        transfers: t.transfers + r.transfers,
        split_or_merged: t.split_or_merged + r.split_or_merged,
        carried: t.carried + r.carried,
        swaps: t.swaps + r.swaps,
        gold_moves: t.gold_moves + r.gold_moves,
        relogs: t.relogs + r.relogs,
        inherited: t.inherited + r.inherited,
        expired: t.expired + r.expired,
        wears: t.wears + r.wears,
        worn_deposits: t.worn_deposits + r.worn_deposits,
        flagged: t.flagged + r.flagged,
    };
}

/// Bank operations of two characters of one account in two channels under every fault: a refused or
/// unanswered change disconnects the player or changes nothing (K145), the next entry, whichever
/// character makes it, loads what the database holds; no item and no coin is ever held twice, made or
/// lost.
// covers: rpc:ModularPlayerCharacter_C.ServerBankaIslem rpc:ModularPlayerCharacter_C.BankaGoldIslemServer
#[test]
fn bank_operations_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(BANK_CASES)
        .run(
            &(vec(step(), 10..50), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::one_account_marked(2, &starts(), MARKS);
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                add_bank(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    // Vacuum guards (R-TEST-3): every kind of operation committed, also after a relog.
    let bank = &stats.bank;
    for (what, count) in [
        ("transfers", bank.transfers),
        ("splits and merges", bank.split_or_merged),
        ("carried uses", bank.carried),
        ("swaps", bank.swaps),
        ("gold moves", bank.gold_moves),
        ("requests beside a pending exchange", bank.while_pending),
        ("relogs", bank.relogs),
        ("relogs into a filled bank", bank.inherited),
        ("items that ended in the bank", bank.expired),
        ("wears of the weapon in hand", bank.wears),
        ("deposits of a wear no save had written", bank.worn_deposits),
        ("transfers of flagged pieces", bank.flagged),
    ] {
        assert!(count >= 20, "too few {what}: {stats:?}");
    }
    assert!(stats.handovers > 0 && stats.saves > 0, "{stats:?}");
}

/// One account, two characters: what the first one puts into the bank the second one takes out, and the
/// first one, back again, holds none of it. The deposit's answer is late: the relog waits for it.
#[test]
fn an_item_goes_through_the_bank_to_the_other_character_once() {
    let mut sim = AntiDupeSim::one_account(1, &starts());
    let sword = sim
        .player(0)
        .unwrap()
        .inventory
        .get(super::inv(2))
        .unwrap()
        .serial;
    sim.faults([Some(Fault::Delay { ticks: 4 })]);
    assert!(sim.bank(0, (EBankaServer::InventoryToBanka, 6, 2, 1)));
    sim.relog(0, 1);
    sim.steps(3);
    assert!(sim.player(1).is_none(), "the deposit is not committed yet");
    sim.settle();
    let at = SlotRef::new(Container::Bank, 6).unwrap();
    let second = sim.player(1).expect("entered in its place");
    assert_eq!(second.inventory.get(at).unwrap().serial, sword);
    assert!(sim.bank(1, (EBankaServer::BankaToInventory, 6, 7, 1)));
    sim.settle();
    sim.relog(1, 0);
    sim.settle();
    let first = sim.player(0).expect("back again");
    assert!(first.inventory.find_serial(sword).is_none());
    assert_eq!(sim.stub.stats.bank.relogs, 2, "vacuum guard");
    assert!(sim.stored_serials(1).contains(&sword.0));
}

/// The database does not answer a deposit for longer than a leaving player waits for it: the character
/// is gone while the deposit may still commit. The account's other character stays out until it did,
/// and then finds the item.
#[test]
fn no_character_enters_while_a_deposit_of_the_account_is_unanswered() {
    let mut sim = AntiDupeSim::one_account(1, &starts());
    let sword = sim
        .player(0)
        .unwrap()
        .inventory
        .get(super::inv(2))
        .unwrap()
        .serial;
    sim.stub.paused = true;
    assert!(sim.bank(0, (EBankaServer::InventoryToBanka, 6, 2, 1)));
    sim.relog(0, 1);
    sim.steps(2);
    assert!(sim.player(0).is_some(), "vacuum guard: the leave waits");
    sim.advance(super::PENDING_DEADLINE);
    sim.steps(20);
    assert!(sim.player(0).is_none(), "vacuum guard: the deadline passed");
    assert!(sim.player(1).is_none(), "the deposit may still commit");
    sim.settle();
    let second = sim.player(1).expect("entered after the commit");
    assert_eq!(
        second.inventory.find_serial(sword),
        SlotRef::new(Container::Bank, 6)
    );
}

/// K191: nobody of the account is in the game when a cape in its bank ends. The next character that
/// enters, another one than the one that deposited it, finds it gone within a second, with one row;
/// the cape that still has time stays.
#[test]
fn an_item_that_ended_in_the_bank_offline_is_deleted_after_the_next_entry() {
    let mut sim = AntiDupeSim::one_account_marked(1, &starts(), MARKS);
    for (wish, slot) in [(6, 5), (7, 6)] {
        assert!(sim.bank(0, (EBankaServer::InventoryToBanka, wish, slot, 1)));
        sim.settle();
    }
    sim.stub.paused = true;
    sim.relog(0, 1);
    sim.steps(5);
    assert!(
        sim.player(0).is_none() && sim.player(1).is_none(),
        "vacuum guard: nobody plays"
    );
    sim.clock.advance(Duration::from_secs(49 * 3600));
    assert_eq!(sim.stub.stats.bank.expired, 0);
    sim.settle();
    sim.steps(30);
    sim.settle();
    let second = sim.player(1).expect("entered");
    let banked: Vec<u16> = second
        .inventory
        .iter(Container::Bank)
        .map(|(at, _)| at.index())
        .collect();
    assert_eq!(banked, [7]);
    assert_eq!(sim.stub.stats.bank.expired, 1, "once");
    let rows: Vec<Option<i32>> = sim
        .repo
        .economy_log(sim.chars[1].id)
        .iter()
        .filter(|row| row.item_id == Some(CAPE.0))
        .map(|row| row.amount)
        .collect();
    // Its own cape ended as well, in its inventory.
    assert_eq!(rows, [Some(-1), Some(-1)]);
}

/// The user's decision K195 (1): a bound or soulbound item goes into the bank, and another character of
/// the account takes it out; it stays bound.
#[test]
fn a_bound_item_reaches_the_other_character_of_the_account() {
    let bound = [
        (1, ItemFlag::ItemFlagBound),
        (2, ItemFlag::ItemFlagSoulbound),
        (3, ItemFlag::ItemFlagSoulboundlock),
    ];
    let starts = [
        Start {
            gold: 0,
            items: bound.iter().map(|(slot, _)| (*slot, SWORD, 1)).collect(),
        },
        Start {
            gold: 0,
            items: vec![],
        },
    ];
    let marks = Marks {
        flagged: &bound,
        ..Marks::default()
    };
    let mut sim = AntiDupeSim::one_account_marked(1, &starts, marks);
    for (slot, _) in bound {
        let slot = i32::from(slot);
        assert!(sim.bank(0, (EBankaServer::InventoryToBanka, slot, slot, 1)));
        sim.settle();
    }
    sim.relog(0, 1);
    sim.settle();
    sim.steps(5);
    for (slot, _) in bound {
        let slot = i32::from(slot);
        assert!(sim.bank(1, (EBankaServer::BankaToInventory, slot, slot, 1)));
        sim.settle();
    }
    let second = sim.player(1).expect("entered");
    let held: Vec<(u16, ItemFlag)> = second
        .inventory
        .iter(Container::Inventory)
        .map(|(at, item)| (at.index(), item.flag))
        .collect();
    assert_eq!(held, bound);
    assert!(second.inventory.iter(Container::Bank).next().is_none());
}

/// A process crash between a deposit's commit and its answer: the entry after it finds the item in the
/// bank, and only there.
#[test]
fn a_crash_after_the_commit_leaves_the_item_in_the_bank() {
    let mut sim = AntiDupeSim::one_account(1, &starts());
    assert!(sim.bank(0, (EBankaServer::InventoryToBanka, 0, 0, 15)));
    sim.persist_now();
    sim.restart();
    sim.settle();
    let player = sim.player(0).unwrap();
    let pieces = |container| -> u32 {
        player
            .inventory
            .iter(container)
            .filter(|(_, item)| item.item == POTION)
            .map(|(_, item)| item.amount)
            .sum()
    };
    assert_eq!(
        (pieces(Container::Inventory), pieces(Container::Bank)),
        (25, 15)
    );
}
