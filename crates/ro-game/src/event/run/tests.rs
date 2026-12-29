use super::*;
use ro_content::event::config::TeamWarConfig;

use crate::event::notice::EventCall;

const MINUTE: Duration = Duration::from_secs(60);

fn stage(number: i16, advance: StageAdvance) -> EventStage {
    EventStage {
        number,
        name: format!("stage {number}"),
        advance,
        maximum_seconds: None,
    }
}

pub fn setup(key: RunKey) -> RunSetup {
    RunSetup {
        key,
        occurrence: None,
        schedule: None,
        event: EventId(-6),
        code: "blood_valley".to_owned(),
        name: "Blood Valley".to_owned(),
        module: EventModuleKind::TeamWar,
        room_type: Some(EevtRoomType::BloodValley),
        zone_room_type: RoomType::Event,
        difficulty: None,
        expected: 2,
        preparation: MINUTE,
        duration: Some(20 * MINUTE),
        pause_limit: None,
        winning_score: Some(100),
        overrides: Overrides {
            priority: 0,
            zone_rules: BTreeMap::new(),
            death: None,
        },
        team_names: Default::default(),
        stages: Vec::new(),
        spawns: Vec::new(),
        window_wait_ms: None,
        config: EventConfig::TeamWar(TeamWarConfig::default()),
        settings: Arc::default(),
        rules: RunRules::of(&EventSettings::seeded()),
        memory: RunMemory::default(),
    }
}

fn room() -> RunSetup {
    setup(RunKey::Room(EventRoomRunId(1)))
}

fn player(id: i64, team: u8) -> RunPlayer {
    RunPlayer {
        character: CharacterId(id),
        team: Some(team),
        class: PlayerClass::Warrior,
        level: 80,
        nation: Nation::Karus,
        gear_score: 3_000,
    }
}

/// A room of `setup` whose fight began at the returned moment.
fn running(setup: RunSetup) -> (EventRun, Instant) {
    let start = Instant::now();
    let mut run = EventRun::new(Arc::new(setup), start);
    run.entered(player(1, 1));
    run.entered(player(2, 2));
    assert_eq!(run.tick(start), [RunStep::Preparing]);
    let fight = start + MINUTE;
    let steps = run.tick(fight);
    assert_eq!(steps.first(), Some(&RunStep::Started));
    (run, fight)
}

#[test]
fn a_room_waits_for_its_players_and_not_for_ever() {
    let start = Instant::now();
    let mut run = EventRun::new(Arc::new(room()), start);
    assert_eq!(run.tick(start + 5 * MINUTE), [], "nobody came: it waits");
    run.entered(player(1, 1));
    let mut run = EventRun::new(Arc::new(room()), start);
    run.entered(player(1, 1));
    assert_eq!(run.tick(start + MINUTE - Duration::from_millis(1)), []);
    assert_eq!(run.tick(start + MINUTE), [RunStep::Preparing]);
    assert_eq!(run.seconds_left(start + MINUTE), Some(60));
}

#[test]
fn run_ends_at_its_time() {
    let (mut run, fight) = running(room());
    assert_eq!(run.seconds_left(fight), Some(1_200));
    assert_eq!(run.tick(fight + 20 * MINUTE - Duration::from_millis(1)), []);
    assert_eq!(run.tick(fight + 20 * MINUTE), [RunStep::TimeUp]);
    assert_eq!(run.tick(fight + 21 * MINUTE), [], "said once");
    assert!(run.finish(Winner::Draw));
    assert_eq!(run.state().statement(), Statement::Finished);
}

#[test]
fn run_ends_at_the_winning_score() {
    let (mut run, _) = running(room());
    assert_eq!(
        run.add_score(1, 99),
        ScoreChange {
            changed: true,
            reached: false
        }
    );
    assert_eq!(
        run.add_score(1, 1),
        ScoreChange {
            changed: true,
            reached: true
        }
    );
    assert!(!run.add_score(2, -5).changed, "never below 0");
    assert!(!run.add_score(3, 5).changed, "no such team");
    assert_eq!(run.scores(), [100, 0]);
}

#[test]
fn score_after_finish_is_ignored_and_the_first_winner_counts() {
    let (mut run, _) = running(room());
    run.add_score(1, 10);
    assert!(run.finish(Winner::Team(1)));
    assert!(!run.finish(Winner::Team(2)));
    assert_eq!(run.winner(), Some(Winner::Team(1)));
    assert!(!run.add_score(2, 50).changed);
    assert!(!run.set_scores([0, 50]).changed);
    assert_eq!(run.scores(), [10, 0]);
}

