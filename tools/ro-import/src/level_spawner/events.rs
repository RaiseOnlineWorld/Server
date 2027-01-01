//! The events the level export implies (`spawn_point.md` section 7, decision 3): one daily event per
//! level with time bosses (−1 … −3) and one server-wide hour-window event (−4). Pure.
//!
//! Event numbers are provisional negatives (decision 7, `event_definition.md`): Rise event numbers are
//! not in the client. Every value is `guessed`: the hours and delays of the time bosses are level
//! values the official server may replace (bossSpawner_C has IsLoadDB true by class default), and the
//! hour-window settings (`MMOServerGlobalSetting.GetBosTime`) are not in the client at all.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Map;

use super::export::{LevelSpawners, Spawner, Spawns, level_name};
use super::rows::{EventDefinition, EventReward, EventSchedule, EventSpawn, Provenance, RowStatus};
use super::seed::Context;

/// A time-boss event: the level whose `TimeBos` spawners it schedules, its provisional number and
/// code. One event per level (`event_definition.md` "Rows"); all three levels place Thunderbreath
/// 21001.
struct TimeBossEvent {
    level_name: &'static str,
    event_id: i32,
    code: &'static str,
}

const TIME_BOSS_EVENTS: [TimeBossEvent; 3] = [
    TimeBossEvent {
        level_name: "L_IsleOfConquest_Revize",
        event_id: -1,
        code: "thunderbreath_time_boss_isle",
    },
    TimeBossEvent {
        level_name: "L_DeathValleyClassic",
        event_id: -2,
        code: "thunderbreath_time_boss_classic",
    },
    TimeBossEvent {
        level_name: "L_65LVLMap",
        event_id: -3,
        code: "thunderbreath_time_boss_arden",
    },
];

/// The server-wide hour-window event (`GetBosTime` is one global window).
const HOUR_WINDOW_EVENT_ID: i32 = -4;
const HOUR_WINDOW_CODE: &str = "boss_hour_window";
const HOUR_WINDOW_NAME: &str = "Hour-window bosses";

/// Behaviour modules (`event_definition.module`).
const TIME_BOSS_MODULE: &str = "boss_time";
const HOUR_WINDOW_MODULE: &str = "boss_hour_window";
/// The event runs inside the live instances of its zone.
pub(super) const RUN_MODE_ATTACH: &str = "attach";
/// Rise's main-zone rule of the time and hour-window bosses.
const CHANNEL_SCOPE_MAIN: &str = "main";
const KIND_DAILY: &str = "daily";
const KIND_WINDOW: &str = "window";
const MISSED_RUN_IF_WITHIN: &str = "run_if_within";
pub(super) const MISSED_SKIP: &str = "skip";
/// The boss checks the hour every 10 s during the whole hour H, so it still spawns at H:59
/// (`event_schedule.md`, missed_start).
const TIME_BOSS_GRACE_MINUTES: i32 = 59;
/// K411 (21): Thunderbreath, the boss of every time-boss event, spawns only in the hour of 23:00 (official guide
/// F 16931, 2023-02-21; the user chose the forum over the level's other hours). A level's spawner at another hour
/// keeps its row, switched off.
const OFFICIAL_TIME_BOSS_HOUR: i16 = 23;
/// K411 (21): at any minute of that hour: a random delay of 1 s up to the whole hour.
const OFFICIAL_TIME_BOSS_DELAY_MINUTES: i32 = 60;
pub(super) const ACTION_ADD: &str = "add";
/// No override order chosen (`event_definition.priority`).
pub(super) const DEFAULT_PRIORITY: i16 = 0;
/// No module schema is registered yet; the configuration objects are empty.
pub(super) const CONFIGURATION_VERSION: i16 = 1;
const MINUTES_PER_HOUR: i16 = 60;
const HOURS_PER_DAY: i16 = 24;
/// The first schedule number of an event.
const FIRST_SCHEDULE: i16 = 1;

/// The event rows of the seed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EventSeed {
    pub definitions: Vec<EventDefinition>,
    pub schedules: Vec<EventSchedule>,
    pub spawns: Vec<EventSpawn>,
    pub rewards: Vec<EventReward>,
}

/// One `TimeBos` spawner, converted (decision 3).
#[derive(Debug, Clone, PartialEq)]
pub struct TimeBoss {
    pub level_path: String,
    /// The actor's `source_reference`.
    pub actor: String,
    /// trunc(RegTime).
    pub hour: i16,
    /// MaxRegTime, or 0 when RegTime equals MaxRegTime (Rise spawns at once then).
    pub random_delay_maximum_minutes: i32,
    pub regtime: f32,
    pub maximum_regtime: f32,
    pub group_code: String,
    event_id: i32,
    code: &'static str,
}

