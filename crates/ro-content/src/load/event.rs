//! Loading the events and the dungeons (Phase 7 Task 3, [`crate::event`]). The rows are read as they
//! are stored; [`EventTable`] and [`DungeonTable`] check them. `jsonb` is read as text and `timestamptz`
//! as Unix seconds, as the seed does.

use std::time::Duration;

use glam::Vec3;
use ro_util::{EventId, ItemId, NpcId, ZoneId};
use sqlx::PgConnection;

use super::spawn::{radius, seconds_to_ms};
use super::status;
use crate::event::definition::EventDefinitionRow;
use crate::event::dungeon::{
    DungeonDifficultyRow, DungeonFeatureRow, DungeonMonster, DungeonRow, DungeonRows, DungeonTable,
    WaveSpawner, WaveTimes, is_held_boss_slot,
};
use crate::event::reward::{CalendarRewardRow, RewardRow};
use crate::event::schedule::EventScheduleRow;
use crate::event::{EventRows, EventSkillRow, EventSpawnRow, EventStageRow, EventTable};
use crate::zone::ZoneTable;
use crate::{
    ContentError, InvalidValue, ItemTable, Placement, Rotation, SpawnPointId, SpawnerClass,
};

/// Every event with its schedules, stages, spawn groups and rewards.
pub(super) async fn read_events(
    conn: &mut PgConnection,
    items: &ItemTable,
    zones: &ZoneTable,
) -> Result<EventTable, ContentError> {
    let rows = EventRows {
        definitions: read_definitions(conn).await?,
        schedules: read_schedules(conn).await?,
        stages: read_stages(conn).await?,
        spawns: read_spawns(conn).await?,
        rewards: read_rewards(conn).await?,
        calendar_rewards: read_calendar_rewards(conn).await?,
        default_skills: read_default_skills(conn).await?,
    };
    EventTable::new(rows, items, zones)
}

/// `content.event_default_skill`: the fixed skill bars of the event levels.
async fn read_default_skills(conn: &mut PgConnection) -> Result<Vec<EventSkillRow>, ContentError> {
    Ok(sqlx::query!(
        "SELECT level_name, position, magic_id FROM content.event_default_skill
         ORDER BY level_name, position"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| EventSkillRow {
        level_name: r.level_name,
        position: r.position,
        magic: crate::MagicId(r.magic_id),
    })
    .collect())
}

async fn read_definitions(
    conn: &mut PgConnection,
) -> Result<Vec<EventDefinitionRow>, ContentError> {
    sqlx::query!(
        r#"SELECT event_id, code, name, module, room_type, zone_id, run_mode, minimum_level,
               maximum_level, minimum_battle_point, duration_minutes, preparation_minutes,
               pause_minutes, winning_score, priority, exclusive_group,
               rule_override::text AS "rule_override!", configuration::text AS "configuration!",
               configuration_version, is_enabled, row_status
           FROM content.event_definition ORDER BY event_id"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        Ok(EventDefinitionRow {
            event: EventId(r.event_id),
            code: r.code,
            name: r.name,
            module: r.module,
            room_type: r.room_type,
            zone: r.zone_id.map(ZoneId),
            run_mode: r.run_mode,
            minimum_level: r.minimum_level,
            maximum_level: r.maximum_level,
            minimum_battle_point: r.minimum_battle_point,
            duration_minutes: r.duration_minutes,
            preparation_minutes: r.preparation_minutes,
            pause_minutes: r.pause_minutes,
            winning_score: r.winning_score,
            priority: r.priority,
            exclusive_group: r.exclusive_group,
            rule_override: r.rule_override,
            configuration: r.configuration,
            configuration_version: r.configuration_version,
            is_enabled: r.is_enabled,
            row_status: status("event_definition", "row_status", &r.row_status)?,
        })
    })
    .collect()
}

