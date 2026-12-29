//! What an event is (`content.event_definition`).

use std::collections::BTreeMap;

use ro_protocol::enums::EevtRoomType;
use ro_util::{EventId, ZoneId};

use super::config::{CONFIGURATION_VERSION, EventConfig};
use super::{EventProblem, above_zero};
use crate::ValueStatus;
use crate::zone::ZoneTable;

/// The module that runs an event: one per kind of event the catalog holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EventModuleKind {
    /// `boss_time`: a boss at fixed hours.
    BossTime,
    /// `boss_hour_window`: the bosses of one shared hour window.
    BossHourWindow,
    /// `team_war`: two teams in a room.
    TeamWar,
    /// `lucky_draw`: tickets and winners.
    LuckyDraw,
    /// `mount_race`: the race on mounts.
    MountRace,
    /// `deathmatch`: everybody against everybody in a room.
    Deathmatch,
    /// `sevenfold`: the gate of the Sevenfold zone.
    Sevenfold,
    /// `dungeon`: a room with monsters.
    Dungeon,
    /// `castle_war`: the Castle Defence War.
    CastleWar,
    /// `seasonal`: spawn groups that stand while the event runs (Christmas).
    Seasonal,
    /// `bonus`: more experience, gold or battle points for a time.
    Bonus,
    /// `hunting_race`: the most kills of a week (K233 (1)).
    HuntingRace,
    /// `collection_race`: a Collection Race Plus scenario (K391 (1)).
    CollectionRace,
    /// `five_clan`: the Five Clan crystal of Titan's Arena (K394).
    FiveClan,
}

impl EventModuleKind {
    /// Every module.
    pub const ALL: [Self; 14] = [
        Self::BossTime,
        Self::BossHourWindow,
        Self::TeamWar,
        Self::LuckyDraw,
        Self::MountRace,
        Self::Deathmatch,
        Self::Sevenfold,
        Self::Dungeon,
        Self::CastleWar,
        Self::Seasonal,
        Self::Bonus,
        Self::HuntingRace,
        Self::CollectionRace,
        Self::FiveClan,
    ];

    /// The stored name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::BossTime => "boss_time",
            Self::BossHourWindow => "boss_hour_window",
            Self::TeamWar => "team_war",
            Self::LuckyDraw => "lucky_draw",
            Self::MountRace => "mount_race",
            Self::Deathmatch => "deathmatch",
            Self::Sevenfold => "sevenfold",
            Self::Dungeon => "dungeon",
            Self::CastleWar => "castle_war",
            Self::Seasonal => "seasonal",
            Self::Bonus => "bonus",
            Self::HuntingRace => "hunting_race",
            Self::CollectionRace => "collection_race",
            Self::FiveClan => "five_clan",
        }
    }

    /// The module of a stored name.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// Where an event runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    /// Inside the running instances of its zone, or server-wide without a zone.
    Attach,
    /// In rooms opened for it.
    Instance,
}

/// `content.event_definition` as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDefinitionRow {
    /// `event_id`.
    pub event: EventId,
    /// The short name the operator, the logs and the scripts use.
    pub code: String,
    /// The name the client shows.
    pub name: String,
    /// The name of the module.
    pub module: String,
    /// `EEVTRoomType`.
    pub room_type: Option<i16>,
    /// The host zone.
    pub zone: Option<ZoneId>,
    /// `attach` or `instance`.
    pub run_mode: String,
    /// The lowest level that may register.
    pub minimum_level: Option<i32>,
    /// The highest level that may register.
    pub maximum_level: Option<i32>,
    /// The battle points needed to register.
    pub minimum_battle_point: Option<i32>,
    /// The running time, minutes.
    pub duration_minutes: Option<i32>,
    /// The preparation before it, minutes.
    pub preparation_minutes: Option<i32>,
    /// The longest pause, minutes.
    pub pause_minutes: Option<i32>,
    /// The score that ends the event.
    pub winning_score: Option<i32>,
    /// The order of rule overrides; the higher one wins.
    pub priority: i16,
    /// Events of one group never run together.
    pub exclusive_group: Option<String>,
    /// JSON object: zone rule → on or off.
    pub rule_override: String,
    /// JSON object: the settings of the module.
    pub configuration: String,
    /// The version of these settings.
    pub configuration_version: i16,
    /// `false` = never scheduled and never started.
    pub is_enabled: bool,
    /// The status of the row.
    pub row_status: ValueStatus,
}

