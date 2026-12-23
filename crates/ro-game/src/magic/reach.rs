//! The reach of a skill (plan Phase 3 Task 25): a port of the client's gate `isInAttackRange`
//! (`0x1457CBCA0`, `fsd` §9.2; K141) on the server's positions, in metres, with the bound of a
//! cast-bar landing widened by `CastLandingRangeFactor` (`guessed (HDKO)`), and the server's own
//! reach of an arrow (`ArrowReachCm`, `guessed (HDKO)`): for arrows the client's gate is always true
//! (a bow's `Range` 320 to 420 read as metres).
//!
//! Only a player caster is measured, and only skills of `Moral` 1 to 4 and 7; `MAGIC_TABLE.Range`,
//! `ITEMTABLE.Range`, `MAGIC_TYPE2.AddRange` and the constants 10 and 50 are added as metres and
//! compared with the 3D centre-to-centre distance (`fsd` §9.1). A `Range` of 10000 or 300000
//! passes by the same arithmetic.
//!
//! **The server's own reach** (Task 31 fix round 4, re-review I-1; [`in_server_reach`]): a single
//! target of a moral the client's gate does not measure ([`client_measures`]: the corpse of a friend,
//! 25, of `Resurrect` and `Revive`; `MoralAll`, 8) would reach anywhere in the instance, since a
//! target is resolved instance-wide. The server bounds it with the gate's general arm, `Range` (10
//! without one) + 10 metres, widened like the gate at a cast-bar landing: `guessed (HDKO)`, whose
//! range gate measures every target that is not the caster (`MagicEngine.cpp:4127-4184`, 2369
//! `UserCanCast`). The other morals above 4 resolve to the caster (5 NPC is not built, 6 and 32 are
//! the caster, the area morals are ground casts bounded by gate 14).

use std::cmp::Ordering;

use ro_content::{CastRange, MagicBase, MagicType2};
use ro_protocol::enums::SkillMoral;

use crate::combat::CombatFields;
use crate::combat::arith::to_f32;
use crate::combat::validate::weapon_range_m;

/// `10.0`: the add of `isInAttackRange` and its default skill range, metres.
const GATE_ADD_M: f32 = 10.0;
/// `50.0`: the add of the arrow form, metres.
const ARROW_ADD_M: f32 = 50.0;
/// The highest measured `Moral`: 1 to 4 (self, friend, party) and 7 (enemy).
const MEASURED_UP_TO: u8 = 4;
/// `Type1` of a weapon skill.
const TYPE_MELEE: u8 = 1;
/// `Type1` of an arrow.
const TYPE_ARROW: u8 = 2;
/// `Type1` of a magic of `MAGIC_TYPE3`.
const TYPE_VITAL: u8 = 3;
/// The stored `Range` of "any distance" that the arithmetic adds (the larger of 10000 and 300000:
/// both pass any real distance, `CastRange::Any` keeps no number).
const ANY_DISTANCE_M: f32 = 300_000.0;

/// `MAGIC_TABLE.Range` as the gate adds it: 0 for none.
fn stored_range_m(range: CastRange) -> f32 {
    match range {
        CastRange::SelfOrWeapon => 0.0,
        CastRange::Metres(m) => m,
        CastRange::Any => ANY_DISTANCE_M,
    }
}

/// `isInAttackRange(target, skill)` for a skill (`fsd` §9.2): whether `distance_m` is within the
/// reach of `magic` cast by `caster`; `arrow` is the skill's `MAGIC_TYPE2` row, `factor` widens the
/// bound (1 except at the landing of a cast-bar skill). The target is not the caster.
pub fn in_attack_range(
    caster: &CombatFields,
    magic: &MagicBase,
    arrow: Option<&MagicType2>,
    distance_m: f32,
    factor: f32,
) -> bool {
    if !caster.is_player() {
        return true;
    }
    let moral = u8::from(magic.target);
    if magic.target != SkillMoral::MoralEnemy && moral > MEASURED_UP_TO {
        return true;
    }
    let weapon = weapon_range_m(caster);
    let range = stored_range_m(magic.cast_range);
    let bound = match magic.first_effect_type {
        TYPE_ARROW => {
            let Some(row) = arrow else {
                return false;
            };
            // `not (AddRange + weapon + 50 < dist)`: a NaN distance passes, as in the body.
            let bound = (to_f32(row.additional_range) + weapon + ARROW_ADD_M) * factor;
            return bound.partial_cmp(&distance_m) != Some(Ordering::Less);
        }
        TYPE_VITAL => {
            let base = if range != 0.0 { range } else { GATE_ADD_M };
            base + GATE_ADD_M
        }
        TYPE_MELEE => {
            let base = if range != 0.0 { range } else { weapon };
            base + GATE_ADD_M + weapon
        }
        _ => {
            let base = if range != 0.0 { range } else { weapon };
            base + GATE_ADD_M
        }
    };
    distance_m <= bound * factor
}

/// Whether the client's gate measures a target of `moral` (`Moral` 1 to 4 and 7).
pub fn client_measures(moral: SkillMoral) -> bool {
    moral == SkillMoral::MoralEnemy || u8::from(moral) <= MEASURED_UP_TO
}

/// The server's own reach of a single target of a moral the client's gate does not measure (module
/// documentation; `guessed (HDKO)`): `distance_m` within (`Range`, or 10 without one) + 10 metres,
/// times `factor`.
pub fn in_server_reach(magic: &MagicBase, distance_m: f32, factor: f32) -> bool {
    let range = stored_range_m(magic.cast_range);
    let base = if range != 0.0 { range } else { GATE_ADD_M };
    distance_m <= (base + GATE_ADD_M) * factor
}

/// The server's own reach of the arrow skill `magic`, cm: the flat `flat_cm` (`ArrowReachCm`) of a shot, and
/// `Range` + 10 metres of a thrown weapon, which takes no arrow (`Shuriken`, `Spectral Spear`: `NeedArrow` 0,
/// `Range` 30; Phase 4 Task 38c, guessed). The `Range` 10 of the multi-arrow bow skills is not read: what it
/// means beside a bow's own reach is open.
pub fn arrow_reach_cm(magic: &MagicBase, arrow: Option<&MagicType2>, flat_cm: f32) -> f32 {
    /// Centimetres in a metre.
    const CM_PER_M: f32 = 100.0;
    match (arrow, magic.cast_range) {
        (Some(row), CastRange::Metres(range)) if row.required_arrow_count == 0 && range > 0.0 => {
            ((range + GATE_ADD_M) * CM_PER_M).min(flat_cm)
        }
        _ => flat_cm,
    }
}

/// The server's own reach of an arrow skill: `distance_cm` within `arrow_reach_cm × factor`.
pub fn in_arrow_reach(distance_cm: f32, arrow_reach_cm: f32, factor: f32) -> bool {
    distance_cm <= arrow_reach_cm * factor
}
