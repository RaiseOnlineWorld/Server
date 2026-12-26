//! The item services in the anti-dupe proof (Phase 4 Task 11c; spec §11.4; `docs/phase-3/anti-dupe.md` row
//! "item services"): the cross exchange, the recovery and the item combine as the inbound seam calls them
//! (`Instance::service_request`), mixed with moves, sales, saves, handovers and server crashes, under
//! every fault. The invariant is the suite's (`AntiDupeSim::check`): the old and the new item never exist
//! together, the gold and the used pieces leave exactly with the outcome, and nothing changes in memory
//! before the commit. A protected costume in the bag is offered to every path and outlives them all.
//! Phase 8 Task 11 adds the premium coupon, the nation, race and job changes and the registration of a
//! mount, a pet and an emote (`identities_coupons_and_registrations_never_duplicate_under_faults`).

use std::cell::RefCell;
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_content::{Nation, Race};
use ro_db::CharacterRepo;
use ro_game::character_service::CharacterRequest;
use ro_game::instance::LeaveReason;
use ro_game::item::TxnAction;
use ro_game::item::service::ServiceRpc;
use ro_protocol::enums::ItemFlag;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::Clock as _;
use ro_util::ItemId;

use super::sim::{
    ANIMALS, AntiDupeSim, At, BOUND_SWORD, CAPE, COUPON, COUPON_HOURS, EMOTE, FREE_SWORD, Fault,
    GEM, KEEPING_RECIPE, MOUNT, Marks, NATION_SCROLL, ORB, OTHER_CAPE, PENDING_DEADLINE, PET,
    POTION, PURE_GEM, RACE_SCROLL, RECIPE, SERVICE_PRICE, Start, Stats, inv, ready,
};
use super::{Op, add, fault, faults_fired, leave, run, runner};

/// Cases of `item_services_never_duplicate_under_faults`.
const CASES: u32 = 256;
/// The slots the other operations draw from.
const SLOTS: u16 = 10;
/// Where the protected costume lies at the start.
const PROTECTED_SLOT: u16 = 2;

