//! Loading the zones, the channel rules and the gates.

use ro_util::{Gold, ZoneId};
use sqlx::PgConnection;

use super::{coordinate, enum_value, invalid_text, status, vector};
use crate::ContentError;
use crate::channel_rule::{ChannelRule, ChannelRuleTable};
use crate::gate::floor::{FloorGateActor, FloorTarget};
use crate::gate::{GateActor, GateTable, TeleportGate};
use crate::zone::{LevelSelection, StartPoint, ZoneDefinition, ZoneLevel, ZoneTable};

/// `content.zone_channel_rule`: the rule rows of the zones' channels (server-owned, empty until
/// observed).
pub(super) async fn read_channel_rules(
    conn: &mut PgConnection,
) -> Result<ChannelRuleTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT zone_id, channel_id, is_row_enable, is_crafting_disabled, is_fishing_disabled, \
         is_all_drop_disabled, is_item_drop_disabled, is_gold_drop_disabled \
         FROM content.zone_channel_rule ORDER BY zone_id, channel_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(ChannelRuleTable::new(
        rows.into_iter()
            .map(|r| {
                (
                    ZoneId(r.zone_id),
                    r.channel_id,
                    ChannelRule {
                        is_row_enable: r.is_row_enable,
                        is_crafting_disabled: r.is_crafting_disabled,
                        is_fishing_disabled: r.is_fishing_disabled,
                        is_all_drop_disabled: r.is_all_drop_disabled,
                        is_item_drop_disabled: r.is_item_drop_disabled,
                        is_gold_drop_disabled: r.is_gold_drop_disabled,
                    },
                )
            })
            .collect(),
    ))
}

