//! Reading what the seed needs and what the tables hold. Every query is a fixed text checked at compile
//! time (K81); `jsonb` columns are read as text (the workspace builds sqlx without its JSON feature).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};
use sqlx::PgConnection;

use super::SeedError;
use super::diff::Tables;
use super::room_events::CalendarRow;
use super::rows::{
    Provenance, RowStatus, SpawnEntry, SpawnGroup, SpawnLocation, SpawnPoint, ZoneSpawnGroup,
};

/// The imported tables the seed reads; each must be imported from the build of the level export.
pub const REQUIRED_IMPORTS: [&str; 3] = [
    "content.npc_template",
    "content.item",
    "content.event_calendar",
];

/// Blocks other writers of the seed tables until the transaction ends; readers go on.
const LOCK_SEED_TABLES: &str = "LOCK TABLE content.spawn_group, content.spawn_point, \
     content.spawn_point_entry, content.spawn_point_location, content.zone_spawn_group, \
     content.event_definition, content.event_schedule, content.event_spawn,      content.event_completion_reward \
     IN SHARE ROW EXCLUSIVE MODE";

/// Fails unless every table of [`REQUIRED_IMPORTS`] was imported from `build`: an empty NPC list would
/// skip every actor, a list of another build would check the actors against other NPCs.
pub async fn require_imported(conn: &mut PgConnection, build: &str) -> Result<(), SeedError> {
    let names: Vec<String> = REQUIRED_IMPORTS.iter().map(|t| (*t).to_owned()).collect();
    let found = sqlx::query!(
        "SELECT table_name, client_build FROM content.import_meta WHERE table_name = ANY($1)",
        &names
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut problems = Vec::new();
    for name in &names {
        match found.iter().find(|r| &r.table_name == name) {
            None => problems.push(format!("{name} is not imported")),
            Some(r) if r.client_build != build => problems.push(format!(
                "{name} is imported from build {}, the level export is of build {build}",
                r.client_build
            )),
            Some(_) => {}
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(SeedError::NotImported(problems))
    }
}

/// Takes [`LOCK_SEED_TABLES`].
pub async fn lock_seed_tables(conn: &mut PgConnection) -> Result<(), SeedError> {
    // runtime: lock statement (K81)
    sqlx::query(LOCK_SEED_TABLES).execute(&mut *conn).await?;
    Ok(())
}

/// Level path to the zones 14f `content.zone_map` lists it under.
pub async fn zone_levels(
    conn: &mut PgConnection,
) -> Result<BTreeMap<String, BTreeSet<i32>>, SeedError> {
    let rows = sqlx::query!("SELECT zone_id, level_path FROM content.zone_map")
        .fetch_all(&mut *conn)
        .await?;
    let mut levels: BTreeMap<String, BTreeSet<i32>> = BTreeMap::new();
    for row in rows {
        levels
            .entry(row.level_path)
            .or_default()
            .insert(row.zone_id);
    }
    Ok(levels)
}

/// `content.npc_template` ∪ `content.npc_server_template`.
pub async fn known_npcs(conn: &mut PgConnection) -> Result<BTreeSet<i32>, SeedError> {
    let ids = sqlx::query_scalar!(
        r#"SELECT npc_id AS "npc_id!" FROM content.npc_template
           UNION SELECT npc_id FROM content.npc_server_template"#
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(ids.into_iter().collect())
}

pub(super) fn provenance(
    table: &str,
    status: &str,
    basis: String,
) -> Result<Provenance, SeedError> {
    let status = RowStatus::parse(status).ok_or_else(|| SeedError::Source {
        what: table.to_owned(),
        msg: format!("unknown row_status `{status}`"),
    })?;
    Ok(Provenance::new(status, basis))
}

pub(super) fn object(
    table: &str,
    column: &str,
    text: &str,
) -> Result<Map<String, Value>, SeedError> {
    match serde_json::from_str(text) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(SeedError::Source {
            what: table.to_owned(),
            msg: format!("{column} is not a JSON object"),
        }),
    }
}

/// Every row of the seed tables.
pub async fn tables(conn: &mut PgConnection) -> Result<Tables, SeedError> {
    Ok(Tables {
        groups: groups(conn).await?,
        points: points(conn).await?,
        entries: entries(conn).await?,
        locations: locations(conn).await?,
        zone_groups: zone_groups(conn).await?,
        events: super::store_events::definitions(conn).await?,
        schedules: super::store_events::schedules(conn).await?,
        spawns: super::store_events::spawns(conn).await?,
        rewards: super::store_events::rewards(conn).await?,
    })
}

async fn groups(conn: &mut PgConnection) -> Result<Vec<SpawnGroup>, SeedError> {
    let rows = sqlx::query!(
        "SELECT spawn_group_code, level_path, description, channel_number, maximum_channel_number, is_enabled, \
         row_status, row_basis FROM content.spawn_group"
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(SpawnGroup {
                provenance: provenance("content.spawn_group", &r.row_status, r.row_basis)?,
                spawn_group_code: r.spawn_group_code,
                level_path: r.level_path,
                description: r.description,
                channel_number: r.channel_number,
                maximum_channel_number: r.maximum_channel_number,
                is_enabled: r.is_enabled,
            })
        })
        .collect()
}

async fn points(conn: &mut PgConnection) -> Result<Vec<SpawnPoint>, SeedError> {
    let rows = sqlx::query!(
        r#"SELECT level_path, slot_object_name, spawn_group_code, spawner_class, slot_name, map_label,
               slot_zone_id, position_x, position_y, position_z, yaw, radius, is_enabled, is_map_npc,
               hide_on_world_map, is_final_boss, is_dungeon, is_swamp_monster,
               parameters::text AS "parameters!", source_reference, row_status, row_basis
           FROM content.spawn_point"#
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(SpawnPoint {
                parameters: object("content.spawn_point", "parameters", &r.parameters)?,
                provenance: provenance("content.spawn_point", &r.row_status, r.row_basis)?,
                level_path: r.level_path,
                slot_object_name: r.slot_object_name,
                spawn_group_code: r.spawn_group_code,
                spawner_class: r.spawner_class,
                slot_name: r.slot_name,
                map_label: r.map_label,
                slot_zone_id: r.slot_zone_id,
                position_x: r.position_x,
                position_y: r.position_y,
                position_z: r.position_z,
                yaw: r.yaw,
                radius: r.radius,
                is_enabled: r.is_enabled,
                is_map_npc: r.is_map_npc,
                hide_on_world_map: r.hide_on_world_map,
                is_final_boss: r.is_final_boss,
                is_dungeon: r.is_dungeon,
                is_swamp_monster: r.is_swamp_monster,
                source_reference: r.source_reference,
            })
        })
        .collect()
}

