//! The calendar and room events (K77, approved list K82): their definitions, the schedules of the
//! calendar (14g `content.event_calendar`, DT_EventCalender; seeded **disabled**, decision 6) and the
//! rewards of their placed rooms (`rewards.rs`). Pure.
//!
//! An event is one row of [`EVENTS`]: adding an event later (a researched room, K82) is one more row
//! there; its schedules come from the calendar rows that name it, its rewards from its room alone.

use std::collections::BTreeMap;

use ro_protocol::enums::ItemFlag;
use serde_json::{Map, Value};

use super::events::{
    CONFIGURATION_VERSION, DEFAULT_PRIORITY, EventSeed, MISSED_SKIP, RUN_MODE_ATTACH,
    empty_schedule,
};
use super::export::LevelSpawners;
use super::rewards::rewards;
use super::rooms::EventRoom;
use super::rows::{EventDefinition, EventReward, EventSchedule, Provenance, RowStatus};
use super::seed::Context;
use super::settings::{self, Settings};
use crate::extract::EnumCatalog;

/// One row of 14g `content.event_calendar`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarRow {
    pub event_key: String,
    pub event_name: String,
    pub event_day: i32,
    pub event_hour: String,
    pub event_minute: String,
    pub need_level: String,
}

/// World creates instances of the zone for a run (K12).
const RUN_MODE_INSTANCE: &str = "instance";
const ROOM_TYPE_ENUM: &str = "EEVTRoomType";
const KIND_DAILY: &str = "daily";
const KIND_WEEKLY: &str = "weekly";
const KIND_ONCE: &str = "once";
const KIND_INTERVAL: &str = "interval";
const CHANNEL_SCOPE_ALL: &str = "all";
/// `EventDay` 0 = every day; 1..7 = one weekday (1 = Monday assumed, event_schedule.md open question 2).
const EVERY_DAY: i32 = 0;
const DAYS_PER_WEEK: i32 = 7;
const HOURS_PER_DAY: i32 = 24;
const MINUTES_PER_HOUR: i32 = 60;
/// The configuration key of the number of pool draws (event_definition.md `configuration`).
const COMPLETION_REWARD_COUNT: &str = "completion_reward_count";

