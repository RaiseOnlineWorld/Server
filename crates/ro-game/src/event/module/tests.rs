use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;
use std::time::Duration;

use ro_content::event::config::DeathmatchConfig;
use ro_content::event::{EventSpawn, SpawnAction};
use ro_content::{EventSettings, Nation, PlayerClass};
use ro_db::{EventRoomRunId, EventRunId, RunMemory};
use ro_protocol::enums::RoomType;
use ro_util::{EventId, NpcId};

use super::*;
use crate::event::rules::Overrides;
use crate::event::run::{RunKey, RunRules, RunSetup, RunStep};

const FIGHT: Duration = Duration::from_secs(600);

/// The draws of a test: always the same.
fn rng() -> rand::rngs::StdRng {
    rand::SeedableRng::seed_from_u64(7)
}

fn setup(module: EventModuleKind, config: EventConfig) -> RunSetup {
    RunSetup {
        key: RunKey::Room(EventRoomRunId(1)),
        occurrence: None,
        schedule: None,
        event: EventId(-6),
        code: "test".to_owned(),
        name: "Test".to_owned(),
        module,
        room_type: None,
        zone_room_type: RoomType::Event,
        difficulty: None,
        expected: 1,
        preparation: Duration::ZERO,
        duration: Some(FIGHT),
        pause_limit: None,
        winning_score: None,
        overrides: Overrides {
            priority: 0,
            zone_rules: Default::default(),
            death: None,
        },
        team_names: Default::default(),
        stages: Vec::new(),
        spawns: Vec::new(),
        window_wait_ms: None,
        config,
        settings: Arc::default(),
        rules: RunRules::of(&EventSettings::seeded()),
        memory: RunMemory::default(),
    }
}

fn player(id: i64, team: Option<u8>) -> RunPlayer {
    RunPlayer {
        character: CharacterId(id),
        team,
        class: PlayerClass::Warrior,
        level: 72,
        nation: Nation::Karus,
        gear_score: 3_000,
    }
}

/// The run of `setup` in its fight, with these members.
fn fight(setup: RunSetup, members: &[RunPlayer]) -> (EventRun, Box<dyn EventModule>, Instant) {
    let start = Instant::now();
    let mut run = EventRun::new(Arc::new(setup), start);
    for member in members {
        run.entered(*member);
    }
    assert_eq!(run.tick(start), [RunStep::Started]);
    let mut module = module_of(&run, start, &mut rng());
    for member in members {
        module.on_player_enter(&run, member, start);
    }
    (run, module, start)
}

fn team_war(config: TeamWarConfig) -> RunSetup {
    setup(EventModuleKind::TeamWar, EventConfig::TeamWar(config))
}

fn paid(module: &dyn EventModule, run: &EventRun, winner: Winner) -> Vec<(i64, MatchResult)> {
    module
        .participants(run, winner)
        .into_iter()
        .map(|who| match who.reached {
            ResultKey::Match { result, .. } => (who.character.0, result),
            ResultKey::Placement(_) => panic!("a team war has no places"),
        })
        .collect()
}

#[test]
fn one_death_scores_once_and_only_for_the_other_team() {
    let members = [player(1, Some(1)), player(2, Some(2)), player(3, Some(1))];
    let (run, mut module, now) = fight(team_war(TeamWarConfig::default()), &members);
    let mut died = |victim: i64, killer: Option<i64>| {
        module.on_unit_killed(
            &run,
            &Fallen::Player(CharacterId(victim)),
            killer.map(CharacterId),
            now,
        )
    };
    assert_eq!(
        died(2, Some(1)),
        [EventAction::Score {
            team: 1,
            by: Some(CharacterId(1)),
            points: 1
        }]
    );
    assert_eq!(died(3, Some(1)), [], "the own team");
    assert_eq!(died(2, None), [], "by a monster");
    assert_eq!(died(9, Some(1)), [], "nobody of the run");
}

