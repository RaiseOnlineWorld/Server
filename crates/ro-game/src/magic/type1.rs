//! Type 1, weapon skills, and the rows of the damage core's skill legs (plan Phase 3 Task 25;
//! `fsd` §6.2, §6.3; K141). The damage is Task 24's `get_damage` (`0x1457A79E0`) with the skill's
//! rows, one call per victim (one hit roll per victim): nothing of the legs is ported twice. HDKO's F8
//! and its stomp, golem and GM cases are not taken.
//!
//! **What the core does not read belongs to the stripped apply** ([`apply`], Phase 4 Task 38c, `guessed`),
//! in this order on a hit that lands and deals damage:
//!
//! 1. `Type` 11 (`Savage`: "If the target has 20% Hp or lower, deals critical damage"): `ComboType` 150
//!    percent of the damage while the target's HP is at most `ComboDamage` 20 percent;
//! 2. `AddDamage` (against a player the `sAddFor…` of its class): flat, "+ 20 additional damage", the
//!    "true damage" of the warrior: added last, so neither the defence nor the halving against a player
//!    lowers it (the place is guessed). The official `Superior Impact` hits of 2026-12-12 (`AddDamage` 50):
//!    six groups at the displayed attacks 1332, 1451 and 2176, with and without `Torture`, fit one monster
//!    with a flat part of 35 to 70 and none without it;
//! 3. `Type` 10 and 12 (`Ripper`, `Leeching Strike`): `ComboDamage` percent of that damage heals the
//!    attacker ("Gains HP as 40% of damage dealt").
//!
//! `Delay` and `ComboCount` are constant in the data and not read.

use std::time::Instant;

use ro_content::{MagicDef, MagicEffect, MagicTable, MagicType1};

use crate::combat::arith::{CombatError, add, mul_div};
use crate::combat::skill_damage::{SkillRows, type1_column};
use crate::combat::{CombatFields, CombatSettings, DamageOutcome, HitBand, get_damage};
use crate::random_stream::UnitStreams;

/// The rows `GetDamage` reads for `def` (`fsd` §6): its `MAGIC_TYPE1` row (the first effect), its
/// `MAGIC_TYPE2` row (found by the id: the six arrow-area skills name type 3 first, `fsd` §5.2) and
/// whether it has a type-3 row (the mage-line step A, `fsd` §6.4).
pub fn skill_rows<'a>(def: &'a MagicDef, table: &'a MagicTable) -> SkillRows<'a> {
    let melee = match &def.first {
        Some(MagicEffect::Melee(row)) => Some(row),
        _ => None,
    };
    // `Type1` or `Type2` is 3 and the row exists: the loader keeps a named row as the effect.
    let has_type3_row = matches!(def.first, Some(MagicEffect::Vital(_)))
        || matches!(def.second, Some(MagicEffect::Vital(_)));
    SkillRows {
        magic_id: def.base.magic_id.0,
        moral: u8::from(def.base.target),
        type1: def.base.first_effect_type,
        melee,
        arrow: table.type2_row_of(def.base.magic_id),
        has_type3_row,
    }
}

/// One victim of a weapon skill or an arrow: `GetDamage(caster, target, skill)` with the caster's
/// streams (the hit roll, the spread, the drain and bonus rolls).
///
/// # Errors
/// [`CombatError`] for content outside the body's domain.
pub fn hit(
    caster: &CombatFields,
    target: &CombatFields,
    rows: &SkillRows<'_>,
    streams: &mut UnitStreams,
    settings: &CombatSettings,
    now: Instant,
) -> Result<DamageOutcome, CombatError> {
    let mut outcome = get_damage(caster, target, Some(rows), streams, settings, now)?;
    if let Some(row) = rows.melee {
        apply(target, row, &mut outcome)?;
    }
    Ok(outcome)
}

/// `Type` 10 and 12: the attacker gains HP (the skill matrix reads it, [`crate::audit`]).
pub(crate) const RETURNS_HEALTH: [u8; 2] = [10, 12];
/// `Type` 11: stronger against a target with low HP (the skill matrix reads it, [`crate::audit`]).
pub(crate) const FINISHER: u8 = 11;
/// The percent base.
pub(crate) const PERCENT: i32 = 100;

/// The stripped apply of the type-1 row `row` on the hit `outcome` of `target` (module documentation).
fn apply(
    target: &CombatFields,
    row: &MagicType1,
    outcome: &mut DamageOutcome,
) -> Result<(), CombatError> {
    if outcome.refusal.is_some() || !outcome.band.is_some_and(HitBand::lands) || outcome.damage <= 0
    {
        return Ok(());
    }
    let mut damage = outcome.damage;
    if row.attack_type == FINISHER
        && row.combo_type > PERCENT
        && i64::from(target.hp) * i64::from(PERCENT)
            <= i64::from(target.max_hp) * i64::from(row.combo_damage)
    {
        damage = mul_div(damage, row.combo_type, PERCENT)?;
    }
    damage = add(
        damage,
        type1_column(
            target,
            row.additional_damage,
            &row.additional_damage_against,
            row.additional_damage_against_attacker_priests,
        ),
    )?;
    outcome.damage = damage;
    if RETURNS_HEALTH.contains(&row.attack_type) {
        let heal = mul_div(damage.max(0), row.combo_damage, PERCENT)?;
        outcome.side.leech.attacker_heal = add(outcome.side.leech.attacker_heal, heal)?;
    }
    Ok(())
}
