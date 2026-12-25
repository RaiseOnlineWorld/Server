//! The quest paths in the anti-dupe proof (Phase 5 acceptance, line 6; spec §11.4; `docs/phase-3/anti-dupe.md`):
//! the turn-in (reward items and gold), the rune socket (c2s 0x40: the fee, the stone and the rune
//! together), the accept of a delivery (its item given once), the skill quest (its cost taken once, the
//! skill unlocked once), the slot teleport ("Teleport (Item)" of the quest window: its item taken once) and
//! the quest wheel (one spin per wait). The requests enter as the inbound seam hands them on, mixed with
//! moves, saves, leaves, relogs and server crashes, under every fault of the writer: a refusal, a late
//! commit, a lost answer, an answer after later ones. Requests are sent again and twice in one tick.
//!
//! The invariant is the suite's (`AntiDupeSim::check`, and once nothing waits the quest state of memory
//! against the database's, `sim/quests.rs`). Beside it each path is checked whole against the database
//! and its economy log ([`ledger`]): every reward, cost, stone and fee belongs to exactly one committed
//! outcome, and none comes twice.

use std::cell::RefCell;
use std::time::Duration;

use proptest::collection::vec;
use proptest::prelude::*;
use ro_db::{EconomyLogRow, SkillUnlockSource};
use ro_protocol::enums::{EGiveItemType, EGoldLossType, EItemDeleteOperationType};
use ro_util::{ItemId, QuestId};

use super::services::End;
use super::sim::{
    AntiDupeSim, At, BOOK, BOUNTY, BOUNTY_GOLD, BOUNTY_HIDES, BOUNTY_TOKENS, COMMON_RUNE,
    DESTRUCTION, GENESIS, HIDE, LETTER, MAIL, MAIL_GOLD, OPEN_FEE, QuestStats, RUNE_BLADE,
    RUNE_FEE, SKILL_BOOKS, SKILL_BOOKS_ALONE, SKILL_GOLD, SKILLS, Start, Stats, TOKEN, TRIP,
    TRIP_COOLDOWN_S, TRIP_SCROLL, WHEEL_QUESTS,
};
use super::{Op, add, fault, faults_fired, leave, run, runner};

/// Cases of `quest_paths_never_duplicate_under_faults`.
const CASES: u32 = 256;
/// The slots the moves draw from.
const SLOTS: u16 = 10;
/// More than the interval of the item services (`item::service::INTERVAL`), which the rune socket, the
/// skill book and the slot teleport ask.
const SERVICE_GAP: Duration = Duration::from_secs(2);
/// The start of the character.
const GOLD: i64 = 100_000_000;
const HIDES: u32 = 30;
const BOOKS: u32 = 12;
const SCROLLS: u32 = 5;
const GENESES: u32 = 2;
/// The quests the giver offers, and those that end somewhere: [`MAIL`] at the merchant.
const OFFERED: [QuestId; 3] = [BOUNTY, MAIL, TRIP];
const ENDING: [QuestId; 2] = [BOUNTY, MAIL];
const STONES: [ItemId; 3] = [GENESIS, COMMON_RUNE, DESTRUCTION];

fn start() -> Start {
    Start {
        gold: GOLD,
        items: vec![
            (0, RUNE_BLADE, 1),
            (1, GENESIS, 1),
            (2, GENESIS, 1),
            (3, COMMON_RUNE, 6),
            (4, DESTRUCTION, 1),
            (5, DESTRUCTION, 1),
            (6, HIDE, HIDES),
            (7, BOOK, BOOKS),
            (8, TRIP_SCROLL, SCROLLS),
        ],
    }
}

/// The economy log's reasons of the paths.
fn given_by_quest() -> i16 {
    i16::from(u8::from(EGiveItemType::QuestDrop))
}

fn taken_by_quest() -> i16 {
    i16::from(u8::from(EItemDeleteOperationType::DeleteOperationQuest))
}

/// What the rune socket takes of a stone.
fn taken_by_rune() -> i16 {
    i16::from(u8::from(
        EItemDeleteOperationType::DeleteOperationItemExchange,
    ))
}

fn gold_reason(reason: EGoldLossType) -> i16 {
    i16::from(u8::from(reason))
}

/// The pieces of `item` the rows with `reason` moved.
fn item_rows(log: &[EconomyLogRow], item: ItemId, reason: i16) -> i64 {
    log.iter()
        .filter(|row| row.item_id == Some(item.0) && row.reason == reason)
        .filter_map(|row| row.amount)
        .map(i64::from)
        .sum()
}

