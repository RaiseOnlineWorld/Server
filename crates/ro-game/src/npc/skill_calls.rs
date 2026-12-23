//! The calls that show a monster's scripted skill (Phase 4 Task 38c), as the official recording of
//! 2026-12-22 holds them on the channel of the Snowman (`docs/phase-4/monster-skills.md` section 2):
//!
//! - an area: `NPC_C.MultiCastAgreeAlanSkill` with the montage, the places and the skill at the start (33
//!   calls, one place each), the hit about 1 s later;
//! - a skill thrown at a target: `NPC_C.MultiCastAgreModePlayAnim` with the montage at the start (32 calls),
//!   `NPC_C.AIFlyAtack` with the skill, the place and the target in the moment of the hit (29 calls,
//!   `isTargetEffect` false).
//!
//! No s2c 0x19 and no s2c 0x26 belongs to a scripted skill. Which call the other modes use was never seen:
//! every area uses the first form and every single target the second (guessed). The marks on the ground
//! (`MultiCastAlanEmiter`, `MultiCastAlanNiagra`) were never captured and are not sent.

use glam::Vec3;
use ro_content::MagicId;
use ro_protocol::rpcs::npc_c;
use ro_protocol::ue::{ObjectRef, Vector};

use super::NpcKey;

/// One call on a monster's channel, queued in apply and written in the replicate phase.
#[derive(Debug, Clone, PartialEq)]
pub enum NpcSkillCall {
    /// An area starts.
    Area(NpcKey, npc_c::MultiCastAgreeAlanSkillParams),
    /// A skill thrown at a target starts.
    Montage(NpcKey, npc_c::MultiCastAgreModePlayAnimParams),
    /// It hits.
    Throw(NpcKey, npc_c::AiFlyAtackParams),
}

/// A place on the wire.
fn vector(at: Vec3) -> Vector {
    Vector {
        x: f64::from(at.x),
        y: f64::from(at.y),
        z: f64::from(at.z),
    }
}

/// An area of `magic` at `place` starts; `montage` is the client's asset, if the turn names one.
pub fn area(npc: NpcKey, montage: Option<ObjectRef>, place: Vec3, magic: MagicId) -> NpcSkillCall {
    NpcSkillCall::Area(
        npc,
        npc_c::MultiCastAgreeAlanSkillParams {
            tringer_anim: montage,
            arena_location: Some(vec![vector(place)]),
            skill_id: Some(magic.0),
        },
    )
}

/// The montage of a throw starts.
pub fn montage(npc: NpcKey, montage: ObjectRef) -> NpcSkillCall {
    NpcSkillCall::Montage(
        npc,
        npc_c::MultiCastAgreModePlayAnimParams {
            anim_montage: Some(montage),
        },
    )
}

/// The throw of `magic` at the pawn `target`, which stands at `place`, hits.
pub fn throw(npc: NpcKey, magic: MagicId, place: Vec3, target: Option<ObjectRef>) -> NpcSkillCall {
    NpcSkillCall::Throw(
        npc,
        npc_c::AiFlyAtackParams {
            skill_id: Some(magic.0),
            location: Some(vector(place)),
            target_pawn: target,
            is_target_effect: false,
        },
    )
}
