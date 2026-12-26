//! The events (Phase 7 Task 3): what an event is and which module runs it ([`definition`]), when it
//! starts ([`schedule`]), its typed settings ([`config`], [`bonus`]), what it pays ([`reward`]) and the dungeons
//! ([`dungeon`]). Loaded from `content.event_*` and `content.dungeon*`
//! (`docs/data/event-spawn-model.md`).
//!
//! The tables are operator data, so every row is checked here and the server does not start with a
//! wrong one: an unknown module, settings that do not fit the module, a schedule or a reward without
//! its event, an unknown item ([`EventProblem`]).

use std::collections::BTreeMap;

use ro_util::EventId;

use crate::zone::ZoneTable;
use crate::{ContentError, ItemTable};

pub mod bonus;
pub mod config;
pub mod definition;
pub mod dungeon;
pub mod reward;
pub mod schedule;

use definition::{EventDefinition, EventDefinitionRow};
use reward::{CalendarRewardRow, CalendarRewardTable, RewardRow, RewardTable};
use schedule::{EventSchedule, EventScheduleRow};

/// What is wrong with a row of the event tables.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EventProblem {
    /// `event_definition.module` names no module of this server.
    #[error("unknown module {0:?}")]
    UnknownModule(String),
    /// A text column holds none of its values.
    #[error("{column}: unknown value {value:?}")]
    UnknownText {
        /// The column.
        column: &'static str,
        /// The stored text.
        value: String,
    },
    /// The settings do not fit the module.
    #[error("configuration: {0}")]
    Configuration(String),
    /// The settings were written for another version of the module's settings.
    #[error("configuration_version {found}, this server reads {expected}")]
    ConfigurationVersion {
        /// The stored version.
        found: i16,
        /// [`config::CONFIGURATION_VERSION`].
        expected: i16,
    },
    /// `rule_override` is no object of zone rules that are on or off.
    #[error("rule_override: {0}")]
    RuleOverride(String),
    /// The settings name a level that `content.zone_map` does not give the event's zone.
    #[error("level {0:?} is no level of the event's zone")]
    UnknownLevel(String),
    /// The row names an event without a definition.
    #[error("event {0} has no definition")]
    UnknownEvent(i32),
    /// The row names a schedule the event does not have.
    #[error("the event has no schedule {0}")]
    UnknownSchedule(i16),
    /// The kind of the schedule or stage needs a column that is empty or out of range.
    #[error("{kind:?}: {column} is empty or out of range")]
    MissingColumn {
        /// The stored kind.
        kind: String,
        /// The column.
        column: &'static str,
    },
    /// A number outside its range.
    #[error("{column}: {value} is out of range")]
    OutOfRange {
        /// The column.
        column: &'static str,
        /// The stored number.
        value: i64,
    },
    /// The reward names an item that `content.item` does not hold.
    #[error("item {0} is not a content.item row")]
    UnknownItem(i32),
    /// Two calendar rows of one event promise different rewards.
    #[error("the calendar rows {first:?} and {second:?} of the event promise different rewards")]
    CalendarRewardsDiffer {
        /// The first calendar row.
        first: String,
        /// The one that differs from it.
        second: String,
    },
    /// A level range of a dungeon that is neither `min-max` nor `NOT ACTIVE`.
    #[error("level_range {0:?} is neither min-max nor NOT ACTIVE")]
    LevelRange(String),
    /// A text of the dungeon window that no rule reads.
    #[error("feature_text {0:?} is no experience or gold bonus")]
    FeatureText(String),
}

/// A [`ContentError`] for `row` of `content.<table>`.
pub(crate) fn event_error(
    table: &'static str,
    row: impl Into<String>,
    problem: EventProblem,
) -> ContentError {
    ContentError::Event {
        table,
        row: row.into(),
        problem,
    }
}

/// The rows of the event tables as stored; [`EventTable::new`] checks them.
#[derive(Debug, Clone, Default)]
pub struct EventRows {
    /// `content.event_definition`.
    pub definitions: Vec<EventDefinitionRow>,
    /// `content.event_schedule`.
    pub schedules: Vec<EventScheduleRow>,
    /// `content.event_stage`.
    pub stages: Vec<EventStageRow>,
    /// `content.event_spawn`.
    pub spawns: Vec<EventSpawnRow>,
    /// `content.event_completion_reward`, the rows that are switched on.
    pub rewards: Vec<RewardRow>,
    /// `content.event_calendar_reward` with its server setting.
    pub calendar_rewards: Vec<CalendarRewardRow>,
}

