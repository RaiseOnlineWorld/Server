//! What this server does with a skill, part by part (Phase 4 Task 38a, K224): the source of the skill
//! matrix (`docs/protocol/skill-matrix.md`, `tools/ro-skill-matrix`).
//!
//! **It cannot drift from the engine**, because it holds no list of its own: every answer comes from
//! the function a cast uses. A refusal is [`never_cast`] and [`single_rule`]; an HP or MP part is what
//! [`crate::magic::type3::plan`] returns; a buff is what [`crate::buff::columns`] and
//! [`crate::buff::amounts`] write into the inputs of the recalc and the damage bodies; a monster's slow
//! is what [`crate::ai::step_speed`] makes of it; a passive is what the HP-change body and
//! [`crate::player::write_passives`] make of its points. Building an effect there changes the answer
//! here, and the matrix check of the CI then asks for a new matrix.
//!
//! The functions are pure and are called by no tick. They read a loaded skill, never a unit in the game.

mod buffs;
mod facts;
mod item_use;
mod kind;
mod passive;
mod rows;

pub use buffs::{BuffAudit, BuffHolder, Changes, buff};
pub use facts::{Fact, MANA_COST, Unit, facts};
pub use item_use::{ItemUse, SkillsOfItems, item_uses};
pub use kind::PartKind;

use ro_content::{Content, MagicDef, MagicId};
use ro_util::NpcId;

use crate::magic::cast::{is_area, is_offensive, never_cast};
use crate::magic::flow::lands_queued;
use crate::magic::gates::{SingleRule, single_rule};
use crate::magic::refusal::CastRefusal;

/// How far the engine carries a part of a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Support {
    /// It does what the row says.
    Built,
    /// It is accepted and changes nothing.
    Inert,
    /// It is refused.
    Refused,
}

/// One effect part of a skill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// What it is.
    pub kind: PartKind,
    /// How far it is built.
    pub support: Support,
    /// The numbers of the row, or why the part does nothing.
    pub detail: String,
}

impl Part {
    fn new(kind: PartKind, support: Support, detail: impl Into<String>) -> Self {
        Self {
            kind,
            support,
            detail: detail.into(),
        }
    }
}

/// Who makes a skill work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caster {
    /// A player: its own skill, or the use of an item.
    Player,
    /// A monster, whose casts come from the AI's queue.
    Monster,
    /// The proc of a worn set.
    SetProc,
}

/// What the engine does with a skill cast by one kind of caster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillAudit {
    /// Why no cast of the skill ever passes; `None` when one can.
    pub refusal: Option<&'static str>,
    /// Its parts, each judged on its own: a refused skill can hold parts that are built.
    pub parts: Vec<Part>,
}

impl SkillAudit {
    /// Whether a cast can pass.
    pub fn is_cast(&self) -> bool {
        self.refusal.is_none()
    }

    /// Whether every part is built (and there is one).
    pub fn is_whole(&self) -> bool {
        self.is_cast()
            && !self.parts.is_empty()
            && self.parts.iter().all(|p| p.support == Support::Built)
    }
}

/// What the engine does with `def` when `caster` casts it (module documentation).
pub fn audit(content: &Content, def: &MagicDef, caster: Caster) -> SkillAudit {
    // A passive is never cast: it works through the points alone.
    if def.base.first_effect_type == 0
        && let Some(part) = passive::part(content, def)
    {
        return SkillAudit {
            refusal: (part.support != Support::Built).then_some("passive_without_effect"),
            parts: vec![part],
        };
    }
    SkillAudit {
        refusal: refusal(content, def, caster),
        parts: rows::parts(content, def, caster),
    }
}

/// Why no cast of `def` by `caster` ever passes.
fn refusal(content: &Content, def: &MagicDef, caster: Caster) -> Option<&'static str> {
    if let Some(refusal) = never_cast(def, &content.magic) {
        return Some(refusal.as_str());
    }
    let moral = def.base.target;
    if !is_area(moral) && single_rule(moral).is_none() {
        return Some(CastRefusal::MoralNotBuilt.as_str());
    }
    match caster {
        Caster::Player => None,
        Caster::Monster => (!lands_queued(def)).then_some("arrow_skill_of_a_monster"),
        Caster::SetProc => (!crate::regen::casts_skill()).then_some("set_proc_not_built"),
    }
}

/// Whether `def` reaches the members of the caster's party (a party moral that is not offensive; Phase 6
/// Task 7b lands it on them, `magic::party`).
fn reaches_party(def: &MagicDef) -> bool {
    single_rule(def.base.target) == Some(SingleRule::Party) && !is_offensive(def.base.target)
}

/// The skills a monster `npc` casts, as the AI reads them: those it lands in its swings
/// (`content.npc_swing_skill`) and those of its scripted turns (`AiProfile::casts`; Phase 4 Task 38c). The
/// test `a_monster_casts_what_the_audit_says` binds both to a running monster.
pub fn monster_skills(content: &Content, npc: NpcId) -> Vec<MagicId> {
    let swings = crate::ai::skills_of(content, npc)
        .iter()
        .map(|skill| skill.magic);
    let turns = content
        .ai
        .get(npc)
        .into_iter()
        .flat_map(|profile| profile.casts.iter().map(|cast| cast.magic));
    let mut out: Vec<MagicId> = swings.chain(turns).collect();
    out.sort_unstable_by_key(|magic| magic.0);
    out.dedup();
    out
}

/// The level a class skill needs, as the cast's active-skill rule reads it ([`crate::magic::active`]).
pub fn required_level(def: &MagicDef) -> i32 {
    crate::magic::active::required_level(&def.base)
}

/// Whether a landing of `def` can meet a monster: an enemy skill that is not for players only.
pub fn meets_monsters(def: &MagicDef) -> bool {
    use ro_protocol::enums::SkillMoral;
    is_offensive(def.base.target) && def.base.target != SkillMoral::MoralAreaEnemyOnlyPlayer
}
