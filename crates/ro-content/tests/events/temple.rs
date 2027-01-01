//! Inferno Temple's rooms in the `team_war` settings (Phase 11 events WP-B, official guide F 18698): how they are read
//! and which of them stop the boot.

use ro_content::EventProblem;
use ro_content::event::config::EventConfig;

use crate::{EVENT, build, configured, refusal};

/// Two rooms, the boss and a respawn point of each team after room 1.
const ROOMS: &str = r#"{"rooms": [{"team_a": "LunaskarRoom1", "team_b": "ProteanRoom1"},
    {"team_a": "LunaskarRoom2", "team_b": "ProteanRoom2"}],
    "room_monsters": 4, "boss_point": "BossRoom", "boss_points": 100,
    "respawn_points": [{"room": 1, "team": 1, "center_cm": [19630, -51407, 20511]},
        {"room": 1, "team": 2, "center_cm": [-12110, -8468, 20511]},
        {"room": 2, "team": 1, "center_cm": [33026, -43182, 22190]}]}"#;

fn temple(rooms: &str) -> String {
    format!(r#"{{"door_interval_minutes": 10, "parties_by_level": true, "temple": {rooms}}}"#)
}

#[test]
fn the_temple_names_its_rooms_boss_and_respawn_points() {
    let c = build(configured("team_war", &temple(ROOMS))).unwrap();
    let EventConfig::TeamWar(config) = &c.events.definition(EVENT).unwrap().config else {
        panic!("no team war")
    };
    assert!(config.parties_by_level);
    let rooms = config
        .temple
        .as_ref()
        .expect("vacuum guard: the temple is read");
    assert_eq!(
        ["LunaskarRoom1", "ProteanRoom2", "BossRoom", "Elsewhere"].map(|p| rooms.room_of(p)),
        [Some((1, 1)), Some((2, 2)), None, None]
    );
    assert_eq!(rooms.room_count(), 2);
    assert_eq!(rooms.boss_points.get(), 100);
    assert_eq!(
        rooms.respawn_of(1, 0),
        None,
        "before a clear room: the start"
    );
    assert_eq!(rooms.respawn_of(1, 1), Some([19630, -51407, 20511]));
    assert_eq!(rooms.respawn_of(1, 2), Some([33026, -43182, 22190]));
    assert_eq!(
        rooms.respawn_of(2, 2),
        Some([-12110, -8468, 20511]),
        "room 2 of team B has no point: room 1's stands"
    );
    // Without the key a team war has no temple and keeps its own matching.
    let c = build(configured("team_war", "{}")).unwrap();
    let EventConfig::TeamWar(config) = &c.events.definition(EVENT).unwrap().config else {
        panic!("no team war")
    };
    assert_eq!(
        (config.temple.is_none(), config.parties_by_level),
        (true, false)
    );
}

#[test]
fn a_temple_without_rooms_or_with_a_point_twice_refuses_boot() {
    let cases = [
        // no room
        r#"{"rooms": [], "room_monsters": 4, "boss_point": "BossRoom", "boss_points": 100, "respawn_points": []}"#,
        // the boss stands at a room's point
        r#"{"rooms": [{"team_a": "A1", "team_b": "B1"}], "room_monsters": 4, "boss_point": "A1", "boss_points": 100, "respawn_points": []}"#,
        // one point for both teams
        r#"{"rooms": [{"team_a": "A1", "team_b": "A1"}], "room_monsters": 4, "boss_point": "Boss", "boss_points": 100, "respawn_points": []}"#,
        // a room without monsters, a boss worth nothing
        r#"{"rooms": [{"team_a": "A1", "team_b": "B1"}], "room_monsters": 0, "boss_point": "Boss", "boss_points": 100, "respawn_points": []}"#,
        r#"{"rooms": [{"team_a": "A1", "team_b": "B1"}], "room_monsters": 4, "boss_point": "Boss", "boss_points": 0, "respawn_points": []}"#,
        // a respawn point of a room that does not exist, of a third team, twice
        r#"{"rooms": [{"team_a": "A1", "team_b": "B1"}], "room_monsters": 4, "boss_point": "Boss", "boss_points": 100, "respawn_points": [{"room": 2, "team": 1, "center_cm": [0, 0, 0]}]}"#,
        r#"{"rooms": [{"team_a": "A1", "team_b": "B1"}], "room_monsters": 4, "boss_point": "Boss", "boss_points": 100, "respawn_points": [{"room": 1, "team": 3, "center_cm": [0, 0, 0]}]}"#,
        r#"{"rooms": [{"team_a": "A1", "team_b": "B1"}], "room_monsters": 4, "boss_point": "Boss", "boss_points": 100, "respawn_points": [{"room": 1, "team": 1, "center_cm": [0, 0, 0]}, {"room": 1, "team": 1, "center_cm": [1, 1, 1]}]}"#,
        // an unknown key
        r#"{"rooms": [{"team_a": "A1", "team_b": "B1"}], "room_monsters": 4, "boss_point": "Boss", "boss_points": 100, "respawn_points": [], "doors": 3}"#,
    ];
    for rooms in cases {
        let (table, _, problem) = refusal(configured("team_war", &temple(rooms)));
        assert_eq!(table, "event_definition");
        assert!(
            matches!(problem, EventProblem::Configuration(_)),
            "{rooms}: {problem}"
        );
    }
}

/// Content 0967 (the seed's `INFERNO_TEMPLE_ROOMS` says the same, a test of ro-import compares the two): the settings it
/// gives Inferno Temple are accepted by the server and name the level's rooms, boss and respawn points.
#[test]
fn the_shipped_inferno_rooms_are_accepted() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0967_inferno_temple_rooms.sql");
    let start = MIGRATION
        .find("configuration = '")
        .map(|at| at + "configuration = '".len())
        .unwrap();
    let end = start + MIGRATION[start..].find("'::jsonb").unwrap();
    let c = build(configured("team_war", &MIGRATION[start..end])).unwrap();
    let EventConfig::TeamWar(config) = &c.events.definition(EVENT).unwrap().config else {
        panic!("no team war")
    };
    assert!(config.is_nation_war && config.parties_by_level);
    let rooms = config
        .temple
        .as_ref()
        .expect("vacuum guard: the temple is read");
    assert_eq!(rooms.room_count(), 3);
    assert_eq!(rooms.respawn_points.len(), 6);
    assert_eq!(
        ["LunaskarRoom1", "ProteanRoom3", "BossRoom"].map(|p| rooms.room_of(p)),
        [Some((1, 1)), Some((3, 2)), None]
    );
    assert_eq!(
        (
            rooms.boss_point.as_str(),
            rooms.boss_points.get(),
            rooms.room_monsters.get()
        ),
        ("BossRoom", 100, 4)
    );
}

