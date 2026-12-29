//! The anti-dupe proof suite (plan Phase 3 Task 33; spec §11.4, R-ARCH-7, K145;
//! `docs/data/tables/item_instance.md` §4; the rule → test map is `docs/phase-3/anti-dupe.md`).
//!
//! **`AntiDupeSim`** (`anti_dupe/sim.rs`): one or two hand-ticked channels of Dorion (players without
//! a connection), the in-memory database (`ro_db::MemCharacterRepo`) and a persistence stub that
//! plays the writer: one FIFO per character, the commits into the in-memory database, the answers,
//! and one injected [`Fault`] per job (`Refuse`, `Delay { ticks }`, `CrashBeforeReply`, `Reorder`;
//! the refusal and the lost answer are `ro_db::TxnFault`s of the repository). The requests enter where
//! the client's would: the inventory move and the equip as zone TCP inputs (c2s 0x30, 0x29), the
//! shop through its handlers (`shop::buy::buy_request`, `shop::sell::sell_request`) as the inbound
//! seam calls them, the loot through `Instance::loot_request`, a split, a destroy, a gate's cost and
//! an item given away or taken over as `Effect::ItemTxn` (the item core's seam; their client requests ride a
//! UDP session the sim's players do not have), a potion's use and an arrow release as a cast's
//! landing (kept in memory, K173 (1)), a leave as `InstanceInput::PlayerLeave`. The stub writes the
//! character saves in their character's order (they carry the uses kept in memory). A character
//! that left (or was disconnected) enters again only once the database answered every job of it:
//! the handover barrier of World and the writer (its final save is queued behind those jobs).
//!
//! **The invariant**, checked after every tick and every request (`AntiDupeSim::check`):
//! 1. the database stores every serial once, in a character's slots or an account's bank, and every
//!    slot holds one item;
//! 2. memory holds every serial once, holds no serial the database stores for another character or
//!    another account's bank, holds one character of an account at most, keeps every slot within its stack maximum (a single item one piece) and holds every
//!    character in one channel at most;
//! 3. per character in a channel, memory is the database plus the write-behind changes not yet
//!    committed, minus the committed Exchanges whose answer the instance has not read yet, minus the
//!    uses kept in memory that the database does not hold yet (K173 (1)): no Exchange is applied
//!    before its commit, none twice, no use written twice;
//! 4. the stored items and gold are the start plus the economy log rows, items minus what a
//!    write-behind change, a carried use or a save destroyed without a row; per commit, a record
//!    moves gold only by its gold rows and items only by its item rows and carried uses (without an
//!    item row, only downwards); a save takes exactly its decrements and no gold; a bank operation
//!    moves the same pieces and the same gold between the character and its account's bank, which
//!    its rows name from the character's side (Phase 4 Task 8);
//! 5. per loot entry: at most one committed pick-up, of the entry's own item and pieces; an entry
//!    offered again has none; a taken entry has its commit (or an unknown outcome that did not
//!    commit, K145, or was gold of 0 pieces): no entry is given twice, none is lost.
//!
//! When nothing waits (`AntiDupeSim::settle`), memory plus the uses not written yet and the
//! database agree slot by slot, no entry is still claimed, and no lock or reserve is left.
//!
//! The proptests run with a fixed seed and case counts that keep the quick scope fast
//! ([`SEED`], [`MOVE_CASES`], [`SHOP_CASES`], [`LOOT_CASES`]). No database, no fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "anti_dupe/bags.rs"]
mod bags;
#[path = "anti_dupe/bank.rs"]
mod bank;
#[path = "anti_dupe/chests.rs"]
mod chests;
#[path = "anti_dupe/clan.rs"]
mod clan;
mod common;
#[path = "anti_dupe/crash.rs"]
mod crash;
#[path = "anti_dupe/market.rs"]
mod market;
#[path = "anti_dupe/mixed.rs"]
mod mixed;
#[path = "anti_dupe/professions.rs"]
mod professions;
#[path = "anti_dupe/quests.rs"]
mod quests;
#[allow(
    dead_code,
    reason = "the magic tests' rows; this suite uses the mount, the pet and the emote"
)]
#[path = "magic_types/rows.rs"]
mod rows;
#[path = "anti_dupe/services.rs"]
mod services;
#[path = "anti_dupe/sim.rs"]
mod sim;
#[path = "anti_dupe/stall.rs"]
mod stall;
#[path = "anti_dupe/trade.rs"]
mod trade;
#[path = "anti_dupe/upgrades.rs"]
mod upgrades;
#[allow(
    dead_code,
    reason = "the combat tests' world; this suite uses its monster content only"
)]
#[path = "combat/world.rs"]
mod world;

use std::cell::RefCell;
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use ro_game::equipment::equipment_slot;
use ro_game::instance::LeaveReason;
use ro_game::item::{Container, Counterpart, EconomyReason, Exchange, Give, Receive, TxnAction};
use ro_protocol::enums::{EGoldLossType, EquipmentType};
use ro_util::{CharacterId, Gold};

use sim::{
    ARROW, AntiDupeSim, At, Fault, PENDING_DEADLINE, POTION, SWORD, Start, Stats, WARES, inv,
};

/// The proptests' seed (ChaCha), fixed so that every run draws the same cases.
const SEED: [u8; 32] = *b"rizeonline-task-33-anti-dupe-001";
/// Cases of `inventory_moves_never_duplicate_under_faults`.
const MOVE_CASES: u32 = 256;
/// Cases of `shop_buy_and_sell_conserve_items_and_gold_under_faults`.
const SHOP_CASES: u32 = 256;
/// Cases of `drop_and_pick_up_by_two_players_never_duplicate`.
const LOOT_CASES: u32 = 256;
/// The box life of the loot proptest (seconds): short enough for boxes to end within a case.
const LOOT_BOX_LIFE_S: f32 = 60.0;

fn runner(cases: u32) -> TestRunner {
    TestRunner::new_with_rng(
        Config {
            cases,
            failure_persistence: None,
            max_shrink_iters: 256,
            ..Config::default()
        },
        TestRng::from_seed(RngAlgorithm::ChaCha, &SEED),
    )
}

