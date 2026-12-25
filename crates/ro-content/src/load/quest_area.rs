//! Loading the quest areas (`content.map_region` rows with a `quest_area_type`, the curves `Position` and
//! `Scale` of `content.map_region_point`; Phase 5 Task 10, [`crate::quest_area`]).

use std::collections::BTreeMap;

use sqlx::PgConnection;

use super::{coordinate, enum_value, vector};
use crate::fishing::SplinePoint;
use crate::quest_area::{QuestArea, QuestAreaTable};
use crate::{ContentError, Rotation};

/// The curve of the spline's points, and the one of its widths.
const POSITION: &str = "Position";
const SCALE: &str = "Scale";

/// Every quest area of every level.
pub(super) async fn read_quest_areas(
    conn: &mut PgConnection,
) -> Result<QuestAreaTable, ContentError> {
    let mut curves: BTreeMap<(String, String, String), Vec<SplinePoint>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT p.level_path, p.actor_name, p.curve, p.value_x, p.value_y, p.value_z, \
         p.arrive_tangent_x, p.arrive_tangent_y, p.arrive_tangent_z, \
         p.leave_tangent_x, p.leave_tangent_y, p.leave_tangent_z \
         FROM content.map_region_point p JOIN content.map_region g USING (level_path, actor_name) \
         WHERE g.quest_area_type IS NOT NULL AND p.curve IN ('Position', 'Scale') \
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
    let mut areas = Vec::new();
    for r in sqlx::query!(
        r#"SELECT level_path, actor_name, quest_area_type AS "quest_area_type!",
                  location_x, location_y, location_z, rotation_pitch, rotation_yaw, rotation_roll,
                  scale_x, scale_y, scale_z
           FROM content.map_region WHERE quest_area_type IS NOT NULL
           ORDER BY level_path, actor_name"#
    )
    .fetch_all(&mut *conn)
    .await?
    {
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
        let kind = enum_value("map_region", "quest_area_type", r.quest_area_type)?;
        let area = QuestArea::new(r.actor_name, kind, place, &path, &widths);
        areas.push((r.level_path, area));
    }
    Ok(QuestAreaTable::new(areas))
}
