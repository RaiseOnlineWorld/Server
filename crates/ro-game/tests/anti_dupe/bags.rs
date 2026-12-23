//! The bags in the anti-dupe proof (plan Phase 4 Task 7; spec §11.4; `docs/phase-3/anti-dupe.md`
//! row "bags"): `ServerBagProcess` operations 0..3 as the inbound seam calls them
//! (`ro_game::item::bag::bag_process`), mixed with inventory moves, potion uses kept in memory
//! (K173 (1), K176: a bag move of a used stack carries its decrement), saves, a bag taken off
//! (c2s 0x29/0x00) and handovers, under every fault. The invariant is the suite's
//! (`AntiDupeSim::check`): a bag item is held once, in memory and in the database (container 4),
//! and the totals never grow.

use std::cell::RefCell;
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_game::instance::LeaveReason;
use ro_game::item::bag::BagRequest;
use ro_game::item::{Container, SlotRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EquipmentType, MmoBagInvOpr};
use ro_protocol::tcp::SendUnequipItem;
use ro_util::Clock;

use super::sim::{ARROW, AntiDupeSim, BAG, Fault, POTION, SWORD, Start, Stats};
use super::{Op, add, fault, faults_fired, leave, run, runner};

/// Cases of `bag_operations_never_duplicate_under_faults`.
const BAG_CASES: u32 = 256;
/// The bag slots the operations draw from: tab 0's first eight and tab 1's first eight.
const BAG_SLOTS: [u16; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 25, 26, 27, 28, 29, 30, 31, 32];
/// The inventory slots the operations draw from.
const INV_SLOTS: u16 = 8;

/// One step of a bag run: a bag request or an operation of the suite.
#[derive(Debug, Clone)]
enum Step {
    /// `ServerBagProcess`; an `amount` of 0 asks for the source's whole stack as memory holds it
    /// (the client's drag), any other is sent as drawn.
    Bag {
        opr: MmoBagInvOpr,
        tab: i32,
        source: i32,
        target: i32,
        amount: i32,
    },
    /// A stack dragged onto the stack of its kind on the operation's other side (K186); nothing
    /// without such a pair.
    Merge {
        opr: MmoBagInvOpr,
    },
    /// The clock passes the next end of an item the character holds, wherever it lies (K191).
    EndRental,
    /// c2s 0x29/0x00 of the bag worn in tab 0's slot (19).
    TakeOffBag,
    Core(Op),
}

fn bag_index(i: usize) -> i32 {
    i32::from(BAG_SLOTS[i % BAG_SLOTS.len()])
}

fn step() -> impl Strategy<Value = Step> {
    let whole = prop_oneof![6 => Just(0i32), 1 => 1i32..60];
    prop_oneof![
        2 => (0i32..3).prop_map(|source| Step::Bag {
            opr: MmoBagInvOpr::BagItemInit, tab: 0, source, target: 0, amount: 0,
        }),
        5 => (0i32..2, 0i32..8, 0usize..8, whole.clone()).prop_map(|(tab, source, slot, amount)| {
            Step::Bag {
                opr: MmoBagInvOpr::InvToBag,
                tab,
                source,
                target: tab * 25 + bag_index(slot) % 25,
                amount,
            }
        }),
        4 => (0usize..16, 0i32..8, whole).prop_map(|(slot, target, amount)| Step::Bag {
            opr: MmoBagInvOpr::BagtoToInv, tab: 0, source: bag_index(slot), target, amount,
        }),
        2 => (0usize..16, 0usize..16).prop_map(|(a, b)| Step::Bag {
            opr: MmoBagInvOpr::BagToBag, tab: 0, source: bag_index(a), target: bag_index(b), amount: 0,
        }),
        3 => prop_oneof![
            Just(MmoBagInvOpr::InvToBag),
            Just(MmoBagInvOpr::BagtoToInv),
        ]
        .prop_map(|opr| Step::Merge { opr }),
        1 => Just(Step::TakeOffBag),
        1 => Just(Step::EndRental),
        3 => (0usize..2, 1i32..30).prop_map(|(ware, count)| Step::Core(Op::Buy { who: 0, ware, count })),
        2 => (0u16..INV_SLOTS, 1i32..20).prop_map(|(slot, count)| Step::Core(Op::Sell { who: 0, slot, count })),
        1 => Just(Step::Core(Op::Kill { who: 0 })),
        2 => (0i32..3).prop_map(|slot| Step::Core(Op::Loot { who: 0, slot })),
        2 => (0u16..INV_SLOTS, 0u16..INV_SLOTS).prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        4 => (0u16..INV_SLOTS).prop_map(|slot| Step::Core(Op::Potion { who: 0, slot })),
        2 => (1u32..4).prop_map(|count| Step::Core(Op::Release { who: 0, count })),
        2 => Just(Step::Core(Op::Save { who: 0 })),
        2 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => leave(1, 2).prop_map(Step::Core),
    ]
}

