//! The upgrades in the anti-dupe proof (Phase 4 Task 11b; spec §11.4; `docs/phase-3/anti-dupe.md` row
//! "upgrades"): anvil and Nyra attempts as the inbound seam calls them
//! (`Instance::upgrade_request`), their rolls drawn from the channel's own generator, mixed with moves,
//! sales, saves, handovers and server crashes, under every fault. The invariant is the suite's
//! (`AntiDupeSim::check`): an upgraded item keeps its serial and is one item, the old and the new one
//! never exist together, the scroll and the gold leave exactly with the outcome, and nothing changes in
//! memory before the commit.

use std::cell::RefCell;
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_game::instance::LeaveReason;
use ro_game::upgrade::UpgradeRpc;
use ro_protocol::enums::EUpgradeRequestType;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_util::ItemId;

use super::sim::{
    AntiDupeSim, At, BLADES, Fault, NYRA_SCROLL, NYRAS, PENDING_DEADLINE, SCROLL, SHARD, Start,
    Stats,
};
use super::{Op, add, fault, faults_fired, leave, run, runner};

/// Cases of `upgrades_never_duplicate_under_faults`.
const UPGRADE_CASES: u32 = 256;
/// The slots the other operations draw from.
const SLOTS: u16 = 8;

#[derive(Debug, Clone)]
enum Step {
    /// The anvil with the first blade at or after `from`, the scroll and the shards.
    Anvil {
        from: u16,
    },
    /// The relic window with the first Nyra.
    Nyra,
    /// The same anvil request twice in one tick.
    Twice,
    /// The server dies and starts again.
    Crash,
    Core(Op),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        8 => (0u16..SLOTS).prop_map(|from| Step::Anvil { from }),
        4 => Just(Step::Nyra),
        2 => Just(Step::Twice),
        1 => Just(Step::Crash),
        2 => (0u16..SLOTS, 0u16..SLOTS)
            .prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        1 => (0u16..SLOTS, 1i32..3)
            .prop_map(|(slot, count)| Step::Core(Op::Sell { who: 0, slot, count })),
        1 => Just(Step::Core(Op::Save { who: 0 })),
        2 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => leave(1, 2).prop_map(Step::Core),
    ]
}

/// The first slot at or after `from` that holds one of `items`.
fn slot_of(sim: &AntiDupeSim, from: u16, items: &[ItemId]) -> Option<u8> {
    let (_, held) = sim.memory(0)?;
    let of = |wanted: &dyn Fn(u16) -> bool| {
        held.iter()
            .find(|(at, item, _)| wanted(*at) && items.contains(item))
            .map(|(at, ..)| u8::try_from(*at).unwrap())
    };
    of(&|at| at >= from).or_else(|| of(&|_| true))
}

/// `ServerUprageItemBp` with everything the player holds for it.
pub(super) fn anvil(sim: &AntiDupeSim, from: u16) -> Option<UpgradeRpc> {
    let laid = [SCROLL, SHARD]
        .iter()
        .filter_map(|item| slot_of(sim, 0, &[*item]))
        .collect();
    Some(UpgradeRpc::Anvil(Box::new(
        pawn::ServerUprageItemBpParams {
            type_value: Some(1),
            itemslot: Some(slot_of(sim, from, &BLADES)?),
            slot_scroll_array: Some(laid),
            anvil_actor: None,
            price_type: None,
            price_value: None,
            ex_booster_percentage: None,
        },
    )))
}

fn nyra(sim: &AntiDupeSim) -> Option<UpgradeRpc> {
    let slot = slot_of(sim, 0, &NYRAS)?;
    let (_, held) = sim.memory(0)?;
    let item = held.iter().find(|(at, ..)| *at == u16::from(slot))?.1;
    Some(UpgradeRpc::Rewindable(Box::new(
        pawn::ServerRewindableUpgradeRequestParams {
            upgrade_request_type: Some(EUpgradeRequestType::UpgradeItem),
            main_item_slot: Some(slot),
            main_item_id: Some(item.0),
            required_items: Some(slot_of(sim, 0, &[NYRA_SCROLL]).into_iter().collect()),
            rewindable_upgrade_asset: Some(ObjectRef::new(8)),
        },
    )))
}

fn run_step(sim: &mut AntiDupeSim, step: Step) {
    let request = match step {
        Step::Anvil { from } => anvil(sim, from),
        Step::Nyra => nyra(sim),
        Step::Twice => {
            if let Some(request) = anvil(sim, 0) {
                let first = sim.upgrade(0, &request);
                let second = sim.upgrade(0, &request);
                assert!(!second, "a second attempt beside the first ({first})");
            }
            None
        }
        Step::Crash => {
            sim.restart();
            None
        }
        Step::Core(op) => return run(sim, op),
    };
    if let Some(request) = request {
        sim.upgrade(0, &request);
    }
    // The cooldown of most attempts passes.
    sim.advance(Duration::from_millis(700));
}