async fn read_schedules(conn: &mut PgConnection) -> Result<Vec<EventScheduleRow>, ContentError> {
    sqlx::query!(
        r#"SELECT event_id, schedule_number, kind, weekday_mask, start_minute_of_day,
               end_minute_of_day, extract(epoch FROM start_at)::bigint AS start_at_seconds,
               interval_minutes, interval_maximum_minutes, random_delay_maximum_minutes,
               duration_minutes, extract(epoch FROM valid_from)::bigint AS valid_from_seconds,
               extract(epoch FROM valid_until)::bigint AS valid_until_seconds,
               registration_lead_minutes,
               announcement_minutes_before_start::text AS announcement, zone_id, channel_scope,
               channel_number, missed_start, missed_grace_minutes, is_enabled, calendar_event_key,
               row_status
           FROM content.event_schedule ORDER BY event_id, schedule_number"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        Ok(EventScheduleRow {
            event: EventId(r.event_id),
            schedule_number: r.schedule_number,
            kind: r.kind,
            weekday_mask: r.weekday_mask,
            start_minute_of_day: r.start_minute_of_day,
            end_minute_of_day: r.end_minute_of_day,
            start_at_seconds: r.start_at_seconds,
            interval_minutes: r.interval_minutes,
            interval_maximum_minutes: r.interval_maximum_minutes,
            random_delay_maximum_minutes: r.random_delay_maximum_minutes,
            duration_minutes: r.duration_minutes,
            valid_from_seconds: r.valid_from_seconds,
            valid_until_seconds: r.valid_until_seconds,
            registration_lead_minutes: r.registration_lead_minutes,
            announcement_minutes_before_start: r.announcement,
            zone: r.zone_id.map(ZoneId),
            channel_scope: r.channel_scope,
            channel_number: r.channel_number,
            missed_start: r.missed_start,
            missed_grace_minutes: r.missed_grace_minutes,
            is_enabled: r.is_enabled,
            calendar_event_key: r.calendar_event_key,
            row_status: status("event_schedule", "row_status", &r.row_status)?,
        })
    })
    .collect()
}

async fn read_stages(conn: &mut PgConnection) -> Result<Vec<EventStageRow>, ContentError> {
    Ok(sqlx::query!(
        "SELECT event_id, stage_number, name, advance_rule, advance_value, duration_seconds \
         FROM content.event_stage ORDER BY event_id, stage_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| EventStageRow {
        event: EventId(r.event_id),
        stage_number: r.stage_number,
        name: r.name,
        advance_rule: r.advance_rule,
        advance_value: r.advance_value,
        duration_seconds: r.duration_seconds,
    })
    .collect())
}

async fn read_spawns(conn: &mut PgConnection) -> Result<Vec<EventSpawnRow>, ContentError> {
    Ok(sqlx::query!(
        "SELECT event_id, spawn_group_code, action, stage_from, stage_to, despawn_on_end \
         FROM content.event_spawn ORDER BY event_id, spawn_group_code COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| EventSpawnRow {
        event: EventId(r.event_id),
        spawn_group: r.spawn_group_code,
        action: r.action,
        stage_from: r.stage_from,
        stage_to: r.stage_to,
        despawn_on_end: r.despawn_on_end,
    })
    .collect())
}

/// The rewards that are switched on. `rune_details` is not read: all 25 rows of the build hold four
/// locked slots, which is what a created item has anyway (the snapshot test checks it).
async fn read_rewards(conn: &mut PgConnection) -> Result<Vec<RewardRow>, ContentError> {
    sqlx::query!(
        "SELECT event_id, reward_number, result, gift_group, difficulty, minimum_gear_score, \
             maximum_gear_score, minimum_rank, maximum_rank, item_id, amount, duration, \
             remaining_rental_time, expiration_time, flag, drop_rate, row_status \
         FROM content.event_completion_reward WHERE is_enabled ORDER BY event_id, reward_number"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        Ok(RewardRow {
            event: EventId(r.event_id),
            reward_number: r.reward_number,
            result: r.result,
            gift_group: r.gift_group,
            difficulty: r.difficulty,
            minimum_gear_score: r.minimum_gear_score,
            maximum_gear_score: r.maximum_gear_score,
            minimum_rank: r.minimum_rank,
            maximum_rank: r.maximum_rank,
            item: ItemId(r.item_id),
            amount: r.amount,
            duration: r.duration,
            remaining_rental_time: r.remaining_rental_time,
            expiration_time: r.expiration_time,
            flag: r.flag,
            drop_rate: r.drop_rate,
            row_status: status("event_completion_reward", "row_status", &r.row_status)?,
        })
    })
    .collect()
}

