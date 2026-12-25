//! The pulse of a placed actor (type 18 action 1, SK-1; [`super::type18`] places it): each tick's
//! compute finds the units that stand inside it now and lands its work on those that stepped in since
//! its last pulse; apply keeps the new inside set and a trail's new point
//! ([`Effect::SkillActorPulse`], R-ARCH-2). The client spawns the actor's blueprint itself and ticks
//! it for its own visuals only; the effect and the lifetime are the server's (SK-1b,
//! `docs/phase-4/re-sk1b-skill-actor-defaults.md`). Its area is verified (the blueprint's collision);
//! the rest is `guessed` (registered in `docs/phase-3/guessed-values.md`): no official placed actor was
//! recorded (G-P3-135), the client's apply is a stub (`docs/phase-4/re-skill-engine-type4.md`).
//!
//! - **Inside**: a unit whose ground position lies in the actor's collision ([`ActorShape`]) around one
//!   of its points: a sphere by its radius, a box by its half sizes along the actor's turned axes.
//! - **Whom it takes**: an effect skill whose rows harm ([`harms`]: damage, a debuff, a control)
//!   takes the units its owner may attack (Task 24's target rule, as an enemy area); any other takes
//!   its owner and the members of its owner's party here (K290 (3), Phase 6 Task 7b: "party members
//!   who step on"), never another player of its side. A gate takes the same: its owner and its party.
//! - **What it does**: a field casts its effect skill's rows ([`ro_content::MagicTable::effect_rows_of`])
//!   at each unit that stepped in, as its owner, without costs, cooldown or a result, as a charge
//!   trigger's skill ([`super::trigger::execute`]); a unit is affected once per stay. A gate places
//!   its owner at its exit, unless the owner holds `TP Block` (P9-308, guessed).
//! - **When it goes**: at its deadline, and as soon as its owner is gone or dead.

use std::time::Instant;

use glam::Vec3;
use ro_content::{ActorShape, MagicEffect};

use super::cast::{CastPlan, Caster, Resolved};
use super::gates;
use super::landing::LandingInputs;
use super::row_effects::row_effects;
use super::settings::MagicSettings;
use super::type8::{facing, place};
use super::type18::{ActorKind, SKILL_ACTOR_TRAIL_POINTS_MAX, SkillActor};
use crate::buff::{BuffType, is_debuff};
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

/// Whether `at` stands in `shape` turned by `yaw_deg` around `center`, on the ground.
pub fn contains(shape: ActorShape, center: Vec3, yaw_deg: f32, at: Vec3) -> bool {
    let offset = at.truncate() - center.truncate();
    match shape {
        ActorShape::Sphere { radius_cm } => offset.length() <= radius_cm,
        ActorShape::Box {
            forward_cm,
            right_cm,
        } => {
            let forward = facing(yaw_deg).truncate();
            let right = facing(yaw_deg + RIGHT_ANGLE_DEG).truncate();
            offset.dot(forward).abs() <= forward_cm && offset.dot(right).abs() <= right_cm
        }
    }
}

/// A quarter turn, degrees: the actor's right axis from its forward axis.
const RIGHT_ANGLE_DEG: f32 = 90.0;