/// `content.event_stage` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventStageRow {
    /// The event.
    pub event: EventId,
    /// 1-based, in order.
    pub stage_number: i16,
    /// The label for logs.
    pub name: String,
    /// `time`, `kill_all`, `score`, `script` or `manual`.
    pub advance_rule: String,
    /// The score of `score`.
    pub advance_value: Option<i32>,
    /// The length of `time`, the upper limit of the others.
    pub duration_seconds: Option<i32>,
}

/// `content.event_spawn` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSpawnRow {
    /// The event.
    pub event: EventId,
    /// `content.spawn_group.spawn_group_code`.
    pub spawn_group: String,
    /// `add` or `suppress`.
    pub action: String,
    /// The first stage, `None` = from the start.
    pub stage_from: Option<i16>,
    /// The last stage, `None` = to the end.
    pub stage_to: Option<i16>,
    /// The monsters leave when the run ends.
    pub despawn_on_end: bool,
}

/// What ends a stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageAdvance {
    /// After this many seconds.
    Time(u32),
    /// When every monster of the stage's groups is dead.
    KillAll,
    /// When the score of the room reaches this.
    Score(u32),
    /// When the event's script says so.
    Script,
    /// When an operator says so.
    Manual,
}

/// A stage of an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventStage {
    /// 1-based, in order.
    pub number: i16,
    /// The label for logs.
    pub name: String,
    /// What ends it.
    pub advance: StageAdvance,
    /// The longest time the stage may take when time is not what ends it.
    pub maximum_seconds: Option<u32>,
}

/// What an event does with a spawn group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnAction {
    /// The group stands while the event runs.
    Add,
    /// The group is gone while the event runs.
    Suppress,
}

/// A spawn group an event adds or takes away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSpawn {
    /// `content.spawn_group.spawn_group_code`.
    pub spawn_group: String,
    /// Added or taken away.
    pub action: SpawnAction,
    /// The first stage, `None` = from the start.
    pub stage_from: Option<i16>,
    /// The last stage, `None` = to the end.
    pub stage_to: Option<i16>,
    /// The monsters leave when the run ends.
    pub despawn_on_end: bool,
}

/// Every event with its schedules, stages, spawn groups and rewards.
#[derive(Debug, Default)]
pub struct EventTable {
    definitions: BTreeMap<EventId, EventDefinition>,
    schedules: Vec<EventSchedule>,
    stages: BTreeMap<EventId, Vec<EventStage>>,
    spawns: BTreeMap<EventId, Vec<EventSpawn>>,
    rewards: RewardTable,
    calendar_rewards: CalendarRewardTable,
}

impl EventTable {
    /// Checks the rows and builds the table.
    pub(crate) fn new(
        rows: EventRows,
        items: &ItemTable,
        zones: &ZoneTable,
    ) -> Result<Self, ContentError> {
        let mut definitions = BTreeMap::new();
        for row in rows.definitions {
            let code = row.code.clone();
            let definition = EventDefinition::read(row, zones)
                .map_err(|problem| event_error("event_definition", code, problem))?;
            definitions.insert(definition.id, definition);
        }
        let known = |event: EventId| {
            if definitions.contains_key(&event) {
                Ok(())
            } else {
                Err(EventProblem::UnknownEvent(event.0))
            }
        };

        let mut schedules = Vec::new();
        for row in rows.schedules {
            let name = format!("event {} schedule {}", row.event.0, row.schedule_number);
            let schedule = known(row.event)
                .and_then(|()| EventSchedule::read(row))
                .map_err(|problem| event_error("event_schedule", name, problem))?;
            schedules.push(schedule);
        }
        schedules.sort_by_key(|s| (s.event, s.number));
        for definition in definitions.values() {
            for number in definition.config.schedule_numbers() {
                if !schedules
                    .iter()
                    .any(|s| s.event == definition.id && s.number == number)
                {
                    return Err(event_error(
                        "event_definition",
                        definition.code.clone(),
                        EventProblem::UnknownSchedule(number),
                    ));
                }
            }
        }

        let mut stages: BTreeMap<EventId, Vec<EventStage>> = BTreeMap::new();
        for row in rows.stages {
            let event = row.event;
            let name = format!("event {} stage {}", event.0, row.stage_number);
            let stage = known(event)
                .and_then(|()| read_stage(row))
                .map_err(|problem| event_error("event_stage", name, problem))?;
            stages.entry(event).or_default().push(stage);
        }
        for list in stages.values_mut() {
            list.sort_by_key(|s| s.number);
        }

        let mut spawns: BTreeMap<EventId, Vec<EventSpawn>> = BTreeMap::new();
        for row in rows.spawns {
            let event = row.event;
            let name = format!("event {} group {}", event.0, row.spawn_group);
            let spawn = known(event)
                .and_then(|()| read_spawn(row))
                .map_err(|problem| event_error("event_spawn", name, problem))?;
            spawns.entry(event).or_default().push(spawn);
        }

        for row in &rows.rewards {
            known(row.event)
                .map_err(|problem| event_error("event_completion_reward", row.name(), problem))?;
        }
        let rewards = RewardTable::new(rows.rewards, items)?;
        let calendar_rewards = CalendarRewardTable::new(rows.calendar_rewards, &schedules, items)?;
        Ok(Self {
            definitions,
            schedules,
            stages,
            spawns,
            rewards,
            calendar_rewards,
        })
    }

