//! Loading the fish, the rods and the fishing areas (Phase 4 Task 32, [`crate::fishing`]).

use std::collections::BTreeMap;

use glam::Vec3;
use ro_util::ItemId;
use sqlx::PgConnection;

use super::{unsigned, vector};
use crate::fishing::{
    FISH_TIERS, Fish, FishingArea, FishingRod, FishingTable, SplinePoint, spline_line,
};
use crate::swept_area::SweptArea;
use crate::{ContentError, InvalidValue, Rotation};

/// A level and an actor name.
type Place = (String, String);

pub(super) async fn read_fishing(conn: &mut PgConnection) -> Result<FishingTable, ContentError> {
    let mut fish: Vec<Fish> = sqlx::query!(
        "SELECT fish_asset, drop_item_id, fish_weight, watch_minimum, watch_rate, fish_experience \
         FROM content.fish ORDER BY fish_asset"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| Fish {
        asset: r.fish_asset,
        item: ItemId(r.drop_item_id),
        weight: r.fish_weight,
        pull_seconds: r.watch_minimum,
        catch_percent: r.watch_rate,
        experience: r.fish_experience,
    })
    .collect();
    let rods: Vec<FishingRod> = sqlx::query!(
        "SELECT fishing_rod_asset, item_id, item_level, minimum_watch_fish_time, \
         maximum_watch_fish_time, watch_speed_bonus, rate_bonus, experience_bonus \
         FROM content.fishing_rod ORDER BY fishing_rod_asset"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| FishingRod {
        asset: r.fishing_rod_asset,
        item: ItemId(r.item_id),
        level: i32::from(r.item_level),
        minimum_wait_s: r.minimum_watch_fish_time,
        maximum_wait_s: r.maximum_watch_fish_time,
        speed_percent: r.watch_speed_bonus,
        catch_percent: r.rate_bonus,
        experience_percent: r.experience_bonus,
    })
    .collect();
    let mut areas = read_areas(conn).await?;
    // The official values the levels do not carry (forum F 20948, F 31235; Phase 11 forum work package 4.4).
    crate::fishing::official::apply(&mut fish, &rods, &mut areas);
    Ok(FishingTable::new(fish, rods, areas))
}

async fn read_areas(conn: &mut PgConnection) -> Result<Vec<(String, FishingArea)>, ContentError> {
    let mut points: BTreeMap<Place, Vec<SplinePoint>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT level_path, actor_name, position_x, position_y, position_z, arrive_tangent_x, \
         arrive_tangent_y, arrive_tangent_z, leave_tangent_x, leave_tangent_y, leave_tangent_z \
         FROM content.map_fishing_area_spline_point ORDER BY level_path, actor_name, point_index"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let point = SplinePoint {
            position: vector(r.position_x, r.position_y, r.position_z),
            arrive: vector(r.arrive_tangent_x, r.arrive_tangent_y, r.arrive_tangent_z),
            leave: vector(r.leave_tangent_x, r.leave_tangent_y, r.leave_tangent_z),
        };
        points
            .entry((r.level_path, r.actor_name))
            .or_default()
            .push(point);
    }
    let mut rods: BTreeMap<Place, Vec<String>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT level_path, actor_name, fishing_rod_asset FROM content.map_fishing_area_rod \
         ORDER BY level_path, actor_name, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        rods.entry((r.level_path, r.actor_name))
            .or_default()
            .push(r.fishing_rod_asset);
    }
    let mut fish: BTreeMap<Place, [Vec<(String, u32)>; FISH_TIERS]> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT level_path, actor_name, tier, fish_asset, drop_count \
         FROM content.map_fishing_area_fish ORDER BY level_path, actor_name, tier, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let count = unsigned("map_fishing_area_fish", "drop_count", r.drop_count)?;
        let tiers = fish.entry((r.level_path, r.actor_name)).or_default();
        usize::try_from(r.tier)
            .ok()
            .and_then(|tier| tiers.get_mut(tier.checked_sub(1)?))
            .ok_or(ContentError::InvalidValue {
                table: "map_fishing_area_fish",
                column: "tier",
                value: InvalidValue::Number(i64::from(r.tier)),
            })?
            .push((r.fish_asset, count));
    }
    sqlx::query!(
        "SELECT level_path, actor_name, location_x, location_y, location_z, rotation_pitch, \
         rotation_yaw, rotation_roll, scale_x, scale_y, scale_z, use_item_id, maximum_player_count \
         FROM content.map_fishing_area ORDER BY level_path, actor_name"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let place = (r.level_path, r.actor_name);
        let angles: Vec3 = vector(r.rotation_pitch, r.rotation_yaw, r.rotation_roll);
        let rotation = Rotation {
            pitch_deg: angles.x,
            yaw_deg: angles.y,
            roll_deg: angles.z,
        };
        let path = points.get(&place).map_or(&[][..], Vec::as_slice);
        let location = vector(r.location_x, r.location_y, r.location_z);
        let scale = vector(r.scale_x, r.scale_y, r.scale_z);
        let line = spline_line(path, location, rotation, scale);
        // A fishing area has no scale curve: the mesh keeps its own width along the spline.
        let volume =
            (path.len() >= 2).then(|| SweptArea::new((location, rotation, scale), path, &[]));
        let maximum = unsigned(
            "map_fishing_area",
            "maximum_player_count",
            r.maximum_player_count,
        )?;
        let area = FishingArea {
            bait: (r.use_item_id > 0).then_some(ItemId(r.use_item_id)),
            maximum_players: usize::try_from(maximum).unwrap_or(usize::MAX),
            line,
            volume,
            rods: rods.remove(&place).unwrap_or_default(),
            fish: fish.remove(&place).unwrap_or_default(),
            actor_name: place.1,
        };
        Ok((place.0, area))
    })
    .collect()
}
