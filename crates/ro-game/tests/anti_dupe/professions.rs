//! The professions in the anti-dupe proof (Phase 4 Task 32; spec §11.4; `docs/phase-3/anti-dupe.md` row
//! "professions"): the craft, the dismantling and the catch of a fish as the inbound seam and the tick
//! run them, mixed with moves, sales, saves, handovers and server crashes, under every fault. The
//! invariant is the suite's (`AntiDupeSim::check`): the materials, the gold and the product change
//! together or not at all, and nothing changes in memory before the commit. Experience is no part of the
//! Exchange: it is only ever gained by a committed craft or a catch, and may be lost with a crash.

use std::cell::RefCell;
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_db::CharacterRepo;
use ro_game::item::service::ServiceRpc;
use ro_protocol::FString;
use ro_protocol::enums::CraftSytemType;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_util::ItemId;

use super::common;
use super::services::End;
use super::sim::{
    AntiDupeSim, At, BAIT, COOLING_RECIPE, CRAFT_RECIPE, CRAFT_XP, DISMANTLE_RULE, FISH, FISH_AREA,
    GEM, ORB, ROD, SERVICE_PRICE, SWORD, Start, Stats, inv, ready,
};
use super::{Op, add, fault, faults_fired, leave, run, runner};

/// Cases of `professions_never_duplicate_under_faults`.
const CASES: u32 = 256;
/// The slots the other operations draw from.
const SLOTS: u16 = 8;
const ROD_SLOT: u16 = 7;
/// Longer than the rod's wait, and than the pull of the fish.
const BITE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
enum Step {
    /// A craft is started and asked for.
    Craft {
        recipe: &'static str,
    },
    /// The same craft twice in one tick.
    CraftTwice,
    /// The first sword at or after `from` is dismantled, `twice` in one tick.
    Dismantle {
        from: u16,
        twice: bool,
    },
    /// A slot of the fishing area is asked for.
    Fish,
    /// Time for a bite or a pull.
    Bite,
    /// The server dies and starts again.
    Crash,
    Core(Op),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        5 => prop_oneof![3 => Just(CRAFT_RECIPE), 1 => Just(COOLING_RECIPE)]
            .prop_map(|recipe| Step::Craft { recipe }),
        2 => Just(Step::CraftTwice),
        4 => (0..SLOTS, any::<bool>()).prop_map(|(from, twice)| Step::Dismantle { from, twice }),
        4 => Just(Step::Fish),
        8 => Just(Step::Bite),
        1 => Just(Step::Crash),
        3 => (0..SLOTS, 0..SLOTS)
            .prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        1 => (0..SLOTS, 1i32..3)
            .prop_map(|(slot, count)| Step::Core(Op::Sell { who: 0, slot, count })),
        1 => Just(Step::Core(Op::Save { who: 0 })),
        2 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        1 => leave(1, 2).prop_map(Step::Core),
    ]
}

/// A reference by path, outermost name first, as the client writes it.
fn by_path(names: &[&str]) -> ObjectRef {
    names
        .iter()
        .fold(ObjectRef::new(0), |outer, name| ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH,
                path: Some(ObjectPath {
                    outer,
                    name: FString::new(name),
                    network_checksum: None,
                }),
            })),
        })
}

fn asset(path: &str) -> ObjectRef {
    let (package, object) = path.rsplit_once('.').unwrap();
    by_path(&[package, object])
}

fn craft(recipe: &str) -> ServiceRpc {
    ServiceRpc::CraftExchange(social::ServerRunCraftingExchangeParams {
        crafting_exchange_info: Some(asset(recipe)),
    })
}

/// The dismantling of the first sword at or after `from`.
fn dismantle(sim: &AntiDupeSim, from: u16) -> Option<ServiceRpc> {
    let (_, held) = sim.memory(0)?;
    let (slot, item, _) = held
        .iter()
        .find(|(at, item, _)| *at >= from && *item == SWORD)?;
    Some(ServiceRpc::Dismantle(social::ServerRunDismantleParams {
        dismantle_asset: Some(asset(DISMANTLE_RULE)),
        slot_index: Some(i32::from(*slot)),
        item_id: Some(item.0),
    }))
}

