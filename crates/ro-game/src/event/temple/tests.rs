#![allow(clippy::unwrap_used, clippy::panic)]

use std::num::{NonZeroU8, NonZeroU16, NonZeroU32};
use std::sync::Arc;

use rand::SeedableRng;

use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventModuleKind;
use ro_content::event::temple::{TempleRespawn, TempleRoom};
use ro_content::{EventSettings, Nation, PlayerClass};
use ro_db::{EventRoomRunId, RunMemory};
use ro_protocol::enums::RoomType;
use ro_util::{EventId, NpcId};

use super::*;
use crate::event::module::module_of;
use crate::event::rules::Overrides;
use crate::event::run::{RunKey, RunRules, RunSetup, RunStep};
use crate::event::script::ScriptUnit;

/// Official: 40 minutes, 50 points (`EventRoom_Bp_COM`, F 18698).
const FIGHT: Duration = Duration::from_secs(40 * 60);
const MINUTE: Duration = Duration::from_secs(60);
const BOSS: &str = "BossRoom";
const A_RESPAWN_1: [i32; 3] = [19_630, -51_407, 20_511];
const A_RESPAWN_2: [i32; 3] = [33_026, -43_182, 22_190];

fn rooms() -> TempleConfig {
    let room = |n: u8| TempleRoom {
        team_a: format!("LunaskarRoom{n}"),
        team_b: format!("ProteanRoom{n}"),
    };
    let respawn = |room: u8, team: u8, center_cm| TempleRespawn {
        room: NonZeroU8::new(room).unwrap(),
        team: NonZeroU8::new(team).unwrap(),
        center_cm,
    };
    TempleConfig {
        rooms: vec![room(1), room(2), room(3)],
        room_monsters: NonZeroU8::new(4).unwrap(),
        boss_point: BOSS.to_owned(),
        boss_points: NonZeroU32::new(100).unwrap(),
        respawn_points: vec![
            respawn(1, 1, A_RESPAWN_1),
            respawn(2, 1, A_RESPAWN_2),
            respawn(1, 2, [-12_110, -8_468, 20_511]),
        ],
    }
}

fn config(doors: Option<u16>) -> TeamWarConfig {
    TeamWarConfig {
        door_interval_minutes: doors.and_then(NonZeroU16::new),
        is_nation_war: true,
        temple: Some(rooms()),
        ..TeamWarConfig::default()
    }
}

fn setup(config: TeamWarConfig) -> RunSetup {
    RunSetup {
        key: RunKey::Room(EventRoomRunId(1)),
        occurrence: None,
        schedule: None,
        event: EventId(-9),
        code: "inferno_temple".to_owned(),
        name: "Inferno Temple".to_owned(),
        module: EventModuleKind::TeamWar,
        room_type: None,
        zone_room_type: RoomType::Event,
        difficulty: None,
        expected: 1,
        preparation: Duration::ZERO,
        duration: Some(FIGHT),
        pause_limit: None,
        winning_score: Some(50),
        overrides: Overrides {
            priority: 0,
            zone_rules: Default::default(),
            death: None,
        },
        team_names: Default::default(),
        stages: Vec::new(),
        spawns: Vec::new(),
        window_wait_ms: None,
        config: EventConfig::TeamWar(config),
        settings: Arc::default(),
        rules: RunRules::of(&EventSettings::seeded()),
        memory: RunMemory::default(),
    }
}

fn player(id: i64, team: u8) -> RunPlayer {
    RunPlayer {
        character: CharacterId(id),
        team: Some(team),
        class: PlayerClass::Warrior,
        level: 85,
        nation: if team == 1 {
            Nation::Karus
        } else {
            Nation::Elmorad
        },
        gear_score: 3_000,
    }
}

