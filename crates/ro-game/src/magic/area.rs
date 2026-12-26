//! The targets of an area cast (plan Phase 3 Task 25; `magst` §8 "Task 25"): the units around the
//! centre from the interest grid (every unit of the instance when the grid is off), each valid target
//! once, filtered by the skill's `Moral`, alive and not protected. An enemy area takes the units
//! Task 24's target rule accepts (36 monsters only, 37 players only); a friend area takes the living
//! players of the caster's side, the caster included (HDKO: an area heal always includes the caster);
//! `MORAL_AREA_ALL` and `MORAL_SELF_AREA` take friends for a skill that heals and enemies otherwise
//! (registered guess).

use glam::Vec3;
use ro_content::MagicDef;
use ro_protocol::enums::SkillMoral;

use super::cast::{Caster, deals_magic_damage};
use crate::combat::target::{self, Combatant, ZoneRules};
use crate::instance::InstanceView;
use crate::unit::{Life, UnitRef};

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

/// The units within `radius_cm` of `center` that the area of `def` cast by `caster` takes, in arena
/// order, each once.
pub fn targets(
    caster: &Caster<'_>,
    def: &MagicDef,
    center: Vec3,
    radius_cm: u32,
    view: &InstanceView<'_>,
) -> Vec<UnitRef> {
    let mut units: Vec<UnitRef> = match view.interest_grid() {
        Some(grid) => grid.candidates(center, radius_cm).collect(),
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
            view.unit(*unit)
                .is_some_and(|u| u.position.distance(center) <= radius)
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
