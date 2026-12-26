//! [`NavValidator`] over the navmesh of one level (Phase 8 Task 18; K18). The server gives every
//! instance the validator of its level (`ro-server`'s `rooms.rs`); the tests' instances keep
//! [`super::AlwaysWalkable`].

use std::sync::Arc;

use glam::Vec3;
use ro_content::NavMesh;
use ro_content::navmesh::Line;

use super::NavValidator;

/// Answers from a level's navmesh; without one it accepts every position and every line, as
/// [`super::AlwaysWalkable`] does. What the mesh cannot tell is accepted too: a point beside it (a
/// player on a rock), a line over too many polygons.
#[derive(Debug, Clone, Default)]
pub struct NavMeshValidator {
    mesh: Option<Arc<NavMesh>>,
}

impl NavMeshValidator {
    /// The validator of a level with the navmesh `mesh`, or of one without.
    pub fn new(mesh: Option<Arc<NavMesh>>) -> Self {
        Self { mesh }
    }

    /// The level's navmesh.
    pub fn mesh(&self) -> Option<&Arc<NavMesh>> {
        self.mesh.as_ref()
    }
}

impl NavValidator for NavMeshValidator {
    /// Whether the mesh, of any floor, lies within the agent's radius beside `pos`: the mesh ends
    /// that far before a wall, where a player may still stand. The height is not looked at.
    fn is_walkable(&self, pos: Vec3) -> bool {
        self.mesh.as_ref().is_none_or(|mesh| {
            mesh.is_near(f64::from(pos.x), f64::from(pos.y), mesh.agent().radius_cm)
        })
    }

    /// Whether a body can **walk** straight from `a` to `b`, both at the height of the feet: a
    /// centre 95 cm up can be nearer to the floor above. This is stricter than sight: a gap in the
    /// mesh that one can look across (water, a ledge, a low fence) blocks it as a wall does. The
    /// client's files give the server no collision to look through (guessed, to be registered).
    fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool {
        let Some(mesh) = &self.mesh else {
            return true;
        };
        let (a, b) = (a.as_dvec3(), b.as_dvec3());
        if mesh.poly_at(b).is_none() {
            return true;
        }
        !matches!(mesh.straight_line(a, b), Line::Blocked(_))
    }

    fn mesh(&self) -> Option<&Arc<NavMesh>> {
        self.mesh.as_ref()
    }
}