#[test]
fn teams_have_sides_only_in_the_fight() {
    let members = [player(1, Some(1)), player(2, None)];
    let (mut run, module, now) = fight(team_war(TeamWarConfig::default()), &members);
    assert_eq!(
        module.side_of(&run, &members[0], now),
        Some(EventSide::Team(1))
    );
    assert_eq!(
        module.side_of(&run, &members[1], now),
        Some(EventSide::Peace)
    );
    run.finish(Winner::Draw);
    assert_eq!(
        module.side_of(&run, &members[0], now),
        Some(EventSide::Peace)
    );
}

#[test]
fn the_higher_score_wins_by_the_data() {
    let members = [player(1, Some(1)), player(2, Some(2))];
    let (mut run, module, _) = fight(team_war(TeamWarConfig::default()), &members);
    assert_eq!(module.decide(&run), Winner::Draw);
    run.add_score(2, 3);
    assert_eq!(module.decide(&run), Winner::Team(2));
    run.add_score(1, 4);
    assert_eq!(module.decide(&run), Winner::Team(1));
}

/// Blood Valley: a draw and a defeat pay from 750 points, and nobody is paid below 5 % of the best member.
#[test]
fn draw_defeat_and_share_have_their_limits() {
    let config = TeamWarConfig {
        draw_minimum_score: NonZeroU32::new(750),
        loser_minimum_score: NonZeroU32::new(750),
        reward_minimum_share_percent: NonZeroU8::new(5),
        ..TeamWarConfig::default()
    };
    let members = [player(1, Some(1)), player(2, Some(2)), player(3, Some(1))];
    let (mut run, module, _) = fight(team_war(config), &members);
    run.add_score(1, 1_000);
    run.add_score(2, 749);
    run.credit(CharacterId(1), 100);
    run.credit(CharacterId(3), 4);
    assert_eq!(
        paid(&*module, &run, Winner::Team(1)),
        [(1, MatchResult::Win)],
        "the loser has 749 points, the third one 4 of 100"
    );
    run.add_score(2, 1);
    run.credit(CharacterId(3), 1);
    assert_eq!(
        paid(&*module, &run, Winner::Team(1)),
        [
            (1, MatchResult::Win),
            (2, MatchResult::Lose),
            (3, MatchResult::Win)
        ]
    );
    assert_eq!(paid(&*module, &run, Winner::Draw).len(), 3);
    assert_eq!(paid(&*module, &run, Winner::Nobody), []);
}

/// Crystal Fortress: the loser is paid from half of the winner's score.
#[test]
fn a_defeat_pays_from_a_share_of_the_winners_score() {
    let config = TeamWarConfig {
        loser_minimum_winner_percent: NonZeroU8::new(50),
        ..TeamWarConfig::default()
    };
    let members = [player(1, Some(1)), player(2, Some(2))];
    let (mut run, module, _) = fight(team_war(config), &members);
    run.add_score(1, 51);
    run.add_score(2, 25);
    assert_eq!(paid(&*module, &run, Winner::Team(1)).len(), 1);
    run.add_score(2, 1);
    assert_eq!(paid(&*module, &run, Winner::Team(1)).len(), 2);
}

#[test]
fn who_lost_the_connection_is_a_participant_that_is_not_inside() {
    let members = [player(1, Some(1)), player(2, Some(2))];
    let (mut run, module, now) = fight(team_war(TeamWarConfig::default()), &members);
    run.left(CharacterId(2), true, now);
    run.finish(Winner::Team(2));
    let there: Vec<_> = module
        .participants(&run, Winner::Team(2))
        .iter()
        .map(|who| (who.character.0, who.is_inside))
        .collect();
    assert_eq!(there, [(1, true), (2, false)]);
}