/// A Karus (team A, 1) and an El Morad (team B, 2) in the fight of a temple whose doors open every `doors` minutes.
fn fight(doors: Option<u16>) -> (EventRun, Box<dyn EventModule>, Instant) {
    let start = Instant::now();
    let mut run = EventRun::new(Arc::new(setup(config(doors))), start);
    let members = [player(1, 1), player(2, 2)];
    for member in members {
        run.entered(member);
    }
    assert_eq!(run.tick(start), [RunStep::Started]);
    let mut module = module_of(&run, start, &mut rand::rngs::StdRng::seed_from_u64(1));
    for member in &members {
        module.on_player_enter(&run, member, start);
    }
    assert_eq!(module.on_start(&run, start), [], "both teams came");
    (run, module, start)
}

fn monster(point: &str) -> Fallen {
    Fallen::Unit(ScriptUnit {
        npc: NpcId(98_001),
        is_boss: false,
        group: "L_InfernoTemple/level".to_owned(),
        kill_point: 0,
        owner_team: None,
        point: point.to_owned(),
    })
}

fn kill(
    module: &mut dyn EventModule,
    run: &EventRun,
    point: &str,
    times: u8,
    now: Instant,
) -> Vec<EventAction> {
    (0..times)
        .flat_map(|_| module.on_unit_killed(run, &monster(point), Some(CharacterId(1)), now))
        .collect()
}

fn door(team: u8, door: u8) -> EventAction {
    EventAction::DoorOpened { team, door }
}

/// F 18698: a room's door opens once its four monsters died; the other team's doors stay shut, and a room's monster
/// is worth no points.
#[test]
fn a_clear_room_opens_its_door_for_its_own_team() {
    let (run, mut module, start) = fight(None);
    assert_eq!(module.on_tick(&run, start), []);
    assert_eq!(kill(&mut *module, &run, "LunaskarRoom1", 3, start), []);
    assert_eq!(module.on_tick(&run, start), [], "three of four");
    assert_eq!(kill(&mut *module, &run, "LunaskarRoom1", 1, start), []);
    assert_eq!(module.on_tick(&run, start), [door(1, 1)]);
    assert_eq!(module.on_tick(&run, start), [], "once");
    // Room 3 is clear but room 2 is not: the way stays shut at door 2.
    kill(&mut *module, &run, "LunaskarRoom3", 4, start);
    assert_eq!(module.on_tick(&run, start), []);
    kill(&mut *module, &run, "LunaskarRoom2", 4, start);
    assert_eq!(module.on_tick(&run, start), [door(1, 2), door(1, 3)]);
    assert_eq!(run.scores(), [0, 0]);
}

/// F 18698: "every 10 minutes the doors open by themselves, even with the monsters alive": door n at n intervals into
/// the fight, for both teams; three doors at most.
#[test]
fn the_doors_open_by_themselves_every_interval() {
    let (run, mut module, start) = fight(Some(10));
    let at = |minutes: u32| start + MINUTE * minutes;
    assert_eq!(module.on_tick(&run, at(9)), []);
    assert_eq!(module.on_tick(&run, at(10)), [door(1, 1), door(2, 1)]);
    // Team B clears room 2 early, after the timed door 1.
    kill(&mut *module, &run, "ProteanRoom2", 4, at(12));
    assert_eq!(
        module.on_tick(&run, at(12)),
        [],
        "room 1 of team B is not clear, door 2 waits for its time"
    );
    assert_eq!(module.on_tick(&run, at(20)), [door(1, 2), door(2, 2)]);
    assert_eq!(module.on_tick(&run, at(39)), [door(1, 3), door(2, 3)]);
    assert_eq!(module.on_tick(&run, at(40)), []);
}

/// F 18698: the boss's death gives 100 points to the last hitter's team, and that team wins whatever the score.
#[test]
fn the_boss_wins_for_the_last_hitters_team() {
    let (mut run, mut module, start) = fight(Some(10));
    run.add_score(1, 49);
    let boss = Fallen::Unit(ScriptUnit {
        npc: NpcId(98_004),
        is_boss: false,
        group: "L_InfernoTemple/level".to_owned(),
        kill_point: 0,
        owner_team: None,
        point: BOSS.to_owned(),
    });
    assert_eq!(
        module.on_unit_killed(&run, &boss, Some(CharacterId(2)), start),
        [
            EventAction::Score {
                team: 2,
                by: Some(CharacterId(2)),
                points: 100
            },
            EventAction::Finish(Winner::Team(2))
        ]
    );
    // Without a member's last hit nobody wins by it: the scores decide at the end.
    assert_eq!(module.on_unit_killed(&run, &boss, None, start), []);
    assert_eq!(
        module.on_unit_killed(&run, &boss, Some(CharacterId(9)), start),
        []
    );
}

