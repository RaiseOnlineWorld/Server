//! The parts of a castable skill, row by row, as the landing makes them.

use ro_content::{
    Content, MagicDef, MagicEffect, MagicId, MagicTriggerId, MagicType1, MagicType3, MagicType4,
};

use super::buffs::{BuffAudit, BuffHolder, buff};
use super::{Caster, Part, PartKind, Support, meets_monsters, reaches_party};
use crate::buff::BuffType;
use crate::combat::CombatFields;
use crate::combat::skill_damage::is_arrow_area_skill;
use crate::magic::cast::is_area;
use crate::magic::riders::{lands_unnamed, unnamed_row};
use crate::magic::state::OverTimeKind;
use crate::magic::type3::{self, VitalChange};
use crate::magic::{MagicSettings, trigger, type1, type5, type7, type8, type9, type18, unbuilt};
use crate::random_stream::FRandomStream;

/// The HP, MP and attack of the probe's units for the type-3 plan.
const PROBE_POOL: i32 = 100_000;
const PROBE_ATTACK: i32 = 1_000;

/// The parts of `def` cast by `caster`, before a refusal of the whole skill is applied.
pub(super) fn parts(content: &Content, def: &MagicDef, caster: Caster) -> Vec<Part> {
    let mut out = Vec::new();
    let base = &def.base;
    for (number, row) in [
        (base.first_effect_type, &def.first),
        (base.second_effect_type, &def.second),
    ] {
        if number == 0 {
            continue;
        }
        match row {
            Some(row) => row_parts(content, def, row, caster, &mut out),
            None => out.push(Part::new(
                PartKind::MissingRow(number),
                Support::Inert,
                "the skill names an effect row that does not exist",
            )),
        }
    }
    if let Some(row) = unnamed_row(def, &content.magic) {
        out.push(
            if lands_unnamed(row) && BuffType(row.buff_type) == BuffType::STUN {
                let chance = base.success_rate.0;
                Part::new(
                    PartKind::HiddenStun,
                    Support::Built,
                    format!("{} s, chance {chance}%", row.duration_seconds),
                )
            } else if lands_unnamed(row) {
                // The defence-down row of `ClanBoss` on its victims, the stat row of `Marauder` and `Ripper` on
                // their caster ([`crate::magic::riders`]).
                Part::new(
                    PartKind::UnnamedBuff(row.buff_type),
                    Support::Built,
                    format!(
                        "{} s: a hidden row the landing applies",
                        row.duration_seconds
                    ),
                )
            } else {
                Part::new(
                    PartKind::UnnamedBuff(row.buff_type),
                    Support::Inert,
                    "a type-4 row the skill does not name: never read",
                )
            },
        );
    }
    if let Some(row) = content.magic_triggers.get(MagicTriggerId(base.magic_id.0)) {
        let (support, why) = if trigger::executes(row) {
            (Support::Built, "")
        } else {
            (Support::Inert, ": the hits are counted, nothing happens")
        };
        out.push(Part::new(
            PartKind::ChargeTrigger,
            support,
            format!("after {} hits{why}", row.required_charge_count),
        ));
    }
    // Phase 6 Task 7b: a party moral lands on the members of the caster's party in its instance (one
    // member, or every member within the row's reach: `magic::party`).
    if reaches_party(def) {
        out.push(Part::new(
            PartKind::PartyMembers,
            Support::Built,
            "the members of the caster's party here",
        ));
    }
    out
}