fn add(total: &RefCell<Stats>, run: &Stats) {
    let mut t = total.borrow_mut();
    t.jobs += run.jobs;
    t.exchanges_committed += run.exchanges_committed;
    t.write_behind_committed += run.write_behind_committed;
    t.refused += run.refused;
    t.delayed += run.delayed;
    t.crashed += run.crashed;
    t.reordered += run.reordered;
    t.kicked += run.kicked;
    t.handovers += run.handovers;
    t.loot_commits += run.loot_commits;
    t.taken += run.taken;
    t.expired += run.expired;
    t.expired_claimed += run.expired_claimed;
    t.checks += run.checks;
    t.take_offs += run.take_offs;
    t.kept_uses += run.kept_uses;
    t.carried_by_exchange += run.carried_by_exchange;
    t.carried_by_write_behind += run.carried_by_write_behind;
    t.saves += run.saves;
    t.save_decrements += run.save_decrements;
    t.clean_leaves += run.clean_leaves;
    t.clean_leaves_with_uses += run.clean_leaves_with_uses;
    t.trades += run.trades;
    t.trades_carrying += run.trades_carrying;
    t.trades_with_gold += run.trades_with_gold;
    t.trades_keeping_serials += run.trades_keeping_serials;
    t.trade_windows += run.trade_windows;
}

/// The consumable uses kept in memory ran and reached the database both ways (K173 (1), R-TEST-3):
/// carried by write-behind changes (and Exchanges when `exchanges`), and written by saves (the
/// periodic save step and the save of each leave, `AntiDupeSim::leave`); and clean leaves left
/// exactly their memory in the database.
fn kept_uses_ran(stats: &Stats, exchanges: bool) {
    assert!(
        stats.kept_uses >= 100,
        "too few uses kept in memory: {stats:?}"
    );
    assert!(
        stats.carried_by_write_behind > 0,
        "no write-behind change carried a use: {stats:?}"
    );
    if exchanges {
        assert!(
            stats.carried_by_exchange > 0,
            "no exchange carried a use: {stats:?}"
        );
    }
    assert!(stats.saves > 0, "no save was written: {stats:?}");
    assert!(stats.save_decrements > 0, "no save wrote a use: {stats:?}");
    assert!(
        stats.clean_leaves > 0,
        "no clean leave was checked: {stats:?}"
    );
    // K173 re-review m-3: a clean leave whose save wrote no use proves nothing about the uses.
    assert!(
        stats.clean_leaves_with_uses > 0,
        "no clean leave whose save carried a use was checked: {stats:?}"
    );
}

/// Every fault fired and the runs did what they were meant to (R-TEST-3).
fn faults_fired(stats: &Stats) {
    eprintln!("{stats:?}");
    assert!(stats.refused > 0, "no refusal fired: {stats:?}");
    assert!(stats.delayed > 0, "no delay fired: {stats:?}");
    assert!(stats.crashed > 0, "no lost answer fired: {stats:?}");
    assert!(stats.reordered > 0, "no reorder fired: {stats:?}");
    assert!(stats.kicked > 0, "no K145 disconnect happened: {stats:?}");
}

// ---------------------------------------------------------------- operations

/// One request or a passage of time.
#[derive(Debug, Clone)]
enum Op {
    Move {
        who: usize,
        from: u16,
        to: u16,
    },
    Equip {
        who: usize,
        slot: u16,
    },
    Unequip {
        who: usize,
    },
    /// A two-handed equip's one Rearrange of two moves (E2E-A fix round, review m-5): the right
    /// hand's item off into the inventory slot `to`, then the item of `from` into the right hand.
    TakeOffAndEquip {
        who: usize,
        from: u16,
        to: u16,
    },
    Split {
        who: usize,
        from: u16,
        to: u16,
        count: u32,
    },
    Destroy {
        who: usize,
        slot: u16,
    },
    Sort {
        who: usize,
    },
    Use {
        who: usize,
        slot: u16,
        count: u32,
    },
    UseArrows {
        who: usize,
        count: u32,
    },
    /// A potion's use as a cast's item (kept in memory, K173 (1)).
    Potion {
        who: usize,
        slot: u16,
    },
    /// An arrow release as a cast's item (kept in memory, K173 (1)).
    Release {
        who: usize,
        count: u32,
    },
    /// The periodic save of `who` now (K173 (1): it takes the uses kept in memory).
    Save {
        who: usize,
    },
    Buy {
        who: usize,
        ware: usize,
        count: i32,
    },
    Sell {
        who: usize,
        slot: u16,
        count: i32,
    },
    Kill {
        who: usize,
    },
    Loot {
        who: usize,
        slot: i32,
    },
    Leave {
        who: usize,
        reason: LeaveReason,
        to: usize,
    },
    Wait {
        ticks: u32,
    },
    Advance {
        secs: u64,
    },
}

