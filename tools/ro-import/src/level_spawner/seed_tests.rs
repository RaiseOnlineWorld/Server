//! The translation of spawner actors into rows (`seed.rs`, `events.rs`; `spawn_point.md` section 7).
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Map;

use super::export::{
    BossPoint, LevelSpawners, SlotEntry, SlotSettings, Spawner, SpawnerClass, Spawns,
};
use super::rows::RowStatus;
use super::seed::{Context, seed};

const ISLE: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";
const DORION: &str = "/Game/Maps/Dorion/L_Dorion";

fn settings(is_load_db: bool, is_time_boss: bool) -> SlotSettings {
    SlotSettings {
        slot_name: "slot".to_owned(),
        map_label: Some("Map".to_owned()),
        zone_id: 7000,
        radius: 200.0,
        is_enabled: true,
        is_load_db,
        is_map_npc: true,
        hide_on_world_map: false,
        is_final_boss: false,
        is_dungeon: false,
        is_swamp_monster: false,
        is_time_boss,
    }
}

fn member(npc_id: i32, reg: f32, max: f32) -> SlotEntry {
    SlotEntry {
        npc_id,
        count: 1,
        respawn_time_seconds: reg,
        maximum_respawn_time_seconds: max,
        disappear_time_seconds: 60.0,
    }
}

fn spawner(level: &str, class: SpawnerClass, name: &str, lists: Vec<Vec<SlotEntry>>) -> Spawner {
    let level_name = level.rsplit('/').next().unwrap();
    Spawner {
        class,
        name: name.to_owned(),
        source_reference: format!("{level_name}:PersistentLevel.{name}"),
        position: [1.0, 2.0, 3.0],
        yaw: None,
        slot: Some(settings(true, false)),
        spawns: Spawns::Slots(lists),
        points: Vec::new(),
        parameters: Map::new(),
        dropped: Vec::new(),
    }
}

fn time_boss(name: &str, reg: f32, max: f32) -> Spawner {
    let mut s = spawner(
        ISLE,
        SpawnerClass::Boss,
        name,
        vec![vec![member(21001, reg, max)]],
    );
    s.slot = Some(settings(true, true));
    s.points = vec![BossPoint {
        name: "p".to_owned(),
        position: [0.0, 0.0, 0.0],
        radius: 0.0,
    }];
    s
}

fn context(npcs: &[i32]) -> Context {
    Context {
        zone_levels: BTreeMap::from([
            (DORION.to_owned(), BTreeSet::from([7000])),
            (ISLE.to_owned(), BTreeSet::from([6000])),
        ]),
        known_npcs: npcs.iter().copied().collect(),
        ..Context::default()
    }
}

fn level(path: &str, spawners: Vec<Spawner>) -> LevelSpawners {
    LevelSpawners {
        level_path: path.to_owned(),
        spawners,
        unknown_classes: Vec::new(),
        rooms: Vec::new(),
    }
}

/// The New Year monsters of Dorion stand there only with their event; a slot they share with another monster
/// and the same monsters in another level stay in the group of the level.
#[test]
fn the_monsters_of_a_season_go_to_the_group_of_its_event() {
    let field = |level, name, npcs: &[i32]| {
        let list = npcs.iter().map(|npc| member(*npc, 60.0, 0.0)).collect();
        spawner(level, SpawnerClass::FieldSlot, name, vec![list])
    };
    let seed = seed(
        &[
            level(
                DORION,
                vec![
                    field(DORION, "Snowman", &[62002]),
                    field(DORION, "Chestmunch", &[62006]),
                    field(DORION, "Mixed", &[62002, 52021]),
                ],
            ),
            level(ISLE, vec![field(ISLE, "Snowman", &[62002])]),
        ],
        &context(&[52021, 62002, 62006]),
    );
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    let groups: Vec<&str> = seed
        .points
        .iter()
        .map(|p| p.spawn_group_code.as_str())
        .collect();
    assert_eq!(
        groups,
        [
            "L_Dorion/christmas",
            "L_Dorion/christmas",
            "L_Dorion/level",
            "L_IsleOfConquest_Revize/level",
        ]
    );
    // The migration of the event owns the group, and no zone has it by itself.
    assert!(
        seed.groups
            .iter()
            .all(|g| g.spawn_group_code != "L_Dorion/christmas")
    );
    assert!(
        seed.zone_groups
            .iter()
            .all(|z| z.spawn_group_code != "L_Dorion/christmas")
    );
}