/// Whether `at` stands in the area of an actor of `shape` turned by `yaw_deg` around one of `points`.
fn within(points: &[Vec3], at: Vec3, shape: ActorShape, yaw_deg: f32) -> bool {
    points.iter().any(|p| contains(shape, *p, yaw_deg, at))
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
    let (shape, yaw) = (planned.shape, planned.yaw_deg);
    let content = view.content();
    let (rows, effect) = match planned.kind {
        ActorKind::Field { effect, .. } => (content.magic.effect_rows_of(effect), Some(effect)),
        ActorKind::Gate { .. } => (Vec::new(), None),
    };
    // A trail takes a new point each radius its owner walks.
    let trail = matches!(planned.kind, ActorKind::Field { trail: true, .. });
    let point = (trail
        && actor.points.len() < SKILL_ACTOR_TRAIL_POINTS_MAX
        && !within(&actor.points, unit.position, shape, yaw))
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
        own_side(view, who)
    };
    let inside: Vec<UnitRef> = candidates
        .into_iter()
        .filter(|u| {
            view.unit(*u).is_some_and(|other| {
                !matches!(other.life, Life::Dead { .. })
                    && other.health > 0
                    && within(&points, other.position, shape, yaw)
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
        // A gate: its owner goes to the exit, unless it cannot teleport (`TP Block`, P9-308; it stays
        // inside, so only a step back onto the entrance after the block moves it).
        for unit in entering {
            let blocked = view
                .unit(unit)
                .is_some_and(|u| u.holds_buff(BuffType::NO_TELEPORT, now));
            if !blocked {
                out.extend(place(view, unit, planned.position, who));
            }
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

/// Whom a placed actor that does not harm takes, and a gate: its owner and, for a player in a party, the
/// members of that party in this instance (K290 (3)).
fn own_side(view: &InstanceView<'_>, who: UnitRef) -> Vec<UnitRef> {
    let UnitRef::Player(player) = who else {
        return vec![who];
    };
    let Some(character) = view.player(player).map(|placed| placed.player.character) else {
        return vec![who];
    };
    let members = view.party_members_here(character);
    if members.is_empty() {
        return vec![who];
    }
    members.into_iter().map(UnitRef::Player).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FireTrap`'s box (SK-1b).
    const LINE: ActorShape = ActorShape::Box {
        forward_cm: 44.7,
        right_cm: 685.7,
    };

    #[test]
    fn without_a_blueprint_the_radius_is_the_rows_number_of_units_and_never_a_bad_one() {
        use super::super::type18::{SKILL_ACTOR_RADIUS_UNIT_CM, radius_cm};
        use ro_content::{MagicId, MagicType18, RawActorLifetime, RawActorRadius};
        let row = |radius: f32| MagicType18 {
            magic_id: MagicId(1),
            action_id: 340_761,
            action_type: MagicType18::ACTION_PLACED_ACTOR,
            lifetime: RawActorLifetime(5.0),
            radius: RawActorRadius(radius),
        };
        assert_eq!(radius_cm(&row(1.0)), Some(SKILL_ACTOR_RADIUS_UNIT_CM));
        assert_eq!(radius_cm(&row(2.0)), Some(2.0 * SKILL_ACTOR_RADIUS_UNIT_CM));
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(radius_cm(&row(bad)), None, "{bad}");
        }
    }

    #[test]
    fn a_sphere_holds_what_its_radius_reaches_on_the_ground() {
        let sphere = ActorShape::Sphere { radius_cm: 850.0 };
        let center = Vec3::new(100.0, 100.0, 0.0);
        assert!(contains(
            sphere,
            center,
            0.0,
            center + Vec3::new(600.0, 600.0, 0.0)
        ));
        assert!(!contains(
            sphere,
            center,
            0.0,
            center + Vec3::new(610.0, 610.0, 0.0)
        ));
        // The height does not count.
        assert!(contains(
            sphere,
            center,
            0.0,
            center + Vec3::new(0.0, 849.0, 500.0)
        ));
    }

    #[test]
    fn a_box_turns_with_its_actor() {
        let center = Vec3::ZERO;
        // Facing +X: the line runs along Y.
        assert!(contains(LINE, center, 0.0, Vec3::new(40.0, 680.0, 0.0)));
        assert!(contains(LINE, center, 0.0, Vec3::new(-40.0, -680.0, 0.0)));
        assert!(!contains(LINE, center, 0.0, Vec3::new(50.0, 0.0, 0.0)));
        assert!(!contains(LINE, center, 0.0, Vec3::new(0.0, 690.0, 0.0)));
        // Facing +Y: the line runs along X.
        assert!(contains(LINE, center, 90.0, Vec3::new(680.0, 40.0, 0.0)));
        assert!(!contains(LINE, center, 90.0, Vec3::new(40.0, 680.0, 0.0)));
    }
}
