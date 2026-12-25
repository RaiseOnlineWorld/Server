//! The numbers of a skill as the engine reads them, each with its unit: what the matrix compares the
//! numbers of a description with.

use ro_content::{CastRange, Content, MagicDef, MagicEffect, MagicTriggerId, MagicType4};

use super::buffs::{BuffHolder, buff};
use crate::magic::riders::{lands_unnamed, unnamed_row};

/// The unit of a fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unit {
    /// Percent.
    Percent,
    /// Seconds.
    Seconds,
    /// The seconds of the cooldown.
    Cooldown,
    /// Metres.
    Metres,
    /// Points of HP, MP, damage, defence, a stat or a resistance.
    Points,
    /// A number of arrows, hits or charges.
    Count,
}

/// One number of a skill.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    /// What it is.
    pub name: &'static str,
    /// Its unit.
    pub unit: Unit,
    /// Its value, never negative.
    pub value: f64,
}

/// The name of the mana cost among the facts: a text means it only when it says mana.
pub const MANA_COST: &str = "mana cost";

/// Every number of `def` the engine reads.
pub fn facts(content: &Content, def: &MagicDef) -> Vec<Fact> {
    let mut out = Facts(Vec::new());
    let base = &def.base;
    out.add("cooldown", Unit::Cooldown, base.cooldown.as_secs_f64());
    out.add(MANA_COST, Unit::Points, f64::from(base.mana_cost));
    if let CastRange::Metres(m) = base.cast_range {
        out.add("range", Unit::Metres, f64::from(m));
    }
    for row in [&def.first, &def.second].into_iter().flatten() {
        row_facts(row, &mut out);
    }
    if let Some(row) = unnamed_row(def, &content.magic).filter(|row| lands_unnamed(row)) {
        buff_facts(row, &mut out);
        out.add("chance", Unit::Percent, f64::from(base.success_rate.0));
    }
    if let Some(row) = content.magic_triggers.get(MagicTriggerId(base.magic_id.0)) {
        out.add("charges", Unit::Count, f64::from(row.required_charge_count));
        out.add(
            "charge interval",
            Unit::Seconds,
            row.charge_cooldown.as_secs_f64(),
        );
        out.add(
            "charge window",
            Unit::Seconds,
            row.charge_lifetime.as_secs_f64(),
        );
    }
    out.0
}

struct Facts(Vec<Fact>);

impl Facts {
    fn add(&mut self, name: &'static str, unit: Unit, value: f64) {
        if value != 0.0 {
            self.0.push(Fact {
                name,
                unit,
                value: value.abs(),
            });
        }
    }
}

fn row_facts(row: &MagicEffect, out: &mut Facts) {
    match row {
        MagicEffect::Melee(r) => {
            out.add("damage", Unit::Percent, f64::from(r.hit_percent));
            out.add("area", Unit::Metres, f64::from(r.area_range.0) / 100.0);
        }
        MagicEffect::Arrow(r) => {
            out.add(
                "damage",
                Unit::Percent,
                f64::from(r.additional_damage_against.kurians),
            );
            out.add("arrows", Unit::Count, f64::from(r.required_arrow_count));
        }
        MagicEffect::Vital(r) => {
            // The row's sign is lost; the description never writes a minus. A drain and a sacrifice
            // read the same column as a percent.
            let at_once = f64::from(r.first_damage);
            if r.direct_type == crate::magic::type3::DIRECT_DRAIN_PERCENT
                || crate::magic::type3::sacrificed_hp(1, r).is_some()
            {
                out.add("at once", Unit::Percent, at_once);
                out.add("healed share", Unit::Percent, f64::from(r.end_damage));
            } else {
                out.add("at once", Unit::Points, at_once);
            }
            let total = f64::from(r.damage_over_time);
            let seconds = f64::from(r.duration_seconds);
            out.add("over time", Unit::Points, total);
            if seconds > 0.0 {
                out.add("per second", Unit::Points, total / seconds);
            }
            out.add("duration", Unit::Seconds, seconds);
            out.add("area", Unit::Metres, f64::from(r.radius_cm) / 100.0);
        }
        MagicEffect::Buff(r) => buff_facts(r, out),
        MagicEffect::Cure(r) => {
            let back = f64::from(r.experience_recovery_percent);
            out.add("experience given back", Unit::Percent, back);
            out.add("experience lost", Unit::Percent, 100.0 - back);
        }
        MagicEffect::Transform(_) => {}
        MagicEffect::Control(r) => {
            out.add("duration", Unit::Seconds, f64::from(r.duration_seconds));
            out.add("area", Unit::Metres, f64::from(r.radius_cm) / 100.0);
        }
        MagicEffect::Warp(r) => out.add("distance", Unit::Metres, f64::from(r.distance.0)),
        MagicEffect::Stealth(r) => {
            out.add("duration", Unit::Seconds, f64::from(r.duration_seconds));
        }
        MagicEffect::Actor(r) => out.add("lifetime", Unit::Seconds, f64::from(r.lifetime.0)),
    }
}

fn buff_facts(r: &MagicType4, out: &mut Facts) {
    out.add("duration", Unit::Seconds, f64::from(r.duration_seconds));
    out.add("area", Unit::Metres, f64::from(r.radius_cm) / 100.0);
    for change in buff(r, BuffHolder::Player).changes {
        let unit = if change.name.contains('%') {
            Unit::Percent
        } else {
            Unit::Points
        };
        out.add(change.name, unit, f64::from(change.by));
    }
}
