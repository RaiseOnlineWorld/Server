//! The effects of one effect row of a landing (plan Phase 3 Tasks 25, 25b; `magst` §6), split out of
//! [`super::landing`] (R-RUST-12): a weapon or arrow row through the damage core, one call per victim
//! (the single target, or every valid victim of a type-1 area, Task 25b), a type-3 row through
//! [`super::type3::plan`], a type-4 row through [`crate::buff::plan`].
//!
//! **The type-1 area** (Task 25b, G-P3-84; `guessed (HDKO)` structure, `ME:4894-5034`): a weapon skill
//! of an area moral (the eight `Moral` 35 strikes "around the target") hits every valid victim within
//! its `MAGIC_TYPE1.area_range` of the area's centre (the target's position for `Moral` 35), each with
//! its own `GetDamage` (its own hit roll, `fsd` §6.2), the caster excluded by the target rule. The
//! radius is read as centimetres (500 = 5 m), a registered guess (`magic_type_1.md`: unit open).

use ro_content::{MagicDef, MagicEffect, MagicId, MagicType1, MagicType3, MagicType4};

use super::area;
use super::cast::{CastPlan, Resolved, is_offensive};
use super::critical;
use super::debuff;
use super::landing::{EffectRefusal, LandingInputs};
use super::party;
use super::state::OverTimeSlot;
use super::type1;
use super::type3::{self, VitalChange};
use crate::buff::plan::{self, Source, VictimRefusal};
use crate::combat::CombatFields;
use crate::combat::attack::fields_of;
use crate::combat::hp_change::DamageKind;
use crate::effect::Effect;
use crate::random_stream::UnitStreams;
use crate::unit::UnitRef;

/// The radius of a type-1 area: `area_range` read as centimetres (registered guess); 0 or a negative
/// stored value is no area.
pub fn area_radius_cm(row: &MagicType1) -> u32 {
    u32::try_from(row.area_range.0).unwrap_or(0)
}

/// The effects of one effect row of the skill (`Vec<Effect>`, `magst` §6).
pub(super) fn row_effects(
    inputs: &LandingInputs<'_, '_>,
    def: &MagicDef,
    row: &MagicEffect,
    plan: &CastPlan,
    streams: &mut UnitStreams,
) -> Result<Vec<Effect>, EffectRefusal> {
    let caster = inputs.caster;
    let view = inputs.view;
    let magic = def.base.magic_id;
    match row {
        MagicEffect::Melee(_) | MagicEffect::Arrow(_) => {
            let arrow = matches!(row, MagicEffect::Arrow(_));
            match (plan.target, row) {
                (Resolved::Single(target), _) => {
                    weapon_hit(inputs, def, target, arrow, streams).map(|hit| vec![hit])
                }
                // The type-1 area (Task 25b): every valid victim, each with its own hit.
                (Resolved::Area(center), MagicEffect::Melee(melee)) => {
                    let victims = area::targets(caster, def, center, area_radius_cm(melee), view);
                    let mut out = Vec::with_capacity(victims.len());
                    for target in victims {
                        match weapon_hit(inputs, def, target, false, streams) {
                            Ok(hit) => out.push(hit),
                            Err(refusal) => {
                                tracing::debug!(
                                    magic_id = magic.0,
                                    ?refusal,
                                    "area victim refused"
                                );
                            }
                        }
                    }
                    Ok(out)
                }
                _ => {
                    tracing::debug!(magic_id = magic.0, "arrow row without a single target");
                    Ok(Vec::new())
                }
            }
        }
        MagicEffect::Vital(vital) => {
            let has_type2 = view.content().magic.type2_row_of(magic).is_some();
            let targets = match plan.target {
                Resolved::Single(unit) => vec![unit],
                Resolved::Area(center) => area::targets(caster, def, center, vital.radius_cm, view),
                Resolved::Party => {
                    party::targets(caster, Some(party::radius_of(vital.radius_cm)), view)
                }
                Resolved::Aimless => Vec::new(),
            };
            if has_type2 && crate::combat::skill_damage::is_arrow_area_skill(magic.0) {
                // The six arrow-area skills: the type-2 leg per victim (`fsd` §5.2).
                let mut out = Vec::with_capacity(targets.len());
                for target in targets {
                    if let Ok(hit) = weapon_hit(inputs, def, target, false, streams) {
                        out.push(hit);
                    }
                }
                return Ok(out);
            }
            let single = matches!(plan.target, Resolved::Single(_));
            let mut out = Vec::with_capacity(targets.len() * 2);
            for target in targets {
                match vital_effects(inputs, magic, vital, target, streams) {
                    Ok(effects) => out.extend(effects),
                    Err(refusal) if single => return Err(refusal),
                    Err(refusal) => {
                        tracing::debug!(magic_id = magic.0, ?refusal, "area victim refused")
                    }
                }
            }
            Ok(out)
        }
        MagicEffect::Buff(row) => buff_effects(inputs, def, row, plan, streams),
        // Task 31: the effect types 5 to 9 and 18 ([`super::types`]).
        MagicEffect::Cure(_)
        | MagicEffect::Transform(_)
        | MagicEffect::Control(_)
        | MagicEffect::Warp(_)
        | MagicEffect::Stealth(_)
        | MagicEffect::Actor(_) => super::types::effects(inputs, def, row, plan),
    }
}