async fn read_calendar_rewards(
    conn: &mut PgConnection,
) -> Result<Vec<CalendarRewardRow>, ContentError> {
    Ok(sqlx::query!(
        r#"SELECT r.event_key, r.reward_list, r.position, r.item_id, r.item_count, r.duration,
               r.expiration_time, r.flag, s.minimum_rank AS "minimum_rank?",
               s.maximum_rank AS "maximum_rank?", s.chance_basis_points AS "chance_basis_points?"
           FROM content.event_calendar_reward r
           LEFT JOIN content.event_calendar_reward_server_setting s
               ON (s.event_key, s.reward_list, s.position) = (r.event_key, r.reward_list, r.position)
           ORDER BY r.event_key COLLATE "C", r.reward_list COLLATE "C", r.position"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| CalendarRewardRow {
        event_key: r.event_key,
        reward_list: r.reward_list,
        position: r.position,
        item: ItemId(r.item_id),
        count: r.item_count,
        duration: r.duration,
        expiration_time: r.expiration_time,
        flag: r.flag,
        minimum_rank: r.minimum_rank,
        maximum_rank: r.maximum_rank,
        chance_basis_points: r.chance_basis_points,
    })
    .collect())
}

/// The dungeons with their difficulties and bonuses.
pub(super) async fn read_dungeons(conn: &mut PgConnection) -> Result<DungeonTable, ContentError> {
    let dungeons = sqlx::query!(
        "SELECT zone_id, title, solo_maximum_players, group_maximum_players, clan_maximum_players, \
             raid_maximum_players \
         FROM content.dungeon ORDER BY zone_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| DungeonRow {
        zone: ZoneId(r.zone_id),
        title: r.title,
        maximum_players: [
            r.solo_maximum_players,
            r.group_maximum_players,
            r.clan_maximum_players,
            r.raid_maximum_players,
        ],
    })
    .collect();
    let difficulties = sqlx::query!(
        "SELECT zone_id, difficulty, level_range FROM content.dungeon_difficulty \
         ORDER BY zone_id, difficulty"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| DungeonDifficultyRow {
        zone: ZoneId(r.zone_id),
        difficulty: r.difficulty,
        level_range: r.level_range,
    })
    .collect();
    let features = sqlx::query!(
        "SELECT zone_id, feature_list, feature_text FROM content.dungeon_feature \
         ORDER BY zone_id, feature_list COLLATE \"C\", position"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| DungeonFeatureRow {
        zone: ZoneId(r.zone_id),
        feature_list: r.feature_list,
        feature_text: r.feature_text,
    })
    .collect();
    DungeonTable::new(DungeonRows {
        dungeons,
        difficulties,
        features,
        monsters: read_monsters(conn, SpawnerClass::Dungeon).await?,
        waves: read_waves(conn).await?,
    })
}

/// The wave spawners that are switched on, with the rows of their lists.
async fn read_waves(conn: &mut PgConnection) -> Result<Vec<WaveSpawner>, ContentError> {
    let rows = sqlx::query!(
        r#"SELECT p.level_path, p.slot_object_name,
                  (p.parameters->>'wave_interval_seconds')::real AS "interval?",
                  (p.parameters->>'wave_break_every_seconds')::real AS "break_every?",
                  (p.parameters->>'wave_break_seconds')::real AS "break_length?",
                  (p.parameters->>'door_open_after_seconds')::real AS "door_after?"
           FROM content.spawn_point AS p
           JOIN content.spawn_group AS g ON g.spawn_group_code = p.spawn_group_code
               AND g.level_path = p.level_path
           WHERE p.spawner_class = $1 AND p.is_enabled AND g.is_enabled
           ORDER BY p.level_path COLLATE "C", p.slot_object_name COLLATE "C"
        "#,
        SpawnerClass::WaveEvent.rise_name(),
    )
    .fetch_all(&mut *conn)
    .await?;
    let monsters = read_monsters(conn, SpawnerClass::WaveEvent).await?;
    // A wave spawner without one of its times stops the boot by name; it never decodes as an error of the
    // database.
    let time = |column, seconds: Option<f32>| {
        let seconds =
            seconds.ok_or_else(|| super::invalid_text("spawn_point", column, "missing"))?;
        seconds_to_ms(column, seconds).map(|ms| Duration::from_millis(u64::from(ms)))
    };
    rows.into_iter()
        .map(|r| {
            let point = SpawnPointId {
                level_path: r.level_path,
                slot_object_name: r.slot_object_name,
            };
            Ok(WaveSpawner {
                times: WaveTimes {
                    interval: time("wave_interval_seconds", r.interval)?,
                    break_every: time("wave_break_every_seconds", r.break_every)?,
                    break_length: time("wave_break_seconds", r.break_length)?,
                    door_after: time("door_open_after_seconds", r.door_after)?,
                },
                waves: monsters
                    .iter()
                    .filter(|monster| monster.point == point)
                    .cloned()
                    .collect(),
                point,
            })
        })
        .collect()
}

