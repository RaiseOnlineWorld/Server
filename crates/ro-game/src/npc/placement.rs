//! Where a spawned body stands (K98 O-3, seeded; plan Phase 3 Task 18).
//!
//! A spot drawn uniformly in the disc of the point's radius at the point's height (D-5: no navmesh;
//! Rise draws "random navigable points inside Radius", `event-spawn-model.md` §1.2), or, for a point
//! with locations, on one of its locations inside that location's radius
//! ([`ro_content::placement`]). A boss takes a random yaw (Rise). A field-slot body takes the point's
//! yaw, which is 0 where the level does not rotate the actor (G-P3-05: the facing of a monster a
//! `BP_SpawnerSlot_C` spawns is unknown; **guessed**, registered). A boss point without locations is
//! placed on the point (registered). Pitch and roll are 0: a body stands upright.

use rand::RngExt;
use ro_content::placement::{choose_point, random_point_within};
use ro_content::{Placement, Rotation, SpawnPointDef, SpawnerClass};

/// A boss's random yaw lies in `0.0..360.0` degrees.
const FULL_TURN_DEG: f32 = 360.0;

/// A placement for one body of `point`, drawn from `rng`: the location (if any), the spot, then a
/// boss's yaw.
pub(super) fn draw(point: &SpawnPointDef, rng: &mut impl rand::Rng) -> Placement {
    let (center, radius_cm) = match choose_point(&point.locations, rng) {
        Some(location) => (location.placement.location_cm, location.radius_cm),
        None => (point.placement.location_cm, point.radius_cm),
    };
    let location_cm = random_point_within(center, radius_cm, rng);
    let yaw_deg = if point.class == SpawnerClass::Boss {
        rng.random_range(0.0..FULL_TURN_DEG)
    } else {
        point.placement.rotation.yaw_deg
    };
    Placement {
        location_cm,
        rotation: Rotation {
            pitch_deg: 0.0,
            yaw_deg,
            roll_deg: 0.0,
        },
    }
}
