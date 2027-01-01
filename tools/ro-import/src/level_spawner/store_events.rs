//! Reading the event tables the seed writes (fixed queries, K81; `jsonb` read as text).

use serde_json::Value;
use sqlx::PgConnection;

use super::SeedError;
use super::rows::{EventDefinition, EventReward, EventSchedule, EventSpawn};
use super::store::{object, provenance};

pub async fn definitions(conn: &mut PgConnection) -> Result<Vec<EventDefinition>, SeedError> {
    let rows = sqlx::query!(
        r#"SELECT event_id, code, name, module, room_type, zone_id, run_mode, minimum_level,
               maximum_level, minimum_battle_point, duration_minutes, preparation_minutes,
               pause_minutes, winning_score, priority, exclusive_group,
               rule_override::text AS "rule_override!", configuration::text AS "configuration!",
               configuration_version, is_enabled, row_status, row_basis
           FROM content.event_definition"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let table = "content.event_definition";
    rows.into_iter()
        .map(|r| {
            Ok(EventDefinition {
                rule_override: object(table, "rule_override", &r.rule_override)?,
                configuration: object(table, "configuration", &r.configuration)?,
                provenance: provenance(table, &r.row_status, r.row_basis)?,
                event_id: r.event_id,
                code: r.code,
                name: r.name,
                module: r.module,
                room_type: r.room_type,
                zone_id: r.zone_id,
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
                configuration_version: r.configuration_version,
                is_enabled: r.is_enabled,
            })
        })
        .collect()
}

pub async fn schedules(conn: &mut PgConnection) -> Result<Vec<EventSchedule>, SeedError> {
    let rows = sqlx::query!(
        r#"SELECT event_id, schedule_number, kind, weekday_mask, start_minute_of_day,
               end_minute_of_day, extract(epoch FROM start_at)::bigint AS start_at_seconds,
               extract(epoch FROM valid_from)::bigint AS valid_from_seconds, interval_minutes, interval_maximum_minutes,
               random_delay_maximum_minutes, duration_minutes, registration_lead_minutes,
               announcement_minutes_before_start::text AS announcement, zone_id, channel_scope,
               channel_number, missed_start, missed_grace_minutes, is_enabled, calendar_event_key,
               row_status, row_basis
           FROM content.event_schedule"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let table = "content.event_schedule";
    rows.into_iter()
        .map(|r| {
            let announcement =
                match r.announcement {
                    Some(text) => Some(serde_json::from_str::<Value>(&text).map_err(|e| {
                        SeedError::Source {
                            what: table.to_owned(),
                            msg: format!("announcement_minutes_before_start: {e}"),
                        }
                    })?),
                    None => None,
                };
            Ok(EventSchedule {
                provenance: provenance(table, &r.row_status, r.row_basis)?,
                announcement_minutes_before_start: announcement,
                event_id: r.event_id,
                schedule_number: r.schedule_number,
                kind: r.kind,
                weekday_mask: r.weekday_mask,
                start_minute_of_day: r.start_minute_of_day,
                end_minute_of_day: r.end_minute_of_day,
                start_at_seconds: r.start_at_seconds,
                valid_from_seconds: r.valid_from_seconds,
                interval_minutes: r.interval_minutes,
                interval_maximum_minutes: r.interval_maximum_minutes,
                random_delay_maximum_minutes: r.random_delay_maximum_minutes,
                duration_minutes: r.duration_minutes,
                registration_lead_minutes: r.registration_lead_minutes,
                zone_id: r.zone_id,
                channel_scope: r.channel_scope,
                channel_number: r.channel_number,
                missed_start: r.missed_start,
                missed_grace_minutes: r.missed_grace_minutes,
                is_enabled: r.is_enabled,
                calendar_event_key: r.calendar_event_key,
            })
        })
        .collect()
}

pub async fn spawns(conn: &mut PgConnection) -> Result<Vec<EventSpawn>, SeedError> {
    let rows = sqlx::query!(
        "SELECT event_id, spawn_group_code, action, stage_from, stage_to, despawn_on_end, \
             row_status, row_basis \
         FROM content.event_spawn"
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(EventSpawn {
                provenance: provenance("content.event_spawn", &r.row_status, r.row_basis)?,
                event_id: r.event_id,
                spawn_group_code: r.spawn_group_code,
                action: r.action,
                stage_from: r.stage_from,
                stage_to: r.stage_to,
                despawn_on_end: r.despawn_on_end,
            })
        })
        .collect()
}

pub async fn rewards(conn: &mut PgConnection) -> Result<Vec<EventReward>, SeedError> {
    let rows = sqlx::query!(
        r#"SELECT event_id, reward_number, result, gift_group, difficulty, minimum_gear_score,
               maximum_gear_score, minimum_rank, maximum_rank, item_id, amount, duration,
               remaining_rental_time, expiration_time, flag, drop_rate,
               rune_details::text AS rune_details, is_enabled, row_status, row_basis
           FROM content.event_completion_reward"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let table = "content.event_completion_reward";
    rows.into_iter()
        .map(|r| {
            let rune_details =
                match r.rune_details {
                    Some(text) => Some(serde_json::from_str::<Value>(&text).map_err(|e| {
                        SeedError::Source {
                            what: table.to_owned(),
                            msg: format!("rune_details: {e}"),
                        }
                    })?),
                    None => None,
                };
            Ok(EventReward {
                provenance: provenance(table, &r.row_status, r.row_basis)?,
                rune_details,
                event_id: r.event_id,
                reward_number: r.reward_number,
                result: r.result,
                gift_group: r.gift_group,
                difficulty: r.difficulty,
                minimum_gear_score: r.minimum_gear_score,
                maximum_gear_score: r.maximum_gear_score,
                minimum_rank: r.minimum_rank,
                maximum_rank: r.maximum_rank,
                item_id: r.item_id,
                amount: r.amount,
                duration: r.duration,
                remaining_rental_time: r.remaining_rental_time,
                expiration_time: r.expiration_time,
                flag: r.flag,
                drop_rate: r.drop_rate,
                is_enabled: r.is_enabled,
            })
        })
        .collect()
}