fn run(sim: &mut AntiDupeSim, op: Op) {
    match op {
        Op::Move { who, from, to } => sim.move_item(who, from, to),
        Op::Equip { who, slot } => sim.equip(who, slot),
        Op::Unequip { who } => sim.unequip(who),
        Op::TakeOffAndEquip { who, from, to } => {
            // The slots come from the inventory as it is now, scanning from the drawn indices: a
            // sword to put on and an empty slot for the hand's item (random slots would almost
            // never name both). With an empty hand the sword goes on by the client's equip request
            // first, so a later take-off finds the hand filled (vacuum guard `take_offs`).
            let hand = equipment_slot(EquipmentType::WeaponRight).unwrap();
            let Some(player) = sim.player(who) else {
                return;
            };
            let first = |start: u16, wanted: &dyn Fn(u16) -> bool| {
                (0..SLOTS).map(|i| (start + i) % SLOTS).find(|s| wanted(*s))
            };
            let sword = first(from, &|s| {
                player
                    .inventory
                    .get(inv(s))
                    .is_some_and(|item| item.item == SWORD)
            });
            let free = first(to, &|s| player.inventory.get(inv(s)).is_none());
            let worn = player.inventory.get(hand).is_some();
            match (sword, free, worn) {
                (Some(sword), _, false) => sim.equip(who, sword),
                (Some(sword), Some(free), true) => {
                    sim.core(
                        who,
                        TxnAction::Moves {
                            moves: vec![(hand, inv(free)), (inv(sword), hand)],
                        },
                    );
                }
                _ => {}
            }
        }
        Op::Split {
            who,
            from,
            to,
            count,
        } => {
            sim.core(
                who,
                TxnAction::Split {
                    from: inv(from),
                    to: inv(to),
                    count,
                },
            );
        }
        Op::Destroy { who, slot } => {
            sim.core(who, TxnAction::Destroy { at: inv(slot) });
        }
        Op::Sort { who } => {
            sim.core(
                who,
                TxnAction::Sort {
                    container: Container::Inventory,
                },
            );
        }
        Op::Use { who, slot, count } => {
            sim.core(
                who,
                TxnAction::Use {
                    at: inv(slot),
                    count,
                },
            );
        }
        Op::UseArrows { who, count } => {
            sim.core(who, TxnAction::UseOf { item: ARROW, count });
        }
        Op::Potion { who, slot } => {
            sim.land_item(who, POTION, 1, Some(slot));
        }
        Op::Release { who, count } => {
            sim.land_item(who, ARROW, count, None);
        }
        Op::Save { who } => sim.save_now(who),
        Op::Buy { who, ware, count } => sim.buy(who, &[(WARES[ware], count)]),
        Op::Sell { who, slot, count } => sim.sell(who, slot, count),
        Op::Kill { who } => {
            sim.kill(who);
        }
        Op::Loot { who, slot } => sim.loot(who, &[slot]),
        Op::Leave { who, reason, to } => sim.leave(who, reason, to),
        Op::Wait { ticks } => sim.steps(ticks),
        Op::Advance { secs } => sim.advance(Duration::from_secs(secs)),
    }
    sim.step();
}

fn fault() -> impl Strategy<Value = Option<Fault>> {
    prop_oneof![
        8 => Just(None),
        1 => Just(Some(Fault::Refuse)),
        1 => (1u32..5).prop_map(|ticks| Some(Fault::Delay { ticks })),
        1 => Just(Some(Fault::CrashBeforeReply)),
        1 => Just(Some(Fault::Reorder)),
    ]
}

fn leave(players: usize, channels: usize) -> impl Strategy<Value = Op> {
    (
        0..players,
        prop_oneof![
            Just(LeaveReason::Logout),
            Just(LeaveReason::Transfer),
            Just(LeaveReason::Disconnected)
        ],
        0..channels,
    )
        .prop_map(|(who, reason, to)| Op::Leave { who, reason, to })
}

// ---------------------------------------------------------------- inventory moves

/// The inventory slots the move ops draw from.
const SLOTS: u16 = 8;

fn move_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        6 => (0u16..8, 0u16..8).prop_map(|(from, to)| Op::Move { who: 0, from, to }),
        2 => (0u16..8, 0u16..8, 1u32..60)
            .prop_map(|(from, to, count)| Op::Split { who: 0, from, to, count }),
        1 => (0u16..8).prop_map(|slot| Op::Equip { who: 0, slot }),
        1 => Just(Op::Unequip { who: 0 }),
        2 => (0u16..8, 0u16..8).prop_map(|(from, to)| Op::TakeOffAndEquip { who: 0, from, to }),
        1 => (0u16..8).prop_map(|slot| Op::Destroy { who: 0, slot }),
        1 => Just(Op::Sort { who: 0 }),
        1 => (0u16..8, 1u32..30).prop_map(|(slot, count)| Op::Use { who: 0, slot, count }),
        1 => (1u32..40).prop_map(|count| Op::UseArrows { who: 0, count }),
        3 => (0u16..8).prop_map(|slot| Op::Potion { who: 0, slot }),
        3 => (1u32..4).prop_map(|count| Op::Release { who: 0, count }),
        2 => Just(Op::Save { who: 0 }),
        2 => (1u32..4).prop_map(|ticks| Op::Wait { ticks }),
        1 => leave(1, 2),
    ]
}

/// Moves, swaps, splits, equips, the two-handed take-off's two-move Rearrange, destroys and
/// handovers of one character in two channels under every fault: the write-behind changes are
/// applied at once; a refused or unanswered one disconnects the player (K145), whose next entry
/// loads what the database holds. No merge: a move onto a stack of the same kind is refused
/// (merges only at the bank, which Phase 3 does not build; G-P3-41).
// covers: tcp:0x30:server_move_inventory_stack tcp:0x29:send_equip_item tcp:0x29:send_unequip_item
#[test]
fn inventory_moves_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(MOVE_CASES)
        .run(
            &(vec(move_op(), 10..40), vec(fault(), 64)),
            |(ops, faults)| {
                let mut sim = AntiDupeSim::new(
                    2,
                    &[Start {
                        gold: 1000,
                        items: vec![
                            (0, POTION, 40),
                            (1, POTION, 9990),
                            (2, ARROW, 500),
                            (3, SWORD, 1),
                            (4, SWORD, 1),
                        ],
                    }],
                );
                sim.faults(faults);
                for op in ops {
                    run(&mut sim, op);
                }
                sim.settle();
                add(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    assert!(stats.write_behind_committed >= 200, "{stats:?}");
    assert!(stats.handovers > 0, "{stats:?}");
    assert!(stats.take_offs > 0, "{stats:?}");
    kept_uses_ran(&stats, false);
}

// ---------------------------------------------------------------- shop

fn shop_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => (0usize..2, 0usize..3, 1i32..40).prop_map(|(who, ware, count)| Op::Buy {
            who,
            ware,
            count: if WARES[ware] == SWORD { 1 } else { count },
        }),
        3 => (0usize..2, 0u16..5, 1i32..60).prop_map(|(who, slot, count)| Op::Sell { who, slot, count }),
        2 => (0usize..2, 0u16..6, 0u16..6).prop_map(|(who, from, to)| Op::Move { who, from, to }),
        2 => (0usize..2, 0u16..5).prop_map(|(who, slot)| Op::Potion { who, slot }),
        2 => (0usize..2, 1u32..20).prop_map(|(who, count)| Op::Release { who, count }),
        1 => (0usize..2).prop_map(|who| Op::Save { who }),
        1 => (0usize..2, 0u16..6).prop_map(|(who, slot)| Op::Equip { who, slot }),
        1 => (0usize..2).prop_map(|who| Op::Unequip { who }),
        2 => (1u32..4).prop_map(|ticks| Op::Wait { ticks }),
        1 => leave(2, 2),
    ]
}

