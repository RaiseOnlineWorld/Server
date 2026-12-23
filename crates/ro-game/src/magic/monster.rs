//! A monster's cast (Phase 4 Task 38c): judged by the one validation of the engine
//! ([`super::cast::validate`], as a cast without an owning player) and landed by its one landing
//! ([`super::landing::land`]). What is a monster's own is here:
//!
//! - it lands at once: its wait is the AI's ([`crate::ai::TurnMemory`]);
//! - its aim: one player, a place, or some of the players around it;
//! - an area skill without a radius takes the turn row's, and a single-target skill cast at a place takes
//!   every player inside;
//! - it never takes a player a monster does not attack: one in GM mode, one that blinks, is dead or (as a
//!   single target) hidden, nor one beyond the skill's range; and a monster that is not hostile to players
//!   casts nothing;
//! - its records, as the official recordings show them: no s2c 0x19 (0 of 616 on 2026-12-12, none for the 94
//!   calls of 2026-12-22), s2c 0x14 on every victim before the effect's own records (52 of 52, then 4 of 4),
//!   and `AIFlyAtack` in the moment a throw hits ([`crate::npc::skill_calls`]).

use std::time::{Duration, Instant};

use glam::Vec3;
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};
use ro_content::{MagicDef, MagicEffect, MagicId, MagicTable, RawCastTime};
use ro_protocol::enums::SkillMoral;

use super::cast::{CastStage, CastTarget, Caster, TYPE_ARROW, is_area, leg_not_built, validate};
use super::landing::{LandingInputs, land};
use super::settings::MagicSettings;
use super::unbuilt;
use crate::ai::{
    AiView, UnitFacts, horizontal_cm, hostile_to_players, is_asleep, is_target, skill_range_cm,
};
use crate::combat::CombatSettings;
use crate::combat::attack::fields_of;
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::npc::NpcKey;
use crate::unit::UnitRef;

/// At whom or where a monster casts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MonsterAim {
    /// One unit.
    Unit(UnitRef),
    /// A place.
    Place {
        /// Its centre, cm.
        center: Vec3,
        /// The radius of a skill that has none of its own, cm.
        radius_cm: u32,
    },
    /// Up to `count` different players around the monster, each as likely as the other.
    Players {
        /// How many.
        count: u8,
        /// Within this distance, cm.
        within_cm: u32,
        /// The seed of the choice, drawn by the monster's own stream.
        seed: u64,
    },
}

/// What a monster's cast comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonsterCastOrigin {
    /// It lands instead of the hit of a swing.
    Swing,
    /// A scripted turn. Only its row's waits decide when it comes again: it starts no cooldown (observed: the
    /// Snowman repeats its area after 2.7 s, the skill's cooldown is 18.3 s).
    Turn,
}

/// A monster's cast that lands in the next compute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonsterCast {
    /// The skill.
    pub magic: MagicId,
    /// At whom or where.
    pub aim: MonsterAim,
    /// What it comes from.
    pub origin: MonsterCastOrigin,
}

/// Whether the engine lands a monster's cast of `def`: an arrow skill lands on a player's release only, and
/// a leg that is not built is refused by gate 0.
pub fn can_land(def: &MagicDef, table: &MagicTable) -> bool {
    let has_type2_row = table.type2_row_of(def.base.magic_id).is_some();
    def.base.first_effect_type != 0
        && def.base.first_effect_type != TYPE_ARROW
        && !def.lacks_first_row()
        && !leg_not_built(def, has_type2_row)
        && unbuilt::first(def, table).is_none()
}

/// `def` as a monster casts it at `aim`: without a cast time (the AI waited it), without a cooldown unless
/// it `cools`, and at a place always as an area with a radius.
fn as_cast(def: &MagicDef, aim: MonsterAim, cools: bool) -> MagicDef {
    let mut def = def.clone();
    def.base.cast_time = RawCastTime(0.0);
    if !cools {
        def.base.cooldown = Duration::ZERO;
    }
    if let MonsterAim::Place { radius_cm, .. } = aim {
        if def.base.target == SkillMoral::MoralEnemy {
            def.base.target = SkillMoral::MoralAreaEnemy;
        }
        if is_area(def.base.target) {
            for row in [&mut def.first, &mut def.second] {
                match row {
                    Some(MagicEffect::Vital(row)) if row.radius_cm == 0 => {
                        row.radius_cm = radius_cm;
                    }
                    Some(MagicEffect::Buff(row)) if row.radius_cm == 0 => {
                        row.radius_cm = radius_cm;
                    }
                    _ => {}
                }
            }
        }
    }
    def
}

/// Up to `count` of `players`, each as likely as the other.
fn choose(mut players: Vec<UnitRef>, count: u8, seed: u64) -> Vec<UnitRef> {
    players.sort_unstable();
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
    let wanted = usize::from(count).min(players.len());
    for at in 0..wanted {
        let other = rng.random_range(at..players.len());
        players.swap(at, other);
    }
    players.truncate(wanted);
    players
}