fn fish() -> ServiceRpc {
    let level = common::DORION_LEVEL;
    let world = level.rsplit('/').next().unwrap();
    ServiceRpc::FishSlot(social::ServerPossesFishSlotParams {
        posses_object: Some(by_path(&[level, world, "PersistentLevel", FISH_AREA])),
    })
}

/// `request` twice in one tick: at most the first one starts.
fn twice(sim: &mut AntiDupeSim, request: ServiceRpc) {
    let first = sim.service(0, request.clone());
    let second = sim.service(0, request);
    assert!(!second, "a second exchange beside the first ({first})");
}

fn run_step(sim: &mut AntiDupeSim, step: Step) {
    match step {
        Step::Craft { recipe } => {
            sim.service(0, ServiceRpc::CraftingStart);
            sim.service(0, craft(recipe));
        }
        Step::CraftTwice => {
            sim.service(0, ServiceRpc::CraftingStart);
            twice(sim, craft(CRAFT_RECIPE));
        }
        Step::Dismantle { from, twice: again } => {
            if let Some(request) = dismantle(sim, from) {
                if again {
                    twice(sim, request);
                } else {
                    sim.service(0, request);
                }
            }
        }
        Step::Fish => {
            sim.service(0, fish());
        }
        Step::Bite => return sim.advance(BITE),
        Step::Crash => sim.restart(),
        Step::Core(op) => return run(sim, op),
    }
    sim.step();
}

fn start() -> Start {
    Start {
        gold: 2_500,
        items: vec![
            (0, GEM, 1),
            (1, GEM, 1),
            (2, GEM, 1),
            (3, ORB, 12),
            (4, SWORD, 1),
            (5, BAIT, 30),
            (ROD_SLOT, ROD, 1),
        ],
    }
}

/// One character with the rod in its hand.
fn angler() -> AntiDupeSim {
    let mut sim = AntiDupeSim::new(2, &[start()]);
    sim.equip(0, ROD_SLOT);
    sim.settle();
    assert!(
        sim.memory(0)
            .unwrap()
            .1
            .iter()
            .all(|(_, item, _)| *item != ROD),
        "the rod is worn"
    );
    sim
}

/// The stored alchemy experience of the character, and whether its cooldown runs.
fn stored_alchemy(sim: &AntiDupeSim) -> (i64, bool) {
    let entry = CharacterRepo::load_entry(sim.repo.as_ref(), sim.chars[0].id);
    let alchemy = i16::from(u8::from(CraftSytemType::Alchemy));
    ready(entry)
        .unwrap()
        .unwrap()
        .professions
        .iter()
        .find(|row| row.crafting_type == alchemy)
        .map_or((0, false), |row| {
            (row.experience, row.cooldown_ends_at.is_some())
        })
}