/// Purchases and sales of two characters, with moves, equips (a sale of an item whose equip is in
/// flight, Review Focus 1) and handovers between them, under every fault: an Exchange is applied
/// only after its commit and with its log rows, a refusal changes nothing, an unknown outcome
/// disconnects; the items and the gold only change by the log rows. The two channels draw new
/// serials from one range, so a purchase in one collides with a purchase in the other: the database
/// refuses the later (`SerialTaken`) and it is drawn again once (K58).
// covers: rpc:ModularPlayerCharacter_C.SendServerShopBuying rpc:ModularPlayerCharacter_C.SendServerShopSelling
#[test]
fn shop_buy_and_sell_conserve_items_and_gold_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(SHOP_CASES)
        .run(
            &(vec(shop_op(), 10..36), vec(fault(), 64)),
            |(ops, faults)| {
                let mut sim = AntiDupeSim::with_serials(
                    2,
                    &[
                        Start {
                            gold: 20_000,
                            items: vec![(0, POTION, 40), (1, SWORD, 1), (2, ARROW, 300)],
                        },
                        Start {
                            gold: 3_000,
                            items: vec![(0, ARROW, 100)],
                        },
                    ],
                    true,
                );
                // The second character plays in the other channel.
                sim.leave(1, LeaveReason::Logout, 1);
                sim.settle();
                sim.faults(faults);
                for op in ops {
                    run(&mut sim, op);
                }
                sim.settle();
                add(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    assert!(stats.exchanges_committed >= 100, "{stats:?}");
    assert!(stats.taken > 0, "no serial collision: {stats:?}");
    kept_uses_ran(&stats, true);
}

// ---------------------------------------------------------------- K173 (1): uses kept in memory

/// K173 (1), the emptied stack: three potions used in memory empty slot 0 while the database still
/// holds them; the purchase into the freed slot carries their decrement, so the database removes
/// the old row before the new stack takes the slot, and never takes the pieces from the new stack.
/// Then the same with a pick-up from a monster's box into the freed slot.
#[test]
fn an_emptied_stack_reaches_the_database_before_a_new_item_takes_its_slot() {
    let mut sim = AntiDupeSim::new(
        1,
        &[Start {
            gold: 10_000,
            items: vec![(0, POTION, 3), (1, SWORD, 1)],
        }],
    );
    let id = sim.chars[0].id;
    let potion_rows = |sim: &AntiDupeSim| -> Vec<i64> {
        sim.repo
            .held_items(id)
            .iter()
            .filter(|i| i.item_id == POTION.0)
            .map(|i| i.serial)
            .collect()
    };
    let old = potion_rows(&sim);
    assert_eq!(old.len(), 1);
    for _ in 0..3 {
        assert!(sim.land_item(0, POTION, 1, Some(0)), "vacuum guard: used");
    }
    assert_eq!(sim.memory(0).unwrap().1, vec![(1, SWORD, 1)]);
    assert_eq!(
        sim.stored(0).1,
        vec![(0, POTION, 3), (1, SWORD, 1)],
        "nothing written per use"
    );
    sim.buy(0, &[(POTION, 4)]);
    sim.settle();
    assert_eq!(
        sim.memory(0).unwrap().1,
        vec![(0, POTION, 4), (1, SWORD, 1)]
    );
    assert_eq!(sim.stored(0).1, vec![(0, POTION, 4), (1, SWORD, 1)]);
    let new = potion_rows(&sim);
    assert_eq!(new.len(), 1);
    assert_ne!(
        new, old,
        "the old potion row is gone, the new stack is whole"
    );
    assert_eq!(sim.stub.stats.carried_by_exchange, 1);

    // The new stack is used up as well; a monster's drop is picked up into the freed slot.
    for _ in 0..4 {
        assert!(sim.land_item(0, POTION, 1, Some(0)));
    }
    assert!(sim.kill(0));
    let before = sim.stub.stats.carried_by_exchange;
    sim.loot(0, &[0, 1, 2]);
    sim.settle();
    assert!(
        sim.stub.stats.loot_commits > 0,
        "vacuum guard: something was picked up"
    );
    assert!(
        sim.memory(0)
            .unwrap()
            .1
            .iter()
            .any(|(slot, _, _)| *slot == 0),
        "vacuum guard: the pick-up took the freed slot"
    );
    assert_eq!(sim.stub.stats.carried_by_exchange, before + 1);
}

/// K173 (1): one piece used in memory and one picked up into the same stack: the pick-up carries the
/// use, so the stored items and gold are the same before and after a commit that happened. The sim
/// has to count it (its ledger once took an unchanged state for "not committed").
#[test]
fn a_pick_up_that_replaces_a_used_piece_is_a_commit() {
    let mut sim = AntiDupeSim::new(
        1,
        &[Start {
            gold: 1_000,
            items: vec![(0, POTION, 40)],
        }],
    );
    assert!(sim.kill(0));
    assert!(sim.land_item(0, POTION, 1, Some(0)), "vacuum guard: used");
    sim.loot(0, &[0, 1, 2]);
    sim.settle();
    assert_eq!(sim.memory(0).unwrap().1, vec![(0, POTION, 40)]);
    assert_eq!(sim.stored(0).1, vec![(0, POTION, 40)]);
    assert_eq!(sim.stub.stats.carried_by_exchange, 1);
}

/// K173 (1): a stack partly used in memory is sold for exactly the pieces memory holds, the sale
/// carries the used pieces first, and the database ends equal to memory (a whole sale and a part).
#[test]
fn a_partly_used_stack_sells_exactly_its_memory_count() {
    for (sold, left) in [(70, 0u32), (20, 50)] {
        let mut sim = AntiDupeSim::new(
            1,
            &[Start {
                gold: 1_000,
                items: vec![(0, ARROW, 100)],
            }],
        );
        for _ in 0..10 {
            assert!(sim.land_item(0, ARROW, 3, None), "vacuum guard: released");
        }
        assert_eq!(sim.memory(0).unwrap(), (1_000, vec![(0, ARROW, 70)]));
        sim.sell(0, 0, sold);
        sim.settle();
        let held = if left == 0 {
            vec![]
        } else {
            vec![(0, ARROW, left)]
        };
        let memory = sim.memory(0).unwrap();
        assert_eq!(memory.1, held, "sold {sold}");
        assert_eq!(sim.stored(0), memory, "sold {sold}: the database is memory");
        assert_eq!(
            (
                sim.stub.stats.exchanges_committed,
                sim.stub.stats.carried_by_exchange
            ),
            (1, 1),
            "vacuum guard: the sale committed carrying the used arrows"
        );
    }
}

// ---------------------------------------------------------------- drop and pick-up

fn loot_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        2 => (0usize..2).prop_map(|who| Op::Kill { who }),
        5 => (0usize..2, 0i32..3).prop_map(|(who, slot)| Op::Loot { who, slot }),
        2 => (0u64..40).prop_map(|secs| Op::Advance { secs }),
        1 => (1u32..4).prop_map(|ticks| Op::Wait { ticks }),
        1 => (0usize..2, 1i32..5).prop_map(|(who, count)| Op::Buy { who, ware: 0, count }),
        1 => leave(2, 1),
    ]
}