/// K410 (8): `locks_market` is Inferno Temple's (content 0968); a team war without the key leaves the market open.
#[test]
fn only_a_war_that_says_so_locks_the_market() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0968_inferno_market_lock.sql");
    let start = MIGRATION
        .find("configuration = '")
        .map(|at| at + "configuration = '".len())
        .unwrap();
    let end = start + MIGRATION[start..].find("'::jsonb").unwrap();
    let locks = |configuration: &str| {
        let c = build(configured("team_war", configuration)).unwrap();
        let EventConfig::TeamWar(config) = &c.events.definition(EVENT).unwrap().config else {
            panic!("no team war")
        };
        config.locks_market
    };
    assert!(locks(&MIGRATION[start..end]));
    assert!(!locks("{}"));
}

/// RE E3: `forms_room_parties` is Crystal Fortress War's (content 1031); a team war without the key leaves the parties
/// to the players.
#[test]
fn only_a_war_that_says_so_forms_the_room_parties() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/1031_crystal_fortress_room_parties.sql");
    let start = MIGRATION
        .find("configuration = '")
        .map(|at| at + "configuration = '".len())
        .unwrap();
    let end = start + MIGRATION[start..].find("'::jsonb").unwrap();
    let forms = |configuration: &str| {
        let c = build(configured("team_war", configuration)).unwrap();
        let EventConfig::TeamWar(config) = &c.events.definition(EVENT).unwrap().config else {
            panic!("no team war")
        };
        config.forms_room_parties
    };
    assert!(forms(&MIGRATION[start..end]));
    assert!(!forms("{}"));
}