#[test]
fn a_dead_time_boss_ends_the_run_in_its_instance() {
    let mut boss = setup(EventModuleKind::BossTime, EventConfig::BossTime);
    boss.key = RunKey::Occurrence(EventRunId(3));
    boss.spawns = vec![EventSpawn {
        spawn_group: "isle/time_boss_09".to_owned(),
        action: SpawnAction::Add,
        stage_from: None,
        stage_to: None,
        despawn_on_end: false,
    }];
    let (run, mut module, now) = fight(boss, &[]);
    let mut dies = |group: &str| {
        let unit = ScriptUnit {
            npc: NpcId(21_001),
            is_boss: true,
            group: group.to_owned(),
            kill_point: 0,
            owner_team: None,
            point: String::new(),
        };
        module.on_unit_killed(&run, &Fallen::Unit(unit), None, now)
    };
    assert_eq!(dies("isle/level"), []);
    assert_eq!(dies("isle/time_boss_09"), [EventAction::Done]);
}

#[test]
fn a_deathmatch_places_its_players_by_kills() {
    let config = DeathmatchConfig {
        level_path: String::new(),
        completion_reward_count: None,
        maximum_players: None,
        character_level: None,
        schedule_levels: Vec::new(),
        snow_war: false,
        expelled_after_leaves: None,
        pool_minimum_kills: None,
        one_class: false,
        open_zone: false,
    };
    let members = [player(1, None), player(2, None)];
    let (run, mut module, now) = fight(
        setup(EventModuleKind::Deathmatch, EventConfig::Deathmatch(config)),
        &members,
    );
    assert_eq!(
        module.side_of(&run, &members[0], now),
        Some(EventSide::Peace),
        "it has chosen no character"
    );
    // A death counts only for a player that plays a prepared character (F 20151).
    for who in &members {
        module.chose(who.character, CharacterClass::Warrior);
    }
    module.on_unit_killed(
        &run,
        &Fallen::Player(CharacterId(1)),
        Some(CharacterId(2)),
        now,
    );
    assert_eq!(module.decide(&run), Winner::Player(CharacterId(2)));
    let places: Vec<_> = module
        .participants(&run, Winner::Player(CharacterId(2)))
        .iter()
        .map(|who| (who.character.0, who.reached))
        .collect();
    assert_eq!(
        places,
        [(2, ResultKey::Placement(1)), (1, ResultKey::Placement(2))]
    );
}

#[test]
fn kinds_without_their_rules_are_not_built() {
    let closed: Vec<_> = EventModuleKind::ALL
        .into_iter()
        .filter(|module| !is_built(*module))
        .collect();
    assert_eq!(closed, [EventModuleKind::Dungeon]);
}

#[test]
fn a_team_that_did_not_come_ends_the_fight_unpaid() {
    let alone = [player(1, Some(1)), player(3, Some(1))];
    let (run, mut module, now) = fight(team_war(TeamWarConfig::default()), &alone);
    assert_eq!(
        module.on_start(&run, now),
        [EventAction::Finish(Winner::Nobody)]
    );
    assert!(paid(&*module, &run, Winner::Nobody).is_empty());
    let both = [player(1, Some(1)), player(2, Some(2))];
    let (run, mut module, now) = fight(team_war(TeamWarConfig::default()), &both);
    assert!(module.on_start(&run, now).is_empty());
}

/// PN 12.0.0 (25 Dec 2025): the random reward of a Deathmatch needs at least 10 kills; the places are paid to all,
/// a place prize needs no kill (K303 (4)).
#[test]
fn only_a_deathmatch_player_with_the_kills_draws_from_the_pool() {
    let config = DeathmatchConfig {
        level_path: String::new(),
        completion_reward_count: None,
        maximum_players: None,
        character_level: None,
        schedule_levels: Vec::new(),
        snow_war: false,
        expelled_after_leaves: None,
        pool_minimum_kills: std::num::NonZeroU32::new(2),
        one_class: false,
        open_zone: false,
    };
    let members = [player(1, None), player(2, None), player(3, None)];
    let (run, mut module, now) = fight(
        setup(EventModuleKind::Deathmatch, EventConfig::Deathmatch(config)),
        &members,
    );
    // A death counts only for a player that plays a prepared character (F 20151).
    for who in &members {
        module.chose(who.character, CharacterClass::Warrior);
    }
    let kill = |module: &mut Box<dyn EventModule>, victim: i64, killer: i64| {
        module.on_unit_killed(
            &run,
            &Fallen::Player(CharacterId(victim)),
            Some(CharacterId(killer)),
            now,
        );
    };
    kill(&mut module, 1, 2);
    kill(&mut module, 3, 2);
    kill(&mut module, 2, 3);
    let paid = module.participants(&run, Winner::Player(CharacterId(2)));
    let pool: Vec<_> = paid
        .iter()
        .map(|who| (who.character.0, who.draws_from_pool))
        .collect();
    assert_eq!(pool, [(2, true), (3, false), (1, false)]);
    // Player 1 has no kill and still has its place, which pays its prize (K303 (4)).
    let places: Vec<_> = paid
        .iter()
        .map(|who| (who.character.0, who.reached, who.place))
        .collect();
    assert_eq!(
        places,
        [
            (2, ResultKey::Placement(1), Some(1)),
            (3, ResultKey::Placement(2), Some(2)),
            (1, ResultKey::Placement(3), Some(3)),
        ]
    );
}

