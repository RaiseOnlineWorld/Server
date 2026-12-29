use std::sync::Arc;

use ro_content::collection_race::{
    CERTAIN_BASIS_POINTS, FishRule, Gate, GatherTarget, KillTarget, RewardKind, RewardLine,
    Scenario, ScenarioHeader,
};
use ro_protocol::enums::ECollectionRacePlusResultCode as Code;
use ro_util::{CharacterId, ItemId, NpcId};

use super::*;
use crate::event::collection_race::progress::RaceEvent;
use crate::event::collection_race::race::{RaceSetup, RacerFacts};

const ALI: CharacterId = CharacterId(1);
const WORM: NpcId = NpcId(50_001);
const NOW: i64 = 1_800_000_000;
const HERB: i32 = 3;

fn race() -> Race {
    let every = Gate {
        minimum: 0,
        maximum: i32::MAX,
    };
    let line = |line, kind, item| RewardLine {
        rule: 1,
        line,
        kind,
        rate_basis_points: CERTAIN_BASIS_POINTS,
        item: ItemId(item),
        count: 2,
        duration_hours: 24,
        flag: 0,
    };
    let scenario = Scenario {
        header: ScenarioHeader {
            id: 1,
            title: "Dorion Hunt".to_owned(),
            duration_seconds: 604_800,
            maximum_completions: 500,
            per_user_limit: 1,
            is_completion_notice: true,
            count_per_completion: 1,
            level: every,
            awake_level: every,
            game_master_level: every,
            gear_score: every,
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
            needed: [10, 15, 20, 25, 30, 35, 40, 45],
        }],
        consumes: Vec::new(),
        gathers: vec![GatherTarget {
            rule: 2,
            number: 1,
            object: HERB,
            needed: 3,
        }],
        fish: vec![FishRule {
            rule: 3,
            catches: 2,
            escapes: 1,
        }],
        rewards: vec![
            line(1, RewardKind::Item, 385_054_000),
            line(2, RewardKind::Pool(1), 389_020_000),
            line(3, RewardKind::Pool(1), 389_020_001),
        ],
    };
    Race::new(RaceSetup {
        scenario: Arc::new(scenario),
        serial: 7,
        starts_at: NOW,
        expires_at: NOW + 604_800,
    })
}

fn accepted(race: &mut Race) {
    let facts = RacerFacts {
        level: 70,
        ..RacerFacts::default()
    };
    assert_eq!(race.accept(ALI, &facts, NOW + 5), Code::Success);
}

// covers: rpc:ModularPlayerCharacter_C.SendClinetUpdateCollectionRacePlusAll
#[test]
fn the_status_shows_the_race_the_scenario_and_the_players_counters() {
    let mut race = race();
    accepted(&mut race);
    race.record(ALI, RaceEvent::Kill(WORM), 2);
    let EventCall::RaceStatus(call) = status(&race, ALI) else {
        panic!("a status")
    };
    let status = call.update_status.unwrap();
    assert_eq!(status.scenario_id, 1);
    assert!(status.b_accepted);
    assert_eq!(status.accept_unix_time_utc, i32::try_from(NOW + 5).unwrap());
    assert_eq!(
        status.event_expire_unix_time_utc - status.event_start_unix_time_utc,
        604_800
    );
    assert_eq!(status.kill_counters.len(), 1);
    assert_eq!(
        (status.kill_counters[0].solo, status.kill_counters[0].party2),
        (0, 1)
    );
    assert_eq!(status.fish_counters.len(), 1);
    assert_eq!(status.gather_counters.len(), 1);
    assert_eq!(status.scenario.kill_rules[0].targets[0].party2, 15);
    assert_eq!(status.scenario.title.to_text().unwrap(), "Dorion Hunt");
    // The item line is one reward, the two pool lines one reward with two items.
    let rewards = &status.scenario.reward_rules[0].rewards;
    assert_eq!(rewards.len(), 2);
    assert_eq!(rewards[0].item.num, 385_054_000);
    assert_eq!(rewards[1].items.len(), 2);
    assert_eq!(rewards[1].items[0].duration, 24, "rental hours");
}

// covers: rpc:ModularPlayerCharacter_C.SendClinetUpdateCollectionRacePlusTask
// covers: rpc:ModularPlayerCharacter_C.SendClinetUpdateCollectionRacePlusGather
// covers: rpc:ModularPlayerCharacter_C.SendClinetUpdateCollectionRacePlusFish
#[test]
fn a_changed_counter_writes_its_own_record() {
    let mut race = race();
    accepted(&mut race);
    let changes = race.record(ALI, RaceEvent::Kill(WORM), 1);
    let Some(EventCall::RaceTask(task)) = counter(&race, ALI, &changes[0]) else {
        panic!("a task record")
    };
    let kill = task.update_counter.unwrap();
    assert_eq!((kill.kill_id, kill.ssid, kill.solo), (1, WORM.0, 1));
    let changes = race.record(ALI, RaceEvent::FishEscaped, 1);
    let Some(EventCall::RaceFish(fish)) = counter(&race, ALI, &changes[0]) else {
        panic!("a fish record")
    };
    let fish = fish.update_counter.unwrap();
    assert_eq!(
        (fish.kill_id, fish.catch_count, fish.escape_count),
        (3, 0, 1)
    );
    let changes = race.record(ALI, RaceEvent::Gather(HERB), 1);
    let Some(EventCall::RaceGather(gather)) = counter(&race, ALI, &changes[0]) else {
        panic!("a gather record")
    };
    let gather = gather.update_counter.unwrap();
    assert_eq!(
        (gather.kill_id, gather.object_id, gather.count),
        (2, HERB, 1)
    );
}

// covers: rpc:ModularPlayerCharacter_C.SendClinetCollectionRacePlusPartyCountChange
#[test]
fn a_party_size_names_the_needed_and_counted_kills_of_that_size() {
    let mut race = race();
    accepted(&mut race);
    race.record(ALI, RaceEvent::Kill(WORM), 3);
    let EventCall::RaceParty(change) = party_size(&race, ALI, 3) else {
        panic!("a party record")
    };
    assert_eq!(change.party_size, Some(3));
    let progress = change.kill_progress.unwrap();
    assert_eq!(
        progress
            .iter()
            .map(|p| (p.ssid, p.required_kills, p.current_kills))
            .collect::<Vec<_>>(),
        [(WORM.0, 20, 1)]
    );
}

#[test]
fn a_completion_answer_lists_its_rewards() {
    let race = race();
    let lines = race.setup().scenario.rewards.clone();
    let EventCall::RaceCompleted(done) = completed(&race, Code::Success, &lines[..1]) else {
        panic!("a completion")
    };
    let rewards = done.rewards.unwrap();
    assert_eq!(rewards.len(), 1);
    assert_eq!((rewards[0].num, rewards[0].count), (385_054_000, 2));
    assert_eq!(done.result_code, Some(Code::Success));
}
