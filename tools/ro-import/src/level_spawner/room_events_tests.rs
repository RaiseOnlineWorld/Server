//! The calendar and room events (`room_events.rs`), their calendar schedules and the rewards of their
//! rooms (`rewards.rs`), on hand-built rooms and calendar rows.
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use super::events::RUN_MODE_ATTACH;
use super::export::LevelSpawners;
use super::rewards::{RewardOutcome, rewards};
use super::room_events::{BASE, CalendarRow, EVENTS, EventSpec, room_events};
use super::rooms::{EventRoom, GearGifts, Gift, GiftList, LevelGifts};
use super::rows::{EventReward, RowStatus};
use super::seed::Context;
use super::settings::{self, Settings};

const VALLEY: &str = "/Game/Maps/BloodValley/L_BloodValley";

static SPECS: [EventSpec; 2] = [
    EventSpec {
        event_id: -6,
        code: "blood_valley",
        name: "Blood Valley",
        module: "team_war",
        run_mode: "instance",
        room_type: Some("BloodValley"),
        level: Some(VALLEY),
        has_room: true,
        calendar_name: Some("Blood Valley"),
        duration_from_room: true,
        score_from_room: true,
        name_source: "DT_EventCalender EventName",
        ..BASE
    },
    EventSpec {
        event_id: -7,
        code: "lucky_draw",
        name: "Lucky Draw",
        module: "lucky_draw",
        run_mode: RUN_MODE_ATTACH,
        room_type: None,
        level: None,
        has_room: false,
        calendar_name: Some("Lucky Draw"),
        duration_from_room: false,
        score_from_room: false,
        name_source: "DT_EventCalender EventName",
        ..BASE
    },
];

fn gift(item_id: i32, amount: i32) -> Gift {
    Gift {
        item_id,
        amount,
        duration: 0,
        remaining_rental_time: 0,
        expiration_time: 0,
        flag: 0,
        drop_rate: None,
        rune_details: None,
        display_name: None,
    }
}

fn pool_gift(item_id: i32) -> Gift {
    Gift {
        drop_rate: Some(2000),
        rune_details: Some(json!({"Slot1": {"SlotType": "ERuinType::LOCK"}})),
        ..gift(item_id, 1)
    }
}

fn list(gifts: Vec<Gift>, placed: bool) -> GiftList {
    GiftList { gifts, placed }
}

fn room(class: &str, lists: Vec<(&str, GiftList)>) -> EventRoom {
    EventRoom {
        class: class.to_owned(),
        name: "EventRoom_2".to_owned(),
        end_time_minutes: Some(20),
        end_time_source: Some(("EventEndTime", true)),
        winning_score: 750,
        lists: lists.into_iter().map(|(k, l)| (k.to_owned(), l)).collect(),
        level_gifts: Vec::new(),
        gear_gifts: Vec::new(),
        gifts_data_placed: false,
        pool: None,
        pool_draws: None,
        dropped: Vec::new(),
    }
}

fn calendar(
    key: &str,
    name: &str,
    day: i32,
    hour: &str,
    minute: &str,
    levels: &str,
) -> CalendarRow {
    CalendarRow {
        event_key: key.to_owned(),
        event_name: name.to_owned(),
        event_day: day,
        event_hour: hour.to_owned(),
        event_minute: minute.to_owned(),
        need_level: levels.to_owned(),
    }
}

fn context(rows: Vec<CalendarRow>) -> Context {
    Context {
        zone_levels: BTreeMap::from([(VALLEY.to_owned(), BTreeSet::from([-1]))]),
        known_npcs: BTreeSet::new(),
        known_items: [385_054_000, 900_004_000, 385_055_000, 1, 2, 3, 4]
            .into_iter()
            .collect(),
        item_icons: BTreeMap::new(),
        item_kinds: BTreeMap::new(),
        calendar: rows,
        room_events: &SPECS,
    }
}

