//! Comparing the seed with the tables (`diff.rs`): what a first run, a second run and runs over
//! operator edits write and report.
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Map;

use super::diff::{Tables, plan};
use super::export::{
    BossPoint, LevelSpawners, SlotEntry, SlotSettings, Spawner, SpawnerClass, Spawns,
};
use super::report::SeedReport;
use super::seed::{Context, Seed, seed};

const ISLE: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";

fn spawner(name: &str, class: SpawnerClass, is_time_boss: bool, npc_id: i32, reg: f32) -> Spawner {
    Spawner {
        class,
        name: name.to_owned(),
        source_reference: format!("L_IsleOfConquest_Revize:PersistentLevel.{name}"),
        position: [1.0, 2.0, 3.0],
        yaw: Some(90.0),
        slot: Some(SlotSettings {
            slot_name: name.to_owned(),
            map_label: Some("DeathValley".to_owned()),
            zone_id: 6000,
            radius: 5000.0,
            is_enabled: true,
            is_load_db: true,
            is_map_npc: true,
            hide_on_world_map: false,
            is_final_boss: false,
            is_dungeon: false,
            is_swamp_monster: false,
            is_time_boss,
        }),
        spawns: Spawns::Slots(vec![vec![SlotEntry {
            npc_id,
            count: 1,
            respawn_time_seconds: reg,
            maximum_respawn_time_seconds: reg,
            disappear_time_seconds: 10.0,
        }]]),
        points: vec![BossPoint {
            name: "bossPoint".to_owned(),
            position: [4.0, 5.0, 6.0],
            radius: 0.0,
        }],
        parameters: Map::new(),
        dropped: Vec::new(),
    }
}

fn the_seed() -> Seed {
    let level = LevelSpawners {
        level_path: ISLE.to_owned(),
        spawners: vec![
            spawner("Bloodspiller", SpawnerClass::Boss, false, 20105, 3600.0),
            spawner("TimeBoss_1", SpawnerClass::Boss, true, 21001, 9.0),
            spawner("Champion", SpawnerClass::HourWindowBoss, false, 20214, 60.0),
        ],
        unknown_classes: Vec::new(),
        rooms: Vec::new(),
    };
    let context = Context {
        zone_levels: BTreeMap::from([(ISLE.to_owned(), BTreeSet::from([6000]))]),
        known_npcs: [20105, 21001, 20214].into_iter().collect(),
        ..Context::default()
    };
    seed(&[level], &context)
}

/// The tables as a run that wrote the whole seed leaves them.
fn written(seed: &Seed) -> Tables {
    Tables {
        groups: seed.groups.clone(),
        points: seed.points.clone(),
        entries: seed.entries.clone(),
        locations: seed.locations.clone(),
        zone_groups: seed.zone_groups.clone(),
        events: seed.events.definitions.clone(),
        schedules: seed.events.schedules.clone(),
        spawns: seed.events.spawns.clone(),
        rewards: seed.events.rewards.clone(),
    }
}

fn inserted(report: &SeedReport) -> Vec<(&'static str, usize)> {
    report
        .tables
        .iter()
        .map(|t| (t.table, t.inserted))
        .collect()
}

#[test]
fn a_first_run_writes_every_row_and_a_second_run_nothing() {
    let seed = the_seed();
    assert!(seed.errors.is_empty(), "{:?}", seed.errors);
    let first = SeedReport::of(&plan(&seed, &Tables::default()));
    assert_eq!(
        inserted(&first),
        [
            ("content.spawn_group", 3),
            ("content.spawn_point", 3),
            ("content.spawn_point_entry", 3),
            ("content.spawn_point_location", 3),
            ("content.zone_spawn_group", 1),
            ("content.event_definition", 2),
            ("content.event_schedule", 2),
            ("content.event_spawn", 2),
            ("content.event_completion_reward", 0),
        ]
    );
    assert!(first.matches(), "{first}");
    let second = SeedReport::of(&plan(&seed, &written(&seed)));
    assert!(inserted(&second).iter().all(|(_, n)| *n == 0), "{second}");
    assert!(second.tables.iter().all(|t| t.same == t.seed_rows));
    // vacuum guard: every table but the rewards (this seed has no room) compared rows
    assert_eq!(second.tables.iter().filter(|t| t.seed_rows > 0).count(), 8);
    assert!(second.matches(), "{second}");
}

#[test]
fn operator_values_are_not_compared_and_copied_columns_are_reported() {
    let seed = the_seed();
    let mut tables = written(&seed);
    // operator values: the group of a point, switches and descriptions, the row status
    tables.points[0].spawn_group_code = "L_IsleOfConquest_Revize/santa".to_owned();
    tables.groups[0].description = "edited".to_owned();
    tables.groups[0].is_enabled = false;
    tables.entries[0].announce_spawn = true;
    tables.events[0].priority = 7;
    tables.schedules[0].is_enabled = false;
    tables.entries[1].provenance.basis = "observed on the official server".to_owned();
    let report = SeedReport::of(&plan(&seed, &tables));
    assert!(report.matches(), "{report}");
    // a copied column: the monster of an entry
    tables.entries[0].npc_id = 20106;
    let report = SeedReport::of(&plan(&seed, &tables));
    assert!(!report.matches());
    let entries = report.table("content.spawn_point_entry").unwrap();
    assert_eq!(
        entries.different,
        [format!(
            "{ISLE}:Bloodspiller entry 0: npc_id: table 20106, seed 20105"
        )]
    );
    assert_eq!(entries.inserted, 0);
}

