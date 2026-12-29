//! Loading the spawn tables (`content.spawn_group`, `spawn_point`, `spawn_point_entry`,
//! `spawn_point_location`, `zone_spawn_group`) into a [`SpawnTable`].

use std::collections::BTreeMap;
use std::num::NonZeroU16;

use glam::Vec3;
use ro_util::{NpcId, ZoneId};
use sqlx::PgConnection;

use super::invalid_text;
use crate::npc::{Placement, Rotation};
use crate::spawn::{
    NamedSlot, SpawnEntryDef, SpawnGroupRef, SpawnLocationDef, SpawnPointDef, SpawnPointId,
    SpawnTable, SpawnerClass,
};
use crate::spawn_select::{ChannelLimit, SpawnRules};
use crate::{ContentError, InvalidValue};

const GROUP: &str = "spawn_group";
const ZONE_GROUP: &str = "zone_spawn_group";
const POINT: &str = "spawn_point";
const ENTRY: &str = "spawn_point_entry";
const LOCATION: &str = "spawn_point_location";

/// Milliseconds per second of the entry times.
const MS_PER_SECOND: f64 = 1000.0;

/// A stored time in seconds as whole milliseconds (rounded to the nearest); a negative, non-finite
/// or too large value stops the boot.
pub(super) fn seconds_to_ms(column: &'static str, seconds: f32) -> Result<u32, ContentError> {
    let ms = (f64::from(seconds) * MS_PER_SECOND).round();
    if !ms.is_finite() || ms < 0.0 || ms > f64::from(u32::MAX) {
        return Err(invalid_text(ENTRY, column, &seconds.to_string()));
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "whole, not negative and inside the u32 range (checked above)"
    )]
    Ok(ms as u32)
}

/// A stored radius (cm, double precision) as the server's f32; a negative or non-finite one stops
/// the boot.
pub(super) fn radius(table: &'static str, value: f64) -> Result<f32, ContentError> {
    if !value.is_finite() || value < 0.0 {
        return Err(invalid_text(table, "radius", &value.to_string()));
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a radius in cm narrows to the server's f32 like every coordinate (spec 6.4)"
    )]
    Ok(value as f32)
}

/// A stored channel number; NULL is no limit, a number below 1 stops the boot.
fn channel(
    table: &'static str,
    column: &'static str,
    value: Option<i16>,
) -> Result<Option<NonZeroU16>, ContentError> {
    value
        .map(|number| {
            u16::try_from(number)
                .ok()
                .and_then(NonZeroU16::new)
                .ok_or(ContentError::InvalidValue {
                    table,
                    column,
                    value: InvalidValue::Number(i64::from(number)),
                })
        })
        .transpose()
}