/// K331: Narungard's boss point waits for the 23:00 event in the event's group, with Ayaz Ata 62018 in place of the
/// level's Santa Claus 62005 (`guessed`); the times stay the level's.
#[test]
fn narungards_santa_waits_for_its_event_as_ayaz_ata() {
    const NARUNGARD: &str = "/Game/Maps/Narungard/L_Narungard";
    let boss = spawner(
        NARUNGARD,
        SpawnerClass::Boss,
        "BossBloodspiller_0",
        vec![vec![member(62005, 28_800.0, 28_900.0)]],
    );
    let mut context = context(&[62005, 62018]);
    context
        .zone_levels
        .insert(NARUNGARD.to_owned(), BTreeSet::from([5000]));
    let seed = seed(&[level(NARUNGARD, vec![boss])], &context);
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    let groups: Vec<&str> = seed
        .points
        .iter()
        .map(|p| p.spawn_group_code.as_str())
        .collect();
    assert_eq!(groups, ["L_Narungard/santa"]);
    let entries: Vec<(i32, Option<f32>, RowStatus)> = seed
        .entries
        .iter()
        .map(|e| (e.npc_id, e.respawn_time_seconds, e.provenance.status))
        .collect();
    assert_eq!(entries, [(62018, Some(28_800.0), RowStatus::Guessed)]);
    assert!(
        seed.groups
            .iter()
            .all(|g| g.spawn_group_code != "L_Narungard/santa")
    );
}

/// F20957: the boss of Titan's Arena appears 5 to 7 minutes after the map opens, so its point stands in the group the
/// fight brings (content 0985), with the level's times; the crystals stay in the level's group.
#[test]
fn the_titans_arena_boss_waits_for_its_fight() {
    const ARENA: &str = "/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5";
    let boss = spawner(
        ARENA,
        SpawnerClass::Boss,
        "BossRazorclaw_0",
        vec![vec![member(21005, 129_600.0, 172_800.0)]],
    );
    let crystal = spawner(
        ARENA,
        SpawnerClass::FieldSlot,
        "Field_0",
        vec![vec![member(52021, 60.0, 0.0)]],
    );
    let mut context = context(&[21005, 52021]);
    context
        .zone_levels
        .insert(ARENA.to_owned(), BTreeSet::from([2500]));
    let seed = seed(&[level(ARENA, vec![boss, crystal])], &context);
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    let groups: Vec<(&str, &str)> = seed
        .points
        .iter()
        .map(|p| (p.slot_object_name.as_str(), p.spawn_group_code.as_str()))
        .collect();
    assert_eq!(
        groups,
        [
            ("BossRazorclaw_0", "L_ClanBoss_5v5/titan_boss"),
            ("Field_0", "L_ClanBoss_5v5/level"),
        ]
    );
    let entries: Vec<(i32, Option<f32>)> = seed
        .entries
        .iter()
        .filter(|e| e.npc_id == 21005)
        .map(|e| (e.npc_id, e.respawn_time_seconds))
        .collect();
    assert_eq!(entries, [(21005, Some(129_600.0))]);
    assert!(
        seed.groups
            .iter()
            .all(|g| g.spawn_group_code != "L_ClanBoss_5v5/titan_boss")
    );
    assert!(
        seed.zone_groups
            .iter()
            .all(|z| z.spawn_group_code != "L_ClanBoss_5v5/titan_boss")
    );
}

