//! Step 3 of the recalc, the defence `m_sTotalAc` and `m_bResistanceBonus` (`fad` §1.6), with the
//! warrior passive and the final percents. The body computes it between the two halves of the
//! attack (`offence`).

use super::arith::{Bounds, cvtt, f32_of, low_i16, low_u8};
use super::items::{LEFT_HAND, Sums, worn_in};
use super::terms::RecalcInput;
use super::usable::is_shield;
use super::{CATEGORY_ROGUE, CATEGORY_WARRIOR, class_category, ext, kind};

/// The STA above which every point adds one defence point (`fad` §1.6).
const DEFENCE_STA: i32 = 100;
/// The rogue's STA above which the defence gains [`ROGUE_DEFENCE_BONUS`] (`fad` §1.6).
const ROGUE_DEFENCE_STA: i32 = 182;
/// The rogue's flat defence above [`ROGUE_DEFENCE_STA`] (`fad` §1.6).
const ROGUE_DEFENCE_BONUS: i32 = 82;
/// The INT above which every two points add one resistance bonus point (`fad` §1.6).
const RESISTANCE_INT: i32 = 100;
/// `m_bPctArmourAc` above which the defence gains 1 (`fad` §1.6).
const PCT_ARMOUR_NEUTRAL: u8 = 100;

/// The warrior's defence-passive percents `(d, r)` by point count (`fad` §1.6).
fn warrior_passive(points: u8, level_cap: u8) -> (i32, i32) {
    let p = points;
    let d = match p {
        6..=31 => 10,
        32..=63 => 20,
        64..=69 => 30,
        70..=71 => 40,
        72..=79 => 50,
        _ if (80..=level_cap).contains(&p) => 60,
        _ => 0,
    };
    let r = match p {
        8..=15 => 20,
        16..=27 => 40,
        28..=39 => 60,
        40..=49 => 80,
        _ if (50..=level_cap).contains(&p) => 100,
        _ => 0,
    };
    (d, r)
}

/// `m_sTotalAc` and `m_bResistanceBonus` (`fad` §1.6).
pub(super) fn defence(bounds: &Bounds, input: &RecalcInput<'_>, sums: &Sums) -> (i32, u8) {
    let terms = input.terms;
    let cat = class_category(u8::from(input.class));
    let base = bounds.add(sums.ac, input.level, "total_ac");
    let t = low_i16(cvtt(f32_of(base) * input.coefficient.defense_factor));
    let mut ac = if terms.ac_percent > 0 {
        let pct = [
            terms.clan.physical_defence_percent,
            terms.ac_percent_secondary,
            terms.ac_percent,
        ]
        .into_iter()
        .fold(0i32, |sum, v| bounds.add(sum, v, "total_ac"));
        bounds.percent_of(i64::from(pct), i64::from(t), "total_ac")
    } else {
        0
    };
    // `ac = ac + m_BonusDefanceSecondary + ext(9, ac)`: `ext` reads the `ac` before the sum.
    let physical_def = ext(input, kind::PHYSICAL_DEF, ac);
    ac = [ac, terms.bonus_defence_secondary, physical_def]
        .into_iter()
        .fold(0i32, |sum, v| bounds.add(sum, v, "total_ac"));
    let mut resistance_bonus: u8 = 0;
    if cat == CATEGORY_WARRIOR {
        let (mut d, mut r) = warrior_passive(terms.warrior_passive_points, terms.level_cap);
        let shield_left = worn_in(input, LEFT_HAND).is_some_and(|l| is_shield(l.def));
        if !shield_left {
            d >>= 1;
            r >>= 1;
        }
        resistance_bonus = low_u8(r);
        ac = bounds.add(
            bounds.percent_of(i64::from(d), i64::from(ac), "total_ac"),
            ac,
            "total_ac",
        );
    }
    // `classId == 0xFF` (a low-HP bonus) is no `EPlayerClass` value: dead for real classes.
    if terms.add_armour_ac > 0 || terms.pct_armour_ac > PCT_ARMOUR_NEUTRAL {
        ac = bounds.add(ac, 1, "total_ac");
    }
    let sta = input.stats.stamina;
    if cat == CATEGORY_ROGUE && sta > ROGUE_DEFENCE_STA {
        ac = bounds.add(ac, ROGUE_DEFENCE_BONUS, "total_ac");
    } else if sta > DEFENCE_STA {
        ac = bounds.add(ac, sta - DEFENCE_STA, "total_ac");
    }
    let int = input.stats.intelligence;
    if int > RESISTANCE_INT {
        // `m_bResistanceBonus` is a byte: the body's u8 add wraps.
        resistance_bonus = resistance_bonus.wrapping_add(low_u8((int - RESISTANCE_INT) / 2));
    }
    resistance_bonus = resistance_bonus.wrapping_add(low_u8(terms.clan.resistance));
    ac = [terms.clan.physical_defence, terms.bonus_defence, ac]
        .into_iter()
        .fold(0i32, |sum, v| bounds.add(sum, v, "total_ac"));
    let mut total = ac.max(1);
    // The six resistances' `m_s<X>R += ext(11..=16, m_s<X>R)` stands here in the body; nothing
    // between the item sums and this point reads them ([`super::titles`]).
    if terms.debuff.active {
        if terms.debuff.defence_flat != 0 {
            total = bounds.narrow(
                i64::from(total) - i64::from(terms.debuff.defence_flat),
                "total_ac",
            );
        } else {
            total = bounds.percent_of(
                i64::from(terms.debuff.defence_percent),
                i64::from(total),
                "total_ac",
            );
        }
        total = total.max(1);
    }
    let [p1, p2, p3] = terms.final_defence_percents;
    total = bounds.percent_of(i64::from(p1), i64::from(total), "total_ac");
    total = bounds.percent_of(i64::from(total), i64::from(p2), "total_ac");
    total = bounds.percent_of(i64::from(total), i64::from(p3), "total_ac");
    (total.max(1), resistance_bonus)
}
