//! The landing of the effect types 5 to 9 and 18 (plan Phase 3 Task 31): the one dispatch
//! [`super::landing`] calls for such a row, and the victims of the types 5 and 7. Each type has its
//! own module ([`super::type5`] … [`super::type18`]); the rows none of them executes are
//! [`super::unbuilt`].

use ro_content::{MagicDef, MagicEffect};

use super::area;
use super::cast::{CastPlan, Resolved};
use super::landing::{EffectRefusal, LandingInputs};
use super::{type5, type6, type7, type8, type9, type18};
use crate::effect::Effect;
use crate::unit::UnitRef;

/// The effects of the row `row` of types 5 to 9 or 18 of `def` cast as `plan`; `Ok` and nothing for a
/// row of another type (Task 25 and 28 land those).
///
/// # Errors
/// The row's [`EffectRefusal`].
pub(super) fn effects(
    inputs: &LandingInputs<'_, '_>,
    def: &MagicDef,
    row: &MagicEffect,
    plan: &CastPlan,
) -> Result<Vec<Effect>, EffectRefusal> {
    let caster = inputs.caster.who;
    let view = inputs.view;
    let magic = def.base.magic_id;
    // A row gate 0 would refuse as a first effect refuses here too, so that a second effect of it is
    // skipped (review r-3).
    if let Some(unbuilt) = super::unbuilt::of_row(row, def, &view.content().magic) {
        return Err(EffectRefusal::NotBuilt(unbuilt));
    }
    match row {
        MagicEffect::Cure(row) => {
            let (targets, single) = victims(inputs, def, plan, 0);
            // A revive offer's stones: the skill's `UseItem` × `NeedStone` (fix round 2).
            let stones = def.base.required_item.zip(
                u32::try_from(row.required_stone_count)
                    .ok()
                    .filter(|count| *count > 0),
            );
            type5::effects(view, caster, magic, row, stones, &targets, single)
        }
        MagicEffect::Transform(_) => Err(EffectRefusal::NotBuilt(type6::refusal())),
        MagicEffect::Control(row) => {
            let (targets, single) = victims(inputs, def, plan, row.radius_cm);
            type7::effects(view, caster, magic, row, &targets, single, inputs.now)
        }
        MagicEffect::Warp(row) => type8::effects(inputs, def.base.target, row, plan),
        // A party stealth (`Invisible Curtain`, Phase 6 Task 7b): each member near the caster; its `Radius`
        // read as centimetres like the party buffs' (`guessed`).
        MagicEffect::Stealth(row) => match plan.target {
            Resolved::Party => {
                let radius = u32::try_from(row.radius.0).unwrap_or(0);
                let members = super::party::targets(
                    inputs.caster,
                    Some(super::party::radius_of(radius)),
                    view,
                );
                Ok(members
                    .into_iter()
                    .flat_map(|unit| type9::effects(unit, magic, row, inputs.now))
                    .collect())
            }
            _ => Ok(type9::effects(caster, magic, row, inputs.now)),
        },
        MagicEffect::Actor(row) => type18::effects(inputs, def, row, plan),
        MagicEffect::Melee(_)
        | MagicEffect::Arrow(_)
        | MagicEffect::Vital(_)
        | MagicEffect::Buff(_) => Ok(Vec::new()),
    }
}

/// The victims of a row of types 5 and 7: the single target, or the units the area of `def` takes
/// within `radius_cm` of its centre (an area without a radius: the caster).
fn victims(
    inputs: &LandingInputs<'_, '_>,
    def: &MagicDef,
    plan: &CastPlan,
    radius_cm: u32,
) -> (Vec<UnitRef>, bool) {
    match plan.target {
        Resolved::Single(unit) => (vec![unit], true),
        Resolved::Area(_) if radius_cm == 0 => (vec![inputs.caster.who], true),
        Resolved::Area(center) => (
            area::targets(inputs.caster, def, center, radius_cm, inputs.view),
            false,
        ),
        // The whole party (Phase 6 Task 7b): the members near the caster.
        Resolved::Party => (
            super::party::targets(
                inputs.caster,
                Some(super::party::radius_of(radius_cm)),
                inputs.view,
            ),
            false,
        ),
        // Only an arrow release resolves to no target (Task 25b): nothing for these rows.
        Resolved::Aimless => (Vec::new(), false),
    }
}

/// Whether the first effect of `def` revives its dead caster (type-5 kind 4, the `Resurrection
/// Scroll`): the validation and the landing's judge want that caster dead.
pub fn revives_caster(def: &MagicDef) -> bool {
    matches!(&def.first, Some(MagicEffect::Cure(row)) if type5::Kind::of(row) == Some(type5::Kind::SelfRevive))
}