#[test]
fn every_level_gets_one_group_attached_to_its_zones() {
    let seed = seed(
        &[level(
            DORION,
            vec![spawner(
                DORION,
                SpawnerClass::FieldSlot,
                "Azurak",
                vec![vec![member(52021, 20.0, 0.0)]],
            )],
        )],
        &context(&[52021]),
    );
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    let codes: Vec<&str> = seed
        .groups
        .iter()
        .map(|g| g.spawn_group_code.as_str())
        .collect();
    assert_eq!(codes, ["L_Dorion/level"]);
    let zone_groups: Vec<(i32, &str)> = seed
        .zone_groups
        .iter()
        .map(|z| (z.zone_id, z.spawn_group_code.as_str()))
        .collect();
    assert_eq!(zone_groups, [(7000, "L_Dorion/level")]);
    let point = &seed.points[0];
    assert_eq!(
        (
            point.spawn_group_code.as_str(),
            point.source_reference.as_deref()
        ),
        ("L_Dorion/level", Some("L_Dorion:PersistentLevel.Azurak"))
    );
    let entry = &seed.entries[0];
    assert_eq!(
        (
            entry.npc_id,
            entry.respawn_time_seconds,
            entry.maximum_respawn_time_seconds,
            entry.disappear_time_seconds
        ),
        (52021, Some(20.0), Some(0.0), Some(60.0))
    );
    // IsLoadDB true: the official server may replace monster, count and times
    assert_eq!(entry.provenance.status, RowStatus::Guessed);
    assert!(seed.events.definitions.is_empty());
}

#[test]
fn dungeon_slots_take_the_index_and_wave_spawners_the_list_as_difficulty() {
    let mut dungeon = spawner(
        DORION,
        SpawnerClass::Dungeon,
        "Slot",
        vec![vec![
            member(1, 0.0, 0.0),
            member(2, 0.0, 0.0),
            member(3, 0.0, 0.0),
        ]],
    );
    dungeon.slot = Some(settings(false, false));
    let wave = spawner(
        DORION,
        SpawnerClass::Wave,
        "Wave",
        vec![
            vec![member(1, 0.0, 0.0)],
            vec![],
            vec![member(2, 0.0, 0.0), member(3, 0.0, 0.0)],
        ],
    );
    let seed = seed(&[level(DORION, vec![dungeon, wave])], &context(&[1, 2, 3]));
    let rows: Vec<(&str, i16, Option<i16>, RowStatus)> = seed
        .entries
        .iter()
        .map(|e| {
            (
                e.slot_object_name.as_str(),
                e.entry_number,
                e.difficulty,
                e.provenance.status,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Slot", 0, Some(0), RowStatus::Verified),
            ("Slot", 1, Some(1), RowStatus::Verified),
            ("Slot", 2, Some(2), RowStatus::Verified),
            ("Wave", 0, Some(0), RowStatus::Guessed),
            ("Wave", 1, Some(2), RowStatus::Guessed),
            ("Wave", 2, Some(2), RowStatus::Guessed),
        ]
    );
}

/// (schedule number, start minute, random delay, missed start, grace).
type ScheduleTimes<'a> = (i16, Option<i16>, Option<i32>, &'a str, Option<i32>);

#[test]
fn time_bosses_become_a_daily_event_with_one_schedule_per_spawner() {
    let seed = seed(
        &[level(
            ISLE,
            vec![
                time_boss("TimeBoss_0", 17.0, 12.0),
                time_boss("TimeBoss_1", 9.0, 10.0),
                time_boss("TimeBoss_11", 23.0, 23.0),
            ],
        )],
        &context(&[21001]),
    );
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    let mut codes: Vec<&str> = seed
        .groups
        .iter()
        .map(|g| g.spawn_group_code.as_str())
        .collect();
    codes.sort_unstable();
    assert_eq!(
        codes,
        [
            "L_IsleOfConquest_Revize/time_boss_09",
            "L_IsleOfConquest_Revize/time_boss_17",
            "L_IsleOfConquest_Revize/time_boss_23",
        ]
    );
    // time-boss groups are switched on by their event, never by a zone
    assert!(seed.zone_groups.is_empty());
    let [event] = seed.events.definitions.as_slice() else {
        panic!("{:?}", seed.events)
    };
    assert_eq!(
        (
            event.event_id,
            event.code.as_str(),
            event.module.as_str(),
            event.zone_id
        ),
        (-1, "thunderbreath_time_boss_isle", "boss_time", Some(6000))
    );
    assert_eq!(event.provenance.status, RowStatus::Guessed);
    let schedules: Vec<ScheduleTimes<'_>> = seed
        .events
        .schedules
        .iter()
        .map(|s| {
            (
                s.schedule_number,
                s.start_minute_of_day,
                s.random_delay_maximum_minutes,
                s.missed_start.as_str(),
                s.missed_grace_minutes,
            )
        })
        .collect();
    // The level's 09:00 delay 10 and 17:00 delay 12 stay as rows; K411 (21): only 23:00 runs, at any minute of that
    // hour (official guide F 16931), whatever the level's delay (here at once, RegTime = MaxRegTime).
    assert_eq!(
        schedules,
        [
            (1, Some(540), Some(10), "run_if_within", Some(59)),
            (2, Some(1020), Some(12), "run_if_within", Some(59)),
            (3, Some(1380), Some(60), "run_if_within", Some(59)),
        ]
    );
    assert!(
        seed.events
            .schedules
            .iter()
            .all(|s| s.kind == "daily" && s.channel_scope == "main")
    );
    let enabled: Vec<(i16, RowStatus)> = seed
        .events
        .schedules
        .iter()
        .filter(|s| s.is_enabled)
        .map(|s| (s.schedule_number, s.provenance.status))
        .collect();
    assert_eq!(enabled, [(3, RowStatus::Verified)]);
    assert_eq!(seed.events.spawns.len(), 3);
    // the entries keep monster and count, the times moved to the schedule
    assert!(seed.entries.iter().all(|e| e.respawn_time_seconds.is_none()
        && e.maximum_respawn_time_seconds.is_none()
        && e.disappear_time_seconds.is_none()));
    assert_eq!(seed.locations.len(), 3);
}

