//! Chests that give a pack of uses in the anti-dupe proof (G-P4-180): opened twice in one tick, beside uses
//! of the packs, moves, saves, handovers and server crashes, under every fault. Beside the suite's
//! invariant (`AntiDupeSim::check`, which counts pieces, and the uses of every pack once it is there) each
//! chest that is gone gave exactly one pack, and no more uses than its row names.

use std::cell::RefCell;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_util::ItemId;

use super::services::End;
use super::sim::{AntiDupeSim, At, CHEST_USES, PACK, PACK_CHEST, Start, Stats, inv};
use super::{Op, add, fault, faults_fired, leave, run, runner};

/// Cases of `chests_with_packs_never_duplicate_under_faults`.
const CASES: u32 = 256;
/// The slots of the inventory the steps draw from.
const SLOTS: u16 = 8;
/// The chests of the start: two stacks.
const CHESTS: [(u16, ItemId, u32); 2] = [(0, PACK_CHEST, 6), (1, PACK_CHEST, 3)];

#[derive(Debug, Clone)]
enum Step {
    /// The first chest at or after `from`, asked for `times` times in one tick.
    Open {
        from: u16,
        times: usize,
    },
    /// `count` uses of the lowest packs.
    Use {
        count: u32,
    },
    Crash,
    Core(Op),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        8 => (0..SLOTS, 1usize..3).prop_map(|(from, times)| Step::Open { from, times }),
        6 => (1u32..12).prop_map(|count| Step::Use { count }),
        1 => Just(Step::Crash),
        3 => (0..SLOTS, 0..SLOTS)
            .prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        2 => Just(Step::Core(Op::Save { who: 0 })),
        3 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => leave(1, 2).prop_map(Step::Core),
    ]
}

/// The slot of the first chest at or after `from`, then from the first slot on.
fn chest_slot(sim: &AntiDupeSim, from: u16) -> Option<u16> {
    let (_, held) = sim.memory(0)?;
    held.iter()
        .filter(|(_, item, _)| *item == PACK_CHEST)
        .map(|(at, ..)| *at)
        .min_by_key(|at| (*at < from, *at))
}

/// The chests the database holds.
fn stored_chests(sim: &AntiDupeSim) -> u32 {
    let (_, held) = sim.stored(0);
    held.iter()
        .filter(|(_, item, _)| *item == PACK_CHEST)
        .map(|(.., pieces)| *pieces)
        .sum()
}

#[test]
fn chests_with_packs_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    let counts = RefCell::new((0, 0));
    runner(CASES)
        .run(
            &(vec(step(), 10..40), vec(fault(), 64)),
            |(steps, faults)| {
                let start = Start {
                    gold: 0,
                    items: CHESTS.to_vec(),
                };
                let mut sim = AntiDupeSim::new(2, &[start]);
                sim.faults(faults);
                for step in steps {
                    match step {
                        Step::Open { from, times } => {
                            if let Some(slot) = chest_slot(&sim, from) {
                                let started = sim.open_chest(0, slot, times);
                                assert!(started <= 1, "one stack opened twice at once");
                                counts.borrow_mut().0 += usize::from(times == 2 && started == 1);
                            }
                        }
                        Step::Use { count } => {
                            sim.land_item(0, PACK, count, None);
                        }
                        Step::Crash => sim.restart(),
                        Step::Core(op) => run(&mut sim, op),
                    }
                }
                sim.settle();
                let had: u32 = CHESTS.iter().map(|(.., pieces)| pieces).sum();
                let opened = usize::try_from(had - stored_chests(&sim)).unwrap();
                let packs = sim.stored_packs();
                // A pack whose uses are all gone is gone.
                assert!(packs.len() <= opened, "{} of {opened}", packs.len());
                assert!(packs.iter().all(|(_, pack)| {
                    pack.amount == 1 && (1..=CHEST_USES).contains(&pack.duration)
                }));
                counts.borrow_mut().1 += opened;
                let stats = &sim.stub.stats;
                let mut t = total.borrow_mut();
                t.packs.used += stats.packs.used;
                t.packs.used_up += stats.packs.used_up;
                drop(t);
                add(&total, stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    let (doubled, opened) = counts.into_inner();
    // Vacuum guards (R-TEST-3).
    assert!(opened >= 500, "{opened} chests opened");
    assert!(doubled >= 100, "{doubled} double requests");
    assert!(stats.packs.used >= 500, "{stats:?}");
    assert!(stats.packs.used_up >= 20, "{stats:?}");
    assert!(stats.handovers > 0, "{stats:?}");
}

/// One opening through every end: memory and the database hold the chest, or the pack with all its uses.
#[test]
fn a_chest_with_a_pack_is_whole_or_nothing_however_it_ends() {
    let mut cases = 0;
    for end in End::ALL {
        let start = Start {
            gold: 0,
            items: vec![(0, PACK_CHEST, 2)],
        };
        let mut sim = AntiDupeSim::new(1, &[start]);
        sim.faults([end.fault()]);
        assert_eq!(sim.open_chest(0, 0, 1), 1, "{end:?}");
        assert_eq!(
            sim.memory(0),
            Some((0, vec![(0, PACK_CHEST, 2)])),
            "{end:?}: nothing changes before the commit"
        );
        end.play(&mut sim);
        assert!(matches!(sim.chars[0].at, At::In { .. }), "{end:?}");
        let whole = (0, vec![(0, PACK_CHEST, 1), (1, PACK, 1)]);
        let nothing = (0, vec![(0, PACK_CHEST, 2)]);
        let expected = match end {
            End::Refuse | End::CrashBefore => nothing,
            _ => whole,
        };
        assert_eq!(sim.stored(0), expected, "{end:?}");
        assert_eq!(sim.memory(0), Some(expected.clone()), "{end:?}");
        if expected.1.len() == 2 {
            let player = sim.player(0).unwrap();
            let held = player.inventory.get(inv(1)).unwrap();
            assert_eq!(held.duration, CHEST_USES, "{end:?}");
            assert_eq!(sim.stored_packs()[0].1.duration, CHEST_USES, "{end:?}");
        }
        cases += 1;
    }
    assert_eq!(cases, 7, "vacuum guard");
}