/// PN 11.0.0: a death match room of prepared characters plays one class family for everyone, drawn at its start
/// (`one_class`); a room whose players keep their own characters, the Snowball War and an event without the rule
/// have none.
#[test]
fn a_death_match_room_of_prepared_characters_draws_one_class() {
    let config = |character_level: Option<u8>, snow_war: bool, one_class: bool| DeathmatchConfig {
        level_path: String::new(),
        completion_reward_count: None,
        maximum_players: None,
        character_level: character_level.and_then(NonZeroU8::new),
        schedule_levels: Vec::new(),
        snow_war,
        expelled_after_leaves: None,
        pool_minimum_kills: None,
        one_class,
        open_zone: false,
    };
    let members = [player(1, None)];
    let mut drawn = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let (run, _, now) = fight(
            setup(
                EventModuleKind::Deathmatch,
                EventConfig::Deathmatch(config(Some(85), false, true)),
            ),
            &members,
        );
        let mut rng: rand::rngs::StdRng = rand::SeedableRng::seed_from_u64(seed);
        let mut module = module_of(&run, now, &mut rng);
        module.on_player_enter(&run, &members[0], now);
        let fits = |class| module.may_choose(CharacterId(1), class, false, now).is_ok();
        let classes: Vec<CharacterClass> = ROOM_CLASSES.into_iter().filter(|c| fits(*c)).collect();
        assert_eq!(classes.len(), 1, "seed {seed}: one class, {classes:?}");
        drawn.extend(classes.into_iter().map(u8::from));
    }
    assert_eq!(drawn.len(), 4, "every class is drawn some time: {drawn:?}");
    // A room of own characters, the Snowball War, and a room whose event keeps the rule off.
    for (level, snow, one_class) in [
        (None, false, true),
        (Some(85), true, true),
        (Some(85), false, false),
    ] {
        let (_, module, now) = fight(
            setup(
                EventModuleKind::Deathmatch,
                EventConfig::Deathmatch(config(level, snow, one_class)),
            ),
            &members,
        );
        for class in ROOM_CLASSES {
            assert_eq!(
                module.may_choose(CharacterId(1), class, false, now),
                Ok(()),
                "{level:?} {snow} {one_class}"
            );
        }
    }
}

/// Death Valley's Deathmatch mode (F 20151): who plays no prepared character yet casts nothing and is nobody's target;
/// who plays one fights by the zone's rules (no side of the event).
#[test]
fn in_death_valley_only_a_prepared_character_fights() {
    let config = DeathmatchConfig {
        level_path: String::new(),
        completion_reward_count: None,
        maximum_players: None,
        character_level: NonZeroU8::new(85),
        schedule_levels: Vec::new(),
        snow_war: false,
        expelled_after_leaves: None,
        pool_minimum_kills: None,
        one_class: false,
        open_zone: true,
    };
    let members = [player(1, None)];
    let (run, mut module, now) = fight(
        setup(EventModuleKind::Deathmatch, EventConfig::Deathmatch(config)),
        &members,
    );
    assert_eq!(module.side_of(&run, &members[0], now), Some(EventSide::Out));
    assert_eq!(
        module.may_choose(CharacterId(1), CharacterClass::Mage, true, now),
        Ok(()),
        "any class"
    );
    module.chose(CharacterId(1), CharacterClass::Mage);
    assert_eq!(
        module.side_of(&run, &members[0], now),
        None,
        "the zone's rules"
    );
}

