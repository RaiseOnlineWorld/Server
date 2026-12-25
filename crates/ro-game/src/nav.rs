//! Navigation validation (spec 13, K18): the interface exists from the start; the real navmesh
//! arrives in Phase 8. The ground height under a position ([`GroundHeight`], Phase 4 Task 4b) comes
//! from the exported grids of every level (K178, K182, K185). [`NavMeshValidator`] and the path search
//! ([`path`]) work on the exported navmesh of a level (Phase 8 Task 9); no instance uses them yet.

mod mesh;
pub mod path;

use glam::Vec3;

pub use mesh::NavMeshValidator;

/// Answers whether positions are reachable. Implementations are read-only and shared by `Arc`.
pub trait NavValidator: Send + Sync {
    /// Whether a unit may stand at `pos`.
    fn is_walkable(&self, pos: Vec3) -> bool;
    /// Whether nothing blocks the straight line from `a` to `b`.
    fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool;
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