#[test]
fn nothing_scores_before_the_fight() {
    let start = Instant::now();
    let mut run = EventRun::new(Arc::new(room()), start);
    run.entered(player(1, 1));
    run.entered(player(2, 2));
    run.tick(start);
    assert!(!run.add_score(1, 10).changed);
    run.credit(CharacterId(1), 10);
    assert_eq!(run.member(CharacterId(1)).unwrap().points, 0);
}

#[test]
fn back_in_time_keeps_the_points_and_later_the_place_is_gone() {
    let (mut run, fight) = running(room());
    run.credit(CharacterId(1), 7);
    assert_eq!(run.left(CharacterId(1), true, fight), None);
    assert_eq!(run.tick(fight + Duration::from_secs(59)), []);
    assert!(run.entered(player(1, 1)), "it had a place");
    assert_eq!(run.member(CharacterId(1)).unwrap().points, 7);

    let lost_at = fight + Duration::from_secs(60);
    run.left(CharacterId(1), true, lost_at);
    assert_eq!(
        run.tick(lost_at + MINUTE),
        [RunStep::Gone(player(1, 1))],
        "exactly the sixty seconds"
    );
    assert!(!run.entered(player(1, 1)));
    assert_eq!(run.member(CharacterId(1)).unwrap().points, 0);
    // On purpose: gone at once.
    assert_eq!(run.left(CharacterId(2), false, lost_at), Some(player(2, 2)));
    assert!(run.member(CharacterId(2)).is_none());
}

#[test]
fn who_was_there_at_the_end_stays_in_the_result() {
    let (mut run, fight) = running(room());
    run.left(CharacterId(2), true, fight);
    assert!(run.finish(Winner::Team(1)));
    // The way home and the time after the end change nothing.
    run.left(CharacterId(1), false, fight);
    assert_eq!(run.tick(fight + 5 * MINUTE), []);
    let there: Vec<_> = run
        .members()
        .map(|m| (m.player.character.0, m.away_since.is_none()))
        .collect();
    assert_eq!(there, [(1, true), (2, false)]);
}

#[test]
fn pause_is_refused_without_a_limit() {
    let (mut run, fight) = running(room());
    assert_eq!(
        run.pause_pressed(CharacterId(1), fight),
        Err(PauseRefusal::NoLimit)
    );
    assert_eq!(
        run.pause_pressed(CharacterId(9), fight),
        Err(PauseRefusal::NoMember)
    );
    assert!(run.state().is_running());
}

/// `/PauseEvent` (Phase 8 Task 21, guessed): a GM pauses an event that allows no pause, no player ends it, the
/// GM's second command starts the countdown, and the players' own time for pauses is left whole.
#[test]
fn a_gm_pauses_without_a_limit_and_only_a_gm_ends_it() {
    let (mut run, fight) = running(RunSetup {
        pause_limit: Some(MINUTE),
        ..room()
    });
    assert_eq!(run.gm_pause(fight), Ok(PausePress::Paused));
    assert!(!run.state().is_running());
    assert_eq!(
        run.pause_pressed(CharacterId(1), fight + MINUTE),
        Err(PauseRefusal::HeldByGm)
    );
    // Longer than the players' limit: it stands until the GM's command.
    let pressed = fight + 5 * MINUTE;
    assert_eq!(run.tick(pressed), []);
    assert_eq!(run.gm_pause(pressed), Ok(PausePress::Resuming));
    let resumed = pressed + Duration::from_secs(5);
    let mut steps = Vec::new();
    for half in 0..=10 {
        steps.extend(run.tick(pressed + Duration::from_millis(500 * half)));
    }
    assert_eq!(steps.last(), Some(&RunStep::Resumed));
    assert!(run.state().is_running());
    assert_eq!(run.seconds_left(resumed), Some(20 * 60), "the end moved on");
    assert_eq!(
        run.pause_pressed(CharacterId(1), resumed),
        Ok(PausePress::Paused),
        "the players' minute is still theirs"
    );

    let (mut without, fight) = running(room());
    assert_eq!(
        without.gm_pause(fight),
        Ok(PausePress::Paused),
        "no limit needed"
    );
    let mut waiting = EventRun::new(Arc::new(room()), fight);
    assert_eq!(
        waiting.gm_pause(fight),
        Err(PauseRefusal::NotRunning),
        "before the fight"
    );
}

