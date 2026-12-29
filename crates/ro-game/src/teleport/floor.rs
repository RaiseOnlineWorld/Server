//! Levels with floors (Phase 5 Task 5c, K219 (2); `docs/phase-5/narun-tower.md`): Narun Tower, whose 20
//! floors are places of one level and one instance, 3.3 km and more apart. The floor gates client 17.0.1 adds to the
//! open valleys (content 0914, P9-539) lead to points of their own level without making it one of floors
//! (`is_floor_level`, K397 (7)).
//!
//! - **Up and down.** The floor gates are gates ([`super::gate`]): the same request, the same checks,
//!   the same landing (s2c 0x05 selector 1). There is no floor message. A floor's start point says
//!   from which level on a player may go there ([`ro_content::FloorGateActor`]).
//! - **Landing.** A floor ends in the open, and at some of its start points the ground ends inside the
//!   point's radius. `landing_disks` keeps every landing on the ground.
//! - **Falling.** A client that reports a position below the lowest ground of the level fell out of it:
//!   `catch_fall` puts the player back at the start of the floor it fell from, unhurt. Guessed: what the
//!   official server does is not known. It needs no rule at the login: a player saved in mid-air goes
//!   on falling and is caught.
//! - **Who sees whom.** Interest management goes by distance (80 to 150 m), so two floors never see
//!   each other. What the client says about its sublevels changes nothing (`zone::streaming`).

use super::town::TownPoint;
use crate::effect::Effect;
use crate::gm::is_full_gm;
use crate::instance::{Instance, InstancePlayer};
use crate::nav::exact_f32;
use crate::unit::UnitRef;
use glam::Vec3;
use ro_content::{Content, StartPoint};
use ro_util::Gold;
use std::time::Instant;

/// The landing disks of `points` (K306: those with ground under them, [`TownPoint::on_ground`]), in a level with
/// floors no larger than the ground around each point (Narun Tower, Phase 5 Task 5c).
pub(crate) fn landing_disks<'a>(
    points: impl IntoIterator<Item = &'a StartPoint>,
    content: &Content,
) -> Vec<TownPoint> {
    points
        .into_iter()
        .filter_map(|point| {
            let disk = TownPoint::on_ground(&content.ground, [point]).pop()?;
            Some(within_floor(point, disk, content))
        })
        .collect()
}

/// `disk` of `point`, no larger than the ground around it where the level has floors.
fn within_floor(point: &StartPoint, disk: TownPoint, content: &Content) -> TownPoint {
    if !content.gates.has_floors(&point.level_path) {
        return disk;
    }
    let Some(ground) = content.ground.level(&point.level_path) else {
        return disk;
    };
    let grounded = ground.grounded_radius(
        f64::from(disk.center.x),
        f64::from(disk.center.y),
        f64::from(disk.radius_cm),
    );
    #[expect(
        clippy::cast_possible_truncation,
        reason = "at most the point's own f32 radius"
    )]
    let radius_cm = grounded as f32;
    TownPoint { radius_cm, ..disk }
}

/// The start of the floor that a body at `position` fell from: the nearest floor start with ground
/// under it, so that the catch always has a landing disk (a start without one would put the player
/// nowhere and be tried again at every move). `None` in a level without floors or ground data, for a
/// position that is not below all ground of the level, and when no floor start has ground.
fn floor_fallen_from<'c>(
    content: &'c Content,
    level_path: &'c str,
    position: Vec3,
) -> Option<&'c StartPoint> {
    if !content.gates.has_floors(level_path) {
        return None;
    }
    let lowest = exact_f32(content.ground.level(level_path)?.grid().lowest())?;
    if position.z >= lowest {
        return None;
    }
    let away = |point: &StartPoint| (point.location_cm - position).truncate().length_squared();
    content
        .gates
        .floor_points(level_path)
        .filter(|point| !landing_disks([*point], content).is_empty())
        .min_by(|a, b| away(a).total_cmp(&away(b)))
}

