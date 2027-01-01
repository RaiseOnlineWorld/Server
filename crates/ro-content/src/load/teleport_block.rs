//! Loading the teleport-closed areas (`content.map_region` rows whose `region_info` is
//! `SpecialRegionInfo::RegionTeleportDisbaled`, the curves `Position` and `Scale` of `content.map_region_point`;
//! Phase 11 BATCH17-A, RE A5/E5, [`crate::teleport_block`]).

use std::collections::BTreeMap;

use ro_protocol::enums::SpecialRegionInfo;
use sqlx::PgConnection;

use super::{coordinate, enum_value, vector};
use crate::fishing::SplinePoint;
use crate::teleport_block::{TeleportBlock, TeleportBlockTable};
use crate::{ContentError, Rotation};

/// The curve of the spline's points, and the one of its widths.
const POSITION: &str = "Position";
const SCALE: &str = "Scale";

/// Every teleport-closed area of every level.
pub(super) async fn read_teleport_blocks(
    conn: &mut PgConnection,
) -> Result<TeleportBlockTable, ContentError> {
    let mut regions = Vec::new();
    for r in sqlx::query!(
        r#"SELECT level_path, actor_name, region_info AS "region_info!",
                  location_x, location_y, location_z, rotation_pitch, rotation_yaw, rotation_roll,
                  scale_x, scale_y, scale_z
           FROM content.map_region WHERE region_info IS NOT NULL
           ORDER BY level_path, actor_name"#
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let rule: SpecialRegionInfo = enum_value("map_region", "region_info", r.region_info)?;
        if rule == SpecialRegionInfo::RegionTeleportDisbaled {
            regions.push(r);
        }
    }
    if regions.is_empty() {
        return Ok(TeleportBlockTable::default());
    }
    let mut curves: BTreeMap<(String, String, String), Vec<SplinePoint>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT p.level_path, p.actor_name, p.curve, p.value_x, p.value_y, p.value_z, \
         p.arrive_tangent_x, p.arrive_tangent_y, p.arrive_tangent_z, \
         p.leave_tangent_x, p.leave_tangent_y, p.leave_tangent_z \
         FROM content.map_region_point p JOIN content.map_region g USING (level_path, actor_name) \
         WHERE g.region_info IS NOT NULL AND p.curve IN ('Position', 'Scale') \
         ORDER BY p.level_path, p.actor_name, p.curve, p.point_index"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let point = SplinePoint {
            position: vector(r.value_x, r.value_y, r.value_z),
            arrive: vector(r.arrive_tangent_x, r.arrive_tangent_y, r.arrive_tangent_z),
            leave: vector(r.leave_tangent_x, r.leave_tangent_y, r.leave_tangent_z),
        };
        curves
            .entry((r.level_path, r.actor_name, r.curve))
            .or_default()
            .push(point);
    }
    let mut blocks = Vec::with_capacity(regions.len());
    for r in regions {
        let mut curve = |name: &str| {
            let key = (r.level_path.clone(), r.actor_name.clone(), name.to_owned());
            curves.remove(&key).unwrap_or_default()
        };
        let (path, widths) = (curve(POSITION), curve(SCALE));
        let place = (
            vector(r.location_x, r.location_y, r.location_z),
            Rotation {
                pitch_deg: coordinate(r.rotation_pitch),
                yaw_deg: coordinate(r.rotation_yaw),
                roll_deg: coordinate(r.rotation_roll),
            },
            vector(r.scale_x, r.scale_y, r.scale_z),
        );
        let block = TeleportBlock::new(r.actor_name, place, &path, &widths);
        blocks.push((r.level_path, block));
    }
    Ok(TeleportBlockTable::new(blocks))
}