#[test]
fn removed_rows_are_missing_extra_rows_kept_and_dropped_actors_listed() {
    let seed = the_seed();
    let mut tables = written(&seed);
    // the operator deleted a location and added an entry and a point of his own
    tables.locations.remove(0);
    let mut own_entry = tables.entries[0].clone();
    own_entry.entry_number = 5;
    tables.entries.push(own_entry);
    let mut own_point = tables.points[0].clone();
    own_point.slot_object_name = "OperatorBoss".to_owned();
    own_point.source_reference = None;
    tables.points.push(own_point);
    let report = SeedReport::of(&plan(&seed, &tables));
    let locations = report.table("content.spawn_point_location").unwrap();
    assert_eq!(
        locations.missing,
        [format!("{ISLE}:Bloodspiller location 0")]
    );
    assert_eq!(locations.inserted, 0);
    assert_eq!(
        report
            .table("content.spawn_point_entry")
            .unwrap()
            .kept
            .len(),
        1
    );
    assert_eq!(report.table("content.spawn_point").unwrap().kept.len(), 1);
    assert!(report.removed.is_empty());
    // a seeded actor the client no longer has
    let mut gone = tables.points[0].clone();
    gone.slot_object_name = "Vanished".to_owned();
    gone.source_reference = Some("L_IsleOfConquest_Revize:PersistentLevel.Vanished".to_owned());
    tables.points.push(gone);
    let report = SeedReport::of(&plan(&seed, &tables));
    assert_eq!(report.removed.len(), 1, "{report}");
    assert!(report.removed[0].contains("Vanished"));
    assert!(!report.matches());
}

#[test]
fn events_are_known_by_code_when_the_operator_renumbered_them() {
    let seed = the_seed();
    let mut tables = written(&seed);
    for event in &mut tables.events {
        if event.event_id == -1 {
            event.event_id = 1201;
        }
    }
    for schedule in &mut tables.schedules {
        if schedule.event_id == -1 {
            schedule.event_id = 1201;
        }
    }
    for spawn in &mut tables.spawns {
        if spawn.event_id == -1 {
            spawn.event_id = 1201;
        }
    }
    let report = SeedReport::of(&plan(&seed, &tables));
    assert!(report.matches(), "{report}");
    assert!(inserted(&report).iter().all(|(_, n)| *n == 0));
    // a schedule removed under the official number is missing, not new under −1
    tables.schedules.retain(|s| s.event_id != 1201);
    let report = SeedReport::of(&plan(&seed, &tables));
    let schedules = report.table("content.event_schedule").unwrap();
    assert_eq!((schedules.inserted, schedules.missing.len()), (0, 1));
    assert_eq!(schedules.missing, ["event 1201 schedule 1"]);
}

#[test]
fn a_new_event_whose_number_is_taken_is_blocked_with_its_rows() {
    let seed = the_seed();
    let mut tables = Tables::default();
    let mut other = seed.events.definitions[0].clone();
    other.code = "operator_event".to_owned();
    tables.events.push(other);
    let result = plan(&seed, &tables);
    let report = SeedReport::of(&result);
    assert!(!report.matches());
    assert_eq!(report.blocked.len(), 1, "{report}");
    assert!(report.blocked[0].contains("its number is taken by event operator_event"));
    assert!(result.events.new.iter().all(|e| e.event_id != -1));
    assert!(result.schedules.new.iter().all(|s| s.event_id != -1));
    assert!(result.spawns.new.iter().all(|s| s.event_id != -1));
    // the hour-window event is still written
    assert!(result.events.new.iter().any(|e| e.event_id == -4));
}

#[test]
fn rows_of_skipped_actors_are_neither_compared_nor_reported_removed() {
    let mut seed = the_seed();
    let tables = written(&seed);
    let skipped = seed.points.remove(0);
    seed.entries
        .retain(|e| e.slot_object_name != skipped.slot_object_name);
    seed.locations
        .retain(|l| l.slot_object_name != skipped.slot_object_name);
    seed.skipped
        .insert((skipped.level_path.clone(), skipped.slot_object_name.clone()));
    seed.errors.push("skipped for a test".to_owned());
    let report = SeedReport::of(&plan(&seed, &tables));
    assert!(report.removed.is_empty(), "{report}");
    assert_eq!(report.blocked, ["skipped for a test"]);
    assert!(report.table("content.spawn_point").unwrap().kept.is_empty());
}