/// The victims of a type-4 row (Task 28, [`crate::buff::plan`]): the single target or the area's
/// candidates. A single victim that holds an active buff of the kind refuses the effect; an area
/// victim that does is skipped silently (`guessed (HDKO)`, `ME:6302`), as is one that resists. A
/// debuff's chance, immunities and reflection are [`super::debuff`]'s.
fn buff_effects(
    inputs: &LandingInputs<'_, '_>,
    def: &MagicDef,
    row: &MagicType4,
    plan: &CastPlan,
    streams: &mut UnitStreams,
) -> Result<Vec<Effect>, EffectRefusal> {
    let caster = inputs.caster;
    let view = inputs.view;
    let magic = def.base.magic_id;
    let (targets, single) = match plan.target {
        Resolved::Single(unit) => (vec![unit], true),
        Resolved::Area(center) => (
            area::targets(caster, def, center, row.radius_cm, view),
            false,
        ),
        Resolved::Party => (
            party::targets(caster, Some(party::radius_of(row.radius_cm)), view),
            false,
        ),
        Resolved::Aimless => (Vec::new(), false),
    };
    let source = Source {
        caster: caster.who,
        magic,
        offensive: is_offensive(def.base.target),
        status_rate: def.base.setting.ice_lightning_status_rate,
    };
    let duration = plan::duration_of(row);
    let chance = def.base.success_rate.0;
    let mut out = Vec::with_capacity(targets.len());
    for to in targets {
        match debuff::land(inputs, &source, row, chance, to, duration, streams) {
            Ok(landed) => out.push(landed),
            Err(VictimRefusal::Active) if single => return Err(EffectRefusal::BuffActive),
            Err(VictimRefusal::Gone) if single => return Err(EffectRefusal::TargetGone),
            Err(VictimRefusal::Immune) if single => return Err(EffectRefusal::Immune),
            Err(refusal) => {
                tracing::debug!(magic_id = magic.0, ?to, ?refusal, "buff victim skipped")
            }
        }
    }
    Ok(out)
}

/// One victim of the damage core's skill legs: `GetDamage` with the skill's rows. Its draws are the
/// landing's, replayed once by the landing's [`Effect::ReplayStreams`] (review I-4).
pub(super) fn weapon_hit(
    inputs: &LandingInputs<'_, '_>,
    def: &MagicDef,
    target: UnitRef,
    arrow: bool,
    streams: &mut UnitStreams,
) -> Result<Effect, EffectRefusal> {
    let view = inputs.view;
    let fields = fields_of(view, target).ok_or(EffectRefusal::TargetGone)?;
    let rows = type1::skill_rows(def, &view.content().magic);
    let mut outcome = type1::hit(
        inputs.caster.fields,
        &fields,
        &rows,
        streams,
        &inputs.combat,
        inputs.now,
    )
    .map_err(|_| EffectRefusal::Overflow)?;
    if let Some(owner) = inputs.caster.owner {
        critical::apply(owner, target, view.content(), &mut outcome, streams)
            .map_err(|_| EffectRefusal::Overflow)?;
    }
    Ok(Effect::SkillHit {
        attacker: inputs.caster.who,
        target,
        magic: def.base.magic_id,
        outcome,
        arrow,
    })
}