#[derive(Debug, Clone)]
enum Step {
    /// The first costume at or after `from` becomes the other one.
    Cross {
        from: u16,
    },
    /// The same request twice in one tick.
    CrossTwice,
    Recover,
    Combine {
        recipe: i32,
    },
    /// The gem or the orbs at or after `from` are locked, or unlocked.
    Protect {
        from: u16,
    },
    Destroy {
        slot: u16,
    },
    /// The server dies and starts again.
    Crash,
    Core(Op),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        7 => (0..SLOTS).prop_map(|from| Step::Cross { from }),
        2 => Just(Step::CrossTwice),
        3 => Just(Step::Recover),
        6 => prop_oneof![Just(RECIPE), Just(KEEPING_RECIPE)].prop_map(|recipe| Step::Combine { recipe }),
        3 => (0..SLOTS).prop_map(|from| Step::Protect { from }),
        1 => (0..SLOTS).prop_map(|slot| Step::Destroy { slot }),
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

/// The first slot at or after `from`, else the first one, that holds one of `items`, and the item.
fn slot_of(sim: &AntiDupeSim, from: u16, items: &[ItemId]) -> Option<(u16, ItemId)> {
    let (_, held) = sim.memory(0)?;
    let first = |from: u16| {
        held.iter()
            .find(|(at, item, _)| *at >= from && items.contains(item))
            .map(|(at, item, _)| (*at, *item))
    };
    first(from).or_else(|| first(0))
}

fn cross(sim: &AntiDupeSim, from: u16) -> Option<ServiceRpc> {
    let (slot, given) = slot_of(sim, from, &[CAPE, OTHER_CAPE])?;
    let received = if given == CAPE { OTHER_CAPE } else { CAPE };
    Some(ServiceRpc::CrossExchange(
        social::ServerCrossExchangeParams {
            changer_asset: None,
            main_item_id: Some(given.0),
            itemslot: Some(u8::try_from(slot).unwrap()),
            exchange_item_id: Some(received.0),
        },
    ))
}

fn recover(sim: &AntiDupeSim) -> Option<ServiceRpc> {
    let (slot, item) = slot_of(sim, 0, &[BOUND_SWORD])?;
    Some(ServiceRpc::Recover(pc::ServerRecoverItemParams {
        itemslot: Some(i32::from(slot)),
        item_id: Some(item.0),
        recover_item_asset: None,
    }))
}

fn combine(sim: &AntiDupeSim, recipe: i32) -> Option<ServiceRpc> {
    let gem = i32::from(slot_of(sim, 0, &[GEM])?.0);
    let orbs = i32::from(slot_of(sim, 0, &[ORB])?.0);
    Some(ServiceRpc::Combine(pawn::ServerChangeItemV2Params {
        item_slot_list: Some(vec![gem, orbs, orbs]),
        changer_index: Some(recipe),
        bonus_item_slot: Some(-1),
        is_bonus: false,
    }))
}

fn run_step(sim: &mut AntiDupeSim, step: Step) {
    let request = match step {
        Step::Cross { from } => cross(sim, from),
        Step::CrossTwice => {
            if let Some(request) = cross(sim, 0) {
                let first = sim.service(0, request.clone());
                let second = sim.service(0, request);
                assert!(!second, "a second exchange beside the first ({first})");
            }
            None
        }
        Step::Recover => {
            sim.make_gm(0);
            recover(sim)
        }
        Step::Combine { recipe } => combine(sim, recipe),
        Step::Protect { from } => {
            sim.advance(Duration::from_secs(3));
            if let Some((slot, _)) = slot_of(sim, from, &[GEM, ORB]) {
                sim.protect(0, slot);
            }
            None
        }
        Step::Destroy { slot } => {
            sim.core(0, TxnAction::Destroy { at: inv(slot) });
            None
        }
        Step::Crash => {
            sim.restart();
            None
        }
        Step::Core(op) => return run(sim, op),
    };
    if let Some(request) = request {
        sim.service(0, request);
    }
    // The least time between two services passes most of the time.
    sim.advance(Duration::from_millis(700));
}

fn add_services(total: &RefCell<Stats>, run: &Stats) {
    add(total, run);
    let mut t = total.borrow_mut();
    t.cross_exchanges += run.cross_exchanges;
    t.recoveries += run.recoveries;
    t.combined += run.combined;
    t.combine_failures += run.combine_failures;
    t.protections += run.protections;
    t.first_protections += run.first_protections;
    t.service_while_pending += run.service_while_pending;
}

fn start() -> Start {
    Start {
        gold: 2_500,
        items: vec![
            (0, CAPE, 1),
            (1, OTHER_CAPE, 1),
            (PROTECTED_SLOT, CAPE, 1),
            (3, BOUND_SWORD, 1),
            (4, GEM, 1),
            (5, GEM, 1),
            (6, GEM, 1),
            (7, ORB, 12),
        ],
    }
}

const MARKS: Marks<'static> = Marks {
    timed: &[(1, 24 * 365)],
    flagged: &[
        (PROTECTED_SLOT, ItemFlag::ItemFlagSealedNone),
        (3, ItemFlag::ItemFlagSoulbound),
    ],
    worn: &[(0, 41)],
};

/// The flags, ends and durations of the costumes the database holds, whatever their item.
fn costumes(sim: &AntiDupeSim) -> Vec<(i16, bool, i32)> {
    let mut held: Vec<_> = sim
        .repo
        .held_items(sim.chars[0].id)
        .iter()
        .filter(|item| [CAPE.0, OTHER_CAPE.0].contains(&item.item_id))
        .map(|item| (item.item_flag, item.expires_at.is_some(), item.duration))
        .collect();
    held.sort_unstable();
    held
}

