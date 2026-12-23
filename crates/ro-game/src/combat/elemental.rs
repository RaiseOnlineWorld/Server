//! The weapon elemental add-on and the drain rolls `GetMagicDamage` (thunk `0x14552D7B0` → body
//! `0x14578AC90`; `fsd` §4, K141).
//!
//! It is not spell damage: it adds the elemental damage of the worn items to a computed physical
//! hit and rolls the item drains. Branch 1 (the compiled `0x14BEEB528` = 1, the Rise form) is the
//! port; any other value but 0 skips both branches and goes to the tail, as the body does. Branch 0
//! (the older KO form) is not ported: the key's range refuses 0 at boot (`MagicDamageFormula`).
//!
//! **The amounts (O-1, closed by Phase 4 Task 12):** the recalc writes the per-slot bonus array
//! (`+0x2DE8 + slot × 0x12`, `0x1457BF640`): the amount of kind `k` (1 … 8) of a slot is the worn item's
//! column of that kind ([`super::stats::WornRow::bonus`]), plus the drains of the item's own set row;
//! the drain chances are 10000 unless that row sets them. The target's flat resistance adds and percent
//! scales are inputs with their neutral values (0, 100).
//!
//! The item-skill triggers of the tail (`fsd` §4.6, `0x1457C30C0`) are built as their structure with
//! no candidates: the writer of their columns is open (O-1, O-2), so they never draw.
//!
//! **Build 17.0.0 (RE B5, `docs/phase-4/re-b5-combat-formula-impls.md`, `FUN_14581c7b0`):** the same body,
//! verified again: the four slots (6, 8, 0x22, 0x15) × nine kinds, `230 / (resist + 250)`, `× 1.1500001`,
//! `× level × 0.033333335`, the resistance with `m_bResistanceBonus` capped at 200 against a player (the
//! "halving against players" of B5 is this cap), and the tail's attacker side before the target side.

use super::arith::{CombatError, add, mul_div, to_f32};
use super::settings::CombatSettings;
use super::stats::CombatFields;
use crate::random_stream::{FRandomStream, truncate};

/// `230` (`IMUL EAX, R12D, 0xE6`): the numerator factor of the elemental quotient.
const AMOUNT_FACTOR: i32 = 230;
/// `250` (`LEA ECX, [RBX + 0xFA]`): the offset of the resistance divisor.
const RESIST_OFFSET: i32 = 250;
/// `200` (`MOV R8D, 0xC8; CMOVG`): the resistance cap against a player.
const PLAYER_RESIST_CAP: i32 = 200;
/// `0x3F933334` = 1.1500001: the folded `0.85f + 0.3f` of the elemental term.
const ELEMENT_FACTOR: f32 = f32::from_bits(0x3F93_3334);
/// `0x3D088889` = 0.033333335: the single-precision reciprocal of 30.
const ONE_THIRTIETH: f32 = f32::from_bits(0x3D08_8889);
/// `10001.0f` (`0x461C4400`): the scale of the drain chance roll.
const DRAIN_ROLL_SCALE: f32 = 10_001.0;
/// A drain chance of this value succeeds without a draw.
const DRAIN_CERTAIN: i32 = 10_000;
/// The formula generation of the Rise form (`0x14BEEB528` = 1).
const RISE_FORM: i32 = 1;
/// The bonus kind whose target total the reflect reads (`+0x30DA`, kind 8).
const MIRROR_KIND: usize = 8;

/// The four out-values of `GetMagicDamage`: percentages of the final damage, applied by the leech,
/// burn and reflect step (`fsd` §7.5), in the order of the reflection dump.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Drains {
    /// `AmountOfHPLeech`.
    pub hp_leech: i32,
    /// `AmountOfMPLeech`.
    pub mp_leech: i32,
    /// `AmountOfMPBurn`.
    pub mp_burn: i32,
    /// `AmountOfReflectDamage`.
    pub reflect: i32,
}

/// The drain chance roll (`fsd` §4.3): a chance of 10000 succeeds without a draw; else one step and
/// `trunc(frac × 10001.0f) <= chance` (the draw is 0 … 10000).
pub fn chance_roll(stream: &mut FRandomStream, chance: i32) -> bool {
    if chance == DRAIN_CERTAIN {
        return true;
    }
    truncate(stream.fraction() * DRAIN_ROLL_SCALE) <= chance
}