/// The effects of a type-3 row on one target.
fn vital_effects(
    inputs: &LandingInputs<'_, '_>,
    magic: MagicId,
    row: &MagicType3,
    target: UnitRef,
    streams: &mut UnitStreams,
) -> Result<Vec<Effect>, EffectRefusal> {
    let fields = target_fields(inputs, target).ok_or(EffectRefusal::TargetGone)?;
    let caster = inputs.caster;
    // The magic of an item, not a spell of its user.
    let thrown = caster.owner.is_some()
        && inputs
            .view
            .content()
            .magic
            .get(magic)
            .is_some_and(|def| def.base.class.is_none() && def.base.required_item.is_some());
    let changes = match type3::thrown_damage(row).filter(|_| thrown) {
        Some(change) => vec![change],
        None => type3::plan(
            caster.fields,
            &fields,
            row,
            &mut streams.a,
            &inputs.settings,
        )
        .map_err(EffectRefusal::Vital)?,
    };
    let both_players = matches!(
        (caster.who, target),
        (UnitRef::Player(_), UnitRef::Player(_))
    );
    let spared = target != caster.who
        && inputs
            .view
            .unit(target)
            .is_some_and(|u| crate::buff::entry::takes_no_hit(&u.buffs, both_players));
    let mut out = Vec::with_capacity(changes.len());
    for change in changes {
        match change {
            VitalChange::Hp(amount) if amount > 0 => out.push(Effect::Heal {
                from: caster.who,
                to: target,
                hp: amount,
                mp: 0,
                magic,
            }),
            VitalChange::Hp(amount) if amount < 0 => out.push(Effect::Damage {
                from: caster.who,
                to: target,
                amount: amount.saturating_neg(),
                kind: DamageKind::Skill,
                magic: Some(magic),
            }),
            VitalChange::Hp(_) => {}
            VitalChange::Mp(amount) if amount > 0 => out.push(Effect::Heal {
                from: caster.who,
                to: target,
                hp: 0,
                mp: amount,
                magic,
            }),
            VitalChange::Mp(amount) if amount < 0 => out.push(Effect::ManaChange {
                to: target,
                delta: amount,
            }),
            // A zero change sends no MP record (review m-8).
            VitalChange::Mp(_) => {}
            // A drain takes nothing from a target whose entry takes the damage away.
            VitalChange::CasterHp(_) if spared => {}
            VitalChange::CasterHp(amount) if amount > 0 => out.push(Effect::Heal {
                from: caster.who,
                to: caster.who,
                hp: amount,
                mp: 0,
                magic,
            }),
            VitalChange::CasterHp(_) => {}
            VitalChange::Sacrifice(amount) if amount > 0 => out.push(Effect::Sacrifice {
                caster: caster.who,
                amount,
                magic,
            }),
            VitalChange::Sacrifice(_) => {}
            // Nothing to repair refuses the effect, so the cast takes no use (guessed).
            VitalChange::RepairWorn(percent) => {
                let UnitRef::Player(id) = target else {
                    return Err(EffectRefusal::Immune);
                };
                let worn = inputs.view.player(id).ok_or(EffectRefusal::TargetGone)?;
                if crate::equipment::repair_worn(
                    &worn.player,
                    &inputs.view.content().items,
                    percent,
                )
                .is_none()
                {
                    return Err(EffectRefusal::NothingToRepair);
                }
                out.push(Effect::RepairWorn {
                    player: id,
                    percent,
                });
            }
            VitalChange::OverTime {
                kind,
                per_tick,
                ticks,
                first,
                every,
            } => out.push(Effect::ApplyDot {
                to: target,
                slot: OverTimeSlot {
                    magic,
                    owner: caster.who,
                    kind,
                    per_tick,
                    ticks_left: ticks,
                    // An interval no tick reaches never ticks (final review A I-3).
                    next_at: crate::deadline::lock_until(inputs.now, first),
                    every,
                },
            }),
        }
    }
    Ok(out)
}

/// The fields of `target`; the caster's own fields for a self cast.
pub(super) fn target_fields(
    inputs: &LandingInputs<'_, '_>,
    target: UnitRef,
) -> Option<CombatFields> {
    if target == inputs.caster.who {
        return Some(inputs.caster.fields.clone());
    }
    fields_of(inputs.view, target)
}