fn valley_room() -> EventRoom {
    room(
        "EventRoom_Bp_C",
        vec![
            (
                "WinGift",
                list(vec![gift(385_054_000, 2), gift(900_004_000, 100)], true),
            ),
            ("LostGift", list(vec![gift(385_055_000, 1)], true)),
            ("BeraberGift", list(vec![], true)),
        ],
    )
}

fn levels(rooms: Vec<EventRoom>) -> Vec<LevelSpawners> {
    vec![LevelSpawners {
        level_path: VALLEY.to_owned(),
        spawners: Vec::new(),
        unknown_classes: Vec::new(),
        rooms,
    }]
}

/// (number, result, gift group, difficulty, rank, item, amount).
type RewardSummary<'a> = (
    i16,
    &'a str,
    Option<i16>,
    Option<i16>,
    Option<i16>,
    i32,
    i32,
);
/// (event, number, kind, weekday mask, start minute, enabled, calendar key).
type ScheduleSummary<'a> = (
    i32,
    i16,
    &'a str,
    Option<i16>,
    Option<i16>,
    bool,
    Option<&'a str>,
);

/// The weekly hunting race (content/0544): its prizes are seeded beside every room's rows (K247 (3)).
const HUNTING_RACE: i32 = -36;

/// The rows of the rooms, without the hunting race's prizes.
fn rooms_only(rewards: &[EventReward]) -> Vec<EventReward> {
    rewards
        .iter()
        .filter(|r| r.event_id != HUNTING_RACE)
        .cloned()
        .collect()
}

fn summary(rows: &[EventReward]) -> Vec<RewardSummary<'_>> {
    rows.iter()
        .map(|r| {
            (
                r.reward_number,
                r.result.as_str(),
                r.gift_group,
                r.difficulty,
                r.minimum_rank,
                r.item_id,
                r.amount,
            )
        })
        .collect()
}

#[test]
fn an_event_takes_zone_room_values_and_calendar_levels_and_its_rows_are_disabled_schedules() {
    let context = context(vec![
        calendar("BloodValley", "Blood Valley", 3, "22", "00", "70-85"),
        calendar("BloodValley_0", "Blood Valley", 5, "22", "00", "70-85"),
        calendar("LuckyEvent", "Lucky Draw", 0, "14", "30", "1-85"),
    ]);
    let (seed, errors) = room_events(&levels(vec![valley_room()]), &context);
    assert!(errors.is_empty(), "{errors:?}");
    let [valley, lucky] = seed.definitions.as_slice() else {
        panic!("{:?}", seed.definitions)
    };
    assert_eq!(
        (
            valley.event_id,
            valley.room_type,
            valley.zone_id,
            valley.minimum_level,
            valley.maximum_level
        ),
        (-6, Some(3), Some(-1), Some(70), Some(85))
    );
    assert_eq!(
        (valley.duration_minutes, valley.winning_score),
        (Some(20), Some(750))
    );
    assert_eq!(valley.provenance.status, RowStatus::Guessed);
    assert!(valley.configuration.is_empty());
    // a server-wide event without a room
    assert_eq!(
        (
            lucky.room_type,
            lucky.zone_id,
            lucky.run_mode.as_str(),
            lucky.duration_minutes
        ),
        (None, None, "attach", None)
    );
    let schedules: Vec<ScheduleSummary<'_>> = seed
        .schedules
        .iter()
        .map(|s| {
            (
                s.event_id,
                s.schedule_number,
                s.kind.as_str(),
                s.weekday_mask,
                s.start_minute_of_day,
                s.is_enabled,
                s.calendar_event_key.as_deref(),
            )
        })
        .collect();
    // EventDay 3 → Wednesday (bit 2), 5 → Friday (bit 4); every calendar schedule is disabled
    assert_eq!(
        schedules,
        [
            (
                -6,
                1,
                "weekly",
                Some(4),
                Some(1320),
                false,
                Some("BloodValley")
            ),
            (
                -6,
                2,
                "weekly",
                Some(16),
                Some(1320),
                false,
                Some("BloodValley_0")
            ),
            // K302 (4): the first Lucky Draw is at 14:00, not at the client's 14:30
            (-7, 1, "daily", None, Some(840), false, Some("LuckyEvent")),
        ]
    );
    assert!(
        seed.schedules
            .iter()
            .all(|s| s.channel_scope == "all" && s.missed_start == "skip")
    );
    assert_eq!(
        summary(&rooms_only(&seed.rewards)),
        [
            (1, "win", None, None, None, 385_054_000, 2),
            (2, "win", None, None, None, 900_004_000, 100),
            (3, "lose", None, None, None, 385_055_000, 1),
        ]
    );
}