/// Compute: puts the player back when one of the moves accepted since `first` (an index into `out`)
/// lies below all ground of a level with floors. A full GM moves as it likes (K131).
pub(crate) fn catch_fall(
    instance: &Instance,
    placed: &InstancePlayer,
    unit: UnitRef,
    first: usize,
    now: Instant,
    out: &mut Vec<Effect>,
) {
    let Some(zone) = instance.zone() else {
        return;
    };
    let content = instance.content();
    let start = out
        .get(first..)
        .unwrap_or_default()
        .iter()
        .find_map(|effect| match effect {
            Effect::ClientMove { position, .. } => {
                floor_fallen_from(content, &zone.level_path, *position)
            }
            _ => None,
        });
    let Some(start) = start else {
        return;
    };
    // Two states of one tick: one way back.
    let caught = out
        .iter()
        .any(|effect| matches!(effect, Effect::GateTeleport { unit: of, .. } if *of == unit));
    if caught || is_full_gm(placed.player.authority) {
        return;
    }
    let points = landing_disks([start], content);
    if points.is_empty() {
        // `floor_fallen_from` keeps only grounded starts; nothing to land on is no catch.
        return;
    }
    tracing::info!(
        character_id = placed.player.character.0,
        floor = start.actor_name,
        "player below all ground of the level put back on its floor"
    );
    out.push(Effect::GateTeleport {
        unit,
        points,
        at: now,
        cost: Gold(0),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::ground::GridSpec;
    use ro_content::test_support::ContentBuilder;
    use ro_content::{
        FloorGateActor, FloorTarget, LayeredGrid, LevelSelection, Nation, ValueStatus, ZoneLevel,
    };
    use ro_util::{ClientBuild, ZoneId};

    const TOWER: &str = "/Game/Maps/Tower/L_Tower";

    fn floor(actor: &str, x: f32) -> StartPoint {
        StartPoint {
            level_path: TOWER.to_owned(),
            actor_name: actor.to_owned(),
            location_cm: Vec3::new(x, 0.0, 100.0),
            rotation_pitch_deg: 0.0,
            rotation_yaw_deg: 0.0,
            rotation_roll_deg: 0.0,
            town_nation: Nation::Karus,
            random_radius_cm: 750.0,
            nation: Nation::Karus,
            minimum_level: 1,
            maximum_level: 70,
            level_number: 0,
            gate_name: String::new(),
            player_level_cap: 0,
        }
    }

    /// Two floors 6000 cm apart, 2000 cm wide, the second with a pit at -960; between them no ground.
    fn content(with_gates: bool) -> Content {
        content_with(with_gates, &[])
    }

    /// [`content`] with the floor starts `extra` (name, x) that the gate leads to as well.
    fn content_with(with_gates: bool, extra: &[(&str, f32)]) -> Content {
        let mut builder = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
            .zone_level(ZoneLevel {
                zone_id: ZoneId(19000),
                level_path: TOWER.to_owned(),
                map_name: None,
                level_selection: LevelSelection::Only,
                is_default: true,
                landing_level_number: None,
                row_status: ValueStatus::Verified,
            })
            .start_point(floor("Floor1", 0.0))
            .start_point(floor("Floor2", 6000.0));
        for (name, x) in extra {
            builder = builder.start_point(floor(name, *x));
        }
        if with_gates {
            builder = builder.floor_gate(FloorGateActor {
                level_path: TOWER.to_owned(),
                actor_name: "Gate1".to_owned(),
                gate_guid: "G1".to_owned(),
                position_cm: Vec3::ZERO,
                nation: Nation::All,
                click_distance_cm: 2000.0,
                is_floor_level: true,
                targets: ["Floor1", "Floor2"]
                    .into_iter()
                    .chain(extra.iter().map(|(name, _)| *name))
                    .map(|name| FloorTarget {
                        start_point_name: name.to_owned(),
                        zone_number: 0,
                    })
                    .collect(),
            });
        }
        let mut content = builder.build().unwrap();
        // 40 x 10 cells of 200 cm from (-1000, -1000): the columns 0 to 6 and 30 to 39 have ground.
        let spec = GridSpec::new(-1000.0, -1000.0, 200.0, 40, 10).unwrap();
        let cells: Vec<Vec<i32>> = (0..400)
            .map(|i| match i % 40 {
                0..=6 | 30..=38 => vec![0],
                39 => vec![-960],
                _ => vec![],
            })
            .collect();
        content
            .ground
            .insert(TOWER, LayeredGrid::from_cells(spec, &cells).unwrap(), 35.0)
            .unwrap();
        content
    }

    #[test]
    fn a_landing_ends_where_the_floor_ends() {
        let point = floor("Floor1", 0.0);
        let disk = landing_disks([&point], &content(true))
            .pop()
            .expect("ground under the point");
        assert_eq!(disk.center, point.location_cm);
        assert_eq!(disk.radius_cm, 400.0, "the ground ends at x = 400");
        // Without floor gates the level is an ordinary one: the point keeps its radius.
        let plain = landing_disks([&point], &content(false))
            .pop()
            .expect("ground under the point");
        assert_eq!(plain.radius_cm, 750.0);
    }

    #[test]
    fn only_a_body_below_all_ground_has_fallen_and_goes_back_to_the_nearest_floor() {
        let content = content(true);
        let from = |x: f32, z: f32| {
            floor_fallen_from(&content, TOWER, Vec3::new(x, 0.0, z)).map(|p| p.actor_name.as_str())
        };
        assert_eq!(from(700.0, -961.0), Some("Floor1"));
        assert_eq!(from(4000.0, -5000.0), Some("Floor2"));
        // In the air beside the floor, and in the pit of the second floor: not yet, and not at all.
        assert_eq!(from(700.0, -500.0), None);
        assert_eq!(from(6900.0, -960.0), None);
        assert_eq!(from(0.0, 95.0), None);
    }

    /// The Phase 5 close audit B-12: a floor start with no ground under it has no landing disk, so a
    /// catch that took it would put the player nowhere and log again at every move. A body that fell
    /// nearest such a start goes back to the nearest floor start that has ground.
    #[test]
    fn a_fall_nearest_a_floor_start_without_ground_goes_to_the_nearest_grounded_one() {
        // Floor3 at x = 2500 lies over the gap (no ground from x = 400 to 5000).
        let content = content_with(true, &[("Floor3", 2500.0)]);
        let bare = floor("Floor3", 2500.0);
        assert!(
            landing_disks([&bare], &content).is_empty(),
            "vacuum guard: Floor3 has no ground"
        );
        let from = |x: f32| {
            floor_fallen_from(&content, TOWER, Vec3::new(x, 0.0, -5000.0))
                .map(|p| p.actor_name.as_str())
        };
        assert_eq!(
            from(2400.0),
            Some("Floor1"),
            "Floor3 is nearer, Floor1 has ground"
        );
        assert_eq!(from(3600.0), Some("Floor2"));
        let start = floor_fallen_from(&content, TOWER, Vec3::new(2400.0, 0.0, -5000.0)).unwrap();
        assert_eq!(landing_disks([start], &content).len(), 1, "a landing");
    }

    #[test]
    fn a_level_without_floors_or_ground_catches_nobody() {
        let deep = Vec3::new(0.0, 0.0, -50_000.0);
        assert!(floor_fallen_from(&content(false), TOWER, deep).is_none());
        let mut bare = content(true);
        bare.ground = ro_content::GroundGrids::new();
        assert!(floor_fallen_from(&bare, TOWER, deep).is_none());
    }
}
