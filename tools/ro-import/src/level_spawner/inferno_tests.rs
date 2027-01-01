//! Inferno Temple (Phase 11 events WP-B, `docs/research/guide/events-2026-12-29.md` sections 5 and 9.2): its calendar
//! schedules switched on (K409 (4)) and the settings of its rooms, in the seed and in the migrations that bring the
//! same to a database seeded before.
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use super::room_events::{BASE, CalendarRow, EVENTS, EventSpec, room_events};
use super::seed::Context;

const SCHEDULES_ON: &str =
    include_str!("../../../../migrations/content/0966_inferno_schedules_on.sql");

/// The calendar's Inferno Temple, as the real list switches it on, without its room (the room is not what is tested).
static INFERNO: [EventSpec; 1] = [EventSpec {
    event_id: -9,
    code: "inferno_temple",
    name: "Inferno Temple",
    module: "team_war",
    calendar_name: Some("Inferno Temple"),
    schedules_on: Some("K409 (4)"),
    name_source: "DT_EventCalender EventName",
    ..BASE
}];

fn calendar(key: &str, hour: &str, minute: &str) -> CalendarRow {
    CalendarRow {
        event_key: key.to_owned(),
        event_name: "Inferno Temple".to_owned(),
        event_day: 0,
        event_hour: hour.to_owned(),
        event_minute: minute.to_owned(),
        need_level: "79-85".to_owned(),
    }
}

/// K409 (4): Inferno Temple's calendar schedules (08:00 and 20:30 every day) are seeded on, and content 0966 switches
/// on the same rows of a database seeded before.
#[test]
fn the_inferno_schedules_are_switched_on() {
    let real = EVENTS
        .iter()
        .find(|spec| spec.code == "inferno_temple")
        .unwrap();
    assert_eq!(real.schedules_on, Some("K409 (4)"));
    assert_eq!(real.event_id, INFERNO[0].event_id);
    let context = Context {
        calendar: vec![
            calendar("InfernoTemple", "08", "00"),
            calendar("InfernoTemple_0", "20", "30"),
        ],
        room_events: &INFERNO,
        ..Context::default()
    };
    let (seed, errors) = room_events(&[], &context);
    assert!(errors.is_empty(), "{errors:?}");
    let schedules: Vec<(Option<i16>, bool, bool)> = seed
        .schedules
        .iter()
        .map(|s| {
            (
                s.start_minute_of_day,
                s.is_enabled,
                s.provenance.basis.contains("on (K409 (4))"),
            )
        })
        .collect();
    assert_eq!(
        schedules,
        [(Some(480), true, true), (Some(1230), true, true)]
    );
    assert!(SCHEDULES_ON.contains(
        "row_basis = replace(row_basis, 'seeded disabled (decision 6)', 'on (K409 (4))')"
    ));
    assert!(SCHEDULES_ON.contains("WHERE event_id = -9 AND calendar_event_key IS NOT NULL;"));
    assert!(SCHEDULES_ON.contains("SET is_enabled = true,"));
}

/// Content 0967 holds the seed's rooms of Inferno Temple: the same settings and basis reach a database seeded before,
/// once (a temple the operator set is kept).
#[test]
fn the_rooms_migration_holds_the_seed_text() {
    use super::settings;
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0967_inferno_temple_rooms.sql");
    let later = &settings::INFERNO_TEMPLE_ROOMS;
    assert!(
        settings::INFERNO_TEMPLE
            .later
            .iter()
            .any(|l| std::ptr::eq(*l, later))
    );
    assert!(MIGRATION.contains(&format!(
        "configuration = '{}'::jsonb || configuration",
        later.configuration
    )));
    assert!(MIGRATION.contains(&format!(
        "row_basis = row_basis || '; {}'",
        later.basis.replace('\'', "''")
    )));
    assert!(MIGRATION.contains("WHERE code = 'inferno_temple' AND NOT configuration ? 'temple';"));
    assert_eq!(MIGRATION.matches("UPDATE ").count(), 1);
    let rooms: serde_json::Value = serde_json::from_str(later.configuration).unwrap();
    assert_eq!(rooms["is_nation_war"], serde_json::json!(true));
    assert_eq!(rooms["parties_by_level"], serde_json::json!(true));
    assert_eq!(rooms["temple"]["rooms"].as_array().map(Vec::len), Some(3));
    assert_eq!(
        rooms["temple"]["respawn_points"].as_array().map(Vec::len),
        Some(6)
    );
}

/// K410 (8): Inferno Temple's registrants may not use the market (F 18698), no other event's; content 0968 holds the
/// seed's text and is the only event it touches.
#[test]
fn only_inferno_locks_the_market() {
    use super::settings;
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0968_inferno_market_lock.sql");
    let later = &settings::INFERNO_TEMPLE_MARKET_LOCK;
    assert_eq!(later.configuration, r#"{"locks_market": true}"#);
    assert!(
        settings::INFERNO_TEMPLE
            .later
            .iter()
            .any(|l| std::ptr::eq(*l, later))
    );
    let mut locking: Vec<&str> = EVENTS
        .iter()
        .filter(|spec| {
            spec.settings.is_some_and(|s| {
                s.configuration.contains("locks_market")
                    || s.later
                        .iter()
                        .any(|l| l.configuration.contains("locks_market"))
            })
        })
        .map(|spec| spec.code)
        .collect();
    locking.dedup();
    assert_eq!(locking, ["inferno_temple"]);
    assert!(MIGRATION.contains(&format!(
        "configuration = '{}'::jsonb || configuration",
        later.configuration
    )));
    assert!(MIGRATION.contains(&format!(
        "row_basis = row_basis || '; {}'",
        later.basis.replace('\'', "''")
    )));
    assert!(
        MIGRATION.contains("WHERE code = 'inferno_temple' AND NOT configuration ? 'locks_market';")
    );
    assert_eq!(MIGRATION.matches("UPDATE ").count(), 1);
}
