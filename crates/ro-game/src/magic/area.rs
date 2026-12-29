//! The targets of an area cast (plan Phase 3 Task 25; `magst` §8 "Task 25"): the units around the
//! centre from the interest grid (every unit of the instance when the grid is off), each valid target
//! once, filtered by the skill's `Moral`, alive and not protected. An enemy area takes the units
//! Task 24's target rule accepts (36 monsters only, 37 players only); a friend area takes the living
//! players of the caster's side, the caster included (HDKO: an area heal always includes the caster);
//! `MORAL_AREA_ALL` and `MORAL_SELF_AREA` take friends for a skill that heals and enemies otherwise
//! (registered guess).
//!
//! **The shape** (P9-574): an area is a circle of the row's radius around its centre, unless the skill's `Etc` is
//! `TriangleAreaSkills` (102, the six Spray rows only; RE fcd31dc66): then it is a triangle from the caster toward
//! the aimed point, as long as the row's radius, opening [`TRIANGLE_HALF_ANGLE_DEG`] to each side (`guessed`: the
//! swept width lives in native code only), judged in the horizontal plane. `BoxAreaSkills` (103) has no row in the
//! build and stays a circle.

use glam::{Vec2, Vec3};
use ro_content::MagicDef;
use ro_protocol::enums::{EMagicEtcTypes, SkillMoral};

use super::cast::{Caster, deals_magic_damage};
use crate::combat::target::{self, Combatant, ZoneRules};
use crate::instance::InstanceView;
use crate::unit::{Life, UnitRef};

/// The half-angle of a triangle area at the caster, degrees (`guessed`, P9-574: RE fcd31dc66 finds no width in
/// the tables; the swept width is native).
pub const TRIANGLE_HALF_ANGLE_DEG: f32 = 30.0;

/// The shape of an area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Around the centre, as far as the radius.
    Circle,
    /// From the caster toward the centre, as far as the radius ([`TRIANGLE_HALF_ANGLE_DEG`]).
    Triangle,
}

/// The shape of the areas of `def`: a triangle for `TriangleAreaSkills` (`Etc` 102), else a circle.
pub fn shape_of(def: &MagicDef) -> Shape {
    if def.base.special_type == EMagicEtcTypes::TriangleAreaSkills {
        Shape::Triangle
    } else {
        Shape::Circle
    }
}

/// Whether `at` lies in the triangle that starts at `origin` and points toward `aimed`, `reach` long, in the
/// horizontal plane. An aimed point on the origin points the way `facing_yaw_deg` faces (UE: X forward at yaw 0).
pub fn in_triangle(origin: Vec3, aimed: Vec3, facing_yaw_deg: f32, reach: f32, at: Vec3) -> bool {
    let toward = (aimed - origin).truncate();
    let direction = toward.try_normalize().unwrap_or_else(|| {
        let yaw = facing_yaw_deg.to_radians();
        Vec2::new(yaw.cos(), yaw.sin())
    });
    let offset = (at - origin).truncate();
    let along = offset.dot(direction);
    if !(0.0..=reach).contains(&along) {
        return false;
    }
    let across = offset.perp_dot(direction).abs();
    across <= along * TRIANGLE_HALF_ANGLE_DEG.to_radians().tan()
}

/// Which side an area takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// Hostile units; `players`/`monsters` restrict the kind.
    Enemies { players: bool, monsters: bool },
    /// Living players of the caster's side, the caster included.
    Friends,
}

/// The side of an area moral.
fn side(def: &MagicDef) -> Side {
    match def.base.target {
        SkillMoral::MoralAreaEnemyOnlyMonster => Side::Enemies {
            players: false,
            monsters: true,
        },
        SkillMoral::MoralAreaEnemyOnlyPlayer => Side::Enemies {
            players: true,
            monsters: false,
        },
        SkillMoral::MoralAreaEnemy | SkillMoral::MoralAreaEnemyTargetBased => Side::Enemies {
            players: true,
            monsters: true,
        },
        SkillMoral::MoralAreaFriend
        | SkillMoral::MoralAreaFriendOnlyking
        | SkillMoral::MoralAreaFriendTargetBased => Side::Friends,
        _ if deals_magic_damage(def) || def.base.first_effect_type <= 2 => Side::Enemies {
            players: true,
            monsters: true,
        },
        _ => Side::Friends,
    }
}

/// The units that the area of `def` cast by `caster` at `center` takes, in arena order, each once: within
/// `radius_cm` of `center`, or in the triangle toward `center` as long as `radius_cm` ([`shape_of`]).
pub fn targets(
    caster: &Caster<'_>,
    def: &MagicDef,
    center: Vec3,
    radius_cm: u32,
    view: &InstanceView<'_>,
) -> Vec<UnitRef> {
    let shape = shape_of(def);
    let origin = caster.unit.position;
    let around = match shape {
        Shape::Circle => center,
        Shape::Triangle => origin,
    };
    let mut units: Vec<UnitRef> = match view.interest_grid() {
        Some(grid) => grid.candidates(around, radius_cm).collect(),
        None => view
            .players()
            .map(|(id, _)| UnitRef::Player(id))
            .chain(view.npcs().iter().map(|(key, _)| UnitRef::Npc(key)))
            .collect(),
    };
    units.sort_unstable();
    units.dedup();
    // A radius of the content is below 10 km: exact in f32.
    let radius = radius_cm as f32;
    let side = side(def);
    let rules = view.zone_rules();
    units
        .into_iter()
        .filter(|unit| {
            !matches!(
                unit,
                UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_)
            )
        })
        .filter(|unit| {
            view.unit(*unit).is_some_and(|u| match shape {
                Shape::Circle => u.position.distance(center) <= radius,
                Shape::Triangle => {
                    in_triangle(origin, center, caster.unit.yaw_deg, radius, u.position)
                }
            })
        })
        .filter(|unit| takes(caster, *unit, side, &rules, view))
        .collect()
}