/// One event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDefinition {
    /// The number; negative = provisional, never sent.
    pub id: EventId,
    /// The short name the operator, the logs and the scripts use.
    pub code: String,
    /// The name the client shows.
    pub name: String,
    /// The module that runs it.
    pub module: EventModuleKind,
    /// The kind of its room; `None` = the event has none, or none the client knows.
    pub room_type: Option<EevtRoomType>,
    /// The host zone; `None` = the whole server.
    pub zone: Option<ZoneId>,
    /// The level its room loads: the one the settings name, else the zone's default level.
    pub level_path: Option<String>,
    /// Where it runs.
    pub run_mode: RunMode,
    /// The lowest level that may register.
    pub minimum_level: Option<u32>,
    /// The highest level that may register.
    pub maximum_level: Option<u32>,
    /// The battle points needed to register.
    pub minimum_battle_point: Option<u32>,
    /// The running time, minutes; `None` = the event has no fixed length.
    pub duration_minutes: Option<u32>,
    /// The preparation before it, minutes.
    pub preparation_minutes: Option<u32>,
    /// The longest pause, minutes; `None` = pausing is refused.
    pub pause_minutes: Option<u32>,
    /// The score that ends the event.
    pub winning_score: Option<u32>,
    /// The order of rule overrides; the higher one wins.
    pub priority: i16,
    /// Events of one group never run together.
    pub exclusive_group: Option<String>,
    /// Zone rules that hold while the event runs: column of `content.zone_definition` → on or off.
    pub rule_override: BTreeMap<String, bool>,
    /// The settings of the module.
    pub config: EventConfig,
    /// The plain numbers, texts and switches among them, as a script asks for them by name.
    pub plain_settings: BTreeMap<String, PlainSetting>,
    /// `false` = never scheduled and never started.
    pub is_enabled: bool,
    /// The status of the row.
    pub row_status: ValueStatus,
}

/// The rules of `content.zone_definition` an event may replace: its on/off columns about fighting,
/// trading, talking and falling items.
const OVERRIDABLE_RULES: [&str; 13] = [
    "is_pvp_coin_drop",
    "is_add_loyalty_monthly",
    "is_trade_other_nation",
    "is_trade_same_nation",
    "is_talk_other_nation",
    "is_talk_same_nation",
    "is_attack_same_nation",
    "is_attack_other_nation",
    "is_war_zone",
    "is_friendly_npc",
    "is_player_kill_zone",
    "is_player_kill_event_zone",
    "is_block_pawn",
];

fn rule_override(text: &str) -> Result<BTreeMap<String, bool>, EventProblem> {
    let rules: BTreeMap<String, bool> =
        serde_json::from_str(text).map_err(|e| EventProblem::RuleOverride(e.to_string()))?;
    match rules
        .keys()
        .find(|key| !OVERRIDABLE_RULES.contains(&key.as_str()))
    {
        Some(key) => Err(EventProblem::RuleOverride(format!(
            "{key:?} is no zone rule an event may replace"
        ))),
        None => Ok(rules),
    }
}

/// A stored number that may be 0 but not negative.
fn not_negative(column: &'static str, value: i32) -> Result<u32, EventProblem> {
    u32::try_from(value).map_err(|_| EventProblem::OutOfRange {
        column,
        value: i64::from(value),
    })
}