/// The landing of `cast` of the monster `key` at `now` (compute phase): its effects, or none when the
/// monster or its target no longer allows it.
pub fn on_monster_cast(
    view: &InstanceView<'_>,
    key: NpcKey,
    cast: &MonsterCast,
    now: Instant,
) -> Vec<Effect> {
    let who = UnitRef::Npc(key);
    let content = view.content();
    let (Some(npc), Some(def), Some(fields)) = (
        view.npc(key),
        content.magic.get(cast.magic),
        fields_of(view, who),
    ) else {
        return Vec::new();
    };
    let ai_view = AiView::new(*view);
    if !npc.is_alive()
        || is_asleep(npc, now)
        || !can_land(def, &content.magic)
        || !hostile_to_players(ai_view.family(npc.template))
    {
        return Vec::new();
    }
    let caster = Caster {
        who,
        unit: &npc.unit,
        owner: None,
        fields: &fields,
    };
    let cools = cast.origin == MonsterCastOrigin::Swing;
    let targets = match cast.aim {
        MonsterAim::Unit(unit) => vec![unit],
        MonsterAim::Place { center, .. } => {
            let def = as_cast(def, cast.aim, cools);
            return one(
                view,
                &caster,
                &def,
                CastTarget::Ground(center),
                cast.origin,
                now,
            );
        }
        MonsterAim::Players {
            count,
            within_cm,
            seed,
        } => {
            // A distance of the content is below 10 km: exact in f32.
            let within = within_cm as f32;
            let around = view
                .players()
                .filter_map(|(id, _)| ai_view.unit(UnitRef::Player(id)))
                .filter(|facts| {
                    is_target(facts) && horizontal_cm(npc.unit.position, facts.position) <= within
                })
                .map(|facts| facts.unit)
                .collect();
            choose(around, count, seed)
        }
    };
    let mut out = Vec::with_capacity(targets.len());
    // A skill's own range in metres bounds a cast at a unit; one of the weapon's reach was measured by the AI.
    let range_cm = skill_range_cm(def.base.cast_range, f32::INFINITY);
    for unit in targets {
        let Some(facts) = ai_view.unit(unit).filter(is_target) else {
            continue;
        };
        if horizontal_cm(npc.unit.position, facts.position) > range_cm {
            tracing::debug!(
                magic_id = def.base.magic_id.0,
                ?unit,
                "monster cast out of range"
            );
            continue;
        }
        let def = as_cast(def, cast.aim, cools);
        out.extend(one(
            view,
            &caster,
            &def,
            CastTarget::Unit(unit),
            cast.origin,
            now,
        ));
    }
    out
}

/// One landing through the engine's validation, with a monster's records.
fn one(
    view: &InstanceView<'_>,
    caster: &Caster<'_>,
    def: &MagicDef,
    target: CastTarget,
    origin: MonsterCastOrigin,
    now: Instant,
) -> Vec<Effect> {
    let mechanics = &view.content().mechanics;
    let plan = match validate(caster, def, target, CastStage::Land, view, now) {
        Ok(plan) => plan,
        Err(refusal) => {
            tracing::debug!(
                caster = ?caster.who,
                magic_id = def.base.magic_id.0,
                refusal = refusal.as_str(),
                "monster cast refused"
            );
            return Vec::new();
        }
    };
    let inputs = LandingInputs {
        view,
        caster,
        settings: MagicSettings::from_mechanics(mechanics),
        combat: CombatSettings::from_mechanics(mechanics),
        now,
        item_slot: None,
    };
    let mut effect = land(&inputs, def, &plan);
    if let Effect::CastLanding(landing) = &mut effect {
        let ai_view = AiView::new(*view);
        landing.effects = shown(
            std::mem::take(&mut landing.effects),
            caster.who,
            def.base.magic_id,
            |unit| ai_view.unit(unit),
        );
    }
    let mut out = Vec::with_capacity(2);
    if let (UnitRef::Npc(npc), CastTarget::Unit(target), MonsterCastOrigin::Turn) =
        (caster.who, target, origin)
    {
        out.push(Effect::NpcThrow {
            npc,
            target,
            magic: def.base.magic_id,
        });
    }
    out.push(effect);
    out
}

/// The unit an effect of a landing changes, if it is one that changes a unit.
fn victim(effect: &Effect) -> Option<UnitRef> {
    match effect {
        Effect::Damage { to, .. }
        | Effect::ApplyDot { to, .. }
        | Effect::ApplyBuff { to, .. }
        | Effect::ManaChange { to, .. } => Some(*to),
        _ => None,
    }
}

/// The effects of a monster's landing with its records (module documentation): no cast record, nothing on a player in GM mode, and s2c 0x14 before the first effect on each victim.
fn shown(
    effects: Vec<Effect>,
    from: UnitRef,
    magic: MagicId,
    facts: impl Fn(UnitRef) -> Option<UnitFacts>,
) -> Vec<Effect> {
    let mut told: Vec<UnitRef> = Vec::new();
    let mut out = Vec::with_capacity(effects.len().saturating_add(1));
    for effect in effects {
        if matches!(effect, Effect::AnnounceCast { .. }) {
            continue;
        }
        if let Some(to) = victim(&effect).filter(|to| *to != from) {
            if facts(to).is_none_or(|f| f.gm) {
                continue;
            }
            if !told.contains(&to) {
                told.push(to);
                out.push(Effect::SkillLanded { from, to, magic });
            }
        }
        out.push(effect);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unit::PlayerId;

    fn players(n: u64) -> Vec<UnitRef> {
        (0..n)
            .map(|at| {
                UnitRef::Player(PlayerId::from(slotmap::KeyData::from_ffi(
                    (1 << 32) | (at + 1),
                )))
            })
            .collect()
    }

    #[test]
    fn a_choice_takes_different_players_and_at_most_the_count() {
        for seed in 0..200 {
            let mut chosen = choose(players(6), 4, seed);
            assert_eq!(chosen.len(), 4);
            chosen.sort_unstable();
            chosen.dedup();
            assert_eq!(chosen.len(), 4, "seed {seed}: nobody twice");
        }
        assert_eq!(choose(players(2), 10, 1).len(), 2);
        assert!(choose(Vec::new(), 10, 1).is_empty());
        // Every player can be the one chosen.
        let first: std::collections::BTreeSet<UnitRef> = (0..200)
            .flat_map(|seed| choose(players(6), 1, seed))
            .collect();
        assert_eq!(first.len(), 6);
    }
}
