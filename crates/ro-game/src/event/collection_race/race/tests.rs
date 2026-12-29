use std::sync::Arc;

use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::collection_race::{
    FishRule, Gate, GatherTarget, KillTarget, PARTY_SIZES, ProfessionNeed, RewardKind, RewardLine,
    Scenario, ScenarioHeader,
};
use ro_protocol::enums::ECollectionRacePlusResultCode as Code;
use ro_util::{CharacterId, ItemId, NpcId};

use super::*;

const ALI: CharacterId = CharacterId(1);
const KAAN: CharacterId = CharacterId(2);
const WORM: NpcId = NpcId(50_001);
const HERB: i32 = 3;
const CHEST: ItemId = ItemId(385_054_000);
const POTION: ItemId = ItemId(389_020_000);
const NOW: i64 = 1_800_000_000;

fn every() -> Gate {
    Gate {
        minimum: 0,
        maximum: i32::MAX,
    }
}

fn line(line: i16, kind: RewardKind, rate: i32, item: ItemId) -> RewardLine {
    RewardLine {
        rule: 1,
        line,
        kind,
        rate_basis_points: rate,
        item,
        count: 1,
        duration_hours: 0,
        flag: 0,
    }
}

/// Two worms alone (three as a pair), one herb, one fish; 2 completions in all, 1 per player, level 60 to 85.
fn scenario() -> Scenario {
    Scenario {
        header: ScenarioHeader {
            id: 1,
            title: "Dorion Hunt".to_owned(),
            duration_seconds: 604_800,
            maximum_completions: 2,
            per_user_limit: 1,
            is_completion_notice: true,
            count_per_completion: 1,
            level: Gate {
                minimum: 60,
                maximum: 85,
            },
            awake_level: every(),
            game_master_level: every(),
            gear_score: every(),
            created_by: 0,
            created_at: 0,
            updated_at: 0,
        },
        professions: Vec::new(),
        kills: vec![KillTarget {
            rule: 1,
            number: 1,
            npc: WORM,
            is_bowl_only: false,
            needed: [2, 3, 4, 5, 6, 7, 8, 9],
        }],
        consumes: Vec::new(),
        gathers: vec![GatherTarget {
            rule: 2,
            number: 1,
            object: HERB,
            needed: 1,
        }],
        fish: vec![FishRule {
            rule: 3,
            catches: 1,
            escapes: 0,
        }],
        rewards: vec![line(1, RewardKind::Item, CERTAIN_BASIS_POINTS, CHEST)],
    }
}

fn race(scenario: Scenario) -> Race {
    Race::new(RaceSetup {
        scenario: Arc::new(scenario),
        serial: 7,
        starts_at: NOW,
        expires_at: NOW + 604_800,
    })
}

fn facts(level: i32) -> RacerFacts {
    RacerFacts {
        level,
        ..RacerFacts::default()
    }
}

fn rng() -> StdRng {
    StdRng::seed_from_u64(7)
}

/// Everything the scenario asks for, alone.
fn finish(race: &mut Race, who: CharacterId) {
    for event in [
        RaceEvent::Kill(WORM),
        RaceEvent::Kill(WORM),
        RaceEvent::Gather(HERB),
        RaceEvent::FishCaught,
    ] {
        race.record(who, event, 1);
    }
}

#[test]
fn the_gates_decide_who_may_take_part_and_twice_is_refused() {
    let mut race = race(scenario());
    assert_eq!(race.accept(ALI, &facts(59), NOW), Code::LevelNotMet);
    assert_eq!(race.accept(ALI, &facts(86), NOW), Code::LevelNotMet);
    assert!(race.racer(ALI).is_none(), "a refusal accepts nothing");
    assert_eq!(race.accept(ALI, &facts(60), NOW), Code::Success);
    assert_eq!(race.racer(ALI).unwrap().accepted_at, Some(NOW));
    assert_eq!(race.accept(ALI, &facts(60), NOW), Code::AlreadyAccepted);
}

#[test]
fn a_profession_the_scenario_needs_must_be_held_at_its_level() {
    let mut needs = scenario();
    needs.professions = vec![ProfessionNeed {
        crafting_type: 4,
        level: Gate {
            minimum: 10,
            maximum: 20,
        },
    }];
    let mut race = race(needs);
    let mut ali = facts(70);
    assert_eq!(race.accept(ALI, &ali, NOW), Code::ProfessionNotMet);
    ali.professions = vec![(4, 9)];
    assert_eq!(race.accept(ALI, &ali, NOW), Code::ProfessionNotMet);
    ali.professions = vec![(4, 12)];
    assert_eq!(race.accept(ALI, &ali, NOW), Code::Success);
}

#[test]
fn counters_run_only_after_the_acceptance_and_each_missing_target_names_its_code() {
    let mut race = race(scenario());
    assert!(
        race.record(ALI, RaceEvent::Kill(WORM), 1).is_empty(),
        "not accepted"
    );
    let mut rng = rng();
    assert_eq!(race.complete(ALI, &mut rng), Err(Code::NotAccepted));
    race.accept(ALI, &facts(70), NOW);
    assert_eq!(race.refusal(ALI), Some(Code::KillNotCompleted));
    race.record(ALI, RaceEvent::Kill(WORM), 1);
    race.record(ALI, RaceEvent::Kill(WORM), 1);
    assert_eq!(race.refusal(ALI), Some(Code::GatherNotCompleted));
    race.record(ALI, RaceEvent::Gather(HERB), 1);
    assert_eq!(race.refusal(ALI), Some(Code::FishCatchNotCompleted));
    race.record(ALI, RaceEvent::FishCaught, 1);
    assert_eq!(race.refusal(ALI), None);
}

