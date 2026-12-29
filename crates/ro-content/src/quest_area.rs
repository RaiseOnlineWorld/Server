//! The quest areas of the levels (Phase 5 Task 10; `content.map_region` rows of the class
//! `QuestAreaRegion_C`): where a player must stand for the kills of a quest with a `regional_limit` to
//! count (20 quests of build 2026-12-04, all `EnemyPlayerKillArea`; `docs/phase-5/re-quests.md`, R9).
//!
//! **The shape** (`guessed` in its details). The client's area is the overlap with a spline mesh: the static
//! mesh `FishAreaSplineBox`, a box of half extent 50 (G-P3-34), swept along the actor's spline, its width and
//! height multiplied by the spline's scale curve, all of it placed by the actor ([`SweptArea`], shared with the
//! fishing areas). Not modelled: a turn of the cross-section about the spline (no quest area has one) and the
//! slope of its ends.

use std::collections::BTreeMap;

use glam::Vec3;
use ro_protocol::enums::EQuestAreaType;

use crate::Rotation;
use crate::fishing::SplinePoint;
use crate::swept_area::SweptArea;

/// One quest area of a level.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestArea {
    /// `actor_name`.
    pub actor_name: String,
    /// `quest_area_type`.
    pub kind: EQuestAreaType,
    area: SweptArea,
}

impl QuestArea {
    /// The area of the actor at `location` with the points of its spline: `path` is the curve `Position`,
    /// `widths` the curve `Scale` with the same keys. Without a width for every point the mesh keeps its own.
    pub fn new(
        actor_name: String,
        kind: EQuestAreaType,
        place: (Vec3, Rotation, Vec3),
        path: &[SplinePoint],
        widths: &[SplinePoint],
    ) -> Self {
        Self {
            actor_name,
            kind,
            area: SweptArea::new(place, path, widths),
        }
    }

    /// A world point inside, for a test that has to stand there.
    #[cfg(feature = "test-support")]
    pub fn a_point_inside(&self) -> Option<Vec3> {
        self.area.a_point_inside()
    }

    /// Whether the world point `at` (cm) lies inside, the border included.
    pub fn contains(&self, at: Vec3) -> bool {
        self.area.contains(at)
    }
}

/// The quest areas by level.
#[derive(Debug, Clone, Default)]
pub struct QuestAreaTable {
    levels: BTreeMap<String, Vec<QuestArea>>,
}

impl QuestAreaTable {
    /// The table of `(level_path, area)`.
    pub fn new(areas: impl IntoIterator<Item = (String, QuestArea)>) -> Self {
        let mut levels: BTreeMap<String, Vec<QuestArea>> = BTreeMap::new();
        for (level, area) in areas {
            levels.entry(level).or_default().push(area);
        }
        Self { levels }
    }