/// A GM's pause that nobody ends gives way after [`GM_PAUSE_LONGEST`].
#[test]
fn a_forgotten_gm_pause_ends_by_itself() {
    let (mut run, fight) = running(room());
    assert_eq!(run.gm_pause(fight), Ok(PausePress::Paused));
    assert_eq!(
        run.tick(fight + GM_PAUSE_LONGEST - Duration::from_millis(1)),
        []
    );
    assert!(!run.state().is_running());
    let over = fight + GM_PAUSE_LONGEST;
    run.tick(over);
    let mut steps = Vec::new();
    for half in 0..=10 {
        steps.extend(run.tick(over + Duration::from_millis(500 * half)));
    }
    assert_eq!(steps.last(), Some(&RunStep::Resumed));
    assert!(run.state().is_running());
}

#[test]
fn pause_ends_at_its_limit_and_moves_the_end() {
    let (mut run, fight) = running(RunSetup {
        pause_limit: Some(2 * MINUTE),
        ..room()
    });
    let paused_at = fight + MINUTE;
    assert_eq!(
        run.pause_pressed(CharacterId(1), paused_at),
        Ok(PausePress::Paused)
    );
    assert!(!run.add_score(1, 5).changed);
    assert_eq!(
        run.tick(paused_at + 2 * MINUTE - Duration::from_millis(1)),
        []
    );
    assert_eq!(run.seconds_left(paused_at + MINUTE), Some(19 * 60));
    // The limit: the countdown of five seconds, each told once.
    let limit = paused_at + 2 * MINUTE;
    run.tick(limit);
    let mut told = Vec::new();
    for half in 0..10 {
        told.extend(run.tick(limit + Duration::from_millis(500 * half)));
    }
    assert_eq!(
        told,
        [5, 4, 3, 2, 1].map(RunStep::ResumesIn),
        "resume counts down"
    );
    let resumed = limit + Duration::from_secs(5);
    assert_eq!(run.tick(resumed), [RunStep::Resumed]);
    assert_eq!(run.seconds_left(resumed), Some(19 * 60));
    // Nobody stops the fight a second time.
    assert_eq!(
        run.pause_pressed(CharacterId(2), resumed),
        Err(PauseRefusal::UsedUp)
    );
    assert!(run.state().is_running());
}

#[test]
fn short_pauses_share_one_limit() {
    let (mut run, fight) = running(RunSetup {
        pause_limit: Some(2 * MINUTE),
        ..room()
    });
    let press = |run: &mut EventRun, at| run.pause_pressed(CharacterId(1), at);
    assert_eq!(press(&mut run, fight), Ok(PausePress::Paused));
    let pressed = fight + MINUTE;
    assert_eq!(press(&mut run, pressed), Ok(PausePress::Resuming));
    let resumed = pressed + Duration::from_secs(5);
    run.tick(resumed);
    assert!(run.state().is_running());
    // 65 seconds are used, 55 are left.
    assert_eq!(press(&mut run, resumed), Ok(PausePress::Paused));
    let left = Duration::from_secs(55);
    run.tick(resumed + left - Duration::from_millis(1));
    assert_eq!(run.state().statement(), Statement::Paused);
    run.tick(resumed + left);
    assert_eq!(run.state().statement(), Statement::WaitingUnpause);
}

#[test]
fn stages_follow_their_time_and_groups_follow_the_stages() {
    let spawn = |group: &str, from, to| EventSpawn {
        spawn_group: group.to_owned(),
        action: SpawnAction::Add,
        stage_from: from,
        stage_to: to,
        despawn_on_end: true,
    };
    let (mut run, fight) = running(RunSetup {
        stages: vec![
            stage(1, StageAdvance::Time(30)),
            stage(2, StageAdvance::Script),
        ],
        spawns: vec![
            spawn("always", None, None),
            spawn("one", Some(1), Some(1)),
            spawn("two", Some(2), None),
        ],
        ..room()
    });
    let groups = |run: &EventRun| -> Vec<String> {
        run.groups_now().map(|s| s.spawn_group.clone()).collect()
    };
    assert_eq!(run.stage(), Some(1));
    assert_eq!(groups(&run), ["always", "one"]);
    assert!(!run.wants_group("two"), "a group of another stage");
    assert!(!run.wants_group("foreign"));
    assert_eq!(
        run.tick(fight + Duration::from_secs(30)),
        [RunStep::StageBegan(2)]
    );
    assert_eq!(groups(&run), ["always", "two"]);
    assert!(!run.set_stage(3, fight), "no such stage");
    assert!(!run.set_stage(2, fight), "it is there");
}

