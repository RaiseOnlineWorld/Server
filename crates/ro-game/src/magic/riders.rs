//! What a landing adds beyond the skill's named rows (plan Phase 3 Task 25): the type-4 stun row
//! a type-3 skill does not name, found by `magic_id` (`magst` §3.3, H-6; registered guess). Since
//! Task 28 the stun is a buff entry (`BuffType` 47) that fills the victim's freeze slot.

use std::time::Duration;

use glam::Vec3;
use ro_content::{MagicDef, MagicType4};

use super::cast::Resolved;
use super::debuff;
use super::landing::LandingInputs;
use super::state::OverTimeKind;
use crate::buff::BuffType;
use crate::buff::plan::{self, Source};
use crate::effect::Effect;
use crate::random_stream::UnitStreams;
use crate::unit::UnitRef;

/// `Type1` of a buff.
const TYPE_BUFF: u8 = 4;
/// The arrow skills whose text stuns while the build holds no type-4 row for it (Phase 4 Task 38c, guessed):
/// `Thunderbolt` ("a chance to stun the enemy for 2 seconds") of the second and the master job, and
/// `Explosive Bolt` ("has a chance to stun all enemies within 5m").
const TEXT_STUNS: [i32; 6] = [
    30_160_113, 30_325_265, 30_161_097, 30_326_377, 30_161_146, 30_326_298,
];
/// How long they stun: `Thunderbolt`'s text; `Explosive Bolt` names no time and takes the same (guessed).
const TEXT_STUN: Duration = Duration::from_secs(2);

/// The type-4 stun row a skill without a type-4 effect does not name (`magst` §3.3; 74 such rows,
/// on type-3 skills and the arrow-area `Stunning Bolt`): found by `magic_id`, applied to each victim
/// the landing damages at once or over time (a miss or a zero hit is no victim, review m-3) with the registered chance
/// (the skill's `SuccessRate` read as a percent, `magst` H-6), as a stun entry of the victim's buff
/// set for the row's `Duration` (Task 28: it fills the freeze slot, which stops moves, attacks and
/// casts). An area skill stuns only within the row's own `Radius`, where that is the smaller one (`Stunning
/// Bolt` 5 m of 7.5 m; Phase 4 Task 38c, guessed). [`TEXT_STUNS`] stun without a row.
pub(super) fn hidden_stun(
    inputs: &LandingInputs<'_, '_>,
    def: &MagicDef,
    target: Resolved,
    streams: &mut UnitStreams,
    effects: &mut Vec<Effect>,
) {
    let base = &def.base;
    if base.first_effect_type == TYPE_BUFF || base.second_effect_type == TYPE_BUFF {
        return;
    }
    let view = inputs.view;
    let named = view
        .content()
        .magic
        .type4_row_of(base.magic_id)
        .filter(|row| BuffType(row.buff_type) == BuffType::STUN);
    let text;
    let (row, duration) = match named {
        Some(row) => (row, plan::duration_of(row)),
        None if TEXT_STUNS.contains(&base.magic_id.0) => {
            text = MagicType4::neutral(base.magic_id, BuffType::STUN.0);
            (&text, TEXT_STUN)
        }
        None => return,
    };
    let circle = match target {
        Resolved::Area(center) if row.radius_cm > 0 => Some((center, row.radius_cm)),
        _ => None,
    };
    let mut victims: Vec<UnitRef> = Vec::new();
    for effect in effects.iter() {
        let hit = match effect {
            Effect::Damage { to, amount, .. } if *amount > 0 => *to,
            Effect::SkillHit {
                target, outcome, ..
            } if outcome.damage > 0 => *target,
            // A skill with damage over time alone (`Seal of Magic`) hits its victims by it.
            Effect::ApplyDot { to, slot }
                if slot.kind == OverTimeKind::Damage && slot.per_tick > 0 =>
            {
                *to
            }
            _ => continue,
        };
        // One roll per victim, however many of the effects hit it.
        if !victims.contains(&hit) && is_inside(inputs, hit, circle) {
            victims.push(hit);
        }
    }
    let source = Source {
        caster: inputs.caster.who,
        magic: base.magic_id,
        offensive: true,
        status_rate: base.setting.ice_lightning_status_rate,
    };
    let chance = base.success_rate.0;
    for to in victims {
        match debuff::land(inputs, &source, row, chance, to, duration, streams) {
            Ok(landed) => effects.push(landed),
            Err(refusal) => {
                tracing::debug!(magic_id = base.magic_id.0, ?to, ?refusal, "stun skipped");
            }
        }
    }
}

/// Whether `unit` stands in `circle` (its centre and radius in cm); anywhere without one.
fn is_inside(inputs: &LandingInputs<'_, '_>, unit: UnitRef, circle: Option<(Vec3, u32)>) -> bool {
    circle.is_none_or(|(center, radius_cm)| {
        // A radius of the content is below 10 km: exact in f32.
        let radius = radius_cm as f32;
        inputs
            .view
            .unit(unit)
            .is_some_and(|u| u.position.distance(center) <= radius)
    })
}