#[test]
fn calendar_and_room_problems_are_listed_and_skip_what_they_concern() {
    let context = context(vec![
        calendar("BloodValley", "Blood Valley", 3, "22", "00", "70-85"),
        calendar("BloodValley_0", "Blood Valley", 5, "22", "00", "60-85"),
        calendar("LuckyEvent", "Lucky Draw", 9, "14", "30", "1-85"),
        calendar("Mystery", "Mystery Event", 0, "1", "00", "1-85"),
    ]);
    let (seed, errors) = room_events(&levels(vec![]), &context);
    assert!(seed.definitions.is_empty(), "{:?}", seed.definitions);
    assert_eq!(errors.len(), 3, "{errors:?}");
    assert!(
        errors[0].contains("calendar row Mystery (Mystery Event): no event definition names it")
    );
    assert!(errors[1].contains("blood_valley") && errors[1].contains("has 0 event rooms"));
    assert!(errors[2].contains("EventDay 9 is neither 0 nor a weekday"));
    let (_, errors) = room_events(&levels(vec![valley_room()]), &context);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("NeedLevel `60-85` differs")),
        "{errors:?}"
    );
}

#[test]
fn group_rows_carry_their_difficulty_and_gear_brackets_their_scores() {
    let group = |n: i32| list(vec![gift(n, 1)], true);
    let mut inferno = room(
        "EventRoom_Bp_COM_C",
        vec![
            ("WinGift_Group1", group(1)),
            ("LostGift_Group1", group(2)),
            ("BeraberGift_Group1", group(2)),
            ("WinGift_Group2", group(3)),
        ],
    );
    inferno.level_gifts = vec![
        LevelGifts {
            difficulty: 0,
            lists: [vec![gift(1, 1)], vec![gift(2, 1)], vec![gift(2, 1)]],
        },
        LevelGifts {
            difficulty: 1,
            lists: [vec![gift(3, 1)], vec![], vec![]],
        },
        LevelGifts {
            difficulty: 2,
            lists: [vec![], vec![], vec![]],
        },
    ];
    inferno.gear_gifts = vec![GearGifts {
        minimum: Some(7001),
        maximum: None,
        lists: [vec![gift(4, 2)], vec![], vec![]],
    }];
    inferno.gifts_data_placed = true;
    let context = context(vec![]);
    let RewardOutcome { rows, errors, .. } = rewards(-9, Some((VALLEY, &inferno)), &context);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        summary(&rows),
        [
            (1, "win", Some(1), Some(0), None, 1, 1),
            (2, "lose", Some(1), Some(0), None, 2, 1),
            (3, "draw", Some(1), Some(0), None, 2, 1),
            (4, "win", Some(2), Some(1), None, 3, 1),
            (5, "win", None, None, None, 4, 2),
        ]
    );
    assert_eq!(
        (rows[4].minimum_gear_score, rows[4].maximum_gear_score),
        (Some(7001), None)
    );
    // a group list that differs from its difficulty bracket cannot be one row
    inferno.level_gifts[1].lists[0] = vec![gift(4, 1)];
    let RewardOutcome { rows, errors, .. } = rewards(-9, Some((VALLEY, &inferno)), &context);
    assert_eq!(rows.len(), 4);
    assert!(errors[0].contains("WinGift_Group2 differs from GiftsData.LevelBasedGift bracket 2"));
}