/// The enemy players of `caster` within `radius_cm` of it that an area of enemies would take (`Mark the
/// Weakling`, K344), in arena order.
pub fn enemy_players_within(
    caster: &Caster<'_>,
    radius_cm: f32,
    view: &InstanceView<'_>,
) -> Vec<UnitRef> {
    let rules = view.zone_rules();
    let center = caster.unit.position;
    let side = Side::Enemies {
        players: true,
        monsters: false,
    };
    view.players()
        .map(|(id, _)| UnitRef::Player(id))
        .filter(|unit| *unit != caster.who)
        .filter(|unit| {
            view.unit(*unit)
                .is_some_and(|u| u.position.distance(center) <= radius_cm)
        })
        .filter(|unit| takes(caster, *unit, side, &rules, view))
        .collect()
}

/// Whether the area of `side` takes `unit`.
fn takes(
    caster: &Caster<'_>,
    unit: UnitRef,
    side: Side,
    rules: &ZoneRules,
    view: &InstanceView<'_>,
) -> bool {
    let Some(u) = view.unit(unit) else {
        return false;
    };
    if matches!(u.life, Life::Dead { .. }) || u.health <= 0 {
        return false;
    }
    match side {
        Side::Friends => match unit {
            UnitRef::Player(_) => {
                unit == caster.who
                    || (u.faction == caster.unit.faction
                        && crate::duel::may_help((caster.who, caster.unit), (unit, u)))
            }
            _ => false,
        },
        Side::Enemies { players, monsters } => {
            let is_player = matches!(unit, UnitRef::Player(_));
            if (is_player && !players) || (!is_player && !monsters) {
                return false;
            }
            let Some(fields) = crate::combat::attack::fields_of(view, unit) else {
                return false;
            };
            let can_be_attacked = match unit {
                UnitRef::Player(id) => view.player(id).is_some_and(|p| p.player.can_be_attacked()),
                _ => true,
            };
            let attacker = Combatant {
                who: caster.who,
                unit: caster.unit,
                fields: caster.fields,
                can_attack: true,
                can_be_attacked: true,
                sitting: false,
            };
            let victim = Combatant {
                who: unit,
                unit: u,
                fields: &fields,
                can_attack: true,
                can_be_attacked,
                sitting: false,
            };
            target::validate(&attacker, &victim, rules).is_ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: Vec3 = Vec3::new(1_000.0, 2_000.0, 300.0);
    const REACH: f32 = 1_200.0;

    /// Aimed west of the origin.
    fn west(at: Vec3) -> bool {
        in_triangle(ORIGIN, ORIGIN - Vec3::X * 500.0, 0.0, REACH, at)
    }

    #[test]
    fn the_triangle_reaches_its_length_toward_the_aimed_point() {
        assert!(
            west(ORIGIN - Vec3::X * 1_100.0),
            "in front, within the reach"
        );
        assert!(!west(ORIGIN - Vec3::X * 1_300.0), "beyond the reach");
        assert!(!west(ORIGIN + Vec3::X * 300.0), "behind the caster");
        // The height does not count: the plane decides.
        assert!(west(ORIGIN - Vec3::X * 600.0 + Vec3::Z * 900.0));
    }

    #[test]
    fn the_triangle_widens_with_the_distance() {
        let half = TRIANGLE_HALF_ANGLE_DEG.to_radians().tan();
        let edge = |along: f32| along * half;
        assert!(west(
            ORIGIN - Vec3::X * 1_000.0 + Vec3::Y * (edge(1_000.0) - 1.0)
        ));
        assert!(!west(
            ORIGIN - Vec3::X * 1_000.0 + Vec3::Y * (edge(1_000.0) + 1.0)
        ));
        assert!(
            !west(ORIGIN - Vec3::X * 100.0 + Vec3::Y * (edge(1_000.0) - 1.0)),
            "narrow near the caster"
        );
    }

    #[test]
    fn a_point_on_the_caster_aims_the_way_it_faces() {
        // Facing north (yaw 90): +Y.
        assert!(in_triangle(
            ORIGIN,
            ORIGIN,
            90.0,
            REACH,
            ORIGIN + Vec3::Y * 500.0
        ));
        assert!(!in_triangle(
            ORIGIN,
            ORIGIN,
            90.0,
            REACH,
            ORIGIN - Vec3::Y * 500.0
        ));
    }
}