// covers: rpc:SocialSystemComponent_C.Server_RunCraftingExchange rpc:SocialSystemComponent_C.Server_RunDismantle
// covers: rpc:SocialSystemComponent_C.Server_PossesFishSlot
#[test]
fn professions_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    let learned = RefCell::new(0);
    runner(CASES)
        .run(
            &(vec(step(), 10..40), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = angler();
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                let stats = &sim.stub.stats;
                let (experience, _) = stored_alchemy(&sim);
                let most = 2 * CRAFT_XP * i64::try_from(stats.crafted).unwrap();
                assert!(
                    (0..=most).contains(&experience),
                    "{experience} experience from {} crafts",
                    stats.crafted
                );
                *learned.borrow_mut() += usize::from(experience > 0);
                add(&total, stats);
                let mut t = total.borrow_mut();
                t.crafted += stats.crafted;
                t.dismantled += stats.dismantled;
                t.fish_caught += stats.fish_caught;
                t.service_while_pending += stats.service_while_pending;
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    // Vacuum guards (R-TEST-3).
    assert!(stats.crafted >= 200, "{stats:?}");
    assert!(stats.dismantled >= 100, "{stats:?}");
    assert!(stats.fish_caught >= 50, "{stats:?}");
    assert!(stats.service_while_pending >= 100, "{stats:?}");
    assert!(stats.handovers > 0, "{stats:?}");
    assert!(*learned.borrow() >= 50, "{learned:?}");
}

/// The pieces held, whatever their slot.
fn pieces(holding: (i64, Vec<(u16, ItemId, u32)>)) -> (i64, Vec<(ItemId, u32)>) {
    let mut items: Vec<_> = holding.1.iter().map(|(_, item, n)| (*item, *n)).collect();
    items.sort_unstable();
    (holding.0, items)
}

/// A craft and a dismantling through every end: what the player holds at its next entry is what the
/// database holds, and that is either the whole operation or nothing of it.
#[test]
fn a_craft_and_a_dismantling_are_whole_or_nothing_however_they_end() {
    let mut cases = 0;
    let gold = 500;
    let paid = gold - SERVICE_PRICE.0;
    for (recipe, items, becomes) in [
        (true, vec![(0, GEM, 1), (1, ORB, 2)], vec![(SWORD, 1)]),
        (false, vec![(0, SWORD, 1)], vec![(ORB, 3)]),
    ] {
        for end in End::ALL {
            let start = Start {
                gold,
                items: items.clone(),
            };
            let mut sim = AntiDupeSim::new(1, &[start]);
            let before = pieces(sim.memory(0).unwrap());
            sim.faults([end.fault()]);
            let request = if recipe {
                sim.service(0, ServiceRpc::CraftingStart);
                craft(COOLING_RECIPE)
            } else {
                dismantle(&sim, 0).unwrap()
            };
            assert!(sim.service(0, request), "{recipe} {end:?}");
            assert_eq!(
                pieces(sim.memory(0).unwrap()),
                before,
                "{end:?}: nothing changes before the commit"
            );
            end.play(&mut sim);
            assert!(matches!(sim.chars[0].at, At::In { .. }), "{end:?}");
            let nothing = matches!(end, End::Refuse | End::CrashBefore);
            let expected = if nothing {
                before
            } else {
                (paid, becomes.clone())
            };
            assert_eq!(pieces(sim.stored(0)), expected, "{recipe} {end:?}");
            assert_eq!(pieces(sim.memory(0).unwrap()), expected, "{recipe} {end:?}");
            if end == End::Commit {
                // A player without a connection is saved by the test.
                sim.save_now(0);
                sim.settle();
            }
            let (experience, cools) = stored_alchemy(&sim);
            if recipe && end == End::Commit {
                assert!(experience == CRAFT_XP || experience == 2 * CRAFT_XP);
                assert!(cools, "the cooldown is stored with the craft");
            }
            if nothing || !recipe {
                assert_eq!((experience, cools), (0, false), "{recipe} {end:?}");
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 14, "vacuum guard");
}

/// A catch gives its fish once, or never when its Exchange is refused; the bait is gone either way.
#[test]
fn a_catch_gives_its_fish_once() {
    for refused in [false, true] {
        let mut sim = angler();
        sim.faults([refused.then_some(super::sim::Fault::Refuse)]);
        sim.service(0, fish());
        sim.advance(BITE);
        // The pull: the clock has jumped by the next tick.
        sim.advance(BITE);
        sim.step();
        sim.settle();
        // The bait is a use kept in memory (K176): a save writes it.
        sim.save_now(0);
        sim.settle();
        let held = |item| {
            let (_, items) = sim.stored(0);
            let of = items.iter().filter(|(_, held, _)| *held == item);
            of.map(|(_, _, n)| *n).sum::<u32>()
        };
        assert_eq!(held(BAIT), 29, "refused: {refused}");
        let caught = held(FISH);
        assert_eq!(caught == 0, refused, "{caught} fish");
        assert!(caught <= 2, "{caught} fish");
        assert_eq!(sim.stub.stats.fish_caught, usize::from(!refused));
        assert!(sim.player(0).unwrap().inventory.get(inv(5)).is_some());
    }
}