/// Every spawn point with its entries and locations, and the rules that say where its group stands.
pub(super) async fn read_spawns(conn: &mut PgConnection) -> Result<SpawnTable, ContentError> {
    let mut rules = SpawnRules::new();
    let rows = sqlx::query!(
        "SELECT zone_id, spawn_group_code, channel_number FROM content.zone_spawn_group"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in rows {
        let limit = ChannelLimit {
            only: channel(ZONE_GROUP, "channel_number", r.channel_number)?,
            up_to: None,
        };
        rules.link(ZoneId(r.zone_id), r.spawn_group_code, limit);
    }
    let mut groups: BTreeMap<String, bool> = BTreeMap::new();
    let rows = sqlx::query!(
        "SELECT spawn_group_code, channel_number, maximum_channel_number, is_enabled \
         FROM content.spawn_group"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in rows {
        let limit = ChannelLimit {
            only: channel(GROUP, "channel_number", r.channel_number)?,
            up_to: channel(GROUP, "maximum_channel_number", r.maximum_channel_number)?,
        };
        if limit != ChannelLimit::default() {
            rules.limit_group(r.spawn_group_code.clone(), limit);
        }
        groups.insert(r.spawn_group_code, r.is_enabled);
    }

    let mut entries: BTreeMap<(String, String), (Vec<SpawnEntryDef>, Vec<NpcId>)> = BTreeMap::new();
    let rows = sqlx::query!(
        "SELECT level_path, slot_object_name, npc_id, count, respawn_time_seconds, \
         maximum_respawn_time_seconds, disappear_time_seconds FROM content.spawn_point_entry \
         ORDER BY level_path, slot_object_name, entry_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in rows {
        let slot = entries
            .entry((r.level_path, r.slot_object_name))
            .or_default();
        let npc = NpcId(r.npc_id);
        match (
            r.respawn_time_seconds,
            r.maximum_respawn_time_seconds,
            r.disappear_time_seconds,
        ) {
            (Some(respawn), Some(maximum), Some(corpse)) => {
                let count = u16::try_from(r.count).map_err(|_| ContentError::InvalidValue {
                    table: ENTRY,
                    column: "count",
                    value: InvalidValue::Number(i64::from(r.count)),
                })?;
                slot.0.push(SpawnEntryDef {
                    npc,
                    count,
                    respawn_min_ms: seconds_to_ms("respawn_time_seconds", respawn)?,
                    respawn_max_ms: seconds_to_ms("maximum_respawn_time_seconds", maximum)?,
                    corpse_ms: seconds_to_ms("disappear_time_seconds", corpse)?,
                });
            }
            // Any NULL time: the entry has no schedule (time bosses, towers); a report line, never a
            // default.
            _ => slot.1.push(npc),
        }
    }

    let mut locations: BTreeMap<(String, String), Vec<SpawnLocationDef>> = BTreeMap::new();
    let rows = sqlx::query!(
        "SELECT level_path, slot_object_name, position_x, position_y, position_z, radius \
         FROM content.spawn_point_location \
         ORDER BY level_path, slot_object_name, location_number"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in rows {
        locations
            .entry((r.level_path, r.slot_object_name))
            .or_default()
            .push(SpawnLocationDef {
                placement: Placement {
                    location_cm: Vec3::new(r.position_x, r.position_y, r.position_z),
                    rotation: Rotation {
                        pitch_deg: 0.0,
                        yaw_deg: 0.0,
                        roll_deg: 0.0,
                    },
                },
                radius_cm: radius(LOCATION, r.radius)?,
            });
    }

    let rows = sqlx::query!(
        "SELECT level_path, slot_object_name, spawn_group_code, spawner_class, slot_name, position_x, \
         position_y, position_z, yaw, radius, is_enabled, is_map_npc, is_dungeon, \
         parameters->>'base_actor' AS base_actor \
         FROM content.spawn_point \
         ORDER BY level_path COLLATE \"C\", slot_object_name COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut points = Vec::with_capacity(rows.len());
    let mut named = Vec::new();
    let mut bases = Vec::new();
    for r in rows {
        let class = SpawnerClass::parse(&r.spawner_class)
            .ok_or_else(|| invalid_text(POINT, "spawner_class", &r.spawner_class))?;
        let key = (r.level_path, r.slot_object_name);
        // Export v10: a Five Clan crystal names the base it stands for (`PlayerTown_C.FiveClanCrystal`).
        if let Some(base) = r.base_actor.filter(|base| !base.is_empty()) {
            let id = SpawnPointId {
                level_path: key.0.clone(),
                slot_object_name: key.1.clone(),
            };
            bases.push((id, base));
        }
        if class == SpawnerClass::FieldSlot
            && let Some(name) = r.slot_name.filter(|name| !name.is_empty())
        {
            let location_cm = Vec3::new(r.position_x, r.position_y, r.position_z);
            named.push((key.0.clone(), NamedSlot { name, location_cm }));
        }
        let (timed, untimed) = entries.remove(&key).unwrap_or_default();
        let group = SpawnGroupRef {
            is_enabled: groups.get(&r.spawn_group_code).copied().unwrap_or(false),
            is_level_group: rules.is_level_group(&r.spawn_group_code),
            code: r.spawn_group_code,
        };
        points.push(SpawnPointDef {
            placement: Placement {
                location_cm: Vec3::new(r.position_x, r.position_y, r.position_z),
                rotation: Rotation {
                    pitch_deg: 0.0,
                    // NULL: the level does not rotate the actor (spawn_point.md).
                    yaw_deg: r.yaw.unwrap_or(0.0),
                    roll_deg: 0.0,
                },
            },
            radius_cm: r
                .radius
                .map(|v| radius(POINT, v))
                .transpose()?
                .unwrap_or(0.0),
            class,
            group,
            is_enabled: r.is_enabled,
            is_map_npc: r.is_map_npc,
            is_dungeon: r.is_dungeon,
            entries: timed,
            untimed_entries: untimed,
            locations: locations.remove(&key).unwrap_or_default(),
            id: SpawnPointId {
                level_path: key.0,
                slot_object_name: key.1,
            },
        });
    }
    // The foreign keys guarantee that every entry and location has its point.
    Ok(SpawnTable::new(points)
        .with_rules(rules)
        .with_named_slots(named)
        .with_base_actors(bases))
}