/// An event of the approved list.
#[derive(Debug)]
pub struct EventSpec {
    pub event_id: i32,
    pub code: &'static str,
    /// The client's name: the calendar `EventName`, else as listed (K82).
    pub name: &'static str,
    pub module: &'static str,
    pub run_mode: &'static str,
    /// `EEVTRoomType` member; `None` for events without a room.
    pub room_type: Option<&'static str>,
    /// The level whose 14f `zone_map` zone hosts the event; also the level of its room. `None` =
    /// server-wide.
    pub level: Option<&'static str>,
    pub has_room: bool,
    /// The calendar `EventName` of its schedules.
    pub calendar_name: Option<&'static str>,
    /// Its calendar schedules are switched on: the decision that says so. `None` = seeded disabled.
    pub schedules_on: Option<&'static str>,
    /// Its calendar schedules open the registration so many minutes before the start, with the reason; `None` = the
    /// server's `EventRegistrationLeadMinutes`.
    pub registration_lead: Option<(i32, &'static str)>,
    /// `duration_minutes` from the room's `EventEndTime`.
    pub duration_from_room: bool,
    /// `winning_score` from the room's `WinningScore`.
    pub score_from_room: bool,
    /// Where the name comes from, for `row_basis`.
    pub name_source: &'static str,
    /// Values from outside the room (K83), all guessed: the lowest level when no
    /// calendar row gives the range, a fixed running time and preparation when no room gives them.
    pub minimum_level: Option<i32>,
    pub duration_minutes: Option<i32>,
    pub preparation_minutes: Option<i32>,
    /// A single dated start (`once` schedule, seeded disabled), RFC 3339 with offset.
    pub once_start: Option<&'static str>,
    /// A daily start the calendar does not have, minutes after midnight, with its source (seeded disabled unless
    /// [`Self::schedules_on`] switches the event's schedules on).
    pub daily_start: Option<(i16, &'static str)>,
    /// A start that repeats every so many minutes from a first one (an `interval` schedule), switched on by a decision.
    pub interval_start: Option<IntervalStart>,
    /// The source of these values, for `row_basis`; empty when there are none.
    pub research_source: &'static str,
    /// What the room does not say (`settings.rs`); `None` = nothing is known beyond the room.
    pub settings: Option<&'static Settings>,
}

/// Where the values of the researched rooms (K83) stand. None of them rests on the player guide (K220
/// (4)): a value without another source is absent, and the rewards of these rooms are open (G-P7-10).
const SOURCE_KALEB: &str =
    "the lowest level of its difficulties in the client (DT_DungeonInfoDB, zone 9000)";
const SOURCE_SOLO: &str = "official patch notes 2.0.0: Land of Despair opens at level 55 (that L_SoloDungeon hosts it is not proven)";
const SOURCE_SVALAND: &str =
    "the lowest level of its difficulties in the client (DT_DungeonInfoDB, zone 8500)";
const SOURCE_CASTLE: &str = "official patch notes 12.0.1 (https://www.riseonlineworld.com/en/patch-notes/12-0-1-patch-notes): 60 minutes, first war of the new form on 2026-01-03, the defender holds the Monument for 30 minutes (no column holds it); the hour 21:30 from the official event calendar, 10 minutes of preparation from the official event thread F 20959";

/// The provisional number of Death Valley's Deathmatch mode (K410 (16)).
pub(super) const DEATH_VALLEY_DEATHMATCH_EVENT: i32 = -110;
/// Where the rules of Death Valley's Deathmatch mode stand (K410 (16)).
const SOURCE_DEATH_VALLEY: &str = "the official guide F 20151 (forum.riseonlineworld.com, Deathmatch, 2026 layout): no fixed hour, announced when it opens; entry by the teleport gate; the first spawn lies dead and a class is chosen in the Deathmatch menu; prepared builds; no monsters or gathering; quest turn-in, bank, trade, the AH inbox, deleting, shop purchases, resets and dismantling closed; premium effects off";

/// The fields every event of the K77 list leaves at their default.
pub const BASE: EventSpec = EventSpec {
    event_id: 0,
    code: "",
    name: "",
    module: "",
    run_mode: RUN_MODE_INSTANCE,
    room_type: None,
    level: None,
    has_room: false,
    calendar_name: None,
    schedules_on: None,
    registration_lead: None,
    duration_from_room: false,
    score_from_room: false,
    name_source: "",
    minimum_level: None,
    duration_minutes: None,
    preparation_minutes: None,
    once_start: None,
    daily_start: None,
    interval_start: None,
    research_source: "",
    settings: None,
};

/// A start that repeats from a first one (`interval` schedule, `valid_from` its anchor), switched on.
#[derive(Debug, Clone, Copy)]
pub struct IntervalStart {
    /// The first start, RFC 3339 with offset.
    pub first: &'static str,
    /// Between two starts, minutes.
    pub interval_minutes: i32,
    /// The decision that switches it on, with its source, for `row_basis`.
    pub basis: &'static str,
}

/// K409 (6): the castle war every two weeks at the official 21:30 (UTC+3); the week of the first war is guessed.
pub const CASTLE_WAR_EVERY_TWO_WEEKS: IntervalStart = IntervalStart {
    first: "2027-01-09T21:30:00+03:00",
    interval_minutes: 14 * 24 * 60,
    basis: "K409 (6) (user, 2026-12-29): every two weeks at the official 21:30 (official events page and forum thread 20959: Saturday 21:30 every two weeks; PN 10.0.6: every two weeks); the week of the first war, Saturday 9 Jan 2027, is guessed",
};

const CALENDAR: &str = "DT_EventCalender EventName";
/// K409 (4): the verified official schedules of the team wars are switched on (supersedes K64 D6 for them).
pub(super) const SCHEDULES_ON_K409: &str = "K409 (4)";
/// K409 (10): the registration opens 4 minutes before the start (replaces our 10; `guessed`, no official text).
pub(super) const REGISTRATION_LEAD_K409: (i32, &str) = (
    4,
    "registration 4 minutes before the start (K409 (10), the user's decision; no official text gives it, guessed)",
);
/// 19:00.
const SNOWBALL_START_MINUTE: i16 = 1140;
/// The decision that switches the official schedules of the room events on.
pub(super) const OFFICIAL_SCHEDULES_ON: &str = "K409 (4)";
/// K409 (10): the registration of an event opens 4 minutes before its start (the guide's join window, guessed).
pub(super) const REGISTRATION_LEAD: (i32, &str) = (
    4,
    "K409 (10): the registration opens 4 minutes before the start (the guide's join window; no official text gives it)",
);
/// 18:00: the second death match profile of K409 (5).
pub(super) const DEATHMATCH_LEVEL_85_START_MINUTE: i16 = 1080;
/// The source of the death match's 18:00 round; migration content/0970 writes the same row into a database that was
/// seeded before.
pub(super) const DEATHMATCH_LEVEL_85_ROUND: &str = "K409 (5): the death match keeps two profiles, the level 65 set at 17:00 (the calendar's round, schedule_levels) and the level 85 set at 18:00 (this round, the event's character_level); either may be switched off";
/// The source of the snowball mode's hour; migration content/0542 writes the same row into a database that was
/// seeded before.
const NEW_YEAR_2027: &str = "patch 17.0.0: Death Match in snowball mode, daily at 19:00 during the New Year event; seeded disabled";

/// The approved lists: K77/K82 (task-14h-seed-report.md section 1) and the researched rooms of K83
/// (every value guessed, the source in `research_source`).
pub const EVENTS: [EventSpec; 20] = [
    EventSpec {
        event_id: -5,
        code: "crystal_fortress_war",
        name: "Crystal Fortress War",
        module: "team_war",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("CrystalFortress"),
        level: Some("/Game/Maps/CrystalFortress/L_CrystalFortress"),
        has_room: true,
        calendar_name: Some("Crystal Fortress War"),
        // Migration content/0960 does the same in a database that was seeded before.
        schedules_on: Some(SCHEDULES_ON_K409),
        registration_lead: Some(REGISTRATION_LEAD_K409),
        duration_from_room: true,
        score_from_room: true,
        name_source: CALENDAR,
        settings: Some(&settings::CRYSTAL_FORTRESS_WAR),
        ..BASE
    },
    EventSpec {
        event_id: -6,
        code: "blood_valley",
        name: "Blood Valley",
        module: "team_war",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("BloodValley"),
        level: Some("/Game/Maps/BloodValley/L_BloodValley"),
        has_room: true,
        calendar_name: Some("Blood Valley"),
        // Migration content/0960 does the same in a database that was seeded before.
        schedules_on: Some(SCHEDULES_ON_K409),
        registration_lead: Some(REGISTRATION_LEAD_K409),
        duration_from_room: true,
        score_from_room: true,
        name_source: CALENDAR,
        settings: Some(&settings::BLOOD_VALLEY),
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
        // Migration content/0543 does the same in a database that was seeded before.
        schedules_on: Some("K247 (1)"),
        duration_from_room: false,
        score_from_room: false,
        name_source: CALENDAR,
        ..BASE
    },
    EventSpec {
        event_id: -8,
        code: "mount_race",
        name: "Mount Race",
        module: "mount_race",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("MountRace"),
        level: Some("/Game/Maps/MountRace/L_MountRace"),
        has_room: true,
        calendar_name: Some("Mount Race"),
        // Migration content/0970 does the same in a database that was seeded before.
        schedules_on: Some(OFFICIAL_SCHEDULES_ON),
        registration_lead: Some(REGISTRATION_LEAD),
        // K88: the client class default `EventEndTime(DK)` = 30 minutes
        duration_from_room: true,
        score_from_room: false,
        name_source: CALENDAR,
        settings: Some(&settings::MOUNT_RACE),
        ..BASE
    },
    EventSpec {
        event_id: -9,
        code: "inferno_temple",
        name: "Inferno Temple",
        module: "team_war",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("InfernoTemple"),
        level: Some("/Game/Maps/Inferno/L_InfernoTemple"),
        has_room: true,
        calendar_name: Some("Inferno Temple"),
        // K409 (4): the official 08:00 and 20:30 (EV, GL, F 18698); migration content/0966 does the same in a database
        // that was seeded before.
        schedules_on: Some("K409 (4)"),
        duration_from_room: true,
        score_from_room: true,
        name_source: CALENDAR,
        settings: Some(&settings::INFERNO_TEMPLE),
        ..BASE
    },
    EventSpec {
        event_id: -10,
        code: "deathmatch",
        name: "Deathmatch",
        module: "deathmatch",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("Deathmatch"),
        level: Some("/Game/Maps/Deathmatch/MAP/L_DeathMatch"),
        has_room: true,
        calendar_name: Some("Deathmatch"),
        // Migration content/0970 does the same in a database that was seeded before.
        schedules_on: Some(OFFICIAL_SCHEDULES_ON),
        registration_lead: Some(REGISTRATION_LEAD),
        daily_start: Some((DEATHMATCH_LEVEL_85_START_MINUTE, DEATHMATCH_LEVEL_85_ROUND)),
        duration_from_room: true,
        score_from_room: true,
        name_source: CALENDAR,
        settings: Some(&settings::DEATHMATCH),
        ..BASE
    },
    EventSpec {
        event_id: -11,
        code: "sevenfold",
        name: "Sevenfold",
        module: "sevenfold",
        run_mode: RUN_MODE_ATTACH,
        room_type: None,
        level: Some("/Game/Maps/SevenFold/L_SevenFold"),
        has_room: false,
        calendar_name: Some("Sevenfold"),
        duration_from_room: false,
        score_from_room: false,
        name_source: CALENDAR,
        settings: Some(&settings::SEVENFOLD),
        ..BASE
    },
    EventSpec {
        event_id: -12,
        code: "snowball_war",
        name: "Snowball War",
        module: "deathmatch",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("SnowballWar"),
        level: Some("/Game/Maps/Deathmatch/MAP/L_SnowBall"),
        has_room: true,
        calendar_name: None,
        duration_from_room: true,
        score_from_room: true,
        name_source: "EEVTRoomType::SnowballWar (no client event name)",
        daily_start: Some((SNOWBALL_START_MINUTE, NEW_YEAR_2027)),
        settings: Some(&settings::SNOWBALL_WAR),
        ..BASE
    },
    EventSpec {
        event_id: -13,
        code: "abandoners_cave_dungeon",
        name: "Abandoners Cave",
        module: "dungeon",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("SoloDungeon"),
        level: Some("/Game/Maps/AbondenersCave/MAP/L_AbondenersCaveDungeon"),
        has_room: true,
        calendar_name: None,
        duration_from_room: true,
        score_from_room: false,
        name_source: "14f content.zone_definition 17500",
        settings: Some(&settings::ABANDONERS_CAVE),
        ..BASE
    },
    EventSpec {
        event_id: -14,
        code: "lava_dungeon",
        name: "Arachne's Den",
        module: "dungeon",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("SoloDungeon"),
        level: Some("/Game/Maps/LavaDungeon/L_LavaDungeon"),
        has_room: true,
        calendar_name: None,
        duration_from_room: true,
        score_from_room: false,
        name_source: "14f content.zone_definition 16500",
        settings: Some(&settings::ARACHNES_DEN),
        ..BASE
    },
    EventSpec {
        event_id: -15,
        code: "swamp_dungeon",
        name: "Darkness Cavern",
        module: "dungeon",
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("SoloDungeon"),
        level: Some("/Game/Maps/SwampDungeon/L_SwampDungeon"),
        has_room: true,
        calendar_name: None,
        duration_from_room: true,
        score_from_room: false,
        name_source: "14f content.zone_definition 17000",
        settings: Some(&settings::DARKNESS_CAVERN),
        ..BASE
    },
    EventSpec {
        event_id: -16,
        code: "party_arena_8v8",
        name: "8v8 Arena",
        module: "team_war",
        level: Some("/Game/Maps/8v8/L_8v8Arena"),
        has_room: true,
        duration_from_room: true,
        score_from_room: true,
        name_source: "the level name L_8v8Arena and item 810415900 (\"Melee 8v8 Tournament\")",
        ..BASE
    },
    EventSpec {
        event_id: -17,
        code: "clan_boss",
        name: "Clan Boss",
        module: "dungeon",
        room_type: Some("ClanBoss"),
        level: Some("/Game/Maps/ClanBoss/L_ClanBoss"),
        has_room: true,
        duration_from_room: true,
        name_source: "14f content.zone_definition 8000",
        settings: Some(&settings::CLAN_BOSS),
        ..BASE
    },
    EventSpec {
        event_id: -18,
        code: "clan_dungeon",
        name: "Clan Dungeon",
        module: "dungeon",
        room_type: Some("ClanDungeon"),
        level: Some("/Game/Maps/ClanDungeon/L_ClanDungeon"),
        has_room: true,
        duration_from_room: true,
        name_source: "EEVTRoomType::ClanDungeon and the level L_ClanDungeon",
        settings: Some(&settings::DRAGONS_LAIR),
        ..BASE
    },
    EventSpec {
        event_id: -19,
        code: "kaleb_dungeon",
        name: "Kaleb's Dungeon",
        module: "dungeon",
        room_type: Some("KalebDungeon"),
        level: Some("/Game/Maps/KalebDungeon/L_KalebDungeon"),
        has_room: true,
        duration_from_room: true,
        name_source: "14f content.zone_definition 9000",
        minimum_level: Some(80),
        research_source: SOURCE_KALEB,
        settings: Some(&settings::KALEBS_DUNGEON),
        ..BASE
    },
    EventSpec {
        event_id: -20,
        code: "solo_dungeon",
        name: "Solo Dungeon",
        module: "dungeon",
        room_type: Some("SoloDungeon"),
        level: Some("/Game/Maps/L_SoloDungeon"),
        has_room: true,
        duration_from_room: true,
        name_source: "EEVTRoomType::SoloDungeon and the level L_SoloDungeon",
        minimum_level: Some(55),
        research_source: SOURCE_SOLO,
        settings: Some(&settings::SOLO_DUNGEON),
        ..BASE
    },
    EventSpec {
        event_id: -21,
        code: "svaland_dungeon",
        name: "Svaland",
        module: "dungeon",
        room_type: Some("SvalandDungeon"),
        level: Some("/Game/Maps/Svaland/L_Svaland"),
        has_room: true,
        duration_from_room: true,
        name_source: "14f content.zone_definition 8500",
        minimum_level: Some(80),
        research_source: SOURCE_SVALAND,
        settings: Some(&settings::SVALAND),
        ..BASE
    },
    EventSpec {
        event_id: -22,
        code: "mage_tournament",
        name: "Mage Tournament",
        module: "team_war",
        level: Some("/Game/Maps/Deathmatch/MAP/L_MageTournement"),
        has_room: true,
        duration_from_room: true,
        score_from_room: true,
        name_source: "14f content.zone_definition -2 and the room class EventRoom_MageTournement_C",
        ..BASE
    },
    EventSpec {
        event_id: -23,
        code: "castle_defence_war",
        name: "Castle Defence War",
        module: "castle_war",
        // K399 (1): a room of its own on its level of zone 5000 (content 0921).
        run_mode: RUN_MODE_INSTANCE,
        room_type: Some("CastleDefenseWar"),
        level: Some("/Game/Maps/CastleDefenceWar/L_CastleDefenceWar"),
        name_source: "EEVTRoomType::CastleDefenseWar and 14f content.zone_definition -4",
        duration_minutes: Some(60),
        preparation_minutes: Some(10),
        once_start: Some("2026-01-03T21:30:00+03:00"),
        interval_start: Some(CASTLE_WAR_EVERY_TWO_WEEKS),
        research_source: SOURCE_CASTLE,
        settings: Some(&settings::CASTLE_DEFENCE_WAR),
        ..BASE
    },
    // K410 (16): Death Valley's Deathmatch mode, an operator's event without a schedule; migration content/0971 writes
    // the same row into a database that was seeded before.
    EventSpec {
        event_id: DEATH_VALLEY_DEATHMATCH_EVENT,
        code: "death_valley_deathmatch",
        name: "Death Valley Deathmatch",
        module: "deathmatch",
        run_mode: RUN_MODE_ATTACH,
        level: Some("/Game/Maps/DeathValley/L_IsleOfConquest_Revize"),
        name_source: "the official guide F 20151 (the Death Valley mode of the Deathmatch)",
        research_source: SOURCE_DEATH_VALLEY,
        settings: Some(&settings::DEATH_VALLEY_DEATHMATCH),
        ..BASE
    },
];

/// The definitions, calendar schedules and rewards of the events of `context.room_events` ([`EVENTS`]), and the errors (events or calendar
/// rows that are skipped).
pub fn room_events(levels: &[LevelSpawners], context: &Context) -> (EventSeed, Vec<String>) {
    let mut seed = EventSeed::default();
    let mut errors = Vec::new();
    let mut calendar: BTreeMap<&str, Vec<&CalendarRow>> = BTreeMap::new();
    for row in &context.calendar {
        if context
            .room_events
            .iter()
            .any(|e| e.calendar_name == Some(row.event_name.as_str()))
        {
            calendar
                .entry(row.event_name.as_str())
                .or_default()
                .push(row);
        } else {
            errors.push(format!(
                "calendar row {} ({}): no event definition names it (room_events.rs EVENTS); not seeded",
                row.event_key, row.event_name
            ));
        }
    }
    for spec in context.room_events {
        let rows: &[&CalendarRow] = spec
            .calendar_name
            .and_then(|name| calendar.get(name))
            .map_or(&[], Vec::as_slice);
        match event(spec, rows, levels, context) {
            Ok((definition, schedules, room)) => {
                seed.definitions.push(definition);
                seed.schedules.extend(schedules);
                let outcome = rewards(spec.event_id, room, context);
                seed.rewards.extend(outcome.rows);
                errors.extend(outcome.errors);
            }
            Err(reason) => errors.push(format!(
                "event {} ({}): {reason}; the event, its schedules and rewards are not seeded",
                spec.code, spec.event_id
            )),
        }
    }
    if !context.room_events.is_empty() {
        seed.rewards.extend(hunting_race_prizes(context));
    }
    (seed, errors)
}

/// The weekly hunting race, which migration content/0544 writes (K233, K247 (3)).
pub(super) const HUNTING_RACE_EVENT: i32 = -36;

/// The prizes of the weekly hunting race (K247 (3)), whose event migration content/0544 writes; it writes these rows
/// too where the items were imported before.
fn hunting_race_prizes(context: &Context) -> Vec<EventReward> {
    const EVENT: i32 = HUNTING_RACE_EVENT;
    const ROYAL_CHEST: i32 = 385_054_000;
    // K304 (4): the prizes cannot be traded (`ItemFlag::ItemFlagNotTrade`).
    const NOT_TRADE: i16 = ItemFlag::ItemFlagNotTrade as i16;
    if !context.known_items.contains(&ROYAL_CHEST) {
        return Vec::new();
    }
    [(1_i16, 3), (2, 2), (3, 1)]
        .into_iter()
        .map(|(place, amount)| EventReward {
            event_id: EVENT,
            reward_number: place,
            result: "any".to_owned(),
            gift_group: None,
            difficulty: None,
            minimum_gear_score: None,
            maximum_gear_score: None,
            minimum_rank: Some(place),
            maximum_rank: Some(place),
            item_id: ROYAL_CHEST,
            amount,
            duration: 0,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: NOT_TRADE,
            drop_rate: None,
            rune_details: None,
            is_enabled: true,
            provenance: Provenance::new(
                RowStatus::Guessed,
                "K247 (3): prizes of the weekly hunting race for the first three; K304 (4): not tradeable",
            ),
        })
        .collect()
}

type Built<'l> = (
    EventDefinition,
    Vec<EventSchedule>,
    Option<(&'l str, &'l EventRoom)>,
);

fn event<'l>(
    spec: &EventSpec,
    calendar: &[&CalendarRow],
    levels: &'l [LevelSpawners],
    context: &Context,
) -> Result<Built<'l>, String> {
    let zone_id = match spec.level {
        Some(level) => {
            let zones = context
                .zone_levels
                .get(level)
                .ok_or_else(|| format!("{level} has no row in content.zone_map"))?;
            match zones.iter().collect::<Vec<_>>().as_slice() {
                [zone] => Some(**zone),
                _ => {
                    return Err(format!(
                        "{level} belongs to several zones in content.zone_map"
                    ));
                }
            }
        }
        None => None,
    };
    let room = if spec.has_room {
        let level = spec.level.ok_or("an event with a room needs a level")?;
        let rooms: Vec<(&str, &EventRoom)> = levels
            .iter()
            .filter(|l| l.level_path == level)
            .flat_map(|l| l.rooms.iter().map(move |r| (l.level_path.as_str(), r)))
            .collect();
        match rooms.as_slice() {
            [room] => Some(*room),
            _ => return Err(format!("{level} has {} event rooms, not one", rooms.len())),
        }
    } else {
        None
    };
    let room_type = match spec.room_type {
        Some(member) => {
            let catalog = EnumCatalog::get()?;
            let value = catalog.value(ROOM_TYPE_ENUM, &format!("{ROOM_TYPE_ENUM}::{member}"))?;
            Some(i16::try_from(value).map_err(|_| format!("room type {value} out of range"))?)
        }
        None => None,
    };
    let levels_range = level_range(calendar)?;
    let settings = spec.settings;
    let mut configuration: Map<String, Value> = match settings {
        Some(settings) => {
            serde_json::from_str(settings.configuration).map_err(|e| format!("settings.rs: {e}"))?
        }
        None => Map::new(),
    };
    for later in settings.map_or(&[][..], |settings| settings.later) {
        let added: Map<String, Value> =
            serde_json::from_str(later.configuration).map_err(|e| format!("settings.rs: {e}"))?;
        configuration.extend(added);
        for key in later.removes {
            configuration.remove(*key);
        }
    }
    if let Some((_, room)) = room
        && let (Some(pool), Some(draws)) = (&room.pool, room.pool_draws)
        && !pool.gifts.is_empty()
    {
        configuration.insert(COMPLETION_REWARD_COUNT.to_owned(), Value::from(draws));
    }
    let room_text = room.map_or_else(String::new, |(level, r)| {
        let time = match (spec.duration_from_room, r.end_time_source) {
            (true, Some((member, placed))) => format!(
                ", running time from {member}{}",
                if placed { "" } else { " (class default)" }
            ),
            _ => String::new(),
        };
        format!("; room {level}:{} ({}){time}", r.name, r.class)
    });
    let definition = EventDefinition {
        event_id: spec.event_id,
        code: spec.code.to_owned(),
        name: spec.name.to_owned(),
        module: spec.module.to_owned(),
        room_type,
        zone_id,
        run_mode: spec.run_mode.to_owned(),
        minimum_level: settings
            .and_then(|s| s.later.iter().rev().find_map(|l| l.minimum_level))
            .or(levels_range.map_or(spec.minimum_level, |(minimum, _)| Some(minimum))),
        maximum_level: levels_range.map(|(_, maximum)| maximum),
        minimum_battle_point: settings.and_then(|s| s.minimum_battle_point),
        duration_minutes: room
            .filter(|_| spec.duration_from_room)
            .and_then(|(_, r)| r.end_time_minutes)
            .or(spec.duration_minutes)
            .or(settings.and_then(|s| s.duration_minutes)),
        preparation_minutes: spec
            .preparation_minutes
            .or(settings.and_then(|s| s.preparation_minutes)),
        pause_minutes: None,
        winning_score: settings.and_then(|s| s.winning_score).or(room
            .filter(|_| spec.score_from_room)
            .map(|(_, r)| r.winning_score)),
        priority: DEFAULT_PRIORITY,
        exclusive_group: None,
        rule_override: Map::new(),
        configuration,
        configuration_version: CONFIGURATION_VERSION,
        is_enabled: true,
        provenance: Provenance::new(
            RowStatus::Guessed,
            format!(
                "{}: provisional event number (decision 7); name from {}; zone from content.zone_map{}{}; module and run mode are design choices{}{}",
                if spec.research_source.is_empty() {
                    "K77/K82"
                } else {
                    "K83"
                },
                spec.name_source,
                spec.level.map_or_else(String::new, |l| format!(" of {l}")),
                room_text,
                if spec.research_source.is_empty() {
                    String::new()
                } else {
                    format!("; researched (guessed): {}", spec.research_source)
                },
                settings.map_or_else(String::new, |s| {
                    let later: String = s.later.iter().map(|l| format!("; {}", l.basis)).collect();
                    format!("; {}{later}", s.basis)
                })
            ),
        ),
    };
    let mut schedules = calendar
        .iter()
        .enumerate()
        .map(|(index, row)| schedule(spec, index, row))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(start) = spec.once_start {
        schedules.push(once(spec, schedules.len(), start)?);
    }
    if let Some(interval) = spec.interval_start {
        schedules.push(interval_schedule(spec, schedules.len(), interval)?);
    }
    if let Some((minute, source)) = spec.daily_start {
        let number = i16::try_from(schedules.len().saturating_add(1)).map_err(|e| e.to_string())?;
        let basis = match (spec.schedules_on, spec.registration_lead) {
            (Some(decision), Some((_, lead))) => format!("{source}; on ({decision}); {lead}"),
            (Some(decision), None) => format!("{source}; on ({decision})"),
            (None, _) => source.to_owned(),
        };
        schedules.push(EventSchedule {
            event_id: spec.event_id,
            schedule_number: number,
            kind: KIND_DAILY.to_owned(),
            start_minute_of_day: Some(minute),
            registration_lead_minutes: spec.registration_lead.map(|(minutes, _)| minutes),
            channel_scope: CHANNEL_SCOPE_ALL.to_owned(),
            missed_start: MISSED_SKIP.to_owned(),
            is_enabled: spec.schedules_on.is_some(),
            ..empty_schedule(Provenance::new(RowStatus::Guessed, basis))
        });
    }
    Ok((definition, schedules, room))
}

