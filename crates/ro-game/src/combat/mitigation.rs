//! The weapon-kind mitigation `GetACDamage` (`MMONativePlayer_GetACDamage_body` `0x145785D00`;
//! `fad` §3, K141). All integer, no float.
//!
//! The attacker's weapon kind (`Kind / 10`) of slot 6, then slot 8, selects the column of the
//! target's 3 × 7 weapon-kind block. Against a player only the first weapon with a column counts and
//! its three rows are summed, scaled by `m_byDaggerRAmount` or `m_byBowRAmount` for a dagger or a
//! bow and at half strength for a jamadar. Against another target both weapons count, only row 0 is
//! read, and only while the compiled tunable `0x14BEEB6C9` is non-zero.

use super::arith::{CombatError, add, mul, mul_div};
use super::settings::CombatSettings;
use super::stats::{CombatFields, WeaponColumn};

/// `÷ (−200)`: `0xAE147AE1` with `sar 6`.
const MINUS_TWO_HUNDRED: i32 = -200;
/// `÷ (−100)`: `0xAE147AE1` with `sar 5`.
const MINUS_HUNDRED: i32 = -100;
/// The doubling of the straight-percent forms against a player.
const TWICE: i32 = 2;

/// `GetACDamage(A, dmg, T)`.
pub fn get_ac_damage(
    a: &CombatFields,
    dmg: i32,
    t: &CombatFields,
    settings: &CombatSettings,
) -> Result<i32, CombatError> {
    if t.is_dead() {
        return Ok(0);
    }
    if !a.is_player() || a.weapons_disabled {
        return Ok(dmg);
    }
    let mut dmg = dmg;
    if t.is_player() {
        for slot in [&a.equipment.right, &a.equipment.left] {
            if slot.item_num == 0 || slot.duration == 0 || slot.row.num == 0 {
                continue;
            }
            let group = slot.row.kind_group();
            let Some(column) = WeaponColumn::of_kind_group(group) else {
                continue;
            };
            let w = &t.weapon_defence;
            let s = add(add(w.get(2, column), w.get(1, column))?, w.get(0, column))?;
            let reduction = match column {
                WeaponColumn::Dagger => {
                    let scaled = mul_div(s, t.dagger_r_amount, MINUS_TWO_HUNDRED)?;
                    mul(TWICE, mul_div(scaled, dmg, 100)?)?
                }
                WeaponColumn::Bow => {
                    let scaled = mul_div(s, t.bow_r_amount, MINUS_TWO_HUNDRED)?;
                    mul(TWICE, mul_div(scaled, dmg, 100)?)?
                }
                WeaponColumn::Jamadar => mul_div(s, dmg, MINUS_TWO_HUNDRED)?,
                WeaponColumn::Sword
                | WeaponColumn::Axe
                | WeaponColumn::Mace
                | WeaponColumn::Spear => mul(TWICE, mul_div(s, dmg, MINUS_TWO_HUNDRED)?)?,
            };
            // Only the first weapon with a column counts.
            return add(dmg, reduction);
        }
        return Ok(dmg);
    }
    if !settings.monster_mitigation_on {
        return Ok(dmg);
    }
    for slot in [&a.equipment.right, &a.equipment.left] {
        if slot.item_num == 0 || slot.duration == 0 || slot.row.num == 0 {
            continue;
        }
        let group = slot.row.kind_group();
        let Some(column) = WeaponColumn::of_kind_group(group) else {
            continue;
        };
        let cv = t.weapon_defence.get(0, column);
        let use_it = match column {
            WeaponColumn::Dagger | WeaponColumn::Bow => cv != 0,
            WeaponColumn::Jamadar => cv > 0 || t.weapon_defence.get(0, WeaponColumn::Bow) < 0,
            WeaponColumn::Sword | WeaponColumn::Axe | WeaponColumn::Mace | WeaponColumn::Spear => {
                cv > 0 || t.weapon_defence.get(0, WeaponColumn::Dagger) < 0
            }
        };
        if use_it {
            dmg = add(dmg, mul_div(cv, dmg, MINUS_HUNDRED)?)?;
        }
    }
    Ok(dmg)
}