/// How many gold rows with `reason` there are, and the gold they moved.
fn gold_rows(log: &[EconomyLogRow], reason: i16) -> (i64, i64) {
    let rows = log
        .iter()
        .filter(|row| row.reason == reason)
        .filter_map(|row| row.gold_delta);
    rows.fold((0, 0), |(n, sum), delta| (n + 1, sum + delta))
}

/// The pieces of `item` the database holds for the character, wherever they lie.
fn stored(sim: &AntiDupeSim, item: ItemId) -> i64 {
    let held = sim.repo.held_items(sim.chars[0].id);
    let of = held.iter().filter(|i| i.item_id == item.0);
    of.map(|i| i64::from(i.amount)).sum()
}

/// The stored completions of `quest`.
fn completions(sim: &AntiDupeSim, quest: QuestId) -> i64 {
    let rows = sim.repo.quests(sim.chars[0].id);
    let row = rows.iter().find(|row| row.quest == quest);
    row.map_or(0, |row| i64::from(row.count))
}

/// What the quest paths came to in the database, each checked against the economy log.
#[derive(Debug, Clone, Copy, Default)]
struct Ledger {
    bounties: i64,
    mails: i64,
    letters: i64,
    skills: i64,
    teleports: i64,
    runes: i64,
    wheel_quests: i64,
}

/// The ledger of the quest paths of the character (module documentation).
fn ledger(sim: &AntiDupeSim) -> Ledger {
    let id = sim.chars[0].id;
    let log = sim.repo.economy_log(id);
    let (given, taken) = (given_by_quest(), taken_by_quest());
    // The turn-ins: every completion paid its rewards and took its hides once, and nothing else did.
    let bounties = completions(sim, BOUNTY);
    let mails = completions(sim, MAIL);
    assert_eq!(
        item_rows(&log, TOKEN, given),
        i64::from(BOUNTY_TOKENS) * bounties,
        "the tokens of {bounties} turn-ins"
    );
    assert_eq!(
        item_rows(&log, HIDE, taken),
        -i64::from(BOUNTY_HIDES) * bounties,
        "the hides of {bounties} turn-ins"
    );
    assert!(mails <= 1, "a delivery is finished once: {mails}");
    // The delivery: its letter is given once, whatever was abandoned and accepted again, and taken by
    // its one turn-in.
    let letters = item_rows(&log, LETTER, given);
    assert!((0..=1).contains(&letters), "{letters} letters given");
    assert!(mails <= letters, "a delivery finished without its letter");
    assert_eq!(item_rows(&log, LETTER, taken), -mails);
    assert!(stored(sim, LETTER) <= 1, "two letters");
    assert_eq!(
        gold_rows(&log, gold_reason(EGoldLossType::Guest)),
        (bounties + mails, BOUNTY_GOLD * bounties + MAIL_GOLD * mails),
        "the gold of the turn-ins"
    );
    // The skill quests: every unlocked skill once, each paid once by its own way.
    let unlocked = sim.repo.unlocked_skills(id);
    let magics: std::collections::BTreeSet<i32> = unlocked.iter().map(|s| s.magic).collect();
    assert_eq!(magics.len(), unlocked.len(), "a skill unlocked twice");
    assert!(magics.iter().all(|magic| SKILLS.contains(magic)));
    let paid = |source| {
        let of = unlocked.iter().filter(|s| s.source == source);
        i64::try_from(of.count()).unwrap()
    };
    let (primary, secondary) = (
        paid(SkillUnlockSource::PrimaryCost),
        paid(SkillUnlockSource::SecondaryCost),
    );
    let skills = i64::try_from(unlocked.len()).unwrap();
    assert_eq!(primary + secondary, skills);
    assert_eq!(
        item_rows(&log, BOOK, taken),
        -(i64::from(SKILL_BOOKS) * primary + i64::from(SKILL_BOOKS_ALONE) * secondary),
        "the books of the skills"
    );
    assert_eq!(
        gold_rows(&log, gold_reason(EGoldLossType::Skill)),
        (primary, -SKILL_GOLD * primary),
        "the gold of the skills"
    );
    // The slot teleports: one item each (each record is checked in `sim/quests.rs`).
    let teleports = -item_rows(&log, TRIP_SCROLL, taken);
    assert_eq!(teleports, i64::from(SCROLLS) - stored(sim, TRIP_SCROLL));
    // The rune socket: each attempt one stone and its fee, the blade always there once.
    let used = |stone| -item_rows(&log, stone, taken_by_rune());
    let (opened, written, cleared) = (used(GENESIS), used(COMMON_RUNE), used(DESTRUCTION));
    let runes = opened + written + cleared;
    assert_eq!(
        gold_rows(&log, gold_reason(EGoldLossType::RuneCost)),
        (runes, -(OPEN_FEE * opened + RUNE_FEE * (written + cleared))),
        "the fees of {runes} rune attempts"
    );
    assert_eq!(stored(sim, RUNE_BLADE), 1, "the blade is there once");
    // The wheel: one quest per wait; the wait is written with it.
    let rows = sim.repo.quests(id);
    let wheel = rows.iter().filter(|row| WHEEL_QUESTS.contains(&row.quest));
    let wheel_quests = i64::try_from(wheel.count()).unwrap();
    let waits = i64::from(sim.repo.next_wheel_spin(id).is_some());
    assert!(
        wheel_quests <= waits,
        "{wheel_quests} quests of the wheel, {waits} waits"
    );
    Ledger {
        bounties,
        mails,
        letters,
        skills,
        teleports,
        runes,
        wheel_quests,
    }
}

