//! Navigation validation (spec 13, K18): the interface exists from the start; the real navmesh
//! arrives in Phase 8. The ground height under a position ([`GroundHeight`], Phase 4 Task 4b) comes
//! from the exported grids of every level (K178, K182, K185). [`NavMeshValidator`] answers from the
//! exported navmesh of a level (Phase 8 Task 9), the path search ([`path`]) finds the way around an
//! obstacle and [`steer`] keeps the monsters' ways between ticks (Phase 8 Task 18).
//!
//! **What the instance does with it (Task 18).** A player's move off the mesh is only counted, never
//! refused (`zone::tcp_session::movement`); a monster whose straight walk is blocked follows a way
//! ([`steer`]); the aggro triggers and attack rows that ask for line of sight ask
//! [`NavValidator::line_of_sight`]; a town return, a spawn draw, a wander point (P9-467) and an
//! arrival from another zone (P9-466, at entry) are put on the mesh ([`NavValidator::project`]). A
//! level without a navmesh accepts every position and every line.

mod mesh;
pub mod path;
pub mod steer;

use std::sync::Arc;

use glam::Vec3;
use ro_content::NavMesh;

pub use mesh::NavMeshValidator;

/// Answers whether positions are reachable. Implementations are read-only and shared by `Arc`.
pub trait NavValidator: Send + Sync {
    /// Whether a unit may stand at `pos`.
    fn is_walkable(&self, pos: Vec3) -> bool;
    /// Whether nothing blocks the straight line from `a` to `b`.
    fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool;

    /// The level's navmesh, which the path search walks ([`steer`]); `None`: every way is straight.
    fn mesh(&self) -> Option<&Arc<NavMesh>> {
        None
    }

    /// The point of the mesh nearest to `feet` (a position at the height of the feet), at most
    /// `radius_cm` away in space, with the mesh's height there. `feet` itself without a mesh (every
    /// position is accepted); `None` when the mesh lies farther: the caller keeps its point.
    fn project(&self, feet: Vec3, radius_cm: f64) -> Option<Vec3> {
        match self.mesh() {
            None => Some(feet),
            Some(mesh) => mesh
                .nearest(feet.as_dvec3(), radius_cm)
                .map(|(_, point)| point.as_vec3()),
        }
    }
}

/// How far a server-chosen spot (a town return, a spawn draw) is moved to reach the mesh, cm
/// (guessed, `docs/phase-8/guessed-values.md`): the path search's snap ([`path::SNAP_CM`]). A spot
/// farther from the mesh keeps its place: the mesh cannot tell it (a roof, a rock).
pub const PROJECT_CM: f64 = path::SNAP_CM;

/// `spot` (a location, whatever its height) moved across onto the mesh of `nav`: its X and Y become
/// those of the mesh point nearest to `(spot.x, spot.y, feet_z)` within [`PROJECT_CM`], its Z stays
/// (the ground rules put it on the ground afterwards). `spot` itself without a mesh or when the
/// mesh lies farther.
pub fn onto_mesh(nav: &dyn NavValidator, spot: Vec3, feet_z: f32) -> Vec3 {
    match nav.project(spot.with_z(feet_z), PROJECT_CM) {
        Some(point) => Vec3::new(point.x, point.y, spot.z),
        None => spot,
    }
}

/// Accepts every position and every line (K18: no navmesh yet).
#[derive(Debug, Clone, Copy, Default)]
pub struct AlwaysWalkable;

impl NavValidator for AlwaysWalkable {
    fn is_walkable(&self, _pos: Vec3) -> bool {
        true
    }

    fn line_of_sight(&self, _a: Vec3, _b: Vec3) -> bool {
        true
    }
}

/// The ground height under a position (Phase 4 Task 4b; K178, K182): the walkable surface a
/// spawned NPC stands on, with the two rules of `docs/phase-4/ground-height.md` section 7c.
/// Implementations are read-only and shared. Both answer `None` without ground data there (no grid
/// for the level, outside it, a cell without a layer, a coordinate that is not finite).
pub trait GroundHeight: Send + Sync {
    /// Where a unit placed at `(x, y)` of the level `level` (its path, `/Game/Maps/Dorion/L_Dorion`)
    /// at height `z` stands: the highest layer at or below `z` plus the level's step, else the
    /// nearest one (a spawn, a respawn, a server placement).
    fn ground_at(&self, level: &str, x: f32, y: f32, z: f32) -> Option<f32>;
    /// Where a body that walks to `(x, y)` with its feet at height `z` stands: the nearest layer, a
    /// tie going to the lower one. A terrain that rises more than one step between two cells then
    /// never drops the body to a deeper layer.
    fn step_at(&self, level: &str, x: f32, y: f32, z: f32) -> Option<f32>;
}

/// The grids of `data/zones/<build>/` that the content holds.
impl GroundHeight for ro_content::GroundGrids {
    fn ground_at(&self, level: &str, x: f32, y: f32, z: f32) -> Option<f32> {
        let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
        ro_content::GroundGrids::ground_at(self, level, x, y, z).and_then(exact_f32)
    }

    fn step_at(&self, level: &str, x: f32, y: f32, z: f32) -> Option<f32> {
        let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
        ro_content::GroundGrids::step_at(self, level, x, y, z).and_then(exact_f32)
    }
}

/// A whole-cm height as `f32`; a magnitude of 2^24 cm or more (in no file of build 2026-12-04) is
/// refused rather than rounded.
pub(crate) fn exact_f32(height: i32) -> Option<f32> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "below 2^24 in magnitude, exact in f32"
    )]
    (height.unsigned_abs() < (1 << f32::MANTISSA_DIGITS)).then_some(height as f32)
}
