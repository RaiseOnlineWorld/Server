//! The event and dungeon tables on content built in memory (Phase 7 Task 3): which rows stop the boot,
//! how a schedule, a setting and a reward are read, and the texts of the dungeon window.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "events/bingo.rs"]
mod bingo;
#[path = "events/sign_in.rs"]
mod sign_in;
#[path = "events/temple.rs"]
mod temple;

use std::num::NonZeroU8;

use ro_content::event::bonus::{BONUS_PERCENT_MAXIMUM, BonusConfig, BonusKind};
use ro_content::event::config::{DungeonEntryRule, EventConfig};
use ro_content::event::definition::{EventDefinitionRow, EventModuleKind, PlainSetting, RunMode};
use ro_content::event::dungeon::{
    DungeonDifficultyRow, DungeonFeatureRow, DungeonMonster, DungeonRow, DungeonRows,
};
use ro_content::event::reward::{
    CERTAIN_BASIS_POINTS, CalendarList, CalendarRewardRow, MatchResult, ResultKey, RewardRow,
};
use ro_content::event::schedule::{
    ChannelScope, EventScheduleRow, HourWindow, MissedStart, ScheduleKind,
};
use ro_content::event::{EventRows, EventSpawnRow, EventStageRow, SpawnAction, StageAdvance};
use ro_content::test_support::ContentBuilder;
use ro_content::{
    Content, ContentError, EventProblem, EventSettingKey, Item, LevelSelection, Placement,
    Rotation, SpawnPointId, ValueStatus, ZoneLevel,
};
use ro_protocol::enums::{EDungeonType, EevtRoomType};
use ro_util::{ClientBuild, EventId, ItemId, NpcId, ZoneId};

const EVENT: EventId = EventId(-6);
const OTHER: EventId = EventId(-7);
const CHEST: ItemId = ItemId(385_054_000);
const TOKEN: ItemId = ItemId(385_065_000);
const CAVE: ZoneId = ZoneId(9000);
const ARENA: ZoneId = ZoneId(18_000);
const ARENA_LEVEL: &str = "/Game/Maps/Deathmatch/MAP/L_DeathMatch";

fn item(item_id: ItemId) -> Item {
    Item {
        item_id,
        extension_number: 0,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 0,
        countable: 1,
    }
}

fn level(zone_id: ZoneId, level_path: &str, is_default: bool) -> ZoneLevel {
    ZoneLevel {
        zone_id,
        level_path: level_path.to_owned(),
        map_name: None,
        level_selection: if is_default {
            LevelSelection::Only
        } else {
            LevelSelection::Event
        },
        is_default,
        landing_level_number: None,
        row_status: ValueStatus::Verified,
    }
}

fn builder() -> ContentBuilder {
    ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .item(item(CHEST))
        .item(item(TOKEN))
        .zone_level(level(CAVE, "/Game/Maps/KalebDungeon/L_KalebDungeon", true))
        .zone_level(level(ARENA, ARENA_LEVEL, false))
}

fn definition(event: EventId, module: &str, configuration: &str) -> EventDefinitionRow {
    EventDefinitionRow {
        event,
        code: format!("event_{}", event.0.unsigned_abs()),
        name: "An event".to_owned(),
        module: module.to_owned(),
        room_type: Some(3),
        zone: Some(CAVE),
        run_mode: "instance".to_owned(),
        minimum_level: Some(70),
        maximum_level: Some(85),
        minimum_battle_point: None,
        duration_minutes: Some(20),
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: Some(1500),
        priority: 0,
        exclusive_group: None,
        rule_override: "{}".to_owned(),
        configuration: configuration.to_owned(),
        configuration_version: 1,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
    }
}

fn schedule(event: EventId, schedule_number: i16, kind: &str) -> EventScheduleRow {
    EventScheduleRow {
        event,
        schedule_number,
        kind: kind.to_owned(),
        weekday_mask: None,
        start_minute_of_day: Some(1320),
        end_minute_of_day: None,
        start_at_seconds: None,
        interval_minutes: None,
        interval_maximum_minutes: None,
        random_delay_maximum_minutes: None,
        duration_minutes: None,
        valid_from_seconds: None,
        valid_until_seconds: None,
        registration_lead_minutes: None,
        announcement_minutes_before_start: None,
        zone: None,
        channel_scope: "all".to_owned(),
        channel_number: None,
        missed_start: "skip".to_owned(),
        missed_grace_minutes: None,
        is_enabled: true,
        calendar_event_key: None,
        row_status: ValueStatus::Guessed,
    }
}

fn reward(reward_number: i16, result: &str) -> RewardRow {
    RewardRow {
        event: EVENT,
        reward_number,
        result: result.to_owned(),
        gift_group: None,
        difficulty: None,
        minimum_gear_score: None,
        maximum_gear_score: None,
        minimum_rank: None,
        maximum_rank: None,
        item: CHEST,
        amount: 1,
        duration: 0,
        remaining_rental_time: 0,
        expiration_time: 0,
        flag: 0,
        drop_rate: None,
        row_status: ValueStatus::Verified,
    }
}

fn calendar_reward(event_key: &str, list: &str, position: i32) -> CalendarRewardRow {
    CalendarRewardRow {
        event_key: event_key.to_owned(),
        reward_list: list.to_owned(),
        position,
        item: CHEST,
        count: 1,
        duration: 0,
        expiration_time: 0,
        flag: 0,
        minimum_rank: None,
        maximum_rank: None,
        chance_basis_points: None,
    }
}

/// A team war without settings.
fn war() -> EventRows {
    EventRows {
        definitions: vec![definition(EVENT, "team_war", "{}")],
        ..EventRows::default()
    }
}

fn build(rows: EventRows) -> Result<Content, ContentError> {
    builder().events(rows).build()
}

/// The table, the row and the problem that stopped the build.
fn refusal(rows: EventRows) -> (&'static str, String, EventProblem) {
    match build(rows) {
        Err(ContentError::Event {
            table,
            row,
            problem,
        }) => (table, row, problem),
        Err(other) => panic!("another error: {other}"),
        Ok(_) => panic!("the rows were accepted"),
    }
}

fn configured(module: &str, configuration: &str) -> EventRows {
    EventRows {
        definitions: vec![definition(EVENT, module, configuration)],
        ..EventRows::default()
    }
}

