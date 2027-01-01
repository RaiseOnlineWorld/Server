//! The rows of the 14h tables the seed writes, one struct per table, with the columns of the migration
//! (`migrations/archive/content/0008_events_spawns.sql`, now in the baseline). `event_schedule.valid_until`, which the
//! seed never sets, is left out: the seed writes it NULL and never compares it. `valid_from` is carried as Unix seconds:
//! the anchor of an `interval` schedule (the castle war's two-week rhythm, K409 (6)).
//! `start_at` is carried as Unix seconds (the workspace builds sqlx without a date type).

use serde_json::{Map, Value};

/// `row_status` of a seeded row (R-PROTO-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowStatus {
    Verified,
    Observed,
    Guessed,
}

impl RowStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Observed => "observed",
            Self::Guessed => "guessed",
        }
    }

    /// The status of a column value read back from the database.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "verified" => Some(Self::Verified),
            "observed" => Some(Self::Observed),
            "guessed" => Some(Self::Guessed),
            _ => None,
        }
    }
}

/// `row_status` and `row_basis` of a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub status: RowStatus,
    /// Never empty.
    pub basis: String,
}

impl Provenance {
    pub fn new(status: RowStatus, basis: impl Into<String>) -> Self {
        Self {
            status,
            basis: basis.into(),
        }
    }
}

/// `content.spawn_group`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnGroup {
    pub spawn_group_code: String,
    pub level_path: String,
    pub description: String,
    pub channel_number: Option<i16>,
    /// The highest channel the group spawns on (content 0340); `None` = no limit.
    pub maximum_channel_number: Option<i16>,
    pub is_enabled: bool,
    pub provenance: Provenance,
}

/// `content.spawn_point`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnPoint {
    pub level_path: String,
    pub slot_object_name: String,
    pub spawn_group_code: String,
    pub spawner_class: String,
    pub slot_name: Option<String>,
    pub map_label: Option<String>,
    pub slot_zone_id: Option<i32>,
    pub position_x: f32,
    pub position_y: f32,
    pub position_z: f32,
    /// NULL when the level does not rotate the actor (no `RelativeRotation` on its root component).
    pub yaw: Option<f32>,
    pub radius: Option<f64>,
    pub is_enabled: bool,
    pub is_map_npc: bool,
    pub hide_on_world_map: bool,
    pub is_final_boss: bool,
    pub is_dungeon: bool,
    pub is_swamp_monster: bool,
    /// Always a JSON object (`spawn_point.md` 2c).
    pub parameters: Map<String, Value>,
    pub source_reference: Option<String>,
    pub provenance: Provenance,
}

/// `content.spawn_point_entry`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnEntry {
    pub level_path: String,
    pub slot_object_name: String,
    pub entry_number: i16,
    pub npc_id: i32,
    pub count: i32,
    pub difficulty: Option<i16>,
    pub respawn_time_seconds: Option<f32>,
    pub maximum_respawn_time_seconds: Option<f32>,
    pub disappear_time_seconds: Option<f32>,
    pub announce_spawn: bool,
    pub announce_death: bool,
    pub provenance: Provenance,
}

/// `content.spawn_point_location`.
#[derive(Debug, Clone, PartialEq)]
pub struct SpawnLocation {
    pub level_path: String,
    pub slot_object_name: String,
    pub location_number: i16,
    pub position_x: f32,
    pub position_y: f32,
    pub position_z: f32,
    pub radius: f64,
    pub provenance: Provenance,
}

/// `content.zone_spawn_group`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneSpawnGroup {
    pub zone_id: i32,
    pub spawn_group_code: String,
    pub level_path: String,
    pub channel_number: Option<i16>,
    pub provenance: Provenance,
}

/// `content.event_definition`.
#[derive(Debug, Clone, PartialEq)]
pub struct EventDefinition {
    pub event_id: i32,
    pub code: String,
    pub name: String,
    pub module: String,
    pub room_type: Option<i16>,
    pub zone_id: Option<i32>,
    pub run_mode: String,
    pub minimum_level: Option<i32>,
    pub maximum_level: Option<i32>,
    pub minimum_battle_point: Option<i32>,
    pub duration_minutes: Option<i32>,
    pub preparation_minutes: Option<i32>,
    pub pause_minutes: Option<i32>,
    pub winning_score: Option<i32>,
    pub priority: i16,
    pub exclusive_group: Option<String>,
    pub rule_override: Map<String, Value>,
    pub configuration: Map<String, Value>,
    pub configuration_version: i16,
    pub is_enabled: bool,
    pub provenance: Provenance,
}

/// `content.event_schedule` without `valid_until` (see the module documentation).
#[derive(Debug, Clone, PartialEq)]
pub struct EventSchedule {
    pub event_id: i32,
    pub schedule_number: i16,
    pub kind: String,
    pub weekday_mask: Option<i16>,
    pub start_minute_of_day: Option<i16>,
    pub end_minute_of_day: Option<i16>,
    /// `start_at` of a `once` schedule, Unix seconds.
    pub start_at_seconds: Option<i64>,
    /// `valid_from`, Unix seconds: the first start of an `interval` schedule.
    pub valid_from_seconds: Option<i64>,
    pub interval_minutes: Option<i32>,
    pub interval_maximum_minutes: Option<i32>,
    pub random_delay_maximum_minutes: Option<i32>,
    pub duration_minutes: Option<i32>,
    pub registration_lead_minutes: Option<i32>,
    pub announcement_minutes_before_start: Option<Value>,
    pub zone_id: Option<i32>,
    pub channel_scope: String,
    pub channel_number: Option<i16>,
    pub missed_start: String,
    pub missed_grace_minutes: Option<i32>,
    pub is_enabled: bool,
    pub calendar_event_key: Option<String>,
    pub provenance: Provenance,
}

/// `content.event_spawn`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSpawn {
    pub event_id: i32,
    pub spawn_group_code: String,
    pub action: String,
    pub stage_from: Option<i16>,
    pub stage_to: Option<i16>,
    pub despawn_on_end: bool,
    pub provenance: Provenance,
}

/// `content.event_completion_reward`.
#[derive(Debug, Clone, PartialEq)]
pub struct EventReward {
    pub event_id: i32,
    pub reward_number: i16,
    pub result: String,
    pub gift_group: Option<i16>,
    pub difficulty: Option<i16>,
    pub minimum_gear_score: Option<i32>,
    pub maximum_gear_score: Option<i32>,
    pub minimum_rank: Option<i16>,
    pub maximum_rank: Option<i16>,
    pub item_id: i32,
    pub amount: i32,
    pub duration: i32,
    pub remaining_rental_time: i32,
    pub expiration_time: i32,
    pub flag: i16,
    pub drop_rate: Option<i32>,
    pub rune_details: Option<Value>,
    pub is_enabled: bool,
    pub provenance: Provenance,
}
