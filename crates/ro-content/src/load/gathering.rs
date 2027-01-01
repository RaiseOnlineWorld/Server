//! Loading the gathering tools, the placed nodes and the operator's chances (Phase 5 Task 15b,
//! [`crate::gathering`]).

use std::collections::BTreeMap;

use glam::Vec3;
use ro_util::ItemId;
use sqlx::PgConnection;

use super::{enum_value, unsigned, vector};
use crate::gathering::{
    Bounds, DROP_RATE_SUM, GatheringNode, GatheringPoint, GatheringRows, GatheringTable,
    GatheringTool, NodeDrop, NodeTool, OperatorDrop, OperatorRule, ToolBonus,
};
use crate::{ContentError, InvalidValue, Placement, Rotation};

const NODE: &str = "map_gathering_node";
const NODE_DROP: &str = "map_gathering_node_drop";
const GROUP: &str = "gathering_item_group";

/// A level and an actor name.
type Place = (String, String);

pub(super) async fn read_gathering(
    conn: &mut PgConnection,
) -> Result<GatheringTable, ContentError> {
    let mut rows = GatheringRows {
        tools: read_tools(conn).await?,
        nodes: read_nodes(conn).await?,
        points: read_points(conn).await?,
        rules: read_rules(conn).await?,
        drops: read_operator_drops(conn).await?,
        tool_bonuses: read_tool_bonuses(conn).await?,
        // They come from the quests, recipes and shops: `load` sets them.
        quest_items: Vec::new(),
    };
    // The official values the levels do not carry (forum F 30893, F 30986; Phase 11 forum work package 4).
    crate::gathering::official::apply(&mut rows);
    Ok(GatheringTable::new(rows))
}

/// `content.gathering_tool_bonus`, keyed by the tool's item since content 0173 (K265 (1); its rows come
/// from the import of the client's game database, `phase-4/gamedb`).
async fn read_tool_bonuses(
    conn: &mut PgConnection,
) -> Result<Vec<(ItemId, ToolBonus)>, ContentError> {
    Ok(sqlx::query!(
        "SELECT item_id, speed_bonus_percent, experience_bonus_percent \
         FROM content.gathering_tool_bonus ORDER BY item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let bonus = ToolBonus {
            speed_percent: r.speed_bonus_percent,
            experience_percent: r.experience_bonus_percent,
        };
        (ItemId(r.item_id), bonus)
    })
    .collect())
}

async fn read_tools(conn: &mut PgConnection) -> Result<Vec<GatheringTool>, ContentError> {
    sqlx::query!(
        "SELECT item_id, item_level, player_level_minimum, player_level_maximum, \
         gathering_level_minimum, gathering_level_maximum, crafting_type, speed_bonus_percent, \
         experience_bonus_percent FROM content.gathering_tool ORDER BY item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        Ok(GatheringTool {
            item: ItemId(r.item_id),
            kind: enum_value("gathering_tool", "crafting_type", r.crafting_type)?,
            level: r.item_level,
            player_levels: (r.player_level_minimum, r.player_level_maximum),
            profession_levels: (r.gathering_level_minimum, r.gathering_level_maximum),
            speed_percent: r.speed_bonus_percent,
            experience_percent: r.experience_bonus_percent,
        })
    })
    .collect()
}

/// The drop lists by node and tool position, one row per list: the table has 98,101 entries.
async fn read_drops(
    conn: &mut PgConnection,
) -> Result<BTreeMap<(String, String, i16), Vec<NodeDrop>>, ContentError> {
    sqlx::query!(
        r#"SELECT level_path, actor_name, tool_position,
           array_agg(COALESCE(item_id, 0) ORDER BY position) AS "items!",
           array_agg(item_flag ORDER BY position) AS "flags!"
           FROM content.map_gathering_node_drop
           GROUP BY level_path, actor_name, tool_position"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let drops = r
            .items
            .into_iter()
            .zip(r.flags)
            .map(|(item, flag)| {
                Ok(NodeDrop {
                    item: (item > 0).then_some(ItemId(item)),
                    flag: enum_value(NODE_DROP, "item_flag", flag)?,
                })
            })
            .collect::<Result<_, ContentError>>()?;
        Ok(((r.level_path, r.actor_name, r.tool_position), drops))
    })
    .collect()
}