/// One path, prepared, asked for and judged on its own (the deterministic tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    TurnIn,
    Delivery,
    Skill,
    Teleport,
    Rune,
    Spin,
}

impl Path {
    const ALL: [Self; 6] = [
        Self::TurnIn,
        Self::Delivery,
        Self::Skill,
        Self::Teleport,
        Self::Rune,
        Self::Spin,
    ];

    /// One character ready for the path, and the database knows it; the services' interval has passed.
    fn ready(self) -> AntiDupeSim {
        let mut sim = AntiDupeSim::new(1, &[start()]);
        match self {
            Self::TurnIn => {
                sim.accept_quest(0, BOUNTY);
            }
            Self::Teleport => {
                sim.accept_quest(0, TRIP);
            }
            Self::Spin => sim.give_premium(0),
            Self::Delivery | Self::Skill | Self::Rune => {}
        }
        let accepted = |sim: &AntiDupeSim| sim.player(0).unwrap().quests.accepted().len();
        let expected = usize::from(matches!(self, Self::TurnIn | Self::Teleport));
        assert_eq!(accepted(&sim), expected, "vacuum guard: {self:?} is ready");
        // The accept reaches the database with this save.
        sim.save_now(0);
        sim.settle();
        sim.advance(SERVICE_GAP);
        sim
    }

    /// The request of the path; whether it started.
    fn ask(self, sim: &mut AntiDupeSim) -> bool {
        match self {
            Self::TurnIn => sim.turn_in(0, BOUNTY),
            Self::Delivery => sim.accept_quest(0, MAIL),
            Self::Skill => sim.open_skill(0, SKILLS[0], 1),
            Self::Teleport => sim.slot_teleport(0),
            Self::Rune => sim.rune(0, GENESIS),
            Self::Spin => sim.spin(0),
        }
    }