#[test]
fn a_completion_pays_counts_and_clears_and_the_limits_hold() {
    let mut race = race(scenario());
    let mut rng = rng();
    race.accept(ALI, &facts(70), NOW);
    finish(&mut race, ALI);
    let done = race.complete(ALI, &mut rng).unwrap();
    assert_eq!((done.number, done.total), (1, 1));
    assert_eq!(
        done.rewards.iter().map(|r| r.item).collect::<Vec<_>>(),
        [CHEST]
    );
    let ali = race.racer(ALI).unwrap();
    assert_eq!((ali.accepted_at, ali.completed), (None, 1));
    // One per player: Ali is done; Kaan takes the last of the two.
    assert_eq!(race.accept(ALI, &facts(70), NOW), Code::PerUserLimitReached);
    race.accept(KAAN, &facts(70), NOW);
    finish(&mut race, KAAN);
    assert_eq!(race.complete(KAAN, &mut rng).unwrap().total, 2);
    assert_eq!(
        race.accept(CharacterId(3), &facts(70), NOW),
        Code::MaxCompletionsReached
    );
}

#[test]
fn a_party_counts_in_its_own_bucket_and_needs_its_own_number() {
    let mut race = race(scenario());
    race.accept(ALI, &facts(70), NOW);
    let changes = race.record(ALI, RaceEvent::Kill(WORM), 2);
    assert_eq!(changes.len(), 1);
    assert_eq!((changes[0].counter, changes[0].value), (1, 1));
    let target = race.targets()[0];
    assert_eq!((target.needed(1), target.needed(2)), (2, 3));
    assert_eq!(PARTY_SIZES, 8);
}

#[test]
fn a_scenario_without_rules_is_never_finished() {
    let mut empty = scenario();
    empty.kills.clear();
    empty.gathers.clear();
    empty.fish.clear();
    let mut race = race(empty);
    race.accept(ALI, &facts(70), NOW);
    assert_eq!(race.refusal(ALI), Some(Code::KillNotCompleted));
}

#[test]
fn one_line_of_a_pool_is_drawn_and_an_item_line_by_its_chance() {
    let lines = [
        line(1, RewardKind::Pool(1), 7_000, CHEST),
        line(2, RewardKind::Pool(1), 3_000, POTION),
        line(3, RewardKind::Item, 1, POTION),
    ];
    let mut rng = rng();
    let mut chests = 0;
    for _ in 0..1000 {
        let won = draw(&lines, &mut rng);
        let pooled: Vec<_> = won
            .iter()
            .filter(|w| w.kind == RewardKind::Pool(1))
            .collect();
        assert_eq!(pooled.len(), 1, "one of the pool each time");
        if pooled[0].item == CHEST {
            chests += 1;
        }
    }
    // vacuum guard: both members are drawn
    assert!((1..1000).contains(&chests), "{chests}");
}

#[test]
fn the_watch_names_what_the_instances_report() {
    let race = race(scenario());
    let watch = race.watch();
    assert!(watch.npcs.contains(&WORM));
    assert!(watch.objects.contains(&HERB));
    assert!(watch.fish);
    assert!(watch.items.is_empty());
}

#[test]
fn a_restart_restores_the_total_and_the_players_and_their_counters_start_again() {
    let mut race = race(scenario());
    race.restore(1, [(ALI, Some(NOW), 0), (KAAN, None, 1)]);
    assert_eq!(race.completed_total(), 1);
    assert_eq!(race.racer(ALI).unwrap().accepted_at, Some(NOW));
    assert_eq!(race.refusal(ALI), Some(Code::KillNotCompleted));
    assert_eq!(
        race.accept(KAAN, &facts(70), NOW),
        Code::PerUserLimitReached
    );
}

#[test]
fn stored_counters_come_back_to_their_targets_and_the_rest_is_left_out() {
    let mut race = race(scenario());
    race.restore(0, [(ALI, Some(NOW), 0)]);
    let kill = TargetSource::Kill {
        rule: 1,
        npc: WORM,
        is_bowl_only: false,
    };
    race.restore_counter(ALI, 3, kill, [2, 0, 0, 0, 0, 0, 0, 0]);
    // A target the scenario no longer has, and a player without its race.
    race.restore_counter(ALI, 3, TargetSource::Fish { rule: 9 }, [5; 8]);
    race.restore_counter(KAAN, 3, kill, [9; 8]);
    assert_eq!(race.racer(ALI).unwrap().class, 3);
    assert!(race.racer(KAAN).is_none());
    let counters = race.counters(ALI);
    assert_eq!(counters.len(), 3, "worm, herb, fish");
    assert_eq!(counters[0], (kill, [2, 0, 0, 0, 0, 0, 0, 0]));
    assert_eq!(race.refusal(ALI), Some(Code::GatherNotCompleted));
}