/// The parts of one effect row.
fn row_parts(
    content: &Content,
    def: &MagicDef,
    row: &MagicEffect,
    caster: Caster,
    out: &mut Vec<Part>,
) {
    if let Some(why) = unbuilt::of_row(row, def, &content.magic) {
        out.push(Part::new(unbuilt_kind(row), Support::Refused, why.as_str()));
        return;
    }
    let built = |kind, detail: String| Part::new(kind, Support::Built, detail);
    match row {
        MagicEffect::Melee(row) => out.push(melee_part(def, row)),
        MagicEffect::Arrow(row) => out.push(built(
            PartKind::ArrowHit,
            format!(
                "{} arrows, {}%",
                row.required_arrow_count, row.additional_damage_against.kurians
            ),
        )),
        MagicEffect::Vital(row) => vital_parts(content, def.base.magic_id, row, out),
        MagicEffect::Buff(row) => buff_parts(def, row, caster, out),
        MagicEffect::Cure(row) => out.push(match type5::Kind::of(row) {
            Some(type5::Kind::Resurrect) => built(
                PartKind::Resurrect,
                format!("gives back {}% experience", row.experience_recovery_percent),
            ),
            Some(type5::Kind::SelfRevive) => built(PartKind::SelfRevive, String::new()),
            Some(type5::Kind::Cure) => {
                built(PartKind::Cure, "debuffs and damage over time".to_owned())
            }
            None => Part::new(
                PartKind::CureKind(row.recover_type),
                Support::Inert,
                "unknown kind",
            ),
        }),
        MagicEffect::Transform(_) => {}
        MagicEffect::Control(row) => {
            let kind = if row.target_change == type7::TARGET_CHANGE_SLEEP {
                PartKind::Sleep
            } else {
                PartKind::Taunt
            };
            // A type-7 effect never takes a player (`type7::effects`): from a monster it does nothing.
            out.push(if caster == Caster::Monster {
                Part::new(kind, Support::Inert, "players are never affected")
            } else {
                built(kind, format!("{} s, monsters only", row.duration_seconds))
            });
        }
        MagicEffect::Warp(row) => out.push(built(
            PartKind::Warp(row.warp_type),
            match type8::Warp::of(row, def.base.target) {
                Ok(type8::Warp::ResurrectionPoint) => "to the town".to_owned(),
                Ok(type8::Warp::Forward) => format!("{} m forward", row.distance.0),
                Ok(type8::Warp::StepBack) => format!("{} m back", row.distance.0),
                Ok(type8::Warp::ToFriend) => "to a friend".to_owned(),
                Ok(type8::Warp::Swap) => "swaps places with the target".to_owned(),
                // The party warps of Phase 6 Task 7b.
                Ok(type8::Warp::BringMember) => "a party member to the caster".to_owned(),
                Ok(type8::Warp::ToMember) => "to a party member nearby".to_owned(),
                Ok(type8::Warp::SwapMember) => "swaps places with a party member nearby".to_owned(),
                Ok(type8::Warp::RecallParty) => {
                    "the other party members to the caster's town".to_owned()
                }
                Ok(type8::Warp::BringParty) => "the other party members to the caster".to_owned(),
                Err(why) => why.as_str().to_owned(),
            },
        )),
        MagicEffect::Stealth(row) => out.push(match type9::StealthState::of(row.state_change) {
            Some(state) => built(
                PartKind::Stealth(row.state_change),
                format!(
                    "{} s, a move {} it",
                    row.duration_seconds,
                    if state.breaks_on_move() {
                        "ends"
                    } else {
                        "does not end"
                    }
                ),
            ),
            None => built(
                PartKind::Detection,
                format!("{} s, the caster only", row.duration_seconds),
            ),
        }),
        MagicEffect::Actor(row) => out.push(match type18::Action::of(row) {
            Ok(type18::Action::Emote) => built(PartKind::Emote, String::new()),
            Ok(type18::Action::Dash) => built(PartKind::Dash, String::new()),
            Ok(type18::Action::Mount) => built(PartKind::Mount, "needs its entry".to_owned()),
            Ok(type18::Action::Pet) => built(PartKind::Pet, "needs its entry".to_owned()),
            Ok(type18::Action::PlacedActor) => built(PartKind::PlacedActor, String::new()),
            Ok(type18::Action::Mark) => built(
                PartKind::Action(row.action_type),
                "the caster only (K344, guessed)".to_owned(),
            ),
            Err(why) => Part::new(
                PartKind::Action(row.action_type),
                Support::Refused,
                why.as_str(),
            ),
        }),
    }
}

