//! Loading the NPC templates, the level actors and the NPC init seeds.

use std::collections::BTreeMap;

use ro_protocol::enums::Nation;
use ro_util::NpcId;
use sqlx::PgConnection;

use super::{coordinate, status, vector};
use crate::npc::{
    LevelActor, NpcDescription, NpcInitSeed, NpcPresentation, NpcTable, NpcTemplate, Placement,
    Rotation,
};
use crate::{ContentError, InvalidValue, ValueStatus};

pub(super) async fn read_npcs(conn: &mut PgConnection) -> Result<NpcTable, ContentError> {
    let templates = sqlx::query!(
        "SELECT npc_id, name, actor_class_path, skeletal_mesh_path, animation_instance_path, \
         capsule_height, capsule_radius, pawn_capsule_height, pawn_capsule_radius, scale_x, scale_y, \
         scale_z, family_type, npc_title, is_target_select_disabled, box_life \
         FROM content.npc_template ORDER BY npc_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| NpcTemplate {
        npc_id: NpcId(r.npc_id),
        name: r.name,
        actor_class_path: r.actor_class_path,
        skeletal_mesh_path: r.skeletal_mesh_path,
        animation_instance_path: r.animation_instance_path,
        capsule_height_cm: r.capsule_height,
        capsule_radius_cm: r.capsule_radius,
        pawn_capsule_height_cm: r.pawn_capsule_height,
        pawn_capsule_radius_cm: r.pawn_capsule_radius,
        scale_x: r.scale_x,
        scale_y: r.scale_y,
        scale_z: r.scale_z,
        family_type: r.family_type,
        npc_title: r.npc_title,
        is_target_select_disabled: r.is_target_select_disabled,
        box_life: crate::npc::RawBoxLife(r.box_life),
    })
    .collect();
    let level_actors = read_level_actors(conn).await?;
    let init_seeds = read_npc_init_seeds(conn).await?;
    let presentations = read_presentations(conn).await?;
    Ok(NpcTable::new(templates, level_actors, init_seeds).with_presentations(presentations))
}

