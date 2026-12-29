//! Where a buff's amounts go (plan Phase 3 Task 28, formula amendment F11; `fad` §0.3, §1.1, §8
//! point 4; `fsd` §2, O-7): the inputs the ported bodies read. A buff never adds to a final attack or
//! defence: it writes an input, and the recalc of Task 22 (`player::stats::recalc`) and the damage
//! bodies of Tasks 24 and 25 compute the buffed values themselves.
//!
//! - A player's inputs of the recalc ([`RecalcTerms`]): the skill bonus of the five stats,
//!   `m_BonusDefance`, `m_sACPercent`, `m_sACPercentSecondary`, `OPEN(+0x14DC)`,
//!   `m_bAddWeaponDamage`, `m_sAddArmourAc`, `m_bPctArmourAc` and the flat HP slot.
//! - The inputs the damage bodies read directly ([`FieldInputs`], [`CombatFields`]): the six
//!   resistances, `m_byDaggerRAmount` and `m_byBowRAmount`, the skill row of the weapon-kind block, the
//!   bonuses against every monster, `m_bBlockMagic` and the magic power; for a monster, which has no recalc, also
//!   `m_sACAmount`, `m_sACPercent` and the final attack percent applied to its `m_sTotalHit` (the
//!   recalc's own last step, `fad` §1.5).
//!
//! [`write`] adds an entry's exact amounts and [`erase`] subtracts them, so a write followed by its
//! erase leaves every input as it was.

use super::AppliedAmounts;
use crate::combat::CombatFields;
use crate::combat::damage::ALL_MONSTER_BONUS;
use crate::combat::stats::TypeBonus;
use crate::player::RecalcTerms;

/// The percent base of the final attack percent (`fad` §1.5: `idiv(m_sTotalHit × p, 100)`).
const PERCENT: i64 = 100;

/// The inputs a buff writes that the damage bodies read directly (module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FieldInputs {
    /// Added to the six resistances (fire, cold, lightning, magic, disease, poison).
    pub resistances: [i32; 6],
    /// Added to `m_byDaggerRAmount` (neutral 100); the bow defence is not touched (P9-575).
    pub weapon_kind_percent: i32,
    /// A monster's `m_sACAmount` (a player's flat defence is the recalc's `m_BonusDefance`).
    pub defence: i32,
    /// Added to a monster's `m_sACPercent` (a player's is a recalc input).
    pub defence_percent: i32,
    /// Added to a monster's final attack percent (neutral 100; a player's is a recalc input).
    pub attack_percent: i32,
    /// Added to the magic power (neutral 100).
    pub magic_power: i32,
    /// Added to the percent of each resistance (neutral 0), read after the flat adds.
    pub resistance_percent: [i32; 6],
    /// Added to the skill row of the weapon-kind block.
    pub weapon_defence: [i32; 7],
    /// The percent taken from a monster's weapon-kind row (a player's is a recalc input).
    pub weapon_defence_reduction: i32,
    /// Added to the defence against a staff (`guessed`).
    pub staff_defence: i32,
    /// Added to the attack percent against every monster.
    pub attack_against_monsters: i32,
    /// Added to the defence percent against every monster.
    pub defence_against_monsters: i32,
    /// Above 0: magic damage is blocked.
    pub block_magic: i32,
}

/// Every input a buff writes: a player's recalc terms and the inputs the damage bodies read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatInputs {
    /// The recalc's terms (a player's).
    pub recalc: RecalcTerms,
    /// The inputs of the damage bodies.
    pub fields: FieldInputs,
}

impl CombatInputs {
    /// The inputs of `recalc` with no buff written.
    pub fn new(recalc: RecalcTerms) -> Self {
        Self {
            recalc,
            fields: FieldInputs::default(),
        }
    }
}

/// Adds the amounts `a` to `inputs`, saturating (R-RUST-3).
pub fn write(a: &AppliedAmounts, inputs: &mut CombatInputs) {
    apply(a, inputs, 1);
}

/// Subtracts the amounts `a` from `inputs`: the inverse of [`write`].
pub fn erase(a: &AppliedAmounts, inputs: &mut CombatInputs) {
    apply(a, inputs, -1);
}

fn apply(a: &AppliedAmounts, inputs: &mut CombatInputs, sign: i32) {
    let add =
        |field: &mut i32, amount: i32| *field = field.saturating_add(amount.saturating_mul(sign));
    let r = &mut inputs.recalc;
    add(&mut r.skill_bonus.strength, a.stats.strength);
    add(&mut r.skill_bonus.stamina, a.stats.stamina);
    add(&mut r.skill_bonus.dexterity, a.stats.dexterity);
    add(&mut r.skill_bonus.intelligence, a.stats.intelligence);
    add(&mut r.skill_bonus.charisma, a.stats.charisma);
    add(&mut r.max_health_flat, a.max_health);
    add(&mut r.max_mana_flat, a.max_mana);
    add(&mut r.bonus_defence, a.defence);
    add(&mut r.ac_percent, a.defence_percent);
    add(&mut r.ac_percent_secondary, a.defence_percent_secondary);
    add(&mut r.final_attack_percent, a.attack_percent);
    add(&mut r.capped_attack_percent, a.capped_attack_percent);
    add(&mut r.attack_gain_cap, a.attack_gain_cap);
    add(
        &mut r.weapon_kind_reduction_percent,
        a.weapon_defence_reduction,
    );
    add(&mut r.add_armour_ac, a.armour_defence);
    r.add_weapon_damage = byte_add(r.add_weapon_damage, a.weapon_damage, sign);
    r.pct_armour_ac = byte_add(r.pct_armour_ac, a.armour_defence_percent, sign);
    let f = &mut inputs.fields;
    for (resistance, amount) in f.resistances.iter_mut().zip(a.resistances) {
        add(resistance, amount);
    }
    add(&mut f.weapon_kind_percent, a.weapon_kind_percent);
    add(&mut f.defence, a.defence);
    add(&mut f.defence_percent, a.defence_percent);
    add(&mut f.attack_percent, a.attack_percent);
    add(&mut f.magic_power, a.magic_power);
    for (percent, amount) in f.resistance_percent.iter_mut().zip(a.resistance_percent) {
        add(percent, amount);
    }
    for (defence, amount) in f.weapon_defence.iter_mut().zip(a.weapon_defence) {
        add(defence, amount);
    }
    add(&mut f.weapon_defence_reduction, a.weapon_defence_reduction);
    add(&mut f.staff_defence, a.staff_defence);
    add(&mut f.attack_against_monsters, a.attack_against_monsters);
    add(&mut f.defence_against_monsters, a.defence_against_monsters);
    add(&mut f.block_magic, a.block_magic);
}