/// The monsters of the slots of `class` that are switched on, in the order of slots and entries. A final boss counts as
/// switched on: the client's switch keeps a slot from spawning by itself, which such a slot never does (Kaleb's is
/// off). So does a switched-off slot the room brings itself ([`is_held_boss_slot`], RE P9-015); every other
/// switched-off slot is left out. An entry without a corpse time leaves its body no time at all.
async fn read_monsters(
    conn: &mut PgConnection,
    class: SpawnerClass,
) -> Result<Vec<DungeonMonster>, ContentError> {
    let rows = sqlx::query!(
        "SELECT p.level_path, p.slot_object_name, p.slot_name, p.position_x, p.position_y, \
             p.position_z, p.yaw, p.radius, p.is_enabled, p.is_final_boss, p.is_swamp_monster, \
             e.difficulty, e.npc_id, e.count, e.disappear_time_seconds \
         FROM content.spawn_point AS p \
         JOIN content.spawn_group AS g ON g.spawn_group_code = p.spawn_group_code \
             AND g.level_path = p.level_path \
         JOIN content.spawn_point_entry AS e ON e.level_path = p.level_path \
             AND e.slot_object_name = p.slot_object_name \
         WHERE p.spawner_class = $1 AND g.is_enabled \
         ORDER BY p.level_path COLLATE \"C\", p.slot_object_name COLLATE \"C\", e.entry_number",
        class.rise_name(),
    )
    .fetch_all(&mut *conn)
    .await?;
    let invalid =
        |table: &'static str, column: &'static str, value: i64| ContentError::InvalidValue {
            table,
            column,
            value: InvalidValue::Number(value),
        };
    rows.into_iter()
        .filter_map(|r| {
            let is_held =
                !r.is_enabled && !r.is_final_boss && is_held_boss_slot(&r.slot_object_name);
            (r.is_enabled || r.is_final_boss || is_held).then_some((r, is_held))
        })
        .map(|(r, is_held)| {
            Ok(DungeonMonster {
                placement: Placement {
                    location_cm: Vec3::new(r.position_x, r.position_y, r.position_z),
                    rotation: Rotation {
                        pitch_deg: 0.0,
                        yaw_deg: r.yaw.unwrap_or(0.0),
                        roll_deg: 0.0,
                    },
                },
                radius_cm: r
                    .radius
                    .map(|value| radius("spawn_point", value))
                    .transpose()?
                    .unwrap_or(0.0),
                is_final_boss: r.is_final_boss,
                is_held,
                source: r
                    .is_swamp_monster
                    .then(|| r.slot_name.unwrap_or_else(|| r.slot_object_name.clone())),
                difficulty: r
                    .difficulty
                    .map(|value| {
                        u8::try_from(value)
                            .map_err(|_| invalid("spawn_point_entry", "difficulty", value.into()))
                    })
                    .transpose()?,
                npc: NpcId(r.npc_id),
                count: u16::try_from(r.count)
                    .map_err(|_| invalid("spawn_point_entry", "count", r.count.into()))?,
                corpse_ms: seconds_to_ms(
                    "disappear_time_seconds",
                    r.disappear_time_seconds.unwrap_or_default(),
                )?,
                point: SpawnPointId {
                    level_path: r.level_path,
                    slot_object_name: r.slot_object_name,
                },
            })
        })
        .collect()
}