// ---------------------------------------------------------------------- mount race (K390 (3))

/// A race whose finish box stands 100 m east of the gate (2 m on each side); every rider's own mount runs 10 m/s.
fn mount_race(with_course: bool) -> RunSetup {
    use ro_content::event::config::{MountRaceConfig, RaceBox};
    let half = std::num::NonZeroU16::new(200).unwrap();
    let config = MountRaceConfig {
        finish: with_course.then_some(RaceBox {
            center_cm: [10_000, 0, 0],
            half_extent_cm: [half; 3],
        }),
        ..MountRaceConfig::default()
    };
    setup(EventModuleKind::MountRace, EventConfig::MountRace(config))
}

/// A step east from `from` to `to` metres, ending `ended` seconds after the gate opened.
fn ride(start: Instant, from: f32, to: f32, began: u64, ended: u64) -> RaceStep {
    RaceStep {
        from: glam::Vec3::new(from * 100.0, 0.0, 0.0),
        to: glam::Vec3::new(to * 100.0, 0.0, 0.0),
        began: start + Duration::from_secs(began),
        ended: start + Duration::from_secs(ended),
        speed_cm_per_s: Some(1_000.0),
    }
}

#[test]
fn the_first_rider_through_the_finish_wins_and_the_race_ends_when_everybody_is_through() {
    let members = [player(1, None), player(2, None)];
    let (run, mut module, start) = fight(mount_race(true), &members);
    assert_eq!(module.on_start(&run, start), []);
    let (one, two) = (CharacterId(1), CharacterId(2));
    assert_eq!(
        module.on_player_step(&run, one, &ride(start, 0.0, 50.0, 0, 5)),
        []
    );
    assert_eq!(
        module.on_player_step(&run, one, &ride(start, 50.0, 101.0, 5, 12)),
        []
    );
    assert_eq!(
        module.on_tick(&run, start + Duration::from_secs(12)),
        [],
        "two rides on"
    );
    assert_eq!(
        module.on_player_step(&run, two, &ride(start, 0.0, 101.0, 0, 15)),
        []
    );
    assert_eq!(
        module.on_tick(&run, start + Duration::from_secs(15)),
        [EventAction::Finish(Winner::Player(one))]
    );
    assert_eq!(
        module.on_tick(&run, start + Duration::from_secs(16)),
        [],
        "once"
    );
    let places: Vec<(i64, ResultKey)> = module
        .participants(&run, Winner::Player(one))
        .into_iter()
        .map(|who| (who.character.0, who.reached))
        .collect();
    assert_eq!(
        places,
        [(1, ResultKey::Placement(1)), (2, ResultKey::Placement(2))]
    );
}

#[test]
fn a_finish_sooner_than_the_own_mount_allows_is_a_violation_and_no_place() {
    let members = [player(1, None)];
    let (run, mut module, start) = fight(mount_race(true), &members);
    module.on_start(&run, start);
    // 98 m to the box at 10 m/s take 9.8 s at least.
    assert_eq!(
        module.on_player_step(&run, CharacterId(1), &ride(start, 0.0, 101.0, 0, 3)),
        [EventAction::TooFast(CharacterId(1))]
    );
    assert_eq!(module.participants(&run, Winner::Nobody), []);
    assert_eq!(module.decide(&run), Winner::Nobody);
    assert_eq!(
        module.on_player_step(&run, CharacterId(9), &ride(start, 0.0, 101.0, 0, 30)),
        [],
        "nobody of the room"
    );
}

