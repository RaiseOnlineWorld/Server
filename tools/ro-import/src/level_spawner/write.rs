//! Writing the new rows: one fixed `INSERT ... SELECT FROM UNNEST` per table (K81), in foreign-key
//! order. `jsonb` values go in as text and are cast in SQL (the workspace builds sqlx without its JSON
//! feature). Nullable array parameters are bound with `as _`: the checked type of an `integer[]`
//! parameter is `&[i32]`, which cannot carry NULL elements.

use serde_json::Value;
use sqlx::PgConnection;

use super::SeedError;
use super::diff::Plan;
use super::rows::{
    EventDefinition, EventReward, EventSchedule, EventSpawn, SpawnEntry, SpawnGroup, SpawnLocation,
    SpawnPoint, ZoneSpawnGroup,
};

/// Inserts the new rows of the plan.
pub async fn write(conn: &mut PgConnection, plan: &Plan) -> Result<(), SeedError> {
    insert_groups(conn, &plan.groups.new).await?;
    insert_points(conn, &plan.points.new).await?;
    insert_entries(conn, &plan.entries.new).await?;
    insert_locations(conn, &plan.locations.new).await?;
    insert_zone_groups(conn, &plan.zone_groups.new).await?;
    insert_events(conn, &plan.events.new).await?;
    insert_schedules(conn, &plan.schedules.new).await?;
    insert_spawns(conn, &plan.spawns.new).await?;
    insert_rewards(conn, &plan.rewards.new).await?;
    Ok(())
}

fn column<R, T>(rows: &[R], get: impl Fn(&R) -> T) -> Vec<T> {
    rows.iter().map(get).collect()
}