async fn entries(conn: &mut PgConnection) -> Result<Vec<SpawnEntry>, SeedError> {
    let rows = sqlx::query!(
        "SELECT level_path, slot_object_name, entry_number, npc_id, count, difficulty, \
             respawn_time_seconds, maximum_respawn_time_seconds, disappear_time_seconds, \
             announce_spawn, announce_death, row_status, row_basis \
         FROM content.spawn_point_entry"
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(SpawnEntry {
                provenance: provenance("content.spawn_point_entry", &r.row_status, r.row_basis)?,
                level_path: r.level_path,
                slot_object_name: r.slot_object_name,
                entry_number: r.entry_number,
                npc_id: r.npc_id,
                count: r.count,
                difficulty: r.difficulty,
                respawn_time_seconds: r.respawn_time_seconds,
                maximum_respawn_time_seconds: r.maximum_respawn_time_seconds,
                disappear_time_seconds: r.disappear_time_seconds,
                announce_spawn: r.announce_spawn,
                announce_death: r.announce_death,
            })
        })
        .collect()
}

async fn locations(conn: &mut PgConnection) -> Result<Vec<SpawnLocation>, SeedError> {
    let rows = sqlx::query!(
        "SELECT level_path, slot_object_name, location_number, position_x, position_y, position_z, \
             radius, row_status, row_basis \
         FROM content.spawn_point_location"
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(SpawnLocation {
                provenance: provenance("content.spawn_point_location", &r.row_status, r.row_basis)?,
                level_path: r.level_path,
                slot_object_name: r.slot_object_name,
                location_number: r.location_number,
                position_x: r.position_x,
                position_y: r.position_y,
                position_z: r.position_z,
                radius: r.radius,
            })
        })
        .collect()
}

async fn zone_groups(conn: &mut PgConnection) -> Result<Vec<ZoneSpawnGroup>, SeedError> {
    let rows = sqlx::query!(
        "SELECT zone_id, spawn_group_code, level_path, channel_number, row_status, row_basis \
         FROM content.zone_spawn_group"
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(ZoneSpawnGroup {
                provenance: provenance("content.zone_spawn_group", &r.row_status, r.row_basis)?,
                zone_id: r.zone_id,
                spawn_group_code: r.spawn_group_code,
                level_path: r.level_path,
                channel_number: r.channel_number,
            })
        })
        .collect()
}

/// The rows of 14g `content.event_calendar` (DT_EventCalender), in key order.
pub async fn calendar(conn: &mut PgConnection) -> Result<Vec<CalendarRow>, SeedError> {
    let rows = sqlx::query!(
        "SELECT event_key, event_name, event_day, event_hour, event_minute, need_level \
         FROM content.event_calendar ORDER BY event_key"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| CalendarRow {
            event_key: r.event_key,
            event_name: r.event_name,
            event_day: r.event_day,
            event_hour: r.event_hour,
            event_minute: r.event_minute,
            need_level: r.need_level,
        })
        .collect())
}

/// Every item number of `content.item`.
pub async fn known_items(conn: &mut PgConnection) -> Result<BTreeSet<i32>, SeedError> {
    let ids = sqlx::query_scalar!("SELECT item_id FROM content.item")
        .fetch_all(&mut *conn)
        .await?;
    Ok(ids.into_iter().collect())
}

/// `content.item` by icon (`icon_id`, Rise IconID): icon to the items that carry it, and the kind
/// of every item (K88, K90).
pub async fn item_icons(conn: &mut PgConnection) -> Result<ItemIcons, SeedError> {
    let rows = sqlx::query!("SELECT item_id, icon_id, kind FROM content.item")
        .fetch_all(&mut *conn)
        .await?;
    let mut icons: BTreeMap<i32, BTreeSet<i32>> = BTreeMap::new();
    let mut kinds = BTreeMap::new();
    for row in rows {
        icons.entry(row.icon_id).or_default().insert(row.item_id);
        kinds.insert(row.item_id, row.kind);
    }
    Ok((icons, kinds))
}

/// Icon to its items, item to its kind.
pub type ItemIcons = (BTreeMap<i32, BTreeSet<i32>>, BTreeMap<i32, i32>);
