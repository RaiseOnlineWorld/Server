//! The charge triggers of skills and weapons (`content.magic_trigger`, `magic_trigger.md`) and the
//! skill points a skill needs (`content.magic` `skill_page_id`, `required_skill_points`; the skill
//! tree pages `content.skill_tree_page_skill`; `magic.md` 4.2).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use ro_protocol::enums::{
    EMagicTriggerBaseType, EMagicTriggerChargeType, EMagicTriggerExecutionTypes, SkillPointCategory,
};

use crate::magic::{MagicDef, MagicId};

/// `content.magic_trigger.base_id`: what collects the charges (a `magic_id` in every row of the
/// build; a weapon with base type 100 or 200).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MagicTriggerId(pub i32);

/// One charge trigger (all columns verified, `magic_trigger.md` §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicTrigger {
    /// `base_id`.
    pub base_id: MagicTriggerId,
    /// `base_type`.
    pub base_type: EMagicTriggerBaseType,
    /// `required_charge_count`: hits needed to fire.
    pub required_charge_count: i32,
    /// `charge_cooldown_seconds`: the interval of the counted hits.
    pub charge_cooldown: Duration,
    /// `reset_charge_after_death` (1): the charges are lost on death.
    pub resets_on_death: bool,
    /// `charge_type`: on whom it triggers.
    pub charge_type: EMagicTriggerChargeType,
    /// `trigger_success_rate`: the chance of firing as stored (3000 on the Batons, 10000 on the other
    /// rows); its scale is unresolved (`magic_trigger.md`).
    pub trigger_success_rate: i32,
    /// `execution_type`: what happens.
    pub execution_type: EMagicTriggerExecutionTypes,
    /// `executed_magic_id`; `None` for 0.
    pub executed_magic: Option<MagicId>,
    /// `charge_lifetime_seconds`: the time in which the hits must be made.
    pub charge_lifetime: Duration,
}

/// The charge triggers by base.
#[derive(Debug, Clone, Default)]
pub struct MagicTriggerTable {
    triggers: BTreeMap<MagicTriggerId, MagicTrigger>,
    executed: BTreeSet<MagicId>,
}

impl MagicTriggerTable {
    /// The table of `triggers`.
    pub fn new(triggers: impl IntoIterator<Item = MagicTrigger>) -> Self {
        let triggers: BTreeMap<_, _> = triggers.into_iter().map(|t| (t.base_id, t)).collect();
        let executed = triggers.values().filter_map(|t| t.executed_magic).collect();
        Self { triggers, executed }
    }

    /// Whether `magic` is a skill only a fired trigger casts (`executed_magic_id`; 8 in build
    /// 2026-12-04, none a trigger itself): seven of them cost no MP, no item and no cooldown.
    pub fn is_executed(&self, magic: MagicId) -> bool {
        self.executed.contains(&magic)
    }

    /// Every skill [`Self::is_executed`] names, by number.
    pub fn executed(&self) -> impl Iterator<Item = MagicId> {
        self.executed.iter().copied()
    }

    /// The trigger of `base`.
    pub fn get(&self, base: MagicTriggerId) -> Option<&MagicTrigger> {
        self.triggers.get(&base)
    }

    /// Number of triggers.
    pub fn len(&self) -> usize {
        self.triggers.len()
    }

    /// `true` if no trigger is loaded.
    pub fn is_empty(&self) -> bool {
        self.triggers.is_empty()
    }
}

/// The skill points each skill needs and the skills of each skill-tree page.
#[derive(Debug, Clone, Default)]
pub struct SkillTreeTable {
    points: BTreeMap<MagicId, (SkillPointCategory, u16)>,
    pages: BTreeMap<i32, Vec<MagicId>>,
}

impl SkillTreeTable {
    /// The table of the skills `defs` (their category and points) and the page lists `pages`
    /// (`skill_page_id` → skills in `position` order). A class skill whose required points do not fit
    /// the points counter is refused (it must never read as "needs no points"): the error is the
    /// skill and its stored points.
    pub fn new<'def>(
        defs: impl IntoIterator<Item = &'def MagicDef>,
        pages: BTreeMap<i32, Vec<MagicId>>,
    ) -> Result<Self, (MagicId, i32)> {
        let mut points = BTreeMap::new();
        for def in defs {
            let Some(category) = def.base.category else {
                continue;
            };
            // The client checks no points in the free category (`magic.md` 2, 0x1456B555F).
            if category == SkillPointCategory::SkillPointFree || def.base.class.is_none() {
                continue;
            }
            let stored = def.base.required_skill_points;
            let needed = u16::try_from(stored).map_err(|_| (def.base.magic_id, stored))?;
            points.insert(def.base.magic_id, (category, needed));
        }
        Ok(Self { points, pages })
    }

    /// The category and the points a class skill needs; `None` for a skill outside the class
    /// trees (no class, the free category or category 9, which has no enum name).
    pub fn points_needed(&self, magic_id: MagicId) -> Option<(SkillPointCategory, u16)> {
        self.points.get(&magic_id).copied()
    }

    /// The skills of the skill-tree page `skill_page_id`, in position order; empty for an unknown
    /// page.
    pub fn page(&self, skill_page_id: i32) -> &[MagicId] {
        self.pages.get(&skill_page_id).map_or(&[], Vec::as_slice)
    }

    /// Number of pages.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
}