#[test]
fn ranked_rooms_give_placements_and_pools_draw_by_rate() {
    let mut deathmatch = room(
        "EventRoom_DM_C",
        vec![
            (
                "WinGift",
                list(vec![gift(1, 2), gift(1, 1), gift(2, 1)], true),
            ),
            ("LostGift", list(vec![], true)),
        ],
    );
    deathmatch.pool = Some(list(vec![pool_gift(3), pool_gift(4)], true));
    deathmatch.pool_draws = Some(3);
    let context = context(vec![]);
    let RewardOutcome { rows, errors, .. } = rewards(-10, Some((VALLEY, &deathmatch)), &context);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        summary(&rows),
        [
            (1, "any", None, None, Some(1), 1, 2),
            (2, "any", None, None, Some(2), 1, 1),
            (3, "any", None, None, Some(3), 2, 1),
            (4, "any", None, None, None, 3, 1),
            (5, "any", None, None, None, 4, 1),
        ]
    );
    assert!(
        rows[..3]
            .iter()
            .all(|r| r.maximum_rank == r.minimum_rank && r.drop_rate.is_none())
    );
    assert!(
        rows[3..]
            .iter()
            .all(|r| r.drop_rate == Some(2000) && r.rune_details.is_some())
    );
}

#[test]
fn class_default_lists_are_guessed_and_unknown_items_skipped_keeping_numbers() {
    let dungeon = room(
        "EventRoom_Dungeon_C",
        vec![
            ("WinGift", list(vec![gift(1, 1)], false)),
            ("LostGift", list(vec![gift(99, 1)], false)),
            ("BeraberGift", list(vec![gift(2, 1)], false)),
        ],
    );
    let RewardOutcome { rows, errors, .. } =
        rewards(-13, Some((VALLEY, &dungeon)), &context(vec![]));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("reward 2 (LostGift[0]): item 99 is not in content.item"));
    let numbers: Vec<i16> = rows.iter().map(|r| r.reward_number).collect();
    assert_eq!(numbers, [1, 3]);
    assert!(
        rows.iter()
            .all(|r| r.provenance.status == RowStatus::Guessed)
    );
}

static RESEARCHED: [EventSpec; 1] = [EventSpec {
    event_id: -23,
    code: "castle_defence_war",
    name: "Castle Defence War",
    module: "castle_war",
    run_mode: RUN_MODE_ATTACH,
    room_type: Some("CastleDefenseWar"),
    level: Some(VALLEY),
    name_source: "EEVTRoomType::CastleDefenseWar",
    duration_minutes: Some(60),
    preparation_minutes: Some(10),
    minimum_level: Some(80),
    once_start: Some("2026-01-03T21:30:00+03:00"),
    research_source: "https://example.invalid/page",
    ..BASE
}];

#[test]
fn a_researched_event_gets_its_fixed_values_and_a_disabled_once_start_but_no_reward() {
    let context = Context {
        room_events: &RESEARCHED,
        ..context(vec![])
    };
    let (seed, errors) = room_events(&levels(vec![]), &context);
    let [definition] = seed.definitions.as_slice() else {
        panic!("{errors:?}")
    };
    assert_eq!(
        (
            definition.room_type,
            definition.zone_id,
            definition.duration_minutes,
            definition.preparation_minutes
        ),
        (Some(1), Some(-1), Some(60), Some(10))
    );
    assert_eq!(
        (
            definition.minimum_level,
            definition.maximum_level,
            definition.winning_score
        ),
        (Some(80), None, None)
    );
    assert!(
        definition
            .provenance
            .basis
            .contains("researched (guessed): https://example.invalid/page")
    );
    let [schedule] = seed.schedules.as_slice() else {
        panic!("{:?}", seed.schedules)
    };
    // 2026-01-03 21:30 at UTC+3 = 18:30 UTC
    assert_eq!(
        (
            schedule.kind.as_str(),
            schedule.start_at_seconds,
            schedule.start_minute_of_day,
            schedule.is_enabled
        ),
        ("once", Some(1_767_465_000), None, false)
    );
    // its room gives nothing, so nothing is invented (K220 (4)); the hunting race's prizes come beside it
    assert!(errors.is_empty(), "{errors:?}");
    let rooms = rooms_only(&seed.rewards);
    assert!(rooms.is_empty(), "{rooms:?}");
    let hunting: Vec<_> = seed
        .rewards
        .iter()
        .filter(|r| r.event_id == HUNTING_RACE)
        .map(|r| (r.minimum_rank, r.item_id, r.amount, r.flag))
        .collect();
    // K304 (4): the prizes cannot be traded (ItemFlag 6, NotTrade)
    assert_eq!(
        hunting,
        [
            (Some(1), 385_054_000, 3, 6),
            (Some(2), 385_054_000, 2, 6),
            (Some(3), 385_054_000, 1, 6)
        ],
        "K247 (3)"
    );
}