#[test]
fn hour_window_bosses_share_one_disabled_window_event() {
    let window = |level_path: &str| {
        spawner(
            level_path,
            SpawnerClass::HourWindowBoss,
            "Champion",
            vec![vec![member(20214, 10.0, 20.0)]],
        )
    };
    let seed = seed(
        &[
            level(DORION, vec![window(DORION)]),
            level(ISLE, vec![window(ISLE)]),
        ],
        &context(&[20214]),
    );
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    let [event] = seed.events.definitions.as_slice() else {
        panic!("{:?}", seed.events)
    };
    assert_eq!(
        (event.event_id, event.code.as_str(), event.zone_id),
        (-4, "boss_hour_window", None)
    );
    let [schedule] = seed.events.schedules.as_slice() else {
        panic!()
    };
    assert_eq!(
        (schedule.kind.as_str(), schedule.is_enabled),
        ("window", false)
    );
    assert_eq!(
        (
            schedule.start_minute_of_day,
            schedule.end_minute_of_day,
            schedule.interval_minutes
        ),
        (None, None, None)
    );
    let links: Vec<&str> = seed
        .events
        .spawns
        .iter()
        .map(|s| s.spawn_group_code.as_str())
        .collect();
    assert_eq!(
        links,
        [
            "L_Dorion/hour_window",
            "L_IsleOfConquest_Revize/hour_window"
        ]
    );
    assert!(seed.zone_groups.is_empty());
}

#[test]
fn seed_errors_skip_the_actor_or_level_and_are_listed() {
    let unknown_npc = spawner(
        DORION,
        SpawnerClass::FieldSlot,
        "Ghost",
        vec![vec![member(99, 1.0, 1.0)]],
    );
    let fine = spawner(
        DORION,
        SpawnerClass::FieldSlot,
        "Azurak",
        vec![vec![member(52021, 1.0, 1.0)]],
    );
    let mut no_zone = level(
        "/Game/Maps/Nowhere/L_Nowhere",
        vec![spawner(
            "/Game/Maps/Nowhere/L_Nowhere",
            SpawnerClass::FieldSlot,
            "Lost",
            vec![vec![member(52021, 1.0, 1.0)]],
        )],
    );
    no_zone
        .unknown_classes
        .push(("Odd".to_owned(), "OddSpawner_C".to_owned()));
    let seed = seed(
        &[level(DORION, vec![unknown_npc, fine]), no_zone],
        &context(&[52021]),
    );
    let names: Vec<&str> = seed
        .points
        .iter()
        .map(|p| p.slot_object_name.as_str())
        .collect();
    assert_eq!(names, ["Azurak"]);
    assert_eq!(seed.errors.len(), 3, "{:?}", seed.errors);
    assert!(seed.errors[0].contains("NPC 99 is neither in content.npc_template"));
    assert!(seed.errors[1].contains("unknown spawner class OddSpawner_C"));
    assert!(seed.errors[2].contains("no row in content.zone_map"));
    assert!(
        seed.skipped
            .contains(&(DORION.to_owned(), "Ghost".to_owned()))
    );
    assert!(
        seed.skipped
            .contains(&("/Game/Maps/Nowhere/L_Nowhere".to_owned(), "Lost".to_owned()))
    );
}