    /// The definition of the event.
    pub fn definition(&self, event: EventId) -> Option<&EventDefinition> {
        self.definitions.get(&event)
    }

    /// The event with this `code`.
    pub fn by_code(&self, code: &str) -> Option<&EventDefinition> {
        self.definitions.values().find(|d| d.code == code)
    }

    /// Every event, by number.
    pub fn definitions(&self) -> impl Iterator<Item = &EventDefinition> {
        self.definitions.values()
    }

    /// Every schedule, by event and number, also those that are switched off.
    pub fn schedules(&self) -> &[EventSchedule] {
        &self.schedules
    }

    /// The stages of the event in order; empty = the event has none.
    pub fn stages(&self, event: EventId) -> &[EventStage] {
        self.stages.get(&event).map_or(&[], Vec::as_slice)
    }

    /// The spawn groups the event adds or takes away.
    pub fn spawns(&self, event: EventId) -> &[EventSpawn] {
        self.spawns.get(&event).map_or(&[], Vec::as_slice)
    }

    /// What the events pay at their end (`content.event_completion_reward`).
    pub fn rewards(&self) -> &RewardTable {
        &self.rewards
    }

    /// What the calendar events pay (`content.event_calendar_reward`).
    pub fn calendar_rewards(&self) -> &CalendarRewardTable {
        &self.calendar_rewards
    }
}

/// A number of the database that must be above 0.
fn above_zero(column: &'static str, value: i32) -> Result<u32, EventProblem> {
    u32::try_from(value)
        .ok()
        .filter(|v| *v > 0)
        .ok_or(EventProblem::OutOfRange {
            column,
            value: i64::from(value),
        })
}

fn read_stage(row: EventStageRow) -> Result<EventStage, EventProblem> {
    let seconds = row
        .duration_seconds
        .map(|s| above_zero("duration_seconds", s))
        .transpose()?;
    let missing = |column| EventProblem::MissingColumn {
        kind: row.advance_rule.clone(),
        column,
    };
    let advance = match row.advance_rule.as_str() {
        "time" => StageAdvance::Time(seconds.ok_or_else(|| missing("duration_seconds"))?),
        "kill_all" => StageAdvance::KillAll,
        "score" => StageAdvance::Score(above_zero(
            "advance_value",
            row.advance_value.ok_or_else(|| missing("advance_value"))?,
        )?),
        "script" => StageAdvance::Script,
        "manual" => StageAdvance::Manual,
        _ => {
            return Err(EventProblem::UnknownText {
                column: "advance_rule",
                value: row.advance_rule,
            });
        }
    };
    let maximum_seconds = match advance {
        StageAdvance::Time(_) => None,
        _ => seconds,
    };
    Ok(EventStage {
        number: row.stage_number,
        name: row.name,
        advance,
        maximum_seconds,
    })
}

fn read_spawn(row: EventSpawnRow) -> Result<EventSpawn, EventProblem> {
    let action = match row.action.as_str() {
        "add" => SpawnAction::Add,
        "suppress" => SpawnAction::Suppress,
        _ => {
            return Err(EventProblem::UnknownText {
                column: "action",
                value: row.action,
            });
        }
    };
    Ok(EventSpawn {
        spawn_group: row.spawn_group,
        action,
        stage_from: row.stage_from,
        stage_to: row.stage_to,
        despawn_on_end: row.despawn_on_end,
    })
}