/// The team war stays underneath: a player of the other team is a point, the higher score wins.
#[test]
fn players_still_score_as_in_the_team_war() {
    let (mut run, mut module, start) = fight(None);
    assert_eq!(
        module.on_unit_killed(
            &run,
            &Fallen::Player(CharacterId(2)),
            Some(CharacterId(1)),
            start
        ),
        [EventAction::Score {
            team: 1,
            by: Some(CharacterId(1)),
            points: 1
        }]
    );
    run.add_score(1, 3);
    assert_eq!(module.decide(&run), Winner::Team(1));
    assert_eq!(
        module.side_of(&run, &player(1, 1), start),
        Some(EventSide::Team(1))
    );
}

/// F 18698 and RE E1: the respawn point moves on as a team's doors open, one after the other (the door's `ModifyTown`
/// moves the nation's town into the opened room); before its first door the team comes back at its start.
#[test]
fn a_team_comes_back_past_its_last_open_door() {
    let (run, mut module, start) = fight(None);
    let a = player(1, 1);
    let b = player(2, 2);
    assert_eq!(module.revive_point(&run, &a), None);
    kill(&mut *module, &run, "LunaskarRoom1", 4, start);
    assert_eq!(
        module.revive_point(&run, &a),
        None,
        "the room is clear, its door opens at the tick"
    );
    assert_eq!(module.on_tick(&run, start), [door(1, 1)]);
    assert_eq!(module.revive_point(&run, &a), Some(A_RESPAWN_1));
    assert_eq!(
        module.revive_point(&run, &b),
        None,
        "the other team's doors are its own"
    );
    kill(&mut *module, &run, "LunaskarRoom2", 4, start);
    module.on_tick(&run, start);
    assert_eq!(module.revive_point(&run, &a), Some(A_RESPAWN_2));
    kill(&mut *module, &run, "LunaskarRoom3", 4, start);
    module.on_tick(&run, start);
    assert_eq!(
        module.revive_point(&run, &a),
        Some(A_RESPAWN_2),
        "room 3 has no point of its own here"
    );
    let outsider = RunPlayer {
        team: None,
        ..player(3, 1)
    };
    assert_eq!(module.revive_point(&run, &outsider), None);
}

/// RE E1 with K410 (7): a door opened by its time moves the respawn point as one opened by a clear room does.
#[test]
fn a_door_opened_by_its_time_moves_the_respawn_point_too() {
    let (run, mut module, start) = fight(Some(10));
    let a = player(1, 1);
    assert_eq!(module.on_tick(&run, start + MINUTE * 9), []);
    assert_eq!(module.revive_point(&run, &a), None);
    assert_eq!(
        module.on_tick(&run, start + MINUTE * 10),
        [door(1, 1), door(2, 1)]
    );
    assert_eq!(module.revive_point(&run, &a), Some(A_RESPAWN_1));
    assert_eq!(
        module.revive_point(&run, &player(2, 2)),
        Some([-12_110, -8_468, 20_511])
    );
}

/// A team war without a temple keeps the town points and opens no door.
#[test]
fn a_war_without_a_temple_has_no_rooms() {
    let start = Instant::now();
    let plain = TeamWarConfig {
        door_interval_minutes: NonZeroU16::new(10),
        ..TeamWarConfig::default()
    };
    let mut run = EventRun::new(Arc::new(setup(plain)), start);
    // Both teams are there: a team alone wins by forfeit (PN 3.3.1), which is not what this test is about.
    run.entered(player(1, 1));
    run.entered(player(2, 2));
    run.tick(start);
    let mut module = module_of(&run, start, &mut rand::rngs::StdRng::seed_from_u64(1));
    assert_eq!(module.on_tick(&run, start + FIGHT), []);
    assert_eq!(module.revive_point(&run, &player(1, 1)), None);
}