/// The pieces of the stack at `at` in `who`'s memory; 0 for an empty slot or no player.
fn pieces(sim: &AntiDupeSim, at: Option<SlotRef>) -> i32 {
    at.and_then(|at| sim.player(0).and_then(|p| p.inventory.get(at)))
        .map_or(0, |held| i32::try_from(held.amount).unwrap())
}

fn slot(container: Container, index: i32) -> Option<SlotRef> {
    u16::try_from(index)
        .ok()
        .and_then(|index| SlotRef::new(container, index))
}

/// The slots of a merge of `opr`: the first two stacks of one kind on its two sides.
fn merge_pair(sim: &AntiDupeSim, opr: MmoBagInvOpr) -> Option<(SlotRef, SlotRef)> {
    let (from, to) = match opr {
        MmoBagInvOpr::InvToBag => (Container::Inventory, Container::Bag),
        _ => (Container::Bag, Container::Inventory),
    };
    let inventory = &sim.player(0)?.inventory;
    inventory
        .entries(from)
        .filter(|e| e.is_stack)
        .find_map(|source| {
            inventory
                .entries(to)
                .find(|e| e.at != source.at && e.item.item == source.item.item)
                .map(|target| (source.at, target.at))
        })
}

fn run_step(sim: &mut AntiDupeSim, step: Step) {
    match step {
        Step::Merge { opr } => {
            if let Some((from, to)) = merge_pair(sim, opr) {
                let in_bag = if opr == MmoBagInvOpr::InvToBag {
                    to
                } else {
                    from
                };
                let tab = i32::from(in_bag.index() / 25);
                let (source, target) = (i32::from(from.index()), i32::from(to.index()));
                let amount = pieces(sim, Some(from));
                sim.bag(0, request(opr, tab, source, target, amount));
            }
            sim.step();
        }
        Step::Bag {
            opr,
            tab,
            source,
            target,
            amount,
        } => {
            let amount = if amount != 0 {
                amount
            } else {
                let from = match opr {
                    MmoBagInvOpr::InvToBag => slot(Container::Inventory, source),
                    _ => slot(Container::Bag, source),
                };
                pieces(sim, from)
            };
            sim.bag(
                0,
                BagRequest {
                    opr,
                    tab,
                    source,
                    target,
                    amount,
                },
            );
            sim.step();
        }
        Step::EndRental => {
            let end = sim
                .player(0)
                .and_then(|p| p.inventory.all().filter_map(|e| e.item.expires_at).min());
            if let Some(end) = end {
                let left = end.as_millisecond() - sim.clock.unix_millis();
                sim.advance(Duration::from_millis(u64::try_from(left).unwrap_or(0)));
            }
            sim.step();
        }
        Step::TakeOffBag => {
            sim.tcp_input(
                0,
                TcpMessage::SendUnequipItem(SendUnequipItem {
                    item_id: BAG.0,
                    equip_slot_type: EquipmentType::CospBag1,
                }),
            );
            sim.step();
        }
        Step::Core(op) => run(sim, op),
    }
}

fn request(opr: MmoBagInvOpr, tab: i32, source: i32, target: i32, amount: i32) -> BagRequest {
    BagRequest {
        opr,
        tab,
        source,
        target,
        amount,
    }
}

fn add_bags(total: &RefCell<Stats>, run: &Stats) {
    add(total, run);
    let mut t = total.borrow_mut();
    t.bag_ops += run.bag_ops;
    t.bag_commits += run.bag_commits;
    t.bag_carried += run.bag_carried;
    t.bag_merges += run.bag_merges;
    t.bag_while_pending += run.bag_while_pending;
    t.bags_expired += run.bags_expired;
    t.items_expired += run.items_expired;
}