#[test]
fn icon_numbers_become_the_one_item_with_that_icon_or_of_the_family_kind() {
    const RUNE: i32 = 97;
    const SCROLL: i32 = 192;
    let mut context = Context {
        item_icons: BTreeMap::from([
            (70_110_010, BTreeSet::from([508_150_102])),
            (70_110_020, BTreeSet::from([508_150_103])),
            (70_110_030, BTreeSet::from([508_150_101, 508_150_112])),
        ]),
        item_kinds: BTreeMap::from([
            (508_150_101, RUNE),
            (508_150_102, RUNE),
            (508_150_103, RUNE),
            (508_150_112, SCROLL),
        ]),
        ..context(vec![])
    };
    let named = |item_id: i32, name: &str| Gift {
        display_name: Some(name.to_owned()),
        ..gift(item_id, 1)
    };
    let dungeon = room(
        "EventRoom_Dungeon_C",
        vec![
            (
                "WinGift",
                list(vec![named(701_100_200, "Epic Rune")], false),
            ),
            (
                "LostGift",
                list(vec![named(701_100_300, "Basic Rune")], false),
            ),
            (
                "BeraberGift",
                list(vec![named(701_100_100, "Rare Rune")], false),
            ),
        ],
    );
    let run = |context: &Context| rewards(-13, Some((VALLEY, &dungeon)), context);
    let outcome = run(&context);
    assert!(outcome.errors.is_empty(), "{outcome:?}");
    assert_eq!(
        summary(&outcome.rows),
        [
            (1, "win", None, None, None, 508_150_103, 1),
            (2, "lose", None, None, None, 508_150_101, 1),
            (3, "draw", None, None, None, 508_150_102, 1),
        ]
    );
    assert!(
        outcome
            .rows
            .iter()
            .all(|r| r.provenance.status == RowStatus::Guessed)
    );
    let win = &outcome.rows[0].provenance.basis;
    assert!(win.contains("icon = number / 10 = 70110020 (content.item.icon_id), which exactly one item carries: 508150103"), "{win}");
    let lose = &outcome.rows[1].provenance.basis;
    assert!(
        lose.contains("is carried by 2 items; only 508150101 has kind 97, the kind of the items the other numbers of the family resolve to (508150102, 508150103)")
            && lose.contains("names it \"Basic Rune\""),
        "{lose}"
    );
    // two carriers of the family kind: no single item, a difference
    context.item_kinds.insert(508_150_112, RUNE);
    let outcome = run(&context);
    assert_eq!(outcome.rows.len(), 2);
    assert_eq!(outcome.errors.len(), 1, "{:?}", outcome.errors);
    assert!(
        outcome.errors[0]
            .contains("reward 2 (LostGift[0]): item 701100300 is not in content.item; not seeded")
    );
}

static VALLEY_SETTINGS: Settings = Settings {
    configuration: r#"{"loser_minimum_score": 750}"#,
    winning_score: Some(1500),
    minimum_battle_point: Some(10_000),
    duration_minutes: Some(99),
    preparation_minutes: Some(1),
    basis: "settings: a test",
    later: &[],
};