/// PN 3.2.2: nobody casts at the gate before it opens; PN 11.0.4: on the way every rider may hit every other one,
/// whatever the nation; PN 5.0.3: a rider through the finish casts nothing and is nobody's target. After the end
/// nobody fights.
#[test]
fn riders_are_out_at_the_gate_and_through_the_finish_and_free_on_the_way() {
    let members = [player(1, None), player(2, None)];
    let mut gate = mount_race(true);
    gate.preparation = Duration::from_secs(30);
    let start = Instant::now();
    let mut waiting = EventRun::new(Arc::new(gate), start);
    for member in &members {
        waiting.entered(*member);
    }
    assert_eq!(waiting.tick(start), [RunStep::Preparing]);
    let module = module_of(&waiting, start, &mut rng());
    assert_eq!(
        module.side_of(&waiting, &members[0], start),
        Some(EventSide::Out),
        "at the gate"
    );

    let (mut run, mut module, start) = fight(mount_race(true), &members);
    module.on_start(&run, start);
    let side = |module: &dyn EventModule, run: &EventRun, member: &RunPlayer| {
        module.side_of(run, member, start)
    };
    assert_eq!(side(&*module, &run, &members[0]), Some(EventSide::Free));
    module.on_player_step(&run, CharacterId(1), &ride(start, 0.0, 101.0, 0, 12));
    assert_eq!(
        side(&*module, &run, &members[0]),
        Some(EventSide::Out),
        "through the finish"
    );
    assert_eq!(
        side(&*module, &run, &members[1]),
        Some(EventSide::Free),
        "still on its way"
    );
    run.finish(Winner::Player(CharacterId(1)));
    assert_eq!(side(&*module, &run, &members[1]), Some(EventSide::Peace));
}

#[test]
fn a_race_without_a_course_does_not_take_place() {
    let (run, mut module, start) = fight(mount_race(false), &[player(1, None)]);
    assert_eq!(
        module.on_start(&run, start),
        [EventAction::Finish(Winner::Nobody)]
    );
}

#[test]
fn the_ranking_goes_out_when_its_order_changes_at_most_once_a_second() {
    let members = [player(1, None), player(2, None)];
    let (run, mut module, start) = fight(mount_race(true), &members);
    module.on_start(&run, start);
    let (one, two) = (CharacterId(1), CharacterId(2));
    assert_eq!(module.race_rank_due(&run, start), Some(vec![one, two]));
    assert_eq!(module.race_rank_due(&run, start), None, "unchanged");
    module.on_player_step(&run, two, &ride(start, 0.0, 40.0, 0, 5));
    let soon = start + Duration::from_millis(500);
    assert_eq!(module.race_rank_due(&run, soon), None, "within the second");
    let later = start + Duration::from_secs(1);
    assert_eq!(module.race_rank_due(&run, later), Some(vec![two, one]));
}

/// RE c1cc5c485 / fcd31dc66: a check point (`GiftBox_C`) gives a rider that comes within its radius one gift, once
/// per box and rider in a race (guessed); a box that is passed far away gives nothing.
#[test]
fn a_check_point_gives_each_rider_one_gift() {
    use ro_content::event::config::{GiftBox, MountRaceConfig, RaceBox};
    let half = std::num::NonZeroU16::new(200).unwrap();
    let config = MountRaceConfig {
        finish: Some(RaceBox {
            center_cm: [10_000, 0, 0],
            half_extent_cm: [half; 3],
        }),
        gift_boxes: vec![
            GiftBox {
                center_cm: [3_000, 50, 0],
                radius_cm: std::num::NonZeroU16::new(100).unwrap(),
            },
            GiftBox {
                center_cm: [6_000, 5_000, 0],
                radius_cm: std::num::NonZeroU16::new(100).unwrap(),
            },
        ],
        gift_items: vec![660_001_110, 660_001_120],
        ..MountRaceConfig::default()
    };
    let members = [player(1, None), player(2, None)];
    let race = setup(EventModuleKind::MountRace, EventConfig::MountRace(config));
    let (run, mut module, start) = fight(race, &members);
    module.on_start(&run, start);
    let (one, two) = (CharacterId(1), CharacterId(2));
    let gift = |character, gift_box| EventAction::Gift {
        character,
        gift_box,
    };
    // Through the first box (50 cm beside its middle), far from the second.
    assert_eq!(
        module.on_player_step(&run, one, &ride(start, 0.0, 70.0, 0, 7)),
        [gift(one, 0)]
    );
    assert_eq!(
        module.on_player_step(&run, one, &ride(start, 70.0, 20.0, 7, 12)),
        [],
        "once per rider"
    );
    assert_eq!(
        module.on_player_step(&run, two, &ride(start, 0.0, 40.0, 0, 4)),
        [gift(two, 0)],
        "every rider takes its own"
    );
}