/// The single dated start of a researched event as a disabled `once` schedule.
fn once(spec: &EventSpec, index: usize, start: &str) -> Result<EventSchedule, String> {
    let at = start
        .parse::<jiff::Timestamp>()
        .map_err(|e| format!("start {start}: {e}"))?;
    let number = i16::try_from(index.saturating_add(1)).map_err(|e| e.to_string())?;
    Ok(EventSchedule {
        event_id: spec.event_id,
        schedule_number: number,
        kind: KIND_ONCE.to_owned(),
        start_at_seconds: Some(at.as_second()),
        channel_scope: CHANNEL_SCOPE_ALL.to_owned(),
        missed_start: MISSED_SKIP.to_owned(),
        is_enabled: false,
        ..empty_schedule(Provenance::new(
            RowStatus::Guessed,
            format!(
                "K83: the only dated start found ({start}); its recurrence is unknown; seeded disabled; {}",
                spec.research_source
            ),
        ))
    })
}

/// A repeating start of a researched event as an `interval` schedule, switched on by its decision.
fn interval_schedule(
    spec: &EventSpec,
    index: usize,
    interval: IntervalStart,
) -> Result<EventSchedule, String> {
    let first = interval
        .first
        .parse::<jiff::Timestamp>()
        .map_err(|e| format!("first start {}: {e}", interval.first))?;
    let number = i16::try_from(index.saturating_add(1)).map_err(|e| e.to_string())?;
    Ok(EventSchedule {
        event_id: spec.event_id,
        schedule_number: number,
        kind: KIND_INTERVAL.to_owned(),
        valid_from_seconds: Some(first.as_second()),
        interval_minutes: Some(interval.interval_minutes),
        channel_scope: CHANNEL_SCOPE_ALL.to_owned(),
        missed_start: MISSED_SKIP.to_owned(),
        is_enabled: true,
        ..empty_schedule(Provenance::new(RowStatus::Guessed, interval.basis))
    })
}