/// The damage-body inputs of the amounts `a` alone (what [`write`] adds to [`FieldInputs`]).
pub fn field_inputs(a: &AppliedAmounts) -> FieldInputs {
    FieldInputs {
        resistances: a.resistances,
        weapon_kind_percent: a.weapon_kind_percent,
        defence: a.defence,
        defence_percent: a.defence_percent,
        attack_percent: a.attack_percent,
        magic_power: a.magic_power,
        resistance_percent: a.resistance_percent,
        weapon_defence: a.weapon_defence,
        weapon_defence_reduction: a.weapon_defence_reduction,
        staff_defence: a.staff_defence,
        attack_against_monsters: a.attack_against_monsters,
        defence_against_monsters: a.defence_against_monsters,
        block_magic: a.block_magic,
    }
}

/// A byte input (`m_bAddWeaponDamage`, `m_bPctArmourAc`) moved by `amount × sign`, kept inside the
/// byte the client field holds.
fn byte_add(field: u8, amount: i32, sign: i32) -> u8 {
    let moved = i32::from(field).saturating_add(amount.saturating_mul(sign));
    u8::try_from(moved.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX)
}

/// `value × (100 + percent) / 100`, the percent never below −100.
fn scaled(value: i32, percent: i32) -> i32 {
    let percent = PERCENT.saturating_add(i64::from(percent)).max(0);
    let product = i64::from(value).saturating_mul(percent) / PERCENT;
    i32::try_from(product).unwrap_or(if product < 0 { i32::MIN } else { i32::MAX })
}

/// The bonus byte against every monster raised by `amount`, kept inside the byte.
fn against_monsters(bonus: &mut TypeBonus, amount: i32) {
    if amount != 0 {
        let raised = i32::from(bonus.get(ALL_MONSTER_BONUS)).saturating_add(amount);
        let raised = u8::try_from(raised.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX);
        bonus.set(ALL_MONSTER_BONUS, raised);
    }
}

/// The damage-body inputs of a **player** whose recalc already took the recalc terms: the six
/// resistances, the weapon-kind percents and skill row, the staff defence, the bonuses against monsters, the magic power
/// and the magic block (`fields` of [`CombatInputs`]).
pub fn write_player_fields(f: &FieldInputs, fields: &mut CombatFields) {
    for (resistance, amount) in fields.resistances.iter_mut().zip(f.resistances) {
        *resistance = resistance.saturating_add(amount);
    }
    for (resistance, percent) in fields.resistances.iter_mut().zip(f.resistance_percent) {
        *resistance = scaled(*resistance, percent);
    }
    let [_, skill_row, _] = &mut fields.weapon_defence.rows;
    for (defence, amount) in skill_row.iter_mut().zip(f.weapon_defence) {
        *defence = defence.saturating_add(amount);
    }
    fields.staff_defence = fields.staff_defence.saturating_add(f.staff_defence);
    against_monsters(&mut fields.attack_bonus_by_type, f.attack_against_monsters);
    against_monsters(
        &mut fields.defence_bonus_by_type,
        f.defence_against_monsters,
    );
    fields.magic_power = fields.magic_power.saturating_add(f.magic_power).max(0);
    fields.block_magic |= f.block_magic > 0;
    // `BuffType` 45 (Toxic Dagger) lowers the dagger defence only (RE fcd31dc66: its tooltip and its one
    // `SpecialAmount`; HDKO's bow part is not Rise's, P9-575). `m_byBowRAmount` has no buff input.
    fields.dagger_r_amount = fields.dagger_r_amount.saturating_add(f.weapon_kind_percent);
}

/// The damage-body inputs of a **monster** (no recalc runs for it): the player's fields plus
/// `m_sACAmount`, `m_sACPercent` and the final attack percent on `m_sTotalHit` (the recalc's last
/// step, `fad` §1.5: `idiv(m_sTotalHit × p, 100)`, no lower clamp after it).
pub fn write_monster_fields(f: &FieldInputs, fields: &mut CombatFields) {
    write_player_fields(f, fields);
    fields.ac_amount = fields.ac_amount.saturating_add(f.defence);
    fields.ac_percent = fields.ac_percent.saturating_add(f.defence_percent);
    let [own_row, _, _] = &mut fields.weapon_defence.rows;
    for defence in own_row {
        *defence = scaled(*defence, f.weapon_defence_reduction.saturating_neg());
    }
    if f.attack_percent != 0 {
        let percent = PERCENT.saturating_add(i64::from(f.attack_percent));
        let total = i64::from(fields.total_hit).saturating_mul(percent) / PERCENT;
        fields.total_hit =
            i32::try_from(total).unwrap_or(if total < 0 { i32::MIN } else { i32::MAX });
    }
}