#[test]
fn an_event_is_read_with_the_level_of_its_zone() {
    let c = build(war()).unwrap();
    let event = c.events.definition(EVENT).unwrap();
    assert_eq!(event.module, EventModuleKind::TeamWar);
    assert_eq!(event.run_mode, RunMode::Instance);
    assert_eq!(event.room_type, Some(EevtRoomType::BloodValley));
    assert_eq!(
        event.level_path.as_deref(),
        Some("/Game/Maps/KalebDungeon/L_KalebDungeon")
    );
    assert_eq!(
        (event.duration_minutes, event.winning_score),
        (Some(20), Some(1500))
    );
    assert_eq!(c.events.by_code("event_6").map(|e| e.id), Some(EVENT));
    assert!(c.events.definition(OTHER).is_none());
}

#[test]
fn every_module_name_is_read_back() {
    for kind in EventModuleKind::ALL {
        assert_eq!(EventModuleKind::parse(kind.name()), Some(kind));
    }
    assert_eq!(EventModuleKind::parse("Team_War"), None);
}

/// Titan's Arena (K394 and the official rules) reads its bases, the ranking places of each nation (PN 12.0.1), seats,
/// losses, hours out, crystal, boss, the two shares of the boss's health, the time a dead player stays, the boss's
/// delay (F20957), respawn (PN 10.0.4) and group, and its bases (level export v11); without death rights it has no
/// death limit (F20957).
#[test]
fn a_five_clan_event_reads_its_settings() {
    use ro_content::event::config::FiveClanConfig;
    use std::num::NonZeroU16;

    let c = build(configured(
        "five_clan",
        r#"{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": [{"arena": "FiveClansTownArena_C_1", "town": "PlayerTown_C_1", "center_cm": [65501, 40530, -19850], "half_extent_cm": [8706, 5788, 21416], "yaw_deg": -20}]}"#,
    ))
    .unwrap();
    let event = c.events.definition(EVENT).unwrap();
    assert_eq!(event.module, EventModuleKind::FiveClan);
    assert_eq!(
        event.config,
        EventConfig::FiveClan(FiveClanConfig {
            maximum_clans: NonZeroU8::new(5).unwrap(),
            nation_places: NonZeroU8::new(1).unwrap(),
            clan_seats: NonZeroU16::new(5).unwrap(),
            crystal_losses: NonZeroU8::new(3).unwrap(),
            out_hours: NonZeroU16::new(5).unwrap(),
            crystal_npc_id: 4312,
            // F20957: no death limit; the key may be left out.
            death_rights: None,
            boss_npc_id: 21005,
            closed_below_percent: 50,
            last_clan_below_percent: 20,
            dead_out_seconds: NonZeroU16::new(120).unwrap(),
            boss_delay_seconds: [300, 420],
            boss_respawn_hours: NonZeroU16::new(72).unwrap(),
            boss_spawn_group: "L_ClanBoss_5v5/titan_boss".to_owned(),
            refused_skills: Vec::new(),
            bases: vec![ro_content::event::config::FiveClanBase {
                arena: "FiveClansTownArena_C_1".to_owned(),
                town: "PlayerTown_C_1".to_owned(),
                center_cm: [65_501, 40_530, -19_850],
                half_extent_cm: [8_706, 5_788, 21_416],
                yaw_deg: -20,
            }],
        })
    );
    assert_eq!(event.config.completion_reward_count(), None);
}

/// P11-101: Titan's Arena reads the skills its fight refuses (F20957: Bloodlust; PN 10.0.6: the Stealth Potion;
/// content 1045).
#[test]
fn a_five_clan_event_reads_its_refused_skills() {
    let c = build(configured(
        "five_clan",
        r#"{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4317, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "refused_skills": [30075636, 30159965, 30161077, 30325757, 30326741], "bases": []}"#,
    ))
    .unwrap();
    let EventConfig::FiveClan(config) = &c.events.definition(EVENT).unwrap().config else {
        panic!("a five clan event");
    };
    assert_eq!(
        config.refused_skills,
        [30_075_636, 30_159_965, 30_161_077, 30_325_757, 30_326_741]
    );
}

/// The monsters only a basic attack hurts; without the key there are none.
#[test]
fn a_seasonal_event_names_the_monsters_skills_do_not_hurt() {
    for (text, monsters) in [
        ("{}", vec![]),
        (
            r#"{"basic_attack_only": [62002], "basic_attack_damage": 20}"#,
            vec![62_002],
        ),
    ] {
        let c = build(configured("seasonal", text)).unwrap();
        let EventConfig::Seasonal(config) = &c.events.definition(EVENT).unwrap().config else {
            panic!("not seasonal")
        };
        assert_eq!(config.basic_attack_only, monsters);
    }
}

/// A script reads the plain settings by their names; lists and objects are none.
#[test]
fn plain_settings_are_readable_by_name() {
    let c = build(configured(
        "team_war",
        r#"{"draw_minimum_score": 25, "is_surrender_allowed": true, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}"#,
    ))
    .unwrap();
    let plain = &c.events.definition(EVENT).unwrap().plain_settings;
    assert_eq!(plain.len(), 2);
    assert_eq!(plain["draw_minimum_score"], PlainSetting::Number(25));
    assert_eq!(plain["is_surrender_allowed"], PlainSetting::Switch(true));
}

#[test]
fn unknown_module_refuses_boot() {
    let (table, row, problem) = refusal(configured("beef_roast", "{}"));
    assert_eq!((table, row.as_str()), ("event_definition", "event_6"));
    assert_eq!(
        problem,
        EventProblem::UnknownModule("beef_roast".to_owned())
    );
    let error = build(configured("beef_roast", "{}")).unwrap_err();
    assert_eq!(
        error.to_string(),
        "content.event_definition: event_6: unknown module \"beef_roast\""
    );
}