async fn read_nodes(conn: &mut PgConnection) -> Result<Vec<(String, GatheringNode)>, ContentError> {
    let mut drops = read_drops(conn).await?;
    let mut tools: BTreeMap<Place, Vec<NodeTool>> = BTreeMap::new();
    for r in sqlx::query!(
        r#"SELECT t.level_path, t.actor_name, t.position, e.item_id AS "item_id?",
           t.gain_experience, t.drop_time
           FROM content.map_gathering_node_tool t
           LEFT JOIN content.gathering_equipment e ON e.equipment_asset = t.equipment_asset
           ORDER BY t.level_path, t.actor_name, t.position"#
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let key = (r.level_path, r.actor_name, r.position);
        let entry = NodeTool {
            tool: r.item_id.map(ItemId),
            experience: r.gain_experience,
            turn_s: r.drop_time,
            drops: drops.remove(&key).unwrap_or_default(),
        };
        tools.entry((key.0, key.1)).or_default().push(entry);
    }
    // K288: the median respawn the recordings measured for the class wins over the level's SpawnTime
    // (content.gathering_respawn_measured); a class with a lower bound only keeps the SpawnTime.
    sqlx::query!(
        r#"SELECT n.level_path, n.actor_name, n.location_x, n.location_y, n.location_z,
           n.rotation_pitch, n.rotation_yaw, n.rotation_roll, n.gathering_object_id,
           n.object_drop_zone_id, n.crafting_type, n.game_object_spawn_type, n.object_level,
           n.animation_type, n.is_respawn,
           COALESCE(m.median_seconds, n.spawn_time) AS "spawn_time!",
           n.turn_item_maximum_count, n.node_class,
           n.maximum_player_count, n.minimum_gear_score, n.maximum_gear_score,
           n.minimum_action_points, n.maximum_action_points, n.minimum_grand_master_level,
           n.maximum_grand_master_level
           FROM content.map_gathering_node n
           LEFT JOIN content.gathering_respawn_measured m ON m.node_class = n.node_class
           ORDER BY n.level_path, n.actor_name"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let place = (r.level_path, r.actor_name);
        let angles: Vec3 = vector(r.rotation_pitch, r.rotation_yaw, r.rotation_roll);
        let turns =
            u8::try_from(r.turn_item_maximum_count).map_err(|_| ContentError::InvalidValue {
                table: NODE,
                column: "turn_item_maximum_count",
                value: InvalidValue::Number(i64::from(r.turn_item_maximum_count)),
            })?;
        let maximum_players = unsigned(NODE, "maximum_player_count", r.maximum_player_count)?;
        let node = GatheringNode {
            class: r.node_class,
            placement: Placement {
                location_cm: vector(r.location_x, r.location_y, r.location_z),
                rotation: Rotation {
                    pitch_deg: angles.x,
                    yaw_deg: angles.y,
                    roll_deg: angles.z,
                },
            },
            spawn_type: r.game_object_spawn_type,
            object: r.gathering_object_id,
            drop_zone: r.object_drop_zone_id,
            kind: enum_value(NODE, "crafting_type", r.crafting_type)?,
            level: r.object_level,
            stance: enum_value(NODE, "animation_type", r.animation_type)?,
            comes_back: r.is_respawn,
            respawn_s: r.spawn_time,
            turns,
            maximum_players: usize::try_from(maximum_players).unwrap_or(usize::MAX),
            gear_score: Bounds {
                least: r.minimum_gear_score,
                most: r.maximum_gear_score,
            },
            action_points: Bounds {
                least: r.minimum_action_points,
                most: r.maximum_action_points,
            },
            grand_master_level: Bounds {
                least: r.minimum_grand_master_level,
                most: r.maximum_grand_master_level,
            },
            tools: tools.remove(&place).unwrap_or_default(),
            actor_name: place.1,
        };
        Ok((place.0, node))
    })
    .collect()
}

async fn read_points(
    conn: &mut PgConnection,
) -> Result<Vec<(String, GatheringPoint)>, ContentError> {
    sqlx::query!(
        "SELECT level_path, location_x, location_y, location_z, spawn_type, maximum_object_spawn \
         FROM content.map_gathering_point ORDER BY level_path, actor_name"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let point = GatheringPoint {
            location: vector(r.location_x, r.location_y, r.location_z),
            spawn_type: r.spawn_type,
            capacity: unsigned(
                "map_gathering_point",
                "maximum_object_spawn",
                r.maximum_object_spawn,
            )?,
        };
        Ok((r.level_path, point))
    })
    .collect()
}

/// `content.gathering_item`, read for the group of an object and a tool only: the experience and the turn
/// time are the node's own, and the meaning of the secondary group is open (`gathering_item.md`).
async fn read_rules(conn: &mut PgConnection) -> Result<Vec<OperatorRule>, ContentError> {
    Ok(sqlx::query!(
        "SELECT gathering_object_id, equip_item_id, item_group_id FROM content.gathering_item \
         ORDER BY gathering_item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| OperatorRule {
        object: r.gathering_object_id,
        tool: (r.equip_item_id > 0).then_some(ItemId(r.equip_item_id)),
        group: r.item_group_id,
    })
    .collect())
}

/// `content.gathering_item_group`; its rune, duration and expiry columns have no proven unit and are not
/// read.
async fn read_operator_drops(
    conn: &mut PgConnection,
) -> Result<Vec<(i32, OperatorDrop)>, ContentError> {
    sqlx::query!(
        "SELECT group_id, minimum_zone_id, maximum_zone_id, item_id, item_count, item_flag, \
         drop_rate FROM content.gathering_item_group ORDER BY gathering_item_group_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let count = unsigned(GROUP, "item_count", r.item_count)?;
        let rate = unsigned(GROUP, "drop_rate", r.drop_rate)?;
        for (column, value, is_valid) in [
            ("item_count", r.item_count, count > 0),
            ("drop_rate", r.drop_rate, rate <= DROP_RATE_SUM),
        ] {
            if !is_valid {
                return Err(ContentError::InvalidValue {
                    table: GROUP,
                    column,
                    value: InvalidValue::Number(i64::from(value)),
                });
            }
        }
        let drop = OperatorDrop {
            zones: (r.minimum_zone_id, r.maximum_zone_id),
            item: ItemId(r.item_id),
            count,
            flag: enum_value(GROUP, "item_flag", r.item_flag)?,
            rate,
        };
        Ok((r.group_id, drop))
    })
    .collect()
}