/// The hit of a type-1 row. The pattern names every field, so that a column the loader starts to read
/// (an HP return, a flat damage) does not compile until its part is named here.
fn melee_part(def: &MagicDef, row: &MagicType1) -> Part {
    let MagicType1 {
        magic_id: _,
        attack_type,
        hit_rate: _,
        hit_percent,
        hit_against: _,
        hit_against_attacker_priests: _,
        area_range: _,
        setting: _,
        additional_damage,
        additional_damage_against,
        additional_damage_against_attacker_priests,
        combo_damage,
        combo_type,
    } = *row;
    // What the stripped apply adds to the hit (`crate::magic::type1`).
    let mut extra = String::new();
    if additional_damage != 0 {
        extra.push_str(&format!(", +{additional_damage} against a monster"));
    }
    let against = additional_damage_against;
    let per_class = [
        against.warriors,
        against.rogues,
        against.mages,
        against.priests,
        against.kurians,
        additional_damage_against_attacker_priests,
    ];
    if per_class.iter().any(|add| *add != 0) {
        extra.push_str(", + by the target's class");
    }
    if type1::FINISHER == attack_type && combo_type > type1::PERCENT {
        extra.push_str(&format!(", {combo_type}% under {combo_damage}% HP"));
    }
    if type1::RETURNS_HEALTH.contains(&attack_type) && combo_damage != 0 {
        extra.push_str(&format!(", {combo_damage}% back as HP"));
    }
    if is_area(def.base.target) {
        let radius = crate::magic::row_effects::area_radius_cm(row);
        Part::new(
            PartKind::MeleeArea,
            Support::Built,
            format!("{hit_percent}% within {} m{extra}", metres(radius)),
        )
    } else {
        Part::new(
            PartKind::MeleeHit,
            Support::Built,
            format!("{hit_percent}%{extra}"),
        )
    }
}

/// The kind of a row [`unbuilt::of_row`] refuses.
fn unbuilt_kind(row: &MagicEffect) -> PartKind {
    match row {
        MagicEffect::Cure(row) if type5::Kind::of(row) == Some(type5::Kind::SelfRevive) => {
            PartKind::SelfRevive
        }
        MagicEffect::Cure(row) => PartKind::CureKind(row.recover_type),
        MagicEffect::Transform(_) => PartKind::Transform,
        MagicEffect::Control(row) => PartKind::ControlKind(row.target_change),
        MagicEffect::Warp(row) => PartKind::Warp(row.warp_type),
        MagicEffect::Stealth(row) => PartKind::Stealth(row.state_change),
        MagicEffect::Actor(row) => match row.action_type {
            type18::ACTION_PLACED_ACTOR => PartKind::PlacedActor,
            type18::ACTION_MONSTER_SUMMON => PartKind::MonsterSummon,
            other => PartKind::Action(other),
        },
        // The types 1 to 4 are never refused as a row (`unbuilt::of_row`).
        MagicEffect::Melee(_) => PartKind::MeleeHit,
        MagicEffect::Arrow(_) => PartKind::ArrowHit,
        MagicEffect::Vital(row) => PartKind::DirectType(row.direct_type),
        MagicEffect::Buff(row) => PartKind::Buff(row.buff_type),
    }
}

