//! The areas where the teleport skills are closed (Phase 11 BATCH17-A; RE A5 and E5, 2026-12-30): the
//! `RegionAreaEvent_C` of a level whose `RegionInfo` is `SpecialRegionInfo::RegionTeleportDisbaled`
//! (`content.map_region.region_info` with the curves `Position` and `Scale` of `content.map_region_point`).
//!
//! **Why the server checks it.** The actor itself only announces the zone ("Entering the Restricted Zone For
//! Teleportation."); the client's Blink/Swap block is the native flag `MMO_Native_Player::m_bBlockTeleportSkillsUsage`,
//! set from the region by native code (RE E5, A5: `docs/phase-11/re-p11-e5-region-teleport-block-flag.md`,
//! `re-p11-a5-inferno-tpblock-regions.md` on phase-4-item). A client is never trusted (R-PROTO-7), so the server refuses
//! a teleport skill inside the area itself. Inferno Temple has six such areas at its doors (`TP_Block_*`; its seventh
//! notifier, `BossArea`, is `RegionInfernoBossArea`), Mount Race three (PN 9.2.0 item 43), the castle war nineteen, and
//! a few more levels one or two: the rule is the level's, so every one of them counts.
//!
//! **The shape** (`guessed` in its details, as the quest areas): the actor's mesh is `FishAreaSplineBox`, swept along its
//! spline with the widths of its scale curve and placed by the actor ([`SweptArea`], level export of build 2026-12-23).
//! The middle of the player decides, while the client's overlap begins at the body's edge: in the strip between the two
//! only the client blocks.

use std::collections::BTreeMap;

use glam::Vec3;

use crate::Rotation;
use crate::fishing::SplinePoint;
use crate::swept_area::SweptArea;

/// One area of a level where the teleport skills are closed.
#[derive(Debug, Clone, PartialEq)]
pub struct TeleportBlock {
    /// `actor_name` (`TP_Block_Lunaskar_Door_1`).
    pub actor_name: String,
    area: SweptArea,
}

impl TeleportBlock {
    /// The area of the actor at `place` (location, rotation, scale) with the points of its spline: `path` is the
    /// curve `Position`, `widths` the curve `Scale` with the same keys.
    pub fn new(
        actor_name: String,
        place: (Vec3, Rotation, Vec3),
        path: &[SplinePoint],
        widths: &[SplinePoint],
    ) -> Self {
        Self {
            actor_name,
            area: SweptArea::new(place, path, widths),
        }
    }

    /// Whether the world point `at` (cm) lies inside, the border included.
    pub fn contains(&self, at: Vec3) -> bool {
        self.area.contains(at)
    }

    /// A world point inside, for a test that has to stand there.
    pub fn a_point_inside(&self) -> Option<Vec3> {
        self.area.a_point_inside()
    }
}

/// The teleport-closed areas by level.
#[derive(Debug, Clone, Default)]
pub struct TeleportBlockTable {
    levels: BTreeMap<String, Vec<TeleportBlock>>,
}

impl TeleportBlockTable {
    /// The table of `(level_path, area)`.
    pub fn new(blocks: impl IntoIterator<Item = (String, TeleportBlock)>) -> Self {
        let mut levels: BTreeMap<String, Vec<TeleportBlock>> = BTreeMap::new();
        for (level, block) in blocks {
            levels.entry(level).or_default().push(block);
        }
        Self { levels }
    }

    /// The areas of `level_path`; empty for a level without one.
    pub fn areas_in(&self, level_path: &str) -> &[TeleportBlock] {
        self.levels.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// Whether `at` (cm) lies in a teleport-closed area of `level_path`.
    pub fn blocks(&self, level_path: &str, at: Vec3) -> bool {
        self.areas_in(level_path)
            .iter()
            .any(|block| block.contains(at))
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

    const LEVEL: &str = "/Game/Maps/Inferno/L_InfernoTemple";
    const FLAT: Rotation = Rotation {
        pitch_deg: 0.0,
        yaw_deg: 0.0,
        roll_deg: 0.0,
    };

    fn point(position: Vec3) -> SplinePoint {
        SplinePoint {
            position,
            arrive: Vec3::X * 1_000.0,
            leave: Vec3::X * 1_000.0,
        }
    }

    /// A straight piece of 1,000 along X at (10,000, 0, 0), the mesh's own width (50 across, 50 up and down).
    fn block() -> TeleportBlock {
        TeleportBlock::new(
            "TP_Block_Lunaskar_Door_1".to_owned(),
            (Vec3::new(10_000.0, 0.0, 0.0), FLAT, Vec3::ONE),
            &[point(Vec3::ZERO), point(Vec3::new(1_000.0, 0.0, 0.0))],
            &[],
        )
    }

    #[test]
    fn a_level_blocks_inside_its_areas_and_nowhere_else() {
        let table = TeleportBlockTable::new([(LEVEL.to_owned(), block())]);
        // vacuum guard
        assert_eq!(table.len(), 1);
        assert!(table.blocks(LEVEL, Vec3::new(10_500.0, 0.0, 0.0)));
        assert!(
            table.blocks(LEVEL, Vec3::new(10_500.0, 50.0, 0.0)),
            "the border"
        );
        assert!(!table.blocks(LEVEL, Vec3::new(10_500.0, 80.0, 0.0)));
        assert!(!table.blocks(LEVEL, Vec3::new(12_000.0, 0.0, 0.0)));
        assert!(
            !table.blocks(
                "/Game/Maps/MountRace/L_MountRace",
                Vec3::new(10_500.0, 0.0, 0.0)
            ),
            "another level"
        );
        let inside = table
            .areas_in(LEVEL)
            .first()
            .and_then(TeleportBlock::a_point_inside)
            .unwrap_or(Vec3::NAN);
        assert!(table.blocks(LEVEL, inside));
        assert!(TeleportBlockTable::default().is_empty());
    }
}