    /// The quest areas of `level_path`; empty for a level without one.
    pub fn areas_in(&self, level_path: &str) -> &[QuestArea] {
        self.levels.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// Number of areas.
    pub fn len(&self) -> usize {
        self.levels.values().map(Vec::len).sum()
    }

    /// `true` if no level has one.
    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: Rotation = Rotation {
        pitch_deg: 0.0,
        yaw_deg: 0.0,
        roll_deg: 0.0,
    };

    fn point(position: Vec3, tangent: Vec3) -> SplinePoint {
        SplinePoint {
            position,
            arrive: tangent,
            leave: tangent,
        }
    }

    fn area(
        place: (Vec3, Rotation, Vec3),
        path: &[SplinePoint],
        widths: &[SplinePoint],
    ) -> QuestArea {
        let kind = EQuestAreaType::EnemyPlayerKillArea;
        QuestArea::new("Area".to_owned(), kind, place, path, widths)
    }

    /// The shape of `L_Narungard`: the default spline (100 along X) under a scale of 300, 300, 200. The
    /// mesh reaches 50 to both sides, so 15,000 cm; upwards 10,000.
    #[test]
    fn a_straight_area_is_the_scaled_box_with_its_border() {
        let path = [
            point(Vec3::ZERO, Vec3::X * 100.0),
            point(Vec3::X * 100.0, Vec3::X * 100.0),
        ];
        let at = Vec3::new(-12_000.0, 24_000.0, 1_600.0);
        let area = area((at, LEVEL, Vec3::new(300.0, 300.0, 200.0)), &path, &[]);
        for (offset, inside) in [
            (Vec3::new(1.0, 0.0, 0.0), true),
            (Vec3::new(15_000.0, 14_999.0, 0.0), true),
            (Vec3::new(15_000.0, 15_010.0, 0.0), false),
            (Vec3::new(15_000.0, -14_999.0, 9_999.0), true),
            (Vec3::new(15_000.0, 0.0, 10_010.0), false),
            (Vec3::new(29_999.0, 0.0, 0.0), true),
            (Vec3::new(30_010.0, 0.0, 0.0), false),
            (Vec3::new(-10.0, 0.0, 0.0), false),
        ] {
            assert_eq!(area.contains(at + offset), inside, "{offset}");
        }
    }

    /// A quarter turn: what lay along X lies along Y.
    #[test]
    fn a_turned_area_is_turned_with_its_actor() {
        let path = [
            point(Vec3::ZERO, Vec3::X * 1_000.0),
            point(Vec3::X * 1_000.0, Vec3::X * 1_000.0),
        ];
        let turned = Rotation {
            yaw_deg: 90.0,
            ..LEVEL
        };
        let area = area((Vec3::ZERO, turned, Vec3::ONE), &path, &[]);
        assert!(area.contains(Vec3::new(0.0, 500.0, 0.0)));
        assert!(!area.contains(Vec3::new(500.0, 0.0, 0.0)));
    }

    /// The scale curve gives each point its width (the areas of Death Valley).
    #[test]
    fn the_width_follows_the_scale_curve() {
        let path = [
            point(Vec3::ZERO, Vec3::X * 1_000.0),
            point(Vec3::X * 1_000.0, Vec3::X * 1_000.0),
        ];
        let flat = |y: f32| point(Vec3::new(1.0, y, 2.0), Vec3::ZERO);
        let area = area(
            (Vec3::ZERO, LEVEL, Vec3::ONE),
            &path,
            &[flat(2.0), flat(10.0)],
        );
        assert!(area.contains(Vec3::new(0.0, 99.0, 0.0)));
        assert!(!area.contains(Vec3::new(0.0, 101.0, 0.0)));
        assert!(area.contains(Vec3::new(1_000.0, 499.0, 0.0)));
        assert!(!area.contains(Vec3::new(1_000.0, 501.0, 0.0)));
    }

    /// The first segment runs backwards, as in Death Valley: both arms belong to the area.
    #[test]
    fn an_area_that_runs_back_over_itself_has_both_arms() {
        let path = [
            point(Vec3::ZERO, Vec3::ZERO),
            point(Vec3::X * -1_000.0, Vec3::ZERO),
            point(Vec3::X * 2_000.0, Vec3::ZERO),
        ];
        let area = area((Vec3::ZERO, LEVEL, Vec3::ONE), &path, &[]);
        for (x, inside) in [
            (-1_010.0, false),
            (-990.0, true),
            (500.0, true),
            (1_990.0, true),
            (2_010.0, false),
        ] {
            assert_eq!(area.contains(Vec3::X * x), inside, "{x}");
        }
    }

    #[test]
    fn an_area_without_a_size_holds_nothing() {
        let one = [point(Vec3::ZERO, Vec3::ZERO)];
        let kinds: [&[SplinePoint]; 2] = [&[], &one];
        for path in kinds {
            let area = area((Vec3::ZERO, LEVEL, Vec3::ONE), path, &[]);
            assert!(!area.contains(Vec3::ZERO));
        }
        let path = [point(Vec3::ZERO, Vec3::X), point(Vec3::X * 100.0, Vec3::X)];
        let flat = area((Vec3::ZERO, LEVEL, Vec3::ZERO), &path, &[]);
        assert!(!flat.contains(Vec3::X));
    }
}
