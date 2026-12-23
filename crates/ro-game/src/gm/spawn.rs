//! A GM's monster spawn (plan Phase 3 Task 32): the admin API's `spawn`, the GM panel's
//! `Server_GmSpawnMonster(ProtoID, Count, Radius, …)` and the pawn's `GMMonsterSpawn(GMName,
//! ProtoID, Count, Radius, …)` all become one [`SpawnOrder`], carried out by the instance of the
//! character it names through the spawn manager (Task 18): each body takes its actor id from the
//! spawned NPCs' allocator (K147, K148) and is bookkept by the manager as a GM body
//! ([`crate::npc::SpawnManager::register_gm`]).
//!
//! **What is served.** `ProtoID`, `Count` and `Radius` (their meanings are the panel's, catalog
//! `social_system_component_c.toml`). The parameters whose meaning rests on the name only
//! (`IsMapMonster`, `BoxDeathTime`, `MonsterRespawnTime`, `MonsterRespawnTimeMax`, `SlotRadius`;
//! `docs/phase-3/guessed-values.md`) are decoded and not used (R-PROTO-1): a GM body never
//! respawns and is removed after its corpse time (guessed, registered).
//!
//! **Bounds.** A count of 1 to [`MAX_GM_SPAWN_COUNT`], a radius finite, at least 0 and at most
//! [`super::MAX_COORDINATE_CM`]; every placement inside the world bound ([`super::position_in_bounds`]).

use glam::Vec3;
use rand::RngExt;
use ro_content::placement::random_point_within;
use ro_content::{Placement, Rotation};
use ro_protocol::FString;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{CharacterId, NpcId};

use super::GmError;

/// The most bodies one GM spawn creates (guessed, `docs/phase-3/guessed-values.md`): no client
/// body or capture bounds the panel's `Count`; the actor ids of spawned NPCs bound it as well.
pub const MAX_GM_SPAWN_COUNT: u16 = 100;

/// A full turn in degrees: a GM body faces a random yaw in `0.0..360.0`, as a boss does (guessed).
const FULL_TURN_DEG: f32 = 360.0;

/// A GM's spawn of `count` bodies of `npc` in the instance of `near`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpawnOrder {
    /// The character whose instance gets the bodies (the GM itself for the panel).
    pub near: CharacterId,
    /// What spawns.
    pub npc: NpcId,
    /// How many bodies, 1 to [`MAX_GM_SPAWN_COUNT`].
    pub count: u16,
    /// The centre of the spawn; `None`: where `near` stands.
    pub at: Option<Vec3>,
    /// The bodies stand within this radius of the centre, cm.
    pub radius_cm: f32,
}

impl SpawnOrder {
    /// The bounds both carriers share (module documentation).
    ///
    /// # Errors
    /// [`GmError::OutOfRange`] for a count or radius outside its bounds, [`GmError::OutOfBounds`]
    /// for a centre outside the world bound.
    pub fn check(&self) -> Result<(), GmError> {
        if !(1..=MAX_GM_SPAWN_COUNT).contains(&self.count) {
            return Err(GmError::OutOfRange("count"));
        }
        radius(self.radius_cm)?;
        if let Some(at) = self.at {
            super::command::check_position(at)?;
        }
        Ok(())
    }
}

/// The count of a spawn request as the panel sends it (`Count`, `i32`).
///
/// # Errors
/// [`GmError::OutOfRange`] below 1 or above [`MAX_GM_SPAWN_COUNT`].
pub fn count(raw: i32) -> Result<u16, GmError> {
    u16::try_from(raw)
        .ok()
        .filter(|n| (1..=MAX_GM_SPAWN_COUNT).contains(n))
        .ok_or(GmError::OutOfRange("count"))
}

/// The radius of a spawn request, cm: finite, at least 0 and at most the world bound.
///
/// # Errors
/// [`GmError::OutOfRange`] otherwise.
pub fn radius(raw: f32) -> Result<f32, GmError> {
    if raw.is_finite() && (0.0..=super::MAX_COORDINATE_CM).contains(&raw) {
        Ok(raw)
    } else {
        Err(GmError::OutOfRange("radius"))
    }
}

