//! What the seed compares of each row: its key and its **copied columns**, the values that come from
//! the client (level export, calendar). Everything else is the operator's and never compared: the
//! group of a point, descriptions, switches the seed only sets once (`is_enabled` of groups, events
//! and schedules, `announce_*`, `despawn_on_end`, channels, missed-start rules, leads), event numbers
//! (a provisional number may be replaced by the official one, so events are known by `code`), and
//! `row_status` / `row_basis` (an operator who observes a value records it there).

use std::fmt::Debug;

use super::rows::{
    EventDefinition, EventReward, EventSchedule, EventSpawn, SpawnEntry, SpawnGroup, SpawnLocation,
    SpawnPoint, ZoneSpawnGroup,
};

/// A row as the seed sees it.
pub trait SeedRow: Clone {
    type Key: Ord + Clone + Debug;
    fn key(&self) -> Self::Key;
    /// The key for the report, e.g. `/Game/Maps/Dorion/L_Dorion:Azurak entry 0`.
    fn describe_key(&self) -> String;
    /// The copied columns, by name, each in an exact text form (`{:?}` of a float round-trips).
    fn copied(&self) -> Vec<(&'static str, String)>;
}

fn show<T: Debug>(value: &T) -> String {
    format!("{value:?}")
}

impl SeedRow for SpawnGroup {
    type Key = String;
    fn key(&self) -> String {
        self.spawn_group_code.clone()
    }
    fn describe_key(&self) -> String {
        format!("group {}", self.spawn_group_code)
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        vec![("level_path", self.level_path.clone())]
    }
}

impl SeedRow for SpawnPoint {
    type Key = (String, String);
    fn key(&self) -> (String, String) {
        (self.level_path.clone(), self.slot_object_name.clone())
    }
    fn describe_key(&self) -> String {
        format!("{}:{}", self.level_path, self.slot_object_name)
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        vec![
            ("spawner_class", self.spawner_class.clone()),
            ("slot_name", show(&self.slot_name)),
            ("map_label", show(&self.map_label)),
            ("slot_zone_id", show(&self.slot_zone_id)),
            ("position_x", show(&self.position_x)),
            ("position_y", show(&self.position_y)),
            ("position_z", show(&self.position_z)),
            ("yaw", show(&self.yaw)),
            ("radius", show(&self.radius)),
            ("is_enabled", show(&self.is_enabled)),
            ("is_map_npc", show(&self.is_map_npc)),
            ("hide_on_world_map", show(&self.hide_on_world_map)),
            ("is_final_boss", show(&self.is_final_boss)),
            ("is_dungeon", show(&self.is_dungeon)),
            ("is_swamp_monster", show(&self.is_swamp_monster)),
            (
                "parameters",
                serde_json::Value::Object(self.parameters.clone()).to_string(),
            ),
            ("source_reference", show(&self.source_reference)),
        ]
    }
}

impl SeedRow for SpawnEntry {
    type Key = (String, String, i16);
    fn key(&self) -> (String, String, i16) {
        (
            self.level_path.clone(),
            self.slot_object_name.clone(),
            self.entry_number,
        )
    }
    fn describe_key(&self) -> String {
        format!(
            "{}:{} entry {}",
            self.level_path, self.slot_object_name, self.entry_number
        )
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        vec![
            ("npc_id", show(&self.npc_id)),
            ("count", show(&self.count)),
            ("difficulty", show(&self.difficulty)),
            ("respawn_time_seconds", show(&self.respawn_time_seconds)),
            (
                "maximum_respawn_time_seconds",
                show(&self.maximum_respawn_time_seconds),
            ),
            ("disappear_time_seconds", show(&self.disappear_time_seconds)),
        ]
    }
}

impl SeedRow for SpawnLocation {
    type Key = (String, String, i16);
    fn key(&self) -> (String, String, i16) {
        (
            self.level_path.clone(),
            self.slot_object_name.clone(),
            self.location_number,
        )
    }
    fn describe_key(&self) -> String {
        format!(
            "{}:{} location {}",
            self.level_path, self.slot_object_name, self.location_number
        )
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        vec![
            ("position_x", show(&self.position_x)),
            ("position_y", show(&self.position_y)),
            ("position_z", show(&self.position_z)),
            ("radius", show(&self.radius)),
        ]
    }
}

impl SeedRow for ZoneSpawnGroup {
    type Key = (i32, String);
    fn key(&self) -> (i32, String) {
        (self.zone_id, self.spawn_group_code.clone())
    }
    fn describe_key(&self) -> String {
        format!("zone {} group {}", self.zone_id, self.spawn_group_code)
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        vec![("level_path", self.level_path.clone())]
    }
}

impl SeedRow for EventDefinition {
    type Key = String;
    fn key(&self) -> String {
        self.code.clone()
    }
    fn describe_key(&self) -> String {
        format!("event {} ({})", self.code, self.event_id)
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        vec![
            ("name", self.name.clone()),
            ("module", self.module.clone()),
            ("room_type", show(&self.room_type)),
            ("zone_id", show(&self.zone_id)),
            ("run_mode", self.run_mode.clone()),
            ("minimum_level", show(&self.minimum_level)),
            ("maximum_level", show(&self.maximum_level)),
            ("duration_minutes", show(&self.duration_minutes)),
            ("winning_score", show(&self.winning_score)),
        ]
    }
}

/// The schedule kind whose times are server settings, not client values (`event_schedule.md`).
const KIND_WINDOW: &str = "window";

impl SeedRow for EventSchedule {
    type Key = (i32, i16);
    fn key(&self) -> (i32, i16) {
        (self.event_id, self.schedule_number)
    }
    fn describe_key(&self) -> String {
        format!("event {} schedule {}", self.event_id, self.schedule_number)
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        let start = if self.kind == KIND_WINDOW {
            None
        } else {
            self.start_minute_of_day
        };
        vec![
            ("kind", self.kind.clone()),
            ("weekday_mask", show(&self.weekday_mask)),
            ("start_minute_of_day", show(&start)),
            ("start_at_seconds", show(&self.start_at_seconds)),
            ("valid_from_seconds", show(&self.valid_from_seconds)),
            (
                "random_delay_maximum_minutes",
                show(&self.random_delay_maximum_minutes),
            ),
            ("calendar_event_key", show(&self.calendar_event_key)),
        ]
    }
}

impl SeedRow for EventSpawn {
    type Key = (i32, String);
    fn key(&self) -> (i32, String) {
        (self.event_id, self.spawn_group_code.clone())
    }
    fn describe_key(&self) -> String {
        format!("event {} group {}", self.event_id, self.spawn_group_code)
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        vec![
            ("action", self.action.clone()),
            ("stage_from", show(&self.stage_from)),
            ("stage_to", show(&self.stage_to)),
        ]
    }
}

impl SeedRow for EventReward {
    type Key = (i32, i16);
    fn key(&self) -> (i32, i16) {
        (self.event_id, self.reward_number)
    }
    fn describe_key(&self) -> String {
        format!("event {} reward {}", self.event_id, self.reward_number)
    }
    fn copied(&self) -> Vec<(&'static str, String)> {
        vec![
            ("result", self.result.clone()),
            ("gift_group", show(&self.gift_group)),
            ("difficulty", show(&self.difficulty)),
            ("minimum_gear_score", show(&self.minimum_gear_score)),
            ("maximum_gear_score", show(&self.maximum_gear_score)),
            ("minimum_rank", show(&self.minimum_rank)),
            ("maximum_rank", show(&self.maximum_rank)),
            ("item_id", show(&self.item_id)),
            ("amount", show(&self.amount)),
            ("duration", show(&self.duration)),
            ("remaining_rental_time", show(&self.remaining_rental_time)),
            ("expiration_time", show(&self.expiration_time)),
            ("flag", show(&self.flag)),
            ("drop_rate", show(&self.drop_rate)),
            (
                "rune_details",
                self.rune_details
                    .as_ref()
                    .map_or_else(|| "NULL".to_owned(), serde_json::Value::to_string),
            ),
        ]
    }
}