/// The conversion of one `TimeBos` spawner, or why it cannot be converted.
pub fn time_boss(level: &LevelSpawners, spawner: &Spawner) -> Result<TimeBoss, String> {
    let name = level_name(&level.level_path);
    let event = TIME_BOSS_EVENTS
        .iter()
        .find(|e| e.level_name == name)
        .ok_or_else(|| {
            format!("time boss in {name}, which has no provisional event number (events.rs TIME_BOSS_EVENTS)")
        })?;
    let Spawns::Slots(lists) = &spawner.spawns else {
        return Err("a time boss without SIDSlotAIList".to_owned());
    };
    let [list] = lists.as_slice() else {
        return Err("a time boss with more than one slot list".to_owned());
    };
    let [member] = list.as_slice() else {
        return Err("a time boss with more than one SlotAIInfo".to_owned());
    };
    let regtime = member.respawn_time_seconds;
    let maximum_regtime = member.maximum_respawn_time_seconds;
    let hour = whole(regtime.trunc())
        .filter(|h| (0..HOURS_PER_DAY).contains(h))
        .ok_or_else(|| format!("time boss RegTime {regtime} is no hour of the day"))?;
    let random_delay_maximum_minutes = if regtime.to_bits() == maximum_regtime.to_bits() {
        0
    } else {
        whole(maximum_regtime)
            .filter(|m| *m >= 0)
            .map(i32::from)
            .ok_or_else(|| {
                format!("time boss MaxRegTime {maximum_regtime} is no whole number of minutes")
            })?
    };
    Ok(TimeBoss {
        level_path: level.level_path.clone(),
        actor: spawner.source_reference.clone(),
        hour,
        random_delay_maximum_minutes,
        regtime,
        maximum_regtime,
        group_code: format!("{name}/time_boss_{hour:02}"),
        event_id: event.event_id,
        code: event.code,
    })
}

/// `value` as an `i16` if it is a whole number in range.
fn whole(value: f32) -> Option<i16> {
    if value.fract() != 0.0 || !value.is_finite() {
        return None;
    }
    let text = format!("{value:.0}");
    text.parse().ok()
}