/// `GetMagicDamage(A, Damage, T, SpellCount)`: the damage with the worn items' elemental terms and
/// the drain out-values; `stream` is the attacker's stream A.
///
/// # Errors
/// [`CombatError::ResistanceDivisor`] for a resistance sum at or below −250 (outside the body's
/// domain), [`CombatError::Overflow`] for content outside `i32`.
pub fn get_magic_damage(
    a: &CombatFields,
    damage: i32,
    t: &CombatFields,
    spell_count: i32,
    stream: &mut FRandomStream,
    settings: &CombatSettings,
) -> Result<(i32, Drains), CombatError> {
    let mut drains = Drains::default();
    if t.is_dead() || t.hp_inputs.res_hp_type == PLAYER_USER_DEAD {
        return Ok((damage, drains));
    }
    let mut damage = damage;
    if settings.magic_damage_formula == RISE_FORM {
        for slot in a.equipment.magic_order() {
            if slot.item_num == 0 || slot.duration == 0 {
                continue;
            }
            for (k, raw) in slot.row.bonus.iter().enumerate() {
                let amount = i32::from(*raw);
                if amount == 0 {
                    continue;
                }
                let resist = match k {
                    1..=4 => {
                        let index = RESISTANCE_INDEX.get(k - 1).copied().unwrap_or(0);
                        resistance(t, index)?
                    }
                    5 => {
                        if chance_roll(stream, slot.drains.hp_leech) {
                            drains.hp_leech = add(drains.hp_leech, amount)?;
                        }
                        continue;
                    }
                    6 => {
                        if chance_roll(stream, slot.drains.mp_burn) {
                            drains.mp_burn = add(drains.mp_burn, amount)?;
                        }
                        continue;
                    }
                    7 => {
                        if chance_roll(stream, slot.drains.mp_leech) {
                            drains.mp_leech = add(drains.mp_leech, amount)?;
                        }
                        continue;
                    }
                    _ => continue,
                };
                if slot.row.is_shield() {
                    continue;
                }
                let mut resist = add(resist, i32::from(t.resistance_bonus))?;
                if t.is_player() && resist > PLAYER_RESIST_CAP {
                    resist = PLAYER_RESIST_CAP;
                }
                let divisor = add(resist, RESIST_OFFSET)?;
                if divisor <= 0 {
                    return Err(CombatError::ResistanceDivisor);
                }
                let q = mul_div(amount, AMOUNT_FACTOR, divisor)?;
                let qf = to_f32(q);
                let g = if qf != 0.0 { qf * ELEMENT_FACTOR } else { 0.0 };
                damage = truncate(f32::from(a.level) * g * ONE_THIRTIETH + to_f32(damage));
            }
        }
        let [hp, burn, mp] = a.extra_drains;
        drains.hp_leech = add(drains.hp_leech, i32::from(hp))?;
        drains.mp_burn = add(drains.mp_burn, i32::from(burn))?;
        drains.mp_leech = add(drains.mp_leech, i32::from(mp))?;
    }
    // The tail, both branches.
    let mirror = t.bonus_totals.get(MIRROR_KIND).copied().unwrap_or(0);
    if mirror > 0 {
        drains.reflect = add(drains.reflect, i32::from(mirror))?;
    }
    // The attacker's side (type 1), then the target's (type 2) against a player target: the order is verified
    // on build 17.0.0 (`docs/phase-4/re-b5-combat-formula-impls.md`, `FUN_14581c7b0`).
    if a.is_player() {
        let count = if settings.item_trigger_spell_count_on {
            spell_count
        } else {
            0
        };
        item_skill_trigger(count);
        if t.is_player() {
            item_skill_trigger_on_defence(count);
        }
    }
    Ok((damage, drains))
}

/// `m_bResHpType` 2 = `Player_USER_DEAD`.
const PLAYER_USER_DEAD: u8 = 2;

/// The resistance index of the bonus kinds 1 … 4 (fire, ice, lightning, poison) in the six
/// resistances (`m_sFireR` order: fire, cold, lightning, magic, disease, poison).
const RESISTANCE_INDEX: [usize; 4] = [0, 1, 2, 5];

/// `((add + R) × scale) / 100` of the resistance at `index` (`fsd` §4.3 cases 1–4).
fn resistance(t: &CombatFields, index: usize) -> Result<i32, CombatError> {
    let flat = t.resistance_add.get(index).copied().unwrap_or(0);
    let scale = t.resistance_scale.get(index).copied().unwrap_or(0);
    let value = t.resistances.get(index).copied().unwrap_or(0);
    mul_div(add(i32::from(flat), value)?, i32::from(scale), 100)
}

/// `ItemSkillTrigger` (`0x1457C30C0`, `fsd` §4.6) with type 1: the candidate list of the attacker's
/// item triggers is empty (the writer of `EquipmentGroupDataExArray` and `EquipmentSlotDataExArray`
/// is open, O-1, O-2), so it shuffles nothing and rolls nothing. `spell_count` divides a candidate's
/// chance once candidates exist.
fn item_skill_trigger(spell_count: i32) {
    let _ = spell_count;
}

/// `ItemSkillTriggerOnDefence` (`0x1457C39C0`, `fsd` §4.4) with type 2: the target's item triggers when it is
/// hit, a player target only. Its body is not read (O-2) and its candidates have no writer, so it rolls nothing.
fn item_skill_trigger_on_defence(spell_count: i32) {
    let _ = spell_count;
}