fn add_upgrades(total: &RefCell<Stats>, run: &Stats) {
    add(total, run);
    let mut t = total.borrow_mut();
    t.upgrades += run.upgrades;
    t.upgraded += run.upgraded;
    t.upgrades_destroyed += run.upgrades_destroyed;
    t.upgrade_while_pending += run.upgrade_while_pending;
}

/// One blade of each grade, two Nyra, scrolls and shards.
fn start() -> Start {
    Start {
        gold: 2_000,
        items: vec![
            (0, BLADES[0], 1),
            (1, BLADES[0], 1),
            (2, BLADES[1], 1),
            (3, NYRAS[1], 1),
            (4, SCROLL, 40),
            (5, SHARD, 40),
            (6, NYRA_SCROLL, 40),
        ],
    }
}

// covers: rpc:ModularPlayerCharacter_C.ServerUprageItemBp rpc:ModularPlayerCharacter_C.Server_RewindableUpgradeRequest
#[test]
fn upgrades_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(UPGRADE_CASES)
        .run(
            &(vec(step(), 10..40), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::new(2, &[start()]);
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                add_upgrades(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    // Vacuum guards (R-TEST-3): attempts of both outcomes committed, and met a pending one.
    assert!(stats.upgrades >= 300, "too few attempts: {stats:?}");
    assert!(stats.upgraded >= 100, "too few results: {stats:?}");
    assert!(
        stats.upgrades_destroyed >= 50,
        "too few destroyed items: {stats:?}"
    );
    assert!(
        stats.upgrade_while_pending > 0,
        "no attempt met a pending one: {stats:?}"
    );
    assert!(stats.handovers > 0, "{stats:?}");
}

/// How the one attempt of a scenario ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Commit,
    Refuse,
    /// The commit's answer is lost (K145).
    Unknown,
    /// The player logs out while the commit is late.
    Leave,
    /// The player logs out and the commit comes after the deadline of the leave.
    LateLeave,
    /// The server dies after the commit, before its answer.
    CrashAfter,
    /// The server dies before the commit.
    CrashBefore,
}

/// A certain success (+1), and a chance of 0 (+3: one roll in 10,001, not the one this seed draws),
/// through every end: what the player holds at its next entry is what the database holds, and that is
/// either the whole attempt or nothing of it.
#[test]
fn an_attempt_is_whole_or_nothing_however_it_ends() {
    let mut cases = 0;
    for succeeds in [true, false] {
        for end in [
            End::Commit,
            End::Refuse,
            End::Unknown,
            End::Leave,
            End::LateLeave,
            End::CrashAfter,
            End::CrashBefore,
        ] {
            let blade = if succeeds { BLADES[0] } else { BLADES[2] };
            let items = vec![(0, blade, 1), (1, SCROLL, 5)];
            let mut sim = AntiDupeSim::new(
                1,
                &[Start {
                    gold: 1_000,
                    items: items.clone(),
                }],
            );
            let serial = sim.stored_serials(0)[0];
            let request = anvil(&sim, 0).unwrap();
            sim.faults(match end {
                End::Refuse => vec![Some(Fault::Refuse)],
                End::Unknown => vec![Some(Fault::CrashBeforeReply)],
                End::Leave => vec![Some(Fault::Delay { ticks: 5 })],
                _ => vec![],
            });
            sim.stub.paused = matches!(end, End::LateLeave | End::CrashBefore);
            assert!(sim.upgrade(0, &request), "vacuum guard: {end:?} started");
            assert_eq!(
                sim.memory(0),
                Some((1_000, items.clone())),
                "nothing changes before the commit"
            );
            match end {
                End::Leave => sim.leave(0, LeaveReason::Logout, 0),
                End::LateLeave => {
                    sim.leave(0, LeaveReason::Logout, 0);
                    sim.step();
                    sim.advance(PENDING_DEADLINE);
                    sim.steps(2);
                    assert!(
                        matches!(sim.chars[0].at, At::Transit { .. }),
                        "left without the answer"
                    );
                    sim.stub.paused = false;
                }
                End::CrashAfter => {
                    sim.persist_now();
                    sim.restart();
                }
                End::CrashBefore => {
                    sim.restart();
                }
                _ => {}
            }
            sim.settle();
            let after = if matches!(end, End::Refuse | End::CrashBefore) {
                (1_000, items)
            } else if succeeds {
                (900, vec![(0, BLADES[1], 1), (1, SCROLL, 4)])
            } else {
                (900, vec![(1, SCROLL, 4)])
            };
            assert_eq!(sim.stored(0), after, "{succeeds} {end:?}");
            assert_eq!(sim.memory(0), Some(after.clone()), "{succeeds} {end:?}");
            if after.1.len() == 2 {
                assert_eq!(sim.stored_serials(0)[0], serial, "the same item");
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 14);
}