/// The level range of the calendar rows (`NeedLevel` `min-max`); all rows must agree.
fn level_range(calendar: &[&CalendarRow]) -> Result<Option<(i32, i32)>, String> {
    let mut range = None;
    for row in calendar {
        let parsed = row
            .need_level
            .split_once('-')
            .and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?)))
            .filter(|(a, b)| a <= b)
            .ok_or_else(|| {
                format!(
                    "calendar row {}: NeedLevel `{}` is not min-max",
                    row.event_key, row.need_level
                )
            })?;
        if range.is_some_and(|r| r != parsed) {
            return Err(format!(
                "calendar row {}: NeedLevel `{}` differs from the other rows of the event",
                row.event_key, row.need_level
            ));
        }
        range = Some(parsed);
    }
    Ok(range)
}

/// Calendar rows whose hour the official text corrects: key, hour, minute, why. The user's decision K302 (4)
/// takes the official hour where the client's calendar and the official text differ.
const HOUR_CORRECTIONS: [(&str, i32, i32, &str); 1] = [(
    "LuckyEvent",
    14,
    0,
    "K302 (4): the first Lucky Draw is at 14:00 (PN 3.2.3 and the official events page); the client's 14:30 has no official support",
)];

/// Calendar rows whose weekday the official texts correct: (row key, `EventDay` 1 = Monday .. 7 = Sunday, why). The
/// second Sevenfold of the client (day 6, Saturday 00:00) runs on Sunday 00:00, after Saturday's Global Death Valley.
pub(super) const DAY_CORRECTIONS: [(&str, i32, &str); 1] = [(
    "Sevenfold2",
    7,
    "official: the second Sevenfold starts on Sunday 00:00, after Saturday's Global Death Valley (forum F 21627, edited 15 Dec 2026); the client's day 6 (Saturday) is older",
)];