static WITH_SETTINGS: [EventSpec; 1] = [EventSpec {
    event_id: -6,
    code: "blood_valley",
    module: "team_war",
    level: Some(VALLEY),
    has_room: true,
    duration_from_room: true,
    score_from_room: true,
    settings: Some(&VALLEY_SETTINGS),
    ..BASE
}];

#[test]
fn settings_add_to_the_room_and_replace_only_its_score() {
    let mut placed = valley_room();
    placed.pool = Some(list(vec![pool_gift(3)], true));
    placed.pool_draws = Some(3);
    let context = Context {
        room_events: &WITH_SETTINGS,
        ..context(vec![])
    };
    let (seed, errors) = room_events(&levels(vec![placed]), &context);
    let [valley] = seed.definitions.as_slice() else {
        panic!("{errors:?}")
    };
    // The room gives the running time (20), so the 99 of the settings is not taken.
    assert_eq!(
        (
            valley.winning_score,
            valley.minimum_battle_point,
            valley.duration_minutes,
            valley.preparation_minutes
        ),
        (Some(1500), Some(10_000), Some(20), Some(1))
    );
    assert_eq!(
        serde_json::Value::Object(valley.configuration.clone()),
        json!({"loser_minimum_score": 750, "completion_reward_count": 3})
    );
    assert!(valley.provenance.basis.ends_with("; settings: a test"));
}

/// A database that was seeded before gets the settings from the migration, a new one from the seed:
/// both must say the same.
#[test]
fn the_migration_holds_the_settings_of_the_seed() {
    const MIGRATION: &str = include_str!("../../../../migrations/content/0321_event_settings.sql");
    let mut compared = 0;
    for spec in &EVENTS {
        let Some(settings) = spec.settings else {
            assert!(
                !MIGRATION.contains(&format!("WHERE code = '{}';", spec.code)),
                "{}",
                spec.code
            );
            continue;
        };
        compared += 1;
        let end = format!("WHERE code = '{}';", spec.code);
        let statement = MIGRATION
            .split_inclusive(";\n")
            .find(|s| s.contains(&end))
            .unwrap_or_else(|| panic!("{} is not in the migration", spec.code));
        let configuration = format!(
            "configuration = '{}'::jsonb || configuration",
            settings.configuration
        );
        assert!(statement.contains(&configuration), "{}", spec.code);
        let basis = format!(
            "row_basis = row_basis || '; {}'",
            settings.basis.replace('\'', "''")
        );
        assert!(statement.contains(&basis), "{}", spec.code);
        for (column, value) in [
            ("winning_score", settings.winning_score),
            ("minimum_battle_point", settings.minimum_battle_point),
            ("duration_minutes", settings.duration_minutes),
            ("preparation_minutes", settings.preparation_minutes),
        ] {
            match value {
                Some(value) => assert!(
                    statement.contains(&format!("THEN {value} ELSE {column} END")),
                    "{} {column}",
                    spec.code
                ),
                None => assert!(
                    !statement.contains(&format!("{column} = CASE")),
                    "{} {column}",
                    spec.code
                ),
            }
        }
    }
    assert_eq!(compared, 16);
    assert_eq!(MIGRATION.matches("UPDATE ").count(), compared);
}

/// K399 (1), content 0921: the castle war's level, an event level of zone 5000; the migration holds the seed's text, and
/// the seed runs the war in rooms.
#[test]
fn the_later_migration_holds_the_level_of_the_castle_war() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0921_castle_war_zone_5000.sql");
    let later = &settings::CASTLE_WAR_LEVEL;
    assert!(
        settings::CASTLE_DEFENCE_WAR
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
    assert!(
        MIGRATION
            .contains("WHERE code = 'castle_defence_war' AND NOT configuration ? 'level_path'")
    );
    let level: serde_json::Value = serde_json::from_str(later.configuration).unwrap();
    let spec = EVENTS
        .iter()
        .find(|spec| spec.code == "castle_defence_war")
        .unwrap();
    assert_eq!(
        (level["level_path"].as_str(), spec.level, spec.run_mode),
        (
            spec.level,
            Some("/Game/Maps/CastleDefenceWar/L_CastleDefenceWar"),
            "instance"
        ),
        "the settings name the spec's level, and the war runs in rooms"
    );
}

