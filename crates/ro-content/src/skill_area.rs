//! The area skill rule (K140 U-3): the skills blocked or enabled per class inside a special skill
//! area (`content.map_region_skill_rule`, `SpecialSkillArea.BlockedSkillList` / `EnabledSkillList`;
//! 8 verified rows, all in the Castle Defence War map), with the area's region (`content.map_region`
//! transform and the `map_region_point` outline). Task 25 enforces the rule as the first gate of the
//! cast validation.
//!
//! The area's shape is not decided here: the client's area is the overlap of a spline-mesh actor
//! (`FishAreaSplineBox` stretched along the outline and scaled by the actor), and the mesh's
//! cross-section is not in the content tables (gap G-P3-34, `docs/phase-1/gap-list.md` 12.3;
//! `map_region.md` decision 4). The region is loaded as stored (transform plus the outline's position
//! points relative to the actor). G-P3-34's static export (`docs/phase-3/blockers.md` G-P3-34) gives
//! the shape: the mesh cross-section (half extent 50) swept along the spline (the Blueprint's default
//! straight segment from local X 0 to 100 when the instance has no spline override), scaled,
//! rotated and moved by the actor; [`SkillArea::contains`] tests it (Task 25's first cast gate).

use std::collections::BTreeMap;

use glam::Vec3;

use crate::CharacterClass;
use crate::magic::MagicId;
use crate::npc::Rotation;

/// `rule_list`: which list of the area a rule belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SkillRuleList {
    /// `BlockedSkillList`: the skill cannot be cast inside the area.
    Blocked,
    /// `EnabledSkillList`: the area allows these skills (empty in this build).
    Enabled,
}

impl SkillRuleList {
    /// The list of a stored `rule_list` text.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "BlockedSkillList" => Some(Self::Blocked),
            "EnabledSkillList" => Some(Self::Enabled),
            _ => None,
        }
    }
}

/// The class of a stored `class_list` text (`WarriorSkillList` … `PriestSkillList`).
pub fn class_of_list(text: &str) -> Option<CharacterClass> {
    match text {
        "WarriorSkillList" => Some(CharacterClass::Warrior),
        "RogueSkillList" => Some(CharacterClass::Rogue),
        "MageSkillList" => Some(CharacterClass::Mage),
        "PriestSkillList" => Some(CharacterClass::Priest),
        _ => None,
    }
}

/// One special skill area of a level and its rules.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillArea {
    /// `level_path`.
    pub level_path: String,
    /// `actor_name` (`BP_SpecialSkillArea_C_1`).
    pub actor_name: String,
    /// `map_region` location, cm.
    pub location_cm: Vec3,
    /// `map_region` rotation.
    pub rotation: Rotation,
    /// `map_region` scale.
    pub scale: Vec3,
    /// The `Position` curve of `map_region_point`, relative to the actor, cm, in point order.
    pub outline_cm: Vec<Vec3>,
    /// The rules: (list, class) → skills in `list_index` order.
    pub rules: BTreeMap<(SkillRuleList, u8), Vec<MagicId>>,
}

/// The half extent of the `FishAreaSplineBox` mesh in local units (`ExtendedBounds.BoxExtent` 50,
/// origin 0; G-P3-34, static pak export, verified).
const MESH_HALF_EXTENT: f32 = 50.0;
/// The Blueprint's default spline of `BP_SpecialSkillArea_C`: local X from 0 to 100 (G-P3-34,
/// verified), used when the instance's `Spline` override is empty.
const DEFAULT_SPLINE_X: (f32, f32) = (0.0, 100.0);

impl SkillArea {
    /// Whether the world point `point_cm` lies inside the area: the cross-section of the mesh swept
    /// along a straight spline, in the actor's frame (G-P3-34). `None` when the shape is one this
    /// test does not model: a rotated actor, a curved spline or a zero scale (G-P3-34: re-read the
    /// instance's spline if the level changes).
    pub fn contains(&self, point_cm: Vec3) -> Option<bool> {
        let r = self.rotation;
        if r.pitch_deg != 0.0 || r.yaw_deg != 0.0 || r.roll_deg != 0.0 {
            return None;
        }
        if self.scale.x == 0.0 || self.scale.y == 0.0 || self.scale.z == 0.0 {
            return None;
        }
        if self.outline_cm.iter().any(|p| p.y != 0.0 || p.z != 0.0) {
            return None;
        }
        let (from, to) = if self.outline_cm.len() >= 2 {
            let xs = self.outline_cm.iter().map(|p| p.x);
            (
                xs.clone().fold(f32::INFINITY, f32::min),
                xs.fold(f32::NEG_INFINITY, f32::max),
            )
        } else {
            DEFAULT_SPLINE_X
        };
        let local = (point_cm - self.location_cm) / self.scale;
        Some(
            (from..=to).contains(&local.x)
                && local.y.abs() <= MESH_HALF_EXTENT
                && local.z.abs() <= MESH_HALF_EXTENT,
        )
    }

    /// The skills of `list` for `class`, in list order.
    pub fn skills(&self, list: SkillRuleList, class: CharacterClass) -> &[MagicId] {
        self.rules
            .get(&(list, u8::from(class)))
            .map_or(&[], Vec::as_slice)
    }

    /// Whether `magic` is on the blocked list of `class`.
    pub fn is_blocked(&self, class: CharacterClass, magic: MagicId) -> bool {
        self.skills(SkillRuleList::Blocked, class).contains(&magic)
    }
}

/// The special skill areas by level.
#[derive(Debug, Clone, Default)]
pub struct SkillAreaTable {
    levels: BTreeMap<String, Vec<SkillArea>>,
}

impl SkillAreaTable {
    /// The table of `areas`.
    pub fn new(areas: impl IntoIterator<Item = SkillArea>) -> Self {
        let mut levels: BTreeMap<String, Vec<SkillArea>> = BTreeMap::new();
        for area in areas {
            levels
                .entry(area.level_path.clone())
                .or_default()
                .push(area);
        }
        Self { levels }
    }

    /// The skill areas of `level_path`; empty for a level without one.
    pub fn areas_in(&self, level_path: &str) -> &[SkillArea] {
        self.levels.get(level_path).map_or(&[], Vec::as_slice)
    }

    /// Number of areas.
    pub fn area_count(&self) -> usize {
        self.levels.values().map(Vec::len).sum()
    }

    /// Number of rules over all areas.
    pub fn rule_count(&self) -> usize {
        self.levels
            .values()
            .flatten()
            .map(|a| a.rules.values().map(Vec::len).sum::<usize>())
            .sum()
    }
}