/// A setting a script can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlainSetting {
    /// A whole number.
    Number(i64),
    /// A text.
    Text(String),
    /// On or off.
    Switch(bool),
}

/// The top-level numbers, texts and switches of a configuration that [`EventConfig::read`] has accepted.
fn plain_settings(configuration: &str) -> BTreeMap<String, PlainSetting> {
    let all: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(configuration).unwrap_or_default();
    all.into_iter()
        .filter_map(|(key, value)| {
            let plain = match value {
                serde_json::Value::Number(number) => PlainSetting::Number(number.as_i64()?),
                serde_json::Value::String(text) => PlainSetting::Text(text),
                serde_json::Value::Bool(on) => PlainSetting::Switch(on),
                _ => return None,
            };
            Some((key, plain))
        })
        .collect()
}

impl EventDefinition {
    pub(super) fn read(row: EventDefinitionRow, zones: &ZoneTable) -> Result<Self, EventProblem> {
        let module = EventModuleKind::parse(&row.module)
            .ok_or_else(|| EventProblem::UnknownModule(row.module.clone()))?;
        let run_mode = match row.run_mode.as_str() {
            "attach" => RunMode::Attach,
            "instance" => RunMode::Instance,
            _ => {
                return Err(EventProblem::UnknownText {
                    column: "run_mode",
                    value: row.run_mode,
                });
            }
        };
        let room_type = row
            .room_type
            .map(|value| {
                u8::try_from(value)
                    .ok()
                    .and_then(|byte| EevtRoomType::try_from(byte).ok())
                    .ok_or(EventProblem::OutOfRange {
                        column: "room_type",
                        value: i64::from(value),
                    })
            })
            .transpose()?;
        if row.configuration_version != CONFIGURATION_VERSION {
            return Err(EventProblem::ConfigurationVersion {
                found: row.configuration_version,
                expected: CONFIGURATION_VERSION,
            });
        }
        let config = EventConfig::read(module, &row.configuration)?;
        let plain_settings = plain_settings(&row.configuration);
        // A bonus without a length would run until somebody remembers it, and a race would never pay.
        if matches!(
            module,
            EventModuleKind::Bonus | EventModuleKind::HuntingRace | EventModuleKind::CollectionRace
        ) && row.duration_minutes.is_none()
        {
            return Err(EventProblem::MissingColumn {
                kind: row.module,
                column: "duration_minutes",
            });
        }
        let level_path = match (config.level_path(), row.zone) {
            (Some(level), Some(zone)) if zones.levels(zone).any(|l| l.level_path == level) => {
                Some(level.to_owned())
            }
            (Some(level), _) => return Err(EventProblem::UnknownLevel(level.to_owned())),
            (None, zone) => zone
                .and_then(|zone| zones.default_level(zone))
                .map(|level| level.level_path.clone()),
        };
        let optional =
            |column, value: Option<i32>| value.map(|v| not_negative(column, v)).transpose();
        Ok(Self {
            minimum_level: optional("minimum_level", row.minimum_level)?,
            maximum_level: optional("maximum_level", row.maximum_level)?,
            minimum_battle_point: optional("minimum_battle_point", row.minimum_battle_point)?,
            duration_minutes: row
                .duration_minutes
                .map(|v| above_zero("duration_minutes", v))
                .transpose()?,
            preparation_minutes: optional("preparation_minutes", row.preparation_minutes)?,
            pause_minutes: optional("pause_minutes", row.pause_minutes)?,
            winning_score: row
                .winning_score
                .map(|v| above_zero("winning_score", v))
                .transpose()?,
            rule_override: rule_override(&row.rule_override)?,
            id: row.event,
            code: row.code,
            name: row.name,
            module,
            room_type,
            zone: row.zone,
            level_path,
            run_mode,
            priority: row.priority,
            exclusive_group: row.exclusive_group,
            config,
            plain_settings,
            is_enabled: row.is_enabled,
            row_status: row.row_status,
        })
    }
}