/// The radius of the pawn's `GMMonsterSpawn` (`Radius`, `f64`), cm, within the bounds of
/// [`radius`].
///
/// # Errors
/// [`GmError::OutOfRange`] for a value outside them.
pub fn radius_f64(raw: f64) -> Result<f32, GmError> {
    if !raw.is_finite() || raw < 0.0 || raw > f64::from(super::MAX_COORDINATE_CM) {
        return Err(GmError::OutOfRange("radius"));
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a finite value within the world bound, which f32 holds"
    )]
    let cm = raw as f32;
    radius(cm)
}

/// `count` placements drawn uniformly in the disc of `radius_cm` around `center`, at its height,
/// each with a random yaw (seeded, R-ARCH-8); a spot outside the world bound is moved onto the
/// centre.
pub fn placements(
    center: Vec3,
    radius_cm: f32,
    count: u16,
    rng: &mut impl rand::Rng,
) -> Vec<Placement> {
    (0..count)
        .map(|_| {
            let spot = random_point_within(center, radius_cm, rng);
            let location_cm = if super::position_in_bounds(spot) {
                spot
            } else {
                center
            };
            Placement {
                location_cm,
                rotation: Rotation {
                    pitch_deg: 0.0,
                    yaw_deg: rng.random_range(0.0..FULL_TURN_DEG),
                    roll_deg: 0.0,
                },
            }
        })
        .collect()
}

/// `SpawnMonsterMessage(GMName, ProtoID, Count, Radius, IsMapMonster)` on the GM's own pawn after
/// its `GMMonsterSpawn` (the two share their parameters; guessed, registered): the GM's name, the
/// monster, the bodies spawned, the radius and the request's map-monster flag echoed back.
pub fn spawn_message(
    gm_name: &str,
    npc: NpcId,
    spawned: u16,
    radius_cm: f32,
    is_map_monster: bool,
) -> pawn::SpawnMonsterMessageParams {
    pawn::SpawnMonsterMessageParams {
        gm_name: Some(FString::new(gm_name)),
        proto_id: Some(npc.0),
        count: Some(i32::from(spawned)),
        radius: Some(f64::from(radius_cm)),
        is_map_monster,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn a_count_outside_one_to_the_bound_is_refused() {
        assert_eq!(count(0), Err(GmError::OutOfRange("count")));
        assert_eq!(count(-3), Err(GmError::OutOfRange("count")));
        assert_eq!(
            count(i32::from(MAX_GM_SPAWN_COUNT) + 1),
            Err(GmError::OutOfRange("count"))
        );
        assert_eq!(count(1), Ok(1));
        assert_eq!(count(i32::from(MAX_GM_SPAWN_COUNT)), Ok(MAX_GM_SPAWN_COUNT));
    }

    #[test]
    fn a_radius_must_be_finite_and_inside_the_world() {
        for bad in [
            f32::NAN,
            f32::INFINITY,
            -1.0,
            super::super::MAX_COORDINATE_CM * 2.0,
        ] {
            assert_eq!(radius(bad), Err(GmError::OutOfRange("radius")), "{bad}");
        }
        assert_eq!(radius(0.0), Ok(0.0));
        assert_eq!(radius_f64(250.0), Ok(250.0));
        assert_eq!(radius_f64(f64::NAN), Err(GmError::OutOfRange("radius")));
        assert_eq!(radius_f64(1e300), Err(GmError::OutOfRange("radius")));
    }

    #[test]
    fn placements_stay_inside_the_radius_at_the_centres_height() {
        let mut rng = StdRng::seed_from_u64(32);
        let center = Vec3::new(1000.0, -2000.0, 150.0);
        let spots = placements(center, 300.0, 50, &mut rng);
        assert_eq!(spots.len(), 50);
        for spot in &spots {
            assert!((spot.location_cm - center).truncate().length() <= 300.0 + 1e-3);
            assert!((spot.location_cm.z - center.z).abs() < f32::EPSILON);
            assert!((0.0..FULL_TURN_DEG).contains(&spot.rotation.yaw_deg));
        }
        // Radius 0: every body on the centre.
        let mut rng = StdRng::seed_from_u64(1);
        assert!(
            placements(center, 0.0, 3, &mut rng)
                .iter()
                .all(|p| p.location_cm == center)
        );
    }
}
