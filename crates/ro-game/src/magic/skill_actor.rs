//! The pulse of a placed actor (type 18 action 1, SK-1; [`super::type18`] places it): each tick's
//! compute finds the units that stand inside it now and lands its work on those that stepped in since
//! its last pulse; apply keeps the new inside set and a trail's new point
//! ([`Effect::SkillActorPulse`], R-ARCH-2). All of it is `guessed` (registered in
//! `docs/phase-3/guessed-values.md`): no official placed actor was recorded (G-P3-135), the client's
//! apply is a stub (`docs/phase-4/re-skill-engine-type4.md`).
//!
//! - **Inside**: a unit whose ground distance to one of the actor's points is at most its radius.
//! - **Whom it takes**: an effect skill whose rows harm ([`harms`]: damage, a debuff, a control)
//!   takes the units its owner may attack (Task 24's target rule, as an enemy area); any other takes
//!   its owner alone, as every party skill does until Phase 6 Task 7b (K281 (2): "party members").
//!   A gate takes its owner alone, for the same reason.
//! - **What it does**: a field casts its effect skill's rows ([`ro_content::MagicTable::effect_rows_of`])
//!   at each unit that stepped in, as its owner, without costs, cooldown or a result, as a charge
//!   trigger's skill ([`super::trigger::execute`]); a unit is affected once per stay. A gate places
//!   its owner at its exit.
//! - **When it goes**: at its deadline, and as soon as its owner is gone or dead.

use std::time::Instant;

use glam::Vec3;
use ro_content::MagicEffect;

use super::cast::{CastPlan, Caster, Resolved};
use super::gates;
use super::landing::LandingInputs;
use super::row_effects::row_effects;
use super::settings::MagicSettings;
use super::type8::place;
use super::type18::{ActorKind, SKILL_ACTOR_TRAIL_POINTS_MAX, SkillActor};
use crate::buff::is_debuff;
use crate::combat::CombatSettings;
use crate::combat::attack::fields_of;
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::unit::{Life, UnitRef};

/// Whether the effect rows `rows` harm their target: damage, a debuff or a control.
pub fn harms(rows: &[MagicEffect]) -> bool {
    rows.iter().any(|row| match row {
        MagicEffect::Melee(_) | MagicEffect::Arrow(_) | MagicEffect::Control(_) => true,
        MagicEffect::Vital(v) => v.first_damage < 0 || v.damage_over_time < 0,
        MagicEffect::Buff(b) => is_debuff(b),
        MagicEffect::Cure(_)
        | MagicEffect::Transform(_)
        | MagicEffect::Warp(_)
        | MagicEffect::Stealth(_)
        | MagicEffect::Actor(_) => false,
    })
}

/// Whether `at` stands inside a circle of `radius_cm` around one of `points` (ground distance).
fn within(points: &[Vec3], at: Vec3, radius_cm: f32) -> bool {
    points
        .iter()
        .any(|p| p.truncate().distance(at.truncate()) <= radius_cm)
}

/// The effects of the pulse of `actor` at `now` (module documentation).
pub fn pulse(view: &InstanceView<'_>, actor: &SkillActor, now: Instant) -> Vec<Effect> {
    let id = actor.id;
    let who = actor.owner;
    let (Some(unit), Some(mut fields)) = (view.unit(who), fields_of(view, who)) else {
        return vec![Effect::RemoveSkillActor { id }];
    };
    if fields.is_dead() || matches!(unit.life, Life::Dead { .. }) {
        return vec![Effect::RemoveSkillActor { id }];
    }
    fields.rune_critical_ready_at = unit.combat.rune_critical_ready_at;
    let owner = match who {
        UnitRef::Player(player) => view.player(player).map(|p| &p.player),
        _ => None,
    };
    let caster = Caster {
        who,
        unit,
        owner,
        fields: &fields,
    };
    let planned = &actor.actor;
    let radius = planned.radius_cm;
    let content = view.content();
    let (rows, effect) = match planned.kind {
        ActorKind::Field { effect, .. } => (content.magic.effect_rows_of(effect), Some(effect)),
        ActorKind::Gate { .. } => (Vec::new(), None),
    };
    // A trail takes a new point each radius its owner walks.
    let trail = matches!(planned.kind, ActorKind::Field { trail: true, .. });
    let point = (trail
        && actor.points.len() < SKILL_ACTOR_TRAIL_POINTS_MAX
        && !within(&actor.points, unit.position, radius))
    .then_some(unit.position);
    let mut points = actor.points.clone();
    points.extend(point);
    let enemies = effect.is_some() && harms(&rows);
    let candidates: Vec<UnitRef> = if enemies {
        view.players()
            .map(|(p, _)| UnitRef::Player(p))
            .chain(view.npcs().iter().map(|(key, _)| UnitRef::Npc(key)))
            .filter(|u| gates::enemy(&caster, *u, view).is_ok())
            .collect()
    } else {
        vec![who]
    };
    let inside: Vec<UnitRef> = candidates
        .into_iter()
        .filter(|u| {
            view.unit(*u).is_some_and(|other| {
                !matches!(other.life, Life::Dead { .. })
                    && other.health > 0
                    && within(&points, other.position, radius)
            })
        })
        .collect();
    let entering: Vec<UnitRef> = inside
        .iter()
        .copied()
        .filter(|u| !actor.inside.contains(u))
        .collect();
    let mut out = Vec::new();
    if point.is_some() || inside != actor.inside {
        out.push(Effect::SkillActorPulse { id, point, inside });
    }
    if entering.is_empty() {
        return out;
    }
    let Some(effect) = effect else {
        // A gate: its owner goes to the exit.
        for unit in entering {
            out.extend(place(view, unit, planned.position, who));
        }
        return out;
    };
    let Some(def) = content.magic.get(effect) else {
        return out;
    };
    let inputs = LandingInputs {
        view,
        caster: &caster,
        settings: MagicSettings::from_mechanics(&content.mechanics),
        combat: CombatSettings::from_mechanics(&content.mechanics),
        now,
        item_slot: None,
    };
    let mut streams = unit.streams;
    let before = streams;
    for target in entering {
        let plan = CastPlan {
            target: Resolved::Single(target),
            cast_bar: false,
            timing: None,
            opened_at: None,
            point: None,
        };
        for row in &rows {
            match row_effects(&inputs, def, row, &plan, &mut streams) {
                Ok(effects) => out.extend(effects),
                Err(refusal) => {
                    tracing::debug!(
                        skill_actor = id.get(),
                        magic_id = effect.0,
                        ?target,
                        ?refusal,
                        "row of a placed actor's skill refused"
                    );
                }
            }
        }
    }
    out.push(Effect::ReplayStreams {
        unit: who,
        before,
        after: streams,
    });
    out
}