// covers: rpc:SocialSystemComponent_C.Server_CrossExchange rpc:MMOPlayerController_C.Server_RecoverItem
// covers: rpc:ModularPlayerCharacter_C.ServerChangeItem_v2
#[test]
fn item_services_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    let untouched = RefCell::new(0);
    runner(CASES)
        .run(
            &(vec(step(), 10..40), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::one_account_marked(2, &[start()], MARKS);
                let before = costumes(&sim);
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                let after = costumes(&sim);
                // What is left of the costumes are the same marks: an exchange frees nothing.
                assert!(
                    after.iter().all(|mark| before.contains(mark)),
                    "{before:?} became {after:?}"
                );
                let protected = i16::from(u8::from(ItemFlag::ItemFlagSealedNone));
                assert_eq!(
                    after.iter().filter(|mark| mark.0 == protected).count(),
                    1,
                    "the protected costume is there"
                );
                // The password is there with the first lock, and never without one.
                assert_eq!(
                    has_password(&sim),
                    sim.stub.stats.first_protections == 1,
                    "{:?}",
                    sim.stub.stats
                );
                *untouched.borrow_mut() += usize::from(after == before);
                add_services(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    // Vacuum guards (R-TEST-3): every service committed in both outcomes, and met a pending one.
    assert!(stats.cross_exchanges >= 300, "{stats:?}");
    assert!(stats.recoveries >= 50, "{stats:?}");
    assert!(stats.combined >= 50, "{stats:?}");
    assert!(stats.combine_failures >= 50, "{stats:?}");
    assert!(stats.service_while_pending > 0, "{stats:?}");
    assert!(stats.first_protections >= 100, "{stats:?}");
    assert!(
        stats.protections >= stats.first_protections + 50,
        "{stats:?}"
    );
    assert!(stats.handovers > 0, "{stats:?}");
    assert!(*untouched.borrow() > 0, "some runs keep all costumes");
}

/// Whether the account has a protection password in the database.
fn has_password(sim: &AntiDupeSim) -> bool {
    let entry = ready(sim.repo.load_entry(sim.chars[0].id))
        .unwrap()
        .unwrap();
    entry.seal_password.is_some()
}

/// How the one request of a scenario ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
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

impl End {
    pub const ALL: [Self; 7] = [
        Self::Commit,
        Self::Refuse,
        Self::Unknown,
        Self::Leave,
        Self::LateLeave,
        Self::CrashAfter,
        Self::CrashBefore,
    ];

    /// What the database does with the job.
    pub fn fault(self) -> Option<Fault> {
        let late = |ticks| Some(Fault::Delay { ticks });
        let deadline = u32::try_from(PENDING_DEADLINE.as_millis() / 50).unwrap();
        match self {
            Self::Commit => None,
            Self::Refuse => Some(Fault::Refuse),
            Self::Unknown | Self::CrashAfter => Some(Fault::CrashBeforeReply),
            Self::Leave => late(5),
            Self::LateLeave => late(deadline + 20),
            Self::CrashBefore => late(1_000),
        }
    }

    /// Plays the end of the one exchange that waits, up to the character's next entry.
    pub fn play(self, sim: &mut AntiDupeSim) {
        match self {
            Self::Leave | Self::LateLeave => sim.leave(0, LeaveReason::Logout, 0),
            Self::CrashAfter => {
                sim.step();
                sim.restart();
            }
            Self::CrashBefore => sim.restart(),
            Self::Commit | Self::Refuse | Self::Unknown => {}
        }
        if self == Self::LateLeave {
            sim.advance(PENDING_DEADLINE);
        }
        sim.settle();
    }
}

/// The first protection of an account writes its password and the item's flag, together or not at all,
/// however its commit ends; the next entry holds both or neither.
#[test]
fn a_first_protection_is_whole_or_nothing_however_it_ends() {
    let mut cases = 0;
    for end in End::ALL {
        let start = Start {
            gold: 0,
            items: vec![(0, CAPE, 1)],
        };
        let mut sim = AntiDupeSim::new(1, &[start]);
        sim.faults([end.fault()]);
        assert!(sim.protect(0, 0), "{end:?}: the desk is asked");
        let stored = |sim: &AntiDupeSim| {
            let items = sim.repo.held_items(sim.chars[0].id);
            (items[0].item_flag, has_password(sim))
        };
        let memory = |sim: &AntiDupeSim| {
            let player = sim.player(0).unwrap();
            let item = player.inventory.get(inv(0)).unwrap();
            (
                i16::from(u8::from(item.flag)),
                player.seal_password.is_some(),
            )
        };
        assert_eq!((memory(&sim), stored(&sim)), ((0, false), (0, false)));
        // The tick that takes the desk's answer queues the exchange.
        sim.step();
        assert_eq!(sim.job_count(), 1, "{end:?}");
        end.play(&mut sim);
        assert!(matches!(sim.chars[0].at, At::In { .. }), "{end:?}");
        let expected = match end {
            End::Refuse | End::CrashBefore => (0, false),
            _ => (100, true),
        };
        assert_eq!(stored(&sim), expected, "{end:?}");
        assert_eq!(memory(&sim), expected, "{end:?}");
        cases += 1;
    }
    assert_eq!(cases, 7, "vacuum guard");
}

/// A cross exchange and a recovery through every end: what the player holds at its next entry is what the
/// database holds, and that is either the whole service or nothing of it.
#[test]
fn a_service_is_whole_or_nothing_however_it_ends() {
    let mut cases = 0;
    for (item, becomes, marks) in [
        (CAPE, OTHER_CAPE, Marks::default()),
        (
            BOUND_SWORD,
            FREE_SWORD,
            Marks {
                flagged: &[(0, ItemFlag::ItemFlagSoulbound)],
                ..Marks::default()
            },
        ),
    ] {
        for end in End::ALL {
            let gold = 500;
            let start = Start {
                gold,
                items: vec![(0, item, 1)],
            };
            let mut sim = AntiDupeSim::one_account_marked(1, &[start], marks);
            sim.make_gm(0);
            sim.faults([end.fault()]);
            let request = if item == CAPE {
                cross(&sim, 0)
            } else {
                recover(&sim)
            };
            assert!(sim.service(0, request.unwrap()), "{item:?} {end:?}");
            assert_eq!(
                sim.memory(0),
                Some((gold, vec![(0, item, 1)])),
                "{end:?}: nothing changes before the commit"
            );
            end.play(&mut sim);
            assert!(matches!(sim.chars[0].at, At::In { .. }), "{end:?}");
            let whole = (gold - SERVICE_PRICE.0, vec![(0, becomes, 1)]);
            let nothing = (gold, vec![(0, item, 1)]);
            let expected = match end {
                End::Refuse | End::CrashBefore => nothing,
                _ => whole,
            };
            assert_eq!(sim.stored(0), expected, "{item:?} {end:?}");
            assert_eq!(sim.memory(0), Some(expected), "{item:?} {end:?}");
            cases += 1;
        }
    }
    assert_eq!(cases, 14, "vacuum guard");
}

/// The pieces a combination keeps and uses, however the roll falls.
#[test]
fn a_combination_uses_its_pieces_once() {
    let mut outcomes = [0, 0];
    for seed in 0..12u32 {
        let start = Start {
            gold: 0,
            items: vec![(0, GEM, 1), (1, ORB, 5)],
        };
        let mut sim = AntiDupeSim::new(1, &[start]);
        // Each run draws from another place of the channel's generator.
        for _ in 0..seed {
            let miss = combine(&sim, KEEPING_RECIPE).unwrap();
            sim.faults([Some(Fault::Refuse)]);
            sim.service(0, miss);
            sim.advance(Duration::from_secs(1));
        }
        let request = combine(&sim, KEEPING_RECIPE).unwrap();
        assert!(sim.service(0, request));
        sim.settle();
        let (_, mut held) = sim.stored(0);
        held.sort_unstable();
        let combined = held == [(0, PURE_GEM, 1), (1, ORB, 3)];
        assert!(
            combined || held == [(0, GEM, 1), (1, ORB, 3)],
            "seed {seed}: {held:?}"
        );
        outcomes[usize::from(combined)] += 1;
    }
    assert!(outcomes.iter().all(|n| *n > 0), "{outcomes:?}");
}

// ---------------------------------------------------------------- character services and registrations

/// Cases of `identities_coupons_and_registrations_never_duplicate_under_faults`.
const IDENTITY_CASES: u32 = 192;
/// The emote's slot: an emote needs an end of its own (`animal::register`).
const EMOTE_SLOT: u16 = 8;
/// `EPremiumType::ElitePremium`, the coupon's premium.
const ELITE_KIND: i16 = 1;
/// More than `JobChangeCooldownMs` (60 s).
const JOB_WAIT: Duration = Duration::from_secs(61);

const IDENTITY_MARKS: Marks<'static> = Marks {
    timed: &[(EMOTE_SLOT, 24 * 30)],
    flagged: &[],
    worn: &[],
};

fn identity_start() -> Start {
    Start {
        gold: 1_000,
        items: vec![
            (0, COUPON, 1),
            (1, COUPON, 1),
            (2, NATION_SCROLL, 1),
            (3, NATION_SCROLL, 1),
            (4, RACE_SCROLL, 1),
            (5, RACE_SCROLL, 1),
            (6, MOUNT, 1),
            (7, PET, 1),
            (EMOTE_SLOT, EMOTE, 1),
            (9, POTION, 10),
        ],
    }
}

#[derive(Debug, Clone)]
enum Turn {
    /// The first coupon at or after `from` (`Server_ExchangePremiumCoupon`).
    Coupon {
        from: u16,
    },
    /// To the other nation, for the whole account (K163).
    Nation,
    /// To the other race of the same nation and job.
    Race,
    /// The job button `button` (1 warrior, 3 mage), its wait passed.
    Job {
        button: i32,
    },
    /// The mount, the pet or the emote at or after `from`.
    Register {
        from: u16,
    },
    /// The same registration twice in one tick.
    RegisterTwice,
    Crash,
    Core(Op),
}

fn turn() -> impl Strategy<Value = Turn> {
    prop_oneof![
        4 => (0..SLOTS).prop_map(|from| Turn::Coupon { from }),
        4 => Just(Turn::Nation),
        4 => Just(Turn::Race),
        3 => prop_oneof![Just(1), Just(3)].prop_map(|button| Turn::Job { button }),
        5 => (0..SLOTS).prop_map(|from| Turn::Register { from }),
        2 => Just(Turn::RegisterTwice),
        1 => Just(Turn::Crash),
        2 => (0..SLOTS, 0..SLOTS)
            .prop_map(|(from, to)| Turn::Core(Op::Move { who: 0, from, to })),
        1 => (0..SLOTS, 1i32..3)
            .prop_map(|(slot, count)| Turn::Core(Op::Sell { who: 0, slot, count })),
        1 => Just(Turn::Core(Op::Save { who: 0 })),
        2 => (1u32..4).prop_map(|ticks| Turn::Core(Op::Wait { ticks })),
        1 => leave(1, 2).prop_map(Turn::Core),
    ]
}

fn character(request: CharacterRequest) -> Option<ServiceRpc> {
    Some(ServiceRpc::Character(request))
}

fn run_turn(sim: &mut AntiDupeSim, turn: Turn) {
    let identity = sim.player(0).map(|p| (p.nation, p.race));
    let request = match turn {
        Turn::Coupon { from } => slot_of(sim, from, &[COUPON]).and_then(|(slot, _)| {
            character(CharacterRequest::Coupon(
                pc::ServerExchangePremiumCouponParams {
                    item_id: Some(COUPON.0),
                    itemslot: Some(i32::from(slot)),
                },
            ))
        }),
        Turn::Nation => identity.and_then(|(nation, _)| {
            let to = if nation == Nation::Karus {
                Nation::Elmorad
            } else {
                Nation::Karus
            };
            character(CharacterRequest::Nation(
                social::ServerCharacterNationChangeRequestParams {
                    new_character_nation: Some(to),
                },
            ))
        }),
        Turn::Race => identity.and_then(|(_, race)| {
            let to = match race {
                Race::OrcWarriorMale => Race::OrcWarriorFemale,
                Race::OrcWarriorFemale => Race::OrcWarriorMale,
                Race::HumanWarriorBarbar => Race::HumanWarriorFemale,
                _ => Race::HumanWarriorBarbar,
            };
            character(CharacterRequest::Race(
                social::ServerCharacterRaceChangeRequestParams {
                    new_character_race: Some(to),
                },
            ))
        }),
        Turn::Job { button } => {
            sim.advance(JOB_WAIT);
            character(CharacterRequest::JobIndex(button))
        }
        Turn::Register { from } => {
            if let Some((slot, _)) = slot_of(sim, from, &ANIMALS) {
                sim.register_animal(0, slot);
            }
            None
        }
        Turn::RegisterTwice => {
            if let Some((slot, _)) = slot_of(sim, 0, &ANIMALS) {
                let first = sim.register_animal(0, slot);
                let second = sim.register_animal(0, slot);
                assert!(!second, "a second registration beside the first ({first})");
            }
            None
        }
        Turn::Crash => {
            sim.restart();
            None
        }
        Turn::Core(op) => return run(sim, op),
    };
    if let Some(request) = request {
        sim.service(0, request);
    }
    // The least time between two services passes.
    sim.advance(Duration::from_millis(700));
}

fn add_identities(total: &RefCell<Stats>, run: &Stats) {
    add(total, run);
    let mut t = total.borrow_mut();
    t.coupons += run.coupons;
    t.nations += run.nations;
    t.races += run.races;
    t.job_changes += run.job_changes;
    t.animals += run.animals;
    // The requests read beside a pending exchange (`AntiDupeSim::service`, `register_animal`): the
    // vacuum guard of the identities test reads this total.
    t.service_while_pending += run.service_while_pending;
}

/// Once nothing waits: memory and the database hold the same identity, premium and registrations; every
/// coupon the database committed gave its hours once, counted from a moment of the run; a registered item
/// exists no more, and no item is registered twice.
fn check_identities(sim: &AntiDupeSim, started_s: i64) {
    let id = sim.chars[0].id;
    let row = ready(sim.repo.load(id)).unwrap().unwrap();
    let player = sim
        .player(0)
        .expect("the character plays once nothing waits");
    let byte = |value: u8| i32::from(value);
    assert_eq!(
        (
            byte(u8::from(player.nation)),
            byte(u8::from(player.race)),
            byte(u8::from(player.class))
        ),
        (row.nation, row.race, row.class),
        "the identity"
    );

    let entry = ready(sim.repo.load_entry(id)).unwrap().unwrap();
    let stored: Vec<i64> = entry
        .premiums
        .iter()
        .filter(|p| p.premium_type == ELITE_KIND)
        .map(|p| p.expires_at.as_second())
        .collect();
    let held: Vec<i64> = player
        .premiums
        .entries()
        .iter()
        .filter(|e| i16::from(e.kind.0) == ELITE_KIND)
        .map(|e| i64::from(e.ends_at_s()))
        .collect();
    assert_eq!(held, stored, "the premium");
    let coupons = i64::try_from(sim.stub.stats.coupons).unwrap();
    let hours = coupons * i64::from(COUPON_HOURS) * 3600;
    let now_s = sim.clock.unix_millis() / 1000;
    match stored[..] {
        [] => assert_eq!(coupons, 0, "a coupon without its hours"),
        [end] => assert!(
            (started_s + hours..=now_s + hours).contains(&end),
            "{coupons} coupons, end {end}, run {started_s}..{now_s}"
        ),
        _ => panic!("two rows of one premium: {stored:?}"),
    }

    let mut registered: Vec<(i64, i32)> = sim
        .repo
        .animals(id)
        .iter()
        .map(|a| (a.serial, a.item_id))
        .collect();
    registered.sort_unstable();
    let mut in_memory: Vec<(i64, i32)> = player
        .animals
        .entries
        .iter()
        .map(|e| (e.serial.0, e.item.0))
        .collect();
    in_memory.sort_unstable();
    assert_eq!(in_memory, registered, "the registrations");
    assert_eq!(
        registered.len(),
        sim.stub.stats.animals,
        "one entry a commit"
    );
    let mut items: Vec<i32> = registered.iter().map(|(_, item)| *item).collect();
    items.sort_unstable();
    items.dedup();
    assert_eq!(items.len(), registered.len(), "an item registered twice");
    let held_items = sim.repo.held_items(id);
    for (serial, _) in &registered {
        assert!(
            held_items.iter().all(|item| item.serial != *serial),
            "registered and still held: {serial}"
        );
    }
}

// covers: rpc:MMOPlayerController_C.Server_ExchangePremiumCoupon rpc:MMOPlayerController_C.ServerPlayerAnimalExchange
// covers: rpc:SocialSystemComponent_C.Server_CharacterNationChangeRequest rpc:SocialSystemComponent_C.Server_CharacterRaceChangeRequest
// covers: rpc:SocialSystemComponent_C.JobChangeRequest
/// Phase 8 Task 11: the premium coupon, the nation, race and job changes and the registration of a mount,
/// a pet and an emote, mixed with moves, sales, saves, handovers and server crashes, under every fault.
/// Beside the suite's invariant (`AntiDupeSim::check`), [`check_identities`] once nothing waits.
#[test]
fn identities_coupons_and_registrations_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    runner(IDENTITY_CASES)
        .run(
            &(vec(turn(), 10..40), vec(fault(), 64)),
            |(turns, faults)| {
                let mut sim = AntiDupeSim::marked(2, &[identity_start()], IDENTITY_MARKS);
                let started_s = sim.clock.unix_millis() / 1000;
                sim.faults(faults);
                for turn in turns {
                    run_turn(&mut sim, turn);
                }
                sim.settle();
                check_identities(&sim, started_s);
                add_identities(&total, &sim.stub.stats);
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    faults_fired(&stats);
    // Vacuum guards (R-TEST-3): every service and every kind of registration committed.
    assert!(stats.coupons >= 50, "{stats:?}");
    assert!(stats.nations >= 30, "{stats:?}");
    assert!(stats.races >= 30, "{stats:?}");
    assert!(stats.job_changes >= 30, "{stats:?}");
    assert!(stats.animals >= 50, "{stats:?}");
    assert!(stats.service_while_pending > 0, "{stats:?}");
    assert!(stats.handovers > 0, "{stats:?}");
}
