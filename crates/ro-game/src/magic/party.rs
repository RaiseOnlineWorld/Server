//! Party skills (plan Phase 6 Task 7b, K224, K281 (2)): whom a skill of `Moral` 4 (`MORAL_PARTY`, one
//! member of the caster's party) or 6 (`MORAL_PARTY_ALL`, the whole party) reaches.
//!
//! - **`Moral` 4** names one member: the caster itself, or a member of its party that plays in this
//!   instance (gate 10, [`super::gates::relationship`]); a player outside the party is refused before any
//!   charge. A skill that is about another member (the party warps 12, 15, 25 and 26 and `Blood
//!   Sacrifice`, [`needs_member`]) refuses the caster itself.
//! - **`Moral` 6** takes every living member of this instance within the row's radius of the caster, the
//!   caster included, at the landing ([`targets`]); without a party the caster alone (a party of one). A
//!   radius of 0 and a row without a radius column (type 5, `Miracle`) take [`PARTY_RADIUS_CM`]. A party
//!   warp of the whole party (`Recall`, the `Summoning Scroll`) without another member here is refused
//!   before any charge ([`needs_others`]).
//!
//! A member in another instance (another channel or zone) is no target: World's party view names it, but
//! a skill lands in its own instance only (the party warps' "from any distance" ends at the instance;
//! across instances is open: P9-406, carried to Phase 7 Task 1, section "Carried by the Phase 6 close audit" of
//! `docs/superpowers/plans/2026-12-22-phase-7-event.md`). A member that is not in the game is in no
//! instance. Which members are in the party is World's view as the instance last heard it
//! ([`crate::instance::Instance::party_of`]).

use ro_content::{MagicDef, MagicEffect};
use ro_protocol::enums::SkillMoral;

use super::cast::Caster;
use super::type8;
use crate::instance::InstanceView;
use crate::unit::{Life, UnitRef};

/// The radius of a skill of the whole party whose row has none (type 5) or stores 0: the 3000 cm of the
/// build's party heals and buffs (`Radius` 3000 on all 62 of their rows). `guessed`.
pub const PARTY_RADIUS_CM: u32 = 3000;

/// The members of the caster's party that play in this instance, the caster among them; empty for a
/// caster without a party or a monster.
fn members(caster: &Caster<'_>, view: &InstanceView<'_>) -> Vec<UnitRef> {
    let Some(owner) = caster.owner else {
        return Vec::new();
    };
    view.party_members_here(owner.character)
        .into_iter()
        .map(UnitRef::Player)
        .collect()
}

/// Whether `unit` is the caster or a member of its party in this instance.
pub fn holds(caster: &Caster<'_>, unit: UnitRef, view: &InstanceView<'_>) -> bool {
    unit == caster.who || members(caster, view).contains(&unit)
}

fn alive(view: &InstanceView<'_>, unit: UnitRef) -> bool {
    view.unit(unit)
        .is_some_and(|u| !matches!(u.life, Life::Dead { .. }) && u.health > 0)
}

/// The radius a skill of the whole party takes for a row of `radius_cm`.
pub fn radius_of(radius_cm: u32) -> u32 {
    if radius_cm == 0 {
        PARTY_RADIUS_CM
    } else {
        radius_cm
    }
}

/// The living members a skill of the whole party takes within `radius_cm` of the caster (`None`: anywhere
/// in this instance), the caster included, the longest-standing first; the caster alone without a party.
pub fn targets(
    caster: &Caster<'_>,
    radius_cm: Option<u32>,
    view: &InstanceView<'_>,
) -> Vec<UnitRef> {
    let mut all = members(caster, view);
    if !all.contains(&caster.who) {
        all.insert(0, caster.who);
    }
    // A radius of the content is below 10 km: exact in f32.
    let within = |unit: &UnitRef| {
        radius_cm.is_none_or(|radius| {
            view.unit(*unit)
                .is_some_and(|u| u.position.distance(caster.unit.position) <= radius as f32)
        })
    };
    all.into_iter()
        .filter(|unit| alive(view, *unit))
        .filter(within)
        .collect()
}

/// [`targets`] without the caster.
pub fn others(
    caster: &Caster<'_>,
    radius_cm: Option<u32>,
    view: &InstanceView<'_>,
) -> Vec<UnitRef> {
    let mut out = targets(caster, radius_cm, view);
    out.retain(|unit| *unit != caster.who);
    out
}

/// Whether a skill of `Moral` 4 is about another member, so that the caster itself is no target: a party
/// warp to or with a member, or `Blood Sacrifice` ("heals the selected party member").
pub fn needs_member(def: &MagicDef) -> bool {
    def.base.target == SkillMoral::MoralParty
        && [&def.first, &def.second].into_iter().any(|row| match row {
            Some(MagicEffect::Warp(row)) => {
                type8::Warp::of(row, def.base.target).is_ok_and(|warp| {
                    matches!(
                        warp,
                        type8::Warp::BringMember | type8::Warp::ToMember | type8::Warp::SwapMember
                    )
                })
            }
            Some(MagicEffect::Vital(row)) => super::type3::is_health_sacrifice(row),
            _ => false,
        })
}

/// Whether a skill of `Moral` 6 needs another member here: the party warps of the whole party.
pub fn needs_others(def: &MagicDef) -> bool {
    def.base.target == SkillMoral::MoralPartyAll
        && [&def.first, &def.second].into_iter().any(|row| match row {
            Some(MagicEffect::Warp(row)) => {
                type8::Warp::of(row, def.base.target).is_ok_and(|warp| {
                    matches!(warp, type8::Warp::RecallParty | type8::Warp::BringParty)
                })
            }
            _ => false,
        })
}

/// How near the member must stand for a party warp of `Moral` 4 that says "nearby" (warps 15, 25 and 26:
/// `Radius` 25 or 35, read as metres like the other warps' distances, `guessed`), in cm; `None` for a
/// skill without such a bound (`Teleport` comes "from any distance").
pub fn member_reach_cm(def: &MagicDef) -> Option<f32> {
    if def.base.target != SkillMoral::MoralParty {
        return None;
    }
    [&def.first, &def.second]
        .into_iter()
        .find_map(|row| match row {
            Some(MagicEffect::Warp(row)) => match type8::Warp::of(row, def.base.target) {
                Ok(type8::Warp::ToMember | type8::Warp::SwapMember) => type8::distance_cm(row),
                _ => None,
            },
            _ => None,
        })
}