/// A crystal or a monument (`kill_point`, Phase 11 WP-A): its destroyer's team makes what its point is worth, and
/// nothing by its own crystal; Crystal Fortress War Balance 5 and Order 15 (F 12820).
#[test]
fn a_destroyed_crystal_scores_its_kill_point_for_the_other_team() {
    let members = [player(1, Some(1)), player(2, Some(2))];
    let (run, mut module, now) = fight(team_war(TeamWarConfig::default()), &members);
    let mut destroyed = |kill_point: u32, owner_team: Option<u8>, killer: Option<i64>| {
        let unit = ScriptUnit {
            npc: NpcId(4_312),
            is_boss: false,
            group: "L_CrystalFortress/level".to_owned(),
            kill_point,
            owner_team,
            point: String::new(),
        };
        module.on_unit_killed(&run, &Fallen::Unit(unit), killer.map(CharacterId), now)
    };
    let score = |team: u8, by: i64, points: i32| {
        [EventAction::Score {
            team,
            by: Some(CharacterId(by)),
            points,
        }]
    };
    // The Crystal of Order of team A.
    assert_eq!(destroyed(15, Some(1), Some(2)), score(2, 2, 15));
    assert_eq!(destroyed(15, Some(1), Some(1)), [], "the own crystal");
    // The Crystal of Balance belongs to nobody.
    assert_eq!(destroyed(5, None, Some(1)), score(1, 1, 5));
    assert_eq!(destroyed(5, None, None), [], "no player destroyed it");
    assert_eq!(destroyed(5, None, Some(9)), [], "nobody of the run");
    assert_eq!(destroyed(0, None, Some(1)), [], "a monster worth nothing");
}

/// PN 3.3.1: when every member of one team has left the fight, the team that stays wins; a lost connection keeps its
/// place until its time is up.
#[test]
fn the_team_that_stays_wins_when_every_opponent_left() {
    let members = [player(1, Some(1)), player(2, Some(2)), player(3, Some(2))];
    let (mut run, mut module, now) = fight(team_war(TeamWarConfig::default()), &members);
    assert_eq!(module.on_tick(&run, now), []);
    run.left(CharacterId(2), false, now);
    run.left(CharacterId(3), true, now);
    assert_eq!(
        module.on_tick(&run, now),
        [],
        "the second one may come back"
    );
    run.left(CharacterId(3), false, now);
    assert_eq!(
        module.on_tick(&run, now),
        [EventAction::Finish(Winner::Team(1))]
    );
}

/// PN 5.0.0: who leaves the game more than twice during the fight is put out once it is inside again, and paid nothing.
#[test]
fn more_than_two_logouts_put_a_player_out() {
    let config = TeamWarConfig {
        expelled_after_logouts: NonZeroU8::new(3),
        ..TeamWarConfig::default()
    };
    let members = [player(1, Some(1)), player(2, Some(2))];
    let (run, mut module, now) = fight(team_war(config), &members);
    let leaver = members[1];
    for _ in 0..2 {
        module.on_player_exit(&run, &leaver, now);
        module.on_player_enter(&run, &leaver, now);
    }
    assert_eq!(module.on_tick(&run, now), [], "two logouts are allowed");
    assert_eq!(paid(&*module, &run, Winner::Draw).len(), 2);
    module.on_player_exit(&run, &leaver, now);
    module.on_player_enter(&run, &leaver, now);
    assert_eq!(
        module.on_tick(&run, now),
        [EventAction::PutOut(CharacterId(2))]
    );
    assert_eq!(module.on_tick(&run, now), [], "put out once");
    assert_eq!(paid(&*module, &run, Winner::Draw), [(1, MatchResult::Draw)]);
    // Without the rule nobody is put out (vacuum guard).
    let (run, mut module, now) = fight(team_war(TeamWarConfig::default()), &members);
    for _ in 0..5 {
        module.on_player_exit(&run, &leaver, now);
        module.on_player_enter(&run, &leaver, now);
    }
    assert_eq!(module.on_tick(&run, now), []);
}