#[test]
fn timers_and_values_have_their_bounds() {
    let (mut run, fight) = running(room());
    for number in 0..MOST_TIMERS {
        assert!(run.set_timer(format!("t{number}"), 5, fight));
    }
    assert!(!run.set_timer("more".to_owned(), 5, fight));
    assert!(run.set_timer("t0".to_owned(), 9, fight), "the same again");
    assert_eq!(
        run.tick(fight + Duration::from_secs(5)).len(),
        MOST_TIMERS - 1
    );
    assert_eq!(
        run.tick(fight + Duration::from_secs(9)),
        [RunStep::TimerUp("t0".to_owned())]
    );
    for number in 0..MOST_VALUES {
        assert!(run.set_value(format!("v{number}"), 1));
    }
    assert!(!run.set_value("more".to_owned(), 1));
    assert!(run.take_memory().is_some());
    assert!(run.set_value("v0".to_owned(), 1));
    assert!(run.take_memory().is_none(), "nothing changed");
}

/// An attached event runs at once, and after a restart in the stage and with the numbers it had.
#[test]
fn an_attached_run_goes_on_where_it_stood() {
    let start = Instant::now();
    let mut run = EventRun::new(
        Arc::new(RunSetup {
            preparation: Duration::ZERO,
            duration: None,
            stages: vec![
                stage(1, StageAdvance::Script),
                stage(2, StageAdvance::Script),
            ],
            memory: RunMemory {
                stage: Some(2),
                values: [("gifts".to_owned(), 7)].into(),
            },
            ..setup(RunKey::Occurrence(EventRunId(5)))
        }),
        start,
    );
    assert_eq!(run.tick(start), [RunStep::Started, RunStep::StageBegan(2)]);
    assert_eq!(run.values()["gifts"], 7);
    assert_eq!(run.seconds_left(start), None);
}

#[test]
fn a_member_keeps_the_level_and_gear_of_its_first_arrival() {
    let (mut run, fight) = running(room());
    let first = *run.member(CharacterId(1)).map(|m| &m.player).unwrap();
    run.left(CharacterId(1), true, fight);
    let changed = RunPlayer {
        level: first.level + 1,
        gear_score: first.gear_score + 4_000,
        ..first
    };
    assert!(run.entered(changed));
    assert_eq!(run.member(CharacterId(1)).unwrap().player, first);
}

/// `ClientEventStartNotify.RoomType` is a `RoomType` of 3 bits (the 17.0.0 export), not the `EEVTRoomType` of the
/// event: the start carries the RoomType of the room's zone (`guessed`), and the difficulty as it is.
#[test]
fn the_start_carries_the_room_type_of_the_zone() {
    let dungeon = RunSetup {
        zone_room_type: RoomType::Dungeon,
        difficulty: Some(EDungeonDifficulty::Hard),
        ..room()
    };
    let (run, now) = running(dungeon);
    let EventCall::Start(start) = run.start_notify(Some(1), 0, now) else {
        panic!("a start")
    };
    assert_eq!(start.room_type, Some(RoomType::Dungeon));
    assert_eq!(start.difficulty, Some(EDungeonDifficulty::Hard));
    let (run, now) = running(room());
    let EventCall::Start(start) = run.start_notify(None, 0, now) else {
        panic!("a start")
    };
    assert_eq!(start.room_type, Some(RoomType::Event));
}

/// K390 (3), official guide F 16917: the riders of a mount race wait 30 s at the gate; that wait is its
/// preparation, and no other event has one.
#[test]
fn the_mount_race_waits_at_its_gate() {
    use ro_content::event::config::MountRaceConfig;
    let race = EventConfig::MountRace(MountRaceConfig {
        gate_wait_s: std::num::NonZeroU16::new(30),
        ..MountRaceConfig::default()
    });
    assert_eq!(super::gate_wait(&race), Some(Duration::from_secs(30)));
    let without = EventConfig::MountRace(MountRaceConfig::default());
    assert_eq!(super::gate_wait(&without), None);
    let war = EventConfig::TeamWar(TeamWarConfig::default());
    assert_eq!(super::gate_wait(&war), None);
}