async fn insert_groups(conn: &mut PgConnection, rows: &[SpawnGroup]) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO content.spawn_group (spawn_group_code, level_path, description, channel_number, \
             maximum_channel_number, is_enabled, row_status, row_basis) \
         SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[], $4::smallint[], $5::smallint[], \
             $6::boolean[], $7::text[], $8::text[])",
        &column(rows, |r| r.spawn_group_code.clone()),
        &column(rows, |r| r.level_path.clone()),
        &column(rows, |r| r.description.clone()),
        &column(rows, |r| r.channel_number)[..] as _,
        &column(rows, |r| r.maximum_channel_number)[..] as _,
        &column(rows, |r| r.is_enabled),
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_points(conn: &mut PgConnection, rows: &[SpawnPoint]) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    let parameters = column(rows, |r| Value::Object(r.parameters.clone()).to_string());
    sqlx::query!(
        "INSERT INTO content.spawn_point (level_path, slot_object_name, spawn_group_code, spawner_class, \
             slot_name, map_label, slot_zone_id, position_x, position_y, position_z, yaw, radius, \
             is_enabled, is_map_npc, hide_on_world_map, is_final_boss, is_dungeon, is_swamp_monster, \
             parameters, source_reference, row_status, row_basis) \
         SELECT level_path, slot_object_name, spawn_group_code, spawner_class, slot_name, map_label, \
             slot_zone_id, position_x, position_y, position_z, yaw, radius, is_enabled, is_map_npc, \
             hide_on_world_map, is_final_boss, is_dungeon, is_swamp_monster, parameters::jsonb, \
             source_reference, row_status, row_basis \
         FROM UNNEST($1::text[], $2::text[], $3::text[], $4::text[], $5::text[], $6::text[], \
             $7::integer[], $8::real[], $9::real[], $10::real[], $11::real[], $12::double precision[], \
             $13::boolean[], $14::boolean[], $15::boolean[], $16::boolean[], $17::boolean[], \
             $18::boolean[], $19::text[], $20::text[], $21::text[], $22::text[]) \
             AS t(level_path, slot_object_name, spawn_group_code, spawner_class, slot_name, map_label, \
             slot_zone_id, position_x, position_y, position_z, yaw, radius, is_enabled, is_map_npc, \
             hide_on_world_map, is_final_boss, is_dungeon, is_swamp_monster, parameters, \
             source_reference, row_status, row_basis)",
        &column(rows, |r| r.level_path.clone()),
        &column(rows, |r| r.slot_object_name.clone()),
        &column(rows, |r| r.spawn_group_code.clone()),
        &column(rows, |r| r.spawner_class.clone()),
        &column(rows, |r| r.slot_name.clone())[..] as _,
        &column(rows, |r| r.map_label.clone())[..] as _,
        &column(rows, |r| r.slot_zone_id)[..] as _,
        &column(rows, |r| r.position_x),
        &column(rows, |r| r.position_y),
        &column(rows, |r| r.position_z),
        &column(rows, |r| r.yaw)[..] as _,
        &column(rows, |r| r.radius)[..] as _,
        &column(rows, |r| r.is_enabled),
        &column(rows, |r| r.is_map_npc),
        &column(rows, |r| r.hide_on_world_map),
        &column(rows, |r| r.is_final_boss),
        &column(rows, |r| r.is_dungeon),
        &column(rows, |r| r.is_swamp_monster),
        &parameters,
        &column(rows, |r| r.source_reference.clone())[..] as _,
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_entries(conn: &mut PgConnection, rows: &[SpawnEntry]) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO content.spawn_point_entry (level_path, slot_object_name, entry_number, npc_id, \
             count, difficulty, respawn_time_seconds, maximum_respawn_time_seconds, \
             disappear_time_seconds, announce_spawn, announce_death, row_status, row_basis) \
         SELECT * FROM UNNEST($1::text[], $2::text[], $3::smallint[], $4::integer[], $5::integer[], \
             $6::smallint[], $7::real[], $8::real[], $9::real[], $10::boolean[], $11::boolean[], \
             $12::text[], $13::text[])",
        &column(rows, |r| r.level_path.clone()),
        &column(rows, |r| r.slot_object_name.clone()),
        &column(rows, |r| r.entry_number),
        &column(rows, |r| r.npc_id),
        &column(rows, |r| r.count),
        &column(rows, |r| r.difficulty)[..] as _,
        &column(rows, |r| r.respawn_time_seconds)[..] as _,
        &column(rows, |r| r.maximum_respawn_time_seconds)[..] as _,
        &column(rows, |r| r.disappear_time_seconds)[..] as _,
        &column(rows, |r| r.announce_spawn),
        &column(rows, |r| r.announce_death),
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_locations(
    conn: &mut PgConnection,
    rows: &[SpawnLocation],
) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO content.spawn_point_location (level_path, slot_object_name, location_number, \
             position_x, position_y, position_z, radius, row_status, row_basis) \
         SELECT * FROM UNNEST($1::text[], $2::text[], $3::smallint[], $4::real[], $5::real[], \
             $6::real[], $7::double precision[], $8::text[], $9::text[])",
        &column(rows, |r| r.level_path.clone()),
        &column(rows, |r| r.slot_object_name.clone()),
        &column(rows, |r| r.location_number),
        &column(rows, |r| r.position_x),
        &column(rows, |r| r.position_y),
        &column(rows, |r| r.position_z),
        &column(rows, |r| r.radius),
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_zone_groups(
    conn: &mut PgConnection,
    rows: &[ZoneSpawnGroup],
) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, channel_number, \
             row_status, row_basis) \
         SELECT * FROM UNNEST($1::integer[], $2::text[], $3::text[], $4::smallint[], $5::text[], \
             $6::text[])",
        &column(rows, |r| r.zone_id),
        &column(rows, |r| r.spawn_group_code.clone()),
        &column(rows, |r| r.level_path.clone()),
        &column(rows, |r| r.channel_number)[..] as _,
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_events(conn: &mut PgConnection, rows: &[EventDefinition]) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    let rule_override = column(rows, |r| Value::Object(r.rule_override.clone()).to_string());
    let configuration = column(rows, |r| Value::Object(r.configuration.clone()).to_string());
    sqlx::query!(
        "INSERT INTO content.event_definition (event_id, code, name, module, room_type, zone_id, \
             run_mode, minimum_level, maximum_level, minimum_battle_point, duration_minutes, \
             preparation_minutes, pause_minutes, winning_score, priority, exclusive_group, \
             rule_override, configuration, configuration_version, is_enabled, row_status, row_basis) \
         SELECT event_id, code, name, module, room_type, zone_id, run_mode, minimum_level, \
             maximum_level, minimum_battle_point, duration_minutes, preparation_minutes, pause_minutes, \
             winning_score, priority, exclusive_group, rule_override::jsonb, configuration::jsonb, \
             configuration_version, is_enabled, row_status, row_basis \
         FROM UNNEST($1::integer[], $2::text[], $3::text[], $4::text[], $5::smallint[], \
             $6::integer[], $7::text[], $8::integer[], $9::integer[], $10::integer[], $11::integer[], \
             $12::integer[], $13::integer[], $14::integer[], $15::smallint[], $16::text[], $17::text[], \
             $18::text[], $19::smallint[], $20::boolean[], $21::text[], $22::text[]) \
             AS t(event_id, code, name, module, room_type, zone_id, run_mode, minimum_level, \
             maximum_level, minimum_battle_point, duration_minutes, preparation_minutes, pause_minutes, \
             winning_score, priority, exclusive_group, rule_override, configuration, \
             configuration_version, is_enabled, row_status, row_basis)",
        &column(rows, |r| r.event_id),
        &column(rows, |r| r.code.clone()),
        &column(rows, |r| r.name.clone()),
        &column(rows, |r| r.module.clone()),
        &column(rows, |r| r.room_type)[..] as _,
        &column(rows, |r| r.zone_id)[..] as _,
        &column(rows, |r| r.run_mode.clone()),
        &column(rows, |r| r.minimum_level)[..] as _,
        &column(rows, |r| r.maximum_level)[..] as _,
        &column(rows, |r| r.minimum_battle_point)[..] as _,
        &column(rows, |r| r.duration_minutes)[..] as _,
        &column(rows, |r| r.preparation_minutes)[..] as _,
        &column(rows, |r| r.pause_minutes)[..] as _,
        &column(rows, |r| r.winning_score)[..] as _,
        &column(rows, |r| r.priority),
        &column(rows, |r| r.exclusive_group.clone())[..] as _,
        &rule_override,
        &configuration,
        &column(rows, |r| r.configuration_version),
        &column(rows, |r| r.is_enabled),
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_schedules(
    conn: &mut PgConnection,
    rows: &[EventSchedule],
) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    let announcements = column(rows, |r| {
        r.announcement_minutes_before_start
            .as_ref()
            .map(Value::to_string)
    });
    sqlx::query!(
        "INSERT INTO content.event_schedule (event_id, schedule_number, kind, weekday_mask, \
             start_minute_of_day, end_minute_of_day, interval_minutes, interval_maximum_minutes, \
             random_delay_maximum_minutes, duration_minutes, registration_lead_minutes, \
             announcement_minutes_before_start, zone_id, channel_scope, channel_number, missed_start, \
             missed_grace_minutes, is_enabled, calendar_event_key, row_status, row_basis, start_at, \
             valid_from) \
         SELECT event_id, schedule_number, kind, weekday_mask, start_minute_of_day, end_minute_of_day, \
             interval_minutes, interval_maximum_minutes, random_delay_maximum_minutes, duration_minutes, \
             registration_lead_minutes, announcement::jsonb, zone_id, channel_scope, channel_number, \
             missed_start, missed_grace_minutes, is_enabled, calendar_event_key, row_status, row_basis, \
             to_timestamp(start_at_seconds), to_timestamp(valid_from_seconds) \
         FROM UNNEST($1::integer[], $2::smallint[], $3::text[], $4::smallint[], $5::smallint[], \
             $6::smallint[], $7::integer[], $8::integer[], $9::integer[], $10::integer[], \
             $11::integer[], $12::text[], $13::integer[], $14::text[], $15::smallint[], $16::text[], \
             $17::integer[], $18::boolean[], $19::text[], $20::text[], $21::text[], $22::bigint[], \
             $23::bigint[]) \
             AS t(event_id, schedule_number, kind, weekday_mask, start_minute_of_day, \
             end_minute_of_day, interval_minutes, interval_maximum_minutes, \
             random_delay_maximum_minutes, duration_minutes, registration_lead_minutes, announcement, \
             zone_id, channel_scope, channel_number, missed_start, missed_grace_minutes, is_enabled, \
             calendar_event_key, row_status, row_basis, start_at_seconds, valid_from_seconds)",
        &column(rows, |r| r.event_id),
        &column(rows, |r| r.schedule_number),
        &column(rows, |r| r.kind.clone()),
        &column(rows, |r| r.weekday_mask)[..] as _,
        &column(rows, |r| r.start_minute_of_day)[..] as _,
        &column(rows, |r| r.end_minute_of_day)[..] as _,
        &column(rows, |r| r.interval_minutes)[..] as _,
        &column(rows, |r| r.interval_maximum_minutes)[..] as _,
        &column(rows, |r| r.random_delay_maximum_minutes)[..] as _,
        &column(rows, |r| r.duration_minutes)[..] as _,
        &column(rows, |r| r.registration_lead_minutes)[..] as _,
        &announcements[..] as _,
        &column(rows, |r| r.zone_id)[..] as _,
        &column(rows, |r| r.channel_scope.clone()),
        &column(rows, |r| r.channel_number)[..] as _,
        &column(rows, |r| r.missed_start.clone()),
        &column(rows, |r| r.missed_grace_minutes)[..] as _,
        &column(rows, |r| r.is_enabled),
        &column(rows, |r| r.calendar_event_key.clone())[..] as _,
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
        &column(rows, |r| r.start_at_seconds)[..] as _,
        &column(rows, |r| r.valid_from_seconds)[..] as _,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_spawns(conn: &mut PgConnection, rows: &[EventSpawn]) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO content.event_spawn (event_id, spawn_group_code, action, stage_from, stage_to, \
             despawn_on_end, row_status, row_basis) \
         SELECT * FROM UNNEST($1::integer[], $2::text[], $3::text[], $4::smallint[], $5::smallint[], \
             $6::boolean[], $7::text[], $8::text[])",
        &column(rows, |r| r.event_id),
        &column(rows, |r| r.spawn_group_code.clone()),
        &column(rows, |r| r.action.clone()),
        &column(rows, |r| r.stage_from)[..] as _,
        &column(rows, |r| r.stage_to)[..] as _,
        &column(rows, |r| r.despawn_on_end),
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_rewards(conn: &mut PgConnection, rows: &[EventReward]) -> Result<(), SeedError> {
    if rows.is_empty() {
        return Ok(());
    }
    let runes = column(rows, |r| r.rune_details.as_ref().map(Value::to_string));
    sqlx::query!(
        "INSERT INTO content.event_completion_reward (event_id, reward_number, result, gift_group, \
             difficulty, minimum_gear_score, maximum_gear_score, minimum_rank, maximum_rank, item_id, \
             amount, duration, remaining_rental_time, expiration_time, flag, drop_rate, rune_details, \
             is_enabled, row_status, row_basis) \
         SELECT event_id, reward_number, result, gift_group, difficulty, minimum_gear_score, \
             maximum_gear_score, minimum_rank, maximum_rank, item_id, amount, duration, \
             remaining_rental_time, expiration_time, flag, drop_rate, rune_details::jsonb, is_enabled, \
             row_status, row_basis \
         FROM UNNEST($1::integer[], $2::smallint[], $3::text[], $4::smallint[], $5::smallint[], \
             $6::integer[], $7::integer[], $8::smallint[], $9::smallint[], $10::integer[], \
             $11::integer[], $12::integer[], $13::integer[], $14::integer[], $15::smallint[], \
             $16::integer[], $17::text[], $18::boolean[], $19::text[], $20::text[]) \
             AS t(event_id, reward_number, result, gift_group, difficulty, minimum_gear_score, \
             maximum_gear_score, minimum_rank, maximum_rank, item_id, amount, duration, \
             remaining_rental_time, expiration_time, flag, drop_rate, rune_details, is_enabled, \
             row_status, row_basis)",
        &column(rows, |r| r.event_id),
        &column(rows, |r| r.reward_number),
        &column(rows, |r| r.result.clone()),
        &column(rows, |r| r.gift_group)[..] as _,
        &column(rows, |r| r.difficulty)[..] as _,
        &column(rows, |r| r.minimum_gear_score)[..] as _,
        &column(rows, |r| r.maximum_gear_score)[..] as _,
        &column(rows, |r| r.minimum_rank)[..] as _,
        &column(rows, |r| r.maximum_rank)[..] as _,
        &column(rows, |r| r.item_id),
        &column(rows, |r| r.amount),
        &column(rows, |r| r.duration),
        &column(rows, |r| r.remaining_rental_time),
        &column(rows, |r| r.expiration_time),
        &column(rows, |r| r.flag),
        &column(rows, |r| r.drop_rate)[..] as _,
        &runes[..] as _,
        &column(rows, |r| r.is_enabled),
        &column(rows, |r| r.provenance.status.as_str().to_owned()),
        &column(rows, |r| r.provenance.basis.clone()),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
