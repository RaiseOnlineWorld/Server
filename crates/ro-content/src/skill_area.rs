//! The area skill rule (K140 U-3): the skills blocked or enabled per class inside a special skill
//! area (`content.map_region_skill_rule`, `SpecialSkillArea.BlockedSkillList` / `EnabledSkillList`;
//! 8 verified rows, all in the Castle Defence War map), with the area's region (`content.map_region`
//! transform and the `map_region_point` outline). Task 25 enforces the rule as the first gate of the
//! cast validation.
//!
//! **The shape** (G-P3-34, `docs/phase-3/blockers.md`; static export, verified). The client's area is the
//! overlap with a spline mesh: the mesh `FishAreaSplineBox` (half extent 50) swept along the actor's
//! spline, then scaled, rotated and moved by the actor. The spline of the only area is the Blueprint's
//! default, a straight piece from local X 0 to 100, so the area is one box in the actor's frame. An area
//! of another shape (a curved spline) does not load: a rule that silently does not apply would be worse.
//!
//! **The edge.** The faces belong to the area. [`SkillArea::contains`] asks for the middle of the
//! player, while the client's overlap begins as soon as the player's body touches the mesh. In the strip
//! between the two only the client blocks the skill; the server never refuses one the client allows.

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

/// Where a skill area lies, as `content.map_region` and `map_region_point` store it.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillAreaRegion {
    /// `map_region` location, cm.
    pub location_cm: Vec3,
    /// `map_region` rotation.
    pub rotation: Rotation,
    /// `map_region` scale.
    pub scale: Vec3,
    /// The `Position` curve of `map_region_point`, relative to the actor, cm, in point order. Fewer than
    /// two points = the Blueprint's default spline.
    pub outline_cm: Vec<Vec3>,
}

/// Why a region is no area the inside test can judge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SkillAreaProblem {
    /// A number of the region is not finite.
    #[error("a number of the region is not finite")]
    NotFinite,
    /// The actor is scaled to nothing on an axis.
    #[error("the scale is 0 on an axis")]
    ZeroScale,
    /// The spline leaves the actor's X axis: its mesh is no box.
    #[error("the spline is not straight along the actor's X axis")]
    NotStraight,
}

/// The half extent of the `FishAreaSplineBox` mesh in local units (`ExtendedBounds.BoxExtent` 50,
/// origin 0; G-P3-34, static pak export, verified).
const MESH_HALF_EXTENT: f32 = 50.0;
/// The Blueprint's default spline of `BP_SpecialSkillArea_C`: local X from 0 to 100 (G-P3-34,
/// verified), used when the instance's `Spline` override is empty.
const DEFAULT_SPLINE_X: (f32, f32) = (0.0, 100.0);

/// The box a straight spline sweeps, in the actor's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct OrientedBox {
    /// The actor's place, cm.
    origin: Vec3,
    /// The actor's X, Y and Z axis in the world, each of length 1.
    axes: [Vec3; 3],
    /// The actor's scale.
    scale: Vec3,
    /// Where the spline begins and ends on the X axis, before the scale.
    along: (f32, f32),
}

impl OrientedBox {
    fn of(region: &SkillAreaRegion) -> Result<Self, SkillAreaProblem> {
        let Rotation {
            pitch_deg,
            yaw_deg,
            roll_deg,
        } = region.rotation;
        let is_finite = region.location_cm.is_finite()
            && region.scale.is_finite()
            && [pitch_deg, yaw_deg, roll_deg].iter().all(|a| a.is_finite())
            && region.outline_cm.iter().all(|p| p.is_finite());
        if !is_finite {
            return Err(SkillAreaProblem::NotFinite);
        }
        if region.scale.x == 0.0 || region.scale.y == 0.0 || region.scale.z == 0.0 {
            return Err(SkillAreaProblem::ZeroScale);
        }
        if region.outline_cm.iter().any(|p| p.y != 0.0 || p.z != 0.0) {
            return Err(SkillAreaProblem::NotStraight);
        }
        let along = if region.outline_cm.len() >= 2 {
            let xs = region.outline_cm.iter().map(|p| p.x);
            (
                xs.clone().fold(f32::INFINITY, f32::min),
                xs.fold(f32::NEG_INFINITY, f32::max),
            )
        } else {
            DEFAULT_SPLINE_X
        };
        Ok(Self {
            origin: region.location_cm,
            axes: axes_of(region.rotation),
            scale: region.scale,
            along,
        })
    }

    fn contains(&self, point_cm: Vec3) -> bool {
        let way = point_cm - self.origin;
        let [x, y, z] = self.axes;
        let local = Vec3::new(way.dot(x), way.dot(y), way.dot(z)) / self.scale;
        let (from, to) = self.along;
        (from..=to).contains(&local.x)
            && local.y.abs() <= MESH_HALF_EXTENT
            && local.z.abs() <= MESH_HALF_EXTENT
    }
}

/// The axes of an actor turned by `rotation`: the rows of the engine's rotation matrix
/// (`FRotationMatrix`: roll, then pitch, then yaw).
fn axes_of(rotation: Rotation) -> [Vec3; 3] {
    let (sp, cp) = rotation.pitch_deg.to_radians().sin_cos();
    let (sy, cy) = rotation.yaw_deg.to_radians().sin_cos();
    let (sr, cr) = rotation.roll_deg.to_radians().sin_cos();
    [
        Vec3::new(cp * cy, cp * sy, sp),
        Vec3::new(sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, -sr * cp),
        Vec3::new(-(cr * sp * cy + sr * sy), cy * sr - cr * sp * sy, cr * cp),
    ]
}

/// One special skill area of a level and its rules.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillArea {
    /// `level_path`.
    pub level_path: String,
    /// `actor_name` (`BP_SpecialSkillArea_C_1`).
    pub actor_name: String,
    region: SkillAreaRegion,
    shape: OrientedBox,
    /// The rules: (list, class) → skills in `list_index` order.
    pub rules: BTreeMap<(SkillRuleList, u8), Vec<MagicId>>,
}

impl SkillArea {
    /// The area `actor_name` of `level_path`.
    ///
    /// # Errors
    /// [`SkillAreaProblem`] for a region the inside test cannot judge.
    pub fn new(
        level_path: String,
        actor_name: String,
        region: SkillAreaRegion,
        rules: BTreeMap<(SkillRuleList, u8), Vec<MagicId>>,
    ) -> Result<Self, SkillAreaProblem> {
        Ok(Self {
            shape: OrientedBox::of(&region)?,
            level_path,
            actor_name,
            region,
            rules,
        })
    }

    /// Where the area lies, as stored.
    pub fn region(&self) -> &SkillAreaRegion {
        &self.region
    }

    /// Whether the world point `point_cm` lies inside the area, its faces included (module
    /// documentation).
    pub fn contains(&self, point_cm: Vec3) -> bool {
        self.shape.contains(point_cm)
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

#[cfg(test)]
mod tests;