/// The settings a later migration brought (K390 (3): the course of the mount race, content 0911): the migration
/// holds the seed's text, so a database seeded before and a new one say the same.
#[test]
fn the_later_migration_holds_the_course_of_the_mount_race() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0911_mount_race_course.sql");
    let later = &settings::MOUNT_RACE_COURSE;
    assert!(
        settings::MOUNT_RACE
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
    assert!(MIGRATION.contains("WHERE code = 'mount_race'"));
    let course: serde_json::Value = serde_json::from_str(later.configuration).unwrap();
    assert_eq!(
        course["finish"]["half_extent_cm"],
        serde_json::json!([32, 32, 32]),
        "vacuum guard: the course is read"
    );
}

/// The riders and the gate of the mount race (K390 (3), official guide F 16917; content 0917): the migration holds
/// the seed's text.
#[test]
fn the_later_migration_holds_the_rules_of_the_mount_race() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0917_mount_race_rules.sql");
    let later = &settings::MOUNT_RACE_RULES;
    assert!(
        settings::MOUNT_RACE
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
    assert!(MIGRATION.contains("WHERE code = 'mount_race'"));
    let rules: serde_json::Value = serde_json::from_str(later.configuration).unwrap();
    assert_eq!(
        (
            rules["maximum_players"].clone(),
            rules["gate_wait_s"].clone()
        ),
        (serde_json::json!(20), serde_json::json!(30)),
        "vacuum guard: the rules are read"
    );
}

/// What a check point of the mount race gives (K390 (3), RE c1cc5c485; content 0918): the migration holds the seed's
/// text.
#[test]
fn the_later_migration_holds_the_gifts_of_the_mount_race() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0918_mount_race_gifts.sql");
    let later = &settings::MOUNT_RACE_GIFTS;
    assert!(
        settings::MOUNT_RACE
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
    assert!(MIGRATION.contains("WHERE code = 'mount_race'"));
    let gifts: serde_json::Value = serde_json::from_str(later.configuration).unwrap();
    assert_eq!(
        gifts["gift_items"].as_array().map(Vec::len),
        Some(8),
        "vacuum guard: the eight race skill items"
    );
}

/// The check points of the mount race (K390 (3), level export v11; content 0919): the migration holds the seed's
/// text.
#[test]
fn the_later_migration_holds_the_check_points_of_the_mount_race() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0919_mount_race_gift_boxes.sql");
    let later = &settings::MOUNT_RACE_GIFT_BOXES;
    assert!(
        settings::MOUNT_RACE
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
    assert!(MIGRATION.contains("WHERE code = 'mount_race'"));
    let boxes: serde_json::Value = serde_json::from_str(later.configuration).unwrap();
    assert_eq!(
        boxes["gift_boxes"].as_array().map(Vec::len),
        Some(12),
        "vacuum guard: the twelve GiftBox_C of L_MountRace"
    );
}

/// The Snowball War is the death match in snowball mode (C8 sweep; content 0923): the migration holds the seed's text.
#[test]
fn the_later_migration_holds_the_snow_war_mode() {
    const MIGRATION: &str =
        include_str!("../../../../migrations/content/0923_snowball_war_prepared_set.sql");
    let later = &settings::SNOWBALL_WAR_MODE;
    assert!(
        settings::SNOWBALL_WAR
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
    assert!(MIGRATION.contains("WHERE code = 'snowball_war'"));
    let mode: serde_json::Value = serde_json::from_str(later.configuration).unwrap();
    assert_eq!(
        mode["snow_war"],
        serde_json::json!(true),
        "vacuum guard: the mode is read"
    );
}