/// One calendar row as a schedule, disabled unless a decision switched the event on. A start missed while the
/// server was down is skipped (K299 (1): a war that fell due during an outage is not held after it, the week's
/// run is lost).
fn schedule(spec: &EventSpec, index: usize, row: &CalendarRow) -> Result<EventSchedule, String> {
    let at = |what: &str| format!("calendar row {}: {what}", row.event_key);
    let hour: i32 = row
        .event_hour
        .parse()
        .ok()
        .filter(|h| (0..HOURS_PER_DAY).contains(h))
        .ok_or_else(|| at(&format!("EventHour `{}` is no hour", row.event_hour)))?;
    let minute: i32 = row
        .event_minute
        .parse()
        .ok()
        .filter(|m| (0..MINUTES_PER_HOUR).contains(m))
        .ok_or_else(|| at(&format!("EventMinute `{}` is no minute", row.event_minute)))?;
    let (hour, minute, corrected) = match HOUR_CORRECTIONS
        .iter()
        .find(|(key, ..)| *key == row.event_key)
    {
        Some((_, hour, minute, why)) => (*hour, *minute, format!("; {why}")),
        None => (hour, minute, String::new()),
    };
    let start = i16::try_from(hour.saturating_mul(MINUTES_PER_HOUR).saturating_add(minute))
        .map_err(|e| at(&e.to_string()))?;
    let (event_day, corrected) = match DAY_CORRECTIONS
        .iter()
        .find(|(key, ..)| *key == row.event_key)
    {
        Some((_, day, why)) => (*day, format!("{corrected}; {why}")),
        None => (row.event_day, corrected),
    };
    let (kind, weekday_mask) = match event_day {
        EVERY_DAY => (KIND_DAILY, None),
        day if (1..=DAYS_PER_WEEK).contains(&day) => (KIND_WEEKLY, Some(1_i16 << (day - 1))),
        day => {
            return Err(at(&format!(
                "EventDay {day} is neither 0 nor a weekday 1..7"
            )));
        }
    };
    let number = i16::try_from(index.saturating_add(1)).map_err(|e| at(&e.to_string()))?;
    let state = spec.schedules_on.map_or_else(
        || "seeded disabled (decision 6)".to_owned(),
        |decision| format!("on ({decision})"),
    );
    let lead = spec
        .registration_lead
        .map_or_else(String::new, |(_, why)| format!("; {why}"));
    Ok(EventSchedule {
        event_id: spec.event_id,
        schedule_number: number,
        kind: kind.to_owned(),
        weekday_mask,
        start_minute_of_day: Some(start),
        channel_scope: CHANNEL_SCOPE_ALL.to_owned(),
        missed_start: MISSED_SKIP.to_owned(),
        registration_lead_minutes: spec.registration_lead.map(|(minutes, _)| minutes),
        is_enabled: spec.schedules_on.is_some(),
        calendar_event_key: Some(row.event_key.clone()),
        ..empty_schedule(Provenance::new(
            RowStatus::Guessed,
            format!(
                "content.event_calendar {} (DT_EventCalender, shown as GMT+3): EventDay {}, EventHour {}, EventMinute {}; EventDay 1 = Monday assumed; {state}{corrected}{lead}",
                row.event_key, row.event_day, row.event_hour, row.event_minute
            ),
        ))
    })
}