/// `content.map_npc_presentation`, every level (map_npc_presentation.md).
async fn read_presentations(
    conn: &mut PgConnection,
) -> Result<Vec<(String, String, NpcPresentation)>, ContentError> {
    const TABLE: &str = "map_npc_presentation";
    let rows = sqlx::query!(
        "SELECT level_path, actor_name, window_path, nation, description_key, description, \
         is_tutorial FROM content.map_npc_presentation \
         ORDER BY level_path COLLATE \"C\", actor_name COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?;
    let invalid = |column, value| ContentError::InvalidValue {
        table: TABLE,
        column,
        value,
    };
    rows.into_iter()
        .map(|r| {
            let nation = r
                .nation
                .map(|raw| {
                    u8::try_from(raw)
                        .ok()
                        .and_then(|n| Nation::try_from(n).ok())
                        .ok_or_else(|| invalid("nation", InvalidValue::Text(raw.to_string())))
                })
                .transpose()?;
            let description = match (r.description_key, r.description) {
                (Some(key), Some(source)) => Some(NpcDescription { key, source }),
                (None, None) => None,
                _ => {
                    return Err(invalid(
                        "description",
                        InvalidValue::Text(format!(
                            "{}:{} has a key without a text or a text without a key",
                            r.level_path, r.actor_name
                        )),
                    ));
                }
            };
            let values = NpcPresentation {
                window_path: r.window_path,
                nation,
                description,
                is_tutorial: r.is_tutorial,
            };
            Ok((r.level_path, r.actor_name, values))
        })
        .collect()
}

/// `content.map_replicated_actor` per level, by actor name (map_replicated_actor.md).
async fn read_level_actors(
    conn: &mut PgConnection,
) -> Result<BTreeMap<String, Vec<LevelActor>>, ContentError> {
    const TABLE: &str = "map_replicated_actor";
    let rows = sqlx::query!(
        "SELECT level_path, actor_name, actor_class, npc_id, location_x, location_y, location_z, \
         rotation_pitch, rotation_yaw, rotation_roll FROM content.map_replicated_actor \
         ORDER BY level_path COLLATE \"C\", actor_name COLLATE \"C\""
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut levels: BTreeMap<String, Vec<LevelActor>> = BTreeMap::new();
    for r in rows {
        let placement = match (
            r.location_x,
            r.location_y,
            r.location_z,
            r.rotation_pitch,
            r.rotation_yaw,
            r.rotation_roll,
        ) {
            (Some(x), Some(y), Some(z), Some(pitch), Some(yaw), Some(roll)) => Some(Placement {
                location_cm: vector(x, y, z),
                rotation: Rotation {
                    pitch_deg: coordinate(pitch),
                    yaw_deg: coordinate(yaw),
                    roll_deg: coordinate(roll),
                },
            }),
            (None, None, None, None, None, None) => None,
            _ => {
                return Err(ContentError::InvalidValue {
                    table: TABLE,
                    column: "location_x",
                    value: InvalidValue::Text(format!(
                        "{}:{} has a partial transform",
                        r.level_path, r.actor_name
                    )),
                });
            }
        };
        levels.entry(r.level_path).or_default().push(LevelActor {
            actor_name: r.actor_name,
            actor_class: r.actor_class,
            npc_id: r.npc_id.map(NpcId),
            placement,
        });
    }
    Ok(levels)
}

/// The seven `npc_stat` columns of an `InitNpcClinet` seed (npc_init_seed.md section 2).
const INIT_COLUMNS: [&str; 7] = [
    "name",
    "npc_type",
    "selling_group",
    "level",
    "title",
    "box_drop_type",
    "maximum_health",
];

/// The `npc_stat` column of an NPC's maximum MP: part of a seed when filled (TCP 0x03/0x05).
const MANA_COLUMN: &str = "maximum_mana";

/// The `InitNpcClinet` values of `content.npc_stat` (npc_init_seed.md): the rows whose seven init
/// columns are all filled, with their `maximum_mana` (TCP 0x03/0x05 NPC entries; may be NULL) and the
/// weakest status of those values; each of the seven, and a filled `maximum_mana`, needs its status
/// row. The status row of a NULL `maximum_mana` describes no value of the seed and is not folded in
/// (G-Q-49).
async fn read_npc_init_seeds(conn: &mut PgConnection) -> Result<Vec<NpcInitSeed>, ContentError> {
    const TABLE: &str = "npc_stat";
    const STATUS_TABLE: &str = "npc_stat_value_status";
    let statuses = sqlx::query!(
        "SELECT npc_id, column_name, value_status FROM content.npc_stat_value_status \
         WHERE column_name IN ('name', 'npc_type', 'selling_group', 'level', 'title', \
         'box_drop_type', 'maximum_health', 'maximum_mana') ORDER BY npc_id, column_name"
    )
    .fetch_all(&mut *conn)
    .await?;
    // per NPC: the status of each column that has a status row
    let mut evidence: BTreeMap<i32, BTreeMap<String, ValueStatus>> = BTreeMap::new();
    for r in statuses {
        let parsed = status(STATUS_TABLE, "value_status", &r.value_status)?;
        evidence
            .entry(r.npc_id)
            .or_default()
            .insert(r.column_name, parsed);
    }
    let rows = sqlx::query!(
        "SELECT npc_id, name AS \"name!\", npc_type AS \"npc_type!\", \
         selling_group AS \"selling_group!\", level AS \"level!\", title AS \"title!\", \
         box_drop_type AS \"box_drop_type!\", maximum_health AS \"maximum_health!\", \
         maximum_mana FROM content.npc_stat \
         WHERE name IS NOT NULL AND npc_type IS NOT NULL AND selling_group IS NOT NULL \
         AND level IS NOT NULL AND title IS NOT NULL AND box_drop_type IS NOT NULL \
         AND maximum_health IS NOT NULL ORDER BY npc_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut seeds = Vec::with_capacity(rows.len());
    for r in rows {
        let byte = |column: &'static str, value: i16| {
            u8::try_from(value).map_err(|_| ContentError::InvalidValue {
                table: TABLE,
                column,
                value: InvalidValue::Number(i64::from(value)),
            })
        };
        // every seeded value carries its evidence (R-PROTO-10): a seed is refused unless each of its
        // seven init columns has a status row, so a missing guessed row can never read as observed
        let Some(columns) = evidence.get(&r.npc_id) else {
            return Err(ContentError::InvalidValue {
                table: STATUS_TABLE,
                column: "npc_id",
                value: InvalidValue::Number(i64::from(r.npc_id)),
            });
        };
        let mana = r.maximum_mana.map(|_| MANA_COLUMN);
        // the weakest status of the values the seed holds: the seven, and a filled maximum_mana
        let mut status = ValueStatus::Verified;
        for column in INIT_COLUMNS.iter().chain(mana.as_ref()) {
            let Some(parsed) = columns.get(*column) else {
                return Err(ContentError::InvalidValue {
                    table: STATUS_TABLE,
                    column: "column_name",
                    value: InvalidValue::Text(format!(
                        "npc {} has no status row for {column}",
                        r.npc_id
                    )),
                });
            };
            status = weaker(status, *parsed);
        }
        seeds.push(NpcInitSeed {
            npc_id: NpcId(r.npc_id),
            name: r.name,
            npc_type: byte("npc_type", r.npc_type)?,
            selling_group: r.selling_group,
            level: r.level,
            title: i32::from(r.title),
            box_drop_type: byte("box_drop_type", r.box_drop_type)?,
            maximum_health: r.maximum_health,
            maximum_mana: r.maximum_mana,
            status,
        });
    }
    Ok(seeds)
}

/// The weaker of two statuses: guessed < observed < verified.
fn weaker(a: ValueStatus, b: ValueStatus) -> ValueStatus {
    let rank = |s: ValueStatus| match s {
        ValueStatus::Guessed => 0,
        ValueStatus::Observed => 1,
        ValueStatus::Verified => 2,
    };
    if rank(b) < rank(a) { b } else { a }
}