/// The monster's drop picked up by two players in every order, with the owner's window, box
/// expiry, handovers and every fault: each entry is given at most once. Then an item a player gave away
/// (at the item core's seam) taken over by two players in one tick: the database stores the serial once
/// and refuses the second insert as a dupe attempt.
// covers: rpc:ModularPlayerCharacter_C.TryToLootBox rpc:ModularPlayerCharacter_C.LootItem
#[test]
fn drop_and_pick_up_by_two_players_never_duplicate() {
    let total = RefCell::new(Stats::default());
    runner(LOOT_CASES)
        .run(
            &(vec(loot_op(), 10..36), vec(fault(), 64)),
            |(ops, faults)| {
                let mut sim = AntiDupeSim::build(
                    1,
                    &[
                        Start {
                            gold: 1_000,
                            items: vec![(0, POTION, 5)],
                        },
                        Start {
                            gold: 0,
                            items: vec![],
                        },
                    ],
                    false,
                    LOOT_BOX_LIFE_S,
                );
                sim.faults(faults);
                for op in ops {
                    run(&mut sim, op);
                }
                sim.settle();
                add(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    assert!(stats.loot_commits >= 40, "{stats:?}");
    assert!(stats.expired > 0, "no box expired: {stats:?}");
    assert!(
        stats.expired_claimed > 0,
        "no box expired while a pick-up was pending: {stats:?}"
    );

    // A pick-up whose player leaves before its answer (Task 33 ruling, spec 11.4): nobody else
    // takes the claimed entries meanwhile, and the late answers settle them: the refused gold is
    // offered again, the committed potion is taken once.
    let mut sim = AntiDupeSim::new(
        1,
        &[
            Start {
                gold: 0,
                items: vec![],
            },
            Start {
                gold: 0,
                items: vec![],
            },
        ],
    );
    assert!(sim.kill(0));
    // The owner's window passes: the other player may take as well.
    sim.advance(Duration::from_secs(31));
    sim.stub.paused = true;
    sim.faults([Some(Fault::Refuse), None]);
    let jobs = sim.job_count();
    sim.loot(0, &[0, 1]);
    assert_eq!(sim.job_count(), jobs + 2, "the gold and the potion");
    sim.leave(0, LeaveReason::Logout, 0);
    sim.step();
    sim.advance(PENDING_DEADLINE);
    sim.step();
    assert!(sim.player(0).is_none(), "it left without the answers");
    let jobs = sim.job_count();
    sim.loot(1, &[0, 1]);
    sim.settle();
    assert_eq!(
        sim.job_count(),
        jobs,
        "the claimed entries are nobody else's meanwhile"
    );
    let jobs = sim.job_count();
    sim.loot(1, &[0, 1]);
    assert_eq!(
        sim.job_count(),
        jobs + 1,
        "the refused gold is offered again"
    );
    sim.settle();
    assert_eq!(sim.stored(0).1, vec![(0, POTION, 1)]);
    assert!(sim.stored(1).0 > 0, "the gold, once");

    // Route (b) of the ruling (re-review I-2): the two pick-ups' answers arrive in one tick; the
    // first one's outcome is unknown, which disconnects the player (K145) before the second one's
    // answer is applied. The second pick-up is still settled: refused, its entry is offered again.
    let mut sim = AntiDupeSim::new(
        1,
        &[
            Start {
                gold: 0,
                items: vec![],
            },
            Start {
                gold: 0,
                items: vec![],
            },
        ],
    );
    assert!(sim.kill(0));
    sim.advance(Duration::from_secs(31));
    sim.stub.paused = true;
    sim.faults([Some(Fault::CrashBeforeReply), Some(Fault::Refuse)]);
    let jobs = sim.job_count();
    sim.loot(0, &[0, 1]);
    assert_eq!(sim.job_count(), jobs + 2, "the gold and the potion");
    let kicked = sim.stub.stats.kicked;
    sim.settle();
    assert_eq!(
        sim.stub.stats.kicked,
        kicked + 1,
        "disconnected by the gold's answer"
    );
    let jobs = sim.job_count();
    sim.loot(1, &[0, 1]);
    assert_eq!(
        sim.job_count(),
        jobs + 1,
        "the refused potion is offered again"
    );
    sim.settle();
    assert_eq!(sim.stored(1).1, vec![(0, POTION, 1)], "taken once");

    // The item leaves the inventory in a commit; afterwards two players insert it again with its own
    // serial in one tick. Neither holds it before its commit, so only the database's key stands between
    // them (an item a player holds is refused in memory: `item_txn::registry`).
    let mut sim = AntiDupeSim::new(
        1,
        &[
            Start {
                gold: 0,
                items: vec![(0, SWORD, 1)],
            },
            Start {
                gold: 0,
                items: vec![],
            },
        ],
    );
    let sword = *sim.player(0).unwrap().inventory.get(inv(0)).unwrap();
    assert!(sim.core(
        0,
        TxnAction::Exchange(Exchange {
            receive: vec![],
            give: vec![Give {
                at: inv(0),
                count: 1,
            }],
            gold_delta: 0,
            reason: EconomyReason::Trade,
            counterpart: Counterpart::Player(CharacterId(99)),
        })
    ));
    sim.settle();
    assert_eq!(sim.stored(0), (0, vec![]));
    let take_over = TxnAction::Exchange(Exchange {
        receive: vec![Receive::Existing(sword)],
        give: vec![],
        gold_delta: 0,
        reason: EconomyReason::Trade,
        counterpart: Counterpart::Player(CharacterId(99)),
    });
    let jobs = sim.job_count();
    assert!(sim.core(0, take_over.clone()));
    assert!(sim.core(1, take_over));
    assert_eq!(
        sim.job_count(),
        jobs + 2,
        "both requests reach the database"
    );
    sim.settle();
    let held: Vec<usize> = (0..2)
        .filter(|w| sim.stored(*w).1 == vec![(0, SWORD, 1)])
        .collect();
    assert_eq!(held.len(), 1, "one copy: {held:?}");
    assert_eq!(
        sim.job_count(),
        jobs + 2,
        "the refused insert is not drawn again"
    );
}

// ---------------------------------------------------------------- crash before the reply

/// The commit of a purchase, a sale and a pick-up whose answer is lost (the writer answers
/// `OutcomeUnknown` or ends without an answer): the player is disconnected and never retried
/// (K145), and its next entry holds each change once. Then a process crash after the commits and
/// before any answer: everything committed is there once; a crash before the commits loses only
/// the jobs the database never saw.
#[test]
fn crash_before_the_commit_reply_loses_nothing_and_duplicates_nothing() {
    let mut sim = AntiDupeSim::new(
        1,
        &[
            Start {
                gold: 1_000,
                items: vec![(0, POTION, 40), (1, SWORD, 1)],
            },
            Start {
                gold: 0,
                items: vec![],
            },
        ],
    );
    let potions = |sim: &AntiDupeSim| -> u32 {
        sim.stored(0)
            .1
            .iter()
            .filter(|(_, item, _)| *item == POTION)
            .map(|(_, _, n)| n)
            .sum()
    };
    let swords = |sim: &AntiDupeSim| {
        sim.stored(0)
            .1
            .iter()
            .filter(|(_, item, _)| *item == SWORD)
            .count()
    };
    for case in ["purchase", "sale", "pick-up"] {
        let (gold, _) = sim.stored(0);
        let (held, worn) = (potions(&sim), swords(&sim));
        let jobs = sim.job_count();
        sim.faults([Some(Fault::CrashBeforeReply)]);
        match case {
            "purchase" => sim.buy(0, &[(SWORD, 1)]),
            "sale" => sim.sell(0, 0, 10),
            _ => {
                assert!(sim.kill(0));
                sim.loot(0, &[1]);
            }
        }
        assert_eq!(sim.job_count(), jobs + 1, "{case}: one Exchange");
        let kicked = sim.stub.stats.kicked;
        sim.steps(3);
        assert_eq!(
            sim.stub.stats.kicked,
            kicked + 1,
            "{case}: disconnected (K145)"
        );
        sim.settle();
        assert_eq!(sim.job_count(), jobs + 1, "{case}: never tried again");
        assert_eq!(
            sim.memory(0),
            Some(sim.stored(0)),
            "{case}: the next entry holds it"
        );
        let after = sim.stored(0).0;
        match case {
            "purchase" => {
                assert_eq!((after, swords(&sim)), (gold - 600, worn + 1));
            }
            "sale" => {
                assert!(after > gold, "the sale paid once: {after}");
                assert_eq!(potions(&sim), held - 10);
            }
            _ => assert_eq!(potions(&sim), held + 1, "one potion picked up, once"),
        }
    }
    assert_eq!(sim.stub.stats.crashed, 3);
    // The taken entry is never offered again, also not to the other player after the window.
    sim.advance(Duration::from_secs(31));
    let jobs = sim.job_count();
    sim.loot(1, &[1]);
    sim.step();
    assert_eq!(sim.job_count(), jobs, "the entry is taken for good");

    // A process crash after the commits, before any answer is read.
    let mut sim = AntiDupeSim::new(
        2,
        &[
            Start {
                gold: 1_000,
                items: vec![(0, POTION, 40), (1, SWORD, 1)],
            },
            Start {
                gold: 1_000,
                items: vec![],
            },
        ],
    );
    sim.leave(1, LeaveReason::Logout, 1);
    sim.settle();
    sim.stub.paused = true;
    sim.buy(0, &[(SWORD, 1)]);
    sim.buy(1, &[(POTION, 2)]);
    sim.move_item(0, 0, 7);
    sim.step();
    sim.stub.paused = false;
    sim.persist_now();
    sim.restart();
    sim.settle();
    assert_eq!(
        sim.stored(0),
        (400, vec![(1, SWORD, 1), (2, SWORD, 1), (7, POTION, 40)])
    );
    assert_eq!(sim.stored(1), (600, vec![(0, POTION, 2)]));

    // A process crash before the commits: the queued jobs are gone with the process, memory
    // starts again from what the database holds.
    let before = (sim.stored(0), sim.stored(1));
    sim.stub.paused = true;
    sim.buy(0, &[(SWORD, 1)]);
    sim.move_item(0, 7, 8);
    sim.step();
    sim.restart();
    sim.settle();
    assert_eq!((sim.stored(0), sim.stored(1)), before);
}

// ---------------------------------------------------------------- handover

/// How the pending purchase of the handover test ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Commit,
    Refuse,
    /// The commit's answer is lost: the player is disconnected (K145).
    Unknown,
    /// No answer within `pending_deadline`: the player leaves without it; the next channel takes
    /// it only after the database answered.
    Deadline,
}

/// A logout, a gate and a channel change while a purchase waits for its commit: the player stays
/// in its channel until the answer (or the deadline), starts nothing new meanwhile, and enters the
/// next channel only after the database answered; it holds the sword and the gold there exactly
/// as the database does. The gate's cost is a Consume beside the pending purchase: one that the
/// gold the purchase holds back does not cover is refused, a smaller one is paid at once.
///
/// The gate's and the channel change's leave is the zone transfer's leave (`LeaveReason::Transfer`,
/// proposed once World issued the transfer); the sim's players have no UDP session to be issued
/// one, so the leave is the input the transfer ends in. World's side of both (the arrival waits for
/// the final save) is `transfer.rs`'s `arrival_waits_for_the_old_final_save`.
#[test]
fn handover_with_a_pending_exchange_waits_and_never_duplicates() {
    let mut cases = 0;
    for (label, reason, gate) in [
        ("logout", LeaveReason::Logout, false),
        ("gate", LeaveReason::Transfer, true),
        ("channel change", LeaveReason::Transfer, false),
    ] {
        for outcome in [
            Outcome::Commit,
            Outcome::Refuse,
            Outcome::Unknown,
            Outcome::Deadline,
        ] {
            let case = format!("{label}, {outcome:?}");
            let mut sim = AntiDupeSim::new(
                2,
                &[Start {
                    gold: 1_000,
                    items: vec![(0, POTION, 40)],
                }],
            );
            sim.stub.paused = true;
            sim.faults([match outcome {
                Outcome::Refuse => Some(Fault::Refuse),
                Outcome::Unknown => Some(Fault::CrashBeforeReply),
                Outcome::Commit | Outcome::Deadline => None,
            }]);
            sim.buy(0, &[(SWORD, 1)]);
            assert!(sim.player(0).unwrap().has_pending_txn(), "{case}");
            let mut paid = 0;
            if gate {
                let jobs = sim.job_count();
                // 1,000 gold, 600 held back by the purchase: a cost of 500 is not covered.
                sim.core(
                    0,
                    TxnAction::Pay {
                        amount: Gold(500),
                        reason: EGoldLossType::GateTeleport,
                    },
                );
                assert_eq!(sim.job_count(), jobs, "{case}: the cost is refused");
                assert!(sim.core(
                    0,
                    TxnAction::Pay {
                        amount: Gold(300),
                        reason: EGoldLossType::GateTeleport,
                    },
                ));
                assert_eq!(sim.memory(0).unwrap().0, 700, "{case}: paid at once");
                paid = 300;
            }
            sim.leave(0, reason, 1);
            for _ in 0..10 {
                sim.step();
                let p = sim
                    .player(0)
                    .unwrap_or_else(|| panic!("{case}: the leave waits"));
                assert!(p.has_pending_txn(), "{case}");
                assert!(
                    matches!(sim.chars[0].at, At::In { channel: 0, .. }),
                    "{case}"
                );
            }
            // A leaving player starts nothing.
            let jobs = sim.job_count();
            sim.move_item(0, 0, 5);
            sim.buy(0, &[(POTION, 1)]);
            sim.step();
            assert_eq!(sim.job_count(), jobs, "{case}: nothing new starts");
            if outcome == Outcome::Deadline {
                sim.advance(PENDING_DEADLINE);
                sim.step();
                assert!(sim.player(0).is_none(), "{case}: it left at the deadline");
                // The next channel waits for the database's answer.
                sim.steps(10);
                assert!(
                    matches!(sim.chars[0].at, At::Transit { to: 1 }),
                    "{case}: the barrier holds"
                );
            }
            sim.stub.paused = false;
            sim.settle();
            assert!(
                matches!(sim.chars[0].at, At::In { channel: 1, .. }),
                "{case}: in the next channel"
            );
            let bought = outcome != Outcome::Refuse;
            let expected = if bought {
                (400 - paid, vec![(0, POTION, 40), (1, SWORD, 1)])
            } else {
                (1_000 - paid, vec![(0, POTION, 40)])
            };
            assert_eq!(sim.stored(0), expected, "{case}");
            assert_eq!(sim.memory(0), Some(expected), "{case}");
            cases += 1;
        }
    }
    assert_eq!(cases, 12, "vacuum guard");
}

// ---------------------------------------------------------------- stale writes

/// `item_instance.md` §4: a stale write-behind snapshot never moves an item back after a trade or a
/// handover. A character save taken before a sale and a move and written after them changes no
/// item and no gold (saves never carry either); a stale item write (two moves of one stack
/// committed newest first, which the writer's per-character order never does) is refused by the
/// conditional write, the player is disconnected (K145) and enters with what the database holds;
/// a save of the old channel written after a move in the new one changes nothing either.
#[test]
fn stale_snapshot_never_moves_an_item_back() {
    let mut sim = AntiDupeSim::new(
        2,
        &[Start {
            gold: 1_000,
            items: vec![(0, POTION, 40), (1, SWORD, 1)],
        }],
    );
    let stale = sim.player(0).unwrap().snapshot();
    sim.sell(0, 1, 1);
    sim.move_item(0, 0, 5);
    sim.settle();
    let after = sim.stored(0);
    assert_eq!(after.1, vec![(5, POTION, 40)]);
    assert!(after.0 > 1_000);
    sim.save(&stale);
    assert_eq!(sim.stored(0), after, "a stale save moves nothing back");
    sim.leave(0, LeaveReason::Logout, 0);
    sim.settle();
    assert_eq!(
        sim.memory(0),
        Some(after.clone()),
        "the next entry loads the sale"
    );

    // Two moves committed newest first: 6 -> 7 finds the stack at 5 and is refused; 5 -> 6
    // commits. The stack is stored once, at 6, and never back at 5.
    sim.stub.paused = true;
    sim.move_item(0, 5, 6);
    sim.step();
    sim.move_item(0, 6, 7);
    sim.step();
    assert_eq!(sim.memory(0).unwrap().1, vec![(7, POTION, 40)]);
    sim.stub.paused = false;
    let kicked = sim.stub.stats.kicked;
    sim.reverse_next_commits(0);
    sim.steps(3);
    assert_eq!(sim.stub.stats.kicked, kicked + 1, "disconnected (K145)");
    assert_eq!(sim.stored(0).1, vec![(6, POTION, 40)]);
    sim.settle();
    assert_eq!(sim.memory(0).unwrap().1, vec![(6, POTION, 40)]);

    // A save of the old channel written after a move in the new one.
    let stale = sim.player(0).unwrap().snapshot();
    sim.leave(0, LeaveReason::Transfer, 1);
    sim.settle();
    sim.move_item(0, 6, 9);
    sim.settle();
    sim.save(&stale);
    assert_eq!(sim.stored(0).1, vec![(9, POTION, 40)]);
    assert_eq!(sim.memory(0), Some(sim.stored(0)));
}

// ---------------------------------------------------------------- double requests

/// Two equal requests in one tick (a double click, Review Focus 1) are applied once: a purchase,
/// a sale of one slot, a move of one stack, a pick-up of one entry by one player and by two.
#[test]
fn double_requests_in_one_tick_apply_once() {
    let mut sim = AntiDupeSim::new(
        1,
        &[
            Start {
                gold: 1_000,
                items: vec![(0, POTION, 40), (1, SWORD, 1)],
            },
            Start {
                gold: 1_000,
                items: vec![],
            },
        ],
    );
    let mut cases = 0;
    let mut once = |sim: &mut AntiDupeSim, what: &str, f: &dyn Fn(&mut AntiDupeSim)| {
        sim.stub.paused = true;
        let jobs = sim.job_count();
        f(sim);
        sim.step();
        assert_eq!(sim.job_count(), jobs + 1, "{what}: one transaction");
        sim.settle();
        cases += 1;
    };
    once(&mut sim, "purchase", &|sim| {
        sim.buy(0, &[(SWORD, 1)]);
        sim.buy(0, &[(SWORD, 1)]);
    });
    assert_eq!(
        sim.stored(0),
        (400, vec![(0, POTION, 40), (1, SWORD, 1), (2, SWORD, 1)])
    );
    once(&mut sim, "sale", &|sim| {
        sim.sell(0, 2, 1);
        sim.sell(0, 2, 1);
    });
    let (gold, items) = sim.stored(0);
    assert!(gold > 400);
    assert_eq!(items, vec![(0, POTION, 40), (1, SWORD, 1)]);
    once(&mut sim, "move", &|sim| {
        sim.move_item(0, 0, 5);
        sim.move_item(0, 0, 6);
    });
    assert_eq!(sim.stored(0).1, vec![(1, SWORD, 1), (5, POTION, 40)]);
    assert!(sim.kill(0));
    once(&mut sim, "pick-up by one player", &|sim| {
        sim.loot(0, &[1, 1]);
    });
    assert_eq!(sim.stored(0).1, vec![(1, SWORD, 1), (5, POTION, 41)]);
    // The monster comes back (corpse 5 s, respawn 20 s) and drops again.
    sim.advance(Duration::from_secs(26));
    assert!(sim.kill(0));
    // The owner's window passes: both may take.
    sim.advance(Duration::from_secs(31));
    once(&mut sim, "pick-up by two players", &|sim| {
        sim.loot(0, &[1]);
        sim.loot(1, &[1]);
    });
    let potions: u32 = (0..2)
        .flat_map(|w| sim.stored(w).1)
        .filter(|(_, item, _)| *item == POTION)
        .map(|(_, _, n)| n)
        .sum();
    assert_eq!(potions, 42, "the second drop's potion once");
    assert_eq!(cases, 5, "vacuum guard");
}

/// R-ARCH-7 "the serial generator is persistent" (T33 m-7): a generator that started again at the
/// serials of its first run after a process crash (as a counter that is not persistent would) draws
/// serials the database holds. The primary key refuses each (`SerialTaken`), the instance draws
/// again once, and no serial is ever held twice. The serial drawn again belongs to another
/// character: one the buyer holds itself is caught by its own inventory before the database (the
/// purchase is refused as stale), so the database's key is only the guard for another holder.
#[test]
fn a_restarted_serial_generator_never_duplicates_a_serial() {
    let start = || Start {
        gold: 10_000,
        items: vec![],
    };
    let mut sim = AntiDupeSim::new(2, &[start(), start()]);
    sim.buy(0, &[(SWORD, 1)]);
    sim.settle();
    let first = sim.stored(0);
    assert_eq!(first.1.len(), 1, "vacuum guard: one sword bought");
    sim.restart_with(true);
    sim.settle();
    // While its holder is in the channel, the instance's registry draws again before anything is
    // queued (Phase 4 Task 9); the database meets the serial when nobody here holds it.
    let taken = sim.stub.stats.taken;
    sim.buy(1, &[(SWORD, 1)]);
    sim.settle();
    assert_eq!(sim.stub.stats.taken, taken, "drawn again in memory");
    sim.sell(1, 0, 1);
    sim.settle();
    sim.restart_with(true);
    sim.settle();
    // The holder moves to the other channel: no registry of this one sees its sword.
    sim.leave(0, LeaveReason::Transfer, 1);
    sim.settle();
    sim.buy(1, &[(SWORD, 1)]);
    sim.settle();
    assert!(
        sim.stub.stats.taken > taken,
        "vacuum guard: the restarted generator drew the stored serial"
    );
    assert_eq!(sim.stored(0), first, "the first holder keeps its sword");
    let second = sim.stored(1);
    assert_eq!(
        second
            .1
            .iter()
            .filter(|(_, item, _)| *item == SWORD)
            .count(),
        1
    );
    let (held_first, held_second) = (sim.stored_serials(0), sim.stored_serials(1));
    assert_eq!((held_first.len(), held_second.len()), (1, 1));
    assert!(
        held_first.iter().all(|s| !held_second.contains(s)),
        "no serial held twice: {held_first:?} {held_second:?}"
    );
    for who in 0..2 {
        assert_eq!(
            sim.memory(who),
            Some(sim.stored(who)),
            "memory holds what the database holds"
        );
    }
}