/// Bag operations of one character in two channels under every fault, beside potion uses kept in
/// memory, saves and handovers: a refused or unanswered change disconnects the player (K145) and
/// its next entry loads what the database holds; no item is ever held twice or made, a bag move of
/// a used stack carries the use first.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess
#[test]
fn bag_operations_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(BAG_CASES)
        .run(
            &(vec(step(), 10..50), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::build_timed(
                    2,
                    &[Start {
                        gold: 1000,
                        items: vec![
                            (0, BAG, 1),
                            (1, BAG, 1),
                            (2, POTION, 40),
                            (3, ARROW, 500),
                            (4, SWORD, 1),
                            (5, SWORD, 1),
                        ],
                    }],
                    false,
                    600.0,
                    // One sword and the arrows end after two and three days.
                    &[(4, 48), (3, 72)],
                );
                // A bag is worn from the start: every case has an open tab.
                assert!(sim.bag(0, request(MmoBagInvOpr::BagItemInit, 0, 0, 0, 0)));
                sim.settle();
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                add_bags(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    // Vacuum guards (R-TEST-3): the bag operations ran, committed and carried uses.
    assert!(stats.bag_ops >= 300, "too few bag operations: {stats:?}");
    assert!(stats.bag_commits >= 100, "too few bag commits: {stats:?}");
    assert!(
        stats.bag_carried > 0,
        "no bag move carried a use: {stats:?}"
    );
    assert!(stats.bag_merges > 0, "no bag merge committed: {stats:?}");
    assert!(
        stats.bag_while_pending > 0,
        "no bag request met a pending exchange: {stats:?}"
    );
    assert!(stats.exchanges_committed > 0, "no exchange: {stats:?}");
    assert!(stats.loot_commits > 0, "no pick-up: {stats:?}");
    assert!(stats.bags_expired > 0, "no worn bag ended: {stats:?}");
    assert!(stats.items_expired > 0, "no other item ended: {stats:?}");
    assert!(stats.handovers > 0, "{stats:?}");
}

/// K173 (1), G-P3-144: three potions used in memory, then the stack moved into a bag whole: the
/// move carries the decrement first, so the database holds the 37 in the bag slot (container 4) and
/// never the 40; the bag items and the worn bag's expiry come back with the next entry.
#[test]
fn a_bag_move_carries_the_uses_and_the_bag_survives_a_reentry() {
    let mut sim = AntiDupeSim::new(
        1,
        &[Start {
            gold: 100,
            items: vec![(0, BAG, 1), (2, POTION, 40)],
        }],
    );
    let id = sim.chars[0].id;
    assert!(sim.bag(0, request(MmoBagInvOpr::BagItemInit, 0, 0, 0, 0)));
    sim.settle();
    for _ in 0..3 {
        assert!(sim.land_item(0, POTION, 1, Some(2)), "vacuum guard: used");
    }
    let carried = sim.stub.stats.carried_by_write_behind;
    assert!(sim.bag(0, request(MmoBagInvOpr::InvToBag, 0, 2, 5, 37)));
    sim.settle();
    assert_eq!(
        sim.stub.stats.carried_by_write_behind,
        carried + 1,
        "the move carried the uses"
    );
    let stored: Vec<(i16, i32, i32, i32)> = sim
        .repo
        .held_items(id)
        .iter()
        .map(|i| (i.container, i.slot_number, i.item_id, i.amount))
        .collect();
    assert!(stored.contains(&(4, 5, POTION.0, 37)), "{stored:?}");
    assert!(stored.contains(&(3, 19, BAG.0, 1)), "{stored:?}");
    let worn = SlotRef::new(Container::Equipment, 19).unwrap();
    let expiry = sim
        .player(0)
        .unwrap()
        .inventory
        .get(worn)
        .unwrap()
        .expires_at;
    assert!(expiry.is_some(), "vacuum guard: the worn bag expires");

    sim.leave(0, LeaveReason::Logout, 0);
    sim.settle();
    let player = sim.player(0).expect("entered again");
    let in_bag = SlotRef::new(Container::Bag, 5).unwrap();
    assert_eq!(
        player.inventory.get(in_bag).map(|p| (p.item, p.amount)),
        Some((POTION, 37))
    );
    assert_eq!(
        player.inventory.get(worn).unwrap().expires_at,
        expiry,
        "the expiry was written"
    );
}

/// While an exchange of the player waits for its commit, no bag operation is carried out or
/// answered, also between slots the exchange does not touch; after the commit all four are.
#[test]
fn no_bag_operation_runs_beside_a_pending_exchange() {
    for (opr, source, target, amount) in [
        (MmoBagInvOpr::BagToBag, 5, 6, 0),
        (MmoBagInvOpr::BagtoToInv, 5, 7, 40),
        (MmoBagInvOpr::InvToBag, 3, 6, 100),
        (MmoBagInvOpr::BagItemInit, 1, 0, 0),
    ] {
        let mut sim = AntiDupeSim::new(
            1,
            &[Start {
                gold: 10_000,
                items: vec![(0, BAG, 1), (1, BAG, 1), (2, POTION, 40), (3, ARROW, 100)],
            }],
        );
        assert!(sim.bag(0, request(MmoBagInvOpr::BagItemInit, 0, 0, 0, 0)));
        assert!(sim.bag(0, request(MmoBagInvOpr::InvToBag, 0, 2, 5, 40)));
        sim.settle();
        sim.faults([Some(Fault::Delay { ticks: 5 })]);
        sim.buy(0, &[(SWORD, 1)]);
        assert!(
            sim.player(0).unwrap().has_pending_txn(),
            "vacuum guard: the purchase waits"
        );
        let before = sim.player(0).unwrap().inventory.clone();
        assert!(
            !sim.bag(0, request(opr, 0, source, target, amount)),
            "{opr:?}"
        );
        assert_eq!(sim.player(0).unwrap().inventory, before, "{opr:?}");
        assert_eq!(sim.stub.stats.bag_while_pending, 1);
        sim.settle();
        assert_eq!(sim.stub.stats.exchanges_committed, 1, "{opr:?}");
        assert!(
            sim.bag(0, request(opr, 0, source, target, amount)),
            "{opr:?}: served after the commit"
        );
        sim.settle();
    }
}

/// K186 with K176: pieces used in memory from both stacks; the merge carries both decrements first,
/// so the database holds the sum memory holds, in one row.
#[test]
fn a_bag_merge_carries_the_uses_of_both_stacks() {
    for opr in [MmoBagInvOpr::InvToBag, MmoBagInvOpr::BagtoToInv] {
        let mut sim = AntiDupeSim::new(
            1,
            &[Start {
                gold: 100,
                items: vec![(0, BAG, 1), (2, POTION, 40), (3, POTION, 30)],
            }],
        );
        let id = sim.chars[0].id;
        assert!(sim.bag(0, request(MmoBagInvOpr::BagItemInit, 0, 0, 0, 0)));
        assert!(sim.bag(0, request(MmoBagInvOpr::InvToBag, 0, 2, 5, 40)));
        sim.settle();
        for _ in 0..3 {
            assert!(
                sim.land_at(0, POTION, 1, SlotRef::new(Container::Bag, 5)),
                "vacuum guard: used"
            );
        }
        for _ in 0..2 {
            assert!(sim.land_item(0, POTION, 1, Some(3)), "vacuum guard: used");
        }
        let (source, target, amount, container, slot) = match opr {
            MmoBagInvOpr::InvToBag => (3, 5, 28, 4, 5),
            _ => (5, 3, 37, 2, 3),
        };
        assert!(
            sim.bag(0, request(opr, 0, source, target, amount)),
            "{opr:?}"
        );
        sim.settle();
        assert_eq!(sim.stub.stats.bag_merges, 1, "{opr:?}");
        assert_eq!(
            sim.stub.stats.bag_merges_carrying_both, 1,
            "{opr:?}: both decrements in the merge's own record"
        );
        let potions: Vec<(i16, i32, i32)> = sim
            .repo
            .held_items(id)
            .iter()
            .filter(|i| i.item_id == POTION.0)
            .map(|i| (i.container, i.slot_number, i.amount))
            .collect();
        assert_eq!(potions, vec![(container, slot, 65)], "{opr:?}");
    }
}

/// A bag whose rental ends while its owner is offline: the next entry loads it, the sweep removes it
/// with its economy row, and the tab's contents are still there to be taken out.
#[test]
fn a_bag_that_ended_offline_is_removed_after_the_entry() {
    let mut sim = AntiDupeSim::new(
        2,
        &[Start {
            gold: 100,
            items: vec![(0, BAG, 1), (2, POTION, 40)],
        }],
    );
    let id = sim.chars[0].id;
    assert!(sim.bag(0, request(MmoBagInvOpr::BagItemInit, 0, 0, 0, 0)));
    assert!(sim.bag(0, request(MmoBagInvOpr::InvToBag, 0, 2, 5, 40)));
    sim.settle();
    let slot = SlotRef::new(Container::Equipment, 19).unwrap();
    let end = sim
        .player(0)
        .unwrap()
        .inventory
        .get(slot)
        .unwrap()
        .expires_at
        .unwrap();
    // The database does not answer the final save, so the character stays between two entries.
    sim.stub.paused = true;
    sim.leave(0, LeaveReason::Logout, 1);
    sim.steps(5);
    assert!(sim.player(0).is_none(), "vacuum guard: offline");
    // The clock alone moves on.
    let left = end.as_millisecond() - sim.clock.unix_millis();
    sim.clock
        .advance(Duration::from_millis(u64::try_from(left).unwrap() + 60_000));
    assert_eq!(sim.stub.stats.bags_expired, 0, "vacuum guard: not yet");
    sim.settle();
    sim.steps(30);
    sim.settle();
    let player = sim.player(0).expect("entered again");
    assert!(player.inventory.get(slot).is_none(), "the bag is gone");
    assert_eq!(sim.stub.stats.bags_expired, 1, "removed once");
    let rows: Vec<Option<i32>> = sim
        .repo
        .economy_log(id)
        .iter()
        .map(|row| row.amount)
        .collect();
    assert_eq!(rows, vec![Some(-1)], "one row, the bag's");
    assert!(sim.bag(0, request(MmoBagInvOpr::BagtoToInv, 0, 5, 3, 40)));
    assert!(!sim.bag(0, request(MmoBagInvOpr::InvToBag, 0, 3, 5, 40)));
    sim.settle();
}

/// K191: items whose time passed while their owner was offline are deleted after the entry, worn, in
/// the inventory and in a bag, each with its economy row; the others are untouched.
#[test]
fn items_that_ended_offline_are_deleted_after_the_entry() {
    let mut sim = AntiDupeSim::build_timed(
        2,
        &[Start {
            gold: 100,
            items: vec![
                (0, BAG, 1),
                (2, POTION, 40),
                (3, ARROW, 90),
                (4, SWORD, 1),
                (5, SWORD, 1),
            ],
        }],
        false,
        600.0,
        &[(2, 5), (3, 5), (4, 5)],
    );
    let id = sim.chars[0].id;
    assert!(sim.bag(0, request(MmoBagInvOpr::BagItemInit, 0, 0, 0, 0)));
    assert!(sim.bag(0, request(MmoBagInvOpr::InvToBag, 0, 2, 5, 40)));
    sim.equip(0, 4);
    sim.settle();
    let hand = SlotRef::new(Container::Equipment, 6).unwrap();
    assert!(
        sim.player(0).unwrap().inventory.get(hand).is_some(),
        "vacuum guard: the timed sword is worn"
    );
    sim.stub.paused = true;
    sim.leave(0, LeaveReason::Logout, 1);
    sim.steps(5);
    assert!(sim.player(0).is_none(), "vacuum guard: offline");
    sim.clock.advance(Duration::from_secs(6 * 3600));
    sim.settle();
    sim.steps(30);
    sim.settle();
    let left: Vec<(Container, u16)> = sim
        .player(0)
        .expect("entered again")
        .inventory
        .all()
        .map(|e| (e.at.container(), e.at.index()))
        .collect();
    assert_eq!(
        left,
        vec![(Container::Inventory, 5), (Container::Equipment, 19)],
        "the untimed sword and the worn bag"
    );
    let mut rows: Vec<Option<i32>> = sim
        .repo
        .economy_log(id)
        .iter()
        .map(|row| row.amount)
        .collect();
    rows.sort_unstable();
    assert_eq!(rows, vec![Some(-90), Some(-40), Some(-1)]);
    assert_eq!(sim.stub.stats.items_expired, 3, "each once");
}