/// The time-boss events with their schedules and spawn links, and the hour-window event for the
/// groups `(code, level_path)`.
pub fn time_boss_events(
    time_bosses: &[TimeBoss],
    hour_window_groups: &[(String, String)],
    context: &Context,
) -> EventSeed {
    let mut seed = EventSeed::default();
    let mut by_event: BTreeMap<i32, Vec<&TimeBoss>> = BTreeMap::new();
    for boss in time_bosses {
        by_event.entry(boss.event_id).or_default().push(boss);
    }
    // −1 first: descending provisional numbers
    for (_, mut bosses) in by_event.into_iter().rev() {
        bosses.sort_by(|a, b| a.hour.cmp(&b.hour).then_with(|| a.actor.cmp(&b.actor)));
        let Some(first) = bosses.first() else {
            continue;
        };
        let actors: Vec<&str> = bosses.iter().map(|b| b.actor.as_str()).collect();
        seed.definitions.push(EventDefinition {
            event_id: first.event_id,
            code: first.code.to_owned(),
            name: format!("Thunderbreath time boss ({})", level_name(&first.level_path)),
            module: TIME_BOSS_MODULE.to_owned(),
            room_type: None,
            zone_id: single_zone(context, &first.level_path),
            run_mode: RUN_MODE_ATTACH.to_owned(),
            minimum_level: None,
            maximum_level: None,
            minimum_battle_point: None,
            duration_minutes: None,
            preparation_minutes: None,
            pause_minutes: None,
            winning_score: None,
            priority: DEFAULT_PRIORITY,
            exclusive_group: None,
            rule_override: Map::new(),
            configuration: Map::new(),
            configuration_version: CONFIGURATION_VERSION,
            is_enabled: true,
            provenance: Provenance::new(
                RowStatus::Guessed,
                format!(
                    "level TimeBos spawners {} that the official server may replace (bossSpawner_C IsLoadDB class default true); provisional event number (decision 7)",
                    actors.join(", ")
                ),
            ),
        });
        let mut number = FIRST_SCHEDULE;
        let mut linked = BTreeSet::new();
        for boss in &bosses {
            let level = format!(
                "{}: RegTime {} -> daily at {:02}:00, MaxRegTime {} -> random delay; level values the official server may replace (IsLoadDB class default true)",
                boss.actor, boss.regtime, boss.hour, boss.maximum_regtime
            );
            let is_official = boss.hour == OFFICIAL_TIME_BOSS_HOUR;
            let (random_delay, provenance) = if is_official {
                (
                    OFFICIAL_TIME_BOSS_DELAY_MINUTES,
                    Provenance::new(
                        RowStatus::Verified,
                        format!(
                            "{level}; K411 (21): official guide F 16931 (2023-02-21), Thunderbreath spawns at a random minute between 23:00 and 00:00"
                        ),
                    ),
                )
            } else {
                (
                    boss.random_delay_maximum_minutes,
                    Provenance::new(
                        RowStatus::Guessed,
                        format!(
                            "{level}; switched off by K411 (21): Thunderbreath spawns only at 23:00 (official guide F 16931)"
                        ),
                    ),
                )
            };
            seed.schedules.push(EventSchedule {
                event_id: boss.event_id,
                schedule_number: number,
                kind: KIND_DAILY.to_owned(),
                start_minute_of_day: Some(boss.hour.saturating_mul(MINUTES_PER_HOUR)),
                random_delay_maximum_minutes: Some(random_delay),
                channel_scope: CHANNEL_SCOPE_MAIN.to_owned(),
                missed_start: MISSED_RUN_IF_WITHIN.to_owned(),
                missed_grace_minutes: Some(TIME_BOSS_GRACE_MINUTES),
                is_enabled: is_official,
                ..empty_schedule(provenance)
            });
            number = number.saturating_add(1);
            if linked.insert(boss.group_code.clone()) {
                seed.spawns.push(add_link(
                    boss.event_id,
                    &boss.group_code,
                    "the time-boss group spawns while its daily run is active (decision 3)",
                ));
            }
        }
    }
    if !hour_window_groups.is_empty() {
        let levels: Vec<&str> = hour_window_groups.iter().map(|(_, l)| l.as_str()).collect();
        seed.definitions.push(EventDefinition {
            event_id: HOUR_WINDOW_EVENT_ID,
            code: HOUR_WINDOW_CODE.to_owned(),
            name: HOUR_WINDOW_NAME.to_owned(),
            module: HOUR_WINDOW_MODULE.to_owned(),
            room_type: None,
            zone_id: None,
            run_mode: RUN_MODE_ATTACH.to_owned(),
            minimum_level: None,
            maximum_level: None,
            minimum_battle_point: None,
            duration_minutes: None,
            preparation_minutes: None,
            pause_minutes: None,
            winning_score: None,
            priority: DEFAULT_PRIORITY,
            exclusive_group: None,
            rule_override: Map::new(),
            configuration: Map::new(),
            configuration_version: CONFIGURATION_VERSION,
            is_enabled: true,
            provenance: Provenance::new(
                RowStatus::Guessed,
                format!(
                    "bossTimeSpawner_C of {}: one global window (MMOServerGlobalSetting.GetBosTime), whose settings are not in the client; provisional event number (decision 7)",
                    levels.join(", ")
                ),
            ),
        });
        seed.schedules.push(EventSchedule {
            event_id: HOUR_WINDOW_EVENT_ID,
            schedule_number: FIRST_SCHEDULE,
            kind: KIND_WINDOW.to_owned(),
            channel_scope: CHANNEL_SCOPE_MAIN.to_owned(),
            missed_start: MISSED_SKIP.to_owned(),
            is_enabled: false,
            ..empty_schedule(Provenance::new(
                RowStatus::Guessed,
                "GetBosTime hour window and cooldown are server settings not in the client: times NULL, disabled until observed (event-spawn-model.md case 3)",
            ))
        });
        for (code, _) in hour_window_groups {
            seed.spawns.push(add_link(
                HOUR_WINDOW_EVENT_ID,
                code,
                "the hour-window bosses of the level spawn while the window is open (event-spawn-model.md case 3)",
            ));
        }
    }
    seed
}

/// The only zone of the level in `zone_map`, else none.
fn single_zone(context: &Context, level_path: &str) -> Option<i32> {
    let zones = context.zone_levels.get(level_path)?;
    match zones.iter().collect::<Vec<_>>().as_slice() {
        [zone] => Some(**zone),
        _ => None,
    }
}

/// An `add` link without stages; the monsters stay when the run ends.
pub(super) fn add_link(event_id: i32, group: &str, basis: &str) -> EventSpawn {
    EventSpawn {
        event_id,
        spawn_group_code: group.to_owned(),
        action: ACTION_ADD.to_owned(),
        stage_from: None,
        stage_to: None,
        despawn_on_end: false,
        provenance: Provenance::new(RowStatus::Guessed, format!("server: new; {basis}")),
    }
}

/// A schedule with every optional column NULL; the caller sets the kind's columns.
pub(super) fn empty_schedule(provenance: Provenance) -> EventSchedule {
    EventSchedule {
        event_id: 0,
        schedule_number: FIRST_SCHEDULE,
        kind: String::new(),
        weekday_mask: None,
        start_minute_of_day: None,
        end_minute_of_day: None,
        start_at_seconds: None,
        valid_from_seconds: None,
        interval_minutes: None,
        interval_maximum_minutes: None,
        random_delay_maximum_minutes: None,
        duration_minutes: None,
        registration_lead_minutes: None,
        announcement_minutes_before_start: None,
        zone_id: None,
        channel_scope: String::new(),
        channel_number: None,
        missed_start: String::new(),
        missed_grace_minutes: None,
        is_enabled: true,
        calendar_event_key: None,
        provenance,
    }
}