#[test]
fn bad_config_refuses_boot() {
    // An unknown key, a wrong type, a missing key, a value out of range, settings of a module without
    // any, no object, an unknown premium, two groups that share a level.
    let cases = [
        ("team_war", r#"{"wining_score": 3}"#),
        ("team_war", r#"{"completion_reward_count": "3"}"#),
        ("team_war", r#"{"completion_reward_count": 0}"#),
        ("team_war", r#"{"reward_minimum_share_percent": 101}"#),
        ("team_war", r#"{"premium_types": [0]}"#),
        ("team_war", r#"{"premium_types": [7]}"#),
        (
            "team_war",
            r#"{"gift_groups": [{"group": 1, "minimum_level": 60, "maximum_level": 70},
                {"group": 2, "minimum_level": 70, "maximum_level": 79}]}"#,
        ),
        (
            "team_war",
            r#"{"gift_groups": [{"group": 1, "minimum_level": 70, "maximum_level": 60}]}"#,
        ),
        (
            "team_war",
            r#"{"match_groups": [{"minimum_level": 70, "maximum_level": 60}]}"#,
        ),
        (
            "team_war",
            r#"{"match_groups": [{"minimum_level": 70, "maximum_level": 79},
                {"minimum_level": 60, "maximum_level": 69}]}"#,
        ),
        ("sevenfold", "{}"),
        ("dungeon", r#"{"entry": {"daily": 1}}"#),
        (
            "dungeon",
            r#"{"entry": {"weekly": 1}, "minimum_players": 1}"#,
        ),
        (
            "dungeon",
            r#"{"entry": {"daily": 0}, "minimum_players": 1}"#,
        ),
        ("boss_time", r#"{"hours": 3}"#),
        ("lucky_draw", "[]"),
        ("bonus", "{}"),
        ("bonus", r#"{"bonus_type": 0, "bonus_rate": 100}"#),
        ("bonus", r#"{"bonus_type": 6, "bonus_rate": 100}"#),
        ("bonus", r#"{"bonus_type": 1, "bonus_rate": 0}"#),
        ("bonus", r#"{"bonus_type": 1, "bonus_rate": 1001}"#),
        (
            "bonus",
            r#"{"bonus_type": 1, "bonus_rate": 100, "scope": "zone"}"#,
        ),
        ("deathmatch", "{}"),
        (
            "castle_war",
            r#"{"hold_minutes": 30, "maximum_clans": 15, "clan_seats": 30, "maximum_players": 500,
                "tax_share_percent": 101}"#,
        ),
        // Titan's Arena: every key but the death rights is required, the shares are percent, the last stage lies below
        // the first, the boss's shortest delay is not above its longest, and its group has a name.
        (
            "five_clan",
            r#"{"maximum_clans": 5, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312}"#,
        ),
        (
            "five_clan",
            r#"{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 0, "out_hours": 5, "crystal_npc_id": 4312, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": []}"#,
        ),
        (
            "five_clan",
            r#"{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 101, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": []}"#,
        ),
        (
            "five_clan",
            r#"{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 20, "last_clan_below_percent": 50, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": []}"#,
        ),
        (
            "five_clan",
            r#"{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [420, 300], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": []}"#,
        ),
        (
            "five_clan",
            r#"{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "", "bases": []}"#,
        ),
        (
            "five_clan",
            r#"{"maximum_clans": 5, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": []}"#,
        ),
        // More bases than clans, and a base box without size.
        (
            "five_clan",
            r#"{"maximum_clans": 1, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": [{"arena": "A_1", "town": "T_1", "center_cm": [0, 0, 0], "half_extent_cm": [1, 1, 1], "yaw_deg": 0}, {"arena": "A_2", "town": "T_2", "center_cm": [0, 0, 0], "half_extent_cm": [1, 1, 1], "yaw_deg": 0}]}"#,
        ),
        (
            "five_clan",
            r#"{"maximum_clans": 5, "nation_places": 1, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss", "bases": [{"arena": "A_1", "town": "T_1", "center_cm": [0, 0, 0], "half_extent_cm": [1, 0, 1], "yaw_deg": 0}]}"#,
        ),
    ];
    for (module, configuration) in cases {
        let (table, _, problem) = refusal(configured(module, configuration));
        assert_eq!(table, "event_definition");
        assert!(
            matches!(problem, EventProblem::Configuration(_)),
            "{module} {configuration}: {problem}"
        );
    }
    let mut rows = war();
    rows.definitions[0].configuration_version = 2;
    assert_eq!(
        refusal(rows).2,
        EventProblem::ConfigurationVersion {
            found: 2,
            expected: 1
        }
    );
}

#[test]
fn a_bonus_event_names_its_kind_and_its_rate() {
    let mut kinds = Vec::new();
    for (bonus_type, kind) in (1..=5).zip(BonusKind::ALL) {
        let configuration =
            format!("{{\"bonus_type\": {bonus_type}, \"bonus_rate\": {BONUS_PERCENT_MAXIMUM}}}");
        let c = build(configured("bonus", &configuration)).unwrap();
        assert_eq!(
            c.events.definition(EVENT).unwrap().config,
            EventConfig::Bonus(BonusConfig {
                kind,
                percent: 1000
            })
        );
        kinds.push(kind);
    }
    assert_eq!(kinds, BonusKind::ALL);
}

#[test]
fn a_bonus_event_without_a_length_refuses_boot() {
    let mut rows = configured("bonus", r#"{"bonus_type": 1, "bonus_rate": 100}"#);
    rows.definitions[0].duration_minutes = None;
    assert_eq!(
        refusal(rows).2,
        EventProblem::MissingColumn {
            kind: "bonus".to_owned(),
            column: "duration_minutes"
        }
    );
}

#[test]
fn settings_are_read_by_module() {
    let c = build(configured(
        "team_war",
        r#"{"completion_reward_count": 3, "premium_types": [3, 6],
            "gift_groups": [{"group": 1, "minimum_level": 60, "maximum_level": 69},
                            {"group": 2, "minimum_level": 70, "maximum_level": 79}],
            "match_groups": [{"minimum_level": 60, "maximum_level": 69},
                             {"minimum_level": 70, "maximum_level": 79}],
            "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}"#,
    ))
    .unwrap();
    let EventConfig::TeamWar(config) = &c.events.definition(EVENT).unwrap().config else {
        panic!("no team war")
    };
    assert_eq!(config.gift_group(59), None);
    assert_eq!(config.gift_group(60).map(NonZeroU8::get), Some(1));
    assert_eq!(config.gift_group(69).map(NonZeroU8::get), Some(1));
    assert_eq!(config.gift_group(70).map(NonZeroU8::get), Some(2));
    assert_eq!(
        [59, 60, 69, 70, 79, 80].map(|level| config.match_group(level)),
        [0, 1, 1, 2, 2, 0]
    );
    assert_eq!(config.leave_ban.unwrap().barred_events.get(), 3);
    assert!(!config.is_surrender_allowed);

    for (text, expected) in [
        (r#"{"daily": 2}"#, None),
        (r#"{"key": {"price_gold": 10000000}}"#, Some(None)),
        (
            r#"{"key": {"item_id": 7, "price_gold": 10000000}}"#,
            Some(Some(7)),
        ),
        // A key that no merchant sells (Kaleb's Dungeon Pass, a quest reward).
        (
            r#"{"key": {"item_id": 509110002}}"#,
            Some(Some(509_110_002)),
        ),
    ] {
        let settings = format!(r#"{{"entry": {text}, "minimum_players": 8}}"#);
        let c = build(configured("dungeon", &settings)).unwrap();
        let EventConfig::Dungeon(config) = c.events.definition(EVENT).unwrap().config else {
            panic!("no dungeon")
        };
        assert_eq!(config.minimum_players.get(), 8);
        let key = match config.entry {
            DungeonEntryRule::Daily(count) => {
                assert_eq!(count.get(), 2);
                None
            }
            DungeonEntryRule::Key { item_id, .. } => Some(item_id),
        };
        assert_eq!(key, expected);
    }
}

/// K399 (1): the castle war names its level, an event level of its zone (not the zone's default one); a level of another
/// zone is refused, and without one it is the zone's default level.
#[test]
fn a_castle_war_names_an_event_level_of_its_zone() {
    let rows = |zone: ZoneId, level: Option<&str>| {
        let named = level.map_or_else(String::new, |level| format!(r#", "level_path": "{level}""#));
        let mut rows = configured(
            "castle_war",
            &format!(
                r#"{{"hold_minutes": 30, "maximum_clans": 15, "clan_seats": 30, "maximum_players": 500,
                    "tax_share_percent": 3{named}}}"#
            ),
        );
        rows.definitions[0].zone = Some(zone);
        rows
    };
    let c = build(rows(ARENA, Some(ARENA_LEVEL))).unwrap();
    assert_eq!(
        c.events.definition(EVENT).unwrap().level_path.as_deref(),
        Some(ARENA_LEVEL)
    );
    assert_eq!(
        refusal(rows(CAVE, Some(ARENA_LEVEL))).2,
        EventProblem::UnknownLevel(ARENA_LEVEL.to_owned())
    );
    let c = build(rows(CAVE, None)).unwrap();
    assert_eq!(
        c.events.definition(EVENT).unwrap().level_path.as_deref(),
        Some("/Game/Maps/KalebDungeon/L_KalebDungeon"),
        "the zone's default level"
    );
}

#[test]
fn a_deathmatch_names_a_level_of_its_zone_and_its_own_schedules() {
    let rows = |zone: ZoneId, level: &str, number: i16| {
        let mut rows = configured(
            "deathmatch",
            &format!(
                r#"{{"level_path": "{level}", "character_level": 85,
                    "schedule_levels": [{{"schedule_number": {number}, "character_level": 65}}]}}"#
            ),
        );
        rows.definitions[0].zone = Some(zone);
        rows.schedules = vec![schedule(EVENT, 1, "daily")];
        rows
    };
    let c = build(rows(ARENA, ARENA_LEVEL, 1)).unwrap();
    assert_eq!(
        c.events.definition(EVENT).unwrap().level_path.as_deref(),
        Some(ARENA_LEVEL)
    );
    assert_eq!(
        refusal(rows(CAVE, ARENA_LEVEL, 1)).2,
        EventProblem::UnknownLevel(ARENA_LEVEL.to_owned())
    );
    assert_eq!(
        refusal(rows(ARENA, ARENA_LEVEL, 2)).2,
        EventProblem::UnknownSchedule(2)
    );
}

/// The 17:00 round of Deathmatch has characters of level 65 (PN 9.3.1, PN 15.0.0): a round of a schedule named in
/// `schedule_levels` has its level, every other round and a start without a schedule the room's own; the Snowball
/// War is read as such, and a death match is none.
#[test]
fn a_round_of_a_named_schedule_has_its_own_character_level() {
    let mut rows = configured(
        "deathmatch",
        &format!(
            r#"{{"level_path": "{ARENA_LEVEL}", "character_level": 85,
                "schedule_levels": [{{"schedule_number": 2, "character_level": 65}}]}}"#
        ),
    );
    rows.definitions[0].zone = Some(ARENA);
    rows.schedules = vec![schedule(EVENT, 1, "daily"), schedule(EVENT, 2, "daily")];
    let c = build(rows).unwrap();
    let EventConfig::Deathmatch(config) = &c.events.definition(EVENT).unwrap().config else {
        panic!("a death match");
    };
    let level = |schedule| config.character_level_of(schedule).map(NonZeroU8::get);
    assert_eq!(level(Some(2)), Some(65));
    assert_eq!(level(Some(1)), Some(85));
    assert_eq!(level(None), Some(85));
    assert!(!config.snow_war);
    assert!(!config.one_class, "any class unless the event says so");

    let mut rows = configured(
        "deathmatch",
        &format!(r#"{{"level_path": "{ARENA_LEVEL}", "snow_war": true}}"#),
    );
    rows.definitions[0].zone = Some(ARENA);
    let c = build(rows).unwrap();
    let EventConfig::Deathmatch(config) = &c.events.definition(EVENT).unwrap().config else {
        panic!("a death match");
    };
    assert!(config.snow_war);
    assert_eq!(config.character_level_of(Some(1)), None);

    // PN 11.0.0: one class for everyone in every room (content 0970).
    let mut rows = configured(
        "deathmatch",
        &format!(r#"{{"level_path": "{ARENA_LEVEL}", "character_level": 85, "one_class": true}}"#),
    );
    rows.definitions[0].zone = Some(ARENA);
    let c = build(rows).unwrap();
    let EventConfig::Deathmatch(config) = &c.events.definition(EVENT).unwrap().config else {
        panic!("a death match");
    };
    assert!(config.one_class);
}

#[test]
fn only_known_zone_rules_can_be_replaced() {
    let mut rows = war();
    rows.definitions[0].rule_override = r#"{"is_war_zone": true}"#.to_owned();
    let c = build(rows).unwrap();
    let rules = &c.events.definition(EVENT).unwrap().rule_override;
    assert_eq!(rules.get("is_war_zone"), Some(&true));
    for bad in [r#"{"is_warzone": true}"#, r#"{"is_war_zone": 1}"#, "[]"] {
        let mut rows = war();
        rows.definitions[0].rule_override = bad.to_owned();
        assert!(
            matches!(refusal(rows).2, EventProblem::RuleOverride(_)),
            "{bad}"
        );
    }
}

#[test]
fn rows_without_their_event_refuse_boot() {
    let missing = EventProblem::UnknownEvent(OTHER.0);
    let mut rows = war();
    rows.schedules = vec![schedule(OTHER, 1, "daily")];
    let (table, row, problem) = refusal(rows);
    assert_eq!(
        (table, row.as_str(), &problem),
        ("event_schedule", "event -7 schedule 1", &missing)
    );
    let mut rows = war();
    rows.rewards = vec![RewardRow {
        event: OTHER,
        ..reward(1, "win")
    }];
    let (table, _, problem) = refusal(rows);
    assert_eq!((table, problem), ("event_completion_reward", missing));
}

#[test]
fn each_kind_of_schedule_is_read() {
    let kinds = |rows: Vec<EventScheduleRow>| -> Vec<ScheduleKind> {
        let c = build(EventRows {
            schedules: rows,
            ..war()
        })
        .unwrap();
        c.events.schedules().iter().map(|s| s.kind).collect()
    };
    let read = kinds(vec![
        schedule(EVENT, 1, "daily"),
        EventScheduleRow {
            start_minute_of_day: None,
            start_at_seconds: Some(1_767_465_000),
            ..schedule(EVENT, 2, "once")
        },
        EventScheduleRow {
            start_minute_of_day: None,
            interval_minutes: Some(20_160),
            valid_from_seconds: Some(1_767_465_000),
            ..schedule(EVENT, 3, "interval")
        },
        EventScheduleRow {
            end_minute_of_day: Some(60),
            interval_minutes: Some(30),
            interval_maximum_minutes: Some(90),
            ..schedule(EVENT, 4, "window")
        },
        EventScheduleRow {
            start_minute_of_day: None,
            is_enabled: false,
            ..schedule(EVENT, 5, "window")
        },
    ]);
    assert_eq!(
        read,
        [
            ScheduleKind::Daily { start_minute: 1320 },
            ScheduleKind::Once {
                start_at_seconds: 1_767_465_000
            },
            ScheduleKind::Interval {
                anchor_seconds: 1_767_465_000,
                interval_minutes: 20_160,
                interval_maximum_minutes: 20_160
            },
            ScheduleKind::Window(Some(HourWindow {
                start_minute: 1320,
                end_minute: 60,
                interval_minutes: 30,
                interval_maximum_minutes: 90
            })),
            ScheduleKind::Window(None),
        ]
    );

    let c = build(EventRows {
        schedules: vec![EventScheduleRow {
            weekday_mask: Some(0b001_0100),
            ..schedule(EVENT, 1, "weekly")
        }],
        ..war()
    })
    .unwrap();
    let ScheduleKind::Weekly { weekdays, .. } = c.events.schedules()[0].kind else {
        panic!("not weekly")
    };
    // bit 2 = Wednesday, bit 4 = Friday
    let days: Vec<u8> = (0..=8).filter(|day| weekdays.contains(*day)).collect();
    assert_eq!(days, [2, 4]);
}

#[test]
fn a_schedule_without_what_its_kind_needs_refuses_boot() {
    let base = || schedule(EVENT, 1, "daily");
    let cases = [
        EventScheduleRow {
            start_minute_of_day: None,
            ..base()
        },
        EventScheduleRow {
            start_minute_of_day: Some(1440),
            ..base()
        },
        EventScheduleRow {
            kind: "weekly".to_owned(),
            weekday_mask: Some(0),
            ..base()
        },
        EventScheduleRow {
            kind: "weekly".to_owned(),
            weekday_mask: Some(128),
            ..base()
        },
        EventScheduleRow {
            kind: "once".to_owned(),
            ..base()
        },
        EventScheduleRow {
            kind: "interval".to_owned(),
            interval_minutes: Some(10),
            ..base()
        },
        // a window that is switched on needs its hours
        EventScheduleRow {
            kind: "window".to_owned(),
            start_minute_of_day: None,
            ..base()
        },
        EventScheduleRow {
            kind: "window".to_owned(),
            end_minute_of_day: Some(60),
            interval_minutes: Some(90),
            interval_maximum_minutes: Some(30),
            ..base()
        },
    ];
    for row in cases {
        let text = format!("{row:?}");
        let mut rows = war();
        rows.schedules = vec![row];
        let (table, _, problem) = refusal(rows);
        assert_eq!(table, "event_schedule");
        assert!(
            matches!(problem, EventProblem::MissingColumn { .. }),
            "{text}: {problem}"
        );
    }
    let mut rows = war();
    rows.schedules = vec![schedule(EVENT, 1, "monthly")];
    assert_eq!(
        refusal(rows).2,
        EventProblem::UnknownText {
            column: "kind",
            value: "monthly".to_owned()
        }
    );
}

#[test]
fn channels_missed_starts_and_notices_are_read() {
    let c = build(EventRows {
        schedules: vec![
            EventScheduleRow {
                channel_scope: "main".to_owned(),
                missed_start: "run_if_within".to_owned(),
                missed_grace_minutes: Some(59),
                random_delay_maximum_minutes: Some(10),
                ..schedule(EVENT, 1, "daily")
            },
            EventScheduleRow {
                channel_scope: "one".to_owned(),
                channel_number: Some(2),
                announcement_minutes_before_start: Some("[15, 5, 1]".to_owned()),
                ..schedule(EVENT, 2, "daily")
            },
        ],
        ..war()
    })
    .unwrap();
    let [first, second] = c.events.schedules() else {
        panic!("not two schedules")
    };
    assert_eq!(first.channel_scope, ChannelScope::Main);
    assert_eq!(first.missed_start, MissedStart::RunIfWithin { minutes: 59 });
    assert_eq!(first.random_delay_maximum_minutes, 10);
    assert_eq!(first.announcement_minutes, None);
    assert_eq!(second.channel_scope, ChannelScope::One(2));
    assert_eq!(second.missed_start, MissedStart::Skip);
    assert_eq!(second.announcement_minutes, Some(vec![15, 5, 1]));

    for (scope, channel) in [("one", None), ("all", Some(2)), ("some", None)] {
        let mut rows = war();
        rows.schedules = vec![EventScheduleRow {
            channel_scope: scope.to_owned(),
            channel_number: channel,
            ..schedule(EVENT, 1, "daily")
        }];
        assert_eq!(
            refusal(rows).2,
            EventProblem::UnknownText {
                column: "channel_scope",
                value: scope.to_owned()
            }
        );
    }
}

#[test]
fn stages_and_spawn_groups_are_read() {
    let stage = |number: i16, rule: &str, value: Option<i32>, seconds: Option<i32>| EventStageRow {
        event: EVENT,
        stage_number: number,
        name: format!("stage {number}"),
        advance_rule: rule.to_owned(),
        advance_value: value,
        duration_seconds: seconds,
    };
    let c = build(EventRows {
        // out of order: the table sorts them
        stages: vec![
            stage(3, "time", None, Some(60)),
            stage(1, "score", Some(35), Some(600)),
            stage(2, "kill_all", None, None),
        ],
        spawns: vec![EventSpawnRow {
            event: EVENT,
            spawn_group: "L_KalebDungeon/arena".to_owned(),
            action: "add".to_owned(),
            stage_from: Some(2),
            stage_to: None,
            despawn_on_end: true,
        }],
        ..war()
    })
    .unwrap();
    let stages: Vec<_> = c
        .events
        .stages(EVENT)
        .iter()
        .map(|s| (s.number, s.advance, s.maximum_seconds))
        .collect();
    assert_eq!(
        stages,
        [
            (1, StageAdvance::Score(35), Some(600)),
            (2, StageAdvance::KillAll, None),
            (3, StageAdvance::Time(60), None),
        ]
    );
    let [spawn] = c.events.spawns(EVENT) else {
        panic!("not one group")
    };
    assert_eq!(
        (spawn.action, spawn.stage_from),
        (SpawnAction::Add, Some(2))
    );
    assert!(c.events.stages(OTHER).is_empty() && c.events.spawns(OTHER).is_empty());

    let mut rows = war();
    rows.stages = vec![stage(1, "time", None, None)];
    let (table, row, _) = refusal(rows);
    assert_eq!((table, row.as_str()), ("event_stage", "event -6 stage 1"));
}

#[test]
fn reward_with_unknown_item_refuses_boot() {
    let mut rows = war();
    rows.rewards = vec![RewardRow {
        item: ItemId(1),
        ..reward(4, "win")
    }];
    let (table, row, problem) = refusal(rows);
    assert_eq!(
        (table, row.as_str(), problem),
        (
            "event_completion_reward",
            "event -6 reward 4",
            EventProblem::UnknownItem(1)
        )
    );
}

#[test]
fn result_rows_follow_result_group_difficulty_and_gear_score() {
    let mut rows = war();
    rows.rewards = vec![
        reward(1, "win"),
        RewardRow {
            gift_group: Some(1),
            ..reward(2, "win")
        },
        RewardRow {
            gift_group: Some(2),
            ..reward(3, "win")
        },
        RewardRow {
            difficulty: Some(1),
            ..reward(4, "win")
        },
        RewardRow {
            minimum_gear_score: Some(5000),
            maximum_gear_score: Some(6000),
            ..reward(5, "win")
        },
        RewardRow {
            minimum_gear_score: Some(7001),
            ..reward(6, "win")
        },
        reward(7, "lose"),
        reward(8, "draw"),
        RewardRow {
            gift_group: Some(3),
            difficulty: Some(2),
            ..reward(9, "win")
        },
    ];
    let c = build(rows).unwrap();
    let numbers = |result, gift_group, difficulty, gear_score| -> Vec<i16> {
        c.events
            .rewards()
            .for_result(
                EVENT,
                &ResultKey::Match {
                    result,
                    gift_group,
                    difficulty,
                    gear_score,
                },
            )
            .iter()
            .map(|line| line.number)
            .collect()
    };
    assert_eq!(numbers(MatchResult::Win, Some(1), None, 0), [1, 2]);
    assert_eq!(
        numbers(MatchResult::Win, Some(2), Some(1), 5000),
        [1, 3, 4, 5]
    );
    assert_eq!(numbers(MatchResult::Win, None, None, 6000), [1, 5]);
    assert_eq!(numbers(MatchResult::Win, None, None, 6001), [1]);
    assert_eq!(numbers(MatchResult::Win, None, Some(0), 7001), [1, 6]);
    // A row of a group and a difficulty: the room's difficulty counts where it has one.
    assert_eq!(numbers(MatchResult::Win, Some(3), None, 0), [1, 9]);
    assert_eq!(numbers(MatchResult::Win, Some(3), Some(2), 0), [1, 9]);
    assert_eq!(numbers(MatchResult::Win, Some(3), Some(0), 0), [1]);
    assert_eq!(numbers(MatchResult::Win, None, None, 0), [1]);
    assert_eq!(numbers(MatchResult::Lose, Some(1), None, 9000), [7]);
    assert_eq!(numbers(MatchResult::Draw, None, None, 0), [8]);
    assert!(c.events.rewards().pays(EVENT) && !c.events.rewards().pays(OTHER));
}

#[test]
fn placement_and_pool_rows_are_kept_apart() {
    let mut rows = war();
    rows.rewards = vec![
        RewardRow {
            minimum_rank: Some(1),
            maximum_rank: Some(1),
            amount: 2,
            ..reward(1, "any")
        },
        RewardRow {
            minimum_rank: Some(2),
            maximum_rank: Some(3),
            ..reward(2, "any")
        },
        RewardRow {
            item: TOKEN,
            drop_rate: Some(2000),
            ..reward(3, "any")
        },
    ];
    let c = build(rows).unwrap();
    let rewards = c.events.rewards();
    let place = |place| rewards.for_result(EVENT, &ResultKey::Placement(place));
    assert_eq!((place(1).len(), place(1)[0].amount), (1, 2));
    assert_eq!(place(2), place(3));
    assert_eq!(place(3)[0].number, 2);
    assert!(place(4).is_empty() && place(0).is_empty());
    let [pool] = rewards.pool(EVENT) else {
        panic!("not one pool line")
    };
    assert_eq!((pool.line.item, pool.drop_rate), (TOKEN, 2000));
    assert_eq!(rewards.len(), 3);

    let mut rows = war();
    rows.rewards = vec![RewardRow {
        minimum_rank: Some(3),
        maximum_rank: Some(2),
        ..reward(1, "any")
    }];
    assert!(matches!(refusal(rows).2, EventProblem::OutOfRange { .. }));
}

/// Two calendar rows of one event, each with one winner gift.
fn calendar(rewards: Vec<CalendarRewardRow>) -> EventRows {
    let named = |number: i16, key: &str| EventScheduleRow {
        calendar_event_key: Some(key.to_owned()),
        ..schedule(EVENT, number, "daily")
    };
    EventRows {
        schedules: vec![named(1, "Sevenfold"), named(2, "Sevenfold2")],
        calendar_rewards: rewards,
        ..war()
    }
}

const WINNER: &str = "RewardWinner.GiftInfo";

#[test]
fn calendar_reward_without_a_setting_is_certain() {
    let c = build(calendar(vec![
        calendar_reward("Sevenfold", WINNER, 0),
        calendar_reward("Sevenfold2", WINNER, 0),
    ]))
    .unwrap();
    let table = c.events.calendar_rewards();
    let [gift] = table.for_event(EVENT, CalendarList::Winner) else {
        panic!("not one gift")
    };
    assert_eq!(gift.chance_basis_points, CERTAIN_BASIS_POINTS);
    assert_eq!(gift.ranks, None);
    assert_eq!((gift.item, gift.count), (CHEST, 1));
    assert!(table.for_event(EVENT, CalendarList::Loser).is_empty());
    assert!(table.for_event(OTHER, CalendarList::Winner).is_empty());
    assert_eq!(table.len(), 2);
}

#[test]
fn a_calendar_setting_gives_ranks_and_a_chance() {
    let set = |key: &str| CalendarRewardRow {
        minimum_rank: Some(1),
        maximum_rank: Some(3),
        chance_basis_points: Some(5000),
        ..calendar_reward(key, WINNER, 0)
    };
    let c = build(calendar(vec![set("Sevenfold"), set("Sevenfold2")])).unwrap();
    let gift = c
        .events
        .calendar_rewards()
        .for_event(EVENT, CalendarList::Winner)[0];
    assert_eq!((gift.ranks, gift.chance_basis_points), (Some((1, 3)), 5000));
}

#[test]
fn bad_chance_refuses_boot() {
    for chance in [0, -1, 10_001] {
        let (table, row, problem) = refusal(calendar(vec![CalendarRewardRow {
            chance_basis_points: Some(chance),
            ..calendar_reward("Sevenfold", WINNER, 0)
        }]));
        assert_eq!(
            (table, row.as_str()),
            ("event_calendar_reward", "Sevenfold RewardWinner.GiftInfo 0")
        );
        assert_eq!(
            problem,
            EventProblem::OutOfRange {
                column: "chance_basis_points",
                value: i64::from(chance)
            }
        );
    }
}

#[test]
fn calendar_rows_of_one_event_must_promise_the_same() {
    let (_, _, problem) = refusal(calendar(vec![calendar_reward("Sevenfold", WINNER, 0)]));
    assert_eq!(
        problem,
        EventProblem::CalendarRewardsDiffer {
            first: "Sevenfold".to_owned(),
            second: "Sevenfold2".to_owned()
        }
    );
}

/// A dungeon for groups of 8 with these level ranges.
fn dungeon(ranges: &[&str], features: &[(&str, &str)]) -> DungeonRows {
    DungeonRows {
        dungeons: vec![DungeonRow {
            zone: CAVE,
            title: "Kaleb's Dungeon".to_owned(),
            maximum_players: [0, 8, 0, 0],
        }],
        difficulties: (0..)
            .zip(ranges)
            .map(|(difficulty, range)| DungeonDifficultyRow {
                zone: CAVE,
                difficulty,
                level_range: (*range).to_owned(),
            })
            .collect(),
        features: features
            .iter()
            .map(|(list, text)| DungeonFeatureRow {
                zone: CAVE,
                feature_list: (*list).to_owned(),
                feature_text: (*text).to_owned(),
            })
            .collect(),
        monsters: Vec::new(),
        waves: Vec::new(),
    }
}

#[test]
fn a_dungeon_is_read_with_its_levels_and_bonuses() {
    let c = builder()
        .dungeons(dungeon(
            &["80-85", "85-85", "NOT ACTIVE"],
            &[
                ("HardDungeonFeatures", "160% XP Bonus"),
                ("HardDungeonFeatures", "110% Gold Bonus"),
            ],
        ))
        .build()
        .unwrap();
    let dungeon = c.dungeons.dungeon(CAVE).unwrap();
    assert_eq!(dungeon.maximum_players(EDungeonType::Group), 8);
    assert_eq!(dungeon.maximum_players(EDungeonType::Solo), 0);
    let read: Vec<_> = dungeon
        .difficulties
        .iter()
        .map(|d| (d.index, d.level_range, d.exp_percent, d.gold_percent))
        .collect();
    assert_eq!(
        read,
        [
            (0, Some((80, 85)), 100, 100),
            (1, Some((85, 85)), 160, 110),
            (2, None, 100, 100),
        ]
    );
    assert_eq!(dungeon.difficulty(1).map(|d| d.exp_percent), Some(160));
    assert!(dungeon.difficulty(3).is_none());
}

#[test]
fn unread_dungeon_texts_refuse_boot() {
    let refused = |rows: DungeonRows| match builder().dungeons(rows).build() {
        Err(ContentError::Event { table, problem, .. }) => (table, problem),
        other => panic!("{:?}", other.map(|_| "accepted")),
    };
    for range in ["", "80", "85-80", "80 - 85", "not active", "80-256"] {
        assert_eq!(
            refused(dungeon(&[range], &[])),
            (
                "dungeon_difficulty",
                EventProblem::LevelRange(range.to_owned())
            )
        );
    }
    for text in ["XP Bonus", "+20% XP Bonus", "20% xp bonus", "% Gold Bonus"] {
        assert_eq!(
            refused(dungeon(&["80-85"], &[("EasyDungeonFeatures", text)])),
            (
                "dungeon_feature",
                EventProblem::FeatureText(text.to_owned())
            )
        );
    }
    let (_, problem) = refused(dungeon(
        &["80-85"],
        &[("HeroesDungeonFeatures", "100% XP Bonus")],
    ));
    assert_eq!(
        problem,
        EventProblem::UnknownText {
            column: "feature_list",
            value: "HeroesDungeonFeatures".to_owned()
        }
    );
}

#[test]
fn a_dungeon_slot_spawns_the_entry_of_its_difficulty() {
    let monster = |slot: &str, difficulty: Option<u8>, npc: i32| DungeonMonster {
        point: SpawnPointId {
            level_path: ARENA_LEVEL.to_owned(),
            slot_object_name: slot.to_owned(),
        },
        placement: Placement {
            location_cm: glam::Vec3::ZERO,
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        },
        radius_cm: 0.0,
        is_final_boss: false,
        is_held: false,
        source: None,
        difficulty,
        npc: NpcId(npc),
        count: 1,
        corpse_ms: 1_000,
    };
    let c = builder()
        .dungeons(DungeonRows {
            monsters: vec![
                monster("A", Some(0), 10),
                monster("A", Some(1), 11),
                monster("B", None, 20),
            ],
            ..DungeonRows::default()
        })
        .build()
        .unwrap();
    for (level, difficulty, expected) in [
        (ARENA_LEVEL, 0, vec![10, 20]),
        (ARENA_LEVEL, 1, vec![11, 20]),
        (ARENA_LEVEL, 2, vec![20]),
        ("/Game/Maps/Other", 0, vec![]),
    ] {
        let found: Vec<i32> = c
            .dungeons
            .monsters(level, difficulty)
            .map(|monster| monster.npc.0)
            .collect();
        assert_eq!(found, expected, "{level} {difficulty}");
    }
}

/// K390 (3): the fixed skill bar of an event level (`content.event_default_skill`) is read in slot order and found
/// by the level's short name or its package path.
#[test]
fn an_event_level_has_its_skill_bar_in_slot_order() {
    use ro_content::MagicId;
    use ro_content::event::EventSkillRow;
    let row = |position, magic| EventSkillRow {
        level_name: "L_MountRace".to_owned(),
        position,
        magic: MagicId(magic),
    };
    let c = build(EventRows {
        default_skills: vec![row(1, 29_960_750), row(0, 29_960_744)],
        ..war()
    })
    .unwrap();
    let bar = [MagicId(29_960_744), MagicId(29_960_750)];
    assert_eq!(c.events.default_skills("L_MountRace"), bar);
    assert_eq!(
        c.events.default_skills("/Game/Maps/MountRace/L_MountRace"),
        bar
    );
    assert!(c.events.default_skills("L_Dorion").is_empty());
}

/// K409 (10): the registration of an event with rooms opens 4 minutes before its start (no official text names one),
/// and content 0965 writes the same into a database seeded before.
#[test]
fn the_registration_opens_four_minutes_before_the_start() {
    const MIGRATION: &str =
        include_str!("../../../migrations/content/0965_event_registration_four_minutes.sql");
    assert_eq!(EventSettingKey::EventRegistrationLeadMinutes.start(), 4);
    assert!(MIGRATION.contains("SET value = 4,"));
    assert!(
        MIGRATION.contains("WHERE setting_key = 'EventRegistrationLeadMinutes' AND value = 10;")
    );
}

/// K411 (22): Thunderbreath's loot goes to a random attacker or party; the other bosses keep K140. The groups a
/// Thunderbreath time-boss event (`thunderbreath_time_boss_*`, the events K411 (21) schedules) adds are known, so
/// their boss draws its loot owner. A group of another `boss_time` event (Ayaz Ata of Narungard, content 0542 and
/// 0552), a group of another event, one the Thunderbreath event takes away, and an unknown one are not.
#[test]
fn only_the_groups_of_a_thunderbreath_event_draw_their_loot_owner() {
    const SANTA: EventId = EventId(-26);
    let spawn = |event: EventId, group: &str, action: &str| EventSpawnRow {
        event,
        spawn_group: group.to_owned(),
        action: action.to_owned(),
        stage_from: None,
        stage_to: None,
        despawn_on_end: false,
    };
    let time_boss = |event: EventId, code: &str| EventDefinitionRow {
        code: code.to_owned(),
        run_mode: "attach".to_owned(),
        room_type: None,
        ..definition(event, "boss_time", "{}")
    };
    let c = build(EventRows {
        definitions: vec![
            time_boss(OTHER, "thunderbreath_time_boss_isle"),
            time_boss(SANTA, "santa_narungard"),
            definition(EVENT, "team_war", "{}"),
        ],
        spawns: vec![
            spawn(OTHER, "L_IsleOfConquest_Revize/time_boss_23", "add"),
            spawn(OTHER, "L_IsleOfConquest_Revize/level", "suppress"),
            spawn(SANTA, "L_Narungard/santa", "add"),
            spawn(EVENT, "L_KalebDungeon/arena", "add"),
        ],
        ..EventRows::default()
    })
    .unwrap();
    // Vacuum guard: Ayaz Ata's event is a time-boss event of its own, so only the Thunderbreath rule leaves it out.
    assert_eq!(
        c.events.definition(SANTA).map(|d| d.module),
        Some(EventModuleKind::BossTime)
    );
    assert!(
        c.events
            .is_thunderbreath_group("L_IsleOfConquest_Revize/time_boss_23")
    );
    for group in [
        "L_Narungard/santa",
        "L_IsleOfConquest_Revize/level",
        "L_KalebDungeon/arena",
        "L_Dorion/level",
    ] {
        assert!(!c.events.is_thunderbreath_group(group), "{group}");
    }
}
