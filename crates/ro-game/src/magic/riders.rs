//! What a landing adds beyond the skill's named rows (plan Phase 3 Task 25): the type-4 stun row
//! a type-3 skill does not name, found by `magic_id` (`magst` §3.3, H-6; registered guess). Since
//! Task 28 the stun is a buff entry (`BuffType` 47) that fills the victim's freeze slot. Since the RE answer
//! B5/SK-5 (`docs/phase-4/re-b5-sk-combat-static-data.md`, verified: `BuffType` 7 a stat buff, 2 a
//! defence/attack row) two more hidden kinds land: the defence-down row of `ClanBoss` 29951059 on its
//! victims, and the +5 % maximum HP row of `Marauder` and `Ripper` on their caster ([`Rider`]).

use std::time::Duration;

use glam::Vec3;
use ro_content::{MagicDef, MagicTable, MagicType4};

use super::cast::Resolved;
use super::debuff;
use super::landing::LandingInputs;
use super::state::OverTimeKind;
use crate::buff::plan::{self, Source};
use crate::buff::{BuffType, is_debuff};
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

/// Where a hidden type-4 row lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rider {
    /// On each victim, with the skill's chance: a stun, and a defence-down row (`BuffType` 2 below neutral:
    /// `ClanBoss` 29951059, `ACPct` 90 in 13 m for 90 s; that its victims take it is guessed from its sign).
    Victims,
    /// On the caster once the skill hit a victim: the stat row of `Marauder` and `Ripper` (`BuffType` 7,
    /// `MaxHPPct` 105 for 300 s; "Gains HP" is their text, so the caster is guessed). No chance is rolled.
    Caster,
}

/// The rider of a hidden row `row`, if its kind lands one ([`Rider`]); the shield passives' hidden defence
/// rows (`BuffType` 2 above neutral) run through the recalc by skill points and land none.
fn rider_of(row: &MagicType4) -> Option<Rider> {
    match BuffType(row.buff_type) {
        BuffType::STUN => Some(Rider::Victims),
        BuffType::DEFENCE if is_debuff(row) => Some(Rider::Victims),
        BuffType::STATS if !is_debuff(row) => Some(Rider::Caster),
        _ => None,
    }
}

/// The type-4 row of `def` that neither of its effect types names, if it has one: what
/// [`hidden_rows`] looks up. The skill matrix reads it ([`crate::audit`], K224); the arrow skills that stun
/// by their text alone ([`TEXT_STUNS`]) have none.
pub fn unnamed_row<'a>(def: &MagicDef, magic: &'a MagicTable) -> Option<&'a MagicType4> {
    let base = &def.base;
    if base.first_effect_type == TYPE_BUFF || base.second_effect_type == TYPE_BUFF {
        return None;
    }
    magic.type4_row_of(base.magic_id)
}

/// Whether the landing applies a row [`unnamed_row`] found ([`Rider`]): a stun or a defence-down row on the
/// victims, a stat row on the caster.
pub fn lands_unnamed(row: &MagicType4) -> bool {
    rider_of(row).is_some()
}

/// The type-4 row a skill without a type-4 effect does not name ([`Rider`]); first the stun (`magst` §3.3; 74 such rows,
/// on type-3 skills and the arrow-area `Stunning Bolt`): found by `magic_id`, applied to each victim
/// the landing damages at once or over time (a miss or a zero hit is no victim, review m-3) with the registered chance
/// (the skill's `SuccessRate` read as a percent, `magst` H-6), as a stun entry of the victim's buff
/// set for the row's `Duration` (Task 28: it fills the freeze slot, which stops moves, attacks and
/// casts). An area skill stuns only within the row's own `Radius`, where that is the smaller one (`Stunning
/// Bolt` 5 m of 7.5 m; Phase 4 Task 38c, guessed). [`TEXT_STUNS`] stun without a row.
pub(super) fn hidden_rows(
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
        .and_then(|row| rider_of(row).map(|rider| (row, rider)));
    let text;
    let (row, duration, rider) = match named {
        Some((row, rider)) => (row, plan::duration_of(row), rider),
        None if TEXT_STUNS.contains(&base.magic_id.0) => {
            text = MagicType4::neutral(base.magic_id, BuffType::STUN.0);
            (&text, TEXT_STUN, Rider::Victims)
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
        offensive: rider == Rider::Victims,
        status_rate: base.setting.ice_lightning_status_rate,
    };
    let chance = base.success_rate.0;
    if rider == Rider::Caster {
        if victims.is_empty() {
            return;
        }
        let to = inputs.caster.who;
        match debuff::land(inputs, &source, row, chance, to, duration, streams) {
            Ok(landed) => effects.push(landed),
            Err(refusal) => {
                tracing::debug!(magic_id = base.magic_id.0, ?refusal, "caster rider skipped");
            }
        }
        return;
    }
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