#[test]
fn a_time_boss_outside_the_known_levels_or_hours_is_a_seed_error() {
    let mut elsewhere = time_boss("TimeBoss", 9.0, 9.0);
    elsewhere.source_reference = "L_Dorion:PersistentLevel.TimeBoss".to_owned();
    let seed = seed(
        &[
            level(DORION, vec![elsewhere]),
            level(
                ISLE,
                vec![
                    time_boss("TimeBoss_x", 24.0, 24.0),
                    time_boss("TimeBoss_y", 9.0, 9.5),
                ],
            ),
        ],
        &context(&[21001]),
    );
    assert_eq!(seed.errors.len(), 3, "{:?}", seed.errors);
    assert!(seed.errors[0].contains("no provisional event number"));
    assert!(seed.errors[1].contains("RegTime 24 is no hour of the day"));
    assert!(seed.errors[2].contains("MaxRegTime 9.5 is no whole number"));
    assert!(seed.points.is_empty() && seed.events.definitions.is_empty());
}

/// K410 (9): the Crystals of Order and Chaos of Crystal Fortress War come back after 10 minutes (the official guide
/// F 12820, 2026 text), not after the level's 5; the Crystal of Balance keeps the level's 2 minutes, and the same actor
/// names in another level keep their times.
#[test]
fn the_order_and_chaos_crystals_return_after_ten_minutes() {
    const FORTRESS: &str = "/Game/Maps/CrystalFortress/L_CrystalFortress";
    let actor = |level: &str, name: &str, npc_id: i32, respawn: f32| {
        let mut placed = spawner(level, SpawnerClass::EventRoomActor, name, Vec::new());
        placed.slot = None;
        placed.spawns = Spawns::EventRoomActor {
            npc_id,
            respawn_time_seconds: respawn,
            disappear_time_seconds: 5.0,
        };
        placed
    };
    let fortress = level(
        FORTRESS,
        vec![
            actor(FORTRESS, "EvennRoomActorSpawner_2", 4311, 120.0),
            actor(FORTRESS, "TeamAactorSpawn", 4312, 300.0),
            actor(FORTRESS, "TeamBActorSpawn", 4313, 300.0),
        ],
    );
    let elsewhere = level(DORION, vec![actor(DORION, "TeamAactorSpawn", 4312, 300.0)]);
    let mut context = context(&[4311, 4312, 4313]);
    context
        .zone_levels
        .insert(FORTRESS.to_owned(), BTreeSet::from([10_000]));
    let seed = seed(&[fortress, elsewhere], &context);
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    /// Level, point, respawn seconds, longest respawn seconds, status.
    type Line<'a> = (&'a str, &'a str, Option<f32>, Option<f32>, RowStatus);
    let mut times: Vec<Line<'_>> = seed
        .entries
        .iter()
        .map(|row| {
            (
                row.level_path.as_str(),
                row.slot_object_name.as_str(),
                row.respawn_time_seconds,
                row.maximum_respawn_time_seconds,
                row.provenance.status,
            )
        })
        .collect();
    times.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    assert_eq!(
        times,
        [
            (
                FORTRESS,
                "EvennRoomActorSpawner_2",
                Some(120.0),
                None,
                RowStatus::Verified
            ),
            (
                FORTRESS,
                "TeamAactorSpawn",
                Some(600.0),
                None,
                RowStatus::Guessed
            ),
            (
                FORTRESS,
                "TeamBActorSpawn",
                Some(600.0),
                None,
                RowStatus::Guessed
            ),
            (
                DORION,
                "TeamAactorSpawn",
                Some(300.0),
                None,
                RowStatus::Verified
            ),
        ]
    );
    let corrected = seed
        .entries
        .iter()
        .find(|row| row.level_path == FORTRESS && row.slot_object_name == "TeamBActorSpawn")
        .unwrap();
    assert!(corrected.provenance.basis.contains("F 12820"));
    assert!(corrected.provenance.basis.contains("K410 (9)"));
}