    /// How often the database holds the path's outcome, checked whole: what came with it, and nothing
    /// beside.
    fn done(self, sim: &AntiDupeSim) -> i64 {
        let id = sim.chars[0].id;
        let gold = sim.repo.gold(id).unwrap();
        let (times, gold_after) = match self {
            Self::TurnIn => {
                let times = completions(sim, BOUNTY);
                assert_eq!(stored(sim, TOKEN), i64::from(BOUNTY_TOKENS) * times);
                assert_eq!(
                    stored(sim, HIDE),
                    i64::from(HIDES) - i64::from(BOUNTY_HIDES) * times
                );
                (times, GOLD + BOUNTY_GOLD * times)
            }
            Self::Delivery => {
                let times = stored(sim, LETTER);
                let rows = sim.repo.quests(id);
                let open = rows.iter().any(|row| row.quest == MAIL && !row.completed);
                assert_eq!(open, times == 1, "the letter and the quest: {rows:?}");
                (times, GOLD)
            }
            Self::Skill => {
                let unlocked = sim.repo.unlocked_skills(id);
                let times = i64::try_from(unlocked.len()).unwrap();
                let paid = |s: &ro_db::SkillUnlock| {
                    s.magic == SKILLS[0] && s.source == SkillUnlockSource::PrimaryCost
                };
                assert!(unlocked.iter().all(paid), "{unlocked:?}");
                assert_eq!(
                    stored(sim, BOOK),
                    i64::from(BOOKS) - i64::from(SKILL_BOOKS) * times
                );
                (times, GOLD - SKILL_GOLD * times)
            }
            Self::Teleport => (i64::from(SCROLLS) - stored(sim, TRIP_SCROLL), GOLD),
            Self::Rune => {
                let times = i64::from(GENESES) - stored(sim, GENESIS);
                assert_eq!(stored(sim, RUNE_BLADE), 1);
                let opened = sim.fitting_stone(0) == Some(COMMON_RUNE);
                assert_eq!(opened, times > 0, "the socket is open with the stone gone");
                (times, GOLD - OPEN_FEE * times)
            }
            Self::Spin => {
                let rows = sim.repo.quests(id);
                let wheel = rows.iter().filter(|row| WHEEL_QUESTS.contains(&row.quest));
                let times = i64::try_from(wheel.count()).unwrap();
                assert_eq!(sim.repo.next_wheel_spin(id).is_some(), times > 0);
                let log = &sim.player(0).unwrap().quests;
                let held = log
                    .accepted()
                    .iter()
                    .filter(|q| WHEEL_QUESTS.contains(&q.quest));
                assert_eq!(i64::try_from(held.count()).unwrap(), times);
                (times, GOLD)
            }
        };
        assert_eq!(gold, gold_after, "{self:?}: the gold of {times} outcomes");
        ledger(sim);
        times
    }
}