/// The parts of a type-3 row: what its plan changes on a probe, and what of the row the plan drops.
fn vital_parts(content: &Content, magic: MagicId, row: &MagicType3, out: &mut Vec<Part>) {
    if is_arrow_area_skill(magic.0) && content.magic.type2_row_of(magic).is_some() {
        out.push(Part::new(
            PartKind::ArrowArea,
            Support::Built,
            format!("within {} m", metres(row.radius_cm)),
        ));
        return;
    }
    let probe = CombatFields {
        hp: PROBE_POOL,
        max_hp: PROBE_POOL,
        mana: PROBE_POOL,
        max_mana: PROBE_POOL,
        total_hit: PROBE_ATTACK,
        ..CombatFields::default()
    };
    let settings = MagicSettings::from_mechanics(&content.mechanics);
    let mut stream = FRandomStream::with_seed(1);
    let changes = match type3::plan(&probe, &probe, row, &mut stream, &settings) {
        Ok(changes) => changes,
        Err(_) => {
            out.push(Part::new(
                PartKind::DirectType(row.direct_type),
                Support::Refused,
                format!(
                    "at once {}, over time {}",
                    row.first_damage, row.damage_over_time
                ),
            ));
            return;
        }
    };
    let area = if row.radius_cm > 0 {
        format!(" within {} m", metres(row.radius_cm))
    } else {
        String::new()
    };
    let at_once = |mana: bool| match (mana, row.first_damage < 0) {
        (true, true) => PartKind::ManaBurn,
        (true, false) => PartKind::Mana,
        (false, true) => PartKind::Damage,
        (false, false) => PartKind::Heal,
    };
    let mut now = false;
    let mut later = false;
    for change in &changes {
        let (kind, detail) = match change {
            VitalChange::Hp(_) if row.direct_type == type3::DIRECT_DRAIN_PERCENT => (
                PartKind::Damage,
                format!("{}% of the HP{area}", row.first_damage),
            ),
            // K323: direct type 51 takes its percent of each target's own maximum HP; it keeps its kind, the
            // one its marker and `data/skill-matrix/kinds.toml` name.
            VitalChange::Hp(_) if row.direct_type == type3::DIRECT_PERCENT_OF_MAXIMUM_HP => (
                PartKind::DirectType(row.direct_type),
                format!("{}% of each target's maximum HP{area}", row.first_damage),
            ),
            VitalChange::Hp(_) if row.end_damage != 0 && type3::sacrificed_hp(1, row).is_some() => {
                (
                    PartKind::Heal,
                    format!("{}% of the HP given up", row.end_damage),
                )
            }
            VitalChange::Hp(_) => (at_once(false), format!("{}{area}", row.first_damage)),
            VitalChange::Mp(_) => (at_once(true), format!("{}{area}", row.first_damage)),
            VitalChange::CasterHp(_) => (PartKind::Drain, "to the caster".to_owned()),
            VitalChange::RepairWorn(_) => (
                PartKind::DirectType(row.direct_type),
                format!("{}% of the worn items' durability back", row.first_damage),
            ),
            VitalChange::Sacrifice(_) => (
                PartKind::Sacrifice,
                format!("{}% of the maximum HP", row.first_damage),
            ),
            VitalChange::OverTime {
                kind, ticks, every, ..
            } => {
                later = true;
                let kind = match kind {
                    OverTimeKind::Damage => PartKind::DamageOverTime,
                    OverTimeKind::Heal => PartKind::HealOverTime,
                    OverTimeKind::Mana => PartKind::ManaOverTime,
                    OverTimeKind::Restore => PartKind::RestoreOverTime,
                };
                out.push(Part::new(
                    kind,
                    Support::Built,
                    format!(
                        "{} over {} s in {ticks} steps of {} s{area}",
                        row.damage_over_time,
                        row.duration_seconds,
                        every.as_secs_f32()
                    ),
                ));
                continue;
            }
        };
        now = true;
        out.push(Part::new(kind, Support::Built, detail));
    }
    if row.first_damage != 0 && !now {
        out.push(Part::new(
            at_once(false),
            Support::Inert,
            format!("{} at once is dropped", row.first_damage),
        ));
    }
    if row.damage_over_time != 0 && row.duration_seconds > 0 && !later {
        out.push(Part::new(
            if row.damage_over_time < 0 {
                PartKind::DamageOverTime
            } else {
                PartKind::HealOverTime
            },
            Support::Inert,
            format!(
                "{} over {} s is dropped",
                row.damage_over_time, row.duration_seconds
            ),
        ));
    }
}

/// The parts of a type-4 row on whom the skill can reach.
fn buff_parts(def: &MagicDef, row: &MagicType4, caster: Caster, out: &mut Vec<Part>) {
    let player = buff(row, BuffHolder::Player);
    out.push(Part::new(
        PartKind::Buff(row.buff_type),
        player.support,
        buff_detail(row, &player),
    ));
    if caster == Caster::Monster || !meets_monsters(def) {
        return;
    }
    let monster = buff(row, BuffHolder::Monster);
    if monster.support != player.support {
        out.push(Part::new(
            PartKind::BuffOnMonster(row.buff_type),
            monster.support,
            "on a monster it changes nothing",
        ));
    }
}

fn buff_detail(row: &MagicType4, audit: &BuffAudit) -> String {
    let mut words: Vec<String> = audit
        .changes
        .iter()
        .map(|c| format!("{} {:+}", c.name, c.by))
        .collect();
    if audit.locks {
        words.push("cannot act or move".to_owned());
    }
    words.extend(audit.acts.map(str::to_owned));
    if words.is_empty() {
        words.push("only its icon and time".to_owned());
    }
    format!("{} for {} s", words.join(", "), row.duration_seconds)
}

/// Whole or half metres of a radius in cm.
fn metres(cm: u32) -> f64 {
    f64::from(cm) / 100.0
}