pub(super) async fn read_zones(conn: &mut PgConnection) -> Result<ZoneTable, ContentError> {
    const DEFINITION: &str = "zone_definition";
    let rows = sqlx::query!(
        "SELECT zone_id, zone_name, zone_packet_name, room_type, event_room_type, dungeon_type, \
         zone_type, zone_flags, tariff, minimum_level, maximum_level, general_chat_id, trade_chat_id, \
         loyalty_source, loyalty_target, is_pvp_coin_drop, is_add_loyalty_monthly, \
         is_trade_other_nation, is_trade_same_nation, trade_player_merchant, is_talk_other_nation, \
         is_talk_same_nation, is_attack_same_nation, is_attack_other_nation, is_war_zone, \
         is_friendly_npc, is_clan_update, is_blink_enabled, is_player_kill_zone, \
         is_player_kill_event_zone, is_event_zone, is_block_pawn, maximum_users, row_status \
         FROM content.zone_definition ORDER BY zone_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut definitions = Vec::with_capacity(rows.len());
    for r in rows {
        definitions.push(ZoneDefinition {
            zone_id: ZoneId(r.zone_id),
            zone_name: r.zone_name,
            zone_packet_name: r.zone_packet_name,
            room_type: enum_value(DEFINITION, "room_type", r.room_type)?,
            event_room_type: r
                .event_room_type
                .map(|v| enum_value(DEFINITION, "event_room_type", v))
                .transpose()?,
            dungeon_type: r
                .dungeon_type
                .map(|v| enum_value(DEFINITION, "dungeon_type", v))
                .transpose()?,
            zone_type: enum_value(DEFINITION, "zone_type", r.zone_type)?,
            zone_flags: r.zone_flags,
            tariff: r.tariff,
            minimum_level: r.minimum_level,
            maximum_level: r.maximum_level,
            general_chat_id: r.general_chat_id,
            trade_chat_id: r.trade_chat_id,
            loyalty_source: r.loyalty_source,
            loyalty_target: r.loyalty_target,
            is_pvp_coin_drop: r.is_pvp_coin_drop,
            is_add_loyalty_monthly: r.is_add_loyalty_monthly,
            is_trade_other_nation: r.is_trade_other_nation,
            is_trade_same_nation: r.is_trade_same_nation,
            trade_player_merchant: r.trade_player_merchant,
            is_talk_other_nation: r.is_talk_other_nation,
            is_talk_same_nation: r.is_talk_same_nation,
            is_attack_same_nation: r.is_attack_same_nation,
            is_attack_other_nation: r.is_attack_other_nation,
            is_war_zone: r.is_war_zone,
            is_friendly_npc: r.is_friendly_npc,
            is_clan_update: r.is_clan_update,
            is_blink_enabled: r.is_blink_enabled,
            is_player_kill_zone: r.is_player_kill_zone,
            is_player_kill_event_zone: r.is_player_kill_event_zone,
            is_event_zone: r.is_event_zone,
            is_block_pawn: r.is_block_pawn,
            maximum_users: r.maximum_users,
            row_status: status(DEFINITION, "row_status", &r.row_status)?,
        });
    }

    const MAP: &str = "zone_map";
    let rows = sqlx::query!(
        "SELECT zone_id, level_path, map_name, level_selection, is_default, landing_level_number, \
         row_status FROM content.zone_map ORDER BY zone_id, level_path"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut levels = Vec::with_capacity(rows.len());
    for r in rows {
        levels.push(ZoneLevel {
            zone_id: ZoneId(r.zone_id),
            level_selection: LevelSelection::parse(&r.level_selection)
                .ok_or_else(|| invalid_text(MAP, "level_selection", &r.level_selection))?,
            level_path: r.level_path,
            map_name: r.map_name,
            is_default: r.is_default,
            landing_level_number: r.landing_level_number,
            row_status: status(MAP, "row_status", &r.row_status)?,
        });
    }

    const START: &str = "map_start_point";
    let rows = sqlx::query!(
        "SELECT level_path, actor_name, location_x, location_y, location_z, rotation_pitch, \
         rotation_yaw, rotation_roll, town_nation, random_radius, nation, minimum_level, \
         maximum_level, level_number, gate_name, player_level_cap, is_zone_owner_area \
         FROM content.map_start_point ORDER BY level_path, actor_name"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut start_points = Vec::with_capacity(rows.len());
    let mut owner_areas = Vec::new();
    for r in rows {
        if r.is_zone_owner_area {
            owner_areas.push((r.level_path.clone(), r.actor_name.clone()));
        }
        start_points.push(StartPoint {
            level_path: r.level_path,
            actor_name: r.actor_name,
            location_cm: vector(r.location_x, r.location_y, r.location_z),
            rotation_pitch_deg: coordinate(r.rotation_pitch),
            rotation_yaw_deg: coordinate(r.rotation_yaw),
            rotation_roll_deg: coordinate(r.rotation_roll),
            town_nation: enum_value(START, "town_nation", r.town_nation)?,
            random_radius_cm: r.random_radius,
            nation: enum_value(START, "nation", r.nation)?,
            minimum_level: r.minimum_level,
            maximum_level: r.maximum_level,
            level_number: r.level_number,
            gate_name: r.gate_name,
            player_level_cap: r.player_level_cap,
        });
    }
    Ok(ZoneTable::new(definitions, levels, start_points).with_zone_owner_areas(owner_areas))
}

/// `content.map_gate` with its destination names (`content.map_gate_destination`) and the
/// `DT_TeleportGateInfoDB` rows (`content.teleport_gate`), resolved by [`GateTable`].
pub(super) async fn read_gates(
    conn: &mut PgConnection,
    zones: &ZoneTable,
) -> Result<GateTable, ContentError> {
    const GATE: &str = "map_gate";
    let rows = sqlx::query!(
        "SELECT level_path, actor_name, gate_guid, location_x, location_y, location_z, nation, \
         click_distance FROM content.map_gate ORDER BY level_path, actor_name"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut actors = Vec::with_capacity(rows.len());
    for r in rows {
        actors.push(GateActor {
            level_path: r.level_path,
            actor_name: r.actor_name,
            gate_guid: r.gate_guid,
            position_cm: vector(r.location_x, r.location_y, r.location_z),
            nation: enum_value(GATE, "nation", r.nation)?,
            click_distance_cm: r.click_distance,
            destination_names: Vec::new(),
        });
    }
    let rows = sqlx::query!(
        "SELECT level_path, actor_name, destination_name FROM content.map_gate_destination \
         ORDER BY level_path, actor_name, list_index"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in rows {
        // The foreign key to map_gate guarantees the actor; a row without one is refused.
        GateTable::add_destination(
            &mut actors,
            &r.level_path,
            &r.actor_name,
            r.destination_name,
        )?;
    }
    let teleports: Vec<TeleportGate> = sqlx::query!(
        "SELECT gate_name, minimum_level, maximum_level, zone_id, teleport_cost \
         FROM content.teleport_gate ORDER BY gate_name"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| TeleportGate {
        name: r.gate_name,
        minimum_level: r.minimum_level,
        maximum_level: r.maximum_level,
        level_number: r.zone_id,
        cost: Gold(r.teleport_cost),
    })
    .collect();
    let mut gates = GateTable::new(actors, &teleports, zones)?;
    // The migration seeds the floor gates, the import brings the start points they name: a database
    // without that import has no arrival point of any kind, so no floor gate either.
    if zones.start_point_count() > 0 {
        gates.add_floor_gates(read_floor_gates(conn).await?, &teleports, zones)?;
    }
    Ok(gates)
}

/// `content.map_floor_gate` with its menus (`content.map_floor_gate_destination`; Phase 5 Task 5c).
async fn read_floor_gates(conn: &mut PgConnection) -> Result<Vec<FloorGateActor>, ContentError> {
    const GATE: &str = "map_floor_gate";
    let rows = sqlx::query!(
        "SELECT level_path, actor_name, gate_guid, location_x, location_y, location_z, nation, \
         click_distance, is_floor_level FROM content.map_floor_gate ORDER BY level_path, actor_name"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut actors = Vec::with_capacity(rows.len());
    for r in rows {
        actors.push(FloorGateActor {
            level_path: r.level_path,
            actor_name: r.actor_name,
            gate_guid: r.gate_guid,
            position_cm: vector(r.location_x, r.location_y, r.location_z),
            nation: enum_value(GATE, "nation", r.nation)?,
            click_distance_cm: r.click_distance,
            is_floor_level: r.is_floor_level,
            targets: Vec::new(),
        });
    }
    let rows = sqlx::query!(
        "SELECT level_path, actor_name, start_point_name, zone_id \
         FROM content.map_floor_gate_destination ORDER BY level_path, actor_name, list_index"
    )
    .fetch_all(&mut *conn)
    .await?;
    for r in rows {
        // The foreign key to map_floor_gate guarantees the actor.
        if let Some(actor) = actors
            .iter_mut()
            .find(|a| a.level_path == r.level_path && a.actor_name == r.actor_name)
        {
            actor.targets.push(FloorTarget {
                start_point_name: r.start_point_name,
                zone_number: r.zone_id,
            });
        }
    }
    Ok(actors)
}