/// Blood Valley (F 13020): the share of the reward is measured by the battle points a member gained in the room, not
/// by its event points.
#[test]
fn the_share_can_be_measured_by_the_battle_points_gained() {
    let config = TeamWarConfig {
        reward_minimum_share_percent: NonZeroU8::new(5),
        share_by_battle_points: true,
        ..TeamWarConfig::default()
    };
    let members = [player(1, Some(1)), player(2, Some(2)), player(3, Some(1))];
    let (mut run, module, _) = fight(team_war(config), &members);
    for character in [1, 2, 3] {
        run.note_battle_points(CharacterId(character), 1_000);
    }
    run.note_battle_points(CharacterId(1), 1_100);
    run.note_battle_points(CharacterId(3), 1_004);
    // Event points do not count here.
    run.credit(CharacterId(3), 500);
    assert_eq!(
        paid(&*module, &run, Winner::Team(1)),
        [(1, MatchResult::Win), (2, MatchResult::Lose)],
        "4 of a best gain of 100 is below 5 %"
    );
    run.note_battle_points(CharacterId(3), 1_005);
    assert_eq!(paid(&*module, &run, Winner::Team(1)).len(), 3);
    // A loss is no gain, and the first look stays the entry.
    run.note_battle_points(CharacterId(1), 900);
    assert_eq!(
        run.member(CharacterId(1)).and_then(|m| m.battle_points),
        Some(crate::event::run::BattlePoints {
            at_entry: 1_000,
            now: 900
        })
    );
    assert_eq!(
        paid(&*module, &run, Winner::Team(1)),
        [(2, MatchResult::Lose), (3, MatchResult::Win)],
        "the best gain is 5 now, and the first one has none"
    );
}

/// PN 5.0.0: whoever left the game too often is out of the event: it is paid nothing, and it sets no share for the
/// teammates who stayed, also while it is still a member (away, or not put out yet; review event-2).
#[test]
fn an_expelled_member_sets_no_share_for_its_team() {
    let config = TeamWarConfig {
        reward_minimum_share_percent: NonZeroU8::new(5),
        share_by_battle_points: true,
        expelled_after_logouts: NonZeroU8::new(3),
        ..TeamWarConfig::default()
    };
    let members = [player(1, Some(1)), player(2, Some(2)), player(3, Some(1))];
    let (mut run, mut module, now) = fight(team_war(config), &members);
    for character in [1, 2, 3] {
        run.note_battle_points(CharacterId(character), 1_000);
    }
    run.note_battle_points(CharacterId(1), 21_000);
    run.note_battle_points(CharacterId(3), 1_800);
    assert_eq!(
        paid(&*module, &run, Winner::Team(1)),
        [(1, MatchResult::Win), (2, MatchResult::Lose)],
        "vacuum guard: 800 of a best gain of 20,000 is below 5 %"
    );
    let leaver = members[0];
    for _ in 0..3 {
        module.on_player_exit(&run, &leaver, now);
    }
    assert!(
        run.member(CharacterId(1)).is_some(),
        "vacuum guard: still a member"
    );
    assert_eq!(
        paid(&*module, &run, Winner::Team(1)),
        [(2, MatchResult::Lose), (3, MatchResult::Win)],
        "the best gain of those who stayed is 800"
    );
}