/// Every path through every end of its commit: the database holds the whole outcome or nothing of it,
/// and memory nothing before the commit. Then the same request again: the outcome is there once (a slot
/// teleport may be paid again once the player entered anew, whose cooldown ended with its stay).
#[test]
fn every_quest_path_is_whole_or_nothing_however_it_ends() {
    let mut cases = 0;
    for path in Path::ALL {
        for end in End::ALL {
            let mut sim = path.ready();
            let before = sim.memory(0).unwrap();
            let accepted = sim.player(0).unwrap().quests.accepted().len();
            sim.faults([end.fault()]);
            assert!(path.ask(&mut sim), "{path:?} {end:?}: the request started");
            assert_eq!(
                sim.memory(0).unwrap(),
                before,
                "{path:?} {end:?}: nothing changes before the commit"
            );
            assert_eq!(
                sim.player(0).unwrap().quests.accepted().len(),
                accepted,
                "{path:?} {end:?}: no quest comes before the commit"
            );
            end.play(&mut sim);
            assert!(matches!(sim.chars[0].at, At::In { .. }), "{path:?} {end:?}");
            let nothing = matches!(end, End::Refuse | End::CrashBefore);
            assert_eq!(path.done(&sim), i64::from(!nothing), "{path:?} {end:?}");
            sim.advance(SERVICE_GAP);
            path.ask(&mut sim);
            sim.settle();
            let again = path.done(&sim);
            if path == Path::Teleport {
                assert!((1..=2).contains(&again), "{end:?}: {again} teleports");
                let teleports = sim.stub.stats.quests.teleports;
                assert_eq!(again, i64::try_from(teleports).unwrap(), "{end:?}");
            } else {
                assert_eq!(again, 1, "{path:?} {end:?}: once, asked again");
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 42, "vacuum guard");
}

/// The same request twice in one tick: the second starts nothing, the outcome is there once.
#[test]
fn two_requests_of_a_quest_path_in_one_tick_count_once() {
    let mut cases = 0;
    for path in Path::ALL {
        let mut sim = path.ready();
        assert!(path.ask(&mut sim), "{path:?}: the first request started");
        assert!(
            !path.ask(&mut sim),
            "{path:?}: the second request of the tick started"
        );
        sim.settle();
        assert_eq!(path.done(&sim), 1, "{path:?}");
        cases += 1;
    }
    assert_eq!(cases, 6, "vacuum guard");
}

/// A spin of the wheel whose answer is lost, then the relog and a spin again, and the same with a
/// refused one: one quest of the wheel and one wait, never two.
#[test]
fn the_wheel_turns_once_per_wait_whatever_its_writer_does() {
    let mut cases = 0;
    for end in End::ALL {
        let mut sim = Path::Spin.ready();
        sim.faults([end.fault()]);
        assert!(sim.spin(0), "{end:?}: the spin was queued");
        end.play(&mut sim);
        let first = Path::Spin.done(&sim);
        // Ten spins, each in a tick of its own, with a relog between the fifth and the sixth.
        for n in 0..10 {
            if n == 5 {
                sim.leave(0, ro_game::instance::LeaveReason::Logout, 0);
                sim.settle();
            }
            sim.spin(0);
            sim.step();
        }
        sim.settle();
        assert_eq!(Path::Spin.done(&sim), 1, "{end:?} (first: {first})");
        assert_eq!(sim.stub.stats.quests.spins, 1, "{end:?}");
        cases += 1;
    }
    assert_eq!(cases, 7, "vacuum guard");
}

#[derive(Debug, Clone)]
enum Step {
    Accept {
        quest: usize,
    },
    /// The delivery accepted twice in one tick.
    AcceptTwice,
    TurnIn {
        quest: usize,
    },
    TurnInTwice,
    Abandon {
        quest: usize,
    },
    /// The stone `stone` on the blade; `fitting` takes the one that does something now.
    Rune {
        stone: usize,
        fitting: bool,
    },
    RuneTwice,
    Skill {
        skill: usize,
        group: u8,
    },
    SkillTwice,
    Teleport,
    TeleportTwice,
    Spin,
    SpinTwice,
    /// Time for the teleport's cooldown.
    Cooldown,
    /// The server dies and starts again.
    Crash,
    Core(Op),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        5 => (0..OFFERED.len()).prop_map(|quest| Step::Accept { quest }),
        1 => Just(Step::AcceptTwice),
        5 => (0..ENDING.len()).prop_map(|quest| Step::TurnIn { quest }),
        2 => Just(Step::TurnInTwice),
        1 => (0..OFFERED.len()).prop_map(|quest| Step::Abandon { quest }),
        5 => (0..STONES.len(), any::<bool>()).prop_map(|(stone, fitting)| Step::Rune { stone, fitting }),
        2 => Just(Step::RuneTwice),
        3 => (0..SKILLS.len(), 1u8..=2).prop_map(|(skill, group)| Step::Skill { skill, group }),
        1 => Just(Step::SkillTwice),
        3 => Just(Step::Teleport),
        1 => Just(Step::TeleportTwice),
        2 => Just(Step::Spin),
        1 => Just(Step::SpinTwice),
        1 => Just(Step::Cooldown),
        1 => Just(Step::Crash),
        3 => (0..SLOTS, 0..SLOTS)
            .prop_map(|(from, to)| Step::Core(Op::Move { who: 0, from, to })),
        1 => Just(Step::Core(Op::Save { who: 0 })),
        2 => (1u32..4).prop_map(|ticks| Step::Core(Op::Wait { ticks })),
        2 => leave(1, 2).prop_map(Step::Core),
    ]
}

/// `request` twice in one tick: the second never starts.
fn twice(sim: &mut AntiDupeSim, request: impl Fn(&mut AntiDupeSim) -> bool) {
    let first = request(&mut *sim);
    let second = request(&mut *sim);
    assert!(!second, "a second request beside the first ({first})");
}

fn run_step(sim: &mut AntiDupeSim, step: Step) {
    match step {
        Step::Accept { quest } => {
            sim.accept_quest(0, OFFERED[quest]);
        }
        Step::AcceptTwice => twice(sim, |sim| sim.accept_quest(0, MAIL)),
        Step::TurnIn { quest } => {
            sim.turn_in(0, ENDING[quest]);
        }
        Step::TurnInTwice => twice(sim, |sim| sim.turn_in(0, BOUNTY)),
        Step::Abandon { quest } => {
            sim.abandon_quest(0, OFFERED[quest]);
        }
        Step::Rune { stone, fitting } => {
            sim.advance(SERVICE_GAP);
            let fits = sim.fitting_stone(0).filter(|_| fitting);
            sim.rune(0, fits.unwrap_or(STONES[stone]));
        }
        Step::RuneTwice => {
            sim.advance(SERVICE_GAP);
            if let Some(stone) = sim.fitting_stone(0) {
                twice(sim, |sim| sim.rune(0, stone));
            }
        }
        Step::Skill { skill, group } => {
            sim.advance(SERVICE_GAP);
            sim.open_skill(0, SKILLS[skill], group);
        }
        Step::SkillTwice => {
            sim.advance(SERVICE_GAP);
            twice(sim, |sim| sim.open_skill(0, SKILLS[0], 1));
        }
        Step::Teleport => {
            sim.advance(SERVICE_GAP);
            sim.slot_teleport(0);
        }
        Step::TeleportTwice => {
            sim.advance(SERVICE_GAP);
            twice(sim, |sim| sim.slot_teleport(0));
        }
        Step::Spin => {
            sim.spin(0);
        }
        Step::SpinTwice => twice(sim, |sim| sim.spin(0)),
        Step::Cooldown => {
            return sim.advance(Duration::from_secs(u64::from(TRIP_COOLDOWN_S)));
        }
        Step::Crash => sim.restart(),
        Step::Core(op) => return run(sim, op),
    }
    sim.step();
}

fn add_quests(total: &mut QuestStats, run: &QuestStats) {
    total.jobs += run.jobs;
    total.spins += run.spins;
    total.spins_not_written += run.spins_not_written;
    total.abandons += run.abandons;
    total.turn_ins += run.turn_ins;
    total.item_accepts += run.item_accepts;
    total.skills += run.skills;
    total.teleports += run.teleports;
    total.runes += run.runes;
    total.while_pending += run.while_pending;
}

// covers: rpc:ModularPlayerCharacter_C.TurnInQuest rpc:ModularPlayerCharacter_C.AcceptQuest
// covers: rpc:ModularPlayerCharacter_C.ServerGiveQuest tcp:0x40:rune_socket_request
// covers: rpc:MMOPlayerController_C.NativeServerPlayerSkillQuest rpc:ModularPlayerCharacter_C.Server_TeleportQuestSlot
// covers: rpc:MMOPlayerController_C.Server_GetRandomDynamicQuest
#[test]
fn quest_paths_never_duplicate_under_faults() {
    let total = RefCell::new(Stats::default());
    let paths = RefCell::new(Ledger::default());
    runner(CASES)
        .run(
            &(vec(step(), 10..40), vec(fault(), 64)),
            |(steps, faults)| {
                let mut sim = AntiDupeSim::new(2, &[start()]);
                sim.give_premium(0);
                sim.faults(faults);
                for step in steps {
                    run_step(&mut sim, step);
                }
                sim.settle();
                let found = ledger(&sim);
                let stats = &sim.stub.stats;
                // The database's outcomes are the committed records', and the wheel turned once at most.
                assert_eq!(
                    found.teleports,
                    i64::try_from(stats.quests.teleports).unwrap(),
                    "{found:?}"
                );
                assert_eq!(
                    found.runes,
                    i64::try_from(stats.quests.runes).unwrap(),
                    "{found:?}"
                );
                assert_eq!(
                    found.skills,
                    i64::try_from(stats.quests.skills).unwrap(),
                    "{found:?}"
                );
                assert_eq!(
                    found.bounties + found.mails,
                    i64::try_from(stats.quests.turn_ins).unwrap(),
                    "{found:?}"
                );
                assert!(stats.quests.spins <= 1, "{stats:?}");
                add(&total, stats);
                let mut t = total.borrow_mut();
                add_quests(&mut t.quests, &stats.quests);
                t.service_while_pending += stats.service_while_pending;
                let mut p = paths.borrow_mut();
                p.bounties += found.bounties;
                p.mails += found.mails;
                p.letters += found.letters;
                p.wheel_quests += found.wheel_quests;
                Ok(())
            },
        )
        .unwrap();
    let stats = total.into_inner();
    let found = paths.into_inner();
    faults_fired(&stats);
    // Vacuum guards (R-TEST-3): every path committed, under the faults and beside the others.
    let q = &stats.quests;
    eprintln!("{q:?} {found:?}");
    assert!(q.turn_ins >= 50, "{q:?}");
    assert!(found.bounties >= 30 && found.mails >= 10, "{found:?}");
    assert!(
        q.item_accepts >= 30 && found.letters >= 30,
        "{q:?} {found:?}"
    );
    assert!(q.skills >= 30, "{q:?}");
    assert!(q.teleports >= 20, "{q:?}");
    assert!(q.runes >= 50, "{q:?}");
    assert!(q.spins >= 30 && found.wheel_quests >= 20, "{q:?} {found:?}");
    assert!(q.spins_not_written > 0 && q.abandons > 0, "{q:?}");
    assert!(q.jobs > q.spins, "{q:?}");
    assert!(q.while_pending >= 20, "{q:?}");
    assert!(stats.service_while_pending >= 20, "{stats:?}");
    assert!(stats.handovers > 0, "{stats:?}");
}
