//! A box swept along a spline: the shape of the areas built from the mesh `FishAreaSplineBox` (the quest
//! areas, the fishing areas; G-P3-34, P9-078, P9-087). The mesh is a box of half extent 50 (verified,
//! `docs/phase-9/re-p9-078-087-fish-area-bounds.md`), swept along the actor's spline, its width and height
//! multiplied by the spline's scale curve where it has one, all of it placed by the actor's location,
//! rotation and scale (`docs/phase-9/re-p9-078-087-008-area-placements.md`). The area is kept as a line of
//! cross-sections in the actor's own space; a point is inside when it lies between two of them.

use glam::{Vec2, Vec3};

use crate::Rotation;
use crate::fishing::{SplinePoint, spline_line, turn_of};

/// Half extent of the mesh `FishAreaSplineBox` across the spline, before any scale (G-P3-34, verified).
const MESH_HALF_EXTENT: f32 = 50.0;

/// A cross-section of the area, in the actor's space.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Section {
    centre: Vec3,
    /// Half the width and half the height.
    half: Vec2,
}

/// A box swept along the spline of an actor.
#[derive(Debug, Clone, PartialEq)]
pub struct SweptArea {
    location: Vec3,
    rotation: Rotation,
    scale: Vec3,
    sections: Vec<Section>,
}

impl SweptArea {
    /// The area of the actor at `location` with the points of its spline: `path` is the curve `Position`,
    /// `widths` the curve `Scale` with the same keys. Without a width for every point the mesh keeps its own.
    pub fn new(
        (location, rotation, scale): (Vec3, Rotation, Vec3),
        path: &[SplinePoint],
        widths: &[SplinePoint],
    ) -> Self {
        // Both curves are read in the actor's own space, at the same steps.
        let own = |points: &[SplinePoint]| {
            let none = Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            };
            spline_line(points, Vec3::ZERO, none, Vec3::ONE)
        };
        let centres = own(path);
        let widths = if widths.len() == path.len() {
            own(widths)
        } else {
            vec![Vec3::ONE; centres.len()]
        };
        let sections = centres
            .into_iter()
            .zip(widths)
            .map(|(centre, width)| Section {
                centre,
                half: Vec2::new(width.y, width.z) * MESH_HALF_EXTENT,
            })
            .collect();
        Self {
            location,
            rotation,
            scale,
            sections,
        }
    }

    /// A world point inside, for a test that has to stand there.
    pub fn a_point_inside(&self) -> Option<Vec3> {
        let [from, to, ..] = self.sections.as_slice() else {
            return None;
        };
        let own = from.centre.lerp(to.centre, 0.5);
        Some(self.location + turn_of(self.rotation) * (own * self.scale))
    }

    /// Whether the world point `at` (cm) lies inside, the border included.
    pub fn contains(&self, at: Vec3) -> bool {
        self.reaches(at, 0.0)
    }

    /// Whether the world point `at` (cm) lies inside or at most `margin_cm` outside, along each of the
    /// actor's axes.
    pub fn reaches(&self, at: Vec3, margin_cm: f32) -> bool {
        // A scale of 0 gives no number here, and no comparison below holds for that.
        let own = turn_of(self.rotation).inverse() * (at - self.location) / self.scale;
        let margin = (Vec3::splat(margin_cm.max(0.0)) / self.scale).abs();
        self.sections.windows(2).any(|pair| {
            let [from, to] = pair else { return false };
            is_between(from, to, own, margin)
        })
    }
}

/// Whether `at` lies in the piece of the area between the cross-sections `from` and `to`, or within `margin`
/// (in the actor's space) of it.
fn is_between(from: &Section, to: &Section, at: Vec3, margin: Vec3) -> bool {
    let start = from.centre.truncate();
    let along = to.centre.truncate() - start;
    let length = along.length();
    let share = (at.truncate() - start).dot(along) / along.length_squared();
    let reach = margin.x / length;
    if !(-reach..=1.0 + reach).contains(&share) {
        return false;
    }
    let inner = share.clamp(0.0, 1.0);
    let centre = from.centre.lerp(to.centre, inner);
    let half = from.half.lerp(to.half, inner);
    // The distance across the spline, without the part along it that lies past an end.
    let past = (share - inner) * length;
    let across = (at.truncate().distance_squared(centre.truncate()) - past * past)
        .max(0.0)
        .sqrt();
    across <= half.x + margin.y && (at.z - centre.z).abs() <= half.y + margin.z
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: Rotation = Rotation {
        pitch_deg: 0.0,
        yaw_deg: 0.0,
        roll_deg: 0.0,
    };

    fn point(position: Vec3) -> SplinePoint {
        SplinePoint {
            position,
            arrive: Vec3::X * 100.0,
            leave: Vec3::X * 100.0,
        }
    }

    /// A fishing area as the levels place it (`FishArea30` of `L_Dorion` has a scale of 0.18, 9.54, 20.1): the
    /// spline runs 1,000 along X, the mesh reaches 50 across, times the scale.
    #[test]
    fn a_margin_widens_the_area_on_every_side_and_no_more() {
        let path = [point(Vec3::ZERO), point(Vec3::X * 1_000.0)];
        let area = SweptArea::new((Vec3::ZERO, LEVEL, Vec3::new(1.0, 2.0, 4.0)), &path, &[]);
        // Half widths: 100 across (Y), 200 up (Z); 0 to 1,000 along X.
        for (at, inside, near) in [
            (Vec3::new(500.0, 99.0, 0.0), true, true),
            (Vec3::new(500.0, 120.0, 0.0), false, true),
            (Vec3::new(500.0, 160.0, 0.0), false, false),
            (Vec3::new(500.0, 0.0, 240.0), false, true),
            (Vec3::new(500.0, 0.0, 260.0), false, false),
            (Vec3::new(-40.0, 0.0, 0.0), false, true),
            (Vec3::new(-60.0, 0.0, 0.0), false, false),
            (Vec3::new(1_040.0, 0.0, 0.0), false, true),
            (Vec3::new(-30.0, 120.0, 0.0), false, true),
        ] {
            assert_eq!(area.contains(at), inside, "{at}");
            assert_eq!(area.reaches(at, 50.0), near, "{at}");
        }
        assert!(area.a_point_inside().is_some_and(|at| area.contains(at)));
    }

    #[test]
    fn an_area_without_a_length_holds_nothing_even_with_a_margin() {
        let area = SweptArea::new((Vec3::ZERO, LEVEL, Vec3::ONE), &[point(Vec3::ZERO)], &[]);
        assert!(!area.reaches(Vec3::ZERO, 50.0));
        assert!(area.a_point_inside().is_none());
    }
}