/// Content 0961 holds the seed's returns of the Crystal Fortress crystals (K410 (9)).
#[test]
fn the_crystal_return_migration_holds_the_seed_values() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0961_crystal_fortress_crystal_return.sql");
    let mut compared = 0;
    for official in &super::seed::ROOM_ACTOR_RETURNS {
        assert!(MIGRATION.contains(&format!("WHERE level_path = '{}'", official.level_path)));
        assert!(MIGRATION.contains(&format!("'{}'", official.actor)));
        assert!(MIGRATION.contains(&format!(
            "respawn_time_seconds = {},",
            official.respawn_seconds
        )));
        assert!(MIGRATION.contains(&format!(
            "row_basis = row_basis || '; return: {}'",
            official.why.replace('\'', "''")
        )));
        compared += 1;
    }
    assert_eq!(compared, 2, "vacuum guard: both crystals are compared");
}

/// K423 (4) (user 2027-01-01): the monuments and portals stand persistently (K415 (10)) only in the levels of the
/// Death Valley zone. Arden Valley's monument and a portal of another zone are seeded off, the reason in their basis;
/// a field slot beside them keeps its switch.
#[test]
fn monuments_and_portals_stand_only_in_the_death_valley_zone() {
    const ARDEN: &str = "/Game/Maps/ArdenValley/L_ArdenValley";
    let placed = |level: &str, class, name: &str| {
        let mut s = spawner(
            level,
            class,
            name,
            vec![vec![member(65001, 7200.0, 7200.0)]],
        );
        s.points = vec![BossPoint {
            name: "p".to_owned(),
            position: [0.0, 0.0, 0.0],
            radius: 0.0,
        }];
        s
    };
    let valley = level(
        ISLE,
        vec![
            placed(ISLE, SpawnerClass::Monument, "monomentSpawnernat7_0"),
            placed(ISLE, SpawnerClass::Portal, "PortalTimeSpawner_C_0"),
        ],
    );
    let arden = level(
        ARDEN,
        vec![
            placed(ARDEN, SpawnerClass::Monument, "monomentSpawnernat7_0"),
            placed(ARDEN, SpawnerClass::Portal, "PortalTimeSpawner_C_0"),
            spawner(
                ARDEN,
                SpawnerClass::FieldSlot,
                "Field",
                vec![vec![member(65001, 60.0, 60.0)]],
            ),
        ],
    );
    let mut context = context(&[65001]);
    context
        .zone_levels
        .insert(ARDEN.to_owned(), BTreeSet::from([3500]));
    let seed = seed(&[valley, arden], &context);
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    let mut points: Vec<(&str, &str, bool)> = seed
        .points
        .iter()
        .map(|p| {
            (
                p.level_path.as_str(),
                p.slot_object_name.as_str(),
                p.is_enabled,
            )
        })
        .collect();
    points.sort_unstable();
    assert_eq!(
        points,
        [
            (ARDEN, "Field", true),
            (ARDEN, "PortalTimeSpawner_C_0", false),
            (ARDEN, "monomentSpawnernat7_0", false),
            (ISLE, "PortalTimeSpawner_C_0", true),
            (ISLE, "monomentSpawnernat7_0", true),
        ]
    );
    let off: Vec<&str> = seed
        .points
        .iter()
        .filter(|p| !p.is_enabled)
        .map(|p| p.provenance.basis.as_str())
        .collect();
    assert_eq!(off.len(), 2, "vacuum guard");
    for basis in off {
        assert!(basis.ends_with(super::seed::MONUMENT_OFF), "{basis}");
    }
}

/// Content 1047 switches off on a database seeded before the points the seed writes off (K423 (4)), with the same
/// reason.
#[test]
fn the_monument_migration_holds_the_seed_rule() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/1047_monuments_only_in_death_valley.sql");
    assert!(MIGRATION.contains(&format!(
        "row_basis = row_basis || '{}'",
        super::seed::MONUMENT_OFF.replace('\'', "''")
    )));
    assert!(MIGRATION.contains("spawner_class IN ('monomentSpawner_C', 'PortalTimeSpawner_C')"));
    assert!(MIGRATION.contains(&format!(
        "m.zone_id = {}",
        super::seed::PERSISTENT_MONUMENT_ZONE
    )));
    assert!(MIGRATION.contains("SET is_enabled = false,"));
}
